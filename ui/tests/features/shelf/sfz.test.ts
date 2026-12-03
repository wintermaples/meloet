// SFZ files. The shelf's heading 「SFZ」 and its rows (what each says on its right and on hover), the notice of a
// file that is not found, the drum rows of a kit, the words of the status line, the drop box and the parameters panel.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppState, SfzView, StatusMessage } from "../../../src/bridge";
import { fakeScene } from "../../../scenes/fake";
import FileDropNotice from "../../../src/features/arrange/FileDropNotice.svelte";
import ParamsPanel from "../../../src/features/params/ParamsPanel.svelte";
import { drumKeysOf, keysDrums, trackDrums } from "../../../src/model/drums";
import Shelf from "../../../src/features/shelf/Shelf.svelte";
import { sfzProblem, sfzRowNote, sfzRowTip, sfzSaid, sfzSkippedTip } from "../../../src/model/sfz";
import { SFZ_HEADING, favoriteCount, shelfCounts, shelfModel, type ShelfLook } from "../../../src/features/shelf/shelfList";
import { sameSound, soundNameText, soundRefName, standInTip } from "../../../src/model/sounds";
import { t } from "../../../src/text";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

const scene = (name: string): AppState => fakeScene(name)!.state;
const look: ShelfLook = { query: "", favoritesOnly: false, open: {}, searchOpen: {}, searchFor: "" };

const kit: SfzView = {
  file: "Room Kit.sfz",
  name: "Room Kit",
  kit: true,
  regions: 48,
  leftOut: 6,
  skipped: ["<effect>", "amp_velcurve_N", "cutoff", "fil_type", "lfoN_freq", "resonance", "sw_last", "trigger"],
  skippedKinds: 10,
  bytes: 1,
};

describe("the shelf", () => {
  it("lists the SFZ files under one heading after the SF2 files, open after one was added", () => {
    const s = scene("r14X6Shelf");
    const model = shelfModel("instruments", s.shelf, s.library, look);
    const ids = model.entries.map((e) => e.id);
    expect(ids.indexOf(SFZ_HEADING)).toBeGreaterThan(ids.indexOf("f:FluidR3_GM.sf2"));
    const heading = model.entries.find((e) => e.id === SFZ_HEADING);
    expect(heading).toMatchObject({ kind: "heading", label: "SFZ", count: "2", folded: false });
    const rows = model.rows.filter((r) => r.sound?.kind === "sfz");
    expect(rows.map((r) => r.name)).toEqual(["Room Kit", "Upright"]);
    expect(rows[0]!.sound).toEqual({ kind: "sfz", file: "Room Kit.sfz" });
    expect(shelfCounts(s.shelf, s.library).instruments).toBe(shelfCounts(s.shelf, { ...s.library, sfz: [] }).instruments + 2);
    // Folded once nothing was added since meloet started.
    const folded = shelfModel("instruments", s.shelf, { ...s.library, openedSfz: null }, look);
    expect(folded.entries.find((e) => e.id === SFZ_HEADING)).toMatchObject({ folded: true });
    // Found by name; not in the effects.
    const found = shelfModel("instruments", s.shelf, s.library, { ...look, query: "upri", searchFor: "upri" });
    expect(found.rows.map((r) => r.name)).toContain("Upright");
    expect(shelfModel("effects", s.shelf, s.library, look).entries.some((e) => e.id === SFZ_HEADING)).toBe(false);
    // With none added, the heading is there alone, for its 「SFZ を足す…」; not while searching or in the favorites.
    const none = shelfModel("instruments", s.shelf, { ...s.library, sfz: [], openedSfz: null }, look);
    expect(none.entries.find((e) => e.id === SFZ_HEADING)).toMatchObject({ kind: "heading", count: "0", addSfz: true });
    const searched = shelfModel("instruments", s.shelf, { ...s.library, sfz: [] }, { ...look, query: "piano", searchFor: "piano" });
    expect(searched.entries.some((e) => e.id === SFZ_HEADING)).toBe(false);
  });

  it("stars an SFZ file as a sound of the shelf", () => {
    const s = scene("r14X6Shelf");
    const shelf = { ...s.shelf, favoriteSounds: [{ kind: "sfz" as const, file: "Upright.sfz" }, { kind: "sfz" as const, file: "Gone.sfz" }] };
    expect(favoriteCount("instruments", shelf, s.library) - favoriteCount("instruments", { ...shelf, favoriteSounds: [] }, s.library)).toBe(1);
    const only = shelfModel("instruments", shelf, s.library, { ...look, favoritesOnly: true });
    expect(only.rows.filter((r) => r.sound?.kind === "sfz").map((r) => r.name)).toEqual(["Upright"]);
  });

  it("says what a file has and meloet does not read, on the right and on hover", () => {
    expect(sfzRowNote(kit)).toBe("キット ・ 読めない書き方 10");
    expect(sfzRowNote({ ...kit, kit: false, skippedKinds: 0, skipped: [] })).toBeNull();
    expect(sfzSkippedTip(kit)).toBe(
      t("sfz.skippedTip", { names: "<effect>、amp_velcurve_N、cutoff、fil_type、lfoN_freq、resonance ほか 4" }),
    );
    expect(sfzRowTip(kit)).toBe(`${sfzSkippedTip(kit)}\n${t("sfz.leftOutTip", { count: 6 })}`);
    expect(sfzRowTip({ ...kit, skippedKinds: 0, skipped: [], leftOut: 0 })).toBeNull();
  });
});

