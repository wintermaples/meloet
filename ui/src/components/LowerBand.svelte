<!-- An open lower band (piano roll, mixer, undo history). The piano roll includes its content (pianoroll/PianoRoll.svelte).
     The mixer is the tool row (the signal flow text and the meter unit; mock F4-Mixer; 「ミュートのセット ▾」 in the room they leave) and the strips (mixer/MixerStrips.svelte). The undo history is history/HistoryHead.svelte and history/HistoryList.svelte. The heading row is the top row of the band in A-Mixer and F-History. Pressing 「▾ 名前」 folds the band. -->
<script lang="ts">
  import type { Band } from "../bridge";
  import { term } from "../parts/tip.svelte";
  import { send } from "../state/app.svelte";
  import { t, type TextKey } from "../text";
  import HistoryHead from "./history/HistoryHead.svelte";
  import HistoryList from "./history/HistoryList.svelte";
  import { metrics } from "../state/metrics.svelte";
  import MixerStrips from "./mixer/MixerStrips.svelte";
  import MuteSetsButton from "./mixer/MuteSetsButton.svelte";
  import MixSnapshotsButton from "./mixer/MixSnapshotsButton.svelte";
  import PianoRoll from "./pianoroll/PianoRoll.svelte";

  let { band, height }: { band: Band; height: number } = $props();

  const NAMES: Partial<Record<Band, TextKey>> = {
    pianoRoll: "band.pianoRoll",
    mixer: "band.mixer",
    history: "band.history",
  };
  const name = $derived(NAMES[band]);
  /** Names of bands that have a term tip (spec 5; 「取り消しの履歴」 is not in spec 5). */
  const TERMS: Partial<Record<Band, string>> = { mixer: "ミキサー" };
</script>

{#if band === "pianoRoll"}
  <PianoRoll {height} />
{:else}
  <section class="band" style:height="{metrics.scaled(height)}px" data-band={band}>
    <div class="head">
      <button class="m-plain fold m-focus-in" onclick={() => send({ type: "toggleBand", band })} data-test="band-fold">
        <span class="m-hi">▾</span>
        {#if name}
          {#if TERMS[band]}<span class="m-name" use:term={TERMS[band]!}>{t(name)}</span>{:else}<span class="m-name">{t(name)}</span>{/if}
        {/if}
      </button>
      {#if band === "mixer"}
        <span class="m-lbl">{t("mixer.flow")}</span>
        <span class="m-spacer"></span>
        <MuteSetsButton />
        <MixSnapshotsButton />
        <span class="m-lbl unit" data-cut-off>{t("mixer.meterUnit")} <span class="m-num" use:term={"dB"}>{t("mixer.db")}</span></span>
      {:else if band === "history"}
        <HistoryHead />
      {/if}
    </div>
    <div class="body">
      {#if band === "mixer"}<MixerStrips />{:else if band === "history"}<HistoryList />{/if}
    </div>
  </section>
{/if}

<style>
  .band {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--color-gray-2);
  }
  .head {
    height: var(--size-toolbar);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-3);
    background: var(--color-gray-4);
    border-bottom: var(--line-hair) solid var(--color-gray-6);
    white-space: nowrap;
  }
  /* Where the head is too narrow (scaled up), the unit is the part cut off, at the band's edge as before (its padding
     takes the head's). */
  .unit {
    min-width: 0;
    overflow: hidden;
    margin-right: calc(-1 * var(--space-3));
    padding-right: var(--space-3);
  }
  /* The pressable part starts at the left end of the band. States follow the button in spec 2 (border drawn inside). */
  .fold {
    align-self: stretch;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    margin: 0 calc(-1 * var(--space-2)) 0 calc(-1 * var(--space-3));
    padding: 0 var(--space-2) 0 var(--space-3);
  }
  .fold:hover {
    box-shadow: inset 0 0 0 var(--line-hair) var(--color-gray-8);
  }
  .fold:active {
    background: var(--color-gray-2);
    box-shadow: inset 0 0 0 var(--line-hair) var(--color-gray-8);
  }
  .body {
    flex: 1;
    min-height: 0;
  }
</style>
