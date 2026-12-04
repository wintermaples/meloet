<!-- The time side of the clash map (arrange/clash.ts): under the chosen track's row, a cell for each bar and band, drawn as
     rectangles of one slot of the arrange's arrangeLanes region (no new region). A press or a right click on a cell opens its menu: what it
     says, then the fixes. Resting on a cell shows the same words as a tip. -->
<script lang="ts">
  import type { ClashView, TrackView } from "../../bridge";
  import { glSlot } from "../../gl/slot";
  import { tipOf } from "../../parts/tipState.svelte";
  import { send } from "../../state/app.svelte";
  import type { TempoMap } from "../../time/tempoMap";
  import type { View } from "../../geom/lanes";
  import { openContextMenu } from "../../parts/menu/contextMenuState.svelte";
  import { metrics } from "../../state/metrics.svelte";
  import * as C from "./clash";

  interface Props {
    clash: ClashView;
    tracks: readonly TrackView[];
    view: View;
    map: TempoMap;
    busy: boolean;
  }
  let { clash, tracks, view, map, busy }: Props = $props();

  // The cells stay above the hair line at the foot of the strip.
  const dims: C.StripDims = $derived({ h: metrics.px("size.row") - metrics.px("line.hair"), hair: metrics.px("line.hair") });
  const ready = $derived(clash.state.kind === "ready");
  const rects = $derived(ready ? C.clashRects(view, dims, clash) : []);

  let node = $state<HTMLElement>();
  let hover: C.ClashHit | null = null;
  function hitOf(e: MouseEvent): C.ClashHit | null {
    const r = node!.getBoundingClientRect();
    return C.hitAt(view, dims, clash, e.clientX - r.left, e.clientY - r.top);
  }
  function open(e: MouseEvent): void {
    const hit = ready ? hitOf(e) : null;
    if (hit) openContextMenu(e.clientX, e.clientY, C.cellMenu(clash, map, tracks, hit, !busy, send));
  }
  function context(e: MouseEvent): void {
    e.preventDefault();
    e.stopPropagation();
    open(e);
  }
  const tipText = () => (hover ? C.cellText(clash, map, tracks, hover) : null);
</script>

<div
  class="clash-strip"
  role="presentation"
  bind:this={node}
  use:glSlot={{ kind: "rects", rects }}
  use:tipOf={tipText}
  onpointerdown={(e) => e.stopPropagation()}
  onpointermove={(e) => (hover = ready ? hitOf(e) : null)}
  onpointerleave={() => (hover = null)}
  onclick={(e) => e.button === 0 && open(e)}
  oncontextmenu={context}
  ondblclick={(e) => e.stopPropagation()}
  data-test="clash-strip"
></div>

<style>
  /* The ground of an automation lane, as the band 「いいとこ取り」. */
  .clash-strip {
    position: relative;
    box-sizing: border-box;
    height: var(--size-row);
    background: var(--color-gray-2);
    border-bottom: var(--line-hair) solid var(--color-line-thin);
    touch-action: none;
  }
</style>
