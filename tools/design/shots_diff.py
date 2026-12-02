#!/usr/bin/env python3
"""Compare two output folders of `tools/design/shoot_ui.py --dom` and print the shots that differ.

usage: python3 -I tools/design/shots_diff.py BEFORE AFTER [--png] [--lines=N]

Reads BEFORE/shots and AFTER/shots. The DOM text (<name>.html, already normalized by shoot_ui.py) must be equal;
with --png the shots (<name>.png) must also be equal pixel for pixel. Prints each shot only in one folder, each DOM
that differs with its first --lines=N (default 6) differing lines, and each PNG that differs with the box of the
change. Exits 1 when anything differs, 0 when nothing does.
"""
import difflib
import os
import sys

from PIL import Image, ImageChops


def names(folder, ext):
    shots = os.path.join(folder, "shots")
    if not os.path.isdir(shots):
        sys.exit(f"{shots} is not a folder (shoot_ui.py writes shots/ in its output folder)")
    return {n[: -len(ext)] for n in os.listdir(shots) if n.endswith(ext)}


def read(folder, name):
    with open(os.path.join(folder, "shots", name), encoding="utf-8") as f:
        return f.read().splitlines()


def main(argv):
    flags = [a for a in argv if a.startswith("--")]
    paths = [a for a in argv if not a.startswith("--")]
    unknown = [f for f in flags if f != "--png" and not f.startswith("--lines=")]
    if len(paths) != 2 or unknown:
        print(__doc__, file=sys.stderr)
        return 2
    before, after = paths
    png = "--png" in flags
    lines = int(next((f.split("=", 1)[1] for f in flags if f.startswith("--lines=")), "6"))
    differ = 0

    exts = [".html", ".png"] if png else [".html"]
    for ext in exts:
        a, b = names(before, ext), names(after, ext)
        for n in sorted(a - b):
            print(f"only in {before}: {n}{ext}")
        for n in sorted(b - a):
            print(f"only in {after}: {n}{ext}")
        differ += len(a ^ b)

    a, b = names(before, ".html"), names(after, ".html")
    for n in sorted(a & b):
        x, y = read(before, n + ".html"), read(after, n + ".html")
        if x == y:
            continue
        differ += 1
        changed = [d for d in difflib.unified_diff(x, y, lineterm="", n=0) if d[:1] in "+-" and d[:3] not in ("+++", "---")]
        print(f"DOM differs: {n} ({len(changed)} lines)")
        for d in changed[:lines]:
            print(f"    {d[:200]}")

    if png:
        a, b = names(before, ".png"), names(after, ".png")
        for n in sorted(a & b):
            with Image.open(os.path.join(before, "shots", n + ".png")) as x, Image.open(os.path.join(after, "shots", n + ".png")) as y:
                if x.size != y.size:
                    differ += 1
                    print(f"PNG differs: {n} (size {x.size} and {y.size})")
                    continue
                box = ImageChops.difference(x.convert("RGB"), y.convert("RGB")).getbbox()
            if box:
                differ += 1
                print(f"PNG differs: {n} (in the box {box})")

    total = len(names(before, ".html") | names(after, ".html"))
    print(f"{differ} differ of {total} shots" + (" (DOM and PNG)" if png else " (DOM)"))
    return 1 if differ else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
