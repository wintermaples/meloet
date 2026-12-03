<!-- The small window of 「効果 ▾」 in the input meter (spec 3): 「リバーブ」 0–100 % and 「明るさ」 −6.0–+6.0 dB, each the bar of a
     parameter row (spec 2), and the line 「録音には入りません。聞こえる声だけにかかります」. Neither is a step. A bar jumps to the press and moves while
     held: only the sound changes (SetMonitorEffects commit: false, at most once a frame), the release keeps it (commit: true); the setting
     is a gray.7 frame meanwhile, and Esc puts the sound back. ← → move it by 1 % or 0.1 dB; a double click on the number types it. -->
<script lang="ts">
  import { onMount, untrack } from "svelte";
  import type { MonitorEffects } from "../../bridge";
  import { send } from "../../state/app.svelte";
  import { t, type TextKey } from "../../text";
  import { metrics } from "../../state/metrics.svelte";
  import ValueField from "../../parts/ValueField.svelte";
  import { holdPointer, onDragCancel } from "../../state/drag.svelte";
  import { MONITOR_FX_KEYS, fxAt, fxFrac, fxStep, fxText, parseFx, withFx, type MonitorFxKey } from "./monitorFx";

  interface Props {
    track: number;
    /** What the song keeps. */
    effects: MonitorEffects;
    label: string;
  }
  let { track, effects, label }: Props = $props();

  const NAME: Record<MonitorFxKey, TextKey> = { reverb: "meter.monitorFxReverb", brightnessDb: "meter.monitorFxBrightness" };
  const UNIT: Record<MonitorFxKey, string> = { reverb: "%", brightnessDb: "dB" };

  /** The key being dragged. */
  let dragging = $state<MonitorFxKey | null>(null);
  /** Values being moved, or sent and waiting for Rust's answer. */
  let held = $state<Partial<MonitorEffects>>({});
  let from = $state(0);
  let previewed = false;
  let lastSent: number | null = null;
  let frame = 0;
  let letGo: (() => void) | null = null;
  let bars: Partial<Record<MonitorFxKey, HTMLElement>> = {};
  let widths = $state<Record<MonitorFxKey, number>>({ reverb: 0, brightnessDb: 0 });

  const shown = (key: MonitorFxKey): number => held[key] ?? effects[key];
  const both = (): MonitorEffects => ({ reverb: shown("reverb"), brightnessDb: shown("brightnessDb") });

  $effect(() => {
    void [effects.reverb, effects.brightnessDb];
    untrack(() => {
      if (dragging === null) held = {};
    });
  });

  function sendFx(key: MonitorFxKey, value: number, commit: boolean): void {
    send({ type: "setMonitorEffects", track, effects: withFx(both(), key, value), commit });
  }

  function at(key: MonitorFxKey, ev: PointerEvent): number {
    const r = bars[key]!.getBoundingClientRect();
    return r.width <= 0 ? shown(key) : fxAt(key, (ev.clientX - r.left) / r.width);
  }

  /** Let the value be heard, at most once a frame. */
  function preview(): void {
    if (frame) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      const key = dragging;
      const value = key === null ? undefined : held[key];
      if (key === null || value === undefined || value === lastSent) return;
      lastSent = value;
      previewed = true;
      sendFx(key, value, false);
    });
  }

  function stopFrame(): void {
    if (frame) cancelAnimationFrame(frame);
    frame = 0;
  }

  function ondown(key: MonitorFxKey, ev: PointerEvent): void {
    if (ev.button !== 0 || !bars[key]) return;
    ev.preventDefault();
    letGo = holdPointer(bars[key]!, ev, { move: (e) => onmove(key, e), end: (how, e) => (how === "up" && e ? onup(key, e) : cancel()) });
    from = effects[key];
    previewed = false;
    lastSent = null;
    dragging = key;
    held = { ...held, [key]: at(key, ev) };
    preview();
  }

  function onmove(key: MonitorFxKey, ev: PointerEvent): void {
    if (dragging !== key) return;
    held = { ...held, [key]: at(key, ev) };
    preview();
  }

  function onup(key: MonitorFxKey, ev: PointerEvent): void {
    if (dragging !== key) return;
    stopFrame();
    letGo?.();
    letGo = null;
    dragging = null;
    const v = at(key, ev);
    if (v === from && !previewed) {
      held = {};
      return;
    }
    held = { ...held, [key]: v };
    sendFx(key, v, true);
  }

  function cancel(): boolean {
    const key = dragging;
    if (key === null) return false;
    stopFrame();
    letGo?.();
    letGo = null;
    dragging = null;
    held = {};
    if (previewed) sendFx(key, from, true);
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

  /** The window is in body, where Svelte hears its keys on document: the document's key handler (commands/keydown.ts) is the next listener there. */
  function keepKey(ev: KeyboardEvent): void {
    ev.preventDefault();
    ev.stopImmediatePropagation();
  }

  function onkeydown(key: MonitorFxKey, ev: KeyboardEvent): void {
    if (ev.key !== "ArrowLeft" && ev.key !== "ArrowRight") return;
    if (ev.ctrlKey || ev.metaKey || ev.altKey || ev.isComposing) return;
    keepKey(ev);
    if (dragging !== null) return;
    const v = fxStep(key, shown(key), ev.key === "ArrowRight" ? 1 : -1);
    if (v === shown(key)) return;
    held = { ...held, [key]: v };
    sendFx(key, v, true);
  }

  let typing = $state<MonitorFxKey | null>(null);
  function startTyping(key: MonitorFxKey): void {
    if (dragging === null) typing = key;
  }
  /** Text that cannot be read keeps the box open. */
  function submit(key: MonitorFxKey, text: string): void {
    const v = parseFx(key, text);
    if (v === undefined) return;
    typing = null;
    if (v === effects[key]) return;
    held = { ...held, [key]: v };
    sendFx(key, v, true);
  }

  /** The fill and the handle move with transform (changing width or left runs a layout); ends on screen pixels. */
  const snapped = (key: MonitorFxKey): number => Math.round(fxFrac(key, shown(key)) * widths[key] * metrics.dpr) / metrics.dpr;

  function bind(node: HTMLElement, key: MonitorFxKey): { destroy(): void } {
    bars[key] = node;
    const observer = new ResizeObserver(() => (widths = { ...widths, [key]: node.clientWidth }));
    observer.observe(node);
    widths = { ...widths, [key]: node.clientWidth };
    return { destroy: () => observer.disconnect() };
  }

  // Inside the window when it would go outside (as the lists do).
  let box = $state<HTMLElement>();
  let shift = $state({ x: 0, y: 0 });
  function keepInside(): void {
    if (!box) return;
    const r = box.getBoundingClientRect();
    const left = r.left - shift.x;
    const top = r.top - shift.y;
    const x = Math.max(-left, Math.min(0, window.innerWidth - (left + r.width)));
    const y = Math.max(-top, Math.min(0, window.innerHeight - (top + r.height)));
    if (x !== shift.x || y !== shift.y) shift = { x, y };
  }
  // The opener moves the window to body first (moving it loses focus).
  onMount(() => {
    queueMicrotask(() => {
      keepInside();
      box?.querySelector<HTMLElement>('[role="slider"]')?.focus();
    });
    const onResize = () => requestAnimationFrame(keepInside);
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  });
</script>

<div
  class="window"
  role="dialog"
  tabindex="-1"
  aria-label={label}
  style:transform={shift.x || shift.y ? `translate(${shift.x}px, ${shift.y}px)` : null}
  bind:this={box}
  data-test="monitor-fx-window"
>
  {#each MONITOR_FX_KEYS as key (key)}
    {@const fraction = fxFrac(key, shown(key))}
    <div class="row" class:moving={dragging === key}>
      <span class="m-lbl name">{t(NAME[key])}</span>
      <div
        class="slider"
        role="slider"
        aria-label={t(NAME[key])}
        aria-valuemin={fxAt(key, 0)}
        aria-valuemax={fxAt(key, 1)}
        aria-valuenow={shown(key)}
        aria-valuetext={fxText(key, shown(key))}
        tabindex="0"
        data-test="monitor-fx-{key}"
        use:bind={key}
        onpointerdown={(ev) => ondown(key, ev)}
        onkeydown={(ev) => onkeydown(key, ev)}
      >
        <div class="track"></div>
        <div class="fill" style:transform="scaleX({widths[key] > 0 ? snapped(key) / widths[key] : fraction})"></div>
        {#if dragging === key}<div class="knob ghost" style:left="{fxFrac(key, from) * 100}%" data-test="monitor-fx-from"></div>{/if}
        <div
          class="knob"
          style:transform="translateX({widths[key] > 0 ? snapped(key) : 0}px)"
          style:left={widths[key] > 0 ? null : `${fraction * 100}%`}
        ></div>
      </div>
      {#if typing === key}
        <span class="value"
          ><ValueField
            initial={String(shown(key))}
            label={t(NAME[key])}
            unit={UNIT[key]}
            onsubmit={(text) => submit(key, text)}
            oncancel={() => (typing = null)}
          /></span
        >
      {:else}
        <span class="m-num m-hi value m-typable" role="presentation" data-test="monitor-fx-{key}-value" ondblclick={() => startTyping(key)}
          >{fxText(key, shown(key))}</span
        >
      {/if}
    </div>
  {/each}
  <div class="row">
    <span class="m-lbl" data-test="monitor-fx-note">{t("meter.monitorFxNote")}</span>
  </div>
</div>

<style>
  .window {
    min-width: var(--part-list-width);
    width: max-content;
    display: flex;
    flex-direction: column;
    background: var(--color-gray-3);
    border: var(--line-hair) solid var(--color-gray-8);
    outline: none;
  }
  /* Rows like a small toolbar: label on the left, the bar and its value on the right (the metronome window's rows). */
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
  .name {
    width: var(--part-param-name);
    flex-shrink: 0;
    margin-right: var(--space-2);
  }
  .row.moving {
    background: var(--color-gray-4);
  }
  /* The bar of a parameter row (spec 2 "Parameter row"): line gray.7, fill gray.9, a 6×12 gray.10 handle. */
  .slider {
    flex: 1;
    min-width: var(--part-param-control);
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
    background: none;
    border: var(--line-hair) solid var(--color-gray-7);
  }
  .value {
    width: var(--part-param-value);
    flex-shrink: 0;
    text-align: right;
  }
</style>
