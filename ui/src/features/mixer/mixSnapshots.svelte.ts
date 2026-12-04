// Mix snapshots on the screen: the list of 「残したミックス ▾」 at the head of the mixer band (and of
// 「トラック ▸ 残したミックス ▸」), and the name box that saving and renaming open (MuteSetBox.svelte with `mixSnapshotBoxUse`).
// Core keeps the snapshots; the screen keeps only whether the box is open, and does not send what core would refuse.

import type { AppState, Command } from "../../bridge";
import { MIX_SNAPSHOT_NAME_MAX, MIX_SNAPSHOTS_MAX, mixSnapshotName } from "../../bridge/mixSnapshots";
import { songBusy } from "../../commands/keydown";
import { t } from "../../text";
import type { MenuEntry } from "../../parts/menu/contextMenuState.svelte";
import type { MuteSetBoxAt, MuteSetBoxKind, NameBoxUse } from "./muteSets.svelte";

export const mixSnapshotBox = $state({ open: null as (MuteSetBoxKind & { at: MuteSetBoxAt }) | null });

export function openMixSnapshotBox(kind: MuteSetBoxKind, at: MuteSetBoxAt): void {
  mixSnapshotBox.open = { ...kind, at };
}

/** true if it closed (it was open). */
export function closeMixSnapshotBox(): boolean {
  if (!mixSnapshotBox.open) return false;
  mixSnapshotBox.open = null;
  return true;
}

/** What Enter does with `draft` in the box: the intent, or null with the reason (null: nothing to say). */
export function mixSnapshotBoxResult(state: AppState, box: MuteSetBoxKind, draft: string): { command: Command | null; reading: string | null } {
  const snapshots = state.song.mixSnapshots;
  const name = mixSnapshotName(draft);
  if (name === null) return { command: null, reading: null };
  const taken = snapshots.some((s) => s.name === name);
  if (box.kind === "save") {
    if (taken) return { command: { type: "saveMixSnapshot", name, overwrite: true }, reading: t("mixer.muteSetReadOverwrite", { name }) };
    if (snapshots.length >= MIX_SNAPSHOTS_MAX) return { command: null, reading: t("mixer.mixSnapshotsFull", { max: MIX_SNAPSHOTS_MAX }) };
    return { command: { type: "saveMixSnapshot", name, overwrite: false }, reading: t("mixer.muteSetReadSave", { name }) };
  }
  if (name === box.from) return { command: null, reading: null };
  if (taken) return { command: null, reading: t("mixer.muteSetTaken", { name }) };
  return { command: { type: "renameMixSnapshot", name: box.from, to: name }, reading: t("mixer.muteSetReadRename", { name }) };
}

export const mixSnapshotBoxUse: NameBoxUse = {
  box: mixSnapshotBox,
  close: closeMixSnapshotBox,
  result: mixSnapshotBoxResult,
  nameOf: mixSnapshotName,
  has: (state, name) => state.song.mixSnapshots.some((s) => s.name === name),
  max: MIX_SNAPSHOT_NAME_MAX,
  label: "mixer.mixSnapshotName",
  test: "mix-snapshot-name",
};

/**
 * The rows: 「今のミックスを残す…」, then one per snapshot (checked when it is the song's mix as it is now) with its ▸ list:
 * 「聞く」, 「このミックスにする」, 「今のミックスで上書きする」, 「名前を変える…」, 「消す」. Every row is disabled while counting in
 * or recording.
 */
export function mixSnapshotEntries(state: AppState, send: (c: Command) => void, at: MuteSetBoxAt): MenuEntry[] {
  const busy = songBusy(state);
  const snapshots = state.song.mixSnapshots;
  const full = snapshots.length >= MIX_SNAPSHOTS_MAX;
  const save: MenuEntry = {
    kind: "row",
    label: "mixer.mixSnapshotSave",
    place: "keep",
    usable: !busy && !full,
    hint: full ? t("mixer.mixSnapshotsFull", { max: MIX_SNAPSHOTS_MAX }) : undefined,
    run: () => openMixSnapshotBox({ kind: "save" }, at),
  };
  if (snapshots.length === 0) return [save];
  return [
    save,
    { kind: "separator" },
    ...snapshots.map(
      (s): MenuEntry => ({
        kind: "row",
        label: "menu.mixSnapshots",
        text: s.name,
        checked: s.asNow,
        usable: !busy,
        run: () => {},
        sub: [
          { kind: "row", label: "mixer.mixSnapshotListen", usable: !busy, run: () => send({ type: "listenMix", from: { kind: "snapshot", name: s.name } }) },
          {
            kind: "row",
            label: "mixer.mixSnapshotApply",
            usable: !busy && !s.asNow,
            run: () => send({ type: "applyMix", from: { kind: "snapshot", name: s.name }, strip: null }),
          },
          { kind: "row", label: "mixer.mixSnapshotOverwrite", usable: !busy, run: () => send({ type: "saveMixSnapshot", name: s.name, overwrite: true }) },
          { kind: "row", label: "mixer.mixSnapshotRename", usable: !busy, run: () => openMixSnapshotBox({ kind: "rename", from: s.name }, at) },
          { kind: "row", label: "mixer.mixSnapshotDelete", usable: !busy, run: () => send({ type: "deleteMixSnapshot", name: s.name }) },
        ],
      }),
    ),
  ];
}
