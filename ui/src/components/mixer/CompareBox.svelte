<!-- Round 14 M11, the box 「聞きくらべ」 (spec 3, "Rules added in round 14"; the look of the proposal card's box, the rows of the small
     windows): the heading with 「閉じる」, 「入れる」「切る」 and 「音量をそろえる」, the line of the result once measured (「入れると +1.8 dB
     大きくなっていました」), and a thin line under it. Rust keeps all of it (`WorkspaceView.compare`); a press sends one intent, never a
     step. It stands next to the compared slot (data-compared), and goes with it when the mixer scrolls; with no such slot on the screen
     (the mixer closed), at the top right. A press outside does not close it (the values of the effect are changed while it is open):
     「閉じる」 and Esc (in the turn of `back`) do. Only one in App. -->
<script lang="ts">
  import { tick } from "svelte";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import { compareLine, compareNote } from "./compare";

  const compare = $derived(current.state?.workspace.compare ?? null);
  const line = $derived(compare ? compareLine(compare) : null);
  const note = $derived(compare ? compareNote(compare) : "compare.note");
  let box = $state<HTMLElement>();
  let at = $state<{ x: number; y: number } | null>(null);

  function gap(): number {
    return parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--space-2")) || 0;
  }

  /** Right of the slot, or left of it when there is no room; inside the window. */
  function place(): void {
    const slot = document.querySelector<HTMLElement>('[data-test="mixer-insert"][data-compared]');
    if (!slot || !box) {
      at = null;
      return;
    }
    const s = slot.getBoundingClientRect();
    const b = box.getBoundingClientRect();
    const space = gap();
    const right = s.right + space;
    const x = right + b.width <= window.innerWidth ? right : s.left - space - b.width;
    at = {
      x: Math.max(0, Math.min(x, window.innerWidth - b.width)),
      y: Math.max(0, Math.min(s.top, window.innerHeight - b.height)),
    };
  }

  $effect(() => {
    if (!compare) return;
    void compare.insert;
    void tick().then(place);
    const again = () => requestAnimationFrame(place);
    window.addEventListener("resize", again);
    document.addEventListener("scroll", again, true);
    return () => {
      window.removeEventListener("resize", again);
      document.removeEventListener("scroll", again, true);
    };
  });
</script>

{#if compare}
  <div
    class="window"
    class:alone={at === null}
    style:left={at ? `${at.x}px` : null}
    style:top={at ? `${at.y}px` : null}
    role="dialog"
    aria-label={t("compare.title")}
    data-test="compare-box"
    bind:this={box}
  >
    <div class="row">
      <span class="m-name">{t("compare.title")}</span>
      <span class="m-spacer"></span>
      <button class="m-btn" data-test="compare-close" onclick={() => send({ type: "endCompare" })}>{t("button.close")}</button>
    </div>
    <div class="row">
      <button
        class="m-btn"
        class:on={compare.heardIn}
        aria-pressed={compare.heardIn}
        data-test="compare-in"
        onclick={() => send({ type: "setCompareIn", heardIn: true })}>{t("compare.in")}</button
      >
      <button
        class="m-btn"
        class:on={!compare.heardIn}
        aria-pressed={!compare.heardIn}
        data-test="compare-out"
        onclick={() => send({ type: "setCompareIn", heardIn: false })}>{t("compare.out")}</button
      >
      <span class="apart"></span>
      <button
        class="m-btn"
        class:on={compare.matched}
        aria-pressed={compare.matched}
        data-test="compare-match"
        onclick={() => send({ type: "setCompareMatch", on: !compare.matched })}>{t("compare.match")}</button
      >
    </div>
    {#if line}
      <div class="row" data-test="compare-result">
        {#if line.kind === "differs"}
          <span>{line.before}</span><span class="m-num amount">{line.amount}</span><span>{line.after}</span>
        {:else}
          <span>{line.text}</span>
        {/if}
      </div>
    {/if}
    <div class="row">
      <span class="m-lbl" data-test="compare-note">{t(note)}</span>
    </div>
  </div>
{/if}

<style>
  .window {
    position: fixed;
    z-index: 40;
    min-width: var(--part-list-width);
    width: max-content;
    display: flex;
    flex-direction: column;
    background: var(--color-gray-3);
    border: var(--line-hair) solid var(--color-gray-8);
    outline: none;
  }
  .window.alone {
    top: calc(var(--size-menubar) + var(--size-transport));
    right: var(--space-3);
  }
  /* Rows of buttons, like a small toolbar (the arpeggio and metronome windows). */
  .row {
    height: var(--size-toolbar);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: 0 var(--space-3);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    white-space: nowrap;
  }
  .row:last-child {
    border-bottom: 0;
  }
  .row > .m-name {
    margin-right: var(--space-2);
  }
  .apart {
    width: var(--space-2);
    flex-shrink: 0;
  }
  .amount {
    color: var(--color-gray-10);
    font-weight: var(--text-s-weight-600);
  }
  .m-btn.on,
  .m-btn.on:hover {
    border-color: var(--color-accent-ink);
    background: var(--color-accent);
    color: var(--color-accent-fg);
  }
</style>
