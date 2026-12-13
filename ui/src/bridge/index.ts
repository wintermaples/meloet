// The only door between the screen and Rust. Everything outside ui/src/bridge imports from here.

import { HistoryRowStore } from "./historyRows";
import { LaneStore, songLaneIds, type LanePoints } from "./lane";
import { LiveNotesBook } from "./live";
import { ReplayGoingBook } from "./replayGoing";
import { ParamTableBook } from "./paramTable";
import { PeakStore, songAudioIds, type LevelPeaks } from "./peaks";
import { connectWith, type ClockSample, type Connection, type Handlers, type Transport } from "./session";
import { songTakeIds, TakeStore, type TakeNotes } from "./take";
import { VoiceStore, type Voice } from "./voice";
import { tauriMeasureEnabled, tauriMeasureReport, tauriTransport, tauriUiScript, tauriWindowFrame } from "./tauri";
import { PROTOCOL_VERSION, type AppState, type Command, type HelloReply, type HistoryRow, type Language } from "./types";

export type * from "./types";
export { DRUM_ROWS, INSTRUMENT_GROUPS, LATENCY_CLICKS, PROTOCOL_VERSION, RECORD_FORMATS, STEP_NAME_KINDS, VOCAL_INPUTS } from "./types";
export { AUDIO_EXTENSIONS, CLIP_CENTS_MAX, CLIP_GAIN_MAX_DB, CLIP_GAIN_MIN_DB, CLIP_SEMITONES_MAX, PEAK_LEVELS, SOURCE_BPM_MAX, SOURCE_BPM_MIN } from "./types";
export { FIX_CENTS_MAX, FIX_FINE_CENTS, FIX_STEP_CENTS } from "./types";
export { EXPORT_FORMATS, EXPORT_TAIL_MAX_S } from "./types";
export {
  CLICK_SOUNDS,
  CLICK_VOLUME_MAX_DB,
  CLICK_VOLUME_MIN_DB,
  CLICK_WHENS,
  EXPORT_MATCH_LUFS,
  EXPORT_MATCH_QUIETEST_LUFS,
  EXPORT_MATCH_TRUE_PEAK_DB,
  EXPORT_WAVE_BARS,
  RECENT_SHOWN,
  SCALE_MODES,
} from "./types";
export {
  EXPORT_MP3_DEFAULT_KBPS,
  EXPORT_MP3_KBPS,
  EXPORT_PICTURE_MAX_BYTES,
  FACTORY_PRESETS,
  PATTERN_GROUPS,
  PRESET_NAME_MAX,
  PRESETS_PER_EFFECT,
  REPEAT_COUNT_DEFAULT,
  REPEAT_COUNT_MAX,
  TYPED_KEYBOARD_ID,
  type FactoryPreset,
} from "./types";
export {
  ARP_KEYS_MAX,
  ARP_OCTAVES_MAX,
  ARP_RATES,
  ARP_SHAPES,
  COMP_ROWS_MAX,
  FADE_OUT_BARS_DEFAULT,
  FADE_OUT_BARS_MAX,
  INSERT_SPACE_BARS_DEFAULT,
  INSERT_SPACE_BARS_MAX,
  LANGUAGES,
  SOUND_KNOB_DEFAULTS,
  SOUND_KNOBS,
  TUNE_STRENGTH_MAX,
} from "./types";
export { MUTE_SET_NAME_MAX, MUTE_SETS_MAX } from "./types";
export { LYRIC_CHARS_MAX, LYRIC_LAST_BARS } from "./types";
export { SECTION_ORDER_MAX } from "./types";
export { OUTSIDE_EARLY_MAX_MS } from "./types";
export { PLUGIN_FAVORITE_CATEGORY_MAX, PLUGIN_FAVORITE_NAME_MAX } from "./types";
export { STARTUP_WAIT_MAX_S } from "./types";
export { MONITOR_BRIGHTNESS_MAX_DB, MONITOR_REVERB_MAX } from "./types";
export { VOICE_PRESETS, VOICE_STRENGTH_DEFAULT, VOICE_STRENGTH_MAX } from "./types";
export { MATERIAL_FOLDERS_MAX, MATERIAL_TRIAL_MAX_S, MATERIALS_MAX } from "./types";
export { FIRST_SLICE_KEY, MAX_ENVELOPE_MS, MAX_SLICES, SAMPLER_MAX_SECONDS } from "./types";
export { TEMPLATE_NAME_MAX } from "./types";
export { RETAKE_LATE_MS, RETAKE_OFF_CENTS } from "./types";
export { MACRO_NAME_MAX, MACRO_STEPS_MAX } from "./types";
export { EAR_MOST_S, EAR_SPEED_LEAST, EAR_SPEED_MOST, EAR_SPEED_START } from "./types";
export { AI_NOTE_MAX } from "./types";
export { levelFor, type LevelPeaks } from "./peaks";
export { keyIsDown, positionAt, SPECTRUM_BANDS, type MicMeter, type MicPitch, type Telemetry, type TransportReading } from "./telemetry";
export { CONTROL_CC, CONTROL_PITCH_BEND, NO_FROM, type TakeNotes } from "./take";
export type { Voice, VoiceBlob } from "./voice";
export type { LanePoints } from "./lane";
export type { HistoryRowStore } from "./historyRows";
export type { LiveNotesBook } from "./live";
export type { ReplayGoingBook } from "./replayGoing";
export type { ParamTableBook, ParamTableListener } from "./paramTable";
export { ProtocolVersionError, type Connection, type Handlers } from "./session";

