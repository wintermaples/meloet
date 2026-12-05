// Key → screen timing for development. Off unless Rust says so.

export interface KeyRecord {
  note: number;
  /** When Rust received the key: CLOCK_MONOTONIC, microseconds. */
  tUs: number;
  /** performance.now() when the Event reached JS. */
  recvMs: number;
  /** Timestamp of the animation frame that drew the key lit; null until then. */
  drawMs: number | null;
  /**
   * performance.now() when that frame's callback started; null until then. Chromium stamps a frame with its begin time, which
   * can be before the key reached JS; this is when the frame really ran.
   */
  callbackMs: number | null;
}

export interface MeasureDeps {
  /** The clock offset and the round trip it was taken from (`clockSample` of the bridge). */
  clockSample(): Promise<{ offsetUs: number; roundTripMs: number }>;
  report(name: string, json: string): Promise<void>;
  now(): number;
}

export const REPORT_NAME = "key-to-screen.json";
const REPORT_EVERY_MS = 2000;
const CLOCK_EVERY_MS = 10000;
const KEEP = 5000;

export class KeyToScreen {
  private readonly keys: KeyRecord[] = [];
  private firstUndrawn = 0;
  /** `rustUs ≈ ms * 1000 + offsetUs` for recvMs, drawMs and callbackMs. Null until the clocks are compared. */
  private offsetUs: number | null = null;
  private offsetAtMs = -Infinity;
  /** Both clocks are CLOCK_MONOTONIC, so the offset does not move: a later sample replaces it
   * only when its round trip is as short (a busy page holds one way of a round trip longer). */
  private roundTripMs = Infinity;
  private comparedAtMs = -Infinity;
  private sent = 0;
  private timer = 0;

  constructor(private readonly deps: MeasureDeps) {}

  start(): void {
    void this.tick();
    this.timer = window.setInterval(() => void this.tick(), REPORT_EVERY_MS);
  }

  stop(): void {
    clearInterval(this.timer);
  }

  noteOn(note: number, tUs: number): void {
    if (this.keys.length >= KEEP) return;
    this.keys.push({ note, tUs, recvMs: this.deps.now(), drawMs: null, callbackMs: null });
  }

  /** Every key received before this frame is on the screen after it. `callbackMs`: when the frame's callback started. */
  drawn(frameMs: number, callbackMs: number): void {
    for (; this.firstUndrawn < this.keys.length; this.firstUndrawn++) {
      const k = this.keys[this.firstUndrawn]!;
      k.drawMs = frameMs;
      k.callbackMs = callbackMs;
    }
  }

  json(): string {
    return JSON.stringify({
      offsetUs: this.offsetUs,
      offsetAtMs: this.offsetAtMs,
      offsetRoundTripMs: this.offsetUs === null ? null : this.roundTripMs,
      keys: this.keys,
    });
  }

  async tick(): Promise<void> {
    const now = this.deps.now();
    if (now - this.comparedAtMs >= CLOCK_EVERY_MS) {
      try {
        const sample = await this.deps.clockSample();
        this.comparedAtMs = now;
        if (sample.roundTripMs <= this.roundTripMs) {
          this.offsetUs = sample.offsetUs;
          this.offsetAtMs = now;
          this.roundTripMs = sample.roundTripMs;
        }
      } catch {
        // Not connected yet; the next tick tries again.
      }
    }
    if (this.keys.length === this.sent) return;
    const count = this.keys.length;
    try {
      await this.deps.report(REPORT_NAME, this.json());
      this.sent = count;
    } catch {
      // Sent again with the next tick.
    }
  }
}
