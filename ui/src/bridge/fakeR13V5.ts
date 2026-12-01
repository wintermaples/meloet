// The fake's 「音程を直す」 (round 13, V5): a made-up voice for a vocal take (`voice_pitch`), and `fixPitch` as one step
// with Rust's rules: the blobs are named by where they start, the fixed take gets a new id over the same audio, a blob
// with no move and no flattening has no fix. 「作り方」 (user:2026-11-29): `setPitchMethod` as one step, kept by clip.

import type { FakeState } from "./fake";
import { FIX_CENTS_MAX } from "./generated/r13v5";
import type { AppState, ArrangeView, AudioClipView, Change, ClipView, Command, MusicalScale, PitchMethod, SongView, VoiceView } from "./types";
import { encodeVoice, type Voice, type VoiceBlob } from "./voice";

/** Frames from one point of the made-up pitch to the next (10 ms at 48 kHz). */
const HOP = 480;

/** The notes of the made-up line: steps of C major around A3, as (seconds, MIDI note, cents sung off). */
export const LINE: readonly (readonly [number, number, number])[] = [
  [0.7, 57, -18],
  [0.5, 60, 12],
  [0.9, 62, -32],
  [0.4, 60, 6],
  [1.1, 64, 22],
  [0.6, 62, -8],
  [0.8, 59, -26],
  [1.3, 57, 10],
];
/** Silence between two notes of the line, in seconds, every third note. */
export const BREATH = 0.25;

/** What the fake keeps of a take: its audio's frames, and the fixes by the blob's first frame. */
interface FakeFixes {
  frames: number;
  fixes: Map<number, { cents: number; flatten: number }>;
}
const takes = new Map<number, FakeFixes>();

/** The take `take` plays `frames` frames of audio and has these fixes (a scene's setup). */
export function fakeVoiceTake(take: number, frames: number, fixes: readonly (readonly [from: number, cents: number, flatten: number])[] = []): void {
  takes.set(take, { frames, fixes: new Map(fixes.map(([from, cents, flatten]) => [from, { cents, flatten }])) });
}

/** 「作り方」 of the clips that have 「なめらか（Stretch）」 or had it, by clip id; 「声向き（PSOLA）」 for the others. */
const methods = new Map<number, PitchMethod>();

/** The clip `clip` has 「作り方」 `method` (a scene's setup). */
export function fakePitchMethod(clip: number, method: PitchMethod): void {
  methods.set(clip, method);
}

/**
 * `VoiceView.psola` as Rust's `made::voice_usable`: the clip plays its file at the file's own speed (it does not follow, or
 * the song's tempo is the audio's) and, moved as a whole, keeps 「声の感じを保つ」 on.
 */
function psolaUsable(audio: AudioClipView): boolean {
  const s = audio.stretch;
  const stretched = s.follow && s.ratio !== null && Math.abs(s.ratio - 1) > 1e-9;
  const pitched = s.semitones !== 0 || s.cents !== 0;
  return !stretched && (!pitched || s.keepFormant);
}

/** The made-up voice of `frames` frames: the line over and over, each note with a vibrato, a breath now and then. */
function sung(frames: number): { blobs: VoiceBlob[]; notes: Float32Array } {
  const points = Math.floor(frames / HOP) + 1;
  const notes = new Float32Array(points).fill(Number.NaN);
  const blobs: VoiceBlob[] = [];
  let at = Math.round(0.3 * 100);
  for (let k = 0; at < points; k++) {
    const [seconds, note, off] = LINE[k % LINE.length]!;
    const length = Math.round(seconds * 100);
    const end = Math.min(points, at + length);
    if (end - at < 6) break;
    const centre = note + off / 100;
    let sum = 0;
    for (let i = at; i < end; i++) {
      const t = (i - at) / 100;
      // A scoop into the note, then a vibrato that grows.
      const scoop = -0.6 * Math.exp(-t * 30);
      const depth = 0.25 * Math.min(1, t / 0.4);
      notes[i] = centre + scoop + depth * Math.sin(2 * Math.PI * 5.5 * t);
      sum += notes[i]!;
    }
    blobs.push({ from: at * HOP - HOP / 2, to: end * HOP - HOP / 2, note: sum / (end - at), cents: 0, flatten: 0 });
    at = end + (k % 3 === 2 ? Math.round(BREATH * 100) : 0);
  }
  return { blobs, notes };
}

