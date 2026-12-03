// 「ペダルのにごり取り」: which spots 「強さ」 shows, the words of a row, the frames on the sustain lane, the
// command of 「直す」, the box, the fake and the texts.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, PedalFixView, PedalSpotView, TakeNotes } from "../../../src/bridge";
import { fakeScene } from "../../../scenes";
import { fakePedal, fakePedalSpots, reducePedal } from "../../../scenes";
import { fixCommand, fixIndexes, listenTick, pedalMarks, shownSpots, spotPlace, spotText, spotWhat, strengthLabel } from "../../../src/features/pianoroll/pedal";
import PedalBox from "../../../src/features/pianoroll/PedalBox.svelte";
import { pedalFix, pedalFixFor, togglePedalSpot } from "../../../src/features/pianoroll/pedalFix.svelte";
import { enTexts } from "../../../src/text/en";
import * as app from "../../support/fake-app.svelte";
import { setShown } from "../../support/fake-shown.svelte";

vi.mock("../../../src/state/shown.svelte", () => import("../../support/fake-shown.svelte"));
vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  app.sent.length = 0;
  pedalFix.open = false;
  pedalFix.strength = 1;
  pedalFix.clip = null;
  pedalFix.excluded = [];
  target = document.createElement("div");
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
});
const q = (sel: string) => target.querySelector<HTMLElement>(sel);
const all = (sel: string) => [...target.querySelectorAll<HTMLElement>(sel)];
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;

function scene(edit?: (s: AppState) => void): AppState {
  const s = structuredClone(fakeScene("r14O2")!.state);
  edit?.(s);
  app.setState(s);
  // The box draws what Rust found in the take that is drawn: the take the state names is the one shown.
  setShown({ clip: null, track: null, take: s.pianoRoll.take === null ? null : ({ id: s.pianoRoll.take } as TakeNotes) });
  return s;
}
function show(component: Component): void {
  mounted = mount(component, { target });
  flushSync();
}

const view: PedalFixView = fakePedalSpots();
const [late, lateSmall, early, fingers] = view.spots as [PedalSpotView, PedalSpotView, PedalSpotView, PedalSpotView];
const BAR = 7680;
const fourFour = { num: 4, den: 4 };

describe("which spots are shown", () => {
  it("「はっきりにごる所だけ」 shows grade 2, 「ふつう」 grade 1 and up, 「全部」 all of them", () => {
    expect(view.spots.map((s) => s.grade)).toEqual([2, 1, 2, 0]);
    expect(shownSpots(view, 0)).toEqual([0, 2]);
    expect(shownSpots(view, 1)).toEqual([0, 1, 2]);
    expect(shownSpots(view, 2)).toEqual([0, 1, 2, 3]);
    expect(shownSpots(fakePedal(), 2)).toEqual([]);
    expect([0, 1, 2].map((s) => strengthLabel(s as 0 | 1 | 2))).toEqual(["はっきりにごる所だけ", "ふつう", "全部"]);
  });
});

describe("the words of a row", () => {
  it("the place counts bars and beats from 1", () => {
    expect(spotPlace(late, fourFour)).toBe("2 小節 1 拍");
    expect(spotPlace(early, fourFour)).toBe("4 小節 3 拍");
  });

  it("what was found, then the notes", () => {
    expect(spotWhat(late)).toBe("離すのが 180 ms 遅い");
    expect(spotText(late)).toBe("離すのが 180 ms 遅い ・ にごる音 E3 G3 C4");
    expect(spotText(early)).toBe("踏み直しが早い（前の音をもう一度つかんでいる） ・ にごる音 D3 A3");
    expect(spotText(fingers)).toBe("ここは指で残っています ・ 指で残っている音 C3");
    expect(spotWhat({ ...late, kind: "noChange", release: null, repress: null })).toBe("踏みかえていません");
  });

  it("a late release with notes fingers left says both", () => {
    expect(spotText({ ...late, keys: [48], held: [60, 64] })).toBe("離すのが 180 ms 遅い ・ にごる音 C3 ・ ここは指で残っています ・ 指で残っている音 C4 E4");
  });
});

describe("「直す」", () => {
  it("names the shown spots that can be put right and are not taken out", () => {
    expect(fixIndexes(view, 2, new Set())).toEqual([0, 1, 2]);
    expect(fixIndexes(view, 0, new Set())).toEqual([0, 2]);
    expect(fixIndexes(view, 2, new Set([late.at]))).toEqual([1, 2]);
    expect(fixCommand(40, view, 1, new Set([lateSmall.at]))).toEqual({ type: "fixPedal", take: 40, spots: [0, 2] });
  });

  it("is nothing with no take or with nothing to put right", () => {
    expect(fixCommand(null, view, 2, new Set())).toBeNull();
    expect(fixCommand(40, { spots: [fingers] }, 2, new Set())).toBeNull();
    expect(fixCommand(40, view, 0, new Set([late.at, early.at]))).toBeNull();
  });

  it("「聞く」 starts a quarter note before the chord, not before the song", () => {
    expect(listenTick(late)).toBe(BAR - 1920);
    expect(listenTick({ ...late, at: 500 })).toBe(0);
  });
});

