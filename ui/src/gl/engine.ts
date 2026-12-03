import type { Event, Telemetry } from "../bridge";
import { SPECTRUM_BANDS } from "../bridge/telemetry";
import type { ThemeId } from "../design/themes";
import { SCALES, type Scale } from "../design/tokens";
import { Batch } from "./batch";
import { colorTheme, setColorTheme } from "./color";
import { REGIONS, SHOWN_WITH, fault, regionHz, type RegionName } from "./budget";
import { OVERVIEW } from "./dims";
import { HeldKeys } from "./keyboard";
import { paintEq } from "./eqPaint";
import { micDbToLength } from "./level";
import { Levels, MASTER_CHANNEL, trackChannel } from "./levels";
import {
  blackKeyPx,
  clipMarkPx,
  paintArrangeGrid,
  paintGridLines,
  paintKeyboard,
  paintLoudness,
  paintMeter,
  paintOverview,
  paintRects,
  paintSpectrum,
  paintVelocity,
  type Box,
} from "./paint";
import { giveBack, makeSpare, takeCanvas, type GlCanvas } from "./pool";
import type { FrameProfile, FrameRecord, MadeRecord } from "./profile";
import { regionOf, runFrameCallbacks, watchFrames, watchSlots, type GlSlot, type MeterSource } from "./slot";

export interface EngineStats {
  /** Animation frames that ran. */
  frames: number;
  /** Canvases drawn (a frame may draw several, or none). */
  draws: number;
}

interface Slot {
  node: HTMLElement;
  slot: GlSlot;
  region: Region | null;
  /** The box in device pixels of the window, measured when its region is drawn. */
  x0: number;
  y0: number;
  x1: number;
  y1: number;
  /**
   * The nearest box around the slot marked `data-gl-clip` (inside the region box), or null: a box that scrolls its
   * content. The slot is drawn only where that box shows it, and the canvas covers only that part.
   */
  clip: HTMLElement | null;
  /** The part of the box that shows (the box cut to `clip`). */
  vx0: number;
  vy0: number;
  vx1: number;
  vy1: number;
  /** A meter: the page shows its box (`seenBy`). Always true where the page cannot tell. */
  seen: boolean;
  /** Frames in a row this meter was left out as skipped while `seen`. */
  waits: number;
}

/**
 * A region with more meters than this (those of 128 tracks and the strips beside them) measures and draws only the
 * meters the page shows: with 1024 tracks, measuring every meter box would take a large part of each frame.
 */
export const MANY_METERS = 160;

/** The one canvas of a region box, covering the part of the box (and the window) that its slots cover. */
interface Region {
  host: HTMLElement;
  name: RegionName;
  gl: GlCanvas;
  /** In page order: later slots draw over earlier ones. */
  slots: Slot[];
  /** The canvas in device pixels of the window. */
  x0: number;
  y0: number;
  width: number;
  height: number;
  /** Measure, place and build the rectangles again; draw if they differ from the ones shown. */
  dirty: boolean;
  /** The canvas lost its picture: draw even when the rectangles are the same. */
  mustDraw: boolean;
  drawn: Batch;
  /** The profile's record of the context made for this region, until its first draw. */
  made: MadeRecord | null;
  /** When the canvas was last looked at for drawing (performance.now()), for a region drawn below 60 Hz. */
  lastMs: number;
  /** Something moved or changed size, not only the levels: drawn now even below 60 Hz. */
  urgent: boolean;
  /**
   * The parts of a region shown below 60 Hz, left to right; empty when the WebGL canvas itself is in the page.
   * Each frame shows one part, in turn, so the page repaints a part's rectangle and not the whole region's.
   */
  tiles: Tile[];
  /** The tile whose turn is next. */
  turn: number;
  /** This frame draws every tile (see `urgent`, `mustDraw`). */
  whole: boolean;
  /** The canvas has the top and bottom it shares with another region (`alignY` of a slot), not its own. */
  aligned: boolean;
  /** Where the host's content starts in the window (CSS px, with its scroll), read while measuring: placing writes only. */
  originX: number;
  originY: number;
  /** Tiles: where the runs start and how wide they are all together, in the host's content (device pixels); width 0 for none yet. */
  runsAt: number;
  runsWidth: number;
  /** When its host last scrolled (performance.now()). */
  scrolledMs: number;
}

/**
 * A canvas in the page that shows a copy of what the region's WebGL canvas drew for some of its slots.
 * It has no WebGL context of its own (budget.ts counts those), only a place to put the copy.
 */
interface Tile {
  canvas: HTMLCanvasElement;
  out: ImageBitmapRenderingContext;
  slots: Slot[];
  /** In device pixels of the window. */
  x0: number;
  y0: number;
  width: number;
  height: number;
  drawn: Batch;
  mustDraw: boolean;
  /** Goes up with each copy asked for; a copy that comes after a newer one was asked for is dropped. */
  asked: number;
  /** Where it is in the host's content (device pixels): the canvas moves with the content when the host scrolls. */
  cx: number;
  cy: number;
  /** Its box in the content changed this frame: the canvas was moved, so its picture is drawn in the same frame. */
  moved: boolean;
}

/**
 * Draws every slot into its region's canvas. Presenting a canvas costs the page's main thread time
 * that grows with its area, plus a fixed part per canvas, and keys wait behind it; so one canvas
 * serves a whole region (one fixed part), it covers only where the region's slots are (small area),
 * and it is drawn only when its rectangles differ from the ones it shows.
 */
