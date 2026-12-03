// The guide for singing and 「歌い直しリスト」 (docs/architecture.md 27-21): the words of the list, the guide line's
// points and picture, the box, the panel's rows, the fake, and the age of a pitch in the telemetry.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, Command, RetakeRow, RetakeView, Telemetry } from "../../../src/bridge";
import { createFakeTransport, fakeScene, type FakeState } from "../../../scenes/fake";
import { fakeGuideView, reduceRetake } from "../../../scenes/fakeR14R9";
import { decodeTelemetry } from "../../../src/bridge/telemetry";
import { Batch, FLOATS_PER_RECT } from "../../../src/gl/batch";
import {
  addToTrail,
  emptyTrail,
  freshFrom,
  LIVE_SPAN,
  paintTrail,
  settledKey,
  trailBox,
  trailReading,
  TRAIL_MOST,
  type PitchTrail,
  type TrailPicture,
} from "../../../src/features/pianoroll/guideLine";
import type { RollGeom } from "../../../src/features/pianoroll/geom";
import VoicePanel from "../../../src/features/pianoroll/VoicePanel.svelte";
import RetakeBox from "../../../src/features/takes/RetakeBox.svelte";
import { guideLabel, guideRows, retakeSummary, retakeTitle, rowText } from "../../../src/model/retake";
import { enTexts } from "../../../src/text/en";
import { texts } from "../../../src/text/ja";
import * as app from "../../support/fake-app.svelte";
import * as shown from "../../support/fake-shown.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
vi.mock("../../../src/state/shown.svelte", () => import("../../support/fake-shown.svelte"));

const scene = (name: string) => structuredClone(fakeScene(name)!.state as FakeState);
const BAR = 4 * 1920;
/** 「6 歌」 of the vocal scenes, and 「5 シンセ」, the guide of r14R9. */
const VOCAL = 16;
const SYNTH = 15;

describe("the words of the list", () => {
  const list = (): RetakeView => scene("r14R9").workspace.retake!;

  it("title, summary and what each line has, worst first", () => {
    const s = scene("r14R9");
    expect(retakeTitle(list(), s.song.tracks)).toBe("歌い直しリスト ・ 6 歌");
    expect(retakeSummary(list())).toBe("3 行に気になる所があります");
    expect(list().rows.map(rowText)).toEqual(["D4 が 40 セント低い", "入りが 60 ms おそい", "B3 が 38 セント高い（ほか 1 か所） ・ 音が割れた（1 か所）"]);
  });

  it("each state says how far it is", () => {
    const of = (state: RetakeView["state"], rows: RetakeRow[] = [], sung = 0) => retakeSummary({ track: VOCAL, state, sung, rows });
    expect(of("listening")).toBe("声をしらべています");
    expect(of("noLyrics")).toBe("歌詞の帯に行がないので、行ごとに分けられません");
    expect(of("nothingSung")).toBe("歌詞のある所に、まだ歌がありません");
    expect(of("ready", [], 8)).toBe("歌った 8 行に気になる所はありません");
  });

  it("「お手本」 lists 「自動（…）」, 「なし」 and the keys tracks that are not drums", () => {
    const s = scene("r14R9");
    const rows = guideRows(s.workspace.singGuide, s.song.tracks);
    expect(rows.map((r) => r.label)).toEqual(["自動（5 シンセ）", "なし", "1 ピアノ", "2 ベース", "4 パッド", "5 シンセ"]);
    expect(guideLabel(s.workspace.singGuide, s.song.tracks)).toBe("自動（5 シンセ）");
    expect(guideLabel({ choice: { kind: "track", track: SYNTH }, track: SYNTH }, s.song.tracks)).toBe("5 シンセ");
    expect(guideLabel({ choice: { kind: "auto" }, track: null }, s.song.tracks)).toBe("自動");
  });

  it("English follows key by key", () => {
    for (const key of Object.keys(texts).filter((k) => k.startsWith("retake."))) expect(enTexts[key as keyof typeof enTexts]).toBeTruthy();
  });
});

/** A message of the telemetry while the song moves at 96 (0.003072 ticks per µs) and the input sings `note`. */
function heard(sentUs: number, tick: number, note: number, cents: number, agoMs: number | undefined): Telemetry {
  return app.telemetryWith({
    sentUs,
    position: { tick, ticksPerUs: 0.003072, state: "playing", countInBeatsLeft: 0, lap: 0 },
    mics: [{ track: VOCAL, peak: [0.3, 0.3], clipped: false, stereo: false, pitch: { note, cents }, pitchAgoMs: agoMs }],
  });
}

