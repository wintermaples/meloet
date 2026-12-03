<!-- A row of a sound of the song's audio, of the form of a parameter row (ParamRow): the name, a bar or a square
     switch, the value. While the bar is dragged only the screen moves (the old place is a gray.7 border); letting go sends
     one step, and Esc puts it back (cancelDrag in state/drag.svelte.ts). ← → move it by `step` (Shift: `fine`), each
     press one step. Nothing sounds while dragging: the sound is made anew from its piece once the step is in. -->
<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { metrics } from "../../state/metrics.svelte";
  import { holdPointer, onDragCancel } from "../../state/drag.svelte";
  import { current } from "../../state/app.svelte";
  import { samplerFraction, samplerValue, type SamplerScale } from "./samplerRows";

  interface Props {
    name: string;
    /** In the song. */
    value: number;
    scale: SamplerScale;
    text: (v: number) => string;
    disabled?: boolean;
    /** A square switch in place of the bar: `value` is 0 or 1. */
    toggle?: boolean;
    /** One step with this value. */
    onset: (v: number) => void;
    test: string;
  }
  let { name, value, scale, text, disabled = false, toggle = false, onset, test }: Props = $props();

  let bar = $state<HTMLElement>();
  let barWidth = $state(0);
  let dragging = $state(false);
  /** The value being moved, or one sent and waiting for Rust's answer. */
  let held = $state<number | null>(null);
  let from = $state(0);
  let sentAt = $state<number | null>(null);
  const shown = $derived(held ?? value);

  $effect(() => {
    void value;
    untrack(() => {
      if (!dragging) held = null;
    });
  });
  // A value sent that Rust brought into the piece, or left as it was, comes back as `value`; held goes when the state passes.
  $effect(() => {
    const rev = current.rev;
    untrack(() => {
      if (!dragging && sentAt !== null && rev > sentAt) {
        held = null;
        sentAt = null;
      }
    });
  });

  function at(ev: PointerEvent): number {
    const r = bar!.getBoundingClientRect();
    return r.width <= 0 ? shown : samplerValue(scale, (ev.clientX - r.left) / r.width);
  }

  function commit(v: number): void {
    if (v === value) {
      held = null;
      return;
    }
    held = v;
    sentAt = current.rev;
    onset(v);
  }

  let letGo: (() => void) | null = null;
  function ondown(ev: PointerEvent): void {
    if (ev.button !== 0 || !bar || disabled) return;
    ev.preventDefault();
    letGo = holdPointer(bar, ev, { move: onmove, end: (how, e) => (how === "up" && e ? onup(e) : cancel()) });
    from = shown;
    dragging = true;
    held = at(ev);
  }

  function onmove(ev: PointerEvent): void {
    if (dragging) held = at(ev);
  }

  function onup(ev: PointerEvent): void {
    if (!dragging) return;
    letGo?.();
    letGo = null;
    dragging = false;
    commit(at(ev));
  }

  function cancel(): boolean {
    if (!dragging) return false;
    letGo?.();
    letGo = null;
    dragging = false;
    held = null;
    return true;
  }
  onMount(() => {
    const off = onDragCancel(cancel);
    return () => {
      off();
      cancel();
    };
  });

  function onkeydown(ev: KeyboardEvent): void {
    if (ev.key !== "ArrowLeft" && ev.key !== "ArrowRight") return;
    if (ev.ctrlKey || ev.metaKey || ev.altKey || ev.isComposing) return;
    ev.preventDefault();
    ev.stopPropagation();
    if (dragging || disabled) return;
    const by = (ev.key === "ArrowRight" ? 1 : -1) * (ev.shiftKey ? scale.fine : scale.step);
    commit(Math.min(scale.max, Math.max(scale.min, Math.round(shown + by))));
  }

  const fraction = $derived(samplerFraction(scale, shown));
  /** The bar and the handle move with transform (architecture 7, "WebKit that paints on the CPU"). */
  const snapped = $derived(Math.round(fraction * barWidth * metrics.dpr) / metrics.dpr);
</script>