describe("the frames on the sustain lane", () => {
  const g = { scrollTick: BAR, ppt: 0.1 };

  it("a frame goes from the chord to where the old notes stop, cut at the lane's edges", () => {
    const marks = pedalMarks(view, 2, new Set(), g, 4000);
    expect(marks.map((m) => m.at)).toEqual([late.at, lateSmall.at, early.at, fingers.at]);
    expect(marks[0]).toEqual({ at: BAR, left: 0, width: (late.until - BAR) * 0.1, fix: true });
    expect(marks[1]!.left).toBeCloseTo(768);
    // The last two start past the lane's right edge at 800 px wide.
    expect(pedalMarks(view, 2, new Set(), g, 800).map((m) => m.at)).toEqual([late.at, lateSmall.at]);
    // Scrolled past the first one.
    expect(pedalMarks(view, 2, new Set(), { scrollTick: BAR + 2000, ppt: 0.1 }, 800).map((m) => m.at)).toEqual([lateSmall.at]);
  });

  it("a spot taken out or one that cannot be put right is marked as shown only", () => {
    const marks = pedalMarks(view, 2, new Set([late.at]), g, 4000);
    expect(marks.map((m) => m.fix)).toEqual([false, true, true, false]);
    expect(pedalMarks(view, 0, new Set(), g, 4000).map((m) => m.at)).toEqual([late.at, early.at]);
  });
});

describe("the box", () => {
  it("is not there until it is opened", () => {
    scene();
    show(PedalBox);
    expect(q('[data-test="pedal-box"]')).toBeNull();
  });

  it("lists the spots of the strength chosen, and 「直す」 sends the rows left in", () => {
    const s = scene();
    pedalFix.open = true;
    show(PedalBox);
    expect(text(q('[data-test="pedal-found"]'))).toBe("見つけた所：3 つ");
    expect(all('[data-test="pedal-what"]').map(text)).toEqual([spotText(late), spotText(lateSmall), spotText(early)]);
    expect(text(q('[data-test="pedal-fix"]'))).toBe("直す（3 か所）");

    q('[data-test="pedal-strength-2"]')!.click();
    flushSync();
    expect(all('[data-test="pedal-row"]')).toHaveLength(4);
    // The spot fingers left has 「聞く」 and no 「直しから外す」.
    expect(all('[data-test="pedal-exclude"]')).toHaveLength(3);
    expect(all('[data-test="pedal-listen"]')).toHaveLength(4);

    all('[data-test="pedal-exclude"]')[1]!.click();
    flushSync();
    expect(text(all('[data-test="pedal-exclude"]')[1]!)).toBe("直しに入れる");
    expect(text(q('[data-test="pedal-fix"]'))).toBe("直す（2 か所）");
    q('[data-test="pedal-fix"]')!.click();
    expect(app.sent).toEqual([{ type: "fixPedal", take: s.pianoRoll.take, spots: [0, 2] }]);
  });

  it("「聞く」 goes before the spot and plays when stopped", () => {
    scene();
    pedalFix.open = true;
    show(PedalBox);
    all('[data-test="pedal-listen"]')[0]!.click();
    expect(app.sent).toEqual([{ type: "locate", tick: BAR - 1920 }, { type: "playStop" }]);
    app.sent.length = 0;
    scene((s) => {
      s.transport.state = "playing";
    });
    flushSync();
    all('[data-test="pedal-listen"]')[0]!.click();
    expect(app.sent).toEqual([{ type: "locate", tick: BAR - 1920 }]);
  });

  it("does nothing while recording, and says so when nothing is found", () => {
    scene((s) => {
      s.transport.state = "recording";
    });
    pedalFix.open = true;
    show(PedalBox);
    q('[data-test="pedal-fix"]')!.click();
    all('[data-test="pedal-listen"]')[0]!.click();
    expect(app.sent).toEqual([]);

    scene((s) => {
      s.pianoRoll.pedal = { spots: [] };
    });
    flushSync();
    expect(text(q('[data-test="pedal-found"]'))).toBe("にごる所は見つかりませんでした");
    expect(q('[data-test="pedal-fix"]')!.getAttribute("aria-disabled")).toBe("true");
  });

  it("closes when no take is shown", () => {
    scene();
    pedalFix.open = true;
    show(PedalBox);
    scene((s) => {
      s.pianoRoll.take = null;
    });
    flushSync();
    expect(q('[data-test="pedal-box"]')).toBeNull();
    expect(pedalFix.open).toBe(false);
  });
});

describe("what the screen keeps", () => {
  it("the spots taken out are forgotten when another clip is shown", () => {
    pedalFixFor(10);
    togglePedalSpot(BAR);
    togglePedalSpot(2 * BAR);
    togglePedalSpot(BAR);
    expect(pedalFix.excluded).toEqual([2 * BAR]);
    pedalFixFor(10);
    expect(pedalFix.excluded).toEqual([2 * BAR]);
    pedalFixFor(11);
    expect(pedalFix.excluded).toEqual([]);
  });
});

describe("the fake and the texts", () => {
  it("the fake takes the spots put right off the list, only for the shown take", () => {
    const left = reducePedal(view, { type: "fixPedal", take: 40, spots: [0, 3] }, 40);
    expect(left.spots.map((s) => s.at)).toEqual([lateSmall.at, early.at, fingers.at]);
    expect(reducePedal(view, { type: "fixPedal", take: 39, spots: [0] }, 40)).toBe(view);
    expect(reducePedal(view, { type: "fixPedal", take: 40, spots: [3] }, 40)).toBe(view);
    expect(reducePedal(view, { type: "undo" }, 40)).toBe(view);
  });

  it("the scene has the spots", () => {
    expect(fakeScene("r14O2")!.state.pianoRoll.pedal).toEqual(fakePedalSpots());
    expect(fakeScene("pianoRoll")!.state.pianoRoll.pedal).toEqual(fakePedal());
  });

  it("the English follows", () => {
    expect(enTexts["pedal.late"]).toBe("Let go {ms} ms late");
    expect(enTexts["pedal.fix"]).toBe("Fix ({count} places)");
  });
});
