// The proposals of an AI: which parts are chosen (with the parts they need), the texts of a part, the intents of the
// box, and the fake. Hearing is listening only; the one step is 「えらんだ N つを曲に入れる」.
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, ProposalPartView, ProposalView, ProposalsView } from "../../../src/bridge";
import { fakeScene, type FakeState } from "../../../scenes";
import { fakeProposals, reduceProposals } from "../../../scenes";
import { stepNameText } from "../../../src/features/history/stepText";
import ProposalBox from "../../../src/features/ai/ProposalBox.svelte";
import {
  acceptCommand,
  allParts,
  closedParts,
  heardNow,
  hearCommand,
  hearSongCommand,
  partCounts,
  partText,
  proposalLevelLine,
  shownProposal,
  togglePart,
} from "../../../src/features/ai/proposal";
import { forgetGone, pickedOf, proposalUi, setPicked } from "../../../src/features/ai/proposalUi.svelte";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  proposalUi.looked = null;
  proposalUi.picked = {};
  target = document.createElement("div");
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  flushSync();
});
// eslint-disable-next-line @typescript-eslint/no-explicit-any
function show(component: Component<any>, state: AppState): void {
  if (mounted) unmount(mounted);
  app.setState(state);
  mounted = mount(component, { target, props: {} });
  flushSync();
}
const scene = (name: string) => structuredClone(fakeScene(name)!.state as FakeState);
const q = (id: string) => document.querySelector<HTMLButtonElement>(`[data-test="${id}"]`);
const all = (id: string) => [...document.querySelectorAll<HTMLButtonElement>(`[data-test="${id}"]`)];
const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? null;
/** The disabled look of `.m-btn` (common.css) hangs on aria-disabled; the button stays in the keyboard's order, as the others. */
const shownDisabled = (b: HTMLButtonElement) => {
  expect(b.disabled).toBe(false);
  return b.getAttribute("aria-disabled") === "true";
};
/** A press, and Enter on the focused button (which the browser turns into a click). */
function pressAndEnter(b: HTMLButtonElement): void {
  b.click();
  b.focus();
  b.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  b.click();
  flushSync();
}

const part = (change: Partial<ProposalPartView> = {}): ProposalPartView => ({
  strip: { kind: "track", id: 2 },
  kind: "notes",
  name: "ベース",
  added: 0,
  removed: 0,
  changed: 0,
  needs: [],
  heard: true,
  empty: false,
  ...change,
});

// Parts 0 and 1 are a clip moved between two tracks; part 3 (lanes) needs part 2 (effects).
const linked: ProposalView = {
  id: 7,
  parts: [part({ needs: [1] }), part({ strip: { kind: "track", id: 3 }, needs: [0] }), part({ kind: "effects" }), part({ kind: "automation", needs: [2] }), part({ strip: null, kind: "tempo", name: "" })],
};

// Parts 0 and 1 (a send and a lane of a send to a return the proposal adds) bring nothing without part 3, which has the return.
const hollow: ProposalView = {
  id: 9,
  parts: [
    part({ kind: "mix", empty: true }),
    part({ strip: { kind: "track", id: 3 }, kind: "automation", name: "歌", empty: true }),
    part({ strip: { kind: "track", id: 3 }, kind: "mix", name: "歌", changed: 1 }),
    part({ strip: null, kind: "other", name: "" }),
  ],
};

