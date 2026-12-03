<!-- 「残したミックス ▾」 at the head of the mixer band: opens the list of mixSnapshots.svelte.ts under it. Shown only
     in the room the other parts leave, folding before 「ミュートのセット ▾」 (fold.ts); then 「トラック ▸ 残したミックス ▸」 is the way in. -->
<script lang="ts">
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import Button from "../../parts/Button.svelte";
  import { openContextMenu } from "../../parts/menu/contextMenu.svelte";
  import { watchFold } from "./fold";
  import { mixSnapshotEntries } from "./mixSnapshots.svelte";

  let ruler = $state<HTMLElement>();
  let slot = $state<HTMLElement>();
  let fits = $state(true);

  $effect(() => {
    const row = ruler?.parentElement;
    if (!row || !ruler) return;
    return watchFold(row, ruler, 1, (next) => {
      if (next !== fits) fits = next;
    });
  });

  function open(): void {
    if (!slot) return;
    const r = slot.getBoundingClientRect();
    openContextMenu(r.left, r.bottom, mixSnapshotEntries(current.state!, send, { x: r.left, y: r.bottom }));
  }
</script>

<span class="ruler" aria-hidden="true" data-fold-ruler="1" bind:this={ruler}><Button>{t("mixer.mixSnapshots")}</Button></span>
{#if fits}
  <span class="slot" data-test="mix-snapshots" data-fold bind:this={slot}><Button onclick={open} test="mix-snapshots-button">{t("mixer.mixSnapshots")}</Button></span>
{/if}

<style>
  .ruler {
    position: absolute;
    visibility: hidden;
    pointer-events: none;
  }
  .slot {
    flex-shrink: 0;
    display: flex;
  }
</style>
