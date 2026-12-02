// Round 14 M7: the ❄ of a keys track, as the track heads show it. Rust says what the track sounds from (`TrackView.freeze`); this
// only turns that into the button: whether it is lit, what a press sends, and what it says.
import type { Command, TrackView } from "../bridge";
import { t } from "../text";

export interface FreezeButton {
  /** Lit: the track is frozen (also while its baked sound is still being made). */
  on: boolean;
  /** The baked sound stands in by itself: the track is not frozen. */
  standIn: boolean;
  /** Still sounding through its plugins while the baked sound is made. */
  preparing: boolean;
  /** What a press sends; `null`: nothing (shown disabled). */
  command: Command | null;
  tip: string;
}

/** `null`: the track has no ❄ (a vocal track). `busy`: counting in or recording, when Rust takes no freeze. */
export function freezeButton(track: TrackView, busy: boolean): FreezeButton | null {
  const freeze = track.freeze;
  if (!freeze) return null;
  const set = (on: boolean): Command | null => (busy ? null : { type: "setFrozen", track: track.id, on });
  switch (freeze.state) {
    case "frozen":
      return { on: true, standIn: false, preparing: false, command: set(false), tip: t("freeze.tip.frozen") };
    case "preparing":
      return {
        on: true,
        standIn: false,
        preparing: true,
        command: set(false),
        tip: freeze.percent === null ? t("freeze.tip.waiting") : t("freeze.tip.preparing", { percent: freeze.percent }),
      };
    case "standIn":
      // Round 14 X7: for a plugin this PC does not have, the press freezes the track with the sound the song came with.
      if (freeze.standIn === "pluginMissing") {
        return { on: false, standIn: true, preparing: false, command: set(true), tip: t("freeze.tip.standInMissing") };
      }
      return {
        on: false,
        standIn: true,
        preparing: false,
        command: { type: "endStandIn", track: track.id },
        tip: t(freeze.standIn === "pluginDown" ? "freeze.tip.standInPlugin" : "freeze.tip.standInOverload"),
      };
    case "off":
      if (freeze.blocked) return { on: false, standIn: false, preparing: false, command: null, tip: t(`freeze.blocked.${freeze.blocked}`) };
      return { on: false, standIn: false, preparing: false, command: set(true), tip: t(freeze.packed ? "freeze.tip.offPacked" : "freeze.tip.off") };
  }
}