export class Engine {
  readonly stats: EngineStats = { frames: 0, draws: 0 };
  /** Called at the end of every frame that ran, with the frame's timestamp. */
  onFrame: ((ts: number) => void) | null = null;
  /** Development only: where each frame's time goes (profile.ts). */
  profile: FrameProfile | null = null;
  /**
   * The frame that opens the first regions (start-up) makes one context more, kept for the first band opened later: making
   * one stops the page for 50 to 200 ms, and the frame that opens the mixer was that much longer. Not when the mixer is
   * open at start-up. Surface sets it; tests count the contexts without it.
   */
  spareAtStart = false;

  private readonly slots = new Map<HTMLElement, Slot>();
  private readonly regions = new Map<HTMLElement, Region>();
  /** Slots that have not found their region yet (the region's mark may come after the slot's). */
  private readonly pending = new Set<Slot>();
  /** Region boxes that have not got their canvas yet. */
  private readonly pendingRegions = new Map<HTMLElement, RegionName>();
  private readonly held = new HeldKeys();
  private readonly levels = new Levels();
  private velocity = 0;
  /** The telemetry's last bands. */
  private readonly spectrum = new Uint8Array(SPECTRUM_BANDS);
  /** The reference's last bands; null while its toggle is off. */
  private referenceSpectrum: Uint8Array | null = null;
  /** The telemetry's last short-term loudness. */
  private lufsShort: number | null = null;
  /** The telemetry's last bands of the sound behind the drawn EQ; null while there are none. */
  private eqSpectrum: Uint8Array | null = null;
  private scale: Scale = 100;
  private theme: ThemeId = colorTheme();
  private trackNumbers: readonly number[] = [];
  private next = new Batch();
  private frameId = 0;
  private clipTimer = 0;
  private readonly again = () => {
    for (const r of this.regions.values()) r.dirty = r.urgent = true;
    this.invalidate();
  };
  private readonly sizes = new ResizeObserver(this.again);
  /** The boxes that scrolled since the last frame. */
  private readonly scrollers = new Set<EventTarget>();
  /**
   * A scroll moves only what is inside the box that scrolled: the regions in it, or around it (their slots in it). The tiles
   * of a region whose own box scrolled move with its content, so they are drawn again only where they change (`place`).
   */
  private readonly scrolledBy = (e: globalThis.Event) => {
    const box = e.target instanceof Node && e.target !== document ? e.target : null;
    if (e.target) this.scrollers.add(e.target);
    for (const r of this.regions.values()) {
      if (box && !box.contains(r.host) && !r.host.contains(box)) continue;
      r.dirty = true;
      if (r.tiles.length === 0 || r.host !== box) r.urgent = true;
    }
    this.invalidate();
  };
  private readonly stop: (() => void)[] = [];
  /** The boxes of the `data-gl-clip` elements, measured once a frame. */
  private readonly clips = new Map<HTMLElement, DOMRect>();
  private readonly isDown = (note: number) => this.held.isDown(note);
  private readonly box: Box = { x0: 0, y0: 0, x1: 0, y1: 0 };
  /** The page gives no place to put a copy of a canvas: regions below 60 Hz are drawn whole, less often. */
  private noTiles = false;
  /** Tells which meters show (inside every box that scrolls them, and not in skipped content). */
  private readonly seenBy =
    typeof IntersectionObserver === "undefined"
      ? null
      : new IntersectionObserver((entries) => {
          const changed = new Set<Region>();
          for (const e of entries) {
            const s = this.slots.get(e.target as HTMLElement);
            if (!s) continue;
            const was = s.seen;
            s.seen = e.isIntersecting;
            s.waits = 0;
            // A meter left out while its strip was skipped (`skipped`) is measured once it shows.
            if (s.region && (was !== s.seen || (s.seen && s.vx1 <= s.vx0))) changed.add(s.region);
          }
          for (const r of changed) r.dirty = r.urgent = true;
          if (changed.size > 0) this.invalidate();
        });

  constructor() {
    const scrolled = { capture: true, passive: true } as const;
    addEventListener("resize", this.again);
    // A scroll moves slots without changing any size.
    document.addEventListener("scroll", this.scrolledBy, scrolled);
    this.stop.push(
      () => removeEventListener("resize", this.again),
      () => document.removeEventListener("scroll", this.scrolledBy, scrolled),
      watchFrames(() => this.invalidate()),
      watchSlots({
        attach: (node, slot) => this.attach(node, slot),
        update: (node, slot) => {
          const s = this.slots.get(node);
          if (!s) return;
          if (slot.kind === "meter") this.seenBy?.observe(node);
          const stamped = slot.kind === "cover" && s.slot.kind === "cover" && slot.stamp !== s.slot.stamp;
          s.slot = slot;
          if (s.region) s.region.dirty = s.region.urgent = true;
          if (s.region && stamped) s.region.mustDraw = true;
          this.invalidate();
        },
        detach: (node) => this.detach(node),
        region: (node, name) => {
          this.pendingRegions.set(node, name);
          this.invalidate();
        },
        regionGone: (node) => {
          this.pendingRegions.delete(node);
          const r = this.regions.get(node);
          if (r) this.close(r);
        },
      }),
    );
  }

