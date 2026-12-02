// The fake's part of round 14 X7, 「箱詰めと「鳴る保険」」: the export dialog at 「箱に詰める」, and the ❄ of a track whose baked sound came in
// a pack. Rust's rules are in crates/meloet-core/src/export.rs and export/pack.rs; here only what the pictures and the tests need.
import type { ExportDialogView, ExportPackView, SongView } from "./types";

/** 「はじめての曲（箱詰め）」, the name Rust gives the folder at first (Japanese). */
export const fakePackName = (song: string): string => `${song}（箱詰め）`;

/** What the fake says a pack of `song` gets: every audio file, no SF2 or SFZ, and a baked sound of each keys track with a clip. */
export function fakePackView(song: SongView): ExportPackView {
  const audio = new Set(song.tracks.flatMap((t) => t.clips.flatMap((c) => (c.audio ? [c.audio.audio] : [])))).size;
  const baked = song.tracks.filter((t) => t.kind.kind === "keys" && t.clips.length > 0).length;
  return { audio, sounds: 0, baked, unbaked: 0 };
}

/**
 * What the dialog `d` says once 「箱に詰める」 is chosen, the rest as it is: wav of 32-bit floats until silent, nothing measured for
 * loudness, no matching. `folder` is where the other ranges wrote.
 */
export function fakePackOf(song: SongView, d: ExportDialogView, folder: string, pack = fakePackView(song)): Partial<ExportDialogView> {
  const check = d.check.state === "done" || d.check.state === "counting" ? { ...d.check, lufs: null, truePeakDb: null, clips: false } : d.check;
  return {
    range: "pack",
    check,
    format: "wav",
    tail: "untilSilent",
    tracks: song.tracks.length,
    place: `${folder}${fakePackName(song.name)}/`,
    pictureUsable: false,
    loudness: "asIs",
    canMatch: false,
    loudnessResult: null,
    pack,
  };
}
