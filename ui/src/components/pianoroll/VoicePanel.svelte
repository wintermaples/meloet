<!-- The right panel of the piano roll while it shows a vocal clip (round 13, V5): what is done to the chosen blobs of the voice.
     「揺れを平らに」 is a 0–100 % slider (only the screen moves while it is held; one fixPitch on release), 「スケールに寄せる」 a button.
     With no blob chosen, while counting in or recording, and until the voice is found, both are 「使えない」.
     「作り方」 (user:2026-11-29) is the clip's: a list of 「声向き（PSOLA）」 and 「なめらか（Stretch）」 (the pattern of 「揃える」 in NoteInspector),
     one setPitchMethod on a pick. While the voice's engine cannot be used for the clip it shows 「なめらか（Stretch）」 with 「声向き（PSOLA）」 disabled.
     「使えない」 while counting in or recording.
     Timing (round 14 R4): the row 「頭」 says how far the head of the first chosen blob is from the nearest line of the piano roll's
     grid (「28 ms おそい」); 「頭を拍に寄せる」 puts the heads of the chosen blobs on the lines (one snapVoiceBlobs). 「主旋律」 is a list
     of the other vocal tracks and 「なし」 (setVoiceLead; not part of the song); 「主旋律にそろえる」 puts the chosen heads on the
     lead's (one alignVoiceBlobs), 「使えない」 until a lead is chosen and its voice is found.
     「ハモリを作る…」 (round 14 R2) opens a list of 「3 度上」, 「3 度下」, 「オクターブ上」 and 「オクターブ下」; a pick sends one makeHarmony
     for the whole clip (no blob has to be chosen). 「使えない」 until the voice is found, while counting in or recording, and
     for a clip of 「いいとこ取り」.
     「お手本」 (round 14 R9) is the list of the guide melody (setSingGuide; not part of the song): 「自動（1 ピアノ）」, 「なし」, the
     keys tracks; 「歌い直しリスト」 opens the list of the clip's track (openRetakeList, RetakeBox.svelte).
     The heading and its count are drawn by the band part (PianoRoll.svelte). -->
