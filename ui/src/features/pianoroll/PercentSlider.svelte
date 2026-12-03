<!-- A "smoothly moving value" from 0 to 100 % (spec 2 "Parameter row": a horizontal bar, line gray.7, fill gray.9, a 6×12 gray.10 knob; the fill thickness is from the scene pianoRoll) and
     the value on the right (「75 %」). It jumps to the pressed place and moves sideways while held. While moving only the screen moves, and onchange is called once on release (only when the value changed).
     After release, it stays shown at the released place until Rust's value (value) changes (so it does not flicker).
     Reached with Tab; ← → move by 10, Shift ← → by 1 (spec 4 "In the parameters: move the value / move it finely"). onchange on each press.
     Esc while dragging goes back to before moving (onDragCancel in state/drag.svelte.ts). -->
<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { t } from "../../text";
  import { holdPointer, onDragCancel } from "../../state/drag.svelte";
  import ValueField from "../../parts/ValueField.svelte";
  import { readScaled } from "../../model/valueClamp";

  interface Props {
    value: number;
    label: string;
    test: string;
    onchange: (value: number) => void;
    /** Started or stopped moving (for the row's "moving" look). */
    onmoving?: (moving: boolean) => void;
    /** 「使えない」: shown, not moved or typed. */
    disabled?: boolean;
  }
  let { value, label, test, onchange, onmoving, disabled = false }: Props = $props();

  /** One step of ← → (finer with Shift). */
  const KEY_STEP = 10;
  const FINE_STEP = 1;

  let bar = $state<HTMLElement>();
  let dragging = $state(false);
  $effect(() => onmoving?.(dragging));
  /** The value being moved, or a released value waiting for Rust's answer. */
  let held = $state<number | null>(null);
  const shown = $derived(held ?? value);
  /** Where the knob was when the drag started (the gray.7 frame). */
  let from = $state(0);

  $effect(() => {
    void value;
    untrack(() => {
      if (!dragging) held = null;
    });
  });

  function at(ev: PointerEvent): number {
    const r = bar!.getBoundingClientRect();
    if (r.width <= 0) return value;
    return Math.round(Math.min(1, Math.max(0, (ev.clientX - r.left) / r.width)) * 100);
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
    if (ev.ctrlKey || ev.metaKey || ev.altKey || ev.isComposing || disabled) return;
    // Not passed on to ← → that move notes (the document's key handler).
    ev.preventDefault();
    ev.stopPropagation();
    if (dragging) return;
    const step = (ev.shiftKey ? FINE_STEP : KEY_STEP) * (ev.key === "ArrowRight" ? 1 : -1);
    const v = Math.min(100, Math.max(0, shown + step));
    if (v === shown) return;
    held = v;
    onchange(v);
  }

  let typing = $state(false);
  /** Typed text: a whole number, "%" may follow. Out of range goes to the nearest end. Text that cannot be read keeps the field open. */
  function submit(text: string): void {
    const raw = readScaled(text.replace(/\s*[%％]\s*$/, ""), 0);
    if (raw === null) return;
    typing = false;
    const v = Math.min(100, Math.max(0, raw));
    if (v === value) return;
    held = v;
    onchange(v);
  }

  function onup(ev: PointerEvent): void {
    if (!dragging) return;
    letGo?.();
    letGo = null;
    dragging = false;
    const v = at(ev);
    if (v === value) {
      held = null;
      return;
    }
    held = v;
    onchange(v);
  }
</script>

<div
  class="slider"
  class:disabled
  role="slider"
  aria-disabled={disabled || undefined}
  aria-label={label}
  aria-valuemin={0}
  aria-valuemax={100}
  aria-valuenow={shown}
  tabindex={disabled ? -1 : 0}
  data-test={test}
  bind:this={bar}
  onpointerdown={ondown}
  {onkeydown}
>
  <div class="track"></div>
  <div class="fill" style:width="{shown}%"></div>
  {#if dragging}<div class="knob ghost" style:left="{from}%"></div>{/if}
  <div class="knob" style:left="{shown}%"></div>
</div>
{#if typing}
  <span class="value"><ValueField initial={String(shown)} {label} onsubmit={submit} oncancel={() => (typing = false)} /></span>
{:else}
  <span
    class="m-num m-hi value"
    class:m-typable={!dragging && !disabled}
    class:off={disabled}
    role="presentation"
    data-test="{test}-value"
    ondblclick={() => (typing = !dragging && !disabled)}
    >{t("inspector.percent", { value: shown })}</span
  >
{/if}

<style>
  /* The value field width is from the scene pianoRoll (40, right-aligned). */
  .value {
    width: var(--mock-inspector-slider-value);
    flex-shrink: 0;
    text-align: right;
  }
  /* 「使えない」 (spec 2 "Parameter row": text gray.7; the fader's disabled face is gray.7). */
  .value.off {
    color: var(--color-gray-7);
  }
  .slider.disabled {
    cursor: default;
  }
  .slider.disabled .fill,
  .slider.disabled .knob {
    background: var(--color-gray-7);
  }
  .slider {
    flex: 1;
    min-width: 0;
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
    height: var(--mock-inspector-slider-fill);
    background: var(--color-accent-ink);
  }
  .knob {
    position: absolute;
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
</style>
