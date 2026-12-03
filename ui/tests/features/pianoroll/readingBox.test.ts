// The reading in place (spec 2) keeps its box in the piano roll band, hidden while no drag shows a reading: WebKit, painting
// on the CPU, repaints the whole band when a box leaves it, and every drag would end with that (docs/architecture.md 7).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createFakeTransport, fakeScene } from "../../../scenes";
import { decodeTake } from "../../../src/bridge/take";
import PianoRoll from "../../../src/features/pianoroll/PianoRoll.svelte";
import { dragReading } from "../../../src/state/drag.svelte";
import * as app from "../../support/fake-app.svelte";
import * as shown from "../../support/fake-shown.svelte";

vi.mock("../../../src/state/app.svelte", () => import("../../support/fake-app.svelte"));
vi.mock("../../../src/state/shown.svelte", () => import("../../support/fake-shown.svelte"));

let mounted: Record<string, unknown> | null = null;
let target: HTMLElement;
beforeEach(() => {
  app.reset();
  target = document.createElement("div");
  document.body.append(target);
});
afterEach(() => {
  if (mounted) unmount(mounted);
  mounted = null;
  target.remove();
  dragReading.text = null;
});

async function show(): Promise<void> {
  const s = fakeScene("pianoRoll")!.state;
  const track = s.song.tracks[0]!;
  const clip = track.clips.find((c) => c.id === s.arrange.pianoRollClip)!;
  const take = decodeTake(await createFakeTransport(s).takeNotes(clip.takeId));
  app.setState(s);
  shown.setShown({ clip, track, take });
  mounted = mount(PianoRoll, { target, props: { height: 400 } });
  flushSync();
}

describe("the reading in place keeps its box in the band", () => {
  it("before any drag the box is there, hidden, with no test name and no text", async () => {
    await show();
    const box = target.querySelector<HTMLElement>('section.band > .reading')!;
    expect(box).not.toBeNull();
    expect(box.classList.contains("hidden")).toBe(true);
    expect(box.getAttribute("aria-hidden")).toBe("true");
    expect(box.dataset.test).toBeUndefined();
    expect(box.textContent?.trim()).toBe("");
    expect(target.querySelector('[data-test="pr-reading"]')).toBeNull();
  });

  it("a reading with no place to show it (no drag in the note area) leaves the same box hidden", async () => {
    await show();
    const box = target.querySelector<HTMLElement>('section.band > .reading')!;
    dragReading.text = "C4 1.1.000";
    flushSync();
    expect(target.querySelector<HTMLElement>('section.band > .reading')).toBe(box);
    expect(box.classList.contains("hidden")).toBe(true);
  });
});
