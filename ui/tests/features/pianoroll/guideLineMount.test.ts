// The guide's live line in the note area (docs/architecture.md 27-21): while the song plays, each new pitch reading is drawn on the
// pianoRollLive canvas in a box no wider than one column of the note area, and the points before that column are on the
// pianoRoll canvas, which is asked to draw again only when a reading starts a new column, not with every reading (WebKit
// repaints a canvas whole each time it is shown: docs/architecture.md 7).
import { flushSync, mount, unmount } from "svelte";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { TakeNotes } from "../../../src/bridge";
import { createFakeTransport, fakeScene } from "../../../scenes/fake";
import { decodeTake } from "../../../src/bridge/take";
import { LIVE_SPAN } from "../../../src/features/pianoroll/guideLine";
import Roll from "../../../src/features/pianoroll/Roll.svelte";
import { prPanels } from "../../../src/features/pianoroll/band.svelte";
import { prView, pxPerTick } from "../../../src/state/view.svelte";
import { runFrameCallbacks, watchSlots } from "../../../src/gl/slot";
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
let rollDraws = 0;
let stopWatch: () => void = () => {};
beforeEach(() => {
  app.reset();
  prView.focus = "arrange";
  prView.shownClip = null;
  prView.drums = false;
  prPanels.list = true;
  prPanels.inspector = true;
  rollDraws = 0;
  stopWatch = watchSlots({
    attach: () => {},
    update: (node) => {
      if (node.parentElement?.classList.contains("area")) rollDraws += 1;
    },
    detach: () => {},
  });
  target = document.createElement("div");
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  stopWatch();
});

/** The song moves at 96 (0.003072 ticks per µs); the input sings `note`, heard 0 ms ago. */
function reading(sentUs: number, tick: number, note: number): void {
  app.setTelemetry(
    app.telemetryWith({
      sentUs,
      position: { tick, ticksPerUs: 0.003072, state: "playing", countInBeatsLeft: 0, lap: 0 },
      mics: [{ track: 1, peak: [0.3, 0.3], clipped: false, stereo: false, pitch: { note, cents: 0 }, pitchAgoMs: 0 }],
    }),
  );
}

async function play(): Promise<void> {
  const s = fakeScene("pianoRollGlow")!.state;
  s.workspace.noteGlow = false;
  const track = s.song.tracks[0]!;
  const clip = track.clips[0]!;
  const take: TakeNotes = decodeTake(await createFakeTransport(s).takeNotes(clip.takeId));
  app.setState(s);
  shown.setShown({ clip, track, take });
  mounted = mount(Roll, { target });
  flushSync();
  prView.follow = false;
  runFrameCallbacks();
  flushSync();
}

const liveBox = () => target.querySelector<HTMLElement>(".live-box");

describe("the live line while playing", () => {
  it("each reading draws only a box one column wide; the roll is drawn again once per column, not per reading", async () => {
    await play();
    const ppt = pxPerTick(100);
    const from = prView.scrollTick;
    rollDraws = 0;
    const columns = new Set<number>();
    // 60 readings 50 ms apart from x 10 to about x 600 of the 668 px note area.
    const readings = 60;
    const step = 590 / ppt / (readings - 1);
    for (let i = 0; i < readings; i++) {
      const tick = from + 10 / ppt + i * step;
      reading(1_000_000 + i * 50_000, tick, 60 + (i % 7));
      runFrameCallbacks();
      flushSync();
      columns.add(Math.floor(((tick - from) * ppt) / LIVE_SPAN));
      const box = liveBox();
      expect(box).not.toBeNull();
      expect(parseFloat(box!.style.width)).toBeLessThanOrEqual(LIVE_SPAN + 4);
    }
    expect(columns.size).toBeGreaterThan(1);
    expect(rollDraws).toBe(columns.size - 1);
  });

  it("the roll's part goes when the song stops", async () => {
    await play();
    const ppt = pxPerTick(100);
    for (let i = 0; i < 20; i++) {
      reading(1_000_000 + i * 50_000, prView.scrollTick + (10 + i * 30) / ppt, 62);
      runFrameCallbacks();
      flushSync();
    }
    rollDraws = 0;
    app.setState({ ...app.current.state!, transport: { ...app.current.state!.transport, state: "stopped" } });
    flushSync();
    expect(rollDraws).toBeGreaterThan(0);
    expect(liveBox()).toBeNull();
  });
});
