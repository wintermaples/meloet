<!-- The arrange (mock Main, F-ArrangeRec, F-Takes, F-Empty). When shrunk, the overview (the upper band of the scene pianoRoll).
     Bar lines, clips and overview lines are WebGL. Names, tags and the playhead line are HTML. children are things laid over the arrange (output choice, hints).
     While playing, the lines and the tip of the recording clip move on every frame of the WebGL side (everyGlFrame).
     A clip drag (mock R3-Arrange) leaves the original place on the big face with a gray.7 border and draws the moving clips in a small slot (recordingClip;
     there is no drag while recording, so it is never used at the same time as the tip of a recording clip). A plain move only moves the box with transform.
     Any number of selected clips move together.
     The repeat handle draws the frames of the copies in the same small slot; 「くり返す…」 opens a box of digits at the end of the clips. -->
<script lang="ts">
  import { onDestroy, onMount, tick as nextTick, untrack, type Snippet } from "svelte";
  import {
    clockOffsetUs,
    REPEAT_COUNT_DEFAULT,
    REPEAT_COUNT_MAX,
    type ClipView,
    type LaneView,
    type LiveNote,
    type RecordingView,
    type TakeNotes,
    type TrackView,
    type VocalRecordingView,
  } from "../../bridge";
  import { WAVE } from "../../gl/dims";
  import { everyGlFrame, glRegion, glSlot, type GlRect, type GlSlot, type GlWave } from "../../gl/slot";
  import { audioShapeOf, fadeHandleBox, handleRects, waveArea } from "./audioClipGeom";
  import { alsoKeysClips } from "../../parts/keysIn";
  import { closeRepeatBox, openRepeatBox, repeatBox } from "../../state/repeatBox.svelte";
  import { reveal } from "../../state/reveal.svelte";
  import { clipMarks, NO_MARKS } from "../../model/clipFields";
  import { SAMPLER_LAYOUTS } from "../../model/sampler";
  import { audioDrag, type AudioDragValue } from "./audioDrag.svelte";
  import * as W from "./wave";
  import { liveNotesBook, songWaveBook } from "./clipData.svelte";
  import { takeNotesBook, type ClipTake } from "../../state/takeBook.svelte";
  import { WriteLine, AutoLane, LaneOverlay, type LaneOverlayData } from "../automation";
  import { platformOf } from "../../commands/chords";
  import HScrollbar from "../../parts/HScrollbar.svelte";
  import { TrackHeads } from "../tracks";
  import VScrollbar from "../../parts/VScrollbar.svelte";
  import { term } from "../../parts/tipState.svelte";
  import { aiPointMenuRow } from "../ai";
  import type { BoxAt } from "../../parts/place";
  import { openContextMenu, type MenuEntry, type MenuRow } from "../../parts/menu/contextMenuState.svelte";
  import { joinable, overdubClipName, pasteable, repeatCountOf, splitTick } from "../../model/clipEdits";
  import { bounceable } from "./bounce";
  import { clipEdit, renameCommand, startClipRename, stopClipRename } from "../../state/clipName.svelte";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import * as CD from "./arrangeDrag";
  import * as G from "./arrangeGeom";
  import * as Ruler from "../../geom/ruler";
  import * as Lanes from "../../geom/lanes";
  import * as TimeBars from "../../time/bars";
  import { gridText, tempoText, termParts, textParts } from "../../model/format";
  import { metrics } from "../../state/metrics.svelte";
  import { shownRows } from "../../shell/panes.svelte";
  import { arrangeView, DEFAULT_ARRANGE_BAR, prView, scrollToTick, visibleTicks, zoomArrangeBy } from "../../state/view.svelte";
  import { dragReading, holdPointer, onDragCancel, pointerHeld } from "../../state/drag.svelte";
  import { shownTick, ticksPerBar, ticksPerBeat } from "../../time/position";
  import { eachLine, mapOf, nearestBarTick, nearestBeatTick, snapToStep } from "../../time/bars";
  import type { GridLine } from "../../gl/slot";
  import { ChordsRow, SectionOrderBox, SectionsRow, openSectionOrder, sectionOrder, LyricsRow, MarkerRow, PunchRange, TempoBand } from "../timeline";
  import { changeCount, summaries } from "../../geom/tempoGeom";
  import { pickClips } from "../../state/pick";
  import { arrangeRows, showsAddRow } from "../../geom/lanes";
  import { masterOwner, type LaneOwner } from "../../model/lanes";
  import FadeBox from "./FadeBox.svelte";
  import { folderClipRects, folderLayout } from "../../geom/folders";
  import { bandHeight, CompBand } from "../takes";
  import { compable } from "../../model/comp";
  import ClashStrip from "./ClashStrip.svelte";
  import { closeComp, compBand, openComp, openCompOf } from "../../state/compState.svelte";
  import AudioClipHandles from "./AudioClipHandles.svelte";
  import WarpMarks from "./WarpMarks.svelte";
  import LevelLine from "./LevelLine.svelte";
  import { levelRects } from "./level";
  import { clipOnsetMarks, markRects } from "./warp";
  import { warpUi } from "../../state/warpUi.svelte";
  import AudioClipNotes from "./AudioClipNotes.svelte";
  import DropFrame from "./DropFrame.svelte";
  import { byKey, MANY_TRACKS, runsKept, spanAt, spansHeight, spansMeeting, type Run } from "../../model/manyTracks";

  let { children }: { children?: Snippet } = $props();

  const song = $derived(current.state!.song);
  const timeline = $derived(current.state!.timeline);
  const transport = $derived(current.state!.transport);
  /** The clip the take switch tag points to (the last pressed clip). */
  const selected = $derived(current.state!.arrange.selectedClip);
  /** All selected clips (spec 2 "Selected clip": accent border and top edge). */
  const selectedSet = $derived(new Set(current.state!.arrange.selectedClips));
  const layout = $derived(current.state!.workspace.layout);
  /** The section lane is there while the song has a section. */
  const sectionsLane = $derived(timeline.sections.boxes.length > 0);
  /** Whether keys go to the arrange (always the arrange when the piano roll is not open). */
  const keysHere = $derived(prView.focus === "arrange" || !layout.lower.some((l) => l.band === "pianoRoll"));
  const height = $derived(metrics.scaled(shownRows(layout).arrange));

  let timeWidth = $state(0);
  let overviewWidth = $state(0);
  let overviewHeight = $state(0);
  /** Horizontal scroll. Kept in ticks so the same place stays in view when the zoom changes. */
  let scrollTick = $state(0);
  /** Whether to page along with the playhead. Stops when moved sideways by hand, and follows again on the next play. */
  let follow = true;
  // A release over the rows lets go of the pressed row there, once the drags held in that row have ended.
  const holdUp = (e: Event) => {
    if (!(e.target instanceof Node && lanesBox?.contains(e.target))) pressedRow = null;
  };
  onMount(() => {
    const opts = { capture: true };
    window.addEventListener("pointerup", holdUp, opts);
    window.addEventListener("pointercancel", holdUp, opts);
    window.addEventListener("blur", holdUp);
    return () => {
      window.removeEventListener("pointerup", holdUp, opts);
      window.removeEventListener("pointercancel", holdUp, opts);
      window.removeEventListener("blur", holdUp);
    };
  });

  /** px per bar. The horizontal zoom step (arrangeView.barPx is px at 100 %) times the same scale as mock.arrange.bar. */
  const barPx = $derived((metrics.px("mock.arrange.bar") * arrangeView.barPx) / DEFAULT_ARRANGE_BAR);
  /** Every how many bars a bar number is shown. Thinned when zoomed out so they would overlap. */
  const barLabelEvery = $derived(G.labelEvery(barPx, metrics.px("mock.arrange.bar") / 2));
  /** The tempo and time signature map. Bar lines, ruler numbers, snapping and the loop range come from here (time signature changes alter bar length). */
  const map = $derived(mapOf(timeline));
  /** One bar in the time signature at the song start. The horizontal zoom step (barPx) is px for a bar of this length. */
  const perBar = $derived(ticksPerBar({ num: timeline.meterNum, den: timeline.meterDen }));
  const pxPerTick = $derived(barPx / perBar);
  /** Whether to draw beat lines in the clip area too. Only bar lines unless zoomed in enough to snap to beats. */
  const gridBeats = $derived(Ruler.beatsShown(barPx, perBar, ticksPerBeat({ num: timeline.meterNum, den: timeline.meterDen }), metrics.px("mock.arrange.bar") / 2));
  const viewWidth = $derived(layout.arrangeOverview ? overviewWidth : timeWidth);
  const view: Lanes.View = $derived({ pxPerTick, scrollX: scrollTick * pxPerTick, width: viewWidth });
  /** The band 「いいとこ取り」 that is open (comp/), under its track's row. */
  const comp = $derived(openCompOf(current.state!));
  const compRows = $derived(comp ? { track: comp.track.id, height: bandHeight({ headH: metrics.px("size.row"), rowH: metrics.px("size.lane") }, comp.takes.length) } : null);
  /** Track rows and the automation bands under them (the same order as the head side; geom/lanes.ts). */
  /** The master standing in as the owner of its lane: the row 「マスター」 at the foot. Null while it has none. */
  const masterLanes = $derived(song.master.lanes.length > 0 ? masterOwner(song.master) : null);
  /** The tracks that have rows (not those of a folded folder) and the folders' rows. */
  const folderLay = $derived(folderLayout(song.tracks, song.folders));
  const rowTracks = $derived(folderLay.shown);
  /** The clash map, a strip of size.row right under its track's row. */
  const clash = $derived(current.state!.clash);
  const clashStrip = $derived(clash ? { track: clash.track, height: metrics.px("size.row") } : null);
  const rows = $derived(
    arrangeRows(
      rowTracks,
      current.state!.automation.folded,
      {
        trackH: metrics.px("size.track"),
        laneH: metrics.px("size.lane"),
        rowH: metrics.px("size.row"),
        tall: { track: current.state!.arrange.tallTrack, h: metrics.px("part.track.vocal") },
      },
      masterLanes,
      compRows,
      folderLay.spots,
      clashStrip,
    ),
  );
  const dims: Lanes.LaneDims = $derived({
    tops: rows.tops,
    heights: rows.heights,
    trackH: metrics.px("size.track"),
    inset: metrics.px("mock.arrange.clip-inset"),
    hair: metrics.px("line.hair"),
    mark: metrics.px("line.mark"),
    nameH: metrics.px("text.s.line-height"),
    pad: metrics.px("space.1"),
    noteH: metrics.px("mock.arrange.note"),
  });
  const tagMin = $derived(metrics.px("part.take.tag-min-width"));
  const switchH = $derived(metrics.px("part.take.switch-height"));

  /** Ruler numbers (bar number and the x of its line from the song start). The whole number strip moves with transform, so scrolling does not change these x. */
  const barNumbers = $derived.by(() => {
    const out: { n: number; x: number }[] = [];
    eachLine(map, map.meterAt(Lanes.xToTick(view, 0)).barTick, Lanes.xToTick(view, viewWidth), (_, bar) => bar * barLabelEvery, (tick, _, bar) =>
      out.push({ n: bar + 1, x: tick * pxPerTick }),
    );
    return out;
  });
  /** Bar lines (and beat lines) in the clip area. */
  const gridLines = $derived.by(() => {
    const out: GridLine[] = [];
    eachLine(map, Lanes.xToTick(view, 0), Lanes.xToTick(view, viewWidth), (beat, bar) => (gridBeats ? beat : bar), (tick, kind) =>
      out.push({ x: Lanes.tickToX(view, tick), bar: kind === 0 }),
    );
    return out;
  });
  /** The row in the order, from a track id. */
  const rowOf = (track: number) => rowTracks.findIndex((tr) => tr.id === track);
  const trackById = $derived(new Map(song.tracks.map((tr) => [tr.id, tr])));

  // ---- Take notes (once fetched, they can be kept by id) ----

  const takeBook = takeNotesBook();
  const { takeFor } = takeBook;

  // ---- Audio clip waveforms (arrange/wave.ts; the bridge keeps the peaks and the WebGL side makes them textures) ----

  const waveBook = songWaveBook({
    get song() {
      return song;
    },
  });
  const waveSizes = $derived({
    pitch: metrics.px("mock.wave.pitch"),
    bar: metrics.px("mock.wave.bar"),
    minH: metrics.px("mock.wave.min"),
  });
  const tallTrack = $derived(current.state!.arrange.tallTrack);
  const handleSize = $derived(metrics.px("part.audioclip.handle"));

  /**
   * One audio clip: border and face, with the waveform and fade lines on top. `drag` is the value while the volume line or a handle is dragged.
   * A clip whose sound file is not found: background gray.2, top line gray.7, no waveform (spec 3 (93-3)).
   * Fade handles (gray.10 at the left and right corners) go into `handles`: the caller draws them above all clips (so an overlapping clip does not hide them).
   */
  function paintAudioClip(rects: GlRect[], waves: GlWave[], handles: GlRect[], v: Lanes.View, box: Lanes.Box, track: TrackView, clip: ClipView, colors: G.ClipColors, drag: AudioDragValue | null): void {
    if (paintAudioFrame(rects, handles, v, box, track, clip, colors, drag)) paintAudioWaves(waves, rects.length, v, box, track, clip, colors, drag);
  }

  /** The border and fade handles of an audio clip. true if this clip also draws a waveform. */
  function paintAudioFrame(rects: GlRect[], handles: GlRect[], v: Lanes.View, box: Lanes.Box, track: TrackView, clip: ClipView, colors: G.ClipColors, drag: AudioDragValue | null): boolean {
    if (clip.audio!.state === "missing") {
      const missing = colors === G.CLIP_SELECTED ? colors : { ...colors, top: WAVE.missingTop };
      G.paintClip(rects, v, dims, box, missing, [], { range: null, ground: WAVE.missingGround });
      return false;
    }
    G.paintClip(rects, v, dims, box, G.clipColorsFor(colors, track.muted), [], { range: null });
    handleRects(handles, v, dims, box, W.waveClipOf(clip, drag)!, handleSize);
    // The onsets of the clip of the panel while 「ワープ」 is on.
    const warp = warpOf(clip);
    if (warp) {
      const markers = drag?.clip === clip.id && drag.warp ? drag.warp : clip.audio!.warp;
      markRects(handles, waveArea(dims, box), clipOnsetMarks(map, v, clip, warp.onsets, markers, warpUi.grid), dims.hair);
    }
    // The volume line of a chosen clip that has points.
    if (selectedSet.has(clip.id)) levelRects(handles, v, dims, box, clip, drag, handleSize);
    return true;
  }

  /** The onsets to draw over `clip`: it is the clip of the panel 「選んだクリップ」, 「ワープ」 is on and they are found. */
  function warpOf(clip: ClipView) {
    const sel = current.state!.params.selected;
    return sel?.kind === "clip" && sel.clip === clip.id && sel.warp?.state === "ready" && sel.warp.take === clip.takeId ? sel.warp : null;
  }

  /** The waveform of an audio clip. `after` is the number of rectangles under the waveform. */
  function paintAudioWaves(waves: GlWave[], after: number, v: Lanes.View, box: Lanes.Box, track: TrackView, clip: ClipView, colors: G.ClipColors, drag: AudioDragValue | null): void {
    const shown = G.clipColorsFor(colors, track.muted);
    const look = W.waveLook(waveSizes, shown.note, track.id === tallTrack);
    // One part, or with 「いいとこ取り」 a part for each piece, of its own take.
    for (const { shape, audio, range } of W.waveParts(clip, drag)) {
      const level = W.waveLevel(W.framesPerPx(map, v, shape.timing, clip.start, clip.end), waveSizes.pitch);
      const found = waveBook.sourceFor(song.serial, audio, level);
      if (found) W.clipWaves(waves, after, map, v, waveArea(dims, box), shape, found.source, found.framesPerPeak, look, range);
    }
  }

  /** The peaks of the audio being recorded (they grow; the tip is read every frame, so growth does not ask for a redraw). None yet during count-in. */
  function recSource(r: VocalRecordingView, v: Lanes.View, from: number, to: number) {
    if (r.firstFrame === null) return null;
    const timing: W.WaveTiming = { start: r.from, takeOffset: 0, firstFrame: r.firstFrame, sampleRate: r.sampleRate, source: null };
    const found = waveBook.sourceFor(song.serial, r.audio, W.waveLevel(W.framesPerPx(map, v, timing, from, to), waveSizes.pitch), true);
    return found ? { ...found, timing } : null;
  }

  /** The waveform of [from, to] of the audio clip being recorded (rec color). `box` is the box of that part. */
  function recWaves(waves: GlWave[], after: number, v: Lanes.View, box: Lanes.Box, r: VocalRecordingView, from: number, to: number, openLeft: boolean): void {
    const found = recSource(r, v, from, to);
    if (!found) return;
    const area = waveArea(dims, box);
    const shape: W.WaveClip = { timing: found.timing, start: r.from, end: to, fadeIn: 0, fadeOut: 0, gain: 1, endFrame: Infinity };
    const look = W.waveLook(waveSizes, G.CLIP_RECORDING.note, r.track === tallTrack);
    W.clipWaves(waves, after, map, v, { ...area, x0: openLeft ? box.x0 : area.x0, x1: box.x1 }, shape, found.source, found.framesPerPeak, look, { from, to });
  }

  // ---- Notes being recorded ----

  const liveBook = liveNotesBook();
  const { ensureBook } = liveBook;

  const rec = $derived(transport.state === "recording" ? transport.recording : null);
  /** The pass going on overdubs a clip: that clip's name (mock P10-Overdub). */
  const overdubName = $derived(rec ? overdubClipName(song.tracks, rec) : null);
  /**
   * Vocal tracks being recorded (spec 3 (24-C): every clip being recorded is rec colored; mock F7-VocalRec, F7-TwoRec).
   * The waveform is in protocol 24, so for now it is a rec clip without content. Like keyboards, finished bars go on the big face and the growing tip (up to 2 bars) on recordingClip.
   * The keys tracks recorded beside the keys target are drawn the same way, with no waveform.
   */
  const recKeys = $derived(transport.state === "recording" ? transport.recordingKeys : []);
  const recVocals = $derived(transport.state === "recording" ? [...transport.recordingVocals, ...alsoKeysClips(recKeys)] : []);
  /** How far the audio clip has been moved to the big face (bar by bar). */
  let vocalCommit = $state(0);
  /** The lap being drawn now, and how far it has been moved to the big face (bar by bar). */
  let recShown = $state.raw<{ lap: number; lapFrom: number; commit: number } | null>(null);
  let lastLap = 0;
  let lastNow = 0;
  /** The last notes being recorded, shown until the take arrives after recording ends. */
  let fallback = $state.raw<{ track: number; notes: G.NoteShape[]; before: Set<number>; take: number | null } | null>(null);
  let prevRecording: RecordingView | null = null;

  $effect(() => {
    const r = rec;
    untrack(() => {
      if (r && (!recShown || prevRecording?.id !== r.id)) {
        const lapFrom = TimeBars.lapStart(r.from, r.lap, song.loopRange);
        recShown = { lap: r.lap, lapFrom, commit: lapFrom };
        lastLap = r.lap;
        lastNow = lapFrom;
        fallback = null;
      }
      if (!r && prevRecording) {
        const b = ensureBook();
        let notes: G.NoteShape[] = [];
        for (let lap = lastLap; lap >= 0 && notes.length === 0; lap--) {
          notes = G.liveShapes(b?.notesOf(prevRecording.id, lap) ?? [], lastNow);
        }
        const on = prevRecording.track;
        const before = new Set(song.tracks.find((x) => x.id === on)?.clips.map((c) => c.takeId));
        fallback = notes.length > 0 ? { track: on, notes, before, take: null } : null;
        recShown = null;
      }
      prevRecording = r;
    });
  });

  /**
   * Whether `clip` names the take the recording that just ended made: the first take id on the recorded track that was
   * not there when it stopped. Until its notes are here the clip draws what was just played, not the take before.
   */
  function justRecorded(trackId: number, clip: ClipView): boolean {
    const f = fallback;
    if (f?.track !== trackId || f.before.has(clip.takeId)) return false;
    f.take ??= clip.takeId;
    return f.take === clip.takeId;
  }

  /** The take a clip of notes is drawn from (`takeFor`), or undefined: nothing, or what was just recorded. */
  function drawnTake(trackId: number, clip: ClipView): ClipTake | undefined {
    const had = takeFor(clip);
    return had && had.take.id !== clip.takeId && justRecorded(trackId, clip) ? undefined : had;
  }

  function shapesOf(trackId: number, clip: ClipView): G.NoteShape[] {
    // The take of an audio clip is sound. It is not in take_notes.
    if (clip.audio !== null) return [];
    const had = drawnTake(trackId, clip);
    if (had) return G.takeShapes(had, had.take);
    if (fallback?.track !== trackId) return [];
    return fallback.notes.filter((n) => n.start < clip.end && n.start + n.length > clip.start);
  }

  /** The note shapes of a clip and their height range. `longest` is the longest note (-1: not in start order). */
  interface LaneShapes {
    notes: G.NoteShape[];
    range: { low: number; high: number } | null;
    longest: number;
  }
  /** Takes never change, so shapes are kept per take and clip place (not remade on every zoom). */
  const laneShapeBook = new WeakMap<TakeNotes, Map<string, LaneShapes>>();
  function laneShapesOf(trackId: number, clip: ClipView): LaneShapes {
    const had = clip.audio === null ? drawnTake(trackId, clip) : undefined;
    if (!had) {
      const notes = shapesOf(trackId, clip);
      return { notes, range: G.keyRange(notes), longest: -1 };
    }
    let byPlace = laneShapeBook.get(had.take);
    if (!byPlace) laneShapeBook.set(had.take, (byPlace = new Map()));
    const key = `${had.start} ${had.end} ${had.takeOffset}`;
    let found = byPlace.get(key);
    if (!found) {
      const notes = G.takeShapes(had, had.take);
      found = { notes, range: G.keyRange(notes), longest: notes.reduce((m, n) => Math.max(m, n.length), 0) };
      byPlace.set(key, found);
    }
    return found;
  }
  /** From the shapes in start order, only the ones touching ticks [from, to). */
  function notesNear(shapes: LaneShapes, from: number, to: number): G.NoteShape[] {
    const first = (tick: number) => {
      let lo = 0;
      let hi = shapes.notes.length;
      while (lo < hi) {
        const mid = (lo + hi) >> 1;
        if (shapes.notes[mid]!.start < tick) lo = mid + 1;
        else hi = mid;
      }
      return lo;
    };
    return shapes.notes.slice(first(from - shapes.longest), first(to));
  }

  // ---- Loop ----

  const songLoop = $derived(song.loopOn ? TimeBars.loopBars(song.loopRange, map) : null);
  /** The look during a drag. Cleared when the Rust answer (the next diff) comes. */
  let preview = $state<TimeBars.BarRange | null>(null);
  const shownLoop = $derived(preview ? TimeBars.barLoop(preview, map) : songLoop);
  $effect(() => {
    void current.rev;
    untrack(() => {
      if (!drag) preview = null;
    });
  });
  const loopX = (tick: number) => Lanes.tickToX(view, tick);

  // ---- Clip drag (move, copy with Alt, trim an edge; arrangeDrag.ts) ----

  let clipDrag = $state.raw<CD.ClipDrag | null>(null);
  /** The look kept after release and sending the intent, until the answer state arrives (so it does not flicker). */
  let clipPending = $state.raw<CD.ClipDrag | null>(null);
  let pendingRev = $state<number | null>(null);
  const shownDrag = $derived.by(() => {
    const d = clipDrag ?? clipPending;
    return d && d.press.moved && CD.dragShown(d, rowTracks) ? d : null;
  });
  /**
   * The big face only looks at which clips, and whether the original place gets a border (unless copying). It is not redrawn for the move amount.
   * Which clips is kept as a string (if it is the same, neither the Set below nor the big face is remade).
   */
  const dragKey = $derived.by(() => {
    const d = shownDrag;
    // A repeat leaves the clips where they are, drawn as they are.
    if (!d || d.kind === "repeat") return "";
    return d.kind === "trim" ? String(d.clip.id) : d.group.map((g) => g.clip.id).join(",");
  });
  const dragIds = $derived(new Set(dragKey ? dragKey.split(",").map(Number) : []));
  const dragFrame = $derived(shownDrag !== null && (shownDrag.kind === "trim" || (shownDrag.kind === "move" && !shownDrag.copy)));
  /** Changes only when the shape of the moving picture changes (not for a plain move). */
  const dragShape = $derived.by(() => {
    const d = shownDrag;
    if (!d) return null;
    if (d.kind === "repeat") return `r${d.group.map((g) => g.clip.id).join(",")}:${d.count}`;
    return d.kind === "trim" ? `t${d.clip.id}:${d.start}:${d.end}` : `m${dragKey}:${d.rows}`;
  });
  const dragShift = $derived.by(() => {
    const d = shownDrag;
    if (!d || d.kind !== "move" || d.ticks === 0) return null;
    return `translateX(${d.ticks * pxPerTick}px)`;
  });

  $effect(() => {
    if (clipPending && pendingRev !== null && current.rev >= pendingRev) clipPending = null;
  });

  /** The moving picture: the small slot box (lane CSS px), the rectangles in it, the names. */
  const dragPicture = $derived.by(() => {
    void dragShape;
    void takeBook.takeVersion;
    const d = untrack(() => shownDrag);
    if (!d) return null;
    const rects: GlRect[] = [];
    const waves: GlWave[] = [];
    const handles: GlRect[] = [];
    const labels: Label[] = [];
    void waveBook.version;
    const notesOf = (track: number, clip: ClipView) => {
      const had = takeFor(clip);
      return had ? G.takeShapes(had, had.take) : shapesOf(track, clip);
    };
    const labelOf = (clip: ClipView, box: Lanes.Box): Label => ({
      id: clip.id,
      x: Math.max(box.x0, 0) + dims.hair,
      y: box.y0 + dims.mark,
      w: box.x1 - Math.max(box.x0, 0) - 2 * dims.hair,
      name: clip.name,
      mark: G.takeMark(clip, box.x1 - box.x0, tagMin),
      take: clip.take,
      takes: clip.takes,
      selected: true,
      marks: clip.audio ? clipMarks(clip.audio.stretch) : NO_MARKS,
    });
    let place: { left: number; top: number; width: number; height: number };
    if (d.kind === "move") {
      // Draw all the clips on the rows they land on, with the start of the front clip and the top one at 0 (including parts that come into view as it moves).
      // Rows differ in height and bands lie between them, so the picture is made again when the rows change; sideways it moves with transform.
      const rows = d.rows;
      const from = d.group.map((g) => rowOf(g.track));
      const first = Math.min(...d.group.map((g) => g.clip.start));
      const last = Math.max(...d.group.map((g) => g.clip.end));
      const local: Lanes.View = { pxPerTick, scrollX: first * pxPerTick, width: Infinity };
      const boxes = d.group.map((g, i) => Lanes.movedClipBox(local, dims, rowTracks.length, from[i]!, rows, g.clip.start, g.clip.end));
      const top = Math.min(...boxes.map((b) => b.y0));
      const bottom = Math.max(...boxes.map((b) => b.y1));
      d.group.forEach(({ clip, track: id }, i) => {
        const row = from[i]!;
        const inner = boxes[i]!;
        const track = rowTracks[row + rows] ?? rowTracks[row];
        const colors = G.clipColorsFor(G.CLIP_SELECTED, track?.muted ?? false);
        const moved = { ...inner, y0: inner.y0 - top, y1: inner.y1 - top };
        if (clip.audio && track) paintAudioClip(rects, waves, handles, local, moved, track, clip, G.CLIP_SELECTED, null);
        else G.paintClip(rects, local, dims, moved, colors, notesOf(id, clip));
        labels.push(labelOf(clip, Lanes.movedClipBox(view, dims, rowTracks.length, row, rows, clip.start, clip.end)));
      });
      for (const h of handles) rects.push(h);
      place = { left: Lanes.tickToX(view, first), top, width: (last - first) * pxPerTick, height: bottom - top };
    } else if (d.kind === "repeat") {
      // The frames of the copies, in a box the full width of the group's rows (only the rectangles change with the count).
      const rowsOf = d.group.map((g) => rowOf(g.track));
      const top = Lanes.clipBox(view, dims, Math.min(...rowsOf), 0, 0).y0;
      const bottom = Lanes.clipBox(view, dims, Math.max(...rowsOf), 0, 0).y1;
      const places = d.group.map((g, i) => ({ row: rowsOf[i]!, start: g.clip.start, end: g.clip.end }));
      G.paintRepeats(rects, view, dims, places, CD.repeatBlock(d.group).length, d.count, { row: rowOf(d.track), start: d.clip.start, end: d.clip.end });
      for (const q of rects) q.y -= top;
      place = { left: 0, top, width: view.width, height: bottom - top };
    } else {
      // A clip being trimmed gets a box the full width of the row. Tick 0 of the take does not move (the notes stay at the same place in the song).
      const had = takeFor(d.clip);
      const clip = { start: d.start, end: d.end, takeOffset: d.clip.start + d.clip.takeOffset - d.start };
      const row = rowOf(d.track);
      const box = Lanes.clipBox(view, dims, row, d.start, d.end);
      const notes = had
        ? G.takeShapes({ ...clip, takeOffset: had.start + had.takeOffset - d.start }, had.take)
        : notesOf(d.track, d.clip).filter((n) => n.start >= d.start && n.start < d.end);
      const track = rowTracks[row];
      if (d.clip.audio && track) paintAudioClip(rects, waves, handles, view, box, track, { ...d.clip, ...clip }, G.CLIP_SELECTED, null);
      else G.paintClip(rects, view, dims, box, G.clipColorsFor(G.CLIP_SELECTED, track?.muted ?? false), notes);
      for (const h of handles) rects.push(h);
      for (const q of rects) q.y -= box.y0;
      W.shiftWaves(waves, 0, -box.y0);
      place = { left: 0, top: box.y0, width: view.width, height: box.y1 - box.y0 };
      labels.push(labelOf(d.clip, box));
    }
    return { place, rects, waves, labels };
  });

  let dragSlot: { update(next: GlSlot): void } | null = null;
  function draggedClip(node: HTMLElement) {
    const slot = glSlot(node, { kind: "rects", rects: dragPicture?.rects ?? [], waves: dragPicture?.waves });
    dragSlot = slot;
    return {
      destroy() {
        slot.destroy();
        if (dragSlot === slot) dragSlot = null;
      },
    };
  }
  // When the box moves with transform, fit the slot canvas to the moved box again too (the content is the same, so no redraw).
  $effect(() => {
    const p = dragPicture;
    void dragShift;
    if (p) untrack(() => dragSlot?.update({ kind: "rects", rects: p.rects, waves: p.waves }));
  });

  // ---- Big face: clips, the finished part of the recording clip, loop ends ----

  /**
   * The rectangles of the big face are made as if looking through a window three visible widths wide (1 to the left, 2 to the right); the offset from the window's left edge is sent as the slot's shiftX.
   * They are not remade on every scroll, only when the left edge of the visible part moves by one width.
   * Waveform steps and cuts depend on the visible part, so `laneWaves` makes them on every scroll (one per audio clip).
   */
  const laneWindow = $derived(Math.floor((scrollTick * pxPerTick) / Math.max(1, viewWidth)));

  const lanePicture = $derived.by(() => {
    void takeBook.takeVersion;
    void liveBook.liveVersion;
    const from = (laneWindow - 1) * viewWidth;
    const v: Lanes.View = { pxPerTick, scrollX: from, width: 3 * viewWidth };
    const out: GlRect[] = [];
    const handles: GlRect[] = [];
    const audio: { after: number; row: number; track: TrackView; clip: ClipView; colors: G.ClipColors }[] = [];
    const vocals: { after: number; row: number; rec: VocalRecordingView; commit: number }[] = [];
    for (let row = nearFrom; row < nearTo; row++) {
      const track = rowTracks[row]!;
      for (const clip of track.clips) {
        const box = Lanes.clipBox(v, dims, row, clip.start, clip.end);
        if (box.x1 < 0 || box.x0 > v.width) continue;
        const dragged = dragIds.has(clip.id);
        if (dragged && dragFrame) {
          G.paintFrame(out, v, dims, box, "color.gray.7");
          continue;
        }
        const colors = selectedSet.has(clip.id) && !dragged ? G.CLIP_SELECTED : G.CLIP_PLAIN(Lanes.trackColor(track));
        if (clip.audio) {
          if (paintAudioFrame(out, handles, v, box, track, clip, colors, null)) audio.push({ after: out.length, row, track, clip, colors });
        } else {
          const shapes = laneShapesOf(track.id, clip);
          const notes = shapes.longest < 0 ? shapes.notes : notesNear(shapes, Lanes.xToTick(v, -dims.hair), Lanes.xToTick(v, v.width + dims.hair));
          G.paintClip(out, v, dims, box, G.clipColorsFor(colors, track.muted), notes, { range: shapes.range });
        }
      }
    }
    const shown = recShown;
    if (rec && shown && shown.commit > shown.lapFrom) {
      const row = rowOf(rec.track);
      const all = G.liveShapes(liveBook.book?.notesOf(rec.id, shown.lap) ?? [], shown.commit);
      const box = Lanes.clipBox(v, dims, row, shown.lapFrom, shown.commit);
      if (row >= 0) {
        G.paintClip(
          out,
          v,
          dims,
          box,
          G.CLIP_RECORDING,
          all.filter((n) => n.start < shown.commit),
          { openRight: true, range: G.keyRange(all), until: shown.commit },
        );
      }
    }
    for (const r of recVocals) {
      const row = rowOf(r.track);
      const commit = Math.max(r.from, vocalCommit);
      if (row < 0 || commit <= r.from) continue;
      G.paintClip(out, v, dims, Lanes.clipBox(v, dims, row, r.from, commit), G.CLIP_RECORDING, [], { openRight: true, range: null });
      vocals.push({ after: out.length, row, rec: r, commit });
    }
    for (const r of rows.folders) {
      if (!r.folder.folded) continue;
      const members = r.folder.tracks.flatMap((id) => trackById.get(id) ?? []);
      out.push(...folderClipRects(v, members, r.top, r.height, { pad: dims.inset, hair: dims.hair, lineMax: metrics.px("line.track") }));
    }
    if (shownLoop) {
      const h = rows.height;
      for (const tick of [shownLoop.start, shownLoop.end]) {
        const x = Lanes.tickToX(v, tick);
        if (x >= 0 && x < v.width) out.push({ x, y: 0, w: dims.hair, h, color: "color.gray.8" });
      }
    }
    for (const h of handles) out.push(h);
    return { from, rects: out, audio, vocals };
  });

  /** The waveforms of the big face (px from the window's left edge, like `lanePicture`). */
  const laneWaves = $derived.by(() => {
    void waveBook.version;
    const waves: GlWave[] = [];
    for (const a of lanePicture.audio) {
      const box = Lanes.clipBox(view, dims, a.row, a.clip.start, a.clip.end);
      if (box.x1 < 0 || box.x0 > view.width) continue;
      paintAudioWaves(waves, a.after, view, box, a.track, a.clip, a.colors, null);
    }
    for (const r of lanePicture.vocals) recWaves(waves, r.after, view, Lanes.clipBox(view, dims, r.row, r.rec.from, r.commit), r.rec, r.rec.from, r.commit, false);
    W.shiftWaves(waves, view.scrollX - lanePicture.from, 0);
    return waves;
  });

  // ---- Drag of the volume line and fade handles (audioDrag; the big face is not redrawn, only the moving clips are drawn over it in a small slot) ----

  /** After release, keep the picture of the drag value until the answer state arrives (when cancelled, only for that time). */
  const LIVE_HOLD_MS = 100;
  let liveDrag = $state.raw<AudioDragValue | null>(null);
  let liveTimer = 0;
  $effect(() => {
    const now = audioDrag.now;
    clearTimeout(liveTimer);
    if (now) liveDrag = now;
    else if (untrack(() => liveDrag)) liveTimer = window.setTimeout(() => (liveDrag = null), LIVE_HOLD_MS);
  });
  $effect(() => {
    void current.rev;
    if (!untrack(() => audioDrag.now)) liveDrag = null;
  });
  onDestroy(() => clearTimeout(liveTimer));

  /**
   * Draw the dragged clip and the clips whose volume shifts with it (d.shift) in one slot that holds them all.
   * With one slot, WebKit has one dirty rectangle per frame (architecture 7, "WebKit painting on the CPU"). The big face shows through the clear parts between.
   */
  const livePicture = $derived.by(() => {
    const d = liveDrag;
    if (!d) return null;
    void waveBook.version;
    const ids = new Set([d.clip, ...(d.shift?.clips ?? [])]);
    const rects: GlRect[] = [];
    const waves: GlWave[] = [];
    const handles: GlRect[] = [];
    let left = Infinity;
    let right = -Infinity;
    let top = Infinity;
    let bottom = -Infinity;
    rowTracks.forEach((track, row) => {
      for (const clip of track.clips) {
        if (!clip.audio || !ids.has(clip.id)) continue;
        const box = Lanes.clipBox(view, dims, row, clip.start, clip.end);
        const x0 = Math.max(box.x0, 0);
        const x1 = Math.min(box.x1, view.width);
        if (x1 <= x0) continue;
        paintAudioClip(rects, waves, handles, view, box, track, clip, selectedSet.has(clip.id) ? G.CLIP_SELECTED : G.CLIP_PLAIN(Lanes.trackColor(track)), d);
        left = Math.min(left, x0);
        right = Math.max(right, x1);
        top = Math.min(top, box.y0);
        bottom = Math.max(bottom, box.y1);
      }
    });
    if (right <= left) return null;
    rects.push(...handles);
    for (const q of rects) {
      q.x -= left;
      q.y -= top;
    }
    W.shiftWaves(waves, -left, -top);
    return { place: { left, top, width: right - left, height: bottom - top }, rects, waves };
  });

  // ---- Names and tags (HTML) ----

  interface Label {
    id: number;
    x: number;
    y: number;
    w: number;
    name: string;
    mark: G.TakeMark;
    take: number;
    takes: number;
    selected: boolean;
    /** The marks of an audio clip (「×1.25」 「+2」; clipMarks in clipFields.ts). */
    marks: readonly string[];
  }
  const labels = $derived.by(() => {
    const out: Label[] = [];
    const shown = recShown;
    for (let row = nearFrom; row < nearTo; row++) {
      const track = rowTracks[row]!;
      for (const clip of track.clips) {
        const box = Lanes.clipBox(view, dims, row, clip.start, clip.end);
        if (box.x1 < 0 || box.x0 > view.width) continue;
        // Do not show the names of clips under a recording clip.
        if (rec && shown && rec.track === track.id && clip.start < shown.commit + perBar && clip.end > shown.lapFrom) continue;
        if (recKeys.some((k) => k.track === track.id && clip.start < Math.max(vocalCommit, k.from) + perBar && clip.end > k.from)) continue;
        // The names of clips being moved or trimmed are shown on the moving picture side.
        if (dragIds.has(clip.id) && dragFrame) continue;
        if (naming?.clip.id === clip.id) continue;
        const x = Math.max(box.x0, 0) + dims.hair;
        // A clip that reaches past two visible widths to the right is cut there (so tag widths do not change on every scroll; no name is longer than that).
        const w = Math.min(box.x1, 2 * view.width) - Math.max(box.x0, 0) - 2 * dims.hair;
        out.push({
          id: clip.id,
          x,
          y: box.y0 + dims.mark,
          w,
          name: clip.name,
          mark: G.takeMark(clip, box.x1 - box.x0, tagMin),
          take: clip.take,
          takes: clip.takes,
          selected: selectedSet.has(clip.id) && !dragIds.has(clip.id),
          marks: clip.audio ? clipMarks(clip.audio.stretch) : NO_MARKS,
        });
      }
    }
    return out;
  });

  // ---- The clip name box (mock P10-ClipName (a)): over the name strip, at least as wide as the strip ----

  const naming = $derived.by(() => {
    const id = clipEdit.renaming;
    if (id === null || clipEdit.place !== "arrange") return null;
    for (const [row, track] of rowTracks.entries()) {
      const clip = track.clips.find((c) => c.id === id);
      if (!clip) continue;
      const box = Lanes.clipBox(view, dims, row, clip.start, clip.end);
      const x = Math.max(box.x0, 0) + dims.hair;
      return { clip, x, y: box.y0 + dims.mark + dims.hair, w: Math.max(0, box.x1 - x - dims.hair), tag: G.takeMark(clip, box.x1 - box.x0, tagMin) === "tag" };
    }
    return null;
  });
  let nameDraft = $state("");
  let nameField = $state<HTMLInputElement>();
  let nameFor: number | null = null;
  $effect(() => {
    const id = clipEdit.place === "arrange" ? clipEdit.renaming : null;
    if (id === nameFor) return;
    nameFor = id;
    if (id === null) return;
    const clip = song.tracks.flatMap((tr) => tr.clips).find((c) => c.id === id);
    if (!clip || untrack(() => busy)) {
      stopClipRename();
      return;
    }
    nameDraft = clip.name;
    void nextTick().then(() => {
      nameField?.focus();
      nameField?.select();
    });
  });
  // Recording starting, or the clip going away, closes the box (core would not take the name).
  $effect(() => {
    if (clipEdit.place === "arrange" && clipEdit.renaming !== null && (busy || !song.tracks.some((tr) => tr.clips.some((c) => c.id === clipEdit.renaming)))) stopClipRename();
  });
  function decideName(clip: ClipView): void {
    stopClipRename();
    const command = renameCommand(clip.id, clip.name, nameDraft);
    if (command) send(command);
  }
  function nameKey(e: KeyboardEvent, clip: ClipView): void {
    if (e.isComposing) return;
    if (e.key === "Enter") {
      e.preventDefault();
      e.stopPropagation();
      decideName(clip);
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      stopClipRename();
    }
  }
  // Pressing outside decides, as the track name box does (A-27). After Enter or Esc the box is already closed.
  function nameBlur(clip: ClipView): void {
    if (clipEdit.renaming === clip.id && clipEdit.place === "arrange") decideName(clip);
  }

  /** If the chosen clip has two or more takes, the switch tag right above it. */
  const switcher = $derived.by(() => {
    if (selected === null) return null;
    for (const [row, track] of rowTracks.entries()) {
      const clip = track.clips.find((c) => c.id === selected);
      if (!clip) continue;
      if (clip.takes < 2) return null;
      const box = Lanes.clipBox(view, dims, row, clip.start, clip.end);
      if (box.x1 < 0 || box.x0 > view.width) return null;
      // With no room above inside the lanes (the first row, or a row scrolled to the top), right below the clip.
      const above = box.y0 - switchH;
      return { x: Math.max(box.x0, 0), y: above >= shownY ? above : box.y1, take: clip.take, takes: clip.takes };
    }
    return null;
  });

  // ---- Overview ----

  /**
   * While the piano roll is open, the "visible range frame" of the overview is the range visible in the piano roll (spec 3).
   * When it is not open (the overview came from the mixer or the like), the frame fills the overview box as before (the overview slot).
   */
  const pianoRollOpen = $derived(layout.lower.some((b) => b.band === "pianoRoll"));
  const prRange = $derived.by(() => {
    if (!pianoRollOpen) return null;
    const r = visibleTicks(metrics.scale);
    return r.end > r.start ? r : null;
  });

  /** The tracks' lines, made for a window three widths wide as `lanePicture` is: a move of the view does not walk every track again. */
  const overviewLines = $derived.by(() => {
    const from = (laneWindow - 1) * viewWidth;
    const rects = G.overviewRects(
      { pxPerTick, scrollX: from, width: 3 * viewWidth },
      song.tracks,
      overviewHeight,
      {
        overviewH: metrics.px("size.overview"),
        lineH: metrics.px("line.track"),
        gap: metrics.px("line.mark"),
        hair: metrics.px("line.hair"),
      },
      rec && recShown ? { track: rec.track, from: recShown.lapFrom, now: recShown.commit } : null,
    );
    return { from, rects };
  });
  /** The frame of the piano roll's range, over the lines. */
  const rangeFrame = $derived(
    prRange
      ? G.rangeFrameRects(view, prRange, overviewHeight, {
          inset: metrics.px("mock.range-frame.inset"),
          hair: metrics.px("line.hair"),
          dpr: metrics.dpr,
        })
      : [],
  );

  // When the piano roll scrolls sideways and the frame goes outside the overview, page the overview to show the frame (not while the frame is dragged).
  let frameDrag: { x: number; tick: number; letGo: () => void } | null = null;
  $effect(() => {
    const r = prRange;
    const width = viewWidth;
    const ppt = pxPerTick;
    if (!r || !layout.arrangeOverview || width <= 0) return;
    untrack(() => {
      if (frameDrag) return;
      const next = G.revealRange(r.start * ppt, r.end * ppt, scrollTick * ppt, width);
      if (next !== scrollTick * ppt) scrollTick = next / ppt;
    });
  });

  let overviewSlot = $state<HTMLElement>();
  function frameDown(e: PointerEvent): void {
    if (e.button !== 0 || !prRange || !overviewSlot) return;
    const x = e.clientX - overviewSlot.getBoundingClientRect().left;
    if (x < Lanes.tickToX(view, prRange.start) || x > Lanes.tickToX(view, prRange.end)) return;
    e.preventDefault();
    const letGo = holdPointer(e.currentTarget as HTMLElement, e, { move: frameMove, end: (how) => (how === "up" ? frameUp() : frameCancel()) });
    frameDrag = { x: e.clientX, tick: prView.scrollTick, letGo };
  }
  function frameMove(e: PointerEvent): void {
    if (!frameDrag) return;
    scrollToTick(frameDrag.tick + (e.clientX - frameDrag.x) / pxPerTick);
  }
  function frameUp(): void {
    frameDrag?.letGo();
    frameDrag = null;
  }
  /** Esc (and the overview gone during the drag): cancel the frame drag and go back to where it was before (spec 4). */
  function frameCancel(): boolean {
    if (!frameDrag) return false;
    frameDrag.letGo();
    scrollToTick(frameDrag.tick);
    frameDrag = null;
    return true;
  }
  onMount(() => onDragCancel(frameCancel));
  onDestroy(() => frameDrag?.letGo());

  // ---- Moving things: the playhead line, paging, the tip of the recording clip ----

  let timeLine = $state<HTMLElement | null>(null);
  let overviewLine = $state<HTMLElement | null>(null);
  let recLabel = $state<HTMLElement | null>(null);
  let tailNode: HTMLElement | null = null;
  let tailSlot: { update(next: GlSlot): void } | null = null;
  let offsetUs: number | null = null;

  /**
   * The tip of the recording clip is shown every frame. Meanwhile, align the top and bottom of the slot canvas with the canvas of the track meters shown in the same frame
   * (otherwise WebKit's dirty rectangles cut each other at their edges and the playhead line into 10. architecture 7).
   */
  const TAIL_ALIGN = "trackMeters";

  /** The growing tip of the recording clip (inside the recordingClip slot; the slot box exists even when not recording). */
  function recordingTail(node: HTMLElement) {
    const slot = glSlot(node, { kind: "rects", rects: [], alignY: TAIL_ALIGN });
    tailNode = node;
    tailSlot = slot;
    tailDrawn.row = -1;
    return {
      destroy() {
        slot.destroy();
        tailNode = null;
        tailSlot = null;
      },
    };
  }

  /** The width of the play line's box, which reaches back from the line (G.lineReach). Changes only with the zoom, the scale and the tempos. */
  const lineReach = $derived(Lanes.lineReach(pxPerTick, TimeBars.fastestTempo(timeline), metrics.dpr));

  // Called every frame while playing. Write only when the value changes in screen pixels (writing even the same value makes the page redo that frame).
  let drawnLine: HTMLElement | null = null;
  let drawnLinePx = NaN;
  function placeLines(tick: number, scrollX: number): void {
    const line = layout.arrangeOverview ? overviewLine : timeLine;
    if (!line) return;
    const dpr = metrics.dpr;
    const px = Math.round((tick * pxPerTick - scrollX) * dpr);
    if (line === drawnLine && px === drawnLinePx) return;
    drawnLine = line;
    drawnLinePx = px;
    const x = px / dpr;
    line.style.transform = `translateX(${x}px)`;
    line.style.visibility = x < 0 || x >= viewWidth ? "hidden" : "";
  }

  function setStyle(node: HTMLElement, name: "left" | "top" | "width" | "height", px: number): void {
    const v = `${px}px`;
    if (node.style[name] !== v) node.style[name] = v;
  }

  /** The shape of the growing tip drawn now. If they are all the same, the rectangles are not remade. */
  const tailDrawn = { nowPx: NaN, scrollX: NaN, live: -1, lapFrom: NaN, commit: NaN, row: -1, pxPerTick: NaN, trackH: NaN, top: NaN, labelPx: NaN };
  let labelNode: HTMLElement | null = null;
  let labelTake = 0;
  let labelFullPx = 0;

  function moveTail(now: number, scrollX: number): void {
    const r = rec;
    if (!r) return;
    const lap = current.telemetry?.position?.lap ?? r.lap;
    const lapFrom = TimeBars.lapStart(r.from, lap, song.loopRange);
    const at = Math.max(now, lapFrom);
    const { commit, tailFrom } = TimeBars.recordingSplit(lapFrom, at, perBar);
    lastLap = lap;
    lastNow = at;
    const shown = recShown;
    if (!shown || shown.lap !== lap || shown.lapFrom !== lapFrom || shown.commit !== commit) recShown = { lap, lapFrom, commit };

    const dpr = metrics.dpr;
    const nowPx = Math.round((at * pxPerTick - scrollX) * dpr);
    if (recLabel) {
      // The name is cut at the right end of the clip. Once the width fits the whole name, stop writing (each write redraws the page).
      if (recLabel !== labelNode || r.take !== labelTake) {
        labelNode = recLabel;
        labelTake = r.take;
        recLabel.style.clipPath = "";
        labelFullPx = Math.ceil(recLabel.offsetWidth * dpr);
        tailDrawn.labelPx = NaN;
      }
      const startPx = Math.round(Math.max(lapFrom * pxPerTick - scrollX, 0) * dpr);
      const labelPx = Math.min(Math.max(0, nowPx - startPx - 2), labelFullPx);
      if (labelPx !== tailDrawn.labelPx) {
        tailDrawn.labelPx = labelPx;
        recLabel.style.clipPath = labelPx >= labelFullPx ? "" : `inset(0 calc(100% - ${labelPx / dpr}px) 0 0)`;
      }
    }
    const row = rowOf(r.track);
    if (!tailNode || !tailSlot || row < 0) return;
    const d = tailDrawn;
    if (
      d.nowPx === nowPx &&
      d.scrollX === scrollX &&
      d.live === liveBook.liveVersion &&
      d.lapFrom === lapFrom &&
      d.commit === commit &&
      d.row === row &&
      d.pxPerTick === pxPerTick &&
      d.trackH === dims.trackH &&
      d.top === Lanes.rowTop(dims, row)
    ) {
      return;
    }
    const placeChanged = d.scrollX !== scrollX || d.commit !== commit || d.lapFrom !== lapFrom || d.row !== row || d.pxPerTick !== pxPerTick || d.trackH !== dims.trackH || d.top !== Lanes.rowTop(dims, row);
    d.nowPx = nowPx;
    d.scrollX = scrollX;
    d.live = liveBook.liveVersion;
    d.lapFrom = lapFrom;
    d.commit = commit;
    d.row = row;
    d.pxPerTick = pxPerTick;
    d.trackH = dims.trackH;
    d.top = Lanes.rowTop(dims, row);

    const v: Lanes.View = { pxPerTick, scrollX, width: viewWidth };
    const box = Lanes.clipBox(v, dims, row, tailFrom, at);
    if (placeChanged) {
      setStyle(tailNode, "left", box.x0);
      setStyle(tailNode, "top", box.y0);
      setStyle(tailNode, "width", 2 * perBar * pxPerTick + dims.hair);
      setStyle(tailNode, "height", box.y1 - box.y0);
    }
    const { notes, range } = liveOfLap(r.id, lap);
    const rects: GlRect[] = [];
    G.paintClip(rects, v, dims, box, G.CLIP_RECORDING, G.liveShapes(notes, at, tailFrom), { openLeft: tailFrom > lapFrom, range, until: at });
    for (const q of rects) {
      q.x -= box.x0;
      q.y -= box.y0;
    }
    tailSlot.update({ kind: "rects", rects, alignY: TAIL_ALIGN });
  }

  /** The growing tips and names of audio clips being recorded (per track id). Written only when they change in screen pixels. */
  interface VocalTail {
    node: HTMLElement;
    slot: { update(next: GlSlot): void; destroy(): void };
    label: HTMLElement | null;
    labelFullPx: number;
    /** The take number the label had when its full width was measured. */
    labelTake: number;
    drawn: string;
    labelPx: number;
  }
  const vocalTails = new Map<number, VocalTail>();
  function vocalTail(node: HTMLElement, track: number) {
    const slot = glSlot(node, { kind: "rects", rects: [], alignY: TAIL_ALIGN });
    vocalTails.set(track, { node, slot, label: null, labelFullPx: 0, labelTake: 0, drawn: "", labelPx: NaN });
    return {
      destroy() {
        slot.destroy();
        vocalTails.delete(track);
      },
    };
  }
  function vocalLabel(node: HTMLElement, track: number) {
    const tail = vocalTails.get(track);
    if (tail) tail.label = node;
    return {
      destroy() {
        const t = vocalTails.get(track);
        if (t?.label === node) t.label = null;
      },
    };
  }

  function moveVocalTails(now: number, scrollX: number): void {
    if (recVocals.length === 0) return;
    const dpr = metrics.dpr;
    const v: Lanes.View = { pxPerTick, scrollX, width: viewWidth };
    let commitAll = vocalCommit;
    for (const r of recVocals) {
      const tail = vocalTails.get(r.track);
      const row = rowOf(r.track);
      if (!tail || row < 0) continue;
      const at = Math.max(now, r.from);
      const { commit, tailFrom } = TimeBars.recordingSplit(r.from, at, perBar);
      commitAll = commit;
      const nowPx = Math.round((at * pxPerTick - scrollX) * dpr);
      if (tail.label) {
        if (tail.labelFullPx === 0 || r.take !== tail.labelTake) {
          tail.labelTake = r.take;
          tail.label.style.clipPath = "";
          tail.labelFullPx = Math.ceil(tail.label.offsetWidth * dpr);
          tail.labelPx = NaN;
        }
        const startPx = Math.round(Math.max(r.from * pxPerTick - scrollX, 0) * dpr);
        const labelPx = Math.min(Math.max(0, nowPx - startPx - 2), tail.labelFullPx);
        if (labelPx !== tail.labelPx) {
          tail.labelPx = labelPx;
          tail.label.style.clipPath = labelPx >= tail.labelFullPx ? "" : `inset(0 calc(100% - ${labelPx / dpr}px) 0 0)`;
        }
      }
      // The waveform is also redrawn when more peaks arrive (about 10 times a second).
      const peaks = recSource(r, v, tailFrom, at)?.source;
      const key = [nowPx, scrollX, commit, row, pxPerTick, Lanes.rowHeight(dims, row), Lanes.rowTop(dims, row), peaks?.id, peaks?.stamp].join(" ");
      if (key === tail.drawn) continue;
      tail.drawn = key;
      const box = Lanes.clipBox(v, dims, row, tailFrom, at);
      setStyle(tail.node, "left", box.x0);
      setStyle(tail.node, "top", box.y0);
      setStyle(tail.node, "width", 2 * perBar * pxPerTick + dims.hair);
      setStyle(tail.node, "height", box.y1 - box.y0);
      const rects: GlRect[] = [];
      G.paintClip(rects, v, dims, box, G.CLIP_RECORDING, [], { openLeft: tailFrom > r.from, range: null, until: at });
      const waves: GlWave[] = [];
      recWaves(waves, rects.length, v, box, r, tailFrom, at, tailFrom > r.from);
      for (const q of rects) {
        q.x -= box.x0;
        q.y -= box.y0;
      }
      W.shiftWaves(waves, -box.x0, -box.y0);
      tail.slot.update({ kind: "rects", rects, waves, alignY: TAIL_ALIGN });
    }
    if (commitAll !== vocalCommit) vocalCommit = commitAll;
  }
  $effect(() => {
    if (recVocals.length === 0) untrack(() => (vocalCommit = 0));
  });

  // The tip is drawn every frame, so the lap notes and key range are made only when the recording notes change (architecture 7).
  let lapCache: { recording: number; lap: number; version: number; notes: readonly LiveNote[]; range: { low: number; high: number } | null } | null = null;
  function liveOfLap(recording: number, lap: number): { notes: readonly LiveNote[]; range: { low: number; high: number } | null } {
    const c = lapCache;
    if (c && c.recording === recording && c.lap === lap && c.version === liveBook.liveVersion) return c;
    const notes = liveBook.book?.notesOf(recording, lap) ?? [];
    lapCache = { recording, lap, version: liveBook.liveVersion, notes, range: G.keyRange(G.liveShapes(notes, 0)) };
    return lapCache;
  }

  function frame(): void {
    const tick = shownTick(transport, current.telemetry, offsetUs === null ? null : performance.now() * 1000 + offsetUs);
    let scrollX = scrollTick * pxPerTick;
    // No paging while a mouse button is held: drags count px from the press, so what is held would land a page away from the pointer.
    if (follow && !pointerHeld()) {
      const next = Lanes.followScroll(tick * pxPerTick, scrollX, viewWidth);
      if (next !== scrollX) {
        scrollX = next;
        scrollTick = next / pxPerTick;
      }
    }
    placeLines(tick, scrollX);
    moveTail(tick, scrollX);
    moveVocalTails(tick, scrollX);
    showNow(tick);
  }

  // ---- Tempo and time signature at the playhead, in the folded 「テンポ ・ 拍子の変更」 row (every frame while playing; written only when the text changes) ----

  function nowText(tick: number): string {
    const at = Math.max(0, tick);
    const m = map.meterAt(at);
    return t("arrange.tempoAndSignature", { tempo: tempoText(Math.round(map.tempoAt(at) * 100) / 100), signature: `${m.num}/${m.den}` });
  }
  let now = $state("");

  /** While playing, written at most 10 times a second (writing every frame cuts the playhead rectangle and adds redraw rectangles). */
  const NOW_EVERY_MS = 100;
  let nowAt = -Infinity;
  function showNow(tick: number): void {
    if (timeline.open) return;
    const ms = performance.now();
    if (ms - nowAt < NOW_EVERY_MS) return;
    const text = nowText(tick);
    if (text === now) return;
    now = text;
    nowAt = ms;
  }
  $effect(() => {
    if (transport.state === "stopped") now = nowText(transport.position);
  });

  let lastState = "stopped";
  $effect(() => {
    const s = transport.state;
    if (lastState === "stopped" && s !== "stopped") follow = true;
    lastState = s;
  });

  $effect(() => {
    if (transport.state === "stopped") return;
    if (offsetUs === null) {
      clockOffsetUs().then(
        (v) => (offsetUs = v),
        () => {},
      );
    }
    return everyGlFrame(frame);
  });

  $effect(() => {
    void timeLine;
    void overviewLine;
    if (transport.state === "stopped") placeLines(transport.position, view.scrollX);
  });

  // ---- By hand: horizontal scroll, ruler drag, choosing clips ----

  const mac = platformOf(navigator) === "mac";
  let zoomWheel = 0;

  /** Zoom in or out sideways by `by` steps. Scrolls so that position x (px from the left edge of the visible part) stays at the same place on the screen. */
  function zoomAt(by: number, x: number): void {
    const anchor = Lanes.xToTick(view, x);
    if (!zoomArrangeBy(by)) return;
    scrollTick = Math.max(0, anchor - x / pxPerTick);
  }

  /** The wheel. With Mod held, zoom in or out sideways around the cursor (spec 3). Nothing while a mouse button is held: drags count px from the press, so what is held would slip from the pointer. */
  function wheelOn(area: () => HTMLElement | undefined) {
    return (e: WheelEvent): void => {
      if (pointerHeld()) {
        e.preventDefault();
        return;
      }
      if (mac ? e.metaKey : e.ctrlKey) {
        e.preventDefault();
        const z = G.wheelZoomSteps(zoomWheel, e.deltaY, e.deltaMode);
        zoomWheel = z.acc;
        const el = area();
        if (z.steps !== 0 && el) zoomAt(z.steps, e.clientX - el.getBoundingClientRect().left);
        return;
      }
      wheel(e);
    };
  }

  function wheel(e: WheelEvent): void {
    let dx = e.deltaX;
    let dy = e.deltaY;
    if (e.shiftKey) {
      if (dx === 0) dx = dy;
      dy = 0;
    }
    if (dx !== 0) {
      e.preventDefault();
      const unit = e.deltaMode === 1 ? metrics.px("size.row") : e.deltaMode === 2 ? viewWidth : 1;
      scrollTick = G.wheelScroll(view.scrollX, dx * unit, scrollRight) / pxPerTick;
      follow = false;
    }
    if (dy !== 0 && wheelRows(dy, e.deltaMode)) e.preventDefault();
  }

  // ---- Scroll the track rows vertically (a temporary form, the owner's decision; the head column and the lanes by the same amount; the ruler, marker and tempo rows above do not move) ----
  // The scroll position is kept only by the screen (not in the song, not in undo). It uses the browser scroll (scrollTop): rows out of view
  // are not drawn thanks to content-visibility, and WebGL marks move with their boxes (gl/engine.ts clips with the data-gl-clip box).

  let lanesView = $state<HTMLElement>();
  let headsView = $state<HTMLElement>();
  let rowsHeight = $state(0);
  let scrollY = $state(0);
  /** The height of all rows. The head column has a 「＋ トラック」 row at the bottom, so the lane side leaves the same space. */
  const rowsTotal = $derived(rows.height + metrics.px("mock.arrange.add-track"));
  const maxScrollY = $derived(Math.max(0, rowsTotal - rowsHeight));
  /** Stop at the bottom when rows decrease or the window grows taller. */
  const shownY = $derived(Math.min(scrollY, maxScrollY));
  /**
   * More tracks than the speed is promised for (docs/architecture.md 27-1): the big face and the clip names take only the rows that meet
   * three view heights (1 above, 2 below), made again when the view's top moves by a height, as `laneWindow` sideways. The takes of rows
   * further away are fetched when they come near (every take that comes in makes the picture again).
   */
  const nearRows = $derived.by(() => {
    if (rowTracks.length <= MANY_TRACKS) return { from: 0, to: rowTracks.length };
    const h = Math.max(1, rowsHeight);
    const at = Math.floor(shownY / h);
    return Lanes.rowsMeeting(dims, rowTracks.length, (at - 1) * h, (at + 2) * h);
  });
  const nearFrom = $derived(nearRows.from);
  const nearTo = $derived(nearRows.to);
  /**
   * The same for the rows in the page, here and in TrackHeads: the track rows whose spans (with the folder rows above them and
   * what is under them) meet those three view heights, and the row a press began in; an empty box as tall as the rows left
   * out stands for each run of them.
   */
  const nearSpans = $derived.by(() => {
    if (rowTracks.length <= MANY_TRACKS) return { from: 0, to: rowTracks.length };
    const h = Math.max(1, rowsHeight);
    const at = Math.floor(shownY / h);
    return spansMeeting(rows.bottoms, (at - 1) * h, (at + 2) * h);
  });
  let pressedRow = $state<number | null>(null);
  const rowEntries = new WeakMap<TrackView, Run<TrackView>>();
  const builtRows = $derived(runsKept(rowTracks, nearSpans.from, nearSpans.to, pressedRow === null ? [] : [pressedRow], rowEntries));
  const lanesOf = $derived(byKey(rows.lanes, (l) => l.track.id));
  // What an open lane shows over its line (「上」「下」, the frame of a box) is drawn in the layer of the clip names, above the lanes'
  // canvas, at the lane's top: the lane itself has content-visibility. Only the lanes on the page (built rows, the master's) hand it in.
  const laneKey = (owner: LaneOwner, lane: LaneView) => owner.id + JSON.stringify(lane.target);
  let overs = $state.raw<ReadonlyMap<string, LaneOverlayData>>(new Map());
  function overOf(owner: LaneOwner, lane: LaneView): (over: LaneOverlayData) => () => void {
    const key = laneKey(owner, lane);
    return (over) => {
      overs = new Map(overs).set(key, over);
      return () => {
        if (overs.get(key) !== over) return;
        const next = new Map(overs);
        next.delete(key);
        overs = next;
      };
    };
  }
  const overlays = $derived(
    rows.lanes.flatMap((l) => {
      const key = laneKey(l.track, l.lane);
      const over = overs.get(key);
      return over ? [{ key, over, top: l.top }] : [];
    }),
  );
  const spotsAt = $derived(byKey(folderLay.spots, (s) => s.at));
  function pressRow(e: PointerEvent): void {
    if (lanesBox) pressedRow = spanAt(rows.bottoms, e.clientY - lanesBox.getBoundingClientRect().top);
  }
  $effect(() => {
    const y = shownY;
    if (lanesView) lanesView.scrollTop = y;
    if (headsView) headsView.scrollTop = y;
  });
  const rowsScroll = (y: number) => (scrollY = Math.max(0, Math.min(y, maxScrollY)));
  // The command palette's jump: the least scroll that shows the whole row. A track in a folded folder has no row.
  $effect(() => {
    const id = reveal.track;
    if (id === null) return;
    reveal.track = null;
    const row = untrack(() => rowTracks.findIndex((x) => x.id === id));
    if (row < 0) return;
    untrack(() => {
      const top = Lanes.rowTop(dims, row);
      const bottom = top + Lanes.rowHeight(dims, row);
      if (top < shownY) rowsScroll(top);
      else if (bottom > shownY + rowsHeight) rowsScroll(bottom - rowsHeight);
    });
  });

  /** A track head is being dragged to reorder (TrackHeads). */
  let headDrag = $state(false);
  /** Scroll vertically with the wheel. Not during a clip drag, a box select or a head drag (what is held would slip from under the pointer). true if it scrolled. */
  function wheelRows(dy: number, mode: number): boolean {
    if (layout.arrangeOverview || clipDrag || boxSel || headDrag || maxScrollY <= 0) return false;
    const unit = mode === 1 ? metrics.px("size.row") : mode === 2 ? rowsHeight : 1;
    rowsScroll(shownY + dy * unit);
    return true;
  }
  function wheelHeads(e: WheelEvent): void {
    if (e.ctrlKey || e.metaKey || e.shiftKey || e.deltaY === 0) return;
    if (wheelRows(e.deltaY, e.deltaMode)) e.preventDefault();
  }

  // Scroll so that the row and bands of a track chosen by keys, or of an added track, are visible (spec 3 "Scrolling the arrange track rows vertically (the rest of 92)").
  // Do not scroll to a track chosen with the mouse. Do not scroll for play or record either.
  let seenTarget: number | null | undefined = undefined;
  let seenTracks = 0;
  /** The last input was the pointer (it was chosen with the mouse). */
  let lastByPointer = false;
  onMount(() => {
    const pointer = () => (lastByPointer = true);
    const key = () => (lastByPointer = false);
    document.addEventListener("pointerdown", pointer, true);
    document.addEventListener("keydown", key, true);
    return () => {
      document.removeEventListener("pointerdown", pointer, true);
      document.removeEventListener("keydown", key, true);
    };
  });
  $effect(() => {
    const target = song.playTarget;
    const count = rowTracks.length;
    untrack(() => {
      const row = rowTracks.findIndex((tr) => tr.id === target);
      const added = count > seenTracks;
      if (seenTarget !== undefined && (added || (target !== seenTarget && !lastByPointer)) && row >= 0) {
        rowsScroll(G.revealRange(rows.tops[row]!, rows.bottoms[row]!, shownY, rowsHeight));
      }
      seenTarget = target;
      seenTracks = count;
    });
  });

  // The band 「いいとこ取り」 just opened: its track's row and the band come into view.
  $effect(() => {
    const open = compBand.clip;
    untrack(() => {
      const row = comp && open !== null ? rowTracks.indexOf(comp.track) : -1;
      if (row >= 0) rowsScroll(G.revealRange(rows.tops[row]!, rows.tops[row]! + rows.heights[row]! + (compRows?.height ?? 0), shownY, rowsHeight));
    });
  });

  let drag: { d: Ruler.RulerDrag; downX: number; left: number; letGo: () => void } | null = null;
  const still = () => metrics.px("space.1");

  function rulerDown(e: PointerEvent): void {
    // While recording or counting in, core takes neither a loop range nor a move of the play position.
    if (e.button !== 0 || busy) return;
    const ruler = e.currentTarget as HTMLElement;
    const left = ruler.getBoundingClientRect().left;
    const x = e.clientX - left;
    const letGo = holdPointer(ruler, e, { move: rulerMove, end: (how, ev) => (how === "up" && ev ? rulerUp(ev) : rulerCancel()) });
    drag = { d: Ruler.startRulerDrag(view, x, map, songLoop, metrics.px("space.2")), downX: x, left, letGo };
  }
  function rulerMove(e: PointerEvent): void {
    if (!drag) return;
    const x = e.clientX - drag.left;
    if (Math.abs(x - drag.downX) >= still()) preview = Ruler.dragRange(drag.d, view, x, map);
  }
  function rulerUp(e: PointerEvent): void {
    if (!drag) return;
    drag.letGo();
    const step = e.shiftKey ? null : rulerLine;
    const command = Ruler.rulerCommand(drag.d, view, drag.downX, e.clientX - drag.left, map, still(), step);
    drag = null;
    if (command.type === "locate") preview = null;
    const before = current.rev;
    // If the range does not change, no diff comes, so the look is cleared by the rev of the reply.
    void send(command).then((rev) => {
      if (rev === before && !drag) preview = null;
    });
  }
  /** Snap to the lines visible on the ruler: beats if beat lines are visible, usually bars, numbered bars when thinned. */
  function rulerLine(at: number): number {
    if (gridBeats) return snapToStep(map, at, 0);
    const every = barLabelEvery;
    const m = map.meterAt(Math.max(0, at));
    const line = Math.round((m.bar + (Math.max(0, at) - m.barTick) / ticksPerBar(m)) / every) * every;
    return map.tickOfBar(line);
  }
  function rulerCancel(): boolean {
    if (!drag) return false;
    drag.letGo();
    drag = null;
    preview = null;
    return true;
  }
  // Esc: cancel the loop range drag and go back to the old range (spec 4).
  onMount(() => onDragCancel(rulerCancel));
  onDestroy(() => drag?.letGo());

  // Press a clip: choose it. Press and move: move (copy with Alt); on a left or right edge (part.clip.edge), the length. While recording and during count-in, only choose.
  const busy = $derived(transport.state === "recording" || transport.state === "countIn");
  let lanesBox = $state<HTMLElement>();
  let laneCursor = $state<CD.ArrangeCursor>("default");
  let readingAt = $state<{ x: number; y: number } | null>(null);
  let readingW = $state(0);
  let readingH = $state(0);

  function lanePoint(e: MouseEvent): { x: number; y: number } {
    const r = lanesBox!.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  }
  /** The repeat handle: space.3 wide at the right end of the name strip; none on a clip too narrow for the take tag. */
  const repeatGrip = $derived({ width: metrics.px("space.3"), minClip: tagMin });
  /** The fade handles of an audio clip come before the repeat handle (AudioClipHandles takes their press first). */
  function onFadeHandle(hit: CD.ClipHit, p: { x: number; y: number }): boolean {
    const shape = audioShapeOf(hit.clip);
    if (!shape || hit.clip.audio!.state === "missing") return false;
    const box = Lanes.clipBox(view, dims, hit.row, hit.clip.start, hit.clip.end);
    return (["fadeIn", "fadeOut"] as const).some((edge) => {
      const b = fadeHandleBox(view, dims, box, shape, edge, handleSize);
      return p.x >= b.x0 && p.x < b.x1 && p.y >= b.y0 && p.y < b.y1;
    });
  }
  function hitAt(p: { x: number; y: number }): CD.ClipHit | null {
    const hit = CD.clipHit(view, dims, rowTracks, p.x, p.y, metrics.px("part.clip.edge"), repeatGrip);
    return hit?.repeat && onFadeHandle(hit, p) ? { ...hit, repeat: false } : hit;
  }
  /** The clip whose repeat handle the pointer is on (the ⟳ shows there). */
  let repeatHover = $state<number | null>(null);
  const dragInput = (shift: boolean): CD.DragInput => ({
    view,
    dims,
    tracks: rowTracks,
    all: song.tracks,
    step: shift ? null : perBar,
    snap: (tick: number) => nearestBarTick(map, tick),
    stillPx: still(),
  });

  /** The ends of a drag over the band 「いいとこ取り」 (and a lyric line, a chord or a key change moved) go to the grid lines in view: beats when they are drawn, else bars. */
  const compSnap = (tick: number) => (gridBeats ? nearestBeatTick(map, tick) : nearestBarTick(map, tick));

  /** Press in an empty place and move to select by a box. x0, y0 are the pressed place; add is Shift. */
  let boxSel = $state<{ x0: number; y0: number; x: number; y: number; moved: boolean; add: boolean } | null>(null);
  const boxFrame = $derived(
    boxSel?.moved
      ? { x: Math.min(boxSel.x0, boxSel.x), y: Math.min(boxSel.y0, boxSel.y), w: Math.abs(boxSel.x - boxSel.x0), h: Math.abs(boxSel.y - boxSel.y0) }
      : null,
  );
  /** Pressed one of several selected clips. If released without moving, select only that one. */
  let clickedOnly: number | null = null;
  /** Lets go of the pointer held by a box select or a clip drag. */
  let lanesLetGo: (() => void) | null = null;
  function holdLanes(lanes: HTMLElement, e: PointerEvent): void {
    lanesLetGo = holdPointer(lanes, e, { move: lanesMove, end: (how, ev) => (how === "up" && ev ? lanesUp(ev) : cancelClipDrag()) });
  }
  function letGoLanes(): void {
    lanesLetGo?.();
    lanesLetGo = null;
  }

  function lanesDown(e: PointerEvent): void {
    if (e.button !== 0) return;
    const p = lanePoint(e);
    const hit = hitAt(p);
    clickedOnly = null;
    pickClips();
    const lanes = e.currentTarget as HTMLElement;
    if (!hit) {
      boxSel = { x0: p.x, y0: p.y, x: p.x, y: p.y, moved: false, add: e.shiftKey };
      holdLanes(lanes, e);
      return;
    }
    const id = hit.clip.id;
    const had = current.state!.arrange.selectedClips;
    let ids: readonly number[];
    if (e.shiftKey) {
      send({ type: "selectClips", clips: [id], mode: "add" });
      ids = had.includes(id) ? had : [...had, id];
    } else if (had.includes(id)) {
      ids = had;
      if (had.length > 1 || selected !== id) clickedOnly = id;
    } else {
      send({ type: "selectClip", clip: id });
      ids = [id];
    }
    if (busy) {
      if (clickedOnly !== null) send({ type: "selectClip", clip: clickedOnly });
      clickedOnly = null;
      return;
    }
    clipPending = null;
    clipDrag = CD.startClipDrag(hit, p.x, p.y, { shift: e.shiftKey, alt: e.altKey }, CD.groupOf(rowTracks, ids));
    laneCursor = CD.clipDragCursor(clipDrag);
    holdLanes(lanes, e);
  }
  /** A move over the clip area while nothing is held there (a held drag hears its moves through holdLanes). */
  function lanesHover(e: PointerEvent): void {
    if (!boxSel && !clipDrag) lanesMove(e);
  }
  function lanesMove(e: PointerEvent): void {
    const p = lanePoint(e);
    const b = boxSel;
    if (b) {
      const moved = b.moved || Math.hypot(p.x - b.x0, p.y - b.y0) >= still();
      boxSel = { ...b, x: p.x, y: p.y, moved };
      return;
    }
    const d = clipDrag;
    if (!d) {
      const hit = busy ? null : hitAt(p);
      laneCursor = CD.hoverCursor(hit, e.altKey);
      repeatHover = hit?.repeat ? hit.clip.id : null;
      return;
    }
    const next = CD.dragClipTo(d, dragInput(e.shiftKey), p.x, p.y, { shift: e.shiftKey, alt: e.altKey });
    if (next !== d) {
      clipDrag = next;
      dragReading.text = CD.clipDragReading(next, map);
      laneCursor = CD.clipDragCursor(next);
    }
    const r = timeBox!.getBoundingClientRect();
    readingAt = dragReading.text ? { x: e.clientX - r.left, y: e.clientY - r.top } : null;
  }
  function lanesUp(e: PointerEvent): void {
    letGoLanes();
    const b = boxSel;
    if (b) {
      boxSel = null;
      const p = lanePoint(e);
      if (b.moved) {
        const clips = CD.clipsInBox(view, dims, rowTracks, b.x0, b.y0, p.x, p.y);
        send({ type: "selectClips", clips, mode: b.add ? "add" : "replace" });
      } else if (!b.add && (selectedSet.size > 0 || selected !== null)) {
        send({ type: "selectClip", clip: null });
      }
      return;
    }
    const d = clipDrag;
    if (!d) return;
    clipDrag = null;
    if (d.kind === "repeat") repeatHover = null;
    dragReading.text = null;
    readingAt = null;
    if (!d.press.moved && clickedOnly !== null) send({ type: "selectClip", clip: clickedOnly });
    clickedOnly = null;
    const command = CD.clipDragCommand(d, rowTracks, song.tracks);
    if (!command) return;
    clipPending = d;
    pendingRev = null;
    void send(command).then((rev) => (pendingRev = rev ?? -Infinity));
  }
  function cancelClipDrag(): boolean {
    letGoLanes();
    if (boxSel) {
      boxSel = null;
      return true;
    }
    if (!clipDrag) return false;
    clipDrag = null;
    clickedOnly = null;
    repeatHover = null;
    dragReading.text = null;
    readingAt = null;
    laneCursor = "default";
    return true;
  }
  onMount(() => onDragCancel(cancelClipDrag));
  onDestroy(cancelClipDrag);
  $effect(() => {
    if (clipDrag && !CD.dragShown(clipDrag, rowTracks)) untrack(cancelClipDrag);
  });

  /** Where the ⟳ shows: the handle under the pointer, or the one held. */
  const repeatMark = $derived.by(() => {
    const id = clipDrag?.kind === "repeat" ? clipDrag.clip.id : repeatHover;
    if (id === null || busy) return null;
    for (const [row, track] of rowTracks.entries()) {
      const clip = track.clips.find((c) => c.id === id);
      if (!clip) continue;
      const g = CD.repeatGripBox(dims, Lanes.clipBox(view, dims, row, clip.start, clip.end), repeatGrip);
      return g && g.x1 > 0 && g.x0 < view.width ? g : null;
    }
    return null;
  });

  // ---- The box of 「くり返す…」: at the end of the block, on the name strip of the clip it sits on ----

  let repeatW = $state(0);
  const repeating = $derived.by(() => {
    const ids = repeatBox.clips;
    if (ids === null) return null;
    const group = CD.groupOf(rowTracks, ids);
    if (group.length === 0) return null;
    const { last } = CD.repeatBlock(group);
    // The clip right-clicked, else the upper one of those that end last.
    const on = group.find((g) => g.clip.id === repeatBox.at) ?? group.find((g) => g.clip.end === last)!;
    const box = Lanes.clipBox(view, dims, rowOf(on.track), on.clip.start, on.clip.end);
    const x = Math.min(Math.max(Lanes.tickToX(view, last), 0), Math.max(0, view.width - repeatW));
    return { clips: group.map((g) => g.clip.id), x, y: box.y0 + dims.mark + dims.hair };
  });
  let repeatDraft = $state("");
  let repeatField = $state<HTMLInputElement>();
  let repeatFor: number[] | null = null;
  const repeatBroken = $derived(repeatCountOf(repeatDraft) === null);
  $effect(() => {
    const ids = repeatBox.clips;
    if (ids === repeatFor) return;
    repeatFor = ids;
    if (ids === null) return;
    repeatDraft = String(REPEAT_COUNT_DEFAULT);
    void nextTick().then(() => {
      repeatField?.focus();
      repeatField?.select();
    });
  });
  // Recording starting, the clips going away, or the arrange folding into the overview closes the box.
  $effect(() => {
    if (repeatBox.clips !== null && (busy || layout.arrangeOverview || !repeating)) closeRepeatBox();
  });
  // While the box is open, the status line says what Enter does (as during the drag).
  $effect(() => {
    if (!repeating) return;
    const count = repeatCountOf(repeatDraft);
    dragReading.text = count === null ? null : t("arrange.readRepeat", { count });
    return () => {
      dragReading.text = null;
    };
  });
  onDestroy(closeRepeatBox);
  function repeatKey(e: KeyboardEvent, clips: number[]): void {
    if (e.isComposing) return;
    const count = repeatCountOf(repeatDraft);
    if (e.key === "Enter") {
      // A box that is not a whole number stays open.
      if (count !== null) {
        closeRepeatBox();
        send({ type: "repeatClips", clips, count });
      }
    } else if (e.key === "Escape") {
      closeRepeatBox();
    } else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
      const by = (e.key === "ArrowUp" ? 1 : -1) * (e.shiftKey ? 10 : 1);
      repeatDraft = String(Math.min(REPEAT_COUNT_MAX, Math.max(1, (count ?? REPEAT_COUNT_DEFAULT) + by)));
    } else {
      return;
    }
    e.preventDefault();
    e.stopPropagation();
  }

  // ---- Context menu. Right-clicking something not selected selects only it, then opens ----

  const platform = platformOf(navigator);
  const modKey = (letter: string) => `${platform === "mac" ? t("key.cmd") : t("key.ctrl")} ${letter}`;
  const shiftKey = (letter: string) => `${t("key.shift")} ${letter}`;
  const menuRow = (label: MenuRow["label"], usable: boolean, run: () => void, key?: string): MenuRow => ({ kind: "row", label, key, usable, run });
  /** A row that is the operation `op` (its label, unless named): the operation does to what is chosen what the row does. */
  const opMenuRow = (label: MenuRow["label"], usable: boolean, run: () => void, key?: string, op: string = label): MenuRow => ({ ...menuRow(label, usable, run, key), op });
  /** The selection when a row is pressed (any change from the right-click has arrived by then). */
  const chosen = () => current.state!.arrange.selectedClips;

  /** While recording and during count-in, rows that change the song cannot be used. `pasteOn`: the selected track once the right-click has arrived (what 「貼りつけ」 pastes onto). */
  function clipMenu(clip: ClipView, at: number, ids: readonly number[], pasteOn: TrackView | undefined, menuAt: BoxAt): MenuEntry[] {
    const change = !busy;
    const keys = clip.audio === null;
    const open = () => {
      if (!pianoRollOpen) send({ type: "toggleBand", band: "pianoRoll" });
    };
    const cutAt = splitTick(clip, rulerLine(at));
    // A clip with 「いいとこ取り」 keeps its takes, and is neither turned round nor measured: it plays parts of several takes.
    const comped = clip.comp.length > 0;
    const whileComp = comped ? t("comp.notWhileComp") : undefined;
    // With the take rows of an audio clip: the band opens under the track; pressing it for the clip whose band is open closes it.
    const tableOpen = current.state?.workspace.takeTable?.clip === clip.id;
    const compRows: MenuEntry[] = clip.audio
      ? [
          {
            ...opMenuRow("menu.comp", compable(clip), () => (compBand.clip === clip.id ? closeComp() : openComp(clip.id))),
            checked: compBand.clip === clip.id,
            hint: compable(clip) ? undefined : t("comp.needsTakes"),
          },
          // The take table of the clip; pressing it for the clip whose table is open closes it.
          {
            ...opMenuRow("takeTable.open", compable(clip), () => send(tableOpen ? { type: "closeTakeTable" } : { type: "openTakeTable", clip: clip.id })),
            checked: tableOpen,
            hint: compable(clip) ? undefined : t("comp.needsTakes"),
          },
        ]
      : [];
    // At the bottom of an audio clip's menu (spec 3 "While the sound is being made"); Rust takes the vocal clips among the chosen.
    const audioRows: MenuEntry[] = clip.audio
      ? [
          { kind: "separator" },
          { ...opMenuRow("menu.reverse", change && !comped, () => send({ type: "reverseClips", clips: chosen() })), hint: whileComp },
          { ...opMenuRow("menu.normalize", change && !comped, () => send({ type: "normalizeClips", clips: chosen() })), hint: whileComp },
        ]
      : [];
    // What the clip sounds becomes a sound of a new keys track; above the rows that stay at the bottom.
    const samplerRows: MenuEntry[] = clip.audio
      ? [
          { kind: "separator" },
          {
            ...opMenuRow("menu.makeSampler", change && !comped, () => {}),
            hint: whileComp,
            sub: SAMPLER_LAYOUTS.map(([layout, label]) => menuRow(label, change && !comped, () => send({ type: "makeSampler", clip: clip.id, layout }))),
          },
        ]
      : [];
    // At the bottom of a keys clip's menu; Rust takes the keys clips among the chosen, of one track.
    const keysRows: MenuEntry[] = keys
      ? [{ kind: "separator" }, opMenuRow("menu.bounceClips", change && bounceable(song.tracks, ids), () => send({ type: "bounceToAudio", clips: chosen() }))]
      : [];
    // Of the pressed clip, keys or audio; one step once the audio is heard.
    const grooveRows: MenuEntry[] = [{ kind: "separator" }, opMenuRow("menu.extractGroove", change, () => send({ type: "extractGroove", clip: clip.id }))];
    return [
      ...(keys ? ([opMenuRow("menu.openInPianoRoll", true, open, t("key.pianoRoll"), "arrange.openInPianoRoll"), { kind: "separator" }] satisfies MenuEntry[]) : []),
      opMenuRow("menu.cut", change, () => send({ type: "cutClips", clips: chosen() }), modKey(t("key.cut"))),
      opMenuRow("menu.copy", true, () => send({ type: "copyClips", clips: chosen() }), modKey(t("key.copy"))),
      opMenuRow("menu.paste", change && pasteable(current.state!, pasteOn), () => send({ type: "pasteClips", to: null }), modKey(t("key.paste"))),
      opMenuRow("menu.duplicate", change, () => send({ type: "duplicateClips", clips: chosen() }), modKey(t("key.duplicate"))),
      opMenuRow("menu.repeatClips", change, () => openRepeatBox(chosen(), clip.id), modKey(t("key.repeatClips"))),
      opMenuRow("menu.delete", change, () => send({ type: "deleteSelected" }), t("key.delete")),
      { kind: "separator" },
      menuRow("menu.splitHere", change && cutAt !== null, () => cutAt !== null && send({ type: "splitClipAt", clip: clip.id, tick: cutAt })),
      opMenuRow("menu.join", change && joinable(song.tracks, ids), () => send({ type: "joinClips", clips: chosen() }), modKey(t("key.join")), "menu.joinClips"),
      opMenuRow("menu.renameClip", change, () => startClipRename(clip.id), t("key.renameTrack")),
      // No step, so usable while recording too.
      aiPointMenuRow(current.state!, menuAt, send),
      { kind: "separator" },
      opMenuRow("menu.nextTake", change && clip.takes > 1, () => send({ type: "stepTake", delta: 1, clip: clip.id }), t("key.take")),
      opMenuRow("menu.prevTake", change && clip.takes > 1, () => send({ type: "stepTake", delta: -1, clip: clip.id }), shiftKey(t("key.take"))),
      { ...opMenuRow("menu.deleteTake", change && clip.takes > 1 && !comped, () => send({ type: "deleteTake", clip: clip.id })), hint: whileComp },
      { ...opMenuRow("menu.deleteOtherTakes", change && clip.takes > 1 && !comped, () => send({ type: "deleteOtherTakes", clip: clip.id })), hint: whileComp },
      ...compRows,
      ...grooveRows,
      ...samplerRows,
      ...audioRows,
      ...keysRows,
    ];
  }

  /**
   * Double press (spec 3): on a clip's name strip, the name box; on the wave of an audio clip, that track's row
   * to 160 and back; on an empty place of a keyboard track, a new clip there (Rust snaps it to the bar).
   * An empty place of a vocal track does nothing.
   */
  function lanesDouble(e: MouseEvent): void {
    if (e.button !== 0 || clipDrag || boxSel) return;
    const p = lanePoint(e);
    const hit = hitAt(p);
    if (!hit) {
      const track = rowTracks[Lanes.trackRowAt(dims, p.y)];
      if (track && track.kind.kind === "keys" && !busy) send({ type: "createClip", track: track.id, tick: Math.max(0, Math.round(Lanes.xToTick(view, p.x))) });
      return;
    }
    const box = Lanes.clipBox(view, dims, hit.row, hit.clip.start, hit.clip.end);
    if (p.y < box.y0 + dims.mark + dims.nameH) {
      if (!busy) startClipRename(hit.clip.id);
      return;
    }
    if (hit.clip.audio === null) return;
    const track = rowTracks[hit.row];
    if (track) send({ type: "setTallTrack", track: track.id });
  }

  function lanesContext(e: MouseEvent): void {
    e.preventDefault();
    // The name box is a text box: its menu is the text menu (ContextMenu.svelte).
    if (clipDrag || boxSel || e.target instanceof HTMLInputElement) return;
    const p = lanePoint(e);
    const hit = hitAt(p);
    const at = Math.max(0, Lanes.xToTick(view, p.x));
    if (hit) {
      pickClips();
      const had = selectedSet.has(hit.clip.id);
      if (!had) send({ type: "selectClip", clip: hit.clip.id });
      // A clip not selected yet is selected now, which makes its track the selected one.
      const pasteOn = had ? song.tracks.find((t) => t.id === song.playTarget) : rowTracks[hit.row];
      openContextMenu(e.clientX, e.clientY, clipMenu(hit.clip, at, had ? current.state!.arrange.selectedClips : [hit.clip.id], pasteOn, { x: e.clientX, y: e.clientY }));
      return;
    }
    // Move the pressed place to the same grid as clip moves (usually 1 bar). Not with Shift.
    const track = rowTracks[Lanes.trackRowAt(dims, p.y)];
    const tick = e.shiftKey ? Math.round(at) : Math.max(0, nearestBarTick(map, at));
    const paste = () => {
      if (track) send({ type: "pasteClips", to: { track: track.id, tick } });
    };
    const more: MenuEntry[] = !track
      ? []
      : track.kind.kind === "keys"
        ? [menuRow("menu.createClipHere", !busy, () => send({ type: "createClip", track: track.id, tick: Math.round(at) }))]
        : [opMenuRow("menu.importAudio", !busy, () => send({ type: "importAudio", track: track.id }))];
    openContextMenu(e.clientX, e.clientY, [
      menuRow("menu.paste", !busy && pasteable(current.state!, track), paste, modKey(t("key.paste"))),
      ...more,
    ]);
  }

  /** The pointer of a part's reading in place (client coordinates), or null: the reading of an automation lane is this box, drawn above the lanes' canvas. */
  function onreading(at: { x: number; y: number } | null): void {
    const r = at && timeBox ? timeBox.getBoundingClientRect() : null;
    readingAt = at && r ? { x: at.x - r.left, y: at.y - r.top } : null;
  }
  const readingBox = $derived.by(() => {
    if (!readingAt || !dragReading.text) return null;
    const off = metrics.px("part.reading.offset");
    return { left: Math.max(0, readingAt.x - off - readingW), top: Math.max(0, readingAt.y - off - readingH) };
  });

  const lineRec = $derived(transport.state === "countIn" || transport.state === "recording");

  // ---- Horizontal bar ----

  let timeBox = $state<HTMLElement>();
  const lastTick = $derived(TimeBars.songEnd(song.tracks, song.loopRange));
  const scrollRight = $derived(G.scrollMax(lastTick, transport.position, { pxPerTick, width: viewWidth }));
  function barScroll(offset: number): void {
    scrollTick = offset / pxPerTick;
    follow = false;
  }

  /** Where Mod + and Mod − go (see focus in state/view.svelte.ts). Pressing the arrange sends them to the arrange. */
  function focusArrange(): void {
    prView.focus = "arrange";
  }
