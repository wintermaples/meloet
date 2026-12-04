<!-- The section lane of the arrange (spec 3): a box for every section, with the name and the color of its marker.
     Holding a box and moving sideways moves the whole section, on every track, to the place between two boxes that the dotted line shows
     (one intent on release; a gray.7 border at the original place; Esc puts it back); with Alt it is a copy. A press without a move sends
     the song there: at the end of the bar while it plays (the box waits with an accent border), at once when stopped. A box whose ends are
     not heads of bars does not move. The right-click menu names it, colors it and opens 「並べかえの試し聞き」. Plain HTML, as the lyrics
     lane. -->
<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import type { SectionBoxView, SectionLaneView } from "../../bridge";
  import { send } from "../../state/app.svelte";
  import { t } from "../../text";
  import type { TempoMap } from "../../time/tempoMap";
  import { tickToX, xToTick, type View } from "../../geom/lanes";
  import { openContextMenu } from "../../parts/menu/contextMenuState.svelte";
  import { metrics } from "../../state/metrics.svelte";
  import { dragReading, holdPointer, onDragCancel } from "../../state/drag.svelte";
  import { positionText } from "../../time/position";
  import { TRACK_COLORS } from "../tracks";
  import { boxColor, dropAt, dropPlaces, moveCommand, type DropPlace } from "./sectionLane";
  import { openSectionOrder } from "./sectionOrder.svelte";

  interface Props {
    view: View;
    map: TempoMap;
    lane: SectionLaneView;
    /** While recording or during count-in: nothing changes (the core accepts nothing either). */
    busy: boolean;
  }
  let { view, map, lane, busy }: Props = $props();

  let row = $state<HTMLElement>();
  const xOf = (e: MouseEvent) => e.clientX - row!.getBoundingClientRect().left;

  interface Drag {
    box: SectionBoxView;
    downX: number;
    moved: boolean;
    place: DropPlace | null;
    copy: boolean;
  }
  let drag = $state<Drag | null>(null);

  const places = $derived(dropPlaces(lane.boxes));
  /** Another order is heard: the boxes stay where they are. */
  const fixed = $derived(busy || lane.heard !== null);

  const shown = $derived(
    lane.boxes
      .map((b) => {
        const x = tickToX(view, b.from);
        return { ...b, x, w: Math.max(0, tickToX(view, b.to) - x) };
      })
      .filter((b) => b.x + b.w > 0 && b.x < view.width),
  );

  function down(e: PointerEvent, box: SectionBoxView): void {
    if (e.button !== 0) return;
    e.stopPropagation();
    drag = { box, downX: xOf(e), moved: false, place: null, copy: e.altKey };
    letGo?.();
    letGo = holdPointer(row!, e, { move, end: (how, ev) => (how === "up" && ev ? up(ev) : cancel()) });
  }
  let letGo: (() => void) | null = null;
  function move(e: PointerEvent): void {
    const d = drag;
    if (!d) return;
    const x = xOf(e);
    const moved = !fixed && d.box.bars !== null && (d.moved || Math.abs(x - d.downX) >= metrics.px("space.1"));
    if (!moved) return;
    const place = dropAt(places, xToTick(view, x));
    drag = { ...d, moved, place, copy: e.altKey };
    dragReading.text = place ? positionText(place.tick, map) : null;
  }
  function unread(): void {
    if (drag?.moved) dragReading.text = null;
  }
  function up(e: PointerEvent): void {
    letGo?.();
    letGo = null;
    const d = drag;
    unread();
    drag = null;
    if (!d) return;
    if (!d.moved) {
      if (!busy) send({ type: "jumpToSection", marker: d.box.marker });
      return;
    }
    const command = moveCommand(d.box, d.place, e.altKey);
    if (command) send(command);
  }
  function cancel(): boolean {
    letGo?.();
    letGo = null;
    if (!drag) return false;
    unread();
    drag = null;
    return true;
  }
  onMount(() => onDragCancel(cancel));
  onDestroy(() => {
    letGo?.();
    unread();
  });

  function orderAt(e: MouseEvent): void {
    const r = row!.getBoundingClientRect();
    openSectionOrder(lane.boxes, { x: e.clientX, y: r.bottom });
  }
  function boxMenu(e: MouseEvent, box: SectionBoxView): void {
    e.preventDefault();
    e.stopPropagation();
    if (drag) return;
    const usable = !fixed;
    const color = (n: number | null) => () => send({ type: "setSectionColor", marker: box.marker, color: n });
    openContextMenu(e.clientX, e.clientY, [
      { kind: "row", label: "menu.renameMarker", usable, run: () => send({ type: "openMarkerName", id: box.marker }) },
      {
        kind: "row",
        label: "menu.trackColor",
        usable,
        run: () => {},
        sub: [
          ...TRACK_COLORS.map((n) => ({
            kind: "row" as const,
            label: "menu.colorNumber" as const,
            text: t("menu.colorNumber", { number: n }),
            usable,
            checked: box.color === n,
            swatch: n,
            run: color(n),
          })),
          { kind: "row" as const, label: "menu.sectionNoColor" as const, usable, checked: box.color === null, run: color(null) },
        ],
      },
      { kind: "separator" },
      { kind: "row", label: "menu.sectionOrder", usable: !busy, run: () => orderAt(e) },
    ]);
  }
  function rowMenu(e: MouseEvent): void {
    e.preventDefault();
    if (drag) return;
    openContextMenu(e.clientX, e.clientY, [{ kind: "row", label: "menu.sectionOrder", usable: !busy, run: () => orderAt(e) }]);
  }

  const fromBox = $derived.by(() => {
    const d = drag;
    if (!d?.moved) return null;
    const x = tickToX(view, d.box.from);
    return { x, w: tickToX(view, d.box.to) - x };
  });
  const lineX = $derived(drag?.moved && drag.place ? tickToX(view, drag.place.tick) : null);
