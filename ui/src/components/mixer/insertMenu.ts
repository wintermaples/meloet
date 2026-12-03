// The context menu of an insert slot (spec 3 (86-1, 86-2, 86-3), mock R9-Inserts: 「入れかえる…」「上へ動かす」「下へ動かす」 / 「外す」).
// Bypass (13-A) goes under 「下へ動かす」, as the mock's 「ここにも入る」 says (with a choice mark, key B).
// A stopped plugin gets 「もう一度読みこむ」「外す」 (spec 6 「プラグインが止まった」).
// A plugin also gets 「設定ごとお気に入りに…」 above 「外す」, its window opening where the menu was opened.
// 「聞きくらべる…」 opens the box 「聞きくらべ」 of the slot; under 「とばす」, as it hears the slot with and without it.
// 「エフェクトの並びを残す…」 and 「残した並びを入れる ▸」 above 「外す」; an empty slot's menu has only 「残した並びを入れる ▸」.

import type { AppState, Command, InsertRef, InsertView } from "../../bridge";
import { INSERT_SLOTS } from "../../bridge/types";
import { t } from "../../text";
import type { MenuEntry } from "../../parts/menu/contextMenu.svelte";
import { keepFavoriteRow } from "../plugins/favorites.svelte";
import type { BoxAt } from "../../parts/place";
import { openShelf } from "../tracks.svelte";
import { compareRow } from "./compare";
import { chainRows } from "../templates/templates.svelte";

/** `state`: for the rows of chains, none without it. */
export function insertMenu(
  insert: InsertRef,
  view: InsertView | null,
  send: (c: Command) => void,
  at: BoxAt = { x: 0, y: 0 },
  state: AppState | null = null,
): MenuEntry[] {
  const chains = state ? chainRows(state, insert, send, at) : [];
  if (view === null && state) return chains.filter((e) => e.kind === "row" && e.label === "insert.putChain" && e.usable);
  if (view?.effect.kind === "plugin" && view.effect.state === "stopped") {
    const slot = { kind: "insert", insert } as const;
    return [
      { kind: "row", label: "button.reload", usable: true, run: () => send({ type: "reloadPlugin", slot }) },
      { kind: "row", label: "button.remove", usable: true, run: () => send({ type: "removePlugin", slot }) },
    ];
  }
  const filled = view !== null;
  return [
    { kind: "row", label: "insert.replace", usable: filled, run: () => send(openShelf({ kind: "replaceEffect", strip: insert.strip, slot: insert.slot })) },
    { kind: "row", label: "insert.moveUp", usable: filled && insert.slot > 0, run: () => send({ type: "moveInsert", insert, to: insert.slot - 1 }) },
    {
      kind: "row",
      label: "insert.moveDown",
      usable: filled && insert.slot < INSERT_SLOTS - 1,
      run: () => send({ type: "moveInsert", insert, to: insert.slot + 1 }),
    },
    { kind: "row", label: "params.bypass", key: t("key.bypass"), checked: view?.bypassed === true, usable: filled, run: () => send({ type: "toggleBypass", insert }) },
    compareRow(insert, view, send),
    { kind: "separator" },
    ...(view?.effect.kind === "plugin"
      ? [keepFavoriteRow({ kind: "insert", insert }, view.effect.name, view.effect.state !== "missing", at), { kind: "separator" } as const]
      : []),
    ...(chains.length > 0 ? [...chains, { kind: "separator" } as const] : []),
    { kind: "row", label: "mixer.removeEffect", key: t("key.delete"), usable: filled, run: () => send({ type: "removeEffect", insert }) },
  ];
}