const inTauri = () => "__TAURI_INTERNALS__" in window;

let connection: Connection | null = null;
// The transport whose greeting pageLanguage() made, until connect() goes on from it: one greeting for both.
let greeted: Transport | null = null;

/** Rust's measuring commands, or what a page outside meloet does in their place. */
export interface Measure {
  enabled(): Promise<boolean>;
  report(name: string, json: string): Promise<void>;
  uiScript(): Promise<string | null>;
}

let installed: { make: () => Transport; measure: Measure | null } | null = null;

/**
 * The transport of a page outside meloet (the fake scenes of ui/scenes, the tests), put in before the page greets.
 * A maker, not a transport: the fake reads the URL (`?scene=` …) when it is made. Inside meloet it is never used.
 */
export function installTransport(make: () => Transport, measure?: Measure): void {
  installed = { make, measure: measure ?? null };
}

/** Outside meloet with no transport put in: every ask fails, so the page says why it has no state. */
function nowhere(): Transport {
  const fail = () => Promise.reject(new Error("bridge: not inside meloet, and no transport was put in (the fake scenes are on scenes.html)"));
  return {
    hello: fail,
    subscribe: fail,
    snapshot: fail,
    send: fail,
    post: fail,
    clock: fail,
    takeNotes: fail,
    voicePitch: fail,
    lane: fail,
    peaks: fail,
    historyRows: fail,
    liveNotes: fail,
    pluginParams: fail,
  };
}

function pickTransport(): Transport {
  if (!greeted) {
    const picked = inTauri() ? tauriTransport : installed ? installed.make() : nowhere();
    const hello = picked.hello.bind(picked);
    let greeting: Promise<HelloReply> | null = null;
    greeted = { ...picked, hello: (version) => (greeting ??= hello(version)) };
  }
  return greeted;
}

async function languageOf(transport: Transport): Promise<Language> {
  try {
    return (await transport.hello(PROTOCOL_VERSION)).language;
  } catch {
    return "ja";
  }
}

/**
 * The language of the page (docs/architecture.md 25), from the greeting: Japanese when the greeting fails (connect()
 * then says why). It stays until the page is loaded again.
 */
export function pageLanguage(): Promise<Language> {
  return languageOf(pickTransport());
}

// The first state reaches the page before connect() has handed back the connection, and the bands ask on it: those
// asks go out once the connection is there.
let arrived: (c: Connection) => void = () => {};
const ready = new Promise<Connection>((resolve) => (arrived = resolve));
const once = () => (connection ? Promise.resolve(connection) : ready);

