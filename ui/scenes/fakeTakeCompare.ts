// The fake's keys takes compared note by note: `compareTake`, `takeFromTake` and `medianTake` on the clip 「Aメロ」 of the
// scene `r14R8` (four takes of one phrase; take 2 shown, compared with take 4, as the sample of the proposal card).
// The pairing is rough (Rust's is `meloet_model::notes::keycomp`): on each key, in order, a note pairs with the nearest note of the other
// take not yet paired that starts within a 32nd note and after the last one paired. Only a clip whose takes this module knows can be compared.

import type { FakeState, FakeTake } from "./fake";
import type { Change, Command, HistoryRow, TakeCompareView } from "../src/bridge/types";

const TPQ = 1920;
const BAR = 4 * TPQ;
const WINDOW = TPQ / 8;
const MOVED = TPQ / 16;
const VELOCITY_STEP = 16;

type FakeNote = FakeTake["notes"][number];

export const R8_CLIP = 871;
export const R8_TAKES = [872, 873, 874, 875];

/** The take ids of the clips whose takes the fake knows, in order. */
const CLIP_TAKES = new Map<number, number[]>([[R8_CLIP, [...R8_TAKES]]]);

/** The clip of the scene has its four takes again (a scene is set up). */
export function resetTakeCompare(): void {
  CLIP_TAKES.set(R8_CLIP, [...R8_TAKES]);
}

/** The takes of the clip as the fake knows them (for tests). */
export const fakeTakeIds = (clip: number): readonly number[] => CLIP_TAKES.get(clip) ?? [];

const note = (beat: number, key: number, length = TPQ / 2 - 60, velocity = 96): FakeNote => ({ start: Math.round(beat * TPQ), length, key, velocity });

/** Two bars of one phrase, played four times. Take 2 (shown in the scene) against take 4: one note late, one soft, one only here, two only there. */
export function r8Takes(): FakeTake[] {
  const phrase = [note(0, 60), note(1, 64), note(2, 67), note(3, 64), note(4, 65), note(5, 69), note(6, 72), note(7, 69)];
  const take = (id: number, notes: FakeNote[]): FakeTake => ({ id, length: 4 * BAR, notes: [...notes].sort((a, b) => a.start - b.start || a.key - b.key) });
  const but = (changes: Record<number, Partial<FakeNote> | null>, extra: FakeNote[] = []) =>
    [...phrase.flatMap((n, i) => (changes[i] === null ? [] : [{ ...n, ...(changes[i] ?? {}) }])), ...extra];
  return [
    take(R8_TAKES[0]!, but({ 1: { start: TPQ + 30 }, 5: { velocity: 80 } })),
    take(R8_TAKES[1]!, but({ 6: null }, [note(3.5, 62, TPQ / 4)])),
    take(R8_TAKES[2]!, but({ 2: { start: 2 * TPQ - 40 }, 7: null })),
    take(R8_TAKES[3]!, but({ 2: { start: 2 * TPQ + 150 }, 4: { velocity: 60 } }, [note(7.5, 71, TPQ / 4)])),
  ];
}

/** The pairs (index in `a`, index in `b`) of the same notes, roughly. */
function pairs(a: readonly FakeNote[], b: readonly FakeNote[]): [number, number][] {
  const out: [number, number][] = [];
  const last = new Map<number, number>();
  const used = new Set<number>();
  a.forEach((n, i) => {
    let best = -1;
    b.forEach((m, j) => {
      if (m.key !== n.key || used.has(j) || j <= (last.get(n.key) ?? -1) || Math.abs(m.start - n.start) > WINDOW) return;
      if (best < 0 || Math.abs(m.start - n.start) < Math.abs(b[best]!.start - n.start)) best = j;
    });
    if (best < 0) return;
    used.add(best);
    last.set(n.key, best);
    out.push([i, best]);
  });
  return out;
}

/** `pianoRoll.compare` for the shown take against the take of number `number`, both from tick 0 of the clip. */
export function fakeCompare(mine: FakeTake, theirs: FakeTake, number: number): TakeCompareView {
  const matched = pairs(mine.notes, theirs.notes);
  const inMine = new Set(matched.map(([i]) => i));
  const inTheirs = new Set(matched.map(([, j]) => j));
  return {
    other: theirs.id,
    number,
    offset: 0,
    onlyMine: mine.notes.map((_, i) => i).filter((i) => !inMine.has(i)),
    onlyTheirs: theirs.notes.map((_, j) => j).filter((j) => !inTheirs.has(j)),
    changed: matched
      .map(([i, j]) => ({
        mine: i,
        theirs: j,
        moved: Math.abs(mine.notes[i]!.start - theirs.notes[j]!.start) >= MOVED,
        velocity: Math.abs(mine.notes[i]!.velocity - theirs.notes[j]!.velocity) >= VELOCITY_STEP,
      }))
      .filter((p) => p.moved || p.velocity),
  };
}

const middle = (values: number[]): number => {
  const v = [...values].sort((a, b) => a - b);
  return v.length % 2 === 1 ? v[(v.length - 1) / 2]! : Math.floor((v[v.length / 2 - 1]! + v[v.length / 2]!) / 2);
};