describe("the chosen parts", () => {
  it("are all of them at first", () => {
    expect(allParts(linked)).toEqual([0, 1, 2, 3, 4]);
    expect(pickedOf(linked)).toEqual([0, 1, 2, 3, 4]);
  });

  it("take along the parts they need, in the order of the parts", () => {
    expect(closedParts(linked, [1])).toEqual([0, 1]);
    expect(closedParts(linked, [3])).toEqual([2, 3]);
    expect(closedParts(linked, [4, 2])).toEqual([2, 4]);
    expect(closedParts(linked, [9])).toEqual([]);
  });

  it("a part taken out takes out the parts that need it, and not the parts it needs", () => {
    expect(togglePart(linked, [0, 1, 2, 3, 4], 0)).toEqual([2, 3, 4]);
    expect(togglePart(linked, [0, 1, 2, 3, 4], 2)).toEqual([0, 1, 4]);
    expect(togglePart(linked, [0, 1, 2, 3, 4], 3)).toEqual([0, 1, 2, 4]);
    expect(togglePart(linked, [4], 3)).toEqual([2, 3, 4]);
    expect(togglePart(linked, [], 1)).toEqual([0, 1]);
    expect(togglePart(linked, [4], 9)).toEqual([4]);
  });

  it("are kept for each proposal and forgotten with it", () => {
    setPicked(linked, [4]);
    proposalUi.looked = 7;
    expect(pickedOf(linked)).toEqual([4]);
    forgetGone({ list: [linked], stale: false, heard: null });
    expect(pickedOf(linked)).toEqual([4]);
    forgetGone(null);
    expect(pickedOf(linked)).toEqual([0, 1, 2, 3, 4]);
    expect(proposalUi.looked).toBeNull();
  });
});

describe("the texts of a part", () => {
  const s = scene("r14AI3");
  it("name the track as the proposal has it, the strip as the mixer does, and the song", () => {
    expect(partText(part(), s.song, s.library)).toBe("ベース ・ ノート");
    expect(partText(part({ strip: { kind: "master" }, kind: "mix", name: "" }), s.song, s.library)).toBe("マスター ・ ミックス");
    expect(partText(part({ strip: null, kind: "tempo", name: "" }), s.song, s.library)).toBe("曲 ・ テンポと拍子");
    expect(partText(part({ strip: { kind: "track", id: 90 }, kind: "newTrack", name: "ストリングス" }), s.song, s.library)).toBe("ストリングス ・ 新しいトラック");
  });

  it("say what it holds, the pieces that are not 0", () => {
    expect(partCounts(part({ added: 24 }))).toEqual(["24 個ふえる"]);
    expect(partCounts(part({ added: 2, removed: 3, changed: 1 }))).toEqual(["2 個ふえる", "3 個へる", "1 か所変わる"]);
    expect(partCounts(part())).toEqual([]);
  });

  it("the step is named with how many parts", () => {
    expect(stepNameText({ kind: "acceptProposal", count: 2 })).toBe("AI の案をもらう（2 個）");
  });
});

