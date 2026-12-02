#!/usr/bin/env node
// Writes ui/src/design/plex-sans-jp.css: the @font-face rules of @fontsource/ibm-plex-sans-jp 400, 500
// and 600 with the same woff2 files, order and descriptors, but far fewer unicode-range parts
// (docs/architecture.md 7, "Fewer unicode-range parts").
//
//   node tools/fonts/plex-ranges.mjs          write the CSS
//   node tools/fonts/plex-ranges.mjs --check  exit 1 when the CSS is not what the installed package gives
//
// WebKit puts the faces of one family in reverse declaration order and, for a character, takes the first
// face whose unicode-range holds it and whose font has a glyph; it fetches a face the first time it asks
// it. Every part of a unicode-range is one entry that WebKit walks for each text box it paints.
// The new ranges keep, for every character, the face that draws it, and fetch no other face for a
// character Plex has:
//   - a face holds every character it draws today;
//   - a face never holds a character it has a glyph for but does not draw;
//   - a face never holds a character drawn by a face asked after it (it would be fetched for it);
//   - outside the CJK areas ("zones"), every face holds exactly what it declares today.
// Inside the zones a face may also hold characters drawn by faces asked before it and characters no face
// has, which lets its parts join.
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { brotliDecompressSync } from "node:zlib";

const here = dirname(fileURLToPath(import.meta.url));
export const ROOT = join(here, "..", "..");
export const PACKAGE_DIR = join(ROOT, "ui", "node_modules", "@fontsource", "ibm-plex-sans-jp");
export const CSS_PATH = join(ROOT, "ui", "src", "design", "plex-sans-jp.css");
/** The url() prefix as seen from CSS_PATH. */
const URL_PREFIX = "../../node_modules/@fontsource/ibm-plex-sans-jp/files/";
export const WEIGHTS = [400, 500, 600];

/** Where a face may hold more than it declares. Everything else keeps the declared ranges. */
export const ZONES = [
  [0x2e80, 0x2fdf], // CJK radicals, Kangxi radicals
  [0x3000, 0x312f], // CJK symbols and punctuation, kana, bopomofo
  [0x3190, 0x9fff], // kanbun .. CJK unified ideographs
  [0xf900, 0xfaff], // CJK compatibility ideographs
  [0xfe30, 0xfe4f], // CJK compatibility forms
  [0xff00, 0xffef], // halfwidth and fullwidth forms
  [0x20000, 0x3ffff], // CJK extensions B and later
];

export function inZone(c) {
  return ZONES.some(([a, b]) => a <= c && c <= b);
}

/** Every point of [lo, hi] in one zone. */
function allInZone(lo, hi) {
  return ZONES.some(([a, b]) => a <= lo && hi <= b);
}

/** The @font-face rules of a fontsource CSS file, in order. */
export function parseFaces(css) {
  const faces = [];
  for (const m of css.matchAll(/(?:\/\*\s*([^*]*?)\s*\*\/\s*)?@font-face\s*\{([^}]*)\}/g)) {
    const body = m[2];
    const prop = (name) => new RegExp(`${name}:\\s*([^;]+);`).exec(body)?.[1].trim();
    const file = /url\((?:[^)]*\/)?([^/)]+\.woff2)\)/.exec(body)?.[1];
    if (!file) throw new Error(`no woff2 in: ${body}`);
    const ranges = (prop("unicode-range") ?? "").split(",").map((part) => {
      const [a, b] = part.trim().replace(/^U\+/i, "").split("-");
      return [parseInt(a, 16), parseInt(b ?? a, 16)];
    });
    faces.push({
      comment: m[1] ?? "",
      family: prop("font-family"),
      style: prop("font-style"),
      display: prop("font-display"),
      weight: prop("font-weight"),
      file,
      ranges,
    });
  }
  return faces;
}

