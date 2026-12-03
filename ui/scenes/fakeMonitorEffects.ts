// The fake's part of 「効果 ▾」 of a vocal track, as Rust takes it. Not a step: the song keeps the values (and has
// changes to save then). A drag (commit: false) changes only the sound, which the fake has none of.
import type { FakeState } from "./fake";
import { MONITOR_BRIGHTNESS_MAX_DB, MONITOR_REVERB_MAX } from "../src/bridge/types";
import type { Change, Command, MonitorEffects } from "../src/bridge/types";

/** What a vocal track starts with. */
export const FAKE_MONITOR_FX_OFF: MonitorEffects = { reverb: 0, brightnessDb: 0 };

/** Nothing for a keys track or a vocal track whose 「モニター」 is off. `null`: not this command. */
export function reduceMonitorEffects(state: FakeState, command: Command): Change[] | null {
  if (command.type !== "setMonitorEffects") return null;
  const index = state.song.tracks.findIndex((t) => t.id === command.track);
  const track = state.song.tracks[index];
  if (!command.commit || !track || track.kind.kind !== "vocal" || !track.kind.monitor) return [];
  const max = MONITOR_BRIGHTNESS_MAX_DB;
  const effects: MonitorEffects = {
    reverb: Math.min(MONITOR_REVERB_MAX, Math.max(0, Math.round(command.effects.reverb))),
    brightnessDb: Math.round(Math.min(max, Math.max(-max, command.effects.brightnessDb)) * 10) / 10 || 0,
  };
  const was = track.monitorEffects ?? FAKE_MONITOR_FX_OFF;
  if (was.reverb === effects.reverb && was.brightnessDb === effects.brightnessDb) return [];
  const song = { ...state.song, tracks: [...state.song.tracks] };
  song.tracks[index] = { ...track, monitorEffects: effects };
  song.file = "changed";
  return [{ section: "song", value: song }];
}
