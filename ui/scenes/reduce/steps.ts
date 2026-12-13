// One step for each reducer of the fake that answers some intents: what it is given, and its answer as an `Answer`.
// The tables of reduce/<feature>.ts name these steps; reduce/index.ts asks them in order.

import type { Change } from "../../src/bridge/types";
import { FAKE_AUDIO, FAKE_LANES, FAKE_TAKES, reduceAudio, reduceAutomation, reduceExport, reduceRound7 } from "../fake";
import { reduceAiHelp } from "../fakeAiHelp";
import { reduceAiPoint } from "../fakeAiPoint";
import { reduceArp, reduceLanguage, reduceMonoListen, reduceSpectrum } from "../fakeArpAndSettings";
import { reduceBounce } from "../fakeBounce";
import { reduceChords } from "../fakeChords";
import { reduceClash } from "../fakeClash";
import { reduceClipEdits } from "../fakeClipEdits";
import { reduceComp } from "../fakeComp";
import { reduceCompare } from "../fakeCompareBox";
import { reduceDrumPatterns } from "../fakeDrumPatterns";
import { reduceEarCopy } from "../fakeEarCopy";
import { reduceEq } from "../fakeEq";
import { reduceFolders } from "../fakeFolders";
import { reduceFreeze } from "../fakeFreeze";
import { reduceHarmony } from "../fakeHarmony";
import { reduceKeysIn } from "../fakeKeysIn";
import { reduceKnobs } from "../fakeKnobLearn";
import { fakeLevelCommand } from "../fakeLevel";
import { reduceLyrics } from "../fakeLyrics";
import { reduceMacros } from "../fakeMacros";
import { reduceMaterials } from "../fakeMaterials";
import { reduceMidiImport } from "../fakeMidiImport";
import { reduceMixListen, reduceMixSnapshots } from "../fakeMixSnapshots";
import { reduceMonitorEffects } from "../fakeMonitorEffects";
import { reduceMuteSets } from "../fakeMuteSets";
import { reduceNormalizeReverse } from "../fakeNormalizeReverse";
import { reduceOutside } from "../fakeOutside";
import { reduceP11 } from "../fakePluginFavorites";
import { reduceProposals } from "../fakeProposals";
import { reduceReference } from "../fakeReference";
import { reduceReplay } from "../fakeReplay";
import { reduceRetake } from "../fakeRetake";
import { reduceRouting } from "../fakeRouting";
import { reduceSampler } from "../fakeSampler";
import { reduceSectionLane } from "../fakeSectionLane";
import { reduceSections } from "../fakeSections";
import { reduceShortcuts } from "../fakeShortcuts";
import { reduceKey } from "../fakeSidechain";
import { reduceClips27, reducePack } from "../fakeSoundPack";
import { reduceStartupCommands } from "../fakeStartupCommands";
import { reduceTakeCompare } from "../fakeTakeCompare";
import { reduceTakeTable } from "../fakeTakeTable";
import { reduceTemplates } from "../fakeTemplates";
import { reduceTuner } from "../fakeTuner";
import { reduceUnadd } from "../fakeUnadd";
import { reduceUpdates } from "../fakeUpdates";
import { reduceVoice } from "../fakeVoice";
import { reduceVoiceTime } from "../fakeVoiceTime";
import { fakeWarpCommand } from "../fakeWarp";
import type { Answer, Sent } from "./index";

const listed = (changes: Change[] | null): Answer | null => (changes === null || changes === undefined ? null : { changes, row: null });

export function clipEdits(s: Sent): Answer | null {
  return reduceClipEdits(s.state, s.bands, s.command, FAKE_TAKES);
}

export function drumPatterns(s: Sent): Answer | null {
  return reduceDrumPatterns(s.state, s.command, FAKE_TAKES, s.nowUs());
}

export function sections(s: Sent): Answer | null {
  return reduceSections(s.state, s.command, FAKE_TAKES);
}

export function arp(s: Sent): Answer | null {
  return reduceArp(s.state, s.command);
}

export function muteSets(s: Sent): Answer | null {
  return reduceMuteSets(s.state, s.command);
}

export function lyrics(s: Sent): Answer | null {
  return reduceLyrics(s.state, s.command);
}

export function chords(s: Sent): Answer | null {
  return reduceChords(s.state, s.command);
}

export function knobLearn(s: Sent): Answer | null {
  return reduceKnobs(s.state, s.command);
}

export function sidechain(s: Sent): Answer | null {
  return reduceKey(s.state, s.command);
}

export function folders(s: Sent): Answer | null {
  return reduceFolders(s.state, s.command);
}

export function routing(s: Sent): Answer | null {
  return reduceRouting(s.state, s.command);
}

export function sampler(s: Sent): Answer | null {
  return reduceSampler(s.state, s.command);
}

export function outside(s: Sent): Answer | null {
  return reduceOutside(s.state, s.command);
}

export function harmony(s: Sent): Answer | null {
  return reduceHarmony(s.state, s.command);
}

export function mixSnapshots(s: Sent): Answer | null {
  return reduceMixSnapshots(s.state, s.command);
}

