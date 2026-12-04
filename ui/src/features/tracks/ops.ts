// The operations of a track's right-click menus (trackMenu.ts, the instrument name, the mixer's instrument slot) that are in
// no menu of the menu bar, done to the selected track: the command palette lists them under 「選んだトラック」 and a key can
// be set for them. The menu's rows name them (MenuRow.op) and do the same to the track pressed. Those read from the track
// menu are listed in its order, each only while the selected track's menu has it (with no track selected, the four rows every
// track's menu has, disabled); those that open a box or the shelf are always listed.

import { busy, target } from "../../commands/keyOps";
import { defineOps, once } from "../../commands/registry";
import type { Ctx, Op } from "../../commands/types";
import type { TextKey } from "../../text";
import { listEntries, type MenuRow } from "../../parts/menu/contextMenuState.svelte";
import { keyNames } from "../../parts/menu/list";
import { openFavoriteBox } from "../plugins";
import { openShelf } from "../shelf";
import { frozen } from "../../model/params";
import { belowMenuBar, openTemplateBox } from "./templates.svelte";
import { trackContextMenu } from "./trackMenu";

/** The rows of the selected track's menu, by the text keys of their names. */
function selectedRows(c: Ctx): Map<string, MenuRow> | null {
  const track = target(c);
  if (!track) return null;
  const rows = new Map<string, MenuRow>();
  for (const e of trackContextMenu(c.state, track, true, c.deps.send, keyNames(c.platform).shift, [track.id]))
    if (e.kind === "row" && !rows.has(e.label)) rows.set(e.label, e);
  return rows;
}

const rowOf = (c: Ctx, id: TextKey) => once(c, selectedRows)?.get(id);

/** The row `id` of the selected track's menu. noTrack: listed with no track selected too; mark: an on/off row. */
function trackOp(id: TextKey, { noTrack = false, mark = false } = {}): Op {
  return {
    id,
    label: id,
    where: "palette.whereTrack",
    key: (_k, c) => (c ? rowOf(c, id)?.key : undefined),
    listed: (c) => (target(c) ? rowOf(c, id) !== undefined : noTrack),
    usable: (c) => rowOf(c, id)?.usable ?? false,
    ...(mark ? { checked: (c: Ctx) => rowOf(c, id)?.checked === true } : {}),
    run: (c) => rowOf(c, id)?.run(),
  };
}

defineOps("tracks", () => [
  trackOp("menu.openInPianoRoll", { noTrack: true }),
  trackOp("menu.armAlso", { mark: true }),
  // Its keyboards are the PC's: only 「すべての鍵盤」 is listed.
  {
    id: "menu.keysFrom",
    label: "menu.keysFrom",
    where: "palette.whereTrack",
    listed: (c) => rowOf(c, "menu.keysFrom") !== undefined,
    usable: (c) => rowOf(c, "menu.keysFrom")?.usable ?? false,
    items: (c) => listEntries(rowOf(c, "menu.keysFrom")?.sub ?? []),
    changing: true,
  },
  trackOp("menu.bounceTrack", { noTrack: true }),
  trackOp("menu.duplicateTrack", { noTrack: true }),
  trackOp("menu.groupTracks", { noTrack: true }),
  trackOp("menu.followChords", { mark: true }),
  trackOp("menu.grooveParent", { mark: true }),
  trackOp("menu.showClash", { mark: true }),
  // The boxes open under the menu bar, as those of the menu bar's rows.
  {
    id: "tracks.keepTemplate",
    label: "menu.keepTemplate",
    where: "palette.whereTrack",
    usable: (c) => target(c) !== null,
    run: (c) => {
      const track = target(c);
      if (track) openTemplateBox({ kind: "track", track: track.id }, track.name, belowMenuBar());
    },
  },
  {
    id: "track.replaceSound",
    label: "track.replaceSound",
    where: "palette.whereTrack",
    usable: (c) => target(c)?.kind.kind === "keys" && !busy(c) && !frozen(target(c)),
    run: (c) => {
      const track = target(c);
      if (track?.kind.kind === "keys" && !busy(c) && !frozen(track)) c.deps.send(openShelf({ kind: "replace", track: track.id }));
    },
  },
  {
    id: "favorite.keep",
    label: "favorite.keep",
    where: "palette.whereTrack",
    usable: (c) => keptPlugin(c) !== null && keptPlugin(c)!.state !== "missing",
    run: (c) => {
      const track = target(c);
      const plugin = keptPlugin(c);
      if (track && plugin) openFavoriteBox({ kind: "keep", slot: { kind: "instrument", track: track.id }, plugin: plugin.name, key: plugin.key }, belowMenuBar());
    },
  },
]);

/** The plugin instrument of the selected track that 「設定ごとお気に入りに…」 keeps (not a stand-in). */
function keptPlugin(c: Ctx) {
  const track = target(c);
  return track && track.sound.kind === "plugin" && !track.standIn ? track.sound : null;
}
