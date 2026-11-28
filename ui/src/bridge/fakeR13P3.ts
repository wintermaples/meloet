// The fake's 「参考曲」 (round 13 P3). As in Rust: not a step; the toggle only while the reference is ready; while it is on, the
// status line says the gain in place of the summary.
import type { FakeState } from "./fake";
import type { Change, Command, ReferenceView, StatusMessage } from "./types";

/** The file a scene and 「参考曲を選ぶ…」 give: ready, 3.1 dB louder than the song. */
export const FAKE_REFERENCE: ReferenceView = { file: "好きな曲.flac", state: "ready", on: false, gainDb: -3.1 };
export const NO_REFERENCE: ReferenceView = { file: null, state: "none", on: false, gainDb: null };

/** E7's shape of a mastered song: louder and brighter than the scene's own (`fakeSpectrum`). */
const REFERENCE_SHAPE = [-9, -5, -3, -2, -3, -3, -4, -5, -5, -6, -6, -7, -7, -8, -9, -9, -10, -11, -11, -12, -14, -16, -19, -24];

/** The reference's 24 bands of a scene whose master sounds at `master` (1.0 = 0 dBFS), heard as loud as the song. */
export function fakeReferenceSpectrum(master: readonly [number, number] | undefined): number[] | undefined {
  const peak = Math.max(master?.[0] ?? 0, master?.[1] ?? 0);
  if (!(peak > 0)) return undefined;
  const db = 20 * Math.log10(peak);
  return REFERENCE_SHAPE.map((d) => Math.round(Math.min(Math.max((db + d + 72) / 72, 0), 1) * 255));
}

/** `null`: not this command. */
export function reduceReference(state: FakeState, command: Command): Change[] | null {
  const now = state.transport.reference;
  let next: ReferenceView;
  switch (command.type) {
    case "chooseReference":
      next = { ...FAKE_REFERENCE, on: false };
      break;
    case "removeReference":
      next = NO_REFERENCE;
      break;
    case "setReference":
      next = { ...now, on: command.on && now.state === "ready" };
      break;
    default:
      return null;
  }
  const said = state.status.message?.id === "referenceMatched";
  const message: StatusMessage | null = next.on
    ? { id: "referenceMatched", gainDb: next.gainDb }
    : said
      ? { id: "summary", loopBars: null, nothingSelected: true, notes: null }
      : state.status.message;
  return [
    { section: "transport", value: { ...state.transport, reference: next } },
    { section: "status", value: { message } },
  ];
}
