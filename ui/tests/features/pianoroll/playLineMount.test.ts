// The piano roll's play line (docs/architecture.md 7, "Large surfaces"): the line is the right border of a clear box that reaches
// back from it (lineReach in geom/lanes.ts), so WebKit repaints its old and new places as one rectangle in each band.
import { flushSync, mount, unmount } from "svelte";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, TakeNotes } from "../../../src/bridge";
import { createFakeTransport, fakeScene } from "../../../scenes/fake";
import { decodeTake } from "../../../src/bridge/take";
import { LINE_REACH_MAX, LINE_REACH_MIN } from "../../../src/geom/lanes";
import Roll from "../../../src/features/pianoroll/Roll.svelte";
import { DEFAULT_QUARTER_PX, prView } from "../../../src/state/view.svelte";
import { prPanels } from "../../../src/features/pianoroll/band.svelte";
import { runFrameCallbacks } from "../../../src/gl/slot";
import { TICKS_PER_QUARTER as TPQ } from "../../../src/time/ticks";
import * as app from "../../support/fake-app.svelte";
import * as shown from "../../support/fake-shown.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
vi.mock("../../../src/state/shown.svelte", () => import("../../support/fake-shown.svelte"));

// jsdom does not measure sizes: the note area is 668 × 440.
const proto = HTMLElement.prototype;
const hadW = Object.getOwnPropertyDescriptor(proto, "clientWidth");
const hadH = Object.getOwnPropertyDescriptor(proto, "clientHeight");
beforeAll(() => {
  Object.defineProperty(proto, "clientWidth", { configurable: true, get: () => 668 });
  Object.defineProperty(proto, "clientHeight", { configurable: true, get: () => 440 });
});
afterAll(() => {
  if (hadW) Object.defineProperty(proto, "clientWidth", hadW);
  if (hadH) Object.defineProperty(proto, "clientHeight", hadH);
});

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  prView.focus = "arrange";
  prView.shownClip = null;
  prView.drums = false;
  prView.follow = false;
  prPanels.list = true;
  prPanels.inspector = true;
  target = document.createElement("div");
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  prView.quarterPx = DEFAULT_QUARTER_PX;
});

async function play(): Promise<AppState> {
  const s = fakeScene("pianoRollPlay")!.state;
  s.timeline = { ...s.timeline, tempoBpm: 96, tempoPoints: [] };
  const track = s.song.tracks[0]!;
  const clip = track.clips[0]!;
  const take: TakeNotes = decodeTake(await createFakeTransport(s).takeNotes(clip.takeId));
  app.setState(s);
  app.setTelemetry(app.telemetryWith({ position: { tick: 2 * TPQ, ticksPerUs: 0, state: "playing", countInBeatsLeft: 0, lap: 0 } }));
  shown.setShown({ clip, track, take });
  mounted = mount(Roll, { target });
  flushSync();
  return s;
}

const line = () => target.querySelector<HTMLElement>(".play-line")!;

describe("the play line's box", () => {
  it("reaches back as far as the line moves in a tenth of a second, by the zoom and the fastest tempo", async () => {
    const s = await play();
    // 160 px a quarter note at 96 a minute: 256 px a second, 25.6 px in 0.1 s, rounded up to a whole device pixel.
    prView.quarterPx = 160;
    flushSync();
    expect(line().style.getPropertyValue("--reach")).toBe("26px");
    // A tempo point at 300 a minute: 800 px a second, more than the most.
    app.setState({ ...s, timeline: { ...s.timeline, tempoPoints: [{ tick: 4 * TPQ, tempoBpm: 300, ramp: false }] } });
    flushSync();
    expect(line().style.getPropertyValue("--reach")).toBe(`${LINE_REACH_MAX}px`);
    // 10 px a quarter note: 16 px a second at 96, less than the least.
    app.setState({ ...s, timeline: { ...s.timeline, tempoPoints: [] } });
    prView.quarterPx = 10;
    flushSync();
    expect(line().style.getPropertyValue("--reach")).toBe(`${LINE_REACH_MIN}px`);
  });

  it("the line is still placed by transform at its tick, on device pixels", async () => {
    await play();
    prView.quarterPx = 160;
    prView.scrollTick = 0;
    flushSync();
    runFrameCallbacks();
    flushSync();
    // 2 quarter notes at 160 px a quarter note.
    expect(line().style.transform).toBe("translateX(320px)");
    expect(line().style.visibility).toBe("");
  });
});
