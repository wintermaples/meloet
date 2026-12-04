<!-- The head side of the clash map: 「▾ ぶつかり地図」 (pressing it closes the map) and what the map says. Once the song changed
     or the measuring failed, 「はかり直す」; after a change it stands alone (the head is narrow) and its tip says why. -->
<script lang="ts">
  import type { ClashView } from "../../bridge";
  import { tip, tipWhenCut } from "../../parts/tipState.svelte";
  import { send } from "../../state/app.svelte";
  import { t } from "../../text";
  import { headText } from "./clash";

  let { clash, busy }: { clash: ClashView; busy: boolean } = $props();
  const again = $derived(clash.stale || clash.state.kind === "failed");
</script>

<div class="clash-head" data-test="clash-head">
  <button class="m-plain title" aria-expanded="true" data-test="clash-close" onclick={() => send({ type: "closeClash" })}>
    <span>▾</span>
    <span>{t("clash.title")}</span>
  </button>
  {#if !clash.stale}
    <span class="m-lbl said" data-test="clash-said" use:tipWhenCut>{headText(clash)}</span>
  {/if}
  {#if again}
    <button
      class="m-btn m-focus-in again"
      aria-disabled={busy}
      data-test="clash-again"
      use:tip={clash.stale ? headText(clash) : null}
      onclick={() => !busy && send({ type: "showClash", track: clash.track })}>{t("clash.again")}</button
    >
  {/if}
</div>

<style>
  .clash-head {
    box-sizing: border-box;
    height: var(--size-row);
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding-right: var(--space-2);
    background: var(--color-gray-2);
    border-bottom: var(--line-hair) solid var(--color-line-thin);
    white-space: nowrap;
    overflow: hidden;
  }
  .title {
    flex-shrink: 0;
    height: 100%;
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: 0 0 0 var(--space-2);
    cursor: pointer;
  }
  .said {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .again {
    flex-shrink: 0;
    margin-left: auto;
  }
</style>
