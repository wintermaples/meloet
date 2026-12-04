<!-- The piano roll toolbar (the top row of the band in the scenes pianoRoll, pianoRollPlay and pianoRollRec).
     「▾ ピアノロール」 (pressing folds it), the track name, the take switch tag, the tools (select, draw, erase, with keys at the right end), horizontal − ＋ (the same shape as R3-Arrange),
     grid (a list), triplet, scale lock and the scale ▾. On a drum track, scale lock and ▾ are 「使えない」 (spec 3, spec 6). If there is not enough width, the tool keys and then the track name are hidden (the scene pianoRoll125).
     After the tools, 「1 音ずつ」 (always shown, so it is part of what the row keeps; 「使えない」 while the song moves).
     Between 「三連符」 and scale lock, 「耳コピ」 (「使えない」 on a vocal clip and on drums).
     Right of the track name, 「ほかのトラックも見る ▾」 (「使えない」 on a drum track), then 「パターン ▾」 (only
     on a drum track). The label of 「パターン ▾」 is hidden first, leaving a ▾ of its own, then the one of 「ほかのトラックも見る」, leaving the ▾.
     On a vocal clip the note area chooses and moves the blobs of its voice: 「書く」, 「消す」, the ▾ of 「和音の形」 and
     「1 音ずつ」 (unless it is on, so that it can be turned off) are 「使えない」, and 「選ぶ」 shows as the tool.
     When keys go to the piano roll, an accent line on the top edge.
     When the row still does not fit after its own hiding, parts leave from the right end into the overflow part (…▾ at the right
     end; the order is toolbarFit.ts): 「スケール固定」 with its ▾, 「耳コピ」, 「三連符」, 「グリッド」, − ＋, 「1 音ずつ」. -->
