// For the fake: 「声の音 ▾」 and 「強さ」 of a vocal track, as Rust's `meloet_model::voice` puts the chain into the
// inserts (the chain's effects from VOICE_PRESETS; the fake keeps no values of a track's inserts, so nothing is ever
// 「変えてあります」 here unless a scene says so). The fake keeps which slots a preset put in `voiceSlots`, next to the
// contract's fields.

import { INSERT_SLOTS, VOICE_PRESETS, VOICE_STRENGTH_DEFAULT, VOICE_STRENGTH_MAX } from "../src/bridge/types";
import type { Command, EffectKind, StatusMessage, TrackKindView, VoicePresetView } from "../src/bridge/types";

/** A vocal track before any preset. */
export const FAKE_VOICE_NONE: VoicePresetView = { preset: null, strength: VOICE_STRENGTH_DEFAULT, changed: false };

interface VoiceTrack {
  id: number;
  kind: TrackKindView;
  voice: VoicePresetView | null;
  inserts: (EffectKind | null)[];
  /** The slots the preset put its chain in (the fake's own). */
  voiceSlots?: number[];
}

/** For scenes: `preset` on the track, its chain in the first slots. */
export function fakeVoice(track: VoiceTrack, preset: NonNullable<VoicePresetView["preset"]>, strength = VOICE_STRENGTH_DEFAULT, changed = false): void {
  const chain = VOICE_PRESETS.find((p) => p.id === preset)!.effects;
  chain.forEach((effect, i) => (track.inserts[i] = effect));
  track.voiceSlots = chain.map((_, i) => i);
  track.voice = { preset, strength, changed };
}

/**
 * `setVoicePreset` and `setVoiceStrength` on `tracks` (changed in place); the status line's message when there is no room.
 * Nothing while counting in or recording, for a keys track, or for a strength with no preset chosen.
 */
export function reduceVoicePreset(
  tracks: VoiceTrack[],
  command: Extract<Command, { type: "setVoicePreset" | "setVoiceStrength" }>,
  busy: boolean,
): StatusMessage | null {
  const track = tracks.find((t) => t.id === command.track);
  if (busy || !track || track.kind.kind !== "vocal" || !track.voice) return null;
  if (command.type === "setVoiceStrength") {
    if (track.voice.preset !== null && command.commit) {
      track.voice = { ...track.voice, strength: Math.max(0, Math.min(VOICE_STRENGTH_MAX, Math.round(command.strength))) };
    }
    return null;
  }
  const marked = track.voiceSlots ?? [];
  const own = track.inserts.flatMap((effect, slot) => (effect !== null && !marked.includes(slot) ? [{ effect, slot }] : []));
  const inserts: (EffectKind | null)[] = Array.from({ length: INSERT_SLOTS }, () => null);
  let chain: readonly EffectKind[] = [];
  if (command.preset === null) {
    for (const o of own) inserts[o.slot] = o.effect;
  } else {
    const preset = command.preset;
    chain = VOICE_PRESETS.find((p) => p.id === preset)!.effects;
    if (chain.length + own.length > INSERT_SLOTS) return { id: "voiceNoRoom", free: chain.length + own.length - INSERT_SLOTS };
    chain.forEach((effect, i) => (inserts[i] = effect));
    let next = chain.length;
    for (const o of own) {
      const slot = Math.max(o.slot, next);
      inserts[slot] = o.effect;
      next = slot + 1;
    }
  }
  track.inserts.splice(0, INSERT_SLOTS, ...inserts);
  track.voiceSlots = chain.map((_, i) => i);
  track.voice =
    command.preset === null ? { ...FAKE_VOICE_NONE } : { preset: command.preset, strength: track.voice.preset === null ? VOICE_STRENGTH_DEFAULT : track.voice.strength, changed: false };
  return null;
}
