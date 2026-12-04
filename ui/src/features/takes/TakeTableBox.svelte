<!-- The take table while it is open (`WorkspaceView.takeTable`): 「歌詞の行 × テイク」 of a vocal clip. A row is a lyric
     line (a phrase when no line reaches into the clip), a column a take; the accent cell is the take the row plays. Pressing a
     cell, or reaching it with an arrow key, hears that row in that take (hearTakeLine: listening only). Enter chooses it
     (setComp with the row laid over what the clip plays: one step) and goes on to the next row, which is heard; a double click
     chooses without going on. 「おすすめで埋める」 lays the best take of every row in one step. Esc is the global handler's: it
     closes the table after what comes before it there (a drag, a menu, a dialog). The keys are the box's while it has the
     focus; Space still plays and stops. The look of RetakeBox; it stands fixed at the left, above the row of bands. Plain
     HTML: nothing changes at 60 Hz. -->
<script lang="ts">
  import type { ClipView, CompPiece } from "../../bridge";
  import { songBusy } from "../../commands/keydown";
  import { tip } from "../../parts/tipState.svelte";
  import { keptLook } from "../../parts/keptLook.svelte";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import {
    cellAt,
    cellDetail,
    cellGrade,
    cellMark,
    chosenPieces,
    cursorIn,
    filledPieces,
    firstCursor,
    movedCursor,
    rowLabel,
    tableClip,
    tableNote,
    tableTitle,
    type Cursor,
  } from "./takeTable";

  const app = $derived(current.state);
  const view = $derived(app?.workspace.takeTable ?? null);
  const tracks = $derived(app?.song.tracks ?? []);
  const clip = $derived(view ? tableClip(view, tracks) : null);
  const busy = $derived(app ? songBusy(app) : true);
  const ready = $derived(view !== null && view.state === "ready" && view.rows.length > 0);
  /** The pieces last sent, until the state of the answer is here: a choice made before then is laid over them. */
  const sent = keptLook<{ clip: number; pieces: CompPiece[] }>();
  const plays = $derived(clip && sent.now?.clip === clip.id ? sent.now.pieces : undefined);
  const fill = $derived(view && clip && ready && !view.frozen ? filledPieces(clip, view, plays) : null);

  /** Where the keys are (the screen's). */
  let placed = $state<Cursor>({ row: 0, column: 0 });
  /** The clip `placed` was put on its first cell for. */
  let placedFor = $state<number | null>(null);
  const cursor = $derived(view ? cursorIn(view, placed) : placed);
  let box = $state<HTMLElement>();

  $effect(() => {
    if (!view) placedFor = null;
    else if (view.state === "ready" && placedFor !== view.clip) {
      placedFor = view.clip;
      placed = firstCursor(view);
    }
  });

  function hear(at: Cursor): void {
    const cell = view ? cellAt(view, at) : null;
    if (view && cell && !busy) send({ type: "hearTakeLine", clip: view.clip, from: cell.row.from, take: cell.take });
  }

  function press(row: number, column: number): void {
    placed = { row, column };
    box?.focus();
    hear(placed);
  }

  /** The cell at `at` becomes what its row plays. False when it cannot be. */
  function choose(at: Cursor): boolean {
    const cell = view ? cellAt(view, at) : null;
    if (!cell || !clip || busy) return false;
    const pieces = chosenPieces(clip, cell.row, cell.take, plays);
    if (pieces) setComp(clip, pieces);
    return true;
  }

  function fillAll(): void {
    box?.focus();
    if (fill && clip && !busy) setComp(clip, fill);
  }

  function setComp(clip: ClipView, pieces: CompPiece[]): void {
    sent.keep({ clip: clip.id, pieces }, send({ type: "setComp", clip: clip.id, span: { start: clip.start, end: clip.end }, pieces }));
  }

  function onKey(ev: KeyboardEvent): void {
    if (!view || !ready || ev.ctrlKey || ev.metaKey || ev.altKey || ev.shiftKey || ev.isComposing) return;
    if ((ev.target as HTMLElement | null)?.closest("button")) return;
    if (ev.key === "Enter") {
      ev.preventDefault();
      // A held Enter chooses once; the arrows go on.
      if (ev.repeat || !choose(cursor)) return;
      const next = { row: cursor.row + 1, column: cursor.column };
      if (next.row < view.rows.length) {
        placed = next;
        hear(next);
      }
    } else if (ev.key.startsWith("Arrow")) {
      ev.preventDefault();
      const to = movedCursor(view, cursor, ev.key);
      if (to) {
        placed = to;
        hear(to);
      }
    }
  }

  function focused(node: HTMLElement): void {
    node.focus();
  }
