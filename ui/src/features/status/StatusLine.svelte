<!-- The status line (the bottom row of mock F-Connect1 to 3, F-BufferFixed, F-Zoom, the scene windowOpen).
     The right side is output, inputs, 「読みこみ中 ▾」 (while plugins load, a scan runs or the start waits, and while there are startup commands), 「窓 N ▾」 (not shown when there are no plugin windows; pressing it opens a list above), buffer, scale. -->
<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { clockOffsetUs, keyIsDown, type Command, type PluginWindowView, type SongDialogKind, type StatusMessage, type TrackRef } from "../../bridge";
  import type { Scale } from "../../design/tokens";
  import { everyGlFrame } from "../../gl/slot";
  import { platformOf } from "../../commands/chords";
  import { menuOpened } from "../../parts/menu/openMenu";
  import { term } from "../../parts/tipState.svelte";
  import { current, onEvent, send } from "../../state/app.svelte";
  import { shownWork } from "../../state/audioWork.svelte";
  import { exportShown } from "../../state/exportShown.svelte";
  import { LIST_COMMA, STATUS_JOIN, t, type TextKey } from "../../text";
  import { about } from "../../state/about.svelte";
  import { keyList } from "../help";
  import { runShown } from "../export";
  import { gridText, termParts, textParts, type TextPart } from "../../model/format";
  import { joined, overdubParts, statusTexts, track, type Shown } from "./messages";
  import { laneAddOpenFor } from "../automation";
  import { paramUi } from "../../state/paramUi.svelte";
  import WindowMark from "../../parts/WindowMark.svelte";
  import { WindowsMenu } from "../plugins";
  import { keysDrums, keysLabel, rollShowsDrums } from "../../model/drums";
  import { askInStatus, packInStatus, packMb, percentOf } from "../../model/pack";
  import { shown as shownNotes } from "../../state/shown.svelte";
  import { sameKeys, soundingKeys } from "../../model/sounding";
  import { dragReading } from "../../state/drag.svelte";
  import { chordHover } from "../../state/chordHover.svelte";
  import { shelfStatus, shelfUi } from "../shelf";
  import { statusFit, type StatusRightShown } from "./statusFit";
  import { shownTick } from "../../time/position";
  import ZoomMenu from "./ZoomMenu.svelte";
  import LoadingMenu from "./LoadingMenu.svelte";
  import { loadingPlugins, somethingLoading } from "../../model/loading";
  import { overdubClipName } from "../../model/clipEdits";
  import { keyboardName as nameOfKeyboard } from "../../model/keyboardName";

  const app = $derived(current.state!);
  /** The piano roll shows drum rows (selected notes and sounding notes as drum piece names). */
  const rollDrums = $derived(rollShowsDrums(app, shownNotes.clip, shownNotes.track));
  /** The play target of the keys is drums (held notes as drum piece names). */
  const heldDrums = $derived(keysDrums(app));

  /** Name slots (strip, plugin, effect, parameter). Shown in the same font as the text (the mock's status line). Other slots (numbers, values, keys) are monospace. */
  const NAME_HOLES = new Set(["name", "strip", "track", "effect", "plugin", "param", "target", "order"]);
  const platform = platformOf(navigator);

  const SONG_DIALOG_NAMES: Record<SongDialogKind, TextKey> = {
    unsaved: "songDialog.unsaved",
    cannotSave: "songDialog.cannotSave",
    broken: "songDialog.broken",
    tooNew: "songDialog.broken",
    deleteRecovery: "songDialog.deleteRecovery",
    overwrite: "songDialog.overwrite",
  };

  /** Where a plugin window belongs (「1 ピアノ ・ 音源」「A リバーブ ・ インサート 1」「棚 ・ ためし弾き」). */
  function windowPlace(w: PluginWindowView): string {
    const slot = w.slot;
    if (!slot) return t("windows.shelfAudition");
    if (slot.kind === "instrument") return t("params.whereInstrument", { strip: slotName(slot) });
    return t("params.where", { strip: slotName(slot), slot: slot.insert.slot + 1 });
  }

  /** 「ピアノ ・ 鍵盤 と ギター」「ピアノ ・ 鍵盤、ギター と ベース」「ピアノ ・ 鍵盤 ほか 4 つ」 (spec 6 "Shelf open (headings)"). */
  function groupsText(names: readonly string[]): string {
    if (names.length >= 5) return t("status.shelfGroupsMore", { first: names[0]!, count: names.length - 1 });
    if (names.length === 1) return names[0]!;
    return t("status.shelfGroupsLast", { first: names.slice(0, -1).join(LIST_COMMA), last: names.at(-1)! });
  }

  /** The pass going on overdubs a clip: that clip's name. */
  const overdubName = $derived.by(() => {
    const r = app.transport.recording;
    return r ? overdubClipName(app.song.tracks, r) : null;
  });

  const { shown, slotName } = statusTexts({
    get app() {
      return app;
    },
    get rollDrums() {
      return rollDrums;
    },
    get overdubName() {
      return overdubName;
    },
    platform,
  });

  // ---- Playing with the piano roll open (the scene pianoRollPlay): 「1 ピアノ ・ Aメロ ・ テイク 2 / 3 ・ 鳴っている音 C3 E3 G3 C4」 ----

  const pianoRollOpen = $derived(app.workspace.layout.lower.some((b) => b.band === "pianoRoll"));
  const playingInPianoRoll = $derived(app.transport.state === "playing" && pianoRollOpen && shownNotes.clip !== null && shownNotes.track !== null);

  /** The sounding keys. Computed every frame while playing and replaced only when they change (the text is rewritten only on change). */
  let sounding = $state.raw<number[]>([]);
  let offsetUs: number | null = null;
  $effect(() => {
    if (!playingInPianoRoll) {
      sounding = [];
      return;
    }
    if (offsetUs === null) {
      clockOffsetUs().then(
        (v) => (offsetUs = v),
        () => {},
      );
    }
    return everyGlFrame(() => {
      const now = offsetUs === null ? null : performance.now() * 1000 + offsetUs;
      const tick = shownTick(app.transport, current.telemetry, now);
      const keys = soundingKeys(shownNotes.take, shownNotes.takeClip, tick);
      if (!sameKeys(keys, sounding)) sounding = keys;
    });
  });

  function playingParts(): TextPart[] | null {
    const clip = shownNotes.clip;
    const tr = shownNotes.track;
    if (!clip || !tr) return null;
    return joined(
      textParts("status.pianoRollClip", { track: track({ number: tr.number, name: tr.name }), clip: clip.name }),
      clip.takes > 1 ? textParts("arrange.takeSwitch", { take: clip.take, takes: clip.takes }) : [],
      sounding.length > 0 ? textParts("status.sounding", { keys: keysLabel(sounding, rollDrums) }) : [],
    );
  }

  /** 「4 パッド ・ 5 ベース はミュート」, added to the end of the left text when stopped (mock Main). */
  function mutedParts(): TextPart[] {
    const muted = app.song.tracks.filter((x) => x.muted).map(track);
    if (muted.length === 0) return [];
    return textParts(muted.length === 1 ? "status.muted" : "status.mutedMany", { tracks: muted.join(STATUS_JOIN) });
  }

  /**
   * Replaces the usual summary while the shelf is open (spec 6 "Shelf open (headings)", the scene shelfSearch).
   * The headings text is said when the shelf opens and when a heading opens or folds, and stays until the core message changes. The search text is always shown while searching.
   */
  const shelfParts = $derived.by((): TextPart[] | null => {
    const s = shelfStatus(app);
    if (!s) return null;
    if (s.kind === "search") return textParts("status.shelfSearch", { query: s.query, count: s.count });
    if (!shelfAnnounced) return null;
    if (s.groups.length === 0) return textParts(s.kind === "effects" ? "shelf.effectCount" : "status.shelfCount", { count: s.count });
    return textParts(s.kind === "effects" ? "status.shelfEffectsOpen" : "status.shelfOpen", { count: s.count, groups: groupsText(s.groups) });
  });
  const shelfFront = $derived(app.workspace.layout.rightFront === "shelf");
  /** The core message at the time the headings text was said. Once the message changes, it is not said any more. */
  let shelfMark = $state.raw<{ message: StatusMessage | null } | null>(null);
  $effect(() => {
    void shelfUi.open;
    void shelfUi.view;
    const front = shelfFront;
    untrack(() => (shelfMark = front ? { message: app.status.message } : null));
  });
  const shelfAnnounced = $derived(shelfMark !== null && shelfMark.message === app.status.message);

  // ---- Mic too loud (spec 6 "Mic too loud (how long)"): 4 seconds after it last reached 0 dB, or until another message comes ----

  const MIC_LOUD_MS = 4000;
  let micLoudAt = 0;
  let micLoudTimer: ReturnType<typeof setTimeout> | null = null;
  /** 4 seconds have passed. Go back to the usual summary even if the core message is still "too loud". */
  let micLoudOver = $state(false);
  function micReached(now: number): void {
    micLoudAt = now;
    if (micLoudOver) micLoudOver = false;
    if (micLoudTimer === null) micLoudTimer = setTimeout(micLoudCheck, MIC_LOUD_MS);
  }
  function micLoudCheck(): void {
    const left = micLoudAt + MIC_LOUD_MS - performance.now();
    micLoudTimer = left > 0 ? setTimeout(micLoudCheck, left) : null;
    if (left <= 0) micLoudOver = true;
  }
  const micLoud = $derived(app.status.message?.id === "micTooLoud");
  $effect(() => {
    if (micLoud) untrack(() => micReached(performance.now()));
  });
  $effect(() => {
    if (!micLoud) return;
    const tel = current.telemetry;
    if (tel?.mics.some((m) => m.clipped)) untrack(() => micReached(performance.now()));
  });
  onMount(() => () => {
    if (micLoudTimer !== null) clearTimeout(micLoudTimer);
  });
  /** The core message. A "too loud" older than 4 seconds counts as none. */
  const statusMessage = $derived(micLoud && micLoudOver ? null : app.status.message);

  // ---- Recording with the piano roll open (spec 6 "Recording, piano roll"): 「1 ピアノ へ録音 ・ テイク 3 ・ 押している音 C3 E3 G3 C4」 ----

  const recordingInPianoRoll = $derived(pianoRollOpen && app.status.message?.id === "recording");
  /** Also when stopped, 「・ 押している音 キック スネア」 at the end while keys are held (spec 3 85). */
  const stoppedSummary = $derived(
    app.transport.state === "stopped" && (statusMessage === null || statusMessage.id === "summary"),
  );
  const countingHeld = $derived(recordingInPianoRoll || stoppedSummary);

  /** The held keys (same as the input meter: from the telemetry, with key on/off applied without waiting for it). Counted only while recording with the piano roll open, and while stopped. */
  let held = $state.raw<number[]>([]);
  const setHeld = (keys: number[]) => {
    if (!sameKeys(keys, held)) held = keys;
  };
  /** The key words of the last telemetry counted (most messages carry the same ones, often none). */
  let heldWords: Uint32Array | null = null;
  $effect(() => {
    const tel = current.telemetry;
    if (!countingHeld) {
      heldWords = null;
      untrack(() => setHeld([]));
      return;
    }
    if (!tel) return;
    if (heldWords !== null && tel.keys.every((w, i) => w === heldWords![i])) return;
    heldWords = tel.keys.slice();
    const keys: number[] = [];
    for (let k = 0; k < 128; k++) if (keyIsDown(tel, k)) keys.push(k);
    untrack(() => setHeld(keys));
  });
  onMount(() =>
    onEvent((e) => {
      if (e.type !== "note" || !countingHeld) return;
      setHeld(e.on && e.velocity > 0 ? (held.includes(e.note) ? held : [...held, e.note].sort((a, b) => a - b)) : held.filter((k) => k !== e.note));
    }),
  );

  function recordingParts(m: Extract<StatusMessage, { id: "recording" }>): TextPart[] {
    return joined(
      overdubName !== null ? overdubParts(m.track, overdubName, null) : textParts("msg.recordingPianoRoll", { track: track(m.track), take: m.take }),
      held.length > 0 ? textParts("status.held", { keys: keysLabel(held, heldDrums) }) : [],
    );
  }

  // ---- Stopped with the piano roll open where there is no clip (the scene pianoRollEmpty): 「1 ピアノ ・ クリップなし」 ----

  const noClipTrack = $derived.by((): TrackRef | null => {
    if (!pianoRollOpen || app.transport.state !== "stopped" || app.arrange.pianoRollClip !== null) return null;
    const tr = app.song.tracks.find((x) => x.id === app.song.keysTarget);
    return tr ? { number: tr.number, name: tr.name } : null;
  });

  /** The clip name and % of the earliest started "making the sound" (the % changes in the same frame as under the clip and in the panel). */
  const rendering = $derived.by((): { clip: string; percent: number } | null => {
    const job = shownWork.current.firstRendering;
    if (!job) return null;
    const clip = app.song.tracks.flatMap((x) => x.clips).find((c) => c.id === job.clip);
    return clip ? { clip: clip.name, percent: job.percent } : null;
  });

  /**
   * The export state (spec 2 "Export progress"). While exporting, the progress replaces the tag and text (before other messages).
   * Done, stopped and failed come after screen-only dialogs and drags, and before core messages. exportShown changes the % up to 2 times a second.
   */
  const run = $derived.by(() => {
    const r = exportShown.current?.run ?? null;
    return r ? runShown(r) : null;
  });
  const exporting = $derived(run?.kind === "running" ? run : null);
  /** When recording while exporting, 「● 録音中」 comes first. The export progress is short at the left end: 「書き出し 46 %」 (spec 3 94-84). */
  const exportAside = $derived(exporting !== null && (app.transport.state === "recording" || app.transport.state === "countIn"));
  /**
   * If a hint of flows 1 to 4 appears while the sound pack is being fetched, the progress moves to the left of the status line (spec 3 44-A; the form is 44-B of Opt8-PackShow).
   * Not shown while exporting, or while recording or in the count-in (the tag comes first).
   */
  const packShown = $derived.by(() => {
    if (exporting || app.transport.state === "recording" || app.transport.state === "countIn") return null;
    const f = packInStatus(app);
    return f ? percentOf(f.doneBytes, f.totalBytes) : null;
  });
  /** While a lasting hint is shown (no keyboard, for example), the question is also asked at the left of the status line (fetch / later). */
  const packAsk = $derived(!exporting && app.transport.state !== "recording" && app.transport.state !== "countIn" && askInStatus(app));

  const message = $derived.by((): Shown | null => {
    // The reading while dragging (spec 2 "Reading in place": the same value is also shown in the status line).
    if (dragReading.text !== null) return { parts: [{ text: dragReading.text, hole: "reading" }], strong: [], button: null };
    // The chord the draw tool would write where the cursor is (mock P10-ChordStamp).
    if (chordHover.text !== null) return { parts: [{ text: chordHover.text, hole: null }], strong: [], button: null };
    // 「meloet について」 is a screen-only dialog, so it is said here instead of a core message (spec 3 85).
    if (about.open) return { parts: textParts("status.dialogOpen", { dialog: t("about.title") }), strong: [], button: null };
    if (keyList.open) return { parts: textParts("status.dialogOpen", { dialog: t("keyList.title") }), strong: [], button: null };
    // Song dialogs are named by the dialog name (spec 3 89-6; the song name is not shown).
    const songDialog = app.workspace.songDialog;
    if (songDialog) return { parts: textParts("status.songDialogOpen", { dialog: t(SONG_DIALOG_NAMES[songDialog.kind]) }), strong: [], button: null };
    // While dragging a panel row (the value while dragging does not come back from core; the scene paramFew).
    if (paramUi.moving) return { parts: textParts("status.paramMoving", paramUi.moving), strong: [], button: null };
    if (run?.kind === "message")
      return { parts: run.parts, strong: [], button: run.folder ? { label: t("button.openFolder"), command: { type: "showExported" } } : null };
    const m = statusMessage;
    const usual = m === null || m.id === "summary";
    // While the 「窓」 list is open, it replaces the usual summary (user, the scene windowOpen).
    if (windowsOpen && usual) {
      const loop = m?.loopBars ?? null;
      const open = windows.length === 1 ? textParts("msg.windowOpen", { name: windows[0]!.name }) : textParts("msg.windowsOpen", { count: windows.length });
      const parts = joined(loop ? textParts("status.loop", { from: loop.from, to: loop.to }) : [], open);
      return { parts, strong: [], button: null };
    }
    // While the heading's 「帯」 list is open (mock F8-FirstLane).
    const laneAdd = laneAddOpenFor();
    const laneTrack = laneAdd === null ? undefined : app.song.tracks.find((x) => x.id === laneAdd);
    if (laneTrack && usual) return { parts: textParts("status.laneAddOpen", { track: track(laneTrack) }), strong: [], button: null };
    // While searching parameters (the screen does the search; mock F-ParamSearch).
    if (searching && usual) return { parts: textParts("status.paramSearching", { query: paramUi.query.trim(), count: paramUi.matches }), strong: [], button: null };
    // While a track is turned into audio: 「音にしています… 40 %」 and 「やめる」. As 「音を作っています」, the progress is
    // audioWork; it replaces the usual summary and comes after other messages.
    const bouncing = app.audioWork.bounce;
    if (bouncing && usual)
      return {
        parts: textParts("msg.bouncing", { percent: bouncing.percent }),
        strong: [],
        button: { label: t("button.cancel"), command: { type: "cancelBounce" } },
      };
    // While vocal clips are joined into one file: 「つなげています…」, the same way.
    if (app.audioWork.joining && usual) return { parts: textParts("msg.joining", {}), strong: [], button: null };
    // While making the sound (spec 6 "Making the sound", mock F7-Stretch). The progress is audioWork, so the screen makes the text. It replaces the usual summary and comes after other messages.
    if (rendering && usual) return { parts: textParts("msg.audioRendering", rendering), strong: [], button: null };
    // While 「1 音ずつ」 is on: what the keys do, and the keys held, in place of the usual summary.
    if (app.pianoRoll.stepInput && usual) {
      const grid = gridText(app.pianoRoll.grid.division, app.pianoRoll.grid.triplet);
      const keys = held.length > 0 ? textParts("status.held", { keys: keysLabel(held, heldDrums) }) : [];
      return { parts: joined(textParts("status.stepInput", { grid }), keys), strong: [], button: null };
    }
    if (playingInPianoRoll && (m === null || m.id === "summary")) {
      const parts = playingParts();
      if (parts) return { parts, strong: [], button: null };
    }
    if (recordingInPianoRoll && m?.id === "recording") return { parts: recordingParts(m), strong: [], button: null };
    let base: Shown | null;
    if (noClipTrack && (m === null || (m.id === "summary" && m.notes === null))) {
      const loop = m?.id === "summary" ? m.loopBars : null;
      const parts = joined(
        loop ? textParts("status.loop", { from: loop.from, to: loop.to }) : [],
        textParts("status.noClip", { track: track(noClipTrack) }),
      );
      base = { parts, strong: [], button: null };
    } else if ((m === null || m.id === "summary") && shelfParts) base = { parts: shelfParts, strong: [], button: null };
    else if (app.params.clips && (m === null || (m.id === "summary" && m.notes === null))) {
      // 2 or more audio clips are selected (mock F8-MultiClip).
      const loop = m?.id === "summary" ? m.loopBars : null;
      const count = app.params.clips.clips.length;
      base = { parts: joined(loop ? textParts("status.loop", { from: loop.from, to: loop.to }) : [], textParts("status.clipsSelected", { count })), strong: [], button: null };
    } else base = shown(m);
    if (stoppedSummary) {
      const muted = mutedParts();
      const keys = held.length > 0 ? textParts("status.held", { keys: keysLabel(held, heldDrums) }) : [];
      if (muted.length > 0 || keys.length > 0)
        return { parts: joined(base?.parts ?? [], muted, keys), strong: base?.strong ?? [], button: base?.button ?? null };
    }
    return base;
  });

  /** The tag at the far left (the owner's decision). rec for recording and the count-in. accent when stopped and trying a sound (mock F4-ShelfAudition). */
  const badge = $derived.by((): { text: string; rec: boolean; accent?: boolean } => {
    switch (app.transport.state) {
      case "playing":
        return { text: t("status.playing"), rec: false };
      case "recording":
        return { text: t("status.recording"), rec: true };
      case "countIn":
        return { text: t("status.countingIn"), rec: true };
      default:
        if (app.shelf.selectedSound !== null && app.shelf.loadingSound === null) return { text: t("status.auditioning"), rec: false, accent: true };
        return { text: t("status.stopped"), rec: false };
    }
  });

  // ---- 「窓 N ▾」 and the list above it (only the screen holds "open") ----

  const windows = $derived(app.windows.list);
  let windowsOpen = $state(false);
  let windowsButton = $state<HTMLButtonElement>();
  let windowsPopup = $state<HTMLElement>();
  let windowsAnchor = $state({ right: 0, bottom: 0 });
  const searching = $derived(paramUi.query.trim() !== "" && app.workspace.layout.rightFront === "params" && app.params.selected !== null);
  $effect(() => {
    if (windows.length === 0) windowsOpen = false;
  });
  function placeWindows(): void {
    if (!windowsButton) return;
    const r = windowsButton.getBoundingClientRect();
    const top = row?.getBoundingClientRect().top ?? r.top;
    windowsAnchor = { right: window.innerWidth - r.right, bottom: window.innerHeight - top };
  }
  function closeWindows(): void {
    const hadFocus = windowsPopup?.contains(document.activeElement) ?? false;
    windowsOpen = false;
    if (hadFocus) windowsButton?.focus();
  }
  function pickWindow(command: Command): void {
    send(command);
    closeWindows();
  }
  $effect(() => {
    if (!windowsOpen) return;
    placeWindows();
    window.addEventListener("resize", placeWindows);
    const close = () => closeWindows();
    const forget = menuOpened(close);
    const onDown = (ev: PointerEvent) => {
      const target = ev.target as Node | null;
      if (target && (windowsPopup?.contains(target) || windowsButton?.contains(target))) return;
      close();
    };
    document.addEventListener("pointerdown", onDown, true);
    return () => {
      forget();
      window.removeEventListener("resize", placeWindows);
      document.removeEventListener("pointerdown", onDown, true);
    };
  });

  // ---- 「読みこみ中 ▾」 and the list above it (only the screen holds "open") ----

  const loading = $derived(loadingPlugins(app.song));
  const busy = $derived(somethingLoading(app.song, app.plugins));
  const loadingShown = $derived(busy || app.plugins.startupCommands.length > 0);
  let loadingOpen = $state(false);
  let loadingButton = $state<HTMLButtonElement>();
  let loadingPopup = $state<HTMLElement>();
  let loadingAnchor = $state({ right: 0, bottom: 0 });
  $effect(() => {
    if (!loadingShown || !fit.loading) loadingOpen = false;
  });
  function placeLoading(): void {
    if (!loadingButton) return;
    const r = loadingButton.getBoundingClientRect();
    const top = row?.getBoundingClientRect().top ?? r.top;
    loadingAnchor = { right: window.innerWidth - r.right, bottom: window.innerHeight - top };
  }
  function closeLoading(): void {
    const hadFocus = loadingPopup?.contains(document.activeElement) ?? false;
    loadingOpen = false;
    if (hadFocus) loadingButton?.focus();
  }
  $effect(() => {
    if (!loadingOpen) return;
    placeLoading();
    window.addEventListener("resize", placeLoading);
    const close = () => closeLoading();
    const forget = menuOpened(close);
    const onDown = (ev: PointerEvent) => {
      const target = ev.target as Node | null;
      if (target && (loadingPopup?.contains(target) || loadingButton?.contains(target))) return;
      close();
    };
    document.addEventListener("pointerdown", onDown, true);
    return () => {
      forget();
      window.removeEventListener("resize", placeLoading);
      document.removeEventListener("pointerdown", onDown, true);
    };
  });

  const outputName = $derived(app.outputs.list.find((o) => o.id === app.outputs.chosen)?.name ?? null);
  const keyboardName = $derived.by(() => {
    const active = app.keyboards.inputStopped ? undefined : app.keyboards.list.find((k) => k.id === app.keyboards.active);
    return active ? nameOfKeyboard(active) : null;
  });
  const actual = $derived(app.audio.actualFrames);
  const requested = $derived(app.audio.requestedFrames);
  const scale = $derived(app.workspace.scale);
  const unfit = $derived(app.workspace.unfitScales);

  // The scale list. Only the screen holds "open"; core decides the scale (the screen only sends setScale).
  let open = $state(false);
  let zoomButton = $state<HTMLButtonElement>();
  let popup = $state<HTMLElement>();

  // The list appears in front of dialogs, so it is placed outside the .app stacking (in body), aligned to the top right of the status line.
  let anchor = $state({ right: 0, bottom: 0 });
  function place(): void {
    if (!row) return;
    const r = row.getBoundingClientRect();
    anchor = { right: window.innerWidth - r.right, bottom: window.innerHeight - r.top };
  }
  function toBody(node: HTMLElement): { destroy(): void } {
    document.body.append(node);
    return { destroy: () => node.remove() };
  }

  function closeZoom(): void {
    const hadFocus = popup?.contains(document.activeElement) ?? false;
    open = false;
    if (hadFocus) zoomButton?.focus();
  }

  function pick(s: Scale): void {
    send({ type: "setScale", percent: s });
    closeZoom();
  }

  $effect(() => {
    if (!open) return;
    place();
    window.addEventListener("resize", place);
    const close = () => closeZoom();
    const forget = menuOpened(close);
    const onDown = (ev: PointerEvent) => {
      const target = ev.target as Node | null;
      if (target && (popup?.contains(target) || zoomButton?.contains(target))) return;
      close();
    };
    document.addEventListener("pointerdown", onDown, true);
    return () => {
      forget();
      window.removeEventListener("resize", place);
      document.removeEventListener("pointerdown", onDown, true);
    };
  });

  // Fitting the right side: measure the uncut widths with a hidden copy (ruler).
  let row = $state<HTMLElement>();
  let ruler = $state<HTMLElement>();
  let fit = $state<StatusRightShown>({ inputs: true, output: true, loading: true, buffer: true });

  function measure(): void {
    if (!row || !ruler) return;
    const style = getComputedStyle(row);
    const gap = parseFloat(style.columnGap) || 0;
    if (open) place();
    if (loadingOpen) placeLoading();
    const available = row.clientWidth - (parseFloat(style.paddingLeft) || 0) - (parseFloat(style.paddingRight) || 0);
    const width = (part: string) => ruler!.querySelector<HTMLElement>(`[data-part="${part}"]`)?.offsetWidth;
    fit = statusFit({
      available,
      gap,
      left: width("left") ?? 0,
      right: { inputs: width("inputs"), output: width("output"), loading: loadingShown ? width("loading") : undefined, buffer: width("buffer") },
      // 「窓」 is never removed either, like the scale.
      scale: (width("scale") ?? 0) + (windows.length > 0 ? (width("windows") ?? 0) + gap : 0),
    });
  }

  onMount(() => {
    const observer = new ResizeObserver(() => measure());
    if (row) observer.observe(row);
    if (ruler) observer.observe(ruler);
    return () => observer.disconnect();
  });
  $effect(() => {
    void [badge, message, exporting, packShown, packAsk, outputName, keyboardName, actual, requested, scale, windows.length, loadingShown, busy];
    measure();
  });
