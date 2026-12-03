// For the fake: a vocal clip made into a sound of the song (on a new keys track right below its track), and the
// sound's layout and values changed for every track that plays it, each one step, by Rust's rules (`play/sampler.rs`). The
// fake reads no audio: the onsets of a clip are every half beat of it, and the beats are none (「拍で切る」 cuts at the onsets
// and says so). It has no PC window, so 「音のファイルから作る…」 does nothing. Nothing sounds and the fake has no undo.

import type { FakeState, FakeTrack } from "./fake";
import { FIRST_SLICE_KEY, MAX_SLICES } from "../src/bridge/generated/sampler";
import type { Change, Command, HistoryRow, SamplerFormView, SamplerKeysView, SamplerLayout, SamplerView, SongView } from "../src/bridge/types";

/** The fake's rate of the song's audio. */
export const FAKE_SAMPLER_RATE = 48_000;

/** A sound on every key as Rust makes one (`KeysForm::new`). */
export function fakeKeysForm(frames: number): SamplerKeysView {
  return { start: 0, end: frames, looped: null, root: 60, attackMs: 2, decayMs: 300, sustain: 100, releaseMs: 300 };
}

/** The drum rows of a sound in slices, top first (the highest key). */
export function fakeSliceKeys(form: SamplerFormView): number[] | null {
  return form.kind === "slices" ? form.cuts.map((_, i) => FIRST_SLICE_KEY + i).reverse() : null;
}

/** Cuts every `every` frames of a piece of `frames`, at most MAX_SLICES. */
function cutsEvery(frames: number, every: number): number[] {
  const cuts: number[] = [];
  for (let at = 0; at < frames && cuts.length < MAX_SLICES; at += every) cuts.push(Math.round(at));
  return cuts;
}

/** The form a layout gives a piece of `frames`, its onsets every `every` frames. */
export function fakeForm(layout: SamplerLayout, frames: number, every: number): SamplerFormView {
  if (layout === "keys") return { kind: "keys", ...fakeKeysForm(frames) };
  return { kind: "slices", by: "onsets", cuts: cutsEvery(frames, every) };
}

/** A keys track that plays `view`, made from `like` (the song's first keys track). */
export function fakeSamplerTrack(like: FakeTrack, id: number, name: string, view: SamplerView): FakeTrack {
  return {
    ...structuredClone(like),
    id,
    name,
    kind: { kind: "keys" },
    instrument: "sine",
    sound: { kind: "sampler", ...view },
    standIn: null,
    drumKeys: fakeSliceKeys(view.form),
    keyNames: null,
    clips: [],
    lanes: [],
  };
}

function renumber(song: SongView): void {
  song.tracks.forEach((t, i) => (t.number = i + 1));
}

export function reduceSampler(state: FakeState, command: Command): { changes: Change[]; row: HistoryRow | null } | null {
  const busy = state.transport.state === "recording" || state.transport.state === "countIn";
  const song = structuredClone(state.song);
  const nothing = { changes: [], row: null };
  const step = (name: HistoryRow["name"], track: FakeTrack, extra: Change[] = []): { changes: Change[]; row: HistoryRow | null } => {
    renumber(song);
    Object.assign(song, { undoCount: song.undoCount + 1, redoCount: 0, file: "changed" });
    const row: HistoryRow = {
      index: song.undoCount,
      step: song.undoCount,
      name,
      what: { kind: "track", track: { number: track.number, name: track.name } },
      place: { kind: "arrange" },
    };
    const samplers: SamplerView[] = [];
    for (const t of song.tracks) {
      if (t.sound.kind === "sampler" && !samplers.some((m) => m.id === (t.sound as SamplerView).id)) {
        const { kind: _, ...view } = t.sound;
        samplers.push(view);
      }
    }
    return { changes: [{ section: "song", value: song }, { section: "shelf", value: { ...state.shelf, samplers } }, ...extra], row };
  };
  /** Every track that plays the sound of `track` gets `form`. */
  const reform = (track: number, form: (now: SamplerView) => SamplerFormView | null) => {
    const own = song.tracks.find((t) => t.id === track);
    if (busy || !own || own.sound.kind !== "sampler") return nothing;
    const next = form(own.sound);
    if (next === null || JSON.stringify(next) === JSON.stringify(own.sound.form)) return nothing;
    const id = own.sound.id;
    for (const t of song.tracks) {
      if (t.sound.kind === "sampler" && t.sound.id === id) {
        t.sound = { ...t.sound, form: next };
        t.drumKeys = fakeSliceKeys(next);
      }
    }
    return step({ kind: "setSampler" }, own);
  };
  switch (command.type) {
    case "makeSampler": {
      const at = song.tracks.findIndex((t) => t.clips.some((c) => c.id === command.clip));
      const track = song.tracks[at];
      const clip = track?.clips.find((c) => c.id === command.clip);
      const like = song.tracks.find((t) => t.kind.kind === "keys");
      if (busy || !track || !clip?.audio || !like) return nothing;
      const frames = Math.min(60 * FAKE_SAMPLER_RATE, Math.round(((clip.end - clip.start) / 1920) * 0.625 * FAKE_SAMPLER_RATE));
      const id = Math.max(0, ...song.tracks.map((t) => t.id)) + 1;
      const view: SamplerView = {
        id: id + 1000,
        name: clip.name || track.name,
        audio: clip.audio.audio,
        frames,
        sampleRate: FAKE_SAMPLER_RATE,
        channels: 2,
        form: fakeForm(command.layout, frames, 0.3125 * FAKE_SAMPLER_RATE),
      };
      const made = fakeSamplerTrack(like, id, view.name, view);
      song.tracks.splice(at + 1, 0, made);
      song.playTarget = id;
      song.keysTarget = id;
      const said: Change[] = command.layout === "beats" ? [{ section: "status", value: { message: { id: "samplerNoBeat" } } }] : [];
      const params: Change = {
        section: "params",
        value: { ...state.params, selected: { kind: "sound", track: id, sound: { kind: "sampler", name: view.name }, knobs: null } },
      };
      return step({ kind: "makeSampler" }, made, [params, ...said]);
    }
    case "setSamplerLayout":
      return reform(command.track, (now) => fakeForm(command.layout, now.frames, 0.3125 * now.sampleRate));
    case "setSamplerKeys":
      return reform(command.track, (now) => (now.form.kind === "keys" ? { kind: "keys", ...command.keys } : null));
    case "makeSamplerFromFile":
      return nothing;
    default:
      return null;
  }
}
