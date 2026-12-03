// The fake's steps for the intents of `Command::Timeline` (crates/meloet-protocol/src/command/timeline.rs), each asked in this order.
// An intent not here, or that none of its steps answers, is answered by fake.ts's `reduce`.

import type { TimelineCommand } from "../../src/bridge/generated/TimelineCommand";
import type { Routes } from "./index";
import { chords, clipEdits, lyrics, sectionLane, sections } from "./steps";

export const timelineRoutes: Routes<TimelineCommand> = {
  selectTimeline: [lyrics, chords],
  deleteTimeline: [lyrics, chords],
  addMarker: [clipEdits],
  duplicateSection: [sections],
  deleteSection: [sections],
  insertSpace: [sections],
  addLyric: [lyrics],
  setLyric: [lyrics],
  moveLyric: [lyrics],
  pasteLyrics: [lyrics],
  addChord: [chords],
  setChord: [chords],
  moveChord: [chords],
  addKeyChange: [chords],
  setKeyChange: [chords],
  moveKeyChange: [chords],
  placeProgression: [clipEdits],
  setFollowChords: [chords],
  moveSection: [sectionLane],
  reorderSections: [sectionLane],
  setSectionColor: [sectionLane],
  jumpToSection: [sectionLane],
  hearSections: [sectionLane],
  endHearSections: [sectionLane],
};
