// The input meter's live readings (the held notes, velocity, the pedal, the wheels, the octave of 「キーで弾く」) keep their
// room: while keys, the pedal and the wheels move, what the row folds and every part of the row but the readings' own text and
// colour stay as they are, at each width around the place where 「キーで弾く」 comes and goes (docs/architecture.md 10).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState } from "../../../src/bridge";
import { fakeScene } from "../../../scenes";
import InputMeter from "../../../src/features/input/InputMeter.svelte";
import { charCount } from "../../../src/features/input/meterFit";
import { OCTAVE_HIGHEST, OCTAVE_LOWEST, typedKeys } from "../../../src/features/input/typed.svelte";
import { useLanguage } from "../../../src/text";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
const observed: (() => void)[] = [];
const RealObserver = globalThis.ResizeObserver;
beforeEach(() => {
  app.reset();
  target = document.createElement("div");
  document.body.append(target);
  // The row measures again when its hidden copy changes size: here it measures after every step, whether it changed or not.
  globalThis.ResizeObserver = class {
    constructor(cb: () => void) {
      observed.push(cb);
    }
    observe(): void {}
    unobserve(): void {}
    disconnect(): void {}
  } as unknown as typeof ResizeObserver;
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  observed.length = 0;
  globalThis.ResizeObserver = RealObserver;
  typedKeys.octave = 3;
  useLanguage("ja");
  target.remove();
  document.body.innerHTML = "";
  vi.restoreAllMocks();
});

// jsdom lays nothing out. Here text takes room as in a browser: CELL px a character. A part of the hidden copy is as wide as
// its text, and so is the copy; the row is `row` wide (no gaps, no padding), each half of the split form half of it.
const CELL = 8;
const wide = (el: Element) => charCount((el.textContent ?? "").replace(/\s+/g, " ").trim()) * CELL;
function layout(row: () => number): void {
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockImplementation(function (this: HTMLElement) {
    return this.dataset.part && this.closest(".ruler") ? wide(this) : 0;
  });
  vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockImplementation(function (this: HTMLElement) {
    return this.classList.contains("ruler") ? wide(this) : 0;
  });
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(function (this: HTMLElement) {
    if (this.closest(".ruler")) return 0;
    if (this.classList.contains("meter")) return row();
    return this.dataset.part === "left" || this.dataset.part === "right" ? row() / 2 : 0;
  });
}

const scene = (name: string, meter: "slim" | "full"): AppState => {
  const s = structuredClone(fakeScene(name)!.state);
  s.workspace.layout.meter = meter;
  return s;
};
function show(state: AppState): void {
  if (mounted) unmount(mounted);
  observed.length = 0;
  app.setState(state);
  mounted = mount(InputMeter, { target });
  flushSync();
  measure();
}
function measure(): void {
  for (const cb of observed) cb();
  flushSync();
}

const ROW = ".meter:not(.ruler)";
const inRow = (el: Node) => el instanceof Element ? el.closest(".ruler") === null : el.parentElement?.closest(".ruler") === null;
/** The parts that can leave the row, and the name field's width: what the row folds. */
function folded(): string {
  const row = document.querySelector(ROW)!;
  const here = (test: string) => [...row.querySelectorAll(`[data-test="${test}"]`)].some(inRow);
  const parts = ["typed-keys", "typed-octave", "arp", "sustain", "pitch-bend", "modulation", "meter-right", "meter-overflow", "tuner-part", "tuner-reading", "mic-monitor", "monitor-fx-open"];
  const who = [...row.querySelectorAll<HTMLElement>(".who")].filter(inRow).map((w) => w.style.width || w.style.maxWidth);
  const keys = [...row.querySelectorAll<HTMLElement>(".keys")].filter(inRow).map((k) => `keys${k.classList.contains("narrow") ? "-narrow" : ""}`);
  return [...parts.filter(here), ...who, ...keys].join(" ");
}

/** What may change in the row while playing: the text of a reading, and its colour (its class). */
function allowed(m: MutationRecord): boolean {
  if (!inRow(m.target)) return true;
  const reading = (m.target instanceof Element ? m.target : m.target.parentElement)?.closest(".value");
  if (!reading) return false;
  return m.type === "characterData" || (m.type === "attributes" && m.attributeName === "class");
}

const nodeName = (n: Node) => (n instanceof HTMLElement ? n.dataset.test ?? n.dataset.part ?? n.className : n.nodeName);
const described = (m: MutationRecord) =>
  `${m.type} ${m.attributeName ?? ""} on ${nodeName(m.target)}${[...m.addedNodes].map((n) => ` +${nodeName(n)}`).join("")}${[...m.removedNodes].map((n) => ` -${nodeName(n)}`).join("")}`;

// Sharps make note names their widest; ten keys are as many as two hands hold.
const KEYS = [61, 63, 66, 68, 70, 73, 75, 78, 80, 82];
const note = (n: number, on: boolean, velocity = 90) => app.emit({ type: "note", on, note: n, velocity: on ? velocity : 0, tUs: 0 });
const tel = (t: Parameters<typeof app.telemetryWith>[0]) => app.setTelemetry(app.telemetryWith(t));

