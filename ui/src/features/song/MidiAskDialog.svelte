<!-- Whether a MIDI file being brought in takes its tempo and time signature into the song. Rust asks only when they differ from the song's
     where the file goes. The frame is the song dialog's (spec 2 "Dialog"). Esc is Rust's back (nothing goes in); Enter is the bright button 「入れる」 (commands/keydown.ts). -->
<script lang="ts">
  import { movableDialog } from "../../parts/dialogMove";
  import ScrollArea from "../../parts/ScrollArea.svelte";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import Button from "../../parts/Button.svelte";
  import { tempoText } from "../../model/format";
  import { metrics } from "../../state/metrics.svelte";
  import { meterText } from "../../time/position";

  const ask = $derived(current.state?.workspace.midiAsk ?? null);
</script>

{#if ask}
  <div class="place">
    <div class="lead"></div>
    <div class="dialog" role="dialog" aria-label={t("midiAsk.title")} data-test="midi-ask" style:color-scheme={metrics.colorScheme} use:movableDialog>
      <div class="head" data-dialog-head><span class="title">{t("midiAsk.title")}</span></div>
      <ScrollArea data-test="midi-ask-body">
        <div class="body">
          <p>{t("midiAsk.body", { file: ask.file })}</p>
          <p class="m-num" data-test="midi-ask-file">{t("midiAsk.file", { bpm: tempoText(ask.bpm), meter: meterText({ num: ask.num, den: ask.den }) })}</p>
          <p class="m-num" data-test="midi-ask-song">{t("midiAsk.song", { bpm: tempoText(ask.songBpm), meter: meterText({ num: ask.songNum, den: ask.songDen }) })}</p>
          {#if ask.changes > 0}<p class="m-lbl" data-test="midi-ask-changes">{t("midiAsk.changes", { count: ask.changes })}</p>{/if}
        </div>
      </ScrollArea>
      <div class="foot">
        <Button test="midi-ask-cancel" onclick={() => send({ type: "cancelMidiImport" })}>{t("button.cancel")}</Button>
        <Button test="midi-ask-keep" onclick={() => send({ type: "answerMidiImport", ask: ask.id, takeTimeline: false })}>{t("midiAsk.keep")}</Button>
        <Button primary test="midi-ask-take" onclick={() => send({ type: "answerMidiImport", ask: ask.id, takeTimeline: true })}>{t("midiAsk.take")}</Button>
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
  }
  .body p {
    margin: 0;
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
