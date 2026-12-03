// The fake's steps for the intents of `Command::Tracks` (crates/meloet-protocol/src/command/tracks.rs), each asked in this order.
// An intent not here, or that none of its steps answers, is answered by fake.ts's `reduce`.

import type { TracksCommand } from "../../src/bridge/generated/TracksCommand";
import type { Routes } from "./index";
import { audio, folders, freeze, monitorEffects, templates, vocalAndAudioSettings } from "./steps";

export const tracksRoutes: Routes<TracksCommand> = {
  selectTrack: [vocalAndAudioSettings],
  removeMissing: [audio],
  addVocalTrack: [vocalAndAudioSettings],
  setVocalInput: [vocalAndAudioSettings],
  toggleVocalArm: [vocalAndAudioSettings],
  toggleMonitor: [vocalAndAudioSettings],
  setMonitorEffects: [monitorEffects],
  groupTracks: [folders],
  ungroupFolder: [folders],
  placeTrack: [folders],
  renameFolder: [folders],
  foldFolder: [folders],
  toggleFolderMute: [folders],
  toggleFolderSolo: [folders],
  setFrozen: [freeze],
  endStandIn: [freeze],
  keepTemplate: [templates],
  addTrackFromTemplate: [templates],
  putEffectChain: [templates],
  deleteTemplate: [templates],
};