describe("the intents", () => {
  const view: ProposalsView = { list: [linked, { id: 8, parts: [part()] }], stale: false, heard: null };
  const heard = { id: 8, parts: [0], then: true, lost: 0, level: { matched: true, over: { kind: "here" as const }, bars: null, louderDb: null, state: { kind: "idle" as const } } };

  it("hearing sends the chosen parts with the parts they need", () => {
    expect(hearCommand(linked, [3])).toEqual({ type: "hearProposal", proposal: 7, parts: [2, 3] });
  });

  it("「今の曲」 is sent only while a proposal is heard", () => {
    expect(hearSongCommand(null)).toBeNull();
    expect(hearSongCommand({ ...heard, then: false })).toBeNull();
    expect(hearSongCommand(heard)).toEqual({ type: "hearProposalSong" });
    expect(heardNow(heard)).toBe(8);
    expect(heardNow({ ...heard, then: false })).toBeNull();
    expect(heardNow(null)).toBeNull();
  });

  it("taking needs a part, and proposals that are not stale", () => {
    expect(acceptCommand(view, linked, [1, 4])).toEqual({ type: "acceptProposal", proposal: 7, parts: [0, 1, 4] });
    expect(acceptCommand(view, linked, [])).toBeNull();
    expect(acceptCommand({ ...view, stale: true }, linked, [4])).toBeNull();
  });

  it("taking needs a part that brings something: parts that are all empty alone change nothing together", () => {
    expect(acceptCommand(view, hollow, [0])).toBeNull();
    expect(acceptCommand(view, hollow, [0, 1])).toBeNull();
    expect(acceptCommand(view, hollow, [0, 3])).toEqual({ type: "acceptProposal", proposal: 9, parts: [0, 3] });
    expect(acceptCommand(view, hollow, [2])).toEqual({ type: "acceptProposal", proposal: 9, parts: [2] });
    // They are heard as any other part.
    expect(hearCommand(hollow, [0])).toEqual({ type: "hearProposal", proposal: 9, parts: [0] });
  });

  it("the box lists the proposal heard, else the one looked at, else the first", () => {
    expect(shownProposal(view, null).id).toBe(7);
    expect(shownProposal(view, 8).id).toBe(8);
    expect(shownProposal(view, 99).id).toBe(7);
    expect(shownProposal({ ...view, heard: { ...heard, then: false } }, 7).id).toBe(8);
  });

  it("the line of the loudness reads as the mix box's", () => {
    const level = (louderDb: number | null, kind: "measured" | "measuring" | "idle" = "measured") => ({
      ...heard,
      level: { ...heard.level, louderDb, state: kind === "measuring" ? { kind, percent: 40 } : { kind } },
    });
    expect(proposalLevelLine(level(1.8))).toEqual({ kind: "differs", before: "AI の案だと", amount: "+1.8 dB", after: "大きくなっていました" });
    expect(proposalLevelLine(level(-2))).toEqual({ kind: "differs", before: "AI の案だと", amount: "2.0 dB", after: "小さくなっていました" });
    expect(proposalLevelLine(level(0))).toEqual({ kind: "text", text: "AI の案でも、大きさは変わりませんでした" });
    expect(proposalLevelLine(level(null, "measuring"))).toEqual({ kind: "text", text: "大きさをはかっています（40 %）" });
    expect(proposalLevelLine(level(null, "idle"))).toBeNull();
    expect(proposalLevelLine({ ...level(1.8), parts: [] })).toBeNull();
  });
});

describe("the box", () => {
  it("is not there with no proposal", () => {
    show(ProposalBox, scene("r14M10"));
    expect(q("proposal-box")).toBeNull();
  });

  it("lists the parts of the first proposal, all chosen, with the song heard", () => {
    show(ProposalBox, scene("r14AI3"));
    expect(text(q("proposal-title"))).toBe("AI の案が届いています");
    expect(q("proposal-song")!.getAttribute("aria-pressed")).toBe("true");
    expect(all("proposal-hear").map(text)).toEqual(["AI の案 1", "AI の案 2"]);
    expect(all("proposal-part").map(text)).toEqual([
      "もらう ベース ・ ノート 24 個ふえる",
      "もらう 歌 ・ エフェクト 1 か所変わる",
      "もらう マスター ・ ミックス 1 か所変わる",
      "もらう ストリングス ・ 新しいトラック 聞きくらべでは鳴りません",
    ]);
    expect(text(q("proposal-accept"))).toBe("えらんだ 4 つを曲に入れる");
    expect(q("proposal-match")).toBeNull();
    expect(q("proposal-stale")).toBeNull();
  });

  it("a proposal's button hears it with the chosen parts; a part pressed is left out", () => {
    show(ProposalBox, scene("r14AI3"));
    all("proposal-part-take")[2]!.click();
    flushSync();
    expect(text(all("proposal-part")[2]!)).toBe("いらない マスター ・ ミックス 1 か所変わる");
    expect(text(q("proposal-accept"))).toBe("えらんだ 3 つを曲に入れる");
    // Not heard yet: choosing sends nothing.
    expect(app.sent).toEqual([]);
    all("proposal-hear")[0]!.click();
    expect(app.sent).toEqual([{ type: "hearProposal", proposal: 1, parts: [0, 1, 3] }]);
    q("proposal-accept")!.click();
    expect(app.sent[1]).toEqual({ type: "acceptProposal", proposal: 1, parts: [0, 1, 3] });
  });

  it("while a proposal is heard, a part pressed is heard at once, and 「今の曲」 goes back to the song", () => {
    const s = scene("r14AI3Heard");
    show(ProposalBox, s);
    expect(all("proposal-hear")[0]!.getAttribute("aria-pressed")).toBe("true");
    expect(q("proposal-song")!.getAttribute("aria-pressed")).toBe("false");
    expect(text(q("proposal-level"))).toBe("AI の案だと+1.8 dB大きくなっていました");
    all("proposal-part-take")[0]!.click();
    expect(app.sent).toEqual([{ type: "hearProposal", proposal: 1, parts: [1, 2, 3] }]);
    q("proposal-song")!.click();
    expect(app.sent[1]).toEqual({ type: "hearProposalSong" });
    q("proposal-match")!.click();
    expect(app.sent[2]).toEqual({ type: "setListenMixMatch", on: false });
  });

  it("the other proposal's button shows its parts and hears it", () => {
    show(ProposalBox, scene("r14AI3"));
    all("proposal-hear")[1]!.click();
    flushSync();
    expect(app.sent).toEqual([{ type: "hearProposal", proposal: 2, parts: [0, 1] }]);
    expect(all("proposal-part").map(text)).toEqual(["もらう ベース ・ ミックス 2 か所変わる", "もらう 曲 ・ テンポと拍子"]);
  });

  it("stale proposals are neither heard nor taken, and can be dropped", () => {
    show(ProposalBox, scene("r14AI3Stale"));
    expect(text(q("proposal-stale"))).toBe("曲が変わったので、今は使えません。取り消して元に戻すと、また使えます");
    expect(all("proposal-hear").every(shownDisabled)).toBe(true);
    // No lit or shown look over the disabled one.
    expect(all("proposal-hear").map((b) => b.classList.contains("on") || b.classList.contains("shown"))).toEqual([false, false]);
    expect(shownDisabled(q("proposal-accept")!)).toBe(true);
    for (const b of [...all("proposal-hear"), q("proposal-accept")!]) pressAndEnter(b);
    expect(app.sent).toEqual([]);
    q("proposal-drop-one")!.click();
    q("proposal-drop-all")!.click();
    expect(app.sent).toEqual([
      { type: "dropProposals", proposal: 1 },
      { type: "dropProposals", proposal: null },
    ]);
  });
});