const takes = new TakeStore((id) => once().then((c) => c.takeNotes(id)));
const voices = new VoiceStore((take) => once().then((c) => c.voicePitch(take)));
const lanes = new LaneStore((id) => once().then((c) => c.lane(id)));
const peakStore = new PeakStore((audio, level, first, count) => once().then((c) => c.peaks(audio, level, first, count)));
const historyBook = new HistoryRowStore((from, to) => once().then((c) => c.historyRows(from, to)));
let book: LiveNotesBook | null = null;
const going = new ReplayGoingBook();
let params: ParamTableBook | null = null;

/** hello → subscribe → snapshot. Rejects when the protocol versions differ. */
export async function connect(handlers: Handlers): Promise<Connection> {
  const live = new LiveNotesBook(
    () => connected().liveNotes(),
    (error) => handlers.onError?.(error),
  );
  const table = new ParamTableBook(
    (id) => once().then((c) => c.pluginParams(id)),
    (error) => handlers.onError?.(error),
  );
  params = table;
  let song: AppState["song"] | null = null;
  let serial: number | null = null;
  let history: AppState["history"] | null = null;
  let lastRev: number | null = null;
  const transport = pickTransport();
  greeted = null;
  const language = await languageOf(transport);
  connection = await connectWith(transport, {
    ...handlers,
    onState(state, rev) {
      // The words of the page are fixed when it loads: another language loads it again, and the core keeps the rest.
      if (state.workspace.language !== language) {
        location.reload();
        return;
      }
      // A patch is always the rev after the last; any other rev is a snapshot, which may have skipped history rows.
      const snapshot = lastRev === null || rev !== lastRev + 1;
      lastRev = rev;
      let newSong = false;
      // The song section is replaced whole when it changes; that is when takes may stop being used.
      if (state.song !== song) {
        song = state.song;
        if (song.serial !== serial) {
          serial = song.serial;
          takes.clear();
          voices.clear();
          lanes.clear();
          peakStore.clear();
          newSong = true;
        }
        // The take the piano roll compares with is drawn too.
        const compared = state.pianoRoll.compare?.other;
        takes.keepOnly(compared === undefined ? songTakeIds(song) : [...songTakeIds(song), compared]);
        lanes.keepOnly(songLaneIds(song));
        peakStore.keepOnly(songAudioIds(song, state.transport.recordingVocals));
      }
      if (snapshot || newSong) historyBook.clear(state.history);
      else if (state.history !== history) historyBook.follow(state.history);
      history = state.history;
      const shown = state.params.selected;
      table.show(shown?.kind === "plugin" ? shown.table : null);
      handlers.onState(state, rev);
    },
    onParamValues(values) {
      table.receive(values);
      handlers.onParamValues?.(values);
    },
    onLiveNotes(notes) {
      live.receive(notes);
      handlers.onLiveNotes?.(notes);
    },
    onReplayGoing(message) {
      going.receive(message);
    },
  });
  arrived(connection);
  book = live;
  live.start();
  return connection;
}

/** The notes of a take, fetched once and kept by id. */
export function takeNotes(id: number): Promise<TakeNotes> {
  return takes.get(id);
}

/** The voice of a vocal take, fetched once and kept by the take's id. Rejects while its pitch is not found. */
export function voicePitch(take: number): Promise<Voice> {
  return voices.get(take);
}

/** The notes of a take if they are here already. */
export function peekTakeNotes(id: number): TakeNotes | undefined {
  return takes.peek(id);
}

/** The points of an automation lane (`LaneView.laneId`), fetched once and kept by id. */
export function lanePoints(laneId: number): Promise<LanePoints> {
  return lanes.get(laneId);
}

/** The points of a lane if they are here already. */
export function peekLanePoints(laneId: number): LanePoints | undefined {
  return lanes.peek(laneId);
}

/**
 * Every peak of one level (`levelFor`) of an audio file (`AudioClipView.audio`, `VocalRecordingView.audio`), fetched
 * once and kept. Rejects while the peaks are not made yet; ask again when the clip's state or the job changes.
 */
export function audioPeaks(audio: number, level: number): Promise<LevelPeaks> {
  return peakStore.get(audio, level);
}

