// 「音程を直す」 in the piano roll (round 13, V5): the voice of a vocal clip laid on the song's ticks and the key rows,
// and the mouse over its blobs. Does not know the DOM.
// A blob is chosen like a note (click, Shift, a box). Dragging the chosen blobs up or down puts each on its nearest key
// and moves it by rows of a semitone (with Shift, steps of 1 cent are added to each); while moving only the look
// changes, and one intent is sent on release. Esc goes back to before moving. Which blobs are chosen is the screen's
// own (they are named by the file frame they start at, which stays the same through every fix).
// Round 14 R4: the blobs also move left and right. A blob is heard where the take's warp markers put it (`atOf`); a drag
// to the side (or of an edge of a blob) makes markers with the arithmetic of voiceTime.ts, the screen draws the voice with
// them while the drag is held, and one `moveVoiceBlobs` is sent on release. Without Shift the dragged head (or end) goes
// to the lines of the grid, with Shift anywhere. Which way a drag goes is decided when it leaves the press: further to
// the side than up or down is time, else pitch.

import { FIX_CENTS_MAX, FIX_FINE_CENTS, FIX_STEP_CENTS, type ClipView, type Command, type PitchFix, type Voice } from "../../bridge";
import type { TempoMap } from "../../time/tempoMap";
import { atOf, type Marker } from "../../time/warpMap";
import { cachedSourceMap, clipFrameAt } from "../arrange/follow";
import { blobsShifted, type BlobPart, type BlobSpan } from "./voiceTime";
import type { Mods } from "./drag";
import type { RollGeom } from "./geom";

/** A blob where it is heard. */
export interface PlacedBlob {
  /** `VoiceBlob.from`: its name. */
  from: number;
  /** Song ticks, cut to the clip. */
  start: number;
  end: number;
  /** The song tick at which its head is heard, not cut to the clip. */
  head: number;
  /** Where it would be heard with no warp (where it was sung), cut to the clip; the same as `start` and `end` for a blob that was not moved in time. */
  sungStart: number;
  sungEnd: number;
  /** The mean pitch as sung, with the clip's semitones and cents (a MIDI note number with its fraction). */
  sung: number;
  cents: number;
  flatten: number;
}

export interface VoiceLayout {
  clip: number;
  take: number;
  /** The blobs that are heard in the clip and have a pitch, in the order of `start`. */
  blobs: PlacedBlob[];
  /** The measured pitch inside the clip: the song tick of each point, its pitch as sung (with the clip's semitones and cents; NaN for no voice), and the blob it belongs to (−1 for none). */
  lineTicks: Float64Array;
  lineNotes: Float32Array;
  lineBlobs: Int32Array;
  /** Every blob of the take as file frames, in order (also those that are not heard in the clip or have no pitch): what a drag in time reckons with. */
  spans: BlobSpan[];
  /** The warp markers the voice is placed with. */
  markers: readonly Marker[];
  song: TempoMap;
  /** The song tick at which what would sound at file frame `at` with no warp is heard, and the other way round. */
  tickOf(at: number): number;
  frameAt(tick: number): number;
  /** The same voice placed with other markers (a drag in time that is held). */
  placed(markers: readonly Marker[]): VoiceLayout;
}

/** The song tick at which file frame `frame` of the clip's take is heard (the other way round of `clipFrameAt`). */
export function clipTickAt(song: TempoMap, source: TempoMap | null, clip: ClipView, frame: number): number {
  const audio = clip.audio!;
  const zero = clip.start + clip.takeOffset;
  const seconds = (frame - audio.firstFrame) / audio.sampleRate;
  return source === null ? song.tickAt(song.secondsAt(zero) + seconds) : zero + source.tickAt(seconds);
}

