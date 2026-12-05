// What the status line says for a message (core's, or one the screen makes): its text parts. The text does not depend on
// where the status line sits. `statusTexts` makes the texts that read the state; the other helpers read nothing of it.

import {
  EXPORT_PICTURE_MAX_BYTES,
  paramTable,
  type AppState,
  type Band,
  type Command,
  type EffectName,
  type InsertRef,
  type ParamEnd,
  type ParamRef,
  type NoteSelection,
  type PluginSlotRef,
  type StatusMessage,
  type TrackRef,
  type ValueField,
  type VocalRef,
} from "../../bridge";
import type { Platform } from "../../commands/chords";
import { current } from "../../state/app.svelte";
import { exportShown } from "../../state/exportShown.svelte";
import { BRACKET_CLOSE, BRACKET_OPEN, LIST_COMMA, SENTENCE_END, SENTENCE_JOIN, STATUS_JOIN, t, textLanguage, type TextKey } from "../../text";
import { gridText, msText, noteLengthText, pitchClassName, rangeText, scaleName, signedDb, tempoText, textParts, type TextPart } from "../../model/format";
import { knobTieText, laneNameText, stepNameText, stepWhatText } from "../history";
import { stripName } from "../../model/mix";
import { freqText } from "../../model/eq";
import { paramName, valueText } from "../../model/params";
import { EFFECT_PARAMS, GROOVES_MAX, MAX_RETURNS, PRESETS_PER_EFFECT } from "../../bridge/types";
import { keyCountsText, selectedKeysFull, type Drums } from "../../model/drums";
import { soundNameText } from "../../model/sounds";
import { sfzSaid } from "../../model/sfz";
import { indexesOf } from "../../model/notes";
import { shown as shownNotes } from "../../state/shown.svelte";
import { mapOf, meterAtOf } from "../../time/bars";
import { positionText } from "../../time/position";
import { namedKeyboard } from "../../model/keyboardName";
import { keyboardTroubleSentence } from "../../model/keyboardTrouble";

export interface Shown {
  parts: TextPart[];
  /** Slots whose values are shown in gray.10. */
  strong: string[];
  button: { label: string; command: Command } | null;
  /** A second button after `button`. */
  also?: { label: string; command: Command };
  /** Words in the text that get a term tip. */
  term?: string;
  /** The whole text, when the text itself is shortened with 「…」 (the names of 5 or more selected keys). */
  whole?: string;
}

const RECOVERY_TERM = "なおすためのファイル";
const WINDOWS_SOUND_SYSTEM = "WASAPI";

const BAND_NAMES: Record<Band, TextKey> = {
  pianoRoll: "band.pianoRoll",
  mixer: "band.mixer",
  history: "band.history",
  shelf: "band.shelf",
  params: "band.params",
};

/** The field name and range for a value typed in a number field. */
// For fields whose range depends on the clip (position, length), the range text comes with the message (`range`).
const VALUE_FIELDS: Record<ValueField, [TextKey, TextKey | null]> = {
  tempo: ["value.tempo", "value.tempoRange"],
  meterNum: ["value.meterNum", "value.meterNumRange"],
  meterDen: ["value.meterDen", "value.meterDenRange"],
  velocity: ["value.velocity", "value.velocityRange"],
  position: ["note.position", null],
  key: ["note.key", null],
  length: ["note.length", null],
  playPosition: ["note.position", null],
  bar: ["value.bar", null],
  beat: ["value.beat", null],
  tick: ["value.tick", null],
  controlValue: ["ccList.value", null],
  percent: ["value.percent", "value.percentRange"],
  amount: ["value.amount", "value.amountRange"],
  bars: ["value.bar", null],
  strum: ["value.strum", "value.strumRange"],
  jitter: ["value.jitter", "value.jitterRange"],
};

export const track = (r: TrackRef) => t("track.label", { number: r.number, name: r.name });

const effectName = (e: EffectName) => (e.kind === "builtin" ? t(`effect.${e.effect}`) : e.name);

/** A name given by the plugin gets a space before the following 「は」 or 「の」 (「Surge XT の」). */
const spaced = (name: string) => (textLanguage() === "en" ? name : `${name} `);
const MINUS = "−";
const plainNumber = (n: number) => String(n).replace("-", MINUS);
const mb = (bytes: number) => Math.round(bytes / 1_000_000);

/** The parameter name for the typed-value text (built-in ones from the table, plugins from the shown table). */
function typedParamName(p: ParamRef): string {
  if (p.kind === "builtin") return paramName(p.effect, p.param);
  try {
    const book = paramTable();
    const row = book.table()?.table === p.table ? book.row(p.param) : undefined;
    return row ? spaced(row.name) : "";
  } catch {
    return "";
  }
}

/** The value before typing. Built-in effects send a raw number ("-24"), so it is written with the same unit and digits as the row value. For plugins, the text as received. */
function keptText(p: ParamRef, kept: string): string {
  if (p.kind !== "builtin") return kept;
  const spec = EFFECT_PARAMS[p.effect][p.param];
  const n = Number(kept.replace("−", "-"));
  return spec && kept.trim() !== "" && Number.isFinite(n) ? valueText(p.effect, spec, n) : kept;
}

/** The 3 parts of 「レシオは 1〜20 なので、20.0 : 1 にしました。」. */
function clampedParts(to: ParamEnd): { param: string; range: string; value: string } {
  if (to.kind === "plugin") return { param: spaced(to.name), range: to.range, value: to.value };
  const spec = EFFECT_PARAMS[to.effect][to.param];
  if (!spec) return { param: "", range: "", value: "" };
  return { param: paramName(to.effect, to.param), range: rangeText(plainNumber(spec.min), plainNumber(spec.max)), value: valueText(to.effect, spec, to.value) };
}

/** 「あと {beats} 拍」 during the count-in. The clicks left from the telemetry if it reports a count-in. */
function beatsLeft(fallback: number): number {
  const p = current.telemetry?.position;
  return p?.state === "countIn" ? p.countInBeatsLeft : fallback;
}

/** 「1 つは SF2 ではないので、足していません。」 (when some of the dropped files were not added). */
const skippedParts = (skipped: number): TextPart[] => (skipped > 0 ? textParts("sf2.skipped", { count: skipped }) : []);

