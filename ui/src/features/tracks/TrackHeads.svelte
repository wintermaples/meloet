<!-- The column of track heads (mock R7-Arrange6, R6-Tracks, F7-VocalTrack) and, at the bottom, 「＋ 鍵盤のトラック」 「＋ 歌のトラック」. Placed inside the arrange head box (the trackMeters slot).
     A press selects the track. Pressing the name twice, F2, or 「名前を変える」 in the context menu turns the name into an input box in place (spec 2).
     Dragging a head up or down reorders (spec 2 "Track reorder mark"): only the screen moves first, and one MoveTrack is sent on release.
     If it moved less than space.1, it was a plain press (select). Esc cancels first in the key order (cancelDrag in state/drag.svelte.ts).
     Pressing the instrument name chooses that instrument (params panel; 19-A). Replacing is 「音源を入れかえる…」 in the context menu and the button in the panel.
     While auditioning a replacement, the auditioned instrument name is accent (mock F4-ShelfReplace).
     Vocal tracks (spec 2 "Vocal track head"): the second line is 「入口 1 ・ モノ ▾」 and 「モニター」. The ● is set on its own, even when not selected.
     While the ● is on, the level bars show the incoming sound (mics in the meters).
     「帯」 to the left of M on the first line (spec 2 "「帯」 button in the head", spec 3 (94-9, 36-B), mock F8-FirstLane): a press opens the list to add a band.
     While open, it is accent. The name area gets that much (24) narrower, and a name that does not fit ends in 「…」.
     A folder's row (▾ / ▸ and its name) is right above its first track; its tracks' heads have a gray.2 edge on the left. Folded,
     its tracks have no heads. Shift + a press on a head chooses it too (or takes it out of what is chosen): 「フォルダにまとめる」 takes the
     chosen tracks. A head dragged onto a folder's row or between its tracks goes into it; above its row or below its last track, out of it. -->
