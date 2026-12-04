<!-- The drawn view of the built-in EQ, above its rows in the params panel (spec 3;
     docs/architecture.md 27-17). The line (what the EQ does at each pitch) and a point for each band in use, over the sound that
     comes out of the EQ (the telemetry's `eqSpectrum`, while 「スペクトル」 is on), all on the one canvas of the region `eqGraph`.
     A point is dragged: left and right its 「高さ」, up and down its 「上げ下げ」 (a band that cuts only left and right). While it moves
     only the sound changes (SetEqBand with commit: false, at most once a frame); letting go is one step; Esc goes back
     (CancelMixPreview). The line and the point as the song has them stay under the moving ones in gray.7. The wheel over a peak's
     point (or over the view, for the chosen peak) changes its 「幅」, heard at once and one step 1 s after the last turn.
     A double click where there is no point puts the first of bands 5 to 8 not in use there; 「＋ 帯域」 puts it at its own place.
     The right-click menu of a point: 「帯域を外す」 for bands 5 to 8, the cut and its slope for the low and the high band.
     Above the view, what the chosen band is (an out-of-flow box: it changes every frame of a drag), or how to move a point.
     「スペクトル」 and 「＋ 帯域」 are in the row of 「プリセット ▾」 (EqButtons).
     The canvas shares its top and bottom with the track heads' meters, which change in the same frames while the song plays
     (`alignY`; it grows up over the rows above the view, transparent there; docs/architecture.md 27-17).
     The EQ of a frozen track (`locked`) is drawn as it is and takes no press, wheel or menu. -->
<script lang="ts">
  import { onMount, untrack } from "svelte";
  import type { Command, InsertRef, SelectedInsert } from "../../bridge";
  import { EFFECT_PARAMS } from "../../bridge/types";
  import { glRegion, glSlot } from "../../gl/slot";
  import { current, send } from "../../state/app.svelte";
  import { t, type TextKey } from "../../text";
  import { openContextMenu, type MenuEntry } from "../../parts/menu/contextMenuState.svelte";
  import { KEY_COMMIT_MS } from "../../parts/mixDrag";
  import { metrics } from "../../state/metrics.svelte";
  import { holdPointer, onDragCancel } from "../../state/drag.svelte";
  import { stripSlots } from "../../model/mix";
  import { taken, type Taken } from "../../parts/taken";
  import {
    EQ_AXIS,
    EQ_BAND_ROWS,
    axisText,
    bandAt,
    bandNear,
    bandOfRow,
    chosenText,
    cuts,
    dbAt,
    dragTo,
    freeBand,
    freqAt,
    inUse,
    wheelWidth,
    withBand,
    xOf,
    type EqBandAt,
  } from "../../model/eq";

  let { sel, locked = false }: { sel: SelectedInsert; locked?: boolean } = $props();

  const values = $derived(sel.values);
  const chosen = $derived(sel.row === null ? null : bandOfRow(sel.row));
  const rate = $derived(current.state!.audio.sampleRate ?? 48_000);

  /** For the marks under the view. */
  let width = $state(0);
  let graph = $state<HTMLElement>();

  /** A band being dragged, from where to where, of the EQ it was pressed on. */
  let drag = $state.raw<{ on: Taken<InsertRef>; band: number; from: EqBandAt; now: EqBandAt; moved: boolean } | null>(null);
  /** A peak's width being turned with the wheel, until it is made a step on the EQ it was turned on. */
  let turning = $state.raw<{ insert: InsertRef; band: number; now: EqBandAt } | null>(null);
  /** What was let go of, shown until Rust's answer has come. */
  let held = $state.raw<{ band: number; now: EqBandAt; rev: number | null } | null>(null);

  const moving = $derived(drag ?? turning ?? held);
  const shown = $derived(moving ? withBand(values, moving.band, moving.now) : values);
  const picture = $derived({ values: shown, before: drag?.moved ? values : null, chosen, rate });
  const chosenLine = $derived(
    chosen !== null && inUse(shown, chosen) ? chosenText(shown, chosen, moving?.band === chosen ? moving.now : undefined) : t("eq.hint"),
  );
  const reach = $derived(metrics.px("space.3"));

  $effect(() => {
    void values;
    const h = held;
    if (!h || h.rev === null || current.rev < h.rev) return;
    untrack(() => {
      if (held === h) held = null;
    });
  });

  function command(insert: InsertRef, band: number, at: EqBandAt, commit: boolean): Command {
    return { type: "setEqBand", insert, band, freq: at.freq, gain: at.gain, width: at.width, commit };
  }

  let frame = 0;
  let pending: Command | null = null;
  /** Only the newest value is heard, once a frame. */
  function preview(c: Command): void {
    pending = c;
    if (frame === 0)
      frame = requestAnimationFrame(() => {
        frame = 0;
        const p = pending;
        pending = null;
        if (p) void send(p);
      });
  }
  function stopPreview(): void {
    if (frame !== 0) cancelAnimationFrame(frame);
    frame = 0;
    pending = null;
  }

  function commit(insert: InsertRef, band: number, now: EqBandAt): void {
    stopPreview();
    const mine = { band, now, rev: null as number | null };
    held = mine;
    void send(command(insert, band, now, true)).then((rev) => {
      if (held === mine) held = { ...mine, rev: rev ?? -Infinity };
    });
  }

  /** Where the pointer is in the view, and the view's size, as laid out now. */
  function local(e: MouseEvent): { x: number; y: number; w: number; h: number } {
    const r = graph!.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top, w: r.width, h: r.height };
  }

  function choose(band: number): void {
    const freq = EQ_BAND_ROWS[band]!.freq;
    if (sel.row !== freq) void send({ type: "selectParam", param: freq });
  }

  let letGo: (() => void) | null = null;
  function ondown(e: PointerEvent): void {
    if (e.button !== 0 || !graph || locked) return;
    const { x, y, w, h } = local(e);
    const band = bandNear(values, x, y, w, h, reach);
    if (band === null) return;
    e.preventDefault();
    flushTurn();
    letGo = holdPointer(e.currentTarget as HTMLElement, e, { move: onmove, end: (how) => (how === "up" ? onup() : cancel()) });
    choose(band);
    const from = bandAt(values, band);
    drag = { on: taken(() => sel.insert), band, from, now: from, moved: false };
  }

  function onmove(e: PointerEvent): void {
    const d = drag;
    if (!d) return;
    const { x, y, w, h } = local(e);
    const to = dragTo(d.band, x, y, w, h, d.from);
    const now = cuts(values, d.band) ? { ...to, gain: d.from.gain } : to;
    if (now.freq === d.now.freq && now.gain === d.now.gain) return;
    drag = { ...d, now, moved: true };
    preview(command(d.on.at, d.band, now, false));
  }

  function onup(): void {
    const d = drag;
    if (!d) return;
    if (!d.on.still()) {
      cancel();
      return;
    }
    letGo?.();
    letGo = null;
    drag = null;
    if (d.moved) commit(d.on.at, d.band, d.now);
    else stopPreview();
  }

  function cancel(): boolean {
    const d = drag;
    if (!d) return false;
    stopPreview();
    letGo?.();
    letGo = null;
    drag = null;
    if (d.moved) void send({ type: "cancelMixPreview" });
    return true;
  }

  let turnTimer: ReturnType<typeof setTimeout> | null = null;
  /** The width turned so far is one step now. */
  function flushTurn(): void {
    if (turnTimer !== null) clearTimeout(turnTimer);
    turnTimer = null;
    const w = turning;
    if (!w) return;
    turning = null;
    commit(w.insert, w.band, w.now);
  }

  function onwheel(e: WheelEvent): void {
    if (drag || e.deltaY === 0 || locked) return;
    const { x, y, w, h } = local(e);
    const band = bandNear(values, x, y, w, h, reach) ?? chosen;
    if (band === null || !inUse(values, band) || EQ_BAND_ROWS[band]!.width === null) return;
    e.preventDefault();
    if (turning && (turning.band !== band || JSON.stringify(turning.insert) !== JSON.stringify(sel.insert))) flushTurn();
    const from = turning?.now ?? (held?.band === band ? held.now : bandAt(values, band));
    const now = { ...from, width: wheelWidth(from.width, e.deltaY < 0) };
    choose(band);
    turning = { insert: turning?.insert ?? sel.insert, band, now };
    preview(command(turning.insert, band, now, false));
    if (turnTimer !== null) clearTimeout(turnTimer);
    turnTimer = setTimeout(flushTurn, KEY_COMMIT_MS);
  }

  function ondblclick(e: MouseEvent): void {
    if (locked) return;
    const { x, y, w, h } = local(e);
    if (bandNear(values, x, y, w, h, reach) !== null || freeBand(values) === null) return;
    const gain = Math.round(Math.min(18, Math.max(-18, dbAt(y, h))) * 10) / 10;
    void send({ type: "addEqBand", insert: sel.insert, at: [Math.round(freqAt(x, w) * 10) / 10, gain] });
  }

  function oncontextmenu(e: MouseEvent): void {
    if (locked) return;
    const { x, y, w, h } = local(e);
    const band = bandNear(values, x, y, w, h, reach);
    if (band === null) return;
    e.preventDefault();
    choose(band);
    // The rows act on this EQ, as long as it is still in its slot.
    const insert = sel.insert;
    const there = taken(() => stripSlots(current.state!.song, insert.strip)?.[insert.slot]?.id);
    const rows = EQ_BAND_ROWS[band]!;
    const entries: MenuEntry[] = [];
    if (rows.on !== null) {
      entries.push({ kind: "row", label: "eq.removeBand", usable: true, run: () => void (there.still() && send({ type: "removeEqBand", insert, band })) });
    }
    if (rows.cut) {
      const cut = rows.cut;
      const set = (param: number, value: number) => () => void (there.still() && send({ type: "setParam", insert, effect: "eq4", param, value, commit: true }));
      const on = cuts(values, band);
      const cutId = EFFECT_PARAMS.eq4[cut.on]!.id;
      entries.push({ kind: "row", label: `param.eq4.${cutId}` as TextKey, checked: on, usable: true, run: set(cut.on, on ? 0 : 1) });
      entries.push({ kind: "separator" });
      const slope = Math.round(values[cut.slope] ?? EFFECT_PARAMS.eq4[cut.slope]!.default);
      EFFECT_PARAMS.eq4[cut.slope]!.steps.forEach((step, i) => {
        entries.push({ kind: "row", label: `param.eq4.step.${step}` as TextKey, checked: i === slope, usable: true, run: set(cut.slope, i) });
      });
    }
    openContextMenu(e.clientX, e.clientY, entries);
  }

  onMount(() => {
    const off = onDragCancel(cancel);
    return () => {
      off();
      cancel();
      flushTurn();
      stopPreview();
    };
  });
