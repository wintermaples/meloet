// The fake's part of the drawn EQ: a band let go of, a band put in use or out of it, and 「スペクトル」, as Rust does
// them to the panel's values. A preview (commit: false) changes nothing: the fake has no sound. No history rows.
import { EFFECT_PARAMS } from "../src/bridge/generated/effects";
import { EQ_SPECTRUM_BANDS } from "../src/bridge/generated/r14m5";
import type { FakeState } from "./fake";
import type { Change, Command, InsertRef, SelectedInsert } from "../src/bridge/types";
import { EQ_BAND_ROWS, bandAt, freeBand, inUse, withBand } from "../src/components/params/eq";

function eqOf(state: FakeState, insert: InsertRef): SelectedInsert | null {
  const sel = state.params.selected;
  if (sel?.kind !== "builtin" || sel.effect !== "eq4" || JSON.stringify(sel.insert) !== JSON.stringify(insert)) return null;
  return sel;
}

function withValues(state: FakeState, sel: SelectedInsert, values: number[], row: number | null = sel.row): Change[] {
  return [{ section: "params", value: { ...state.params, selected: { kind: "builtin", ...sel, values, row } } }];
}

/** `null`: not one of these commands. */
export function reduceEq(state: FakeState, command: Command): Change[] | null {
  switch (command.type) {
    case "setEqSpectrum":
      return command.on === state.workspace.eqSpectrum ? [] : [{ section: "workspace", value: { ...state.workspace, eqSpectrum: command.on } }];
    case "setEqBand": {
      const sel = eqOf(state, command.insert);
      if (!sel || !command.commit || !inUse(sel.values, command.band)) return [];
      return withValues(state, sel, withBand(sel.values, command.band, command));
    }
    case "addEqBand": {
      const sel = eqOf(state, command.insert);
      const band = sel && freeBand(sel.values);
      if (!sel || band === null || band === undefined) return [];
      const rows = EQ_BAND_ROWS[band]!;
      const spec = EFFECT_PARAMS.eq4;
      const [freq, gain] = command.at ?? [spec[rows.freq]!.default, spec[rows.gain]!.default];
      const values = [...sel.values];
      values[rows.on!] = 1;
      values[rows.width!] = spec[rows.width!]!.default;
      return withValues(state, sel, withBand(values, band, { ...bandAt(values, band), freq, gain }), rows.freq);
    }
    case "removeEqBand": {
      const sel = eqOf(state, command.insert);
      const on = EQ_BAND_ROWS[command.band]?.on;
      if (!sel || on === null || on === undefined) return [];
      const values = [...sel.values];
      values[on] = 0;
      return withValues(state, sel, values);
    }
    default:
      return null;
  }
}

/** The sound behind the drawn EQ in a scene: falling to the highs, with a body in the low mids and some air. */
export function fakeEqSpectrum(): number[] {
  return Array.from({ length: EQ_SPECTRUM_BANDS }, (_, i) => {
    const db = -22 - 0.28 * i + 9 * Math.exp(-((i - 24) ** 2) / 60) + 5 * Math.exp(-((i - 66) ** 2) / 40) - (i < 8 ? (8 - i) * 4 : 0);
    return Math.max(0, Math.min(255, Math.round(((db + 72) / 72) * 255)));
  });
}
