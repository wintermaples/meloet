<!-- 「ペダルのにごり取り」 while it is open (pedalFix.open): how many spots, 「強さ」, a row for each spot (the
     place, what was found, 「聞く」, 「直しから外す」) and 「直す」. 「聞く」 goes a quarter note before the chord and plays the
     take as it is now. 「直す」 sends fixPedal for the rows left in: one step, a new take. The look of RetakeBox; it stands
     fixed at the right, just above the row of bands and the status line. Rust finds the spots (PianoRollView.pedal). -->
<script lang="ts">
  import type { PedalSpotView } from "../../bridge";
  import { songBusy } from "../../commands/keydown";
  import { current, send } from "../../state/app.svelte";
  import { shown } from "../../state/shown.svelte";
  import { t } from "../../text";
  import { mapOf } from "../../time/bars";
  import { fixCommand, listenTick, pedalFixable, PEDAL_STRENGTHS, shownSpots, spotPlace, spotText, strengthLabel } from "./pedal";
  import { pedalFix, pedalFixFor, togglePedalSpot } from "./pedalFix.svelte";

  const app = $derived(current.state);
  // Drawn from what Rust found in the take that is drawn; 「直す」 is sent only while that take is Rust's.
  const view = $derived(shown.marks?.pedal ?? null);
  const take = $derived(app?.pianoRoll.take ?? null);
  const live = $derived(shown.marks !== null && shown.marks.take === take);
  const busy = $derived(app ? songBusy(app) : true);
  const map = $derived(app ? mapOf(app.timeline) : null);
  const excluded = $derived(new Set(pedalFix.excluded));
  const rows = $derived(view ? shownSpots(view, pedalFix.strength).map((i) => view.spots[i]!) : []);
  const command = $derived(view ? fixCommand(take, view, pedalFix.strength, excluded) : null);
  const count = $derived(command?.type === "fixPedal" ? command.spots.length : 0);

  $effect(() => pedalFixFor(app?.arrange.pianoRollClip ?? null));
  $effect(() => {
    if (take === null) pedalFix.open = false;
  });

  function listen(spot: PedalSpotView): void {
    if (busy || !app) return;
    send({ type: "locate", tick: listenTick(spot) });
    if (app.transport.state === "stopped") send({ type: "playStop" });
  }

  function fix(): void {
    if (busy || !command || !live) return;
    send(command);
  }
</script>

{#if pedalFix.open && view && map && take !== null}
  <div class="window" role="dialog" aria-label={t("pedal.title")} data-test="pedal-box">
    <div class="row">
      <span class="m-name grow">{t("pedal.title")}</span>
      <button class="m-btn" data-test="pedal-close" onclick={() => (pedalFix.open = false)}>{t("button.close")}</button>
    </div>
    <div class="row">
      <span class="m-lbl grow" data-test="pedal-found">{rows.length > 0 ? t("pedal.found", { count: rows.length }) : t("pedal.none")}</span>
      <span class="m-lbl">{t("pedal.strength")}</span>
      {#each PEDAL_STRENGTHS as s (s)}
        <button class="m-btn" class:on={pedalFix.strength === s} aria-pressed={pedalFix.strength === s} data-test="pedal-strength-{s}" onclick={() => (pedalFix.strength = s)}
          >{strengthLabel(s)}</button
        >
      {/each}
    </div>
    {#if rows.length > 0}
      <div class="lines">
        {#each rows as spot (spot.at)}
          {@const out = excluded.has(spot.at)}
          <div class="line" class:out={out || !pedalFixable(spot)} data-test="pedal-row">
            <span class="bar">{spotPlace(spot, map)}</span>
            <span class="what" data-test="pedal-what">{spotText(spot)}</span>
            <button class="m-btn" aria-disabled={busy} data-test="pedal-listen" onclick={() => listen(spot)}>{t("pedal.listen")}</button>
            {#if pedalFixable(spot)}
              <button class="m-btn" aria-pressed={out} data-test="pedal-exclude" onclick={() => togglePedalSpot(spot.at)}>{out ? t("pedal.include") : t("pedal.exclude")}</button>
            {/if}
          </div>
        {/each}
      </div>
    {/if}
    <div class="row foot">
      <span class="m-lbl grow">{t("pedal.note")}</span>
      <button class="m-btn" class:on={count > 0 && !busy} aria-disabled={busy || count === 0} data-test="pedal-fix" onclick={fix}>{t("pedal.fix", { count })}</button>
    </div>
  </div>
{/if}

<style>
  .window {
    position: fixed;
    z-index: 40;
    right: var(--space-3);
    bottom: calc(var(--size-status) + var(--size-bandrow) + var(--space-2));
    min-width: var(--part-list-width);
    max-width: calc(100vw - 2 * var(--space-3));
    width: max-content;
    max-height: 50vh;
    display: flex;
    flex-direction: column;
    background: var(--color-gray-3);
    border: var(--line-hair) solid var(--color-gray-8);
  }
  .row {
    height: var(--size-toolbar);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-3);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    white-space: nowrap;
    overflow: hidden;
  }
  .row.foot {
    border-bottom: 0;
    border-top: var(--line-hair) solid var(--color-line-row);
  }
  .grow {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .lines {
    overflow-y: auto;
    min-height: 0;
  }
  .line {
    height: var(--size-row);
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-3);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    white-space: nowrap;
    cursor: default;
  }
  .line:last-child {
    border-bottom: 0;
  }
  .bar {
    flex-shrink: 0;
    color: var(--color-gray-8);
  }
  .what {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--color-gray-10);
  }
  .line.out .what {
    color: var(--color-gray-7);
  }
  .m-btn.on,
  .m-btn.on:hover {
    border-color: var(--color-accent-ink);
    background: var(--color-accent);
    color: var(--color-accent-fg);
  }
  .m-btn[aria-disabled="true"] {
    color: var(--color-gray-7);
  }
</style>
