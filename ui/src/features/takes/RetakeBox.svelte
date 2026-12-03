<!-- 「歌い直しリスト」 while it is open (`WorkspaceView.retake`): the title with the vocal track, how far it is, 「お手本」
     with its list, and a row for each lyric line where something was found: the bar, the line, what was found, 「ここを録り直す」.
     A press on a row sends retakeLine (record: false): the punch range becomes the line and the song plays from the bar before;
     「ここを録り直す」 sends it with record: true. Both 「使えない」 while counting in or recording. The look of CompareBox and
     MixListenBox; it stands fixed at the right, just above the row of bands and the status line. Rust keeps all of it. -->
<script lang="ts">
  import type { GuideChoice, RetakeRow } from "../../bridge";
  import { songBusy } from "../../commands/keydown";
  import { menuOpened } from "../../parts/menu/openMenu";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import ChoiceMenu from "../../parts/ChoiceMenu.svelte";
  import { guideLabel, guideRows, guideValue, retakeSummary, retakeTitle, rowText } from "../../model/retake";

  const app = $derived(current.state);
  const view = $derived(app?.workspace.retake ?? null);
  const guide = $derived(app?.workspace.singGuide ?? null);
  const tracks = $derived(app?.song.tracks ?? []);
  const busy = $derived(app ? songBusy(app) : true);
  const title = $derived(view ? retakeTitle(view, tracks) : "");
  const rows = $derived(guide ? guideRows(guide, tracks) : []);
  /** The line pressed last (the screen's). */
  let picked = $state<number | null>(null);

  function press(row: RetakeRow, record: boolean): void {
    if (busy) return;
    picked = row.line;
    send({ type: "retakeLine", line: row.line, record });
  }

  let open = $state(false);
  let button = $state<HTMLButtonElement>();
  let popup = $state<HTMLElement>();
  let place = $state({ right: 0, bottom: 0 });

  function placeMenu(): void {
    if (!button) return;
    const r = button.getBoundingClientRect();
    place = { right: window.innerWidth - r.right, bottom: window.innerHeight - r.top };
  }

  function closeMenu(): void {
    const hadFocus = popup?.contains(document.activeElement) ?? false;
    open = false;
    if (hadFocus) button?.focus();
  }

  function pick(value: string): void {
    closeMenu();
    const choice: GuideChoice | undefined = rows.find((r) => r.value === value)?.choice;
    if (choice && guide && value !== guideValue(guide.choice)) send({ type: "setSingGuide", guide: choice });
  }

  function toBody(node: HTMLElement): { destroy(): void } {
    document.body.append(node);
    return { destroy: () => node.remove() };
  }

  $effect(() => {
    if (!view) open = false;
  });

  $effect(() => {
    if (!open) return;
    placeMenu();
    window.addEventListener("resize", placeMenu);
    const forget = menuOpened(() => closeMenu());
    const onDown = (ev: PointerEvent) => {
      const target = ev.target as Node | null;
      if (target && (popup?.contains(target) || button?.contains(target))) return;
      closeMenu();
    };
    document.addEventListener("pointerdown", onDown, true);
    return () => {
      forget();
      window.removeEventListener("resize", placeMenu);
      document.removeEventListener("pointerdown", onDown, true);
    };
  });
</script>

{#if view && guide}
  <div class="window" role="dialog" aria-label={title} data-test="retake-box">
    <div class="row">
      <span class="m-name grow" data-test="retake-title">{title}</span>
      <button class="m-btn" data-test="retake-close" onclick={() => send({ type: "closeRetakeList" })}>{t("button.close")}</button>
    </div>
    <div class="row">
      <span class="m-lbl grow" data-test="retake-summary">{retakeSummary(view)}</span>
      <span class="m-lbl">{t("retake.guide")}</span>
      <button class="m-plain m-hi pick" aria-haspopup="menu" aria-expanded={open} data-test="retake-guide" bind:this={button} onclick={() => (open = !open)}
        >{guideLabel(guide, tracks)}</button
      >
    </div>
    {#if guide.track === null && view.state === "ready"}
      <div class="row">
        <span class="m-lbl" data-test="retake-no-guide">{t("retake.noGuide")}</span>
      </div>
    {/if}
    {#if view.rows.length > 0}
      <div class="lines">
        {#each view.rows as row (row.line)}
          <div
            class="line"
            class:sel={picked === row.line}
            role="button"
            tabindex="0"
            aria-disabled={busy}
            data-test="retake-row"
            onclick={() => press(row, false)}
            onkeydown={(ev) => {
              if (ev.key === "Enter" && ev.target === ev.currentTarget) press(row, false);
            }}
          >
            <span class="bar">{t("retake.bar", { bar: row.bar })}</span>
            <span class="text">{row.text}</span>
            <span class="what m-lbl" data-test="retake-what">{rowText(row)}</span>
            <button
              class="m-btn"
              class:on={picked === row.line}
              aria-disabled={busy}
              data-test="retake-redo"
              onclick={(ev) => {
                ev.stopPropagation();
                press(row, true);
              }}>{t("retake.redo")}</button
            >
          </div>
        {/each}
      </div>
    {/if}
  </div>
{/if}

{#if open && guide}
  <div class="popup" use:toBody bind:this={popup} style:right="{place.right}px" style:bottom="{place.bottom}px">
    <ChoiceMenu heading={t("retake.guide")} rows={rows.map((r) => ({ value: r.value, label: r.label }))} selected={guideValue(guide.choice)} onpick={pick} test="retake-guide-menu" />
  </div>
{/if}

<style>
  .window {
    position: fixed;
    z-index: 40;
    right: var(--space-3);
    bottom: calc(var(--size-status) + var(--size-bandrow) + var(--space-2));
    min-width: var(--part-list-width);
    max-width: calc(100vw - 2 * var(--space-3));
    width: max-content;
    max-height: 50vh;
    display: flex;
    flex-direction: column;
    background: var(--color-gray-3);
    border: var(--line-hair) solid var(--color-gray-8);
  }
  .row {
    height: var(--size-toolbar);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-3);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    white-space: nowrap;
    overflow: hidden;
  }
  .grow {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pick:hover {
    text-decoration: underline;
  }
  .lines {
    overflow-y: auto;
    min-height: 0;
  }
  .line {
    height: var(--size-row);
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-3);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    white-space: nowrap;
    cursor: default;
  }
  .line:last-child {
    border-bottom: 0;
  }
  .line:hover {
    background: var(--color-gray-4);
  }
  .line.sel {
    background: var(--color-gray-4);
    box-shadow: inset var(--line-mark) 0 0 0 var(--color-accent-ink);
  }
  .line[aria-disabled="true"] {
    color: var(--color-gray-7);
  }
  .bar {
    flex-shrink: 0;
    color: var(--color-gray-8);
  }
  .text {
    flex-shrink: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--color-gray-10);
  }
  .what {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .m-btn.on,
  .m-btn.on:hover {
    border-color: var(--color-accent-ink);
    background: var(--color-accent);
    color: var(--color-accent-fg);
  }
  .popup {
    position: fixed;
    z-index: 41;
    display: flex;
    flex-direction: column;
  }
</style>
