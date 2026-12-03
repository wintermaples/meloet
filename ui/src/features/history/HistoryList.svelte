<!-- The rows of the undo history band (mock F-History, R10-History, spec 2 "History row: hover, chosen", spec 3 (Y19)).
     The newest step is at the top. Only the visible rows are made; bridge's historyRowBook fetches and keeps only the visible rows.
     Pressing a row chooses it. A hovered or chosen row has a gray.4 background and 「ここまで戻す Enter」 on the right. Pressing it or Enter sends HistoryJump.
     Before it, 「ミックスだけこの時にして聞く」 sends ListenMix; the row whose mix is heard says so when not lit.
     Keys (↑ ↓ Home Enter Esc) come from commands/keydown.ts while the band has focus.
     While 「型にする」 is on (macros.ts), pressing a row (or Enter) picks it for the macro or lets it go; a picked row says so,
     a row that cannot be part of a macro has the 「使えない」 look and says why, and the buttons of a lit row are not shown. -->
<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { historyRowBook } from "../../bridge";
  import ScrollArea from "../../parts/ScrollArea.svelte";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import { metrics } from "../../state/metrics.svelte";
  import { historyJumpCommand, historyUi, pickRow, selectedRow } from "./historyUi.svelte";
  import { heardHere, listenStepCommand } from "../mixer";
  import { historyRowText, stepPlaceText } from "./stepText";
  import { endMacroPick, isPicked, macroPick, stillPicked, toggleMacroRow } from "../../state/macroPick.svelte";
  import { noMacroText } from "./macros";

  /** How many rows before and after the visible rows to fetch early. */
  const AHEAD = 16;

  const app = $derived(current.state!);
  const history = $derived(app.history);
  const total = $derived(history.total);
  const rowH = $derived(metrics.px("size.row"));
  const book = historyRowBook();

  let version = $state(0);
  onMount(() => {
    // The chosen row is dropped each time the band opens (it opens at the current step).
    historyUi.selected = null;
    const off = book.listen(() => version++);
    return () => {
      off();
      endMacroPick();
    };
  });

  let viewport = $state<HTMLDivElement>();
  let top = $state(0);
  let viewH = $state(0);
  let hover = $state<number | null>(null);
  let focused = $state(false);

  $effect(() => {
    const v = viewport;
    if (!v) return;
    const read = () => {
      top = v.scrollTop;
      viewH = v.clientHeight;
    };
    const observer = new ResizeObserver(read);
    observer.observe(v);
    v.addEventListener("scroll", read, { passive: true });
    untrack(read);
    return () => {
      observer.disconnect();
      v.removeEventListener("scroll", read);
    };
  });

  /** The range of visible row numbers (the top row is the newest). */
  const shown = $derived.by(() => {
    if (rowH <= 0 || total === 0) return { first: 0, last: -1 };
    const first = Math.max(0, Math.floor(top / rowH));
    const last = Math.min(total - 1, Math.ceil((top + viewH) / rowH));
    return { first, last };
  });

  $effect(() => {
    const { first, last } = shown;
    if (last < first || !current.connected) return;
    book.want(total - last - AHEAD, total - first + AHEAD);
  });

  const selected = $derived(selectedRow(history));

  interface Line {
    line: number;
    index: number;
    /** null until the row has come. */
    step: number | null;
    text: string | null;
    place: string | null;
    heard: boolean;
    /** While 「型にする」 is on: why the row cannot be picked. */
    noMacro: string | null;
  }
  const lines = $derived.by((): Line[] => {
    void version;
    const out: Line[] = [];
    const ctx = { song: app.song, library: app.library };
    for (let line = shown.first; line <= shown.last; line++) {
      const index = total - line;
      const row = book.row(index);
      out.push({
        line,
        index,
        step: row?.step ?? null,
        text: row ? historyRowText(row, ctx) : null,
        place: row ? stepPlaceText(row.place, ctx) : null,
        heard: heardHere(app.workspace.mixListen, index, row),
        noMacro: row && macroPick.on ? noMacroText(row) : null,
      });
    }
    return out;
  });

  // A picked step that undo and a new step took away is no longer picked.
  $effect(() => {
    void version;
    const n = total;
    if (!macroPick.on) return;
    untrack(() => {
      const kept = stillPicked(macroPick.picked, n, (i) => book.row(i));
      if (kept !== macroPick.picked) macroPick.picked = kept;
    });
  });

  /** The number of steps before the lowest visible row (「… 6 手目より前は、下へスクロール」). */
  const before = $derived(rowH > 0 ? total - Math.floor((top + viewH) / rowH) : 0);

  /** Scrolls so that the row is visible. */
  function reveal(index: number): void {
    const v = viewport;
    if (!v || rowH <= 0) return;
    const y = (total - index) * rowH;
    if (y < v.scrollTop) v.scrollTop = y;
    else if (y + rowH > v.scrollTop + v.clientHeight) v.scrollTop = y + rowH - v.clientHeight;
    // Makes the rows in the same frame, without waiting for the scroll event.
    top = v.scrollTop;
  }

  // On open, show the current step.
  let revealed = false;
  $effect(() => {
    if (revealed || !viewport || viewH <= 0) return;
    revealed = true;
    const now = untrack(() => history.current);
    if (now >= 1) reveal(now);
  });

  // A row chosen with keys is scrolled into view.
  $effect(() => {
    const s = selected;
    if (s !== null && historyUi.byKeys) untrack(() => reveal(s));
  });

  let list = $state<HTMLDivElement>();

  /** Pressing a row chooses it. Focus goes to the band, not the row (a row is removed when it is no longer visible). */
  function press(e: PointerEvent, index: number): void {
    if (e.button !== 0) return;
    e.preventDefault();
    list?.focus();
    pickRow(index);
    if (macroPick.on) toggleMacroRow(book.row(index));
  }

  function jump(index: number): void {
    const c = historyJumpCommand(app, index, book);
    if (c) send(c);
  }

  function listenMix(index: number): void {
    const c = listenStepCommand(index, book.row(index));
    if (c) send(c);
  }
