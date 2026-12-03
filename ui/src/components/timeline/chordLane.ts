// The 「コード」 lane (spec 3 E7). No DOM: chord names, reading a typed name, the keys a chord sounds when pressed, the chords a
// place offers, the cells of the lane, and the rows the piano roll lights. The rules of the chords themselves are Rust's (meloet-model
// chords.rs); the tones here only name, sound and light them.

import type { ChordName, ChordQuality, ChordView, KeyChangeView, KeyName, MusicalScale } from "../../bridge";
import { t, type TextKey } from "../../text";
import { pitchClassName } from "../../model/format";
import type { TempoMap } from "../../time/tempoMap";
import { keyChords } from "../pianoroll/chords";
import { ticksPerBeat } from "../../time/position";

/** The order of the lists (Rust's `ChordQuality::ALL`). */
export const CHORD_QUALITIES: readonly ChordQuality[] = [
  "major",
  "minor",
  "seventh",
  "majorSeventh",
  "minorSeventh",
  "sus4",
  "sus2",
  "dim",
  "aug",
  "halfDim",
  "dimSeventh",
  "add9",
];

/** Semitones above the root. */
export const QUALITY_STEPS: Readonly<Record<ChordQuality, readonly number[]>> = {
  major: [0, 4, 7],
  minor: [0, 3, 7],
  seventh: [0, 4, 7, 10],
  majorSeventh: [0, 4, 7, 11],
  minorSeventh: [0, 3, 7, 10],
  sus4: [0, 5, 7],
  sus2: [0, 2, 7],
  dim: [0, 3, 6],
  aug: [0, 4, 8],
  halfDim: [0, 3, 6, 10],
  dimSeventh: [0, 3, 6, 9],
  add9: [0, 4, 7, 14],
};

/** The names of the piano roll's chords (「Dm」「E7」) and the lane's own kinds. Major is the root alone. */
const QUALITY_TEXT: Readonly<Record<ChordQuality, TextKey | null>> = {
  major: null,
  minor: "pr.keyChordMinor",
  seventh: "pr.keyChordSeventh",
  majorSeventh: "pr.keyChordMajorSeventh",
  minorSeventh: "pr.keyChordMinorSeventh",
  sus4: "chords.sus4",
  sus2: "chords.sus2",
  dim: "pr.keyChordDim",
  aug: "pr.keyChordAug",
  halfDim: "chords.halfDim",
  dimSeventh: "chords.dimSeventh",
  add9: "chords.add9",
};

/** 「C」「Am7」「Bm7(♭5)」. */
export function chordText(c: ChordName): string {
  const key = QUALITY_TEXT[c.quality];
  return key ? t(key, { root: pitchClassName(c.root) }) : pitchClassName(c.root);
}

export const sameChord = (a: ChordName, b: ChordName) => a.root === b.root && a.quality === b.quality;

const LETTERS: Readonly<Record<string, number>> = { C: 0, D: 2, E: 4, F: 5, G: 7, A: 9, B: 11 };

/** What follows the root, with ♭ as b, ♯ as # and no brackets. */
const SUFFIXES: Readonly<Record<string, ChordQuality>> = {
  "": "major",
  M: "major",
  maj: "major",
  m: "minor",
  min: "minor",
  "-": "minor",
  "7": "seventh",
  M7: "majorSeventh",
  maj7: "majorSeventh",
  Maj7: "majorSeventh",
  ma7: "majorSeventh",
  "△": "majorSeventh",
  "△7": "majorSeventh",
  m7: "minorSeventh",
  min7: "minorSeventh",
  "-7": "minorSeventh",
  sus4: "sus4",
  sus: "sus4",
  sus2: "sus2",
  dim: "dim",
  "°": "dim",
  o: "dim",
  aug: "aug",
  "+": "aug",
  "+5": "aug",
  "#5": "aug",
  m7b5: "halfDim",
  "m7-5": "halfDim",
  ø: "halfDim",
  ø7: "halfDim",
  dim7: "dimSeventh",
  "°7": "dimSeventh",
  o7: "dimSeventh",
  add9: "add9",
  add2: "add9",
};

