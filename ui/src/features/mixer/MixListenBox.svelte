<!-- The box while a mix is heard in place of the song's (`WorkspaceView.mixListen`): the title, 「この時」「今」 and
     「音量をそろえる」, 「範囲」 with its list (where the two mixes are measured), the line of the result (「この時のミックスだと +1.8 dB
     大きくなっていました」) and a thin line under it, the notes that apply, and 「この時のミックスにする」「選んだトラックだけ」「やめる」. The
     look of CompareBox.svelte. It stands fixed in the middle just above the row of bands and the status line. Rust keeps all of it; a
     press sends one intent, never a step. Only one in App. -->
<script lang="ts">
  import type { MixMatchOver } from "../../bridge";
  import { menuOpened } from "../../parts/menu/openMenu";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import { mapOf } from "../../time/bars";
  import ChoiceMenu from "../../parts/ChoiceMenu.svelte";
  import { mixLevelLine, mixLevelNote, mixListenButtons, mixListenNotes, mixListenTitle, mixRangeRows, mixRangeText } from "./mixListen";

  const listen = $derived(current.state?.workspace.mixListen ?? null);
  const song = $derived(current.state?.song ?? null);
  const timeline = $derived(current.state?.timeline ?? null);
  const title = $derived(listen ? mixListenTitle(listen) : "");
  const notes = $derived(listen ? mixListenNotes(listen) : []);
  const buttons = $derived(listen && song ? mixListenButtons(listen, song) : []);
  const differs = $derived((listen?.strips ?? 0) > 0);
  const boxes = $derived(timeline?.sections.boxes ?? []);
  const range = $derived(listen ? mixRangeText(listen.level, boxes) : "");
  const line = $derived(listen ? mixLevelLine(listen) : null);
  const levelNote = $derived(listen ? mixLevelNote(listen) : null);
  const rows = $derived(listen && song && timeline ? mixRangeRows(listen.level, song.loopRange, boxes, mapOf(timeline)) : []);

  let open = $state(false);
  let stub = $state<HTMLButtonElement>();
  let popup = $state<HTMLElement>();
  let anchor = $state({ left: 0, top: 0 });
  function pick(over: MixMatchOver): void {
    send({ type: "measureListenMix", over });
    close();
  }
  function place(): void {
    if (!stub) return;
    const r = stub.getBoundingClientRect();
    anchor = { left: r.left, top: r.bottom };
  }
  // The list is in front of dialogs, so it is put outside the .app stacking (in body), as the transport's lists are.
  function toBody(node: HTMLElement): { destroy(): void } {
    document.body.append(node);
    return { destroy: () => node.remove() };
  }
  function close(): void {
    const hadFocus = popup?.contains(document.activeElement) ?? false;
    open = false;
    if (hadFocus) stub?.focus();
  }
  $effect(() => {
    if (!open) return;
    place();
    window.addEventListener("resize", place);
    const forget = menuOpened(close);
    const onDown = (ev: PointerEvent) => {
      const target = ev.target as Node | null;
      if (target && (popup?.contains(target) || stub?.contains(target))) return;
      close();
    };
    document.addEventListener("pointerdown", onDown, true);
    return () => {
      forget();
      window.removeEventListener("resize", place);
      document.removeEventListener("pointerdown", onDown, true);
    };
  });
  $effect(() => {
    if (!listen) open = false;
  });
</script>

{#if listen}
  <div class="window" role="dialog" aria-label={title} data-test="mix-listen-box">
    <div class="row">
      <span class="m-name" data-test="mix-listen-title">{title}</span>
    </div>
    <div class="row">
      <button
        class="m-btn"
        class:on={listen.then}
        aria-pressed={listen.then}
        data-test="mix-listen-then"
        onclick={() => send({ type: "setListenMixThen", then: true })}>{t("mixListen.then")}</button
      >
      <button
        class="m-btn"
        class:on={!listen.then}
        aria-pressed={!listen.then}
        data-test="mix-listen-now"
        onclick={() => send({ type: "setListenMixThen", then: false })}>{t("mixListen.now")}</button
      >
      <span class="apart"></span>
      <button
        class="m-btn"
        class:on={listen.level.matched && differs}
        aria-pressed={listen.level.matched}
        aria-disabled={!differs}
        data-test="mix-listen-match"
        onclick={() => differs && send({ type: "setListenMixMatch", on: !listen.level.matched })}>{t("compare.match")}</button
      >
    </div>
    <div class="row">
      <span class="m-lbl">{t("export.range")}</span>
      <button
        class="m-btn"
        class:open
        aria-haspopup="menu"
        aria-expanded={open}
        aria-disabled={!differs}
        data-test="mix-listen-range"
        bind:this={stub}
        onclick={() => differs && (open = !open)}>{range} ▾</button
      >
    </div>
    {#if line}
      <div class="row" data-test="mix-listen-level">
        {#if line.kind === "differs"}
          <span>{line.before}</span><span class="m-num amount">{line.amount}</span><span>{line.after}</span>
        {:else}
          <span>{line.text}</span>
        {/if}
      </div>
    {/if}
    {#if levelNote}
      <div class="row">
        <span class="m-lbl" data-test="mix-listen-level-note">{t(levelNote)}</span>
      </div>
    {/if}
    {#each notes as note (note)}
      <div class="row">
        <span class="m-lbl" data-test="mix-listen-note">{note}</span>
      </div>
    {/each}
    <div class="row">
      {#each buttons as b (b.test)}
        <button class="m-btn" aria-disabled={!b.usable} data-test={b.test} onclick={() => b.usable && send(b.command)}>{t(b.label)}</button>
      {/each}
    </div>
  </div>
  {#if open}
    <div class="popup" style:left="{anchor.left}px" style:top="{anchor.top}px" use:toBody bind:this={popup}>
      <ChoiceMenu heading={null} label={t("export.range")} {rows} onpick={pick} test="mix-listen-range-menu" />
    </div>
  {/if}
{/if}

<style>
  .window {
    position: fixed;
    z-index: 40;
    left: 50%;
    bottom: calc(var(--size-status) + var(--size-bandrow) + var(--space-2));
    transform: translateX(-50%);
    min-width: var(--part-list-width);
    max-width: calc(100vw - 2 * var(--space-3));
    width: max-content;
    display: flex;
    flex-direction: column;
    background: var(--color-gray-3);
    border: var(--line-hair) solid var(--color-gray-8);
  }
  /* Rows of buttons, like a small toolbar (CompareBox). */
  .row {
    height: var(--size-toolbar);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: 0 var(--space-3);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    white-space: nowrap;
    overflow: hidden;
  }
  .row:last-child {
    border-bottom: 0;
  }
  .row > span {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .m-btn.on,
  .m-btn.on:hover {
    border-color: var(--color-accent-ink);
    background: var(--color-accent);
    color: var(--color-accent-fg);
  }
  .m-btn.open {
    background: var(--color-gray-4);
    border-color: var(--color-gray-8);
    color: var(--color-gray-10);
  }
  .apart {
    width: var(--space-2);
    flex-shrink: 0;
  }
  .amount {
    color: var(--color-gray-10);
    font-weight: var(--text-s-weight-600);
  }
  /* Stacking: above dialogs (30), below term tips (1000). */
  .popup {
    position: fixed;
    z-index: 40;
  }
</style>
