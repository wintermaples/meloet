// taken: what an action acts on is read once when it begins; still() says whether the part shows the same one.
import { expect, it } from "vitest";
import { taken } from "../../src/parts/taken";

it("keeps what was read at the start, and still() follows what is read now", () => {
  let now = { strip: { kind: "track", id: 1 }, slot: 0 };
  const on = taken(() => now);
  expect(on.at).toEqual({ strip: { kind: "track", id: 1 }, slot: 0 });
  // The same place in a new object is the same.
  now = { strip: { kind: "track", id: 1 }, slot: 0 };
  expect(on.still()).toBe(true);
  now = { strip: { kind: "track", id: 2 }, slot: 0 };
  expect(on.still()).toBe(false);
  expect(on.at).toEqual({ strip: { kind: "track", id: 1 }, slot: 0 });
});

it("compares with the function given", () => {
  let id = 5;
  const on = taken(
    () => ({ id, name: `n${id}` }),
    (a, b) => a.id === b.id,
  );
  expect(on.still()).toBe(true);
  id = 6;
  expect(on.still()).toBe(false);
});
