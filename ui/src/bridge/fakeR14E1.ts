// The fake's part of round 14 E1, grooves. The fake keeps no grooves: `pianoRoll.grooves` holds the names and the choice, and
// a quantize moves the notes as before (the fake does not know a groove's cells).

import { GROOVES_MAX, type Command, type GroovesView } from "./types";

/** As Rust lists them (`BuiltinGroove::all`). */
export const FAKE_BUILTIN_GROOVES = ["swing16Light", "swing16", "swing16Heavy", "swing8", "laidBack", "pushed"];

export function fakeGrooves(): GroovesView {
  return { choice: { kind: "grid" }, velocity: false, builtin: [...FAKE_BUILTIN_GROOVES], stored: [], parent: null };
}

/** `clipName`: the name of a clip of the song, `null` for an id that is none. `tracks`: the ids of the song's tracks. */
export function reduceGrooves(
  grooves: GroovesView,
  command: Command,
  clipName: (clip: number) => string | null,
  tracks: readonly number[],
): GroovesView {
  switch (command.type) {
    case "setGroove": {
      const c = command.choice;
      const names =
        c.kind === "grid" ||
        (c.kind === "builtin" && grooves.builtin.includes(c.id)) ||
        (c.kind === "stored" && grooves.stored.some((g) => g.id === c.id)) ||
        (c.kind === "parent" && grooves.parent !== null);
      return names ? { ...grooves, choice: c, velocity: command.velocity } : grooves;
    }
    case "extractGroove": {
      const base = clipName(command.clip);
      if (base === null || grooves.stored.length >= GROOVES_MAX) return grooves;
      const taken = (name: string) => grooves.stored.some((g) => g.name === name);
      let name = base;
      for (let n = 2; taken(name); n++) name = `${base} ${n}`;
      const id = 1000 + Math.max(0, ...grooves.stored.map((g) => g.id - 999));
      return { ...grooves, stored: [...grooves.stored, { id, name }], choice: { kind: "stored", id } };
    }
    case "deleteGroove": {
      const stored = grooves.stored.filter((g) => g.id !== command.id);
      const chosen = grooves.choice.kind === "stored" && grooves.choice.id === command.id;
      return { ...grooves, stored, choice: chosen ? { kind: "grid" } : grooves.choice };
    }
    case "setGrooveParent": {
      if (command.track !== null && !tracks.includes(command.track)) return grooves;
      const lost = command.track === null && grooves.choice.kind === "parent";
      return { ...grooves, parent: command.track, choice: lost ? { kind: "grid" } : grooves.choice };
    }
    default:
      return grooves;
  }
}