</script>

<div
  class="sections"
  role="presentation"
  bind:this={row}
  oncontextmenu={rowMenu}
  data-test="sections-row"
>
  {#each shown as b (b.marker)}
    <span
      class="box"
      class:still={b.bars === null}
      class:waiting={lane.jump?.marker === b.marker}
      class:held={drag?.moved && drag.box.marker === b.marker}
      role="presentation"
      style:left="{b.x}px"
      style:width="{b.w}px"
      style:border-left-color={boxColor(b.color)}
      onpointerdown={(e) => down(e, b)}
      oncontextmenu={(e) => boxMenu(e, b)}
      data-test="section-box">{b.name}</span
    >
  {/each}
  {#if fromBox}
    <div class="from" style:left="{fromBox.x}px" style:width="{fromBox.w}px"></div>
  {/if}
  {#if lineX !== null}
    <div class="drop" class:copy={drag?.copy} style:left="{lineX}px" data-test="section-drop"></div>
  {/if}
</div>

<style>
  .sections {
    position: relative;
    height: var(--size-row);
    flex-shrink: 0;
    background: var(--color-gray-3);
    border-bottom: var(--line-hair) solid var(--color-line-thin);
    touch-action: none;
  }
  .box {
    position: absolute;
    z-index: 2;
    top: var(--space-1);
    bottom: var(--space-1);
    box-sizing: border-box;
    display: flex;
    align-items: center;
    padding: 0 var(--space-1);
    background: var(--color-gray-4);
    border: var(--line-hair) solid var(--color-line-thin);
    border-left: var(--line-mark) solid var(--color-gray-7);
    color: var(--color-gray-10);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    cursor: default;
  }
  .box.still {
    color: var(--color-gray-8);
  }
  .box.waiting {
    border-top-color: var(--color-accent-ink);
    border-right-color: var(--color-accent-ink);
    border-bottom-color: var(--color-accent-ink);
  }
  .box.held {
    background: var(--color-gray-5);
  }
  /* The original place while it is dragged. */
  .from {
    position: absolute;
    z-index: 3;
    top: var(--space-1);
    bottom: var(--space-1);
    box-sizing: border-box;
    border: var(--line-hair) solid var(--color-gray-7);
    pointer-events: none;
  }
  /* Where it goes. */
  .drop {
    position: absolute;
    z-index: 4;
    top: 0;
    bottom: 0;
    border-left: var(--line-mark) dotted var(--color-accent-ink);
    pointer-events: none;
  }
</style>
