<!-- A parameter row (spec 2 "Parameter row"; mock R6-Delay). From the left: name (104), control, value (68, right-aligned),
     the mark for writing automation (20×20). Three kinds of control: a smooth value = a horizontal bar; steps = ◂ ▸ and a row
     of 6×6 squares (「3 / 12」 from 6 steps); on/off = a 12×12 square mark.
     While dragging the bar, only the screen moves first; the sound follows SetParam { commit: false } (at most once a frame),
     and release sends commit: true as one step. The original position is a gray.7 border. Esc goes back and sends
     CancelMixPreview (cancelDrag in state/drag.svelte.ts). Choosing the row and pressing Enter, or pressing the value
     twice, gives the typing box (spec 3 (86-6); ValueField). Enter sends TypeParam.
     The mark on the right writes automation (AutoMark). While a band moves it, the value is the one on the line (`auto`,
     given by the screen; architecture 21-8).
     The same row moves a knob of a sound that comes with meloet (`knob`): SetSoundKnob in place of SetParam,
     and a value typed is sent with commit: true. A knob the sound does not use is shown disabled. -->
<script lang="ts">
  import { onMount, untrack } from "svelte";
  import type { Command } from "../../bridge";
  import { EFFECT_PARAMS, type EffectKind, type InsertRef } from "../../bridge/types";
  import { forgetHand, noteHand } from "../../state/handValue";
  import { term } from "../../parts/tipState.svelte";
  import { current, send } from "../../state/app.svelte";
  import { findTerm } from "../../text";
  import { metrics } from "../../state/metrics.svelte";
  import { holdPointer, onDragCancel } from "../../state/drag.svelte";
  import { fractionOf, keyStep, typedText, unitText, valueAt, valueText } from "../../model/params";
  import { paramUi, stopTyping } from "../../state/paramUi.svelte";
  import ValueField from "../../parts/ValueField.svelte";
  import { taken, type Taken } from "../../parts/taken";
  import AutoMark from "./AutoMark.svelte";
  import { knobSpec, knobText, typedKnob, type KnobRef } from "./knobRows";
  import { insertKnob, openLearnMenu } from "../input";

  interface Props {
    /** A parameter of an effect that comes with meloet in an insert slot… */
    insert?: InsertRef;
    effect?: EffectKind;
    /** …or a knob of a sound that comes with meloet. */
    knob?: KnobRef;
    /** Shown in gray, and nothing moves it. */
    disabled?: boolean;
    param: number;
    name: string;
    /** The value in the song. */
    value: number;
    selected: boolean;
    onselect: () => void;
    /** The mark on the right. */
    mark: { on: boolean; usable: boolean; add: () => void };
    /** The value the band moves (null if none). */
    auto?: number | null;
  }
  let { insert, effect: kind, knob, disabled = false, param, name, value, selected, onselect, mark, auto = null }: Props = $props();

  const spec = $derived(knob ? knobSpec(knob.knob) : EFFECT_PARAMS[kind!][param]!);
  const text = (v: number) => (knob ? knobText(v) : valueText(kind!, spec, v));
  /** What the row acts on. */
  type On = { knob: KnobRef } | { insert: InsertRef; effect: EffectKind; param: number };
  const target = (): On => (knob ? { knob } : { insert: insert!, effect: kind!, param });
  function command(on: On, v: number, commit: boolean): Command {
    return "knob" in on
      ? { type: "setSoundKnob", track: on.knob.track, instrument: on.knob.instrument, knob: on.knob.knob, value: v, commit }
      : { type: "setParam", ...on, value: v, commit };
  }
  /** What the drag in progress acts on, taken when it was pressed. */
  let press: Taken<On> | null = null;

  let bar = $state<HTMLElement>();
  let dragging = $state(false);
  /** The value being moved, or one sent and waiting for Rust's answer. */
  let held = $state<number | null>(null);
  const shown = $derived(held ?? auto ?? value);
  let from = $state(0);
  let previewed = false;
  let lastSent: number | null = null;
  let frame = 0;

  $effect(() => {
    void value;
    untrack(() => {
      if (!dragging) held = null;
    });
  });
  /** The rev that answers the last step sent; `held` goes once the state has reached it, even when `value` did not change. */
  let answer = $state.raw<{ rev: number | null } | null>(null);
  $effect(() => {
    const a = answer;
    if (!a || a.rev === null || current.rev < a.rev) return;
    untrack(() => {
      answer = null;
      if (!dragging) held = null;
    });
  });

  function set(on: On, v: number, commit: boolean): Promise<number | null> {
    const c = command(on, v, commit);
    if (commit) forgetHand(c);
    else noteHand(c);
    return send(c);
  }

  /** Sends one step and shows `v` until Rust's answer has come. */
  function commitStep(on: On, v: number): void {
    held = v;
    const mine = { rev: null as number | null };
    answer = mine;
    void set(on, v, true).then((rev) => {
      if (answer === mine) answer = { rev: rev ?? -Infinity };
    });
  }

  function at(ev: PointerEvent): number {
    const r = bar!.getBoundingClientRect();
    return r.width <= 0 ? shown : valueAt(spec, (ev.clientX - r.left) / r.width);
  }

  /** Let the current value be heard, at most once a frame. */
  function preview(): void {
    if (frame) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      if (!dragging || !press || held === null || held === lastSent) return;
      lastSent = held;
      previewed = true;
      set(press.at, held, false);
    });
  }

  function stopFrame(): void {
    if (frame) cancelAnimationFrame(frame);
    frame = 0;
  }

  let letGo: (() => void) | null = null;
  function ondown(ev: PointerEvent): void {
    if (ev.button !== 0 || !bar || disabled) return;
    ev.preventDefault();
    letGo = holdPointer(bar, ev, { move: onmove, end: (how, e) => (how === "up" && e ? onup(e) : cancel()) });
    press = taken(target);
    from = shown;
    answer = null;
    previewed = false;
    lastSent = null;
    dragging = true;
    held = at(ev);
    preview();
  }

  function onmove(ev: PointerEvent): void {
    if (!dragging) return;
    held = at(ev);
    preview();
  }

  function onup(ev: PointerEvent): void {
    if (!dragging || !press) return;
    if (!press.still()) {
      cancel();
      return;
    }
    const on = press.at;
    press = null;
    stopFrame();
    letGo?.();
    letGo = null;
    dragging = false;
    const v = at(ev);
    if (v === from && !previewed) {
      held = null;
      return;
    }
    commitStep(on, v);
  }

  function cancel(): boolean {
    if (!dragging) return false;
    stopFrame();
    letGo?.();
    letGo = null;
    dragging = false;
    held = null;
    if (press) forgetHand(command(press.at, 0, false));
    press = null;
    send({ type: "cancelMixPreview" });
    return true;
  }
  onMount(() => {
    const off = onDragCancel(cancel);
    return () => {
      off();
      cancel();
      stopFrame();
    };
  });

  function change(v: number): void {
    if (disabled || v === shown) return;
    commitStep(target(), v);
  }

  // Spec 4 "In the parameters: move the value / move it finely" (← →, Shift ← →). Each press is one step.
  function onkeydown(ev: KeyboardEvent): void {
    if (ev.key !== "ArrowLeft" && ev.key !== "ArrowRight") return;
    if (ev.ctrlKey || ev.metaKey || ev.altKey || ev.isComposing) return;
    ev.preventDefault();
    ev.stopPropagation();
    if (dragging || disabled) return;
    change(keyStep(spec, shown, ev.key === "ArrowRight" ? 1 : -1, ev.shiftKey));
  }

  const typing = $derived(paramUi.typing === param && spec.shape === "continuous" && !disabled);
  function startTyping(): void {
    if (spec.shape === "continuous" && !disabled) paramUi.typing = param;
  }
  function submit(typed: string): void {
    stopTyping();
    if (!knob) {
      send({ type: "typeParam", param: { kind: "builtin", insert: insert!, effect: kind!, param }, text: typed });
      return;
    }
    const v = typedKnob(typed);
    if (v !== null) set(target(), v, true);
  }

  const fraction = $derived(fractionOf(spec, shown));
  /** The bar and the handle move with transform (changing width or left runs the row layout; architecture 7, "WebKit that paints on the CPU"). */
  let barWidth = $state(0);
  /** Align the ends to screen pixels, the same as with width or left. */
  const snapped = $derived(Math.round(fraction * barWidth * metrics.dpr) / metrics.dpr);
  const step = $derived(Math.round(shown));
  const SQUARES_UP_TO = 5;
