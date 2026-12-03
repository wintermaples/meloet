// The fake's warp: made-up onsets of a clip, and what the four warp commands do to the fake state.
// The onsets are not found in audio (the fake has none): they are eighth notes of the song's tempo, some a little off.
// A dragged marker uses the screen's own arithmetic (`warpMoved`), which is Rust's; 「頭を拍に寄せる」 is simpler than
// Rust's (it takes the onsets in order and leaves out one that does not fit; Rust takes the stronger first). Ticks and
// frames are matched with the song's map for a clip that does not follow the tempo, and with the audio's own tempo at
// its head for one that does.

import { TempoMap } from "../src/time/tempoMap";
import { TICKS_PER_QUARTER } from "../src/time/ticks";
import { atOf, besideOnset, warpMoved, WARP_SPEED_MOST, type Marker } from "../src/time/warpMap";
import type { AppState, AudioClipView, Change, ClipView, Command, SongView, WarpView } from "../src/bridge/types";

/** Onsets every eighth note of `bpm` over the audio, each third one early or late by up to 40 ms. */
export function fakeOnsets(audio: Pick<AudioClipView, "firstFrame" | "frames" | "sampleRate">, bpm: number): number[] {
  const eighth = (60 / bpm / 2) * audio.sampleRate;
  const off = [0, 0.04, 0, -0.035, 0, 0, 0.025];
  const out: number[] = [];
  for (let i = 0; i * eighth < audio.frames - eighth / 2; i++) {
    const frame = Math.round(audio.firstFrame + i * eighth + (i === 0 ? 0 : off[i % off.length]!) * audio.sampleRate);
    out.push(frame);
  }
  return out;
}

/** `SelectedClip.warp` of `clip` with its onsets found. */
export const fakeWarpView = (clip: ClipView, bpm: number): WarpView => ({
  take: clip.takeId,
  state: "ready",
  onsets: fakeOnsets(clip.audio!, bpm),
  tempoGuessCenti: Math.round(bpm * 100),
});

const audioClip = (song: SongView, id: number) => song.tracks.flatMap((t) => t.clips).find((c) => c.id === id && c.audio !== null);
const nextId = (song: SongView) => Math.max(...song.tracks.flatMap((t) => t.clips.flatMap((c) => [c.id, c.takeId]))) + 1;

function fits(a: Marker, b: Marker): boolean {
  const ds = b.src - a.src;
  const da = b.at - a.at;
  return da > 0 && ds <= da * WARP_SPEED_MOST && da <= ds * WARP_SPEED_MOST;
}

/**
 * What a warp command does to `state`: the changes, or null for a command that is none of them. A changed take gets a new
 * id, as in Rust, and the panel names it.
 */
export function fakeWarpCommand(state: AppState, command: Command): Change[] | null {
  const selected = state.params.selected;
  if (command.type === "showWarp") {
    if (selected?.kind !== "clip") return [];
    const clip = audioClip(state.song, selected.clip);
    const warp = command.on && clip ? fakeWarpView(clip, state.timeline.tempoBpm) : null;
    return [{ section: "params", value: { ...state.params, selected: { ...selected, warp } } }];
  }
  if (command.type !== "moveWarpMarker" && command.type !== "snapOnsets" && command.type !== "clearWarp") return null;
  const next = structuredClone(state.song);
  const clip = audioClip(next, command.clip);
  if (!clip?.audio || clip.takeId !== command.take) return [];
  const audio = clip.audio;
  const warp = selected?.kind === "clip" && selected.clip === clip.id ? selected.warp : null;
  // Tick of the song to the frame that would sound there with no warp, and back.
  const song = new TempoMap(state.timeline);
  const zero = clip.start + clip.takeOffset;
  const own = audio.sourceTempo;
  const ticksPerSecond = own === null ? 0 : (own.tempoBpm / 60) * TICKS_PER_QUARTER;
  const frameAt = (tick: number) => audio.firstFrame + (own === null ? song.secondsAt(tick) - song.secondsAt(zero) : (tick - zero) / ticksPerSecond) * audio.sampleRate;
  const tickAt = (frame: number) => {
    const seconds = (frame - audio.firstFrame) / audio.sampleRate;
    return own === null ? song.tickAt(song.secondsAt(zero) + seconds) : zero + seconds * ticksPerSecond;
  };
  let markers: Marker[] | null = null;
  if (command.type === "clearWarp") markers = [];
  else if (!warp || warp.state !== "ready") return [];
  else if (command.type === "moveWarpMarker") {
    const beside = besideOnset(warp.onsets, command.onset, audio.firstFrame, audio.frames);
    if (!beside || !Number.isFinite(command.tick)) return [];
    const at = Math.max(0, Math.round(frameAt(command.tick)));
    markers = warpMoved(audio.warp, { src: command.onset, at, ...beside });
  } else {
    if (!(command.grid > 0)) return [];
    const first = audio.firstFrame;
    const kept: Marker[] = [{ src: first, at: Math.round(atOf(audio.warp, first)) }];
    const end = { src: first + audio.frames, at: Math.round(atOf(audio.warp, first + audio.frames)) };
    for (const src of warp.onsets) {
      if (src <= first || src >= end.src) continue;
      const tick = tickAt(atOf(audio.warp, src));
      const line = Math.round(tick / command.grid) * command.grid;
      const next = { src, at: Math.round(frameAt(line)) };
      if (fits(kept[kept.length - 1]!, next) && fits(next, end)) kept.push(next);
    }
    markers = [...kept, end].filter((m, i, all) => m.src !== m.at || (i > 0 && i < all.length - 1) || all.length > 2);
    if (markers.every((m) => m.src === m.at)) markers = [];
  }
  if (!markers || JSON.stringify(markers) === JSON.stringify(audio.warp)) return [];
  audio.warp = markers;
  clip.takeId = nextId(state.song);
  if (audio.takes.length > 0) audio.takes = audio.takes.map((t) => (t.takeId === command.take ? { ...t, takeId: clip.takeId } : t));
  Object.assign(next, { undoCount: next.undoCount + 1, redoCount: 0, file: "changed" });
  const changes: Change[] = [{ section: "song", value: next }];
  if (selected?.kind === "clip" && warp) changes.push({ section: "params", value: { ...state.params, selected: { ...selected, warp: { ...warp, take: clip.takeId } } } });
  return changes;
}
