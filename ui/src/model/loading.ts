// What is still loading (the song's plugins, the scan, the wait for the startup commands) and how a startup command's
// state is worded: read by the status line's 「読みこみ中」 list and by the startup commands of the sound settings.

import type { InsertView, PluginSlotRef, PluginsView, SongView, StartupCommandState, StripRef } from "../bridge/types";
import { t } from "../text";
import { tidy } from "./valueClamp";

/** A plugin of the song that is still being loaded, and where it is. */
export interface LoadingPlugin {
  name: string;
  slot: PluginSlotRef;
}

/** The song's plugins whose state is `loading`: instruments of tracks, then the inserts of tracks, returns, the master and folders. */
export function loadingPlugins(song: SongView): LoadingPlugin[] {
  const out: LoadingPlugin[] = [];
  const inserts = (strip: StripRef, slots: readonly (InsertView | null)[]) => {
    slots.forEach((s, slot) => {
      if (s?.effect.kind === "plugin" && s.effect.state === "loading") out.push({ name: s.effect.name, slot: { kind: "insert", insert: { strip, slot } } });
    });
  };
  for (const track of song.tracks) {
    if (track.sound.kind === "plugin" && track.sound.state === "loading") out.push({ name: track.sound.name, slot: { kind: "instrument", track: track.id } });
  }
  for (const track of song.tracks) inserts({ kind: "track", id: track.id }, track.slots);
  for (const r of song.returns) inserts({ kind: "return", bus: r.bus }, r.slots);
  inserts({ kind: "master" }, song.master.slots);
  for (const f of song.folders) inserts({ kind: "folder", id: f.id }, f.slots);
  return out;
}

/** Seconds left of the wait for the startup commands at `nowUs` (Rust's clock), rounded up; null when nothing waits. */
export function startupWaitLeft(plugins: PluginsView, nowUs: number): number | null {
  const until = plugins.startupWaitUntilUs;
  if (until === null) return null;
  return Math.max(0, Math.ceil((until - nowUs) / 1e6));
}

/** Something is going on: a plugin of the song is loading, the scan runs, or the start waits for the startup commands. */
export function somethingLoading(song: SongView, plugins: PluginsView): boolean {
  return plugins.scan.state === "running" || plugins.startupWaitUntilUs !== null || loadingPlugins(song).length > 0;
}

/** 「動いています」「終わりました（コード 1）」「動かせませんでした ・ …」. */
export function startupStateText(state: StartupCommandState): string {
  switch (state.kind) {
    case "notStarted":
      return t("startup.notStarted");
    case "running":
      return t("startup.running");
    case "ended":
      return state.code === null ? t("startup.endedNoCode") : t("startup.ended", { code: state.code });
    case "startFailed":
      return t("startup.startFailed", { reason: state.reason });
    case "unsupported":
      return t("startup.unsupported");
  }
}

/** The typed wait in whole seconds; out of range is read too (the field decides the nearest end). null: not a number. */
export function readWaitS(text: string): number | null {
  let s = tidy(text);
  const unit = t("startup.waitUnit");
  if (s.endsWith(unit)) s = s.slice(0, -unit.length).trim();
  return /^\d+$/.test(s) ? Number(s) : null;
}