describe("the guide line's points", () => {
  it("a reading is placed where it was sung, and taken once", () => {
    const r = trailReading(heard(1_000_000, 10_000, 62, -20, 60))!;
    expect(r.note).toBeCloseTo(61.8);
    expect(r.tick).toBeCloseTo(10_000 - 60_000 * 0.003072);
    expect(r.heard).toBe(940_000);
    const trail = emptyTrail();
    expect(addToTrail(trail, heard(1_000_000, 10_000, 62, -20, 60))).toBe(true);
    // The same reading in the next message: as old again by then.
    expect(addToTrail(trail, heard(1_016_000, 10_049, 62, -20, 76))).toBe(false);
    expect(addToTrail(trail, heard(1_050_000, 10_154, 64, 0, 60))).toBe(true);
    expect(trail.notes).toEqual([61.8, 64]);
  });

  it("no age, no pitch or a stopped song give no point", () => {
    const trail = emptyTrail();
    expect(addToTrail(trail, heard(1_000_000, 0, 62, 0, undefined))).toBe(false);
    expect(addToTrail(trail, app.telemetryWith({ sentUs: 1, mics: [] }))).toBe(false);
    const stopped = heard(1_000_000, 0, 62, 0, 60);
    stopped.position!.ticksPerUs = 0;
    expect(addToTrail(trail, stopped)).toBe(false);
    expect(trail.ticks).toEqual([]);
  });

  it("keeps at most TRAIL_MOST points, the newest", () => {
    const trail = emptyTrail();
    for (let i = 0; i < TRAIL_MOST + 5; i++) addToTrail(trail, heard(i * 50_000, i * 10, 60, 0, 0));
    expect(trail.ticks.length).toBe(TRAIL_MOST);
    expect(trail.ticks[0]).toBe(50);
  });
});

const geom: RollGeom = { scrollTick: 0, ppt: 0.1, topKey: 72, rowH: 10, width: 800, height: 400 };

/** The pixels a batch's rectangles cover. */
function pixels(out: Batch): Set<string> {
  const set = new Set<string>();
  for (const [x0, y0, x1, y1] of out.rects()) for (let x = x0!; x < x1!; x++) for (let y = y0!; y < y1!; y++) set.add(`${x},${y}`);
  return set;
}

describe("the guide line's picture", () => {
  // x = tick / 10: the live canvas's columns are x 0 to 320, 320 to 640, ...
  it("the live canvas's box is the newest point's column, over the rows of the points in it, on device pixels", () => {
    const trail = { ticks: [1_000, 2_000, 3_500, 3_600], notes: [40, 60, 62.25, 61], heard: [0, 50_000, 100_000, 150_000] };
    expect(freshFrom(trail, geom)).toBe(2);
    // The top is (72 − 62.25 − 0.5) × 10 = 92.5, down to a whole pixel.
    expect(trailBox(trail, geom, 1)).toEqual({ left: LIVE_SPAN, top: 92, width: LIVE_SPAN + 4, height: (72 - 61 + 1.5) * 10 - 92 });
    const b = trailBox(trail, geom, 1.5)!;
    expect(Number.isInteger(b.left * 1.5) && Number.isInteger(b.top * 1.5)).toBe(true);
    expect(b.top).toBeLessThanOrEqual(92.5);
    // Cut at the right edge; none for a column past it, or on drums.
    expect(trailBox({ ticks: [7_000], notes: [60], heard: [0] }, geom, 1)).toMatchObject({ left: 640, width: 160 });
    expect(trailBox({ ticks: [9_700], notes: [60], heard: [0] }, geom, 1)).toBeNull();
    expect(trailBox(trail, { ...geom, drum: { keys: [36], top: 0, hitW: 6, names: [] } as unknown as RollGeom["drum"] }, 1)).toBeNull();
  });

  it("the pianoRoll canvas's part changes only when a point starts a new column, or the song jumps back", () => {
    const trail = emptyTrail();
    const add = (tick: number, heard: number) => {
      trail.ticks.push(tick);
      trail.notes.push(60);
      trail.heard.push(heard);
    };
    add(100, 0);
    add(1_000, 50_000);
    expect(settledKey(trail, geom)).toBe(-1);
    add(3_300, 100_000);
    expect(freshFrom(trail, geom)).toBe(2);
    expect(settledKey(trail, geom)).toBe(100_000);
    add(3_400, 150_000);
    expect(settledKey(trail, geom)).toBe(100_000);
    // A loop back to the first column: the live canvas starts again at the newest point.
    add(500, 200_000);
    expect(freshFrom(trail, geom)).toBe(4);
    expect(settledKey(trail, geom)).toBe(200_000);
  });

  it("the two canvases together draw the pixels the whole line has, the live part inside its box", () => {
    // A phrase over three columns, with steps and a pause in the middle.
    const trail: PitchTrail = emptyTrail();
    for (let i = 0; i < 40; i++) {
      trail.ticks.push(500 + i * 180);
      trail.notes.push(60 + ((i * 7) % 5) - (i % 3) * 0.3);
      trail.heard.push(i * 50_000 + (i >= 20 ? 300_000 : 0));
    }
    for (const dpr of [1, 1.25]) {
      const picture = (part: TrailPicture["part"], left: number, top: number): TrailPicture => ({
        g: geom,
        trail,
        part,
        left,
        top,
        color: "color.accent.ink",
        thick: Math.round(2 * dpr),
      });
      const area = { x0: 0, y0: 0, x1: geom.width * dpr, y1: geom.height * dpr };
      const drawn = (part: TrailPicture["part"], box: typeof area, left: number, top: number, clip = box) => {
        const out = new Batch();
        out.clip(clip.x0, clip.y0, clip.x1, clip.y1);
        paintTrail(out, box, picture(part, left, top), dpr);
        return pixels(out);
      };
      const b = trailBox(trail, geom, dpr)!;
      // Where the engine puts the live canvas: the box measured in device pixels.
      const live = { x0: Math.round(b.left * dpr), y0: Math.round(b.top * dpr), x1: Math.round((b.left + b.width) * dpr), y1: Math.round((b.top + b.height) * dpr) };
      const fresh = drawn("fresh", live, b.left, b.top);
      expect(new Set([...drawn("settled", area, 0, 0), ...fresh])).toEqual(drawn(undefined, area, 0, 0));
      const loose = { x0: -1e6, y0: -1e6, x1: 1e6, y1: 1e6 };
      expect(drawn("fresh", live, b.left, b.top, loose)).toEqual(fresh);
    }
  });

  it("points close in time are joined; a gap or a jump back is not", () => {
    const count = (trail: { ticks: number[]; notes: number[]; heard: number[] }) => {
      const out = new Batch();
      out.clip(0, 0, 10_000, 10_000);
      paintTrail(out, { x0: 0, y0: 0, x1: 800, y1: 400 }, { g: geom, trail, left: 0, top: 0, color: "color.accent.ink", thick: 2 }, 1);
      return out.length / FLOATS_PER_RECT;
    };
    // Joined: one square, then three for the step to the next.
    expect(count({ ticks: [100, 200], notes: [60, 62], heard: [0, 50_000] })).toBe(4);
    // 200 ms apart: two squares.
    expect(count({ ticks: [100, 200], notes: [60, 62], heard: [0, 200_000] })).toBe(2);
    // The song went back (a loop): two squares.
    expect(count({ ticks: [3_000, 100], notes: [60, 62], heard: [0, 50_000] })).toBe(2);
  });
});

