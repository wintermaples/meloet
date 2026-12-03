<!-- The onset marks of the clip of the panel 「選んだクリップ」 while 「ワープ」 is on (docs/architecture.md 27-6).
     The WebGL side draws the lines (paintAudioFrame in Arrange, with markRects in warp.ts). Here the pressed line is found from
     the geometry, as the fade handles are (no HTML per mark); only the line under the pointer has HTML (for the cursor shape).
     Dragging a line sideways moves that onset: during the drag only the screen moves first and writes the markers to
     audioDrag.now (the waveform reads them in the same frame); release sends one moveWarpMarker (one drag is one step).
     Near a line of the grid of 「頭を拍に寄せる」 the onset sticks to it. The start position is a gray.7 line.
     Esc cancels first in the key order (cancelDrag in state/drag.svelte.ts). -->
<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import type { ClipView, TrackView, WarpView } from "../../bridge";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import { mapOf } from "../../time/bars";
  import { clipBox, xToTick, type LaneDims, type View } from "../../geom/lanes";
  import { metrics } from "../../state/metrics.svelte";
  import { dragReading, holdPointer, onDragCancel, type HoldEnd } from "../../state/drag.svelte";
  import { positionText } from "../../time/position";
  import { audioDrag } from "./audioDrag.svelte";
  import { waveArea } from "./audioClipGeom";
  import { clipFrameAt } from "../../model/follow";
  import { besideOnset, clipOnsetMarks, magnet, markAt, timingOf, warpMoved, warpedTickOf, type Marker } from "./warp";
  import { warpUi } from "../../state/warpUi.svelte";

  let { view, dims, tracks, busy }: { view: View; dims: LaneDims; tracks: readonly TrackView[]; busy: boolean } = $props();

  interface Drag {
    clip: ClipView;
    take: number;
    onset: number;
    before: number;
    after: number;
    /** The markers when the drag began. */
    from: readonly Marker[];
    pointer: number;
    letGo: () => void;
    /** Offset between the pressed point and the line. */
    grab: number;
    downX: number;
    originX: number;
    /** The markers now, and the tick the onset sounds at with them. null: not moved yet. */
    now: { markers: Marker[]; tick: number } | null;
  }

  let root = $state<HTMLElement>();
  let drag = $state.raw<Drag | null>(null);
  /** After release, keep audioDrag.now until the answering state arrives (so it does not flicker). */
  let pendingRev = $state<number | null>(null);
  let hover = $state<number | null>(null);

  const handle = $derived(metrics.px("part.audioclip.handle"));
  const still = () => metrics.px("space.1");
  const map = $derived(mapOf(current.state!.timeline));

  $effect(() => {
    if (pendingRev !== null && current.rev >= pendingRev) {
      untrack(() => {
        pendingRev = null;
        if (!drag) audioDrag.now = null;
      });
    }
  });

  /** The clip whose onsets are shown, its row and the onsets. */
  const target = $derived.by((): { clip: ClipView; row: number; warp: WarpView } | null => {
    const sel = current.state!.params.selected;
    if (sel?.kind !== "clip" || sel.warp?.state !== "ready") return null;
    for (let row = 0; row < tracks.length; row++) {
      const clip = tracks[row]!.clips.find((c) => c.id === sel.clip);
      if (clip?.audio && clip.takeId === sel.warp.take) return { clip, row, warp: sel.warp };
    }
    return null;
  });

  const area = $derived(target ? waveArea(dims, clipBox(view, dims, target.row, target.clip.start, target.clip.end)) : null);

  const markers = $derived.by((): readonly Marker[] => {
    const now = audioDrag.now;
    return target ? (now?.clip === target.clip.id && now.warp ? now.warp : target.clip.audio!.warp) : [];
  });

  const marks = $derived(target ? clipOnsetMarks(map, view, target.clip, target.warp.onsets, markers, warpUi.grid) : []);

  function point(e: PointerEvent): { x: number; y: number } {
    const r = root!.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  }

  /** The mark under (x, y): inside the wave, below the strip of the fade handles. */
  function hit(p: { x: number; y: number }) {
    if (!area || p.y < area.top + handle || p.y >= area.bottom || p.x < area.x0 || p.x > area.x1) return null;
    return markAt(marks, p.x, handle / 2);
  }

  function release(d: Drag): void {
    d.letGo();
    drag = null;
    dragReading.text = null;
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

  /** Over things above the marks (the take switch tag), a press does not count. */
  const over = (e: Event) => e.target instanceof Element && e.target.closest("[data-over-clips]") !== null;
  const mine = (e: PointerEvent) => drag !== null && e.pointerId === drag.pointer;

  function lanesDown(e: PointerEvent): void {
    // One press starts one drag: a press another listener of the clip area took comes here marked, and one taken here goes no further.
    if (e.defaultPrevented || e.button !== 0 || busy || drag || over(e) || !target || !root) return;
    const p = point(e);
    const mark = hit(p);
    if (!mark) return;
    const audio = target.clip.audio!;
    const beside = besideOnset(target.warp.onsets, mark.onset, audio.firstFrame, audio.frames);
    if (!beside) return;
    e.stopImmediatePropagation();
    e.preventDefault();
    const letGo = holdPointer(e.currentTarget as HTMLElement, e, { move: dragMove, end });
    hover = mark.onset;
    drag = {
      clip: target.clip,
      take: target.warp.take,
      onset: mark.onset,
      ...beside,
      from: audio.warp,
      pointer: e.pointerId,
      letGo,
      grab: p.x - mark.x,
      downX: p.x,
      originX: mark.x,
      now: null,
    };
  }

  function lanesMove(e: PointerEvent): void {
    if (drag) {
      if (mine(e)) e.stopPropagation();
      return;
    }
    if (e.buttons !== 0) return;
    const mark = busy || over(e) || !root ? null : hit(point(e));
    if ((mark?.onset ?? null) !== hover) hover = mark?.onset ?? null;
  }

  function dragMove(e: PointerEvent): void {
    const d = drag;
    if (!d) return;
    const p = point(e);
    if (d.now === null && Math.abs(p.x - d.downX) < still()) return;
    const timing = timingOf(d.clip);
    const wanted = magnet(map, xToTick(view, p.x - d.grab), warpUi.grid, handle / view.pxPerTick);
    const at = Math.max(0, Math.round(clipFrameAt(map, timing.source, timing, wanted)));
    const moved = warpMoved(d.from, { src: d.onset, at, before: d.before, after: d.after });
    if (!moved) return;
    const tick = warpedTickOf(map, timing.source, timing, moved, d.onset);
    drag = { ...d, now: { markers: moved, tick } };
    audioDrag.now = { clip: d.clip.id, warp: moved };
    dragReading.text = t("msg.warpDragging", { clip: d.clip.name, position: positionText(Math.max(0, Math.round(tick)), map), cancelKey: t("key.esc") });
  }

  function dragUp(): void {
    const d = drag;
    if (!d) return;
    release(d);
    const now = d.now;
    const was = d.from.find((m) => m.src === d.onset)?.at;
    const is = now?.markers.find((m) => m.src === d.onset)?.at;
    if (!now || (was !== undefined && was === is)) {
      audioDrag.now = null;
      return;
    }
    pendingRev = Infinity;
    void send({ type: "moveWarpMarker", clip: d.clip.id, take: d.take, onset: d.onset, tick: now.tick }).then((rev) => (pendingRev = rev ?? -Infinity));
  }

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

  onMount(() => {
    const lanes = root!.parentElement!;
    const leave = () => {
      if (!drag) hover = null;
    };
    const on = <K extends keyof HTMLElementEventMap>(type: K, f: (e: HTMLElementEventMap[K]) => void) => {
      lanes.addEventListener(type, f, { capture: true });
      return () => lanes.removeEventListener(type, f, { capture: true });
    };
    const off = [on("pointerdown", lanesDown), on("pointermove", lanesMove), on("pointerup", lanesEnd), on("pointercancel", lanesEnd)];
    lanes.addEventListener("pointerleave", leave);
    return () => {
      off.forEach((f) => f());
      lanes.removeEventListener("pointerleave", leave);
    };
  });

  /** The line under the pointer (during a drag, the dragged one). Only this one has HTML. */
  const grip = $derived.by(() => {
    const onset = drag?.onset ?? hover;
    if (onset === null || !area) return null;
    const mark = marks.find((m) => m.onset === onset);
    return mark ? { x: mark.x, top: area.top + handle, height: Math.max(0, area.bottom - area.top - handle) } : null;
  });

  const origin = $derived(drag?.now && area ? { x: drag.originX, top: area.top, height: area.bottom - area.top } : null);
</script>

<div class="host" class:busy bind:this={root}>
  {#if origin}
    <div class="origin" data-test="warp-origin" style:left="{Math.round(origin.x)}px" style:top="{origin.top}px" style:height="{origin.height}px"></div>
  {/if}
  {#if grip}
    <div class="grip" data-test="warp-grip" style:left="{grip.x - handle / 2}px" style:width="{handle}px" style:top="{grip.top}px" style:height="{grip.height}px"></div>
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
    pointer-events: auto;
    cursor: ew-resize;
  }
  .host.busy .grip {
    pointer-events: none;
  }
  /* Where the drag began (gray.7, as every start position). */
  .origin {
    position: absolute;
    width: var(--line-hair);
    background: var(--color-gray-7);
  }
</style>