/** The voice of `clip`'s shown take, placed in the song by the take's warp markers (or by `markers`). */
export function layoutVoice(voice: Voice, clip: ClipView, song: TempoMap, markers: readonly Marker[] = clip.audio!.warp): VoiceLayout {
  const audio = clip.audio!;
  const source = cachedSourceMap(audio.sourceTempo);
  const transpose = audio.stretch.semitones + audio.stretch.cents / 100;
  const tickAt = (at: number) => clipTickAt(song, source, clip, at);
  const tickOf = markers.length === 0 ? tickAt : (frame: number) => tickAt(atOf(markers, frame));

  const blobs: PlacedBlob[] = [];
  /** For each placed blob, the frames it has in the file. */
  const frames: [number, number][] = [];
  for (const b of voice.blobs) {
    if (Number.isNaN(b.note)) continue;
    const head = tickOf(b.from);
    const start = Math.max(clip.start, head);
    const end = Math.min(clip.end, tickOf(b.to));
    if (end <= start) continue;
    const sungStart = Math.max(clip.start, tickAt(b.from));
    const sungEnd = Math.max(sungStart, Math.min(clip.end, tickAt(b.to)));
    blobs.push({ from: b.from, start, end, head, sungStart, sungEnd, sung: b.note + transpose, cents: b.cents, flatten: b.flatten });
    frames.push([b.from, b.to]);
  }

  const ticks: number[] = [];
  const notes: number[] = [];
  const owners: number[] = [];
  let at = 0;
  for (let i = 0; i < voice.notes.length; i++) {
    const frame = voice.first + i * voice.hop;
    const tick = tickOf(frame);
    if (tick < clip.start || tick >= clip.end) continue;
    while (at < frames.length && frames[at]![1] <= frame) at++;
    ticks.push(tick);
    notes.push(voice.notes[i]! + transpose);
    owners.push(at < frames.length && frames[at]![0] <= frame ? at : -1);
  }
  return {
    clip: clip.id,
    take: voice.take,
    blobs,
    lineTicks: Float64Array.from(ticks),
    lineNotes: Float32Array.from(notes),
    lineBlobs: Int32Array.from(owners),
    spans: voice.blobs.map((b) => [b.from, b.to] as const),
    markers,
    song,
    tickOf: tickAt,
    frameAt: (tick) => clipFrameAt(song, source, { start: clip.start, takeOffset: clip.takeOffset, firstFrame: audio.firstFrame, sampleRate: audio.sampleRate }, tick),
    placed: (other) => layoutVoice(voice, clip, song, other),
  };
}

// ---- A drag in time (round 14 R4) ----

/** What a drag in time does now: the markers the voice is drawn with, and how far the held edge went. */
export interface TimeMove {
  /** The blobs that are dragged, by their names. */
  froms: ReadonlySet<number>;
  part: BlobPart;
  /** The blob that is held, and the tick its head (its end for `end`) is to be heard at: what `moveVoiceBlobs` takes. */
  anchor: number;
  tick: number;
  /** Not tidied. */
  markers: Marker[];
  /** How far everything went, in frames of the file and in milliseconds; 0: nothing moves and nothing is sent. */
  went: number;
  ms: number;
}

/**
 * The blobs `froms` of `layout` dragged by `part` so that the held edge of the blob `anchor` is heard at `tick`: Rust's
 * `move_voice_blobs` with the same steps, so the blobs land where they are drawn. null where there is nothing to drag.
 */
export function timeMove(layout: VoiceLayout, froms: readonly number[], part: BlobPart, anchor: number, tick: number): TimeMove | null {
  const chosen: number[] = [];
  layout.spans.forEach((s, i) => {
    if (froms.includes(s[0])) chosen.push(i);
  });
  const held = layout.spans.find((s) => s[0] === anchor);
  if (!held || !froms.includes(anchor) || chosen.length !== froms.length || !Number.isFinite(tick)) return null;
  const src = part === "end" ? held[1] : held[0];
  const now = Math.max(0, roundAway(atOf(layout.markers, src)));
  const shifted = blobsShifted(layout.markers, layout.spans, chosen, part, roundAway(layout.frameAt(tick)) - now);
  if (!shifted) return null;
  const ms = (layout.song.secondsAt(layout.tickOf(now + shifted.went)) - layout.song.secondsAt(layout.tickOf(now))) * 1000;
  return { froms: new Set(froms), part, anchor, tick, markers: shifted.markers, went: shifted.went, ms };
}

