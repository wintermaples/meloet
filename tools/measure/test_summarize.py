#!/usr/bin/env python3
"""Checks the key -> screen split of summarize.py on a small hand-made run.

usage: python3 -I tools/measure/test_summarize.py
"""
import os, sys

sys.dont_write_bytecode = True

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import summarize  # noqa: E402

# (Rust received at ms, Rust -> drawn ms or None). The clock offset is 1000 ms.
KEYS = [
    (0, 1.0),  # first key: spaced
    (300, 1.0),  # 300 after: spaced, bin 150–
    (303, 14.0),  # 3 after: a chord's 2nd key, waited
    (305, 12.0),  # 2 after: its 3rd key, waited
    (330, 20.0),  # 25 after: spaced, bin 16.7–33.3, lit at 36.7 > 33.3
    (400, 0.5),  # 70 after: spaced, bin 33.3–150
    (600, None),  # 200 after: never drawn, but still the key before the next one
    (616, 40.0),  # 16 after: soon, lit at 56.7 > 50
]


def screen():
    offset_us = 1_000_000
    keys = []
    for t_ms, d in KEYS:
        t_us = 5_000_000 + t_ms * 1000
        rust_ms = (t_us - offset_us) / 1000
        keys.append({
            "note": 60,
            "tUs": t_us,
            "recvMs": rust_ms,
            "drawMs": None if d is None else rust_ms + d,
        })
    keys.reverse()  # the order in the file does not matter; the times do
    return {"offsetUs": offset_us, "keys": keys}


