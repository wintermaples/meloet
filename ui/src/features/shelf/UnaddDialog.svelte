<!-- Removing sounds added later. Rust puts it up when the open song uses the file 「（名前）を外す」 was chosen for; it names the tracks.
     The frame is the MIDI question's (spec 2 "Dialog"). Esc is Rust's back (nothing is removed); Enter is the bright button 「外す」 (commands/keydown.ts). -->
<script lang="ts">
  import { movableDialog } from "../../parts/dialogMove";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import Button from "../../parts/Button.svelte";
  import { metrics } from "../../state/metrics.svelte";
  import { addedFileName, unaddTracksLine } from "./unadd";

  const state = $derived(current.state);
  const ask = $derived(state?.shelf.unadd.ask ?? null);
  const tracks = $derived(state ? unaddTracksLine(state) : null);
</script>

{#if ask}
  <div class="place">
    <div class="lead"></div>
    <div class="dialog" role="dialog" aria-label={t("unadd.title")} data-test="unadd-ask" style:color-scheme={metrics.colorScheme} use:movableDialog>
      <div class="head" data-dialog-head><span class="title">{t("unadd.title")}</span></div>
      <div class="body">
        <p>{t("unadd.body", { name: addedFileName(ask.file) })}</p>
        {#if tracks}<p data-test="unadd-tracks">{tracks}</p>{/if}
        <p class="after">{t("unadd.after")}</p>
      </div>
      <div class="foot">
        <Button test="unadd-cancel" onclick={() => send({ type: "cancelRemoveAddedFile" })}>{t("button.cancel")}</Button>
        <Button primary test="unadd-confirm" onclick={() => send({ type: "confirmRemoveAddedFile", file: ask.file })}>{t("button.remove")}</Button>
      </div>
    </div>
    <div class="lead"></div>
  </div>
{/if}

<style>
  .place {
    position: absolute;
    inset: 0;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: var(--part-dialog-margin) 0;
  }
  .lead {
    flex: 1 1 0;
  }
  .dialog {
    flex-shrink: 0;
    pointer-events: auto;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    width: var(--part-dialog-width);
    max-height: 100%;
    background: var(--color-gray-3);
    border: var(--line-hair) solid var(--color-gray-8);
    border-radius: var(--radius-1);
    color: var(--color-gray-9);
    font-family: var(--font-sans);
    font-size: var(--text-s-size);
    line-height: var(--text-s-line-height);
    font-weight: var(--text-s-weight-400);
  }
  .head {
    flex-shrink: 0;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    height: var(--part-dialog-head);
    padding: 0 var(--space-4);
    border-bottom: var(--line-hair) solid var(--color-gray-6);
    white-space: nowrap;
    overflow: hidden;
    cursor: move;
  }
  .head:hover {
    background: var(--color-gray-4);
  }
  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--color-gray-10);
    font-weight: var(--text-s-weight-600);
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-4);
    overflow-wrap: anywhere;
  }
  .body p {
    margin: 0;
  }
  .after {
    color: var(--color-gray-8);
  }
  .foot {
    flex-shrink: 0;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--space-2);
    height: var(--part-dialog-foot);
    padding: 0 var(--space-4);
    border-top: var(--line-hair) solid var(--color-gray-6);
  }
</style>