/** Which part of `blob` a press at `x` (CSS px of the note area) holds: its head or its end within `edgePx` of it (a third of a short blob at most), else the whole. */
export function partAt(blob: PlacedBlob, g: RollGeom, x: number, edgePx: number): BlobPart {
  const x0 = (blob.start - g.scrollTick) * g.ppt;
  const x1 = (blob.end - g.scrollTick) * g.ppt;
  const edge = Math.min(edgePx, (x1 - x0) / 3);
  return x - x0 < edge ? "head" : x1 - x < edge ? "end" : "whole";
}

const clampCents = (cents: number) => Math.min(FIX_CENTS_MAX, Math.max(-FIX_CENTS_MAX, cents));

/** Rust's `f64::round`: a half goes away from 0 (`Math.round` takes it up); never −0. */
function roundAway(x: number): number {
  return Math.sign(x) * Math.round(Math.abs(x)) + 0;
}

/** From pitch `heard` to the nearest key, in cents; the lower key when two are as near. The same steps as Rust's `cents_to_key`, so that a dragged blob lands where it was drawn. */
export function centsToKey(heard: number): number {
  return roundAway((Math.ceil(heard - 0.5) - heard) * 100);
}

/** What a drag does to the chosen blobs: with Shift `move` (the cents are added to each), else `toKey` (each is put on its nearest key, then moved by the rows). */
export type DragFix = Extract<PitchFix, { kind: "move" | "toKey" }>;

/** How far a blob is moved while the chosen ones are dragged, or after the fix was sent: what Rust's `changed` makes of it. */
export function movedCents(blob: PlacedBlob, moving: VoiceMoving | null): number {
  const change = moving?.froms.has(blob.from) ? moving.change : null;
  if (!change) return blob.cents;
  if (change.kind === "move") return clampCents(blob.cents + change.cents);
  return clampCents(blob.cents + centsToKey(blob.sung + blob.cents / 100) + change.semitones * FIX_STEP_CENTS);
}

/** The pitch a point of the line sounds at with its blob's fix: the wobble around the blob's mean taken away by `flatten`, then moved. */
export function fixedNote(note: number, blob: PlacedBlob | null, moving: VoiceMoving | null): number {
  if (!blob) return note;
  return blob.sung + (note - blob.sung) * (1 - blob.flatten / 100) + movedCents(blob, moving) / 100;
}

/** The blobs that move with a drag, and how. */
export interface VoiceMoving {
  froms: ReadonlySet<number>;
  /** Null while a drag is back where it began: nothing moves, and nothing is sent. */
  change: DragFix | null;
}

/** The y (CSS px of the note area) of the middle of pitch `note`: a whole number is the middle of its key's row. */
export const noteMidY = (g: RollGeom, note: number) => (g.topKey - note) * g.rowH + g.rowH / 2;

/** The blob under (x, y), the one drawn last when two are; null for none. */
export function hitBlob(layout: VoiceLayout | null, g: RollGeom, x: number, y: number): PlacedBlob | null {
  if (!layout) return null;
  const tick = g.scrollTick + x / g.ppt;
  for (let i = layout.blobs.length - 1; i >= 0; i--) {
    const b = layout.blobs[i]!;
    if (tick < b.start || tick >= b.end) continue;
    if (Math.abs(y - noteMidY(g, b.sung + b.cents / 100)) <= g.rowH / 2) return b;
  }
  return null;
}

/** The blobs a box from (ax, ay) to (bx, by) touches, by their names. */
export function blobsInBox(layout: VoiceLayout | null, g: RollGeom, ax: number, ay: number, bx: number, by: number): number[] {
  if (!layout) return [];
  const t0 = g.scrollTick + Math.min(ax, bx) / g.ppt;
  const t1 = g.scrollTick + Math.max(ax, bx) / g.ppt;
  const y0 = Math.min(ay, by);
  const y1 = Math.max(ay, by);
  const out: number[] = [];
  for (const b of layout.blobs) {
    const mid = noteMidY(g, b.sung + b.cents / 100);
    if (b.end > t0 && b.start < t1 && mid + g.rowH / 2 > y0 && mid - g.rowH / 2 < y1) out.push(b.from);
  }
  return out;
}

