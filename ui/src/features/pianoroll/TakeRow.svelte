<!-- The row of the takes, under the row of the chords (the sample of the proposal card). 24 high. Only for a clip of notes with two takes or more.
     「テイク N とくらべる」 draws take N over the shown take (Roll, noteDiff.ts) and its ▾ chooses N; 「こちらをもらう」 puts the picked notes of
     take N into the shown take (one step); 「真ん中をとる…」 opens the list of the takes to make the middle take from; at the right, how many notes differ. -->
<script lang="ts">
  import { songBusy } from "../../commands/keydown";
  import { menuOpened } from "../../parts/menu/openMenu";
  import { tip } from "../../parts/tipState.svelte";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import ChoiceMenu from "../../parts/ChoiceMenu.svelte";
  import { indexesOf } from "../../model/notes";
  import { differCount, medianRows, medianTakeCommand, takeFromTakeCommand } from "./noteDiff";
  import { shown } from "../../state/shown.svelte";
  import { pickedComing } from "./takeCompare.svelte";

  const app = $derived(current.state!);
  // Drawn from what Rust said of the take that is drawn; 「こちらをもらう」 is sent only while that take is Rust's.
  const pr = $derived(shown.marks ?? app.pianoRoll);
  const live = $derived(pr.take === app.pianoRoll.take);
  const clip = $derived(shown.takeClip);
  const usable = $derived(clip !== null && clip.audio === null && clip.takes >= 2);
  const busy = $derived(songBusy(app));
  const compare = $derived(pr.compare);

  /** The take 「とくらべる」 names while off: the one compared last in this clip, else the take before the shown one (the next for take 1). */
  let last = $state<{ clip: number; number: number } | null>(null);
  const offered = $derived.by(() => {
    if (!clip) return 1;
    if (compare) return compare.number;
    if (last && last.clip === clip.id && last.number !== clip.take && last.number <= clip.takes) return last.number;
    return clip.take > 1 ? clip.take - 1 : 2;
  });
  function compareWith(number: number | null): void {
    if (!clip) return;
    if (number !== null) last = { clip: clip.id, number };
    send({ type: "compareTake", clip: clip.id, number });
  }

  const selected = $derived(compare && pr.take === clip?.takeId ? indexesOf(pr.selectedNotes) : []);
  const picked = $derived(pickedComing(pr));
  const takeCommand = $derived(
    compare && clip && !busy && pr.take === clip.takeId ? takeFromTakeCommand(clip.takeId, compare.other, selected, picked) : null,
  );

  // ---- The two lists: the take to compare with, and the takes of 「真ん中をとる」 ----

  type Menu = "compare" | "median";
  let menu = $state<Menu | null>(null);
  let compareButton = $state<HTMLButtonElement>();
  let medianButton = $state<HTMLButtonElement>();
  let popup = $state<HTMLElement>();
  let place = $state({ left: 0, top: 0 });
  const opener = () => (menu === "median" ? medianButton : compareButton);

  const compareRows = $derived(
    clip ? Array.from({ length: clip.takes }, (_, i) => i + 1).filter((n) => n !== clip.take).map((n) => ({ value: n, label: t("comp.take", { take: n }) })) : [],
  );
  function pickCompare(number: number): void {
    compareWith(number);
    closeMenu();
  }

  /** The takes left out of 「真ん中をとる」 (numbers), for the clip they were left out in. */
  let left = $state<{ clip: number; numbers: number[] }>({ clip: 0, numbers: [] });
  const leftOut = $derived(clip && left.clip === clip.id ? left.numbers.filter((n) => n <= clip.takes) : []);
  const MAKE = 0;
  // Names no index: made for the clip's take in the state, also while the take before is drawn.
  const medianCommand = $derived(
    shown.clip && !busy && app.pianoRoll.take === shown.clip.takeId ? medianTakeCommand(shown.clip.takeId, shown.clip.takes, leftOut) : null,
  );
  const medianList = $derived.by(() => {
    if (!clip) return [];
    const rows = medianRows(clip.takes, leftOut);
    const count = rows.filter((r) => r.checked).length;
    return [
      ...rows.map((r) => ({ value: r.number, label: t("comp.take", { take: r.number }), checked: r.checked })),
      { value: MAKE, label: t("takes.medianMake", { count }), usable: medianCommand !== null },
    ];
  });
  function pickMedian(value: number): void {
    if (!clip) return;
    if (value !== MAKE) {
      left = { clip: clip.id, numbers: leftOut.includes(value) ? leftOut.filter((n) => n !== value) : [...leftOut, value] };
      return;
    }
    if (medianCommand) send(medianCommand);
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
      if (target && (popup?.contains(target) || compareButton?.contains(target) || medianButton?.contains(target))) return;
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
    if (menu && (!usable || busy)) menu = null;
  });
</script>

{#if usable && clip}
  <div class="takes" data-test="pr-take-row">
    <button
      class="m-btn"
      class:on={compare !== null}
      aria-pressed={compare !== null}
      onclick={() => compareWith(compare ? null : offered)}
      data-test="pr-take-compare">{t("takes.compare", { take: offered })}</button
    >
    <button
      class="m-btn more"
      class:on={compare !== null}
      class:open={menu === "compare"}
      aria-haspopup="menu"
      aria-expanded={menu === "compare"}
      aria-label={t("takes.compareWith")}
      aria-disabled={clip.takes > 2 ? undefined : "true"}
      bind:this={compareButton}
      onclick={() => clip.takes > 2 && toggleMenu("compare")}
      data-test="pr-take-compare-menu">▾</button
    >
    <button
      class="m-btn"
      aria-disabled={takeCommand && live ? undefined : "true"}
      use:tip={takeCommand ? null : t("takes.takeTheseTip")}
      onclick={() => takeCommand && live && send(takeCommand)}
      data-test="pr-take-from">{t("takes.takeThese")}</button
    >
    <button
      class="m-btn"
      class:on={menu === "median"}
      aria-haspopup="menu"
      aria-expanded={menu === "median"}
      aria-disabled={busy ? "true" : undefined}
      bind:this={medianButton}
      onclick={() => !busy && toggleMenu("median")}
      data-test="pr-take-median">{t("takes.median")}</button
    >
    {#if compare}
      <span class="m-lbl differ" use:tip={t("takes.differTip", { take: compare.number })} data-test="pr-take-differ"
        >{t("takes.differ", { count: differCount(compare) })}</span
      >
    {/if}
  </div>
{/if}

{#if menu}
  <div class="popup" use:toBody bind:this={popup} style:left="{place.left}px" style:top="{place.top}px">
    {#if menu === "compare"}
      <ChoiceMenu heading={t("takes.compareWith")} rows={compareRows} selected={compare?.number} onpick={pickCompare} test="pr-take-compare-list" />
    {:else}
      <ChoiceMenu heading={t("takes.medianHeading")} rows={medianList} onpick={pickMedian} test="pr-take-median-list" />
    {/if}
  </div>
{/if}

<style>
  .takes {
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
  /* The ▾ sits against its button, as the ▾ of 「ほかのトラックも見る」. */
  .more {
    width: calc(var(--part-metronomemenu-width) - var(--line-hair));
    padding: 0;
    border-left: 0;
    margin-left: calc(-1 * var(--space-3));
  }
  .m-btn.on {
    border-color: var(--color-accent-ink);
    background: var(--color-accent);
    color: var(--color-accent-fg);
  }
  .differ {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .popup {
    position: fixed;
    z-index: 40;
    max-width: 100vw;
  }
</style>
