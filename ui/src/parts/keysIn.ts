// Several tracks recorded at once. The ● of a keys track and the keyboard a keys track takes
//  (spec 3). Used by the track heads, the mixer strips, the track's context menu and the 「トラック」 menu.

import type { Command, KeyboardView, KeysRecordingView, SongView, TrackView, VocalRecordingView } from "../bridge";
import { frozen } from "../model/params";
import { BRACKET_CLOSE, BRACKET_OPEN, t } from "../text";
import type { MenuEntry } from "./menu/contextMenuState.svelte";

type Tracks = Pick<SongView, "tracks" | "keysTarget">;

/** A ● of some keys track was set by hand: from then on each ● of a keys track is a switch, and selecting a track moves none. */
export const armsByHand = (song: Tracks): boolean => song.tracks.some((x) => x.keysIn?.byHand === true);

/** Whether the ● of a track can be pressed: not on a frozen track, whose keys make no sound (user). */
export const armUsable = (track: TrackView): boolean => !frozen(track);

/**
 * Whether the ● of a track is lit: R records to it. Of a keys track as `KeysInView.armed` says it: the ones set by hand, or while none
 * is, the track the keyboards play. Never of a frozen track.
 */
export function armOn(song: Tracks, track: TrackView): boolean {
  if (!armUsable(track)) return false;
  if (track.kind.kind === "vocal") return track.kind.armed;
  return armsByHand(song) ? track.keysIn?.byHand === true : song.keysTarget === track.id;
}

/**
 * What a press on the ● of a track sends. A vocal track's is a switch. A keys track's selects the track (the ● moves there, spec 3 (12-A))
 * until one was set by hand; `also` (Shift held, or 「ほかのトラックといっしょに録る」) sets it by hand, and from then on a plain press does too.
 */
export function armCommand(song: Tracks, track: TrackView, also: boolean): Command {
  if (track.kind.kind === "vocal") return { type: "toggleVocalArm", track: track.id };
  if (also || armsByHand(song)) return { type: "toggleKeysArm", track: track.id };
  return { type: "selectTrack", track: track.id, fromArm: true };
}

/** The keyboards a track can take: those plugged in. The PC keyboard (it has no address) always plays the selected track. */
export const keyboardsToTake = (list: readonly KeyboardView[]): KeyboardView[] => list.filter((k) => k.address !== "");

/** A keyboard's name in the list; two of one name are told apart by their address. */
export function keyboardLabel(k: KeyboardView, list: readonly KeyboardView[]): string {
  return list.some((o) => o.id !== k.id && o.name === k.name) ? `${k.name}${BRACKET_OPEN}${k.address}${BRACKET_CLOSE}` : k.name;
}

/** What the head of a keys track shows for its keyboard: 「すべての鍵盤」, or the keyboard's name. */
export function keysFromText(track: TrackView, list: readonly KeyboardView[]): string {
  const keys = track.keysIn;
  if (!keys || keys.from === null) return t("keysIn.all");
  const plugged = keyboardsToTake(list).find((k) => k.id === keys.from);
  return plugged ? keyboardLabel(plugged, keyboardsToTake(list)) : (keys.fromName ?? keys.from);
}

/** The head shows the keyboard of a keys track once it matters: its ● was set by hand, or it takes one keyboard only. */
export const showsKeysFrom = (track: TrackView): boolean => track.keysIn !== null && (track.keysIn.byHand || track.keysIn.from !== null);

/**
 * The list of 「受ける鍵盤」: 「すべての鍵盤」, then the keyboards plugged in; a chosen keyboard that is not plugged in stays in the list,
 * checked, and cannot be pressed. Not while counting in or recording.
 */
export function keysFromRows(track: TrackView, list: readonly KeyboardView[], busy: boolean, send: (c: Command) => void): MenuEntry[] {
  const from = track.keysIn?.from ?? null;
  const plugged = keyboardsToTake(list);
  const choose = (keyboard: string | null) => () => {
    if (keyboard !== from) send({ type: "setKeysFrom", track: track.id, keyboard });
  };
  const rows: MenuEntry[] = [{ kind: "row", label: "keysIn.all", place: "all", usable: !busy, checked: from === null, run: choose(null) }];
  for (const k of plugged) {
    rows.push({ kind: "row", label: "keysIn.keyboard", text: keyboardLabel(k, plugged), usable: !busy, checked: from === k.id, run: choose(k.id) });
  }
  if (from !== null && !plugged.some((k) => k.id === from)) {
    const keyboard = track.keysIn?.fromName ?? from;
    rows.push({ kind: "row", label: "keysIn.missing", text: t("keysIn.missing", { keyboard }), usable: false, checked: true, run: () => {} });
  }
  return rows;
}

/**
 * The other keys tracks being recorded to (`TransportView.recordingKeys`), in the shape the arrange draws the vocal clips being
 * recorded in: a rec clip that grows, with nothing in it (their notes come with the take when the recording stops).
 */
export function alsoKeysClips(keys: readonly KeysRecordingView[]): VocalRecordingView[] {
  return keys.map((k) => ({ track: k.track, from: k.from, take: k.take, clip: k.clip, audio: 0, sampleRate: 0, firstFrame: null }));
}

/**
 * The rows of a keys track's menu after 「録音待機」: 「ほかのトラックといっしょに録る」 (checked while its ● was set by hand) and
 * 「受ける鍵盤 ▸」.
 */
export function keysInRows(track: TrackView, list: readonly KeyboardView[], busy: boolean, send: (c: Command) => void): MenuEntry[] {
  if (track.kind.kind !== "keys") return [];
  return [
    {
      kind: "row",
      label: "menu.armAlso",
      op: "menu.armAlso",
      usable: !busy && armUsable(track),
      checked: track.keysIn?.byHand === true && armUsable(track),
      run: () => send({ type: "toggleKeysArm", track: track.id }),
    },
    { kind: "row", label: "menu.keysFrom", usable: !busy, run: () => {}, sub: keysFromRows(track, list, busy, send) },
  ];
}
