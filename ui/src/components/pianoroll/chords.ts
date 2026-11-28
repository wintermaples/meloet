// Chord help in the piano roll (spec 3, "Rules added in round 10"; mocks P10-ChordStamp and option A of P10-ChordTable).
// No DOM. The draw tool has one choice: a chord shape (the pressed row is the root) or a chord of the key (the root is
// the nearest row with that note name). The last one chosen wins.

import type { MusicalScale, ScaleMode } from "../../bridge";
import { t, type TextKey } from "../../text";
import { pitchClassName } from "../format";
import { KEY_MAX, KEY_MIN, noteName, SCALE_STEPS } from "./geom";

export type ChordShape = "single" | "major" | "minor" | "seventh" | "majorSeventh" | "minorSeventh" | "sus4" | "dim" | "aug";

/** The order of the list 「和音の形」. */
export const CHORD_SHAPES: readonly ChordShape[] = ["single", "major", "minor", "seventh", "majorSeventh", "minorSeventh", "sus4", "dim", "aug"];

/** Semitones above the root. */
export const SHAPE_STEPS: Readonly<Record<ChordShape, readonly number[]>> = {
  single: [0],
  major: [0, 4, 7],
  minor: [0, 3, 7],
  seventh: [0, 4, 7, 10],
  majorSeventh: [0, 4, 7, 11],
  minorSeventh: [0, 3, 7, 10],
  sus4: [0, 5, 7],
  dim: [0, 3, 6],
  aug: [0, 4, 8],
};

const SHAPE_TEXT: Readonly<Record<ChordShape, { name: TextKey; onC: TextKey }>> = {
  single: { name: "pr.chordSingle", onC: "pr.chordOnCSingle" },
  major: { name: "pr.chordMajor", onC: "pr.chordOnCMajor" },
  minor: { name: "pr.chordMinor", onC: "pr.chordOnCMinor" },
  seventh: { name: "pr.chordSeventh", onC: "pr.chordOnCSeventh" },
  majorSeventh: { name: "pr.chordMajorSeventh", onC: "pr.chordOnCMajorSeventh" },
  minorSeventh: { name: "pr.chordMinorSeventh", onC: "pr.chordOnCMinorSeventh" },
  sus4: { name: "pr.chordSus4", onC: "pr.chordOnCSus4" },
  dim: { name: "pr.chordDim", onC: "pr.chordOnCDim" },
  aug: { name: "pr.chordAug", onC: "pr.chordOnCAug" },
};

export const shapeName = (shape: ChordShape) => t(SHAPE_TEXT[shape].name);
/** The notes of the shape with C as the root, as the mock writes them (with flats). */
export const shapeOnC = (shape: ChordShape) => t(SHAPE_TEXT[shape].onC);

/** A chord of the key: three notes of the scale, each one skipping the next note of the scale. */
export type Triad = "major" | "minor" | "dim" | "aug";

const TRIAD_STEPS: Readonly<Record<Triad, readonly number[]>> = { major: [0, 4, 7], minor: [0, 3, 7], dim: [0, 3, 6], aug: [0, 4, 8] };

/** `root` of a chord of the key is a note name (0 is C). */
export type ChordPick = { kind: "shape"; shape: ChordShape } | { kind: "key"; root: number; triad: Triad };

export const SINGLE: ChordPick = { kind: "shape", shape: "single" };

export function pickSteps(pick: ChordPick): readonly number[] {
  return pick.kind === "shape" ? SHAPE_STEPS[pick.shape] : TRIAD_STEPS[pick.triad];
}

export const isChord = (pick: ChordPick) => pickSteps(pick).length > 1;

export const samePick = (a: ChordPick, b: ChordPick) =>
  a.kind === "shape" ? b.kind === "shape" && a.shape === b.shape : b.kind === "key" && a.root === b.root && a.triad === b.triad;

/** The key nearest to `key` with the note name `pitchClass`; the lower one when both are 6 semitones away. */
export function nearestRoot(key: number, pitchClass: number): number {
  const below = key - ((((key - pitchClass) % 12) + 12) % 12);
  const root = key - below <= below + 12 - key ? below : below + 12;
  if (root < KEY_MIN) return root + 12;
  if (root > KEY_MAX) return root - 12;
  return root;
}

