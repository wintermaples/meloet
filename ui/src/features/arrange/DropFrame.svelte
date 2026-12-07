<!-- The frame where audio files will go while they are dragged in (spec 3 (29-A): 「持ってきている間、入る所に gray.7 の枠」, mock F7-AudioDrop).
     Laid over the arrange clip area (.lanes). Inside the frame, the name of the first file (with several, 「… ほか 7」).
     The length is not known yet, so it is two bars wide (128 px in the mock). Registers the page place → drop target function with fileDrag (the same function on drop),
     and the one for the notes a plugin dragged out with pluginDrop (no frame). -->
<script lang="ts">
  import type { DropMode, TrackView } from "../../bridge";
  import { current } from "../../state/app.svelte";
  import { t } from "../../text";
  import type { TempoMap } from "../../time/tempoMap";
  import { nearestBeatTick } from "../../time/bars";
  import { type LaneDims, type View } from "../../geom/lanes";
  import { dropFrameBox, dropTarget, notesTarget, type DropTarget } from "./audioClipGeom";
  import { dropFramed, dropModeFor, fileDrag, midiDropTarget, overDropArea, setDropArea, setDropResolver } from "./fileDrag.svelte";
  import { setNotesResolver, type NotesPlace } from "./pluginDrop";
  import { materialDrag } from "../shelf";
  import { TICKS_PER_QUARTER } from "../../time/ticks";

  let {
    view,
    dims,
    tracks,
    map,
    perBar,
    tracksBottom,
  }: { view: View; dims: LaneDims; tracks: readonly TrackView[]; map: TempoMap; perBar: number; tracksBottom: number } = $props();

  let root = $state<HTMLElement>();
  const drop = $derived(current.state!.workspace.fileDrop);

  /** Page place → where it goes inside the clip area. 「別々のトラックに」 makes a new track even over a vocal track. */
  function targetAt(pageX: number, pageY: number, mode: DropMode): DropTarget {
    const r = root?.getBoundingClientRect();
    const x = Math.min(Math.max(pageX - (r?.left ?? 0), 0), view.width);
    const y = pageY - (r?.top ?? 0);
    const target = dropTarget(view, dims, tracks, x, y, (tick) => nearestBeatTick(map, tick));
    return mode === "separate" ? { ...target, track: null, row: tracks.length } : target;
  }

  /** Page place → where the notes a plugin dragged out go; null outside the visible clip area. */
  function notesAt(pageX: number, pageY: number): NotesPlace | null {
    if (!root || !overDropArea(pageX, pageY)) return null;
    const r = root.getBoundingClientRect();
    return notesTarget(view, dims, tracks, pageX - r.left, pageY - r.top, (tick) => map.meterAt(tick).barTick);
  }

  $effect(() => setDropResolver((x, y, mode) => targetAt(x, y, mode)));
  $effect(() => setNotesResolver((x, y) => notesAt(x, y)));
  $effect(() => setDropArea(() => (root ? (root.closest("[data-gl-clip]") ?? root).getBoundingClientRect() : null)));
  $effect(() => {
    if (!drop) fileDrag.at = null;
  });

  /** A material of the shelf held over the arrange goes in a row as one audio file does, as long as it is (two bars when not known). */
  const materialFrame = $derived.by(() => {
    const at = materialDrag.at;
    if (materialDrag.material === null || !at || !root) return null;
    const seen = (root.closest("[data-gl-clip]") ?? root).getBoundingClientRect();
    if (at.x < seen.left || at.x >= seen.right || at.y < seen.top || at.y >= seen.bottom) return null;
    const ticks = materialDrag.quarters === null ? 2 * perBar : Math.max(1, materialDrag.quarters * TICKS_PER_QUARTER);
    const box = dropFrameBox(view, dims, targetAt(at.x, at.y, "inRow"), tracks.length, ticks, tracksBottom);
    return { box, name: materialDrag.name };
  });

  const frame = $derived.by(() => {
    if (materialFrame) return materialFrame;
    const at = fileDrag.at;
    if (!drop || !dropFramed(drop) || !at || !root) return null;
    // Show no frame outside the visible clip area (the vertical scroll box).
    const seen = (root.closest("[data-gl-clip]") ?? root).getBoundingClientRect();
    if (at.x < seen.left || at.x >= seen.right || at.y < seen.top || at.y >= seen.bottom) return null;
    const audioTarget = targetAt(at.x, at.y, dropModeFor(drop.audio, at.x, window.innerWidth));
    // A MIDI file goes on new keys tracks from the head of the bar (Rust floors the tick to it).
    const target = drop.audio === 0 ? midiDropTarget(map, audioTarget.tick, tracks.length) : audioTarget;
    const box = dropFrameBox(view, dims, target, tracks.length, 2 * perBar, tracksBottom);
    const name = drop.audio > 1 ? t("drop.frameMore", { file: drop.name, more: drop.audio - 1 }) : drop.name;
    return { box, name };
  });
</script>

<div class="host" bind:this={root}>
  {#if frame}
    <div
      class="frame"
      data-test="drop-frame"
      style:left="{frame.box.x0}px"
      style:top="{frame.box.y0}px"
      style:width="{frame.box.x1 - frame.box.x0}px"
      style:height="{frame.box.y1 - frame.box.y0}px"
    >
      <span class="m-lbl name">{frame.name}</span>
    </div>
  {/if}
</div>

<style>
  .host {
    position: absolute;
    inset: 0;
    z-index: 3;
    pointer-events: none;
  }
  .frame {
    position: absolute;
    box-sizing: border-box;
    border: var(--line-hair) solid var(--color-gray-7);
  }
  /* The name may stick out of the frame (「ドラム キック.wav ほか 7」 in mock F7-AudioDrop). */
  .name {
    display: block;
    padding: 0 var(--space-1);
    white-space: nowrap;
  }
</style>