</script>

<div class="eq" data-test="eq-graph">
  <div class="head">
    <span class="chosen"><span class="in m-lbl" data-test="eq-chosen">{chosenLine}</span></span>
  </div>
  <div
    class="graph"
    role="img"
    aria-label={t("eq.graph")}
    bind:this={graph}
    bind:clientWidth={width}
    use:glRegion={"eqGraph"}
    use:glSlot={{ kind: "eq", picture, alignY: "trackMeters" }}
  >
    <div
      class="hit"
      role="presentation"
      class:grabbing={drag !== null}
      class:locked
      onpointerdown={ondown}
      {onwheel}
      {ondblclick}
      {oncontextmenu}
      data-test="eq-hit"
    ></div>
  </div>
  <div class="axis">
    {#each EQ_AXIS as freq (freq)}
      <span class="m-num m-lbl" style:transform="translateX({Math.round(xOf(freq, width))}px) translateX(-50%)">{axisText(freq)}</span>
    {/each}
  </div>
</div>

<style>
  .eq {
    flex-shrink: 0;
    border-bottom: var(--line-hair) solid var(--color-line-thin);
  }
  .head {
    height: var(--size-row);
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-3);
  }
  /* The text changes every frame of a drag: out of the flow, so the row is not laid out again. */
  .chosen {
    position: relative;
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    align-items: center;
  }
  /* Keeps the row's height and baseline while the text is out of the flow. */
  .chosen::after {
    content: "\200b";
  }
  .chosen > .in {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    display: flex;
    align-items: center;
    white-space: nowrap;
    overflow: hidden;
  }
  .graph {
    position: relative;
    height: calc(var(--size-lane-vel) * 2);
  }
  .hit {
    position: absolute;
    inset: 0;
    cursor: crosshair;
  }
  .hit.grabbing {
    cursor: grabbing;
  }
  .hit.locked {
    cursor: default;
  }
  .axis {
    position: relative;
    height: var(--size-row-s);
    overflow: hidden;
  }
  .axis > span {
    position: absolute;
    left: 0;
    top: 0;
    line-height: var(--size-row-s);
    white-space: nowrap;
  }
</style>
