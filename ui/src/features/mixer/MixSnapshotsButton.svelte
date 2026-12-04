<!-- 「残したミックス ▾」 at the head of the mixer band: opens the list of mixSnapshots.svelte.ts under it. When the row has
     no room it is the first to go into the head's overflow part (shell/LowerBand.svelte). -->
<script lang="ts">
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import Button from "../../parts/Button.svelte";
  import { openContextMenu } from "../../parts/menu/contextMenuState.svelte";
  import { mixSnapshotEntries } from "./mixSnapshots.svelte";

  let slot = $state<HTMLElement>();

  function open(): void {
    if (!slot) return;
    const r = slot.getBoundingClientRect();
    openContextMenu(r.left, r.bottom, mixSnapshotEntries(current.state!, send, { x: r.left, y: r.bottom }));
  }
</script>

<span class="slot" data-test="mix-snapshots" bind:this={slot}><Button onclick={open} test="mix-snapshots-button">{t("mixer.mixSnapshots")}</Button></span>

<style>
  .slot {
    flex-shrink: 0;
    display: flex;
  }
</style>