describe("the box", () => {
  let host: HTMLElement;
  let view: ReturnType<typeof mount> | null = null;
  const q = (test: string) => document.querySelector<HTMLElement>(`[data-test="${test}"]`)!;
  const all = (test: string) => [...document.querySelectorAll<HTMLElement>(`[data-test="${test}"]`)];

  function box(change: (s: AppState) => void = () => {}): void {
    const s = scene("r14R9");
    change(s);
    app.setState(s);
    view = mount(RetakeBox, { target: host });
    flushSync();
  }

  beforeEach(() => {
    host = document.createElement("div");
    document.body.append(host);
    app.reset();
  });
  afterEach(() => {
    if (view) void unmount(view);
    view = null;
    host.remove();
    flushSync();
  });

  it("shows the title, the summary, 「お手本」 and a row for each line", () => {
    box();
    expect(q("retake-title").textContent).toBe("歌い直しリスト ・ 6 歌");
    expect(q("retake-summary").textContent).toBe("3 行に気になる所があります");
    expect(q("retake-guide").textContent).toBe("自動（5 シンセ）");
    const rows = all("retake-row");
    expect(rows.map((r) => r.querySelector(".bar")!.textContent)).toEqual(["5 小節", "6 小節", "7 小節"]);
    expect(all("retake-what").map((w) => w.textContent)).toEqual(["D4 が 40 セント低い", "入りが 60 ms おそい", "B3 が 38 セント高い（ほか 1 か所） ・ 音が割れた（1 か所）"]);
    expect(document.querySelector('[data-test="retake-no-guide"]')).toBeNull();
  });

  it("a row plays the line; 「ここを録り直す」 records it; 「閉じる」 closes", () => {
    box();
    all("retake-row")[1]!.click();
    all("retake-redo")[2]!.click();
    q("retake-close").click();
    expect(app.sent).toEqual<Command[]>([
      { type: "retakeLine", line: 702, record: false },
      { type: "retakeLine", line: 703, record: true },
      { type: "closeRetakeList" },
    ]);
  });

  it("nothing is sent while recording", () => {
    box((s) => (s.transport.state = "recording"));
    all("retake-row")[0]!.click();
    all("retake-redo")[0]!.click();
    expect(app.sent).toEqual([]);
    expect(all("retake-redo")[0]!.getAttribute("aria-disabled")).toBe("true");
  });

  it("「お手本」 is chosen from its list; with none the box says only clipping is looked for", () => {
    box();
    q("retake-guide").click();
    flushSync();
    const rows = [...document.querySelectorAll<HTMLElement>('[data-test="retake-guide-menu"] button')];
    expect(rows.map((b) => b.textContent?.trim())).toEqual(["自動（5 シンセ）", "なし", "1 ピアノ", "2 ベース", "4 パッド", "5 シンセ"]);
    rows[2]!.click();
    flushSync();
    expect(app.sent).toEqual([{ type: "setSingGuide", guide: { kind: "track", track: 11 } }]);
    void unmount(view!);
    box((s) => (s.workspace.singGuide = { choice: { kind: "off" }, track: null }));
    expect(q("retake-no-guide").textContent).toBe("お手本がないので、音の割れだけを見ています");
  });
});

