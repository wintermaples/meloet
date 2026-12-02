// The window's title (B-106 3): the song's name and meloet, with ● while the song has unsaved changes.
import type { SongView } from "../../bridge";
import { t } from "../../text";

export function windowTitle(song: Pick<SongView, "name" | "file"> | null | undefined): string {
  if (!song) return t("window.title");
  return t(song.file === "changed" ? "window.songTitleChanged" : "window.songTitle", { song: song.name });
}
