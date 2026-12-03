// Development only (MELOET_UI_SCRIPT with mix-* parts): scrolls the mixer's strips sideways the way a smooth scroll does,
// so that the frame profile (gl/profile.ts) can be read while the strips move under the pinned master.
//   mix-scroll:N  N steps of STEP_PX, one each animation frame (turns at the ends). The box's own scroll events go
//                 through the page as a person's would (the meters' copies move with the strips; a copy is drawn
//                 again when a strip comes into view or leaves it).
// A synthetic wheel does not scroll a box, so the step sets scrollLeft, as hist-scroll sets scrollTop.
// The record has the shape of script.ts, so ui_script_summary.py reads it.

import { SCRIPT_REPORT, type Clock, type PartRecord, type ScriptPart, type ScriptRecord, type Step } from "./script";

export interface MixerTarget {
  /** The page has a state. */
  ready(): boolean;
  /** The box of the strips that scroll sideways (left of the pinned master). */
  strips(): HTMLElement | null;
}

const READY_LIMIT_MS = 60000;
const SETTLE_MS = 1500;
const PART_GAP_MS = 1000;
const MARK_EVERY = 100;
/** CSS px a step moves: about what one notch of a smooth wheel moves in a frame. */
export const STEP_PX = 24;

export class MixerScript {
  private stopped = false;
  readonly record: ScriptRecord;
  private direction = 1;

  constructor(
    text: string,
    private readonly parts: ScriptPart[],
    private readonly target: MixerTarget,
    private readonly clock: Clock,
    private readonly report: (name: string, json: string) => Promise<void>,
  ) {
    this.record = { script: text, done: false, error: null, parts: [] };
  }

  stop(): void {
    this.stopped = true;
  }

  async run(): Promise<void> {
    try {
      const limit = this.clock.now() + READY_LIMIT_MS;
      while (!(this.target.ready() && (this.target.strips()?.clientWidth ?? 0) > 0)) {
        if (this.stopped) return;
        if (this.clock.now() > limit) throw new Error("the mixer did not show its strips");
        await this.clock.wait(200);
      }
      await this.clock.wait(SETTLE_MS);
      for (const part of this.parts) {
        if (this.stopped) return;
        if (part.kind !== "mixScroll") throw new Error(`${part.kind} is not a mixer part`);
        const rec: PartRecord = { kind: part.kind, count: part.count, startMs: this.clock.now(), endMs: 0, steps: [], frameGapsMs: [], marks: [] };
        this.record.parts.push(rec);
        let last: number | null = null;
        const stopFrames = this.clock.everyFrame((ms) => {
          if (last !== null) rec.frameGapsMs.push(Math.round((ms - last) * 100) / 100);
          last = ms;
        });
        try {
          for (let i = 0; i < part.count && !this.stopped; i++) {
            rec.steps.push(await this.scroll());
            await this.clock.frame();
            if ((i + 1) % MARK_EVERY === 0 || i + 1 === part.count) {
              rec.marks.push({ done: i + 1, atMs: this.clock.now(), wallMs: this.clock.wall() });
              await this.send();
            }
          }
        } finally {
          stopFrames();
        }
        rec.endMs = this.clock.now();
        await this.clock.wait(PART_GAP_MS);
      }
      this.record.done = true;
    } catch (e) {
      this.record.error = String(e);
    }
    await this.send();
  }

  private async send(): Promise<void> {
    try {
      await this.report(SCRIPT_REPORT, JSON.stringify(this.record));
    } catch {
      // The next report carries it.
    }
  }

  private async scroll(): Promise<Step> {
    const box = this.target.strips();
    if (!box) throw new Error("the mixer is not open");
    if (box.scrollWidth <= box.clientWidth) throw new Error("the mixer's strips fit: nothing scrolls sideways (give a song with more tracks)");
    const before = box.scrollLeft;
    const atMs = this.clock.now();
    box.scrollLeft = before + this.direction * STEP_PX;
    if (box.scrollLeft === before) {
      this.direction = -this.direction;
      box.scrollLeft = before + this.direction * STEP_PX;
    }
    await this.clock.settle();
    return { atMs, inputMs: this.clock.now() - atMs, changed: box.scrollLeft !== before };
  }
}
