#!/usr/bin/env python3
"""Key -> screen and key -> sound from one measured run, next to the numbers of the first study.

usage: python3 -I tools/measure/summarize.py DIR [--vkeys FILE] [--out DIR] [--label TEXT] [--measured-at TIME]

DIR is what MELOET_MEASURE_DIR was: it holds key-to-sound.json (written by the core) and
key-to-screen.json (written by the screen). Writes summary.md and summary.json to --out
(default: DIR) and prints the table.

All times are CLOCK_MONOTONIC. The screen's times are performance.now() in ms; the file gives
offsetUs so that rustUs ~= ms * 1000 + offsetUs. The JS clock has 1 ms steps, so key -> screen
is good to about +-0.5 ms.

Key -> screen is also split by the time since the key before (NoteOn to NoteOn, as Rust
received them, so a real keyboard's run reads the same way): "spaced" keys came more than one
60 Hz frame after the key before, "soon after" keys within one frame (the 2nd and later keys
of a chord, very fast playing). Spec 3 (4th edition): a key is lit within 2 frames; the 2nd
and later keys of a chord may be one frame later. So the line is 2 frames for spaced keys and
3 frames for keys soon after.

With frame-profile.json in DIR (the page's frames), it also says how many keys Rust got while
the page was still busy with a frame: those reach JS only when that frame is done, so
Rust -> JS depends on where in the frame the keys come. Keys at an exact even step all come at
about one place (marked in the summary); a real player's come anywhere.

Callback -> DAC is what meloet read from the output for each key. When it is exactly one buffer
(one quantum), the summary marks it: some runs read one quantum for every key where the
others read two, and whether the sound
was early or only the number was is not known.
"""
import argparse, bisect, json, math, os, sys, time

# The first measurement with a real keyboard: key -> screen over 117 keys, key -> sound at quantum 256.
STUDY = {
    "keyToJsMs": {"p50": 0.02, "p95": 0.41, "max": None, "count": 117},
    "keyToDrawMs": {"p50": 0.28, "p95": 0.84, "max": 5.2, "count": 117},
    "keyToCallbackMs": {"mean": 2.8, "p95": 5.2, "max": None},
    "keyToDacMs": {"mean": 13.5, "p95": 15.8, "max": 16.0},
}
FRAME_MS = 1000 / 60
# Both times are whole microseconds.
ONE_QUANTUM_SLACK_US = 2
WAITED_MS = 2.0
GAP_BINS = [
    (0.0, FRAME_MS, "0–16.7"),
    (FRAME_MS, 2 * FRAME_MS, "16.7–33.3"),
    (2 * FRAME_MS, 150.0, "33.3–150"),
    (150.0, math.inf, "150–"),
]


def quantile(sorted_xs, p):
    return sorted_xs[min(len(sorted_xs) - 1, int(p * len(sorted_xs)))]


def stats(xs):
    """None when there is nothing to describe."""
    if not xs:
        return None
    xs = sorted(xs)
    return {
        "count": len(xs),
        "mean": sum(xs) / len(xs),
        "p50": quantile(xs, 0.5),
        "p95": quantile(xs, 0.95),
        "max": xs[-1],
        "min": xs[0],
    }


def screen_times(screen):
    """(Rust -> JS handler, Rust -> rAF that drew it) in ms, and how many keys were left out."""
    offset = screen.get("offsetUs")
    keys = screen.get("keys", [])
    if offset is None:
        return [], [], len(keys)
    drawn = [k for k in keys if k.get("drawMs") is not None]
    rust_ms = lambda k: (k["tUs"] - offset) / 1000
    to_js = [k["recvMs"] - rust_ms(k) for k in drawn]
    to_draw = [k["drawMs"] - rust_ms(k) for k in drawn]
    return to_js, to_draw, len(keys) - len(drawn)


def frame_callback_times(screen):
    """Rust -> the start of the rAF callback that drew it, in ms, for the keys whose file has callbackMs.

    Chromium (WebView2) stamps a frame with its begin time, which can come before the key reached
    JS, so there "drawn" reads early; the callback's own start is when the frame really ran.
    """
    offset = screen.get("offsetUs")
    if offset is None:
        return []
    return [
        k["callbackMs"] - (k["tUs"] - offset) / 1000
        for k in screen.get("keys", [])
        if k.get("drawMs") is not None and k.get("callbackMs") is not None
    ]


