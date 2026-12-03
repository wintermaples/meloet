<!-- The middle of the piano roll (the scene pianoRoll): the ruler, the keyboard column, the note area, the velocity lane.
     The note area and the velocity lane are one WebGL canvas (pianoRoll), drawn only when the notes or the visible range change.
     With 「ほかのトラックも見る」 on, the notes of other tracks are drawn on that canvas too, under the shown clip's notes (ghosts.ts).
     The keyboard column is one small canvas (pianoRollKeys), lit by held keys and sounding notes.
     Notes being dragged, and notes growing while recording, are one small canvas around only them (pianoRollLive). If they only move, they are moved with transform.
     While playing, the sounding notes of the shown clip are lit in the track's color on that same canvas (glow.ts), drawn again only when the set changes, in a box that stays put while they stay inside it.
     The pianoRollLive box goes from the top left of the note area to the bottom edge of the CC lanes (CC lane drags go on the same canvas).
     The play line, the box for choosing, and text are HTML.
     The highlighted row (the row under the pointer, or where a dragged note lies) is the row's ground on the pianoRoll and pianoRollKeys canvases,
     and an HTML box in the name field; all three change only when the row does.
     The row height is the vertical zoom step (prView.rowPx). The note height is row − 1. The vertical − ＋ is in the corner left of the ruler.
     Pressing the keyboard column on the left plays only while held (audition.ts). Pressing the ruler sets the play position; dragging sets the loop range.
     Right-click opens a list (drawn by App's ContextMenu).
     On a drum track, the rows are only the kit's 12 sounds (the key column shows drum piece names, width part.drum.keys), and notes are hit squares (drums.ts, drum in geom.ts).
     The velocity lane folds with 「▾ ベロシティ」 (the band table in spec 3; it opens with 「▸ ベロシティ」 in the CC tab row). The folded height goes to the note area.
     Even when folded, the region (pianoRoll) box stays, so the WebGL context is not made again.
     For a vocal clip the note area shows its voice (voice.ts, voicePaint.ts): blobs and the pitch line, on the pianoRoll canvas.
     For a vocal clip the notes of 「お手本」 (WorkspaceView.singGuide) are drawn faintly as the other tracks' notes are; while
     the song plays or records, the pitch of what comes in is a line on the pianoRollLive canvas (guideLine.ts). -->
<script lang="ts">
  import { aiMarks } from "../../state/aiMarks.svelte";
  import { keepWidthsOf, labelsBesideMarkers } from "./rulerMarks";
  import { onDestroy, onMount, untrack } from "svelte";
  import { clockOffsetUs, type Command, type LiveNote } from "../../bridge";
  import type { ColorName } from "../../design/tokens";
  import { everyGlFrame, glRegion, glSlot, type GlSlot } from "../../gl/slot";
  import { platformOf } from "../../commands/chords";
  import HScrollbar from "../../parts/HScrollbar.svelte";
  import { term, tipAround } from "../../parts/tip.svelte";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import { termParts, textParts } from "../../model/format";
  import { aiPointMenuRow } from "../ai";
  import { closeContextMenu, openContextMenu } from "../../parts/menu/contextMenu.svelte";
  import * as AG from "../../geom/lanes";
  import * as TimeBars from "../../time/bars";
  import * as Ruler from "../../geom/ruler";
  import { metrics } from "../../state/metrics.svelte";
  import { shownTick, type Meter } from "../../time/position";
  import { eachLine, gridTick, mapOf, meterAtOf } from "../../time/bars";
  import CcLanes from "./CcLanes.svelte";
  import { cursorCss } from "./cursor";
  import { Auditioner, chordOf, fixedOr100, NUDGE_MS, notesMayAudition, onNudgeKeys, ticksToMs } from "./audition";
  import { pianoRollCommand } from "./commands";
  import { heldRow, RollDrag, type CursorKind, type Drag, type Mods, type Shadow } from "./drag";
  import { chordHover } from "../../state/chordHover.svelte";
  import { chordPick } from "./chordPick.svelte";
  import { SINGLE, stampStatus } from "./chords";
  import { chordRows } from "../timeline";
  import { drumKeysOf, drumName, drumTerm, rollShowsDrums } from "../../model/drums";
  import * as G from "./geom";
  import * as Notes from "../../model/notes";
  import { ghostClips, ghostHidden, ghostShown, ghostTracks, ghostWindow, ghostWindowIndex, shownTrackId } from "./ghosts";
  import { comingAt, comingInBox, togglePicked } from "./noteDiff";
  import { earKey, earLineTick, earNoteAt, earWriteCommand } from "./ear";
  import { setPickedComing } from "./takeCompare.svelte";
  import { comparedTake, liveNotesBook, replayData } from "./rollData.svelte";
  import { takeNotesBook } from "../../state/takeBook.svelte";
  import { addToTrail, emptyTrail, paintTrail, settledKey, trailBox, type TrailPicture } from "./guideLine";
  import { glowFit, glowMaxWidth, glowNext, glowShows, type GlowBox, type GlowSpan } from "./glow";
  import {
    noteMarks,
    paintLive,
    paintRoll,
    paintRollKeys,
    paintVelocityLane,
    ROW_HIGHLIGHT,
    type LivePicture,
    type NoteLook,
    type RollPicture,
    type RollSizes,
  } from "./paint";
  import { rollMenu, type RollMenuActions } from "./rollMenu";
  import { shown } from "../../state/shown.svelte";
  import { keptLook } from "../../parts/keptLook.svelte";
  import { originFor, shownFor } from "../../model/shownNotes";
  import { keysOf, sameKeys, soundingNotes } from "../../model/sounding";
  import { dragFixCents, VoiceDrag } from "./voice";
  import { sendFix, voice } from "./voice.svelte";
  import { paintVoice, type VoicePicture } from "./voicePaint";
  import { clampTopRow, DRUM_ROW_MAX, DRUM_ROW_MIN, drumRowPx, drumView, prView, pxPerTick, ROW_PX_STEPS, rowHeight, scrollToTick, zoomBy, zoomRowsBy } from "../../state/view.svelte";
  import { dragReading, holdPointer, onDragCancel, pointerHeld as anyPointerHeld } from "../../state/drag.svelte";
  import { ghostView, prPanels, velocityLane } from "./band.svelte";

  let { onreading }: { onreading?: (at: { x: number; y: number } | null) => void } = $props();

  const app = $derived(current.state!);
  const song = $derived(app.song);
  const timeline = $derived(app.timeline);
  const pr = $derived(app.pianoRoll);
  const transport = $derived(app.transport);
  const meter: Meter = $derived({ num: timeline.meterNum, den: timeline.meterDen });
  /** The tempo and time signature map (ruler, grid, snapping when the ruler is pressed, loop range). */
  const map = $derived(mapOf(timeline));
  const scale = $derived(metrics.scale);

  /** Whether drum rows are shown (spec 3 "Drum piano roll"). */
  const drums = $derived(rollShowsDrums(app, shown.clip, shown.track));
  /** The keys of the drum rows (from the top). For SF2 kits, only the keys the kit has sounds for. */
  const drumKeys = $derived(
    drumKeysOf(shown.clip ? shown.track : (song.tracks.find((x) => x.id === song.keysTarget) ?? null), drums),
  );
  $effect(() => {
    prView.drums = !!drums;
    drumView.rows = drumKeys.length;
  });
  const drumRowsPx = $derived(drumRowPx(drumKeys.length, scale));
  const rowH = $derived(drums ? (drumRowsPx * scale) / 100 : rowHeight(scale));
  const sizes: RollSizes = $derived({
    // Keep the difference between the spec's size.note and part.note.height (row − 1) at every step.
    noteH: rowH - (metrics.px("size.note") - metrics.px("part.note.height")),
    edge: metrics.px("part.note.edge"),
    velBar: metrics.px("mock.pianoroll.vel-bar"),
    velCap: metrics.px("mock.pianoroll.vel-cap"),
    velFull: metrics.px("mock.pianoroll.vel-full"),
    velMid: metrics.px("mock.pianoroll.vel-mid"),
    endMark: metrics.px("mock.pianoroll.end-mark"),
    drumGap: metrics.px("part.drum.hit-gap"),
  });

  let area = $state<HTMLElement>();
  let liveHost = $state<HTMLElement>();
  let areaW = $state(0);
  let areaH = $state(0);
  /** The note area's box as laid out (not rounded like areaH): the lit notes' box has exactly its height. */
  let areaRect = $state.raw<DOMRectReadOnly>();
  let velH = $state(0);
  $effect(() => {
    prView.areaWidth = areaW;
    prView.areaHeight = areaH;
  });

  const ppt = $derived(pxPerTick(scale));
  const step = $derived(G.gridTicks(pr.grid, meter));
  /** One grid step at tick: with the 1-bar grid, the bar there (the same as core's quantize). */
  const stepAt = (tick: number) => G.gridTicks(pr.grid, meterAtOf(map, tick));
  /** Drum rows: the top row stays inside the range it can move to for the number of visible rows. The square width is one grid cell − 2 (not smaller than 6; the cell at the left edge). */
  const drumGeom: G.DrumGeom | undefined = $derived(
    drums
      ? {
          keys: drumKeys,
          top: clampTopRow(drumView.topRow, drumKeys.length, G.wholeRows(areaH, rowH)),
          hitW: Math.max(metrics.px("part.drum.hit-min"), stepAt(prView.scrollTick) * ppt - metrics.px("part.drum.hit-inset")),
          names: drums,
        }
      : undefined,
  );
  const g: G.RollGeom = $derived({ scrollTick: prView.scrollTick, ppt, topKey: prView.topKey, rowH, width: areaW, height: areaH, drum: drumGeom });
  /** Drums have no scale, so scale lock is not applied (spec 3). */
  const rollScale = $derived(drums ? { ...pr.scale, lock: false } : pr.scale);

  const rec = $derived(transport.state === "recording" ? transport.recording : null);
  /** While recording or counting in Rust takes no edit (songBusy in commands/keydown.ts): no drag that edits starts. */
  const busy = $derived(transport.state === "recording" || transport.state === "countIn");
  /** When the clip being recorded (or a recording with no clip yet) is shown, what is being recorded is drawn instead of the take. */
  const liveMode = $derived(rec !== null && (shown.clip === null || rec.clip === shown.clip.id));

  const n = $derived(shownFor(shown.take, shown.takeClip));
  const origin = $derived(originFor(shown.origin, n));
  /** The selection as drawn: it stays while the clip's next take is fetched (state/shown.svelte.ts). */
  const selectedRanges = $derived(n && !liveMode ? (shown.marks?.selectedNotes ?? []) : []);
  /** The selection intents are made from: Rust's own, only while its take is the shown one. */
  const sentRanges = $derived(n && !liveMode && pr.take === n.take.id ? pr.selectedNotes : []);
  /** The notes that come are picked for the pair of takes Rust names, so only while the take drawn is Rust's. */
  const picks = $derived(n !== null && pr.take === n.take.id);
  const selFlags = $derived(n ? Notes.selectionFlags(Notes.noteCount(n), selectedRanges) : null);

  // ---- Notes of other tracks (「ほかのトラックも見る」; ghosts.ts). Only the clips in a window three widths wide; their takes are fetched once ----

  const ghostTrack = $derived(shownTrackId(shown.clip, shown.track, song.keysTarget));
  const ghostAt = $derived(ghostWindowIndex(prView.scrollTick, ppt, areaW));
  const ghostBook = takeNotesBook();
  const { takeOf: ghostTake, takeFor: ghostTakeFor } = ghostBook;
  let ghostMade = new Map<number, Notes.Shown>();
  let ghostList: readonly Notes.Shown[] = [];
  /** The same list while nothing in it changed, so the note area is not drawn again. */
  /** The guide's track, for a vocal clip; its notes are drawn as the other tracks' are. */
  const guideTrack = $derived.by(() => {
    const id = current.state?.workspace.singGuide.track ?? null;
    return voice.view !== null && !liveMode && id !== null ? (song.tracks.find((tr) => tr.id === id) ?? null) : null;
  });
  const ghosts = $derived.by((): readonly Notes.Shown[] | null => {
    void ghostBook.takeVersion;
    if (drums || !(areaW > 0)) return null;
    const others = ghostView.on ? ghostTracks(song.tracks, ghostTrack, ghostHidden(ghostView, song.serial)) : [];
    const tracks = guideTrack && !others.includes(guideTrack) ? [...others, guideTrack] : others;
    if (tracks.length === 0) return null;
    const w = ghostWindow(ghostAt, ppt, areaW);
    const made = new Map<number, Notes.Shown>();
    for (const clip of ghostClips(tracks, w.from, w.to)) {
      const had = ghostTakeFor(clip);
      if (had) made.set(clip.id, ghostShown(had.take, had, ghostMade.get(clip.id)));
    }
    ghostMade = made;
    const list = [...made.values()];
    if (list.length !== ghostList.length || list.some((s, i) => s !== ghostList[i])) ghostList = list;
    return ghostList;
  });

  // ---- 「テイク N とくらべる」 (noteDiff.ts): the other take is fetched once, the pairing is Rust's (`pianoRoll.compare`) ----

  const compare = comparedTake({
    get n() {
      return n;
    },
    get liveMode() {
      return liveMode;
    },
    get ghostVersion() {
      return ghostBook.takeVersion;
    },
    ghostTake,
  });

  // ---- Notes being recorded ----

  const liveBook = liveNotesBook();
  let lap = $state(0);
  const live: readonly LiveNote[] | null = $derived.by(() => {
    void liveBook.liveVersion;
    if (!liveMode || !rec || !liveBook.book) return null;
    return liveBook.book.notesOf(rec.id, lap);
  });
  const held = $derived(live ? live.filter((l) => l.length === null) : []);

  // ---- 「弾き直し」: the notes that go, as Rust says them: for what was just played (`pianoRoll.replay`), and while recording ----

  const replay = replayData({
    get liveMode() {
      return liveMode;
    },
    get rec() {
      return rec;
    },
    get transport() {
      return transport;
    },
    get n() {
      return n;
    },
  });

  // ---- Mouse ----

  let dragVersion = $state(0);
  let eraseHover = $state(-1);
  /**
   * The look kept after release and sending the intent, until the state of the answer is here and the take it names is
   * drawn. Drawn only over the take it was made on: its indexes point into that take.
   */
  const kept = keptLook<{ drag: Drag; take: number | null }>((k) => k.drag.kind !== "box" && pr.take !== (n?.take.id ?? null));
  const pending = $derived.by(() => {
    const k = kept.now;
    return k && k.take === (n?.take.id ?? null) ? k.drag : null;
  });
  let lastSent: Promise<number | null> | null = null;

  // ---- Sound the screen plays: the keyboard column, pressing or moving notes, ↑ ↓, the draw tool ----

  /** The keys the screen is playing (lit in the keyboard column). */
  let heard: readonly number[] = [];
  const audition = new Auditioner(
    (c) => void send(c),
    (keys) => {
      heard = keys;
      redraw("keys");
    },
  );
  const mayAudition = () => notesMayAudition(app) && !liveMode;
  const msOf = (ticks: number) => ticksToMs(ticks, timeline.tempoBpm);
  onDestroy(() => audition.stop());

  onMount(() =>
    onNudgeKeys((c) => {
      const notes = liveMode ? null : n;
      if (!notes || c.take !== notes.take.id || !mayAudition()) return;
      let velocity = 1;
      for (const i of c.notes) velocity = Math.max(velocity, notes.take.velocities[i] ?? 1);
      audition.play(
        chordOf(
          c.notes.filter((i) => i < notes.take.keys.length).map((i) => notes.take.keys[i]!),
          c.keys,
        ),
        velocity,
        NUDGE_MS,
      );
    }),
  );

  // The keyboard column on the left: plays only while held. Sliding up or down while held switches to the next key. It also plays while recording (not put in the take).
  let keyHeld: number | null = null;
  function keyAt(e: PointerEvent, column: Element): number | null {
    const top = column.getBoundingClientRect().top;
    const key = G.yToKey(g, e.clientY - top);
    return key >= G.KEY_MIN && key <= G.KEY_MAX ? key : null;
  }
  function keysDown(e: PointerEvent): void {
    if (e.button !== 0) return;
    const column = e.currentTarget as HTMLElement;
    const key = keyAt(e, column);
    if (key === null) return;
    keysLetGo = holdPointer(column, e, { move: (ev) => keysMove(ev, column), end: keysUp });
    keyHeld = key;
    audition.play([key], fixedOr100(app));
  }
  let keysLetGo: (() => void) | null = null;
  onDestroy(() => keysLetGo?.());
  function keysMove(e: PointerEvent, column: Element): void {
    if (keyHeld === null) return;
    const key = keyAt(e, column);
    if (key === null || key === keyHeld) return;
    keyHeld = key;
    audition.play([key], fixedOr100(app));
  }
  function keysUp(): void {
    if (keyHeld === null) return;
    keyHeld = null;
    audition.stop();
  }

  const drag = new RollDrag({
    shown: () => (liveMode ? null : n),
    geom: () => g,
    step: stepAt,
    grid: () => (tick: number, floor: boolean) => gridTick(map, tick, step, floor, pr.grid.division === 0),
    scale: () => rollScale,
    meter: () => map,
    tool: () => prView.tool,
    selected: () => sentRanges,
    edgePx: () => metrics.px("part.note.resize"),
    stillPx: () => metrics.px("space.1"),
    velocityFullPx: () => sizes.velFull,
    velocityHeight: () => velH,
    send: (c: Command) => {
      const sent = send(c);
      lastSent = sent;
      if ((c.type === "addNote" || c.type === "addNotes") && c.take === null) awaitMadeClip(c.start, sent);
    },
    drawVelocity: () => fixedOr100(app),
    mayAudition,
    busy: () => busy,
    ticksToMs: msOf,
    audition,
    chord: () => (drums ? SINGLE : chordPick.pick),
  });
  $effect(() => {
    void (liveMode ? null : n?.take.id);
    untrack(() => {
      if (drag.dropIfTakeChanged()) changed(null);
    });
  });

  // ---- The voice of a vocal clip: its blobs are chosen and dragged here, and no note is written ----

  const voiceMode = $derived(voice.view !== null && !liveMode);
  /** The notes the ear-copy desk found, on the rows of keys (not over a voice, drum rows or what is being recorded). */
  const earNotes = $derived(pr.ear && !drums && !voiceMode && !liveMode ? pr.ear.notes : null);
  let voiceVersion = $state(0);
  const voiceDrag = new VoiceDrag({
    layout: () => voice.layout,
    geom: () => g,
    selected: () => voice.selected,
    select: (froms) => (voice.selected = froms),
    busy: () => busy,
    slopPx: () => metrics.px("space.1"),
    edgePx: () => metrics.px("part.note.resize"),
    snap: (tick) => gridTick(map, tick, stepAt(tick), false, pr.grid.division === 0),
    send: sendFix,
  });
  function voiceChanged(e: MouseEvent | null): void {
    voiceVersion += 1;
    const moving = voiceDrag.moving();
    const change = moving?.change ?? null;
    const timing = voiceDrag.timing();
    dragReading.text = timing
      ? t("voice.timeReading", { ms: Notes.signed(Math.round(timing.ms)) })
      : !moving
        ? null
        : change?.kind === "toKey"
          ? t("voice.moveKeys", { semitones: Notes.signed(change.semitones) })
          : t("voice.moveReading", { cents: Notes.signed(dragFixCents(change)) });
    onreading?.(dragReading.text && e ? { x: e.clientX, y: e.clientY } : null);
  }
  function voiceCancel(): boolean {
    if (!voiceDrag.cancel()) return false;
    letGoHold();
    voiceChanged(null);
    return true;
  }
  $effect(() => {
    if (!voiceMode || busy) untrack(voiceCancel);
  });
  const voiceBox = $derived.by(() => {
    void voiceVersion;
    return voiceDrag.box();
  });
  // A vocal clip that was just opened: the rows are put where its voice is.
  let voiceFitted: number | null = null;
  $effect(() => {
    const layout = voiceMode ? voice.layout : null;
    const h = areaH;
    if (!layout || h <= 0 || layout.blobs.length === 0) return;
    untrack(() => {
      if (voiceFitted === layout.clip) return;
      voiceFitted = layout.clip;
      let low = Infinity;
      let high = -Infinity;
      for (const b of layout.blobs) {
        low = Math.min(low, b.sung + b.cents / 100);
        high = Math.max(high, b.sung + b.cents / 100);
      }
      prView.topKey = G.fitTopKey({ low: Math.floor(low), high: Math.ceil(high) }, G.wholeRows(area?.clientHeight || h, rowH));
    });
  });

  /** The chord shadow under the cursor (drawn in the live surface), and its status line. */
  let shadow = $state.raw<Shadow | null>(null);
  function showShadow(next: Shadow | null): void {
    shadow = next;
    chordHover.text = next ? stampStatus(drums ? SINGLE : chordPick.pick, next.key) : null;
    placeRow();
  }
  function clearShadow(): void {
    if (drag.setShadow(null) || shadow) showShadow(null);
  }
  $effect(() => {
    void [chordPick.pick, prView.tool, drums];
    untrack(clearShadow);
  });
  onDestroy(() => (chordHover.text = null));
  const shownDrag = $derived.by(() => {
    void dragVersion;
    return drag.drag ?? pending;
  });

  const platform = platformOf(navigator);
  const modsOf = (e: MouseEvent): Mods => ({ shift: e.shiftKey, alt: e.altKey, mod: platform === "mac" ? e.metaKey : e.ctrlKey });

  let cursor = $state<CursorKind>("default");
  const cursorStyle = $derived(cursorCss(cursor, scale, metrics.theme));

  function at(e: MouseEvent): { x: number; y: number } {
    const r = area!.getBoundingClientRect();
    areaBox = r;
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  }

  // ---- The highlighted row: the row under the pointer over the note area or the keyboard column, or where a dragged note lies. Only a look ----

  /** The key of the highlighted row (null: none). */
  let rowKey = $state<number | null>(null);
  /** The pointer's last place in the piano roll (client px), NaN once it left. */
  let pointerX = NaN;
  let pointerY = NaN;
  /** The note area's box as last read (by `at`, or here once after it was dropped), so a move over the keyboard column reads no box. */
  let areaBox: DOMRect | null = null;
  const keysW = $derived(metrics.px(drums ? "part.drum.keys" : "size.col.keys"));

  function pointerRow(): number | null {
    if (Number.isNaN(pointerX) || !area) return null;
    const r = (areaBox ??= area.getBoundingClientRect());
    const x = pointerX - r.left;
    const y = pointerY - r.top;
    if (y < 0 || y >= areaH || x < -keysW || x >= areaW) return null;
    const key = G.yToKey(g, y);
    return key >= G.KEY_MIN && key <= G.KEY_MAX ? key : null;
  }

  function placeRow(): void {
    const d = drag.drag;
    const held = heldRow(d, d ? null : shadow, liveMode ? null : n, drums ? SINGLE : chordPick.pick);
    const key = held ?? pointerRow();
    if (key !== rowKey) rowKey = key;
  }

  function rollMove(e: MouseEvent): void {
    pointerX = e.clientX;
    pointerY = e.clientY;
    placeRow();
  }
  function rollLeave(): void {
    pointerX = pointerY = NaN;
    placeRow();
  }
  // A scroll or a zoom puts another row under a still pointer. A new size may also have moved the box.
  let boxSize = "";
  $effect(() => {
    void g;
    const size = `${areaW}:${areaH}:${keysW}`;
    untrack(() => {
      if (size !== boxSize) {
        boxSize = size;
        areaBox = null;
      }
      placeRow();
    });
  });

  // Recording or the count-in starts under a still pointer: drop the edit look at once.
  $effect(() => {
    if (!busy) return;
    untrack(() => {
      clearShadow();
      drag.eraseHover = eraseHover = -1;
      if (!drag.drag) cursor = "default";
    });
  });

  function changed(e: MouseEvent | null): void {
    if (e) rollMove(e);
    else placeRow();
    dragVersion += 1;
    dragReading.text = drag.reading();
    onreading?.(dragReading.text && e ? { x: e.clientX, y: e.clientY } : null);
    if (drag.drag) cursor = drag.cursor();
  }

  function down(e: PointerEvent, where: "notes" | "velocity"): void {
    if (e.button !== 0) return;
    prView.focus = "pianoRoll";
    prView.picked = "notes";
    if (voiceMode) {
      if (where !== "notes") return;
      const p = at(e);
      voiceDrag.down(p.x, p.y, modsOf(e));
      if (voiceDrag.drag) hold(e, where);
      voiceChanged(e);
      return;
    }
    kept.drop();
    const p = at(e);
    clearShadow();
    // A note that comes is picked by a press where no note of the shown take is: alone, or with Shift or Mod one more or one fewer.
    // A press on a note of the shown take alone lets go of them, as it does of the other selected notes.
    if (where === "notes" && compare.diff && picks && !busy && prView.tool === "select") {
      const mods = modsOf(e);
      const more = mods.shift || mods.mod;
      const id = G.hitNote(n, g, p.x, p.y, 0) ? null : comingAt(compare.diff, g, p.x, p.y);
      if (id !== null) {
        setPickedComing(pr, more ? togglePicked(compare.pickedIds, id) : [id]);
        if (!more && sentRanges.length > 0) void send({ type: "clearNoteSelection" });
        return;
      }
      if (!more && G.hitNote(n, g, p.x, p.y, 0)) setPickedComing(pr, []);
    }
    // A press on a note the ear-copy desk found, where no note of the shown take is, writes it (one step).
    if (where === "notes" && earNotes && !busy && prView.tool !== "erase" && !G.hitNote(n, g, p.x, p.y, 0)) {
      const found = earNoteAt(earNotes, g, p.x, p.y);
      const command = found && earWriteCommand(found, pr.take, fixedOr100(app));
      if (found && command) {
        const sent = send(command);
        if (command.type === "addNote" && command.take === null) awaitMadeClip(command.start, sent);
        if (mayAudition()) audition.play([earKey(found.cents)], fixedOr100(app), msOf(found.end - found.start));
        return;
      }
    }
    if (where === "notes") drag.down(p.x, p.y, modsOf(e));
    else {
      const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
      drag.downVelocity(p.x, e.clientY - r.top);
    }
    eraseHover = -1;
    if (drag.drag) hold(e, where);
    changed(e);
  }

  /** Lets go of the pointer a note, velocity or voice drag holds; meanwhile the area's own moves are not hovers. */
  let holding: (() => void) | null = null;
  function hold(e: PointerEvent, where: "notes" | "velocity"): void {
    const el = e.currentTarget as HTMLElement;
    holding?.();
    holding = holdPointer(el, e, {
      move: (ev) => move(ev, where, el),
      end: (how) => {
        holding = null;
        if (how === "up") up();
        else if (!voiceCancel() && drag.cancel()) changed(null);
      },
    });
  }
  function letGoHold(): void {
    holding?.();
    holding = null;
  }

  function move(e: PointerEvent, where: "notes" | "velocity", el = e.currentTarget as HTMLElement): void {
    const p = at(e);
    if (voiceMode) {
      if (where !== "notes") return;
      if (!voiceDrag.drag) {
        const part = busy ? null : voiceDrag.partOver(p.x, p.y);
        cursor = part === null ? "default" : part === "whole" ? "move" : "ew-resize";
      }
      else if (voiceDrag.move(p.x, p.y, modsOf(e))) voiceChanged(e);
      else if (dragReading.text) onreading?.({ x: e.clientX, y: e.clientY });
      return;
    }
    if (drag.drag) {
      const y = where === "velocity" ? e.clientY - el.getBoundingClientRect().top : p.y;
      if (drag.move(p.x, y, modsOf(e))) changed(e);
      else if (dragReading.text) onreading?.({ x: e.clientX, y: e.clientY });
      return;
    }
    if (where === "velocity") {
      const r = el.getBoundingClientRect();
      cursor = drag.overVelocityBar(p.x, e.clientY - r.top) ? "ns-resize" : "default";
      return;
    }
    const h = drag.hover(p.x, p.y, modsOf(e));
    cursor = h.cursor;
    if (h.changed) eraseHover = drag.eraseHover;
    if (h.shadowChanged) showShadow(drag.shadow);
  }

  function up(): void {
    if (voiceDrag.drag) {
      voiceDrag.up();
      voiceChanged(null);
      return;
    }
    if (!drag.drag) return;
    const was = drag.drag;
    // The box picks the notes that come too; a press on nothing lets go of them.
    if (compare.diff && picks && was.kind === "box") {
      const inBox = was.press.moved ? comingInBox(compare.diff, g, was.press.x, was.press.y, was.x, was.y) : [];
      setPickedComing(pr, was.add ? [...compare.pickedIds, ...inBox] : inBox);
    }
    lastSent = null;
    const command = drag.up();
    if (command && lastSent) kept.keep({ drag: was, take: n?.take.id ?? null }, lastSent);
    changed(null);
  }

  function leave(): void {
    if (drag.drag) return;
    if (eraseHover >= 0) eraseHover = drag.eraseHover = -1;
    clearShadow();
  }

  onMount(() =>
    onDragCancel(() => {
      if (voiceCancel()) return true;
      if (!drag.cancel()) return false;
      letGoHold();
      changed(null);
      return true;
    }),
  );
  onDestroy(() => {
    letGoHold();
    if (drag.cancel()) {
      dragReading.text = null;
      onreading?.(null);
    }
  });

  // ---- Wheel: scroll vertically, sideways with Shift, horizontal zoom with Mod, vertical zoom with Mod Shift (centered on the cursor) ----

  let wheelRows = 0;
  let wheelZoom = 0;
  let wheelRowZoom = 0;
  const ZOOM_NOTCH = 100;
  const scrollMaxTick = $derived.by(() => {
    let end = Math.max(transport.position, n && Notes.noteCount(n) > 0 ? Notes.noteEnd(n, Notes.noteCount(n) - 1) : 0, shown.clip?.end ?? 0);
    for (const tr of song.tracks) for (const c of tr.clips) end = Math.max(end, c.end);
    return Math.max(0, end - areaW / 2 / ppt);
  });

  function wheel(e: WheelEvent): void {
    // Drags count px from the press, so a scroll or zoom while a button is held would slip what is held from the pointer.
    if (anyPointerHeld()) {
      e.preventDefault();
      return;
    }
    const unit = e.deltaMode === 1 ? rowH : e.deltaMode === 2 ? areaH : 1;
    if (modsOf(e).mod && e.shiftKey) {
      e.preventDefault();
      e.stopPropagation();
      // In environments that turn Shift + wheel into sideways scrolling, the amount comes in deltaX.
      const d = (e.deltaY !== 0 ? e.deltaY : e.deltaX) * unit;
      wheelRowZoom += d;
      const steps = Math.trunc(wheelRowZoom / ZOOM_NOTCH) || (Math.abs(d) >= ZOOM_NOTCH / 2 ? Math.sign(d) : 0);
      if (steps === 0) return;
      wheelRowZoom = 0;
      zoomRowsBy(-steps, area ? at(e).y : undefined);
      return;
    }
    if (modsOf(e).mod) {
      e.preventDefault();
      e.stopPropagation();
      wheelZoom += e.deltaY * unit;
      const steps = Math.trunc(wheelZoom / ZOOM_NOTCH) || (Math.abs(e.deltaY * unit) >= ZOOM_NOTCH / 2 ? Math.sign(e.deltaY) : 0);
      if (steps === 0) return;
      wheelZoom = 0;
      const anchor = area ? G.xToTick(g, at(e).x) : undefined;
      zoomBy(-steps, scale, anchor);
      return;
    }
    let dx = e.deltaX * unit;
    let dy = e.deltaY * unit;
    if (e.shiftKey && dx === 0) [dx, dy] = [dy, 0];
    if (dx === 0 && dy === 0) return;
    e.preventDefault();
    if (dx !== 0) scrollToTick(Math.min(Math.max(prView.scrollTick + dx / ppt, 0), Math.max(scrollMaxTick, prView.scrollTick)));
    if (dy !== 0) {
      wheelRows += dy;
      const rows = Math.trunc(wheelRows / rowH);
      if (rows !== 0) {
        wheelRows -= rows * rowH;
        if (drums) drumView.topRow = clampTopRow((drumGeom?.top ?? 0) + rows, drumKeys.length, G.wholeRows(areaH, rowH));
        else prView.topKey = G.clampTopKey(prView.topKey - rows, G.wholeRows(areaH, rowH));
      }
    }
  }

  // ---- On open: scroll to the clip's start, zoom so it fits, and set the height so the notes are visible ----

  let fitKeysFor: number | null = null;
  /** The position (ticks) written where there was no clip. The clip made by that answer was not opened, so the visible range stays as it is. */
  let madeAt: number | null = null;
  function awaitMadeClip(start: number, sent: Promise<number | null>): void {
    madeAt = start;
    void sent.then((rev) => {
      // If it could not be written (outside the scale and so on), it will not come.
      if (madeAt === start && (rev === null || current.rev >= rev) && current.state?.arrange.pianoRollClip == null) madeAt = null;
    });
  }
  $effect(() => {
    const clip = shown.clip;
    const w = areaW;
    const h = areaH;
    const notes = n;
    // After it is decided whether to fold the left and right panels (the note area width changes).
    if (!clip || w <= 0 || h <= 0 || prPanels.list === null || prPanels.inspector === null) return;
    untrack(() => {
      const serial = current.state?.song.serial ?? 0;
      if (prView.shownClip !== clip.id || prView.shownSerial !== serial) {
        prView.shownClip = clip.id;
        prView.shownSerial = serial;
        const made = madeAt !== null && clip.start <= madeAt && madeAt < clip.end;
        madeAt = null;
        if (made) {
          fitKeysFor = null;
          return;
        }
        // Just after folding a panel, the bound width is still the old one, so read the current width.
        const song = current.state?.song;
        const span = G.openSpan(clip, song?.loopOn ? song.loopRange : null);
        prView.quarterPx = G.fitQuarterPx(span.end - span.start, area?.clientWidth || w, scale);
        prView.scrollTick = span.start;
        fitKeysFor = clip.takeId;
      }
      if (fitKeysFor !== null && notes && notes.take.id === fitKeysFor) {
        // Drum rows keep their visible range separately (drumView).
        if (!drums) prView.topKey = G.fitTopKey(G.keyRangeOf(notes), G.wholeRows(area?.clientHeight || h, rowH));
        fitKeysFor = null;
      }
    });
  });

  // ---- WebGL: 3 surfaces ----

  type SlotName = "roll" | "vel" | "keys" | "live" | "glow";
  const handles: Record<SlotName, { update(s: GlSlot): void } | null> = { roll: null, vel: null, keys: null, live: null, glow: null };
  let rollPicture: RollPicture | null = null;
  let voicePicture: VoicePicture | null = null;
  let rollMarks: Uint8Array | null = null;
  let livePicture: LivePicture | null = null;
  let trailPicture: TrailPicture | null = null;
  let glowPicture: LivePicture | null = null;
  let sounding: number[] = [];
  const isSounding = (k: number) => sounding.includes(k);
  function setSounding(keys: number[]): void {
    if (sameKeys(keys, sounding)) return;
    sounding = keys;
    redraw("keys");
  }
  let keysGeom: G.RollGeom = { scrollTick: 0, ppt: 1, topKey: 60, rowH: 12, width: 0, height: 0 };

  /**
   * Lighting of drum row names (spec 3 (85)): the names of sounding and played rows become accent (rec while recording). The line.mark on the left is WebGL.
   * The name of the highlighted row (not lit) is gray.10 on its gray.6 ground.
   * Rewritten in the same frame as the key column picture (the names are over the key column canvas, so dirty rectangles do not increase).
   */
  let drumNamesBox = $state<HTMLElement>();
  function markDrumNames(lit: (key: number) => boolean, row: number | null): void {
    if (!drumNamesBox) return;
    for (const el of drumNamesBox.children as HTMLCollectionOf<HTMLElement>) {
      const key = Number(el.dataset.key);
      const on = lit(key);
      if (el.classList.contains("lit") !== on) el.classList.toggle("lit", on);
      const hl = !on && key === row;
      if (el.classList.contains("hl") !== hl) el.classList.toggle("hl", hl);
    }
  }
  $effect(() => {
    void transport.state;
    untrack(() => redraw("keys"));
  });

  const SLOTS: Record<SlotName, GlSlot> = {
    roll: {
      kind: "paint",
      paint: (out, box, ctx) => {
        if (rollPicture) paintRoll(out, box, rollPicture, rollMarks, ctx.dpr);
        if (rollPicture && voicePicture) paintVoice(out, box, voicePicture, ctx.dpr);
        if (rollPicture && trailShown) {
          const p: TrailPicture = { g: rollPicture.g, trail, part: "settled", left: 0, top: 0, color: trailColor, thick: trailThick() };
          paintTrail(out, box, p, ctx.dpr);
        }
      },
    },
    vel: { kind: "paint", paint: (out, box, ctx) => rollPicture && paintVelocityLane(out, box, rollPicture, ctx.dpr) },
    keys: {
      kind: "paint",
      keys: true,
      paint: (out, box, ctx) => {
        const lit = (k: number) => ctx.isDown(k) || isSounding(k) || heard.includes(k);
        const recording = transport.state === "recording";
        paintRollKeys(out, box, keysGeom, lit, ctx.dpr, { width: metrics.px("line.mark"), color: recording ? "color.rec" : "color.accent.ink" }, rowKey);
        if (keysGeom.drum) markDrumNames(lit, rowKey);
      },
    },
    live: {
      kind: "paint",
      paint: (out, box, ctx) => {
        if (livePicture) paintLive(out, box, livePicture, ctx.dpr);
        if (trailPicture) paintTrail(out, box, trailPicture, ctx.dpr);
      },
    },
    glow: { kind: "paint", paint: (out, box, ctx) => glowPicture && paintLive(out, box, glowPicture, ctx.dpr) },
  };

  function painted(node: HTMLElement, name: SlotName) {
    const h = glSlot(node, SLOTS[name]);
    handles[name] = h;
    return {
      destroy() {
        h.destroy();
        if (handles[name] === h) handles[name] = null;
      },
    };
  }
  const redraw = (name: SlotName) => handles[name]?.update(SLOTS[name]);

  /** The shape of the drag that matters for the large surface's picture. While moving or changing length it does not change from the start, so the large surface is not redrawn. */
  const serials = new WeakMap<Drag, number>();
  let serial = 0;
  const rollDragKey = $derived.by(() => {
    void dragVersion;
    const d = shownDrag;
    if (!d) return "";
    if (!serials.has(d)) serials.set(d, ++serial);
    return `${serials.get(d)}:${rollDragPart(d)}`;
  });
  function rollDragPart(d: Drag): string {
    switch (d.kind) {
      case "move":
        return `m${d.press.moved && !d.copy ? 1 : 0}`;
      case "resize":
        return `r${d.press.moved ? 1 : 0}`;
      case "box":
        return `b${d.hits.length}:${d.hits.reduce((a, b) => a + b, 0)}`;
      case "erase":
        return `e${d.hits.size}`;
      case "velocity":
        return `v${d.delta}`;
      case "draw":
        return "d";
    }
  }

  $effect(() => {
    void rollDragKey;
    const d = untrack(() => shownDrag);
    // While recording with 「弾き直し」 the take that is there stays in sight: its notes are what the keys replace.
    const notes = liveMode && !replay.replayRec ? null : n;
    rollPicture = {
      g,
      sizes,
      scale: pr.scale,
      meter,
      step,
      map,
      barStep: pr.grid.division === 0,
      shown: notes,
      origin: liveMode ? null : origin,
      selected: selFlags,
      live,
      drag: d,
      eraseHover,
      ghosts: ghosts && { notes: ghosts, playTick: untrack(() => shownTick(transport, current.telemetry, null)) },
      row: untrack(() => rowKey),
      chords: drums ? null : chordRows(timeline.chords.chords, -Infinity, Infinity),
      diff: compare.diff ?? replay.replayDiff,
      picked: compare.pickedSet,
      ear: earNotes && { notes: earNotes },
      made: aiMarks.on,
    };
    rollMarks = noteMarks(Notes.noteCount(notes), d, eraseHover);
    untrack(() => {
      redraw("roll");
      redraw("vel");
    });
  });

  // The voice of a vocal clip, over the rows and the grid of the same canvas. Drawn again when a blob is chosen or fixed,
  // and when a drag moves to another row (or another cent); not every frame.
  $effect(() => {
    void voiceVersion;
    const layout = voiceMode ? voice.layout : null;
    const held = untrack(() => voiceDrag.moving());
    const timing = untrack(() => voiceDrag.timing());
    const chosen = new Set(voiceDrag.shownSelected());
    voicePicture = layout && {
      g,
      sizes,
      layout: timing ? layout.placed(timing.markers) : layout,
      selected: chosen,
      moving: held ?? voice.sent,
      dragging: held !== null,
      before: timing && { layout, froms: timing.froms },
    };
    untrack(() => redraw("roll"));
  });

  $effect(() => {
    keysGeom = g;
    untrack(() => redraw("keys"));
  });

  // Only the note area and the key column are drawn again when the highlighted row changes; nothing else of the picture is made again.
  $effect(() => {
    const row = rowKey;
    untrack(() => {
      if (rollPicture && rollPicture.row !== row) {
        rollPicture = { ...rollPicture, row };
        redraw("roll");
      }
      redraw("keys");
    });
  });

  // The moving surface: its place (CSS px) and how far it is moved (transform).
  interface LiveBox {
    left: number;
    top: number;
    width: number;
    height: number;
    tx: number;
    ty: number;
  }
  let nowTick = $state(0);
  // ---- The guide line (guideLine.ts): the points of this pass, added in the frame loop. The newest column's
  // points are drawn on the live canvas, the ones before on the roll's own canvas ----
  let trail = emptyTrail();
  let trailVersion = $state(0);
  /** The roll's own part of the line as it was last asked to be drawn (`settledKey`). */
  let trailSettled = -1;
  const trailShown = $derived(transport.state !== "stopped" && !drums);
  const trailColor: ColorName = $derived(transport.state === "recording" || transport.state === "countIn" ? "color.rec" : "color.accent.ink");
  const trailThick = () => Math.round(metrics.px("line.mark") * metrics.dpr);
  const trailAt = $derived.by(() => {
    void trailVersion;
    return trailShown ? trailBox(trail, g, metrics.dpr) : null;
  });
  $effect(() => {
    void trailColor;
    void trailShown;
    untrack(() => {
      if (trail.ticks.length > 0) redraw("roll");
    });
  });
  /** The box of the live canvas: what is dragged or recorded, with the guide line when nothing moves the canvas. */
  const liveBox: LiveBox | null = $derived.by(() => {
    const notes = notesLiveBox;
    const line = trailAt;
    if (!line || (notes && (notes.tx !== 0 || notes.ty !== 0))) return notes;
    if (!notes) return { ...line, tx: 0, ty: 0 };
    const left = Math.min(notes.left, line.left);
    const top = Math.min(notes.top, line.top);
    const right = Math.max(notes.left + notes.width, line.left + line.width);
    const bottom = Math.max(notes.top + notes.height, line.top + line.height);
    return { left, top, width: right - left, height: bottom - top, tx: 0, ty: 0 };
  });
  const notesLiveBox: LiveBox | null = $derived.by(() => {
    void dragVersion;
    const d = shownDrag;
    if (d && n && !liveMode) {
      if (d.kind === "move" && d.press.moved) {
        const b = movedBoxOf(d);
        if (!b) return null;
        const grabKey = n.take.keys[d.grab]!;
        const ty = d.keys === 0 ? 0 : G.keyToY(g, grabKey + d.keys) - G.keyToY(g, grabKey);
        return { left: b.x0, top: b.y0, width: b.x1 - b.x0, height: b.y1 - b.y0, tx: d.ticks * ppt, ty: Number.isNaN(ty) ? 0 : ty };
      }
      if (d.kind === "resize" && d.press.moved) {
        const b = movedBoxOf(d);
        if (!b) return null;
        // When moving the start, include the part that grows to the left (from the left edge of the note area).
        const left = d.edge === "start" ? Math.min(0, b.x0) : b.x0;
        const right = d.edge === "start" ? b.x1 : areaW;
        return { left, top: b.y0, width: Math.max(1, right - left), height: b.y1 - b.y0, tx: 0, ty: 0 };
      }
    }
    if (d && d.kind === "draw") {
      const left = G.tickToX(g, d.start);
      const rows = rowsBox(d.keys);
      return rows && { left, top: rows.top, width: Math.max(1, areaW - left), height: rows.height, tx: 0, ty: 0 };
    }
    if (!d && shadow) {
      const left = G.tickToX(g, shadow.start);
      const rows = rowsBox(shadow.keys);
      return rows && { left, top: rows.top, width: Math.max(1, Math.ceil(shadow.length * ppt) + 1), height: rows.height, tx: 0, ty: 0 };
    }
    if (held.length > 0) {
      let first = Infinity;
      let y0 = Infinity;
      let y1 = -Infinity;
      for (const l of held) {
        const top = G.keyToY(g, l.key);
        if (Number.isNaN(top)) continue;
        first = Math.min(first, l.start);
        y0 = Math.min(y0, top);
        y1 = Math.max(y1, top + rowH);
      }
      if (!(y1 > y0)) return null;
      const left = G.tickToX(g, first);
      return { left, top: y0, width: Math.max(1, areaW - left), height: y1 - y0, tx: 0, ty: 0 };
    }
    return null;
  });

  /** From the top of the highest row of `keys` to the bottom of the lowest (CSS px). */
  function rowsBox(keys: readonly number[]): { top: number; height: number } | null {
    let y0 = Infinity;
    let y1 = -Infinity;
    for (const k of keys) {
      const top = G.keyToY(g, k);
      if (Number.isNaN(top)) continue;
      y0 = Math.min(y0, top);
      y1 = Math.max(y1, top + rowH);
    }
    return y1 > y0 ? { top: y0, height: y1 - y0 } : null;
  }

  /** The box at the start of the drag (CSS px of the note area). */
  function movedBoxOf(d: Drag): { x0: number; x1: number; y0: number; y1: number } | null {
    if (!n || (d.kind !== "move" && d.kind !== "resize")) return null;
    let x0 = Infinity;
    let x1 = -Infinity;
    let y0 = Infinity;
    let y1 = -Infinity;
    for (const k of d.notes) {
      const top = G.keyToY(g, n.take.keys[k]!);
      if (Number.isNaN(top)) continue;
      x0 = Math.min(x0, G.tickToX(g, Notes.noteStart(n, k)));
      // Drum squares do not show length, so up to the right edge of the square.
      x1 = Math.max(x1, drumGeom ? G.tickToX(g, Notes.noteStart(n, k)) + drumGeom.hitW + 1 : G.tickToX(g, Notes.noteEnd(n, k)));
      y0 = Math.min(y0, top);
      y1 = Math.max(y1, top + rowH);
    }
    if (!(x1 > x0)) return null;
    return { x0, x1, y0, y1 };
  }

  function liveNotesOf(d: Drag | null): LivePicture["notes"] {
    const out: { start: number; end: number; key: number; face: NoteLook; outline?: boolean }[] = [];
    const face = (i: number): NoteLook => (selFlags && selFlags[i] ? "selected" : n!.take.velocities[i]!);
    if (d && n && !liveMode) {
      if (d.kind === "move" && d.press.moved) {
        for (const i of d.notes) out.push({ start: Notes.noteStart(n, i), end: Notes.noteEnd(n, i), key: n.take.keys[i]!, face: face(i) });
        return out;
      }
      if (d.kind === "resize" && d.press.moved) {
        for (const i of d.notes) {
          const start = Notes.noteStart(n, i) + (d.edge === "start" ? d.ticks : 0);
          const end = Notes.noteEnd(n, i) + (d.edge === "end" ? d.ticks : 0);
          out.push({ start, end, key: n.take.keys[i]!, face: face(i) });
        }
        return out;
      }
    }
    if (d && d.kind === "draw") {
      for (const key of d.keys) out.push({ start: d.start, end: d.start + d.length, key, face: 127 });
      return out;
    }
    if (!d && shadow) {
      for (const key of shadow.keys) out.push({ start: shadow.start, end: shadow.start + shadow.length, key, face: "color.accent.ink", outline: true });
      return out;
    }
    for (const l of held) out.push({ start: l.start, end: Math.max(l.start, nowTick), key: l.key, face: "color.rec" });
    return out;
  }

  $effect(() => {
    const box = liveBox;
    void dragVersion;
    const d = shownDrag;
    void nowTick;
    void trailVersion;
    livePicture = box ? { g, sizes, left: box.left, top: box.top, ty: box.ty, areaH, notes: liveNotesOf(d) } : null;
    trailPicture =
      box && trailAt && box.tx === 0 && box.ty === 0
        ? { g, trail, part: "fresh", left: box.left, top: box.top, color: trailColor, thick: trailThick() }
        : null;
    untrack(() => redraw("live"));
  });

  // ---- Sounding notes light up (glow.ts). Worked out each frame from the play position; the box and picture change only with the set ----

  /** The notes sounding now (indexes in soundFor's take), lit or not. The keyboard column lights their keys. */
  let soundFor: Notes.Shown | null = null;
  let soundNow: number[] = [];
  const soundScratch: number[] = [];
  let glowEl = $state<HTMLElement>();
  /** The lit notes drawn now, their box (CSS px of the note area; null: none), and the view, take and pixel ratio they were placed for. */
  let glowShown: readonly GlowSpan[] = [];
  let glowAt: GlowBox | null = null;
  let glowView: G.RollGeom | null = null;
  let glowTake: Notes.Shown | null = null;
  let glowDpr = 0;
  /** Placed again in the next frame: something the box depends on changed (with the roll's own picture), or the set changed. */
  let glowStale = false;
  /** A change shown in two frames, whose second is still to come. */
  let glowPending = false;
  let glowStyle = "";

  const areaHeight = $derived(areaRect?.height ?? areaH);
  const glowOn = $derived(
    glowShows({
      setting: app.workspace.noteGlow,
      state: transport.state,
      recordingShown: liveMode,
      dragging: !!shownDrag,
      tracks: song.tracks,
      track: shown.track,
    }),
  );
  const glowFace: ColorName = $derived(shown.track ? AG.trackColor(shown.track) : "color.accent.ink");
  const glowLimit = $derived(glowMaxWidth(app.workspace.viewportWidth, app.workspace.viewportHeight, areaHeight));
  $effect(() => {
    void [glowOn, g, sizes, glowFace, glowLimit, metrics.dpr];
    glowStale = true;
  });

  /** The lit notes as they are placed in the view now: in rows and columns that show, cut to the note area. */
  function glowSpans(notes: Notes.Shown, indexes: readonly number[]): GlowSpan[] {
    const out: GlowSpan[] = [];
    for (const i of indexes) {
      const top = G.keyToY(g, notes.take.keys[i]!);
      if (Number.isNaN(top) || top + rowH <= 0 || top >= areaHeight) continue;
      const x0 = G.tickToX(g, Notes.noteStart(notes, i));
      const x1 = drumGeom ? x0 + drumGeom.hitW + 1 : G.tickToX(g, Notes.noteEnd(notes, i));
      const a = Math.max(0, x0);
      const b = Math.min(areaW, x1);
      if (b > a) out.push({ note: i, x0: a, x1: b });
    }
    return out;
  }

  function updateGlow(): void {
    const notes = soundFor;
    const target = glowOn && notes ? glowFit(glowSpans(notes, soundNow), glowLimit) : [];
    const dpr = metrics.dpr;
    const next = glowNext(glowOn ? glowAt : null, glowShown, target, glowLimit, areaW, dpr, glowView !== g || glowTake !== notes || glowDpr !== dpr);
    glowPending = next.pending;
    glowStale = false;
    glowShown = next.lit;
    glowAt = next.box;
    glowView = g;
    glowTake = notes;
    glowDpr = dpr;
    placeGlow();
  }

  /** Writes the box (moved by transform, the note area's top and bottom) and asks for the picture. */
  function placeGlow(): void {
    const el = glowEl;
    if (!el) return;
    const box = glowAt;
    const x0 = box ? box.x0 : 0;
    const w = box ? box.x1 - box.x0 : 0;
    const h = w > 0 ? areaHeight : 0;
    const style = `${x0} ${w} ${h}`;
    if (style !== glowStyle) {
      glowStyle = style;
      el.style.transform = `translateX(${x0}px)`;
      el.style.width = `${w}px`;
      el.style.height = `${h}px`;
    }
    const notes = glowTake;
    const face = glowFace;
    glowPicture =
      w > 0 && notes
        ? {
            g,
            sizes,
            left: x0,
            top: 0,
            ty: 0,
            areaH: areaHeight,
            notes: glowShown.map((s) => ({ start: Notes.noteStart(notes, s.note), end: Notes.noteEnd(notes, s.note), key: notes.take.keys[s.note]!, face })),
          }
        : null;
    redraw("glow");
  }

  /** Nothing sounds (stopped): the keyboard column and the notes go back. */
  function quiet(): void {
    if (trail.ticks.length > 0) redraw("roll");
    trail = emptyTrail();
    trailSettled = -1;
    trailVersion += 1;
    soundFor = null;
    soundNow = [];
    setSounding([]);
    glowShown = [];
    glowAt = null;
    glowTake = null;
    glowPending = glowStale = false;
    placeGlow();
  }

  // ---- Moving things: the play line, page turns, sounding notes, the tip of notes being recorded ----

  let playLine = $state<HTMLElement | null>(null);
  /** The width of the play line's box, which reaches back from the line (AG.lineReach). Changes only with the zoom, the scale and the tempos. */
  const lineReach = $derived(AG.lineReach(ppt, TimeBars.fastestTempo(timeline), metrics.dpr));
  let offsetUs: number | null = null;
  let drawnLinePx = NaN;
  let drawnLineRec = false;

  function placeLine(tick: number): void {
    const line = playLine;
    if (!line) return;
    const dpr = metrics.dpr;
    const px = Math.round((tick - prView.scrollTick) * ppt * dpr);
    const recLine = transport.state === "recording" || transport.state === "countIn";
    if (px === drawnLinePx && recLine === drawnLineRec) return;
    drawnLinePx = px;
    drawnLineRec = recLine;
    line.style.transform = `translateX(${px / dpr}px)`;
    line.style.visibility = px < 0 || px / dpr >= areaW ? "hidden" : "";
  }

  // The line of the part the ear-copy desk plays, while it is heard (the song stands still then). It moves by the
  // screen's clock from when a new `serial` came, as the play line does between telemetry readings.
  let earLine = $state<HTMLElement | null>(null);
  let earSince: { serial: number; at: number } | null = null;
  let earDrawnPx = NaN;
  function placeEarLine(tick: number | null): void {
    const line = earLine;
    if (!line) return;
    if (tick === null) {
      earDrawnPx = NaN;
      if (line.style.visibility !== "hidden") line.style.visibility = "hidden";
      return;
    }
    const dpr = metrics.dpr;
    const px = Math.round((tick - prView.scrollTick) * ppt * dpr);
    if (px === earDrawnPx) return;
    earDrawnPx = px;
    line.style.transform = `translateX(${px / dpr}px)`;
    line.style.visibility = px < 0 || px / dpr >= areaW ? "hidden" : "visible";
  }
  const earHeard = $derived(pr.ear && pr.ear.playing && pr.ear.heardMs > 0 && earNotes !== null ? pr.ear : null);
  $effect(() => {
    const view = earHeard;
    void earLine;
    if (!view) {
      earSince = null;
      untrack(() => placeEarLine(null));
      return;
    }
    if (earSince?.serial !== view.serial) earSince = { serial: view.serial, at: performance.now() + untrack(() => app.audio.latencyMs ?? 0) };
    earDrawnPx = NaN;
    const since = earSince.at;
    return everyGlFrame(() => placeEarLine(earLineTick(view, map, performance.now() - since)));
  });

  /** A pointer is held down in the piano roll: no page turn then (what is held would slip from under the pointer). */
  let pointerHeld = false;
  const letGo = () => (pointerHeld = false);

  function frame(): void {
    const tel = current.telemetry;
    const tick = shownTick(transport, tel, offsetUs === null ? null : performance.now() * 1000 + offsetUs);
    const scrolled = prView.scrollTick;
    if (prView.follow && areaW > 0 && !pointerHeld) {
      const x = AG.followScroll(tick * ppt, prView.scrollTick * ppt, areaW);
      if (x !== prView.scrollTick * ppt) prView.scrollTick = x / ppt;
    }
    placeLine(tick);
    if (!drums && addToTrail(trail, tel)) trailVersion += 1;
    // Measured against the view the roll was last drawn with: a page turn made above reaches it in the next frame.
    const settled = rollPicture && trailShown ? settledKey(trail, rollPicture.g) : -1;
    if (settled !== trailSettled) {
      trailSettled = settled;
      redraw("roll");
    }
    const notes = liveMode ? null : n;
    soundingNotes(notes && notes.take, shown.takeClip, tick, soundScratch, notes?.maxLength);
    if (notes !== soundFor || !sameKeys(soundScratch, soundNow)) {
      soundFor = notes;
      soundNow = soundScratch.slice();
      setSounding(keysOf(notes && notes.take, soundNow));
      glowStale = true;
    }
    // A page turn draws the note area again in the next frame; the lit notes are placed in that frame too.
    if ((glowStale || glowPending) && prView.scrollTick === scrolled) updateGlow();
    if (rec) {
      const l = tel?.position?.lap ?? rec.lap;
      if (l !== lap) lap = l;
      const px = Math.round(tick * ppt * metrics.dpr);
      if (held.length > 0 && px !== Math.round(nowTick * ppt * metrics.dpr)) nowTick = tick;
    }
  }

  let lastState = "stopped";
  $effect(() => {
    const s = transport.state;
    if (lastState === "stopped" && s !== "stopped") prView.follow = true;
    lastState = s;
  });

  $effect(() => {
    if (transport.state === "stopped") {
      untrack(quiet);
      return;
    }
    if (offsetUs === null) {
      clockOffsetUs().then(
        (v) => (offsetUs = v),
        () => {},
      );
    }
    return everyGlFrame(frame);
  });

  $effect(() => {
    void playLine;
    void prView.scrollTick;
    void ppt;
    void areaW;
    const stopped = transport.state === "stopped";
    const position = transport.position;
    drawnLinePx = NaN;
    if (stopped) untrack(() => placeLine(position));
  });
  const lineRec = $derived(transport.state === "countIn" || transport.state === "recording");

  // ---- Text: note names in the ruler and the keyboard column ----

  const LABEL_MIN_PX = 40;
  const rulerLabels = $derived.by(() => {
    const out: { tick: number; x: number; text: string; bar: boolean }[] = [];
    if (!(areaW > 0)) return out;
    const end = prView.scrollTick + areaW / ppt;
    const every = (perBeat: number, perBar: number) =>
      perBeat * ppt >= LABEL_MIN_PX ? perBeat : perBar * Math.max(1, Math.ceil(LABEL_MIN_PX / (perBar * ppt)));
    const at = { bar: 0, beat: 0, tick: 0 };
    eachLine(map, prView.scrollTick, end, every, (tick, kind) => {
      map.barBeatTick(tick, at);
      out.push({ tick, x: (tick - prView.scrollTick) * ppt, text: `${at.bar}.${at.beat}`, bar: kind === 0 });
    });
    return out;
  });
  /** Marker names on the ruler (spec 2 "Marker on the piano roll ruler"; cannot be pressed). */
  const rulerMarkers = $derived.by(() => {
    if (!(areaW > 0)) return [];
    return timeline.markers
      .map((m) => ({ id: m.id, name: m.name, x: (m.tick - prView.scrollTick) * ppt }))
      .filter((m) => m.x > -areaW && m.x < areaW);
  });
  /** The widths of names and beat numbers (CSS px). Beat numbers covered by a name are not shown (spec 3, mock R11-Answers92). */
  const markerW: Record<number, number> = $state({});
  const labelW: Record<number, number> = $state({});
  const shownLabels = $derived(labelsBesideMarkers(rulerLabels, rulerMarkers, labelW, markerW));
  $effect(() => {
    const ticks = rulerLabels.map((l) => l.tick);
    const ids = rulerMarkers.map((m) => m.id);
    untrack(() => {
      keepWidthsOf(labelW, ticks);
      keepWidthsOf(markerW, ids);
    });
  });
  /** Drum row names. Rows hit in this clip are gray.10, others gray.9 (the scene drumRoll; unused rows are not darkened either). */
  const usedKeys = $derived.by(() => {
    const used = new Set<number>();
    if (!drums || !n) return used;
    for (let i = 0; i < n.take.keys.length; i++) if (Notes.noteShown(n, i)) used.add(n.take.keys[i]!);
    return used;
  });
  const drumLabels = $derived.by(() => {
    const out: { key: number; y: number; name: string; term: string | null; note: string; used: boolean }[] = [];
    const d = drumGeom;
    if (!d) return out;
    const rows = Math.min(d.keys.length - d.top, G.rowsShown(g));
    for (let r = 0; r < rows; r++) {
      const key = d.keys[d.top + r]!;
      const name = drumName(key, d.names) ?? G.noteName(key);
      out.push({ key, y: r * rowH, name, term: drumTerm(name), note: G.noteName(key), used: usedKeys.has(key) });
    }
    return out;
  });
  /**
   * Every row's letter, the octave only on C rows; only the C rows when a row is lower than the label's text.
   * Placed from key 127 down and moved together by `keyLabelsY`, so a vertical scroll moves one box and changes no label.
   */
  const keyLabels = $derived.by(() => {
    const out: { key: number; y: number; text: string }[] = [];
    if (drums) return out;
    const all = G.allRowLetters(rowH, metrics.px("text.s.size"));
    for (let key = G.KEY_MAX; key >= G.KEY_MIN; key--) {
      const text = G.rowLabel(key, all);
      if (text) out.push({ key, y: (G.KEY_MAX - key) * rowH, text });
    }
    return out;
  });
  const keyLabelsY = $derived(-(G.KEY_MAX - prView.topKey) * rowH);
  /** The highlighted row's part in the name field (the rest of the band is WebGL). NaN: none. */
  const bandY = $derived(rowKey === null || drums ? NaN : G.keyToY(g, rowKey));
  const bandColor = `var(--${ROW_HIGHLIGHT.replaceAll(".", "-")})`;

  // ---- Ruler: pressing sets the play position (snapped to the grid; not with Shift), dragging sets the loop range (in bars; the same as the arrange ruler) ----

  const rulerView = $derived<AG.View>({ pxPerTick: ppt, scrollX: prView.scrollTick * ppt, width: areaW });
  const songLoop = $derived(song.loopOn ? TimeBars.loopBars(song.loopRange, map) : null);
  /** The look while dragging. Removed when Rust's answer (the next diff) comes. */
  let loopPreview = $state<TimeBars.BarRange | null>(null);
  const shownLoop = $derived(loopPreview ? TimeBars.barLoop(loopPreview, map) : songLoop);
  let rulerDrag: { d: Ruler.RulerDrag; downX: number; left: number; letGo: () => void } | null = null;
  $effect(() => {
    void current.rev;
    untrack(() => {
      if (!rulerDrag) loopPreview = null;
    });
  });
  const loopX = (tick: number) => AG.tickToX(rulerView, tick);

  function rulerDown(e: PointerEvent): void {
    if (e.button !== 0 || busy) return;
    const left = (e.currentTarget as HTMLElement).getBoundingClientRect().left;
    const x = e.clientX - left;
    const letGo = holdPointer(e.currentTarget as HTMLElement, e, { move: rulerMove, end: (how, ev) => (how === "up" && ev ? rulerUp(ev) : rulerCancel()) });
    rulerDrag = { d: Ruler.startRulerDrag(rulerView, x, map, songLoop, metrics.px("space.2")), downX: x, left, letGo };
  }
  function rulerMove(e: PointerEvent): void {
    if (!rulerDrag) return;
    const x = e.clientX - rulerDrag.left;
    if (Math.abs(x - rulerDrag.downX) >= metrics.px("space.1")) loopPreview = Ruler.dragRange(rulerDrag.d, rulerView, x, map);
  }
  function rulerUp(e: PointerEvent): void {
    if (!rulerDrag) return;
    const r = rulerDrag;
    r.letGo();
    rulerDrag = null;
    const x = e.clientX - r.left;
    let command: Command;
    if (Math.abs(x - r.downX) < metrics.px("space.1")) {
      loopPreview = null;
      const tick = AG.xToTick(rulerView, r.downX);
      command = { type: "locate", tick: Math.max(0, e.shiftKey ? Math.round(tick) : gridTick(map, tick, step, false, pr.grid.division === 0)) };
    } else {
      const range = Ruler.dragRange(r.d, rulerView, x, map);
      command = { type: "setLoop", fromBar: range.from, toBar: range.to };
    }
    const before = current.rev;
    // If the range did not change no diff comes, so the look is removed by the rev of the reply.
    void send(command).then((rev) => {
      if (rev === before && !rulerDrag) loopPreview = null;
    });
  }
  function rulerCancel(): boolean {
    if (!rulerDrag) return false;
    rulerDrag.letGo();
    rulerDrag = null;
    loopPreview = null;
    return true;
  }
  // Esc: cancels the loop range drag and goes back to the previous range (spec 4).
  onMount(() => onDragCancel(rulerCancel));
  onDestroy(() => rulerDrag?.letGo());

  // ---- Context menu: on a note, and on an empty place in the note area ----

  function contextMenu(e: MouseEvent): void {
    e.preventDefault();
    if (drag.drag || !area) return;
    prView.focus = "pianoRoll";
    prView.picked = "notes";
    const notes = liveMode ? null : n;
    const p = at(e);
    const hit = G.hitNote(notes, g, p.x, p.y, 0);
    // For a note that is not selected, select only it first.
    if (hit && notes && !Notes.indexesOf(sentRanges).includes(hit.note)) {
      void send({ type: "selectNotes", take: notes.take.id, notes: [hit.note], mode: "replace" });
    }
    // A row is pressed after the list is shown, so the intent is made from the state at that time.
    const actions: RollMenuActions = {
      key(k) {
        const state = current.state;
        if (!state) return;
        const c = pianoRollCommand(k, { state, shown: liveMode ? null : shownFor(shown.take, shown.takeClip), playTick: shownTick(state.transport, current.telemetry, null) });
        if (c) void send(c);
      },
      unquantize() {
        const state = current.state;
        const shownNow = liveMode ? null : n;
        if (!state || !shownNow || state.pianoRoll.take !== shownNow.take.id) return;
        const picked = Notes.indexesOf(state.pianoRoll.selectedNotes).filter((i) => i < shownNow.take.starts.length);
        void send({ type: "unquantize", take: shownNow.take.id, notes: picked });
      },
      pasteAt: (tick) => void send({ type: "pasteNotes", at: tick }),
    };
    const entries = rollMenu(
      {
        onNote: hit !== null && notes !== null,
        busy: transport.state === "recording" || transport.state === "countIn",
        clipboard: pr.clipboardNotes > 0,
        origin: (notes?.take.origin ?? 0) !== 0,
        pasteAt: gridTick(map, G.xToTick(g, p.x), step, false, pr.grid.division === 0),
        mac: platform === "mac",
      },
      actions,
    );
    // On a note.
    if (hit && notes && current.state) entries.push({ kind: "separator" }, aiPointMenuRow(current.state, { x: e.clientX, y: e.clientY }, send));
    closeContextMenu();
    openContextMenu(e.clientX, e.clientY, entries);
  }

  // ---- The box for choosing ----

  const boxFrame = $derived.by(() => {
    void dragVersion;
    const d = shownDrag;
    if (!d || d.kind !== "box" || !d.press.moved || d !== drag.drag) return null;
    return { x: Math.min(d.press.x, d.x), y: Math.min(d.press.y, d.y), w: Math.abs(d.x - d.press.x), h: Math.abs(d.y - d.press.y) };
  });

  // ---- The horizontal bar ----

  const scrollTotal = $derived(Math.max((scrollMaxTick + areaW / 2 / ppt) * ppt + areaW / 2, prView.scrollTick * ppt + areaW));
</script>

<svelte:window onpointerup={letGo} onpointercancel={letGo} onblur={rollLeave} />

<div
  class="roll"
  class:drums
  use:glRegion={"pianoRoll"}
  role="presentation"
  onpointerdowncapture={() => (pointerHeld = true)}
  onpointermove={rollMove}
  onpointerenter={() => (areaBox = null)}
  onpointerleave={rollLeave}
>
  <div class="ruler">
    <div class="ruler-gap">
      <button
        class="m-plain vzoom"
        disabled={drums ? drumRowsPx <= DRUM_ROW_MIN : prView.rowPx === ROW_PX_STEPS[0]}
        aria-label={t("menu.zoomRowsOut")}
        onclick={() => zoomRowsBy(-1)}
        data-test="pr-row-zoom-out">{t("zoom.outMark")}</button
      >
      <button
        class="m-plain vzoom"
        aria-label={t("menu.zoomRowsIn")}
        disabled={drums ? drumRowsPx >= DRUM_ROW_MAX : prView.rowPx === ROW_PX_STEPS[ROW_PX_STEPS.length - 1]}
        onclick={() => zoomRowsBy(1)}
        data-test="pr-row-zoom-in">{t("zoom.inMark")}</button
      >
    </div>
    <div
      class="ruler-marks"
      role="presentation"
      onpointerdown={rulerDown}
      data-test="pr-ruler"
    >
      {#if shownLoop}
        <div class="loop-mark" style:left="{loopX(shownLoop.start)}px" style:width="{loopX(shownLoop.end) - loopX(shownLoop.start)}px"></div>
      {/if}
      {#each shownLabels as l (l.tick)}
        <span class="m-num mark" class:bar={l.bar} style:left="{l.x}px" bind:offsetWidth={labelW[l.tick]}>{l.text}</span>
      {/each}
      {#each rulerMarkers as m (m.id)}
        <span class="ruler-marker m-lbl" style:left="{m.x}px" bind:offsetWidth={markerW[m.id]} data-test="pr-ruler-marker">{m.name}</span>
      {/each}
    </div>
  </div>
  <div class="middle" onwheel={wheel}>
    <div
      class="keys"
      role="presentation"
      onpointerdown={keysDown}
      onpointerenter={() => (areaBox = null)}
      data-test="pr-keys"
    >
      {#if drums}
        <div class="drum-names" class:rec={transport.state === "recording"} data-test="pr-drum-names" bind:this={drumNamesBox}>
          {#each drumLabels as k (k.key)}
            <span class="drum-name" class:used={k.used} style:top="{k.y}px" style:height="{rowH}px" use:tipAround={k.note} data-key={k.key} data-cut-off
              >{#if k.term}{#each termParts(k.name, k.term) as piece, j (j)}{#if piece.term}<span use:term={k.term}>{piece.text}</span
                    >{:else}{piece.text}{/if}{/each}{:else}{k.name}{/if}</span
            >
          {/each}
        </div>
      {:else}
        <div class="key-names">
          <div
            class="row-band"
            style:height="{rowH}px"
            style:background={bandColor}
            style:transform="translateY({Number.isNaN(bandY) ? 0 : bandY}px)"
            style:visibility={Number.isNaN(bandY) ? "hidden" : null}
            data-test="pr-row-band"
          ></div>
          <div class="key-labels" style:transform="translateY({keyLabelsY}px)">
            {#each keyLabels as k (k.key)}
              <span class="m-num key-name" style:top="{k.y}px" style:height="{rowH}px" data-key={k.key}>{k.text}</span>
            {/each}
          </div>
        </div>
      {/if}
      <div class="key-shapes" use:glRegion={"pianoRollKeys"} use:painted={"keys"}></div>
    </div>
    <div class="notes">
    <div
      class="area"
      role="presentation"
      bind:this={area}
      bind:clientWidth={areaW}
      bind:clientHeight={areaH}
      bind:contentRect={areaRect}
      style:cursor={cursorStyle}
      onpointerdown={(e) => down(e, "notes")}
      onpointermove={(e) => holding === null && move(e, "notes")}
      onpointerleave={leave}
      oncontextmenu={contextMenu}
    >
      <div class="fill" use:painted={"roll"}></div>
      {#if boxFrame}
        <div class="box-frame" style:left="{boxFrame.x}px" style:top="{boxFrame.y}px" style:width="{boxFrame.w}px" style:height="{boxFrame.h}px"></div>
      {/if}
      {#if voiceBox}
        <div class="box-frame" style:left="{voiceBox.x}px" style:top="{voiceBox.y}px" style:width="{voiceBox.w}px" style:height="{voiceBox.h}px"></div>
      {/if}
      {#if voiceMode && voice.view && voice.view.state !== "ready"}
        <div class="empty-hint" data-test="pr-voice-hint">
          <span>{t(voice.view.state === "listening" ? "voice.listening" : "voice.unreadable")}</span>
        </div>
      {/if}
      <div class="play-line" class:rec={lineRec} style:--reach="{lineReach}px" bind:this={playLine}></div>
      <div class="ear-line" bind:this={earLine} data-test="pr-ear-line"></div>
      {#if shown.clip === null && !liveMode && !earNotes?.length}
        <div class="empty-hint" data-test="pr-empty-hint">
          <span class="strong">{t("pr.emptyTitle")}</span>
          <span
            >{#each textParts("pr.emptyBody", { key: t("key.toolDraw") }) as part, i (i)}{#if part.hole !== null}<span class="m-num"
                  >{part.text}</span
                >{:else}{part.text}{/if}{/each}</span
          >
        </div>
      {/if}
    </div>
    <HScrollbar total={scrollTotal} visible={areaW} offset={prView.scrollTick * ppt} onscroll={(x) => scrollToTick(x / ppt)} />
    </div>
  </div>
  {#if velocityLane.open}
  <div class="velocity" data-test="pr-velocity">
    <div class="velocity-head">
      <button class="m-plain m-hi fold m-focus-in" aria-expanded="true" onclick={() => (velocityLane.open = false)} data-test="pr-velocity-fold"
        >▾ <span use:term={"ベロシティ"}>{t("pr.velocity")}</span></button
      >
      {#if selectedRanges.length > 0 && n}
        {@const values = Notes.indexesOf(selectedRanges).slice(0, 3).map((i) => n.take.velocities[i])}
        <span class="m-num m-lbl">{t("pr.velocitySelected", { values: values.join(" ") })}</span>
      {:else}
        <span></span>
      {/if}
      <span class="m-num m-lbl">{t("pr.velocityScale")}</span>
    </div>
    <div
      class="bars"
      role="presentation"
      bind:clientHeight={velH}
      style:cursor={cursorStyle}
      onpointerdown={(e) => down(e, "velocity")}
      onpointermove={(e) => holding === null && move(e, "velocity")}
    >
      <div class="fill" use:painted={"vel"}></div>
    </div>
  </div>
  {/if}
  <CcLanes {g} {meter} {step} take={liveMode ? null : n} {areaH} {liveHost} {onreading} />
  <div class="live-host" use:glRegion={"pianoRollLive"} bind:this={liveHost}>
    <div class="glow-box" bind:this={glowEl} use:painted={"glow"} data-test="pr-glow"></div>
    {#if liveBox}
      <div
        class="live-box"
        style:left="{liveBox.left}px"
        style:top="{liveBox.top}px"
        style:width="{liveBox.width}px"
        style:height="{liveBox.height}px"
        style:transform={liveBox.tx || liveBox.ty ? `translate(${liveBox.tx}px, ${liveBox.ty}px)` : null}
        use:painted={"live"}
      ></div>
    {/if}
  </div>
</div>

<style>
  .roll {
    --pr-keys: var(--size-col-keys);
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    position: relative;
  }
  /* The drum key column is 132 wide (spec 3). The CC lane heading column has the same width. */
  .roll.drums {
    --pr-keys: var(--part-drum-keys);
  }
  .ruler {
    height: var(--mock-pianoroll-ruler);
    flex-shrink: 0;
    display: flex;
    background: var(--color-gray-3);
    border-bottom: var(--line-hair) solid var(--color-line-thin);
  }
  .ruler-gap {
    box-sizing: border-box;
    width: var(--pr-keys);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--mock-pianoroll-row-zoom-gap);
    padding: 0 var(--space-1);
    border-right: var(--line-hair) solid var(--color-gray-6);
  }
  /* Vertical − ＋ (the scene pianoRoll): 20 wide, 18 high toggles. 「使えない」 at the smallest and largest steps. */
  .vzoom {
    box-sizing: border-box;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: var(--part-toggle-size);
    height: var(--mock-pianoroll-row-zoom-h);
    padding: 0;
    border: var(--line-hair) solid var(--color-gray-6);
    border-radius: var(--radius-1);
    background: var(--color-gray-1);
    color: var(--color-gray-8);
  }
  .vzoom:hover:not(:disabled) {
    border-color: var(--color-gray-8);
    color: var(--color-gray-10);
  }
  .vzoom:active:not(:disabled) {
    background: var(--color-gray-2);
    border-color: var(--color-gray-8);
  }
  .vzoom:disabled {
    border-color: var(--color-gray-5);
    color: var(--color-gray-7);
    cursor: default;
  }
  .ruler-marks {
    flex: 1;
    min-width: 0;
    position: relative;
    overflow: hidden;
    touch-action: none;
  }
  .loop-mark {
    position: absolute;
    top: 0;
    height: var(--mock-arrange-loop);
    background: var(--color-accent-ink);
    pointer-events: none;
  }
  /* Ruler markers (spec 2: the name in gray.8, with a gray.8 line.hair on its left; cannot be pressed). The name is laid over the beat numbers on a gray.3 background (spec 3, R11-Answers92). */
  .ruler-marker {
    position: absolute;
    top: 0;
    bottom: 0;
    display: flex;
    align-items: center;
    padding: 0 var(--space-1);
    background: var(--color-gray-3);
    border-left: var(--line-hair) solid var(--color-gray-8);
    white-space: nowrap;
    pointer-events: none;
  }
  .mark {
    position: absolute;
    top: 0;
    bottom: 0;
    display: flex;
    align-items: center;
    padding-left: var(--space-1);
    color: var(--color-gray-8);
    white-space: nowrap;
  }
  .mark.bar {
    color: var(--color-gray-10);
  }
  .middle {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .keys {
    width: var(--pr-keys);
    flex-shrink: 0;
    display: flex;
    background: var(--color-gray-3);
    border-right: var(--line-hair) solid var(--color-gray-6);
    overflow: hidden;
    touch-action: none;
  }
  .key-names {
    width: var(--mock-pianoroll-key-label);
    flex-shrink: 0;
    position: relative;
  }
  .row-band,
  .key-labels {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
  }
  .key-name {
    position: absolute;
    right: 0;
    padding-right: var(--space-1);
    display: flex;
    align-items: center;
    color: var(--color-gray-8);
  }
  .key-shapes {
    flex: 1;
    min-width: 0;
  }
  /* Drum row names (the scene drumRoll): the gray.5 background is WebGL (key-shapes across the column), the names are HTML over it. */
  .drums .keys {
    position: relative;
  }
  .drums .key-shapes {
    position: absolute;
    inset: 0;
  }
  .drum-names {
    position: absolute;
    inset: 0;
    z-index: 1;
  }
  .drum-name {
    position: absolute;
    left: 0;
    right: 0;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    padding: 0 var(--space-2);
    overflow: hidden;
    white-space: nowrap;
    color: var(--color-gray-9);
  }
  .drum-name.used {
    color: var(--color-gray-10);
  }
  .drum-names :global(.drum-name.hl) {
    color: var(--color-gray-10);
  }
  .drum-names :global(.drum-name.lit) {
    color: var(--color-accent-ink);
  }
  .drum-names.rec :global(.drum-name.lit) {
    color: var(--color-rec);
  }
  .notes {
    flex: 1;
    min-width: 0;
    position: relative;
  }
  .area {
    position: absolute;
    inset: 0;
    overflow: hidden;
    touch-action: none;
  }
  .fill {
    position: absolute;
    inset: 0;
  }
  .live-host {
    position: absolute;
    left: var(--pr-keys);
    right: 0;
    top: var(--mock-pianoroll-ruler);
    bottom: 0;
    overflow: hidden;
    pointer-events: none;
    z-index: 1;
  }
  .live-box {
    position: absolute;
  }
  /* The box of the lit notes: written by placeGlow (moved by transform, kept while the lit notes stay inside it, as tall as the note area). */
  .glow-box {
    position: absolute;
    left: 0;
    top: 0;
    width: 0;
    height: 0;
  }
  .box-frame {
    position: absolute;
    border: var(--line-hair) solid var(--color-accent-ink);
    pointer-events: none;
    z-index: 2;
  }
  /* The hint where there is no clip (the scene pianoRollEmpty; the same shape as the 「音が出ました」 box). A box that cannot be pressed, so the note area below can be pressed. */
  .empty-hint {
    position: absolute;
    left: var(--space-6);
    top: var(--space-6);
    z-index: 2;
    box-sizing: border-box;
    width: var(--mock-pianoroll-empty-hint);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-3);
    background: var(--color-gray-3);
    border: var(--line-hair) solid var(--color-gray-7);
    color: var(--color-gray-8);
    white-space: normal;
    pointer-events: none;
  }
  .empty-hint .strong {
    color: var(--color-gray-10);
  }
  /* The line is the right border of a clear box that reaches back from it (--reach), so its old and new places are one repaint rectangle. */
  .play-line {
    position: absolute;
    left: calc(var(--line-hair) - var(--reach));
    top: 0;
    bottom: 0;
    width: var(--reach);
    box-sizing: border-box;
    border-right: var(--line-hair) solid var(--color-accent-ink);
    pointer-events: none;
    z-index: 3;
  }
  .play-line.rec {
    border-right-color: var(--color-rec);
  }
  .ear-line {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    width: var(--line-hair);
    background: var(--color-gray-10);
    pointer-events: none;
    z-index: 3;
    visibility: hidden;
  }
  .notes :global([data-testid="hscrollbar"]) {
    z-index: 4;
  }
  .velocity {
    height: var(--size-lane-vel);
    flex-shrink: 0;
    display: flex;
    border-top: var(--line-hair) solid var(--color-gray-6);
  }
  .velocity-head {
    width: var(--pr-keys);
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    padding: var(--space-1) var(--space-2);
    background: var(--color-gray-3);
    border-right: var(--line-hair) solid var(--color-gray-6);
    white-space: nowrap;
    overflow: hidden;
  }
  .fold {
    align-self: flex-start;
  }
  .fold:hover {
    box-shadow: inset 0 0 0 var(--line-hair) var(--color-gray-8);
  }
  .fold:active {
    background: var(--color-gray-2);
    box-shadow: inset 0 0 0 var(--line-hair) var(--color-gray-8);
  }
  .bars {
    flex: 1;
    min-width: 0;
    position: relative;
    overflow: hidden;
    touch-action: none;
  }
</style>
