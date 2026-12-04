// The right-click menu of an insert slot names a place (a strip and a slot): a row pressed after another effect came to that
// place (undo, the AI link) does nothing; with the same effect there it acts as before.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { AppState } from "../../../src/bridge";
import { fakeScene } from "../../../scenes";
import MixerStrips from "../../../src/features/mixer/MixerStrips.svelte";
import { contextMenu, type MenuRow } from "../../../src/parts/menu/contextMenuState.svelte";
import * as app from "../../support/fake-app.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  contextMenu.open = null;
  target = document.createElement("div");
  target.className = "app";
  document.body.append(target);
  vi.useFakeTimers({ toFake: ["requestAnimationFrame", "cancelAnimationFrame"] });
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  contextMenu.open = null;
  vi.useRealTimers();
});

const scene = (): AppState => structuredClone(fakeScene("mixer")!.state);
/** Opens the menu of track 14's first slot (it holds an effect). */
function openMenu(): void {
  app.setState(scene());
  mounted = mount(MixerStrips, { target });
  flushSync();
  const slot = target.querySelector<HTMLElement>('[data-strip="track-14"] [data-test=mixer-insert]')!;
  slot.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 5, clientY: 5 }));
  flushSync();
}
const row = (label: string) => (contextMenu.open?.entries ?? []).find((e): e is MenuRow => e.kind === "row" && e.label === label)!;

it("a row pressed once another effect is in the slot does nothing", () => {
  openMenu();
  const remove = row("mixer.removeEffect");
  const bypass = row("params.bypass");
  const s = scene();
  const slots = s.song.tracks.find((tr) => tr.id === 14)!.slots;
  slots[0] = { ...slots[0]!, id: 999 };
  app.setState(s);
  flushSync();
  remove.run();
  bypass.run();
  expect(app.sent).toEqual([]);
});

it("with the same effect still there, a row acts on it", () => {
  openMenu();
  const s = scene();
  app.setState(s);
  flushSync();
  row("mixer.removeEffect").run();
  expect(app.sent).toEqual([{ type: "removeEffect", insert: { strip: { kind: "track", id: 14 }, slot: 0 } }]);
});
