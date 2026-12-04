// Removing sounds added later (docs/architecture.md 27-26). The right-click menu of an added file's heading in the shelf and of the rows
// under it, and the words of the dialog Rust puts up when the open song uses the file. Rust decides whether it can be removed now
// (`UnaddView::notNow`) and whether to ask; the screen only shows it and sends the intent.
import type { AddedFileRef, AppState, Command, SoundRef, UnaddView } from "../../bridge";
import { LIST_COMMA, t } from "../../text";
import type { MenuEntry } from "../../parts/menu/contextMenuState.svelte";

/** The added file a sound comes from; null for a sound that is no file's. */
export function addedFileOfSound(sound: SoundRef | null): AddedFileRef | null {
  if (sound?.kind === "sf2") return { kind: "sf2", file: sound.file };
  if (sound?.kind === "sfz") return { kind: "sfz", file: sound.file };
  return null;
}

export function sameAddedFile(a: AddedFileRef, b: AddedFileRef): boolean {
  return a.kind === b.kind && a.file === b.file;
}

/** The name the shelf shows for it. */
export function addedFileName(file: AddedFileRef): string {
  return file.file;
}

/** 「（名前）を外す」. */
export function unaddMenu(file: AddedFileRef, view: UnaddView, send: (c: Command) => void): MenuEntry[] {
  const name = addedFileName(file);
  return [
    {
      kind: "row",
      label: "unadd.menu",
      text: t("unadd.menu", { name }),
      usable: !view.notNow.some((f) => sameAddedFile(f, file)),
      run: () => send({ type: "removeAddedFile", file }),
    },
  ];
}

/** The line of the dialog that names the tracks using it (「1 ピアノ、3 ドラム」); null when none does by now. */
export function unaddTracksLine(state: AppState): string | null {
  const ask = state.shelf.unadd.ask;
  if (!ask || ask.tracks.length === 0) return null;
  const names = ask.tracks.flatMap((id) => {
    const track = state.song.tracks.find((tr) => tr.id === id);
    return track ? [t("track.label", { number: track.number, name: track.name })] : [];
  });
  return t("unadd.tracks", { count: ask.tracks.length, tracks: names.join(LIST_COMMA) });
}
