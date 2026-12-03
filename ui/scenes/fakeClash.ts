// The fake's part of the clash map. The fake renders nothing: each track's instrument group gives it a made-up weight in each
// band, and a bar's cell is how much the other tracks that play in that bar weigh where the chosen one does. 「ぶつかり地図を見る」 shows it at
// once (no percent), a fix only says on the status line what Rust would have done (no effect is put in).
import type { FakeState, FakeTrack } from "./fake";
import { TempoMap } from "../src/time/tempoMap";
import type { Change, ClashPartnerView, ClashView, Command, InstrumentGroup } from "../src/bridge/types";
import { CLASH_ABSENT, CLASH_BANDS, CLASH_NOBODY, CLASH_PARTNERS_MAX, INSTRUMENT_GROUPS } from "../src/bridge/types";

/** How much each group sounds in the bands, from low (made up). */
const WEIGHTS: Record<InstrumentGroup, readonly number[]> = {
  pianoKeys: [0.2, 0.9, 0.8, 0.3],
  guitar: [0.1, 0.8, 0.9, 0.4],
  bass: [1, 0.7, 0.2, 0],
  drums: [0.8, 0.3, 0.4, 0.9],
  padStrings: [0.1, 0.8, 0.7, 0.3],
  wind: [0, 0.5, 0.9, 0.5],
  synth: [0, 0.4, 0.9, 0.6],
};
/** The middle of the octave where a fix goes, band by band (Hz). */
const FIX_HZ = [63.1, 251.2, 1000, 3981.1] as const;

const weightsOf = (t: FakeTrack): readonly number[] => {
  const group = INSTRUMENT_GROUPS.find((g) => g.instruments.includes(t.instrument))?.group;
  return group ? WEIGHTS[group] : [0.3, 0.6, 0.6, 0.3];
};

const plays = (t: FakeTrack, from: number, to: number) => t.clips.some((c) => c.start < to && c.end > from);

/** The map of `track` in the song as it is; `null` for a track that is gone. */
export function fakeClash(state: FakeState, track: number): ClashView | null {
  const chosen = state.song.tracks.find((t) => t.id === track);
  if (!chosen) return null;
  const view: ClashView = { track, state: { kind: "ready" }, edges: [], amounts: [], firsts: [], seconds: [], partners: [], leftOut: 0, stale: false };
  if (chosen.clips.length === 0) return { ...view, state: { kind: "nothing" } };
  const map = new TempoMap(state.timeline);
  const first = map.meterAt(Math.min(...chosen.clips.map((c) => c.start))).bar;
  const lastEnd = Math.max(...chosen.clips.map((c) => c.end));
  const last = map.meterAt(lastEnd - 1).bar + 1;
  const edges = Array.from({ length: last - first + 1 }, (_, i) => map.tickOfBar(first + i));
  const others = state.song.tracks.filter((t) => t.id !== track && !t.muted && plays(t, edges[0]!, edges[edges.length - 1]!));
  if (others.length === 0) return { ...view, state: { kind: "nothing" } };
  const partners = others.slice(0, CLASH_PARTNERS_MAX);
  const own = weightsOf(chosen);
  const view2: ClashView = { ...view, edges, leftOut: others.length - partners.length };
  const totals = partners.map(() => [0, 0, 0, 0]);
  const counts = [0, 0, 0, 0];
  for (let s = 0; s + 1 < edges.length; s++) {
    const from = edges[s]!;
    const to = edges[s + 1]!;
    const sounding = plays(chosen, from, to);
    for (let band = 0; band < CLASH_BANDS; band++) {
      if (!sounding || own[band]! < 0.2) {
        view2.amounts.push(CLASH_ABSENT);
        view2.firsts.push(CLASH_NOBODY);
        view2.seconds.push(CLASH_NOBODY);
        continue;
      }
      counts[band]! += 1;
      const by = partners.map((p, i) => {
        const w = plays(p, from, to) ? weightsOf(p)[band]! * (0.75 + 0.1 * ((s + i) % 3)) : 0;
        totals[i]![band]! += w;
        return w;
      });
      const sum = by.reduce((a, b) => a + b, 0);
      const order = by.map((w, i) => [w, i] as const).filter(([w]) => w > 0.25).sort((a, b) => b[0] - a[0]);
      view2.amounts.push(Math.round(100 * Math.min(1, sum * own[band]! * 0.6)));
      view2.firsts.push(order[0]?.[1] ?? CLASH_NOBODY);
      view2.seconds.push(order[0] && order[1] && order[0][0] < 0.6 * sum ? order[1][1] : CLASH_NOBODY);
    }
  }
  view2.partners = partners.map(
    (p, i): ClashPartnerView => ({
      track: p.id,
      amounts: [0, 1, 2, 3].map((band) =>
        counts[band] === 0 ? CLASH_ABSENT : Math.round((100 * Math.min(1, (totals[i]![band]! / counts[band]!) * own[band]!)) / 1.5),
      ) as ClashPartnerView["amounts"],
      hz: [...FIX_HZ],
      duck: [0, 1, 2, 3].map((band) => weightsOf(p)[band]! > 0.7 && (weightsOf(p)[0] ?? 0) > 0.5) as ClashPartnerView["duck"],
    }),
  );
  return view2;
}

/** `null`: not this command. */
export function reduceClash(state: FakeState, command: Command): Change[] | null {
  switch (command.type) {
    case "showClash":
      return [{ section: "clash", value: fakeClash(state, command.track) }];
    case "closeClash":
      return [{ section: "clash", value: null }];
    case "fixClash": {
      const map = state.clash;
      const partner = map?.partners.find((p) => p.track === command.partner);
      const track = state.song.tracks.find((t) => t.id === command.partner);
      if (!map || map.state.kind !== "ready" || !partner || !track) return [];
      return [
        {
          section: "status",
          value: { message: { id: "clashFixed", track: track.name, fix: command.fix, hz: Math.round(partner.hz[command.band] ?? 0) } },
        },
      ];
    }
    default:
      return null;
  }
}
