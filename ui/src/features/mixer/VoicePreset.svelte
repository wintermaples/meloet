<!-- 「声の音 ▾」 above the inserts of a vocal track's strip, and 「強さ」 under it while a preset is chosen (spec 3).
     The button opens the list 「なし」, 「くっきり」 … under it (the chosen one checked); a row is one step. With a preset chosen the button
     has the look of Button "on" and reads its name, 「くっきり（変えてあります）」 after a hand change; a name that does not fit ends with 「…」
     and shows whole on hover.
     「強さ」 is a bar as a send's: hold and move left and right (1 px is 1 %, as the pan knob); only the sound moves first (commit: false at
     most once a frame), release is one step, Esc cancels (mixControl). ← → ↑ ↓ by 1 %, 10 % with Shift, Home 60 %, Enter or a double click
     on the number to type. Neither works while counting in or recording.
     `rows` keeps the strips level: every strip has as many rows as the strip that has the most (MixerStrips), empty where there is nothing. -->
<script lang="ts">
  import { VOICE_PRESETS, VOICE_STRENGTH_DEFAULT, type VoicePresetView } from "../../bridge";
  import { tipOf } from "../../parts/tip.svelte";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import { openContextMenu, type MenuEntry } from "../../parts/menu/contextMenu.svelte";
  import { metrics } from "../../state/metrics.svelte";
  import ValueField from "../../parts/ValueField.svelte";
  import { mixControl } from "./control.svelte";
  import { STRENGTH_HOME, parseStrength, stepStrength, strengthAt, strengthText, voiceLabel } from "./voice";

  let { track = null, voice = null, rows }: { track?: number | null; voice?: VoicePresetView | null; rows: number } = $props();

  const busy = $derived(current.state?.transport.state === "recording" || current.state?.transport.state === "countIn");
  const chosen = $derived(voice !== null && voice.preset !== null);

  const c = mixControl<number>({
    value: () => voice?.strength ?? VOICE_STRENGTH_DEFAULT,
    read: (start, dx) => strengthAt(start, dx, metrics.scale),
    make: (strength, commit) => ({ type: "setVoiceStrength", track: track ?? 0, strength, commit }),
    step: stepStrength,
    home: () => STRENGTH_HOME,
    parse: parseStrength,
  });

  let button = $state<HTMLElement>();
  let nameEl = $state<HTMLElement>();
  const cutTip = () => (nameEl && voice && nameEl.scrollWidth > nameEl.clientWidth ? voiceLabel(voice) : null);

  function open(): void {
    if (busy || !button || track === null || !voice) return;
    const id = track;
    const choose = (preset: VoicePresetView["preset"]) => () => send({ type: "setVoicePreset", track: id, preset });
    const entries: MenuEntry[] = [
      { kind: "row", label: "voice.preset.none", usable: true, checked: voice.preset === null, run: choose(null) },
      { kind: "separator" },
      ...VOICE_PRESETS.map(
        (p): MenuEntry => ({ kind: "row", label: `voice.preset.${p.id}`, usable: true, checked: voice?.preset === p.id, run: choose(p.id) }),
      ),
    ];
    const r = button.getBoundingClientRect();
    openContextMenu(r.left, r.bottom, entries);
  }

  /** The bar grows with transform, snapped to screen pixels; its size comes from the page's ResizeObserver (as SendBar). */
  let box = $state<DOMRectReadOnly>();
  const width = $derived(Math.round(box?.width ?? 0));
  const scale = (v: number) => {
    const f = v / 100;
    return `scaleX(${width > 0 ? Math.round(f * width * metrics.dpr) / metrics.dpr / width : f})`;
  };
</script>