<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { SCALE_MODES, type Command, type ScaleMode } from "../../bridge";
  import { songBusy } from "../../commands/keydown";
  import { menuOpened } from "../../parts/menu/openMenu";
  import { term, tip } from "../../parts/tipState.svelte";
  import { current, send } from "../../state/app.svelte";
  import { t, type TextKey } from "../../text";
  import ChoiceMenu from "../../parts/ChoiceMenu.svelte";
  import { mapOf } from "../../time/bars";
  import { fold } from "../../parts/fit";
  import Overflow from "../../parts/Overflow.svelte";
  import { keyNames, type ListEntry, type ListRow } from "../../parts/menu/list";
  import { platformOf } from "../../commands/chords";
  import { chordText, shortcutMap } from "../../commands/shortcuts";
  import { gridText, pitchClassName, scaleModeName, scaleName, termParts, textParts } from "../../model/format";
  import { TOOLBAR_ORDER, allShown, sameFit, type RowFit, type ToolbarPart } from "./toolbarFit";
  import { metrics } from "../../state/metrics.svelte";
  import { rollShowsDrums } from "../../model/drums";
  import * as G from "../../model/notes";
  import { ghostCandidates, ghostHidden, shownTrackId, toggleGhostTrack } from "./ghosts";
  import PatternMenu from "./PatternMenu.svelte";
  import { listenCommand, placeCommand } from "./patterns";
  import ScaleMenu from "./ScaleMenu.svelte";
  import { chooseChord, chordPick } from "./chordPick.svelte";
  import { CHORD_SHAPES, pickName, shapeName, shapeOnC, type ChordShape } from "./chords";
  import { shown } from "../../state/shown.svelte";
  import { ghostView } from "./band.svelte";
  import { prView, zoomBy, type Tool } from "../../state/view.svelte";

  const app = $derived(current.state!);
  const pr = $derived(app.pianoRoll);
  const clip = $derived(shown.clip);
  const track = $derived(shown.track);
  const rec = $derived(
    app.transport.state === "recording" && app.transport.recording && clip && app.transport.recording.clip === clip.id
      ? app.transport.recording
      : null,
  );
  const drums = $derived(rollShowsDrums(app, clip, track));
  /** A vocal clip has no notes to write. */
  const vocal = $derived(clip !== null && clip.audio !== null);

  // The name of the track the piano roll shows (user). Where there is no clip (spec 3): the track of 「弾くと鳴る先」.
  const info = $derived.by((): string | null => {
    if (clip) return track?.name ?? null;
    if (app.transport.recording !== null) return null;
    return app.song.tracks.find((x) => x.id === app.song.keysTarget)?.name ?? null;
  });

  // The row's own hiding, then the overflow part (toolbarFit.ts). The track name can be measured with scrollWidth even when not
  // shown; the other parts that can leave are measured with hidden copies (rulers), so their widths are known while they are out.
  let row = $state<HTMLElement>();
  let ruler = $state<HTMLElement>();
  let partsRuler = $state<HTMLElement>();
  let ghostRuler = $state<HTMLElement>();
  let patternRuler = $state<HTMLElement>();
  let infoNode = $state<HTMLElement>();
  const OVERFLOW_TEST = "pr-tool-overflow";
  let fit = $state<RowFit<ToolbarPart>>(allShown(TOOLBAR_ORDER));
  const parts = $derived(fit.shown);
  const infoFits = $derived(parts.info);

  function measure(): void {
    if (!row || !ruler || !partsRuler) return;
    const style = getComputedStyle(row);
    const gap = parseFloat(style.columnGap) || 0;
    const pad = (parseFloat(style.paddingLeft) || 0) + (parseFloat(style.paddingRight) || 0);
    const children = [...row.children].filter((el) => !el.classList.contains("ruler") && !el.classList.contains("focus-mark")) as HTMLElement[];
    const fixed = children.filter((el) => el !== infoNode && el.dataset.part === undefined && el.dataset.test !== OVERFLOW_TEST);
    const widths = fixed.reduce((sum, el) => sum + (el.classList.contains("m-spacer") ? 0 : el.offsetWidth), 0);
    const keys = [...ruler.children].reduce((sum, el) => sum + (el as HTMLElement).offsetWidth + metrics.px("space.1"), 0);
    const copy = (name: string) => partsRuler?.querySelector<HTMLElement>(`[data-r="${name}"]`)?.offsetWidth ?? 0;
    const base = pad + widths + gap * Math.max(0, fixed.length - 1) - (parts.keys ? keys : 0);
    const next = fold(
      TOOLBAR_ORDER,
      row.clientWidth,
      {
        base,
        pattern: (patternRuler?.offsetWidth ?? 0) + gap,
        // The ▾ of 「ほかのトラックも見る」 sits against its label, so the label adds only its own width.
        ghost: ghostRuler?.offsetWidth ?? 0,
        keys,
        info: infoNode ? infoNode.scrollWidth + gap : 0,
        step: copy("step") + gap,
        zoom: copy("zoom") + gap,
        grid: copy("grid") + gap,
        triplet: copy("triplet") + gap,
        ear: copy("ear") + gap,
        // The scale ▾ sits against 「スケール固定」.
        scale: copy("scale") + copy("scaleStub") + gap,
      },
      { pattern: metrics.px("part.metronomemenu.width") + gap },
      metrics.px("part.songmenu.width") + gap,
    );
    if (!sameFit(TOOLBAR_ORDER, next, fit)) fit = { shown: next.shown, inOverflow: next.inOverflow };
  }
  onMount(() => {
    const observer = new ResizeObserver(() => measure());
    if (row) observer.observe(row);
    if (ruler) observer.observe(ruler);
    if (partsRuler) observer.observe(partsRuler);
    return () => observer.disconnect();
  });
  $effect(() => {
    void [info, takeTag, gridName, scaleText, drawChord, metrics.scale];
    untrack(measure);
  });

  const takeTag = $derived.by(() => {
    if (!clip) return null;
    if (rec) return { take: rec.take, takes: Math.max(clip.takes, rec.take), recording: true };
    return clip.takes >= 2 ? { take: clip.take, takes: clip.takes, recording: false } : null;
  });
  /** The same rule as 「次のテイク」「前のテイク」 in the menu: not while recording or counting in. */
  const takeBusy = $derived(songBusy(app));
  /** stepTake acts on the arrange's chosen clip, so the shown clip is chosen first. */
  function stepTake(delta: 1 | -1): void {
    if (!clip) return;
    if (app.arrange.selectedClip !== clip.id) send({ type: "selectClip", clip: clip.id });
    send({ type: "stepTake", delta });
  }

  const TOOLS: { tool: Tool; key: TextKey; hotkey: TextKey }[] = [
    { tool: "select", key: "pr.toolSelect", hotkey: "key.toolSelect" },
    { tool: "draw", key: "pr.toolDraw", hotkey: "key.toolDraw" },
    { tool: "erase", key: "pr.toolErase", hotkey: "key.toolErase" },
  ];

  const gridName = $derived(gridText(pr.grid.division, false));
  const scaleText = $derived(drums ? t("inspector.scaleNone") : scaleName(pr.scale.root, pr.scale.mode));

  function setGrid(division: number): void {
    send({ type: "setGrid", division, triplet: pr.grid.triplet });
    closeMenu();
  }
  // Choosing with the scale ▾ turns scale lock on.
  function pickScale(root: number, mode: ScaleMode): void {
    send({ type: "setMusicalScale", root, mode, lock: true, highlight: pr.scale.highlight } satisfies Command);
    closeMenu();
  }
  const toggleTriplet = () => send({ type: "setGrid", division: pr.grid.division, triplet: !pr.grid.triplet });
  // 「1 音ずつ」: only while stopped; Rust turns it off when play starts. On a vocal clip it writes nothing: it can only be turned off.
  const stepUsable = $derived(app.transport.state === "stopped" && (!vocal || pr.stepInput));
  const toggleStepInput = () => send({ type: "setStepInput", on: !pr.stepInput });
  // 「耳コピ」: the desk's row (EarRow) and the notes it found; on the piano roll of a keys track only.
  const earUsable = $derived(!vocal && !drums);
  const toggleEar = () => send({ type: "setEarCopy", on: pr.ear === null });
  const toggleLock = () => send({ type: "setMusicalScale", root: pr.scale.root, mode: pr.scale.mode, lock: !pr.scale.lock, highlight: pr.scale.highlight } satisfies Command);
  const zoom = (steps: number) => zoomBy(steps, metrics.scale);

  // The parts that left the row for the overflow part, in row order. A part with its own list is a ▸ row with that list; the
  // scale's list starts with on and off as in the menu bar's 「スケール固定 ▸」, so the lock can be turned off from here too.
  const platform = platformOf(navigator);
  const zoomKey = (id: "menu.zoomIn" | "menu.zoomOut", key: "key.zoomIn" | "key.zoomOut") => {
    const set = shortcutMap(app.workspace.shortcuts).get(id);
    return set === undefined ? keyNames(platform).mod(t(key)) : chordText(set, platform);
  };
  const choiceRow = (label: string, checked: boolean, run: () => void): ListRow => ({ kind: "row", label, usable: true, checked, run });
  const scaleRows = (): ListEntry[] => {
    const { root, mode, lock, highlight } = pr.scale;
    const set = (r: number, m: ScaleMode, on: boolean) => () => send({ type: "setMusicalScale", root: r, mode: m, lock: on, highlight });
    return [
      choiceRow(t("inspector.on"), lock, set(root, mode, true)),
      choiceRow(t("inspector.off"), !lock, set(root, mode, false)),
      { kind: "heading", label: t("scale.kind") },
      ...SCALE_MODES.map((m) => choiceRow(scaleModeName(m), mode === m, set(root, m, true))),
      { kind: "heading", label: t("scale.root") },
      ...Array.from({ length: 12 }, (_, r) => choiceRow(pitchClassName(r), root === r, set(r, mode, true))),
    ];
  };
  const overflowRows = $derived.by((): ListEntry[] => {
    const inside = fit.inOverflow;
    if (inside.size === 0) return [];
    const rows: ListEntry[] = [];
    if (inside.has("step"))
      rows.push({ kind: "row", label: t("pr.stepInput"), usable: stepUsable, checked: pr.stepInput, run: toggleStepInput });
    if (inside.has("zoom"))
      rows.push(
        { kind: "row", label: t("zoom.out"), key: zoomKey("menu.zoomOut", "key.zoomOut"), usable: true, run: () => zoom(-1) },
        { kind: "row", label: t("zoom.in"), key: zoomKey("menu.zoomIn", "key.zoomIn"), usable: true, run: () => zoom(1) },
      );
    if (inside.has("grid"))
      rows.push({
        kind: "row",
        label: `${t("pr.grid")} ${gridName}`,
        usable: true,
        sub: gridRows.map((r) => choiceRow(r.label, r.value === pr.grid.division, () => send({ type: "setGrid", division: r.value, triplet: pr.grid.triplet }))),
      });
    if (inside.has("triplet")) rows.push({ kind: "row", label: t("grid.triplet"), usable: true, checked: pr.grid.triplet, run: toggleTriplet });
    if (inside.has("ear")) rows.push({ kind: "row", label: t("ear.toggle"), usable: earUsable, checked: earUsable && pr.ear !== null, run: toggleEar });
    if (inside.has("scale"))
      rows.push(
        drums
          ? { kind: "row", label: `${t("pr.scaleLock")} ${scaleText}`, usable: false, checked: false }
          : { kind: "row", label: `${t("pr.scaleLock")} ${scaleText}`, usable: true, checked: pr.scale.lock, sub: scaleRows() },
      );
    return rows;
  });

  // The chord of the draw tool: its name on the draw button, and the list 「和音の形」 (not on drums).
  const drawChord = $derived(drums || vocal ? null : pickName(chordPick.pick));
  const chordRows = $derived(CHORD_SHAPES.map((shape) => ({ value: shape, label: shapeName(shape), key: shapeOnC(shape) })));
  function pickShape(shape: ChordShape): void {
    chooseChord({ kind: "shape", shape });
    closeMenu();
  }

  // 「ほかのトラックも見る」 (drawn by Roll through ghosts.ts) and its ▾: the tracks to show, chosen one by one (the list stays open).
  // When the label does not fit, only the ▾ stays and the switch is the first row of its list.
  const GHOST_SWITCH = -1;
  const ghostChoices = $derived(ghostCandidates(app.song.tracks, shownTrackId(clip, track, app.song.keysTarget)));
  const ghostRows = $derived.by(() => {
    const off = ghostHidden(ghostView, app.song.serial);
    const rows = ghostChoices.map((x) => ({
      value: x.id,
      label: t("track.label", { number: x.number, name: x.name }),
      checked: !off.includes(x.id),
    }));
    return parts.ghost ? rows : [{ value: GHOST_SWITCH, label: t("pr.ghost"), checked: ghostView.on }, ...rows];
  });
  const ghostMenuUsable = $derived(!drums && (!parts.ghost || ghostChoices.length > 0));
  const toggleGhosts = () => (ghostView.on = !ghostView.on);
  function pickGhost(id: number): void {
    if (id === GHOST_SWITCH) {
      toggleGhosts();
      return;
    }
    ghostView.hidden = toggleGhostTrack(ghostHidden(ghostView, app.song.serial), id);
    ghostView.serial = app.song.serial;
  }

  // The grid list and the scale list (spec 2 "List"; opens just below or above what was pressed; Esc or pressing outside closes it).
  type Menu = "grid" | "scale" | "chord" | "ghost" | "pattern";
  let menu = $state<Menu | null>(null);
  const menuOpen = $derived(menu === "grid");
  let gridButton = $state<HTMLButtonElement>();
  let scaleButton = $state<HTMLButtonElement>();
  let chordButton = $state<HTMLButtonElement>();
  let ghostButton = $state<HTMLButtonElement>();
  let patternButton = $state<HTMLButtonElement>();
  const menuButton = $derived(
    menu === "scale" ? scaleButton : menu === "chord" ? chordButton : menu === "ghost" ? ghostButton : menu === "pattern" ? patternButton : gridButton,
  );
  let popup = $state<HTMLElement>();
  let anchor = $state<{ left: number; top: number | null; bottom: number | null; maxHeight: number | null }>({
    left: 0,
    top: 0,
    bottom: null,
    maxHeight: null,
  });
  const gridRows = $derived(G.GRID_DIVISIONS.map((d) => ({ value: d as number, label: gridText(d, false) })));

  /** The grid list opens just below (if it sticks out, the list moves inside the window). The scale list is long, so like the right panel, it fits just below or above, whichever has more room. */
  function place(): void {
    const button = menuButton;
    if (!button) return;
    const r = button.getBoundingClientRect();
    // The list of patterns is long: just below, as high as there is room, moved inside the window on the right.
    if (menu === "pattern") {
      const left = Math.max(0, Math.min(r.left, window.innerWidth - metrics.px("part.list.width")));
      anchor = { left, top: r.bottom, bottom: null, maxHeight: Math.max(0, window.innerHeight - r.bottom) };
      return;
    }
    if (menu !== "scale") {
      anchor = { left: r.left, top: r.bottom, bottom: null, maxHeight: null };
      return;
    }
    const below = window.innerHeight - r.bottom;
    const above = r.top;
    // It is at the right end of the toolbar, so if it sticks out of the window on the right, it is moved inside the window.
    const left = Math.max(0, Math.min(r.left, window.innerWidth - metrics.px("part.list.width")));
    anchor =
      below >= above
        ? { left, top: r.bottom, bottom: null, maxHeight: below }
        : { left, top: null, bottom: window.innerHeight - r.top, maxHeight: above };
  }
  function toBody(node: HTMLElement): { destroy(): void } {
    document.body.append(node);
    return { destroy: () => node.remove() };
  }
  function closeMenu(): void {
    const hadFocus = popup?.contains(document.activeElement) ?? false;
    const button = menuButton;
    menu = null;
    if (hadFocus) button?.focus();
  }
  const toggleMenu = (which: Menu) => (menu = menu === which ? null : which);
  // When it switches to drums, the scale list closes (▾ becomes 「使えない」). So does the list of tracks when it has nothing to offer.
  $effect(() => {
    const open = untrack(() => menu);
    if ((drums && open === "scale") || ((drums || vocal) && open === "chord")) menu = null;
    if (!ghostMenuUsable && open === "ghost") menu = null;
    if (!drums && open === "pattern") menu = null;
    if ((open === "grid" && !parts.grid) || (open === "scale" && !parts.scale)) menu = null;
  });

  // 「パターン ▾」: ▶ plays with the kit of the shown track; 「置く」 keeps the list open. Closing the list stops ▶.
  const shownTrack = $derived(shownTrackId(clip, track, app.song.keysTarget));
  const listenPattern = (id: string) => send(listenCommand(pr.patternSample, id, shownTrack));
  const placePattern = (id: string) => send(placeCommand(mapOf(app.timeline), app.transport.position, clip, id));
  $effect(() => {
    if (menu !== "pattern") return;
    return () => {
      if (untrack(() => current.state?.pianoRoll.patternSample ?? null) !== null) send({ type: "stopSample" });
    };
  });
  $effect(() => {
    if (!menu) return;
    const button = menuButton;
    place();
    window.addEventListener("resize", place);
    const forget = menuOpened(closeMenu);
    const onDown = (ev: PointerEvent) => {
      const target = ev.target as Node | null;
      if (target && (popup?.contains(target) || button?.contains(target))) return;
      closeMenu();
    };
    document.addEventListener("pointerdown", onDown, true);
    return () => {
      forget();
      window.removeEventListener("resize", place);
      document.removeEventListener("pointerdown", onDown, true);
    };
  });