/** Joins parts of the text with 「 ・ 」 (spec 6 "Left of the status line while stopped"). */
export function joined(...pieces: TextPart[][]): TextPart[] {
  return pieces.filter((p) => p.length > 0).flatMap((p, i) => (i === 0 ? p : [{ text: STATUS_JOIN, hole: null }, ...p]));
}

/** A sentence that follows another one directly. */
const gapBefore = (parts: TextPart[]): TextPart[] => (parts.length > 0 && SENTENCE_JOIN ? [{ text: SENTENCE_JOIN, hole: null }, ...parts] : parts);

/** Recording with 「重ねる」 (mock P10-Overdub); the loop part only in a loop. */
export function overdubParts(who: TrackRef, clip: string, loop: { from: number; to: number; lap: number } | null): TextPart[] {
  return joined(
    textParts("msg.overdubRecording", { track: track(who), clip }),
    loop ? textParts("msg.overdubLap", loop) : [],
    textParts("msg.overdubKept", { clip }),
  );
}

/** When lanes were removed too, 「（そのパラメータの帯 2 本も消えました）」 goes before the first 「。」 of the text (spec 3 92-19, spec 6). */
function withLanes(shown: Shown, lanesRemoved: number): Shown {
  if (lanesRemoved <= 0) return shown;
  const gone = textParts("msg.lanesAlsoGone", { count: lanesRemoved });
  const at = shown.parts.findIndex((p) => p.hole === null && p.text.includes(SENTENCE_END));
  if (at < 0) return { ...shown, parts: [...shown.parts, ...gone] };
  const part = shown.parts[at]!;
  const cut = part.text.indexOf(SENTENCE_END);
  const parts = [
    ...shown.parts.slice(0, at),
    { text: part.text.slice(0, cut), hole: null },
    ...gone,
    { text: part.text.slice(cut), hole: null },
    ...shown.parts.slice(at + 1),
  ].filter((p) => p.text !== "");
  return { ...shown, parts };
}

/**
 * The monitor piece is the only piece of these texts that lies between two joints with no hole in it. The mark is split
 * without its spaces, as Japanese writes 「）・ 」 after a bracket.
 */
function withoutMonitorPiece(text: string): string {
  const pieces = text.split(STATUS_JOIN.trim());
  return pieces.length < 3 ? text : [pieces[0], ...pieces.slice(2)].join(STATUS_JOIN.trim());
}

/**
 * What the texts read of the status line. Each is read when a text is made, at the same point as before: pass getters
 * for the ones that change.
 */
export interface StatusTextInputs {
  readonly app: AppState;
  /** The piano roll shows drum rows (selected notes as drum piece names). */
  readonly rollDrums: Drums;
  /** The pass going on overdubs a clip: that clip's name. */
  readonly overdubName: string | null;
  readonly platform: Platform;
}

