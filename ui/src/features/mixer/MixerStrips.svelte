<!-- The content of the mixer band (mock LA-Mix720): the row of tracks, returns A / B, the master strip and 「仕上げのメーター」 (FinishMeters). Only the track, folder and return strips
     scroll sideways (.strips); the master and 「仕上げのメーター」 stay at the right end (.pinned; spec 3 "Mixer: the master and the finishing meters stay at the right"). When the band is low, the whole
     mixer scrolls up and down (.view; spec 2: at first the faders and meters at the bottom are shown, and scrolling up shows the inserts), its bar
     at the right edge of .strips so the pinned part is not covered. Keeps the position from the bottom when the height changes.
     Meters are one surface in the WebGL region mixerMeters of .view (docs/architecture.md 19-5); .strips is its data-gl-clip box: the copies of the strips' meters sit in it and
     scroll with it, and none is drawn over the pinned part. The left and right halves are drawn one frame each, at 30 Hz (gl/engine.ts, architecture 7).
     Pressing a plugin instrument slot does 「えらぶ ＋ 窓」 like an insert (SelectInstrument). Replacing is 「音源を入れかえる…」 in the context menu (user).
     A master with no output shows 「出口なし ▸」 (gray.8; pressing it opens the sound settings; spec 3 (86-8)).
     Each folder is a bus strip left of the returns (fader, pan, M, S, inserts; no sends, no ●, no lanes, as a return).
     One return strip for each return of the song (A and B always, up to H), a 「＋」 after them that adds one, and the list of a return's
     heading that adds or takes away; every track has a send row for each return; with a folder in the song, tracks and folders have 「出し先」. -->
