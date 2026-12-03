<!-- The piano roll band (mock F-WidePR).
     From the top: the toolbar; on the left 「ノートの一覧」 (a vertical heading when folded); in the middle the ruler, the keyboard column, the note area, the velocity lane and the CC tab row;
     on the right 「選んだノート」 (a vertical heading when folded, or while the right panel is in front of it). While dragging, the 「その場の読み値」 at the top left of the cursor. -->
<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import ChoiceMenu from "../../parts/ChoiceMenu.svelte";
  import { fold } from "../../parts/fit";
  import Overflow from "../../parts/Overflow.svelte";
  import type { ListEntry } from "../../parts/menu/list";
  import { CC_ORDER, allShown, sameFit, type CcRowPart, type RowFit } from "./toolbarFit";
  import { menuOpened } from "../../parts/menu/openMenu";
  import { term } from "../../parts/tip.svelte";
  import { termParts } from "../../model/format";
  import { metrics } from "../../state/metrics.svelte";
  import * as G from "./geom";
  import * as Notes from "../../model/notes";
  import NoteInspector from "./NoteInspector.svelte";
  import CcListPanel from "./CcListPanel.svelte";
  import NoteListPanel from "./NoteListPanel.svelte";
  import Roll from "./Roll.svelte";
  import { followShownTake, shown } from "../../state/shown.svelte";
  import { followVoice, voice } from "./voice.svelte";
  import VoicePanel from "./VoicePanel.svelte";
  import Toolbar from "./Toolbar.svelte";
  import ChordRow from "./ChordRow.svelte";
  import TakeRow from "./TakeRow.svelte";
  import ReplayRow from "./ReplayRow.svelte";
  import PedalBox from "./PedalBox.svelte";
  import { shownSpots } from "./pedal";
  import { pedalFix } from "./pedalFix.svelte";
  import EarRow from "./EarRow.svelte";
  import { ccLanes, ccList, prPanels, velocityLane, type LaneTag } from "./band.svelte";
  import { dragReading } from "../../state/drag.svelte";
  import { prView } from "../../state/view.svelte";

  let { height }: { height: number } = $props();

  followShownTake();
  followVoice();

  const pr = $derived(current.state!.pianoRoll);
  const noteTotal = $derived(shown.clip?.noteCount ?? 0);
  /** For a vocal clip the right panel is about the chosen blobs of its voice. */
  const selectedCount = $derived(voice.view ? voice.chosen.length : Notes.indexesOf(pr.selectedNotes).length);
  const cc = $derived(G.ccCounts(shown.take));

  // The shelf and the params panel take the place of 「選んだノート」, and the one opened later is in front (spec 3 "Right panel in
  // the piano roll"): the right panel is in front exactly while one is open. Pressing 「選んだノート」 folds them all.
  const layout = $derived(current.state!.workspace.layout);
  const panelInFront = $derived(layout.rightOpen.length > 0);
  function openInspector(): void {
    prPanels.inspector = true;
    if (panelInFront) send({ type: "foldRightPanels" });
  }

  // Left and right panels: when first shown, if the note area is less than 4 bars (640), they start folded (the band table in spec 3).
  // The note area is counted with 「選んだノート」 in front, without the right panel.
  let bandW = $state(0);
  $effect(() => {
    if (bandW <= 0 || (prPanels.list !== null && prPanels.inspector !== null)) return;
    const s = metrics.scale / 100;
    const keys = metrics.px("size.col.keys");
    const panel = panelInFront ? layout.rightWidth * s : 0;
    const rest = bandW + panel - keys - metrics.px("size.panel.list") - metrics.px("size.panel.insp");
    const open = rest >= 640 * s;
    prPanels.list ??= open;
    prPanels.inspector ??= open;
  });

  // Pressing a CC tab opens or folds that lane (the opening order is remembered, so the oldest are folded first).
  const isOpen = (tag: LaneTag) => ccLanes.open.includes(tag);
  function toggleLane(tag: LaneTag): void {
    ccLanes.open = isOpen(tag) ? ccLanes.open.filter((x) => x !== tag) : [...ccLanes.open, tag];
  }
  const mark = (tag: LaneTag) => (isOpen(tag) ? "▾" : "▸");

  // 「にごり 3」 after 「サステイン」, only while the shown take has such a spot at all. It opens the box, and
  // the sustain lane with it (the spots are framed there).
  const pedalSpots = $derived(shown.take && pr.take === shown.take.id ? pr.pedal : null);
  const pedalCount = $derived(pedalSpots ? shownSpots(pedalSpots, pedalFix.strength).length : 0);
  function togglePedal(): void {
    pedalFix.open = !pedalFix.open;
    if (pedalFix.open && !isOpen("sustain")) toggleLane("sustain");
  }

  // 「そのほかの CC」: the list of CC numbers in the take other than 1 and 64 (the owner's decision. spec 2 "List", opens just above the pressed tab).
  const otherUsable = $derived(cc.others.length > 0);
  let otherMenu = $state(false);
  let otherButton = $state<HTMLButtonElement>();
  let otherPopup = $state<HTMLElement>();
  let otherAnchor = $state({ left: 0, bottom: 0 });
  const otherRows = $derived(cc.others.map((number) => ({ value: number, label: t("pr.ccNumber", { number: String(number) }) })));
  function pressOther(): void {
    if (isOpen("other")) toggleLane("other");
    else if (otherUsable) otherMenu = !otherMenu;
  }
  function pickOther(number: number): void {
    ccLanes.other = number;
    if (!isOpen("other")) toggleLane("other");
    closeOther();
  }
  function closeOther(): void {
    const hadFocus = otherPopup?.contains(document.activeElement) ?? false;
    otherMenu = false;
    if (hadFocus) otherButton?.focus();
  }
  function placeOther(): void {
    if (!otherButton) return;
    const r = otherButton.getBoundingClientRect();
    otherAnchor = { left: r.left, bottom: window.innerHeight - r.top };
  }
  function toBody(node: HTMLElement): { destroy(): void } {
    document.body.append(node);
    return { destroy: () => node.remove() };
  }
  $effect(() => {
    if (!otherMenu) return;
    placeOther();
    window.addEventListener("resize", placeOther);
    const forget = menuOpened(closeOther);
    const onDown = (ev: PointerEvent) => {
      const target = ev.target as Node | null;
      if (target && (otherPopup?.contains(target) || otherButton?.contains(target))) return;
      closeOther();
    };
    document.addEventListener("pointerdown", onDown, true);
    return () => {
      forget();
      window.removeEventListener("resize", placeOther);
      document.removeEventListener("pointerdown", onDown, true);
    };
  });

  // The CC tab row when it does not fit (spec 3 "Fitting in the smallest window", CC tab row; the order is toolbarFit.ts): the
  // counts and current values hide, then the tabs leave from the right into the overflow part. 「▸ ベロシティ」 never leaves.
  // The tabs are measured with hidden copies without their counts, the counts on their own.
  let ccRow = $state<HTMLElement>();
  let ccRuler = $state<HTMLElement>();
  let ccFit = $state<RowFit<CcRowPart>>(allShown(CC_ORDER));
  const ccShown = $derived(ccFit.shown);
  const pedalShown = $derived(pedalSpots !== null && pedalSpots.spots.length > 0);
  const CC_OVERFLOW_TEST = "pr-cc-overflow";
  function measureCc(): void {
    if (!ccRow || !ccRuler) return;
    const copy = (name: string) => ccRuler?.querySelector<HTMLElement>(`[data-r="${name}"]`)?.offsetWidth ?? 0;
    const fixed = [...ccRow.children].filter(
      (el) => !el.classList.contains("ruler") && (el as HTMLElement).dataset.part === undefined && (el as HTMLElement).dataset.test !== CC_OVERFLOW_TEST,
    ) as HTMLElement[];
    const gap = metrics.px("space.2");
    const counts = ["sustainCount", "pitchBendCount", "modulationCount", "otherCount"].reduce((sum, name) => {
      const w = copy(name);
      return w > 0 ? sum + gap + w : sum;
    }, 0);
    const next = fold(
      CC_ORDER,
      ccRow.clientWidth,
      {
        base: fixed.reduce((sum, el) => sum + el.offsetWidth, 0),
        counts,
        sustain: copy("sustain"),
        pedal: pedalShown ? copy("pedal") : 0,
        pitchBend: copy("pitchBend"),
        modulation: copy("modulation"),
        other: copy("other"),
      },
      {},
      metrics.px("part.songmenu.width") + metrics.px("space.3"),
    );
    if (!sameFit(CC_ORDER, next, ccFit)) ccFit = { shown: next.shown, inOverflow: next.inOverflow };
  }
  onMount(() => {
    const observer = new ResizeObserver(() => measureCc());
    if (ccRow) observer.observe(ccRow);
    if (ccRuler) observer.observe(ccRuler);
    return () => observer.disconnect();
  });
  $effect(() => {
    void [cc, velocityLane.open, pedalShown, pedalCount, ccLanes.other, ccLanes.open, metrics.scale];
    untrack(measureCc);
  });
  $effect(() => {
    if (!ccShown.other && untrack(() => otherMenu)) otherMenu = false;
  });
  // The tabs that left the row, in row order: a check row each (on while its lane is open), 「にごり n」 on while its box is
  // open, and 「そのほかの CC」 with ▸ to its list of CC numbers.
  const ccOverflowRows = $derived.by((): ListEntry[] => {
    const inside = ccFit.inOverflow;
    if (inside.size === 0) return [];
    const lane = (tag: LaneTag, label: string): ListEntry => ({ kind: "row", label, usable: true, checked: isOpen(tag), run: () => toggleLane(tag) });
    const rows: ListEntry[] = [];
    if (inside.has("sustain")) rows.push(lane("sustain", t("pr.sustain")));
    if (inside.has("pedal") && pedalShown) rows.push({ kind: "row", label: t("pedal.open", { count: pedalCount }), usable: true, checked: pedalFix.open, run: togglePedal });
    if (inside.has("pitchBend")) rows.push(lane("pitchBend", t("pr.pitchBend")));
    if (inside.has("modulation")) rows.push(lane("modulation", t("pr.modulation")));
    if (inside.has("other"))
      rows.push(
        otherUsable
          ? {
              kind: "row",
              label: t("pr.otherCc"),
              usable: true,
              checked: isOpen("other"),
              sub: cc.others.map((number) => ({
                kind: "row",
                label: t("pr.ccNumber", { number: String(number) }),
                usable: true,
                checked: isOpen("other") && ccLanes.other === number,
                run: () => pickOther(number),
              })),
            }
          : { kind: "row", label: t("pr.otherCc"), usable: isOpen("other"), checked: isOpen("other"), run: () => toggleLane("other") },
      );
    return rows;
  });

  // The reading in place (spec 2): shown 6 away to the top left of the cursor. At the band's edges it is moved inward.
  let band = $state<HTMLElement>();
  let readingAt = $state<{ x: number; y: number } | null>(null);
  let readingW = $state(0);
  let readingH = $state(0);
  function onreading(at: { x: number; y: number } | null): void {
    if (!at || !band) {
      readingAt = null;
      return;
    }
    const r = band.getBoundingClientRect();
    readingAt = { x: at.x - r.left, y: at.y - r.top };
  }
  const readingBox = $derived.by(() => {
    if (!readingAt || !dragReading.text) return null;
    const off = metrics.px("part.reading.offset");
    return { left: Math.max(0, readingAt.x - off - readingW), top: Math.max(0, readingAt.y - off - readingH) };
  });
  /**
   * The reading's box stays in the band, hidden as it was last shown, while no drag shows it: WebKit repaints the whole
   * band when the box leaves it (docs/architecture.md 7).
   */
  let readingLast = { left: 0, top: 0, text: "" };
  const readingShown = $derived.by(() => {
    if (readingBox) readingLast = { ...readingBox, text: dragReading.text ?? "" };
    return readingLast;
  });

  // Delete and Mod A go to the place pressed last (piano roll or arrange).
  onMount(() => {
    const onDown = (ev: PointerEvent) => {
      const target = ev.target as Element | null;
      if (!target?.closest) return;
      if (band?.contains(target)) prView.focus = "pianoRoll";
      else if (target.closest("section.arrange, section.overview")) prView.focus = "arrange";
    };
    document.addEventListener("pointerdown", onDown, true);
    return () => document.removeEventListener("pointerdown", onDown, true);
  });