/** `shown`: a message → what the status line shows (null: nothing). `slotName`: where a plugin is. */
export function statusTexts(ctx: StatusTextInputs) {
  const modKey = (letter: string) => `${ctx.platform === "mac" ? t("key.cmd") : t("key.ctrl")} ${letter}`;
  /** Core names the sound system it plays through (`meloet_devices::SOUND_SYSTEM`); WASAPI is Windows'. */
  const windowsAudio = () => ctx.app.audio.system === WINDOWS_SOUND_SYSTEM;

  /** The name of where the plugin is (its track for an instrument, its strip for an insert). */
  const slotName = (s: PluginSlotRef): string =>
    stripName(ctx.app.song, s.kind === "instrument" ? { kind: "track", id: s.track } : s.insert.strip, ctx.app.library);

  const insertStrip = (i: InsertRef) => stripName(ctx.app.song, i.strip, ctx.app.library);
  /** 「2 ベース の コンプレッサー 」 (with a space at the end). */
  const insertTarget = (i: InsertRef, e: EffectName) => t("status.insertTarget", { strip: insertStrip(i), effect: effectName(e) });
  /** The 「（名前）」 of the window texts in spec 6: the place and the plugin name, with a space at the end. Only the name for a plugin being tried in the shelf (spec 7 A-17). */
  const windowName = (name: string, slot: PluginSlotRef | null) => spaced(slot ? t("status.windowPlace", { strip: slotName(slot), name }) : name);

  /**
   * 「選択 3 ノート ・ D4 E4 F4 ・ クオンタイズ済み（もとの位置へ戻せます）」 (the scene pianoRoll). Repeated names are grouped as 「スネア ×2」 (spec 3 85).
   * With 5 or more names, 「…」 after 4.
   */
  /** The time signature at the first selected note of the shown take, the one the note panel counts lengths in (the song start's when none). */
  function selectedMeter(): { num: number; den: number } {
    const map = mapOf(ctx.app.timeline);
    const take = shownNotes.take;
    const clip = shownNotes.takeClip;
    if (!take || !clip) return meterAtOf(map, 0);
    let first = Infinity;
    for (const r of shownNotes.marks?.selectedNotes ?? []) for (let i = r.start; i < Math.min(r.end, take.starts.length); i++) first = Math.min(first, take.starts[i]!);
    return meterAtOf(map, first === Infinity ? 0 : clip.start + clip.takeOffset + first);
  }

  /** With `allKeys` (every name), the sentence without 「…」. */
  function notesParts(n: NoteSelection, allKeys?: string): TextPart[] {
    const values = { count: n.count, keys: allKeys ?? keyCountsText(n.names.slice(0, 4), ctx.rollDrums) };
    return joined(
      textParts(n.names.length > 4 && allKeys === undefined ? "status.notesSelectedMore" : "status.notesSelected", values),
      n.quantized ? textParts("status.notesQuantized", {}) : [],
    );
  }

  /**
   * The text while recording vocals (spec 6 "Recording vocals", "Recording 2 or more vocal tracks", "Recording keyboard and vocals"). The leading 「● 録音中 ・ 」 is said by the tag on the left, so it is left out of the text.
   * 「モニター オン ・ 」 is left out when monitoring is off. For keyboard plus 2 or more vocals, the vocals are listed as 「6 歌（入口 1）、7 歌 2」 (a form not in the spec).
   */
  function recordingVocalsParts(keys: TrackRef | null, vocals: VocalRef[], monitor: boolean): TextPart[] {
    const short = (v: VocalRef) => t(`vocal.inputShort.${v.input}`);
    const last = vocals.at(-1);
    if (!last) return keys ? textParts("msg.recording", { track: track(keys), take: ctx.app.transport.recording?.take ?? 1 }) : [];
    const inBrackets = (v: VocalRef) => `${track(v.track)}${BRACKET_OPEN}${short(v)}${BRACKET_CLOSE}`;
    const lead = vocals.slice(0, -1).map(inBrackets);
    const vocal = [...lead, track(last.track)].join(LIST_COMMA);
    const values = { stopKey: t("key.playStop"), input: short(last) };
    const parts = keys
      ? textParts("msg.recordingKeysAndVocal", { ...values, keys: track(keys), vocal })
      : vocals.length > 1
        ? textParts("msg.recordingVocals", { stopKey: values.stopKey, vocals: vocals.map(inBrackets).join(LIST_COMMA) })
        : textParts("msg.recordingVocal", { ...values, track: vocal });
    const badge = `${t("status.recording")}${STATUS_JOIN}`;
    return parts
      .map((p, i) => {
        if (p.hole !== null) return p;
        let text = i === 0 && p.text.startsWith(badge) ? p.text.slice(badge.length) : p.text;
        if (!monitor) text = withoutMonitorPiece(text);
        return { ...p, text };
      })
      .filter((p) => p.text !== "");
  }

  function shown(m: StatusMessage | null): Shown | null {
    const plain = (key: TextKey, values: Record<string, string | number> = {}): Shown => ({
      parts: textParts(key, values),
      strong: [],
      button: null,
    });
    const settings = (advanced: boolean, label: string) => ({ label, command: { type: "openSettings", advanced } as Command });
    const place = (bar: number, beat: number) => (beat === 1 ? t("timeline.placeBar", { bar }) : t("timeline.placeBeat", { bar, beat }));
    // The point at the start of the song is not called a 「変更」 (spec 3 92-2).
    const tempoSelected = (bar: number, beat: number, bpm: number) =>
      bar === 1 && beat === 1
        ? plain("msg.headTempoSelected", { tempo: tempoText(bpm) })
        : plain("msg.tempoPointSelected", { place: place(bar, beat), tempo: tempoText(bpm) });
    const placeOrHead = (bar: number, beat: number) => (bar === 1 && beat === 1 ? t("timeline.placeHead") : place(bar, beat));
    switch (m?.id) {
      case "undone":
      case "redone": {
        const name = stepNameText(m.name);
        const what = stepWhatText(m.name, m.what, ctx.app);
        const redoKey = modKey(`${t("key.shift")} ${t("key.undo")}`);
        if (m.id === "undone") return what === null ? plain("msg.undoneBare", { name, redoKey }) : plain("msg.undone", { name, what, redoKey });
        return what === null ? plain("msg.redoneBare", { name }) : plain("msg.redone", { name, what });
      }
      case "historyJumped":
        return plain(m.forward ? "msg.historyJumpedForward" : "msg.historyJumped", { index: m.index, name: stepNameText(m.name), steps: m.steps });
      case "nothingToUndo":
        return plain("msg.nothingToUndo");
      case "nothingToRedo":
        return plain("msg.nothingToRedo");
      case "automationWriting":
        return plain("msg.automationWriting", { track: track(m.track), target: laneNameText(m.target) });
      case "automationRested":
        return plain("msg.automationRested", { track: track(m.track), target: laneNameText(m.target) });
      case "automationRestored":
        return plain("msg.automationRestored", { track: track(m.track), target: laneNameText(m.target) });
      // The master's lane, in the sentences of a track's with 「マスター」 for the track.
      case "masterAutomationWriting":
        return plain("msg.automationWriting", { track: t("mixer.master"), target: t("lane.volume") });
      case "masterAutomationRested":
        return plain("msg.automationRested", { track: t("mixer.master"), target: t("lane.volume") });
      case "masterAutomationRestored":
        return plain("msg.automationRestored", { track: t("mixer.master"), target: t("lane.volume") });
      case "fadeOutNoClips":
        return plain("msg.fadeOutNoClips");
      case "automationMoving": {
        const names = [...m.tracks.map(track), ...(m.master ? [t("mixer.master")] : [])];
        const tracks = names.length < 2 ? (names[0] ?? "") : t("status.shelfGroupsLast", { first: names.slice(0, -1).join(LIST_COMMA), last: names.at(-1)! });
        return plain("msg.automationMoving", { tracks });
      }
      case "tempoRampSelected": {
        if (m.toTempoBpm === m.tempoBpm) return tempoSelected(m.bar, m.beat, m.tempoBpm);
        const ramp = {
          tempo: tempoText(m.tempoBpm),
          toPlace: place(m.toBar, m.toBeat),
          toTempo: tempoText(m.toTempoBpm),
          direction: t(m.toTempoBpm > m.tempoBpm ? "timeline.rampFaster" : "timeline.rampSlower"),
        };
        if (m.bar === 1 && m.beat === 1) return plain("msg.headTempoRampSelected", ramp);
        return plain("msg.tempoRampSelected", { ...ramp, place: place(m.bar, m.beat) });
      }
      case "tempoPointSelected":
        return tempoSelected(m.bar, m.beat, m.tempoBpm);
      case "meterChangeSelected": {
        const signature = `${m.meterNum}/${m.meterDen}`;
        return m.bar === 1 ? plain("msg.headMeterSelected", { signature }) : plain("msg.meterChangeSelected", { place: place(m.bar, 1), signature });
      }
      case "markerAdded":
        return plain("msg.markerAdded", { name: m.name });
      case "tempoPointSet":
        return plain("msg.tempoPointSet", { place: placeOrHead(m.bar, m.beat), tempo: tempoText(m.tempoBpm) });
      case "meterChangeSet":
        return plain("msg.meterChangeSet", { place: placeOrHead(m.bar, 1), signature: `${m.meterNum}/${m.meterDen}` });
      case "searchingKeyboard":
        return plain("status.searchingKeyboard");
      case "keyboardTrouble": {
        const { key, values } = keyboardTroubleSentence(m.trouble);
        return plain(key, values);
      }
      case "keyboardFound":
        return plain("msg.keyboardFound", { keyboard: namedKeyboard(m.keyboard) });
      case "keyboardLost":
        return plain("msg.keyboardLost", { keyboard: m.keyboard });
      case "keyboardInputStopped":
        return plain("msg.keyboardInputStopped");
      case "audioSystemStopped":
        return plain(windowsAudio() ? "msg.audioSystemStoppedWindows" : "msg.audioSystemStopped");
      case "recordingStoppedAudioSystem":
        return plain(windowsAudio() ? "msg.recordingStoppedAudioSystemWindows" : "msg.recordingStoppedAudioSystem", { take: m.take });
      case "recordingStoppedOutputMissing":
        return {
          ...plain("msg.recordingStoppedOutputMissing", { output: m.output, take: m.take }),
          button: settings(false, t("button.openAudioSettings")),
        };
      case "outputNotPlugged":
        return { ...plain("msg.outputNotPlugged", { output: m.output }), button: settings(false, t("button.openAudioSettings")) };
      case "outputMissing":
        return { ...plain("msg.outputLost", { output: m.output }), button: settings(false, t("button.openAudioSettings")) };
      case "bufferFixed":
        return {
          parts: textParts("msg.bufferFixedStatus", {
            actual: m.actual,
            requested: m.requested,
            latencyMs: msText(m.latencyMs),
            latencyMsAtRequested: msText(m.latencyMsAtRequested),
          }),
          strong: ["actual", "latencyMs"],
          button: settings(true, t("button.details")),
        };
      case "settingsOpen":
        return plain("status.settingsOpen");
      case "scanStoppedOpen":
        return plain("status.dialogOpen", { dialog: t("plugin.stoppedTitle") });
      case "pluginsFound":
        return plain("plugin.newFound", { count: m.count });
      case "scanFinished":
        return m.stopped === 0
          ? plain("msg.scanDoneNone", { added: m.added })
          : {
              ...plain("msg.scanDone", { added: m.added, stopped: m.stopped }),
              button: { label: t("button.showStopped", { count: m.stopped }), command: { type: "openScanStopped" } },
            };
      case "scanRetryAdded":
        return plain("plugin.retryOk", { name: m.name });
      case "scanRetryStopped":
        return plain("plugin.retryStopped", { name: m.name });
      case "pluginStopped":
        return plain("msg.pluginStopped", { name: spaced(m.name), track: slotName(m.slot) });
      case "scaleDoesNotFit":
        return plain("msg.scaleKept", { requested: m.requested, kept: m.kept });
      case "scaleWindowGrown":
        return plain("msg.scaleWindowGrown", { scale: m.scale });
      case "scaleLoweredForScreen":
        return plain("msg.scaleLowered", { from: m.from, to: m.to });
      case "bandFoldedWindowLow":
        return plain("msg.bandFoldedWindowLow", { band: t(BAND_NAMES[m.band]) });
      case "bandFoldedToOpen":
        return plain("msg.bandFoldedToOpen", { opened: t(BAND_NAMES[m.opened]), folded: t(BAND_NAMES[m.folded]) });
      case "bandFoldedThird":
        return plain("msg.bandFoldedThird", { opened: t(BAND_NAMES[m.opened]), folded: t(BAND_NAMES[m.folded]) });
      case "bandFoldedScale":
        return plain("msg.bandFoldedScale", { scale: m.scale, band: t(BAND_NAMES[m.band]) });
      case "valueRejected": {
        if (m.field === "playPosition" || m.field === "position") return plain("msg.playPositionRejected", { kept: m.kept });
        const [field] = VALUE_FIELDS[m.field];
        if (m.field === "key") return plain("msg.keyRejected", { field: t(field), range: m.range ?? "", kept: m.kept });
        return plain("msg.valueRejected", { field: t(field), kept: m.kept });
      }
      case "valueClamped": {
        if (m.field === "bar") return plain("msg.valueClampedBar", { value: m.value });
        const [field, range] = VALUE_FIELDS[m.field];
        return plain("msg.valueClamped", { field: t(field), range: m.range ?? (range ? t(range) : ""), value: m.value });
      }
      case "velocityMatched":
        return plain("msg.velocityMatched", { count: m.count, value: m.value });
      case "lengthMatched":
        return plain("msg.lengthMatched", { count: m.count, value: noteLengthText(m.value, selectedMeter()) });
      case "velocityScaled":
        return plain("msg.velocityScaled", { count: m.count, percent: m.percent });
      case "velocityRamped":
        return plain("msg.velocityRamped", { count: m.count, from: m.from, to: m.to });
      case "velocityRandomized":
        return plain("msg.velocityRandomized", { count: m.count, amount: m.amount });
      case "notesLegato":
        return plain("msg.notesLegato", { count: m.count });
      case "clipsNotMoved":
        return plain("msg.clipsNotMoved");
      case "clipsNotPasted":
        return plain("msg.clipsNotPasted");
      case "clipsNotDuplicated":
        return plain("msg.clipsNotDuplicated");
      case "notesNotWritten":
        return plain("msg.notesNotWritten");
      case "patternNeedsFourFour":
        return plain("msg.patternNeedsFourFour");
      case "patternKeysMissing":
        return plain("msg.patternKeysMissing", { count: m.count });
      case "knobLearning":
        return plain("msg.knobLearning");
      case "knobTied":
        return plain("msg.knobTied", { tie: knobTieText(m.tie, ctx.app) });
      case "notesNotResized":
        return plain("msg.notesNotResized");
      case "outputChosen":
        return m.track
          ? plain("status.outputChosen", { output: m.output, track: track(m.track) })
          : plain("status.outputChosenOnly", { output: m.output });
      case "newSong": {
        const values = { tempo: tempoText(m.tempoBpm), signature: `${m.meterNum}/${m.meterDen}` };
        return m.track ? plain("status.newSong", { ...values, track: track(m.track) }) : plain("status.newSongOnly", values);
      }
      case "countingIn":
        return plain("msg.countingInRest", { beats: beatsLeft(m.beats) });
      case "recording":
        if (ctx.overdubName !== null) return { parts: overdubParts(m.track, ctx.overdubName, null), strong: [], button: null };
        return plain("msg.recording", { track: track(m.track), take: m.take });
      case "loopRecording":
        if (ctx.overdubName !== null) return { parts: overdubParts(m.track, ctx.overdubName, { from: m.fromBar, to: m.toBar, lap: m.lap }), strong: [], button: null };
        return plain("msg.loopRecording", { track: track(m.track), from: m.fromBar, to: m.toBar, lap: m.lap });
      case "takeSwitched":
        return plain("msg.takeSwitched", { track: track(m.track), clip: m.clip, take: m.take, takes: m.takes });
      case "noArmedTrack":
        return plain("msg.noArmedTrack");
      case "armMoved":
        return plain("status.armMoved", { recordKey: t("key.record"), track: track(m.track) });
      case "trackAdded":
        return plain("msg.trackAdded", { track: track(m.track) });
      case "trackDeleted":
        return plain("msg.trackDeleted", { track: track(m.track), undoKey: modKey(t("key.undo")) });
      case "tooManyTracks":
        return plain("msg.tooManyTracks");
      case "nothingToKeep":
        return plain("msg.nothingToKeep");
      case "songTooLong":
        return plain("msg.songTooLong");
      // And that the keys do not sound while the input method is on.
      case "typedKeysOn":
        return { parts: joined(textParts("msg.typedKeysOn", {}), textParts("msg.typedKeysIme", {})), strong: [], button: null };
      case "monoListening":
        return plain("msg.monoListening");
      case "referenceMatched":
        return m.gainDb === null ? plain("msg.referenceUnmatched") : plain("msg.referenceMatched", { gain: signedDb(m.gainDb) });
      case "referenceMissing":
        return plain("msg.referenceMissing");
      case "referenceUnreadable":
        return plain("msg.referenceUnreadable", { file: m.file });
      case "instrumentReplaced":
        return withLanes(
          plain("msg.instrumentReplaced", {
            track: track(m.track),
            instrument: t(`instrument.${m.instrument}`),
            undoKey: modKey(t("key.undo")),
          }),
          m.lanesRemoved,
        );
      case "auditionNewTrack":
        return plain("status.auditionNewTrack", { instrument: t(`instrument.${m.instrument}`), key: t("key.enter") });
      case "auditionReplace":
        return plain("status.auditionReplace", {
          instrument: t(`instrument.${m.instrument}`),
          track: track(m.track),
          current: t(`instrument.${m.current}`),
          key: t("key.enter"),
        });
      case "samplePlaying":
        return plain("msg.samplePlaying", { name: t(`instrument.${m.instrument}`) });
      case "instrumentLoading":
        return plain("msg.auditionLoading", { name: t(`instrument.${m.instrument}`) });
      case "auditionNewTrackSound":
        return plain("status.auditionNewTrack", { instrument: soundNameText(m.sound), key: t("key.enter") });
      case "auditionReplaceSound":
        return plain("status.auditionReplace", {
          instrument: soundNameText(m.sound),
          track: track(m.track),
          current: soundNameText(m.current),
          key: t("key.enter"),
        });
      case "samplePlayingSound":
        return plain("msg.samplePlaying", { name: soundNameText(m.sound) });
      case "instrumentReplacedSound":
        return withLanes(
          plain("msg.instrumentReplaced", { track: track(m.track), instrument: soundNameText(m.sound), undoKey: modKey(t("key.undo")) }),
          m.lanesRemoved,
        );
      case "soundLoading":
        return plain("msg.auditionLoading", { name: soundNameText(m.sound) });
      case "pluginLoading":
        return { parts: joined(textParts("plugin.loading", { name: m.name }), textParts("status.cancelKey", { key: t("key.esc") })), strong: [], button: null };
      case "sf2Dragging":
        return plain("sf2.dragging");
      case "notSf2Dragging":
        return plain("sf2.notSf2Dragging");
      // 「音色 128 ・ ドラムのキット 9」 does not end with 「。」, so it is joined to the not-added text with 「 ・ 」 (spec 7 A-19).
      case "sf2Added":
        return { parts: joined(textParts("sf2.added", { file: m.file, count: m.presets, kits: m.kits }), skippedParts(m.skipped)), strong: [], button: null };
      case "sf2AddedMany":
        return {
          parts: [...textParts("sf2.addedMany", { count: m.added, file: m.first, others: m.added - 1 }), ...gapBefore(skippedParts(m.skipped))],
          strong: [],
          button: null,
        };
      case "pluginMissing":
        return plain("plugin.missingSong", { name: m.name, count: m.tracks });
      case "pluginUnreadable":
        return plain("plugin.unreadableSong", { name: m.name, count: m.tracks });
      case "instrumentPluginRemoved":
        return plain("plugin.instrumentRemoved", { track: track(m.track), undoKey: modKey(t("key.undo")) });
      case "sf2Unreadable":
        return plain("sf2.unreadable", { file: m.file });
      case "kontaktInstrument":
        return plain("sf2.kontakt");
      case "sf2Missing":
        return plain("sf2.missing", { file: m.file, count: m.tracks });
      case "soundsMissing":
        return plain("msg.soundsMissingSong", { count: m.tracks });
      case "undoPending":
        return plain("msg.undoPending", { count: m.count });
      case "recovered":
        return { ...plain("status.recovered"), term: RECOVERY_TERM };
      case "recoveryDiscarded":
        return plain("msg.recoveryDiscarded", { undoKey: modKey(t("key.undo")) });
      case "recoveryUnreadable":
        return {
          ...plain("status.recoveryUnreadable", {
            opened: t(m.savedSong ? "status.recoveryOpenedSaved" : "status.recoveryOpenedNew"),
          }),
          term: RECOVERY_TERM,
        };
      case "quantized": {
        // 「もとの位置へ戻す」 acts on the selected notes (the quantized notes are selected; all of them if none).
        const take = ctx.app.pianoRoll.take;
        return {
          ...plain("msg.quantized", { grid: gridText(m.division, m.triplet), strength: m.strength, count: m.count }),
          button:
            take === null
              ? null
              : { label: t("button.restorePosition"), command: { type: "unquantize", take, notes: indexesOf(ctx.app.pianoRoll.selectedNotes) } },
        };
      }
      case "outOfScale":
        return plain("msg.outOfScale", { key: pitchClassName(m.key), scale: scaleName(m.root, m.mode) });
      case "paramSelected": {
        const loop = m.loopBars;
        // A return has the effect in its name, so 「A リバーブの「…」」; tracks and the master are 「2 ベース ・ コンプレッサーの「…」」 (spec 3 86-10).
        const selected =
          m.insert.strip.kind === "return"
            ? textParts("status.paramSelected", { strip: insertStrip(m.insert), param: paramName(m.effect, m.param) })
            : textParts("status.paramSelectedInsert", { strip: insertStrip(m.insert), effect: t(`effect.${m.effect}`), param: paramName(m.effect, m.param) });
        return { parts: joined(loop ? textParts("status.loop", { from: loop.from, to: loop.to }) : [], selected), strong: [], button: null };
      }
      case "pluginParamSelected": {
        const loop = m.loopBars;
        const s = m.slot;
        const selected =
          s.kind === "insert" && s.insert.strip.kind === "return"
            ? textParts("status.paramSelected", { strip: slotName(s), param: m.param })
            : textParts("status.paramSelectedInsert", { strip: slotName(s), effect: spaced(m.plugin), param: m.param });
        return { parts: joined(loop ? textParts("status.loop", { from: loop.from, to: loop.to }) : [], selected), strong: [], button: null };
      }
      case "soundKnobSelected": {
        const loop = m.loopBars;
        const selected = textParts("status.soundKnobSelected", { track: track(m.track), knob: t(`knob.${m.knob}`) });
        return { parts: joined(loop ? textParts("status.loop", { from: loop.from, to: loop.to }) : [], selected), strong: [], button: null };
      }
      case "paramClamped":
        return plain("params.valueClamped", clampedParts(m.to));
      case "paramRejected":
        return plain("msg.valueRejected", { field: typedParamName(m.param), kept: keptText(m.param, m.kept) });
      case "effectInserted":
        return plain("msg.effectInserted", { strip: insertStrip(m.insert), slot: m.insert.slot + 1, effect: effectName(m.effect) });
      case "effectRemoved":
        return withLanes(
          plain("msg.effectRemoved", { strip: insertStrip(m.insert), slot: m.insert.slot + 1, effect: effectName(m.effect), undoKey: modKey(t("key.undo")) }),
          m.lanesRemoved,
        );
      case "insertsReordered":
        return plain("msg.insertsReordered", { strip: stripName(ctx.app.song, m.strip, ctx.app.library), order: m.order.map(effectName).join(" → ") });
      case "insertReplaced":
        return withLanes(
          plain("msg.insertReplaced", { strip: insertStrip(m.insert), slot: m.insert.slot + 1, effect: effectName(m.effect), undoKey: modKey(t("key.undo")) }),
          m.lanesRemoved,
        );
      case "effectBypassed":
        return plain(m.bypassed ? "msg.effectBypassed" : "msg.effectRestored", { target: insertTarget(m.insert, m.effect) });
      case "pluginWindowOpening":
        return plain("msg.windowOpening", { name: windowName(m.name, m.slot) });
      case "pluginWindowLarge":
        return plain("msg.windowTooLarge", { name: windowName(m.name, m.slot), width: m.width, height: m.height });
      case "pluginWindowOpen":
        return plain("msg.windowOpen", { name: m.name });
      case "pluginWindowsOpen":
        return plain("msg.windowsOpen", { count: m.count });
      case "pluginWindowFailed":
        return plain("msg.windowFailed", { name: m.name });
      case "pluginWindowNotYet": {
        const loop = m.loopBars;
        return {
          parts: joined(loop ? textParts("status.loop", { from: loop.from, to: loop.to }) : [], textParts("status.windowNotYet", { name: m.name })),
          strong: [],
          button: null,
        };
      }
      case "mixerPassesBy":
        return {
          parts: joined(
            ...m.bypassed.map((b) => textParts("status.insertBypassedNow", { strip: insertStrip(b.insert), effect: effectName(b.effect) })),
            ...m.stopped.map((b) => textParts("status.pluginStoppedNow", { strip: insertStrip(b.insert), name: effectName(b.effect) })),
          ),
          strong: [],
          button: null,
        };
      case "summary": {
        const loop = m.loopBars;
        if (m.notes) {
          const loopParts = loop ? textParts("status.loop", { from: loop.from, to: loop.to }) : [];
          const take = m.notes.names.length > 4 ? shownNotes.take : null;
          const keys = take ? indexesOf(shownNotes.marks?.selectedNotes ?? []).filter((i) => i < take.keys.length).map((i) => take.keys[i]!) : [];
          const all = take ? selectedKeysFull(keys, ctx.rollDrums) : null;
          const whole = all ? joined(loopParts, notesParts(m.notes, all)).map((p) => p.text).join("") : undefined;
          return { parts: joined(loopParts, notesParts(m.notes)), strong: [], button: null, whole };
        }
        if (loop && m.nothingSelected) return plain("status.loopNoSelection", { from: loop.from, to: loop.to });
        if (loop) return plain("status.loop", { from: loop.from, to: loop.to });
        if (m.nothingSelected) return plain("status.noSelection");
        return null;
      }
      case "noParams":
        return plain("msg.noSoundParams", { name: soundNameText(m.sound) });
      case "vocalTrackAdded":
        return plain("msg.vocalTrackAdded", { track: track(m.track), input: t(`vocal.inputShort.${m.input}`) });
      case "noInput":
        return { ...plain("msg.noAudioInput"), button: settings(true, t("button.audioSettingsEllipsis")) };
      case "monitorFirstOn":
        return plain("msg.monitorFirstOn", { ms: m.latencyMs === null ? t("meter.playTargetNone") : String(Math.round(m.latencyMs)) });
      case "micTooLoud":
        return plain("msg.micTooLoud");
      case "vocalHasNoPianoRoll":
        return plain("msg.vocalNoPianoRoll");
      case "recordingVocals":
        return { parts: recordingVocalsParts(m.keys, m.vocals, m.monitor), strong: [], button: null };
      case "latencyMeasureOpen":
        return plain("status.songDialogOpen", { dialog: t("latency.title") });
      case "exportDialogOpen": {
        // The check progress, and whether some part goes over 0 dB (mock F8-ExportCheck, F8-ExportClip).
        const check = exportShown.current?.dialog?.check;
        const counting = check?.state === "counting" ? textParts("status.exportChecking", { percent: check.percent }) : [];
        const over = (check?.state === "counting" || check?.state === "done") && check.clips ? textParts("status.exportOver", {}) : [];
        return { parts: joined(textParts("status.songDialogOpen", { dialog: t("export.title") }), counting, over), strong: [], button: null };
      }
      // The spec has no text for cutting or adding several, or for dragging in just one, so these use
      // the text with the first name (cut, added) and the text with only the count (dragging in).
      case "audioMissing":
        return plain("msg.audioFilesMissing", { count: m.count });
      case "clipSplit":
        return plain("msg.clipSplit", { clip: m.name, position: positionText(m.tick, mapOf(ctx.app.timeline)) });
      case "audioImported": {
        const imported = textParts("msg.audioImported", { file: m.file, track: track(m.track), position: positionText(m.tick, mapOf(ctx.app.timeline)) });
        const skipped = m.skipped > 0 ? textParts("msg.audioSkipped", { skipped: m.skipped }) : [];
        return { parts: [...imported, ...gapBefore(skipped)], strong: [], button: null };
      }
      case "audioUnreadable":
        return plain("msg.audioUnreadable", { file: m.file });
      case "audioDragging":
        return m.audio > 1 ? plain("msg.audioDragging", { count: m.audio }) : plain("msg.audioDraggingOne");
      case "sourceTempoFound":
        return {
          parts: [...textParts("msg.sourceTempoFound", { bpm: tempoText(m.bpm) }), ...textParts(m.same ? "msg.sourceTempoSame" : "msg.sourceTempoSet", {})],
          strong: [],
          button: null,
        };
      case "sourceTempoNotFound":
        return plain("msg.sourceTempoNotFound");
      case "normalizeLimited":
        return plain("msg.normalizeLimited", { count: m.count });
      case "normalizeSilent":
        return plain("msg.normalizeSilent", { count: m.count });
      case "clipWorkFailed":
        return plain("msg.clipWorkFailed", { count: m.count });
      case "exportPictureTooLarge":
        return plain("msg.exportPictureTooLarge", { file: m.file, mb: EXPORT_PICTURE_MAX_BYTES / (1024 * 1024) });
      case "exportPictureUnreadable":
        return plain("msg.exportPictureUnreadable", { file: m.file });
      case "reverseFollowOff":
        return plain("msg.reverseFollowOff", { count: m.count });
      case "bounced":
        return plain("msg.bounced", { track: track(m.track) });
      case "bounceCancelled":
        return plain("msg.bounceCancelled");
      case "bounceFailed":
        return m.reason.kind === "plugin" ? plain("msg.bounceFailedPlugin", { plugin: m.reason.name }) : plain("msg.bounceFailedWrite");
      case "bounceGone":
        return plain("msg.bounceGone");
      case "bounceBusy":
        return plain("msg.bounceBusy");
      case "nothingToBounce":
        return plain("msg.nothingToBounce");
      case "exportWaitsForBounce":
        return plain("msg.exportWaitsForBounce");
      // MB is 1000 × 1000 bytes.
      case "inputLost":
        return plain("msg.inputLost", { input: t(`vocal.inputShort.${m.input}`), device: m.device });
      case "recordingGaps":
        return plain("msg.recordingGaps", { count: m.count });
      case "audioFound":
        return plain("msg.audioFound", { file: m.file, clips: m.clips });
      case "audioFoundMismatch":
        return plain("msg.audioFoundMismatch");
      case "audioBroken":
        return plain("msg.audioBroken", { file: m.file });
      case "audioTooManyChannels":
        return plain("msg.audioTooManyChannels", { file: m.file });
      case "savingAudio":
        return plain("msg.savingAudio", { done: m.done, total: m.total, doneMb: mb(m.doneBytes), totalMb: mb(m.totalBytes) });
      case "diskTooSlow":
        return plain("msg.diskTooSlow");
      case "vocalsNotRecorded":
        return plain(m.keys ? "msg.vocalsNotRecordedKeys" : "msg.vocalsNotRecorded");
      case "recordingStoppedDisk":
        return plain(m.reason === "fileFull" ? "msg.recordingStoppedFileFull" : "msg.recordingStoppedDisk");
      case "audioNotCopied":
        return plain("msg.audioNotCopied", { file: m.file });
      case "packAsking":
        return plain("pack.askingStatus");
      case "soundReady":
        return plain("pack.soundReady", { instrument: t(`instrument.${m.instrument}`) });
      case "packFetched":
        return plain("pack.fetched", { count: m.count });
      case "packFailed": {
        const f = m.failure;
        const again = { label: t(f.kind === "cutOff" ? "button.resumeFetch" : "button.again"), command: { type: "fetchPack" } as Command };
        if (f.kind === "offline") return { ...plain("pack.offline"), button: again };
        if (f.kind === "cutOff") return { ...plain("pack.cutOff", { done: mb(m.doneBytes), total: mb(m.totalBytes) }), button: again };
        if (f.kind === "diskFull") return { ...plain("pack.diskFull", { mb: mb(Math.max(0, f.neededBytes - f.freeBytes)) }), button: again };
        return { ...plain("pack.corrupt"), button: again };
      }
      case "newPack":
        return { ...plain("pack.newPack", { mb: mb(m.bytes) }), button: { label: t("button.fetchPack"), command: { type: "fetchPack" } } };
      case "newVersion":
        return {
          ...plain("update.newVersion", { version: m.version }),
          button: { label: t("button.openReleasePage"), command: { type: "openReleasePage" } },
          also: { label: t("button.newVersionLater"), command: { type: "dismissNewVersion" } },
        };
      case "presetOverwritten":
        return plain("msg.presetOverwritten", { name: m.name });
      case "pluginFavoriteKept":
        return plain("msg.pluginFavoriteKept", { name: m.name });
      case "presetLanesKept":
        return plain("msg.presetLanesKept", { count: m.count });
      case "tooManyPresets":
        return plain("msg.tooManyPresets", { effect: t(`effect.${m.effect}`), max: PRESETS_PER_EFFECT });
      case "voiceNoRoom":
        return plain("msg.voiceNoRoom", { free: m.free });
      case "settingsExported":
        return plain("msg.settingsExported");
      case "settingsNotExported":
        return plain("msg.settingsNotExported");
      case "settingsImported":
        return plain("msg.settingsImported");
      case "settingsUnreadable":
        return plain("msg.settingsUnreadable");
      case "midiImported":
        return plain("msg.midiImported", { file: m.file, tracks: m.tracks, notes: m.notes });
      case "midiUnreadable":
        return plain("msg.midiUnreadable", { file: m.file });
      case "midiNoNotes":
        return plain("msg.midiNoNotes", { file: m.file });
      case "midiTooManyNotes":
        return plain("msg.midiTooManyNotes", { file: m.file, max: m.max });
      case "midiDragging":
        return plain("msg.midiDragging");
      case "midiManyDragging":
        return plain("msg.midiMany");
      case "noChordsRead":
        return plain("msg.noChordsRead");
      case "tooManyArmedKeys":
        return plain("msg.tooManyArmedKeys", { max: m.max });
      case "recordingTracks":
        return plain("msg.recordingTracks", { count: m.count, stopKey: t("key.playStop") });
      case "outputLoop":
        return plain("msg.outputLoop");
      case "tooManyReturns":
        return plain("msg.tooManyReturns", { max: MAX_RETURNS });
      case "freezeBlocked":
        return plain(`freeze.blocked.${m.why}`);
      case "frozenTrack":
        return plain("msg.frozenTrack", { track: track(m.track) });
      case "freezeFailed":
        return plain("msg.freezeFailed", { track: track(m.track) });
      case "frozenLost":
        return plain("msg.frozenLost", { count: m.count });
      case "stoodIn":
        return plain(m.why === "pluginDown" ? "msg.stoodInPlugin" : m.why === "pluginMissing" ? "msg.stoodInMissing" : "msg.stoodInOverload", { count: m.count });
      case "materialUnreadable":
        return plain("msg.materialUnreadable", { file: m.file });
      case "tooManyMaterialFolders":
        return plain("msg.tooManyMaterialFolders", { max: m.max });
      case "materialOnlineOnly":
        return plain("msg.materialOnlineOnly");
      case "levelEvened":
        return plain("msg.levelEvened", { clip: m.clip, words: m.words });
      case "levelNoWords":
        return plain("msg.levelNoWords", { clip: m.clip });
      case "levelFailed":
        return plain("msg.levelFailed", { clip: m.clip });
      case "samplerUnreadable":
        return plain("msg.samplerUnreadable", { name: m.name });
      case "samplerNoBeat":
        return plain("msg.samplerNoBeat");
      // Removing sounds added later
      case "addedFileRemoved":
        return m.tracks > 0 ? plain("msg.addedFileRemovedTracks", { name: m.name, count: m.tracks }) : plain("msg.addedFileRemoved", { name: m.name });
      case "templateKept":
        return plain("msg.templateKept", { name: m.name });
      case "chainDoesNotFit":
        return plain("msg.chainDoesNotFit", { effects: m.effects });
      case "grooveTaken":
        return plain("msg.grooveTaken", { name: m.name });
      case "grooveNotTaken":
        return plain(`msg.grooveNotTaken.${m.why}`, { max: GROOVES_MAX });
      case "clashFixed":
        return plain(m.fix === "cut" ? "msg.clashCut" : "msg.clashDuck", { track: m.track, hz: freqText(m.hz) });
      case "clashNoSlot":
        return plain("msg.clashNoSlot", { track: m.track });
      case "clashCannotDuck":
        return plain("msg.clashCannotDuck", { track: m.track });
      case "sfzAdded":
      case "sfzNotAdded":
      case "sfzUnplayable":
      case "sfzMissing":
      case "sfzDragging": {
        const said = sfzSaid(m)!;
        return plain(said.key, said.values);
      }
      case "macroKept":
        return plain("msg.macroKept", { name: m.name, steps: m.steps });
      case "macroNotKept":
        return plain(m.reason === "noRecord" ? "msg.macroNotKeptNoRecord" : m.reason === "onlyHere" ? "msg.macroNotKeptOnlyHere" : "msg.macroNotKeptGone");
      case "macroNameTaken":
        return plain("msg.macroNameTaken", { name: m.name });
      case "macroRan":
        return m.done === m.steps
          ? plain("msg.macroRan", { name: m.name, steps: m.steps })
          : plain("msg.macroRanSome", { name: m.name, steps: m.steps, skipped: m.steps - m.done });
      case "macroDidNothing":
        return plain("msg.macroDidNothing", { name: m.name });
      case "macroNeeds":
        return plain(m.on === "notes" ? "msg.macroNeedsNotes" : m.on === "clips" ? "msg.macroNeedsClips" : "msg.macroNeedsTrack", { name: m.name });
      case "macroStopped":
        return plain("msg.macroStopped", { name: m.name, at: m.at });
      case "outsideRecordingReady":
        return plain("msg.outsideRecordingReady", { track: track(m.track) });
      case "pointedForAi":
        return plain("msg.pointedForAi");
      case "tooLoud":
        return {
          ...plain(m.limiter ? "msg.tooLoudLimiter" : "msg.tooLoudOver", { db: m.byDb.toFixed(1) }),
          button: { label: t("button.lowerAllTracks", { db: m.lowerDb }), command: { type: "lowerAllTracks", db: m.lowerDb } },
          also: { label: t("button.close"), command: { type: "dismissTooLoud" } },
        };
      default:
        return null;
    }
  }

  return { shown, slotName };
}