describe("names and the drum rows", () => {
  it("name an SFZ sound and tell it apart", () => {
    const s = scene("r14X6Shelf");
    expect(sameSound({ kind: "sfz", file: "a.sfz" }, { kind: "sfz", file: "a.sfz" })).toBe(true);
    expect(sameSound({ kind: "sfz", file: "a.sfz" }, { kind: "sfz", file: "b.sfz" })).toBe(false);
    expect(soundRefName({ kind: "sfz", file: "Upright.sfz" }, s.library)).toBe("Upright");
    expect(soundRefName({ kind: "sfz", file: "Gone.sfz" }, s.library)).toBe("Gone.sfz");
    expect(soundNameText({ kind: "sfz", name: "Upright", file: "Upright.sfz" })).toBe("Upright ・ Upright.sfz");
    expect(standInTip("sfzMissing", { kind: "sfz", file: "Upright.sfz", name: "Upright", kit: false })).toBe(
      "Upright.sfz が見つからないので、サイン波で鳴らしています。",
    );
  });

  it("give a kit the rows of its keys, named by General MIDI", () => {
    const s = scene("r14X6Shelf");
    const track = s.song.tracks[3]!;
    expect(trackDrums(track)).toBe("sf2");
    expect(drumKeysOf(track, "sf2")).toEqual([49, 42, 38, 36]);
    expect(trackDrums({ ...track, sound: { kind: "sfz", file: "Upright.sfz", name: "Upright", kit: false } })).toBe(false);
    // Tried on the shelf: the row decides.
    expect(keysDrums({ ...s, shelf: { ...s.shelf, selectedSound: { kind: "sfz", file: "Room Kit.sfz" } } })).toBe("sf2");
    expect(keysDrums(s)).toBe(false);
  });
});