</script>

<div
  class="row"
  class:selected
  class:moving={dragging}
  class:disabled
  role="presentation"
  data-param={param}
  data-test="param-row"
  onpointerdown={() => disabled || onselect()}
  oncontextmenu={(e) =>
    openLearnMenu(e, disabled ? null : knob ? { kind: "instrument", track: knob.track, param } : current.state && insertKnob(current.state, insert!, param))}
>
  {#if findTerm(name)}
    <span class="name" use:term={name}>{name}</span>
  {:else}
    <span class="name">{name}</span>
  {/if}
  {#if typing}
    <ValueField initial={typedText(spec, shown)} label={name} unit={unitText(spec)} onsubmit={submit} oncancel={stopTyping} />
  {:else if spec.shape === "continuous"}
    <div
      class="slider"
      role="slider"
      aria-label={name}
      aria-valuemin={spec.min}
      aria-valuemax={spec.max}
      aria-valuenow={shown}
      aria-disabled={disabled || undefined}
      tabindex={disabled ? -1 : 0}
      data-test="param-slider"
      bind:this={bar}
      bind:clientWidth={barWidth}
      onpointerdown={ondown}
      {onkeydown}
    >
      <div class="track"></div>
      <div class="fill" style:transform="scaleX({barWidth > 0 ? snapped / barWidth : fraction})"></div>
      {#if dragging}<div class="knob ghost" style:left="{fractionOf(spec, from) * 100}%"></div>{/if}
      <div class="knob" style:transform="translateX({snapped}px)" data-test="param-knob"></div>
    </div>
  {:else if spec.shape === "steps"}
    <div class="control" role="slider" aria-label={name} aria-valuemin={0} aria-valuemax={spec.steps.length - 1} aria-valuenow={step} aria-valuetext={text(step)} tabindex="0" {onkeydown} data-test="param-steps">
      <button class="m-plain arrow m-lbl" tabindex="-1" aria-label={name} onclick={() => change(Math.max(0, step - 1))} data-test="param-prev"
        >◂</button
      >
      <div class="squares">
        {#if spec.steps.length <= SQUARES_UP_TO}
          {#each spec.steps as id, i (id)}
            <button class="m-plain square" class:on={i === step} tabindex="-1" aria-label={text(i)} onclick={() => change(i)}
            ></button>
          {/each}
        {:else}
          <span class="m-num m-lbl">{step + 1} / {spec.steps.length}</span>
        {/if}
      </div>
      <button
        class="m-plain arrow m-lbl"
        tabindex="-1"
        aria-label={name}
        onclick={() => change(Math.min(spec.steps.length - 1, step + 1))}
        data-test="param-next">▸</button
      >
    </div>
  {:else}
    <div class="control">
      <button
        class="m-plain switch"
        class:on={shown >= 0.5}
        role="switch"
        aria-checked={shown >= 0.5}
        aria-label={name}
        onclick={() => change(shown >= 0.5 ? 0 : 1)}
        data-test="param-switch"><span></span></button
      >
    </div>
  {/if}
  {#if !typing}
    <span class="m-num m-hi value live"
      ><span class="in" class:m-typable={spec.shape === "continuous" && !disabled} role="presentation" data-test="param-value" ondblclick={startTyping}>{text(shown)}</span></span
    >
  {/if}
  <AutoMark {...mark} />
</div>

<style>
  /* The scene mixer: rows have 8 left and right, gap 8, a line.row line below. */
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
  /* A knob the sound does not use: gray, and no hover. */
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
  /* Chosen or moving: background gray.4, an accent line.mark on the left. */
  .row.selected,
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
  .arrow {
    width: var(--part-param-switch);
    text-align: center;
  }
  .arrow:hover {
    color: var(--color-gray-10);
  }
  .squares {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--space-1);
  }
  .square {
    box-sizing: border-box;
    width: var(--part-param-step);
    height: var(--part-param-step);
    border: var(--line-hair) solid var(--color-gray-7);
  }
  .square.on {
    border: 0;
    background: var(--color-gray-10);
  }
  /* The 12×12 square mark. When on, the border and the 6×6 inside are accent (mock R6-Delay). */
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
  /* The text of a value moved by a band is in a box out of the flow, so a change does not lay out the row again (the same as .live in mixer/Strip.svelte). */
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
