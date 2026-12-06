// The levels on the screen belong to what they meter (a track, a vocal input, a folder, a return), not to a place in the telemetry.
import { describe, expect, it } from "vitest";
import type { MicMeter, Telemetry } from "../../src/bridge";
import { dbToLength, peakToDb } from "../../src/gl/level";
import { Levels, trackChannel } from "../../src/gl/levels";

const telemetry = (over: Partial<Telemetry> = {}): Telemetry => ({
  seq: 0,
  sentUs: 0,
  keys: new Uint32Array(4),
  lastVelocity: 0,
  sustain: 0,
  modulation: 0,
  running: true,
  masterClipped: false,
  pitchBend: 0,
  loadPermille: 0,
  masterPeak: [0, 0],
  position: null,
  returnPeaks: new Float32Array(4),
  trackPeaks: new Float32Array(0),
  mics: [],
  masterReductionDb: 0,
  spectrum: new Uint8Array(24),
  lufsShort: null,
  lufsIntegrated: null,
  truePeakDb: null,
  referenceSpectrum: null,
  ...over,
});

const peaks = (...values: number[]) => new Float32Array(values.flatMap((v) => [v, v]));
const mic = (track: number, peak: number): MicMeter => ({ track, peak: [peak, peak], clipped: false, stereo: true, pitch: null });

