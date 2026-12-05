<!-- The 「素材」 list of the shelf (spec 3; the proposal card's picture). The person's folders, each a heading
     (open at first, folded and opened by a press, right-click 「さがしなおす」「棚から外す」), and their loops and one-shots: star, ▶ / ■,
     the file's name and on the right 「0.4 秒」 or 「2 小節 ・ 120 → 96」 (and the key), or 「クラウドにだけあります」 for a file
     that is not on the PC (the owner; its use says so on the status line, from Rust). A press chooses a row and it sounds at the
     song's tempo (Rust: SelectMaterial); held and moved, it is placed on the arrange where it is let go of (materialDrag.svelte.ts).
     Rows and headings are all part.shelfrow.height high: only the visible ones are made. -->
<script lang="ts">
  import type { AppState, MaterialView } from "../../bridge";
  import { MATERIALS_MAX } from "../../bridge";
  import ScrollArea from "../../parts/ScrollArea.svelte";
  import { tip } from "../../parts/tipState.svelte";
  import { send } from "../../state/app.svelte";
  import { t } from "../../text";
  import { mapOf } from "../../time/bars";
  import Button from "../../parts/Button.svelte";
  import { openContextMenu } from "../../parts/menu/contextMenuState.svelte";
  import { metrics } from "../../state/metrics.svelte";
  import { currentMaterials, materialPlayCommand, shelfUi } from "./shelfUi.svelte";
  import { holdMaterial } from "./materialDrag.svelte";
  import { materialDetail, type MaterialEntry, type MaterialHeading, type MaterialRow } from "./materialList";

  let { app }: { app: AppState } = $props();

  const materials = $derived(app.materials);
  const model = $derived(currentMaterials(app));
  const pick = $derived(app.shelf.material);
  const map = $derived(mapOf(app.timeline));
  const songBpm = $derived(map.tempoAt(app.transport.position));
  const quartersPerBar = $derived.by(() => {
    const m = map.meterAt(app.transport.position);
    return (m.num * 4) / m.den;
  });

  /** How long a row is on the arrange, in quarter notes: at its own tempo; a one-shot at the song's. */
  function quarters(item: MaterialView): number | null {
    if (item.lengthMs === null) return null;
    const bpm = item.tempoCenti === null ? songBpm : item.tempoCenti / 100;
    return ((item.lengthMs / 1000) * bpm) / 60;
  }

  function press(e: PointerEvent, row: MaterialRow): void {
    if (e.button !== 0) return;
    shelfUi.keys = true;
    if (pick?.material !== row.item.id) send({ type: "selectMaterial", material: row.item.id });
    holdMaterial(e, row.item.id, row.name, quarters(row.item), send);
  }

  function toggleFolder(h: MaterialHeading): void {
    shelfUi.materialsOpen = { ...shelfUi.materialsOpen, [h.id]: h.folded };
  }

  function folderMenu(e: MouseEvent, h: MaterialHeading): void {
    e.preventDefault();
    openContextMenu(e.clientX, e.clientY, [
      { kind: "row", label: "material.rescan", usable: !materials.scanning, run: () => send({ type: "rescanMaterials" }) },
      { kind: "row", label: "material.remove", usable: true, run: () => send({ type: "removeMaterialFolder", folder: h.folder }) },
    ]);
  }

  // ---- Only the visible rows are made (every entry is one row high) ----

  let viewport = $state<HTMLDivElement>();
  let scrollTop = $state(0);
  let viewH = $state(0);
  const rowPx = $derived(metrics.px("part.shelfrow.height"));
  const OVERSCAN = 8;
  const range = $derived.by(() => {
    const n = model.entries.length;
    if (viewH <= 0 || rowPx <= 0) return { from: 0, to: Math.min(n, 64) };
    const first = Math.floor(scrollTop / rowPx);
    const last = Math.ceil((scrollTop + viewH) / rowPx);
    return { from: Math.max(0, first - OVERSCAN), to: Math.min(n, last + OVERSCAN) };
  });
  const visible = $derived(model.entries.slice(range.from, range.to));

  $effect(() => {
    const v = viewport;
    if (!v) return;
    const read = () => {
      scrollTop = v.scrollTop;
      viewH = v.clientHeight;
    };
    read();
    v.addEventListener("scroll", read, { passive: true });
    const observer = new ResizeObserver(read);
    observer.observe(v);
    return () => {
      v.removeEventListener("scroll", read);
      observer.disconnect();
    };
  });

  // The row chosen with ↑ ↓ stays in view.
  $effect(() => {
    const id = pick?.material;
    const v = viewport;
    if (id === undefined || !v) return;
    const at = model.entries.findIndex((e) => e.kind === "material" && e.item.id === id);
    if (at < 0) return;
    const top = at * rowPx;
    if (top < v.scrollTop) v.scrollTop = top;
    else if (top + rowPx > v.scrollTop + v.clientHeight) v.scrollTop = top + rowPx - v.clientHeight;
  });
</script>

{#snippet star(on: boolean)}
  <svg class="star" class:on viewBox="0 0 12 12" aria-hidden="true"
    ><path d="M6 .5l1.7 3.6 3.9.5-2.9 2.7.7 3.9L6 9.3 2.6 11.2l.7-3.9L.4 4.6l3.9-.5z" /></svg
  >
{/snippet}

{#snippet row(r: MaterialRow)}
  {@const chosen = pick?.material === r.item.id}
  {@const sounding = chosen && (pick?.state === "playing" || pick?.state === "loading")}
  <div class="row" class:selected={chosen} role="presentation" data-material={r.item.id} data-test="material-row" onpointerdown={(e) => press(e, r)}>
    <button
      class="m-plain star-hit m-focus-in"
      aria-label={t("shelf.favorite")}
      aria-pressed={r.item.star}
      data-test="material-star"
      onpointerdown={(e) => e.stopPropagation()}
      onclick={() => send({ type: "toggleMaterialStar", material: r.item.id })}>{@render star(r.item.star)}</button
    >
    <button
      class="sample"
      class:playing={sounding}
      aria-label={t("material.play")}
      data-test="material-play"
      onpointerdown={(e) => e.stopPropagation()}
      onclick={() => {
        shelfUi.keys = true;
        const c = materialPlayCommand(app, r.item.id);
        if (c) send(c);
      }}
      >{#if sounding}<svg class="icon" viewBox="0 0 10 10" aria-hidden="true"><path d="M1 1h8v8h-8z" /></svg>{:else}<svg
          class="icon"
          viewBox="0 0 10 10"
          aria-hidden="true"><path d="M1 0l8 5-8 5z" /></svg
        >{/if}</button
    >
    <span class="name">{r.name}</span>
    {#if chosen && pick?.state === "loading"}
      <span class="m-lbl" data-test="material-loading">{t("shelf.sampleLoading")}</span>
    {:else if chosen && pick?.state === "unreadable"}
      <span class="m-lbl" data-test="material-unreadable">{t("material.unreadable")}</span>
    {:else if r.item.onlineOnly}
      <span class="m-lbl" data-test="material-online-only">{t("material.onlineOnly")}</span>
    {:else if r.item.tempoGuessed}
      <span class="m-num m-lbl detail" use:tip={t("material.guessed")} data-test="material-detail">{materialDetail(r.item, songBpm, quartersPerBar)}</span>
    {:else}
      <span class="m-num m-lbl detail" data-test="material-detail">{materialDetail(r.item, songBpm, quartersPerBar)}</span>
    {/if}
  </div>
{/snippet}

{#snippet entry(e: MaterialEntry)}
  {#if e.kind === "material"}
    {@render row(e)}
  {:else}
    <button
      class="m-plain group m-focus-in"
      onclick={() => toggleFolder(e)}
      oncontextmenu={(ev) => folderMenu(ev, e)}
      data-folder={e.folder}
      data-test="material-folder"
    >
      <span class={e.folded ? "m-lbl" : "m-hi"}>{e.folded ? "▸" : "▾"}</span>
      <span class="m-hi group-name">{e.label}</span>
      <span class="m-num m-lbl">{e.missing ? t("material.missing") : e.count}</span>
    </button>
  {/if}
{/snippet}

<div class="materials" data-test="materials">
  <div class="group section">
    <span class="m-lbl section-name">{t("material.section")}</span>
    <Button onclick={() => send({ type: "addMaterialFolder" })} test="material-add-folder">{t("material.addFolder")}</Button>
  </div>
  {#if materials.folders.length === 0}
    <div class="notice" data-test="materials-empty"><span class="say">{t("material.empty")}</span></div>
  {/if}
  {#if materials.scanning}
    <div class="line m-lbl" data-test="materials-scanning">{t("material.scanning")}</div>
  {:else if materials.cut}
    <div class="line m-lbl" data-test="materials-cut">{t("material.cut", { max: MATERIALS_MAX })}</div>
  {/if}
  <ScrollArea bind:viewport data-test="material-list">
    <div style:height="{range.from * rowPx}px"></div>
    {#each visible as e (e.id)}
      {@render entry(e)}
    {/each}
    <div style:height="{(model.entries.length - range.to) * rowPx}px"></div>
  </ScrollArea>
  {#if materials.items.length > 0}
    <div class="line hint m-lbl" data-test="materials-hint">{t("material.hint")}</div>
  {/if}
</div>

<style>
  .materials {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .group {
    height: var(--part-shelfrow-group);
    flex-shrink: 0;
    width: 100%;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-3);
    background: var(--color-gray-4);
    white-space: nowrap;
  }
  .group-name,
  .section-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  button.group:hover {
    box-shadow: inset 0 0 0 var(--line-hair) var(--color-gray-8);
  }
  .row {
    height: var(--part-shelfrow-height);
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-3) 0 var(--space-2);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    white-space: nowrap;
    cursor: pointer;
  }
  .row:hover {
    box-shadow: inset 0 0 0 var(--line-hair) var(--color-gray-8);
  }
  .row.selected {
    background: var(--color-gray-4);
    border-left: var(--line-mark) solid var(--color-accent-ink);
    padding-left: calc(var(--space-2) - var(--line-mark));
  }
  .star-hit {
    width: var(--mock-shelf-star-hit);
    height: var(--mock-shelf-star-hit);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .star {
    width: var(--part-shelfrow-star);
    height: var(--part-shelfrow-star);
    fill: none;
    stroke: var(--color-gray-7);
    stroke-width: 1;
  }
  .star.on {
    fill: var(--color-gray-10);
    stroke: var(--color-gray-10);
  }
  .sample {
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
  .sample:hover {
    border-color: var(--color-gray-8);
    color: var(--color-gray-10);
  }
  .sample.playing {
    border-color: var(--color-accent-ink);
    background: var(--color-accent);
    color: var(--color-accent-fg);
  }
  .icon {
    width: var(--part-button-icon);
    height: var(--part-button-icon);
    fill: currentColor;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--color-gray-10);
  }
  .detail {
    flex-shrink: 0;
  }
  .notice {
    flex-shrink: 0;
    padding: var(--space-2) var(--space-3);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    border-left: var(--line-mark) solid var(--color-gray-8);
  }
  .say {
    white-space: normal;
  }
  .line {
    flex-shrink: 0;
    padding: var(--space-1) var(--space-3);
    white-space: normal;
  }
  .hint {
    border-top: var(--line-hair) solid var(--color-line-thin);
  }
</style>
