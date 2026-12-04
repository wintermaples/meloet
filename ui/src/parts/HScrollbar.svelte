<!-- The horizontal bar (spec 2 "Scroll bar" laid on its side; spec 3 "Horizontal zoom in and out"). Drawn over the very bottom
     of the track rows or the note area; it takes no space. Not shown when everything fits (visible >= total). Numbers are
     CSS px (the bar is as long as visible). Height 8 (with the line.thin line.hair on top), background gray.3, handle gray.6,
     accent with an accent.ink border on hover, accent.ink while moving, corner 0. The shortest handle is as long as the bar is thick, 8 (the same as the
     vertical bar; spec 7 A-3). Pressing outside the handle moves one screen.
     Esc while dragging the handle goes back to where it was (spec 4). -->
<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { metrics } from "../state/metrics.svelte";
  import { holdPointer, onDragCancel } from "../state/drag.svelte";
  import { dragTo, pageTo, thumbOf, type ScrollBox } from "./scrollbar";

  interface Props {
    /** Width of all the content. */
    total: number;
    /** Width in view. */
    visible: number;
    /** Left end of the part in view (0 to total − visible). */
    offset: number;
    /** The user moved it; the new offset. */
    onscroll: (offset: number) => void;
  }
  let { total, visible, offset, onscroll }: Props = $props();

  const minLength = $derived(metrics.px("part.scrollbar.width"));
  const box: ScrollBox = $derived({ view: visible, content: total, top: offset });
  const thumb = $derived(thumbOf(box, minLength));

  let bar = $state<HTMLDivElement>();
  let dragging = $state(false);
  let drag: { x: number; offset: number; box: ScrollBox; letGo: () => void } | null = null;

  function onThumbDown(e: PointerEvent): void {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    // The view already is where the handle put it, so a handle that went away (everything fits now) just ends the drag.
    const letGo = holdPointer(e.currentTarget as HTMLElement, e, { move: onThumbMove, end: onThumbUp });
    drag = { x: e.clientX, offset, box, letGo };
    dragging = true;
  }

  function onThumbMove(e: PointerEvent): void {
    if (!drag) return;
    // No button down: the release was not seen (let go outside the window). The view stays where the handle put it.
    if (e.buttons === 0) return onThumbUp();
    onscroll(dragTo(drag.box, drag.offset, e.clientX - drag.x, minLength));
  }

  function onThumbUp(): void {
    drag?.letGo();
    drag = null;
    dragging = false;
  }
  onDestroy(onThumbUp);

  onMount(() =>
    onDragCancel(() => {
      if (!drag) return false;
      const back = drag.offset;
      onThumbUp();
      onscroll(back);
      return true;
    }),
  );

  function onBarDown(e: PointerEvent): void {
    // Do not pass the press to what is below (choosing clips, the note area).
    e.stopPropagation();
    if (e.button !== 0 || !bar) return;
    e.preventDefault();
    onscroll(pageTo(box, e.clientX - bar.getBoundingClientRect().left, minLength));
  }

  /** The wheel over the bar moves sideways, even when turned vertically. */
  function onWheel(e: WheelEvent): void {
    const d = e.deltaX !== 0 ? e.deltaX : e.deltaY;
    if (d === 0) return;
    e.preventDefault();
    e.stopPropagation();
    const unit = e.deltaMode === 1 ? metrics.px("size.row") : e.deltaMode === 2 ? visible : 1;
    onscroll(Math.min(Math.max(offset + d * unit, 0), Math.max(0, total - visible)));
  }
</script>

{#if thumb}
  <!-- A mouse-only part. The content area takes the keyboard and the wheel itself. -->
  <div
    class="hbar"
    role="presentation"
    aria-hidden="true"
    bind:this={bar}
    onpointerdown={onBarDown}
    onwheel={onWheel}
    data-testid="hscrollbar"
    data-offset={offset}
    data-total={total}
    data-visible={visible}
  >
    <div
      role="presentation"
      class="thumb"
      class:dragging
      style:width="{thumb.length}px"
      style:transform="translateX({thumb.offset}px)"
      onpointerdown={onThumbDown}
      data-testid="hscrollbar-thumb"
    ></div>
  </div>
{/if}

<style>
  .hbar {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 5;
    height: var(--part-scrollbar-width);
    box-sizing: border-box;
    background: var(--color-gray-3);
    border-top: var(--line-hair) solid var(--color-line-thin);
  }
  .thumb {
    height: 100%;
    background: var(--color-gray-6);
    border-radius: var(--radius-0);
  }
  /* Hovered: an accent face with an accent.ink border; dragged: accent.ink. */
  .thumb:hover {
    background: var(--color-accent);
    box-shadow: inset 0 0 0 var(--line-hair) var(--color-accent-ink);
  }
  .thumb.dragging {
    background: var(--color-accent-ink);
  }
</style>
