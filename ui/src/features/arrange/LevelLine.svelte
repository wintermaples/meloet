<!-- The volume line inside the chosen vocal clips (docs/architecture.md 27-16; spec 3).
     The WebGL side draws the line and the 6×6 squares of its points (paintAudioFrame in Arrange, with levelRects in level.ts);
     here what was pressed is found from the geometry, as the fade handles are (no HTML per point). Only the point or the place
     of the line under the pointer has HTML (for the cursor shape, and the accent frame of a hovered point).
     - A point: drag it (up and down for its gain, sideways for its place between its neighbours); press it twice to take it
       away. During the drag only the screen moves first and writes the line to audioDrag.now (the small live slot draws the
       clip in the same frame, with the line as it was in gray.7); release sends one moveLevelPoint (one drag is one step).
     - The line of a clip that has points: dragged up and down it is the clip's volume, as the plain gain line is
       (AudioClipHandles.svelte, which leaves such a clip to this part); press it twice for 0.0 dB.
     - Alt and a press on the line (also on the plain gain line of a clip with no points): a point there, on the line.
     Esc cancels first in the key order (cancelDrag in state/drag.svelte.ts). -->
<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import type { ClipView, LevelPointView, TrackView } from "../../bridge";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import { clipBox, rowHeight, rowTop, xToTick, type LaneDims, type View } from "../../geom/lanes";
  import { dbNumber, signedDb } from "../../model/format";
  import { metrics } from "../../state/metrics.svelte";
  import { dragReading, holdPointer, onDragCancel, type HoldEnd } from "../../state/drag.svelte";
  import { audioDrag } from "./audioDrag.svelte";
  import { gainAtY, gainLineY, waveArea, type WaveArea } from "./audioClipGeom";
  import { hasLevel, levelMarks, levelPointAt, movedLine, onLevelLine, pointOnLine, shownLevel, type LevelMark } from "./level";

  let { view, dims, tracks, selected, busy }: { view: View; dims: LaneDims; tracks: readonly TrackView[]; selected: ReadonlySet<number>; busy: boolean } = $props();

  interface Base {
    clip: ClipView;
    row: number;
    pointer: number;
    letGo: () => void;
    downX: number;
    downY: number;
    moved: boolean;
  }
  interface PointDrag extends Base {
    kind: "point";
    index: number;
    from: readonly LevelPointView[];
    /** Offset between the pressed place and the point. */
    grabX: number;
    grabY: number;
    now: LevelPointView[] | null;
  }
  interface GainDrag extends Base {
    kind: "gain";
    grab: number;
    from: number;
    value: number;
    /** Moving several gain lines together (two or more vocal clips chosen): their clip ids. null for one. */
    group: number[] | null;
  }

  let root = $state<HTMLElement>();
  let drag = $state.raw<PointDrag | GainDrag | null>(null);
  /** After release, keep audioDrag.now until the answering state arrives (so it does not flicker). */
  let pendingRev = $state<number | null>(null);
  /** What is under the pointer: a point (its square) or a place of the line. */
  let hover = $state.raw<{ kind: "point"; x: number; y: number } | { kind: "line"; x: number; y: number } | null>(null);
  /** The reading in place (top left of the cursor) while dragging: 「+2.5 dB」, or the clip's volume. */
  let reading = $state.raw<{ text: string; x: number; y: number } | null>(null);
  let readingW = $state(0);
  let readingH = $state(0);

  const handle = $derived(metrics.px("part.audioclip.handle"));
  const still = () => metrics.px("space.1");

  $effect(() => {
    if (pendingRev !== null && current.rev >= pendingRev) {
      untrack(() => {
        pendingRev = null;
        if (!drag) audioDrag.now = null;
      });
    }
  });

  interface Part {
    clip: ClipView;
    row: number;
    area: WaveArea;
  }

  /** The chosen vocal clips in view (in track order), with the area of their wave. */
  function chosen(): Part[] {
    const out: Part[] = [];
    tracks.forEach((track, row) => {
      for (const clip of track.clips) {
        if (!selected.has(clip.id) || clip.audio === null || clip.audio.state === "missing") continue;
        const box = clipBox(view, dims, row, clip.start, clip.end);
        if (box.x1 < 0 || box.x0 > view.width) continue;
        out.push({ clip, row, area: waveArea(dims, box) });
      }
    });
    return out;
  }

  type Hit = (Part & { kind: "point"; mark: LevelMark }) | (Part & { kind: "line" }) | null;

  /** What is at (x, y): a point first, then the line; the plain gain line counts only with `plain`. */
  function hitAt(p: { x: number; y: number }, plain: boolean): Hit {
    const grab = handle / 2;
    const parts = chosen();
    for (let i = parts.length - 1; i >= 0; i--) {
      const part = parts[i]!;
      const top = rowTop(dims, part.row);
      if (p.y < top || p.y >= top + rowHeight(dims, part.row)) continue;
      const now = audioDrag.now;
      if (hasLevel(part.clip, now)) {
        const marks = levelMarks(view, part.area, part.clip, now, 2 * handle);
        const at = levelPointAt(marks, p.x, p.y, grab);
        if (at >= 0) return { ...part, kind: "point", mark: marks.find((m) => m.index === at)! };
        if (onLevelLine(view, part.area, part.clip, now, p.x, p.y, grab)) return { ...part, kind: "line" };
      } else if (plain && p.x >= part.area.x0 && p.x < part.area.x1) {
        const y = gainLineY(part.area, shownLevel(part.clip, now).gainDb);
        if (Math.abs(p.y - y) <= grab) return { ...part, kind: "line" };
      }
    }
    return null;
  }

  function point(e: PointerEvent | MouseEvent): { x: number; y: number } {
    const r = root!.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  }

  /** The chosen vocal clips (in track order), for a group of gain lines. */
  const chosenVocal = () => tracks.flatMap((track) => track.clips.filter((c) => c.audio !== null && selected.has(c.id)).map((c) => c.id));

  /** Over things above the line (the take switch tag), a press does not count. */
  const over = (e: Event) => e.target instanceof Element && e.target.closest("[data-over-clips]") !== null;
  const mine = (e: PointerEvent) => drag !== null && e.pointerId === drag.pointer;

  function lanesDown(e: PointerEvent): void {
    // One press starts one drag: a press another listener of the clip area took comes here marked, and one taken here goes no further.
    if (e.defaultPrevented || e.button !== 0 || busy || drag || over(e) || !root) return;
    const p = point(e);
    const hit = hitAt(p, e.altKey);
    if (!hit) return;
    e.stopImmediatePropagation();
    e.preventDefault();
    if (hit.kind === "line" && e.altKey) {
      const at = pointOnLine(view, hit.clip, p.x);
      void send({ type: "addLevelPoint", clip: hit.clip.id, tick: at.tick, db: at.db });
      return;
    }
    const letGo = holdPointer(e.currentTarget as HTMLElement, e, { move: dragMove, end });
    const base = { clip: hit.clip, row: hit.row, pointer: e.pointerId, letGo, downX: p.x, downY: p.y, moved: false };
    if (hit.kind === "point") {
      drag = { ...base, kind: "point", index: hit.mark.index, from: hit.clip.audio!.level, grabX: p.x - hit.mark.x, grabY: p.y - hit.mark.y, now: null };
      return;
    }
    const gainDb = hit.clip.audio!.gainDb;
    const vocal = chosenVocal();
    const group = vocal.length >= 2 && vocal.includes(hit.clip.id) ? vocal : null;
    drag = { ...base, kind: "gain", grab: p.y - gainLineY(hit.area, gainDb), from: gainDb, value: gainDb, group };
  }

  /** The dB to shift several lines by (steps of 0.01, the clip gain precision). */
  const shiftOf = (from: number, to: number) => Math.round((to - from) * 100) / 100;

  function lanesMove(e: PointerEvent): void {
    if (drag) {
      if (mine(e)) e.stopPropagation();
      return;
    }
    if (e.buttons !== 0 || !root) return;
    const p = point(e);
    const hit = busy || over(e) ? null : hitAt(p, false);
    hover = hit === null ? null : hit.kind === "point" ? { kind: "point", x: hit.mark.x, y: hit.mark.y } : { kind: "line", x: p.x, y: p.y };
  }

  function dragMove(e: PointerEvent): void {
    const d = drag;
    if (!d) return;
    const p = point(e);
    if (!d.moved && Math.hypot(p.x - d.downX, p.y - d.downY) < still()) return;
    const area = waveArea(dims, clipBox(view, dims, d.row, d.clip.start, d.clip.end));
    if (d.kind === "point") {
      const tick = xToTick(view, p.x - d.grabX) - d.clip.start;
      const now = movedLine(d.from, d.index, tick, p.y - d.grabY, area, d.clip.audio!.gainDb, d.clip.end - d.clip.start);
      drag = { ...d, moved: true, now };
      audioDrag.now = { clip: d.clip.id, level: now };
      const value = t("common.db", { value: signedDb(now[d.index]!.db) });
      dragReading.text = t("msg.levelPointDragging", { clip: d.clip.name, value, cancelKey: t("key.esc") });
      reading = { text: value, ...p };
      return;
    }
    const value = gainAtY(area, p.y - d.grab);
    drag = { ...d, moved: true, value };
    audioDrag.now = d.group ? { clip: d.clip.id, gainDb: value, shift: { clips: d.group.filter((id) => id !== d.clip.id), byDb: shiftOf(d.from, value) } } : { clip: d.clip.id, gainDb: value };
    const text = t("common.db", { value: dbNumber(value) });
    dragReading.text = t("msg.clipGainDragging", { clip: d.clip.name, value: text, cancelKey: t("key.esc") });
    reading = { text, ...p };
  }

  function release(d: PointDrag | GainDrag): void {
    d.letGo();
    drag = null;
    dragReading.text = null;
    reading = null;
  }

  function dragUp(): void {
    const d = drag;
    if (!d) return;
    release(d);
    let sent: Promise<number | null> | null = null;
    if (d.kind === "point" && d.now) {
      const was = d.from[d.index]!;
      const is = d.now[d.index]!;
      if (was.tick !== is.tick || was.db !== is.db) sent = send({ type: "moveLevelPoint", clip: d.clip.id, from: was.tick, tick: is.tick, db: is.db });
    } else if (d.kind === "gain" && d.moved && d.value !== d.from) {
      sent = d.group
        ? send({ type: "shiftClipGains", clips: d.group, byDb: shiftOf(d.from, d.value) })
        : send({ type: "setClipField", clip: d.clip.id, field: "gainDb", value: d.value });
    }
    if (!sent) {
      audioDrag.now = null;
      return;
    }
    pendingRev = Infinity;
    void sent.then((rev) => (pendingRev = rev ?? -Infinity));
  }

  function cancel(): boolean {
    const d = drag;
    if (!d) return false;
    release(d);
    audioDrag.now = null;
    return true;
  }
  onMount(() => onDragCancel(cancel));
  onDestroy(cancel);

  /** The event that ended the drag: the clip area does not get it either. */
  let endedBy: Event | null = null;
  function end(how: HoldEnd, e: PointerEvent | null): void {
    endedBy = e;
    if (how === "up") dragUp();
    else cancel();
  }
  function lanesEnd(e: PointerEvent): void {
    if (e === endedBy) e.stopPropagation();
  }

  /** Twice on a point: it goes. Twice on the line of a clip with points: its volume is 0.0 dB, as the plain line's. */
  function lanesDouble(e: MouseEvent): void {
    if (busy || over(e) || !root) return;
    const hit = hitAt(point(e), false);
    if (!hit) return;
    e.stopPropagation();
    if (hit.kind === "point") void send({ type: "deleteLevelPoint", clip: hit.clip.id, tick: hit.mark.tick });
    else if (hit.clip.audio!.gainDb !== 0) void send({ type: "setClipField", clip: hit.clip.id, field: "gainDb", value: 0 });
  }

  onMount(() => {
    const lanes = root!.parentElement!;
    const leave = () => {
      if (!drag) hover = null;
    };
    const on = <K extends keyof HTMLElementEventMap>(type: K, f: (e: HTMLElementEventMap[K]) => void) => {
      lanes.addEventListener(type, f, { capture: true });
      return () => lanes.removeEventListener(type, f, { capture: true });
    };
    const off = [on("pointerdown", lanesDown), on("pointermove", lanesMove), on("pointerup", lanesEnd), on("pointercancel", lanesEnd), on("dblclick", lanesDouble)];
    lanes.addEventListener("pointerleave", leave);
    return () => {
      off.forEach((f) => f());
      lanes.removeEventListener("pointerleave", leave);
    };
  });

  const hair = $derived(metrics.px("line.hair"));
  const readingAt = $derived.by(() => {
    if (!reading) return null;
    const off = metrics.px("part.reading.offset");
    return { left: Math.max(0, reading.x - off - readingW), top: Math.max(0, reading.y - off - readingH) };
  });
</script>

<div class="host" class:busy bind:this={root}>
  {#if hover && !drag}
    {@const size = hover.kind === "point" ? handle + 2 * hair : handle}
    <div
      class="grip"
      class:point={hover.kind === "point"}
      data-test="level-grip"
      style:left="{hover.x - size / 2}px"
      style:top="{hover.y - size / 2}px"
      style:width="{size}px"
      style:height="{size}px"
    ></div>
  {/if}
  {#if reading && readingAt}
    <div
      class="m-num reading"
      style:left="{readingAt.left}px"
      style:top="{readingAt.top}px"
      bind:clientWidth={readingW}
      bind:clientHeight={readingH}
      data-test="level-reading"
    >
      {reading.text}
    </div>
  {/if}
</div>

<style>
  .host {
    position: absolute;
    inset: 0;
    z-index: 4;
    pointer-events: none;
  }
  .grip {
    position: absolute;
    box-sizing: border-box;
    pointer-events: auto;
    cursor: ns-resize;
  }
  /* A point under the pointer: a line.hair accent frame around its square, as an automation point. */
  .grip.point {
    cursor: move;
    border: var(--line-hair) solid var(--color-accent-ink);
  }
  .host.busy .grip {
    pointer-events: none;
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
