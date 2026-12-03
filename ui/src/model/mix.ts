// The name a strip goes by in the mixer, the parameters panel and the status line, the letter of a send, and the words of
// the mixer's numbers (dB, pan) as they are shown and typed. Pure functions that do not know the DOM.

import type { SendBus } from "../bridge";
import type { InsertView, LibraryView, SongView, StripRef } from "../bridge/types";
import { returnOf } from "../bridge/sends";
import { t } from "../text";
import { dbNumber } from "./format";
import { insertName, pluginRowOf } from "./sounds";

/**
 * The name a return takes from its top-most effect: an effect that comes with meloet by its name, a plugin by its
 * kind (14-A, 「リバーブ」), or by its own name when its kind is 「そのほか」 or the shelf does not have it (user).
 */
export function returnEffectName(insert: InsertView, library: LibraryView): string {
  const effect = insert.effect;
  if (effect.kind === "builtin") return insertName(insert);
  const kind = pluginRowOf(library, effect.key, "effect")?.kind;
  return kind?.role === "effect" && kind.category !== "other" ? t(`pluginKind.effect.${kind.category}`) : effect.name;
}

/** The insert slots of a strip as the song has them; undefined for a strip that is gone. */
export function stripSlots(song: SongView, strip: StripRef): SongView["master"]["slots"] | undefined {
  switch (strip.kind) {
    case "master":
      return song.master.slots;
    case "return":
      return returnOf(song, strip.bus)?.slots;
    case "track":
      return song.tracks.find((t) => t.id === strip.id)?.slots;
    case "folder":
      return song.folders.find((f) => f.id === strip.id)?.slots;
  }
}

/** A track: 「2 ベース」. A return: its letter and its top-most effect (「A リバーブ」), or the letter alone. */
export function stripName(song: SongView, strip: StripRef, library: LibraryView): string {
  switch (strip.kind) {
    case "track": {
      const track = song.tracks.find((tr) => tr.id === strip.id);
      return track ? t("track.label", { number: track.number, name: track.name }) : "";
    }
    case "return": {
      const bus = busLetter(strip.bus);
      const top = returnOf(song, strip.bus)?.slots.find((e) => e !== null);
      return top ? t("mixer.returnName", { bus, effect: returnEffectName(top, library) }) : bus;
    }
    case "master":
      return t("mixer.master");
    case "folder":
      return song.folders.find((f) => f.id === strip.id)?.name ?? "";
  }
}

/** 「A」 to 「H」: A and B as the mock writes them, the others by their letter. */
export function busLetter(bus: SendBus): string {
  return bus === "a" ? t("mixer.sendA") : bus === "b" ? t("mixer.sendB") : bus.toUpperCase();
}

/** The fader value number (「0.0」「−3.0」「−∞」). The unit 「dB」 is shown on its own beside it (the scene mixer). */
export function faderText(db: number | null): string {
  return db === null ? t("common.dbSilentBare") : t("common.dbBare", { value: dbNumber(db) });
}

/** Send amount (「−15.0」「−∞」). */
export const sendText = faderText;

/** Pan (−100 to 100) → 「C」「L 20」「R 20」. */
export function panText(pan: number): string {
  if (pan === 0) return t("mixer.panCenter");
  return pan < 0 ? t("mixer.panLeft", { value: -pan }) : t("mixer.panRight", { value: pan });
}

export const clampPan = (pan: number): number => Math.max(-100, Math.min(100, Math.round(pan)));

/** Typed dB (「-3」「−3.0」「+2 dB」「−∞」). Out-of-range values are brought into range by Rust. undefined if it cannot be read. */
export function parseDb(text: string): number | null | undefined {
  const s = text.normalize("NFKC").trim().replace(/[−ー]/g, "-").replace(/\s*dB$/i, "");
  if (/^-?(∞|inf)$/i.test(s)) return null;
  if (!/^[+-]?(\d+(\.\d*)?|\.\d+)$/.test(s)) return undefined;
  return Math.round(Number(s) * 100) / 100;
}

/** Typed pan (「C」「L 20」「R20」「-20」「20」). undefined if it cannot be read. */
export function parsePan(text: string): number | undefined {
  const s = text.normalize("NFKC").trim().replace(/[−ー]/g, "-").toUpperCase();
  if (s === t("mixer.panCenter").toUpperCase() || s === "0") return 0;
  const m = s.match(/^([LR])\s*(\d+)$/);
  if (m) return clampPan(Number(m[2]) * (m[1] === "L" ? -1 : 1));
  if (!/^[+-]?\d+$/.test(s)) return undefined;
  return clampPan(Number(s));
}
