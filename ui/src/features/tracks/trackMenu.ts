// The rows that change tracks (spec 3). Used by the context menu of the track head and the 「トラック」 menu.
// While recording and during count-in, core does not take them, so they are disabled.

import { VOCAL_INPUTS, type AppState, type Command, type TrackView, type VocalInput } from "../../bridge";
import { MAX_FOLDERS } from "../../bridge/types";
import { songBusy } from "../../commands/keydown";
import { t } from "../../text";
import type { MenuEntry, MenuRow } from "../../parts/menu/contextMenuState.svelte";
import { trackDrums } from "../../model/drums";
import { keepFavoriteRow } from "../plugins";
import type { BoxAt } from "../../parts/place";
import { armCommand, armUsable, keysInRows } from "../../parts/keysIn";
import { clashMenuRow } from "../arrange";
import { startRename } from "../../state/trackEdit.svelte";
import { openTemplateBox } from "./templates.svelte";
import { aiPointMenuRow } from "../ai";

export const TRACK_COLORS = [1, 2, 3, 4, 5] as const;

export interface TrackRows {
  rename: MenuRow;
  color: MenuRow;
  up: MenuRow;
  down: MenuRow;
  remove: MenuRow;
}

/**
 * Rename, color ▸, move up, move down, delete track. When track is null (no track), all are disabled.
 * `now`: the state when a row is pressed (a menu stays open while undo or the AI link moves tracks); up and down move the track
 * from where it is then.
 */
export function trackRows(state: AppState, track: TrackView | null, send: (c: Command) => void, now: () => AppState = () => state): TrackRows {
  const can = track !== null && !songBusy(state);
  const at = track ? state.song.tracks.findIndex((x) => x.id === track.id) : -1;
  const last = state.song.tracks.length - 1;
  const row = (label: MenuRow["label"], usable: boolean, run: () => void, more: Partial<MenuRow> = {}): MenuRow => ({
    kind: "row",
    label,
    usable,
    run,
    ...more,
  });
  const id = track?.id ?? -1;
  const move = (by: number) => () => {
    const from = now().song.tracks.findIndex((x) => x.id === id);
    const to = from + by;
    if (from >= 0 && to >= 0 && to < now().song.tracks.length) send({ type: "moveTrack", track: id, to });
  };
  return {
    rename: row("menu.renameTrack", can, () => startRename(id), { key: t("key.renameTrack"), op: "menu.renameTrack" }),
    color: row("menu.trackColor", can, () => {}, {
      op: "menu.trackColor",
      sub: TRACK_COLORS.map((color) =>
        row("menu.colorNumber", can, () => send({ type: "setTrackColor", track: id, color }), {
          text: t("menu.colorNumber", { number: color }),
          checked: track?.color === color,
          swatch: color,
        }),
      ),
    }),
    up: row("menu.moveTrackUp", can && at > 0, move(-1), { op: "menu.moveTrackUp" }),
    down: row("menu.moveTrackDown", can && at >= 0 && at < last, move(1), { op: "menu.moveTrackDown" }),
    remove: row("menu.deleteTrack", can, () => send({ type: "deleteTrack", track: id }), { op: "menu.deleteTrack" }),
  };
}

/**
 * The context menu of a track head (mock R6-Tracks): mute, solo, arm / (vocal tracks: 「音のファイルを入れる…」, keys tracks:
 * 「このトラックを音にする」 /) rename, duplicate, color ▸, up, down / delete track.
 * selected: the arm mark (for a keyboard track, where playing sounds; for a vocal track, selected). The menu opens after selecting the track, so pass the state after selecting.
 * chosen: the tracks 「フォルダにまとめる」 takes, in their order; usable when none of them is in a folder and the song has fewer than 16.
 * now: as for trackRows.
 */
