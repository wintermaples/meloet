// Telemetry binary, version 7, little-endian. The layout is fixed in
// crates/meloet-protocol/src/telemetry.rs (table: docs/architecture.md 3-3).

import { EQ_SPECTRUM_BANDS } from "./generated/r14m5";
import type { TransportState } from "./types";

export const TELEMETRY_KIND = 1;
export const TELEMETRY_VERSION = 7;
export const TELEMETRY_HEADER_LEN = 124;
/** The 16-bit value of `lufsShort`, `lufsIntegrated` and `truePeakDb` when there is none. */
export const TELEMETRY_NO_VALUE = -32768;
/** The bars of `spectrum`, low to high. */
export const SPECTRUM_BANDS = 24;
/** One mic meter: the track's id, the peak left and right, the flags, the tuner's note and cents, and how long ago that was sung. */
export const TELEMETRY_MIC_LEN = 16;
/** `inputLevel`: the peak (f32), its flags, then three zero bytes. */
export const TELEMETRY_INPUT_LEVEL_LEN = 8;
const HEADER_LEN = TELEMETRY_HEADER_LEN;
const STATES: readonly TransportState[] = ["stopped", "countIn", "playing", "recording"];

/**
 * What the listener hears at `sentUs`. Between messages:
 * `tick + (rustNowUs - sentUs) * ticksPerUs` (see `positionAt`).
 */
export interface TransportReading {
  /** Song position in ticks, with the fraction. Negative during a count-in from near 0. */
  tick: number;
  /** 0 while stopped. */
  ticksPerUs: number;
  state: TransportState;
  /** Beats still to come before recording starts, the one sounding included; 0 outside a count-in. */
  countInBeatsLeft: number;
  /** Pass of the loop while recording, 0 for the first. */
  lap: number;
}

/** The input of one vocal track: what comes in, before the track's fader (spec 3, 31-C). */
export interface MicMeter {
  /** `TrackView.id`. */
  track: number;
  /** Left, right, as `masterPeak`. A mono input has the same value in both. */
  peak: [number, number];
  /** The input reached 0 dB since the last message. */
  clipped: boolean;
  /** The track records two channels (「入口 1 ・ 2 ・ ステレオ」). */
  stereo: boolean;
  /**
   * What 「チューナー」 hears on this input: the nearest note (MIDI, 69 is A4) and the cents from it
   * (−50..50). Only on the track the input meter shows, while the tuner is on and a pitch is found; else null.
   */
  pitch: MicPitch | null;
  /**
   * How long before `sentUs` the voice of `pitch` was sung, against the song as it was heard then, in ms;
   * left out when not known. The guide line puts the point at `position.tick − pitchAgoMs × 1000 × position.ticksPerUs`.
   */
  pitchAgoMs?: number;
}

export interface MicPitch {
  note: number;
  cents: number;
}

/** 「いまの大きさ」 of the sound settings: how loud the chosen input is, whatever track it goes to. */
export interface InputLevel {
  /** The loudest of the input's channels, as `masterPeak`. */
  peak: number;
  /** One of the channels reached 0 dB since the last message. */
  clipped: boolean;
}

