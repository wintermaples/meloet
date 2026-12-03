// The fake's part of 「ほかのソフトへ渡す」: the export dialog with 「範囲」 at the hand-off. Rust's rules are in
// crates/meloet-core/src/export.rs; here only what the pictures and the tests need: wav, every track, and a new folder named after the
// song beside where the other ranges write.
import type { ExportDialogView, SongView } from "../src/bridge/types";
import { EXPORT_FORMATS } from "../src/bridge/types";

/** 「はじめての曲（渡す用）」, the name Rust gives the folder at first (Japanese). */
export const fakeHandoffName = (song: string): string => `${song}（渡す用）`;

/** The folder the dialog writes into now: for the hand-off the one its new folder goes in. */
export function fakeExportFolder(d: ExportDialogView): string {
  const place = d.range === "handoff" || d.range === "pack" ? d.place.replace(/[^/]*\/$/, "") : d.place;
  return place.slice(0, place.lastIndexOf("/") + 1);
}

/**
 * What the dialog `d` says once 「ほかのソフトへ渡す」 is chosen, the rest as it is: wav, a file for each track, nothing measured for
 * loudness, no matching. `folder` is where the other ranges wrote (`fakeExportFolder` of the dialog before).
 */
export function fakeHandoffOf(song: SongView, d: ExportDialogView, folder: string): Partial<ExportDialogView> {
  const check = d.check.state === "done" || d.check.state === "counting" ? { ...d.check, lufs: null, truePeakDb: null } : d.check;
  return {
    range: "handoff",
    check,
    format: "wav",
    bitsChoices: [...EXPORT_FORMATS.find((f) => f.format === "wav")!.bits],
    sampleRateChoices: [44100, 48000, 88200, 96000],
    tracks: song.tracks.length,
    place: `${folder}${fakeHandoffName(song.name)}/`,
    pictureUsable: false,
    loudness: "asIs",
    canMatch: false,
    loudnessResult: null,
  };
}