/** A run of keys, chords of 1 to 10, velocities of one to three digits, the pedal, the wheels and the octave. */
function* playing(): Generator<string> {
  for (const v of [5, 64, 127]) {
    note(60, true, v);
    tel({ keys: [60], lastVelocity: v });
    yield `key 60 at ${v}`;
    note(60, false);
    tel({ keys: [], lastVelocity: v });
    yield `key 60 off`;
  }
  for (let n = 1; n <= KEYS.length; n++) {
    for (const k of KEYS.slice(0, n)) note(k, true);
    tel({ keys: KEYS.slice(0, n), lastVelocity: 90 });
    yield `a chord of ${n}`;
    for (const k of KEYS.slice(0, n)) note(k, false);
    tel({ keys: [], lastVelocity: 90 });
    yield `the chord of ${n} let go`;
  }
  for (const [sustain, pitchBend, modulation] of [[127, -8192, 127], [64, 8191, 5], [0, 0, 0]] as const) {
    tel({ sustain, pitchBend, modulation });
    yield `pedal ${sustain}, bend ${pitchBend}, modulation ${modulation}`;
  }
  for (const octave of [OCTAVE_LOWEST, OCTAVE_HIGHEST, 3]) {
    typedKeys.octave = octave;
    yield `octave ${octave}`;
  }
}

/** Plays at each width from `from` to `to` (1 px steps); returns what moved, by width. */
function sweep(state: AppState, from: number, to: number): string[] {
  const moved: string[] = [];
  let width = from;
  layout(() => width);
  for (; width <= to; width++) {
    show(structuredClone(state));
    const rest = folded();
    const changes = new MutationObserver(() => {});
    changes.observe(document.querySelector(ROW)!, { attributes: true, childList: true, characterData: true, subtree: true });
    for (const step of playing()) {
      flushSync();
      measure();
      const now = folded();
      const bad = changes.takeRecords().filter((m) => !allowed(m));
      if (now !== rest) moved.push(`${width}: ${step}: ${rest} → ${now}`);
      if (bad.length > 0) moved.push(`${width}: ${step}: ${bad.map(described).join(", ")}`);
    }
    changes.disconnect();
  }
  return moved;
}

/** The narrowest row (at rest) that shows the part. */
function shownFrom(state: AppState, test: string): number {
  let lo = 200;
  let hi = 3000;
  let width = hi;
  layout(() => width);
  while (lo < hi) {
    width = Math.floor((lo + hi) / 2);
    show(structuredClone(state));
    if (folded().split(" ").includes(test)) hi = width;
    else lo = width + 1;
  }
  return lo;
}

// A key, a chord of two or the pedal changes the text by two or three characters (16 to 24 px here): the widths where one of
// them moved a part before are within 12 px of its edge.
const SWEEP = 12;
const SLOW = { timeout: 20_000 };

describe("the input meter's live readings keep their room", () => {
  for (const meter of ["slim", "full"] as const) {
    it(`${meter}: 「キーで弾く」 and 「オクターブ」 neither leave nor come back while playing, nor does anything else`, SLOW, () => {
      const state = scene("typedKeys", meter);
      for (const part of ["typed-keys", "typed-octave"]) {
        const edge = shownFrom(state, part);
        expect(sweep(state, edge - SWEEP, edge + SWEEP)).toEqual([]);
      }
    });
  }

  it("in English too", SLOW, () => {
    useLanguage("en");
    const state = scene("typedKeys", "slim");
    const edge = shownFrom(state, "typed-keys");
    expect(sweep(state, edge - SWEEP, edge + SWEEP)).toEqual([]);
  });

  it("the split form of a vocal track: its halves keep what they show while playing", SLOW, () => {
    const state = scene("meterLongSplit", "full");
    const edge = shownFrom(state, "meter-right");
    expect(sweep(state, edge - SWEEP, edge + SWEEP)).toEqual([]);
  });

  it("the row keeps for each reading the room its hidden copy measures, whatever the reading shows", () => {
    layout(() => 4000);
    show(scene("typedKeys", "slim"));
    const rooms = () =>
      ["held", "velocity", "sustain", "pitch-bend", "modulation", "typed-octave"].map((test) => {
        const [row, ruler] = [...document.querySelectorAll<HTMLElement>(`[data-test="${test}"]`)].map((el) => (el.matches(".value") ? el : el.querySelector<HTMLElement>(".value"))!);
        return [test, row!.style.width, ruler!.style.width];
      });
    const before = rooms();
    for (const [, row, ruler] of before) expect([row, row]).toEqual([ruler, expect.stringMatching(/^\d+\.1ch$/)]);
    for (const k of KEYS) note(k, true);
    tel({ keys: KEYS, lastVelocity: 5, sustain: 127, pitchBend: -8192, modulation: 9 });
    typedKeys.octave = OCTAVE_HIGHEST;
    flushSync();
    expect(rooms()).toEqual(before);
  });
});
