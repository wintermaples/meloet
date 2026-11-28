<!-- 「つまみ：3 つ ▾」 at the right end of the input meter (round 13 P5; spec 3 keeps this place for MIDI mapping). Shown only while the song has
     keyboard knobs. The ▾ list has one row per knob, 「CC 21 → 2 歌 の音量」, with 「外す」 (RemoveKnobTie, one step; not while counting in or
     recording). Only the screen holds "open", as the arpeggio window: Esc, a press outside and another menu close it.
     `measuring`: the copy in the input meter's ruler, for its width. -->
<script lang="ts">
  import { menuOpened } from "../../lib/menu";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import { knobTieText } from "../history/stepText";

  let { measuring = false }: { measuring?: boolean } = $props();

  const app = $derived(current.state);
  const ties = $derived(app?.song.knobTies ?? []);
  const busy = $derived(app?.transport.state === "recording" || app?.transport.state === "countIn");
  const label = $derived(t("knob.count", { count: ties.length }));

  let open = $state(false);
  let button = $state<HTMLButtonElement>();
  let popup = $state<HTMLElement>();
  let anchor = $state({ right: 0, top: 0 });

  function close(): void {
    const hadFocus = popup?.contains(document.activeElement) ?? false;
    open = false;
    if (hadFocus) button?.focus();
  }
  function toBody(node: HTMLElement): { destroy(): void } {
    document.body.append(node);
    return { destroy: () => node.remove() };
  }
  $effect(() => {
    if (open && ties.length === 0) close();
  });
  $effect(() => {
    if (!open) return;
    const place = () => {
      const r = button?.getBoundingClientRect();
      if (r) anchor = { right: window.innerWidth - r.right, top: r.bottom };
    };
    place();
    window.addEventListener("resize", place);
    const forget = menuOpened(close);
    const onDown = (ev: PointerEvent) => {
      const target = ev.target as Node | null;
      if (target && (popup?.contains(target) || button?.contains(target))) return;
      close();
    };
    document.addEventListener("pointerdown", onDown, true);
    return () => {
      forget();
      window.removeEventListener("resize", place);
      document.removeEventListener("pointerdown", onDown, true);
    };
  });
</script>

{#if ties.length > 0}
  {#if measuring}
    <span class="knobs" data-part="knobs">{label} ▾</span>
  {:else}
    <button
      class="knobs"
      class:open
      aria-haspopup="dialog"
      aria-expanded={open}
      data-test="knob-ties"
      bind:this={button}
      onclick={() => (open = !open)}>{label} ▾</button
    >
  {/if}
{/if}
{#if open && app && !measuring}
  <div
    class="popup"
    role="dialog"
    aria-label={t("knob.listLabel")}
    style:right="{anchor.right}px"
    style:top="{anchor.top}px"
    use:toBody
    bind:this={popup}
    data-test="knob-list"
  >
    {#each ties as tie (`${tie.name.channel}:${tie.name.cc}`)}
      <div class="row" data-test="knob-row">
        <span class="name">{knobTieText(tie.name, app)}</span>
        <button
          class="m-btn"
          aria-disabled={busy || undefined}
          data-test="knob-remove"
          onclick={() => busy || send({ type: "removeKnobTie", channel: tie.name.channel, cc: tie.name.cc })}>{t("knob.remove")}</button
        >
      </div>
    {/each}
  </div>
{/if}

<style>
  /* The look of the input meter's switches (「アルペジオ」 and its ▾). */
  .knobs {
    box-sizing: border-box;
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    height: var(--part-toggle-size);
    padding: 0 var(--space-1);
    border: var(--line-hair) solid var(--color-gray-6);
    border-radius: var(--radius-1);
    background: var(--color-gray-1);
    color: var(--color-gray-8);
    font: inherit;
    white-space: nowrap;
  }
  button.knobs {
    cursor: pointer;
  }
  button.knobs:hover,
  button.knobs.open {
    border-color: var(--color-gray-8);
    color: var(--color-gray-10);
  }
  button.knobs.open {
    background: var(--color-gray-4);
  }
  .popup {
    position: fixed;
    z-index: 40;
    min-width: var(--part-list-width);
    width: max-content;
    max-width: calc(100vw - 2 * var(--space-3));
    display: flex;
    flex-direction: column;
    background: var(--color-gray-3);
    border: var(--line-hair) solid var(--color-gray-8);
    color: var(--color-gray-9);
    font-family: var(--font-sans);
    font-size: var(--text-s-size);
    line-height: var(--text-s-line-height);
  }
  .row {
    height: var(--size-toolbar);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-3);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    white-space: nowrap;
  }
  .row:last-child {
    border-bottom: 0;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .m-btn[aria-disabled="true"],
  .m-btn[aria-disabled="true"]:hover {
    border-color: var(--color-gray-5);
    background: var(--color-gray-4);
    color: var(--color-gray-7);
    cursor: default;
  }
</style>
