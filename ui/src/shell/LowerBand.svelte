<!-- An open lower band (piano roll, mixer, undo history). The piano roll includes its content (pianoroll/PianoRoll.svelte).
     The mixer is the tool row (the signal flow text and the meter unit; the scene mixer; 「ミュートのセット ▾」 and 「残したミックス ▾」, which go into the overflow part when the row has no room, mock LA-Mix720) and the strips (mixer/MixerStrips.svelte). The undo history is history/HistoryHead.svelte and history/HistoryList.svelte. The heading row is the top row of the band in and F-History. Pressing 「▾ 名前」 folds the band. -->
<script lang="ts">
  import type { Band } from "../bridge";
  import { term, tipWhenCut } from "../parts/tipState.svelte";
  import { current, send } from "../state/app.svelte";
  import { t, type TextKey } from "../text";
  import { HistoryHead, HistoryList } from "../features/history";
  import { metrics } from "../state/metrics.svelte";
  import { MixerStrips, MuteSetsButton, MixSnapshotsButton, muteSetEntries, mixSnapshotEntries } from "../features/mixer";
  import { PianoRoll } from "../features/pianoroll";
  import Button from "../parts/Button.svelte";
  import Overflow from "../parts/Overflow.svelte";
  import { fold, type Folded, type FoldStep } from "../parts/fit";
  import { listEntries } from "../parts/menu/contextMenuState.svelte";
  import type { ListEntry } from "../parts/menu/list";
  import type { BoxAt } from "../parts/place";

  let { band, height }: { band: Band; height: number } = $props();

  // ---- The mixer head: 「残したミックス ▾」, then 「ミュートのセット ▾」 go into the overflow part (spec 3 "Head of the mixer band") ----

  type MixerHeadPart = "muteSets" | "mixSnapshots";
  const MIXER_HEAD_ORDER: readonly FoldStep<MixerHeadPart>[] = [
    { part: "mixSnapshots", leaves: "overflow" },
    { part: "muteSets", leaves: "overflow" },
  ];
  let head = $state<HTMLElement>();
  let foldButton = $state<HTMLElement>();
  let unit = $state<HTMLElement>();
  let rulers = $state<HTMLElement>();
  let folded = $state<Folded<MixerHeadPart>>({ shown: { muteSets: true, mixSnapshots: true }, inOverflow: new Set(), need: 0 });

  /** The width an element takes in the row, its margins included. */
  function outer(el: HTMLElement): number {
    const s = getComputedStyle(el);
    return el.offsetWidth + (parseFloat(s.marginLeft) || 0) + (parseFloat(s.marginRight) || 0);
  }
  // The sentence counts at its whole width: the buttons leave before it is cut.
  function measureHead(): void {
    if (!head || !foldButton || !unit || !rulers) return;
    const s = getComputedStyle(head);
    const gap = parseFloat(s.columnGap) || 0;
    const pad = (parseFloat(s.paddingLeft) || 0) + (parseFloat(s.paddingRight) || 0);
    const ruler = (part: string) => rulers!.querySelector<HTMLElement>(`[data-part="${part}"]`)?.offsetWidth ?? 0;
    // The fold button, the sentence, the spacer and the unit, with the three gaps between them.
    const base = pad + outer(foldButton) + ruler("flow") + outer(unit) + 3 * gap;
    const widths = { base, muteSets: ruler("muteSets") + gap, mixSnapshots: ruler("mixSnapshots") + gap };
    const next = fold(MIXER_HEAD_ORDER, head.clientWidth, widths, {}, metrics.px("part.songmenu.width") + gap);
    const same =
      next.shown.muteSets === folded.shown.muteSets &&
      next.shown.mixSnapshots === folded.shown.mixSnapshots &&
      next.inOverflow.size === folded.inOverflow.size;
    if (!same) folded = next;
  }
  $effect(() => {
    if (band !== "mixer" || !head || !rulers) return;
    const seen = new ResizeObserver(measureHead);
    seen.observe(head);
    for (const el of rulers.children) seen.observe(el);
    measureHead();
    return () => seen.disconnect();
  });

  // Where a small box opened from the overflow part's rows goes (the button's bottom left, set as the list opens).
  const overflowAt: BoxAt = { x: 0, y: 0 };
  const headOverflow = $derived.by((): ListEntry[] => {
    if (band !== "mixer" || folded.inOverflow.size === 0 || !current.state) return [];
    const state = current.state;
    const rows: ListEntry[] = [];
    if (folded.inOverflow.has("muteSets"))
      rows.push({ kind: "row", label: t("menu.muteSets"), id: "menu.muteSets", usable: true, sub: listEntries(muteSetEntries(state, send, overflowAt)) });
    if (folded.inOverflow.has("mixSnapshots"))
      rows.push({
        kind: "row",
        label: t("menu.mixSnapshots"),
        id: "menu.mixSnapshots",
        usable: true,
        sub: listEntries(mixSnapshotEntries(state, send, overflowAt)),
      });
    return rows;
  });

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
    <div class="head" bind:this={head}>
      <button class="m-plain fold m-focus-in" onclick={() => send({ type: "toggleBand", band })} data-test="band-fold" bind:this={foldButton}>
        <span class="m-hi">▾</span>
        {#if name}
          {#if TERMS[band]}<span class="m-name" use:term={TERMS[band]!}>{t(name)}</span>{:else}<span class="m-name">{t(name)}</span>{/if}
        {/if}
      </button>
      {#if band === "mixer"}
        <span class="m-lbl flow" data-test="mixer-flow" use:tipWhenCut>{t("mixer.flow")}</span>
        <span class="m-spacer"></span>
        {#if folded.shown.muteSets}<MuteSetsButton />{/if}
        {#if folded.shown.mixSnapshots}<MixSnapshotsButton />{/if}
        <span class="m-lbl unit" data-test="mixer-unit" bind:this={unit}
          >{t("mixer.meterUnit")} <span class="m-num" use:term={"dB"}>{t("mixer.db")}</span></span
        >
        <Overflow rows={headOverflow} onopen={(at) => Object.assign(overflowAt, at)} test="mixer-overflow" />
        <span class="rulers" aria-hidden="true" bind:this={rulers}>
          <span class="m-lbl" data-part="flow">{t("mixer.flow")}</span>
          <span data-part="muteSets"><Button>{t("mixer.muteSets")}</Button></span>
          <span data-part="mixSnapshots"><Button>{t("mixer.mixSnapshots")}</Button></span>
        </span>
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
  /* The sentence is the part cut with 「…」 (its whole text shows on hover, parts/tipState.svelte.ts); the unit stays. */
  .flow {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .unit {
    flex-shrink: 0;
  }
  .rulers {
    position: absolute;
    display: flex;
    visibility: hidden;
    pointer-events: none;
  }
  .rulers > span {
    display: flex;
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
