<!-- The 「コード」 lane of the arrange (spec 3 E7), right under the ruler (the 「歌詞」 lane is under it). A chord is its name at its tick, its box
     reaching to the next place; a key change is its key, before the chord at the same tick. The look of the lyrics lane: a chosen one has an
     accent line on the left and a gray.4 background; a key change's text is gray.8.
     Pressing one chooses it (Delete then removes it, keys.ts); holding it and moving sideways moves it to the grid (one intent on release;
     a gray.7 border at the original place, the reading in place; Esc puts it back). Double-clicking an empty place opens the chord box at
     the head of that beat, double-clicking a chord opens it for that chord, double-clicking a key change opens the scale list. The
     right-click menu has 「コードを書く…」, 「転調を置く…」 and 「ノートから読む ▸」 with the keys tracks. -->
<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import type { ChordLaneView, ChordName, KeyChangeView, KeyName, MusicalScale, TimelineRef, TrackView } from "../../bridge";
  import { menuOpened } from "../../parts/menu/openMenu";
  import { send } from "../../state/app.svelte";
  import { t } from "../../text";
  import type { TempoMap } from "../../time/tempoMap";
  import { tickToX, xToTick, type View } from "../../geom/lanes";
  import { scaleName } from "../../model/format";
  import { openContextMenu, type MenuEntry } from "../../parts/menu/contextMenu.svelte";
  import { metrics } from "../../state/metrics.svelte";
  import { trackDrums } from "../../model/drums";
  import { ScaleMenu } from "../pianoroll";
  import { dragReading, holdPointer, onDragCancel } from "../../state/drag.svelte";
  import { positionText } from "../../time/position";
  import { beatHead, chordText, keyAt, laneCells } from "./chordLane";
  import ChordPicker from "./ChordPicker.svelte";
  import { pickTimeline } from "../../state/pick";

  interface Props {
    view: View;
    map: TempoMap;
    lane: ChordLaneView;
    selected: TimelineRef | null;
    /** While recording or during count-in: nothing changes (the core accepts nothing either). */
    busy: boolean;
    /** The grid lines in view: where a moved chord or key change goes. */
    snap: (tick: number) => number;
    /** The piano roll's scale: the key where the lane has no key change, while it is locked. */
    scale: MusicalScale;
    tracks: readonly TrackView[];
  }
  let { view, map, lane, selected, busy, snap, scale, tracks }: Props = $props();

  type Item = { kind: "chord"; id: number } | { kind: "keyChange"; id: number };
  const isSelected = (item: Item) => selected?.kind === item.kind && selected.id === item.id;

  let row = $state<HTMLElement>();
  const xOf = (e: MouseEvent) => e.clientX - row!.getBoundingClientRect().left;
  const tickAt = (e: MouseEvent) => Math.max(0, Math.round(xToTick(view, xOf(e))));

  interface Drag {
    item: Item;
    tick: number;
    toTick: number;
    downX: number;
    moved: boolean;
    width: number;
  }
  let drag = $state<Drag | null>(null);
  /** The look kept after release until core's answer: only while the item is still at its old place. */
  let pending = $state.raw<{ drag: Drag; rev: number | null } | null>(null);
  const tickOf = (item: Item) =>
    item.kind === "chord" ? lane.chords.find((c) => c.id === item.id)?.tick : lane.keys.find((k) => k.id === item.id)?.tick;
  const kept = $derived.by(() => {
    const d = pending?.drag;
    return d && tickOf(d.item) === d.tick ? d : null;
  });
  $effect(() => {
    const p = pending;
    if (p && !kept) pending = null;
  });
  const shown = $derived(drag ?? kept);
  let reading = $state<{ x: number; y: number } | null>(null);
  let readingW = $state(0);
  let readingH = $state(0);

  const sameItem = (a: Item | undefined, b: Item) => a?.kind === b.kind && a.id === b.id;
  const keyText = (k: KeyChangeView) => t("chords.keyMark", { key: scaleName(k.key.root, k.key.mode) });
  const cells = $derived(
    laneCells(lane.chords, lane.keys)
      .map((c) => {
        const x = tickToX(view, c.tick);
        const w = Math.min(view.width, tickToX(view, c.next)) - x;
        return { ...c, x, w: Math.max(0, w) };
      })
      .filter((c) => c.x + c.w > 0 && c.x < view.width),
  );
  /** The item being moved, drawn apart at its new place. */
  const moving = $derived.by(() => {
    const d = shown;
    if (!d?.moved) return null;
    const text =
      d.item.kind === "chord"
        ? (() => {
            const c = lane.chords.find((x) => x.id === d.item.id);
            return c ? chordText(c.chord) : null;
          })()
        : (() => {
            const k = lane.keys.find((x) => x.id === d.item.id);
            return k ? keyText(k) : null;
          })();
    return text === null ? null : { item: d.item, text, x: tickToX(view, d.toTick) };
  });

  function down(e: PointerEvent, item: Item, tick: number): void {
    if (e.button !== 0) return;
    e.stopPropagation();
    pickTimeline();
    if (!isSelected(item)) send({ type: "selectTimeline", target: item });
    const el = e.currentTarget as HTMLElement;
    pending = null;
    drag = { item, tick, toTick: tick, downX: xOf(e), moved: false, width: el.offsetWidth };
    letGo?.();
    letGo = holdPointer(row!, e, { move, end: (how) => (how === "up" ? up() : cancel()) });
  }
  let letGo: (() => void) | null = null;
  function move(e: PointerEvent): void {
    const d = drag;
    if (!d) return;
    const x = xOf(e);
    const moved = !busy && (d.moved || Math.abs(x - d.downX) >= metrics.px("space.1"));
    if (!moved) return;
    const toTick = snap(Math.max(0, d.tick + (x - d.downX) / view.pxPerTick));
    if (moved !== d.moved || toTick !== d.toTick) drag = { ...d, moved, toTick };
    const r = row!.getBoundingClientRect();
    reading = { x: e.clientX - r.left, y: e.clientY - r.top };
    dragReading.text = positionText(toTick, map);
  }
  function unread(): void {
    if (reading) dragReading.text = null;
    reading = null;
  }
  function up(): void {
    letGo?.();
    letGo = null;
    const d = drag;
    drag = null;
    unread();
    if (!d?.moved || d.toTick === d.tick) return;
    const made = { drag: d, rev: null as number | null };
    pending = made;
    const command =
      d.item.kind === "chord"
        ? ({ type: "moveChord", id: d.item.id, tick: d.toTick } as const)
        : ({ type: "moveKeyChange", id: d.item.id, tick: d.toTick } as const);
    void send(command).then((rev) => {
      if (pending === made) pending = { ...made, rev: rev ?? -Infinity };
    });
  }
  function cancel(): boolean {
    letGo?.();
    letGo = null;
    if (!drag) return false;
    drag = null;
    unread();
    return true;
  }
  onMount(() => onDragCancel(cancel));
  onDestroy(() => {
    letGo?.();
    unread();
  });

  function rowDown(e: PointerEvent): void {
    if (e.button === 0 && (selected?.kind === "chord" || selected?.kind === "keyChange")) send({ type: "selectTimeline", target: null });
  }

  // ---- The chord box and the scale list (only the screen holds them) ----

  let picker = $state<{ tick: number; id: number | null; x: number; y: number } | null>(null);
  let keyList = $state<{ tick: number; id: number | null; x: number; y: number } | null>(null);
  $effect(() => {
    if (busy) {
      picker = null;
      keyList = null;
    }
  });
  const under = (x: number) => ({ x: row!.getBoundingClientRect().left + Math.max(0, x), y: row!.getBoundingClientRect().bottom });

  function openPicker(tick: number, id: number | null): void {
    if (busy) return;
    pickTimeline();
    keyList = null;
    picker = { tick, id, ...under(tickToX(view, tick)) };
  }
  function openKeys(tick: number, id: number | null): void {
    if (busy) return;
    pickTimeline();
    picker = null;
    keyList = { tick, id, ...under(tickToX(view, tick)) };
  }
  const pickerChord = $derived(picker?.id != null ? (lane.chords.find((c) => c.id === picker!.id)?.chord ?? null) : null);
  const pickerKey = $derived(picker ? keyAt(lane.keys, picker.tick, scale) : null);
  function chosen(chord: ChordName): void {
    const p = picker;
    if (!p) return;
    if (p.id === null) send({ type: "addChord", tick: p.tick, chord });
    else send({ type: "setChord", id: p.id, chord });
  }

  /** The scale list shows the key there (or the piano roll's scale) as chosen. */
  const listScale = $derived.by((): MusicalScale | null => {
    const k = keyList;
    if (!k) return null;
    const there: KeyName | null = k.id !== null ? (lane.keys.find((x) => x.id === k.id)?.key ?? null) : keyAt(lane.keys, k.tick, scale);
    return { ...scale, root: there?.root ?? scale.root, mode: there?.mode ?? scale.mode };
  });
  let listBox = $state<HTMLElement>();
  function keyPicked(root: number, mode: MusicalScale["mode"]): void {
    const k = keyList;
    keyList = null;
    if (!k) return;
    const key = { root, mode };
    if (k.id === null) send({ type: "addKeyChange", tick: k.tick, key });
    else send({ type: "setKeyChange", id: k.id, key });
  }
  $effect(() => {
    if (!keyList) return;
    const outside = (e: PointerEvent) => {
      if (listBox && !listBox.contains(e.target as Node)) keyList = null;
    };
    const esc = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      keyList = null;
      e.preventDefault();
      e.stopImmediatePropagation();
    };
    window.addEventListener("pointerdown", outside, true);
    window.addEventListener("keydown", esc, true);
    const unmenu = menuOpened(() => (keyList = null));
    return () => {
      window.removeEventListener("pointerdown", outside, true);
      window.removeEventListener("keydown", esc, true);
      unmenu();
    };
  });
  function toBody(node: HTMLElement): { destroy(): void } {
    document.body.append(node);
    return { destroy: () => node.remove() };
  }

  function rowDouble(e: MouseEvent): void {
    if (e.button !== 0 || busy || drag) return;
    const head = beatHead(map, tickAt(e));
    const there = lane.chords.find((c) => c.tick === head);
    openPicker(head, there?.id ?? null);
  }

  // ---- The menus ----

  /** The keys tracks that are not drums: what 「ノートから読む」 and 「コードについて行く」 take. */
  const readable = $derived(tracks.filter((tr) => tr.kind.kind === "keys" && !trackDrums(tr)));
  function readRows(): MenuEntry[] {
    return readable.map((tr) => ({
      kind: "row",
      label: "track.label",
      text: t("track.label", { number: tracks.indexOf(tr) + 1, name: tr.name }),
      usable: !busy && tr.clips.length > 0,
      run: () => void send({ type: "readChords", track: tr.id }),
    }));
  }
  function laneRows(tick: number): MenuEntry[] {
    const beat = beatHead(map, tick);
    const bar = map.meterAt(tick).barTick;
    return [
      { kind: "row", label: "menu.writeChord", usable: !busy, run: () => openPicker(beat, lane.chords.find((c) => c.tick === beat)?.id ?? null) },
      { kind: "row", label: "menu.addKeyChange", usable: !busy, run: () => openKeys(bar, lane.keys.find((k) => k.tick === bar)?.id ?? null) },
      { kind: "separator" },
      { kind: "row", label: "menu.readChords", usable: !busy && readable.length > 0, run: () => {}, sub: readRows() },
    ];
  }
  function rowMenu(e: MouseEvent): void {
    e.preventDefault();
    if (drag) return;
    openContextMenu(e.clientX, e.clientY, laneRows(tickAt(e)));
  }
  function itemMenu(e: MouseEvent, item: Item, tick: number): void {
    e.preventDefault();
    e.stopPropagation();
    if (drag) return;
    pickTimeline();
    if (!isSelected(item)) send({ type: "selectTimeline", target: item });
    const change: MenuEntry =
      item.kind === "chord"
        ? { kind: "row", label: "menu.changeChord", usable: !busy, run: () => openPicker(tick, item.id) }
        : { kind: "row", label: "menu.changeKeyChange", usable: !busy, run: () => openKeys(tick, item.id) };
    openContextMenu(e.clientX, e.clientY, [
      change,
      { kind: "separator" },
      { kind: "row", label: "menu.delete", op: "menu.delete", key: t("key.delete"), usable: !busy, run: () => send({ type: "deleteTimeline", target: item }) },
      { kind: "separator" },
      ...laneRows(tickAt(e)),
    ]);
  }


  const readingBox = $derived.by(() => {
    if (!reading || !drag?.moved) return null;
    const off = metrics.px("part.reading.offset");
    return { left: reading.x - off - readingW, top: reading.y - off - readingH };
  });