export function rootOf(pick: ChordPick, key: number): number {
  return pick.kind === "shape" ? key : nearestRoot(key, pick.root);
}

/** The keys written when the row `key` is pressed, low to high. Notes above 127 are left out. */
export function stampKeys(pick: ChordPick, key: number): number[] {
  const root = rootOf(pick, key);
  return pickSteps(pick)
    .map((s) => root + s)
    .filter((k) => k >= KEY_MIN && k <= KEY_MAX);
}

function triadOf(third: number, fifth: number): Triad | null {
  for (const [triad, steps] of Object.entries(TRIAD_STEPS) as [Triad, readonly number[]][]) {
    if (steps[1] === third && steps[2] === fifth) return triad;
  }
  return null;
}

/**
 * The chords of a scale, from the tonic up. `steps` are the notes of the scale in semitones above the tonic.
 * A scale without 7 notes is built the same way; a stack that is not major, minor, dim or aug has no name and is left out.
 */
export function chordsOfSteps(tonic: number, steps: readonly number[]): { root: number; triad: Triad }[] {
  const n = steps.length;
  const out: { root: number; triad: Triad }[] = [];
  if (n < 3) return out;
  const at = (i: number) => steps[i % n]! + 12 * Math.floor(i / n);
  for (let i = 0; i < n; i++) {
    const triad = triadOf(at(i + 2) - at(i), at(i + 4) - at(i));
    if (triad) out.push({ root: (tonic + steps[i]!) % 12, triad });
  }
  return out;
}

/** The 7-note scale whose chords a scale of 5 or 6 notes lists. */
const PARENT_MODE: Partial<Record<ScaleMode, ScaleMode>> = { majorPentatonic: "major", minorPentatonic: "minor", blues: "minor" };

export function keyChords(scale: Pick<MusicalScale, "root" | "mode">): { root: number; triad: Triad }[] {
  return chordsOfSteps(scale.root, SCALE_STEPS[PARENT_MODE[scale.mode] ?? scale.mode]);
}

const TRIAD_NAME: Readonly<Record<Triad, TextKey | null>> = { major: null, minor: "pr.keyChordMinor", dim: "pr.keyChordDim", aug: "pr.keyChordAug" };

/** 「C」「Dm」「Bdim」. */
export function triadName(root: number, triad: Triad): string {
  const key = TRIAD_NAME[triad];
  return key ? t(key, { root: pitchClassName(root) }) : pitchClassName(root);
}

/** The name on the draw button (「メジャー」「Dm」); null for one note. */
export function pickName(pick: ChordPick): string | null {
  if (!isChord(pick)) return null;
  return pick.kind === "shape" ? shapeName(pick.shape) : triadName(pick.root, pick.triad);
}

/** The status line while the draw tool is over the row `key`. */
export function stampStatus(pick: ChordPick, key: number): string | null {
  if (!isChord(pick)) return null;
  const notes = stampKeys(pick, key).map(noteName).join(" ");
  if (pick.kind === "key") return t("pr.keyChordStatus", { chord: triadName(pick.root, pick.triad), notes });
  return t("pr.chordStatus", { shape: shapeName(pick.shape), root: noteName(key), notes });
}

/** A chord of a progression: the chords of the key, and the sevenths (named as the draw tool's shapes). */
export type ChordQuality = Triad | "seventh" | "majorSeventh" | "minorSeventh";

/** `root` is a note name (0 is C). */
export type Chord = { root: number; quality: ChordQuality };

const SEVENTH_NAME: Readonly<Record<Exclude<ChordQuality, Triad>, TextKey>> = {
  seventh: "pr.keyChordSeventh",
  majorSeventh: "pr.keyChordMajorSeventh",
  minorSeventh: "pr.keyChordMinorSeventh",
};

