// Round 14 M10: the limits of mix snapshots. The same numbers as `MIX_SNAPSHOTS_MAX` and `MIX_SNAPSHOT_NAME_MAX` in
// crates/meloet-protocol/src/r14_m10.rs (not written out to TS; keep them equal by hand).

/** A song holds at most this many snapshots. */
export const MIX_SNAPSHOTS_MAX = 32;
/** A snapshot's name has at most this many characters (after the spaces at its ends are taken off). */
export const MIX_SNAPSHOT_NAME_MAX = 64;
/** 「再生位置から 8 小節」: `MIX_MATCH_HERE_BARS` of crates/meloet-protocol/src/r14_m10_match.rs (kept equal by hand). */
export const MIX_MATCH_HERE_BARS = 8;

/** `draft` as a snapshot keeps it (the spaces at its ends taken off), or null when it is no name (Rust: `mix_snapshots::name_of`). */
export function mixSnapshotName(draft: string): string | null {
  const name = draft.trim();
  const count = [...name].length;
  return count === 0 || count > MIX_SNAPSHOT_NAME_MAX || /\p{Cc}/u.test(name) ? null : name;
}
