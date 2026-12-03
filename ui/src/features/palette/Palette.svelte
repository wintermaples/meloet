<!-- The command palette. Mod Shift P opens a box under the menu bar, at the middle; typing lists the operations
     whose name has it (commands/palette.ts) with their keys, and the tracks and markers to jump to. ↑ ↓ move, Enter runs the row,
     Esc or a press outside closes. Rows that cannot be used now are shown in the disabled form of the List and do not run.
     The rows are those of the List (spec 2), the box that of the key list's search bar. -->
<script lang="ts">
  import { onMount } from "svelte";
  import ScrollArea from "../../parts/ScrollArea.svelte";
  import { platformOf, type Platform } from "../../commands/chords";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import { metrics } from "../../state/metrics.svelte";
  import { jumpOperations, paletteOperations, paletteRows, type Operation } from "../../commands/palette";
  import { closePalette, noteUsed, palette } from "../../state/palette.svelte";

  let { platform = platformOf(navigator) }: { platform?: Platform } = $props();

  const deps = { state: () => current.state, send };
  const ops = $derived(current.state ? paletteOperations(current.state, deps, platform) : []);
  const jumps = $derived(current.state ? jumpOperations(current.state, deps, palette.query) : []);
  const rows = $derived(paletteRows(ops, jumps, palette.query, palette.recent));
  const at = $derived(Math.min(palette.at, Math.max(0, rows.length - 1)));

  let box = $state<HTMLElement>();
  let field = $state<HTMLInputElement>();
  const rowEls: (HTMLButtonElement | undefined)[] = $state([]);

  onMount(() => field?.focus());

  $effect(() => {
    rowEls[at]?.scrollIntoView?.({ block: "nearest" });
  });

  function run(op: Operation | undefined): void {
    if (!op?.usable) return;
    closePalette();
    if (!op.jump) noteUsed(op.id);
    op.run();
  }

  function onkeydown(ev: KeyboardEvent): void {
    if (ev.isComposing || ev.altKey || ev.ctrlKey || ev.metaKey) return;
    if (ev.key === "ArrowDown") palette.at = Math.min(rows.length - 1, at + 1);
    else if (ev.key === "ArrowUp") palette.at = Math.max(0, at - 1);
    else if (ev.key === "Enter") run(rows[at]);
    else if (ev.key === "Escape") closePalette();
    else return;
    ev.preventDefault();
    ev.stopPropagation();
  }

  function onfocusout(ev: FocusEvent): void {
    const next = ev.relatedTarget as Node | null;
    if (!next || !box?.contains(next)) closePalette();
  }
</script>

<div class="palette" role="dialog" aria-label={t("menu.palette")} data-test="palette" style:color-scheme={metrics.colorScheme} bind:this={box} {onfocusout}>
  <div class="search-bar">
    <input
      class="search"
      type="text"
      placeholder={t("palette.search")}
      bind:this={field}
      bind:value={palette.query}
      oninput={() => (palette.at = 0)}
      {onkeydown}
      data-test="palette-search"
    />
  </div>
  <ScrollArea data-test="palette-rows">
    {#each rows as op, i (op.id)}
      <button
        type="button"
        class="m-plain row"
        class:at={i === at}
        class:unusable={!op.usable}
        tabindex="-1"
        aria-disabled={!op.usable}
        data-test="palette-row"
        data-id={op.id}
        bind:this={rowEls[i]}
        onpointerdown={(e) => e.preventDefault()}
        onpointerenter={() => (palette.at = i)}
        onclick={() => run(op)}
      >
        <span class="choice" class:selected={op.checked === true} class:none={op.checked === undefined}><span class="dot"></span></span>
        <span class="label">{op.label}</span>
        {#if op.where}<span class="m-lbl">{op.where}</span>{/if}
        {#if op.hint && !op.usable}<span class="m-lbl hint">{op.hint}</span>{/if}
        <span class="m-spacer"></span>
        {#if op.key}<span class="m-num m-lbl key">{op.key}</span>{/if}
      </button>
    {:else}
      <div class="row none" data-test="palette-none">{t("palette.none")}</div>
    {/each}
  </ScrollArea>
</div>

<style>
  .palette {
    position: fixed;
    top: calc(var(--size-menubar) + var(--space-4));
    left: 50%;
    transform: translateX(-50%);
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    width: var(--part-dialog-width);
    max-width: calc(100vw - 2 * var(--space-4));
    max-height: calc(100vh - var(--size-menubar) - 2 * var(--space-4));
    background: var(--color-gray-3);
    border: var(--line-hair) solid var(--color-gray-8);
    color: var(--color-gray-9);
    font-family: var(--font-sans);
    font-size: var(--text-s-size);
    line-height: var(--text-s-line-height);
    font-weight: var(--text-s-weight-400);
    white-space: nowrap;
  }
  .search-bar {
    flex-shrink: 0;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    height: var(--mock-about-search);
    padding: 0 var(--space-3);
    border-bottom: var(--line-hair) solid var(--color-line-thin);
  }
  .search {
    flex: 1;
    min-width: 0;
    height: var(--part-input-height);
    padding: 0 var(--part-input-pad-x);
    background: var(--color-gray-0);
    border: var(--line-hair) solid var(--color-gray-8);
    border-radius: var(--radius-1);
    color: var(--color-gray-9);
    font: inherit;
    outline: none;
  }
  .search::placeholder {
    color: var(--color-gray-7);
  }
  .row {
    width: 100%;
    box-sizing: border-box;
    height: var(--part-list-row);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-3);
    white-space: nowrap;
    flex-shrink: 0;
    text-align: left;
  }
  /* The row the cursor is on: the hover form of the List row. */
  .row.at {
    box-shadow: inset 0 0 0 var(--line-hair) var(--color-gray-8);
  }
  .row.at :global(.m-lbl) {
    color: var(--color-gray-10);
  }
  .row.at:active:not(.unusable) {
    background: var(--color-gray-2);
  }
  .row.unusable {
    cursor: default;
  }
  .none {
    color: var(--color-gray-7);
  }
  .choice {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    width: var(--part-choice-size);
    height: var(--part-choice-size);
    border: var(--line-hair) solid var(--color-gray-8);
  }
  .choice.selected {
    border-color: var(--color-accent-ink);
  }
  .choice.none,
  .unusable .choice.none {
    border-color: transparent;
  }
  .dot {
    width: var(--part-choice-dot);
    height: var(--part-choice-dot);
  }
  .choice.selected .dot {
    background: var(--color-accent-ink);
  }
  .label {
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--color-gray-10);
  }
  /* Disabled (spec 2): mark border gray.5, text gray.7. */
  .unusable .label,
  .unusable .key {
    color: var(--color-gray-7);
  }
  .unusable .choice {
    border-color: var(--color-gray-5);
  }
  .unusable .choice.selected .dot {
    background: var(--color-gray-7);
  }
  .key {
    flex-shrink: 0;
  }
</style>