  destroy(): void {
    for (const stop of this.stop) stop();
    for (const node of [...this.slots.keys()]) this.detach(node);
    this.seenBy?.disconnect();
    for (const r of [...this.regions.values()]) this.close(r);
    this.pendingRegions.clear();
    this.sizes.disconnect();
    cancelAnimationFrame(this.frameId);
    clearTimeout(this.clipTimer);
  }

  private attach(node: HTMLElement, slot: GlSlot): void {
    const s: Slot = { node, slot, region: null, x0: 0, y0: 0, x1: 0, y1: 0, clip: null, vx0: 0, vy0: 0, vx1: 0, vy1: 0, seen: true, waits: 0 };
    this.slots.set(node, s);
    this.pending.add(s);
    this.sizes.observe(node);
    if (slot.kind === "meter") this.seenBy?.observe(node);
    this.invalidate();
  }

  private detach(node: HTMLElement): void {
    const s = this.slots.get(node);
    if (!s) return;
    this.slots.delete(node);
    this.pending.delete(s);
    if (!this.regions.has(node)) this.sizes.unobserve(node);
    this.seenBy?.unobserve(node);
    const r = s.region;
    if (!r) return;
    r.slots.splice(r.slots.indexOf(s), 1);
    r.dirty = r.urgent = true;
    this.invalidate();
  }

  /** The region box went away: its canvas goes back to the pool. */
  private close(r: Region): void {
    this.regions.delete(r.host);
    if (!this.slots.has(r.host)) this.sizes.unobserve(r.host);
    this.split(r, 1);
    giveBack(r.gl);
    for (const s of r.slots) {
      s.region = null;
      this.pending.add(s);
    }
    // The canvases it shared a top and bottom with are placed again without it.
    if (r.aligned) {
      for (const o of this.regions.values()) if (o.aligned) o.dirty = true;
      this.invalidate();
    }
  }

  /** Opens each new region box (taking a canvas), then puts each new slot into its region. */
  private resolve(): void {
    let opened = false;
    for (const [host, name] of this.pendingRegions) {
      this.pendingRegions.delete(host);
      if (!this.regions.has(host)) opened = this.open(host, name) !== null || opened;
    }
    if (opened && this.spareAtStart) {
      this.spareAtStart = false;
      if (![...this.regions.values()].some((r) => r.name === "mixerMeters")) makeSpare(false);
    }
    for (const s of this.pending) {
      this.pending.delete(s);
      const found = regionOf(s.node);
      if (!found) {
        fault(`gl: a "${s.slot.kind}" slot is not inside any glRegion box`);
        continue;
      }
      const r = this.regions.get(found.host) ?? this.open(found.host, found.name);
      if (!r) continue;
      r.slots.splice(placeOf(r.slots, s.node), 0, s);
      s.region = r;
      const clip = s.node.closest<HTMLElement>("[data-gl-clip]");
      s.clip = clip && found.host.contains(clip) && clip !== found.host ? clip : null;
      r.dirty = r.urgent = true;
    }
  }

  private open(host: HTMLElement, name: RegionName): Region | null {
    const gl = takeCanvas(REGIONS[name].opaque, name);
    if (!gl) return null;
    const r: Region = { host, name, gl, slots: [], x0: 0, y0: 0, width: 0, height: 0, dirty: true, mustDraw: true, drawn: new Batch(), made: null, lastMs: -Infinity, urgent: true, tiles: [], turn: 0, whole: true, aligned: false, originX: 0, originY: 0, runsAt: 0, runsWidth: 0, scrolledMs: -Infinity };
    if (gl.fresh && this.profile) {
      const m = gl.renderer.madeMs;
      r.made = { region: name, contextMs: m.context, programMs: m.program, firstDrawMs: null };
      this.profile.made(r.made);
    }
    gl.fresh = false;
    gl.onRestored = () => {
      r.mustDraw = true;
      r.dirty = r.urgent = true;
      this.invalidate();
    };
    // The canvas is placed against the region's own box.
    if (getComputedStyle(host).position === "static") host.style.position = "relative";
    host.appendChild(gl.canvas);
    this.regions.set(host, r);
    this.sizes.observe(host);
    return r;
  }

  invalidate(): void {
    if (this.frameId === 0) this.frameId = requestAnimationFrame(this.frame);
  }

  private touch(kind: GlSlot["kind"] | null): void {
    for (const s of this.slots.values()) {
      if (!s.region) continue;
      const slot = s.slot;
      if (kind === null || slot.kind === kind || (kind === "keyboard" && slot.kind === "paint" && slot.keys)) s.region.dirty = true;
    }
    this.invalidate();
  }

  /** The app's scale (100 or 125). */
  setScale(scale: number): void {
    this.scale = (SCALES as readonly number[]).includes(scale) ? (scale as Scale) : 100;
    this.touch(null);
  }

  /** The colors to paint with. A new theme draws every region once again, with the contexts it has. */
  setTheme(id: ThemeId): void {
    if (id === this.theme) return;
    this.theme = id;
    setColorTheme(id);
    for (const r of this.regions.values()) {
      r.dirty = r.urgent = r.mustDraw = true;
      for (const tile of r.tiles) tile.mustDraw = true;
    }
    this.invalidate();
  }

  /** Track numbers in the order of the song, which is the order of the telemetry's track levels. */
  setTracks(numbers: readonly number[]): void {
    this.trackNumbers = numbers;
    this.touch("meter");
  }

