// The dialogs are painted from one list (commands/back.ts): the one that has the keys is always the last, so it is on top.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeAll, afterAll, describe, expect, it, vi } from "vitest";
import App from "../../src/shell/App.svelte";
import { dialogInFront } from "../../src/commands/back";
import { closeAbout, openAbout } from "../../src/state/about.svelte";
import { current, send } from "../../src/state/app.svelte";

vi.mock("../../src/shell/Surface.svelte", () => ({ default: () => {} }));

const settle = async () => {
  for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0));
  flushSync();
};

const painted = () => [...document.querySelectorAll("[data-dialog]")].map((e) => e.getAttribute("data-dialog"));

function scene(name: string): void {
  let app: ReturnType<typeof mount>;
  beforeAll(async () => {
    history.replaceState(null, "", `/?scene=${name}&scale=100`);
    app = mount(App, { target: document.body });
    await settle();
  });
  afterAll(() => {
    unmount(app);
    history.replaceState(null, "", "/");
  });
  afterEach(() => closeAbout());
}

describe("dialogs over a song dialog (?scene=unsaved)", () => {
  scene("unsaved");

  it("the sound settings opened over the question are painted under it", async () => {
    expect(painted()).toEqual(["song"]);
    await send({ type: "openSettings", advanced: false });
    await settle();
    expect(painted()).toEqual(["settings", "song"]);
    expect(painted().at(-1)).toBe(dialogInFront(current.state!));
  });

  it("the latency dialog stands in the place of the settings", async () => {
    await send({ type: "openLatencyMeasure" });
    await settle();
    expect(painted()).toEqual(["latency", "song"]);
    await send({ type: "closeLatencyMeasure" });
    await settle();
  });

  it("the AI record and About go on top as they take the keys", async () => {
    await send({ type: "openAiRecord" });
    await settle();
    expect(painted()).toEqual(["settings", "song", "aiRecord"]);
    openAbout();
    await settle();
    expect(painted()).toEqual(["settings", "song", "aiRecord", "about"]);
    expect(painted().at(-1)).toBe(dialogInFront(current.state!));
  });
});

describe("About over the scan's list (?scene=scanStopped)", () => {
  scene("scanStopped");

  it("About, which takes Esc first, is painted over the list", async () => {
    openAbout();
    await settle();
    expect(painted()).toEqual(["scanStopped", "about"]);
  });
});
