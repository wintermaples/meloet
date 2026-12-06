import type { MicMeter, Telemetry } from "../bridge";
import type { BarLevel } from "./paint";
import { CLIP_HOLD_MS } from "./dims";
import { dbToLength, fall, peakToDb } from "./level";

const FIXED_CHANNELS = 6;
/** The first channel (left; the right one follows) of each thing that has a level. */
export const MASTER_CHANNEL = 0;
export const RETURN_A_CHANNEL = 2;
export const RETURN_B_CHANNEL = 4;
/** Track i (in the order of the song, which is that of the telemetry). */
export const trackChannel = (i: number) => FIXED_CHANNELS + 2 * i;

const NONE = new Float32Array(0);
const FIXED_OWNERS = ["master", "rA", "rB"];

/**
 * The levels on the screen, by channel: the master, returns A and B, the tracks, the inputs of the vocal tracks
 * (`Telemetry.mics`), the folders' buses, the returns after B, and the input's level of the sound settings while the
 * telemetry carries it (`Telemetry.inputLevel`, the same in both channels). A pair of channels keeps the level and clip mark of what it
 * meters (its owner), not of its place in the telemetry: when the places change, each owner's values go to its new place.
 *
 * Rust takes the new order for the telemetry before the screen gets the song in that order, so frames of either order come
 * around a change. One laid out for another count of tracks or folders reads as silence there. One of the same count cannot
 * be told apart: where owners only changed places, those that moved show only what the next frame says of them.
 */
export class Levels {
  /** `TrackView.id` in the order of the song; null until told (each place of the telemetry is then an owner of its own). */
  private trackIds: readonly number[] | null = null;
  /** `FolderView.id` in the order of `SongView.folders`; null as `trackIds`. */
  private folderIds: readonly number[] | null = null;
  private micTracks: readonly number[] = [];
  private moreCount = 0;
  private inputOn = false;
  /** The owner of each pair of channels. */
  private owners: readonly string[] = FIXED_OWNERS;
  private trackCount = 0;
  private micFrom = FIXED_CHANNELS;
  private folderFrom = FIXED_CHANNELS;
  private folderCount = 0;
  private moreFrom = FIXED_CHANNELS;
  private inputFrom = FIXED_CHANNELS;
  private target = new Float64Array(FIXED_CHANNELS).fill(-Infinity);
  private shown = new Float64Array(FIXED_CHANNELS).fill(-Infinity);
  private clipUntil = new Float64Array(FIXED_CHANNELS).fill(-Infinity);
  /** 1: the channel's level and clip mark are set again from the next frame alone. */
  private fresh = new Uint8Array(FIXED_CHANNELS);
  private lastMs = 0;

  /** What the telemetry's track and folder levels are of, in their order. Lays the channels out again only when it changes. */
  setOwners(tracks: readonly number[] | null, folders: readonly number[] | null): void {
    if (sameIds(tracks, this.trackIds) && sameIds(folders, this.folderIds)) return;
    const moved = new Set<string>();
    movedIn(this.trackIds, tracks, "t", moved);
    movedIn(this.folderIds, folders, "f", moved);
    this.trackIds = tracks && [...tracks];
    this.folderIds = folders && [...folders];
    this.layOut(this.trackCount, this.folderCount, moved);
  }

  /**
   * Lays the channels out for the owners of now: an owner that had channels takes its values with it (those in `moved`
   * only until the next frame); a new one starts silent with no clip mark. `tracks` and `folders`: the counts to take where
   * the owners were not told.
   */
  private layOut(tracks: number, folders: number, moved: ReadonlySet<string> = new Set()): void {
    const trackIds = this.trackIds;
    const folderIds = this.folderIds;
    const trackCount = trackIds ? trackIds.length : tracks;
    const folderCount = folderIds ? folderIds.length : folders;
    const owners = [...FIXED_OWNERS];
    for (let i = 0; i < trackCount; i++) owners.push(trackIds ? `t${trackIds[i]}` : `t#${i}`);
    for (const track of this.micTracks) owners.push(`mic${track}`);
    for (let i = 0; i < folderCount; i++) owners.push(folderIds ? `f${folderIds[i]}` : `f#${i}`);
    for (let i = 0; i < this.moreCount; i++) owners.push(`r${i + 2}`);
    if (this.inputOn) owners.push("in");

    const was = new Map<string, number>();
    this.owners.forEach((owner, i) => was.set(owner, 2 * i));
    const target = new Float64Array(2 * owners.length).fill(-Infinity);
    const shown = new Float64Array(2 * owners.length).fill(-Infinity);
    const clipUntil = new Float64Array(2 * owners.length).fill(-Infinity);
    const fresh = new Uint8Array(2 * owners.length);
    owners.forEach((owner, i) => {
      const from = was.get(owner);
      if (from === undefined) return;
      for (let k = 0; k < 2; k++) {
        target[2 * i + k] = this.target[from + k]!;
        shown[2 * i + k] = this.shown[from + k]!;
        clipUntil[2 * i + k] = this.clipUntil[from + k]!;
        fresh[2 * i + k] = moved.has(owner) ? 1 : this.fresh[from + k]!;
      }
    });
    this.owners = owners;
    this.target = target;
    this.shown = shown;
    this.clipUntil = clipUntil;
    this.fresh = fresh;
    this.trackCount = trackCount;
    this.micFrom = trackChannel(trackCount);
    this.folderFrom = this.micFrom + 2 * this.micTracks.length;
    this.folderCount = folderCount;
    this.moreFrom = this.folderFrom + 2 * folderCount;
    this.inputFrom = this.moreFrom + 2 * this.moreCount;
  }

