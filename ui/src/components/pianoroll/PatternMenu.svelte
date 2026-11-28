<!-- The list of 「パターン ▾」 (round 12, P4), in the form of the list of 「進行から並べる ▾」. Rows under headings that fold;
     a row: ▶ (plays the pattern; it does not choose the row), the name, how many bars. ↑ ↓ or a press choose a row; Space plays
     or stops the chosen one; Enter or 「置く」 puts it, and the list stays open with the row still chosen. On Esc or a press
     outside, the opener closes it. -->
<script lang="ts">
  import { onMount, tick } from "svelte";
  import type { PatternGroup, PatternSampleView, PatternView } from "../../bridge";
  import ScrollArea from "../../lib/ScrollArea.svelte";
  import { t } from "../../text";
  import { patternModel, patternUi, stepPattern } from "./patterns";

  interface Props {
    patterns: readonly PatternView[];
    /** The pattern ▶ plays. */
    sample: PatternSampleView | null;
    onlisten: (id: string) => void;
    onplace: (id: string) => void;
  }
  let { patterns, sample, onlisten, onplace }: Props = $props();

  let folded = $state(patternUi.folded);
  const model = $derived(patternModel(patterns, folded));
  let picked = $state<string | null>(null);
  /** The picked row, or the first one in view when its heading is folded. */
  const chosen = $derived(picked !== null && model.rows.includes(picked) ? picked : (model.rows[0] ?? null));

  let list = $state<HTMLElement>();
  let viewport = $state<HTMLDivElement>();
  onMount(() => queueMicrotask(() => list?.focus()));

  function toggle(group: PatternGroup): void {
    const next = new Set(folded);
    if (!next.delete(group)) next.add(group);
    folded = patternUi.folded = next;
  }

  async function reveal(id: string): Promise<void> {
    await tick();
    const row = viewport?.querySelector(`[data-row="${id}"]`);
    if (!viewport || !row) return;
    const r = row.getBoundingClientRect();
    const box = viewport.getBoundingClientRect();
    if (r.top < box.top) viewport.scrollTop -= box.top - r.top;
    else if (r.bottom > box.bottom) viewport.scrollTop += r.bottom - box.bottom;
  }

  function move(by: number): void {
    const next = stepPattern(model.rows, chosen, by);
    if (next === null) return;
    picked = next;
    void reveal(next);
  }

  function place(): void {
    if (chosen !== null) onplace(chosen);
  }

  function onkeydown(ev: KeyboardEvent): void {
    if (ev.altKey || ev.ctrlKey || ev.metaKey || ev.shiftKey || ev.isComposing) return;
    if (ev.key === "ArrowUp") move(-1);
    else if (ev.key === "ArrowDown") move(1);
    else if (ev.key === "Enter") place();
    else if (ev.key === " ") {
      if (chosen !== null) onlisten(chosen);
    } else return;
    ev.preventDefault();
    ev.stopPropagation();
  }
</script>

{#snippet play()}<svg class="icon" viewBox="0 0 10 10" aria-hidden="true"><path d="M1 0l8 5-8 5z" /></svg>{/snippet}
{#snippet stop()}<svg class="icon" viewBox="0 0 10 10" aria-hidden="true"><path d="M1 1h8v8h-8z" /></svg>{/snippet}

<div class="menu" role="listbox" tabindex="-1" aria-label={t("pr.patterns")} bind:this={list} {onkeydown} data-test="pr-patterns">
  <ScrollArea bind:viewport data-test="pr-pattern-list">
    <div class="rows">
      {#each model.entries as e (e.kind === "heading" ? `g:${e.group}` : e.id)}
        {#if e.kind === "heading"}
          <button class="m-plain group m-focus-in" aria-expanded={!e.folded} onclick={() => toggle(e.group)} data-group={e.group} data-test="pr-pattern-heading">
            <span class={e.folded ? "m-lbl" : "m-hi"}>{e.folded ? "▸" : "▾"}</span>
            <span class="m-hi">{e.label}</span>
          </button>
        {:else}
          {@const on = chosen === e.id}
          {@const playing = sample?.id === e.id}
          <div class="row" class:on role="option" aria-selected={on} tabindex="-1" data-row={e.id} onpointerdown={() => (picked = e.id)}>
            <button
              class="listen"
              class:playing
              aria-label={t("pr.patternListen")}
              data-test="pr-pattern-listen"
              onpointerdown={(ev) => ev.stopPropagation()}
              onclick={() => onlisten(e.id)}>{#if playing}{@render stop()}{:else}{@render play()}{/if}</button
            >
            <span class="name">{e.name}</span>
            <span class="m-spacer"></span>
            <span class="m-num m-lbl">{t("pr.patternBars", { bars: e.pattern.bars })}</span>
          </div>
        {/if}
      {/each}
    </div>
  </ScrollArea>
  <div class="foot">
    <span class="m-lbl">{t("pr.patternHint")}</span>
    <span class="m-spacer"></span>
    <button class="m-btn" aria-disabled={chosen === null || undefined} data-test="pr-pattern-place" onclick={place}>{t("pr.patternPlace")}</button>
  </div>
</div>

<style>
  .menu {
    min-width: var(--part-list-width);
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--color-gray-3);
    border: var(--line-hair) solid var(--color-gray-8);
    outline: none;
  }
  .group {
    width: 100%;
    height: var(--part-shelfrow-group);
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-3);
    background: var(--color-gray-4);
    white-space: nowrap;
  }
  .group:hover {
    box-shadow: inset 0 0 0 var(--line-hair) var(--color-gray-8);
  }
  .row,
  .foot {
    height: var(--part-list-row);
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-3);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    white-space: nowrap;
    flex-shrink: 0;
  }
  .foot {
    border-bottom: 0;
  }
  .row:hover {
    box-shadow: inset 0 0 0 var(--line-hair) var(--color-gray-8);
  }
  /* The chosen row (spec 2 「選んだ行」: bg gray.4, a line.mark accent on the left). */
  .row.on {
    background: var(--color-gray-4);
    box-shadow: inset var(--line-mark) 0 0 0 var(--color-accent-ink);
  }
  .name {
    flex-shrink: 0;
    color: var(--color-gray-8);
  }
  .row.on .name,
  .row:hover .name {
    color: var(--color-gray-10);
  }
  .listen {
    width: var(--part-shelfrow-sample);
    height: var(--part-shelfrow-sample);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    border: var(--line-hair) solid var(--color-gray-6);
    border-radius: var(--radius-1);
    background: var(--color-gray-1);
    color: var(--color-gray-8);
    cursor: pointer;
  }
  .listen:hover {
    border-color: var(--color-gray-8);
    color: var(--color-gray-10);
  }
  .listen.playing {
    border-color: var(--color-accent-ink);
    background: var(--color-accent);
    color: var(--color-accent-fg);
  }
  .icon {
    width: var(--part-button-icon);
    height: var(--part-button-icon);
    fill: currentColor;
  }
</style>
