// The fake's timing of a sung line: `moveVoiceBlobs`, `snapVoiceBlobs` and `alignVoiceBlobs` as one step
// each, with a new take id over the same voice and other warp markers, and `setVoiceLead` (not a step).
// A drag uses the screen's own arithmetic (voiceTime.ts), as Rust uses the model's. 「頭を拍に寄せる」 and 「主旋律に
// そろえる」 are rough: each chosen head goes as far as it fits, the blob with it where it does not touch the next one. The
// fake has no second voice to listen to: the lead's heads are made up, each chosen head's place moved by a few tens of
// milliseconds that depend on the blob.

import { cachedSourceMap, clipFrameAt, clipTickAt, followClipOf } from "../src/components/arrange/follow";
import { blobsShifted, warpTidied, type BlobSpan } from "../src/components/pianoroll/voiceTime";
import { TempoMap } from "../src/time/tempoMap";
import { atOf, type Marker } from "../src/time/warpMap";
import type { FakeState } from "./fake";
import { fakeSetVoiceLead, fakeVoiceBlobs, fakeVoiceRetake } from "./fakeR13V5";
import type { Change, ClipView, Command } from "../src/bridge/types";

/** How far the made-up lead's head is from the head of the blob that starts at `from`, in ms: −40 to +40. */
export const fakeLeadOffsetMs = (from: number) => ((Math.floor(from / 480) % 9) - 4) * 10;

/** `markers` with the head of blob `i` put at `goal` as far as it fits. */
function headPlaced(markers: readonly Marker[], spans: readonly BlobSpan[], i: number, goal: number): Marker[] {
  const span = spans[i]!;
  const d = Math.round(goal) - Math.max(0, Math.round(atOf(markers, span[0])));
  const touches = spans[i + 1]?.[0] === span[1];
  const head = blobsShifted(markers, spans, [i], "head", d);
  const whole = touches ? null : blobsShifted(markers, spans, [i], "whole", d);
  const best = whole && head && Math.abs(whole.went) >= Math.abs(head.went) ? whole : head;
  return best ? best.markers : [...markers];
}

/** The warp markers of the take `take` after the head of its blob `index` is dragged by `frames` (a scene's setup). */
export function fakeHeadMoved(take: number, index: number, frames: number): Marker[] {
  const spans: BlobSpan[] = (fakeVoiceBlobs(take) ?? []).map((b) => [b.from, b.to]);
  return warpTidied(blobsShifted([], spans, [index], "head", frames)?.markers ?? []);
}

/** The commands of the timing of a sung line. `null`: not one of them. */
export function reduceVoiceTime(state: FakeState, command: Command): Change[] | null {
  if (command.type === "setVoiceLead") {
    const track = state.song.tracks.find((t) => t.id === command.track);
    if (command.track === null || track?.kind.kind === "vocal") fakeSetVoiceLead(command.track);
    return [];
  }
  if (command.type !== "moveVoiceBlobs" && command.type !== "snapVoiceBlobs" && command.type !== "alignVoiceBlobs") return null;
  const busy = state.transport.state === "countIn" || state.transport.state === "recording";
  const found = state.song.tracks.flatMap((t) => t.clips).find((c) => c.id === command.clip);
  const blobs = fakeVoiceBlobs(command.take);
  const follow = found && followClipOf(found);
  if (busy || !found?.audio || !follow || found.takeId !== command.take || !blobs) return [];
  const spans: BlobSpan[] = blobs.map((b) => [b.from, b.to]);
  const chosen = spans.flatMap((s, i) => (command.blobs.includes(s[0]) ? [i] : []));
  if (chosen.length === 0 || chosen.length !== command.blobs.length) return [];

  const song = new TempoMap(state.timeline);
  const source = cachedSourceMap(found.audio.sourceTempo);
  const frameAt = (tick: number) => clipFrameAt(song, source, follow, tick);
  const tickAt = (frame: number) => clipTickAt(song, source, follow, frame);
  const before = found.audio.warp;
  let markers: Marker[] = [...before];
  if (command.type === "moveVoiceBlobs") {
    const held = spans.find((s) => s[0] === command.anchor);
    if (!held || !command.blobs.includes(command.anchor) || !Number.isFinite(command.tick)) return [];
    const src = command.part === "end" ? held[1] : held[0];
    const d = Math.round(frameAt(command.tick)) - Math.max(0, Math.round(atOf(before, src)));
    markers = blobsShifted(before, spans, chosen, command.part, d)?.markers ?? markers;
  } else if (command.type === "snapVoiceBlobs") {
    if (!(command.grid > 0)) return [];
    for (const i of chosen) {
      const tick = tickAt(atOf(markers, spans[i]![0]));
      markers = headPlaced(markers, spans, i, frameAt(Math.round(tick / command.grid) * command.grid));
    }
  } else {
    if (state.pianoRoll.voice?.lead?.state !== "ready") return [];
    for (const i of chosen) {
      const from = spans[i]![0];
      markers = headPlaced(markers, spans, i, atOf(before, from) + (fakeLeadOffsetMs(from) / 1000) * found.audio.sampleRate);
    }
  }
  markers = warpTidied(markers);
  if (JSON.stringify(markers) === JSON.stringify(before)) return [];

  const next = structuredClone(state.song);
  const clip: ClipView = next.tracks.flatMap((t) => t.clips).find((c) => c.id === command.clip)!;
  const take = fakeVoiceRetake(command.take, Math.max(...next.tracks.flatMap((t) => t.clips.map((c) => c.takeId))) + 1);
  for (const t of clip.audio!.takes) if (t.takeId === clip.takeId) t.takeId = take;
  clip.takeId = take;
  clip.audio!.warp = markers;
  Object.assign(next, { undoCount: next.undoCount + 1, redoCount: 0, file: "changed" });
  const changes: Change[] = [{ section: "song", value: next }];
  if (state.pianoRoll.voice?.clip === clip.id) {
    changes.push({ section: "pianoRoll", value: { ...state.pianoRoll, voice: { ...state.pianoRoll.voice, take } } });
  }
  return changes;
}
