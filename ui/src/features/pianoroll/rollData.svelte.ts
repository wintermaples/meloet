// What the piano roll draws besides the shown take, fetched and kept (no drawing): the takes of other tracks' clips and
// the compared take, the pairing with it, the notes being recorded and what 「弾き直し」 takes away. Each is made once by
// the piano roll, at the place it held this code, and lives as long as it.

import { onDestroy } from "svelte";
import { liveNotes, peekTakeNotes, replayGoing, takeNotes, type LiveNotesBook, type PianoRollView, type RecordingView, type TakeNotes, type TransportView } from "../../bridge";
import { current } from "../../state/app.svelte";
import { shown } from "../../state/shown.svelte";
import * as Notes from "../../model/notes";
import { diffOfGoing, diffOfReplay, diffOfTakes, type NoteDiff } from "./noteDiff";
import { pickedComing } from "./takeCompare.svelte";

/** Takes other than the shown one (other tracks' clips, the compared take): fetched once, then kept by id (`ghostTake`); `ghostVersion` goes up when one arrives. */
export function ghostTakeBook() {
  let ghostVersion = $state(0);
  const ghostAsked = new Set<number>();
  function ghostTake(id: number): TakeNotes | undefined {
    const had = peekTakeNotes(id);
    if (had || ghostAsked.has(id)) return had;
    ghostAsked.add(id);
    try {
      takeNotes(id).then(
        () => {
          ghostAsked.delete(id);
          ghostVersion += 1;
        },
        () => ghostAsked.delete(id),
      );
    } catch {
      // Before connecting. Asked again with the next state.
      ghostAsked.delete(id);
    }
    return undefined;
  }
  return {
    get ghostVersion() {
      return ghostVersion;
    },
    ghostTake,
  };
}

/** 「テイク N とくらべる」: the shown take paired with the other one as Rust pairs them (`pianoRoll.compare`), and the coming notes picked. */
export function comparedTake(ctx: {
  readonly pr: PianoRollView;
  readonly n: Notes.Shown | null;
  readonly liveMode: boolean;
  readonly ghostVersion: number;
  ghostTake(id: number): TakeNotes | undefined;
}) {
  const diff = $derived.by((): NoteDiff | null => {
    void ctx.ghostVersion;
    const c = ctx.pr.compare;
    const clip = shown.clip;
    if (!c || !ctx.n || !clip || ctx.liveMode || ctx.pr.take !== ctx.n.take.id || clip.takeId !== ctx.n.take.id) return null;
    const other = ctx.ghostTake(c.other);
    return other ? diffOfTakes(c, Notes.noteCount(ctx.n), other, clip) : null;
  });
  const pickedIds = $derived(diff ? pickedComing(ctx.pr) : []);
  const pickedSet = $derived(pickedIds.length > 0 ? new Set(pickedIds) : null);
  return {
    get diff() {
      return diff;
    },
    get pickedIds() {
      return pickedIds;
    },
    get pickedSet() {
      return pickedSet;
    },
  };
}

/** The book of the notes being recorded (asked of the bridge until it is there); `liveVersion` goes up when they change. */
export function liveNotesBook() {
  let book = $state.raw<LiveNotesBook | null>(null);
  let stopBook: (() => void) | null = null;
  let liveVersion = $state(0);
  $effect(() => {
    void current.state;
    void (current as { connected?: boolean }).connected;
    if (book) return;
    try {
      const found = liveNotes();
      stopBook = found.listen(() => (liveVersion += 1));
      book = found;
    } catch {
      // Before connecting. Try again with the next state.
    }
  });
  onDestroy(() => stopBook?.());
  return {
    get book() {
      return book;
    },
    get liveVersion() {
      return liveVersion;
    },
  };
}

/** 「弾き直し」: the notes that go, as Rust says them, for what was just played (`pianoRoll.replay`) and while recording. */
export function replayData(ctx: {
  readonly liveMode: boolean;
  readonly rec: RecordingView | null;
  readonly transport: TransportView;
  readonly n: Notes.Shown | null;
  readonly pr: PianoRollView;
}) {
  const replayRec = $derived(ctx.liveMode && ctx.rec !== null && ctx.rec.overdub && ctx.transport.replay.on);
  let goingVersion = $state(0);
  onDestroy(replayGoing().listen(() => (goingVersion += 1)));
  const replayDiff = $derived.by((): NoteDiff | null => {
    if (!ctx.n || ctx.pr.take !== ctx.n.take.id) return null;
    if (!ctx.liveMode) return ctx.pr.replay ? diffOfReplay(ctx.pr.replay, Notes.noteCount(ctx.n)) : null;
    void goingVersion;
    const going = ctx.rec ? replayGoing().of(ctx.rec.id, ctx.n.take.id) : null;
    return going ? diffOfGoing(going, Notes.noteCount(ctx.n)) : null;
  });
  return {
    get replayRec() {
      return replayRec;
    },
    get replayDiff() {
      return replayDiff;
    },
  };
}
