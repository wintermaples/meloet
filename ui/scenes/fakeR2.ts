// The fake's 「ハモリを作る」: `makeHarmony` as one step that puts a vocal track named 「ハモリ」 right below
// the clip's track, with one clip in the same place whose take has a new id over the same voice. The rules are rough
// (Rust's are `meloet_model::audio::harmony`): a third is the note of the piano roll's scale 3 or 4 semitones from the key
// each blob is sung on (else 5), with no chords and no short blobs; an octave moves the clip by 12 semitones where
// they fit, else each blob by 1200 cents.

import type { FakeState, FakeTrack } from "./fake";
import { fakeVoiceBlobs, fakeVoiceRetake, fakeVoiceTake } from "./fakeR13V5";
import { FIX_CENTS_MAX } from "../src/bridge/generated/r13v5";
import type { Change, Command, HistoryRow, MusicalScale } from "../src/bridge/types";

/** A song has at most this many tracks (`MAX_TRACKS` in meloet-core/src/play/seats.rs). */
const MAX_TRACKS = 1024;
const SEMITONES_MAX = 12;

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

/** The key of the harmony for the sung key `key`: the note of `scale` 3, 4 or 5 semitones away; 4 above or 3 below with none. */
export function fakeThird(key: number, above: boolean, scale: MusicalScale): number {
  const dir = above ? 1 : -1;
  const has = (k: number) => STEPS[scale.mode].includes((((k - scale.root) % 12) + 12) % 12);
  const d = [3, 4, 5].find((d) => has(key + dir * d));
  return key + (d === undefined ? (above ? 4 : -3) : dir * d);
}

const clamp = (cents: number) => Math.min(FIX_CENTS_MAX, Math.max(-FIX_CENTS_MAX, Math.round(cents)));

/** `makeHarmony`. `null`: not that command. */
export function reduceHarmony(state: FakeState, command: Command): { changes: Change[]; row: HistoryRow | null } | null {
  if (command.type !== "makeHarmony") return null;
  const nothing = { changes: [], row: null };
  const busy = state.transport.state === "countIn" || state.transport.state === "recording";
  const song = structuredClone(state.song);
  const at = song.tracks.findIndex((t) => t.clips.some((c) => c.id === command.clip));
  const from = song.tracks[at];
  const lead = from?.clips.find((c) => c.id === command.clip);
  const blobs = fakeVoiceBlobs(command.take);
  if (busy || !from || !lead?.audio || lead.takeId !== command.take || lead.comp.length > 0 || !blobs) return nothing;
  if (song.tracks.length >= MAX_TRACKS) return { changes: [{ section: "status", value: { message: { id: "tooManyTracks" } } }], row: null };

  const ids = song.tracks.flatMap((t) => [t.id, ...t.clips.flatMap((c) => [c.id, c.takeId, ...(c.audio?.takes.map((k) => k.takeId) ?? [])])]);
  const next = Math.max(0, ...ids) + 1;
  const [track, clipId] = [next, next + 1];
  const take = fakeVoiceRetake(command.take, next + 2);

  const clip = structuredClone(lead);
  const audio = clip.audio!;
  const shown = audio.takes.find((k) => k.takeId === lead.takeId);
  Object.assign(clip, { id: clipId, takeId: take });
  audio.takes = shown ? [{ ...shown, takeId: take }] : audio.takes;
  audio.stretch = { ...audio.stretch, keepFormant: true };
  let fixes: [from: number, cents: number, flatten: number][] = blobs.map((b) => [b.from, b.cents, b.flatten]);
  const octave = command.kind === "octaveAbove" ? 12 : command.kind === "octaveBelow" ? -12 : 0;
  if (octave === 0) {
    const transpose = audio.stretch.semitones + audio.stretch.cents / 100;
    const above = command.kind === "thirdAbove";
    audio.stretch.tune = null;
    fixes = blobs.map((b) => {
      if (Number.isNaN(b.note)) return [b.from, b.cents, b.flatten];
      const heard = b.note + transpose + b.cents / 100;
      const target = fakeThird(Math.ceil(heard - 0.5), above, state.pianoRoll.scale);
      return [b.from, clamp((target - b.note - transpose) * 100), b.flatten];
    });
  } else if (Math.abs(audio.stretch.semitones + octave) <= SEMITONES_MAX) {
    audio.stretch.semitones += octave;
  } else {
    fixes = blobs.map((b) => [b.from, clamp(b.cents + octave * 100), b.flatten]);
  }
  fakeVoiceTake(
    take,
    audio.frames,
    fixes.filter(([, cents, flatten]) => cents !== 0 || flatten !== 0),
  );

  const names = new Set(song.tracks.map((t) => t.name));
  let name = "ハモリ";
  for (let n = 2; names.has(name); n++) name = `ハモリ ${n}`;
  const made: FakeTrack = {
    ...structuredClone(from),
    id: track,
    name,
    color: ((at + 1) % 5) + 1,
    gainDb: 0,
    pan: 0,
    slots: [null, null, null, null],
    muted: false,
    soloed: false,
    lanes: [],
    clips: [clip],
  };
  if (made.kind.kind === "vocal") made.kind = { ...made.kind, armed: false, monitor: false };
  song.tracks.splice(at + 1, 0, made);
  song.tracks.forEach((t, i) => (t.number = i + 1));
  Object.assign(song, { undoCount: song.undoCount + 1, redoCount: 0, file: "changed" });
  const row: HistoryRow = {
    index: song.undoCount,
    step: song.undoCount,
    name: { kind: "makeHarmony" },
    what: { kind: "track", track: { number: made.number, name: made.name } },
    place: { kind: "arrange" },
  };
  return { changes: [{ section: "song", value: song }], row };
}
