<!-- The time side of the arrange's 「テンポ ・ 拍子の変更」 row (spec 3 (Y17, 18-C), mock F6-Tempo, Opt6-Tempo, F6-AutoRec).
     Folded: the tempo and time signature where the play line is. Open: time signature flags in the upper row; in the lower row, the tempo staircase line, points and ramps.
     Lines and points are WebGL (one canvas of the arrange's arrangeLanes region; no new region), text and flags are HTML.
     While dragging, only the screen moves first, and one intent is sent on release. Esc cancels. -->
<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import type { Command, TimelineRef, TimelineView } from "../../bridge";
  import { glSlot } from "../../gl/slot";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import type { TempoMap } from "../../time/tempoMap";
  import { tickToX, type View } from "../../geom/lanes";
  import { tempoText } from "../../model/format";
  import { openContextMenu, type MenuEntry } from "../../parts/menu/contextMenuState.svelte";
  import { metrics } from "../../state/metrics.svelte";
  import { dragReading, holdPointer, onDragCancel } from "../../state/drag.svelte";
  import { meterFieldOf, meterText, positionText, stepMeter, stepTempo, type Meter } from "../../time/position";
  import { readMeter, readTempo, type ClampNote } from "../../model/valueClamp";
  import * as T from "../../geom/tempoGeom";
  import { pickTimeline } from "../../state/pick";
  import ValueInput from "./ValueInput.svelte";

  interface Props {
    view: View;
    map: TempoMap;
    timeline: TimelineView;
    /** Shown when folded: the tempo and time signature where the play line is. */
    now: string;
    /** While recording or during count-in: only chooses (the core accepts only that). */
    busy: boolean;
  }
  let { view, map, timeline, now, busy }: Props = $props();

  const laneH = $derived(metrics.px("size.lane"));
  const dims: T.BandDims = $derived({ hair: metrics.px("line.hair"), point: metrics.px("part.cc.point") });
  const still = () => metrics.px("space.1");

  const points = $derived(T.tempoPoints(timeline));
  const scale = $derived(T.tempoScale(points, laneH, metrics.px("space.3"), metrics.scale / 100));
  const flagList = $derived(T.flags(timeline, map));
  const selected = $derived(timeline.selected);

  // ---- Tempo points ----

  let pointDrag = $state<T.PointDrag | null>(null);
  /** The look kept after release until core's answer (so the point does not jump back for a moment): only while the point it names (its tick) still has its old tempo. */
  let pointPending = $state.raw<{ drag: T.PointDrag; rev: number | null } | null>(null);
  const pointKept = $derived.by(() => {
    const d = pointPending?.drag;
    return d && points.some((p) => p.tick === d.tick && p.bpm === d.fromBpm) ? d : null;
  });
  $effect(() => {
    const p = pointPending;
    if (p && (!pointKept || (p.rev !== null && current.rev >= p.rev))) pointPending = null;
  });
  const pointShown = $derived(pointDrag ?? pointKept);
  let hovered = $state(-1);
  const shownPoints = $derived(T.draggedPoints(points, pointShown));
  const isSelected = (ref: TimelineRef) => T.sameRef(selected, ref);
  const rects = $derived(
    T.tempoRects(
      view,
      shownPoints,
      scale,
      dims,
      (p, i) => ({
        selected: pointShown?.moved ? p.tick === pointShown.toTick : isSelected({ kind: "tempoPoint", tick: p.tick }),
        hovered: i === hovered,
      }),
      pointShown?.moved ? { tick: pointShown.tick, bpm: pointShown.fromBpm } : null,
    ),
  );
  const labels = $derived(T.tempoLabels(view, shownPoints, scale, dims.point, dims));
  const ramps = $derived(T.rampSpans(view, shownPoints));

  let lane = $state<HTMLElement>();
  let meterRow = $state<HTMLElement>();
  let band = $state<HTMLElement>();
  const at = (e: MouseEvent, el: HTMLElement | undefined) => {
    const r = el!.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };
  const pointUnder = (p: { x: number; y: number }) => T.pointAt(view, points, scale, p.x, p.y, dims.point);

  /** The reading in place (position). */
  let reading = $state<{ text: string; x: number; y: number } | null>(null);
  function readAt(e: PointerEvent, tick: number): void {
    const r = band!.getBoundingClientRect();
    reading = { text: positionText(tick, map), x: e.clientX - r.left, y: e.clientY - r.top };
    dragReading.text = reading.text;
  }
  function unread(): void {
    if (reading) dragReading.text = null;
    reading = null;
  }
  let readingW = $state(0);
  let readingH = $state(0);
  const readingBox = $derived.by(() => {
    if (!reading) return null;
    const off = metrics.px("part.reading.offset");
    return { left: reading.x - off - readingW, top: reading.y - off - readingH };
  });

  function laneDown(e: PointerEvent): void {
    if (e.button !== 0) return;
    const p = at(e, lane);
    const i = pointUnder(p);
    if (i < 0) {
      if (selected) send({ type: "selectTimeline", target: null });
      return;
    }
    const pt = points[i]!;
    pickTimeline();
    if (!isSelected({ kind: "tempoPoint", tick: pt.tick })) send({ type: "selectTimeline", target: { kind: "tempoPoint", tick: pt.tick } });
    if (busy) return;
    pointPending = null;
    pointDrag = { tick: pt.tick, fromBpm: pt.bpm, toTick: pt.tick, bpm: pt.bpm, downX: p.x, downY: p.y, moved: false };
    letGo?.();
    letGo = holdPointer(lane!, e, { move: laneMove, end: (how) => (how === "up" ? laneUp() : cancel()) });
  }
  /** Lets go of the pointer a point or flag drag holds; meanwhile the lane's own moves are not hovers. */
  let letGo: (() => void) | null = null;
  function laneMove(e: PointerEvent): void {
    const p = at(e, lane);
    const d = pointDrag;
    if (!d) {
      hovered = pointUnder(p);
      return;
    }
    const next = T.dragPoint(d, view, scale, map, p.x, p.y, still());
    if (next !== d) {
      pointDrag = next;
      readAt(e, next.toTick);
    }
  }
  function laneUp(): void {
    letGo?.();
    letGo = null;
    const d = pointDrag;
    pointDrag = null;
    unread();
    if (!d?.moved || (d.toTick === d.tick && d.bpm === d.fromBpm)) return;
    // The point was moved or changed meanwhile (undo, the AI link): its old tempo is not put back.
    if (!points.some((p) => p.tick === d.tick && p.bpm === d.fromBpm)) return;
    const made = { drag: d, rev: null as number | null };
    pointPending = made;
    void send({ type: "moveTempoPoint", tick: d.tick, toTick: d.toTick, bpm: d.bpm }).then((rev) => {
      if (pointPending === made) pointPending = { ...made, rev: rev ?? -Infinity };
    });
  }
  function laneLeave(): void {
    if (!pointDrag) hovered = -1;
  }

  /** Pressing twice: on a point, type its value; elsewhere, add a point at the start of that beat. */
  let editing = $state<{ kind: "tempo"; tick: number } | { kind: "meter"; bar: number } | null>(null);
  function laneDouble(e: MouseEvent): void {
    if (busy) return;
    const p = at(e, lane);
    const i = pointUnder(p);
    if (i >= 0) {
      editing = { kind: "tempo", tick: points[i]!.tick };
      return;
    }
    const add = T.addAt(view, map, p.x, "tempo") as { tick: number; bpm: number };
    send({ type: "addTempoPoint", tick: add.tick, bpm: add.bpm });
  }

  function laneMenu(e: MouseEvent): void {
    e.preventDefault();
    if (pointDrag) return;
    const i = pointUnder(at(e, lane));
    if (i < 0) return;
    const pt = points[i]!;
    const target: TimelineRef = { kind: "tempoPoint", tick: pt.tick };
    pickTimeline();
    if (!isSelected(target)) send({ type: "selectTimeline", target });
    const entries: MenuEntry[] = [
      {
        kind: "row",
        label: "menu.tempoRamp",
        usable: !busy,
        checked: pt.ramp,
        // The point as it is when the row is pressed.
        run: () => {
          const now = points.find((p) => p.tick === pt.tick);
          if (now) send({ type: "setTempoRamp", tick: now.tick, on: !now.ramp });
        },
      },
      { kind: "separator" },
      { kind: "row", label: "menu.delete", op: "menu.delete", key: t("key.delete"), usable: !busy && pt.tick !== 0, run: () => send({ type: "deleteTimeline", target }) },
    ];
    openContextMenu(e.clientX, e.clientY, entries);
  }

  // ---- Time signature flags ----

  let flagDrag = $state<T.FlagDrag | null>(null);
  /** The look kept after release until core's answer: only while the flag it names (its bar) is still there. */
  let flagPending = $state.raw<{ drag: T.FlagDrag; rev: number | null } | null>(null);
  const flagKept = $derived.by(() => {
    const d = flagPending?.drag;
    return d && flagList.some((f) => f.bar === d.bar) ? d : null;
  });
  $effect(() => {
    const p = flagPending;
    if (p && (!flagKept || (p.rev !== null && current.rev >= p.rev))) flagPending = null;
  });
  const flagShown = $derived(flagDrag ?? flagKept);
  function flagDown(e: PointerEvent, f: T.Flag): void {
    if (e.button !== 0) return;
    e.stopPropagation();
    const ref: TimelineRef = { kind: "meterChange", bar: f.bar };
    pickTimeline();
    if (!isSelected(ref)) send({ type: "selectTimeline", target: ref });
    if (busy) return;
    flagPending = null;
    flagDrag = { bar: f.bar, toBar: f.bar, downX: at(e, meterRow).x, moved: false };
    letGo?.();
    letGo = holdPointer(meterRow!, e, { move: rowMove, end: (how) => (how === "up" ? rowUp() : cancel()) });
  }
  function rowDown(e: PointerEvent): void {
    if (e.button === 0 && selected) send({ type: "selectTimeline", target: null });
  }
  function rowMove(e: PointerEvent): void {
    const d = flagDrag;
    if (!d) return;
    const next = T.dragFlag(d, view, map, at(e, meterRow).x, still());
    if (next !== d) {
      flagDrag = next;
      if (next.moved) readAt(e, map.tickOfBar(next.toBar));
    }
  }
  function rowUp(): void {
    letGo?.();
    letGo = null;
    const d = flagDrag;
    flagDrag = null;
    unread();
    if (!d?.moved || d.toBar === d.bar) return;
    const made = { drag: d, rev: null as number | null };
    flagPending = made;
    void send({ type: "moveMeterChange", bar: d.bar, toBar: d.toBar }).then((rev) => {
      if (flagPending === made) flagPending = { ...made, rev: rev ?? -Infinity };
    });
  }
  function rowDouble(e: MouseEvent): void {
    if (busy) return;
    const add = T.addAt(view, map, at(e, meterRow).x, "meter") as { bar: number; num: number; den: number };
    send({ type: "addMeterChange", bar: add.bar, num: add.num, den: add.den });
  }
  function flagMenu(e: MouseEvent, f: T.Flag): void {
    e.preventDefault();
    e.stopPropagation();
    if (flagDrag) return;
    const target: TimelineRef = { kind: "meterChange", bar: f.bar };
    pickTimeline();
    if (!isSelected(target)) send({ type: "selectTimeline", target });
    // spec 3 (92-17). The flag at the start of the song has no 「消す」 (92-2).
    const entries: MenuEntry[] = [{ kind: "row", label: "menu.typeMeter", usable: !busy, run: () => (editing = { kind: "meter", bar: f.bar }) }];
    if (f.bar !== 0) entries.push({ kind: "separator" }, { kind: "row", label: "menu.delete", op: "menu.delete", key: t("key.delete"), usable: !busy, run: () => send({ type: "deleteTimeline", target }) });
    openContextMenu(e.clientX, e.clientY, entries);
  }

  /** Where flags are drawn: while dragging, the moved flag at the start of its bar, with a gray.7 border at the original place. */
  const flagsShown = $derived.by(() => {
    const d = flagShown?.moved ? flagShown : null;
    return flagList
      .filter((f) => !d || d.bar === 0 || f.bar !== d.toBar || f.bar === d.bar)
      .map((f) => {
        const tick = d && f.bar === d.bar ? map.tickOfBar(d.toBar) : f.tick;
        return { ...f, x: tickToX(view, tick), moving: d !== null && f.bar === d.bar };
      })
      .filter((f) => f.x > -view.width && f.x < view.width);
  });
  const flagFrom = $derived(flagShown?.moved && flagShown.bar !== 0 ? tickToX(view, map.tickOfBar(flagShown.bar)) : null);
  let movingFlagW = $state(0);

  // ---- Typing ----

  function commitClamped(command: Command, clamp: ClampNote | null): void {
    send(command);
    if (clamp) send({ type: "clampValue", ...clamp });
  }
  const editPoint = $derived.by(() => {
    const e = editing;
    return e?.kind === "tempo" ? (points.find((p) => p.tick === e.tick) ?? null) : null;
  });
  const editFlag = $derived.by(() => {
    const e = editing;
    return e?.kind === "meter" ? (flagList.find((f) => f.bar === e.bar) ?? null) : null;
  });
  function closeEdit(): void {
    editing = null;
  }

  // ---- Cancel ----

  function cancel(): boolean {
    letGo?.();
    letGo = null;
    if (!pointDrag && !flagDrag) return false;
    pointDrag = null;
    flagDrag = null;
    unread();
    return true;
  }
  onMount(() => onDragCancel(cancel));
  onDestroy(() => {
    letGo?.();
    unread();
  });
</script>

<div class="band" class:open={timeline.open} bind:this={band} data-test="tempo-band">
  {#if timeline.open}
    <div
      class="meter-row"
      role="presentation"
      bind:this={meterRow}
      onpointerdown={rowDown}
      ondblclick={rowDouble}
      oncontextmenu={(e) => e.preventDefault()}
      data-test="meter-row"
    >
      {#if flagFrom !== null}
        <div class="flag-from" style:left="{flagFrom}px" style:width="{movingFlagW}px"></div>
      {/if}
      {#each flagsShown as f (f.bar)}
        {#if f.moving}
          <span
            class="m-num flag selected"
            role="presentation"
            style:left="{f.x}px"
            bind:clientWidth={movingFlagW}
            data-test="meter-flag">{f.num}/{f.den}</span
          >
        {:else}
          <span
            class="m-num flag"
            class:selected={isSelected({ kind: "meterChange", bar: f.bar })}
            class:m-typable={!busy}
            role="presentation"
            style:left="{f.x}px"
            onpointerdown={(e) => flagDown(e, f)}
            ondblclick={(e) => {
              e.stopPropagation();
              if (!busy) editing = { kind: "meter", bar: f.bar };
            }}
            oncontextmenu={(e) => flagMenu(e, f)}
            data-test="meter-flag">{f.num}/{f.den}</span
          >
        {/if}
      {/each}
      {#if editFlag}
        <div class="edit" style:left="{tickToX(view, editFlag.tick)}px">
          <ValueInput
            value={meterText(editFlag)}
            parse={readMeter}
            step={(r, d) => meterText(stepMeter(r.value, d))}
            commit={(r: { value: Meter; clamp: ClampNote | null }) =>
              commitClamped({ type: "setMeterChange", bar: editFlag.bar, num: r.value.num, den: r.value.den }, r.clamp)}
            reject={(draft) => {
              const field = meterFieldOf(draft);
              send({ type: "rejectValue", field, kept: String(field === "meterNum" ? editFlag.num : editFlag.den), range: null });
            }}
            close={closeEdit}
            label={t("transport.timeSignature")}
            chars={5}
            test="meter-flag-field"
          />
        </div>
      {/if}
    </div>
    <div
      class="tempo-row"
      role="presentation"
      bind:this={lane}
      use:glSlot={{ kind: "rects", rects }}
      onpointerdown={laneDown}
      onpointermove={(e) => letGo === null && laneMove(e)}
      onpointerleave={laneLeave}
      ondblclick={laneDouble}
      oncontextmenu={laneMenu}
      data-test="tempo-row"
    >
      {#each ramps as r (r.tick)}
        <span class="ramp m-lbl" style:left="{(r.x0 + r.x1) / 2}px">{t("timeline.ramp")}</span>
      {/each}
      {#each labels as l (l.tick)}
        {@const on = pointShown?.moved ? l.tick === pointShown.toTick : isSelected({ kind: "tempoPoint", tick: l.tick })}
        <span
          class="m-num value"
          class:selected={on}
          class:m-typable={!busy}
          role="presentation"
          style:left="{l.x}px"
          style:top="{l.y}px"
          data-test="tempo-value"
          ondblclick={(e) => {
            e.stopPropagation();
            if (!busy) editing = { kind: "tempo", tick: l.tick };
          }}>{tempoText(l.bpm)}</span
        >
      {/each}
      {#if editPoint}
        <div class="edit" style:left="{tickToX(view, editPoint.tick) + dims.point}px" style:top="{T.bpmToY(scale, editPoint.bpm)}px">
          <ValueInput
            value={tempoText(editPoint.bpm)}
            parse={readTempo}
            step={(r, d) => tempoText(stepTempo(r.value, d))}
            commit={(r: { value: number; clamp: ClampNote | null }) =>
              commitClamped({ type: "moveTempoPoint", tick: editPoint.tick, toTick: editPoint.tick, bpm: r.value }, r.clamp)}
            reject={() => send({ type: "rejectValue", field: "tempo", kept: tempoText(editPoint.bpm), range: null })}
            close={closeEdit}
            label={t("transport.tempo")}
            chars={6}
            test="tempo-point-field"
          />
        </div>
      {/if}
    </div>
  {:else}
    <span class="m-num m-lbl now" data-test="tempo-now">{now}</span>
  {/if}
  {#if readingBox && reading}
    <div class="m-num reading" style:left="{readingBox.left}px" style:top="{readingBox.top}px" bind:clientWidth={readingW} bind:clientHeight={readingH} data-test="tempo-reading">
      {reading.text}
    </div>
  {/if}
</div>

<style>
  .band {
    position: relative;
    flex-shrink: 0;
    height: var(--size-row);
    background: var(--color-gray-3);
    border-bottom: var(--line-hair) solid var(--color-line-thin);
    touch-action: none;
  }
  /* The open band (folded 24, open 72 = time signature row size.row + tempo row size.lane. The background in mock F6-Tempo is gray.2). */
  .band.open {
    height: auto;
    background: var(--color-gray-2);
  }
  .meter-row {
    position: relative;
    height: var(--size-row);
    border-bottom: var(--line-hair) solid var(--color-line-thin);
    box-sizing: border-box;
  }
  .tempo-row {
    position: relative;
    height: var(--size-lane);
  }
  .now {
    position: absolute;
    top: var(--space-1);
    margin-left: var(--space-1);
  }
  .flag {
    position: absolute;
    z-index: 1;
    top: var(--space-1);
    padding-left: var(--space-1);
    border-left: var(--line-mark) solid var(--color-gray-9);
    color: var(--color-gray-10);
    white-space: nowrap;
    cursor: default;
  }
  .flag.selected {
    border-left-color: var(--color-accent-ink);
    background: var(--color-gray-4);
  }
  .flag-from {
    position: absolute;
    z-index: 1;
    top: var(--space-1);
    height: var(--text-s-line-height);
    box-sizing: border-box;
    border: var(--line-hair) solid var(--color-gray-7);
    pointer-events: none;
  }
  .value {
    position: absolute;
    z-index: 1;
    color: var(--color-gray-10);
    white-space: nowrap;
  }
  .value.selected {
    color: var(--color-accent-ink);
  }
  .ramp {
    position: absolute;
    z-index: 1;
    top: var(--line-mark);
    transform: translateX(-50%);
    pointer-events: none;
  }
  .edit {
    position: absolute;
    z-index: 5;
    top: 0;
  }
  .reading {
    position: absolute;
    z-index: 10;
    height: var(--part-reading-height);
    padding: 0 var(--part-reading-pad-x);
    display: flex;
    align-items: center;
    background: var(--color-gray-0);
    border: var(--line-hair) solid var(--color-gray-8);
    color: var(--color-gray-10);
    white-space: nowrap;
    pointer-events: none;
  }
</style>
