<!-- The box of 「歌詞を貼る…」 (spec 3 V1): under the lyrics lane where it was right-clicked, a field for many lines. Each line that
     is not empty goes one bar apart from the head of that bar, as one step (Rust splits the lines and keeps them; the reading on the status line
     counts them the same way). 「貼る」 or Mod Enter sends one intent; 「やめる」, Esc or a press outside closes it. The look of the arpeggio window. -->
<script lang="ts">
  import { onMount, tick } from "svelte";
  import { menuOpened } from "../../parts/menu/openMenu";
  import { send } from "../../state/app.svelte";
  import { t } from "../../text";
  import type { TempoMap } from "../../time/tempoMap";
  import Button from "../../parts/Button.svelte";
  import { dragReading } from "../../state/drag.svelte";

  interface Props {
    /** The tick right-clicked, and where the box goes (px of the page). */
    at: { tick: number; x: number; y: number };
    map: TempoMap;
    onclose: () => void;
  }
  let { at, map, onclose }: Props = $props();

  let draft = $state("");
  let field = $state<HTMLTextAreaElement>();
  let popup = $state<HTMLElement>();
  let left = $state(0);

  const count = $derived(draft.split(/\r\n|\n|\r/).filter((l) => l.trim() !== "").length);
  const bar = $derived(map.meterAt(at.tick).bar + 1);

  function toBody(node: HTMLElement): { destroy(): void } {
    document.body.append(node);
    return { destroy: () => node.remove() };
  }

  function done(): void {
    const command = count > 0 ? { type: "pasteLyrics" as const, tick: at.tick, text: draft } : null;
    onclose();
    if (command) send(command);
  }

  onMount(() => {
    left = at.x;
    void tick().then(() => {
      const width = popup?.offsetWidth ?? 0;
      if (left + width > window.innerWidth) left = Math.max(0, window.innerWidth - width);
      field?.focus();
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

  $effect(() => {
    dragReading.text = count > 0 ? t("lyrics.readPaste", { count, bar }) : null;
    return () => {
      dragReading.text = null;
    };
  });

  function key(e: KeyboardEvent): void {
    if (e.isComposing) return;
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) done();
    else if (e.key === "Escape") onclose();
    else return;
    e.preventDefault();
    // The box is in body, where the document's key handler (commands/keydown.ts) is the next listener.
    e.stopImmediatePropagation();
  }
</script>

<div class="popup" style:left="{left}px" style:top="{at.y}px" use:toBody bind:this={popup} data-test="lyrics-paste">
  <div class="window" role="presentation">
    <div class="row m-lbl">{t("lyrics.pasteHint")}</div>
    <textarea
      class="lines"
      rows="8"
      spellcheck="false"
      aria-label={t("menu.pasteLyrics")}
      data-test="lyrics-paste-field"
      bind:this={field}
      bind:value={draft}
      onkeydown={key}
    ></textarea>
    <div class="row buttons">
      <Button onclick={onclose}>{t("button.cancel")}</Button>
      <Button primary disabled={count === 0} onclick={done} test="lyrics-paste-ok">{t("lyrics.paste")}</Button>
    </div>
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
  .row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    white-space: normal;
  }
  .buttons {
    justify-content: flex-end;
  }
  .lines {
    box-sizing: border-box;
    width: 100%;
    padding: var(--space-1);
    background: var(--color-gray-0);
    border: var(--line-hair) solid var(--color-gray-10);
    border-radius: var(--radius-1);
    color: var(--color-gray-10);
    font: inherit;
    resize: none;
    outline: none;
  }
</style>
