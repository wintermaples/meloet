<!-- 「ミュートのセット ▾」 at the head of the mixer band: opens the list of muteSets.svelte.ts under it. When the row has no
     room it goes into the head's overflow part (shell/LowerBand.svelte; 「残したミックス ▾」 goes before it). -->
<script lang="ts">
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import Button from "../../parts/Button.svelte";
  import { openContextMenu } from "../../parts/menu/contextMenuState.svelte";
  import { muteSetEntries } from "./muteSets.svelte";

  let slot = $state<HTMLElement>();

  function open(): void {
    if (!slot) return;
    const r = slot.getBoundingClientRect();
    openContextMenu(r.left, r.bottom, muteSetEntries(current.state!, send, { x: r.left, y: r.bottom }));
  }
</script>

<span class="slot" data-test="mute-sets" bind:this={slot}><Button onclick={open} test="mute-sets-button">{t("mixer.muteSets")}</Button></span>

<style>
  .slot {
    flex-shrink: 0;
    display: flex;
  }
</style>
