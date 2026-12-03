// The fake's drum patterns of the piano roll's 「パターン ▾」: the rows, ▶ and 「置く」, as Rust does them. The rows are a
// copy of tools/patterns/drums.json (a test compares them); the notes the fake writes are a plain 8 beat for every bar,
// enough for pictures. The fake has no audio: ▶ only shows the row playing.

import type { FakeState, FakeTake, FakeTrack } from "./fake";
import type { Change, ClipView, Command, HistoryRow, PatternView, StatusMessage } from "../src/bridge/types";
import { TempoMap } from "../src/time/tempoMap";

/** Rows of one heading: an id alone is 1 bar long. */
const rows = (group: PatternView["group"], ids: (string | [string, number])[]): PatternView[] =>
  ids.map((r) => (typeof r === "string" ? { id: r, group, bars: 1 } : { id: r[0], group, bars: r[1] }));

/** The rows of 「パターン ▾」, in their order. */
export const FAKE_PATTERNS: readonly PatternView[] = [
  ...rows("basic", ["eightBeat", "eightBeatOpen", "sixteenBeat", "fourOnTheFloor", "shuffle", "halfTime", "rideEightBeat", "ballad"]),
  ...rows("rockPop", ["slowRock", "punk", "motown", "cityPop", "polka", "dBeat", "doubleBass", "gallop"]),
  ...rows("dance", ["disco", "house", "techno", "drumAndBass", ["breakbeat", 2]]),
  ...rows("funkHipHop", ["funk", "funkSixteen", "halfTimeShuffle", "boomBap", "neoSoul", ["trap", 2]]),
  ...rows("world", ["oneDrop", "steppers", "ska", ["bossaNova", 2], "samba", ["mambo", 2], "swing", "slowTwelveEight", "march"]),
  ...rows("fill", [
    "snareRoll",
    "tomFill",
    "crashStop",
    "smallFill",
    "snareHalf",
    "tomEighths",
    "tomSixteenths",
    "snareToTom",
    "flamFill",
    "tripletFill",
    "hiHatTriplets",
    "endingStabs",
    ["buildUp", 4],
  ]),
];

const TPQ = 1920;
const BAR = 4 * TPQ;

/** The fake's notes of one bar, from its head: hi-hat on the eighths, kick on 1 and 3, snare on 2 and 4. */
function fakeHits(): FakeTake["notes"] {
  const hats = Array.from({ length: 8 }, (_, i) => ({ start: (i * TPQ) / 2, length: 240, key: 42, velocity: i % 2 ? 72 : 100 }));
  const kick = [0, 2].map((b) => ({ start: b * TPQ, length: 240, key: 36, velocity: 112 }));
  const snare = [1, 3].map((b) => ({ start: b * TPQ, length: 240, key: 38, velocity: 110 }));
  return [...hats, ...kick, ...snare];
}

/** Whether the piano roll shows the track with drum rows: a kit of meloet, an SF2 kit, or a plugin that names its keys. */
export function fakeIsDrums(track: Pick<FakeTrack, "sound" | "keyNames"> | undefined): boolean {
  const s = track?.sound;
  if (!s) return false;
  if (s.kind === "builtin") return s.instrument === "studioKit" || s.instrument === "electroKit" || s.instrument === "brushKit";
  if (s.kind === "plugin") return (track.keyNames?.length ?? 0) > 0;
  return s.kind === "sf2" && s.family === "drumKit";
}