describe("the box, with parts that bring nothing alone", () => {
  const withHollow = (): FakeState => {
    const s = scene("r14AI3");
    s.workspace.proposals = { list: [hollow], stale: false, heard: null };
    return s;
  };
  const row = (index: number) => {
    const button = all("proposal-part-take")[index]!;
    return { text: text(all("proposal-part")[index]!), classes: button.className, pressed: button.getAttribute("aria-pressed"), disabled: button.disabled };
  };

  it("「曲に入れる」 is disabled while only such parts are chosen, and usable once the part they wait for is chosen too", () => {
    show(ProposalBox, withHollow());
    expect(shownDisabled(q("proposal-accept")!)).toBe(false);
    // Leave out the two parts that bring something.
    all("proposal-part-take")[2]!.click();
    all("proposal-part-take")[3]!.click();
    flushSync();
    expect(all("proposal-part").map(text)).toEqual(["もらう ベース ・ ミックス", "もらう 歌 ・ オートメーション", "いらない 歌 ・ ミックス 1 か所変わる", "いらない 曲 ・ そのほか（並び順など）"]);
    expect(shownDisabled(q("proposal-accept")!)).toBe(true);
    expect(text(q("proposal-accept"))).toBe("えらんだ 2 つを曲に入れる");
    pressAndEnter(q("proposal-accept")!);
    expect(app.sent).toEqual([]);
    // The part with the return.
    all("proposal-part-take")[3]!.click();
    flushSync();
    expect(shownDisabled(q("proposal-accept")!)).toBe(false);
    q("proposal-accept")!.click();
    expect(app.sent).toEqual([{ type: "acceptProposal", proposal: 9, parts: [0, 1, 3] }]);
  });

  it("looks the same as with nothing chosen", () => {
    show(ProposalBox, withHollow());
    for (const index of [2, 3]) all("proposal-part-take")[index]!.click();
    flushSync();
    const only = { classes: q("proposal-accept")!.className, disabled: shownDisabled(q("proposal-accept")!) };
    for (const index of [0, 1]) all("proposal-part-take")[index]!.click();
    flushSync();
    expect(text(q("proposal-accept"))).toBe("えらんだ 0 つを曲に入れる");
    expect({ classes: q("proposal-accept")!.className, disabled: shownDisabled(q("proposal-accept")!) }).toEqual(only);
    expect(only.disabled).toBe(true);
  });

  it("such a row is a row like any other: chosen and left out the same way, with no words of its own", () => {
    show(ProposalBox, withHollow());
    // Row 0 brings nothing alone, row 3 does; neither counts anything.
    const chosen = [row(0), row(3)];
    expect(chosen[0]).toEqual({ text: "もらう ベース ・ ミックス", classes: chosen[1]!.classes, pressed: "true", disabled: false });
    expect(chosen[1]!.text).toBe("もらう 曲 ・ そのほか（並び順など）");
    for (const index of [0, 3]) all("proposal-part-take")[index]!.click();
    flushSync();
    const left = [row(0), row(3)];
    expect(left[0]).toEqual({ text: "いらない ベース ・ ミックス", classes: left[1]!.classes, pressed: "false", disabled: false });
    expect(all("proposal-part")[0]!.querySelectorAll("[data-test]").length).toBe(all("proposal-part")[3]!.querySelectorAll("[data-test]").length);
  });
});