<div class="row" class:moving={dragging} class:disabled role="presentation" data-test={test}>
  <span class="name">{name}</span>
  {#if toggle}
    <div class="control">
      <button
        class="m-plain switch"
        class:on={shown >= 0.5}
        role="switch"
        aria-checked={shown >= 0.5}
        aria-label={name}
        disabled={disabled}
        onclick={() => commit(shown >= 0.5 ? 0 : 1)}
        data-test="sampler-switch"><span></span></button
      >
    </div>
  {:else}
    <div
      class="slider"
      role="slider"
      aria-label={name}
      aria-valuemin={scale.min}
      aria-valuemax={scale.max}
      aria-valuenow={shown}
      aria-disabled={disabled || undefined}
      tabindex={disabled ? -1 : 0}
      data-test="sampler-slider"
      bind:this={bar}
      bind:clientWidth={barWidth}
      onpointerdown={ondown}
      {onkeydown}
    >
      <div class="track"></div>
      <div class="fill" style:transform="scaleX({barWidth > 0 ? snapped / barWidth : fraction})"></div>
      {#if dragging}<div class="knob ghost" style:left="{samplerFraction(scale, from) * 100}%"></div>{/if}
      <div class="knob" style:transform="translateX({snapped}px)"></div>
    </div>
  {/if}
  <span class="m-num m-hi value live"><span class="in" data-test="sampler-value">{text(shown)}</span></span>
</div>

<style>
  /* As ParamRow (the scene mixer): 8 left and right, gap 8, a line.row line below. */
  .row {
    height: var(--part-param-height);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-2);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    white-space: nowrap;
  }
  .row:hover {
    box-shadow: inset 0 0 0 var(--line-hair) var(--color-gray-8);
  }
  .row.disabled {
    color: var(--color-gray-7);
  }
  .row.disabled:hover {
    box-shadow: none;
  }
  .row.disabled .slider {
    cursor: default;
  }
  .row.disabled .knob {
    background: var(--color-gray-7);
  }
  .row.disabled .fill {
    background: var(--color-gray-6);
  }
  .row.disabled .value {
    color: var(--color-gray-7);
  }
  .row.moving {
    background: var(--color-gray-4);
    border-left: var(--line-mark) solid var(--color-accent-ink);
    padding-left: calc(var(--space-2) - var(--line-mark));
  }
  .name {
    width: var(--part-param-name);
    flex-shrink: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .slider,
  .control {
    flex: 1;
    min-width: 0;
  }
  .slider {
    position: relative;
    height: var(--part-param-knob-h);
    cursor: pointer;
    touch-action: none;
  }
  .track {
    position: absolute;
    left: 0;
    right: 0;
    top: calc(var(--part-param-knob-h) / 2);
    height: var(--line-hair);
    background: var(--color-gray-7);
  }
  .fill {
    position: absolute;
    left: 0;
    top: calc((var(--part-param-knob-h) - var(--mock-inspector-slider-fill)) / 2);
    width: 100%;
    height: var(--mock-inspector-slider-fill);
    background: var(--color-accent-ink);
    transform-origin: 0 50%;
  }
  .knob {
    position: absolute;
    left: 0;
    top: 0;
    width: var(--part-param-knob-w);
    height: var(--part-param-knob-h);
    margin-left: calc(var(--part-param-knob-w) / -2);
    background: var(--color-gray-10);
  }
  .knob.ghost {
    box-sizing: border-box;
    background: none;
    border: var(--line-hair) solid var(--color-gray-7);
  }
  .control {
    display: flex;
    align-items: center;
  }
  .switch {
    box-sizing: border-box;
    width: var(--part-param-switch);
    height: var(--part-param-switch);
    display: flex;
    align-items: center;
    justify-content: center;
    border: var(--line-hair) solid var(--color-gray-8);
  }
  .switch span {
    width: var(--part-param-step);
    height: var(--part-param-step);
  }
  .switch.on {
    border-color: var(--color-accent-ink);
  }
  .switch.on span {
    background: var(--color-accent-ink);
  }
  .value {
    width: var(--part-param-value);
    flex-shrink: 0;
    text-align: right;
  }
  .live {
    position: relative;
  }
  .live::before {
    content: "\200b";
  }
  .live > .in {
    position: absolute;
    inset: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
</style>