describe("the piano roll's panel", () => {
  let host: HTMLElement;
  let view: ReturnType<typeof mount> | null = null;
  beforeEach(() => {
    host = document.createElement("div");
    document.body.append(host);
    app.reset();
  });
  afterEach(() => {
    if (view) void unmount(view);
    view = null;
    host.remove();
  });

  it("has 「お手本」 and 「歌い直しリスト」, which opens the list of the clip's track", () => {
    const s = scene("r14R9");
    const clip = s.song.tracks.flatMap((t) => t.clips).find((c) => c.id === 96)!;
    s.arrange = { ...s.arrange, selectedClips: [96], selectedClip: 96, pianoRollClip: 96 };
    s.pianoRoll = { ...s.pianoRoll, voice: { clip: 96, take: 97, state: "ready", method: "psola", psola: true, lead: null } };
    app.setState(s);
    shown.setShown({ clip, track: s.song.tracks.find((t) => t.clips.includes(clip))!, take: null });
    view = mount(VoicePanel, { target: host });
    flushSync();
    expect(host.querySelector('[data-test="voice-guide"]')!.textContent).toBe("自動（5 シンセ）");
    const open = host.querySelector<HTMLElement>('[data-test="voice-retake"]')!;
    expect(open.textContent).toBe("歌い直しリスト");
    open.click();
    expect(app.sent).toEqual([{ type: "openRetakeList", track: VOCAL }]);
  });
});

describe("the fake", () => {
  it("a line pressed sets the punch range and the play line; nothing while recording; not a step", async () => {
    const transport = createFakeTransport(fakeScene("r14R9")!.state);
    let s = (await transport.snapshot()).state as AppState;
    const undo = s.song.undoCount;
    await transport.send({ type: "retakeLine", line: 702, record: false });
    s = (await transport.snapshot()).state as AppState;
    expect(s.song.punchRange).toEqual({ start: 5 * BAR, end: 6 * BAR });
    expect(s.song.punchOn).toBe(true);
    expect(s.transport.position).toBe(4 * BAR);
    expect(s.song.playTarget).toBe(VOCAL);
    expect(s.song.undoCount).toBe(undo);
    const recording = { ...s, transport: { ...s.transport, state: "recording" as const } } as FakeState;
    expect(reduceRetake(recording, { type: "retakeLine", line: 701, record: true })).toEqual([]);
  });

  it("the guide must be a keys track; 「自動」 skips drums and bass; the list opens and closes", async () => {
    const s = scene("r14R9");
    expect(reduceRetake(s, { type: "setSingGuide", guide: { kind: "track", track: VOCAL } })).toEqual([]);
    expect(fakeGuideView(s, { kind: "auto" }).track).toBe(11);
    const transport = createFakeTransport(fakeScene("r14R9")!.state);
    await transport.send({ type: "closeRetakeList" });
    expect(((await transport.snapshot()).state as AppState).workspace.retake).toBeNull();
    await transport.send({ type: "openRetakeList", track: VOCAL });
    expect(((await transport.snapshot()).state as AppState).workspace.retake?.rows.length).toBe(3);
  });
});

describe("the telemetry", () => {
  it("carries how long ago the pitch was sung in the mic meter's last byte, 255 for not known", () => {
    const buf = new ArrayBuffer(124 + 16);
    const v = new DataView(buf);
    v.setUint8(0, 1);
    v.setUint8(1, 6);
    v.setUint16(88, 1, true);
    v.setUint32(124, VOCAL, true);
    v.setUint8(124 + 12, 4);
    v.setUint8(124 + 13, 62);
    v.setUint8(124 + 15, 70);
    expect(decodeTelemetry(buf).mics[0]!.pitchAgoMs).toBe(70);
    v.setUint8(124 + 15, 255);
    expect(decodeTelemetry(buf).mics[0]!.pitchAgoMs).toBeUndefined();
  });
});
