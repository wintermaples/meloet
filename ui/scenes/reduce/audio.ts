// The fake's steps for the intents of `Command::Audio` (crates/meloet-protocol/src/command/audio.rs), each asked in this order.
// An intent not here, or that none of its steps answers, is answered by fake.ts's `reduce`.

import type { AudioCommand } from "../../src/bridge/generated/AudioCommand";
import type { Routes } from "./index";
import { audio, bounce, comp, harmony, level, normalizeReverse, retake, vocalClips, voice, voiceTime, warp } from "./steps";

export const audioRoutes: Routes<AudioCommand> = {
  setClipField: [audio],
  importAudio: [audio],
  dropAudio: [audio],
  findAudio: [audio],
  setClipStretch: [audio],
  findSourceTempo: [audio],
  shiftClipGains: [vocalClips],
  setClipGains: [vocalClips],
  setClipsStretch: [vocalClips],
  normalizeClips: [normalizeReverse],
  reverseClips: [normalizeReverse],
  bounceToAudio: [bounce],
  bounceTrack: [bounce],
  cancelBounce: [bounce],
  setComp: [comp],
  clearComp: [comp],
  fixPitch: [voice],
  setPitchMethod: [voice],
  showWarp: [warp],
  moveWarpMarker: [warp],
  snapOnsets: [warp],
  clearWarp: [warp],
  moveVoiceBlobs: [voiceTime],
  snapVoiceBlobs: [voiceTime],
  alignVoiceBlobs: [voiceTime],
  setVoiceLead: [voiceTime],
  addLevelPoint: [level],
  moveLevelPoint: [level],
  deleteLevelPoint: [level],
  clearLevel: [level],
  evenLevel: [level],
  makeHarmony: [harmony],
  setSingGuide: [retake],
  openRetakeList: [retake],
  closeRetakeList: [retake],
  retakeLine: [retake],
};
