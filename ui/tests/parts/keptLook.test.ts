// What a part draws after a release until the state that carries the result is here (parts/keptLook.svelte.ts).
import { beforeEach, describe, expect, it, vi } from "vitest";
import { keptLook } from "../../src/parts/keptLook.svelte";
import * as app from "../support/fake-app.svelte";

vi.mock("../../src/state/app.svelte", () => import("../support/fake-app.svelte"));

beforeEach(() => app.reset());

/** A reply the test hands over when it says so. */
function later(): { sent: Promise<number | null>; answer(rev: number | null): Promise<void> } {
  let answer: (rev: number | null) => void = () => {};
  const sent = new Promise<number | null>((r) => (answer = r));
  return {
    sent,
    async answer(rev) {
      answer(rev);
      await sent;
      await Promise.resolve();
    },
  };
}

describe("a look kept after release", () => {
  it("stays until the state of the reply's rev is here, also when the reply comes before that state", async () => {
    const look = keptLook<string>();
    app.setRev(3);
    const r = later();
    look.keep("moved", r.sent);
    expect(look.now).toBe("moved");
    await r.answer(5);
    expect(look.now).toBe("moved");
    app.setRev(4);
    expect(look.now).toBe("moved");
    app.setRev(5);
    expect(look.now).toBeNull();
  });

  it("the state comes before the reply: it stays until the reply says that state is the one", async () => {
    const look = keptLook<string>();
    const r = later();
    look.keep("moved", r.sent);
    app.setRev(5);
    expect(look.now).toBe("moved");
    await r.answer(5);
    expect(look.now).toBeNull();
  });

  it("goes at once when core refused (the reply names a rev the screen has), also after other states came", async () => {
    const look = keptLook<string>();
    app.setRev(3);
    const r = later();
    look.keep("moved", r.sent);
    // Other diffs came between the release and the answer (a count-in began).
    app.setRev(6);
    await r.answer(6);
    expect(look.now).toBeNull();
  });

  it("goes at once when the send failed", async () => {
    const look = keptLook<string>();
    const r = later();
    look.keep("moved", r.sent);
    await r.answer(null);
    expect(look.now).toBeNull();
  });

  it("a look kept again is not let go of by the reply to the one before", async () => {
    const look = keptLook<string>();
    const first = later();
    const second = later();
    look.keep("first", first.sent);
    look.keep("second", second.sent);
    await first.answer(1);
    app.setRev(1);
    expect(look.now).toBe("second");
    await second.answer(2);
    expect(look.now).toBe("second");
    app.setRev(2);
    expect(look.now).toBeNull();
  });

  it("drop lets go now, and a reply that comes after does not bring it back", async () => {
    const look = keptLook<string>();
    const r = later();
    look.keep("moved", r.sent);
    look.drop();
    expect(look.now).toBeNull();
    await r.answer(7);
    expect(look.now).toBeNull();
  });

  it("a result drawn later than its state: stays past the state while the part says it is still coming", async () => {
    let coming = true;
    const look = keptLook<string>(() => coming);
    const r = later();
    look.keep("moved", r.sent);
    await r.answer(2);
    app.setRev(2);
    expect(look.now).toBe("moved");
    coming = false;
    app.setRev(3);
    expect(look.now).toBeNull();
  });
});