</script>

{#snippet noteWord(text: string)}{#each termParts(text, "ノート") as piece, j (j)}{#if piece.term}<span use:term={"ノート"}
        >{piece.text}</span
      >{:else}{piece.text}{/if}{/each}{/snippet}

<section class="band" style:height="{metrics.scaled(height)}px" data-band="pianoRoll" bind:this={band} bind:clientWidth={bandW}>
  <Toolbar />
  <ChordRow />
  <TakeRow />
  <ReplayRow />
  <EarRow />
  <div class="body">
    {#if prPanels.list !== false}
      <div class="panel list">
        <button class="m-plain hd m-focus-in" onclick={() => (prPanels.list = false)} data-test="pr-list-fold">
          <span class="m-hi">▾</span>
          <span class="m-hi grow">{@render noteWord(t("pr.noteList"))}</span>
          <span class="m-num m-lbl">{noteTotal}</span>
        </button>
        <div class="panel-body"><NoteListPanel /></div>
        <button
          class="m-plain hd cc-list m-focus-in"
          class:open={ccList.open}
          aria-expanded={ccList.open}
          data-test="pr-cc-list"
          onclick={() => (ccList.open = !ccList.open)}
        >
          <span class={ccList.open ? "m-hi" : "m-lbl"}>{ccList.open ? "▾" : "▸"}</span>
          <span class="m-hi grow">{t("pr.ccList")}</span>
          <span class="m-num m-lbl">{cc.total}</span>
        </button>
        {#if ccList.open}<div class="panel-body"><CcListPanel /></div>{/if}
      </div>
    {:else}
      <button class="m-plain vtab left m-focus-in" onclick={() => (prPanels.list = true)} data-test="pr-list-open">
        <span class="m-lbl">▸</span>
        <span class="vt m-name">{@render noteWord(t("pr.noteList"))}</span>
        <span class="vt m-num m-lbl">{noteTotal}</span>
      </button>
    {/if}
    <div class="center">
      <Roll {onreading} />
      <div class="cc-row" bind:this={ccRow}>
        {#if !velocityLane.open}
          <button class="m-plain cc m-focus-in" aria-expanded="false" onclick={() => (velocityLane.open = true)} data-test="pr-velocity-open">
            <span class="m-lbl">▸</span><span class="m-hi" use:term={"ベロシティ"}>{t("pr.velocity")}</span>
          </button>
        {/if}
        {#if ccShown.sustain}
          <button class="m-plain cc m-focus-in" aria-expanded={isOpen("sustain")} onclick={() => toggleLane("sustain")} data-part="sustain" data-test="pr-cc-sustain">
            <span class="m-lbl">{mark("sustain")}</span><span class="m-hi" use:term={"サステイン"}>{t("pr.sustain")}</span>
            {#if ccShown.counts}<span class="m-lbl">{t("pr.sustainDetail", { count: cc.sustain })}</span>{/if}
          </button>
        {/if}
        {#if pedalShown && ccShown.pedal}
          <button class="m-plain cc m-focus-in" aria-haspopup="dialog" aria-expanded={pedalFix.open} onclick={togglePedal} data-part="pedal" data-test="pr-pedal-open">
            <span class={pedalCount > 0 ? "accent" : "m-lbl"}>{t("pedal.open", { count: pedalCount })}</span>
          </button>
        {/if}
        {#if ccShown.pitchBend}
          <button class="m-plain cc m-focus-in" aria-expanded={isOpen("pitchBend")} onclick={() => toggleLane("pitchBend")} data-part="pitchBend" data-test="pr-cc-pitchBend">
            <span class="m-lbl">{mark("pitchBend")}</span><span class="m-hi" use:term={"ピッチベンド"}>{t("pr.pitchBend")}</span>
            {#if ccShown.counts}<span class="m-lbl">{t("pr.points", { count: cc.pitchBend })}</span>{/if}
          </button>
        {/if}
        {#if ccShown.modulation}
          <button class="m-plain cc m-focus-in" aria-expanded={isOpen("modulation")} onclick={() => toggleLane("modulation")} data-part="modulation" data-test="pr-cc-modulation">
            <span class="m-lbl">{mark("modulation")}</span><span class="m-hi" use:term={"モジュレーション"}>{t("pr.modulation")}</span>
            {#if ccShown.counts}<span class="m-lbl">{t("pr.modulationDetail", { count: cc.modulation })}</span>{/if}
          </button>
        {/if}
        {#if ccShown.other}
          <button
            class="m-plain cc m-focus-in"
            class:unusable={!otherUsable && !isOpen("other")}
            aria-disabled={!otherUsable && !isOpen("other")}
            aria-haspopup="menu"
            aria-expanded={isOpen("other") || otherMenu}
            bind:this={otherButton}
            onclick={pressOther}
            data-part="other"
            data-test="pr-cc-other"
          >
            <span class="m-lbl">{mark("other")}</span><span class="m-hi"
              >{#each termParts(t("pr.otherCc"), "CC") as piece, j (j)}{#if piece.term}<span use:term={"CC"}>{piece.text}</span
                  >{:else}{piece.text}{/if}{/each}</span
            >
            {#if ccShown.counts && isOpen("other") && ccLanes.other !== null}<span class="m-lbl">{t("pr.ccNumber", { number: String(ccLanes.other) })}</span>{/if}
          </button>
        {/if}
        <Overflow rows={ccOverflowRows} test={CC_OVERFLOW_TEST} />
        <div class="ruler" aria-hidden="true" bind:this={ccRuler}>
          <span class="cc" data-r="sustain"><span class="m-lbl">▸</span><span class="m-hi">{t("pr.sustain")}</span></span>
          <span class="m-lbl" data-r="sustainCount">{t("pr.sustainDetail", { count: cc.sustain })}</span>
          {#if pedalShown}<span class="cc" data-r="pedal"><span>{t("pedal.open", { count: pedalCount })}</span></span>{/if}
          <span class="cc" data-r="pitchBend"><span class="m-lbl">▸</span><span class="m-hi">{t("pr.pitchBend")}</span></span>
          <span class="m-lbl" data-r="pitchBendCount">{t("pr.points", { count: cc.pitchBend })}</span>
          <span class="cc" data-r="modulation"><span class="m-lbl">▸</span><span class="m-hi">{t("pr.modulation")}</span></span>
          <span class="m-lbl" data-r="modulationCount">{t("pr.modulationDetail", { count: cc.modulation })}</span>
          <span class="cc" data-r="other"><span class="m-lbl">▸</span><span class="m-hi">{t("pr.otherCc")}</span></span>
          {#if isOpen("other") && ccLanes.other !== null}<span class="m-lbl" data-r="otherCount">{t("pr.ccNumber", { number: String(ccLanes.other) })}</span>{/if}
        </div>
      </div>
    </div>
    {#if !panelInFront && prPanels.inspector !== false}
      <div class="panel inspector">
        <button class="m-plain hd m-focus-in" onclick={() => (prPanels.inspector = false)} data-test="pr-inspector-fold">
          <span class="m-hi">▾</span>
          <span class="m-hi grow">{@render noteWord(t("pr.selectedNotes"))}</span>
          <span class="m-num" class:accent={selectedCount > 0} class:m-lbl={selectedCount === 0}>{selectedCount}</span>
        </button>
        <div class="panel-body">{#if voice.view}<VoicePanel />{:else}<NoteInspector />{/if}</div>
      </div>
    {:else}
      <button class="m-plain vtab right m-focus-in" onclick={openInspector} data-test="pr-inspector-open">
        <span class="m-lbl">▸</span>
        <span class="vt m-name">{@render noteWord(t("pr.selectedNotes"))}</span>
        <span class="vt m-num" class:accent={selectedCount > 0} class:m-lbl={selectedCount === 0} data-test="pr-inspector-count">{selectedCount}</span>
      </button>
    {/if}
  </div>
  <PedalBox />
  {#if otherMenu}
    <div class="popup" style:left="{otherAnchor.left}px" style:bottom="{otherAnchor.bottom}px" use:toBody bind:this={otherPopup}>
      <ChoiceMenu heading={null} label={t("pr.otherCc")} rows={otherRows} selected={ccLanes.other ?? undefined} onpick={pickOther} test="pr-cc-other-menu" />
    </div>
  {/if}
  <div
    class="m-num reading"
    class:hidden={!readingBox}
    style:left="{readingShown.left}px"
    style:top="{readingShown.top}px"
    bind:clientWidth={readingW}
    bind:clientHeight={readingH}
    aria-hidden={!readingBox}
    data-test={readingBox ? "pr-reading" : null}
  >
    {readingShown.text}
  </div>
</section>

<style>
  .band {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    position: relative;
    background: var(--color-gray-1);
  }
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .panel {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    background: var(--color-gray-3);
    overflow: hidden;
  }
  .list {
    width: var(--size-panel-list);
    border-right: var(--line-hair) solid var(--color-gray-6);
  }
  .inspector {
    width: var(--size-panel-insp);
    border-left: var(--line-hair) solid var(--color-gray-6);
  }
  .hd {
    height: var(--size-row);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-3);
    background: var(--color-gray-4);
    border-bottom: var(--line-hair) solid var(--color-line-thin);
    white-space: nowrap;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .panel-body {
    flex: 1;
    min-height: 0;
  }
  /* The 「CC の一覧」 heading is below the note list. When open, the list is below it (sharing the height with the note list). */
  .cc-list {
    border-bottom: 0;
    border-top: var(--line-hair) solid var(--color-line-thin);
  }
  .cc-list.open {
    border-bottom: var(--line-hair) solid var(--color-line-thin);
  }
  .accent {
    color: var(--color-accent-ink);
  }
  .vtab {
    width: var(--size-tab-v);
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) 0;
    background: var(--color-gray-4);
    overflow: hidden;
  }
  .vtab.left {
    border-right: var(--line-hair) solid var(--color-gray-6);
  }
  .vtab.right {
    border-left: var(--line-hair) solid var(--color-gray-6);
  }
  .vtab:hover .m-name,
  .vtab:hover .m-lbl {
    color: var(--color-gray-10);
  }
  /* Pressed (spec 2: bg gray.2, border gray.8. The border is drawn inside). */
  .hd:not(.cc-list):active,
  .vtab:active,
  .cc:not(.unusable):active {
    background: var(--color-gray-2);
    box-shadow: inset 0 0 0 var(--line-hair) var(--color-gray-8);
  }
  .vt {
    writing-mode: vertical-rl;
    white-space: nowrap;
  }
  .center {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .cc-row {
    position: relative;
    height: var(--size-row);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    background: var(--color-gray-4);
    border-top: var(--line-hair) solid var(--color-gray-6);
    white-space: nowrap;
    overflow: hidden;
  }
  .cc {
    height: 100%;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-3);
    border-right: var(--line-hair) solid var(--color-gray-6);
  }
  .cc.unusable,
  .cc.unusable span {
    color: var(--color-gray-7);
    cursor: default;
  }
  /* The overflow part is the last thing at the right end of the row, space.3 in from the edge (mock LA-Rows1280). */
  .cc-row > :global([data-test="pr-cc-overflow"]) {
    margin: 0 var(--space-3) 0 auto;
  }
  .ruler {
    position: absolute;
    left: 0;
    top: 0;
    height: 100%;
    display: flex;
    visibility: hidden;
    pointer-events: none;
  }
  .popup {
    position: fixed;
    z-index: 40;
  }
  .reading {
    position: absolute;
    z-index: 10;
    height: var(--part-reading-height);
    padding: 0 var(--part-reading-pad-x);
    display: flex;
    align-items: center;
    background: var(--color-gray-0);
    border: var(--line-hair) solid var(--color-gray-8);
    color: var(--color-gray-10);
    white-space: nowrap;
    pointer-events: none;
  }
  .reading.hidden {
    visibility: hidden;
  }
</style>