export interface Telemetry {
  seq: number;
  /** When Rust sent it: CLOCK_MONOTONIC, whole microseconds. */
  sentUs: number;
  /** Held keys as four 32-bit words; bit n of word w is note 32 * w + n. */
  keys: Uint32Array;
  /** 0 = none yet. */
  lastVelocity: number;
  sustain: number;
  modulation: number;
  running: boolean;
  masterClipped: boolean;
  /** -8192..8191 */
  pitchBend: number;
  loadPermille: number;
  /** Left, right. Largest value since the last message; 1.0 = 0 dBFS. */
  masterPeak: [number, number];
  /** null before the audio has played anything. */
  position: TransportReading | null;
  /** Return A, then return B, left and right of each: [aL, aR, bL, bR], as `masterPeak`. */
  returnPeaks: Float32Array;
  /** Left, right per track: [l1, r1, l2, r2, ...]. */
  trackPeaks: Float32Array;
  /** The vocal tracks whose input is metered now, in the order of the tracks. Empty while the input is not open. */
  mics: MicMeter[];
  /** How far the master's limiter holds the sound down, dB in 0.1 steps (25.5 at most); 0 when it does not. */
  masterReductionDb: number;
  /** The master's sound from low to high, 40 Hz to 16 kHz in 24 bands, each −72..0 dB as 0..255. All 0 when silent. */
  spectrum: Uint8Array;
  /** 「いまの大きさ」: LUFS of the last 3 s, in 0.01 steps; null when there is none. */
  lufsShort: number | null;
  /** 「曲ぜんたい」: LUFS since the play started; null when there is none. */
  lufsIntegrated: number | null;
  /** 「トゥルーピーク」: dBTP, the highest since the play started; null when there is none. */
  truePeakDb: number | null;
  /** The reference as it is heard, as `spectrum`, while its toggle is on and the bars are shown; else null. */
  referenceSpectrum: Uint8Array | null;
  /** Left, right of each folder's bus, in the order of `SongView.folders`: [l1, r1, l2, r2, ...]. Always there when decoded. */
  folderPeaks?: Float32Array;
  /** Left, right of the returns after B, C first, up to the last one the song has. Always there when decoded. */
  moreReturnPeaks?: Float32Array;
  /**
   * The sound that comes out of the built-in EQ the params panel shows, low to high in `EQ_SPECTRUM_BANDS`
   * bands from 20 Hz to 20 kHz, as `spectrum`, while the panel shows one and its 「スペクトル」 is on; else null (or missing).
   */
  eqSpectrum?: Uint8Array | null;
  /** The chosen input's level while the sound settings dialog is open and the input is open; else null (or missing). */
  inputLevel?: InputLevel | null;
}