/** The notes of 「真ん中をとる」 over `takes`, roughly: the notes of the first take and the notes paired with them, kept when in more than half. */
function fakeMedian(takes: readonly FakeTake[]): FakeNote[] {
  const groups: FakeNote[][] = [];
  takes.forEach((take, t) => {
    const centers = groups.map((g) => ({ ...g[0]!, start: middle(g.map((n) => n.start)) }));
    const matched = t === 0 ? [] : pairs(centers, take.notes);
    const joined = new Set(matched.map(([, j]) => j));
    for (const [g, j] of matched) groups[g]!.push(take.notes[j]!);
    take.notes.forEach((n, j) => !joined.has(j) && groups.push([n]));
  });
  return groups
    .filter((g) => 2 * g.length > takes.length)
    .map((g) => ({ start: middle(g.map((n) => n.start)), length: middle(g.map((n) => n.length)), key: g[0]!.key, velocity: middle(g.map((n) => n.velocity)) }))
    .sort((a, b) => a.start - b.start || a.key - b.key);
}

/** The three commands. `null`: not one of them. */
export function reduceTakeCompare(state: FakeState, command: Command, takes: Map<number, FakeTake>): { changes: Change[]; row: HistoryRow | null } | null {
  if (command.type !== "compareTake" && command.type !== "takeFromTake" && command.type !== "medianTake") return null;
  const nothing = { changes: [], row: null };
  const song = structuredClone(state.song);
  const clip = song.tracks.flatMap((t) => t.clips).find((c) => c.id === state.arrange.pianoRollClip);
  const ids = clip ? CLIP_TAKES.get(clip.id) : undefined;
  const shown = clip ? takes.get(clip.takeId) : undefined;
  if (!clip || !ids || !shown || clip.audio) return nothing;
  const busy = state.transport.state === "countIn" || state.transport.state === "recording";
  const pianoRoll = structuredClone(state.pianoRoll);
  const compared = (mine: FakeTake) => {
    const number = pianoRoll.compare ? ids.indexOf(pianoRoll.compare.other) + 1 : 0;
    const other = number > 0 && number !== clip.take ? takes.get(ids[number - 1]!) : undefined;
    return other ? fakeCompare(mine, other, number) : null;
  };

  if (command.type === "compareTake") {
    const other = command.number !== null && command.number !== clip.take ? takes.get(ids[command.number - 1] ?? -1) : undefined;
    pianoRoll.compare = command.clip === clip.id && other ? fakeCompare(shown, other, command.number!) : null;
    return { changes: [{ section: "pianoRoll", value: pianoRoll }], row: null };
  }
  if (busy || command.take !== clip.takeId) return nothing;
  const nextId = Math.max(0, ...takes.keys(), ...song.tracks.flatMap((t) => [t.id, ...t.clips.map((c) => c.id)])) + 1;
  const step = (name: "takeFromTake" | "medianTake", what: HistoryRow["what"], place: HistoryRow["place"]): HistoryRow => {
    Object.assign(song, { undoCount: song.undoCount + 1, redoCount: 0, file: "changed" });
    return { index: song.undoCount, step: song.undoCount, name: { kind: name }, what, place };
  };

  if (command.type === "takeFromTake") {
    const other = ids.includes(command.other) && command.other !== clip.takeId ? takes.get(command.other) : undefined;
    if (!other) return nothing;
    const matched = pairs(shown.notes, other.notes);
    const partner = new Map(matched);
    const mineOf = new Map(matched.map(([i, j]) => [j, i]));
    const swap = new Set<number>(command.mine.filter((i) => partner.has(i)));
    const gone = new Set<number>(command.mine.filter((i) => !partner.has(i) && i < shown.notes.length));
    const added: FakeNote[] = [];
    for (const j of command.theirs) {
      const i = mineOf.get(j);
      if (i !== undefined) swap.add(i);
      else if (other.notes[j]) added.push({ ...other.notes[j]! });
    }
    const came = new Set<FakeNote>(added);
    const kept = shown.notes.flatMap((n, i) => {
      if (gone.has(i)) return [];
      if (!swap.has(i)) return [n];
      const from = other.notes[partner.get(i)!]!;
      const next = { ...n, start: from.start, length: from.length, velocity: from.velocity };
      came.add(next);
      return [next];
    });
    const notes = [...kept, ...added].sort((a, b) => a.start - b.start || a.key - b.key);
    const count = gone.size + came.size;
    if (count === 0) return nothing;
    const made: FakeTake = { ...shown, id: nextId, notes };
    takes.set(made.id, made);
    ids[clip.take - 1] = made.id;
    Object.assign(clip, { takeId: made.id, noteCount: notes.length });
    song.noteCount = notes.length;
    Object.assign(pianoRoll, {
      take: made.id,
      selectedNotes: notes.flatMap((n, i) => (came.has(n) ? [{ start: i, end: i + 1 }] : [])),
      compare: compared(made),
    });
    const row = step("takeFromTake", { kind: "notes", count }, { kind: "pianoRoll" });
    return { changes: [{ section: "song", value: song }, { section: "pianoRoll", value: pianoRoll }], row };
  }

  const picked = [...new Set(command.numbers)].sort((a, b) => a - b).map((n) => takes.get(ids[n - 1] ?? -1));
  if (picked.length < 2 || picked.some((t) => !t)) return nothing;
  const notes = fakeMedian(picked as FakeTake[]);
  if (notes.length === 0) return nothing;
  const made: FakeTake = { id: nextId, length: shown.length, notes };
  takes.set(made.id, made);
  ids.push(made.id);
  Object.assign(clip, { takeId: made.id, take: ids.length, takes: ids.length, noteCount: notes.length });
  song.noteCount = notes.length;
  Object.assign(pianoRoll, { take: made.id, selectedNotes: [], compare: compared(made) });
  const track = song.tracks.find((t) => t.clips.includes(clip))!;
  const row = step("medianTake", { kind: "take", number: ids.length }, { kind: "track", track: { number: track.number, name: track.name } });
  return { changes: [{ section: "song", value: song }, { section: "pianoRoll", value: pianoRoll }], row };
}
