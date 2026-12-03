// Where the play line is while another order of the sections is heard (「並べかえの試し聞き」 of the section lane, spec 3).
// No DOM.

import type { HeardPieceView, Telemetry } from "../bridge";

// ---- While another order is heard: the position is counted in what is heard ----

function pieceAt(pieces: readonly HeardPieceView[], tick: number): HeardPieceView | null {
  let found: HeardPieceView | null = null;
  for (const p of pieces) if (p.at <= tick) found = p;
  return found ?? pieces[0] ?? null;
}

/** The tick of the song that sounds at `tick` of what is heard. */
export function songTick(pieces: readonly HeardPieceView[], tick: number): number {
  const p = pieceAt(pieces, tick);
  if (!p) return tick;
  const at = p.from + (tick - p.at);
  return p.to === null ? at : Math.min(at, p.to);
}

/** Which entry of the order asked for sounds at `tick` of what is heard; `null` before the first box and after the last. */
export function heardEntry(pieces: readonly HeardPieceView[], tick: number): number | null {
  return pieceAt(pieces, tick)?.entry ?? null;
}

/** The telemetry with the position as a place of the song, so that the play line and the numbers show where the sound is from. */
export function asSong(t: Telemetry, pieces: readonly HeardPieceView[] | null): Telemetry {
  const p = t.position;
  if (!pieces || !p || p.state !== "playing") return t;
  return { ...t, position: { ...p, tick: songTick(pieces, p.tick) } };
}
