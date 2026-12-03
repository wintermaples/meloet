// @vitest-environment node
// IBM Plex Sans JP comes from our own @font-face rules (src/design/plex-sans-jp.css, written by
// tools/fonts/plex-ranges.mjs): the woff2 files of @fontsource as they are, with far fewer unicode-range parts,
// because WebKit walks every part for each text box it paints (docs/architecture.md 7).
// WebKit's rule, checked here on the package's CSS and on ours: the faces of a weight are asked in reverse
// declaration order; for a character, a face is asked (and fetched) when its unicode-range holds it, and the
// first asked face whose font has a glyph draws it.
import { describe, expect, it } from "vitest";

type Range = [number, number];
interface Face {
  comment: string;
  family: string;
  style: string;
  display: string;
  weight: string;
  file: string;
  ranges: Range[];
}
interface PlexRanges {
  CSS_PATH: string;
  inZone(c: number): boolean;
  parseFaces(css: string): Face[];
  readPackage(): { weight: number; faces: Face[]; cmaps: Set<number>[] }[];
  generate(): string;
}

const lib = (await import(/* @vite-ignore */ new URL("../../../tools/fonts/plex-ranges.mjs", import.meta.url).href)) as PlexRanges;
const fs = (globalThis as unknown as { process: { getBuiltinModule(id: "node:fs"): { readFileSync(p: string, e: "utf8"): string } } }).process.getBuiltinModule("node:fs");
const css = fs.readFileSync(lib.CSS_PATH, "utf8");
const ours = lib.parseFaces(css);
const pkg = lib.readPackage();

const held = (faces: Face[]) =>
  faces.map((f) => {
    const s = new Set<number>();
    for (const [a, b] of f.ranges) for (let c = a; c <= b; c++) s.add(c);
    return s;
  });

/** The faces WebKit asks for c (declaration indexes), up to the one that draws it. */
function asked(c: number, holds: Set<number>[], cmaps: Set<number>[]): number[] {
  const out: number[] = [];
  for (let i = holds.length - 1; i >= 0; i--) {
    if (!holds[i].has(c)) continue;
    out.push(i);
    if (cmaps[i].has(c)) break;
  }
  return out;
}

describe("IBM Plex Sans JP @font-face rules", () => {
  it("are what tools/fonts/plex-ranges.mjs makes from the installed @fontsource (run it after updating the package)", () => {
    expect(css === lib.generate()).toBe(true);
  });

  it("have the package's faces, files, order and descriptors for 400, 500 and 600", () => {
    expect(pkg.map((w) => w.weight)).toEqual([400, 500, 600]);
    const theirs = pkg.flatMap((w) => w.faces);
    expect(ours.length).toBe(theirs.length);
    const strip = ({ ranges: _, ...f }: Face) => f;
    expect(ours.map(strip)).toEqual(theirs.map(strip));
  });

  it("make every character drawn by the same file; in the CJK areas no face is fetched before it, elsewhere the same faces", () => {
    let start = 0;
    for (const { faces, cmaps } of pkg) {
      const mine = ours.slice(start, start + faces.length);
      start += faces.length;
      const before = held(faces);
      const after = held(mine);
      const listed = new Set<number>();
      for (const s of [...before, ...cmaps]) for (const c of s) listed.add(c);
      let drawn = 0;
      for (const c of listed) {
        const was = asked(c, before, cmaps);
        const now = asked(c, after, cmaps);
        const drawer = (a: number[]) => (a.length && cmaps[a[a.length - 1]].has(c) ? a[a.length - 1] : -1);
        expect(drawer(now), `U+${c.toString(16)}`).toBe(drawer(was));
        if (drawer(was) >= 0) drawn++;
        if (!lib.inZone(c)) expect(now, `U+${c.toString(16)}`).toEqual(was);
        else if (drawer(was) >= 0) expect(now, `U+${c.toString(16)}`).toEqual([drawer(was)]);
      }
      expect(drawn).toBeGreaterThan(8000);
    }
  });

  it("hold nothing new outside the CJK areas", () => {
    let start = 0;
    for (const { faces } of pkg) {
      const before = held(faces);
      ours.slice(start, start + faces.length).forEach((f, i) => {
        for (const [a, b] of f.ranges) {
          for (let c = a; c <= b; c++) if (!lib.inZone(c) && !before[i].has(c)) throw new Error(`${f.file} holds U+${c.toString(16)}`);
        }
      });
      start += faces.length;
    }
  });

  it("have far fewer unicode-range parts than the package", () => {
    const parts = (faces: Face[]) => faces.reduce((n, f) => n + f.ranges.length, 0);
    const theirs = pkg.reduce((n, w) => n + parts(w.faces), 0);
    expect(theirs).toBe(3 * 8440);
    expect(parts(ours)).toBeLessThan(theirs * 0.4);
  });
});