function voiceOf(take: number): Voice | null {
  const kept = takes.get(take);
  if (!kept) return null;
  const { blobs, notes } = sung(kept.frames);
  for (const b of blobs) Object.assign(b, kept.fixes.get(b.from) ?? {});
  return { take, first: 0, hop: HOP, blobs, notes };
}

/**
 * As Rust's `show_selected_vocal`: the clip the piano roll opens on while a vocal track is selected, its chosen clip, else
 * its clip under the play line, else its first one. Undefined when no vocal track is selected or it has no clip.
 */
export function vocalRollClip(state: Pick<AppState, "song" | "arrange" | "transport">): number | undefined {
  const track = state.song.tracks.find((t) => t.id === state.song.playTarget);
  if (track?.kind.kind !== "vocal") return undefined;
  const { selectedClip, selectedClips } = state.arrange;
  const at = state.transport.position;
  const clips = track.clips;
  return (
    clips.find((c) => c.id === selectedClip) ??
    clips.find((c) => selectedClips.includes(c.id)) ??
    clips.find((c) => c.start <= at && at < c.end) ??
    clips[0]
  )?.id;
}

/** `PianoRollView.voice` as Rust makes it: the vocal clip the piano roll shows. A take the fake has no voice for gets a made-up one. */
export function fakeVoiceView(song: SongView, arrange: ArrangeView): VoiceView | null {
  const clip = song.tracks.flatMap((t) => t.clips).find((c) => c.id === arrange.pianoRollClip);
  if (!clip?.audio) return null;
  const method = methods.get(clip.id) ?? "psola";
  const psola = psolaUsable(clip.audio);
  const lead = leadOf(song, clip);
  if (clip.audio.state !== "ready") return { clip: clip.id, take: clip.takeId, state: "unreadable", method, psola, lead };
  if (!takes.has(clip.takeId)) fakeVoiceTake(clip.takeId, clip.audio.frames);
  return { clip: clip.id, take: clip.takeId, state: "ready", method, psola, lead };
}

/** The blobs of the take `take` (round 14 R4, fakeR4.ts); null for a take the fake has no voice of. */
export function fakeVoiceBlobs(take: number): VoiceBlob[] | null {
  return voiceOf(take)?.blobs ?? null;
}

/** A take with a new id over the voice and the fixes of `old`, as a move in time makes it: an id past `least` and past every take with a voice. Returns the id. */
export function fakeVoiceRetake(old: number, least: number): number {
  const take = Math.max(least, ...[...takes.keys()].map((id) => id + 1));
  const kept = takes.get(old)!;
  takes.set(take, { frames: kept.frames, fixes: new Map(kept.fixes) });
  return take;
}

/** 「主旋律」 (round 14 R4, `setVoiceLead`): a track id, or none. Not part of the song. */
let lead: number | null = null;

export function fakeSetVoiceLead(track: number | null): void {
  lead = track;
}

/** `VoiceView.lead` for `clip`: the chosen vocal track when it is not the clip's own; its voice is always found. */
function leadOf(song: SongView, clip: ClipView): VoiceView["lead"] {
  const track = song.tracks.find((t) => t.id === lead);
  if (!track || track.kind.kind !== "vocal" || track.clips.some((c) => c.id === clip.id)) return null;
  const under = track.clips.some((c) => c.audio && c.start < clip.end && clip.start < c.end);
  return { track: track.id, state: under ? "ready" : "unreadable" };
}

/** What the `voice_pitch` invoke of the fake answers. */
export function fakeVoicePitch(take: number): ArrayBuffer {
  const voice = voiceOf(take);
  if (!voice) throw new Error(`fake: no voice of take ${take}`);
  return encodeVoice(voice);
}

const STEPS: Record<MusicalScale["mode"], readonly number[]> = {
  major: [0, 2, 4, 5, 7, 9, 11],
  minor: [0, 2, 3, 5, 7, 8, 10],
  harmonicMinor: [0, 2, 3, 5, 7, 8, 11],
  melodicMinor: [0, 2, 3, 5, 7, 9, 11],
  majorPentatonic: [0, 2, 4, 7, 9],
  minorPentatonic: [0, 3, 5, 7, 10],
  blues: [0, 3, 5, 6, 7, 10],
  dorian: [0, 2, 3, 5, 7, 9, 10],
  mixolydian: [0, 2, 4, 5, 7, 9, 10],
};