/** What a drag of `dy` px (down is positive) does, an octave at most: whole rows of a semitone, with Shift steps of 1 cent. Null for nothing. */
export function dragFix(dy: number, rowH: number, fine: boolean): DragFix | null {
  const rows = -dy / rowH;
  if (fine) {
    const cents = clampCents(Math.round((rows * FIX_STEP_CENTS) / FIX_FINE_CENTS) * FIX_FINE_CENTS);
    return cents === 0 ? null : { kind: "move", cents };
  }
  const most = FIX_CENTS_MAX / FIX_STEP_CENTS;
  const semitones = Math.min(most, Math.max(-most, Math.round(rows)));
  return semitones === 0 ? null : { kind: "toKey", semitones };
}

/** What a drag reads as, in cents: a row is a semitone. */
export function dragFixCents(change: DragFix | null): number {
  if (!change) return 0;
  return change.kind === "move" ? change.cents : change.semitones * FIX_STEP_CENTS;
}

const sameFix = (a: DragFix | null, b: DragFix | null) => a?.kind === b?.kind && dragFixCents(a) === dragFixCents(b);

interface Press {
  x: number;
  y: number;
  moved: boolean;
}

export type VoiceDragState =
  /**
   * `only`: the blob that alone stays chosen when the press ends without a move. `held`: the blob under the press and the
   * part of it. `axis`: null until the press moved; then a drag up or down (`change`) or to the side (`time`).
   */
  | { kind: "move"; press: Press; froms: number[]; change: DragFix | null; only: number | null; held: number; part: BlobPart; axis: "pitch" | "time" | null; time: TimeMove | null }
  | { kind: "box"; press: Press; x: number; y: number; add: boolean; hits: number[] };

export interface VoiceInput {
  layout(): VoiceLayout | null;
  geom(): RollGeom;
  /** The chosen blobs, by their names. */
  selected(): readonly number[];
  select(froms: number[]): void;
  /** Counting in or recording: blobs can be chosen but not moved. */
  busy(): boolean;
  /** How far a press may move and still be a press (space.1, CSS px). */
  slopPx(): number;
  /** How near an end of a blob a press holds that end (CSS px); without it only whole blobs are held. */
  edgePx?(): number;
  /** The line of the grid nearest to `tick`; without it a drag in time goes anywhere. */
  snap?(tick: number): number;
  /** `markers`: for a `moveVoiceBlobs`, what the voice is drawn with until the moved take is here. */
  send(command: Command, markers?: readonly Marker[]): void;
}

export class VoiceDrag {
  drag: VoiceDragState | null = null;

  constructor(private readonly input: VoiceInput) {}

  /** Whether a blob is under (x, y): the pointer shows that it can be moved. */
  over(x: number, y: number): boolean {
    return hitBlob(this.input.layout(), this.input.geom(), x, y) !== null;
  }

  /** The part of a blob under (x, y): the pointer shows which way it goes. null for no blob. */
  partOver(x: number, y: number): BlobPart | null {
    const hit = hitBlob(this.input.layout(), this.input.geom(), x, y);
    return hit && partAt(hit, this.input.geom(), x, this.input.edgePx?.() ?? 0);
  }

  down(x: number, y: number, mods: Mods): void {
    const press = { x, y, moved: false };
    const hit = hitBlob(this.input.layout(), this.input.geom(), x, y);
    const chosen = [...this.input.selected()];
    if (!hit) {
      this.drag = { kind: "box", press, x, y, add: mods.shift, hits: [] };
      return;
    }
    let froms: number[];
    let only: number | null = null;
    if (mods.shift) {
      froms = chosen.includes(hit.from) ? chosen.filter((f) => f !== hit.from) : [...chosen, hit.from];
      this.input.select(froms);
      if (!froms.includes(hit.from)) return;
    } else if (chosen.includes(hit.from)) {
      froms = chosen;
      only = hit.from;
    } else {
      froms = [hit.from];
      this.input.select(froms);
    }
    const part = partAt(hit, this.input.geom(), x, this.input.edgePx?.() ?? 0);
    this.drag = this.input.busy() ? null : { kind: "move", press, froms, change: null, only, held: hit.from, part, axis: null, time: null };
  }