/** The peaks if they are here already. */
export function peekAudioPeaks(audio: number, level: number): LevelPeaks | undefined {
  return peakStore.peek(audio, level);
}

/** For peaks that are `growing` (a recording going on, a file being read): what came since. */
export function moreAudioPeaks(audio: number, level: number): Promise<LevelPeaks> {
  return peakStore.more(audio, level);
}

/**
 * The rows `from`..`to` of the history band that there are, oldest first; rows count from 1. Not kept: the band
 * keeps them through `historyRowBook`, which follows what `HistoryView` says may be kept.
 */
export function historyRows(from: number, to: number): Promise<HistoryRow[]> {
  return connected().historyRows(from, to);
}

/** The rows of the history band that were fetched, and what fetches the rest (`want`). */
export function historyRowBook(): HistoryRowStore {
  return historyBook;
}

/** The notes of the recording going on. */
export function liveNotes(): LiveNotesBook {
  if (!book) throw new Error("bridge: connect() has not finished");
  return book;
}

/** The notes the recording going on replaces so far. */
export function replayGoing(): ReplayGoingBook {
  return going;
}

/** The parameters of the plugin the parameters panel shows. */
export function paramTable(): ParamTableBook {
  if (!params) throw new Error("bridge: connect() has not started");
  return params;
}

function connected(): Connection {
  if (!connection) throw new Error("bridge: connect() has not finished");
  return connection;
}

/** Sends an intent. Resolves to the rev after it. */
export async function send(command: Command): Promise<number> {
  return connected().send(command);
}

/** Sends an intent without waiting for Rust to be done with it (the keys of the PC keyboard). */
export async function post(command: Command): Promise<void> {
  return connected().post(command);
}

/** `rustMonoUs ≈ performance.now() * 1000 + offset`. */
export async function clockOffsetUs(): Promise<number> {
  return connected().clockOffsetUs();
}

/** The clock offset with the round trip it was taken from (key → screen measurement). */
export async function clockSample(): Promise<ClockSample> {
  return connected().clockSample();
}

/** Development only: whether to measure key → screen. Does not need connect(). */
export function measureEnabled(): Promise<boolean> {
  return inTauri() ? tauriMeasureEnabled() : (installed?.measure?.enabled() ?? Promise.resolve(false));
}

/** Development only: asks Rust to write a measurement file. */
export function measureReport(name: string, json: string): Promise<void> {
  return inTauri() ? tauriMeasureReport(name, json) : (installed?.measure?.report(name, json) ?? Promise.resolve());
}

/** Development only: the input script to play while measuring (ui/src/dev/script.ts), or null. */
export function uiScript(): Promise<string | null> {
  return inTauri() ? tauriUiScript() : (installed?.measure?.uiScript() ?? Promise.resolve(null));
}

/** The window around the page. Does not need connect(). */
export interface WindowFrame {
  minimize(): Promise<void>;
  /** Maximizes the window, or puts a maximized one back. */
  toggleMaximize(): Promise<void>;
  /** As the desktop closes it: the core asks about unsaved changes first. */
  close(): Promise<void>;
  /** Ends meloet at once, without asking the core: only where the core cannot be reached. */
  quit(): Promise<void>;
  /** The window's own title (the task bar, the desktop's window list). */
  setTitle(title: string): Promise<void>;
  /** Only while the mouse button is down: the desktop moves the window until it is let go. */
  startMove(): Promise<void>;
  /** Calls back with whether the window is maximized, now and at every change; the last page to ask is told. */
  watch(onMaximized: (maximized: boolean) => void): Promise<void>;
}

/** Outside Tauri (the fake scenes, tests) there is no window to move: nothing happens, and it is never maximized. */
const noWindowFrame: WindowFrame = {
  minimize: async () => {},
  toggleMaximize: async () => {},
  close: async () => {},
  quit: async () => {},
  setTitle: async () => {},
  startMove: async () => {},
  watch: async (onMaximized) => onMaximized(false),
};

export function windowFrame(): WindowFrame {
  return inTauri() ? tauriWindowFrame : noWindowFrame;
}