describe("the status line", () => {
  it("says what came of adding a file, and of reading it", () => {
    const said = (m: StatusMessage) => {
      const s = sfzSaid(m)!;
      return t(s.key, s.values);
    };
    expect(said({ id: "sfzAdded", file: "Upright.sfz", regions: 176, skipped: 0 })).toBe("Upright.sfz を足しました。リージョン 176");
    expect(said({ id: "sfzAdded", file: "Kit.sfz", regions: 48, skipped: 3 })).toBe("Kit.sfz を足しました。リージョン 48 ・ 読めない書き方 3");
    expect(said({ id: "sfzNotAdded", file: "Kit.sfz", problem: { kind: "diskFull", neededBytes: 150_400_000 } })).toBe(
      "ディスクがいっぱいで、Kit.sfz をうつせません（あと 150 MB 要ります）。",
    );
    expect(said({ id: "sfzNotAdded", file: "Kit.sfz", problem: { kind: "tooBig", maxMb: 2048 } })).toBe("Kit.sfz は大きすぎるので足せません（音は 2048 MB まで）。");
    expect(said({ id: "sfzUnplayable", file: "Kit.sfz", problem: { kind: "noSamples" } })).toBe(t("sfz.unplayable", { file: "Kit.sfz" }));
    expect(said({ id: "sfzMissing", file: "Kit.sfz", tracks: 2 })).toBe("曲で使っている Kit.sfz が見つかりません。2 本のトラックはサイン波で鳴らしています。");
    expect(said({ id: "sfzDragging" })).toBe("SFZ のファイルを持ってきています");
    expect(sfzSaid({ id: "sf2Dragging" })).toBeNull();
    expect(sfzProblem("a.sfz", { kind: "notSfz" }, true).key).toBe("sfz.notSfz");
  });
});

describe("the parts", () => {
  let mounted: Record<string, unknown> | null = null;
  let target: HTMLElement;
  beforeEach(() => {
    app.reset();
    target = document.createElement("div");
    target.className = "app";
    document.body.append(target);
  });
  afterEach(() => {
    if (mounted) unmount(mounted);
    mounted = null;
    target.remove();
  });
  const q = (sel: string) => target.querySelector<HTMLElement>(sel);

  it("the shelf has 「SFZ を足す…」, the rows' notes and the notice of a missing file", () => {
    app.setState(scene("r14X6Shelf"));
    mounted = mount(Shelf, { target });
    flushSync();
    expect(q('[data-group="z:sfz"]')?.textContent?.replace(/\s+/g, " ").trim()).toBe("▾ SFZ 2");
    expect(q('[data-test="shelf-sfz-note"]')?.textContent).toBe("キット ・ 読めない書き方 3");
    q('[data-test="shelf-sfz-heading"] [data-test="shelf-add-sfz"]')!.click();
    expect(app.sent.at(-1)).toEqual({ type: "addSfz" });
    unmount(mounted);
    app.setState(scene("r14X6Missing"));
    mounted = mount(Shelf, { target });
    flushSync();
    expect(q('[data-test="shelf-notice-sfz"] .say')?.textContent).toBe(t("sfz.missing", { file: "Upright.sfz", count: 1 }));
    q('[data-test="shelf-notice-sfz"] [data-test="shelf-remove-missing"]')!.click();
    expect(app.sent.at(-1)).toEqual({ type: "removeMissing", missing: { kind: "sfz", file: "Upright.sfz" } });
  });

  it("the drop box says the SFZ goes to the shelf", () => {
    const s = scene("r14X6Drop");
    mounted = mount(FileDropNotice, { target, props: { drop: s.workspace.fileDrop! } });
    flushSync();
    expect(q('[data-test="file-drop-name"]')?.textContent).toBe("Room Kit.sfz");
    expect(q('[data-test="file-drop-sfz-say"]')?.textContent).toBe(t("sfz.dropHere"));
  });

  it("the parameters panel shows the format mark and what is not read", () => {
    app.setState(scene("r14X6Params"));
    mounted = mount(ParamsPanel, { target, props: { onfold: () => {} } });
    flushSync();
    expect(q('[data-test="params-name"]')?.textContent).toBe("Room Kit");
    expect(q('[data-test="params-format"]')?.textContent).toBe("SFZ");
    expect(q('[data-test="params-sfz-skipped"]')?.textContent).toBe(t("sfz.skippedTip", { names: "<effect>、amp_velcurve_N、cutoff" }));
  });
});