</script>

<div
  bind:this={list}
  class="list"
  role="listbox"
  tabindex="0"
  aria-label={t("band.history")}
  aria-activedescendant={selected !== null ? `history-row-${selected}` : undefined}
  data-history-keys
  data-test="history-list"
  onfocusin={() => (focused = true)}
  onfocusout={() => (focused = false)}
>
  <ScrollArea bind:viewport data-test="history-rows">
    <div class="rows" style:height="{total * rowH}px">
      {#each lines as l (l.index)}
        {@const now = l.index === history.current}
        {@const undone = l.index > history.current}
        {@const picking = macroPick.on}
        {@const picked = picking && l.step !== null && isPicked(macroPick.picked, { step: l.step })}
        {@const lit = picking ? picked : !now && (l.index === hover || l.index === selected)}
        <div
          class="row"
          class:now
          class:undone
          class:lit
          class:off={l.noMacro !== null}
          class:ring={focused && historyUi.byKeys && l.index === selected}
          id="history-row-{l.index}"
          role="option"
          tabindex="-1"
          aria-selected={l.index === selected}
          style:transform="translateY({l.line * rowH}px)"
          data-index={l.index}
          onpointerenter={() => (hover = l.index)}
          onpointerleave={() => {
            if (hover === l.index) hover = null;
          }}
          onpointerdown={(e) => press(e, l.index)}
        >
          <span class="num m-num m-lbl">{l.index}</span>
          <span class="name" class:m-hi={now}>{l.text ?? ""}</span>
          <span class="m-lbl">{l.place ?? ""}</span>
          <span class="m-spacer"></span>
          {#if picking}
            {#if picked}
              <span class="here" data-test="history-macro-picked">{t("history.macroPicked")}</span>
            {:else if l.noMacro !== null}
              <span data-test="history-no-macro">{l.noMacro}</span>
            {/if}
          {:else if lit}
            <button
              type="button"
              class="m-btn"
              data-test="history-listen-mix"
              onclick={(e) => {
                e.stopPropagation();
                pickRow(l.index);
                listenMix(l.index);
              }}>{t("history.listenMix")}</button
            >
            <button
              type="button"
              class="m-btn"
              data-test="history-jump"
              onclick={(e) => {
                e.stopPropagation();
                pickRow(l.index);
                jump(l.index);
              }}>{t("history.jumpHere")} <span class="m-num m-lbl">{t("key.enter")}</span></button
            >
          {:else if now}
            <span class="here">{t("history.current")}</span>
          {:else if l.heard}
            <span class="here" data-test="history-mix-heard">{t("history.mixHeard")}</span>
          {:else if undone}
            <span class="m-lbl">{t("history.redoable")}</span>
          {/if}
        </div>
      {/each}
    </div>
  </ScrollArea>
  <div class="more m-lbl" data-test="history-more">
    {#if before >= 1 && total > 0}{t("history.more", { index: before })}{/if}
  </div>
</div>

<style>
  .list {
    height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--color-gray-1);
    outline: none;
  }
  .rows {
    position: relative;
  }
  /* A row is size.row high, with space.3 at the left, right and between fields, and a line.row line.hair below. The line.mark on the left is accent only for the current step. */
  .row {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
    box-sizing: border-box;
    height: var(--size-row);
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-3);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    border-left: var(--line-mark) solid var(--color-gray-1);
    background: var(--color-gray-1);
    color: var(--color-gray-9);
    white-space: nowrap;
    cursor: default;
  }
  .row.undone {
    color: var(--color-gray-8);
  }
  .row.now {
    border-left-color: var(--color-accent-ink);
    background: var(--color-gray-4);
  }
  .row.lit {
    background: var(--color-gray-4);
  }
  /* 「使えない」: the text gray.7 (spec 2, "List row: added forms"). */
  .row.off,
  .row.off :global(.m-lbl) {
    color: var(--color-gray-7);
  }
  .row.ring {
    outline: var(--line-hair) solid var(--color-gray-10);
    outline-offset: calc(-1 * var(--line-hair));
  }
  .num {
    width: var(--mock-history-number);
    flex-shrink: 0;
    text-align: right;
  }
  /* It gives up its width before the buttons of a lit row do. */
  .name {
    width: var(--mock-history-name);
    min-width: 0;
    flex-shrink: 1;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .here {
    color: var(--color-accent-ink);
  }
  .more {
    flex-shrink: 0;
    margin-top: auto;
    height: var(--size-row);
    display: flex;
    align-items: center;
    padding: 0 var(--space-3);
  }
</style>
