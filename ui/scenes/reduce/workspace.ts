// The fake's steps for the intents of `Command::Workspace` (crates/meloet-protocol/src/command/workspace.rs), each asked in this order.
// An intent not here, or that none of its steps answers, is answered by fake.ts's `reduce`.

import type { WorkspaceCommand } from "../../src/bridge/generated/WorkspaceCommand";
import type { Routes } from "./index";
import { chords, compareBox, eq, language, lyrics, midiImport, mixListen, monoListen, proposals, shortcuts, spectrum, tuner, unadd, updates, vocalAndAudioSettings } from "./steps";

export const workspaceRoutes: Routes<WorkspaceCommand> = {
  back: [proposals, unadd, midiImport, compareBox, mixListen, vocalAndAudioSettings],
  settingsSelectInput: [vocalAndAudioSettings],
  settingsSetBuffer: [vocalAndAudioSettings],
  settingsSetSampleRate: [vocalAndAudioSettings],
  settingsSetRecordFormat: [vocalAndAudioSettings],
  settingsSetManualLatency: [vocalAndAudioSettings],
  openLatencyMeasure: [vocalAndAudioSettings],
  startLatencyMeasure: [vocalAndAudioSettings],
  stopLatencyMeasure: [vocalAndAudioSettings],
  useMeasuredLatency: [vocalAndAudioSettings],
  closeLatencyMeasure: [vocalAndAudioSettings],
  setCheckUpdates: [updates],
  openReleasePage: [updates],
  dismissNewVersion: [updates],
  setSpectrum: [spectrum],
  setMonoListen: [monoListen],
  setLanguage: [language],
  setLyricsLane: [lyrics],
  setLyricsBig: [lyrics],
  setTuner: [tuner],
  setChordsLane: [chords],
  setShortcut: [shortcuts],
  resetShortcuts: [shortcuts],
  setEqSpectrum: [eq],
};