{#if rows > 0}
  <div class="voice" data-test="mixer-voice">
    <div class="row">
      {#if voice}
        <button
          class="m-plain menu"
          class:on={chosen}
          class:usable={!busy}
          aria-disabled={busy || undefined}
          aria-haspopup="menu"
          data-test="mixer-voice-button"
          data-preset={voice.preset ?? "none"}
          bind:this={button}
          use:tipOf={cutTip}
          onclick={open}><span class="cut" bind:this={nameEl}>{voiceLabel(voice)}</span><span class="mark">{t("voice.open")}</span></button
        >
      {/if}
    </div>
    {#if rows > 1}
      <div class="row">
        {#if voice && chosen}
          <span class="m-lbl lbl">{t("voice.strength")}</span>
          <div
            class="hit"
            class:usable={!busy}
            role="slider"
            tabindex={busy ? -1 : 0}
            aria-label={t("voice.strength")}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={c.shown}
            aria-valuetext={strengthText(c.shown)}
            aria-disabled={busy || undefined}
            data-test="mixer-voice-strength"
            data-strength={c.shown}
            onpointerdown={(e) => !busy && c.down(e)}
            onpointermove={c.move}
            onpointerup={c.up}
            onpointercancel={() => c.cancel()}
            onkeydown={(e) => !busy && c.keydown(e)}
            onkeyup={c.keyup}
            onblur={c.blur}
          >
            <div class="bar" bind:contentRect={box}>
              <div class="fill" style:transform={scale(c.shown)}></div>
              {#if c.drag}
                <div class="from" style:width="{c.drag.from}%" data-test="mixer-voice-strength-from"></div>
              {/if}
            </div>
          </div>
          {#if c.typing}
            <span class="value"><ValueField initial={String(c.shown)} label={t("voice.strength")} onsubmit={(text) => c.submit(text)} oncancel={c.stopTyping} /></span>
          {:else}
            <span class="m-num value live"
              ><span class="in m-typable" role="presentation" data-test="mixer-voice-strength-text" ondblclick={() => !busy && c.startTyping()}
                >{strengthText(c.shown)}</span
              ></span
            >
          {/if}
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  .voice {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    gap: calc(var(--space-1) / 2);
  }
  .row {
    height: var(--size-row);
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }
  /* The look of Button (spec 2 "Button"), the whole width of the strip; on: a preset is chosen. */
  .menu {
    flex: 1;
    min-width: 0;
    height: var(--part-button-height);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-1);
    padding: 0 var(--space-1);
    border: var(--line-hair) solid var(--color-gray-5);
    border-radius: var(--radius-1);
    background: var(--color-gray-4);
    color: var(--color-gray-7);
    white-space: nowrap;
    cursor: default;
  }
  .menu.usable {
    border-color: var(--color-gray-6);
    color: var(--color-gray-9);
    cursor: pointer;
  }
  .menu.usable:hover {
    border-color: var(--color-gray-8);
    color: var(--color-gray-10);
  }
  .menu.usable:active {
    background: var(--color-gray-2);
    border-color: var(--color-gray-8);
  }
  .menu.on,
  .menu.on:hover {
    border-color: var(--color-accent-ink);
    background: var(--color-accent);
    color: var(--color-accent-fg);
  }
  .menu:focus-visible {
    outline: var(--line-hair) solid var(--color-gray-10);
    outline-offset: var(--line-hair);
  }
  .cut {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .mark {
    flex-shrink: 0;
  }
  .lbl {
    flex-shrink: 0;
  }
  .hit {
    flex: 1;
    min-width: 0;
    align-self: stretch;
    display: flex;
    align-items: center;
    touch-action: none;
  }
  .hit.usable {
    cursor: ew-resize;
  }
  .bar {
    position: relative;
    flex: 1;
    height: var(--part-meter-horizontal);
    background: var(--color-gray-0);
  }
  .fill {
    height: 100%;
    background: var(--color-accent-ink);
    transform-origin: 0 50%;
  }
  .hit:not(.usable) .fill {
    background: var(--color-gray-7);
  }
  .from {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    border: var(--line-hair) solid var(--color-gray-7);
  }
  .value {
    flex-shrink: 0;
    display: flex;
    justify-content: flex-end;
    width: calc(var(--space-6) + var(--space-4));
    text-align: right;
  }
  /* Text that changes while dragging goes in a box out of the flow (like .live in Strip.svelte). */
  .live {
    position: relative;
  }
  .live::before {
    content: "\200b";
  }
  .live > .in {
    position: absolute;
    inset: 0;
    overflow: hidden;
    white-space: nowrap;
  }
</style>