/** `playPattern`, `addPattern`, and `stopSample` while a pattern plays. `null`: not one of these. */
export function reduceDrumPatterns(
  state: FakeState,
  command: Command,
  takes: Map<number, FakeTake>,
  nowUs: number,
): { changes: Change[]; row: HistoryRow | null } | null {
  const busy = state.transport.state === "recording" || state.transport.state === "countIn";
  const pianoRoll = structuredClone(state.pianoRoll);
  const nothing = { changes: [], row: null };
  const pattern = (id: string) => FAKE_PATTERNS.find((p) => p.id === id) ?? null;
  const map = new TempoMap(state.timeline);
  switch (command.type) {
    case "playPattern": {
      const p = pattern(command.id);
      if (!p || !state.transport.canPlay) return nothing;
      const head = map.meterAt(state.transport.position).barTick;
      const lengthUs = Math.round((map.secondsAt(head + p.bars * BAR) - map.secondsAt(head)) * 1e6);
      const shelf = { ...structuredClone(state.shelf), sample: null, soundSample: null };
      pianoRoll.patternSample = { id: p.id, playing: { startedUs: nowUs, lengthUs } };
      return {
        changes: [
          { section: "shelf", value: shelf },
          { section: "pianoRoll", value: pianoRoll },
        ],
        row: null,
      };
    }
    case "stopSample":
      if (pianoRoll.patternSample === null) return null;
      pianoRoll.patternSample = null;
      return { changes: [{ section: "pianoRoll", value: pianoRoll }], row: null };
    case "addPattern":
      break;
    default:
      return null;
  }
  const p = pattern(command.id);
  if (busy || !p) return nothing;
  const song = structuredClone(state.song);
  const arrange = structuredClone(state.arrange);
  const transport = structuredClone(state.transport);
  const start = command.start;
  const end = start + p.bars * BAR;
  const said = (message: StatusMessage) => ({ changes: [{ section: "status", value: { message } } as Change], row: null });
  // The shown clip when `take` is its take; with `take: null` and nothing shown, the play target.
  let track: FakeTrack | undefined;
  let clip: ClipView | null = null;
  if (command.take !== null) {
    if (state.pianoRoll.take !== command.take || arrange.pianoRollClip === null) return nothing;
    track = song.tracks.find((t) => t.clips.some((c) => c.id === arrange.pianoRollClip));
    clip = track?.clips.find((c) => c.id === arrange.pianoRollClip) ?? null;
  } else {
    if (state.pianoRoll.take !== null) return nothing;
    track = song.tracks.find((t) => t.id === song.playTarget);
    clip = track?.clips.find((c) => c.start <= start && start < c.end) ?? null;
  }
  if (!track || !fakeIsDrums(track)) return nothing;
  for (let at = start; at < end; ) {
    const m = map.meterAt(at);
    if (m.num !== 4 || m.den !== 4) return said({ id: "patternNeedsFourFour" });
    at = map.tickOfBar(m.bar + 1);
  }
  const hits = Array.from({ length: p.bars }, (_, b) => fakeHits().map((h) => ({ ...h, start: start + b * BAR + h.start }))).flat();
  const keys = track.sound.kind === "builtin" ? null : track.drumKeys;
  const given = keys ? hits.filter((h) => keys.includes(h.key)) : hits;
  const missing = hits.length - given.length;
  const keysMissing: StatusMessage | null = missing > 0 ? { id: "patternKeysMissing", count: missing } : null;
  if (given.length === 0) return keysMissing ? said(keysMissing) : nothing;
  const later = track.clips.filter((c) => c !== clip && c.start >= (clip?.end ?? start)).reduce((m, c) => Math.min(m, c.start), Infinity);
  const barAfter = (tick: number) => map.tickOfBar(map.meterAt(Math.max(0, tick - 1)).bar + 1);
  let next = Math.max(0, ...takes.keys(), ...song.tracks.flatMap((t) => t.clips.flatMap((c) => [c.id, c.takeId]))) + 1;
  const old = clip ? (takes.get(clip.takeId)?.notes ?? []) : [];
  const zero = clip ? clip.start + clip.takeOffset : start;
  const there = new Set(old.map((n) => `${zero + n.start}:${n.key}`));
  const fresh = given.filter((h) => !there.has(`${h.start}:${h.key}`) && barAfter(h.start + h.length) <= later);
  if (fresh.length === 0) return keysMissing ? said(keysMissing) : nothing;
  const clipEnd = Math.max(clip?.end ?? start, ...fresh.map((h) => barAfter(h.start + h.length)));
  const added = fresh.map((h) => ({ ...h, start: h.start - zero }));
  const take: FakeTake = { id: next++, length: Math.max(clip ? (takes.get(clip.takeId)?.length ?? 0) : 0, clipEnd - zero), notes: [...old.map((n) => ({ ...n })), ...added] };
  take.notes.sort((a, b) => a.start - b.start || a.key - b.key);
  takes.set(take.id, take);
  const placed: ClipView = clip
    ? { ...clip, end: clipEnd, takeId: take.id, noteCount: take.notes.length }
    : { id: next++, name: track.name, start, end: clipEnd, take: 1, takes: 1, takeId: take.id, takeOffset: 0, noteCount: take.notes.length, audio: null, comp: [] };
  track.clips = [...track.clips.filter((c) => c !== clip), placed].sort((a, b) => a.start - b.start);
  if (command.take === null) {
    arrange.selectedClips = [placed.id];
    arrange.selectedClip = placed.id;
    arrange.pianoRollClip = placed.id;
  }
  pianoRoll.take = placed.takeId;
  pianoRoll.selectedNotes = take.notes
    .map((n, i) => (added.some((a) => a.start === n.start && a.key === n.key) ? i : -1))
    .filter((i) => i >= 0)
    .map((i) => ({ start: i, end: i + 1 }));
  pianoRoll.selectedControls = [];
  transport.position = end;
  Object.assign(song, { undoCount: song.undoCount + 1, redoCount: 0, file: "changed" });
  const row: HistoryRow = {
    index: song.undoCount,
    step: song.undoCount,
    name: { kind: "placePattern" },
    what: { kind: "track", track: { number: song.tracks.indexOf(track) + 1, name: track.name } },
    place: { kind: "pianoRoll" },
  };
  const changes: Change[] = [
    { section: "song", value: song },
    { section: "arrange", value: arrange },
    { section: "pianoRoll", value: pianoRoll },
    { section: "transport", value: transport },
  ];
  if (keysMissing) changes.push({ section: "status", value: { message: keysMissing } });
  return { changes, row };
}
