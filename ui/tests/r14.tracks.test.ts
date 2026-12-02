// Round 14, the track limit of 1024 (user:2026-11-29): the telemetry of 1024 tracks, the fake's limit and scenes, and the
// WebGL engine's work per frame with that many meters (it measures only the meters that show).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { decodeTelemetry } from "../src/bridge/telemetry";
import { SCENES, encodeTelemetry, fakeScene } from "../src/bridge/fake";
import { MANY_METERS, Engine, placeOf } from "../src/gl/engine";
import { Levels, trackChannel } from "../src/gl/levels";
import { resetPool } from "../src/gl/pool";
import { glRegion, glSlot } from "../src/gl/slot";
import { t } from "../src/text";

const MAX_TRACKS = 1024;

describe("the telemetry of 1024 tracks", () => {
  it("reads the peaks of the last track in its place, and the levels follow it", () => {
    const tracks = Array.from({ length: MAX_TRACKS }, (_, i): [number, number] => [i / 2048, i / 4096]);
    const bytes = encodeTelemetry({ tracks }, 1, 1000, MAX_TRACKS);
    expect(bytes.byteLength).toBe(124 + 8 * MAX_TRACKS);
    const read = decodeTelemetry(bytes);
    expect(read.trackPeaks).toHaveLength(2 * MAX_TRACKS);
    expect(read.trackPeaks[2 * 1023]).toBeCloseTo(1023 / 2048, 6);
    expect(read.trackPeaks[2 * 1023 + 1]).toBeCloseTo(1023 / 4096, 6);
    const levels = new Levels();
    levels.onTelemetry(read, 0);
    expect(levels.bar(trackChannel(1023), 0).length).toBeGreaterThan(levels.bar(trackChannel(10), 0).length);
  });
});

describe("the fake at 1024 tracks", () => {
  it("has the scenes of 64, 128 and 1024 tracks, playing with the mixer open", () => {
    for (const n of [64, 128, MAX_TRACKS]) {
      const s = fakeScene(`manyTracks${n}`)!;
      expect(s.state.song.tracks).toHaveLength(n);
      expect(s.state.transport.state).toBe("playing");
      expect(s.meters.tracks).toHaveLength(n);
      expect(new Set(s.state.song.tracks.map((x) => x.id)).size).toBe(n);
    }
    expect(Object.keys(SCENES)).toContain("manyTracks1024");
  });

  it("says the limit in the words of the spec, and the scene of a full song has it", () => {
    expect(fakeScene("tooManyTracks")!.state.song.tracks).toHaveLength(MAX_TRACKS);
    expect(t("msg.tooManyTracks")).toBe("トラックは 1024 本までなので、これ以上足せません。");
  });
});

describe("placeOf: where a slot goes in the order of the page", () => {
  it("is the place the first later slot has, after the last one when none is later", () => {
    const parent = document.createElement("div");
    const nodes = Array.from({ length: 50 }, () => parent.appendChild(document.createElement("i")));
    let seed = 7;
    const next = () => (seed = (seed * 1103515245 + 12345) % 2 ** 31);
    for (let round = 0; round < 20; round++) {
      const slots: { node: Node }[] = [];
      const order = [...nodes].sort(() => (next() % 3) - 1);
      for (const node of order) {
        const linear = slots.findIndex((o) => o.node.compareDocumentPosition(node) & Node.DOCUMENT_POSITION_PRECEDING);
        const at = placeOf(slots, node);
        expect(at).toBe(linear < 0 ? slots.length : linear);
        slots.splice(at, 0, { node });
      }
      expect(slots.map((s) => s.node)).toEqual(nodes);
    }
  });
});

/** An IntersectionObserver turned by hand: `show` says which observed boxes show. */
class FakeSeen {
  static last: FakeSeen | null = null;
  readonly watched = new Set<Element>();
  constructor(private readonly tell: (entries: IntersectionObserverEntry[]) => void) {
    FakeSeen.last = this;
  }
  observe(el: Element) {
    this.watched.add(el);
  }
  unobserve(el: Element) {
    this.watched.delete(el);
  }
  disconnect() {
    this.watched.clear();
  }
  show(seen: (el: Element) => boolean) {
    this.tell([...this.watched].map((target) => ({ target, isIntersecting: seen(target) }) as IntersectionObserverEntry));
  }
}

class FakeResizeObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
}