/** 「C」「Dm」「Bdim」「FM7」「E7」「Am7」. */
export function chordName(root: number, quality: ChordQuality): string {
  if (quality === "seventh" || quality === "majorSeventh" || quality === "minorSeventh") return t(SEVENTH_NAME[quality], { root: pitchClassName(root) });
  return triadName(root, quality);
}

/** What pressing a chord of the key plays: the root between C4 and B4. */
export function auditionKeys(root: number, quality: ChordQuality): number[] {
  return SHAPE_STEPS[quality].map((s) => 60 + root + s);
}

// ---- 「進行から並べる」 (round 12, P6) ----

/** The scale whose chords a 5- or 6-note scale shows (P1): major pentatonic → major; minor pentatonic and blues → minor; 7-note scales → themselves. */
export function parentScale(mode: ScaleMode): ScaleMode {
  if (mode === "majorPentatonic") return "major";
  if (mode === "minorPentatonic" || mode === "blues") return "minor";
  return mode;
}

/** Semitones from a scale's root up to the tonic of the major key a progression is read in: the major scale with the same notes (minor kinds: the relative major). */
const MAJOR_TONIC: Partial<Record<ScaleMode, number>> = { minor: 3, harmonicMinor: 3, melodicMinor: 3, dorian: 10, mixolydian: 5 };

export type Progression =
  | "royal"
  | "canon"
  | "komuro"
  | "circle"
  | "pop"
  | "sad"
  | "fifties"
  | "minorStart"
  | "climb"
  | "reverseCircle"
  | "threeChord"
  | "fifths"
  | "royalSeventh"
  | "marusa"
  | "twoFiveOne"
  | "circleSeventh"
  | "blues"
  | "rockFlatSeven"
  | "flatSixFlatSeven"
  | "andalusian"
  | "minorFifths";

/** A degree of the major key: semitones above the tonic (also off the scale: ♭VII is 10), and the chord there. */
type Degree = { step: number; quality: ChordQuality };
const deg = (step: number, quality: ChordQuality): Degree => ({ step, quality });
const I = deg(0, "major");
const ii = deg(2, "minor");
const iii = deg(4, "minor");
const III = deg(4, "major");
const IV = deg(5, "major");
const V = deg(7, "major");
const vi = deg(9, "minor");
const viiDim = deg(11, "dim");
const bVI = deg(8, "major");
const bVII = deg(10, "major");
const IM7 = deg(0, "majorSeventh");
const I7 = deg(0, "seventh");
const iim7 = deg(2, "minorSeventh");
const iiim7 = deg(4, "minorSeventh");
const III7 = deg(4, "seventh");
const IVM7 = deg(5, "majorSeventh");
const IV7 = deg(5, "seventh");
const V7 = deg(7, "seventh");
const vim7 = deg(9, "minorSeventh");

export type ProgressionGroup = "basic" | "more" | "seventh" | "rock";

/** The order of the headings. */
export const PROGRESSION_GROUPS: readonly { id: ProgressionGroup; name: TextKey }[] = [
  { id: "basic", name: "pr.progGroupBasic" },
  { id: "more", name: "pr.progGroupMore" },
  { id: "seventh", name: "pr.progGroupSeventh" },
  { id: "rock", name: "pr.progGroupRock" },
];