  onTelemetry(t: Telemetry): void {
    if (this.held.onTelemetry(t.keys, t.sentUs)) this.touch("keyboard");
    if (t.lastVelocity !== 0 && t.lastVelocity !== this.velocity) {
      this.velocity = t.lastVelocity;
      this.touch("velocity");
    }
    this.levels.onTelemetry(t, performance.now());
    this.touch("meter");
    let changed = false;
    for (let i = 0; i < SPECTRUM_BANDS; i++) {
      const band = t.spectrum[i] ?? 0;
      if (band === this.spectrum[i]) continue;
      this.spectrum[i] = band;
      changed = true;
    }
    const reference = t.referenceSpectrum ?? null;
    if (reference === null) {
      changed ||= this.referenceSpectrum !== null;
      this.referenceSpectrum = null;
    } else {
      const kept = (this.referenceSpectrum ??= new Uint8Array(SPECTRUM_BANDS));
      for (let i = 0; i < SPECTRUM_BANDS; i++) {
        const band = reference[i] ?? 0;
        if (band === kept[i]) continue;
        kept[i] = band;
        changed = true;
      }
    }
    if (changed) this.touch("spectrum");
    const eq = t.eqSpectrum ?? null;
    if (eq === null ? this.eqSpectrum !== null : !this.eqSpectrum || eq.some((band, i) => band !== this.eqSpectrum![i])) {
      this.eqSpectrum = eq;
      this.touch("eq");
    }
    if (t.lufsShort !== this.lufsShort) {
      this.lufsShort = t.lufsShort;
      this.touch("loudness");
    }
  }

  onEvent(e: Event): void {
    if (e.type !== "note") return;
    if (this.held.onEvent(e.note, e.on, e.tUs)) this.touch("keyboard");
    if (e.on && e.velocity !== this.velocity) {
      this.velocity = e.velocity;
      this.touch("velocity");
    }
    this.invalidate();
  }

  private readonly frame = (ts: number): void => {
    this.frameId = 0;
    this.stats.frames += 1;
    const now = performance.now();
    const falling = this.levels.advance(now);
    const dpr = window.devicePixelRatio || 1;
    const p = this.profile?.begin() ?? null;
    const moving = runFrameCallbacks();
    const t = p ? performance.now() : 0;
    if (p) p.callbacksMs = t - p.atMs;
    this.resolve();

    // All the measuring first, then all the writing, so the page is laid out once.
    const due = new Map<Region, DOMRect>();
    /**
     * Regions with a meter left out as skipped while the page says it shows: a box just made or moved is skipped until the
     * page has looked at it, and nothing else may tell when that is. Measured again in the next frames, a few times.
     */
    const unsure = new Set<Region>();
    const take = (r: Region) => {
      r.lastMs = now;
      r.whole = r.urgent || r.mustDraw;
      r.urgent = false;
      r.dirty = false;
      const box = r.host.getBoundingClientRect();
      r.originX = box.left + r.host.clientLeft - r.host.scrollLeft;
      r.originY = box.top + r.host.clientTop - r.host.scrollTop;
      due.set(r, box);
      this.clips.clear();
      const shownOnly = this.seenBy !== null && meterCount(r) > MANY_METERS;
      for (const s of r.slots) {
        const kind = s.slot.kind;
        // A paint slot in skipped content (`coverIf` in a box out of view) is left out as a meter is; the observer watches the meter beside it.
        if ((kind === "meter" && shownOnly && !s.seen) || ((kind === "meter" || kind === "paint") && skipped(s.node))) {
          s.vx1 = s.vx0;
          s.vy1 = s.vy0;
          if (kind === "meter" && s.seen && ++s.waits <= WAITS) unsure.add(r);
        } else {
          s.waits = 0;
          measure(s, dpr, this.clips);
        }
      }
    };
    let held = false;
    for (const r of this.regions.values()) {
      if (!r.dirty) continue;
      const hz = regionHz(r.name);
      const parts = hz < 60 && this.canCopy() ? Math.round(60 / hz) : 1;
      if (parts !== Math.max(1, r.tiles.length)) this.split(r, parts);
      // Without tiles, a region drawn below 60 Hz waits for its turn; a frame between two of 60 Hz comes a few ms early or late.
      if (r.tiles.length === 0 && hz < 60 && !r.mustDraw && !r.urgent && now - r.lastMs < 1000 / hz - SLACK_MS) {
        held = true;
        continue;
      }
      take(r);
    }
    // Canvases that share their top and bottom are placed in the same frame: when one is, so are the others.
    const groups = due.size > 0 ? this.alignedGroups() : [];
    for (const g of groups) if (g.some((m) => due.has(m.r))) for (const m of g) if (!due.has(m.r)) take(m.r);
    // A canvas that was stretched to another's top and bottom goes back to its own when the other has let go.
    if (due.size > 0) {
      let left = false;
      for (const r of this.regions.values()) {
        if (!r.aligned || groups.some((g) => g.some((m) => m.r === r))) continue;
        r.aligned = false;
        left = true;
        if (!due.has(r)) take(r);
      }
      // The group it left shares another top and bottom now.
      if (left) for (const g of groups) for (const m of g) if (!due.has(m.r)) take(m.r);
    }
    for (const [r, host] of due) this.extent(r, host, dpr);
    for (const g of groups) if (g.every((m) => due.has(m.r))) alignY(g, due, dpr);
    for (const [r] of due) this.place(r, now, dpr);
    if (p) p.measureMs = performance.now() - t;
    const shown = new Set<RegionName>();
    for (const [r] of due) if (r.tiles.length > 0 ? this.drawTiles(r, now, dpr, p) : this.draw(r, now, dpr, p)) shown.add(r.name);
    // A region whose box, or a box inside it, scrolled is painted whole by the page anyway: its partner would only make the
    // page paint the rectangle around both (most of the window) every frame of the scroll.
    const scrolled = new Set<RegionName>();
    for (const [r] of due) {
      for (const box of this.scrollers) {
        if (box instanceof Node && r.host.contains(box)) {
          scrolled.add(r.name);
          break;
        }
      }
    }
    this.scrollers.clear();
    for (const name of shown) {
      const partner = SHOWN_WITH[name];
      if (!partner || shown.has(partner) || scrolled.has(name)) continue;
      for (const r of this.regions.values()) {
        if (r.name !== partner) continue;
        r.mustDraw = true;
        if (this.draw(r, now, dpr, p)) shown.add(partner);
      }
    }

    this.onFrame?.(ts);
    if (falling) this.touch("meter");
    for (const r of unsure) r.dirty = true;
    if (moving || held || unsure.size > 0) this.invalidate();
    clearTimeout(this.clipTimer);
    const clipEnd = this.levels.nextClipEnd(now);
    if (clipEnd !== null) this.clipTimer = window.setTimeout(() => this.touch("meter"), clipEnd - now + 1);
  };