/** A typed chord name (「Am7」「F#m」「B♭」「Cmaj7」「Bm7(b5)」, full-width too); null when it is not one the lane has. */
export function parseChord(text: string): ChordName | null {
  const s = text.normalize("NFKC").replace(/\s+/g, "").replace(/♭/g, "b").replace(/♯/g, "#");
  const m = /^([A-Ga-g])([#b]?)(.*)$/.exec(s);
  if (!m) return null;
  const quality = SUFFIXES[m[3]!.replace(/[()]/g, "")];
  if (!quality) return null;
  const shift = m[2] === "#" ? 1 : m[2] === "b" ? -1 : 0;
  return { root: (LETTERS[m[1]!.toUpperCase()]! + shift + 12) % 12, quality };
}

/** The pitch classes of a chord (0 is C), root first. */
export function pitchClasses(c: ChordName): number[] {
  return QUALITY_STEPS[c.quality].map((s) => (c.root + s) % 12);
}

/** What pressing a chord plays: the root between C4 and B4 (as the piano roll's 調の和音). */
export function chordKeys(c: ChordName): number[] {
  return QUALITY_STEPS[c.quality].map((s) => 60 + c.root + s);
}

/** The key at `tick`: the last key change at it or before; else the piano roll's scale while it is locked; else none. */
export function keyAt(keys: readonly KeyChangeView[], tick: number, scale: Pick<MusicalScale, "root" | "mode" | "lock">): KeyName | null {
  let found: KeyName | null = null;
  for (const k of keys) {
    if (k.tick > tick) break;
    found = k.key;
  }
  return found ?? (scale.lock ? { root: scale.root, mode: scale.mode } : null);
}

/** The chords of a key, from its tonic up (the piano roll's 調の和音); none without a key. */
export function keyChordNames(key: KeyName | null): ChordName[] {
  if (!key) return [];
  return keyChords(key).map((c) => ({ root: c.root, quality: c.triad }));
}

/** Every kind on one root, in the order of the lists. */
export function shapesOn(root: number): ChordName[] {
  return CHORD_QUALITIES.map((quality) => ({ root, quality }));
}

/** A place of the lane: a key change and a chord at one tick share it. `next`: the tick of the next place, or the chord's end. */
export interface LaneCell {
  tick: number;
  next: number;
  chord: ChordView | null;
  key: KeyChangeView | null;
}

export function laneCells(chords: readonly ChordView[], keys: readonly KeyChangeView[]): LaneCell[] {
  const at = new Map<number, LaneCell>();
  const cell = (tick: number) => {
    let c = at.get(tick);
    if (!c) at.set(tick, (c = { tick, next: Infinity, chord: null, key: null }));
    return c;
  };
  for (const c of chords) cell(c.tick).chord = c;
  for (const k of keys) cell(k.tick).key = k;
  const cells = [...at.values()].sort((a, b) => a.tick - b.tick);
  cells.forEach((c, i) => {
    c.next = cells[i + 1]?.tick ?? (c.chord ? c.chord.end : Infinity);
  });
  return cells;
}

/** A chord's span and its pitch classes, for the rows the piano roll lights. */
export interface ChordRows {
  from: number;
  to: number;
  pcs: readonly number[];
}

/** The chords that sound somewhere in `from..to`. */
export function chordRows(chords: readonly ChordView[], from: number, to: number): ChordRows[] {
  return chords.filter((c) => c.end > from && c.tick < to).map((c) => ({ from: c.tick, to: c.end, pcs: pitchClasses(c.chord) }));
}

/** The tick a chord written at `tick` goes to: the head of its beat (Rust puts it there too). */
export function beatHead(map: TempoMap, tick: number): number {
  const from = Math.max(0, tick);
  const at = map.meterAt(from);
  const perBeat = ticksPerBeat(at);
  return at.barTick + Math.floor((from - at.barTick) / perBeat) * perBeat;
}
