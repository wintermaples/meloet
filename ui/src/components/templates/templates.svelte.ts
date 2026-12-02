// Round 14 F3 on the screen: templates of tracks, effect chains and songs (spec 3, "Rules added in round 14"). Core keeps them
// (`LibraryView.templates`) next to the settings; the screen keeps only whether the name box of 「雛形として残す…」 or
// 「エフェクトの並びを残す…」 is open. Keeping and deleting are no steps; adding a track or putting a chain is one.

import { TEMPLATE_NAME_MAX, type AppState, type Command, type InsertRef, type StripRef, type TemplateFrom, type TemplateKind, type TemplateView } from "../../bridge";
import { t } from "../../text";
import type { MenuEntry } from "../menu/contextMenu.svelte";
import type { ListEntry } from "../menu/menus";
import { INSERT_SLOTS } from "../../bridge/types";
import { stripName, stripSlots } from "../mixer/stripName";
import type { BoxAt } from "../plugins/favorites.svelte";

/** As Rust's `templates::name_of`: the spaces at the ends taken off, at most TEMPLATE_NAME_MAX characters; null when nothing is left. */
export function templateName(draft: string): string | null {
  const name = [...draft.trim()].slice(0, TEMPLATE_NAME_MAX).join("").trimEnd();
  return name === "" ? null : name;
}

export const templateBox = $state({ open: null as { from: TemplateFrom; start: string; at: BoxAt } | null });

/** `start`: the name the field starts with (the track's, the strip's or the song's). */
export function openTemplateBox(from: TemplateFrom, start: string, at: BoxAt): void {
  templateBox.open = { from, start: [...start].slice(0, TEMPLATE_NAME_MAX).join(""), at };
}

/** Where the box of the 「ファイル」 menu's 「雛形として残す…」 opens: under the left end of the menu bar. */
export function belowMenuBar(): BoxAt {
  const bar = typeof document === "undefined" ? null : document.querySelector('[data-test="menubar-row"]');
  const r = bar?.getBoundingClientRect();
  return r ? { x: r.left, y: r.bottom } : { x: 0, y: 0 };
}

/** true if it closed (it was open). */
export function closeTemplateBox(): boolean {
  if (!templateBox.open) return false;
  templateBox.open = null;
  return true;
}

/** The intent of Enter in the name box; null while the name is no name. */
export function keepTemplateCommand(from: TemplateFrom, draft: string): Command | null {
  const name = templateName(draft);
  return name === null ? null : { type: "keepTemplate", from, name };
}

function ofKind(state: AppState, kind: TemplateKind): TemplateView[] {
  return state.library.templates.list.filter((x) => x.kind === kind);
}

const none = (): ListEntry => ({ kind: "row", label: t("menu.noTemplates"), usable: false });

/** 「雛形から新しい曲 ▸」: the song templates, or a disabled 「まだありません」. Core asks first about what is unsaved. */
export function newSongRows(state: AppState, usable: boolean, send: (c: Command) => void): ListEntry[] {
  const songs = ofKind(state, "song");
  if (songs.length === 0) return [none()];
  return songs.map((x) => ({ kind: "row", label: x.name, usable, run: () => send({ type: "newSongFromTemplate", id: x.id }) }));
}

/** 「雛形からトラックを足す ▸」: the track templates, or a disabled 「まだありません」. Not while counting in or recording. */
export function addTrackRows(state: AppState, busy: boolean, send: (c: Command) => void): ListEntry[] {
  const tracks = ofKind(state, "track");
  if (tracks.length === 0) return [none()];
  return tracks.map((x) => ({ kind: "row", label: x.name, usable: !busy, run: () => send({ type: "addTrackFromTemplate", id: x.id }) }));
}

const KIND_HEADINGS = [
  ["song", "template.kindSong"],
  ["track", "template.kindTrack"],
  ["chain", "template.kindChain"],
] as const;

/** 「雛形を消す ▸」: every template under the heading of its kind; a disabled 「まだありません」 when there are none. */
export function deleteRows(state: AppState, send: (c: Command) => void): ListEntry[] {
  const out: ListEntry[] = [];
  for (const [kind, heading] of KIND_HEADINGS) {
    const list = ofKind(state, kind);
    if (list.length === 0) continue;
    out.push({ kind: "heading", label: t(heading) });
    for (const x of list) out.push({ kind: "row", label: x.name, usable: true, run: () => send({ type: "deleteTemplate", id: x.id }) });
  }
  return out.length === 0 ? [none()] : out;
}

/** The free slots of a strip, as core counts them for `putEffectChain`. */
export function freeSlots(state: AppState, strip: StripRef): number {
  return stripSlots(state.song, strip)?.filter((s) => s === null).length ?? 0;
}

/** What the name box of 「エフェクトの並びを残す…」 starts with: the track's name, or the strip's (「マスター」, 「A リバーブ」). */
function chainStart(state: AppState, strip: StripRef): string {
  if (strip.kind === "track") return state.song.tracks.find((x) => x.id === strip.id)?.name ?? "";
  return stripName(state.song, strip, state.library);
}

/**
 * The rows of an insert slot's menu for chains: 「エフェクトの並びを残す…」 (when the strip has an effect) and 「残した並びを入れる ▸」
 * (each chain usable when the strip has as many free slots as it has effects).
 */
export function chainRows(state: AppState, insert: InsertRef, send: (c: Command) => void, at: BoxAt): MenuEntry[] {
  const strip = insert.strip;
  const free = freeSlots(state, strip);
  const chains = ofKind(state, "chain");
  const puts: MenuEntry[] =
    chains.length === 0
      ? [{ kind: "row", label: "menu.noTemplates", usable: false, run: () => {} }]
      : chains.map((x) => ({
          kind: "row",
          label: "insert.putChain",
          text: x.name,
          usable: free >= x.effects,
          run: () => send({ type: "putEffectChain", id: x.id, strip }),
        }));
  const rows: MenuEntry[] = [];
  if (free < INSERT_SLOTS) rows.push({ kind: "row", label: "insert.keepChain", usable: true, run: () => openTemplateBox({ kind: "chain", strip }, chainStart(state, strip), at) });
  rows.push({ kind: "row", label: "insert.putChain", usable: chains.length > 0, run: () => {}, sub: puts });
  return rows;
}
