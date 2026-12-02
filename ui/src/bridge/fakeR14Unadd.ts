// The fake's part of round 14, removing sounds added later (docs/architecture.md 27-26). 「（名前）を外す」 asks when a track of the song uses
// the file, else takes it off the library at once; the tracks that used it then stand in with the sine wave as in Rust.
import type { FakeState } from "./fake";
import type { AddedFileRef, Change, Command, MissingView, UnaddView } from "./types";

const usedBy = (state: FakeState, file: AddedFileRef): number[] =>
  state.song.tracks.filter((tr) => tr.sound.kind === file.kind && tr.sound.file === file.file).map((tr) => tr.id);

const shelfWith = (state: FakeState, unadd: UnaddView): Change => ({ section: "shelf", value: { ...state.shelf, unadd } });

const listed = (state: FakeState, file: AddedFileRef): boolean =>
  (file.kind === "sf2" ? state.library.sf2 : state.library.sfz).some((f) => f.file === file.file);

function removed(state: FakeState, file: AddedFileRef): Change[] {
  const users = usedBy(state, file);
  const standIn = file.kind === "sf2" ? ("sf2Missing" as const) : ("sfzMissing" as const);
  const tracks = state.song.tracks.map((tr) => (users.includes(tr.id) ? { ...tr, standIn } : tr));
  const missing: MissingView[] = users.length > 0 ? [{ kind: file.kind, file: file.file, tracks: users.length }, ...state.shelf.missing] : state.shelf.missing;
  const library =
    file.kind === "sf2"
      ? { ...state.library, sf2: state.library.sf2.filter((f) => f.file !== file.file), openedSf2: null }
      : { ...state.library, sfz: state.library.sfz.filter((f) => f.file !== file.file), openedSfz: null };
  return [
    { section: "library", value: library },
    {
      section: "shelf",
      value: {
        ...state.shelf,
        missing,
        favoriteSounds: state.shelf.favoriteSounds.filter((s) => !(s.kind === file.kind && s.file === file.file)),
        unadd: { ...state.shelf.unadd, ask: null },
      },
    },
    { section: "song", value: { ...state.song, tracks } },
    { section: "status", value: { message: { id: "addedFileRemoved", name: file.file, tracks: users.length } } },
  ];
}

/** `null`: not this command. */
export function reduceUnadd(state: FakeState, command: Command): Change[] | null {
  const unadd = state.shelf.unadd;
  const blocked = (file: AddedFileRef) => unadd.notNow.some((f) => f.kind === file.kind && f.file === file.file);
  switch (command.type) {
    case "removeAddedFile": {
      const file = command.file;
      if (!listed(state, file) || blocked(file)) return [];
      const users = usedBy(state, file);
      return users.length > 0 ? [shelfWith(state, { ...unadd, ask: { file, tracks: users } })] : removed(state, file);
    }
    case "confirmRemoveAddedFile": {
      const ask = unadd.ask;
      if (!ask || ask.file.kind !== command.file.kind || ask.file.file !== command.file.file || blocked(command.file)) return [];
      return removed(state, command.file);
    }
    case "cancelRemoveAddedFile":
      return unadd.ask ? [shelfWith(state, { ...unadd, ask: null })] : [];
    case "back":
      return unadd.ask ? [shelfWith(state, { ...unadd, ask: null })] : null;
    default:
      return null;
  }
}
