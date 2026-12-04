// The voice of the vocal clip the piano roll shows: what Rust found in its audio, where that is heard
// in the song, and which blobs are chosen. The note area, and the right panel read this.
//
// Usage: the piano roll band part calls `followVoice()` once at the start, after `followShownTake()`.

import { untrack } from "svelte";
import { voicePitch, type Command, type Voice, type VoiceView } from "../../bridge";
import { current, send } from "../../state/app.svelte";
import { mapOf } from "../../time/bars";
import type { Marker } from "../../time/warpMap";
import { shown } from "../../state/shown.svelte";
import { keptLook } from "../../parts/keptLook.svelte";
import { layoutVoice, type DragFix, type PlacedBlob, type VoiceLayout, type VoiceMoving } from "./voice";

// $state.raw: the pitch is a large typed array.
let data = $state.raw<Voice | null>(null);
let selected = $state.raw<readonly number[]>([]);
/**
 * A fix that was sent and is not in the shown voice yet: drawn as if it were, so the blobs do not jump back. When the state
 * of the answer names another take, until that take's voice is here.
 */
const sent = keptLook<{ take: number; froms: ReadonlySet<number>; change: DragFix }>((s) => current.state?.pianoRoll.voice?.take !== s.take);
/** A move in time that was sent and is not in the song yet: the voice is placed with its markers, so the blobs do not jump back. */
const sentTime = keptLook<{ take: number; markers: readonly Marker[] }>();

const view = $derived(current.state?.pianoRoll.voice ?? null);
const layout = $derived.by((): VoiceLayout | null => {
  const clip = shown.clip;
  const timeline = current.state?.timeline;
  if (!data || !view || !clip?.audio || !timeline || clip.id !== view.clip) return null;
  const moved = sentTime.now;
  return layoutVoice(data, clip, mapOf(timeline), moved?.take === clip.takeId ? moved.markers : clip.audio.warp);
});

export const voice = {
  /** `PianoRollView.voice`: null when the piano roll shows no vocal clip. */
  get view(): VoiceView | null {
    return view;
  },
  /** The voice placed in the song. Null until it is fetched; while a fixed take's voice is fetched, the one before stays. */
  get layout(): VoiceLayout | null {
    return layout;
  },
  /** The chosen blobs, by the file frame they start at. */
  get selected(): readonly number[] {
    return selected;
  },
  set selected(froms: readonly number[]) {
    selected = froms;
  },
  /** The move that was sent and waits for its take. */
  get sent(): VoiceMoving | null {
    const fix = sent.now;
    return fix && layout?.take === fix.take ? fix : null;
  },
  /** The chosen blobs that are in the clip. */
  get chosen(): PlacedBlob[] {
    return layout ? layout.blobs.filter((b) => selected.includes(b.from)) : [];
  },
};

/**
 * Sends a `fixPitch`, or a command that moves blobs in time. A move is drawn until the fixed take's voice is
 * here (or Rust did nothing with it); a move in time with `markers` until the song has the moved take.
 */
export function sendFix(command: Command, markers?: readonly Marker[]): void {
  if (command.type === "moveVoiceBlobs" || command.type === "snapVoiceBlobs" || command.type === "alignVoiceBlobs") {
    const answer = send(command);
    if (markers) sentTime.keep({ take: command.take, markers }, answer);
    return;
  }
  if (command.type !== "fixPitch") return;
  const change = command.change;
  const answer = send(command);
  if (change.kind === "move" || change.kind === "toKey") sent.keep({ take: command.take, froms: new Set(command.blobs), change }, answer);
}

/** Call once at the start of the part. Keeps `voice` in step each time the state changes. */
export function followVoice(): void {
  let asked = 0;
  let clip: number | null = null;
  $effect(() => {
    const v = view;
    const serial = current.state?.song.serial ?? 0;
    const ticket = ++asked;
    untrack(() => {
      if ((v?.clip ?? null) !== clip) {
        clip = v?.clip ?? null;
        selected = [];
        data = null;
        sent.drop();
        sentTime.drop();
      }
    });
    void serial;
    if (!v) {
      data = null;
      return;
    }
    if (v.state !== "ready" || !current.connected || untrack(() => data)?.take === v.take) return;
    void voicePitch(v.take).then(
      (got) => {
        if (ticket !== asked) return;
        data = got;
        if (sent.now?.take !== got.take) sent.drop();
      },
      () => {
        // Refused (the take is gone by now): the state that follows asks again.
      },
    );
  });
}
