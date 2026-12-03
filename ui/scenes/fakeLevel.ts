// The fake's volume line of a vocal clip: what the five commands do to the fake state. The points follow
// Rust's rules (`meloet_model::audio::level`); 「大きさをそろえる」 has no audio to measure in the fake, so it lays out
// made-up words (a word every half note, sung louder and softer by turns) and evens them at once, into the clip only.

import { TICKS_PER_QUARTER } from "../src/time/ticks";
import type { AppState, ClipView, Command, LevelPointView, SongView, StatusMessage, Change } from "../src/bridge/types";
import { CLIP_GAIN_MAX_DB, CLIP_GAIN_MIN_DB } from "../src/bridge/types";

const clamp = (db: number) => Math.min(CLIP_GAIN_MAX_DB, Math.max(CLIP_GAIN_MIN_DB, Math.round(db * 100) / 100));

const audioClip = (song: SongView, id: number): ClipView | undefined => song.tracks.flatMap((t) => t.clips).find((c) => c.id === id && c.audio !== null);

/** Made-up words of `clip`: a word every half note, `[from, to, dB]` in ticks from its start. */
export function fakeWords(clip: ClipView): [number, number, number][] {
  const half = 2 * TICKS_PER_QUARTER;
  const levels = [-18, -24, -15, -27, -20, -13, -22, -19];
  const out: [number, number, number][] = [];
  for (let i = 0; (i + 1) * half <= clip.end - clip.start; i++) out.push([i * half + half / 8, (i + 1) * half - half / 4, levels[i % levels.length]!]);
  return out;
}

/** The line that evens `words` (as `meloet_core::level::changes` and `level_points`, into the clip). */
export function fakeEvenLine(words: readonly [number, number, number][], strength: number, mostDb: number, targetDb: number | null): LevelPointView[] {
  const sorted = words.map((w) => w[2]).sort((a, b) => a - b);
  const middle = targetDb ?? sorted[Math.floor((sorted.length - 1) / 2)] ?? 0;
  const out: LevelPointView[] = [];
  let last: number | null = null;
  for (const [from, to, db] of words) {
    const change = clamp(Math.min(mostDb, Math.max(-mostDb, ((middle - db) * strength) / 100)));
    if (last === change) out.pop();
    else out.push({ tick: from, db: change });
    out.push({ tick: to, db: change });
    last = change;
  }
  return out;
}

type LevelCommand = Extract<Command, { type: "addLevelPoint" | "moveLevelPoint" | "deleteLevelPoint" | "clearLevel" | "evenLevel" }>;
const LEVEL_COMMANDS: readonly string[] = ["addLevelPoint", "moveLevelPoint", "deleteLevelPoint", "clearLevel", "evenLevel"];
const isLevel = (c: Command): c is LevelCommand => LEVEL_COMMANDS.includes(c.type);

/** What a command of the volume line does to `state`: the changes, or null for a command that is none of them. */
export function fakeLevelCommand(state: AppState, command: Command): Change[] | null {
  if (!isLevel(command)) return null;
  const next = structuredClone(state.song);
  const clip = audioClip(next, command.clip);
  if (!clip?.audio) return [];
  const audio = clip.audio;
  const length = clip.end - clip.start;
  let points = [...audio.level];
  let status: StatusMessage | null = null;
  switch (command.type) {
    case "addLevelPoint": {
      if (points.length === 0) points = [{ tick: 0, db: 0 }, { tick: length, db: 0 }];
      const tick = Math.min(length, Math.max(0, command.tick));
      points = [...points.filter((p) => p.tick !== tick), { tick, db: clamp(command.db) }].sort((a, b) => a.tick - b.tick);
      break;
    }
    case "moveLevelPoint": {
      const i = points.findIndex((p) => p.tick === command.from);
      if (i < 0) return [];
      const low = i > 0 ? points[i - 1]!.tick + 1 : 0;
      const high = i + 1 < points.length ? points[i + 1]!.tick - 1 : length;
      points[i] = { tick: Math.min(Math.max(low, command.tick), Math.max(low, high)), db: clamp(command.db) };
      break;
    }
    case "deleteLevelPoint":
      points = points.filter((p) => p.tick !== command.tick);
      break;
    case "clearLevel":
      points = [];
      break;
    case "evenLevel": {
      const words = fakeWords(clip);
      points = fakeEvenLine(words, command.ask.strength, command.ask.mostDb, command.ask.targetDb);
      status = words.length === 0 ? { id: "levelNoWords", clip: clip.name } : { id: "levelEvened", clip: clip.name, words: words.length };
      break;
    }
  }
  clip.audio = { ...audio, level: points };
  next.undoCount += 1;
  const changes: Change[] = [{ section: "song", value: next }];
  if (status) changes.push({ section: "status", value: { message: status } });
  return changes;
}