</script>

{#snippet termed(text: string, word: string)}{#each termParts(text, word) as piece, j (j)}{#if piece.term}<span use:term={word}
        >{piece.text}</span
      >{:else}{piece.text}{/if}{/each}{/snippet}

<div class="toolbar" bind:this={row}>
  {#if prView.focus === "pianoRoll"}<div class="focus-mark" data-test="pr-focus-mark"></div>{/if}
  <button class="m-plain head m-focus-in" onclick={() => send({ type: "toggleBand", band: "pianoRoll" })} data-test="pr-fold">
    <span class="m-hi">▾</span>
    <span class="m-name" use:term={"ピアノロール"}>{t("band.pianoRoll")}</span>
  </button>
  {#if info}
    <span class="m-lbl info" class:cut={!infoFits} bind:this={infoNode} data-test="pr-info">{info}</span>
  {/if}
  {#if takeTag}
    <div class="take" data-test="pr-take">
      <button class="m-plain step" aria-label={t("arrange.takePrev")} disabled={takeBusy} onclick={() => stepTake(-1)}
        >◂</button
      >
      <span class="m-hi">
        {#if takeTag.recording}<span class="rec">{t("pr.recordingDot")}</span>{/if}
        {#each textParts("arrange.takeSwitch", { take: takeTag.take, takes: takeTag.takes }) as part, i (i)}
          {#if part.hole}<span class="m-num">{part.text}</span>{:else}{@render termed(part.text, "テイク")}{/if}
        {/each}
      </span>
      <button class="m-plain step" aria-label={t("arrange.takeNext")} disabled={takeBusy} onclick={() => stepTake(1)}
        >▸</button
      >
      <span class="m-num m-lbl">{t("arrange.takeKey")}</span>
    </div>
  {/if}
  <span class="m-spacer"></span>
  {#if parts.ghost}
    {#if drums}
      <button class="m-btn" aria-disabled="true" use:tip={t("pr.ghostDrums")} data-part="ghost" data-test="pr-ghost">{t("pr.ghost")}</button>
    {:else}
      <button class="m-btn" class:on={ghostView.on} aria-pressed={ghostView.on} onclick={toggleGhosts} data-part="ghost" data-test="pr-ghost"
        >{t("pr.ghost")}</button
      >
    {/if}
  {/if}
  <button
    class="m-btn ghost-menu"
    class:stub={parts.ghost}
    class:on={ghostView.on && !drums}
    class:open={menu === "ghost"}
    aria-disabled={ghostMenuUsable ? undefined : "true"}
    aria-haspopup="menu"
    aria-expanded={menu === "ghost"}
    aria-label={t("pr.ghostTracks")}
    bind:this={ghostButton}
    onclick={() => ghostMenuUsable && toggleMenu("ghost")}
    data-test="pr-ghost-menu">▾</button
  >
  <button
    class="m-btn pattern"
    class:stub={!parts.pattern}
    class:open={menu === "pattern"}
    aria-disabled={drums ? undefined : "true"}
    aria-haspopup="listbox"
    aria-expanded={menu === "pattern"}
    aria-label={parts.pattern ? undefined : t("pr.patterns")}
    bind:this={patternButton}
    use:tip={!drums ? t("pr.patternDrums") : parts.pattern ? null : t("pr.patterns")}
    onclick={() => drums && toggleMenu("pattern")}
    data-part="pattern"
    data-test="pr-pattern-open">{parts.pattern ? t("pr.patternOpen") : "▾"}</button
  >
  <div class="tools">
    {#each TOOLS as tool (tool.tool)}
      {@const off = vocal && tool.tool !== "select"}
      {@const on = vocal ? tool.tool === "select" : prView.tool === tool.tool}
      <button
        class="m-btn"
        class:on
        aria-pressed={on}
        aria-disabled={off ? "true" : undefined}
        onclick={() => !off && (prView.tool = tool.tool)}
        data-test="pr-tool-{tool.tool}"
        >{t(tool.key)}{#if tool.tool === "draw" && drawChord}<span class="m-num chord" data-test="pr-tool-chord">{drawChord}</span>{/if}{#if parts.keys}<span
            class="m-num m-lbl key"
            data-test="pr-tool-key">{t(tool.hotkey)}</span
          >{/if}</button
      >
      {#if tool.tool === "draw"}
        {#if drums || vocal}
          <button class="m-btn chord-stub" aria-disabled="true" aria-label={t("pr.chordShapes")} data-test="pr-chord-menu">▾</button>
        {:else}
          <button
            class="m-btn chord-stub"
            class:on={prView.tool === "draw" && drawChord !== null}
            class:open={menu === "chord"}
            aria-haspopup="menu"
            aria-expanded={menu === "chord"}
            aria-label={t("pr.chordShapes")}
            bind:this={chordButton}
            use:term={"和音のスタンプ"}
            onclick={() => toggleMenu("chord")}
            data-test="pr-chord-menu">▾</button
          >
        {/if}
      {/if}
    {/each}
  </div>
  {#if parts.step}
    {#if stepUsable}
      <button class="m-btn" class:on={pr.stepInput} aria-pressed={pr.stepInput} onclick={toggleStepInput} data-part="step" data-test="pr-step-input"
        >{t("pr.stepInput")}</button
      >
    {:else}
      <button
        class="m-btn"
        aria-disabled="true"
        aria-pressed="false"
        use:tip={vocal ? null : t("pr.stepInputBusy")}
        data-part="step"
        data-test="pr-step-input">{t("pr.stepInput")}</button
      >
    {/if}
  {/if}
  {#if parts.zoom}
    <div class="zoom" data-part="zoom">
      <button class="m-btn square" aria-label={t("zoom.out")} onclick={() => zoom(-1)} data-test="pr-zoom-out">{t("zoom.outMark")}</button>
      <button class="m-btn square" aria-label={t("zoom.in")} onclick={() => zoom(1)} data-test="pr-zoom-in">{t("zoom.inMark")}</button>
    </div>
  {/if}
  {#if parts.grid}
    <button
      class="m-btn"
      class:open={menuOpen}
      aria-haspopup="menu"
      aria-expanded={menuOpen}
      bind:this={gridButton}
      use:term={"グリッド"}
      onclick={() => toggleMenu("grid")}
      data-part="grid"
      data-test="pr-grid"
    >
      {t("pr.grid")} <span class="m-num value">{gridName}</span>
    </button>
  {/if}
  {#if parts.triplet}
    <button
      class="m-btn"
      class:on={pr.grid.triplet}
      aria-pressed={pr.grid.triplet}
      use:term={"三連符"}
      onclick={toggleTriplet}
      data-part="triplet"
      data-test="pr-triplet">{t("grid.triplet")}</button
    >
  {/if}
  {#if parts.ear}
    {#if earUsable}
      <button class="m-btn" class:on={pr.ear !== null} aria-pressed={pr.ear !== null} onclick={toggleEar} data-part="ear" data-test="pr-ear"
        >{t("ear.toggle")}</button
      >
    {:else}
      <button class="m-btn" aria-disabled="true" aria-pressed="false" use:tip={t("ear.toggleTip")} data-part="ear" data-test="pr-ear"
        >{t("ear.toggle")}</button
      >
    {/if}
  {/if}
  {#if !parts.scale}
    <!-- In the overflow part. -->
  {:else if drums}
    <button class="m-btn" aria-disabled="true" use:tip={t("msg.drumsNoScaleLock")} data-part="scale" data-test="pr-scale-lock">
      {t("pr.scaleLock")} <span class="m-num">{scaleText}</span>
    </button>
    <button class="m-btn scale-stub" aria-disabled="true" aria-label={t("inspector.musicalScale")} data-part="scale" data-test="pr-scale-menu">▾</button>
  {:else}
    <button
      class="m-btn"
      class:on={pr.scale.lock}
      aria-pressed={pr.scale.lock}
      use:term={"スケール固定"}
      onclick={toggleLock}
      data-part="scale"
      data-test="pr-scale-lock"
    >
      {t("pr.scaleLock")} <span class="m-num">{scaleText}</span>
    </button>
    <button
      class="m-btn scale-stub"
      class:on={pr.scale.lock}
      class:open={menu === "scale"}
      aria-haspopup="menu"
      aria-expanded={menu === "scale"}
      aria-label={t("inspector.musicalScale")}
      bind:this={scaleButton}
      onclick={() => toggleMenu("scale")}
      data-part="scale"
      data-test="pr-scale-menu">▾</button
    >
  {/if}
  <Overflow rows={overflowRows} test={OVERFLOW_TEST} />
  <div class="ruler" aria-hidden="true" bind:this={ruler}>
    {#each TOOLS as tool (tool.tool)}<span class="m-num">{t(tool.hotkey)}</span>{/each}
  </div>
  <div class="ruler" aria-hidden="true"><span class="m-btn" bind:this={ghostRuler}>{t("pr.ghost")}</span></div>
  <div class="ruler" aria-hidden="true"><span class="m-btn" bind:this={patternRuler}>{t("pr.patternOpen")}</span></div>
  <div class="ruler" aria-hidden="true" bind:this={partsRuler}>
    <span class="m-btn" data-r="step">{t("pr.stepInput")}</span>
    <span class="zoom" data-r="zoom"><span class="m-btn square">{t("zoom.outMark")}</span><span class="m-btn square">{t("zoom.inMark")}</span></span>
    <span class="m-btn" data-r="grid">{t("pr.grid")} <span class="m-num value">{gridName}</span></span>
    <span class="m-btn" data-r="triplet">{t("grid.triplet")}</span>
    <span class="m-btn" data-r="ear">{t("ear.toggle")}</span>
    <span class="m-btn" data-r="scale">{t("pr.scaleLock")} <span class="m-num">{scaleText}</span></span>
    <span class="m-btn scale-stub" data-r="scaleStub">▾</span>
  </div>
</div>

{#if menu}
  <div
    class="popup"
    style:left="{anchor.left}px"
    style:top={anchor.top === null ? null : `${anchor.top}px`}
    style:bottom={anchor.bottom === null ? null : `${anchor.bottom}px`}
    style:max-height={anchor.maxHeight === null ? null : `${anchor.maxHeight}px`}
    use:toBody
    bind:this={popup}
  >
    {#if menu === "pattern"}
      <PatternMenu patterns={pr.patterns} sample={pr.patternSample} onlisten={listenPattern} onplace={placePattern} />
    {:else if menu === "scale"}
      <ScaleMenu scale={pr.scale} onpick={pickScale} />
    {:else if menu === "ghost"}
      <ChoiceMenu heading={t("pr.ghostTracks")} rows={ghostRows} onpick={pickGhost} test="pr-ghost-tracks" />
    {:else if menu === "chord"}
      <ChoiceMenu
        heading={t("pr.chordShapes")}
        rows={chordRows}
        selected={chordPick.pick.kind === "shape" ? chordPick.pick.shape : undefined}
        onpick={pickShape}
        test="pr-chord-shapes"
      >
        {#snippet note()}{@render termed(t("pr.chordRootC"), "根音")}{/snippet}
      </ChoiceMenu>
    {:else}
      <ChoiceMenu heading={t("pr.grid")} rows={gridRows} selected={pr.grid.division} onpick={setGrid} test="pr-grid-menu" />
    {/if}
  </div>
{/if}

<style>
  .toolbar {
    position: relative;
    height: var(--size-toolbar);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-3);
    background: var(--color-gray-4);
    border-bottom: var(--line-hair) solid var(--color-gray-6);
    white-space: nowrap;
    overflow: hidden;
  }
  /* The mark of the band that keys go to: a line.mark accent on the top edge. Drawn on top without changing the height. */
  .focus-mark {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
    height: var(--line-mark);
    background: var(--color-accent-ink);
    pointer-events: none;
  }
  /* 「▾ ピアノロール」: pressing folds it. States are those of the button in spec 2 (the border is drawn inside). */
  .head {
    flex-shrink: 0;
    align-self: stretch;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    /* The pressable area starts at the band's left edge. The gap to the right neighbor stays space.3 like the others. */
    margin: 0 calc(-1 * var(--space-2)) 0 calc(-1 * var(--space-3));
    padding: 0 var(--space-2) 0 var(--space-3);
  }
  .head:hover {
    box-shadow: inset 0 0 0 var(--line-hair) var(--color-gray-8);
  }
  .head:active {
    background: var(--color-gray-2);
    box-shadow: inset 0 0 0 var(--line-hair) var(--color-gray-8);
  }
  .info {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
  }
  .info.cut {
    visibility: hidden;
  }
  .take {
    flex-shrink: 0;
    height: var(--part-button-height);
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: 0 var(--space-1);
    background: var(--color-gray-4);
    border: var(--line-hair) solid var(--color-gray-8);
  }
  .step {
    width: var(--part-toggle-size);
    height: var(--part-toggle-size);
    border: var(--line-hair) solid var(--color-gray-6);
    border-radius: var(--radius-1);
    background: var(--color-gray-1);
    color: var(--color-gray-8);
    text-align: center;
  }
  .step:disabled {
    color: var(--color-gray-7);
    cursor: default;
  }
  .rec {
    color: var(--color-rec);
    margin-right: var(--space-1);
  }
  .tools,
  .zoom {
    flex-shrink: 0;
    display: flex;
  }
  .zoom {
    gap: var(--space-2);
  }
  .square {
    width: var(--part-button-height);
    padding: 0;
  }
  .m-btn.on,
  .m-btn.on:hover {
    border-color: var(--color-accent-ink);
    background: var(--color-accent);
    color: var(--color-accent-fg);
  }
  .m-btn.open {
    border-color: var(--color-gray-8);
    color: var(--color-gray-10);
  }
  .value {
    color: var(--color-gray-10);
  }
  /* Keys are gray.8; on an accent fill everything takes the fill's text color. */
  .m-btn .key {
    color: var(--color-gray-8);
  }
  .m-btn.on .m-num,
  .m-btn.on .key {
    color: var(--color-accent-fg);
  }
  /* The ▾ of the draw tool: the same form as the ▾ of the scale lock, right after 「書く」 with one line between. */
  .chord-stub {
    width: calc(var(--part-metronomemenu-width) - var(--line-hair));
    padding: 0;
    border-left: 0;
  }
  /* The scale ▾: the same shape as the metronome ▾. 20 wide, right after the scale lock button with no gap. One line between. */
  .scale-stub {
    width: calc(var(--part-metronomemenu-width) - var(--line-hair));
    padding: 0;
    border-left: 0;
    margin-left: calc(-1 * var(--space-3));
  }
  /* The ▾ of 「ほかのトラックも見る」: the same form as the scale ▾ while the label is there; a ▾ of its own when the label does not fit. */
  .ghost-menu {
    width: var(--part-metronomemenu-width);
    padding: 0;
  }
  /* 「パターン ▾」 when its label does not fit: a ▾ of the same form as the one of 「ほかのトラックも見る」. */
  .pattern.stub {
    width: var(--part-metronomemenu-width);
    padding: 0;
  }
  .ghost-menu.stub {
    width: calc(var(--part-metronomemenu-width) - var(--line-hair));
    border-left: 0;
    margin-left: calc(-1 * var(--space-3));
  }
  .ruler {
    position: absolute;
    left: 0;
    top: 0;
    display: flex;
    visibility: hidden;
    pointer-events: none;
  }
  /* Stacking: above dialogs (30), below term tips (1000). */
  .popup {
    position: fixed;
    z-index: 40;
    display: flex;
    flex-direction: column;
  }
</style>