</script>

{#snippet termed(text: string, word: string)}{#each termParts(text, word) as piece, j (j)}{#if piece.term}<span use:term={word}
        >{piece.text}</span
      >{:else}{piece.text}{/if}{/each}{/snippet}

{#if layout.arrangeOverview}
  <section class="overview" style:height="{height}px" onwheel={wheelOn(() => overviewSlot)} onpointerdowncapture={focusArrange}>
    <div class="overview-label">
      <span class="m-lbl">{@render termed(t("arrange.overview"), "アレンジ")}</span>
    </div>
    <div
      class="overview-slot"
      role="presentation"
      use:glRegion={"overview"}
      bind:this={overviewSlot}
      bind:clientWidth={overviewWidth}
      bind:clientHeight={overviewHeight}
      onpointerdown={frameDown}
    >
      <div class="fill" use:glSlot={{ kind: "rects", rects: overviewLines.rects, shiftX: view.scrollX - overviewLines.from }}></div>
      {#if prRange}<div class="fill" use:glSlot={{ kind: "rects", rects: rangeFrame }}></div>
      {:else}<div class="fill" use:glSlot={{ kind: "overview" }}></div>{/if}
      <div class="play-line" class:rec={lineRec} style:--reach="{lineReach}px" bind:this={overviewLine}></div>
    </div>
    <div class="layer">{@render children?.()}</div>
    {#if keysHere}<div class="focus-mark" data-test="arrange-focus-mark"></div>{/if}
  </section>
{:else}
  <section
    class="arrange"
    style:height="{height}px"
    onpointerdowncapture={focusArrange}
  >
    <div class="head" onwheel={wheelHeads}>
      <div class="row title-row">
        <span class="m-name" use:term={"アレンジ"}>{t("arrange.title")}</span>
        <span class="zoom">
          <button class="m-btn zoom-btn m-focus-in" aria-label={t("zoom.out")} onclick={() => zoomArrangeBy(-1)}>{t("zoom.outMark")}</button>
          <button class="m-btn zoom-btn m-focus-in" aria-label={t("zoom.in")} onclick={() => zoomArrangeBy(1)}>{t("zoom.inMark")}</button>
        </span>
        <span class="m-lbl" use:term={"グリッド"}>{t("arrange.grid")} <span class="m-num m-hi">{gridText(0, false)}</span></span>
      </div>
      <!-- The section lane, above 「コード」, while the song has a section. -->
      {#if sectionsLane}
        <div class="row" data-test="sections-head">
          <span class="m-lbl">{t("arrange.sections")}</span>
          <button
            class="m-btn m-focus-in"
            aria-pressed={sectionOrder.open !== null}
            aria-disabled={busy}
            onclick={(e) => {
              if (busy) return;
              const r = e.currentTarget.getBoundingClientRect();
              openSectionOrder(timeline.sections.boxes, { x: r.left, y: r.bottom });
            }}
            data-test="sections-order">{t("sections.order")}</button
          >
        </div>
      {/if}
      <!-- 「コード」 right under the ruler, 「歌詞」 under it (user). -->
      {#if layout.chordsLane}
        <div class="row" data-test="chords-head"><span class="m-lbl">{t("arrange.chords")}</span></div>
      {/if}
      {#if layout.lyricsLane}
        <div class="row" data-test="lyrics-head"><span class="m-lbl">{t("arrange.lyrics")}</span></div>
      {/if}
      <div class="row">
        <span class="m-lbl" use:term={"マーカー"}>
          {#if shownLoop}
            {#each textParts("arrange.markerLoop", { range: `${shownLoop.from}–${shownLoop.to}` }) as part, i (i)}
              {#if part.hole}<span class="m-num loop-range">{part.text}</span>{:else}{part.text}{/if}
            {/each}
          {:else}
            {t("arrange.marker")}
          {/if}
        </span>
      </div>
      <div class="tempo-head" class:open={timeline.open}>
        <button
          class="m-plain row tempo-toggle"
          aria-expanded={timeline.open}
          data-test="tempo-toggle"
          onclick={() => send({ type: "setTimelineOpen", open: !timeline.open })}
        >
          <span class:m-lbl={!timeline.open}>{timeline.open ? "▾" : "▸"}</span>
          <span class:m-lbl={!timeline.open} use:term={"テンポの変更"}>{t("arrange.tempoChanges")}</span>
          <span class="m-spacer"></span>
          <span class="m-num m-lbl">{t("arrange.changeCount", { count: changeCount(timeline, map) })}</span>
        </button>
        {#if timeline.open}
          {@const sum = summaries(timeline)}
          <div class="tempo-sums">
            <span class="m-lbl" data-test="tempo-summary">{sum.tempo}</span>
            <span class="m-lbl" data-test="meter-summary">{sum.meter}</span>
          </div>
        {/if}
      </div>
      <div class="heads-view" bind:this={headsView} use:glRegion={"trackMeters"}>
        <TrackHeads bind:reordering={headDrag} near={nearSpans} />
      </div>
    </div>

    <div class="time" bind:this={timeBox} bind:clientWidth={timeWidth} onwheel={wheelOn(() => timeBox)}>
      <div
        class="ruler bars"
        role="presentation"
        onpointerdown={rulerDown}
      >
        <div class="bar-strip" style:transform="translateX({-view.scrollX}px)">
          {#each barNumbers as b (b.n)}
            <span class="m-num m-lbl bar-number" style:left="{b.x}px">{b.n}</span>
          {/each}
        </div>
        {#if shownLoop}
          <div class="loop-mark" style:left="{loopX(shownLoop.start)}px" style:width="{loopX(shownLoop.end) - loopX(shownLoop.start)}px"></div>
        {/if}
        <FadeBox tracks={song.tracks} {view} shut={busy || layout.arrangeOverview} />
        <PunchRange {view} range={song.punchRange} on={song.punchOn} {busy} snap={rulerLine} />
      </div>
      {#if sectionsLane}
        <SectionsRow {view} {map} lane={timeline.sections} {busy} />
        <SectionOrderBox />
      {/if}
      {#if layout.chordsLane}
        <ChordsRow
          {view}
          {map}
          lane={timeline.chords}
          selected={timeline.selected}
          {busy}
          snap={compSnap}
          scale={current.state!.pianoRoll.scale}
          tracks={song.tracks}
        />
      {/if}
      {#if layout.lyricsLane}
        <LyricsRow {view} {map} lyrics={timeline.lyrics} selected={timeline.selected} {busy} snap={compSnap} />
      {/if}
      <MarkerRow {view} {map} {timeline} {busy} />
      <!-- The tempo band lines and points are drawn on the same arrangeLanes sheet as the clips (no extra slot). The slot box holds the band and the clip area. -->
      <div class="lanes-wrap" use:glRegion={"arrangeLanes"}>
      <TempoBand {view} {map} {timeline} {now} {busy} />
      <div class="lanes-box">
      <div class="lanes-view" data-gl-clip bind:this={lanesView} bind:clientHeight={rowsHeight} use:glSlot={{ kind: "gridLines", lines: gridLines, beats: gridBeats }}>
      <div
        class="lanes"
        role="presentation"
        data-tip-through-root
        bind:this={lanesBox}
        style:cursor={laneCursor}
        onpointerdown={lanesDown}
        onpointerdowncapture={pressRow}
        onpointermove={lanesHover}
        onpointerupcapture={() => (pressedRow = null)}
        onpointercancelcapture={() => (pressedRow = null)}
        onpointerleave={() => (repeatHover = clipDrag ? repeatHover : null)}
        oncontextmenu={lanesContext}
        ondblclick={lanesDouble}
      >
        {#each builtRows as b (b.kind === "gap" ? `gap-${b.at}` : b.item.id)}
          {#if b.kind === "gap"}
            <div style:height="{spansHeight(rows.bottoms, b.at, b.count)}px"></div>
          {:else}
            {@const track = b.item}
            {#each spotsAt.get(b.at) ?? [] as f (f.folder.id)}
              <div class="folder-row" data-test="folder-row-time"></div>
            {/each}
            <div class="lane" style:height={track.id === current.state!.arrange.tallTrack ? `${metrics.px("part.track.vocal")}px` : null}></div>
            {#if clash && clash.track === track.id}
              <ClashStrip {clash} tracks={song.tracks} {view} {map} {busy} />
            {/if}
            {#if comp && comp.track.id === track.id}
              <CompBand band={comp} {view} {map} {busy} snap={compSnap} {waveBook} {waveSizes} />
            {/if}
            {#each lanesOf.get(track.id) ?? [] as l (JSON.stringify(l.lane.target))}
              <AutoLane {track} lane={l.lane} {view} {map} {busy} {onreading} onover={overOf(track, l.lane)} />
            {/each}
            {#if showsAddRow(track)}<div class="add-row"></div>{/if}
          {/if}
        {/each}
        {#each spotsAt.get(rowTracks.length) ?? [] as f (f.folder.id)}
          <div class="folder-row" data-test="folder-row-time"></div>
        {/each}
        {#if masterLanes && rows.master}
          {#if rows.master.folded}
            <div class="add-row" data-test="master-lane-folded"></div>
          {:else}
            <AutoLane track={masterLanes} lane={masterLanes.lanes[0]!} {view} {map} {busy} {onreading} onover={overOf(masterLanes, masterLanes.lanes[0]!)} />
          {/if}
        {/if}
        <div class="fill" use:glSlot={{ kind: "rects", rects: lanePicture.rects, waves: laneWaves, shiftX: view.scrollX - lanePicture.from }}></div>
        <div class="rec-host" use:glRegion={"recordingClip"}>
          {#each rows.lanes as l (l.track.id + JSON.stringify(l.lane.target))}
            <WriteLine track={l.track} lane={l.lane} top={l.top} {view} />
          {/each}
          {#if rec}
            <div class="rec-tail" use:recordingTail></div>
          {/if}
          {#each recVocals as v (v.track)}
            <div class="rec-tail" data-test="vocal-rec-tail" use:vocalTail={v.track}></div>
          {/each}
          {#if livePicture}
            {@const at = livePicture.place}
            <div
              class="drag-clip"
              data-test="audio-live"
              style:left="{at.left}px"
              style:top="{at.top}px"
              style:width="{at.width}px"
              style:height="{at.height}px"
              use:glSlot={{ kind: "rects", rects: livePicture.rects, waves: livePicture.waves }}
            ></div>
          {/if}
          {#if dragPicture}
            {@const at = dragPicture.place}
            <div
              class="drag-clip"
              style:left="{at.left}px"
              style:top="{at.top}px"
              style:width="{at.width}px"
              style:height="{at.height}px"
              style:transform={dragShift}
              use:draggedClip
            ></div>
          {/if}
        </div>
        <div class="labels">
          {#each overlays as o (o.key)}
            <LaneOverlay over={o.over} top={o.top} />
          {/each}
          {#each labels as c (c.id)}
            <div class="clip-label" style:left="{c.x}px" style:top="{c.y}px" style:width="{c.w}px">
              {#if c.mark === "square"}
                <span class="take-square"></span>
              {:else}
                {#if c.mark === "tag"}
                  <span class="m-num take-tag" class:selected={c.selected}>{t("arrange.takeTag", { take: c.take, takes: c.takes })}</span>
                {/if}
                <span class="clip-name" data-tip-through>{c.name}</span>
                {#each c.marks as mark, i (i)}<span class="m-num clip-mark">{mark}</span>{/each}
              {/if}
            </div>
          {/each}
          {#if rec && recShown}
            {@const row = rowOf(rec.track)}
            <div
              class="clip-label recording"
              bind:this={recLabel}
              style:left="{Math.max(Lanes.tickToX(view, recShown.lapFrom), 0) + dims.hair}px"
              style:top="{Lanes.rowTop(dims, row) + dims.inset + dims.mark}px"
            >
              {overdubName === null ? t("arrange.recordingClip", { take: rec.take }) : t("arrange.overdubClip", { clip: overdubName })}
            </div>
          {/if}
          {#each recVocals as v (v.track)}
            {@const row = rowOf(v.track)}
            {#if row >= 0}
              <div
                class="clip-label recording"
                data-test="vocal-rec-label"
                use:vocalLabel={v.track}
                style:left="{Math.max(Lanes.tickToX(view, v.from), 0) + dims.hair}px"
                style:top="{Lanes.rowTop(dims, row) + dims.inset + dims.mark}px"
              >
                {t("arrange.recordingVocalClip", { track: rowTracks[row]!.name, take: v.take })}
              </div>
            {/if}
          {/each}
          {#each dragPicture?.labels ?? [] as c (c.id)}
            <div class="clip-label" style:left="{c.x}px" style:top="{c.y}px" style:width="{c.w}px" style:transform={dragShift}>
              {#if c.mark === "square"}
                <span class="take-square"></span>
              {:else}
                {#if c.mark === "tag"}
                  <span class="m-num take-tag selected">{t("arrange.takeTag", { take: c.take, takes: c.takes })}</span>
                {/if}
                <span class="clip-name" data-tip-through>{c.name}</span>
                {#each c.marks as mark, i (i)}<span class="m-num clip-mark">{mark}</span>{/each}
              {/if}
            </div>
          {/each}
          {#if repeatMark}
            <div
              class="repeat-mark"
              data-test="repeat-mark"
              style:left="{repeatMark.x0}px"
              style:top="{repeatMark.y0 + dims.mark}px"
              style:width="{repeatMark.x1 - repeatMark.x0}px"
              style:height="{repeatMark.y1 - repeatMark.y0 - dims.mark}px"
            >
              {t("arrange.repeatMark")}
            </div>
          {/if}
        </div>
        {#if repeating}
          {@const ids = repeating.clips}
          <div
            class="repeat-box"
            role="presentation"
            data-over-clips
            style:left="{repeating.x}px"
            style:top="{repeating.y}px"
            bind:clientWidth={repeatW}
            onpointerdown={(e) => e.stopPropagation()}
            ondblclick={(e) => e.stopPropagation()}
          >
            <input
              class="repeat-field"
              class:broken={repeatBroken}
              type="text"
              inputmode="numeric"
              spellcheck="false"
              autocomplete="off"
              aria-label={t("arrange.repeatCount")}
              aria-invalid={repeatBroken}
              data-test="repeat-count-field"
              bind:this={repeatField}
              bind:value={repeatDraft}
              onkeydown={(e) => repeatKey(e, ids)}
              onblur={closeRepeatBox}
            />
          </div>
        {/if}
        {#if naming}
          {@const c = naming.clip}
          <div
            class="clip-naming"
            role="presentation"
            data-over-clips
            style:left="{naming.x}px"
            style:top="{naming.y}px"
            style:min-width="{naming.w}px"
            onpointerdown={(e) => e.stopPropagation()}
            ondblclick={(e) => e.stopPropagation()}
          >
            {#if naming.tag}
              <span class="m-num take-tag selected">{t("arrange.takeTag", { take: c.take, takes: c.takes })}</span>
            {/if}
            <span class="name-cell">
              <span class="name-sizer" aria-hidden="true">{nameDraft}</span>
              <input
                class="name-field"
                type="text"
                size="1"
                spellcheck="false"
                autocomplete="off"
                aria-label={t("menu.renameClip")}
                data-test="clip-name-field"
                bind:this={nameField}
                bind:value={nameDraft}
                onkeydown={(e) => nameKey(e, c)}
                onblur={() => nameBlur(c)}
              />
            </span>
          </div>
        {/if}
        <AudioClipNotes {view} {dims} tracks={rowTracks} askHost={timeBox} />
        <AudioClipHandles {view} {dims} tracks={rowTracks} selected={selectedSet} {busy} />
        <WarpMarks {view} {dims} tracks={rowTracks} {busy} />
        <LevelLine {view} {dims} tracks={rowTracks} selected={selectedSet} {busy} />
        <DropFrame {view} {dims} tracks={rowTracks} {map} {perBar} tracksBottom={rows.tracksHeight} />
        {#if boxFrame}
          <div
            class="box-frame"
            style:left="{boxFrame.x}px"
            style:top="{boxFrame.y}px"
            style:width="{boxFrame.w}px"
            style:height="{boxFrame.h}px"
            data-test="arrange-box"
          ></div>
        {/if}
        {#if switcher}
          <div class="switcher" role="presentation" data-over-clips onpointerdown={(e) => e.stopPropagation()} style:left="{switcher.x}px" style:top="{switcher.y}px" style:height="{switchH}px">
            <button class="tog step" aria-label={t("arrange.takePrev")} disabled={busy} onclick={() => send({ type: "stepTake", delta: -1 })}>◂</button>
            <span class="m-hi">
              {#each textParts("arrange.takeSwitch", { take: switcher.take, takes: switcher.takes }) as part, i (i)}
                {#if part.hole}<span class="m-num">{part.text}</span>{:else}{@render termed(part.text, "テイク")}{/if}
              {/each}
            </span>
            <button class="tog step" aria-label={t("arrange.takeNext")} disabled={busy} onclick={() => send({ type: "stepTake", delta: 1 })}>▸</button>
            <span class="m-num m-lbl">{t("arrange.takeKey")}</span>
          </div>
        {/if}
      </div>
      </div>
        <HScrollbar total={Math.max(scrollRight, view.scrollX) + viewWidth} visible={viewWidth} offset={view.scrollX} onscroll={barScroll} />
        <VScrollbar total={rowsTotal} visible={rowsHeight} offset={shownY} onscroll={rowsScroll} test="arrange-vscrollbar" />
      </div>
      </div>
      {#if readingBox}
        <div
          class="m-num reading"
          style:left="{readingBox.left}px"
          style:top="{readingBox.top}px"
          bind:clientWidth={readingW}
          bind:clientHeight={readingH}
          data-test="arrange-reading"
        >
          {dragReading.text}
        </div>
      {/if}
      <div class="play-line" class:rec={lineRec} style:--reach="{lineReach}px" bind:this={timeLine}></div>
      <div class="layer">{@render children?.()}</div>
    </div>
    {#if keysHere}<div class="focus-mark" data-test="arrange-focus-mark"></div>{/if}
  </section>
{/if}

<style>
  .arrange,
  .overview {
    flex-shrink: 0;
    display: flex;
    overflow: hidden;
    position: relative;
  }
  .layer {
    position: absolute;
    inset: 0;
    z-index: 20;
    pointer-events: none;
  }
  .layer > :global(*) {
    pointer-events: auto;
  }
  /* Only where WebGL draws. It lies over the rows that take their own presses (automation lanes, the comping band, the clash strip), so presses go through it. */
  .fill {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }

  .overview {
    background: var(--color-gray-3);
    border-bottom: var(--line-hair) solid var(--color-gray-6);
  }
  /* The mark of the band keys go to: a full-width accent line.mark on the heading row and the top edge of the ruler. Drawn on top without changing the height. */
  .focus-mark {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
    height: var(--line-mark);
    background: var(--color-accent-ink);
    pointer-events: none;
    z-index: 21;
  }
  .overview-label {
    position: relative;
    width: var(--mock-overview-label);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    padding: 0 var(--space-3);
    overflow: hidden;
    border-right: var(--line-hair) solid var(--color-gray-6);
  }
  .overview-slot {
    flex: 1;
    min-width: 0;
    position: relative;
    overflow: hidden;
  }

  .head {
    width: var(--size-col-head);
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    background: var(--color-gray-3);
    border-right: var(--line-hair) solid var(--color-gray-6);
    overflow: hidden;
  }
  /* The track head rows. Scrolled vertically by the same amount as the lanes (Arrange writes scrollTop). The 3 rows above do not move. */
  .heads-view {
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }
  .row {
    flex-shrink: 0;
    height: var(--size-row);
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-2);
    border-bottom: var(--line-hair) solid var(--color-line-thin);
    white-space: nowrap;
  }
  /* − ＋ (mock R3-Arrange: 24×24, space.1 between buttons). Pushed right with the grid tag. */
  .zoom {
    margin-left: auto;
    display: flex;
    gap: var(--space-1);
  }
  .zoom-btn {
    width: var(--part-button-height);
    padding: 0;
  }
  .tempo-head {
    flex-shrink: 0;
    background: var(--color-gray-4);
    border-bottom: var(--line-hair) solid var(--color-line-thin);
  }
  .tempo-toggle {
    width: 100%;
    border-bottom: 0;
  }
  /* An open row (mock F6-Tempo): background gray.2, height size.row + size.lane, the same as the time side. */
  .tempo-head.open {
    background: var(--color-gray-2);
    height: calc(var(--size-row) + var(--size-lane));
  }
  .tempo-head.open .tempo-toggle {
    border-bottom: 0;
  }
  .tempo-sums {
    display: flex;
    flex-direction: column;
    padding: 0 var(--space-2) 0 var(--space-6);
    white-space: nowrap;
  }

  .time {
    flex: 1;
    min-width: 0;
    position: relative;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--color-gray-1);
  }
  .ruler {
    height: var(--size-row);
    flex-shrink: 0;
    position: relative;
    background: var(--color-gray-3);
    border-bottom: var(--line-hair) solid var(--color-line-thin);
  }
  .ruler.bars,
  .lanes {
    touch-action: none;
  }
  .ruler.bars {
    cursor: default;
  }
  .bar-strip {
    position: absolute;
    inset: 0;
  }
  .bar-number {
    position: absolute;
    top: var(--space-1);
    margin-left: var(--space-1);
  }
  .loop-mark {
    position: absolute;
    top: 0;
    height: var(--mock-arrange-loop);
    background: var(--color-accent-ink);
  }
  .lanes-wrap {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    position: relative;
  }
  /* The track row area. The horizontal and vertical bars lie over this box. */
  .lanes-box {
    flex: 1;
    min-height: 0;
    position: relative;
    display: flex;
    flex-direction: column;
  }
  /* The visible part (bar lines fill it). The rows inside scroll vertically. */
  .lanes-view {
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }
  /* All rows (scrollable if taller than the visible part). Clip pictures and names start at the top left of this box. */
  .lanes {
    position: relative;
    min-height: 100%;
    box-sizing: border-box;
    padding-bottom: var(--mock-arrange-add-track);
  }
  .lane {
    height: var(--size-track);
    border-bottom: var(--line-hair) solid var(--color-line-thin);
  }
  /* The time side of a folder's row; folded, its tracks' clips are drawn thin in it (the big face). */
  .folder-row {
    height: var(--size-row);
    border-bottom: var(--line-hair) solid var(--color-line-thin);
  }
  /* The time side of the 「▸ パン ▸ プラグインのパラメータ」 row (nothing is placed). */
  .add-row {
    height: var(--size-row);
    border-bottom: var(--line-hair) solid var(--color-line-thin);
  }
  .rec-host {
    position: absolute;
    inset: 0;
    z-index: 1;
    pointer-events: none;
  }
  .rec-tail,
  .drag-clip {
    position: absolute;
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
  .labels {
    position: absolute;
    inset: 0;
    z-index: 2;
    pointer-events: none;
  }
  .clip-label {
    position: absolute;
    height: var(--text-s-line-height);
    display: flex;
    align-items: flex-start;
    gap: var(--space-1);
    padding: 0 var(--space-1);
    overflow: hidden;
    white-space: nowrap;
    color: var(--color-gray-9);
  }
  .clip-label.recording {
    color: var(--color-rec);
  }
  .clip-name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .take-tag {
    flex-shrink: 0;
    padding: 0 calc(var(--space-1) - var(--line-hair));
    border: var(--line-hair) solid var(--color-gray-8);
    line-height: calc(var(--text-s-line-height) - 2 * var(--line-hair));
    color: var(--color-gray-10);
  }
  /* The marks of an audio clip (spec 2: right of the name, background gray.0, border gray.7). In the same element as the tag, so the element count stays the clip count. */
  .clip-mark {
    flex-shrink: 0;
    padding: 0 var(--space-1);
    background: var(--color-gray-0);
    border: var(--line-hair) solid var(--color-gray-7);
    line-height: calc(var(--text-s-line-height) - 2 * var(--line-hair));
    color: var(--color-gray-10);
  }
  .take-tag.selected {
    border-color: var(--color-accent-ink);
  }
  .loop-range {
    color: var(--color-gray-9);
  }
  .take-square {
    width: var(--part-take-mark);
    height: var(--part-take-mark);
    position: absolute;
    left: 0;
    top: 0;
    background: var(--color-gray-10);
  }
  /* The clip name box: the same as the track name box (gray.0, border gray.10, weight 600, height 20). It may stick out of a narrow clip. */
  .clip-naming {
    position: absolute;
    z-index: 5;
    display: flex;
    align-items: center;
    gap: var(--space-1);
    width: max-content;
    pointer-events: auto;
  }
  .name-cell {
    flex: 1;
    display: grid;
  }
  .name-sizer,
  .name-field {
    grid-area: 1 / 1;
    box-sizing: border-box;
    height: var(--part-toggle-size);
    padding: 0 var(--space-1);
    border: var(--line-hair) solid var(--color-gray-10);
    font: inherit;
    font-weight: var(--text-s-weight-600);
    white-space: pre;
  }
  .name-sizer {
    visibility: hidden;
  }
  .name-field {
    width: 100%;
    min-width: 0;
    background: var(--color-gray-0);
    border-radius: var(--radius-1);
    color: var(--color-gray-10);
    outline: none;
  }
  /* ⟳ on the repeat handle, over the end of the name line. */
  .repeat-mark {
    position: absolute;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    background: var(--color-gray-4);
    color: var(--color-accent-ink);
    line-height: var(--text-s-line-height);
  }
  /* The box of 「くり返す…」: the look of the clip name box, two digits wide. */
  .repeat-box {
    position: absolute;
    z-index: 5;
    pointer-events: auto;
  }
  .repeat-field {
    box-sizing: border-box;
    width: calc(2ch + 2 * var(--space-1) + 2 * var(--line-hair));
    height: var(--part-toggle-size);
    padding: 0 var(--space-1);
    border: var(--line-hair) solid var(--color-gray-10);
    border-radius: var(--radius-1);
    background: var(--color-gray-0);
    color: var(--color-gray-10);
    font: inherit;
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
    font-weight: var(--text-s-weight-600);
    outline: none;
  }
  .repeat-field.broken {
    border-color: var(--color-rec);
    color: var(--color-rec);
  }
  /* The box-select frame (the same accent line.hair as the box select in the piano roll). */
  .box-frame {
    position: absolute;
    z-index: 3;
    border: var(--line-hair) solid var(--color-accent-ink);
    pointer-events: none;
  }
  .tog.step {
    width: var(--part-toggle-size);
    height: var(--part-toggle-size);
    flex-shrink: 0;
    padding: 0;
    border: var(--line-hair) solid var(--color-gray-6);
    border-radius: var(--radius-1);
    background: var(--color-gray-1);
    color: var(--color-gray-8);
    font: inherit;
    text-align: center;
    cursor: pointer;
  }
  .tog.step:hover {
    border-color: var(--color-gray-8);
    color: var(--color-gray-10);
  }
  .tog.step:active {
    background: var(--color-gray-2);
    border-color: var(--color-gray-8);
  }
  .tog.step:disabled {
    background: var(--color-gray-1);
    border-color: var(--color-gray-5);
    color: var(--color-gray-7);
    cursor: default;
  }
  .switcher {
    position: absolute;
    z-index: 4;
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: 0 var(--space-1);
    background: var(--color-gray-4);
    border: var(--line-hair) solid var(--color-accent-ink);
    white-space: nowrap;
    pointer-events: auto;
  }
  /* The line is the right border of a clear box that reaches back from it (--reach), so its old and new places are one repaint rectangle. */
  .play-line {
    position: absolute;
    top: 0;
    bottom: 0;
    left: calc(var(--line-hair) - var(--reach));
    width: var(--reach);
    box-sizing: border-box;
    z-index: 3;
    pointer-events: none;
    border-right: var(--line-hair) solid var(--color-accent-ink);
  }
  .play-line.rec {
    border-right-color: var(--color-rec);
  }
</style>