/** From `note` to the nearest note of the scale, in semitones; the lower one when two are as near (`Tune::off_by`). */
function offBy(note: number, scale: MusicalScale): number {
  const steps = STEPS[scale.mode];
  const base = Math.floor(note);
  let best: number | null = null;
  for (let n = base - 3; n <= base + 4; n++) {
    if (!steps.includes((((n - scale.root) % 12) + 12) % 12)) continue;
    const d = n - note;
    if (best === null || Math.abs(d) < Math.abs(best)) best = d;
  }
  return best ?? 0;
}

/** From `heard` to the nearest key, in cents; the lower one when two are as near (Rust's `cents_to_key`). */
function centsToKey(heard: number): number {
  const off = (Math.ceil(heard - 0.5) - heard) * 100;
  return Math.sign(off) * Math.round(Math.abs(off)) + 0;
}

/** `setPitchMethod`: one step; nothing for the method the clip has, for a keys clip, and while counting in or recording. */
function reduceMethod(state: FakeState, command: Extract<Command, { type: "setPitchMethod" }>): Change[] {
  const busy = state.transport.state === "countIn" || state.transport.state === "recording";
  const found = state.song.tracks.flatMap((t) => t.clips).find((c) => c.id === command.clip);
  if (busy || !found?.audio || (methods.get(found.id) ?? "psola") === command.method) return [];
  methods.set(found.id, command.method);
  const song = structuredClone(state.song);
  Object.assign(song, { undoCount: song.undoCount + 1, redoCount: 0, file: "changed" });
  return [{ section: "song", value: song }];
}

/** `fixPitch` and `setPitchMethod`. `null`: not those commands. */
export function reduceVoice(state: FakeState, command: Command): Change[] | null {
  if (command.type === "setPitchMethod") return reduceMethod(state, command);
  if (command.type !== "fixPitch") return null;
  const busy = state.transport.state === "countIn" || state.transport.state === "recording";
  const found = state.song.tracks.flatMap((t) => t.clips).find((c) => c.id === command.clip);
  const voice = voiceOf(command.take);
  if (busy || !found?.audio || found.takeId !== command.take || !voice) return [];

  const transpose = found.audio.stretch.semitones + found.audio.stretch.cents / 100;
  const clamp = (cents: number) => Math.min(FIX_CENTS_MAX, Math.max(-FIX_CENTS_MAX, cents));
  const fixes = new Map<number, { cents: number; flatten: number }>();
  let changed = false;
  for (const b of voice.blobs) {
    let { cents, flatten } = b;
    if (command.blobs.includes(b.from)) {
      const change = command.change;
      if (change.kind === "move") cents = clamp(cents + change.cents);
      else if (change.kind === "toKey") cents = Number.isNaN(b.note) ? cents : clamp(cents + centsToKey(Math.fround(b.note) + transpose + cents / 100) + change.semitones * 100);
      else if (change.kind === "flatten") flatten = Math.min(100, Math.max(0, change.percent));
      else cents = clamp(cents + Math.round(offBy(b.note + transpose + cents / 100, state.pianoRoll.scale) * 100));
      changed ||= cents !== b.cents || flatten !== b.flatten;
    }
    if (cents !== 0 || flatten !== 0) fixes.set(b.from, { cents, flatten });
  }
  if (!changed) return [];

  const song = structuredClone(state.song);
  const clip: ClipView = song.tracks.flatMap((t) => t.clips).find((c) => c.id === command.clip)!;
  const take = Math.max(...takes.keys(), ...song.tracks.flatMap((t) => t.clips.map((c) => c.takeId))) + 1;
  takes.set(take, { frames: takes.get(command.take)!.frames, fixes });
  for (const t of clip.audio!.takes) if (t.takeId === clip.takeId) t.takeId = take;
  clip.takeId = take;
  Object.assign(song, { undoCount: song.undoCount + 1, redoCount: 0, file: "changed" });
  const changes: Change[] = [{ section: "song", value: song }];
  if (state.pianoRoll.voice?.clip === clip.id) {
    changes.push({ section: "pianoRoll", value: { ...state.pianoRoll, voice: { ...state.pianoRoll.voice, take } } });
  }
  return changes;
}