const WOFF2_TAGS = [
  "cmap", "head", "hhea", "hmtx", "maxp", "name", "OS/2", "post", "cvt ", "fpgm", "glyf", "loca", "prep", "CFF ",
  "VORG", "EBDT", "EBLC", "gasp", "hdmx", "kern", "LTSH", "PCLT", "VDMX", "vhea", "vmtx", "BASE", "GDEF", "GPOS",
  "GSUB", "EBSC", "JSTF", "MATH", "CBDT", "CBLC", "COLR", "CPAL", "SVG ", "sbix", "acnt", "avar", "bdat", "bloc",
  "bsln", "cvar", "fdsc", "feat", "fmtx", "fvar", "gvar", "hsty", "just", "lcar", "mort", "morx", "opbd", "prop",
  "trak", "Zapf", "Silf", "Glat", "Gloc", "Feat", "Sill",
];

/** The code points a woff2 font maps to a glyph other than 0 (its best Unicode cmap subtable). */
export function cmapOf(bytes) {
  const v = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  if (v.getUint32(0) !== 0x774f4632) throw new Error("not woff2");
  const numTables = v.getUint16(12);
  const compressedSize = v.getUint32(20);
  let p = 48;
  const base128 = () => {
    let value = 0;
    for (let i = 0; i < 5; i++) {
      const b = v.getUint8(p++);
      value = value * 128 + (b & 0x7f);
      if (!(b & 0x80)) return value;
    }
    throw new Error("bad UIntBase128");
  };
  let offset = 0;
  let cmap = null;
  for (let i = 0; i < numTables; i++) {
    const flags = v.getUint8(p++);
    let tag = WOFF2_TAGS[flags & 0x3f];
    if ((flags & 0x3f) === 0x3f) {
      tag = String.fromCharCode(v.getUint8(p), v.getUint8(p + 1), v.getUint8(p + 2), v.getUint8(p + 3));
      p += 4;
    }
    const version = flags >> 6;
    const origLength = base128();
    const transformed = tag === "glyf" || tag === "loca" ? version === 0 : version !== 0;
    const length = transformed ? base128() : origLength;
    if (tag === "cmap") cmap = { offset, length };
    offset += length;
  }
  if (!cmap) throw new Error("no cmap");
  const data = brotliDecompressSync(bytes.subarray(p, p + compressedSize));
  const t = new DataView(data.buffer, data.byteOffset + cmap.offset, cmap.length);
  const subtables = new Map();
  for (let i = 0; i < t.getUint16(2); i++) {
    const r = 4 + i * 8;
    subtables.set(`${t.getUint16(r)},${t.getUint16(r + 2)}`, t.getUint32(r + 4));
  }
  const best = ["3,10", "0,6", "0,4", "3,1", "0,3", "0,2", "0,1", "0,0"].find((k) => subtables.has(k));
  if (!best) throw new Error("no Unicode cmap");
  const s = subtables.get(best);
  const points = new Set();
  const format = t.getUint16(s);
  if (format === 4) {
    const segCount = t.getUint16(s + 6) / 2;
    const ends = s + 14;
    const starts = ends + segCount * 2 + 2;
    const deltas = starts + segCount * 2;
    const rangeOffsets = deltas + segCount * 2;
    for (let i = 0; i < segCount; i++) {
      const start = t.getUint16(starts + i * 2);
      const end = t.getUint16(ends + i * 2);
      const delta = t.getInt16(deltas + i * 2);
      const ro = t.getUint16(rangeOffsets + i * 2);
      for (let c = start; c <= end && c !== 0xffff; c++) {
        let glyph;
        if (ro === 0) glyph = (c + delta) & 0xffff;
        else {
          const g = t.getUint16(rangeOffsets + i * 2 + ro + (c - start) * 2);
          glyph = g === 0 ? 0 : (g + delta) & 0xffff;
        }
        if (glyph !== 0) points.add(c);
      }
    }
  } else if (format === 12) {
    const groups = t.getUint32(s + 12);
    for (let i = 0; i < groups; i++) {
      const g = s + 16 + i * 12;
      const start = t.getUint32(g);
      const end = t.getUint32(g + 4);
      const glyph = t.getUint32(g + 8);
      for (let c = start; c <= end; c++) if (glyph + (c - start) !== 0) points.add(c);
    }
  } else throw new Error(`cmap format ${format}`);
  return points;
}