describe("the fake", () => {
  const proposalsOf = (state: FakeState, changes: { section: string; value: unknown }[]): ProposalsView | null => {
    const ws = changes.find((c) => c.section === "workspace")?.value as FakeState["workspace"] | undefined;
    return ws ? ws.proposals : state.workspace.proposals;
  };

  it("hears only the parts that can be heard, and makes no step of it", () => {
    const s = scene("r14AI3");
    const done = reduceProposals(s, { type: "hearProposal", proposal: 1, parts: [0, 3] })!;
    expect(done.row).toBeNull();
    expect(proposalsOf(s, done.changes)!.heard).toMatchObject({ id: 1, parts: [0], then: true });
    expect(reduceProposals(s, { type: "hearProposal", proposal: 9, parts: [0] })!.changes).toEqual([]);
  });

  it("Esc ends the hearing first and keeps the proposals; with none heard it is not the fake's", () => {
    const s = scene("r14AI3Heard");
    const done = reduceProposals(s, { type: "back" })!;
    expect(proposalsOf(s, done.changes)).toMatchObject({ heard: null, list: fakeProposals().list });
    expect(reduceProposals(scene("r14AI3"), { type: "back" })).toBeNull();
    expect(reduceProposals(scene("r14AI3"), { type: "setListenMixMatch", on: false })).toBeNull();
  });

  it("taking parts is one step and closes every proposal", () => {
    const s = scene("r14AI3Heard");
    const done = reduceProposals(s, { type: "acceptProposal", proposal: 1, parts: [0, 2] })!;
    expect(done.row).toMatchObject({ index: s.song.undoCount + 1, name: { kind: "acceptProposal", count: 2 } });
    expect(proposalsOf(s, done.changes)).toBeNull();
    expect(reduceProposals(s, { type: "acceptProposal", proposal: 1, parts: [] })).toEqual({ changes: [], row: null });
    const stale = scene("r14AI3Stale");
    expect(reduceProposals(stale, { type: "acceptProposal", proposal: 1, parts: [0] })).toEqual({ changes: [], row: null });
  });

  it("dropping one keeps the other, dropping all leaves none", () => {
    const s = scene("r14AI3Heard");
    const one = reduceProposals(s, { type: "dropProposals", proposal: 1 })!;
    expect(proposalsOf(s, one.changes)).toMatchObject({ list: [{ id: 2 }], heard: null });
    const every = reduceProposals(s, { type: "dropProposals", proposal: null })!;
    expect(proposalsOf(s, every.changes)).toBeNull();
    expect(every.row).toBeNull();
  });
});
