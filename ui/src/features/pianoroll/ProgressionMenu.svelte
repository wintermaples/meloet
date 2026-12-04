<!-- The list of 「進行から並べる ▾」 (the picture in the spec). Rows under headings that fold; a row: ▶ (plays the
     chords), the name, the chords in the scale. ↑ ↓ or a press choose a row; Enter or 「並べる」 puts the chosen one, voiced as
     「並べ方」 says. On Esc or a press outside, the opener closes it. -->
<script lang="ts">
  import { onMount, tick } from "svelte";
  import type { MusicalScale } from "../../bridge";
  import ScrollArea from "../../parts/ScrollArea.svelte";
  import { tip } from "../../parts/tipState.svelte";
  import { t } from "../../text";
  import Button from "../../parts/Button.svelte";
  import { PROGRESSIONS, progressionModel, progressionText, stepRow, type Progression, type ProgressionGroup, type Voicing } from "./chords";
  import { progressionUi } from "./progression";

  interface Props {
    scale: Pick<MusicalScale, "root" | "mode">;
    /** The row whose ▶ is playing. */
    playing: Progression | null;
    onlisten: (id: Progression, voicing: Voicing) => void;
    onplace: (id: Progression, voicing: Voicing) => void;
  }
  let { scale, playing, onlisten, onplace }: Props = $props();

  let voicing = $state(progressionUi.voicing);
  let folded = $state(progressionUi.folded);
  const model = $derived(progressionModel(folded));
  let picked = $state<Progression>(PROGRESSIONS[0]!.id);
  /** The picked row, or the first one in view when its heading is folded. */
  const chosen = $derived(model.rows.includes(picked) ? picked : (model.rows[0] ?? null));
  /** The row whose chords are cut (set when the pointer comes over them): only that one has the tip. */
  let cut = $state<Progression | null>(null);

  let list = $state<HTMLElement>();
  let viewport = $state<HTMLDivElement>();
  onMount(() => queueMicrotask(() => list?.focus()));

  function setVoicing(next: Voicing): void {
    voicing = progressionUi.voicing = next;
  }

  function toggle(group: ProgressionGroup): void {
    const next = new Set(folded);
    if (!next.delete(group)) next.add(group);
    folded = progressionUi.folded = next;
  }

  async function reveal(id: Progression): Promise<void> {
    await tick();
    const row = viewport?.querySelector(`[data-row="${id}"]`);
    if (!viewport || !row) return;
    const r = row.getBoundingClientRect();
    const box = viewport.getBoundingClientRect();
    if (r.top < box.top) viewport.scrollTop -= box.top - r.top;
    else if (r.bottom > box.bottom) viewport.scrollTop += r.bottom - box.bottom;
  }

  function move(by: number): void {
    const next = stepRow(model.rows, chosen, by);
    if (next === null) return;
    picked = next;
    void reveal(next);
  }

  function place(): void {
    if (chosen !== null) onplace(chosen, voicing);
  }

  function onkeydown(ev: KeyboardEvent): void {
    if (ev.altKey || ev.ctrlKey || ev.metaKey || ev.shiftKey || ev.isComposing) return;
    if (ev.key === "ArrowUp") move(-1);
    else if (ev.key === "ArrowDown") move(1);
    else if (ev.key === "Enter") place();
    else return;
    ev.preventDefault();
    ev.stopPropagation();
  }

  function watchCut(node: HTMLElement, id: Progression): { destroy(): void } {
    const enter = () => (cut = node.scrollWidth > node.clientWidth ? id : null);
    node.addEventListener("pointerenter", enter);
    return { destroy: () => node.removeEventListener("pointerenter", enter) };
  }
</script>

{#snippet play()}<svg class="icon" viewBox="0 0 10 10" aria-hidden="true"><path d="M1 0l8 5-8 5z" /></svg>{/snippet}
{#snippet stop()}<svg class="icon" viewBox="0 0 10 10" aria-hidden="true"><path d="M1 1h8v8h-8z" /></svg>{/snippet}

<div class="menu" role="listbox" tabindex="-1" aria-label={t("pr.progressionOpen")} bind:this={list} {onkeydown} data-test="pr-progressions">
  <ScrollArea bind:viewport data-test="pr-progression-list">
    <div class="rows">
      {#each model.entries as e (e.kind === "heading" ? `g:${e.group}` : e.id)}
        {#if e.kind === "heading"}
          <button class="m-plain group m-focus-in" aria-expanded={!e.folded} onclick={() => toggle(e.group)} data-group={e.group} data-test="pr-progression-heading">
            <span class={e.folded ? "m-lbl" : "m-hi"}>{e.folded ? "▸" : "▾"}</span>
            <span class="m-hi">{e.label}</span>
          </button>
        {:else}
          {@const on = chosen === e.id}
          {@const chords = progressionText(e.id, scale)}
          <div class="row" class:on role="option" aria-selected={on} tabindex="-1" data-row={e.id} onpointerdown={() => (picked = e.id)}>
            <button
              class="listen"
              class:playing={playing === e.id}
              aria-label={t("pr.progressionListen")}
              data-test="pr-progression-listen"
              onclick={() => onlisten(e.id, voicing)}>{#if playing === e.id}{@render stop()}{:else}{@render play()}{/if}</button
            >
            <span class="name">{e.name}</span>
            <span class="m-spacer"></span>
            <span class="m-num m-lbl chords" use:watchCut={e.id} use:tip={cut === e.id ? chords : null}>{chords}</span>
          </div>
        {/if}
      {/each}
    </div>
  </ScrollArea>
  <div class="foot">
    <span class="m-lbl">{t("pr.progressionHint")}</span>
    <span class="m-spacer"></span>
    <span class="m-lbl">{t("pr.voicing")}</span>
    <div class="switch" role="group" aria-label={t("pr.voicing")}>
      <Button on={voicing === "root"} onclick={() => setVoicing("root")} test="pr-voicing-root">{t("pr.voicingRoot")}</Button>
      <Button on={voicing === "common"} onclick={() => setVoicing("common")} test="pr-voicing-common">{t("pr.voicingCommon")}</Button>
    </div>
    <button class="m-btn" aria-disabled={chosen === null || undefined} data-test="pr-progression-place" onclick={place}>{t("pr.progressionPlace")}</button>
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
  /* The bottom line gives the list its width; chords too long for it are cut (the whole text is in the tip). */
  .rows {
    width: 0;
    min-width: 100%;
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
  .switch {
    display: flex;
    gap: var(--space-1);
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
  .chords {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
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
