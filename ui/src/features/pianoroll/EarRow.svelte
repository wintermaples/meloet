<!-- The row of 「耳コピ」 (no mock, spec 3 E12, readings spec 7 A-33 E12), under the row of the takes while the desk is open on
     the piano roll of a keys track. 24 high. 「聞く音 ▾」 (the reference and the vocal tracks), ▶ / ■ (the loop's range heard slower with
     its pitch kept, again and again), 「速さ 75 % ▾」, the three focuses, and at the right what the desk is doing. Nothing here is a step.
     The notes found are drawn in the note area, and a press on one writes it (Roll, ear.ts). -->
<script lang="ts">
  import type { EarSource } from "../../bridge";
  import { menuOpened } from "../../parts/menu/openMenu";
  import { tip } from "../../parts/tipState.svelte";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import ChoiceMenu from "../../parts/ChoiceMenu.svelte";
  import { rollShowsDrums } from "../../model/drums";
  import { EAR_FOCUSES, EAR_SPEEDS, earSourceLabel, earStateText, sameSource } from "./ear";
  import { shown } from "../../state/shown.svelte";

  const app = $derived(current.state!);
  const clip = $derived(shown.clip);
  const ear = $derived(app.pianoRoll.ear);
  const shownHere = $derived(ear !== null && !(clip !== null && clip.audio !== null) && !rollShowsDrums(app, clip, shown.track));
  const stopped = $derived(app.transport.state === "stopped");
  /** ▶ is offered while something can be heard: the part is there and the song stands still. */
  const playable = $derived(ear !== null && stopped && app.audio.running && (ear.state === "ready" || ear.state === "finding"));

  type Menu = "source" | "speed";
  let menu = $state<Menu | null>(null);
  let sourceButton = $state<HTMLButtonElement>();
  let speedButton = $state<HTMLButtonElement>();
  let popup = $state<HTMLElement>();
  let place = $state({ left: 0, top: 0 });
  const opener = () => (menu === "speed" ? speedButton : sourceButton);

  const sourceRows = $derived(ear ? ear.sources.map((s, i) => ({ value: i, label: earSourceLabel(ear, s.source) })) : []);
  const sourceIndex = $derived(ear ? ear.sources.findIndex((s) => sameSource(s.source, ear.source)) : -1);
  function pickSource(index: number): void {
    const source: EarSource | undefined = ear?.sources[index]?.source;
    if (source) send({ type: "setEarSource", source });
    closeMenu();
  }
  const speedRows = EAR_SPEEDS.map((percent) => ({ value: percent, label: t("ear.speedValue", { percent }) }));
  function pickSpeed(percent: number): void {
    send({ type: "setEarSpeed", percent });
    closeMenu();
  }

  function placeMenu(): void {
    const at = opener();
    if (!at) return;
    const r = at.getBoundingClientRect();
    place = { left: r.left, top: r.bottom };
  }
  function closeMenu(): void {
    const hadFocus = popup?.contains(document.activeElement) ?? false;
    const at = opener();
    menu = null;
    if (hadFocus) at?.focus();
  }
  function toggleMenu(which: Menu): void {
    menu = menu === which ? null : which;
  }
  function toBody(node: HTMLElement): { destroy(): void } {
    document.body.append(node);
    return { destroy: () => node.remove() };
  }
  $effect(() => {
    if (!menu) return;
    placeMenu();
    window.addEventListener("resize", placeMenu);
    const forget = menuOpened(() => closeMenu());
    const onDown = (ev: PointerEvent) => {
      const target = ev.target as Node | null;
      if (target && (popup?.contains(target) || sourceButton?.contains(target) || speedButton?.contains(target))) return;
      closeMenu();
    };
    document.addEventListener("pointerdown", onDown, true);
    return () => {
      forget();
      window.removeEventListener("resize", placeMenu);
      document.removeEventListener("pointerdown", onDown, true);
    };
  });
  $effect(() => {
    if (menu && !shownHere) menu = null;
  });
</script>

{#if shownHere && ear}
  <div class="ear" data-test="pr-ear-row">
    <span class="m-lbl head">{t("ear.source")}</span>
    <button
      class="m-btn source"
      class:open={menu === "source"}
      aria-haspopup="menu"
      aria-expanded={menu === "source"}
      aria-disabled={ear.sources.length > 0 ? undefined : "true"}
      bind:this={sourceButton}
      onclick={() => ear.sources.length > 0 && toggleMenu("source")}
      data-test="pr-ear-source"><span class="name">{earSourceLabel(ear, ear.source)}</span> ▾</button
    >
    {#if ear.playing}
      <button class="m-btn square on" aria-pressed="true" aria-label={t("ear.stop")} use:tip={t("ear.stop")} onclick={() => send({ type: "playEarCopy", on: false })} data-test="pr-ear-play"
        >■</button
      >
    {:else}
      <button
        class="m-btn square"
        aria-pressed="false"
        aria-disabled={playable ? undefined : "true"}
        aria-label={t("ear.play")}
        use:tip={t("ear.play")}
        onclick={() => playable && send({ type: "playEarCopy", on: true })}
        data-test="pr-ear-play">▶</button
      >
    {/if}
    <button
      class="m-btn"
      class:open={menu === "speed"}
      aria-haspopup="menu"
      aria-expanded={menu === "speed"}
      bind:this={speedButton}
      onclick={() => toggleMenu("speed")}
      data-test="pr-ear-speed">{t("ear.speed")} <span class="m-num">{t("ear.speedValue", { percent: ear.speed })}</span> ▾</button
    >
    <div class="focus">
      {#each EAR_FOCUSES as f (f.focus)}
        <button
          class="m-btn"
          class:on={ear.focus === f.focus}
          aria-pressed={ear.focus === f.focus}
          use:tip={f.tip ? t(f.tip) : null}
          onclick={() => ear.focus !== f.focus && send({ type: "setEarFocus", focus: f.focus })}
          data-test="pr-ear-focus-{f.focus}">{t(f.key)}</button
        >
      {/each}
    </div>
    <span class="m-lbl state" data-test="pr-ear-state">{earStateText(ear)}</span>
  </div>
{/if}

{#if menu && ear}
  <div class="popup" use:toBody bind:this={popup} style:left="{place.left}px" style:top="{place.top}px">
    {#if menu === "source"}
      <ChoiceMenu heading={t("ear.source")} rows={sourceRows} selected={sourceIndex} onpick={pickSource} test="pr-ear-source-list" />
    {:else}
      <ChoiceMenu heading={t("ear.speed")} rows={speedRows} selected={ear.speed} onpick={pickSpeed} test="pr-ear-speed-list" />
    {/if}
  </div>
{/if}

<style>
  .ear {
    height: var(--size-row);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-3);
    background: var(--color-gray-3);
    border-bottom: var(--line-hair) solid var(--color-gray-6);
    white-space: nowrap;
    overflow: hidden;
  }
  .m-btn {
    height: var(--part-toggle-size);
    flex-shrink: 0;
  }
  .m-btn.on {
    border-color: var(--color-accent-ink);
    background: var(--color-accent);
    color: var(--color-accent-fg);
  }
  .source {
    flex-shrink: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .focus {
    display: flex;
    flex-shrink: 0;
  }
  .focus .m-btn + .m-btn {
    border-left: 0;
  }
  .state {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .popup {
    position: fixed;
    z-index: 40;
    max-width: 100vw;
  }
</style>