describe("a meter keeps the level of what it meters", () => {
  it("after a track is deleted, the track that takes its place shows neither its level nor its clip mark", () => {
    const levels = new Levels();
    levels.setOwners([10, 20], []);
    // Track 10 (first) clips; track 20 is silent.
    levels.onTelemetry(telemetry({ trackPeaks: peaks(1.2, 0) }), 1000);
    expect(levels.bar(trackChannel(0), 1000).clipped).toBe(true);
    // Track 10 is deleted: track 20 is first now, still silent.
    levels.setOwners([20], []);
    levels.onTelemetry(telemetry({ trackPeaks: peaks(0) }), 1020);
    expect(levels.bar(trackChannel(0), 1020)).toEqual({ length: 0, clipped: false });
    levels.onTelemetry(telemetry({ trackPeaks: peaks(0) }), 2900);
    expect(levels.bar(trackChannel(0), 2900)).toEqual({ length: 0, clipped: false });
  });

  it("two tracks swap: their bars go with them, and from the next frame each shows only what that frame says of it", () => {
    const levels = new Levels();
    levels.setOwners([10, 20], []);
    levels.onTelemetry(telemetry({ trackPeaks: peaks(1.2, 0.25) }), 1000);
    const loud = levels.bar(trackChannel(0), 1000);
    const quiet = levels.bar(trackChannel(1), 1000);
    expect([loud.clipped, quiet.clipped]).toEqual([true, false]);
    levels.setOwners([20, 10], []);
    expect(levels.bar(trackChannel(0), 1000)).toEqual(quiet);
    expect(levels.bar(trackChannel(1), 1000)).toEqual(loud);
    levels.onTelemetry(telemetry({ trackPeaks: peaks(0, 0.5) }), 1020);
    expect(levels.bar(trackChannel(0), 1020)).toEqual({ length: 0, clipped: false });
    expect(levels.bar(trackChannel(1), 1020)).toEqual({ length: dbToLength(peakToDb(0.5)), clipped: false });
  });

  it("two tracks swap and a frame of the new order comes before the song in that order: neither meter keeps what that frame put on it", () => {
    const levels = new Levels();
    levels.setOwners([10, 20], []);
    levels.onTelemetry(telemetry({ trackPeaks: peaks(0, 0) }), 1000);
    // Rust has the order 20, 10 already, and track 10 clips; the screen still has 10, 20.
    levels.onTelemetry(telemetry({ trackPeaks: peaks(0, 1.2) }), 1017);
    levels.setOwners([20, 10], []);
    levels.onTelemetry(telemetry({ trackPeaks: peaks(0, 1.2) }), 1034);
    expect(levels.bar(trackChannel(0), 1034)).toEqual({ length: 0, clipped: false });
    expect(levels.bar(trackChannel(1), 1034).clipped).toBe(true);
    levels.onTelemetry(telemetry({ trackPeaks: peaks(0, 0) }), 1900);
    expect(levels.bar(trackChannel(0), 1900)).toEqual({ length: 0, clipped: false });
  });

  it("a track deleted: the tracks after it keep their levels and clip marks at their new places", () => {
    const levels = new Levels();
    levels.setOwners([10, 20, 30], []);
    levels.onTelemetry(telemetry({ trackPeaks: peaks(0, 1.2, 0.5) }), 1000);
    const t20 = levels.bar(trackChannel(1), 1000);
    const t30 = levels.bar(trackChannel(2), 1000);
    levels.setOwners([20, 30], []);
    levels.onTelemetry(telemetry({ trackPeaks: peaks(0, 0) }), 1020);
    expect(levels.bar(trackChannel(0), 1020).clipped).toBe(t20.clipped);
    expect(levels.bar(trackChannel(0), 1020).length).toBeGreaterThan(levels.bar(trackChannel(1), 1020).length);
    expect(levels.bar(trackChannel(1), 1020).length).toBeGreaterThan(0);
    expect(levels.bar(trackChannel(1), 1020).length).toBeLessThanOrEqual(t30.length);
  });

  it("a track added in the middle starts silent; the tracks around it, the vocal inputs, the folders and the returns after them keep their levels", () => {
    const levels = new Levels();
    levels.setOwners([10, 20], [900]);
    levels.onTelemetry(
      telemetry({ trackPeaks: peaks(0.5, 1.2), mics: [mic(20, 0.25)], folderPeaks: peaks(0.125), moreReturnPeaks: peaks(1.1) }),
      1000,
    );
    const before = {
      t10: levels.bar(trackChannel(0), 1000),
      t20: levels.bar(trackChannel(1), 1000),
      mic: levels.bar(levels.micChannel(20), 1000),
      folder: levels.bar(levels.folderChannel(0), 1000),
      c: levels.bar(levels.returnChannel(2), 1000),
    };
    expect(before.t20.clipped).toBe(true);
    expect(before.c.clipped).toBe(true);
    levels.setOwners([10, 15, 20], [900]);
    expect(levels.bar(trackChannel(0), 1000)).toEqual(before.t10);
    expect(levels.bar(trackChannel(1), 1000)).toEqual({ length: 0, clipped: false });
    expect(levels.bar(trackChannel(2), 1000)).toEqual(before.t20);
    expect(levels.bar(levels.micChannel(20), 1000)).toEqual(before.mic);
    expect(levels.bar(levels.folderChannel(0), 1000)).toEqual(before.folder);
    expect(levels.bar(levels.returnChannel(2), 1000)).toEqual(before.c);
    // The next frame has the new track, silent: nothing of the others lands on it.
    levels.onTelemetry(
      telemetry({ trackPeaks: peaks(0.5, 0, 1.2), mics: [mic(20, 0.25)], folderPeaks: peaks(0.125), moreReturnPeaks: peaks(1.1) }),
      1020,
    );
    expect(levels.bar(trackChannel(1), 1020)).toEqual({ length: 0, clipped: false });
    expect(levels.bar(levels.returnChannel(2), 1020)).toEqual(before.c);
  });

  it("a return removed: the meters before it keep their levels, and it starts silent when it comes back", () => {
    const levels = new Levels();
    levels.setOwners([10], []);
    // Returns C and D; D clips.
    levels.onTelemetry(telemetry({ trackPeaks: peaks(0.5), moreReturnPeaks: peaks(0.25, 1.2) }), 1000);
    const track = levels.bar(trackChannel(0), 1000);
    const c = levels.bar(levels.returnChannel(2), 1000);
    expect(levels.bar(levels.returnChannel(3), 1000).clipped).toBe(true);
    // D is removed.
    levels.onTelemetry(telemetry({ trackPeaks: peaks(0.5), moreReturnPeaks: peaks(0.25) }), 1000);
    expect(levels.returnChannel(3)).toBe(-1);
    expect(levels.bar(trackChannel(0), 1000)).toEqual(track);
    expect(levels.bar(levels.returnChannel(2), 1000)).toEqual(c);
    // A return D again, silent: not the old one's level or clip mark.
    levels.onTelemetry(telemetry({ trackPeaks: peaks(0.5), moreReturnPeaks: peaks(0.25, 0) }), 1020);
    expect(levels.bar(levels.returnChannel(3), 1020)).toEqual({ length: 0, clipped: false });
  });

  it("a folder added before another: the other keeps its level and clip mark, the new one starts silent, the returns after them stay", () => {
    const levels = new Levels();
    levels.setOwners([10], [901]);
    levels.onTelemetry(telemetry({ trackPeaks: peaks(0), folderPeaks: peaks(1.2), moreReturnPeaks: peaks(0.25) }), 1000);
    const folder = levels.bar(levels.folderChannel(0), 1000);
    const c = levels.bar(levels.returnChannel(2), 1000);
    expect(folder.clipped).toBe(true);
    levels.setOwners([10], [900, 901]);
    levels.onTelemetry(telemetry({ trackPeaks: peaks(0), folderPeaks: peaks(0, 0), moreReturnPeaks: peaks(0.25) }), 1000);
    expect(levels.bar(levels.folderChannel(0), 1000)).toEqual({ length: 0, clipped: false });
    expect(levels.bar(levels.folderChannel(1), 1000)).toEqual(folder);
    expect(levels.bar(levels.returnChannel(2), 1000)).toEqual(c);
  });

  it("a frame laid out for another count of tracks or folders (it left Rust before or after the change) reads as silence there: no bar rises, no clip mark", () => {
    const levels = new Levels();
    levels.setOwners([10, 20], [900]);
    levels.onTelemetry(telemetry({ trackPeaks: peaks(0, 0), folderPeaks: peaks(0) }), 1000);
    levels.setOwners([20], [900]);
    // Still the old order: track 10 first, clipping; the folder too, as two folders.
    levels.onTelemetry(telemetry({ trackPeaks: peaks(1.2, 0), folderPeaks: peaks(1.2, 1.2), mics: [mic(20, 0.5)] }), 1020);
    expect(levels.bar(trackChannel(0), 1020)).toEqual({ length: 0, clipped: false });
    expect(levels.bar(levels.folderChannel(0), 1020)).toEqual({ length: 0, clipped: false });
    // The input of a vocal track says which track it is: read as it comes.
    expect(levels.bar(levels.micChannel(20), 1020).length).toBeGreaterThan(0);
    // The frames of the new order are read.
    levels.onTelemetry(telemetry({ trackPeaks: peaks(0.5), folderPeaks: peaks(0.5) }), 1040);
    expect(levels.bar(trackChannel(0), 1040).length).toBeGreaterThan(0);
    expect(levels.bar(levels.folderChannel(0), 1040).length).toBeGreaterThan(0);
  });
});