  /**
   * Each region named by a slot's `alignY`, with every region that has such a slot: one group shares one top and bottom.
   * Regions shown as tiles are left out.
   */
  private alignedGroups(): AlignGroup[] {
    const groups = new Map<Region, AlignGroup>();
    for (const r of this.regions.values()) {
      if (r.tiles.length > 0) continue;
      let name: RegionName | undefined;
      let above = false;
      for (const s of r.slots) {
        if ((s.slot.kind === "rects" || s.slot.kind === "eq") && s.slot.alignY) {
          name = s.slot.alignY;
          above = s.slot.kind === "eq";
        }
      }
      if (!name || name === r.name) continue;
      for (const other of this.regions.values()) {
        if (other.name !== name || other.tiles.length > 0) continue;
        let g = groups.get(other);
        if (!g) groups.set(other, (g = [{ r: other, above: false }]));
        g.push({ r, above });
      }
    }
    return [...groups.values()];
  }

  /**
   * What the region's slots cover inside the region box and the window. Every edge is on a device
   * pixel (a box may start between two), so one canvas pixel is one pixel of the screen.
   */
  private extent(r: Region, host: DOMRect, dpr: number): void {
    let x0 = Infinity;
    let y0 = Infinity;
    let x1 = -Infinity;
    let y1 = -Infinity;
    for (const s of r.slots) {
      if (s.vx1 <= s.vx0 || s.vy1 <= s.vy0) continue;
      x0 = Math.min(x0, s.vx0);
      y0 = Math.min(y0, s.vy0);
      x1 = Math.max(x1, s.vx1);
      y1 = Math.max(y1, s.vy1);
    }
    x0 = Math.max(x0, Math.round(host.left * dpr), 0);
    y0 = Math.max(y0, Math.round(host.top * dpr), 0);
    x1 = Math.min(x1, Math.round(host.right * dpr), Math.round(innerWidth * dpr));
    y1 = Math.min(y1, Math.round(host.bottom * dpr), Math.round(innerHeight * dpr));
    let width = x1 - x0;
    let height = y1 - y0;
    if (!(width > 0 && height > 0)) x0 = y0 = width = height = 0;
    r.x0 = x0;
    r.y0 = y0;
    r.width = width;
    r.height = height;
  }