def main():
    r = summarize.summarize(None, screen(), None)
    spaced = r["keyToDrawByGap"]["spaced"]
    soon = r["keyToDrawByGap"]["soonAfter"]
    assert spaced["keyToDrawMs"]["count"] == 4, spaced
    assert spaced["keyToDrawMs"]["max"] == 20.0, spaced
    assert spaced["shownWithinTwoFramesPercent"] == 75.0, spaced
    assert spaced["shownWithinThreeFramesPercent"] == 100.0, spaced
    assert spaced["lineFrames"] == 2 and spaced["lineMet"] is False, spaced
    assert soon["keyToDrawMs"]["count"] == 3, soon
    assert round(soon["shownWithinThreeFramesPercent"]) == 67, soon
    assert soon["lineFrames"] == 3 and soon["lineMet"] is False, soon

    bins = {b["gapMs"]: b for b in r["keyToDrawByGapBins"]}
    # The first key has no key before; it counts as 150– (and as spaced).
    assert [bins[n]["keyToDrawMs"]["count"] for n in bins] == [3, 1, 1, 2], bins
    assert bins["0–16.7"]["waitedOver2Ms"] == 3, bins
    assert bins["16.7–33.3"]["waitedOver2Ms"] == 1, bins
    assert bins["33.3–150"]["waitedOver2Ms"] == 0, bins
    assert bins["150–"]["keyToDrawMs"]["max"] == 1.0, bins

    # Without the slow keys, both lines are met.
    global KEYS
    KEYS = [k for k in KEYS if k[1] is None or k[1] < 20]
    r = summarize.summarize(None, screen(), None)
    assert r["keyToDrawByGap"]["spaced"]["lineMet"] is True, r["keyToDrawByGap"]
    assert r["keyToDrawByGap"]["soonAfter"]["lineMet"] is True, r["keyToDrawByGap"]

    # No clock offset: nothing to split, and the table still prints.
    r = summarize.summarize(None, {"keys": screen()["keys"]}, None)
    assert r["keyToDrawByGap"]["spaced"]["lineMet"] is None
    summarize.markdown(r)

    # Where in the page's frames Rust got the keys: frames every 16 ms, each busy for 10 ms. A
    # key Rust got 2 ms into a frame reaches JS when that frame is done (8 ms later); one 12 ms
    # into a frame at once; one 15.5 ms in has the next frame's start within 1 ms, so it waits
    # for that frame. All at one place of the frames is marked; spread over them, not.
    frames = [{"atMs": 16.0 * i, "busyMs": 10.0} for i in range(40)]

    def at_place(places):
        keys = []
        for n, place in enumerate(places):
            start = 16.0 * (2 + 3 * n)
            rust_ms = start + place
            recv = start + 10.0 if place < 10 else start + 16.0 + 10.0 if place > 15 else rust_ms + 0.2
            keys.append({"note": 60, "tUs": int(rust_ms * 1000) + 1_000_000, "recvMs": recv, "drawMs": recv + 1})
        return {"offsetUs": 1_000_000, "offsetRoundTripMs": 1, "keys": keys}

    f = summarize.summarize(None, at_place([2] * 10), None, frames=frames)["keyInFrame"]
    assert f["keys"] == 10 and f["of"] == 10 and f["locked"] is True, f
    assert round(f["keyToJsInFrameMs"]["p50"], 6) == 8.0 and f["keyToJsOtherMs"] is None, f
    f = summarize.summarize(None, at_place([1, 3, 5, 7, 9, 11, 12, 13, 14, 15.5]), None, frames=frames)["keyInFrame"]
    assert f["keys"] == 6 and f["of"] == 10 and f["locked"] is False, f
    assert round(f["keyToJsOtherMs"]["max"], 6) == 0.2, f
    r = summarize.summarize(None, at_place([2] * 10), None, frames=frames)
    text = summarize.markdown(r)
    assert "10 of 10" in text and "holds only for that place" in text and "round trip of 1.00 ms" in text, text
    # No frame profile (an older run): nothing about frames.
    assert summarize.summarize(None, at_place([2] * 10), None)["keyInFrame"] is None

    # The callback's own start (callbackMs) gets a line when the file has it; older files without it
    # summarize as before.
    s = screen()
    assert summarize.summarize(None, s, None)["keyToFrameCallbackMs"] is None
    assert "start of the rAF callback" not in summarize.markdown(summarize.summarize(None, s, None))
    for k in s["keys"]:
        if k["drawMs"] is not None:
            k["callbackMs"] = k["drawMs"] + 7.0
    r = summarize.summarize(None, s, None)
    assert r["keyToFrameCallbackMs"]["count"] == 5 and r["keyToFrameCallbackMs"]["min"] == 7.5, r
    assert r["keyToDrawMs"] == summarize.summarize(None, screen(), None)["keyToDrawMs"], r
    assert "start of the rAF callback that drew it" in summarize.markdown(r)

    # Callback -> DAC exactly one quantum (256 frames at 48 kHz: 5333.3 us) is marked, with
    # the keys it was; two quanta are not.
    records = []
    for n, gap in enumerate([10_667, 5_333, 5_334, 10_666, 5_333, 5_340]):
        callback = 2_000_000 + n * 257_000
        records.append({"keyUs": callback - 3_000, "callbackUs": callback, "playbackUs": callback + gap})
    sound = {"sampleRate": 48_000, "actualFrames": 256, "records": records}
    r = summarize.summarize(sound, None, None, measured_at="2026-11-22 18:21:05")
    once = r["callbackToDacOneQuantum"]
    assert once["keys"] == [2, 3, 5] and once["of"] == 6, once
    text = summarize.markdown(r)
    assert "for 3 of 6 keys (keys 2–3, 5), in the run of 2026-11-22 18:21:05" in text, text
    # Not marked when no key was, nor when the buffer is not known.
    sound["records"] = [records[0], records[3]]
    assert summarize.summarize(sound, None, None)["callbackToDacOneQuantum"]["count"] == 0
    assert "exactly one quantum (" not in summarize.markdown(summarize.summarize(sound, None, None))
    del sound["actualFrames"]
    assert summarize.summarize(sound, None, None)["callbackToDacOneQuantum"] is None
    print("summarize: ok")


if __name__ == "__main__":
    main()