export function sectionLane(s: Sent): Answer | null {
  return reduceSectionLane(s.state, s.command);
}

export function takeCompare(s: Sent): Answer | null {
  return reduceTakeCompare(s.state, s.command, FAKE_TAKES);
}

export function replay(s: Sent): Answer | null {
  return reduceReplay(s.state, s.command, FAKE_TAKES);
}

export function proposals(s: Sent): Answer | null {
  return reduceProposals(s.state, s.command);
}

export function pack(s: Sent): Answer | null {
  return listed(reducePack(s.state, s.command));
}

export function pluginFavorites(s: Sent): Answer | null {
  return listed(reduceP11(s.state, s.command));
}

export function startupCommands(s: Sent): Answer | null {
  return listed(reduceStartupCommands(s.state, s.command));
}

export function templates(s: Sent): Answer | null {
  return listed(reduceTemplates(s.state, s.command));
}

export function macros(s: Sent): Answer | null {
  return listed(reduceMacros(s.state, s.command));
}

export function updates(s: Sent): Answer | null {
  return listed(reduceUpdates(s.state, s.command));
}

export function spectrum(s: Sent): Answer | null {
  return listed(reduceSpectrum(s.state, s.command));
}

export function tuner(s: Sent): Answer | null {
  return listed(reduceTuner(s.state, s.command));
}

export function unadd(s: Sent): Answer | null {
  return listed(reduceUnadd(s.state, s.command));
}

export function midiImport(s: Sent): Answer | null {
  return listed(reduceMidiImport(s.state, s.command));
}

export function materials(s: Sent): Answer | null {
  return listed(reduceMaterials(s.state, s.command));
}

export function shortcuts(s: Sent): Answer | null {
  return listed(reduceShortcuts(s.state, s.command));
}

export function keysIn(s: Sent): Answer | null {
  return listed(reduceKeysIn(s.state, s.command));
}

export function freeze(s: Sent): Answer | null {
  return listed(reduceFreeze(s.state, s.command));
}

export function compareBox(s: Sent): Answer | null {
  return listed(reduceCompare(s.state, s.command));
}

export function mixListen(s: Sent): Answer | null {
  return listed(reduceMixListen(s.state, s.command));
}

export function retake(s: Sent): Answer | null {
  return listed(reduceRetake(s.state, s.command));
}

export function takeTable(s: Sent): Answer | null {
  return listed(reduceTakeTable(s.state, s.command));
}

export function aiPoint(s: Sent): Answer | null {
  return listed(reduceAiPoint(s.state, s.command));
}

export function eq(s: Sent): Answer | null {
  return listed(reduceEq(s.state, s.command));
}

export function monoListen(s: Sent): Answer | null {
  return listed(reduceMonoListen(s.state, s.command));
}

export function reference(s: Sent): Answer | null {
  return listed(reduceReference(s.state, s.command));
}

export function earCopy(s: Sent): Answer | null {
  return listed(reduceEarCopy(s.state, s.command));
}

export function language(s: Sent): Answer | null {
  return listed(reduceLanguage(s.state, s.command));
}

export function monitorEffects(s: Sent): Answer | null {
  return listed(reduceMonitorEffects(s.state, s.command));
}

export function vocalClips(s: Sent): Answer | null {
  return listed(reduceClips27(s.state, s.command));
}

export function comp(s: Sent): Answer | null {
  return listed(reduceComp(s.state, s.command, FAKE_AUDIO));
}

export function voice(s: Sent): Answer | null {
  return listed(reduceVoice(s.state, s.command));
}

export function normalizeReverse(s: Sent): Answer | null {
  return listed(reduceNormalizeReverse(s.state, s.command, FAKE_AUDIO));
}

export function bounce(s: Sent): Answer | null {
  return listed(reduceBounce(s.state, s.command, FAKE_AUDIO, (from, to) => {
    const points = FAKE_LANES.get(from);
    if (points) FAKE_LANES.set(to, { ...points, id: to });
  }));
}

export function exportDialog(s: Sent): Answer | null {
  return listed(reduceExport(s.state, s.command));
}

export function warp(s: Sent): Answer | null {
  return listed(fakeWarpCommand(s.state, s.command));
}

export function voiceTime(s: Sent): Answer | null {
  return listed(reduceVoiceTime(s.state, s.command));
}

export function level(s: Sent): Answer | null {
  return listed(fakeLevelCommand(s.state, s.command));
}

export function audio(s: Sent): Answer | null {
  return listed(reduceAudio(s.state, s.command));
}

export function vocalAndAudioSettings(s: Sent): Answer | null {
  return listed(reduceRound7(s.state, s.command, s.vocalMemo));
}

export function automation(s: Sent): Answer | null {
  return listed(reduceAutomation(s.state, s.command, s.historyRows));
}

export function clash(s: Sent): Answer | null {
  return listed(reduceClash(s.state, s.command));
}

export function aiHelp(s: Sent): Answer | null {
  return listed(reduceAiHelp(s.state, s.command));
}