<script lang="ts">
  import { onMount } from "svelte";
  import type { FolderView, InsertRef, OutputRef, PluginSlotRef, StripRef, TrackView } from "../../bridge";
  import { busIndex, SEND_BUSES } from "../../bridge/sends";
  import { MAX_RETURNS } from "../../bridge/types";
  import { tip } from "../../parts/tipState.svelte";
  import { busLetter } from "../../model/mix";
  import { outputName as outName, outputRows, returnRows } from "./sends";
  import { glRegion } from "../../gl/slot";
  import HScrollbar from "../../parts/HScrollbar.svelte";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import { soundRefName, soundViewName, standInTip } from "../../model/sounds";
  import { openContextMenu } from "../../parts/menu/contextMenuState.svelte";
  import { keepFavoriteRow } from "../plugins";
  import { frozen, selectedInsert, windowOf } from "../../model/params";
  import { openShelf } from "../shelf";
  import { vocalInputRows } from "../tracks";
  import { armCommand, armOn, armUsable } from "../../parts/keysIn";
  import Strip from "./Strip.svelte";
  import FinishMeters from "./FinishMeters.svelte";
  import { mixerLivePosition, shownMuted, shownPosition } from "../../state/autoState.svelte";
  import { hasLaneRef, laneMoves, laneOf, masterHome, masterOwner, panAt, type AutoLook, type LaneOwner, type StripAuto } from "../../model/lanes";
  import { fracToDb } from "../../geom/faderScale";
  import type { AutoTarget } from "../../bridge";
  import { returnEffectName, stripName } from "../../model/mix";
  import VScrollbar from "../../parts/VScrollbar.svelte";
  import { metrics } from "../../state/metrics.svelte";
  import { inView, MANY_TRACKS, runsKept, type Run } from "../../model/manyTracks";

  const app = $derived(current.state!);
  const song = $derived(app.song);
  const busy = $derived(app.transport.state === "recording" || app.transport.state === "countIn");
  const selected = $derived(selectedInsert(app.params));
  const shelf = $derived(app.shelf);
  const outputName = $derived(app.outputs.list.find((o) => o.id === app.outputs.chosen)?.name ?? null);
  /** No output: none chosen, or the chosen output is gone (spec 7 A-17). */
  const noOutput = $derived(app.outputs.chosen === null || app.outputs.chosenState === "missing" || outputName === null);
  const masterFrame = $derived(
    noOutput
      ? { text: t("mixer.noOutput"), usable: true, dim: true, tip: t("mixer.noOutputTip"), run: () => send({ type: "openSettings", advanced: false }) }
      : { text: t("mixer.output", { name: outputName! }) },
  );

  /** Index of the insert whose window is open. */
  function windowSlots(strip: StripRef): number[] {
    return app.windows.list.flatMap((w) => (w.slot?.kind === "insert" && sameStrip(w.slot.insert.strip, strip) ? [w.slot.insert.slot] : []));
  }

  // ---- Automation (docs/architecture.md 21-8: the screen works out the value itself from the lane points and the play line) ----

  /** With a vocal track every strip keeps the row of 「声の音 ▾」, and with a preset chosen on one the row of 「強さ」, so the rows stay level. */
  const voiceRows = $derived(!song.tracks.some((tr) => tr.voice !== null) ? 0 : song.tracks.some((tr) => tr.voice?.preset != null) ? 2 : 1);
  /** If any track has a volume lane, every strip shows the row under the value. */
  const autoRow = $derived(song.master.lanes.length > 0 || song.tracks.some((tr) => laneOf(tr, { kind: "volume" }) !== undefined));
  function lookOf(track: LaneOwner, target: AutoTarget): AutoLook {
    const lane = laneOf(track, target);
    if (!lane) return null;
    if (laneMoves(lane, app.automation.held, track.id)) return "moving";
    return lane.resting || hasLaneRef(app.automation.held, track.id, target) ? "resting" : null;
  }
  function autoOf(track: TrackView): StripAuto {
    const volume = laneOf(track, { kind: "volume" });
    return {
      gain: lookOf(track, { kind: "volume" }),
      pan: lookOf(track, { kind: "pan" }),
      sends: SEND_BUSES.map((bus) => lookOf(track, { kind: "send", bus })),
      row: autoRow,
      restore: volume?.resting && !busy ? () => send({ type: "restoreLane", home: { kind: "track", track: track.id }, target: { kind: "volume" } }) : null,
    };
  }
  /** Returns have no lanes (A-19, item 7). Only the row under the value is shown, to keep the heights equal. */
  const noAuto = $derived<StripAuto>({ gain: null, pan: null, sends: [], row: autoRow, restore: null });
  /** The master has a lane of its volume only: the fader follows it as a track's does, and the mark by the value makes it. */
  const master = $derived(masterOwner(song.master));
  const masterAuto = $derived.by((): StripAuto => {
    const volume = laneOf(master, { kind: "volume" });
    return {
      ...noAuto,
      gain: lookOf(master, { kind: "volume" }),
      restore: volume?.resting && !busy ? () => send({ type: "restoreLane", home: masterHome, target: { kind: "volume" } }) : null,
      mark: { on: volume !== undefined, usable: !busy, add: () => send({ type: "addLane", home: masterHome, target: { kind: "volume" } }) },
    };
  });
  /** What a lane moves shows the value on the line; others show the value set by hand. */
  function shownGain(track: LaneOwner, look: AutoLook): number | null {
    const pos = look === "moving" ? shownPosition(track.id, { kind: "volume" }) : null;
    return pos === null ? track.gainDb : fracToDb(pos);
  }
  function shownPan(track: TrackView, look: AutoLook): number {
    const pos = look === "moving" ? shownPosition(track.id, { kind: "pan" }) : null;
    return pos === null ? track.pan : panAt(pos);
  }
  function shownSends(track: TrackView, auto: StripAuto): TrackView["sends"] {
    return SEND_BUSES.map((bus, i) => {
      const pos = auto.sends[i] === "moving" ? shownPosition(track.id, { kind: "send", bus }) : null;
      return pos === null ? track.sends[i]! : fracToDb(pos);
    }) as TrackView["sends"];
  }
  /** The newest value on the lane line for the fader value text (every frame). undefined when not moving. */
  function liveValues(track: LaneOwner, auto: StripAuto): { gainDb?: number | null } {
    const pos = auto.gain === "moving" ? mixerLivePosition(track.id, { kind: "volume" }) : null;
    return { gainDb: pos === null ? undefined : fracToDb(pos) };
  }
  const sameStrip = (a: StripRef, b: StripRef) => JSON.stringify(a) === JSON.stringify(b);
  const slotOf = (strip: StripRef, sel: InsertRef | null) => (sel && sameStrip(sel.strip, strip) ? sel.slot : null);
  const off = { on: false, usable: false, run: () => {} };
  /** The returns the song has, by their letters: a send row for each on every track. */
  const buses = $derived(song.returns.map((r) => r.bus));
  const returnsFull = $derived(song.returns.length >= MAX_RETURNS);

  // ---- 「出し先」: shown while the song has a folder, the only thing beside the master a strip can go to ----
  const outRow = $derived(song.folders.length > 0);
  function outOf(now: OutputRef, blocked: readonly number[], command: (to: OutputRef) => Parameters<typeof send>[0]) {
    const name = outName(song, now);
    return {
      text: t("mixer.outToShort", { name }),
      label: t("mixer.outTo", { name }),
      usable: !busy,
      open: (e: MouseEvent) => {
        const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
        openContextMenu(r.left, r.bottom, outputRows(app, now, blocked, command, send));
      },
    };
  }
  function returnMenu(e: MouseEvent, bus: (typeof SEND_BUSES)[number]): void {
    e.preventDefault();
    openContextMenu(e.clientX, e.clientY, returnRows(app, bus, send));
  }

  /**
   * During audition for a replace, the auditioned instrument's name is in accent (as in the track head).
   * While a sine plays in its place, 「サイン波で代わり」 (gray.8; spec 3 (85)); a stopped plugin has a red border and 「止」.
   */
  function instrumentFrame(track: TrackView) {
    // The instrument slot of a vocal track shows the input name (spec 3, the track head of a vocal track). Pressing it opens the same input list as the track head.
    const kind = track.kind;
    if (kind.kind === "vocal") {
      const inputs = (e: MouseEvent) => {
        const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
        openContextMenu(r.left, r.bottom, vocalInputRows(track.id, kind.input, busy, send));
      };
      return {
        text: kind.inputReady ? t(`vocal.input.${kind.input}`) : t("vocal.noInput"),
        dim: !kind.inputReady,
        usable: true,
        run: inputs,
        context: (e: MouseEvent) => e.preventDefault(),
      };
    }
    const trial = shelf.mode.kind === "replace" && shelf.mode.track === track.id ? shelf.selectedSound : null;
    const name = trial ? soundRefName(trial, app.library, app.shelf.samplers, app.audio.midiOuts) : track.standIn ? t("track.standIn") : soundViewName(track.sound);
    const replace = () => send(openShelf({ kind: "replace", track: track.id }));
    // A frozen track takes no new sound (core refuses it).
    const replaceable = !busy && !frozen(track);
    if (trial === null && track.sound.kind === "plugin" && !track.standIn) {
      const slot: PluginSlotRef = { kind: "instrument", track: track.id };
      return {
        text: t("mixer.instrument", { name }),
        stopped: track.sound.state === "stopped",
        usable: true,
        window: windowOf(app.windows, slot) !== null,
        run: () => send({ type: "selectInstrument", track: track.id }),
        context: (e: MouseEvent) => {
          e.preventDefault();
          const plugin = track.sound.kind === "plugin" ? track.sound : null;
          const keep = plugin ? [keepFavoriteRow(slot, plugin, plugin.state !== "missing", { x: e.clientX, y: e.clientY })] : [];
          openContextMenu(e.clientX, e.clientY, [{ kind: "row", label: "track.replaceSound", op: "track.replaceSound", usable: replaceable, run: replace }, ...keep]);
        },
      };
    }
    return {
      text: t("mixer.instrument", { name }),
      accent: trial !== null,
      dim: trial === null && track.standIn !== null,
      tip: trial === null && track.standIn ? standInTip(track.standIn, track.sound) : null,
      stopped: trial === null && !track.standIn && track.sound.kind === "plugin" && track.sound.state === "stopped",
      usable: replaceable,
      run: replace,
      context: (e: MouseEvent) => {
        e.preventDefault();
        openContextMenu(e.clientX, e.clientY, [{ kind: "row", label: "track.replaceSound", op: "track.replaceSound", usable: replaceable, run: replace }]);
      },
    };
  }

  // ---- Scrolling ----

  /** Scrolls up and down (the whole mixer); `strips` scrolls sideways (the strips left of the pinned part). */
  let view = $state<HTMLDivElement>();
  let strips = $state<HTMLDivElement>();
  let line = $state<HTMLDivElement>();
  /** left, width and viewW are of `strips`; top, height and viewH of `view`. */
  let scroll = $state({ left: 0, top: 0, width: 0, height: 0, viewW: 0, viewH: 0 });
  /** The view's sizes have been read (keepBottom); until then its width is taken as the window's. */
  let measured = $state(false);
  /** Position from the bottom. 0 (the very bottom) at first. */
  let fromBottom = 0;

  /** The vertical bar stops above the horizontal one, so the two do not cross at the strips' bottom right corner. Both lengths lose
   *  the same amount, so the handle still spans the scroll range over the shorter bar. */
  const under = $derived(scroll.viewW > 0 && scroll.width - scroll.viewW >= 1 ? metrics.px("part.scrollbar.width") : 0);

  /** The sizes, read when the view or the strips change size (a scroll does not change them). */
  function measure(): void {
    if (!view || !strips) return;
    scroll = { left: strips.scrollLeft, top: view.scrollTop, width: strips.scrollWidth, height: view.scrollHeight, viewW: strips.clientWidth, viewH: view.clientHeight };
    measured = true;
    const one = strips.querySelector('[data-strip^="track-"], [data-strip^="folder-"]');
    if (one) pitch = one.getBoundingClientRect().width;
  }

  /** The scrollTop that keepBottom set. Its scroll event comes later (the content height may have changed already), so it is not taken as a move by a person. */
  let placed: number | null = null;
  /** Reads only where the view is: every other read here would lay the page out again in each frame of a scroll. */
  function onScroll(): void {
    if (!view) return;
    const top = view.scrollTop;
    if (top === scroll.top) return;
    if (placed === null || top !== placed) {
      placed = null;
      fromBottom = Math.max(0, view.scrollHeight - view.clientHeight - top);
    }
    scroll = { ...scroll, top };
  }
  function onSideScroll(): void {
    if (!strips) return;
    const left = strips.scrollLeft;
    if (left !== scroll.left) scroll = { ...scroll, left };
  }
  /** When the size changes, keep the position from the bottom. */
  function keepBottom(): void {
    if (!view) return;
    view.scrollTop = Math.max(0, view.scrollHeight - view.clientHeight - fromBottom);
    placed = view.scrollTop;
    measure();
  }
  onMount(() => {
    const observer = new ResizeObserver(keepBottom);
    for (const box of [view, strips, line]) if (box) observer.observe(box);
    keepBottom();
    return () => observer.disconnect();
  });

  // ---- Only the track and folder strips near the view are built, at any count (docs/architecture.md 27-1) ----
  // Building every strip makes the frame that opens the mixer long. The strips have one width, so an empty box stands for each run of strips left out.

  type Lined = { kind: "track"; key: string; track: TrackView } | { kind: "folder"; key: string; folder: FolderView; i: number };
  const lined = $derived<Lined[]>([
    ...song.tracks.map((track): Lined => ({ kind: "track", key: `track-${track.id}`, track })),
    ...song.folders.map((folder, i): Lined => ({ kind: "folder", key: `folder-${folder.id}`, folder, i })),
  ]);
  /** Strips built beyond each side of the view, so that Tab and the wheel reach a built strip. */
  const EXTRA = 3;
  /** The width of one strip as laid out (a track strip's width, side padding and right border before one is measured). */
  let pitch = $state(0);
  const shownPitch = $derived(pitch || metrics.px("size.strip") + 2 * metrics.px("space.1") + metrics.px("line.hair"));
  /** The mixer is never wider than the window: before its sizes are read, the strips the window could show are built. */
  const near = $derived(inView(scroll.left, measured ? scroll.viewW : innerWidth, shownPitch, lined.length, EXTRA));
  const nearFrom = $derived(near.from);
  const nearTo = $derived(near.to);
  /** The strip a press began in (a fader or insert drag goes on while the view scrolls) and the strip holding the focus (a value being typed) stay built. */
  let held = $state<string | null>(null);
  let focused = $state<string | null>(null);
  const stripOf = (target: EventTarget | null) => (target instanceof Element ? (target.closest("[data-strip]")?.getAttribute("data-strip") ?? null) : null);
  let row = $state<HTMLDivElement>();
  /** A release over the strips lets go of the held strip there, once the drags held in that strip have ended. */
  function letGoOutside(e: Event): void {
    if (!(e.target instanceof Node && row?.contains(e.target))) held = null;
  }
  const entries = new WeakMap<Lined, Run<Lined>>();
  const built = $derived.by(() => {
    // A view with no width is not laid out (tests): the page cannot tell which strips show, so every one is built up to MANY_TRACKS.
    if (measured && scroll.viewW === 0 && lined.length <= MANY_TRACKS) return lined.map((item, at) => ({ kind: "one" as const, at, item }));
    const keep = lined.flatMap((l, at) => (l.key === held || l.key === focused ? [at] : []));
    return runsKept(lined, nearFrom, nearTo, keep, entries);
  });