</script>

{#if view}
  {@const title = tableTitle(view, tracks)}
  {@const note = tableNote(view)}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div class="window" role="dialog" aria-label={title} tabindex="-1" bind:this={box} use:focused onkeydown={onKey} data-test="take-table">
    <div class="row">
      <span class="m-name grow" data-test="take-table-title">{title}</span>
      <span class="m-lbl">{t("takeTable.keys")}</span>
      <button class="m-btn" aria-disabled={fill === null || busy} data-test="take-table-fill" onclick={fillAll}>{t("takeTable.fill")}</button>
      <button class="m-btn" data-test="take-table-close" onclick={() => send({ type: "closeTakeTable" })}>{t("button.close")}</button>
    </div>
    {#if note}
      <div class="row">
        <span class="m-lbl grow" data-test="take-table-note">{note}</span>
      </div>
    {/if}
    {#if ready}
      <div class="grid" role="grid" style:--takes={view.takes.length}>
        <div class="tr" role="row">
          <span class="m-lbl line head" role="columnheader">{t(view.lines ? "takeTable.lines" : "takeTable.phrases")}</span>
          {#each view.takes as take (take.takeId)}
            <span class="m-lbl cell head" role="columnheader">{t("comp.take", { take: take.number })}</span>
          {/each}
        </div>
        {#each view.rows as row, r (row.from)}
          <div class="tr" role="row" data-test="take-row">
            <span class="line" role="rowheader" use:tip={rowLabel(row, r)}>{rowLabel(row, r)}</span>
            {#each row.cells as cell, c (view.takes[c]?.takeId ?? c)}
              {@const take = view.takes[c]?.takeId}
              {@const heard = view.heard !== null && view.heard.from === row.from && view.heard.take === take}
              <!-- svelte-ignore a11y_click_events_have_key_events -->
              <div
                class="cell"
                class:chosen={row.chosen !== null && row.chosen === take}
                class:at={cursor.row === r && cursor.column === c}
                role="gridcell"
                tabindex="-1"
                aria-selected={row.chosen !== null && row.chosen === take}
                aria-disabled={!cell.sung || view.frozen || busy}
                data-test="take-cell"
                data-grade={cellGrade(cell)}
                use:tip={cellDetail(cell)}
                onclick={() => press(r, c)}
                ondblclick={() => choose({ row: r, column: c })}
              >
                {#if heard}<span data-test="take-heard">{t("takeTable.heard")}</span>{/if}
                <span>{cellMark(cell)}</span>
              </div>
            {/each}
          </div>
        {/each}
      </div>
    {/if}
  </div>
{/if}

<style>
  .window {
    position: fixed;
    z-index: 40;
    left: var(--space-3);
    bottom: calc(var(--size-status) + var(--size-bandrow) + var(--space-2));
    min-width: var(--part-list-width);
    max-width: calc(100vw - 2 * var(--space-3));
    width: max-content;
    max-height: 50vh;
    display: flex;
    flex-direction: column;
    background: var(--color-gray-3);
    border: var(--line-hair) solid var(--color-gray-8);
    outline: none;
  }
  .row {
    height: var(--size-toolbar);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-3);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    white-space: nowrap;
    overflow: hidden;
  }
  .grow {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .grid {
    display: grid;
    grid-template-columns: minmax(0, max-content) repeat(var(--takes), max-content);
    overflow: auto;
    min-height: 0;
  }
  .tr {
    display: contents;
  }
  .line,
  .cell {
    box-sizing: border-box;
    height: var(--size-row);
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: 0 var(--space-3);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    white-space: nowrap;
    cursor: default;
  }
  .line {
    display: block;
    line-height: var(--size-row);
    max-width: var(--part-list-width);
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--color-gray-10);
  }
  .head {
    position: sticky;
    top: 0;
    background: var(--color-gray-3);
    color: var(--color-gray-8);
  }
  .cell {
    border-left: var(--line-hair) solid var(--color-line-row);
  }
  .cell:not(.head):hover {
    background: var(--color-gray-4);
  }
  .cell[aria-disabled="true"] {
    color: var(--color-gray-7);
  }
  .cell.chosen,
  .cell.chosen:hover {
    background: var(--color-accent);
    color: var(--color-accent-fg);
  }
  .cell.at {
    box-shadow: inset 0 0 0 var(--line-mark) var(--color-accent-ink);
  }
  .cell.chosen.at {
    box-shadow: inset 0 0 0 var(--line-mark) var(--color-gray-10);
  }
</style>