export function decodeTelemetry(data: ArrayBuffer | ArrayBufferView): Telemetry {
  const view = ArrayBuffer.isView(data)
    ? new DataView(data.buffer, data.byteOffset, data.byteLength)
    : new DataView(data);
  if (view.byteLength < HEADER_LEN) {
    throw new Error(`telemetry is ${view.byteLength} bytes, shorter than the header`);
  }
  if (view.getUint8(0) !== TELEMETRY_KIND) {
    throw new Error(`telemetry kind ${view.getUint8(0)}, expected ${TELEMETRY_KIND}`);
  }
  if (view.getUint8(1) !== TELEMETRY_VERSION) {
    throw new Error(`telemetry version ${view.getUint8(1)}, expected ${TELEMETRY_VERSION}`);
  }
  const tracks = view.getUint16(2, true);
  const micCount = view.getUint16(88, true);
  const flags = view.getUint8(35);
  // After the mic meters: the folder peaks (their count at byte 90), the peaks of the returns after B (their count at byte 99),
  // then the reference's bars when flag 8 says so, the EQ's bars when flag 16 says so, and last the input's level
  // when flag 32 says so.
  const folderCount = view.getUint16(90, true);
  const moreReturns = view.getUint8(99);
  const foldersAt = HEADER_LEN + 8 * tracks + TELEMETRY_MIC_LEN * micCount;
  const returnsAt = foldersAt + 8 * folderCount;
  const tail = returnsAt + 8 * moreReturns;
  const reference = (flags & 8) !== 0;
  const eqAt = tail + (reference ? SPECTRUM_BANDS : 0);
  const eq = (flags & 16) !== 0;
  const inputAt = eqAt + (eq ? EQ_SPECTRUM_BANDS : 0);
  const input = (flags & 32) !== 0;
  const expected = inputAt + (input ? TELEMETRY_INPUT_LEVEL_LEN : 0);
  if (view.byteLength !== expected) {
    throw new Error(`telemetry is ${view.byteLength} bytes, expected ${expected}`);
  }

  const keys = new Uint32Array(4);
  for (let w = 0; w < 4; w++) keys[w] = view.getUint32(16 + 4 * w, true);
  const returnPeaks = new Float32Array(4);
  for (let i = 0; i < 4; i++) returnPeaks[i] = view.getFloat32(72 + 4 * i, true);
  const trackPeaks = new Float32Array(2 * tracks);
  for (let i = 0; i < trackPeaks.length; i++) {
    trackPeaks[i] = view.getFloat32(HEADER_LEN + 4 * i, true);
  }
  const mics: MicMeter[] = [];
  for (let i = 0, p = HEADER_LEN + 8 * tracks; i < micCount; i++, p += TELEMETRY_MIC_LEN) {
    const micFlags = view.getUint8(p + 12);
    mics.push({
      track: view.getUint32(p, true),
      peak: [view.getFloat32(p + 4, true), view.getFloat32(p + 8, true)],
      clipped: (micFlags & 1) !== 0,
      stereo: (micFlags & 2) !== 0,
      pitch: (micFlags & 4) !== 0 ? { note: view.getUint8(p + 13), cents: view.getInt8(p + 14) } : null,
      pitchAgoMs: view.getUint8(p + 15) === 255 ? undefined : view.getUint8(p + 15),
    });
  }
  const folderPeaks = new Float32Array(2 * folderCount);
  for (let i = 0; i < folderPeaks.length; i++) folderPeaks[i] = view.getFloat32(foldersAt + 4 * i, true);
  const moreReturnPeaks = new Float32Array(2 * moreReturns);
  for (let i = 0; i < moreReturnPeaks.length; i++) moreReturnPeaks[i] = view.getFloat32(returnsAt + 4 * i, true);
  const hundredths = (at: number): number | null => {
    const v = view.getInt16(at, true);
    return v === TELEMETRY_NO_VALUE ? null : v / 100;
  };
  const spectrum = new Uint8Array(SPECTRUM_BANDS);
  for (let i = 0; i < SPECTRUM_BANDS; i++) spectrum[i] = view.getUint8(100 + i);
  let referenceSpectrum: Uint8Array | null = null;
  if (reference) {
    referenceSpectrum = new Uint8Array(SPECTRUM_BANDS);
    for (let i = 0; i < SPECTRUM_BANDS; i++) referenceSpectrum[i] = view.getUint8(tail + i);
  }
  let eqSpectrum: Uint8Array | null = null;
  if (eq) {
    eqSpectrum = new Uint8Array(EQ_SPECTRUM_BANDS);
    for (let i = 0; i < EQ_SPECTRUM_BANDS; i++) eqSpectrum[i] = view.getUint8(eqAt + i);
  }
  const state = STATES[view.getUint8(64)];
  if (state === undefined) throw new Error(`telemetry transport state ${view.getUint8(64)}`);

  return {
    seq: view.getUint32(4, true),
    // Nanoseconds do not fit a double after 104 days of uptime; whole microseconds do.
    sentUs: Number(view.getBigUint64(8, true) / 1000n),
    keys,
    lastVelocity: view.getUint8(32),
    sustain: view.getUint8(33),
    modulation: view.getUint8(34),
    running: (flags & 1) !== 0,
    masterClipped: (flags & 2) !== 0,
    pitchBend: view.getInt16(36, true),
    loadPermille: view.getUint16(38, true),
    masterPeak: [view.getFloat32(40, true), view.getFloat32(44, true)],
    position:
      (flags & 4) === 0
        ? null
        : {
            tick: view.getFloat64(48, true),
            ticksPerUs: view.getFloat64(56, true),
            state,
            countInBeatsLeft: view.getUint16(66, true),
            lap: view.getUint32(68, true),
          },
    returnPeaks,
    trackPeaks,
    mics,
    masterReductionDb: view.getUint8(98) / 10,
    spectrum,
    lufsShort: hundredths(92),
    lufsIntegrated: hundredths(94),
    truePeakDb: hundredths(96),
    referenceSpectrum,
    folderPeaks,
    moreReturnPeaks,
    eqSpectrum,
    inputLevel: input
      ? { peak: view.getFloat32(inputAt, true), clipped: (view.getUint8(inputAt + 4) & 1) !== 0 }
      : null,
  };
}

export function keyIsDown(telemetry: Telemetry, note: number): boolean {
  return ((telemetry.keys[note >>> 5]! >>> (note & 31)) & 1) === 1;
}

/** The song position heard at `rustNowUs` (Rust's clock, see `clockOffsetUs`). */
export function positionAt(telemetry: Telemetry, rustNowUs: number): number | null {
  const p = telemetry.position;
  return p === null ? null : p.tick + (rustNowUs - telemetry.sentUs) * p.ticksPerUs;
}
