<!-- The 「歌詞」 lane of the arrange, right under the ruler (spec 3 V1). A line is its text at its tick; its box reaches to the next
     line (the last one 4 bars), and a text longer than that is cut with 「…」. The look of the marker row: a chosen line has an accent line on
     the left and a gray.4 background.
     Pressing a line chooses it (Delete then removes it, keys.ts). Double-clicking an empty place opens a text box at the head of that bar
     (a line already there opens that line instead); double-clicking a line opens its text. Enter keeps, Esc or pressing elsewhere drops; an
     empty text keeps nothing. Holding a line and moving sideways moves it to the grid (one intent on release; a gray.7 border at the
     original place, the reading in place; Esc puts it back). The right-click menu has 「歌詞を貼る…」: a box for many lines. -->
<script lang="ts">
  import { onDestroy, onMount, tick as nextTick } from "svelte";
  import { LYRIC_CHARS_MAX, type LyricView, type TimelineRef } from "../../bridge";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import type { TempoMap } from "../../time/tempoMap";
  import { tickToX, xToTick, type View } from "../../geom/lanes";
  import { lineEnd } from "./lyrics";
  import { openContextMenu } from "../../parts/menu/contextMenuState.svelte";
  import { metrics } from "../../state/metrics.svelte";
  import { dragReading, holdPointer, onDragCancel } from "../../state/drag.svelte";
  import { positionText } from "../../time/position";
  import LyricsPasteBox from "./LyricsPasteBox.svelte";
  import { pickTimeline } from "../../state/pick";
  import { charLimit } from "../../parts/charLimit";

  interface Props {
    view: View;
    map: TempoMap;
    lyrics: LyricView[];
    selected: TimelineRef | null;
    /** While recording or during count-in: nothing changes (the core accepts nothing either). */
    busy: boolean;
    /** The grid lines in view: where a moved line goes. */
    snap: (tick: number) => number;
  }
  let { view, map, lyrics, selected, busy, snap }: Props = $props();

  const selectedId = $derived(selected?.kind === "lyric" ? selected.id : null);

  let row = $state<HTMLElement>();
  const xOf = (e: MouseEvent) => e.clientX - row!.getBoundingClientRect().left;
  const tickAt = (e: MouseEvent) => Math.max(0, Math.round(xToTick(view, xOf(e))));

  interface Drag {
    id: number;
    tick: number;
    toTick: number;
    downX: number;
    moved: boolean;
    width: number;
  }
  let drag = $state<Drag | null>(null);
  /** The look kept after release until core's answer (so the line does not jump back for a moment): only while it is still at its old place. */
  let pending = $state.raw<{ drag: Drag; rev: number | null } | null>(null);
  const kept = $derived.by(() => {
    const d = pending?.drag;
    return d && lyrics.some((l) => l.id === d.id && l.tick === d.tick) ? d : null;
  });
  $effect(() => {
    const p = pending;
    if (p && (!kept || (p.rev !== null && current.rev >= p.rev))) pending = null;
  });
  const shown = $derived(drag ?? kept);
  let reading = $state<{ x: number; y: number } | null>(null);
  let readingW = $state(0);
  let readingH = $state(0);

  const lines = $derived(
    lyrics
      .map((l, i) => {
        const x = tickToX(view, shown?.moved && shown.id === l.id ? shown.toTick : l.tick);
        const w = tickToX(view, lineEnd(lyrics, i, map)) - tickToX(view, l.tick);
        return { ...l, x, w: Math.max(0, w) };
      })
      .filter((l) => l.x + l.w > 0 && l.x < view.width),
  );

  function down(e: PointerEvent, l: LyricView): void {
    if (e.button !== 0) return;
    e.stopPropagation();
    pickTimeline();
    if (selectedId !== l.id) send({ type: "selectTimeline", target: { kind: "lyric", id: l.id } });
    const el = e.currentTarget as HTMLElement;
    pending = null;
    drag = { id: l.id, tick: l.tick, toTick: l.tick, downX: xOf(e), moved: false, width: el.offsetWidth };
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
    void send({ type: "moveLyric", id: d.id, tick: d.toTick }).then((rev) => {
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
    if (e.button === 0 && selected?.kind === "lyric") send({ type: "selectTimeline", target: null });
  }

  // ---- The text box (only the screen holds it and the text being typed) ----

  /** A new line at the head of a bar, or the text of a line. */
  let box = $state<{ kind: "new"; tick: number } | { kind: "edit"; id: number } | null>(null);
  let draft = $state("");
  let field = $state<HTMLInputElement>();
  let sizerW = $state(0);
  function openBox(next: NonNullable<typeof box>): void {
    pickTimeline();
    box = next;
    draft = next.kind === "edit" ? (lyrics.find((l) => l.id === next.id)?.text ?? "") : "";
    void nextTick().then(() => {
      field?.focus();
      field?.select();
    });
  }
  function closeBox(): void {
    box = null;
  }
  const boxX = $derived.by(() => {
    const b = box;
    if (!b) return null;
    if (b.kind === "new") return tickToX(view, b.tick);
    const l = lyrics.find((x) => x.id === b.id);
    return l ? tickToX(view, l.tick) : null;
  });
  // Counting in, recording, or the line going away closes it.
  $effect(() => {
    if (box && (busy || boxX === null)) closeBox();
  });
  function rowDouble(e: MouseEvent): void {
    if (e.button !== 0 || busy || drag) return;
    const head = map.meterAt(tickAt(e)).barTick;
    const there = lyrics.find((l) => l.tick === head);
    openBox(there ? { kind: "edit", id: there.id } : { kind: "new", tick: head });
  }
  function fieldKey(e: KeyboardEvent): void {
    if (e.isComposing) return;
    const b = box;
    if (!b) return;
    if (e.key === "Enter") {
      closeBox();
      if (draft.trim() !== "") {
        if (b.kind === "new") send({ type: "addLyric", tick: b.tick, text: draft });
        else send({ type: "setLyric", id: b.id, text: draft });
      }
    } else if (e.key === "Escape") {
      closeBox();
    } else {
      return;
    }
    e.preventDefault();
    e.stopPropagation();
  }

  // ---- 「歌詞を貼る…」 ----

  let paste = $state<{ tick: number; x: number; y: number } | null>(null);
  $effect(() => {
    if (paste && busy) paste = null;
  });
  function openPaste(e: MouseEvent, tick: number): void {
    const r = row!.getBoundingClientRect();
    paste = { tick, x: e.clientX, y: r.bottom };
  }

  function rowMenu(e: MouseEvent): void {
    e.preventDefault();
    if (drag || e.target instanceof HTMLInputElement) return;
    const tick = tickAt(e);
    openContextMenu(e.clientX, e.clientY, [{ kind: "row", label: "menu.pasteLyrics", usable: !busy, run: () => openPaste(e, tick) }]);
  }
  function lineMenu(e: MouseEvent, l: LyricView): void {
    e.preventDefault();
    e.stopPropagation();
    if (drag) return;
    pickTimeline();
    if (selectedId !== l.id) send({ type: "selectTimeline", target: { kind: "lyric", id: l.id } });
    const tick = tickAt(e);
    openContextMenu(e.clientX, e.clientY, [
      { kind: "row", label: "menu.editLyric", usable: !busy, run: () => openBox({ kind: "edit", id: l.id }) },
      { kind: "row", label: "menu.pasteLyrics", usable: !busy, run: () => openPaste(e, tick) },
      { kind: "separator" },
      { kind: "row", label: "menu.delete", op: "menu.delete", key: t("key.delete"), usable: !busy, run: () => send({ type: "deleteTimeline", target: { kind: "lyric", id: l.id } }) },
    ]);
  }

  const readingBox = $derived.by(() => {
    if (!reading || !drag?.moved) return null;
    const off = metrics.px("part.reading.offset");
    return { left: reading.x - off - readingW, top: reading.y - off - readingH };
  });
</script>

<div
  class="lyrics"
  role="presentation"
  bind:this={row}
  onpointerdown={rowDown}
  ondblclick={rowDouble}
  oncontextmenu={rowMenu}
  data-test="lyrics-row"
>
  {#if shown?.moved}
    <div class="from" style:left="{tickToX(view, shown.tick)}px" style:width="{shown.width}px"></div>
  {/if}
  {#each lines as l (l.id)}
    {#if !(box?.kind === "edit" && box.id === l.id)}
      <span
        class="line"
        class:selected={selectedId === l.id || shown?.id === l.id}
        class:m-typable={!busy}
        role="presentation"
        style:left="{l.x}px"
        style:max-width="{l.w}px"
        onpointerdown={(e) => down(e, l)}
        ondblclick={(e) => {
          e.stopPropagation();
          if (!busy) openBox({ kind: "edit", id: l.id });
        }}
        oncontextmenu={(e) => lineMenu(e, l)}
        data-test="lyric-line">{l.text}</span
      >
    {/if}
  {/each}
  {#if box && boxX !== null}
    <div class="naming" style:left="{boxX}px">
      <span class="sizer" aria-hidden="true" bind:clientWidth={sizerW}>{draft}</span>
      <input
        class="text-field"
        type="text"
        spellcheck="false"
        autocomplete="off"
        use:charLimit={LYRIC_CHARS_MAX}
        aria-label={t("arrange.lyrics")}
        data-test="lyric-field"
        style:width="{sizerW}px"
        bind:this={field}
        bind:value={draft}
        onpointerdown={(e) => e.stopPropagation()}
        ondblclick={(e) => e.stopPropagation()}
        onkeydown={fieldKey}
        onblur={closeBox}
      />
    </div>
  {/if}
  {#if readingBox && drag}
    <div class="m-num reading" style:left="{readingBox.left}px" style:top="{readingBox.top}px" bind:clientWidth={readingW} bind:clientHeight={readingH} data-test="lyric-reading">
      {positionText(drag.toTick, map)}
    </div>
  {/if}
</div>
{#if paste}
  <LyricsPasteBox at={paste} {map} onclose={() => (paste = null)} />
{/if}

<style>
  .lyrics {
    position: relative;
    height: var(--size-row);
    flex-shrink: 0;
    background: var(--color-gray-3);
    border-bottom: var(--line-hair) solid var(--color-line-thin);
    touch-action: none;
  }
  .line {
    position: absolute;
    z-index: 2;
    top: var(--space-1);
    box-sizing: border-box;
    padding: 0 var(--space-1);
    border-left: var(--line-mark) solid var(--color-gray-7);
    color: var(--color-gray-10);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    cursor: default;
  }
  .line.selected {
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
  /* The text box: the look of the marker name box. */
  .naming {
    position: absolute;
    z-index: 3;
    top: 0;
    bottom: 0;
    display: flex;
    align-items: center;
    border-left: var(--line-mark) solid var(--color-accent-ink);
  }
  .sizer {
    position: absolute;
    visibility: hidden;
    white-space: pre;
    padding: 0 var(--space-1);
    font-weight: var(--text-s-weight-600);
    border: var(--line-hair) solid transparent;
  }
  .text-field {
    box-sizing: content-box;
    min-width: var(--space-6);
    height: var(--part-toggle-size);
    padding: 0 var(--space-1);
    background: var(--color-gray-0);
    border: var(--line-hair) solid var(--color-gray-10);
    border-radius: var(--radius-1);
    color: var(--color-gray-10);
    font: inherit;
    font-weight: var(--text-s-weight-600);
    outline: none;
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
</style>