/** The face WebKit takes for each code point it can take one for: Map code point -> index in faces. */
export function drawnBy(faces, cmaps) {
  const owner = new Map();
  for (let i = faces.length - 1; i >= 0; i--) {
    for (const [a, b] of faces[i].ranges) {
      for (let c = a; c <= b; c++) if (!owner.has(c) && cmaps[i].has(c)) owner.set(c, i);
    }
  }
  return owner;
}

/** New ranges for the faces of one weight (declaration order), by the rules at the top. */
export function plan(faces, cmaps) {
  const owner = drawnBy(faces, cmaps);
  const declared = faces.map((f) => {
    const s = new Set();
    for (const [a, b] of f.ranges) for (let c = a; c <= b; c++) s.add(c);
    return s;
  });
  const points = new Set();
  for (const s of declared) for (const c of s) points.add(c);
  for (const s of cmaps) for (const c of s) points.add(c);
  const sorted = [...points].sort((a, b) => a - b);
  // WebKit asks the faces declared later first: a later index is asked earlier.
  return faces.map((_, i) => {
    const must = (c) => owner.get(c) === i || (!inZone(c) && declared[i].has(c));
    const forbidden = (c) => {
      if (!inZone(c)) return !declared[i].has(c);
      const o = owner.get(c);
      return (o !== undefined && o < i) || (o !== i && cmaps[i].has(c));
    };
    const runs = [];
    let run = null;
    let blocked = false;
    let prev = -1;
    for (const c of sorted) {
      // Points between two listed points are in no face: outside the zones nobody may hold them.
      if (c - prev > 1 && !allInZone(prev + 1, c - 1)) blocked = true;
      if (must(c)) {
        if (run && !blocked) run[1] = c;
        else runs.push((run = [c, c]));
        blocked = false;
      } else if (forbidden(c)) blocked = true;
      prev = c;
    }
    return runs;
  });
}

const hex = (c) => c.toString(16).toUpperCase().padStart(4, "0");

/** The CSS for the planned faces of every weight, in the order fontsource declares them. */
export function render(weights) {
  const out = [
    "/* Generated by tools/fonts/plex-ranges.mjs from @fontsource/ibm-plex-sans-jp. Do not edit. */",
    "/* The same woff2 files, order and descriptors as the package's CSS, with fewer unicode-range parts. */",
  ];
  for (const { faces, ranges } of weights) {
    faces.forEach((f, i) => {
      const r = ranges[i].map(([a, b]) => (a === b ? `U+${hex(a)}` : `U+${hex(a)}-${hex(b)}`)).join(",");
      out.push(
        `/* ${f.comment} */`,
        "@font-face {",
        `  font-family: ${f.family};`,
        `  font-style: ${f.style};`,
        `  font-display: ${f.display};`,
        `  font-weight: ${f.weight};`,
        `  src: url(${URL_PREFIX}${f.file}) format('woff2');`,
        `  unicode-range: ${r};`,
        "}",
      );
    });
  }
  return out.join("\n") + "\n";
}

/** Reads the installed package: per weight, its faces and the cmap of each face's woff2. */
export function readPackage(dir = PACKAGE_DIR) {
  return WEIGHTS.map((weight) => {
    const faces = parseFaces(readFileSync(join(dir, `${weight}.css`), "utf8"));
    const cmaps = faces.map((f) => cmapOf(readFileSync(join(dir, "files", f.file))));
    return { weight, faces, cmaps };
  });
}

export function generate(dir = PACKAGE_DIR) {
  return render(readPackage(dir).map(({ faces, cmaps }) => ({ faces, ranges: plan(faces, cmaps) })));
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const css = generate();
  if (process.argv.includes("--check")) {
    const same = readFileSync(CSS_PATH, "utf8") === css;
    console.log(same ? "OK  plex-sans-jp.css" : "NG  plex-sans-jp.css differs: run node tools/fonts/plex-ranges.mjs");
    process.exit(same ? 0 : 1);
  }
  writeFileSync(CSS_PATH, css);
  console.log(`wrote ${CSS_PATH}`);
}
