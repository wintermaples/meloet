<!-- The right panel of the piano roll while it shows a vocal clip (round 13, V5): what is done to the chosen blobs of the voice.
     「揺れを平らに」 is a 0–100 % slider (only the screen moves while it is held; one fixPitch on release), 「スケールに寄せる」 a button.
     With no blob chosen, while counting in or recording, and until the voice is found, both are 「使えない」.
     「作り方」 (user:2026-11-29) is the clip's: a list of 「声向き（PSOLA）」 and 「なめらか（Stretch）」 (the pattern of 「揃える」 in NoteInspector),
     one setPitchMethod on a pick. While the voice's engine cannot be used for the clip it shows 「なめらか（Stretch）」 with 「声向き（PSOLA）」 disabled.
     「使えない」 while counting in or recording.
     The heading and its count are drawn by the band part (PianoRoll.svelte). -->
<script lang="ts">
  import type { PitchMethod } from "../../bridge";
  import { songBusy } from "../../keys/attach";
  import { menuOpened } from "../../lib/menu";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import ChoiceMenu from "../ChoiceMenu.svelte";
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

  // ---- 「作り方」 ----

  const methodUsable = $derived(voice.view !== null && !songBusy(app));
  /** What makes the pitch now: the stretcher also when the clip keeps 「声向き（PSOLA）」 but its engine cannot be used. */
  const method = $derived<PitchMethod>(voice.view?.psola === false ? "stretch" : (voice.view?.method ?? "psola"));
  const METHOD_LABELS: Record<PitchMethod, string> = { psola: t("voice.methodPsola"), stretch: t("voice.methodStretch") };
  const methodRows = $derived([
    { value: "psola" as PitchMethod, label: METHOD_LABELS.psola, usable: voice.view?.psola ?? false },
    { value: "stretch" as PitchMethod, label: METHOD_LABELS.stretch },
  ]);
  let open = $state(false);
  let methodButton = $state<HTMLButtonElement>();
  let popup = $state<HTMLElement>();
  let place = $state<{ right: number; top: number | null; bottom: number | null; maxHeight: number }>({ right: 0, top: null, bottom: null, maxHeight: 0 });

  /** Opens just below or above the row (whichever has more room), its right edge on the row's. */
  function placeMenu(): void {
    const row = methodButton?.closest(".rw");
    if (!row) return;
    const r = row.getBoundingClientRect();
    const below = window.innerHeight - r.bottom;
    const above = r.top;
    place =
      below >= above
        ? { right: window.innerWidth - r.right, top: r.bottom, bottom: null, maxHeight: below }
        : { right: window.innerWidth - r.right, top: null, bottom: window.innerHeight - r.top, maxHeight: above };
  }

  function closeMenu(): void {
    const hadFocus = popup?.contains(document.activeElement) ?? false;
    open = false;
    if (hadFocus) methodButton?.focus();
  }

  function pickMethod(picked: PitchMethod): void {
    closeMenu();
    const view = voice.view;
    if (view && methodUsable && picked !== view.method) send({ type: "setPitchMethod", clip: view.clip, method: picked });
  }

  function toBody(node: HTMLElement): { destroy(): void } {
    document.body.append(node);
    return { destroy: () => node.remove() };
  }

  $effect(() => {
    if (!methodUsable) open = false;
  });

  $effect(() => {
    if (!open) return;
    placeMenu();
    window.addEventListener("resize", placeMenu);
    const forget = menuOpened(() => closeMenu());
    const onDown = (ev: PointerEvent) => {
      const target = ev.target as Node | null;
      if (target && (popup?.contains(target) || methodButton?.contains(target))) return;
      closeMenu();
    };
    document.addEventListener("pointerdown", onDown, true);
    return () => {
      forget();
      window.removeEventListener("resize", placeMenu);
      document.removeEventListener("pointerdown", onDown, true);
    };
  });
</script>

<div class="voice" data-test="voice-panel">
  {#if methodUsable}
    <div class="rw">
      <span class="m-lbl grow">{t("voice.method")}</span>
      <button
        class="m-plain m-hi pick"
        aria-haspopup="menu"
        aria-expanded={open}
        data-test="voice-method"
        bind:this={methodButton}
        onclick={() => (open = !open)}>{METHOD_LABELS[method]}</button
      >
    </div>
  {:else}
    <div class="rw" aria-disabled="true" data-test="voice-method">
      <span class="off grow">{t("voice.method")}</span>
      <span class="off">{METHOD_LABELS[method]}</span>
    </div>
  {/if}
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

{#if open}
  <div
    class="popup"
    use:toBody
    bind:this={popup}
    style:right="{place.right}px"
    style:top={place.top === null ? null : `${place.top}px`}
    style:bottom={place.bottom === null ? null : `${place.bottom}px`}
    style:max-height="{place.maxHeight}px"
  >
    <ChoiceMenu heading={t("voice.method")} rows={methodRows} selected={method} onpick={pickMethod} test="voice-method-menu" />
  </div>
{/if}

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
  .pick:hover {
    text-decoration: underline;
  }
  .popup {
    position: fixed;
    z-index: 40;
    display: flex;
    flex-direction: column;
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