  private put(c: number, peak: number, clipped: boolean, nowMs: number): void {
    if (this.fresh[c]) {
      this.fresh[c] = 0;
      this.shown[c] = -Infinity;
      this.clipUntil[c] = -Infinity;
    }
    const db = peakToDb(peak);
    this.target[c] = db;
    if (db > this.shown[c]!) this.shown[c] = db;
    if (peak > 1 || clipped) this.clipUntil[c] = nowMs + CLIP_HOLD_MS;
  }

  onTelemetry(t: Telemetry, nowMs: number): void {
    this.advance(nowMs);
    const mics = t.mics ?? [];
    const folders = t.folderPeaks ?? NONE;
    const more = t.moreReturnPeaks ?? NONE;
    const frameTracks = t.trackPeaks.length >> 1;
    const frameFolders = folders.length >> 1;
    let moved = (!this.trackIds && frameTracks !== this.trackCount) || (!this.folderIds && frameFolders !== this.folderCount);
    if (more.length >> 1 !== this.moreCount) {
      this.moreCount = more.length >> 1;
      moved = true;
    }
    if (!sameMics(mics, this.micTracks)) {
      this.micTracks = mics.map((m) => m.track);
      moved = true;
    }
    const input = t.inputLevel ?? null;
    if ((input !== null) !== this.inputOn) {
      this.inputOn = input !== null;
      moved = true;
    }
    if (moved) this.layOut(frameTracks, frameFolders);

    for (let c = 0; c < FIXED_CHANNELS; c++) {
      if (c < 2) this.put(c, t.masterPeak[c]!, t.masterClipped, nowMs);
      else this.put(c, t.returnPeaks[c - 2]!, false, nowMs);
    }
    const tracks = frameTracks === this.trackCount ? t.trackPeaks : null;
    for (let k = 0; k < 2 * this.trackCount; k++) this.put(FIXED_CHANNELS + k, tracks ? tracks[k]! : 0, false, nowMs);
    for (let i = 0; i < mics.length; i++) {
      const m = mics[i]!;
      this.put(this.micFrom + 2 * i, m.peak[0], m.clipped, nowMs);
      this.put(this.micFrom + 2 * i + 1, m.peak[1], m.clipped, nowMs);
    }
    const bus = frameFolders === this.folderCount ? folders : null;
    for (let k = 0; k < 2 * this.folderCount; k++) this.put(this.folderFrom + k, bus ? bus[k]! : 0, false, nowMs);
    for (let k = 0; k < more.length; k++) this.put(this.moreFrom + k, more[k]!, false, nowMs);
    if (input) {
      this.put(this.inputFrom, input.peak, input.clipped, nowMs);
      this.put(this.inputFrom + 1, input.peak, input.clipped, nowMs);
    }
  }

  /** The left channel of the input's level of the sound settings; -1 while the telemetry does not carry it. */
  inputChannel(): number {
    return this.inputOn ? this.inputFrom : -1;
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

function sameIds(a: readonly number[] | null, b: readonly number[] | null): boolean {
  if (a === null || b === null) return a === b;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
  return true;
}

/** Adds to `out` the owners that are at another place of a list as long as before (`mark` + id). */
function movedIn(was: readonly number[] | null, now: readonly number[] | null, mark: string, out: Set<string>): void {
  if (!was || !now || was.length !== now.length) return;
  for (let i = 0; i < now.length; i++) if (was[i] !== now[i]) out.add(mark + now[i]);
}

function sameMics(mics: readonly MicMeter[], tracks: readonly number[]): boolean {
  if (mics.length !== tracks.length) return false;
  for (let i = 0; i < mics.length; i++) if (mics[i]!.track !== tracks[i]) return false;
  return true;
}