def draw_by_gap(screen):
    """(ms since the key before or None for the first, Rust -> rAF that drew it) per drawn key."""
    offset = screen.get("offsetUs")
    if offset is None:
        return []
    out, before = [], None
    for k in sorted(screen.get("keys", []), key=lambda k: k["tUs"]):
        gap = None if before is None else (k["tUs"] - before) / 1000
        before = k["tUs"]
        if k.get("drawMs") is not None:
            out.append((gap, k["drawMs"] - (k["tUs"] - offset) / 1000))
    return out


def shown_within(to_draw, frames):
    """Percent lit within `frames`: drawn, plus one 60 Hz frame until the pixels show (an estimate)."""
    if not to_draw:
        return None
    return 100 * sum(x + FRAME_MS <= frames * FRAME_MS for x in to_draw) / len(to_draw)


def by_gap(pairs):
    """Spaced keys and keys soon after (the first key counts as spaced), and the gap bins."""
    groups = {}
    for name, soon, frames in (("spaced", False, 2), ("soonAfter", True, 3)):
        xs = [d for g, d in pairs if (g is not None and g <= FRAME_MS) == soon]
        within = {n: shown_within(xs, n) for n in (2, 3)}
        groups[name] = {
            "keyToDrawMs": stats(xs),
            "shownWithinTwoFramesPercent": within[2],
            "shownWithinThreeFramesPercent": within[3],
            "lineFrames": frames,
            "lineMet": None if within[frames] is None else within[frames] >= 100,
        }
    gap = lambda g: math.inf if g is None else g
    bins = []
    for low, high, name in GAP_BINS:
        xs = [d for g, d in pairs if (gap(g) > low or low == 0) and gap(g) <= high]
        bins.append({
            "gapMs": name,
            "keyToDrawMs": stats(xs),
            "waitedOver2Ms": sum(x > WAITED_MS for x in xs),
        })
    return groups, bins


def in_frame(screen, frames):
    """Where in the page's frame Rust got each key, from frame-profile.json's frames.

    A key Rust got before the page was done with a frame (its busyMs: the rAF callbacks,
    microtasks, style, layout and paint) reaches JS only when that frame is done. The page
    draws a frame as soon as a key comes, so with an even step every key lands at the same
    place of the frames: `locked` says Rust -> JS then holds only for that place.
    """
    offset = screen.get("offsetUs")
    frames = sorted((f for f in frames or [] if f.get("busyMs") is not None), key=lambda f: f["atMs"])
    if offset is None or not frames:
        return None
    starts = [f["atMs"] for f in frames]
    phases, inside, outside = [], [], []
    for k in screen.get("keys", []):
        rust_ms = (k["tUs"] - offset) / 1000
        # A frame that starts up to 1 ms after the key holds it too (the page's clock has 1 ms
        # steps, and the frame's work starts a little before the engine's callback that marks
        # it), unless it started only after the key reached JS: the key itself asked for it.
        i = bisect.bisect_right(starts, min(rust_ms + 1.0, k["recvMs"] - 0.5)) - 1
        if i < 0 or rust_ms - starts[i] >= max(FRAME_MS, frames[i]["busyMs"]):
            continue
        phase = rust_ms - starts[i]
        phases.append(phase)
        (inside if phase < frames[i]["busyMs"] else outside).append(k["recvMs"] - rust_ms)
    if not phases:
        return None
    phase = {**stats(phases), "p5": quantile(sorted(phases), 0.05)}
    return {
        "keys": len(inside),
        "of": len(phases),
        "phaseMs": phase,
        "keyToJsInFrameMs": stats(inside),
        "keyToJsOtherMs": stats(outside),
        "locked": len(phases) >= 10 and phase["p95"] - phase["p5"] < FRAME_MS / 2,
    }


