import type { Telemetry } from "../bridge";
import type { BarLevel } from "./paint";
import { CLIP_HOLD_MS } from "./dims";
import { dbToLength, fall, peakToDb } from "./level";

const FIXED_CHANNELS = 6;
/** The first channel (left; the right one follows) of each thing that has a level. */
export const MASTER_CHANNEL = 0;
export const RETURN_A_CHANNEL = 2;
export const RETURN_B_CHANNEL = 4;
/** Track i (in the order of the telemetry). */
export const trackChannel = (i: number) => FIXED_CHANNELS + 2 * i;

/** The levels on the screen, by channel. The inputs of the vocal tracks (`Telemetry.mics`) follow the tracks, the folders' buses (round 13 P1) follow them, and the returns after B (round 14 M1) come last. */
export class Levels {
  private micTracks: readonly number[] = [];
  private micFrom = FIXED_CHANNELS;
  private folderFrom = FIXED_CHANNELS;
  private folderCount = 0;
  private moreFrom = FIXED_CHANNELS;
  private moreCount = 0;
  private target = new Float64Array(FIXED_CHANNELS).fill(-Infinity);
  private shown = new Float64Array(FIXED_CHANNELS).fill(-Infinity);
  private clipUntil = new Float64Array(FIXED_CHANNELS).fill(-Infinity);
  private lastMs = 0;

  private resize(channels: number): void {
    if (channels === this.target.length) return;
    const grow = (old: Float64Array) => {
      const next = new Float64Array(channels).fill(-Infinity);
      next.set(old.subarray(0, Math.min(old.length, channels)));
      return next;
    };
    this.target = grow(this.target);
    this.shown = grow(this.shown);
    this.clipUntil = grow(this.clipUntil);
  }

  onTelemetry(t: Telemetry, nowMs: number): void {
    this.advance(nowMs);
    const micFrom = FIXED_CHANNELS + t.trackPeaks.length;
    const mics = t.mics ?? [];
    if (mics.length !== this.micTracks.length || mics.some((m, i) => m.track !== this.micTracks[i])) this.micTracks = mics.map((m) => m.track);
    this.micFrom = micFrom;
    const folderFrom = micFrom + 2 * mics.length;
    const folders = t.folderPeaks ?? new Float32Array(0);
    this.folderFrom = folderFrom;
    this.folderCount = folders.length >> 1;
    const moreFrom = folderFrom + folders.length;
    const more = t.moreReturnPeaks ?? new Float32Array(0);
    this.moreFrom = moreFrom;
    this.moreCount = more.length >> 1;
    this.resize(moreFrom + more.length);
    for (let c = 0; c < this.target.length; c++) {
      const mic = c >= micFrom && c < folderFrom ? mics[(c - micFrom) >> 1]! : null;
      const peak = c >= moreFrom
        ? more[c - moreFrom]!
        : c >= folderFrom
        ? folders[c - folderFrom]!
        : mic
        ? mic.peak[(c - micFrom) & 1]!
        : c < 2
          ? t.masterPeak[c]!
          : c < FIXED_CHANNELS
            ? t.returnPeaks[c - 2]!
            : t.trackPeaks[c - FIXED_CHANNELS]!;
      const db = peakToDb(peak);
      this.target[c] = db;
      if (db > this.shown[c]!) this.shown[c] = db;
      if (peak > 1 || (c < 2 && t.masterClipped) || mic?.clipped) this.clipUntil[c] = nowMs + CLIP_HOLD_MS;
    }
  }

  /** The left channel of the input of a vocal track (by `TrackView.id`); -1 while it is not metered. */
  micChannel(track: number): number {
    const i = this.micTracks.indexOf(track);
    return i < 0 ? -1 : this.micFrom + 2 * i;
  }

  /** The left channel of the bus of the folder at `index` of `SongView.folders`; -1 for one that is not metered. */
  folderChannel(index: number): number {
    return index >= 0 && index < this.folderCount ? this.folderFrom + 2 * index : -1;
  }

  /** The left channel of the return at place `index` of the letters (0 is A); -1 for one that is not metered. */
  returnChannel(index: number): number {
    if (index === 0) return RETURN_A_CHANNEL;
    if (index === 1) return RETURN_B_CHANNEL;
    return index >= 2 && index - 2 < this.moreCount ? this.moreFrom + 2 * (index - 2) : -1;
  }

  /** Lets the shown levels fall up to `nowMs`. Returns whether any is still falling. */
  advance(nowMs: number): boolean {
    const dt = Math.max(0, nowMs - this.lastMs);
    this.lastMs = nowMs;
    let falling = false;
    for (let c = 0; c < this.shown.length; c++) {
      const next = fall(this.shown[c]!, this.target[c]!, dt);
      this.shown[c] = next;
      if (next > this.target[c]!) falling = true;
    }
    return falling;
  }

  /** `toLength`: the scale (the mic meter has its own). */
  bar(channel: number, nowMs: number, toLength: (db: number) => number = dbToLength): BarLevel {
    if (channel >= this.shown.length) return { length: 0, clipped: false };
    return { length: toLength(this.shown[channel]!), clipped: nowMs < this.clipUntil[channel]! };
  }

  /** When the next clip mark goes out, or null when none is lit. */
  nextClipEnd(nowMs: number): number | null {
    let end: number | null = null;
    for (const until of this.clipUntil) {
      if (until > nowMs && (end === null || until < end)) end = until;
    }
    return end;
  }
}
