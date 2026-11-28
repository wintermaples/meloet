<!-- The right panel of the piano roll while it shows a vocal clip (round 13, V5): what is done to the chosen blobs of the voice.
     「揺れを平らに」 is a 0–100 % slider (only the screen moves while it is held; one fixPitch on release), 「スケールに寄せる」 a button.
     With no blob chosen, while counting in or recording, and until the voice is found, both are 「使えない」.
     The heading and its count are drawn by the band part (PianoRoll.svelte). -->
<script lang="ts">
  import { songBusy } from "../../keys/attach";
  import { current } from "../../state/app.svelte";
  import { t } from "../../text";
  import PercentSlider from "./PercentSlider.svelte";
  import { sendFix, voice } from "./voice.svelte";

  const app = $derived(current.state!);
  const chosen = $derived(voice.chosen);
  const usable = $derived(chosen.length > 0 && voice.view?.state === "ready" && !songBusy(app));
  /** The chosen blobs' value when they all have the same one; else that of the first. */
  const flatten = $derived(chosen[0]?.flatten ?? 0);
  let moving = $state(false);

  function fix(change: { kind: "flatten"; percent: number } | { kind: "toScale" }): void {
    const layout = voice.layout;
    if (!usable || !layout) return;
    sendFix({ type: "fixPitch", clip: layout.clip, take: layout.take, blobs: chosen.map((b) => b.from), change });
  }
</script>

<div class="voice" data-test="voice-panel">
  {#if usable}
    <div class="rw slider-row" class:moving>
      <span class="m-lbl slider-label">{t("voice.flatten")}</span>
      <PercentSlider value={flatten} label={t("voice.flatten")} test="voice-flatten" onchange={(percent) => fix({ kind: "flatten", percent })} onmoving={(on) => (moving = on)} />
    </div>
  {:else}
    <div class="rw" aria-disabled="true" data-test="voice-flatten">
      <span class="off grow">{t("voice.flatten")}</span>
      <span class="off">{t("voice.none")}</span>
    </div>
  {/if}
  <div class="buttons">
    <button class="m-btn" aria-disabled={!usable} data-test="voice-to-scale" onclick={() => fix({ kind: "toScale" })}>{t("voice.toScale")}</button>
  </div>
  {#if chosen.length === 0 && voice.view?.state === "ready"}
    <div class="hint m-lbl">{t("voice.hint")}</div>
  {/if}
</div>

<style>
  .voice {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--color-gray-3);
    overflow: hidden;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .rw {
    height: var(--size-row);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-3);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    white-space: nowrap;
  }
  .off {
    color: var(--color-gray-7);
  }
  .slider-row:hover {
    box-shadow: inset 0 0 0 var(--line-hair) var(--color-gray-8);
  }
  .slider-row:hover .slider-label {
    color: var(--color-gray-10);
  }
  .slider-row.moving,
  .slider-row.moving:hover {
    background: var(--color-gray-4);
    box-shadow: inset var(--line-mark) 0 0 0 var(--color-accent-ink);
  }
  .buttons {
    flex-shrink: 0;
    display: flex;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-bottom: var(--line-hair) solid var(--color-line-row);
  }
  .hint {
    padding: var(--space-2) var(--space-3);
    white-space: normal;
  }
</style>
