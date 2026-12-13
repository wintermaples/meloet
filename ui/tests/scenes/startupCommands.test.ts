// The startup commands (crates/meloet-protocol/src/startup_commands.rs): their place in the state, the scene and the fake's answers.
import { describe, expect, it } from "vitest";
import { createFakeTransport, fakeScene, fakeState } from "../../scenes";
import { STARTUP_WAIT_MAX_S, type AppState, type Command, type ServerMessage } from "../../src/bridge/types";

const state = (scene: string) => fakeScene(scene)!.state;

async function open(scene: string) {
  const start = state(scene);
  const transport = createFakeTransport(structuredClone(start));
  const held = { s: structuredClone(start) as AppState };
  await transport.subscribe(
    (m: ServerMessage) => {
      if (m.kind !== "patch") return;
      held.s = { ...held.s };
      for (const c of m.changes) (held.s as Record<string, unknown>)[c.section] = c.value;
    },
    () => {},
  );
  return { held, send: async (c: Command) => void (await transport.send(c)) };
}

describe("startup commands in the state", () => {
  it("a new song: no startup command, no Wine, nothing waits; a command waits at most 120 s", () => {
    const p = fakeState().plugins;
    expect([p.startupCommands, p.wineUsable, p.startupWaitUntilUs]).toEqual([[], false, null]);
    expect(STARTUP_WAIT_MAX_S).toBe(120);
  });

  it("startupCommands: a Wine command running, a Linux one ended with 1, the scan under way and a plugin of the song still read", () => {
    const s = state("startupCommands");
    expect(s.plugins.startupCommands.map((c) => [c.id, c.wine, c.state])).toEqual([
      [1, true, { kind: "running" }],
      [2, false, { kind: "ended", code: 1 }],
    ]);
    expect([s.plugins.wineUsable, s.plugins.startupWaitUntilUs]).toEqual([true, null]);
    expect(s.plugins.scan).toEqual({ state: "running", done: 37, total: 112 });
    const loading = s.song.tracks.flatMap((t) => (t.sound.kind === "plugin" && t.sound.state === "loading" ? [t.sound.name] : []));
    expect(loading).toEqual(["Surge XT"]);
  });
});

describe("the fake's answers to the startup command intents", () => {
  it("add joins the end with an id of its own; set changes it; run starts it once; remove takes it away", async () => {
    const { held, send } = await open("startupCommands");
    await send({ type: "addStartupCommand", line: "helper --now", wine: false, waitS: 3 });
    expect(held.s.plugins.startupCommands.at(-1)).toEqual({ id: 3, line: "helper --now", wine: false, waitS: 3, state: { kind: "notStarted" } });
    await send({ type: "setStartupCommand", id: 3, line: "helper --later", wine: false, waitS: 7 });
    expect(held.s.plugins.startupCommands.at(-1)).toMatchObject({ id: 3, line: "helper --later", waitS: 7 });
    await send({ type: "runStartupCommand", id: 3 });
    expect(held.s.plugins.startupCommands.at(-1)!.state).toEqual({ kind: "running" });
    await send({ type: "removeStartupCommand", id: 3 });
    expect(held.s.plugins.startupCommands.map((c) => c.id)).toEqual([1, 2]);
  });

  it("a Wine command with no usable Wine cannot run; an id the list does not have changes nothing", async () => {
    const { held, send } = await open("scanning");
    await send({ type: "addStartupCommand", line: '"C:\\Tools\\Helper.exe"', wine: true, waitS: 0 });
    await send({ type: "runStartupCommand", id: 1 });
    expect(held.s.plugins.startupCommands.map((c) => [c.id, c.state])).toEqual([[1, { kind: "unsupported" }]]);
    const before = structuredClone(held.s.plugins);
    await send({ type: "setStartupCommand", id: 9, line: "x", wine: false, waitS: 0 });
    await send({ type: "removeStartupCommand", id: 9 });
    await send({ type: "runStartupCommand", id: 9 });
    expect(held.s.plugins).toEqual(before);
  });
});
