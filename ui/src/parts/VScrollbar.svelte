<!-- The vertical bar of the strips (spec 2 "Scroll bar"; HScrollbar.svelte turned vertical). Drawn over the right end of the strips, taking no space.
     Not shown when everything fits. Esc during a handle drag goes back to where it was before moving. -->
<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { dragTo, pageTo, thumbOf, type ScrollBox } from "./scrollbar";
  import { metrics } from "../state/metrics.svelte";
  import { holdPointer, onDragCancel } from "../state/drag.svelte";

  /** test: the data-test name (the vertical bar of the arrange is also this part). */
  let {
    total,
    visible,
    offset,
    onscroll,
    test = "mixer-vscrollbar",
  }: { total: number; visible: number; offset: number; onscroll: (offset: number) => void; test?: string } = $props();

  const minLength = $derived(metrics.px("part.scrollbar.width"));
  const box: ScrollBox = $derived({ view: visible, content: total, top: offset });
  const thumb = $derived(thumbOf(box, minLength));

  let bar = $state<HTMLDivElement>();
  let dragging = $state(false);
  let drag: { y: number; offset: number; box: ScrollBox; letGo: () => void } | null = null;

  function onThumbDown(e: PointerEvent): void {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    // A handle that went away (everything fits now) just ends the drag, as in HScrollbar.
    const letGo = holdPointer(e.currentTarget as HTMLElement, e, { move: onThumbMove, end: onThumbUp });
    drag = { y: e.clientY, offset, box, letGo };
    dragging = true;
  }
  function onThumbMove(e: PointerEvent): void {
    // No button down: the release was not seen, as in HScrollbar.
    if (drag && e.buttons === 0) onThumbUp();
    else if (drag) onscroll(dragTo(drag.box, drag.offset, e.clientY - drag.y, minLength));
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
    e.stopPropagation();
    if (e.button !== 0 || !bar) return;
    e.preventDefault();
    onscroll(pageTo(box, e.clientY - bar.getBoundingClientRect().top, minLength));
  }
</script>

{#if thumb}
  <!-- Mouse only. The strips box itself takes the wheel. -->
  <div class="vbar" role="presentation" aria-hidden="true" bind:this={bar} onpointerdown={onBarDown} data-test={test}>
    <div
      role="presentation"
      class="thumb"
      class:dragging
      style:height="{thumb.length}px"
      style:transform="translateY({thumb.offset}px)"
      onpointerdown={onThumbDown}
    ></div>
  </div>
{/if}

<style>
  .vbar {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    z-index: 5;
    width: var(--part-scrollbar-width);
    background: var(--color-gray-3);
    border-left: var(--line-hair) solid var(--color-line-thin);
  }
  .thumb {
    width: 100%;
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
