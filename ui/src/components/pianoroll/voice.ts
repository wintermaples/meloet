// 「音程を直す」 in the piano roll (round 13, V5): the voice of a vocal clip laid on the song's ticks and the key rows,
// and the mouse over its blobs. Does not know the DOM.
// A blob is chosen like a note (click, Shift, a box). Dragging the chosen blobs up or down puts each on its nearest key
// and moves it by rows of a semitone (with Shift, steps of 1 cent are added to each); while moving only the look
// changes, and one intent is sent on release. Esc goes back to before moving. Which blobs are chosen is the screen's
// own (they are named by the file frame they start at, which stays the same through every fix).

import { FIX_CENTS_MAX, FIX_FINE_CENTS, FIX_STEP_CENTS, type ClipView, type Command, type PitchFix, type Voice } from "../../bridge";
import type { TempoMap } from "../../time/tempoMap";
import { cachedSourceMap } from "../arrange/follow";
import type { Mods } from "./drag";
import type { RollGeom } from "./geom";

/** A blob where it is heard. */
export interface PlacedBlob {
  /** `VoiceBlob.from`: its name. */
  from: number;
  /** Song ticks, cut to the clip. */
  start: number;
  end: number;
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
}

/** The song tick at which file frame `frame` of the clip's take is heard (the other way round of `clipFrameAt`). */
export function clipTickAt(song: TempoMap, source: TempoMap | null, clip: ClipView, frame: number): number {
  const audio = clip.audio!;
  const zero = clip.start + clip.takeOffset;
  const seconds = (frame - audio.firstFrame) / audio.sampleRate;
  return source === null ? song.tickAt(song.secondsAt(zero) + seconds) : zero + source.tickAt(seconds);
}

/** The voice of `clip`'s shown take, placed in the song. */
export function layoutVoice(voice: Voice, clip: ClipView, song: TempoMap): VoiceLayout {
  const audio = clip.audio!;
  const source = cachedSourceMap(audio.sourceTempo);
  const transpose = audio.stretch.semitones + audio.stretch.cents / 100;
  const tickOf = (frame: number) => clipTickAt(song, source, clip, frame);

  const blobs: PlacedBlob[] = [];
  /** For each placed blob, the frames it has in the file. */
  const frames: [number, number][] = [];
  for (const b of voice.blobs) {
    if (Number.isNaN(b.note)) continue;
    const start = Math.max(clip.start, tickOf(b.from));
    const end = Math.min(clip.end, tickOf(b.to));
    if (end <= start) continue;
    blobs.push({ from: b.from, start, end, sung: b.note + transpose, cents: b.cents, flatten: b.flatten });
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
  return { clip: clip.id, take: voice.take, blobs, lineTicks: Float64Array.from(ticks), lineNotes: Float32Array.from(notes), lineBlobs: Int32Array.from(owners) };
}

const clampCents = (cents: number) => Math.min(FIX_CENTS_MAX, Math.max(-FIX_CENTS_MAX, cents));

/** Rust's `f64::round`: a half goes away from 0 (`Math.round` takes it up); never −0. */
const roundAway = (x: number) => Math.sign(x) * Math.round(Math.abs(x)) + 0;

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
  /** `only`: the blob that alone stays chosen when the press ends without a move. */
  | { kind: "move"; press: Press; froms: number[]; change: DragFix | null; only: number | null }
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
  send(command: Command): void;
}

export class VoiceDrag {
  drag: VoiceDragState | null = null;

  constructor(private readonly input: VoiceInput) {}

  /** Whether a blob is under (x, y): the pointer shows that it can be moved. */
  over(x: number, y: number): boolean {
    return hitBlob(this.input.layout(), this.input.geom(), x, y) !== null;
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
    this.drag = this.input.busy() ? null : { kind: "move", press, froms, change: null, only };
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
    if (!d.change || !layout) return null;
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
    return d && d.kind === "move" && d.press.moved ? { froms: new Set(d.froms), change: d.change } : null;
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