def sound_times(sound):
    records = sound.get("records", [])
    to_callback = [(r["callbackUs"] - r["keyUs"]) / 1000 for r in records]
    to_dac = [(r["playbackUs"] - r["keyUs"]) / 1000 for r in records]
    return to_callback, to_dac


def one_quantum(sound):
    """The keys (1 = the first) whose callback -> DAC is exactly one buffer; None when the buffer
    is not known."""
    frames, rate = sound.get("actualFrames"), sound.get("sampleRate")
    records = sound.get("records", [])
    if not frames or not rate or not records:
        return None
    quantum_us = frames * 1_000_000 / rate
    keys = [
        n
        for n, r in enumerate(records, 1)
        if abs(r["playbackUs"] - r["callbackUs"] - quantum_us) <= ONE_QUANTUM_SLACK_US
    ]
    return {"quantumMs": quantum_us / 1000, "keys": keys, "count": len(keys), "of": len(records)}


def runs(numbers):
    """1, 2, 3, 7 -> "1–3, 7"."""
    out = []
    for n in numbers:
        if out and out[-1][1] == n - 1:
            out[-1][1] = n
        else:
            out.append([n, n])
    return ", ".join(str(a) if a == b else f"{a}–{b}" for a, b in out)


def sent_to_received(vkeys, screen):
    """vkeys' send time -> Rust's receive time, when both saw the same keys in the same order."""
    sent = vkeys.get("notes", [])
    got = screen.get("keys", [])
    if not sent or len(sent) != len(got) or any(s["note"] != g["note"] for s, g in zip(sent, got)):
        return []
    return [(g["tUs"] - s["on_t_us"]) / 1000 for s, g in zip(sent, got)]


def summarize(sound, screen, vkeys, label="", measured_at=None, frames=None):
    to_js, to_draw, undrawn = screen_times(screen or {})
    to_callback, to_dac = sound_times(sound or {})
    records = (sound or {}).get("records", [])
    callback_to_dac = [(r["playbackUs"] - r["callbackUs"]) / 1000 for r in records]
    shown = [x + FRAME_MS for x in to_draw]
    groups, bins = by_gap(draw_by_gap(screen or {}))
    return {
        "label": label,
        "measuredAt": measured_at,
        "sampleRate": (sound or {}).get("sampleRate"),
        "requestedFrames": (sound or {}).get("requestedFrames"),
        "actualFrames": (sound or {}).get("actualFrames"),
        "keysSent": len((vkeys or {}).get("notes", [])) or None,
        "keysNotDrawn": undrawn,
        "clockOffsetKnown": (screen or {}).get("offsetUs") is not None,
        "clockRoundTripMs": (screen or {}).get("offsetRoundTripMs"),
        "keyToJsMs": stats(to_js),
        "keyToDrawMs": stats(to_draw),
        "keyToFrameCallbackMs": stats(frame_callback_times(screen or {})),
        "shownWithinTwoFramesPercent": (
            100 * sum(x <= 2 * FRAME_MS for x in shown) / len(shown) if shown else None
        ),
        "keyToDrawByGap": groups,
        "keyToDrawByGapBins": bins,
        "keyInFrame": in_frame(screen or {}, frames),
        "keyToCallbackMs": stats(to_callback),
        "keyToDacMs": stats(to_dac),
        "callbackToDacMs": stats(callback_to_dac),
        "callbackToDacOneQuantum": one_quantum(sound or {}),
        "sentToRustMs": stats(sent_to_received(vkeys or {}, screen or {})),
        "study": STUDY,
    }


def num(x, digits=2):
    return "—" if x is None or (isinstance(x, float) and math.isnan(x)) else f"{x:.{digits}f}"


def cells(s, names):
    return " / ".join(num(s.get(n) if s else None) for n in names)


def percent(x):
    return "—" if x is None else f"{x:.0f} %"


def gap_row(title, g):
    met = {None: "—", True: "met", False: "NOT met"}[g["lineMet"]]
    n = g["keyToDrawMs"]["count"] if g["keyToDrawMs"] else 0
    return (
        f"| {title} | {n} | {cells(g['keyToDrawMs'], ['p50', 'p95', 'max'])} "
        f"| {percent(g['shownWithinTwoFramesPercent'])} "
        f"| {percent(g['shownWithinThreeFramesPercent'])} "
        f"| {g['lineFrames']} frames: {met} |"
    )