</script>

<div
  class="chords"
  role="presentation"
  bind:this={row}
  onpointerdown={rowDown}
  ondblclick={rowDouble}
  oncontextmenu={rowMenu}
  data-test="chords-row"
>
  {#if shown?.moved}
    <div class="from" style:left="{tickToX(view, shown.tick)}px" style:width="{shown.width}px"></div>
  {/if}
  {#each cells as c (c.tick)}
    <div class="cell" style:left="{c.x}px" style:max-width="{c.w}px">
      {#if c.key && !sameItem(moving?.item, { kind: "keyChange", id: c.key.id })}
        {@const item = { kind: "keyChange", id: c.key.id } as const}
        <span
          class="item key m-lbl"
          class:selected={isSelected(item) || sameItem(shown?.item, item)}
          role="presentation"
          onpointerdown={(e) => down(e, item, c.key!.tick)}
          ondblclick={(e) => {
            e.stopPropagation();
            openKeys(c.key!.tick, c.key!.id);
          }}
          oncontextmenu={(e) => itemMenu(e, item, c.key!.tick)}
          data-test="key-change">{keyText(c.key)}</span
        >
      {/if}
      {#if c.chord && !sameItem(moving?.item, { kind: "chord", id: c.chord.id })}
        {@const item = { kind: "chord", id: c.chord.id } as const}
        <span
          class="item m-num"
          class:selected={isSelected(item) || sameItem(shown?.item, item)}
          role="presentation"
          onpointerdown={(e) => down(e, item, c.chord!.tick)}
          ondblclick={(e) => {
            e.stopPropagation();
            openPicker(c.chord!.tick, c.chord!.id);
          }}
          oncontextmenu={(e) => itemMenu(e, item, c.chord!.tick)}
          data-test="lane-chord">{chordText(c.chord.chord)}</span
        >
      {/if}
    </div>
  {/each}
  {#if moving}
    <div class="cell" style:left="{moving.x}px">
      <span class="item selected" class:key={moving.item.kind === "keyChange"} class:m-lbl={moving.item.kind === "keyChange"} class:m-num={moving.item.kind === "chord"}
        >{moving.text}</span
      >
    </div>
  {/if}
  {#if readingBox && drag}
    <div class="m-num reading" style:left="{readingBox.left}px" style:top="{readingBox.top}px" bind:clientWidth={readingW} bind:clientHeight={readingH} data-test="chord-reading">
      {positionText(drag.toTick, map)}
    </div>
  {/if}
</div>
{#if picker}
  <ChordPicker at={picker} chord={pickerChord} keyName={pickerKey} onpick={chosen} onclose={() => (picker = null)} />
{/if}
{#if keyList && listScale}
  <div
    class="key-list"
    style:left="{keyList.x}px"
    style:top="{keyList.y}px"
    style:max-height="{Math.max(0, window.innerHeight - keyList.y)}px"
    use:toBody
    bind:this={listBox}
    data-test="key-change-list"
  >
    <ScaleMenu scale={listScale} onpick={keyPicked} />
  </div>
{/if}

<style>
  .chords {
    position: relative;
    height: var(--size-row);
    flex-shrink: 0;
    background: var(--color-gray-3);
    border-bottom: var(--line-hair) solid var(--color-line-thin);
    touch-action: none;
  }
  .cell {
    position: absolute;
    z-index: 2;
    top: var(--space-1);
    display: flex;
    gap: var(--space-1);
    overflow: hidden;
    white-space: nowrap;
  }
  .item {
    position: relative;
    box-sizing: border-box;
    padding: 0 var(--space-1);
    border-left: var(--line-mark) solid var(--color-gray-7);
    color: var(--color-gray-10);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    cursor: default;
  }
  .item.key {
    color: var(--color-gray-8);
  }
  .item.selected {
    border-left-color: var(--color-accent-ink);
    background: var(--color-gray-4);
  }
  .from {
    position: absolute;
    z-index: 1;
    top: var(--space-1);
    height: var(--text-s-line-height);
    box-sizing: border-box;
    border: var(--line-hair) solid var(--color-gray-7);
    pointer-events: none;
  }
  .reading {
    position: absolute;
    z-index: 10;
    height: var(--part-reading-height);
    padding: 0 var(--part-reading-pad-x);
    display: flex;
    align-items: center;
    background: var(--color-gray-0);
    border: var(--line-hair) solid var(--color-gray-8);
    color: var(--color-gray-10);
    white-space: nowrap;
    pointer-events: none;
  }
  /* Stacking: the same as the lists of the 「選んだノート」 panel. */
  .key-list {
    position: fixed;
    z-index: 40;
    display: flex;
    flex-direction: column;
  }
</style>
