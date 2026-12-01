<!-- The row of 「弾き直し」, under the row of the takes (round 14 N2; the sample of the proposal card N2). 24 high. Only while what was just
     played along with the song would replace notes of the clip shown: the roll draws the notes that would go as faint notes and the played
     notes as frames (Roll, noteDiff.ts), and 「さっきのを、弾き直しとして入れる」 puts them in (one step). -->
<script lang="ts">
  import { songBusy } from "../../keys/attach";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";

  const app = $derived(current.state!);
  const usable = $derived(app.pianoRoll.replay !== null && app.transport.replay.canPutPlayed && !songBusy(app));
</script>

{#if usable}
  <div class="replay" data-test="pr-replay-row">
    <span class="m-lbl">{t("transport.replay")}</span>
    <button class="m-btn on" data-test="pr-replay-put" onclick={() => send({ type: "replayPlayed" })}>{t("replay.putPlayed")}</button>
  </div>
{/if}

<style>
  .replay {
    height: var(--size-row);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-3);
    background: var(--color-gray-3);
    border-bottom: var(--line-hair) solid var(--color-gray-6);
    white-space: nowrap;
    overflow: hidden;
  }
  .m-btn {
    height: var(--part-toggle-size);
    flex-shrink: 0;
  }
</style>