<script lang="ts">
  import type { HarmonyKind, PitchMethod } from "../../bridge";
  import { songBusy } from "../../keys/attach";
  import { menuOpened } from "../../lib/menu";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import { gridTick, mapOf, meterAtOf } from "../../time/bars";
  import ChoiceMenu from "../ChoiceMenu.svelte";
  import { guideLabel, guideRows, guideValue } from "../retake/retake";
  import { gridTicks } from "./geom";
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

  // ---- Timing (round 14 R4) ----

  const map = $derived(mapOf(app.timeline));
  const grid = $derived(app.pianoRoll.grid);
  /** One step of the piano roll's grid at `tick`, and the line of it nearest to `tick`. */
  const stepAt = (tick: number) => gridTicks(grid, meterAtOf(map, tick));
  const lineOf = (tick: number) => gridTick(map, tick, stepAt(tick), false, grid.division === 0);
  /** How far the head of the first chosen blob is after the nearest line, in whole ms (before it: less than 0). */
  const headMs = $derived.by(() => {
    const head = chosen[0]?.head;
    return head === undefined ? null : Math.round((map.secondsAt(head) - map.secondsAt(lineOf(head))) * 1000) + 0;
  });
  const headText = $derived(
    headMs === null
      ? t("voice.none")
      : headMs === 0
        ? t("voice.headOn")
        : headMs > 0
          ? t("voice.headLate", { ms: String(headMs) })
          : t("voice.headEarly", { ms: String(-headMs) }),
  );

  function snapHeads(): void {
    const layout = voice.layout;
    const first = chosen[0];
    if (!usable || !layout || !first) return;
    sendFix({ type: "snapVoiceBlobs", clip: layout.clip, take: layout.take, blobs: chosen.map((b) => b.from), grid: stepAt(first.head) });
  }

  const lead = $derived(voice.view?.lead ?? null);
  /** The vocal tracks that can be the lead: every one but the shown clip's own. */
  const leadTracks = $derived(app.song.tracks.filter((tr) => tr.kind.kind === "vocal" && !tr.clips.some((c) => c.id === voice.view?.clip)));
  const leadRows = $derived([
    { value: null as number | null, label: t("voice.leadNone") },
    ...leadTracks.map((tr) => ({ value: tr.id as number | null, label: t("track.label", { number: tr.number, name: tr.name }) })),
  ]);
  const leadLabel = $derived(leadRows.find((r) => r.value === (lead?.track ?? null))?.label ?? t("voice.leadNone"));
  const alignUsable = $derived(usable && lead?.state === "ready");

  function pickLead(track: number | null): void {
    closeMenu();
    if (methodUsable && track !== (lead?.track ?? null)) send({ type: "setVoiceLead", track });
  }

  function align(): void {
    const layout = voice.layout;
    if (!alignUsable || !layout) return;
    sendFix({ type: "alignVoiceBlobs", clip: layout.clip, take: layout.take, blobs: chosen.map((b) => b.from) });
  }

  // ---- 「ハモリを作る…」 (round 14 R2) ----

  /** The shown clip has pieces of several takes (「いいとこ取り」): the voice here is of one of them only. */
  const comped = $derived(app.song.tracks.some((tr) => tr.clips.some((c) => c.id === voice.view?.clip && c.comp.length > 0)));
  const harmonyUsable = $derived(voice.view?.state === "ready" && !comped && !songBusy(app));
  const harmonyRows: { value: HarmonyKind; label: string }[] = [
    { value: "thirdAbove", label: t("voice.harmonyThirdAbove") },
    { value: "thirdBelow", label: t("voice.harmonyThirdBelow") },
    { value: "octaveAbove", label: t("voice.harmonyOctaveAbove") },
    { value: "octaveBelow", label: t("voice.harmonyOctaveBelow") },
  ];

  function pickHarmony(kind: HarmonyKind): void {
    closeMenu();
    const view = voice.view;
    if (view && harmonyUsable) send({ type: "makeHarmony", clip: view.clip, take: view.take, kind });
  }

  // ---- 「お手本」 and 「歌い直しリスト」 (round 14 R9) ----

  const guide = $derived(app.workspace.singGuide);
  const guideMenu = $derived(guideRows(guide, app.song.tracks));
  /** The vocal track of the shown clip. */
  const clipTrack = $derived(app.song.tracks.find((tr) => tr.clips.some((c) => c.id === voice.view?.clip)) ?? null);

  function pickGuide(value: string): void {
    closeMenu();
    const choice = guideMenu.find((r) => r.value === value)?.choice;
    if (choice && value !== guideValue(guide.choice)) send({ type: "setSingGuide", guide: choice });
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
  /** Which list is open: 「作り方」, 「主旋律」, 「ハモリを作る…」 or 「お手本」. */
  let open = $state<"method" | "lead" | "harmony" | "guide" | null>(null);
  let methodButton = $state<HTMLButtonElement>();
  let leadButton = $state<HTMLButtonElement>();
  let harmonyButton = $state<HTMLButtonElement>();
  let guideButton = $state<HTMLButtonElement>();
  const opener = () => (open === "lead" ? leadButton : open === "harmony" ? harmonyButton : open === "guide" ? guideButton : methodButton);
  let popup = $state<HTMLElement>();
  let place = $state<{ right: number; top: number | null; bottom: number | null; maxHeight: number }>({ right: 0, top: null, bottom: null, maxHeight: 0 });

  /** Opens just below or above the row (whichever has more room), its right edge on the row's. */
  function placeMenu(): void {
    const row = opener()?.closest(".rw, .buttons");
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
    const button = opener();
    open = null;
    if (hadFocus) button?.focus();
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
    if ((!methodUsable && open !== "guide") || (open === "harmony" && !harmonyUsable)) open = null;
  });

  $effect(() => {
    if (!open) return;
    placeMenu();
    window.addEventListener("resize", placeMenu);
    const forget = menuOpened(() => closeMenu());
    const onDown = (ev: PointerEvent) => {
      const target = ev.target as Node | null;
      if (target && (popup?.contains(target) || opener()?.contains(target))) return;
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
        aria-expanded={open === "method"}
        data-test="voice-method"
        bind:this={methodButton}
        onclick={() => (open = open === "method" ? null : "method")}>{METHOD_LABELS[method]}</button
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
  <div class="rw" aria-disabled={!usable} data-test="voice-head">
    <span class={usable ? "m-lbl grow" : "off grow"}>{t("voice.head")}</span>
    <span class={usable ? "" : "off"}>{headText}</span>
  </div>
  <div class="buttons">
    <button class="m-btn" aria-disabled={!usable} data-test="voice-snap-heads" onclick={snapHeads}>{t("voice.snapHeads")}</button>
  </div>
  {#if methodUsable}
    <div class="rw">
      <span class="m-lbl grow">{t("voice.lead")}</span>
      <button
        class="m-plain m-hi pick"
        aria-haspopup="menu"
        aria-expanded={open === "lead"}
        data-test="voice-lead"
        bind:this={leadButton}
        onclick={() => (open = open === "lead" ? null : "lead")}>{leadLabel}</button
      >
    </div>
  {:else}
    <div class="rw" aria-disabled="true" data-test="voice-lead">
      <span class="off grow">{t("voice.lead")}</span>
      <span class="off">{leadLabel}</span>
    </div>
  {/if}
  <div class="buttons">
    <button class="m-btn" aria-disabled={!alignUsable} data-test="voice-align" onclick={align}>{t("voice.align")}</button>
  </div>
  {#if lead && lead.state !== "ready"}
    <div class="hint m-lbl" data-test="voice-lead-state">{t(lead.state === "listening" ? "voice.leadListening" : "voice.leadUnreadable")}</div>
  {/if}
  <div class="buttons">
    <button
      class="m-btn"
      aria-haspopup="menu"
      aria-expanded={open === "harmony"}
      aria-disabled={!harmonyUsable}
      data-test="voice-harmony"
      bind:this={harmonyButton}
      onclick={() => {
        if (harmonyUsable) open = open === "harmony" ? null : "harmony";
      }}>{t("voice.harmony")}</button
    >
  </div>
  <div class="rw">
    <span class="m-lbl grow">{t("retake.guide")}</span>
    <button
      class="m-plain m-hi pick"
      aria-haspopup="menu"
      aria-expanded={open === "guide"}
      data-test="voice-guide"
      bind:this={guideButton}
      onclick={() => (open = open === "guide" ? null : "guide")}>{guideLabel(guide, app.song.tracks)}</button
    >
  </div>
  <div class="buttons">
    <button class="m-btn" aria-disabled={!clipTrack} data-test="voice-retake" onclick={() => clipTrack && send({ type: "openRetakeList", track: clipTrack.id })}
      >{t("retake.open")}</button
    >
  </div>
  {#if chosen.length === 0 && voice.view?.state === "ready"}
    <div class="hint m-lbl">{t("voice.hint")}</div>
    <div class="hint m-lbl">{t("voice.hintTime")}</div>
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
    {#if open === "harmony"}
      <ChoiceMenu heading={null} label={t("voice.harmony")} rows={harmonyRows} onpick={pickHarmony} test="voice-harmony-menu" />
    {:else if open === "guide"}
      <ChoiceMenu
        heading={t("retake.guide")}
        rows={guideMenu.map((r) => ({ value: r.value, label: r.label }))}
        selected={guideValue(guide.choice)}
        onpick={pickGuide}
        test="voice-guide-menu"
      />
    {:else if open === "lead"}
      <ChoiceMenu heading={t("voice.lead")} rows={leadRows} selected={lead?.track ?? null} onpick={pickLead} test="voice-lead-menu" />
    {:else}
      <ChoiceMenu heading={t("voice.method")} rows={methodRows} selected={method} onpick={pickMethod} test="voice-method-menu" />
    {/if}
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