export function trackContextMenu(
  state: AppState,
  track: TrackView,
  selected: boolean,
  send: (c: Command) => void,
  shiftKey: (letter: string) => string,
  chosen: readonly number[] = [track.id],
  at: BoxAt | null = null,
  now: () => AppState = () => state,
): MenuEntry[] {
  const rows = trackRows(state, track, send, now);
  const folders = state.song.folders;
  const groupable =
    !songBusy(state) && folders.length < MAX_FOLDERS && chosen.length > 0 && !chosen.some((id) => folders.some((f) => f.tracks.includes(id)));
  const open = (): void => send({ type: "openPianoRoll", track: track.id });
  const following = state.timeline.chords.followers.includes(track.id);
  const grooveParent = state.pianoRoll.grooves.parent === track.id;
  // Mute is taken while recording and during count-in too (A-14).
  return [
    ...(track.kind.kind === "keys"
      ? ([
          { kind: "row", label: "menu.openInPianoRoll", op: "menu.openInPianoRoll", usable: true, run: open, key: t("key.pianoRoll") },
          { kind: "separator" },
        ] satisfies MenuEntry[])
      : []),
    { kind: "row", label: "menu.mute", op: "menu.mute", usable: true, run: () => send({ type: "toggleMute", track: track.id }), key: shiftKey(t("key.mute")), checked: track.muted },
    { kind: "row", label: "menu.solo", op: "menu.solo", usable: true, run: () => send({ type: "toggleSolo", track: track.id }), key: shiftKey(t("key.solo")), checked: track.soloed },
    track.kind.kind === "vocal"
      ? // The ● of a vocal track is set and cleared on its own, even when not selected (spec 3 (24-C)). Selecting sets it.
        { kind: "row", label: "menu.arm", op: "menu.arm", usable: true, run: () => send({ type: "toggleVocalArm", track: track.id }), checked: track.kind.armed || selected }
      : { kind: "row", label: "menu.arm", op: "menu.arm", usable: armUsable(track), run: () => send(armCommand(state.song, track, false)), checked: selected && armUsable(track) },
    // Keys tracks only.
    ...keysInRows(track, state.keyboards.list, songBusy(state), send),
    { kind: "separator" },
    // Vocal tracks only: put a sound file at the playhead on that track (spec 3 (29-A)).
    ...(track.kind.kind === "vocal"
      ? ([
          { kind: "row", label: "menu.importAudio", op: "menu.importAudio", usable: !songBusy(state), run: () => send({ type: "importAudio", track: track.id }) },
          { kind: "separator" },
        ] satisfies MenuEntry[])
      : ([
          // In the same place, keys tracks only. A track with no clip, another job running or 1024 tracks: core says so
          // on the status line.
          { kind: "row", label: "menu.bounceTrack", op: "menu.bounceTrack", usable: !songBusy(state), run: () => send({ type: "bounceTrack", track: track.id }) },
          { kind: "separator" },
          // A plugin instrument kept with its settings, as from the mixer's instrument slot.
          ...pluginKeepRows(track, at),
        ] satisfies MenuEntry[])),
    rows.rename,
    // Only here, with no key. At 1024 tracks core says so on the status line.
    { kind: "row", label: "menu.duplicateTrack", op: "menu.duplicateTrack", usable: !songBusy(state), run: () => send({ type: "duplicateTrack", track: track.id }) },
    rows.color,
    rows.up,
    rows.down,
    { kind: "row", label: "menu.groupTracks", op: "menu.groupTracks", usable: groupable, run: () => send({ type: "groupTracks", tracks: [...chosen] }) },
    // One step; keys tracks that are not drums.
    ...(track.kind.kind === "keys" && !trackDrums(track)
      ? ([
          {
            kind: "row",
            label: "menu.followChords",
            op: "menu.followChords",
            usable: !songBusy(state),
            checked: following,
            run: () => send({ type: "setFollowChords", track: track.id, on: !following }),
          },
        ] satisfies MenuEntry[])
      : []),
    // No step, so usable while recording too. The box opens where the menu was opened.
    {
      kind: "row",
      label: "menu.keepTemplate",
      op: "tracks.keepTemplate",
      usable: true,
      run: () => openTemplateBox({ kind: "track", track: track.id }, track.name, at ?? { x: 0, y: 0 }),
    },
    // One track of the song; one step.
    {
      kind: "row",
      label: "menu.grooveParent",
      op: "menu.grooveParent",
      usable: !songBusy(state),
      checked: grooveParent,
      run: () => send({ type: "setGrooveParent", track: grooveParent ? null : track.id }),
    },
    clashMenuRow(state.clash, track, songBusy(state), send),
    // This track becomes the selected one first, so that core reads it.
    aiPointMenuRow(state, at ?? { x: 0, y: 0 }, send, state.song.playTarget === track.id ? null : { type: "selectTrack", track: track.id, fromArm: false }),
    { kind: "separator" },
    rows.remove,
  ];
}

/** 「設定ごとお気に入りに…」 and a line, for a track whose instrument is a plugin (not a stand-in); nothing otherwise. */
export function pluginKeepRows(track: TrackView, at: BoxAt | null): MenuEntry[] {
  if (at === null || track.sound.kind !== "plugin" || track.standIn) return [];
  const slot = { kind: "instrument", track: track.id } as const;
  return [keepFavoriteRow(slot, track.sound, track.sound.state !== "missing", at), { kind: "separator" }];
}

/**
 * The input list of a vocal track (spec 2 "Vocal track head", mock F7-VocalTrack): 「入口 1 ・ モノ」 / 「入口 2 ・ モノ」 / 「入口 1 ・ 2 ・ ステレオ」 /
 * 「音の設定…」. Used by 「入口 1 ・ モノ ▾」 in the head and the instrument slot of the mixer. Changing the input is one undo step, so it is disabled while recording.
 */
export function vocalInputRows(track: number, input: VocalInput, busy: boolean, send: (c: Command) => void): MenuEntry[] {
  return [
    ...VOCAL_INPUTS.map(
      (choice): MenuEntry => ({
        kind: "row",
        label: `vocal.input.${choice}`,
        usable: !busy,
        checked: choice === input,
        run: () => {
          if (choice !== input) send({ type: "setVocalInput", track, input: choice });
        },
      }),
    ),
    { kind: "separator" },
    { kind: "row", label: "button.audioSettingsEllipsis", usable: true, run: () => send({ type: "openSettings", advanced: true }) },
  ];
}
