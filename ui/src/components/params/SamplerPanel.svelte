<!-- The parameters of a sound of the song's audio (round 14 E4), under the name rows of ParamsPanel: what it is made of,
     「並べ方」 (one sound on every key, or slices at the onsets or at the beats; one step each), and for a sound on every key
     its rows (SamplerRow): 「はじめ」「おわり」「ループ」 with its two ends, 「もとの高さ」, 「立ち上がり」「おちつくまで」「おちつく大きさ」
     「のび」. A change is one step 「音色を変える」 and changes every track that plays the sound. Nothing while counting in or
     recording. -->
<script lang="ts">
  import type { SamplerKeysView, SamplerLayout, SamplerView } from "../../bridge";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import Button from "../Button.svelte";
  import SamplerRow from "./SamplerRow.svelte";
  import { keysOf, keysRows, pieceText, withField, type KeysField } from "./samplerRows";

  let { track, view }: { track: number; view: SamplerView } = $props();

  const busy = $derived(current.state!.transport.state === "recording" || current.state!.transport.state === "countIn");
  const layout = $derived<SamplerLayout>(view.form.kind === "keys" ? "keys" : view.form.by);
  const keys = $derived<SamplerKeysView | null>(keysOf(view.form));
  const rows = $derived(keys ? keysRows(view, keys) : []);
  const LAYOUTS: readonly [SamplerLayout, "sampler.layoutKeys" | "sampler.layoutOnsets" | "sampler.layoutBeats"][] = [
    ["keys", "sampler.layoutKeys"],
    ["onsets", "sampler.layoutOnsets"],
    ["beats", "sampler.layoutBeats"],
  ];

  function set(field: KeysField, v: number): void {
    if (!keys || busy) return;
    send({ type: "setSamplerKeys", track, keys: withField(keys, field, v) });
  }
</script>

<div class="sampler" data-test="sampler-panel">
  <span class="m-lbl piece" data-test="sampler-piece">{pieceText(view)}</span>
  <div class="layout">
    <span class="m-lbl">{t("sampler.layout")}</span>
    <span class="choices">
      {#each LAYOUTS as [l, label] (l)}
        <Button on={layout === l} disabled={busy} onclick={() => layout !== l && send({ type: "setSamplerLayout", track, layout: l })} test={`sampler-layout-${l}`}
          >{t(label)}</Button
        >
      {/each}
    </span>
  </div>
  {#if view.form.kind === "slices"}
    <span class="slices" data-test="sampler-slices">{t("sampler.slices", { count: view.form.cuts.length })}</span>
  {:else}
    <div class="rows">
      {#each rows as r (r.field)}
        <SamplerRow
          name={r.name}
          value={r.value}
          scale={r.scale}
          text={r.text}
          disabled={r.disabled || busy}
          toggle={r.toggle}
          onset={(v) => set(r.field, v)}
          test={`sampler-row-${r.field}`}
        />
      {/each}
    </div>
  {/if}
</div>

<style>
  .sampler {
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow-y: auto;
  }
  .piece {
    padding: var(--space-2) var(--space-3) 0;
  }
  .layout {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding: var(--space-2) var(--space-3);
    border-bottom: var(--line-hair) solid var(--color-line-row);
  }
  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }
  .slices {
    padding: var(--space-2) var(--space-3);
  }
  .rows {
    display: flex;
    flex-direction: column;
  }
</style>
