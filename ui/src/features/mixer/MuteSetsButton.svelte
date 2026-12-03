<!-- 「ミュートのセット ▾」 at the head of the mixer band: opens the list of muteSets.svelte.ts under it. It came after the
     parts the spec shows in that row, so it is shown only in the room they leave (it folds away first); then 「トラック ▸ ミュートのセット ▸」
     is the way in. A hidden copy keeps its width for the fit (fold.ts; 「残したミックス ▾」 folds before it). -->
<script lang="ts">
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import Button from "../../parts/Button.svelte";
  import { openContextMenu } from "../../parts/menu/contextMenu.svelte";
  import { watchFold } from "./fold";
  import { muteSetEntries } from "./muteSets.svelte";

  let ruler = $state<HTMLElement>();
  let slot = $state<HTMLElement>();
  let fits = $state(true);

  $effect(() => {
    const row = ruler?.parentElement;
    if (!row || !ruler) return;
    return watchFold(row, ruler, 0, (next) => {
      if (next !== fits) fits = next;
    });
  });

  function open(): void {
    if (!slot) return;
    const r = slot.getBoundingClientRect();
    openContextMenu(r.left, r.bottom, muteSetEntries(current.state!, send, { x: r.left, y: r.bottom }));
  }
</script>

<span class="ruler" aria-hidden="true" data-fold-ruler="0" bind:this={ruler}><Button>{t("mixer.muteSets")}</Button></span>
{#if fits}
  <span class="slot" data-test="mute-sets" data-fold bind:this={slot}><Button onclick={open} test="mute-sets-button">{t("mixer.muteSets")}</Button></span>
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