  /** Sizes the canvas (or the tiles) to the region's extent. */
  private place(r: Region, nowMs: number, dpr: number): void {
    const { x0, y0, width, height } = r;
    const canvas = r.gl.canvas;
    if (r.tiles.length === 0) {
      put(canvas, r, x0, y0, width, height, dpr);
      if (canvas.width !== width || canvas.height !== height) {
        canvas.width = width;
        canvas.height = height;
        r.mustDraw = true;
      }
      return;
    }

    // The slots that show, left to right, in as many runs as there are tiles, each run as wide as the others (a slot
    // goes where its middle lies): the widest tile decides how much of the page a frame repaints. A tile covers the whole
    // slots of its run; the host clips what is out of view. The tiles sit in the host's content and move with it: while
    // the host scrolls (the page paints all of it then), the runs stay where they are in the content, so a tile is drawn
    // again only when a slot comes in or goes, and the runs are made again when the view's middle has gone half a run from
    // theirs, and in the first frame that draws after the scroll has stopped (100 ms, so the steps of a wheel are one scroll).
    const right = x0 + width;
    const bottom = y0 + height;
    const n = r.tiles.length;
    const ox = r.originX * dpr;
    const oy = r.originY * dpr;
    const drift = Math.abs(r.runsAt + r.runsWidth / 2 - (x0 - ox + width / 2));
    if (this.scrollers.has(r.host)) r.scrolledMs = nowMs;
    const scrolling = nowMs - r.scrolledMs < SCROLL_END_MS;
    if (!(r.runsWidth > 0) || (scrolling ? drift > width / (2 * n) : drift > 0.5 || Math.abs(r.runsWidth - width) > 0.5)) {
      r.runsAt = x0 - ox;
      r.runsWidth = width;
    }
    const runOf = (s: Slot) => Math.min(n - 1, Math.max(0, Math.floor((((s.vx0 + s.vx1) / 2 - ox - r.runsAt) * n) / r.runsWidth)));
    let widest = 0;
    let highest = 0;
    r.tiles.forEach((tile, i) => {
      // Page order, as in the canvas of a region without tiles.
      tile.slots = width > 0 ? r.slots.filter((s) => s.vx1 > s.vx0 && s.vy1 > s.vy0 && s.vx1 > x0 && s.vx0 < right && s.vy1 > y0 && s.vy0 < bottom && runOf(s) === i) : [];
      let tx0 = Infinity;
      let ty0 = Infinity;
      let tx1 = -Infinity;
      let ty1 = -Infinity;
      for (const s of tile.slots) {
        tx0 = Math.min(tx0, s.vx0);
        ty0 = Math.min(ty0, s.vy0);
        tx1 = Math.max(tx1, s.vx1);
        ty1 = Math.max(ty1, s.vy1);
      }
      let w = tx1 - tx0;
      let t = ty1 - ty0;
      if (!(w > 0 && t > 0)) tx0 = ty0 = w = t = 0;
      const cx = w > 0 ? Math.round(tx0 - ox) : 0;
      const cy = w > 0 ? Math.round(ty0 - oy) : 0;
      // With a scale that is not whole, the place in the content can round a pixel either way as the host scrolls.
      const slack = scrolling && !r.whole ? 1 : 0;
      tile.moved = Number.isNaN(tile.cx) || Math.abs(tile.cx - cx) > slack || Math.abs(tile.cy - cy) > slack || tile.width !== w || tile.height !== t;
      tile.x0 = tx0;
      tile.y0 = ty0;
      if (tile.moved) {
        tile.cx = cx;
        tile.cy = cy;
        tile.width = w;
        tile.height = t;
        tile.mustDraw = true;
        put(tile.canvas, r, tx0, ty0, w, t, dpr);
      }
      widest = Math.max(widest, w);
      highest = Math.max(highest, t);
    });
    // The WebGL canvas, out of the page, is as big as the biggest tile: each tile is drawn at its top left.
    if (canvas.width !== widest) canvas.width = widest;
    if (canvas.height !== highest) canvas.height = highest;
  }

  /** `createImageBitmap` copies a WebGL canvas within the frame (WebKitGTK 2.52: under 1 ms for 900×264). */
  private canCopy(): boolean {
    return !this.noTiles && typeof createImageBitmap === "function";
  }

  /** Shows the region as `parts` tiles, or (1) as its WebGL canvas itself. */
  private split(r: Region, parts: number): void {
    for (const tile of r.tiles) {
      tile.asked += 1;
      tile.canvas.remove();
    }
    r.tiles = [];
    r.turn = 0;
    r.runsWidth = 0;
    if (parts > 1) {
      for (let i = 0; i < parts; i++) {
        const canvas = document.createElement("canvas");
        canvas.setAttribute("aria-hidden", "true");
        canvas.style.cssText = "position:absolute;pointer-events:none";
        const out = canvas.getContext("bitmaprenderer");
        if (!out) {
          this.noTiles = true;
          return this.split(r, 1);
        }
        r.tiles.push({ canvas, out, slots: [], x0: 0, y0: 0, width: 0, height: 0, drawn: new Batch(), mustDraw: true, asked: 0, cx: NaN, cy: NaN, moved: true });
      }
      r.gl.canvas.remove();
      for (const tile of r.tiles) r.host.appendChild(tile.canvas);
    } else if (r.gl.canvas.parentElement !== r.host && this.regions.get(r.host) === r) r.host.appendChild(r.gl.canvas);
    r.mustDraw = true;
    r.dirty = r.urgent = true;
  }

  /**
   * Draws the tile whose turn it is, or the next one whose picture changed, and leaves the others for
   * the coming frames; every tile when the region changed, and a tile whose canvas was moved in the same frame.
   * True when a tile was shown.
   */
  private drawTiles(r: Region, nowMs: number, dpr: number, p: FrameRecord | null): boolean {
    const n = r.tiles.length;
    let shown = false;
    for (const tile of r.tiles) if ((r.whole || tile.moved) && this.drawTile(r, tile, nowMs, dpr, p)) shown = true;
    for (let k = 0; k < n && !r.whole; k++) {
      const i = (r.turn + k) % n;
      const tile = r.tiles[i]!;
      if (tile.moved || !this.drawTile(r, tile, nowMs, dpr, p)) continue;
      shown = true;
      r.turn = (i + 1) % n;
      if (k < n - 1) {
        r.dirty = true;
        this.invalidate();
      }
      break;
    }
    if (r.whole && !r.gl.lost) r.mustDraw = false;
    return shown;
  }