describe("「いまの大きさ」 of the sound settings (Telemetry.inputLevel)", () => {
  it("both channels carry the input's level and its clip mark, after the returns; none while the telemetry has no level", () => {
    const levels = new Levels();
    levels.setOwners([10], [900]);
    levels.onTelemetry(telemetry({ trackPeaks: peaks(0.5), folderPeaks: peaks(0.25), moreReturnPeaks: peaks(0.125) }), 1000);
    expect(levels.inputChannel()).toBe(-1);
    const track = levels.bar(trackChannel(0), 1000);
    const c = levels.bar(levels.returnChannel(2), 1000);

    levels.onTelemetry(
      telemetry({ trackPeaks: peaks(0.5), folderPeaks: peaks(0.25), moreReturnPeaks: peaks(0.125), inputLevel: { peak: 0.5, clipped: false } }),
      1000,
    );
    const at = levels.inputChannel();
    expect(at).toBe(levels.returnChannel(2) + 2);
    const half = { length: dbToLength(peakToDb(0.5)), clipped: false };
    expect([levels.bar(at, 1000), levels.bar(at + 1, 1000)]).toEqual([half, half]);
    // The others keep theirs.
    expect(levels.bar(trackChannel(0), 1000)).toEqual(track);
    expect(levels.bar(levels.returnChannel(2), 1000)).toEqual(c);

    levels.onTelemetry(telemetry({ trackPeaks: peaks(0.5), folderPeaks: peaks(0.25), moreReturnPeaks: peaks(0.125), inputLevel: { peak: 0.25, clipped: true } }), 1020);
    expect(levels.bar(at, 1020).clipped).toBe(true);
    expect(levels.bar(at + 1, 1020).clipped).toBe(true);
    // It falls as the other meters do.
    expect(levels.bar(at, 1020).length).toBeGreaterThan(dbToLength(peakToDb(0.25)));

    // The dialog closed: no level; when it opens again the bar starts silent, with no clip mark.
    levels.onTelemetry(telemetry({ trackPeaks: peaks(0.5), folderPeaks: peaks(0.25), moreReturnPeaks: peaks(0.125) }), 1040);
    expect(levels.inputChannel()).toBe(-1);
    levels.onTelemetry(telemetry({ trackPeaks: peaks(0.5), folderPeaks: peaks(0.25), moreReturnPeaks: peaks(0.125), inputLevel: { peak: 0, clipped: false } }), 1060);
    expect(levels.bar(levels.inputChannel(), 1060)).toEqual({ length: 0, clipped: false });
  });
});