function fakePage() {
  vi.stubGlobal("ResizeObserver", FakeResizeObserver);
  vi.stubGlobal("IntersectionObserver", FakeSeen);
  const frames: FrameRequestCallback[] = [];
  vi.stubGlobal("requestAnimationFrame", (f: FrameRequestCallback) => frames.push(f));
  vi.stubGlobal("cancelAnimationFrame", () => {});
  const gl = new Proxy(
    {},
    {
      get: (_, name: string) => {
        if (name === "getShaderParameter" || name === "getProgramParameter") return () => true;
        return typeof name === "string" && /^[A-Z_0-9]+$/.test(name) ? 1 : () => ({});
      },
    },
  );
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation((id: string) =>
    id === "bitmaprenderer" ? ({ transferFromImageBitmap: () => {} } as never) : (gl as never),
  );
  return { frame: () => frames.splice(0).forEach((f) => f(0)) };
}

describe("the meters of many tracks", () => {
  const actions: { destroy(): void }[] = [];
  beforeEach(() => resetPool());
  afterEach(() => {
    for (const a of actions.splice(0)) a.destroy();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    document.body.innerHTML = "";
    FakeSeen.last = null;
  });

  /** A track head column of `n` rows of 64 px, 10 of them in the box; counts the measuring of each meter. */
  function heads(n: number) {
    const host = document.body.appendChild(document.createElement("div"));
    host.getBoundingClientRect = () => new DOMRect(0, 100, 200, 640);
    actions.push(glRegion(host, "trackMeters"));
    const measured = new Array<number>(n).fill(0);
    const meters = Array.from({ length: n }, (_, i) => {
      const el = host.appendChild(document.createElement("div"));
      el.getBoundingClientRect = () => {
        measured[i]! += 1;
        return new DOMRect(12, 100 + 64 * i + 40, 180, 9);
      };
      actions.push(glSlot(el, { kind: "meter", source: { track: i + 1 }, gap: 1 }));
      return el;
    });
    return { meters, measured };
  }

  it(`up to ${MANY_METERS} meters in a region, every meter is measured every frame, as before`, () => {
    const { frame } = fakePage();
    const { meters, measured } = heads(MANY_METERS);
    const engine = new Engine();
    engine.setTracks(meters.map((_, i) => i + 1));
    frame();
    FakeSeen.last!.show((el) => meters.indexOf(el as HTMLDivElement) < 10);
    engine.invalidate();
    engine.onTelemetry(decodeTelemetry(encodeTelemetry({}, 1, 0, MANY_METERS)));
    frame();
    expect(measured.every((m) => m === 2)).toBe(true);
    engine.destroy();
  });

  it("a meter in content that content-visibility skips is not measured (that would lay the content out again); once it shows, it is", () => {
    const { frame } = fakePage();
    const { meters, measured } = heads(20);
    // The strips of the first 10 show; the others are skipped until the page shows them.
    let shown = (i: number) => i < 10;
    meters.forEach((el, i) => (el.checkVisibility = () => shown(i)));
    const engine = new Engine();
    engine.setTracks(meters.map((_, i) => i + 1));
    frame();
    expect(measured).toEqual(meters.map((_, i) => (shown(i) ? 1 : 0)));
    // Two more strips come into view; the IntersectionObserver says so, with nothing else changing.
    shown = (i: number) => i < 12;
    FakeSeen.last!.show((el) => shown(meters.indexOf(el as HTMLDivElement)));
    frame();
    expect(measured).toEqual(meters.map((_, i) => (i < 10 ? 2 : shown(i) ? 1 : 0)));
    engine.destroy();
  });

  it("a meter skipped while the page says it shows (a box just made or moved) is looked at again in the next frames, a few times only", () => {
    const { frame } = fakePage();
    const { meters, measured } = heads(3);
    let skipping = true;
    let looked = 0;
    meters.forEach((el) => (el.checkVisibility = () => (looked++, !skipping)));
    const engine = new Engine();
    engine.setTracks([1, 2, 3]);
    frame();
    frame();
    expect(measured).toEqual([0, 0, 0]);
    // The page has looked at the strips: the next frame measures them, with nothing else changing.
    skipping = false;
    frame();
    expect(measured).toEqual([1, 1, 1]);
    // Skipped for good (the page never says): the first frame and 3 more look, then no frame is asked for.
    skipping = true;
    engine.onTelemetry(decodeTelemetry(encodeTelemetry({}, 1, 0, 3)));
    looked = 0;
    for (let i = 0; i < 8; i++) frame();
    expect(looked).toBe(3 * 4);
    engine.destroy();
  });

  it("a paint slot in content that content-visibility skips (what automation moves in a strip) is not measured; it is again with its strip's meter", () => {
    const { frame } = fakePage();
    const { meters, measured } = heads(20);
    // Each strip's empty box of `coverIf`: a paint slot beside its meter.
    const painted = new Array<number>(20).fill(0);
    const host = meters[0]!.parentElement!;
    const boxes = meters.map((meter, i) => {
      const el = host.insertBefore(document.createElement("div"), meter.nextSibling);
      el.getBoundingClientRect = () => {
        painted[i]! += 1;
        return new DOMRect(12, 100 + 64 * i, 180, 30);
      };
      actions.push(glSlot(el, { kind: "paint", paint: () => {} }));
      return el;
    });
    let shown = (i: number) => i < 10;
    meters.forEach((el, i) => (el.checkVisibility = () => shown(i)));
    boxes.forEach((el, i) => (el.checkVisibility = () => shown(i)));
    const engine = new Engine();
    engine.setTracks(meters.map((_, i) => i + 1));
    frame();
    expect(painted).toEqual(boxes.map((_, i) => (shown(i) ? 1 : 0)));
    expect(measured).toEqual(meters.map((_, i) => (shown(i) ? 1 : 0)));
    // Every frame of a playing song: still only those that show.
    for (let k = 0; k < 5; k++) {
      engine.onTelemetry(decodeTelemetry(encodeTelemetry({}, 1, 0, 20)));
      frame();
    }
    expect(painted).toEqual(boxes.map((_, i) => (shown(i) ? 6 : 0)));
    // Two more strips come into view: the observer tells of their meters, and their boxes are measured with them.
    shown = (i: number) => i < 12;
    FakeSeen.last!.show((el) => shown(meters.indexOf(el as HTMLDivElement)));
    frame();
    expect(painted).toEqual(boxes.map((_, i) => (i < 10 ? 7 : shown(i) ? 1 : 0)));
    engine.destroy();
  });

  it("a box that scrolls moves only the regions in it or around it: the others are not measured again", () => {
    const { frame } = fakePage();
    const { measured } = heads(4);
    const mixer = document.body.appendChild(document.createElement("div"));
    mixer.getBoundingClientRect = () => new DOMRect(0, 800, 1000, 200);
    actions.push(glRegion(mixer, "mixerMeters"));
    const strips = mixer.appendChild(document.createElement("div"));
    let inMixer = 0;
    const meter = strips.appendChild(document.createElement("div"));
    meter.getBoundingClientRect = () => {
      inMixer += 1;
      return new DOMRect(100, 850, 9, 100);
    };
    actions.push(glSlot(meter, { kind: "meter", source: "master", gap: 1 }));
    const engine = new Engine();
    engine.setTracks([1, 2, 3, 4]);
    frame();
    expect(measured).toEqual([1, 1, 1, 1]);
    expect(inMixer).toBe(1);
    // The mixer's box scrolls: its meter is measured again, the track heads' meters are not.
    mixer.dispatchEvent(new Event("scroll"));
    frame();
    expect(inMixer).toBe(2);
    expect(measured).toEqual([1, 1, 1, 1]);
    // A box inside a region scrolls (the arrange's rows): that region is measured again.
    strips.dispatchEvent(new Event("scroll"));
    frame();
    expect(inMixer).toBe(3);
    expect(measured).toEqual([1, 1, 1, 1]);
    // The page itself scrolls: every region.
    document.dispatchEvent(new Event("scroll"));
    frame();
    expect(inMixer).toBe(4);
    expect(measured).toEqual([2, 2, 2, 2]);
    engine.destroy();
  });

  it("past that, only the meters that show are measured and drawn; one that scrolls in comes back", () => {
    const { frame } = fakePage();
    const n = MAX_TRACKS;
    const { meters, measured } = heads(n);
    const engine = new Engine();
    engine.setTracks(meters.map((_, i) => i + 1));
    frame();
    expect(measured.every((m) => m === 1)).toBe(true);
    let shown = (i: number) => i < 10;
    FakeSeen.last!.show((el) => shown(meters.indexOf(el as HTMLDivElement)));
    const before = [...measured];
    frame();
    for (let i = 0; i < n; i++) expect(measured[i]! - before[i]!, `meter ${i}`).toBe(shown(i) ? 1 : 0);
    // A telemetry message makes every meter region dirty: still only those that show.
    engine.onTelemetry(decodeTelemetry(encodeTelemetry({}, 1, 0, n)));
    const later = [...measured];
    frame();
    for (let i = 0; i < n; i++) expect(measured[i]! - later[i]!, `meter ${i}`).toBe(shown(i) ? 1 : 0);

    shown = (i: number) => i >= n - 10;
    FakeSeen.last!.show((el) => shown(meters.indexOf(el as HTMLDivElement)));
    const again = [...measured];
    frame();
    for (let i = 0; i < n; i++) expect(measured[i]! - again[i]!, `meter ${i}`).toBe(shown(i) ? 1 : 0);
    engine.destroy();
    expect(FakeSeen.last!.watched.size).toBe(0);
  });
});
