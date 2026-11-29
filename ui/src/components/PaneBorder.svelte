<!-- A border the person drags (spec 3, user:2026-11-29): above a lower band (border 0 under the arrange, 1 between the two bands), or the left
     border of the right panel. It takes no room: a strip space.1 deep lies just inside the band or panel it sizes, and its first hair line is
     the hover look of spec 2 (border gray.8) while hovered or held (7-readings). The rules are in panes.svelte.ts. -->
<script lang="ts">
  import { beginPaneDrag, dropPaneDrag, endPaneDrag, heldBorder, movePaneDrag, resetPaneSize, type Border } from "./panes.svelte";

  let { border }: { border: Border } = $props();
</script>

<div class="edge" class:right={border === "right"} class:held={heldBorder() === border}>
  <div
    class="hit"
    role="presentation"
    data-test="pane-border-{border}"
    onpointerdown={(e) => beginPaneDrag(border, e)}
    onpointermove={movePaneDrag}
    onpointerup={endPaneDrag}
    onpointercancel={dropPaneDrag}
    ondblclick={() => resetPaneSize(border)}
  ></div>
</div>

<style>
  .edge {
    position: relative;
    flex-shrink: 0;
    height: 0;
    z-index: 5;
  }
  .edge.right {
    height: auto;
    width: 0;
  }
  .hit {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
    height: var(--space-1);
    cursor: row-resize;
    border-top: var(--line-hair) solid transparent;
  }
  .right .hit {
    right: auto;
    bottom: 0;
    width: var(--space-1);
    height: auto;
    cursor: col-resize;
    border-top: none;
    border-left: var(--line-hair) solid transparent;
  }
  .hit:hover,
  .held .hit {
    border-color: var(--color-gray-8);
  }
</style>
