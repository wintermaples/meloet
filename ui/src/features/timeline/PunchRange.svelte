<!-- 「録音の範囲」 on the arrange ruler (spec 3): a red bar under the loop bar, shown while 「パンチ」 is on.
     In the ruler's lower half, Alt + drag draws a range and a drag of an edge changes it, both to the lines the ruler snaps to
     (Shift: no snapping). Only the screen moves while dragging, with a gray.7 border at the old place; one intent on release; Esc cancels.
     It lives inside the ruler and takes its presses before the ruler does (the loop drag and the play line never see them). -->
<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import { tickToX, xToTick, type View } from "../../geom/lanes";
  import { metrics } from "../../state/metrics.svelte";
  import { onDragCancel } from "../../state/drag.svelte";
  import { punchDragRange, startPunchDrag, type PunchDrag, type Span } from "./punchGeom";

  interface Props {
    view: View;
    /** `SongView::punch_range`. */
    range: Span | null;
    /** 「パンチ」. */
    on: boolean;
    /** While recording or during count-in the core takes no range. */
    busy: boolean;
    /** To the lines visible on the ruler. */
    snap: (tick: number) => number;
  }
  let { view, range, on, busy, snap }: Props = $props();

  let layer = $state<HTMLElement>();
  let drag = $state.raw<{ d: PunchDrag; left: number; downX: number; to: Span | null; moved: boolean } | null>(null);
  /** The look kept after release until the core's answer, so the bar does not jump back for a moment. */
  let pending = $state.raw<Span | null>(null);
  $effect(() => {
    void [range?.start, range?.end, on];
    untrack(() => (pending = null));
  });

  const there = $derived(on ? range : null);
  const shown = $derived((drag?.moved ? drag.to : null) ?? pending ?? there);
  const origin = $derived(drag?.moved ? there : null);
  const grab = $derived(metrics.px("part.clip.edge"));
  const box = (r: Span) => ({ left: tickToX(view, r.start), width: tickToX(view, r.end) - tickToX(view, r.start) });

  const tickAt = (x: number, free: boolean) => {
    const at = Math.max(0, xToTick(view, x));
    return free ? Math.round(at) : snap(at);
  };

  function down(e: PointerEvent): void {
    if (e.button !== 0 || busy) return;
    const ruler = e.currentTarget as HTMLElement;
    const rect = ruler.getBoundingClientRect();
    if (e.clientY < rect.top + rect.height / 2) return;
    const x = e.clientX - rect.left;
    const d = startPunchDrag(there, x, tickAt(x, e.shiftKey), e.altKey, (tick) => tickToX(view, tick), grab);
    if (!d) return;
    e.stopPropagation();
    e.preventDefault();
    ruler.setPointerCapture?.(e.pointerId);
    drag = { d, left: rect.left, downX: x, to: null, moved: false };
  }
  function move(e: PointerEvent): void {
    if (!drag) return;
    const x = e.clientX - drag.left;
    if (!drag.moved && Math.abs(x - drag.downX) < metrics.px("space.1")) return;
    drag = { ...drag, moved: true, to: punchDragRange(drag.d, tickAt(x, e.shiftKey)) };
  }
  function up(): void {
    if (!drag) return;
    const to = drag.moved ? drag.to : null;
    drag = null;
    if (!to || (there && to.start === there.start && to.end === there.end)) return;
    pending = to;
    const before = current.rev;
    // If nothing changes, no diff comes, so the look is cleared by the rev of the reply.
    void send({ type: "setPunchRange", start: to.start, end: to.end }).then((rev) => {
      if (rev === before || rev === null) pending = null;
    });
  }
  function cancel(): boolean {
    if (!drag) return false;
    drag = null;
    return true;
  }

  onMount(() => {
    const ruler = layer!.parentElement!;
    const stop = () => void cancel();
    ruler.addEventListener("pointerdown", down, { capture: true });
    ruler.addEventListener("pointermove", move);
    ruler.addEventListener("pointerup", up);
    ruler.addEventListener("pointercancel", stop);
    const off = onDragCancel(cancel);
    return () => {
      ruler.removeEventListener("pointerdown", down, { capture: true });
      ruler.removeEventListener("pointermove", move);
      ruler.removeEventListener("pointerup", up);
      ruler.removeEventListener("pointercancel", stop);
      off();
    };
  });
</script>

<div class="punch" bind:this={layer}>
  {#if origin}
    {@const o = box(origin)}
    <div class="origin" style:left="{o.left}px" style:width="{o.width}px"></div>
  {/if}
  {#if shown}
    {@const b = box(shown)}
    <div
      class="mark"
      role="img"
      aria-label={t("arrange.punchRange")}
      data-test="punch-range"
      style:left="{b.left}px"
      style:width="{b.width}px"
    ></div>
    {#if !busy}
      <div class="edge" data-test="punch-edge-start" style:left="{b.left - grab}px" style:width="{2 * grab}px"></div>
      <div class="edge" data-test="punch-edge-end" style:left="{b.left + b.width - grab}px" style:width="{2 * grab}px"></div>
    {/if}
  {/if}
</div>

<style>
  .punch {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
  }
  /* Right under the loop bar, as high as it. */
  .mark,
  .origin {
    position: absolute;
    top: var(--mock-arrange-loop);
    height: var(--mock-arrange-loop);
    box-sizing: border-box;
  }
  .mark {
    background: var(--color-rec);
  }
  .origin {
    border: var(--line-hair) solid var(--color-gray-7);
  }
  .edge {
    position: absolute;
    top: 50%;
    bottom: 0;
    pointer-events: auto;
    cursor: ew-resize;
  }
</style>