</script>

<svelte:window onpointerupcapture={letGoOutside} onpointercancelcapture={letGoOutside} onblur={letGoOutside} />

<div class="mixer">
  <div class="view" bind:this={view} onscroll={onScroll} use:glRegion={"mixerMeters"} data-test="mixer-view">
    <div
      class="row"
      role="presentation"
      bind:this={row}
      onpointerdowncapture={(e) => (held = stripOf(e.target))}
      onpointerup={() => (held = null)}
      onpointercancel={() => (held = null)}
      onfocusin={(e) => (focused = stripOf(e.target))}
      onfocusout={(e) => (focused = stripOf(e.relatedTarget))}
    >
      <div class="strips" bind:this={strips} onscroll={onSideScroll} data-gl-clip data-test="mixer-strips">
        <div class="line" bind:this={line}>
          {#each built as b (b.kind === "gap" ? `gap-${b.at}` : b.item.key)}
            {#if b.kind === "gap"}
              <div class="gap" style:width="{b.count * shownPitch}px"></div>
            {:else if b.item.kind === "track"}
              {@const track = b.item.track}
              {@const strip: StripRef = { kind: "track", id: track.id }}
              {@const auto = autoOf(track)}
              <Strip
                {strip}
                mark={String(track.number)}
                name={track.name}
                color="var(--color-track-{((track.color - 1) % 5) + 1})"
                frame={instrumentFrame(track)}
                slots={track.slots}
                selectedSlot={slotOf(strip, selected)}
                windowSlots={windowSlots(strip)}
                sends={{ track: track.id, buses, dbs: shownSends(track, auto), homes: track.sendDefaults, pre: track.sendsPre }}
                sendRows={buses.length}
                {outRow}
                out={outOf(track.output, [], (to) => ({ type: "setTrackOutput", track: track.id, to }))}
                pan={shownPan(track, auto.pan)}
                gainDb={shownGain(track, auto.gain)}
                meter={{ track: track.number }}
                mute={{ on: shownMuted(track, app.automation.held), usable: true, run: () => send({ type: "toggleMute", track: track.id }) }}
                {auto}
                live={liveValues(track, auto)}
                solo={{ on: track.soloed, usable: true, run: () => send({ type: "toggleSolo", track: track.id }) }}
                arm={{ on: armOn(song, track), usable: armUsable(track), run: () => send(armCommand(song, track, false)) }}
                arp={{ on: track.arp.on, usable: !busy, run: () => send({ type: "setArp", track: track.id, arp: { ...track.arp, on: false } }) }}
                voice={track.voice}
                {voiceRows}
                locked={frozen(track)}
              />
            {:else}
              {@const folder = b.item.folder}
              {@const strip: StripRef = { kind: "folder", id: folder.id }}
              <Strip
                {strip}
                mark=""
                name={folder.name}
                color="var(--color-gray-8)"
                frame={{ text: t("mixer.folderOf", { count: folder.tracks.length }) }}
                slots={folder.slots}
                selectedSlot={slotOf(strip, selected)}
                windowSlots={windowSlots(strip)}
                sends={null}
                sendRows={buses.length}
                {outRow}
                out={outOf(folder.output, folder.outputBlocked, (to) => ({ type: "setFolderOutput", folder: folder.id, to }))}
                pan={folder.pan}
                gainDb={folder.gainDb}
                meter={{ folder: b.item.i }}
                mute={{ on: folder.muted, usable: true, run: () => send({ type: "toggleFolderMute", folder: folder.id }) }}
                solo={{ on: folder.soloed, usable: true, run: () => send({ type: "toggleFolderSolo", folder: folder.id }) }}
                arm={off}
                auto={noAuto}
              />
            {/if}
          {/each}
          {#each song.returns as ret (ret.bus)}
            {@const bus = ret.bus}
            {@const strip: StripRef = { kind: "return", bus }}
            {@const top = ret.slots.find((e) => e !== null)}
            <Strip
              {strip}
              mark={busLetter(bus)}
              name={top ? returnEffectName(top, app.library) : ""}
              color="var(--color-gray-8)"
              frame={{ text: t("mixer.returnOf", { bus: busLetter(bus) }) }}
              slots={ret.slots}
              selectedSlot={slotOf(strip, selected)}
              windowSlots={windowSlots(strip)}
              sends={null}
              sendRows={buses.length}
              {outRow}
              headMenu={(e) => returnMenu(e, bus)}
              pan={ret.pan}
              gainDb={ret.gainDb}
              meter={{ ret: busIndex(bus) }}
              mute={{ on: ret.muted, usable: true, run: () => send({ type: "toggleReturnMute", bus }) }}
              solo={off}
              arm={off}
              auto={noAuto}
              {voiceRows}
            />
          {/each}
          <div class="add-return">
            <button
              class="m-btn add"
              aria-label={t("mixer.addReturn")}
              aria-disabled={busy || returnsFull || undefined}
              data-test="mixer-add-return"
              use:tip={returnsFull ? t("mixer.returnsFull", { max: MAX_RETURNS }) : t("mixer.addReturn")}
              onclick={() => !busy && !returnsFull && send({ type: "addReturn" })}>{t("mixer.addReturnShort")}</button
            >
          </div>
        </div>
      </div>
      <div class="pinned" data-test="mixer-pinned">
        <Strip
          strip={{ kind: "master" }}
          mark=""
          name={stripName(song, { kind: "master" }, app.library)}
          color="var(--color-gray-10)"
          frame={masterFrame}
          slots={song.master.slots}
          selectedSlot={slotOf({ kind: "master" }, selected)}
          windowSlots={windowSlots({ kind: "master" })}
          sends={null}
          sendRows={buses.length}
          {outRow}
          pan={song.master.pan}
          gainDb={shownGain(master, masterAuto.gain)}
          meter="master"
          mute={off}
          solo={off}
          arm={off}
          auto={masterAuto}
          live={liveValues(master, masterAuto)}
          {voiceRows}
        />
        <FinishMeters />
      </div>
    </div>
  </div>
  <div class="up-bar" style:left="{scroll.viewW}px" style:bottom="{under}px">
    <VScrollbar total={scroll.height - under} visible={scroll.viewH - under} offset={scroll.top} onscroll={(top) => view && ((view.scrollTop = top), onScroll())} />
  </div>
  <div class="side-bar" style:width="{scroll.viewW}px">
    <HScrollbar total={scroll.width} visible={scroll.viewW} offset={scroll.left} onscroll={(left) => strips && ((strips.scrollLeft = left), onSideScroll())} />
  </div>
</div>

<style>
  .mixer {
    position: relative;
    height: 100%;
    background: var(--color-gray-1);
  }
  .view {
    position: relative;
    height: 100%;
    overflow-x: hidden;
    overflow-y: auto;
    scrollbar-width: none;
  }
  .strips {
    position: relative;
    flex: 1 1 0;
    min-width: 0;
    display: flex;
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: none;
  }
  .view::-webkit-scrollbar,
  .strips::-webkit-scrollbar {
    display: none;
  }
  .row {
    display: flex;
    min-height: 100%;
  }
  .line {
    flex: none;
    display: flex;
  }
  .pinned {
    flex: none;
    display: flex;
    border-left: var(--line-hair) solid var(--color-line-thin);
  }
  /* The vertical bar at the right edge of the strips that scroll, left of the pinned part's line (VScrollbar lies at the right of
     this box, which is 0 wide so it takes no presses from the strips). */
  .up-bar {
    position: absolute;
    top: 0;
    width: 0;
  }
  /* The horizontal bar under the strips that scroll only (HScrollbar lies at the bottom of this box). */
  .side-bar {
    position: absolute;
    left: 0;
    bottom: 0;
  }
  /* In place of strips left out (many tracks): their width, in the strips' ground. */
  .gap {
    flex-shrink: 0;
    background: var(--color-gray-3);
  }
  /* 「＋」 after the last return: a narrow column of the returns' gray, the button at the height of the headings. */
  .add-return {
    flex-shrink: 0;
    display: flex;
    align-items: flex-start;
    padding: 0 var(--space-1);
    background: var(--color-gray-2);
    border-right: var(--line-hair) solid var(--color-line-thin);
  }
  .add {
    height: var(--size-row);
    min-width: var(--size-row);
    padding: 0;
  }
</style>