/** The order of the list (spec 7, P6 "The rows"). */
export const PROGRESSIONS: readonly { id: Progression; group: ProgressionGroup; name: TextKey; degrees: readonly Degree[] }[] = [
  { id: "royal", group: "basic", name: "pr.progRoyal", degrees: [IV, V, iii, vi] },
  { id: "canon", group: "basic", name: "pr.progCanon", degrees: [I, V, vi, iii, IV, I, IV, V] },
  { id: "komuro", group: "basic", name: "pr.progKomuro", degrees: [vi, IV, V, I] },
  { id: "circle", group: "basic", name: "pr.progCircle", degrees: [I, vi, ii, V] },
  { id: "pop", group: "basic", name: "pr.progPop", degrees: [I, V, vi, IV] },
  { id: "sad", group: "basic", name: "pr.progSad", degrees: [vi, V, IV, V] },
  { id: "fifties", group: "more", name: "pr.progFifties", degrees: [I, vi, IV, V] },
  { id: "minorStart", group: "more", name: "pr.progMinorStart", degrees: [vi, IV, I, V] },
  { id: "climb", group: "more", name: "pr.progClimb", degrees: [IV, V, vi, I] },
  { id: "reverseCircle", group: "more", name: "pr.progReverseCircle", degrees: [ii, V, I, vi] },
  { id: "threeChord", group: "more", name: "pr.progThreeChord", degrees: [I, IV, V, IV] },
  { id: "fifths", group: "more", name: "pr.progFifths", degrees: [I, IV, viiDim, iii, vi, ii, V, I] },
  { id: "royalSeventh", group: "seventh", name: "pr.progRoyalSeventh", degrees: [IVM7, V7, iiim7, vim7] },
  { id: "marusa", group: "seventh", name: "pr.progMarusa", degrees: [IVM7, III7, vim7, I7] },
  { id: "twoFiveOne", group: "seventh", name: "pr.progTwoFiveOne", degrees: [iim7, V7, IM7, IM7] },
  { id: "circleSeventh", group: "seventh", name: "pr.progCircleSeventh", degrees: [IM7, vim7, iim7, V7] },
  { id: "blues", group: "seventh", name: "pr.progBlues", degrees: [I7, I7, I7, I7, IV7, IV7, I7, I7, V7, IV7, I7, I7] },
  { id: "rockFlatSeven", group: "rock", name: "pr.progRockFlatSeven", degrees: [I, bVII, IV, I] },
  { id: "flatSixFlatSeven", group: "rock", name: "pr.progFlatSixFlatSeven", degrees: [I, bVI, bVII, I] },
  { id: "andalusian", group: "rock", name: "pr.progAndalusian", degrees: [vi, V, IV, III] },
  { id: "minorFifths", group: "rock", name: "pr.progMinorFifths", degrees: [vi, ii, V, I] },
];

export type ProgressionEntry =
  | { kind: "heading"; group: ProgressionGroup; label: string; folded: boolean }
  | { kind: "row"; id: Progression; name: string };

/** The list under its headings, and the rows ↑ ↓ moves through (not the ones in a folded heading). */
export function progressionModel(folded: ReadonlySet<ProgressionGroup>): { entries: ProgressionEntry[]; rows: Progression[] } {
  const entries: ProgressionEntry[] = [];
  const rows: Progression[] = [];
  for (const g of PROGRESSION_GROUPS) {
    const isFolded = folded.has(g.id);
    entries.push({ kind: "heading", group: g.id, label: t(g.name), folded: isFolded });
    if (isFolded) continue;
    for (const p of PROGRESSIONS) {
      if (p.group !== g.id) continue;
      entries.push({ kind: "row", id: p.id, name: t(p.name) });
      rows.push(p.id);
    }
  }
  return { entries, rows };
}

/** The row `by` rows from `chosen` (stops at the ends); the first row when the chosen one is not among them. */
export function stepRow(rows: readonly Progression[], chosen: Progression | null, by: number): Progression | null {
  const i = chosen === null ? -1 : rows.indexOf(chosen);
  if (i < 0) return rows[0] ?? null;
  return rows[Math.max(0, Math.min(rows.length - 1, i + by))]!;
}

/** The major key a progression is read in. */
export function progressionTonic(scale: Pick<MusicalScale, "root" | "mode">): number {
  return (scale.root + (MAJOR_TONIC[parentScale(scale.mode)] ?? 0)) % 12;
}

/** The chords of a progression in the scale. */
export function progressionChords(id: Progression, scale: Pick<MusicalScale, "root" | "mode">): Chord[] {
  const tonic = progressionTonic(scale);
  const p = PROGRESSIONS.find((x) => x.id === id)!;
  return p.degrees.map((d) => ({ root: (tonic + d.step) % 12, quality: d.quality }));
}

/** 「F – G – Em – Am」. */
export function progressionText(id: Progression, scale: Pick<MusicalScale, "root" | "mode">): string {
  return progressionChords(id, scale)
    .map((c) => chordName(c.root, c.quality))
    .join(t("pr.progSeparator"));
}

