<!-- 「チューナー」 of the input meter's right part (spec 3, round 13 V9): the switch (accent while on), and while on the nearest
     note and cents of the input (「A4 +12」, 「—」 with no pitch) with a bar from −50 to +50 cents beside it, the two in a box as
     wide as the velocity reading and its bar (mock.input-meter.velocity). In the full meter the reading is under the switch;
     in the slim one beside it. The reading and its bar change about 20 times a second while a voice comes in: they are under
     the inputMeter canvas (a cover slot that is stamped with what is shown), so that WebKit draws them in the canvas's frames.
     `measuring`: the copy in the ruler, always with the reading. `reading`: whether there is room for the reading. -->
<script lang="ts">
  import type { MicPitch } from "../bridge";
  import { glSlot } from "../gl/slot";
  import { current, send } from "../state/app.svelte";
  import { t } from "../text";
  import { tunerFill, tunerStamp, tunerText, tunerWidest } from "./tuner";

  let { track, slim, measuring, reading = true }: { track: number; slim: boolean; measuring: boolean; reading?: boolean } = $props();

  const on = $derived(current.state?.workspace.tuner ?? false);
  function toggle(): void {
    send({ type: "setTuner", on: !on });
  }

  // Telemetry comes at 60 Hz: what is shown is made again only when the note or the cents change.
  const heard = $derived(on ? (current.telemetry?.mics.find((m) => m.track === track)?.pitch ?? null) : null);
  const note = $derived(heard?.note ?? -1);
  const cents = $derived(heard?.cents ?? 0);
  const pitch = $derived<MicPitch | null>(note < 0 ? null : { note, cents });
  const fill = $derived(tunerFill(pitch));
</script>

<div class="tuner" class:slim data-part={measuring ? "tuner" : null} data-test={measuring ? null : "tuner-part"}>
  {#if measuring}
    <span class="switch" data-part="tuner-switch">{t("meter.tuner")}</span>
  {:else}
    <button class="switch" class:on aria-pressed={on} data-test="tuner" onclick={toggle}>{t("meter.tuner")}</button>
  {/if}
  {#if measuring}
    <span class="reading"><span class="text">{tunerWidest()}</span><span class="bar"></span></span>
  {:else if on && reading}
    <span class="reading" use:glSlot={{ kind: "cover", stamp: tunerStamp(pitch) }}>
      <span class="text">
        <span class="widest">{tunerWidest()}</span>
        <span class="now" class:none={pitch === null} data-test="tuner-reading">{tunerText(pitch)}</span>
      </span>
      <span class="bar" aria-hidden="true">
        {#if fill}<span class="fill" style:left="{fill.from * 100}%" style:width="{fill.width * 100}%"></span>{/if}
        <span class="middle"></span>
      </span>
    </span>
  {/if}
</div>

<style>
  .tuner {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-1);
  }
  .tuner.slim {
    flex-direction: row;
    align-items: center;
    gap: var(--space-2);
  }
  /* As the input meter's other switches (「固定」, 「アルペジオ」): the toggle of spec 2, accent while on. */
  .switch {
    box-sizing: border-box;
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: var(--part-toggle-size);
    min-width: var(--part-toggle-size);
    padding: 0 var(--space-1);
    border: var(--line-hair) solid var(--color-gray-6);
    border-radius: var(--radius-1);
    background: var(--color-gray-1);
    color: var(--color-gray-8);
    font: inherit;
    cursor: pointer;
  }
  .switch:hover {
    border-color: var(--color-gray-8);
    color: var(--color-gray-10);
  }
  .switch:active {
    background: var(--color-gray-2);
    border-color: var(--color-gray-8);
  }
  .switch.on {
    border-color: var(--color-accent-ink);
    background: var(--color-accent);
    color: var(--color-accent-fg);
  }
  .reading {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    width: var(--mock-input-meter-velocity);
  }
  .text {
    position: relative;
    flex-shrink: 0;
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--color-gray-10);
  }
  .widest {
    visibility: hidden;
  }
  .now {
    position: absolute;
    left: 0;
    top: 0;
  }
  .now.none {
    color: var(--color-gray-8);
  }
  /* −50 at the left end, +50 at the right end; the middle is in tune. */
  .bar {
    position: relative;
    flex: 1;
    min-width: 0;
    height: var(--mock-input-meter-velocity-bar);
    background: var(--color-meter-ground-mic);
  }
  .fill {
    position: absolute;
    top: 0;
    bottom: 0;
    background: var(--color-accent-ink);
  }
  .middle {
    position: absolute;
    left: calc(50% - var(--line-hair) / 2);
    top: 0;
    bottom: 0;
    width: var(--line-hair);
    background: var(--color-gray-8);
  }
</style>
