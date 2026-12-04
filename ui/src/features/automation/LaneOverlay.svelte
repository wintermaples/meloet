<!-- What an open automation lane shows over its line and points: 「上 −3.0 dB」「下 −9.0 dB」 at the top right and bottom right (spec 3 (92-6, 21-B), mock F7-Answers92),
     and the frame of a box (mock R10-AutoEdit 「囲んでえらんだ」; and the stretch the last box chose, architecture 27-4). The lane holds content-visibility, so
     what it holds is drawn under the lanes' canvas: the arrange places this in the layer of the clip names, at the lane's top; AutoLane says what it shows.
     The box has the lane's size and edges, so what is in it sits where it would sit in the lane. It stays while the lane is on the page, so what comes and
     goes inside asks WebKit to repaint only the lane's place (docs/architecture.md 7). -->
<script lang="ts" module>
  export interface LaneOverlayData {
    /** The text of the highest and lowest point, or null (a lane that shows the whole range, or whose value text the screen cannot make). */
    readonly ends: { hi: string; lo: string } | null;
    /** In the lane's coordinates: the box being drawn ("auto-box") or the stretch the last box chose ("auto-range"). */
    readonly frame: { x: number; y: number; w: number; h: number; test: "auto-box" | "auto-range" } | null;
  }
</script>

<script lang="ts">
  import { t } from "../../text";

  let { over, top }: { over: LaneOverlayData; top: number } = $props();
</script>

<div class="lane-over" style:top="{top}px">
  {#if over.ends}
    <span class="m-num m-lbl end top" data-test="auto-range-top">{t("lane.rangeTop", { value: over.ends.hi })}</span>
    <span class="m-num m-lbl end bottom" data-test="auto-range-bottom">{t("lane.rangeBottom", { value: over.ends.lo })}</span>
  {/if}
  {#if over.frame}
    {@const f = over.frame}
    <div class="box-frame" style:left="{f.x}px" style:top="{f.y}px" style:width="{f.w}px" style:height="{f.h}px" data-test={f.test}></div>
  {/if}
</div>

<style>
  /* The lane's box (AutoLane's .auto-lane: size.lane high with a line.hair border at the bottom), drawing nothing itself.
     It cuts what it holds where the lane's content-visibility cut it (a box dragged past the lane's edge). */
  .lane-over {
    position: absolute;
    left: 0;
    right: 0;
    height: var(--size-lane);
    border-bottom: var(--line-hair) solid transparent;
    overflow: hidden;
  }
  .end {
    position: absolute;
    right: var(--space-2);
    white-space: nowrap;
    pointer-events: none;
  }
  .end.top {
    top: 0;
  }
  .end.bottom {
    bottom: 0;
  }
  .box-frame {
    position: absolute;
    z-index: 3;
    border: var(--line-hair) solid var(--color-accent-ink);
    pointer-events: none;
  }
</style>