  private drawTile(r: Region, tile: Tile, nowMs: number, dpr: number, p: FrameRecord | null): boolean {
    if (r.gl.lost || tile.width <= 0 || tile.height <= 0) return false;
    const t0 = p ? performance.now() : 0;
    const out = this.build(tile.slots, tile.x0, tile.y0, tile.width, tile.height, nowMs, dpr);
    const same = !tile.mustDraw && !r.mustDraw && out.sameAs(tile.drawn);
    const t1 = p ? performance.now() : 0;
    if (p) p.paintMs += t1 - t0;
    if (same) return false;
    const canvas = r.gl.canvas;
    r.gl.renderer.draw(out, tile.width, tile.height, canvas.height - tile.height);
    [this.next, tile.drawn] = [tile.drawn, out];
    tile.mustDraw = false;
    const asked = ++tile.asked;
    createImageBitmap(canvas, 0, 0, tile.width, tile.height).then(
      (copy) => {
        if (tile.asked === asked) tile.out.transferFromImageBitmap(copy);
        else copy.close();
      },
      () => {
        tile.mustDraw = true;
      },
    );
    this.stats.draws += 1;
    if (p) {
      const t2 = performance.now();
      p.glMs += t2 - t1;
      if (r.made) {
        r.made.firstDrawMs = t2 - t1;
        r.made = null;
      }
      this.profile!.drew(r.name, tile.drawn.rectCount);
    }
    return true;
  }

  /** The rectangles of `slots`, in device pixels from (x0, y0), cut to a picture of width × height. */
  private build(slots: readonly Slot[], x0: number, y0: number, width: number, height: number, nowMs: number, dpr: number): Batch {
    const out = this.next;
    out.reset();
    const box = this.box;
    for (const s of slots) {
      box.x0 = s.x0 - x0;
      box.y0 = s.y0 - y0;
      box.x1 = s.x1 - x0;
      box.y1 = s.y1 - y0;
      const cx0 = Math.max(s.vx0 - x0, 0);
      const cy0 = Math.max(s.vy0 - y0, 0);
      const cx1 = Math.min(s.vx1 - x0, width);
      const cy1 = Math.min(s.vy1 - y0, height);
      if (cx1 <= cx0 || cy1 <= cy0) continue;
      out.clip(cx0, cy0, cx1, cy1);
      this.paint(out, s.slot, box, nowMs, dpr);
    }
    return out;
  }

  /** True when the canvas was shown: its rectangles differ from the ones it showed, or it had to be drawn. */
  private draw(r: Region, nowMs: number, dpr: number, p: FrameRecord | null): boolean {
    if (r.gl.lost || r.width <= 0 || r.height <= 0) return false;
    const t0 = p ? performance.now() : 0;
    const out = this.build(r.slots, r.x0, r.y0, r.width, r.height, nowMs, dpr);
    const same = !r.mustDraw && out.sameAs(r.drawn);
    const t1 = p ? performance.now() : 0;
    if (p) p.paintMs += t1 - t0;
    if (same) return false;
    r.gl.renderer.draw(out, r.width, r.height);
    [this.next, r.drawn] = [r.drawn, out];
    r.mustDraw = false;
    this.stats.draws += 1;
    if (p) {
      const t2 = performance.now();
      p.glMs += t2 - t1;
      if (r.made) {
        r.made.firstDrawMs = t2 - t1;
        r.made = null;
      }
      this.profile!.drew(r.name, r.drawn.rectCount);
    }
    return true;
  }

  /** The left channel of a meter's source; -1 for a track the song does not have (it reads as silence). */
  private meterChannel(source: MeterSource): number {
    if (source === "master") return MASTER_CHANNEL;
    if ("ret" in source) return this.levels.returnChannel(source.ret);
    if ("mic" in source) return this.levels.micChannel(source.mic);
    if ("folder" in source) return this.levels.folderChannel(source.folder);
    const i = this.trackNumbers.indexOf(source.track);
    return i < 0 ? -1 : trackChannel(i);
  }

  private paint(out: Batch, slot: GlSlot, box: Box, nowMs: number, dpr: number): void {
    switch (slot.kind) {
      case "keyboard": {
        const form = slot.size === "slim" ? "slim" : slot.narrow ? "narrow" : "full";
        const black = blackKeyPx(form, this.scale, dpr);
        paintKeyboard(out, box, black, slot.firstNote, slot.lastNote, this.isDown, slot.disabled === true);
        break;
      }
      case "cover":
        break;
      case "velocity":
        paintVelocity(out, box, this.velocity);
        break;
      case "meter": {
        const first = this.meterChannel(slot.source);
        const levels = this.levels;
        const scale = slot.mic ? micDbToLength : undefined;
        paintMeter(
          out,
          box,
          Math.round(slot.gap * dpr),
          clipMarkPx(this.scale, dpr),
          first < 0 ? SILENT : levels.bar(first, nowMs, scale),
          first < 0 ? SILENT : levels.bar(first + 1, nowMs, scale),
          slot.vertical === true,
          slot.mic ? { peak: micDbToLength(slot.mic.peakDb) } : null,
        );
        break;
      }
      case "spectrum":
        paintSpectrum(out, box, this.spectrum, slot.color, slot.reference ? this.referenceSpectrum : null);
        break;
      case "loudness":
        paintLoudness(out, box, this.lufsShort);
        break;
      case "arrangeGrid":
        paintArrangeGrid(out, box, slot.firstBarX * dpr, slot.barPx * dpr, slot.beats ?? 1);
        break;
      case "gridLines":
        paintGridLines(out, box, slot.lines, slot.beats, dpr);
        break;
      case "overview":
        paintOverview(out, box, Math.max(1, Math.round(((OVERVIEW.inset * this.scale) / 100) * dpr)));
        break;
      case "rects": {
        const shift = (slot.shiftX ?? 0) * dpr;
        paintRects(out, shift === 0 ? box : { x0: box.x0 - shift, y0: box.y0, x1: box.x1 - shift, y1: box.y1 }, slot.rects, dpr, slot.waves);
        break;
      }
      case "paint":
        slot.paint(out, box, { dpr, scale: this.scale, isDown: this.isDown });
        break;
      case "eq":
        paintEq(out, box, slot.picture, this.eqSpectrum, dpr, this.scale);
        break;
    }
  }
}

