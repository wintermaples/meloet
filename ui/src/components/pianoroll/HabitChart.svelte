<!-- Round 14 E11: 「タイミングのクセ」 under 「クセを残す」 of the quantize panel (spec 3, round 14 E11). One bar cut into the cells of
     the quantize settings; for each cell a bar from the line in the middle to where its notes usually are (later is up; accent when
     the quantize keeps it, gray.7 when it puts it right) and a thin line for the spread. The rows under it read out the cell under
     the pointer, or the strongest habit. Plain HTML: it changes only when the notes or the settings change. -->
<script lang="ts">
  import type { HabitCellView, HabitChartView } from "../../bridge";
  import { t } from "../../text";
  import { habitBeatLines, habitColumns, habitMainCell, habitReadout } from "./habit";

  let { chart }: { chart: HabitChartView } = $props();

  const columns = $derived(habitColumns(chart));
  let pointed = $state<number | null>(null);
  const read = $derived<HabitCellView | null>(chart.cells.find((c) => c.at === pointed) ?? habitMainCell(chart));
  const readout = $derived(read ? habitReadout(chart, read) : null);
</script>

<div class="chart" role="img" aria-label={t("habit.title")} data-test="habit-chart" onpointerleave={() => (pointed = null)}>
  <span class="m-lbl side late">{t("habit.late")}</span>
  <span class="m-lbl side early">{t("habit.early")}</span>
  {#each habitBeatLines(chart) as left (left)}
    <span class="beat" style:left="{left}%"></span>
  {/each}
  <span class="zero"></span>
  {#each columns as c (c.cell.at)}
    <span
      class="col"
      class:read={read?.at === c.cell.at}
      style:left="{c.left}%"
      style:width="{c.width}%"
      role="presentation"
      data-test="habit-cell"
      data-at={c.cell.at}
      onpointerenter={() => (pointed = c.cell.at)}
    >
      <span class="bar" class:kept={c.kept} style:top="{c.bar.top}%" style:height="{c.bar.height}%"></span>
      <span class="whisker" style:top="{c.whisker.top}%" style:height="{c.whisker.height}%"></span>
    </span>
  {/each}
</div>
{#if readout}
  <div class="rw" data-test="habit-place">
    <span class="m-lbl grow">{readout.place}</span>
    <span class="m-lbl" class:kept={read?.kept !== 0}>{readout.verdict}</span>
  </div>
  <div class="rw" data-test="habit-usual">
    <span class="m-lbl grow">{t("habit.usual")}</span>
    <span class="m-num m-hi">{readout.usual}</span>
  </div>
  <div class="rw" data-test="habit-spread">
    <span class="m-lbl grow">{t("habit.spread")}</span>
    <span class="m-num m-hi">{readout.spread}</span>
  </div>
{/if}

<style>
  .chart {
    position: relative;
    height: calc(var(--size-row) * 3);
    flex-shrink: 0;
    margin: 0 var(--space-3) 0 var(--mock-inspector-indent);
    background: var(--color-gray-2);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    overflow: hidden;
  }
  .side {
    position: absolute;
    left: var(--space-1);
    color: var(--color-gray-7);
    pointer-events: none;
  }
  .late {
    top: 0;
  }
  .early {
    bottom: 0;
  }
  .beat {
    position: absolute;
    top: 0;
    bottom: 0;
    width: var(--line-hair);
    background: var(--color-line-grid);
  }
  .zero {
    position: absolute;
    left: 0;
    right: 0;
    top: 50%;
    height: var(--line-hair);
    background: var(--color-line-beat);
  }
  .col {
    position: absolute;
    top: 0;
    bottom: 0;
  }
  .col.read {
    background: var(--color-gray-4);
  }
  .bar {
    position: absolute;
    left: 25%;
    right: 25%;
    min-height: var(--line-hair);
    background: var(--color-gray-7);
  }
  .bar.kept {
    background: var(--color-accent);
  }
  .whisker {
    position: absolute;
    left: 50%;
    width: var(--line-hair);
    background: var(--color-gray-9);
  }
  /* The rows of the inspector (.rw of NoteInspector). */
  .rw {
    height: var(--size-row);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-3) 0 var(--mock-inspector-indent);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    white-space: nowrap;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .kept {
    color: var(--color-accent-ink);
  }
</style>
