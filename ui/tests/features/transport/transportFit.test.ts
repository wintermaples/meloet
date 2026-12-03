// What the transport shows when the width is not enough (spec 1 "Rules for the scale" (1), spec 3 "Fitting in the smallest
// window", Transport): the order of hiding, the overflow part counted once, 「重ねる」 last, the bars only in room left.
import { describe, expect, it } from "vitest";
import { ALL_SHOWN, TRANSPORT_ORDER, sameFit, transportFit, type TransportFit } from "../../../src/features/transport/transportFit";

// Widths are examples (CSS px at 100 %). overflow is the overflow button (28) with the gap before it (12).
const w = { base: 800, keepPlayed: 90, keys: 100, songName: 144, load: 60, countIn: 227, positionLabels: 20, overdub: 60 };
const stubs = { songName: 40 };
const OVERFLOW = 40;
const all = Object.values(w).reduce((a, b) => a + b, 0);
const at = (room: number, spectrum: number | null = null) => transportFit(room, w, stubs, OVERFLOW, spectrum);
const hidden = (f: TransportFit) => TRANSPORT_ORDER.map((s) => s.part).filter((p) => !f.shown[p]);
const inOverflow = (f: TransportFit) => TRANSPORT_ORDER.map((s) => s.part).filter((p) => f.inOverflow.has(p));

describe("the order of hiding", () => {
  it("everything when it fits, and no overflow part", () => {
    expect(at(all)).toEqual(ALL_SHOWN);
  });

  it("「さっきのを残す」 first of all, into the overflow part: nothing that was there before gives way to it", () => {
    expect(hidden(at(all - 1))).toEqual(["keepPlayed"]);
    expect(inOverflow(at(all - 1))).toEqual(["keepPlayed"]);
    // The overflow button takes room as soon as 「さっきのを残す」 is in it.
    const afterKeep = all - w.keepPlayed + OVERFLOW;
    expect(hidden(at(afterKeep))).toEqual(["keepPlayed"]);
    expect(hidden(at(afterKeep - 1))).toEqual(["keepPlayed", "keys"]);
  });

  it("then the keys, the song name (its ▾ stays), 「処理の負荷」 (into the overflow part), the count-in (the metronome's ▾ stays), the position labels, and 「重ねる」 last", () => {
    let room = all - w.keepPlayed + OVERFLOW - w.keys;
    expect(hidden(at(room))).toEqual(["keepPlayed", "keys"]);
    room -= w.songName - stubs.songName;
    expect(hidden(at(room))).toEqual(["keepPlayed", "keys", "songName"]);
    room -= w.load;
    expect(hidden(at(room))).toEqual(["keepPlayed", "keys", "songName", "load"]);
    room -= w.countIn;
    expect(hidden(at(room))).toEqual(["keepPlayed", "keys", "songName", "load", "countIn"]);
    room -= w.positionLabels;
    expect(hidden(at(room))).toEqual(["keepPlayed", "keys", "songName", "load", "countIn", "positionLabels"]);
    expect(hidden(at(room - 1))).toEqual(["keepPlayed", "keys", "songName", "load", "countIn", "positionLabels", "overdub"]);
    expect(at(room).shown.overdub).toBe(true);
  });

  it("the overflow part holds only what leaves no ▾ of its own; the key hints and the labels are not moved", () => {
    const least = at(0);
    expect(inOverflow(least)).toEqual(["keepPlayed", "load", "overdub"]);
    expect(Object.values(least.shown).every((s) => !s)).toBe(true);
  });

  it("the keys show only when everything after them fits; at every width the rest is as in the row without keys", () => {
    const without = { ...w, keys: 0 };
    const rest = (f: TransportFit) => TRANSPORT_ORDER.slice(2).map((s) => f.shown[s.part]);
    for (let room = 0; room <= all + 10; room += 1) {
      const got = at(room);
      expect(rest(got), `room ${room}`).toEqual(rest(transportFit(room, without, stubs, OVERFLOW, null)));
      expect(got.shown.keys, `room ${room}`).toBe(room >= all - w.keepPlayed + OVERFLOW);
    }
  });
});

describe("the bars of the master's sound (E7)", () => {
  it("come only into room nothing else needs; nothing gives way to them; off, never", () => {
    expect(at(all + 104, 104).spectrum).toBe(true);
    expect(at(all + 103, 104).spectrum).toBe(false);
    expect(at(all + 500, null).spectrum).toBe(false);
    for (let room = 600; room <= all + 300; room += 7) {
      const { spectrum: _with, ...rest } = at(room, 104);
      const { spectrum: _without, ...plain } = at(room, null);
      expect(rest, String(room)).toEqual(plain);
    }
  });

  it("never while the overflow part holds anything, even with room beside it (user)", () => {
    // 「さっきのを残す」 in the overflow part with 30 left beside its button.
    const folded = all - w.keepPlayed + OVERFLOW;
    expect([at(folded + 30, 30).shown.keepPlayed, at(folded + 30, 30).spectrum]).toEqual([false, false]);
    // 「重ねる」 going in last leaves its room (60) beside the button: still no bars.
    const last = folded - w.keys - (w.songName - stubs.songName) - w.load - w.countIn - w.positionLabels - 1;
    expect(at(last, 50).shown.overdub).toBe(false);
    expect(at(last, 50).spectrum).toBe(false);
    for (let room = 0; room <= all + 300; room += 1) {
      const f = at(room, 30);
      expect(f.spectrum, `room ${room}`).toBe(f.inOverflow.size === 0 && room >= all + 30);
    }
  });
});

describe("sameFit", () => {
  it("tells apart what is shown, what is in the overflow part and the bars", () => {
    expect(sameFit(at(all), ALL_SHOWN)).toBe(true);
    expect(sameFit(at(all - 1), ALL_SHOWN)).toBe(false);
    expect(sameFit(at(all + 104, 104), at(all + 104, null))).toBe(false);
  });
});