def markdown(r):
    count = lambda s: str(s["count"]) if s else "0"
    frames = r["actualFrames"] if r["actualFrames"] is not None else "?"
    rate = r["sampleRate"] or "?"
    once = r.get("callbackToDacOneQuantum")
    flag = []
    if once and once["count"]:
        flag = [
            f"**Callback -> DAC was exactly one quantum ({once['quantumMs']:.3f} ms) for "
            f"{once['count']} of {once['of']} keys (keys {runs(once['keys'])}), in the run of "
            f"{r.get('measuredAt') or '?'}.**",
            "",
        ]
    out = [
        f"# Key latency{' — ' + r['label'] if r['label'] else ''}",
        "",
        *flag,
        f"- measured: {r.get('measuredAt') or '?'}",
        f"- buffer: {frames} frames running (asked for {r['requestedFrames'] or '?'}), {rate} Hz",
        f"- keys sent by meloet-vkeys: {r['keysSent'] if r['keysSent'] is not None else '?'}",
        "",
        "## Key -> screen (ms)",
        "",
        "| | Rust -> JS p50 / p95 / max | Rust -> drawn (rAF) p50 / p95 / max | n |",
        "|---|---|---|---|",
        f"| this run | {cells(r['keyToJsMs'], ['p50', 'p95', 'max'])} "
        f"| {cells(r['keyToDrawMs'], ['p50', 'p95', 'max'])} | {count(r['keyToDrawMs'])} |",
        f"| study (real keys) | {cells(STUDY['keyToJsMs'], ['p50', 'p95', 'max'])} "
        f"| {cells(STUDY['keyToDrawMs'], ['p50', 'p95', 'max'])} | {STUDY['keyToDrawMs']['count']} |",
        "",
        "### By the time since the key before",
        "",
        "Lit = drawn (rAF) + one 60 Hz frame (an estimate). Spaced: more than one frame after the",
        "key before; line 2 frames (33 ms). Soon after: within one frame; line 3 frames (50 ms).",
        "",
        "| | n | Rust -> drawn p50 / p95 / max | lit within 2 frames | within 3 frames | line |",
        "|---|---|---|---|---|---|",
        gap_row("spaced keys", r["keyToDrawByGap"]["spaced"]),
        gap_row("keys soon after", r["keyToDrawByGap"]["soonAfter"]),
        "",
        "| since the key before (ms) | n | waited > 2 ms | Rust -> drawn p50 / p95 / max |",
        "|---|---|---|---|",
        *[
            f"| {b['gapMs']} | {count(b['keyToDrawMs'])} | {b['waitedOver2Ms']} "
            f"| {cells(b['keyToDrawMs'], ['p50', 'p95', 'max'])} |"
            for b in r["keyToDrawByGapBins"]
        ],
        "",
        "## Key -> sound (ms)",
        "",
        "| | Rust -> callback mean / p95 / max | Rust -> DAC (planned) mean / p95 / max | n |",
        "|---|---|---|---|",
        f"| this run | {cells(r['keyToCallbackMs'], ['mean', 'p95', 'max'])} "
        f"| {cells(r['keyToDacMs'], ['mean', 'p95', 'max'])} | {count(r['keyToDacMs'])} |",
        f"| study (real keys, quantum 256) | {cells(STUDY['keyToCallbackMs'], ['mean', 'p95', 'max'])} "
        f"| {cells(STUDY['keyToDacMs'], ['mean', 'p95', 'max'])} | — |",
        "",
        "Callback -> DAC as meloet read it, min / max: "
        + cells(r.get("callbackToDacMs"), ["min", "max"])
        + " ms"
        + (
            f"; exactly one quantum: {once['count']} of {once['of']} keys"
            if once is not None
            else "; the buffer is not known, so one quantum is not looked for"
        ),
        "",
    ]
    notes = []
    if r.get("keyToFrameCallbackMs"):
        notes.append(
            "Rust -> the start of the rAF callback that drew it, p50 / p95 / max: "
            + cells(r["keyToFrameCallbackMs"], ["p50", "p95", "max"])
            + f" ms ({r['keyToFrameCallbackMs']['count']} keys; in Chromium the drawn line is the frame's begin time)"
        )
    if r["shownWithinTwoFramesPercent"] is not None:
        notes.append(
            f"shown within 2 frames (drawn + one 60 Hz frame, an estimate): "
            f"{r['shownWithinTwoFramesPercent']:.0f} %"
        )
    f = r.get("keyInFrame")
    if f:
        notes.append(
            f"keys Rust got while the page was still on a frame (they reach JS when it is done): "
            f"{f['keys']} of {f['of']}; Rust -> JS p50 / p95 of those "
            + cells(f["keyToJsInFrameMs"], ["p50", "p95"])
            + ", of the others "
            + cells(f["keyToJsOtherMs"], ["p50", "p95"])
            + " ms; place in the frame p5 / p50 / p95 "
            + cells(f["phaseMs"], ["p5", "p50", "p95"])
            + " ms after its start"
        )
        if f["locked"]:
            notes.append(
                "**the keys came at about one place of the page's frames, so Rust -> JS holds only "
                "for that place** (keys at an exact even step: each key sets where the next lands; "
                "latency.sh --jitter-ms 17 or more spreads them)"
            )
    if r["sentToRustMs"]:
        notes.append(
            "meloet-vkeys sent -> Rust received, p50 / p95 / max: "
            + cells(r["sentToRustMs"], ["p50", "p95", "max"])
            + " ms"
        )
    if not r["clockOffsetKnown"]:
        notes.append("key -> screen: no clock offset in key-to-screen.json, so nothing to compare")
    elif r.get("clockRoundTripMs") is not None:
        notes.append(
            f"clock offset from a round trip of {num(r['clockRoundTripMs'])} ms: key -> screen is good "
            f"to +-{num(r['clockRoundTripMs'] / 2 + 0.5)} ms (with the JS clock's 1 ms steps)"
        )
    if r["keysNotDrawn"]:
        notes.append(f"keys that reached JS but were not drawn before the last report: {r['keysNotDrawn']}")
    if not r["keyToDacMs"]:
        notes.append("key -> sound: no record (no stream was running?)")
    return "\n".join(out + [f"- {n}" for n in notes] + [""])


