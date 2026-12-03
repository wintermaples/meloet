<!-- 「AI の手伝いの記録」 (no mock; the proposal card). Read only: a row for each track with the share the person made alone,
     the lyrics, the mixer and the settings, and the note an export can write. The frame is the MIDI question's (spec 2 "Dialog").
     Esc and 「閉じる」 close it (commands/keydown.ts, aiRecordBack). -->
<script lang="ts">
  import { movableDialog } from "../../parts/dialogMove";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import Button from "../../parts/Button.svelte";
  import { metrics } from "../../state/metrics.svelte";
  import { aiMarks } from "../../state/aiMarks.svelte";
  import { countsLine, ownPercent, settingsLines, total } from "./aiRecord";

  const state = $derived(current.state);
  const record = $derived(state?.aiHelp.record ?? null);
  const rows = $derived(
    record && state
      ? record.tracks.map((r, i) => {
          const counted = r.vocal ? r.clips : r.notes;
          return {
            id: r.track,
            name: `${i + 1} ${state.song.tracks.find((track) => track.id === r.track)?.name ?? ""}`,
            line: countsLine(counted, r.vocal ? "clips" : "notes"),
            percent: ownPercent(counted),
          };
        })
      : [],
  );
</script>

{#if record}
  <div class="place">
    <div class="lead"></div>
    <div class="dialog" role="dialog" aria-label={t("aiRecord.title")} data-test="ai-record" style:color-scheme={metrics.colorScheme} use:movableDialog>
      <div class="head" data-dialog-head><span class="title">{t("aiRecord.title")}</span></div>
      <div class="body">
        <button
          type="button"
          class="pick"
          role="checkbox"
          aria-checked={aiMarks.on}
          data-test="ai-record-marks"
          onclick={() => (aiMarks.on = !aiMarks.on)}
        >
          <span class="mark" class:on={aiMarks.on}><span class="dot"></span></span>
          <span>{t("aiRecord.marks")}</span>
        </button>
        <div class="rows" data-test="ai-record-rows">
          {#each rows as row (row.id)}
            <div class="row" data-test="ai-record-track">
              <span class="name strong">{row.name}</span>
              <span class="bar" role="img" aria-label={row.percent === null ? "" : t("aiRecord.share", { percent: row.percent })}>
                {#if row.percent !== null}<span class="own" style:width="{row.percent}%"></span>{/if}
              </span>
              <span class="line">{row.line}</span>
            </div>
          {/each}
          {#if total(record.lyrics) > 0}
            {@const percent = ownPercent(record.lyrics)}
            <div class="row" data-test="ai-record-lyrics">
              <span class="name strong">{t("aiRecord.lyricsName")}</span>
              <span class="bar" role="img" aria-label={percent === null ? "" : t("aiRecord.share", { percent })}>
                {#if percent !== null}<span class="own" style:width="{percent}%"></span>{/if}
              </span>
              <span class="line">{countsLine(record.lyrics, "lyrics")}</span>
            </div>
          {/if}
        </div>
        <div class="label">{t("aiRecord.settings")}</div>
        <div class="settings" data-test="ai-record-settings">
          {#each settingsLines(record) as line (line)}
            <div>{line}</div>
          {/each}
        </div>
        <div class="label">{t("aiRecord.noteHead")}</div>
        <pre class="note" data-test="ai-record-note">{record.text}</pre>
        <div class="after">{t("aiRecord.foot")}</div>
      </div>
      <div class="foot">
        <Button primary test="ai-record-close" onclick={() => send({ type: "closeAiRecord" })}>{t("button.close")}</Button>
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
    min-height: 0;
    padding: var(--space-4);
    overflow-y: auto;
    overflow-wrap: anywhere;
  }
  /* The choice mark of the export dialog's 「実時間で書き出す」. */
  .pick {
    display: inline-flex;
    align-items: center;
    align-self: flex-start;
    gap: var(--space-2);
    height: var(--part-button-height);
    padding: 0;
    border: 0;
    background: none;
    color: var(--color-gray-10);
    font: inherit;
    cursor: pointer;
  }
  .pick:focus-visible {
    outline: var(--line-hair) solid var(--color-gray-10);
    outline-offset: var(--line-hair);
  }
  .mark {
    box-sizing: border-box;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: var(--part-choice-size);
    height: var(--part-choice-size);
    border: var(--line-hair) solid var(--color-gray-8);
  }
  .mark.on {
    border-color: var(--color-accent-ink);
  }
  .dot {
    width: var(--part-choice-dot);
    height: var(--part-choice-dot);
  }
  .mark.on .dot {
    background: var(--color-accent-ink);
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .row {
    display: grid;
    grid-template-columns: 1fr 1fr;
    column-gap: var(--space-3);
    row-gap: var(--space-1);
    align-items: center;
  }
  .strong {
    color: var(--color-gray-10);
    font-weight: var(--text-s-weight-600);
  }
  .name {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .bar {
    display: block;
    height: var(--space-1);
    background: var(--color-gray-5);
  }
  .own {
    display: block;
    height: 100%;
    background: var(--color-accent);
  }
  .line {
    grid-column: 1 / -1;
  }
  .label {
    margin-top: var(--space-2);
    color: var(--color-gray-8);
  }
  .settings {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }
  .note {
    margin: 0;
    padding: var(--space-2);
    background: var(--color-gray-2);
    border: var(--line-hair) solid var(--color-gray-6);
    font: inherit;
    white-space: pre-wrap;
    user-select: text;
    -webkit-user-select: text;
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