const SILENT = { length: 0, clipped: false } as const;
/** Frames a meter left out as skipped while it shows is measured again (`unsure` in the frame). */
const WAITS = 3;
/** A host that has not scrolled for this long has stopped scrolling (its tiles' runs are made again). */
const SCROLL_END_MS = 100;
/** How early a frame may come for a region drawn below 60 Hz (a frame of 60 Hz is 16.7 ms). */
const SLACK_MS = 4;

/**
 * Regions that share one top and bottom (`alignY`): the region asked for, and those that asked. `above`: the canvas may
 * grow above its box (the drawn EQ: its box ends where the view ends, so it never grows over the rows below).
 */
type AlignGroup = { r: Region; above: boolean }[];

/**
 * Gives the regions of a group the same top and bottom: from the highest top to the lowest bottom, each within its own
 * box. Those that show nothing are left as they are; nothing changes while fewer than two show something.
 */
function alignY(group: AlignGroup, hosts: Map<Region, DOMRect>, dpr: number): void {
  let top = Infinity;
  let bottom = -Infinity;
  let showing = 0;
  for (const { r } of group) {
    if (r.width <= 0 || r.height <= 0) continue;
    showing += 1;
    top = Math.min(top, r.y0);
    bottom = Math.max(bottom, r.y0 + r.height);
  }
  if (showing < 2) return;
  for (const { r, above } of group) {
    if (r.width <= 0 || r.height <= 0) continue;
    const host = hosts.get(r)!;
    const y0 = Math.max(top, above ? 0 : Math.round(host.top * dpr), 0);
    const y1 = Math.min(bottom, Math.round(host.bottom * dpr), Math.round(innerHeight * dpr));
    r.y0 = y0;
    r.height = y1 - y0;
    r.aligned = true;
  }
}

/** Places a canvas of a region at a rectangle given in device pixels of the window. */
function put(canvas: HTMLCanvasElement, r: Region, x0: number, y0: number, width: number, height: number, dpr: number): void {
  const style = canvas.style;
  style.left = `${x0 / dpr - r.originX}px`;
  style.top = `${y0 / dpr - r.originY}px`;
  style.width = `${width / dpr}px`;
  style.height = `${height / dpr}px`;
}

/**
 * The node is inside a box whose content `content-visibility: auto` skips (a box out of view, or one just made, until the
 * page has looked at it). Measuring it would lay out that box and the whole row around it again, once for every such meter
 * or paint slot. It does not show, so it is left out until the page shows it.
 */
function skipped(node: HTMLElement): boolean {
  return typeof node.checkVisibility === "function" && !node.checkVisibility({ contentVisibilityAuto: true });
}

function meterCount(r: Region): number {
  let n = 0;
  for (const s of r.slots) if (s.slot.kind === "meter") n += 1;
  return n;
}

/**
 * Where `node` goes in `slots` (in the order of the page): after the last one when it follows it (slots mostly come in
 * that order), else found by halves.
 */
export function placeOf(slots: readonly { node: Node }[], node: Node): number {
  const before = (i: number) => (slots[i]!.node.compareDocumentPosition(node) & Node.DOCUMENT_POSITION_PRECEDING) !== 0;
  let hi = slots.length;
  if (hi === 0 || !before(hi - 1)) return hi;
  let lo = 0;
  hi -= 1;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (before(mid)) hi = mid;
    else lo = mid + 1;
  }
  return lo;
}

function measure(s: Slot, dpr: number, clips: Map<HTMLElement, DOMRect>): void {
  const r = s.node.getBoundingClientRect();
  // A cover box takes every pixel it touches: WebKit repaints text that starts between two pixels from the one above.
  const out = s.slot.kind === "cover";
  s.x0 = s.vx0 = out ? Math.floor(r.left * dpr) : Math.round(r.left * dpr);
  s.y0 = s.vy0 = out ? Math.floor(r.top * dpr) : Math.round(r.top * dpr);
  s.x1 = s.vx1 = out ? Math.ceil(r.right * dpr) : Math.round(r.right * dpr);
  s.y1 = s.vy1 = out ? Math.ceil(r.bottom * dpr) : Math.round(r.bottom * dpr);
  if (!s.clip) return;
  let c = clips.get(s.clip);
  if (!c) clips.set(s.clip, (c = s.clip.getBoundingClientRect()));
  s.vx0 = Math.max(s.vx0, Math.round(c.left * dpr));
  s.vy0 = Math.max(s.vy0, Math.round(c.top * dpr));
  s.vx1 = Math.min(s.vx1, Math.round(c.right * dpr));
  s.vy1 = Math.min(s.vy1, Math.round(c.bottom * dpr));
}