<script lang="ts">
  import { onMount, tick } from "svelte";
  import type { TrackView } from "../../bridge";
  import { glSlot } from "../../gl/slot";
  import { term, tip } from "../../parts/tipState.svelte";
  import { current, send } from "../../state/app.svelte";
  import { findTerm, t } from "../../text";
  import { dbNumber } from "../../model/format";
  import { openContextMenu } from "../../parts/menu/contextMenuState.svelte";
  import { metrics } from "../../state/metrics.svelte";
  import { holdPointer, onDragCancel } from "../../state/drag.svelte";
  import { pluginKeepRows, trackContextMenu, vocalInputRows } from "./trackMenu";
  import { armCommand, armOn as armLit, armsByHand, armUsable, keysFromRows, keysFromText, showsKeysFrom } from "../../parts/keysIn";
  import { freezeButton } from "./freeze";
  import { soundRefName, soundViewName, standInTip } from "../../model/sounds";
  import { openShelf } from "../shelf";
  import { trackEdit } from "../../state/trackEdit.svelte";
  import { folderLayout, folderOf, placeOf, trackDrop, type DropEntry } from "../../geom/folders";
  import type { FolderView } from "../../bridge";
  import { byKey, runsKept, spansHeight, type Run } from "../../model/manyTracks";
  import { arrangeRows, showsAddRow } from "../../geom/lanes";
  import { LaneAddRow, LaneHead, laneMenu, laneAddOpenFor, openLaneAdd } from "../automation";
  import { masterHome, masterOwner } from "../../model/lanes";
  import { shownMuted } from "../../state/autoState.svelte";
  import { laneNameText } from "../history";
  import { bandHeight, CompHead } from "../takes";
  import { ClashHead } from "../arrange";
  import { openCompOf } from "../../state/compState.svelte";
  import { frozen, windowOf } from "../../model/params";
  import WindowMark from "../../parts/WindowMark.svelte";
  import ValueField from "../../parts/ValueField.svelte";
  import { gainCommand } from "../mixer";
  import { faderText, parseDb } from "../../model/mix";

  const song = $derived(current.state!.song);
  const shelf = $derived(current.state!.shelf);
  const transport = $derived(current.state!.transport);
  const busy = $derived(transport.state === "recording" || transport.state === "countIn");
  /** The tracks that have heads (not those of a folded folder) and the folders' rows. */
  const folderLay = $derived(folderLayout(song.tracks, song.folders));
  const rowTracks = $derived(folderLay.shown);

  /** The track whose dB is being typed (a double click on the dB opens the same field as the mixer fader's). */
  let typingGain = $state<number | null>(null);
  function submitGain(track: TrackView, text: string): void {
    const db = parseDb(text);
    if (db === undefined) return;
    typingGain = null;
    send(gainCommand({ kind: "track", id: track.id }, db, true));
  }

  const shiftKey = (letter: string) => `${t("key.shift")} ${letter}`;

  /** The id of the track being auditioned for a replacement, and the auditioned instrument. */
  const auditioned = $derived(
    shelf.mode.kind === "replace" && shelf.selectedSound !== null
      ? { track: shelf.mode.track, name: soundRefName(shelf.selectedSound, current.state!.library, shelf.samplers, current.state!.audio.midiOuts) }
      : null,
  );

  // ---- Name input box ----

  let field = $state<HTMLInputElement>();
  let draft = $state("");
  let draftFor: number | null = null;
  $effect(() => {
    const id = trackEdit.renaming;
    if (id === null) {
      draftFor = null;
      return;
    }
    const track = song.tracks.find((x) => x.id === id);
    if (!track) {
      trackEdit.renaming = null;
      return;
    }
    if (id === draftFor) return;
    draftFor = id;
    draft = track.name;
    void tick().then(() => {
      field?.focus();
      field?.select();
    });
  });
  // If recording starts while a name is being typed, cancel (core does not take it).
  $effect(() => {
    if (busy) trackEdit.renaming = null;
  });

  function commitName(track: TrackView): void {
    trackEdit.renaming = null;
    const name = draft.trim();
    // If emptied, keep the old name (spec 3). The same name is not an undo step.
    if (name !== "" && name !== track.name) send({ type: "renameTrack", track: track.id, name });
  }
  function fieldKey(e: KeyboardEvent, track: TrackView): void {
    if (e.isComposing) return;
    if (e.key === "Enter") {
      e.preventDefault();
      e.stopPropagation();
      commitName(track);
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      trackEdit.renaming = null;
    }
  }

  // ---- Press and reorder ----

  let press: { id: number; y0: number; pointer: number; shift: boolean; letGo: () => void } | null = null;
  let drag = $state<{ id: number; dy: number } | null>(null);
  /**
   * A head is being dragged: the arrange does not scroll the rows under it with the wheel.
   * `near`: the rows whose heads are in the page (more tracks than MANY_TRACKS, docs/architecture.md 27-1); all without it.
   */
  let { reordering = $bindable(false), near = null }: { reordering?: boolean; near?: { from: number; to: number } | null } = $props();
  const trackH = $derived(metrics.px("size.track"));
  /** The master standing in as the owner of its lane; null while it has none. */
  const master = $derived(song.master.lanes.length > 0 ? masterOwner(song.master) : null);
  /** Track rows and the automation bands under them (the same order as the time side; geom/lanes.ts). */
  /** The band 「いいとこ取り」 that is open, as on the time side. */
  const comp = $derived(openCompOf(current.state!));
  const compRows = $derived(comp ? { track: comp.track.id, height: bandHeight({ headH: metrics.px("size.row"), rowH: metrics.px("size.lane") }, comp.takes.length) } : null);
  /** The clash map, as on the time side. */
  const clash = $derived(current.state!.clash);
  const clashStrip = $derived(clash ? { track: clash.track, height: metrics.px("size.row") } : null);
  const rows = $derived(
    arrangeRows(
      rowTracks,
      current.state!.automation.folded,
      {
        trackH,
        laneH: metrics.px("size.lane"),
        rowH: metrics.px("size.row"),
        tall: { track: current.state!.arrange.tallTrack, h: metrics.px("part.track.vocal") },
      },
      master,
      compRows,
      folderLay.spots,
      clashStrip,
    ),
  );
  /** Where a head can be dropped: the tracks' rows (with what is under them) and the folders' rows, top first. */
  const entries = $derived<DropEntry[]>(
    [
      ...rowTracks.map((track, i): DropEntry => ({ kind: "track", top: rows.tops[i]!, bottom: rows.bottoms[i]!, track })),
      ...rows.folders.map((r): DropEntry => ({ kind: "folder", top: r.top, bottom: r.top + r.height, folder: r.folder })),
    ].sort((a, b) => a.top - b.top),
  );
  const rowOf = (id: number) => rowTracks.findIndex((tr) => tr.id === id);
  /** Where the lifted head's middle is, from its track's row now. null when the track has no row. */
  const dropOf = (d: { id: number; dy: number }) => {
    const at = rowOf(d.id);
    return at < 0 ? null : trackDrop(entries, rows.tops[at]! + rows.heights[at]! / 2 + d.dy, song.tracks, song.folders);
  };
  /** The `PlaceTrack` of a drag; null when it changes nothing. */
  const placeFor = (d: { id: number; dy: number }) => {
    const track = song.tracks.find((tr) => tr.id === d.id);
    const drop = dropOf(d);
    return track && drop ? placeOf(drop, song.tracks.indexOf(track), track, song.folders) : null;
  };
  const drop = $derived(drag && placeFor(drag) ? dropOf(drag) : null);

  // ---- The heads in the page: those of `near`, and of the rows with a head being dragged, a name or a value being typed, or the focus ----
  // An empty box as tall as the rows left out stands for each run of them.

  let tracksBox = $state<HTMLElement>();
  let focusedRow = $state<number | null>(null);
  function rowOfNode(node: EventTarget | null): number | null {
    const head = node instanceof Element ? node.closest<HTMLElement>("[data-row]") : null;
    return head && tracksBox?.contains(head) ? Number(head.dataset.row) : null;
  }
  const keptRows = $derived.by(() => {
    const ids = [trackEdit.renaming, typingGain];
    const out = rowTracks.flatMap((tr, at) => (ids.includes(tr.id) ? [at] : []));
    const lifted = drag ? rowOf(drag.id) : -1;
    if (lifted >= 0) out.push(lifted);
    const spot = renamingFolder === null ? undefined : folderLay.spots.find((s) => s.folder.id === renamingFolder);
    if (spot) out.push(spot.at);
    if (focusedRow !== null) out.push(focusedRow);
    return out;
  });
  const headEntries = new WeakMap<TrackView, Run<TrackView>>();
  const builtRows = $derived(runsKept(rowTracks, near?.from ?? 0, near?.to ?? rowTracks.length, keptRows, headEntries));
  const lanesOf = $derived(byKey(rows.lanes, (l) => l.track.id));
  const spotsAt = $derived(byKey(folderLay.spots, (s) => s.at));

  function headDown(e: PointerEvent, track: TrackView): void {
    if (e.button !== 0 || (e.target as Element | null)?.closest("button, input")) return;
    const letGo = holdPointer(e.currentTarget as HTMLElement, e, { move: headMove, end: (how, ev) => (how === "up" && ev ? headUp(ev) : endPress()) });
    press = { id: track.id, y0: e.clientY, pointer: e.pointerId, shift: e.shiftKey, letGo };
  }
  function headMove(e: PointerEvent): void {
    if (!press || e.pointerId !== press.pointer) return;
    const dy = e.clientY - press.y0;
    if (!drag) {
      if (busy || Math.abs(dy) < metrics.px("space.1")) return;
      drag = { id: press.id, dy };
      reordering = true;
    } else drag = { ...drag, dy };
  }
  function headUp(e: PointerEvent): void {
    if (!press || e.pointerId !== press.pointer) return;
    const p = press;
    const d = drag;
    endPress();
    if (d) {
      const place = placeFor(d);
      if (place) send({ type: "placeTrack", track: d.id, to: place.to, folder: place.folder });
    } else if (p.shift) {
      const chosen = trackEdit.chosen.length > 0 ? trackEdit.chosen : song.playTarget === null ? [] : [song.playTarget];
      trackEdit.chosen = chosen.includes(p.id) ? chosen.filter((id) => id !== p.id) : [...chosen, p.id];
    } else {
      trackEdit.chosen = [];
      if (song.playTarget !== p.id) send({ type: "selectTrack", track: p.id, fromArm: false });
    }
  }
  function endPress(): void {
    press?.letGo();
    press = null;
    drag = null;
    reordering = false;
  }
  onMount(() => {
    const off = onDragCancel(() => {
      if (!drag) return false;
      endPress();
      return true;
    });
    return () => {
      off();
      press?.letGo();
    };
  });
  // A head whose track has no row any more (gone, or folded away) is let go as with Esc.
  $effect(() => {
    const shown = rowTracks;
    if (press && !shown.some((tr) => tr.id === press!.id)) endPress();
  });

  function headContext(e: MouseEvent, track: TrackView): void {
    e.preventDefault();
    if (drag) return;
    const select = song.playTarget !== track.id && !busy;
    if (select) send({ type: "selectTrack", track: track.id, fromArm: false });
    // Selecting a keys track gives it the ● only while none was set by hand.
    const armed = track.kind.kind === "keys" ? armOn(track) || (select && !armsByHand(song)) : select;
    if (!trackEdit.chosen.includes(track.id)) trackEdit.chosen = [];
    const chosen = trackEdit.chosen.length > 0 ? song.tracks.filter((tr) => trackEdit.chosen.includes(tr.id)).map((tr) => tr.id) : [track.id];
    openContextMenu(e.clientX, e.clientY, trackContextMenu(current.state!, track, armed, send, shiftKey, chosen, { x: e.clientX, y: e.clientY }, () => current.state!));
  }

  // ---- Folders ----

  let folderField = $state<HTMLInputElement>();
  let renamingFolder = $state<number | null>(null);
  let folderDraft = $state("");
  function startFolderRename(f: FolderView): void {
    if (busy) return;
    renamingFolder = f.id;
    folderDraft = f.name;
    void tick().then(() => {
      folderField?.focus();
      folderField?.select();
    });
  }
  $effect(() => {
    if (busy || (renamingFolder !== null && !song.folders.some((f) => f.id === renamingFolder))) renamingFolder = null;
  });
  function commitFolderName(f: FolderView): void {
    renamingFolder = null;
    const name = folderDraft.trim();
    if (name !== "" && name !== f.name) send({ type: "renameFolder", folder: f.id, name });
  }
  function folderFieldKey(e: KeyboardEvent, f: FolderView): void {
    if (e.isComposing) return;
    if (e.key === "Enter") {
      e.preventDefault();
      e.stopPropagation();
      commitFolderName(f);
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      renamingFolder = null;
    }
  }
  function folderContext(e: MouseEvent, f: FolderView): void {
    e.preventDefault();
    if (drag) return;
    openContextMenu(e.clientX, e.clientY, [
      { kind: "row", label: "menu.renameTrack", usable: !busy, run: () => startFolderRename(f) },
      { kind: "separator" },
      { kind: "row", label: "menu.ungroupFolder", usable: !busy, run: () => send({ type: "ungroupFolder", folder: f.id }) },
    ]);
  }

  function replaceInstrument(track: TrackView): void {
    if (!busy && !frozen(track)) send(openShelf({ kind: "replace", track: track.id }));
  }
  function instrumentContext(e: MouseEvent, track: TrackView): void {
    e.preventDefault();
    e.stopPropagation();
    openContextMenu(e.clientX, e.clientY, [
      { kind: "row", label: "track.replaceSound", op: "track.replaceSound", usable: !busy && !frozen(track), run: () => replaceInstrument(track) },
      ...pluginKeepRows(track, { x: e.clientX, y: e.clientY }).filter((r) => r.kind === "row"),
    ]);
  }
  function addTrack(): void {
    if (!busy) send(openShelf({ kind: "newTrack" }));
  }
  function addVocalTrack(): void {
    if (!busy) send({ type: "addVocalTrack" });
  }

  /**
   * The ● of a keyboard track is where playing sounds (SongView.keysTarget) until one is set by hand (Shift and a press, or
   * 「ほかのトラックといっしょに録る」); the ● of a vocal track is the one set on it.
   */
  const armOn = (track: TrackView) => armLit(song, track);
  function arm(track: TrackView, also: boolean): void {
    send(armCommand(song, track, also));
  }

  /** The list of 「受ける鍵盤」, right under the button, as the input list of a vocal track. */
  function openKeysFrom(e: MouseEvent, track: TrackView): void {
    e.stopPropagation();
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    openContextMenu(r.left, r.bottom, keysFromRows(track, current.state!.keyboards.list, busy, send));
  }

  /** The input list (mock F7-VocalTrack): 「入口 1 ・ モノ」 / 「入口 2 ・ モノ」 / 「入口 1 ・ 2 ・ ステレオ」 / 「音の設定…」. Opens right under the button. */
  function openInputs(e: MouseEvent, track: TrackView): void {
    e.stopPropagation();
    const kind = track.kind;
    if (kind.kind !== "vocal") return;
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    openContextMenu(r.left, r.bottom, vocalInputRows(track.id, kind.input, busy, send));
  }
