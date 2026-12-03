<!-- The box that writes or changes a chord of the 「コード」 lane (spec 3 E7): under the lane where it was opened. A field for a
     typed name (Enter keeps it), the chords of the key at that place (調の和音) and the kinds on the root. Pressing a chord sounds it on the
     selected track while it is held (only to hear it: no step); letting go over it writes it (one intent). Esc or a press outside closes
     it. The look of the lyrics paste box. -->
<script lang="ts">
  import { onDestroy, onMount, tick } from "svelte";
  import type { ChordName, KeyName } from "../../bridge";
  import { menuOpened } from "../../parts/menu/openMenu";
  import { charLimit } from "../../parts/charLimit";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import { scaleName } from "../../model/format";
  import { Auditioner, fixedOr100 } from "../pianoroll";
  import { chordKeys, chordText, keyChordNames, parseChord, sameChord, shapesOn } from "./chordLane";

  interface Props {
    /** Where the box goes (px of the page). */
    at: { x: number; y: number };
    /** The chord there now; null for a new one. */
    chord: ChordName | null;
    /** The key at that place. */
    keyName: KeyName | null;
    onpick: (chord: ChordName) => void;
    onclose: () => void;
  }
  let { at, chord, keyName, onpick, onclose }: Props = $props();

  let draft = $state("");
  let unread = $state(false);
  let field = $state<HTMLInputElement>();
  let popup = $state<HTMLElement>();
  let left = $state(0);

  const ofKey = $derived(keyChordNames(keyName));
  const root = $derived(chord?.root ?? keyName?.root ?? 0);
  const shapes = $derived(shapesOn(root));

  const audition = new Auditioner((c) => void send(c));
  onDestroy(() => audition.stop());

  function press(e: PointerEvent, c: ChordName): void {
    if (e.button !== 0) return;
    const state = current.state;
    if (state) audition.play(chordKeys(c), fixedOr100(state));
  }
  const release = () => audition.stop();

  function pick(c: ChordName): void {
    audition.stop();
    if (!chord || !sameChord(chord, c)) onpick(c);
    onclose();
  }

  function toBody(node: HTMLElement): { destroy(): void } {
    document.body.append(node);
    return { destroy: () => node.remove() };
  }

  onMount(() => {
    left = at.x;
    draft = chord ? chordText(chord) : "";
    void tick().then(() => {
      const width = popup?.offsetWidth ?? 0;
      if (left + width > window.innerWidth) left = Math.max(0, window.innerWidth - width);
      field?.focus();
      field?.select();
    });
    const outside = (e: PointerEvent) => {
      if (popup && !popup.contains(e.target as Node)) onclose();
    };
    window.addEventListener("pointerdown", outside, true);
    const unmenu = menuOpened(onclose);
    return () => {
      window.removeEventListener("pointerdown", outside, true);
      unmenu();
    };
  });

  function key(e: KeyboardEvent): void {
    if (e.isComposing) return;
    if (e.key === "Escape") onclose();
    else if (e.key === "Enter" && e.target === field) {
      const c = parseChord(draft);
      if (c) pick(c);
      else unread = draft.trim() !== "";
    } else return;
    e.preventDefault();
    // The box is in body, where the document's key handler (commands/keydown.ts) is the next listener.
    e.stopImmediatePropagation();
  }
</script>

{#snippet chordButton(c: ChordName)}
  {@const on = chord !== null && sameChord(chord, c)}
  <button
    class="m-btn m-num chord"
    class:on
    aria-pressed={on}
    onpointerdown={(e) => press(e, c)}
    onpointerup={release}
    onpointerleave={release}
    onpointercancel={release}
    onclick={() => pick(c)}
    data-test="chord-pick">{chordText(c)}</button
  >
{/snippet}

<div class="popup" style:left="{left}px" style:top="{at.y}px" use:toBody bind:this={popup} onkeydown={key} role="presentation" data-test="chord-picker">
  <div class="window">
    <input
      class="text-field m-num"
      type="text"
      spellcheck="false"
      autocomplete="off"
      use:charLimit={16}
      placeholder={t("chords.typeHint")}
      aria-label={t("chords.name")}
      data-test="chord-field"
      bind:this={field}
      bind:value={draft}
      oninput={() => (unread = false)}
    />
    {#if unread}<div class="m-lbl" data-test="chord-unread">{t("chords.unread")}</div>{/if}
    <div class="m-lbl">
      {t("pr.keyChords")}{#if keyName}{" "}<span class="m-num">{scaleName(keyName.root, keyName.mode)}</span>{/if}
    </div>
    {#if ofKey.length > 0}
      <div class="buttons">
        {#each ofKey as c (`${c.root}${c.quality}`)}{@render chordButton(c)}{/each}
      </div>
    {:else}
      <div class="m-lbl off">{t("chords.noKey")}</div>
    {/if}
    <div class="m-lbl">{t("chords.shapes")}</div>
    <div class="buttons">
      {#each shapes as c (c.quality)}{@render chordButton(c)}{/each}
    </div>
    <div class="m-lbl hint">{t("chords.pickHint")}</div>
  </div>
</div>

<style>
  .popup {
    position: fixed;
    z-index: 40;
  }
  .window {
    width: var(--size-shelf);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-3);
    background: var(--color-gray-3);
    border: var(--line-hair) solid var(--color-gray-8);
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }
  .chord {
    height: var(--part-toggle-size);
    min-width: var(--space-6);
    padding: 0 var(--space-1);
  }
  .chord.on,
  .chord.on:hover {
    border-color: var(--color-accent-ink);
    background: var(--color-accent);
    color: var(--color-accent-fg);
  }
  .text-field {
    box-sizing: border-box;
    width: 100%;
    height: var(--part-toggle-size);
    padding: 0 var(--space-1);
    background: var(--color-gray-0);
    border: var(--line-hair) solid var(--color-gray-10);
    border-radius: var(--radius-1);
    color: var(--color-gray-10);
    font: inherit;
    outline: none;
  }
  .off,
  .hint {
    white-space: normal;
  }
</style>