/** The keys 「基本形」 places for a chord: root position, the root between C3 and B3. */
export function placedKeys(root: number, quality: ChordQuality): number[] {
  return SHAPE_STEPS[quality].map((s) => 48 + root + s);
}

// ---- 「並べ方」 (spec 7, P6 「コモン・トーン」) ----

/** 「基本形」 or 「コモン・トーン」. */
export type Voicing = "root" | "common";

/** The lowest of the notes above the root is between G3 and G4. */
const UPPER_MIN = 55;
const UPPER_MAX = 67;
const C4 = 60;

/**
 * The ways to put a chord's notes above its root note (C3..B3): every note of the chord once, less than an octave from
 * lowest to highest, the lowest in G3..G4 and above the root note. Each low to high. Never empty: the lowest can be any
 * of the 8 keys C4..G4 at least, and no chord here has 8 keys in a row without one of its notes.
 */
export function upperVoicings(chord: Chord): number[][] {
  const steps = SHAPE_STEPS[chord.quality];
  const out: number[][] = [];
  for (let lowest = Math.max(UPPER_MIN, 48 + chord.root + 1); lowest <= UPPER_MAX; lowest++) {
    const above = steps.map((s) => (((chord.root + s - lowest) % 12) + 12) % 12).sort((a, b) => a - b);
    if (above[0] === 0) out.push(above.map((d) => lowest + d));
  }
  return out;
}

/**
 * How far the voices move from `from` to `to` (both low to high), in semitones. The same number of notes: paired in
 * order from the bottom. Else the cheapest pairing in order where every voice of both is used (a voice can be paired
 * with several next to each other).
 */
export function voiceMove(from: readonly number[], to: readonly number[]): number {
  const dist = (i: number, j: number) => Math.abs(from[i]! - to[j]!);
  if (from.length === to.length) return from.reduce((sum, _, i) => sum + dist(i, i), 0);
  // above[j]: the cheapest pairing of from[0..=i-1] with to[0..=j] that ends with the pair (i-1, j).
  let above: number[] = [];
  for (let i = 0; i < from.length; i++) {
    const row: number[] = [];
    for (let j = 0; j < to.length; j++) {
      const before =
        i === 0 && j === 0 ? 0 : Math.min(i > 0 ? above[j]! : Infinity, j > 0 ? row[j - 1]! : Infinity, i > 0 && j > 0 ? above[j - 1]! : Infinity);
      row.push(before + dist(i, j));
    }
    above = row;
  }
  return above[to.length - 1] ?? 0;
}

/** The lowest note nearer to C4 first, then the lower. */
const byC4 = (a: readonly number[], b: readonly number[]) => Math.abs(a[0]! - C4) - Math.abs(b[0]! - C4) || a[0]! - b[0]!;

/**
 * 「コモン・トーン」: for each chord its root note (C3..B3) and, above it, the voicing that moves least from the one before
 * (the first: the one whose lowest note is nearest to C4). Notes shared with the chord before cost nothing, so they stay.
 */
export function commonToneKeys(chords: readonly Chord[]): number[][] {
  let before: number[] | null = null;
  return chords.map((chord) => {
    const prev = before;
    const cost = (v: number[]) => (prev ? voiceMove(prev, v) : 0);
    const upper = upperVoicings(chord).reduce((a, b) => ((cost(b) - cost(a) || byC4(b, a)) < 0 ? b : a));
    before = upper;
    return [48 + chord.root, ...upper];
  });
}

/** The keys 「並べる」 places, a list for each chord. */
export function progressionKeys(chords: readonly Chord[], voicing: Voicing): number[][] {
  return voicing === "common" ? commonToneKeys(chords) : chords.map((c) => placedKeys(c.root, c.quality));
}

/** The keys ▶ plays: what would be placed; for 「基本形」 an octave higher (C4..B4, as the chord row). */
export function listenKeys(chords: readonly Chord[], voicing: Voicing): number[][] {
  return voicing === "common" ? commonToneKeys(chords) : chords.map((c) => auditionKeys(c.root, c.quality));
}