</script>

{#snippet folderHead(f: FolderView)}
  <div class="folder-head" role="presentation" data-test="folder-head" oncontextmenu={(e) => folderContext(e, f)}>
    <button
      class="m-plain fold"
      aria-expanded={!f.folded}
      aria-label={t(f.folded ? "arrange.unfoldFolder" : "arrange.foldFolder")}
      data-test="folder-fold"
      onclick={() => send({ type: "foldFolder", folder: f.id, folded: !f.folded })}><span class="m-hi">{f.folded ? "▸" : "▾"}</span></button
    >
    {#if renamingFolder === f.id}
      <input
        class="name-field"
        type="text"
        aria-label={t("arrange.folderName")}
        data-test="folder-name-field"
        bind:this={folderField}
        bind:value={folderDraft}
        onkeydown={(e) => folderFieldKey(e, f)}
        onblur={() => renamingFolder === f.id && commitFolderName(f)}
      />
    {:else}
      <span class="m-hi folder-name" class:m-typable={!busy} role="presentation" data-test="folder-name" ondblclick={() => startFolderRename(f)}>{f.name}</span>
    {/if}
  </div>
{/snippet}

<div
  class="tracks"
  role="presentation"
  bind:this={tracksBox}
  onfocusin={(e) => (focusedRow = rowOfNode(e.target))}
  onfocusout={(e) => (focusedRow = rowOfNode(e.relatedTarget))}
>
  {#each builtRows as b (b.kind === "gap" ? `gap-${b.at}` : b.item.id)}
    {#if b.kind === "gap"}<div style:height="{spansHeight(rows.bottoms, b.at, b.count)}px"></div>{:else}
    {@const track = b.item}
    {@const at = b.at}
    {@const lifted = drag?.id === track.id}
    {#each spotsAt.get(at) ?? [] as s (s.folder.id)}{@render folderHead(s.folder)}{/each}
    <div
      class="track-head"
      class:selected={song.playTarget === track.id || trackEdit.chosen.includes(track.id)}
      class:in-folder={folderOf(song.folders, track.id) !== undefined}
      class:lifted
      style:transform={lifted ? `translateY(${drag!.dy}px)` : null}
      style:height={rows.heights[at] !== trackH ? `${rows.heights[at]}px` : null}
      role="presentation"
      data-test="track-head"
      data-row={at}
      onpointerdown={(e) => headDown(e, track)}
      oncontextmenu={(e) => headContext(e, track)}
    >
      <div class="track-color" style:background="var(--color-track-{((track.color - 1) % 5) + 1})"></div>
      <div class="track-body">
        <div class="line">
          <span class="m-num m-lbl track-number">{track.number}</span>
          {#if trackEdit.renaming === track.id}
            <input
              class="name-field"
              type="text"
              aria-label={t("menu.renameTrack")}
              data-test="track-name-field"
              bind:this={field}
              bind:value={draft}
              onkeydown={(e) => fieldKey(e, track)}
              onblur={() => {
                // A press outside the box commits (the owner's decision). After Esc, renaming is null.
                if (trackEdit.renaming === track.id) commitName(track);
              }}
            />
          {:else}
            <span
              class="m-name track-name"
              class:m-typable={!busy}
              role="presentation"
              use:term={"トラック"}
              ondblclick={() => !busy && (trackEdit.renaming = track.id)}>{track.name}</span
            >
          {/if}
          <button
            class="tog"
            class:live={!busy}
            class:on={laneAddOpenFor() === track.id}
            aria-haspopup="menu"
            aria-disabled={busy || undefined}
            aria-label={t("lane.add")}
            data-test="track-lanes"
            onclick={(e) => !busy && openLaneAdd(e.currentTarget, track, busy, true)}>{t("arrange.laneShort")}</button
          >
          <!-- Lit while frozen; an outline while the baked sound stands in by itself. -->
          {#if freezeButton(track, busy)}
            {@const freeze = freezeButton(track, busy)!}
            <button
              class="tog freeze"
              class:live={freeze.command !== null}
              class:on={freeze.on}
              class:stand-in={freeze.standIn}
              aria-pressed={freeze.on}
              aria-disabled={freeze.command === null || undefined}
              aria-busy={freeze.preparing || undefined}
              aria-label={t("arrange.freeze")}
              data-test="track-freeze"
              use:tip={freeze.tip}
              onclick={() => freeze.command && send(freeze.command)}>{t("arrange.freezeShort")}</button
            >
          {/if}
          <!-- Usable while recording and during count-in too (A-14). -->
          <button
            class="tog live"
            class:on={shownMuted(track, current.state!.automation.held)}
            aria-pressed={shownMuted(track, current.state!.automation.held)}
            aria-label={t("arrange.mute")}
            data-test="track-mute"
            use:term={"ミュート"}
            onclick={() => send({ type: "toggleMute", track: track.id })}>{t("arrange.muteShort")}</button
          >
          <button
            class="tog live"
            class:on={track.soloed}
            aria-pressed={track.soloed}
            aria-label={t("arrange.solo")}
            use:term={"ソロ"}
            onclick={() => send({ type: "toggleSolo", track: track.id })}>{t("arrange.soloShort")}</button
          >
          <button
            class="tog arm"
            class:live={armUsable(track)}
            class:on={armOn(track)}
            aria-pressed={armUsable(track) ? armOn(track) : undefined}
            aria-disabled={!armUsable(track) || undefined}
            tabindex={armUsable(track) ? undefined : -1}
            aria-label={t("arrange.arm")}
            data-test="track-arm"
            use:term={"録音待機"}
            onclick={(e) => armUsable(track) && arm(track, e.shiftKey)}>{t("arrange.armShort")}</button
          >
        </div>
        <div class="line gap2">
          {#if track.kind.kind === "vocal"}
            {@const vocal = track.kind}
            <button
              class="m-plain m-lbl instrument"
              class:no-input={!vocal.inputReady}
              aria-haspopup="menu"
              data-test="track-input"
              onclick={(e) => openInputs(e, track)}
              >{vocal.inputReady ? t("vocal.inputChoose", { input: t(`vocal.input.${vocal.input}`) }) : t("vocal.noInput")}</button
            >
            <button
              class="monitor"
              class:on={vocal.monitor}
              aria-pressed={vocal.monitor}
              data-test="track-monitor"
              use:term={"モニター"}
              onclick={() => send({ type: "toggleMonitor", track: track.id })}>{t("vocal.monitor")}</button
            >
          {:else if auditioned?.track === track.id}
            <button class="m-plain instrument auditioned" data-test="track-instrument" onclick={() => replaceInstrument(track)}
              >{t("arrange.instrumentAuditioned", { instrument: auditioned.name })}</button
            >
          {:else if track.standIn}
            <!-- Playing with a sine wave instead (spec 3 (85): gray.8; hover shows why). -->
            <button class="m-plain m-lbl instrument" data-test="track-instrument" use:tip={standInTip(track.standIn, track.sound)} onclick={() => replaceInstrument(track)}
              oncontextmenu={(e) => instrumentContext(e, track)}
              >{t("track.standIn")}</button
            >
          {:else if track.sound.kind === "plugin"}
            <!-- A plugin instrument: a press chooses it and opens its window (SelectInstrument). Replacing is 「音源を入れかえる…」 in the context menu (the owner's decision). -->
            <button
              class="m-plain m-lbl instrument plugin"
              data-test="track-instrument"
              onclick={() => send({ type: "selectInstrument", track: track.id })}
              oncontextmenu={(e) => instrumentContext(e, track)}
              ><span class="cut">{track.sound.name}</span>{#if windowOf(current.state!.windows, { kind: "instrument", track: track.id })}<WindowMark
                />{/if}</button
            >
          {:else}
            {@const name = soundViewName(track.sound)}
            <!-- Only presets with a term tip (the sine wave) show it on hover. -->
            {#if findTerm(name)}
              <button
                class="m-plain m-lbl instrument"
                data-test="track-instrument"
                use:term={name}
                onclick={() => send({ type: "selectInstrument", track: track.id })}
                oncontextmenu={(e) => instrumentContext(e, track)}>{name}</button
              >
            {:else}
              <button
                class="m-plain m-lbl instrument"
                class:missing={track.sound.kind === "outside" && !track.sound.connected}
                data-test="track-instrument"
                onclick={() => send({ type: "selectInstrument", track: track.id })}
                oncontextmenu={(e) => instrumentContext(e, track)}>{name}</button
              >
            {/if}
          {/if}
          {#if showsKeysFrom(track)}
            <button
              class="m-plain m-lbl keys-from"
              class:missing={!track.keysIn?.fromReady}
              aria-haspopup="menu"
              data-test="track-keys-from"
              onclick={(e) => openKeysFrom(e, track)}>{t("keysIn.choose", { keyboard: keysFromText(track, current.state!.keyboards.list) })}</button
            >
          {/if}
          {#if track.kind.kind === "keys"}
            {#if typingGain === track.id}
              <ValueField
                initial={faderText(track.gainDb)}
                label={t("mixer.db")}
                unit={t("mixer.db")}
                onsubmit={(text) => submitGain(track, text)}
                oncancel={() => (typingGain = null)}
              />
            {:else}
              <span class="m-num m-typable" role="presentation" data-test="track-gain" use:term={"dB"} ondblclick={() => (typingGain = track.id)}
                >{track.gainDb === null ? t("common.dbSilent") : t("common.db", { value: dbNumber(track.gainDb) })}</span
              >
            {/if}
          {/if}
        </div>
        <div
          class="meter"
          use:glSlot={{
            kind: "meter",
            source: track.kind.kind === "vocal" && track.kind.armed ? { mic: track.id } : { track: track.number },
            gap: metrics.px("line.hair"),
          }}
        ></div>
      </div>
    </div>
    {#if clash && clash.track === track.id}<ClashHead {clash} {busy} />{/if}
    {#if comp && comp.track.id === track.id}<CompHead band={comp} />{/if}
    {#each lanesOf.get(track.id) ?? [] as l (JSON.stringify(l.lane.target))}
      <LaneHead {track} lane={l.lane} />
    {/each}
    {#if showsAddRow(track)}<LaneAddRow {track} />{/if}
    {/if}
  {/each}
  {#each spotsAt.get(rowTracks.length) ?? [] as s (s.folder.id)}{@render folderHead(s.folder)}{/each}
  {#if master && rows.master}
    {@const lane = master.lanes[0]!}
    {#if rows.master.folded}
      <div
        class="master-folded"
        role="presentation"
        data-test="master-row-folded"
        oncontextmenu={(e) => {
          e.preventDefault();
          laneMenu(e, master, lane, busy);
        }}
      >
        <button
          class="m-plain title"
          aria-expanded="false"
          data-test="master-lane-unfold"
          onclick={() => send({ type: "foldLane", home: masterHome, target: lane.target, folded: false })}
          ><span class="m-hi">▸</span><span class="m-hi">{t("mixer.master")}</span><span class="m-lbl">{laneNameText(lane.name)}</span></button
        >
      </div>
    {:else}
      <LaneHead track={master} {lane} />
    {/if}
  {/if}
  {#if drop}
    <div class="insert" class:inside={drop.folder !== null} style:top="{drop.lineY}px" data-test="track-insert"></div>
  {/if}
</div>
<div class="adds">
  <button class="m-plain add keys" class:usable={!busy} aria-disabled={busy || undefined} data-test="add-track" onclick={addTrack}>
    {t("arrange.addKeysTrack")}
  </button>
  <button class="m-plain add" class:usable={!busy} aria-disabled={busy || undefined} data-test="add-vocal-track" onclick={addVocalTrack}>
    {t("arrange.addVocalTrack")}
  </button>
</div>

<style>
  .tracks {
    position: relative;
  }
  .track-head {
    position: relative;
    height: var(--size-track);
    display: flex;
    border-bottom: var(--line-hair) solid var(--color-line-thin);
    background: var(--color-gray-3);
  }
  /* The selected track: the same background as the selected row of a list. */
  .track-head.selected {
    background: var(--color-gray-4);
  }
  /* The lifted head (spec 2 "Track reorder mark"): an accent line.hair border. Drawn above the other heads. */
  .track-head.lifted {
    z-index: 2;
    outline: var(--line-hair) solid var(--color-accent-ink);
    outline-offset: calc(-1 * var(--line-hair));
  }
  /* Where it goes: a horizontal accent line.mark, over the border between heads. */
  /* The master's row with its lane folded: the height of a 「＋ 帯を足す ▾」 row, the same as on the time side. */
  .master-folded {
    height: var(--size-row);
    display: flex;
    align-items: center;
    padding: 0 var(--space-2) 0 var(--space-6);
    background: var(--color-gray-2);
    border-bottom: var(--line-hair) solid var(--color-line-thin);
    white-space: nowrap;
    overflow: hidden;
  }
  .master-folded .title {
    display: flex;
    gap: var(--space-1);
    min-width: 0;
  }
  /* A folder's row, as the master's folded row; and the left edge of the heads of its tracks. */
  .folder-head {
    height: var(--size-row);
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: 0 var(--space-2);
    background: var(--color-gray-2);
    border-bottom: var(--line-hair) solid var(--color-line-thin);
    white-space: nowrap;
    overflow: hidden;
  }
  .folder-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .fold {
    flex-shrink: 0;
  }
  .track-head.in-folder {
    border-left: var(--space-2) solid var(--color-gray-2);
  }
  /* Where it goes into a folder: the line starts after the folder's edge. */
  .insert.inside {
    left: var(--space-2);
  }
  .insert {
    position: absolute;
    left: 0;
    right: 0;
    height: var(--line-mark);
    margin-top: calc(-1 * var(--line-mark) / 2);
    background: var(--color-accent-ink);
    pointer-events: none;
    z-index: 3;
  }
  .track-color {
    width: var(--line-track);
    flex-shrink: 0;
  }
  .track-body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding: var(--space-2) var(--space-2) 0;
  }
  .line {
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }
  .line.gap2 {
    gap: var(--space-2);
  }
  .track-number {
    width: var(--mock-track-number);
    flex-shrink: 0;
  }
  .track-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* The track name input box (spec 2: background gray.0, border gray.10, weight 600). Height 20 from mock R6-Tracks (the same as M, S, ●). */
  .name-field {
    flex: 1;
    min-width: 0;
    height: var(--part-toggle-size);
    padding: 0 var(--space-1);
    background: var(--color-gray-0);
    border: var(--line-hair) solid var(--color-gray-10);
    border-radius: var(--radius-1);
    color: var(--color-gray-10);
    font: inherit;
    font-weight: var(--text-s-weight-600);
    outline: none;
  }
  .instrument {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .instrument:hover {
    color: var(--color-gray-10);
  }
  .instrument.plugin {
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }
  .cut {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .instrument.auditioned,
  .instrument.auditioned:hover {
    color: var(--color-accent-ink);
  }
  .tog {
    width: var(--part-toggle-size);
    height: var(--part-toggle-size);
    flex-shrink: 0;
    padding: 0;
    border: var(--line-hair) solid var(--color-gray-5);
    border-radius: var(--radius-1);
    background: var(--color-gray-1);
    color: var(--color-gray-7);
    font: inherit;
    text-align: center;
    cursor: default;
  }
  /* The off border is gray.5, as for disabled ones, so that ● on (rec) has 3:1 against it (spec 1 “Contrast”). */
  .tog.live {
    color: var(--color-gray-8);
    cursor: pointer;
  }
  .tog.live:hover {
    border-color: var(--color-gray-8);
    color: var(--color-gray-10);
  }
  /* On (spec 2: an accent face with an accent.ink border; ● keeps its face and uses rec). */
  .tog.live.on {
    border-color: var(--color-accent-ink);
    background: var(--color-accent);
    color: var(--color-accent-fg);
  }
  .tog.arm.on {
    border-color: var(--color-rec);
    background: var(--color-gray-1);
    color: var(--color-rec);
  }
  /* ❄ while the baked sound stands in by itself: not on, so the accent is on the border and the mark only. */
  .tog.freeze.stand-in {
    border-color: var(--color-accent-ink);
    color: var(--color-accent-ink);
  }
  /* Pressed (spec 2: bg gray.2, border gray.8). */
  .tog.live:active {
    background: var(--color-gray-2);
    border-color: var(--color-gray-8);
  }
  .meter {
    height: calc(var(--part-meter-horizontal) * 2 + var(--line-hair));
  }
  /* 「入口なし ▾」 of a vocal track (spec 3: gray.8). */
  .instrument.no-input {
    color: var(--color-gray-8);
  }
  /* The keyboard a keys track takes: after the sound's name, cut before the name is; gray.8 while it is not plugged in. */
  .keys-from {
    flex: 0 1 auto;
    min-width: 0;
    max-width: 40%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .keys-from:hover {
    color: var(--color-gray-10);
  }
  .keys-from.missing,
  .instrument.missing {
    color: var(--color-gray-8);
  }
  /* 「モニター」 (mock F7-VocalTrack: height 20; on is the On state of spec 2). */
  .monitor {
    box-sizing: border-box;
    flex-shrink: 0;
    height: var(--part-toggle-size);
    padding: 0 var(--space-1);
    border: var(--line-hair) solid var(--color-gray-6);
    border-radius: var(--radius-1);
    background: var(--color-gray-1);
    color: var(--color-gray-8);
    font: inherit;
    cursor: pointer;
  }
  .monitor:hover {
    border-color: var(--color-gray-8);
    color: var(--color-gray-10);
  }
  .monitor:active {
    background: var(--color-gray-2);
    border-color: var(--color-gray-8);
  }
  .monitor.on {
    border-color: var(--color-accent-ink);
    background: var(--color-accent);
    color: var(--color-accent-fg);
  }
  /* 「＋ 鍵盤のトラック」 「＋ 歌のトラック」 (mock F7-VocalTrack: text gray.9, the left box 120 wide). Disabled while recording. */
  .adds {
    display: flex;
  }
  .add.keys {
    width: var(--mock-arrange-add-keys);
  }
  .add {
    flex-shrink: 0;
    white-space: nowrap;
    height: var(--mock-arrange-add-track);
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-2);
    color: var(--color-gray-7);
    cursor: default;
  }
  .add.usable {
    color: var(--color-gray-9);
    cursor: pointer;
  }
  .add.usable:hover {
    color: var(--color-gray-10);
  }
</style>