  /** Returns whether the look changed. */
  move(x: number, y: number, mods: Mods): boolean {
    const d = this.drag;
    if (!d) return false;
    if (!d.press.moved) {
      if (Math.hypot(x - d.press.x, y - d.press.y) <= this.input.slopPx()) return false;
      d.press.moved = true;
    }
    if (d.kind === "move") {
      // An edge of a blob goes only to the side.
      d.axis ??= d.part !== "whole" || Math.abs(x - d.press.x) > Math.abs(y - d.press.y) ? "time" : "pitch";
      if (d.axis === "time") {
        const layout = this.input.layout();
        const blob = layout?.blobs.find((b) => b.from === d.held);
        if (!layout || !blob) return false;
        const g = this.input.geom();
        const was = d.part === "end" ? layout.tickOf(atOf(layout.markers, layout.spans.find((s) => s[0] === d.held)![1])) : blob.head;
        const free = was + (x - d.press.x) / g.ppt;
        const time = timeMove(layout, d.froms, d.part, d.held, mods.shift || !this.input.snap ? free : this.input.snap(free));
        if ((time?.went ?? 0) === (d.time?.went ?? 0)) return false;
        d.time = time;
        return true;
      }
      const change = dragFix(y - d.press.y, this.input.geom().rowH, mods.shift);
      if (sameFix(change, d.change)) return false;
      d.change = change;
      return true;
    }
    d.x = x;
    d.y = y;
    d.hits = blobsInBox(this.input.layout(), this.input.geom(), d.press.x, d.press.y, x, y);
    return true;
  }

  /** The press ends. Returns the intent that was sent, if one was. */
  up(): Command | null {
    const d = this.drag;
    this.drag = null;
    if (!d) return null;
    if (d.kind === "box") {
      if (!d.press.moved) {
        if (!d.add) this.input.select([]);
        return null;
      }
      const chosen = d.add ? [...new Set([...this.input.selected(), ...d.hits])] : d.hits;
      this.input.select(chosen);
      return null;
    }
    if (!d.press.moved) {
      if (d.only !== null) this.input.select([d.only]);
      return null;
    }
    const layout = this.input.layout();
    if (!layout) return null;
    if (d.axis === "time") {
      const time = d.time;
      if (!time || time.went === 0) return null;
      const command: Command = { type: "moveVoiceBlobs", clip: layout.clip, take: layout.take, blobs: d.froms, part: time.part, anchor: time.anchor, tick: time.tick };
      this.input.send(command, time.markers);
      return command;
    }
    if (!d.change) return null;
    const command: Command = { type: "fixPitch", clip: layout.clip, take: layout.take, blobs: d.froms, change: d.change };
    this.input.send(command);
    return command;
  }

  /** Esc: back to before the press. Returns whether there was a drag. */
  cancel(): boolean {
    if (!this.drag) return false;
    this.drag = null;
    return true;
  }

  /** The blobs that move now, and how. */
  moving(): VoiceMoving | null {
    const d = this.drag;
    return d && d.kind === "move" && d.press.moved && d.axis === "pitch" ? { froms: new Set(d.froms), change: d.change } : null;
  }

  /** The drag in time that is held; null for none, and while it is back where it began. */
  timing(): TimeMove | null {
    const d = this.drag;
    return d && d.kind === "move" && d.press.moved && d.axis === "time" && d.time && d.time.went !== 0 ? d.time : null;
  }

  /** The box being drawn (CSS px of the note area). */
  box(): { x: number; y: number; w: number; h: number } | null {
    const d = this.drag;
    if (!d || d.kind !== "box" || !d.press.moved) return null;
    return { x: Math.min(d.press.x, d.x), y: Math.min(d.press.y, d.y), w: Math.abs(d.x - d.press.x), h: Math.abs(d.y - d.press.y) };
  }

  /** The blobs shown as chosen now: while a box is drawn, what it would choose. */
  shownSelected(): readonly number[] {
    const d = this.drag;
    if (!d || d.kind !== "box" || !d.press.moved) return this.input.selected();
    return d.add ? [...new Set([...this.input.selected(), ...d.hits])] : d.hits;
  }
}
