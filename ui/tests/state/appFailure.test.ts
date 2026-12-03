// Failures after the screen is up are written to the console, besides being kept in `current.failure`.
import { afterEach, expect, it, vi } from "vitest";
import { current, post, send } from "../../src/state/app.svelte";

vi.mock("../../src/bridge", async (original) => ({
  ...(await original<typeof import("../../src/bridge")>()),
  send: () => Promise.reject(new Error("refused")),
  post: () => Promise.reject(new Error("gone")),
}));

afterEach(() => vi.restoreAllMocks());

it("an intent that fails is written to the console", async () => {
  const logged = vi.spyOn(console, "error").mockImplementation(() => {});
  expect(await send({ type: "undo" })).toBeNull();
  post({ type: "undo" });
  await Promise.resolve();
  await Promise.resolve();
  expect(logged.mock.calls.map((c) => String(c.at(-1)))).toEqual(["Error: refused", "Error: gone"]);
  expect(current.failure).toBe("Error: gone");
});
