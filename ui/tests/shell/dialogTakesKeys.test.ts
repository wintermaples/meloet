// A dialog that comes in front while a box is being typed in behind it takes the keys at once: the box ends as it does on
// blur, and the first Esc or Enter belongs to the dialog.
import { flushSync, mount, unmount } from "svelte";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { Command } from "../../src/bridge";
import { installTransport } from "../../src/bridge";
import { createFakeTransport } from "../../scenes";
import { installFakeTransport } from "../../scenes/install";
import App from "../../src/shell/App.svelte";
import { current } from "../../src/state/app.svelte";

vi.mock("../../src/shell/Surface.svelte", () => ({ default: () => {} }));

const settle = async () => {
  for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0));
  flushSync();
};

const press = (key: string, init: KeyboardEventInit = {}) =>
  (document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init }));

// jsdom lays nothing out: the arrange gets a width, so the marker and its name field are drawn.
const proto = HTMLElement.prototype;
const had = Object.getOwnPropertyDescriptor(proto, "clientWidth");
beforeAll(() => Object.defineProperty(proto, "clientWidth", { configurable: true, get: () => 1000 }));
afterAll(() => had && Object.defineProperty(proto, "clientWidth", had));

describe("a dialog opened while the marker's name is being typed (?scene=markerRenaming)", () => {
  let app: ReturnType<typeof mount>;
  let sent: Command[];

  beforeEach(async () => {
    sent = [];
    history.replaceState(null, "", "/?scene=markerRenaming&scale=100");
    installTransport(() => {
      const fake = createFakeTransport();
      return { ...fake, send: (c: Command) => (sent.push(c), fake.send(c)) };
    });
    app = mount(App, { target: document.body });
    await settle();
  });
  afterEach(() => {
    unmount(app);
    history.replaceState(null, "", "/");
    installFakeTransport();
  });

  const nameField = () => document.activeElement as HTMLInputElement;

  async function typing(): Promise<void> {
    expect(nameField()).toBeInstanceOf(HTMLInputElement);
    nameField().value = "サビ";
    nameField().dispatchEvent(new Event("input", { bubbles: true }));
    await settle();
  }

  it("Ctrl Q: the question takes the focus, the name ends as on blur, and one Esc closes the question", async () => {
    await typing();
    press("q", { ctrlKey: true, code: "KeyQ" });
    await settle();
    expect(current.state!.workspace.songDialog?.kind).toBe("unsaved");
    expect(document.activeElement).not.toBeInstanceOf(HTMLInputElement);
    expect(sent.map((c) => c.type)).toContain("closeMarkerName");
    expect(sent.map((c) => c.type)).not.toContain("renameMarker");
    sent.length = 0;
    press("Escape");
    await settle();
    expect(current.state!.workspace.songDialog).toBeNull();
    expect(sent).toEqual([{ type: "back" }]);
  });

  it("Ctrl Q, then Enter takes the question's bright button", async () => {
    await typing();
    press("q", { ctrlKey: true, code: "KeyQ" });
    await settle();
    sent.length = 0;
    press("Enter");
    await settle();
    expect(sent.map((c) => c.type)).toEqual(["answerSongDialog"]);
    expect(current.state!.workspace.songDialog).toBeNull();
  });

  it("Ctrl , opens the sound settings over the box; Esc then closes the settings", async () => {
    await typing();
    press(",", { ctrlKey: true, code: "Comma" });
    await settle();
    expect(current.state!.workspace.settings).not.toBeNull();
    expect(document.activeElement).not.toBeInstanceOf(HTMLInputElement);
    expect(sent.map((c) => c.type)).toContain("closeMarkerName");
    sent.length = 0;
    press("Escape");
    await settle();
    expect(current.state!.workspace.settings).toBeNull();
  });
});