</script>

{#snippet left()}
  {#if exporting && !exportAside}
    <span class="exporting" data-test="export-run">
      <span class="accent">{t("export.running")}</span>
      <span class="bar"><span class="fill" style:transform="scaleX({exporting.percent / 100})"></span></span>
      <span class="percent m-num m-hi"><span class="size">{t("export.runningPercent", { percent: 99 })}</span><span class="in" data-test="export-percent"
          >{t("export.runningPercent", { percent: exporting.percent })}</span
        ></span>
      <span class="m-lbl message" data-test="export-rest">
        {#each exporting.rest as part, i (i)}{#if part.hole === "left" || part.hole === "length"}<span class="m-num">{part.text}</span
            >{:else}{part.text}{/if}{/each}
      </span>
      <button class="m-btn stop" data-test="export-cancel" onclick={() => send({ type: "cancelExport" })}>{t("button.cancel")}</button>
    </span>
  {:else if packShown !== null}
    <span class="exporting" data-test="pack-status">
      <span class="accent">{t("pack.fetching")}</span>
      <span class="bar pack-bar"><span class="fill" style:transform="scaleX({packShown / 100})"></span></span>
      <span class="percent m-num m-hi"><span class="size">{t("pack.fetchingPercent", { percent: 99 })}</span><span class="in" data-test="pack-percent"
          >{t("pack.fetchingPercent", { percent: packShown })}</span
        ></span>
      <button class="m-btn stop" data-test="pack-status-stop" onclick={() => send({ type: "stopPackFetch" })}>{t("button.cancel")}</button>
    </span>
  {:else if packAsk}
    <span class="exporting" data-test="pack-status-ask">
      <span class="accent">{t("pack.ask", { mb: packMb(app.sounds.packBytes) })}</span>
      <button class="m-btn stop" data-test="pack-status-fetch" onclick={() => send({ type: "fetchPack" })}>{t("button.fetchPack")}</button>
      <button class="m-btn stop" data-test="pack-status-later" onclick={() => send({ type: "packLater" })}>{t("button.packLater")}</button>
    </span>
  {:else}
    <span class:rec={badge.rec} class:accent={badge.accent} data-test="status-badge">{badge.text}</span>
  {/if}
  {#if message && (!exporting || exportAside)}
    <span class="m-lbl message" data-cut-whole={message.whole}>
      {#each message.parts as part, i (i)}
        {#if part.hole !== null}
          <span class:m-num={!NAME_HOLES.has(part.hole)} class:m-hi={message.strong.includes(part.hole)}>{part.text}</span>
        {:else if message.term}
          {#each termParts(part.text, message.term) as piece, j (j)}{#if piece.term}<span use:term={message.term}
                >{piece.text}</span
              >{:else}{piece.text}{/if}{/each}
        {:else}{part.text}{/if}
      {/each}
    </span>
    {#if message.button}
      {@const command = message.button.command}
      <button class="m-plain m-hi link" onclick={() => send(command)}>{message.button.label}</button>
    {/if}
    {#if message.also}
      {@const command = message.also.command}
      <button class="m-plain m-hi link" onclick={() => send(command)}>{message.also.label}</button>
    {/if}
  {/if}
  {#if exporting && exportAside}
    <span class="m-lbl export-aside" data-test="export-aside"
      >{#each textParts("status.exportShort", { percent: exporting.percent }) as part, i (i)}{#if part.hole !== null}<span class="m-num">{part.text}</span
        >{:else}{part.text}{/if}{/each}</span
    >
  {/if}
{/snippet}

{#snippet output()}{outputName ? t("status.output", { output: outputName }) : t("status.outputNone")}{/snippet}
{#snippet inputs()}{keyboardName ? t("status.inputs", { inputs: keyboardName }) : t("status.inputsNone")}{/snippet}
{#snippet buffer()}
  {#if actual !== requested}
    {#each textParts("status.bufferMismatch", { actual: actual!, requested }) as part, i (i)}
      {#if part.hole !== null}<span class="m-num" class:m-hi={part.hole === "actual"}>{part.text}</span>{:else}{part.text}{/if}
    {/each}
  {:else}
    {#each textParts("status.buffer", { actual: actual! }) as part, i (i)}
      {#if part.hole !== null}<span class="m-num">{part.text}</span>{:else}{part.text}{/if}
    {/each}
  {/if}
{/snippet}
{#snippet loadingLabel()}<span>{busy ? t("loading.button") : t("loading.startupButton", { count: app.plugins.startupCommands.length })}</span>▾{/snippet}
{#snippet windowsLabel()}<WindowMark /><span class="m-num">{t("windows.button", { count: windows.length })}</span>▾{/snippet}
{#snippet zoom()}<span class="m-num rate">{t("status.scale", { scale })}</span>▾{/snippet}

<div class="status-line">
  {#if open}
    <div class="popup" style:right="{anchor.right}px" style:bottom="{anchor.bottom}px" use:toBody bind:this={popup}>
      <ZoomMenu {scale} {unfit} {platform} onpick={pick} />
    </div>
  {/if}
  {#if loadingOpen}
    <div class="popup windows" style:right="{loadingAnchor.right}px" style:bottom="{loadingAnchor.bottom}px" use:toBody bind:this={loadingPopup}>
      <LoadingMenu plugins={app.plugins} {loading} placeOf={slotName} />
    </div>
  {/if}
  {#if windowsOpen}
    <div class="popup windows" style:right="{windowsAnchor.right}px" style:bottom="{windowsAnchor.bottom}px" use:toBody bind:this={windowsPopup}>
      <WindowsMenu list={windows} placeOf={windowPlace} onpick={pickWindow} />
    </div>
  {/if}
  <footer class="status" bind:this={row}>
    {@render left()}
    <span class="m-spacer"></span>
    {#if fit.output}<span class="m-lbl" data-test="status-output">{@render output()}</span>{/if}
    {#if fit.inputs}<span class="m-lbl" data-test="status-inputs">{@render inputs()}</span>{/if}
    {#if loadingShown && fit.loading}
      <button
        class="m-plain zoom"
        class:open={loadingOpen}
        class:busy
        aria-label={t("loading.heading")}
        aria-haspopup="dialog"
        aria-expanded={loadingOpen}
        data-test="status-loading"
        bind:this={loadingButton}
        onclick={() => (loadingOpen = !loadingOpen)}>{@render loadingLabel()}</button
      >
    {/if}
    {#if windows.length > 0}
      <button
        class="m-plain zoom"
        class:open={windowsOpen}
        aria-label={t("windows.heading")}
        aria-haspopup="menu"
        aria-expanded={windowsOpen}
        data-test="status-windows"
        bind:this={windowsButton}
        onclick={() => (windowsOpen = !windowsOpen)}>{@render windowsLabel()}</button
      >
    {/if}
    {#if actual !== null && fit.buffer}
      <span class="m-lbl" data-test="status-buffer" use:term={"バッファ"}>{@render buffer()}</span>
    {/if}
    <button
      class="m-plain zoom"
      class:open
      aria-label={t("zoom.heading")}
      aria-haspopup="menu"
      aria-expanded={open}
      data-test="status-scale"
      bind:this={zoomButton}
      onclick={() => (open = !open)}>{@render zoom()}</button
    >
  </footer>
  <div class="ruler" aria-hidden="true" bind:this={ruler}>
    <span class="group" data-part="left">{@render left()}</span>
    <span class="m-lbl" data-part="output">{@render output()}</span>
    <span class="m-lbl" data-part="inputs">{@render inputs()}</span>
    {#if loadingShown}<span class="zoom wide" data-part="loading">{@render loadingLabel()}</span>{/if}
    {#if actual !== null}<span class="m-lbl" data-part="buffer">{@render buffer()}</span>{/if}
    <span class="zoom wide" data-part="windows">{@render windowsLabel()}</span>
    <span class="zoom wide" data-part="scale">{@render zoom()}</span>
  </div>
</div>

<style>
  .status-line {
    position: relative;
    flex-shrink: 0;
  }
  /* Stacking: above dialogs (30), below term tips (1000). */
  .popup {
    position: fixed;
    z-index: 40;
    margin-right: var(--space-3);
  }
  .popup.windows {
    margin-right: 0;
  }
  .status {
    height: var(--size-status);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-4);
    padding: 0 var(--space-3);
    background: var(--color-gray-0);
    border-top: var(--line-hair) solid var(--color-line-thin);
    white-space: nowrap;
    overflow: hidden;
  }
  .message {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .rec {
    color: var(--color-rec);
  }
  .accent {
    color: var(--color-accent-ink);
  }
  .link {
    flex-shrink: 0;
    text-decoration: underline;
  }
  .status > :not(.message):not(.m-spacer):not(.exporting) {
    flex-shrink: 0;
  }

  /* Export progress (spec 2, mock F7-Exporting): 「書き出しています」 (accent), a 160 bar (background gray.4, accent), %, text, 「やめる」. */
  .exporting {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    min-width: 0;
    overflow: hidden;
  }
  .exporting > :not(.message) {
    flex-shrink: 0;
  }
  .bar {
    width: var(--part-exporting-bar);
    height: var(--mock-exporting-bar);
    background: var(--color-gray-4);
  }
  .bar.pack-bar {
    width: var(--part-packband-bar);
  }
  .fill {
    display: block;
    height: 100%;
    background: var(--color-accent-ink);
    transform-origin: left;
  }
  /* The % text is out of flow (the row is not laid out again when the text width changes; same as 22-22). The width is set by a hidden 「99 %」. */
  .percent {
    position: relative;
    display: inline-block;
  }
  .percent .size {
    visibility: hidden;
  }
  .percent .in {
    position: absolute;
    right: 0;
    top: 0;
  }
  .stop {
    height: var(--mock-exporting-stop);
  }

  /* Scale: normal (no background, border or padding; mock Main) / hover (text gray.10) / open (background gray.4, border gray.8; mock F-Zoom). */
  .zoom {
    height: 100%;
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    white-space: nowrap;
  }
  .rate {
    color: var(--color-gray-10);
  }
  button.zoom.busy {
    color: var(--color-gray-10);
  }
  button.zoom:hover {
    color: var(--color-gray-10);
  }
  button.zoom.open {
    padding: 0 var(--part-button-pad-x);
    background: var(--color-gray-4);
    border: var(--line-hair) solid var(--color-gray-8);
    color: var(--color-gray-10);
  }

  /* In the copy, measure with the open width (with padding and border). */
  .ruler .wide {
    padding: 0 var(--part-button-pad-x);
    border: var(--line-hair) solid transparent;
  }
  .ruler {
    position: absolute;
    left: 0;
    top: 0;
    display: flex;
    gap: var(--space-4);
    width: max-content;
    height: var(--size-status);
    visibility: hidden;
    pointer-events: none;
    white-space: nowrap;
  }
  .ruler > *,
  .group {
    display: inline-flex;
    align-items: center;
    flex-shrink: 0;
  }
  .group {
    gap: var(--space-4);
  }
</style>