def read_json(path, what):
    try:
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError) as e:
        print(f"summarize: no {what}: {e}", file=sys.stderr)
        return None


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("dir", help="the MELOET_MEASURE_DIR of the run")
    p.add_argument("--vkeys", help="the --log file of meloet-vkeys play")
    p.add_argument("--out", help="where summary.md and summary.json go (default: DIR)")
    p.add_argument("--label", default="", help="a name for the run, shown in the title")
    p.add_argument("--measured-at", help="when the run started (default: when key-to-sound.json was written)")
    a = p.parse_args()

    sound = read_json(os.path.join(a.dir, "key-to-sound.json"), "key -> sound")
    screen = read_json(os.path.join(a.dir, "key-to-screen.json"), "key -> screen")
    vkeys = read_json(a.vkeys, "vkeys log") if a.vkeys else None
    profile = os.path.join(a.dir, "frame-profile.json")
    frames = (read_json(profile, "frame profile") or {}).get("kept") if os.path.exists(profile) else None
    measured_at = a.measured_at
    try:
        written = os.path.getmtime(os.path.join(a.dir, "key-to-sound.json"))
        measured_at = measured_at or time.strftime("%Y-%m-%d %H:%M:%S", time.localtime(written))
    except OSError:
        pass
    result = summarize(sound, screen, vkeys, a.label, measured_at, frames)

    out = a.out or a.dir
    os.makedirs(out, exist_ok=True)
    text = markdown(result)
    with open(os.path.join(out, "summary.md"), "w", encoding="utf-8") as f:
        f.write(text)
    with open(os.path.join(out, "summary.json"), "w", encoding="utf-8") as f:
        json.dump(result, f, indent=2)
        f.write("\n")
    print(text)
    return 0 if sound and screen else 1


if __name__ == "__main__":
    sys.exit(main())
