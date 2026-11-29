// The fake's part of round 14 M11 「聞きくらべ」: the box opens, closes and takes its presses as Rust's does. The fake hears no sound:
// it never measures, so the number only comes from a scene. Nothing here is a step.
import type { FakeState } from "./fake";
import type { Change, Command, CompareView, InsertRef, SongView } from "./types";

/** The insert view of `insert` in `song`, or null. */
function insertOf(song: SongView, insert: InsertRef): SongView["master"]["slots"][number] {
  const strip = insert.strip;
  const slots =
    strip.kind === "track"
      ? song.tracks.find((t) => t.id === strip.id)?.slots
      : strip.kind === "return"
        ? song.returns[strip.bus === "a" ? 0 : 1].slots
        : strip.kind === "master"
          ? song.master.slots
          : song.folders.find((f) => f.id === strip.id)?.slots;
  return slots?.[insert.slot] ?? null;
}

/** As the box opens on `insert`: heard as the song has it, 「音量をそろえる」 on, not measured yet. */
export function fakeCompare(song: SongView, insert: InsertRef): CompareView | null {
  const view = insertOf(song, insert);
  if (!view || (view.effect.kind === "plugin" && (view.effect.state === "stopped" || view.effect.state === "missing"))) return null;
  return { insert, heardIn: !view.bypassed, matched: true, louderDb: null, measuring: true };
}

/** `null`: not one of these commands. */
export function reduceCompare(state: FakeState, command: Command): Change[] | null {
  const ws = state.workspace;
  const set = (compare: CompareView | null): Change[] => (JSON.stringify(compare) === JSON.stringify(ws.compare) ? [] : [{ section: "workspace", value: { ...ws, compare } }]);
  switch (command.type) {
    case "compareInsert": {
      const open = fakeCompare(state.song, command.insert);
      if (!open) return [];
      return ws.compare && JSON.stringify(ws.compare.insert) === JSON.stringify(command.insert) ? [] : set(open);
    }
    case "setCompareIn":
      return ws.compare ? set({ ...ws.compare, heardIn: command.heardIn }) : [];
    case "setCompareMatch":
      return ws.compare ? set({ ...ws.compare, matched: command.on }) : [];
    case "endCompare":
      return set(null);
    case "back":
      return ws.compare ? set(null) : null;
    default:
      return null;
  }
}
