<!-- The input meter (the input meter row of the table in spec 3; mock F-Connect1, 2, 3, F-Empty, F-MeterLongName, Opt-Meter 1-B).
     The 「固定」 switch is right of the velocity reading. It is never removed at any width, and shows even with no keyboard.
     When there is a vocal track with ●, or a selected vocal track, it takes the split form (spec 2 "Input meter band (split left and right)", spec 3 31-C,
     mocks F7-VocalTrack, R12-Meters): the keyboard meter on the left (pedals and such hidden), the mic meter on the right. When narrow, hide 「弾くと鳴る先」,
     then the 「モニター」 text, then the keyboard picture, and cut the keyboard name at 88 with 「…」 (spec 3 94-16, 37-A). 「固定」 and the held notes stay.
     The mic meter bar is inside the inputMeter slot (no new slot or context). The scale is −60 to −12 on the left half and −12 to 0 on the right half, background meter.ground.mic;
     the white vertical line is the 1-second peak (the same number as the dB text; spec 3 94-17, 38-B). The current dB text is an out-of-flow box under the same canvas (cover).
     While the sound pack hint is shown (spec 3 43-B, 44-A), only the input and the held notes on the left; the right is pack/PackBand.svelte. -->
<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { clockOffsetUs, keyIsDown, type TrackView } from "../../bridge";
  import { menuOpened } from "../../parts/menu/openMenu";
  import ArpWindow from "./ArpWindow.svelte";
  import KnobTies from "./KnobTies.svelte";
  import { arpBusy, arpTarget, arpToggle } from "./arpTarget";
  import type { Scale } from "../../design/tokens";
  import { keyboardLayout } from "../../gl/keyboard";
  import { glRegion, glSlot } from "../../gl/slot";
  import { term, tip, tipOf } from "../../parts/tipState.svelte";
  import { current, onEvent, post, send } from "../../state/app.svelte";
  import { OCTAVE_HIGHEST, OCTAVE_LOWEST, octaveNote, switchTypedKeys } from "./typed.svelte";
  import { keyboardName } from "../../model/keyboardName";
  import { findTerm, STATUS_JOIN, t } from "../../text";
  import { dbNumber, PeakHold, textParts } from "../../model/format";
  import { CLIP_HOLD_MS } from "../../gl/dims";
  import { noteName, pad3, signed4, SUSTAIN_ON } from "../../model/meterFormat";
  import { metrics } from "../../state/metrics.svelte";
  import { charCount, meterFit, nameWidthPx, sameMeterFit, sentences, type MeterFit, type NameWidth } from "./meterFit";
  import NumberField from "../../parts/NumberField.svelte";
  import { packBand } from "../../model/pack";
  import { PackBand } from "../pack";
  import MicTuner from "./MicTuner.svelte";
  import MonitorFxButton from "./MonitorFxButton.svelte";
  import { keysDrums, keysLabel } from "../../model/drums";
  import { soundRefName, soundViewName, standInTip } from "../../model/sounds";
  import { readVelocity, type Read } from "../../model/valueClamp";
  import Overflow from "../../parts/Overflow.svelte";
  import { keyNames, type ListEntry } from "../../parts/menu/list";
  import { platformOf } from "../../commands/chords";
  import { chordText, shortcutMap } from "../../commands/shortcuts";

  const FIRST_NOTE = 36;
  const LAST_NOTE = 84;
  const WHITE_KEYS = keyboardLayout(FIRST_NOTE, LAST_NOTE).whiteCount;
  const TRACK = "\u0001";
  const INSTRUMENT = "\u0002";
  const TRACK_LABEL = "\u0003";

  const app = $derived(current.state);
  /** If the play target is drums, the held notes are shown as drum piece names (spec 3 "Drum instruments"). */
  const drums = $derived(app ? keysDrums(app) : false);
  const slim = $derived(app?.workspace.layout.meter === "slim");
  const scale = $derived((app?.workspace.scale ?? 100) as Scale);
  // With 2 or more keyboards, the name is the one played last, followed by the number of others (spec 3).
  // While the input itself is stopped, show it the same as when the keyboard is unplugged.
  const keyboard = $derived(
    app?.keyboards.inputStopped ? null : (app?.keyboards.list.find((k) => k.id === app.keyboards.active) ?? null),
  );
  const name = $derived(keyboard ? keyboardName(keyboard) : t("meter.noKeyboard"));
  const others = $derived(keyboard ? app!.keyboards.list.length - 1 : 0);
  const more = $derived(others > 0 ? t("meter.otherKeyboards", { count: others }) : "");
  const allNames = $derived(app?.keyboards.list.map(keyboardName).join(STATUS_JOIN) ?? "");
  // 「キーで弾く」: the switch right of the name, and the octave of the A key while it is on.
  const typedOn = $derived(app?.keyboards.typedKeys ?? false);
  function toggleTyped(): void {
    switchTypedKeys(!typedOn, { send, post, clockOffsetUs });
  }
  // The arpeggio of the track the keyboards play. Not for a vocal track; nothing can be changed while counting in or recording.
  const arpTrack = $derived(app ? arpTarget(app) : null);
  const arpUsable = $derived(app ? arpToggle(app) !== null : false);
  function toggleArp(): void {
    const command = app ? arpToggle(app) : null;
    if (command) send(command);
  }
  // The ▾ window: only the screen holds "open" (as the metronome window). Esc and a press outside close it.
  // Opened from the overflow part's row, it opens under the overflow button, right edges lined up.
  let arpOpen = $state(false);
  let arpFromOverflow = $state(false);
  let arpStub = $state<HTMLButtonElement>();
  let arpPopup = $state<HTMLElement>();
  let arpAnchor = $state<{ left: number | null; right: number | null; top: number }>({ left: 0, right: null, top: 0 });
  /** The overflow button of the row (the overflow part draws it). */
  const overflowButton = () => row?.querySelector<HTMLElement>('[data-test="meter-overflow"]') ?? null;
  function closeArp(): void {
    const hadFocus = arpPopup?.contains(document.activeElement) ?? false;
    arpOpen = false;
    if (hadFocus) (arpFromOverflow ? overflowButton() : arpStub)?.focus();
  }
  function toggleArpWindow(): void {
    if (!arpTrack) return;
    arpFromOverflow = false;
    arpOpen = !arpOpen;
  }
  function openArpFromOverflow(): void {
    if (!arpTrack) return;
    arpFromOverflow = true;
    arpOpen = true;
  }
  function toBody(node: HTMLElement): { destroy(): void } {
    document.body.append(node);
    return { destroy: () => node.remove() };
  }
  $effect(() => {
    const placed = arpFromOverflow ? fit.inOverflow.has("arp") : fit.arp;
    if (arpOpen && (arpTrack === null || !placed || split || pack)) closeArp();
  });
  $effect(() => {
    if (!arpOpen) return;
    const place = () => {
      const under = arpFromOverflow ? overflowButton() : arpStub;
      const r = under?.getBoundingClientRect();
      if (!r) return;
      arpAnchor = arpFromOverflow ? { left: null, right: window.innerWidth - r.right, top: r.bottom } : { left: r.left, right: null, top: r.bottom };
    };
    place();
    window.addEventListener("resize", place);
    const forget = menuOpened(closeArp);
    const onDown = (ev: PointerEvent) => {
      const target = ev.target as Node | null;
      const opener = arpFromOverflow ? overflowButton() : arpStub;
      if (target && (arpPopup?.contains(target) || opener?.contains(target))) return;
      closeArp();
    };
    document.addEventListener("pointerdown", onDown, true);
    return () => {
      forget();
      window.removeEventListener("resize", place);
      document.removeEventListener("pointerdown", onDown, true);
    };
  });
  const right = $derived.by(() => {
    if (!app) return null;
    if (app.keyboards.inputStopped) return { kind: "inputStopped" as const };
    if (!keyboard) {
      if (app.keyboards.lost !== null) return { kind: "lost" as const };
      return { kind: "missing" as const };
    }
    if (app.outputs.chosen === null) return { kind: "noOutput" as const };
    // While trying a sound (spec 3): the target is the instrument chosen in the shelf. Never hidden at any step of the hiding order.
    const picked = app.shelf.selectedSound;
    if (picked !== null && !app.transport.recording) return { kind: "audition" as const, name: soundRefName(picked, app.library, app.shelf.samplers, app.audio.midiOuts) };
    // During the count-in and recording: the track being recorded and the take being recorded now (mock F-Connect4, F-ArrangeRec).
    const rec = app.transport.recording;
    const recTrack = rec && app.song.tracks.find((x) => x.id === rec.track);
    if (rec && recTrack) return { kind: "target" as const, track: recTrack, take: rec.take };
    // The play target is where the keyboard goes (while a vocal track is selected, the last selected keyboard track).
    const track = app.song.tracks.find((x) => x.id === app.song.keysTarget);
    return track ? { kind: "target" as const, track, take: null } : { kind: "none" as const };
  });

  // ---- The split form (31-C) ----

  /** The vocal track for the mic meter: the selected track if it is a vocal track, otherwise the first vocal track with ●. */
  const vocal = $derived.by((): { track: TrackView; input: "mono1" | "mono2" | "stereo12"; monitor: boolean } | null => {
    if (!app) return null;
    const of = (x: TrackView | undefined) => (x && x.kind.kind === "vocal" ? { track: x, input: x.kind.input, monitor: x.kind.monitor } : null);
    return of(app.song.tracks.find((x) => x.id === app.song.playTarget)) ?? of(app.song.tracks.find((x) => x.kind.kind === "vocal" && x.kind.armed));
  });
  /** While the sound pack hint (44-A) is shown, only the input and the held notes (this wins over the split form). */
  const pack = $derived(app ? packBand(app) : null);
  const split = $derived(vocal !== null && pack === null);

  /** The current dB: the largest value in the last second (same as the master dB; the text does not change every frame). rec for 2 seconds after reaching 0 dB. */
  let micHold = new PeakHold(1000);
  let micPeak = $state(0);
  let micClipUntil = 0;
  let micClipped = $state(false);
  let micTrack: number | null = null;
  $effect(() => {
    const tel = current.telemetry;
    const id = vocal?.track.id ?? null;
    untrack(() => {
      if (id !== micTrack) {
        micTrack = id;
        micHold = new PeakHold(1000);
        micPeak = 0;
        micClipUntil = 0;
      }
      if (!tel || id === null) return;
      const mic = tel.mics.find((m) => m.track === id);
      const now = performance.now();
      if (mic) {
        micHold.push(Math.max(mic.peak[0], mic.peak[1]), now);
        if (mic.clipped) micClipUntil = now + CLIP_HOLD_MS;
      }
      micPeak = micHold.max(now);
      micClipped = now < micClipUntil;
    });
  });
  $effect(() => {
    if (!split) return;
    const timer = setInterval(() => {
      const now = performance.now();
      micPeak = micHold.max(now);
      micClipped = now < micClipUntil;
    }, 250);
    return () => clearInterval(timer);
  });
  /** dB as a whole number (「−32 dB」 in mock F7-VocalTrack). −∞ below −60. */
  const micDb = $derived(micPeak > 0 ? Math.round(20 * Math.log10(micPeak)) : -Infinity);
  const micText = $derived(micDb < -60 ? t("common.dbSilent") : t("common.db", { value: dbNumber(micDb).replace(/\.0$/, "") }));

  /** fxOut: 「効果 ▾」 is in the overflow part at the right end of the whole row. */
  let splitFit = $state({ target: true, monitor: true, keys: true, tuner: true, tunerReading: true, fx: true, fxOut: false });
  let fxPart = $state<MonitorFxButton>();
  const tunerOn = $derived(app?.workspace.tuner ?? false);

  // The held keys come from the telemetry; key on/off is applied without waiting for it.
  let held = $state<number[]>([]);
  let velocity = $state(0);
  $effect(() => {
    const tel = current.telemetry;
    if (!tel) return;
    const notes: number[] = [];
    for (let n = 0; n < 128; n++) if (keyIsDown(tel, n)) notes.push(n);
    // Telemetry comes at 60 Hz. Do not write if the keys are the same (each write makes a new $state array).
    const was = untrack(() => held);
    if (notes.length !== was.length || notes.some((n, i) => n !== was[i])) held = notes;
    velocity = tel.lastVelocity;
  });
  onMount(() =>
    onEvent((e) => {
      if (e.type !== "note") return;
      if (e.on && e.velocity > 0) {
        if (!held.includes(e.note)) held = [...held, e.note];
        velocity = e.velocity;
      } else {
        held = held.filter((n) => n !== e.note);
      }
    }),
  );

  // Fixed velocity. While on, the reading is the fixed value and can be typed when clicked (1 to 127; out of range goes to the nearer end and is told in the status line).
  const fixed = $derived(app?.keyboards.velocityFixed ?? { on: false, value: 100 });
  function toggleFixed(): void {
    send({ type: "setVelocityFixed", on: !fixed.on, value: fixed.value });
  }
  function commitFixed(r: Read<number>): void {
    send({ type: "setVelocityFixed", on: true, value: r.value });
    if (r.clamp) send({ type: "clampValue", ...r.clamp });
  }
  function rejectFixed(): void {
    send({ type: "rejectValue", field: "velocity", kept: String(fixed.value), range: null });
  }
  const stepFixed = (r: Read<number>, delta: number) => String(Math.min(127, Math.max(1, r.value + delta)));

  const sustain = $derived(current.telemetry?.sustain ?? 0);
  const bend = $derived(current.telemetry?.pitchBend ?? 0);
  const modulation = $derived(current.telemetry?.modulation ?? 0);
  const live = $derived(held.length > 0);

  /**
   * The live readings keep a room of their own whatever they show, in characters of their mono font: playing never moves
   * the parts beside them, and the hidden copy measures the room, not the text of the moment, so what the row folds stays
   * while playing (docs/architecture.md 10). The held notes have the room of three keys at their widest (the mocks hold three,
   * 「C4 E4 G4」); more are cut with 「…」. A glyph is a hair wider than 1ch (7.203 px against 7.2 at 12 px), so a room is a
   * tenth of a character more than its characters, or its widest text would be cut too.
   */
  function room(...samples: string[]): { text: string; width: string } {
    const text = samples.reduce((a, b) => (charCount(b) > charCount(a) ? b : a));
    return { text, width: `${charCount(text) + 0.1}ch` };
  }
  const heldRoom = $derived(room(t("meter.heldNone"), keysLabel([61, 63, 66], false)));
  const velocityRoom = room(String(127));
  const sustainRoom = $derived(slim ? room(t("meter.on"), t("meter.off")) : room(`${t("meter.on")} ${pad3(127)}`, `${t("meter.off")} ${pad3(127)}`));
  const bendRoom = room(signed4(-8192), signed4(8191));
  const modulationRoom = room(pad3(127));
  const octaveRoom = room(noteName((OCTAVE_LOWEST + 1) * 12), noteName((OCTAVE_HIGHEST + 1) * 12));

  /**
   * A reading that changes with a key goes under the region's canvas, which the key draws in the same frame, so WebKit
   * repaints the keys and the readings as one rectangle. Apart, the keys' canvas, shorter than the readings, cuts each reading
   * into three, and the first key down, which colours every reading, makes more than 10 (docs/architecture.md 7). Not in the
   * hidden copy: its boxes would stretch the canvas.
   */
  function underKeys(node: HTMLElement, measuring: boolean): { destroy(): void } | undefined {
    if (measuring) return undefined;
    const slot = glSlot(node, { kind: "cover" });
    return { destroy: slot.destroy };
  }

  /**
   * Splits the target value into the track part and the instrument part (the instrument name and the 「 ・ 」 around it).
   * When slim, the instrument name is not shown (「弾くと鳴る先 1 ピアノ」 in mock F-History).
   */
  function targetPieces(trackName: string): { text: string; instrument: boolean }[] {
    const track = t("track.label", { number: TRACK, name: trackName });
    const filled = t("meter.playTargetWithInstrument", { track: TRACK_LABEL, instrument: INSTRUMENT });
    return filled
      .split(new RegExp(`(${TRACK_LABEL})`))
      .flatMap((p) =>
        p === TRACK_LABEL
          ? track.split(new RegExp(`(${TRACK})`)).map((text) => ({ text, instrument: false }))
          : [{ text: p, instrument: true }],
      )
      .filter((p) => p.text !== "");
  }

  /** The target while recording (the text is 「{track} ● テイク {take}」): track number, name, and 「● テイク {take}」 in rec. */
  function recordingPieces(trackName: string, take: number): { text: string; kind: "number" | "plain" | "rec" }[] {
    const [, ...rest] = textParts("meter.playTargetRecording", { track: TRACK_LABEL, take });
    const tail = rest.map((p) => p.text).join("");
    const lead = tail.length - tail.trimStart().length;
    const track = t("track.label", { number: TRACK, name: trackName })
      .split(new RegExp(`(${TRACK})`))
      .filter((x) => x !== "")
      .map((x) => ({ text: x, kind: x === TRACK ? ("number" as const) : ("plain" as const) }));
    return [...track, { text: tail.slice(0, lead), kind: "plain" }, { text: tail.slice(lead), kind: "rec" }];
  }

  /** The hint text at the right end. tone: the colors of the first sentence and the rest (mock F-Connect1 uses two colors for the no-keyboard hint). */
  const message = $derived.by(() => {
    if (right?.kind === "missing") return { parts: sentences(t("msg.keyboardMissing")), first: "strong", rest: "dim" };
    if (right?.kind === "lost")
      return { parts: sentences(t("msg.keyboardLost", { keyboard: app!.keyboards.lost! })), first: "strong", rest: "strong" };
    if (right?.kind === "inputStopped")
      return { parts: sentences(t("msg.keyboardInputStopped")), first: "strong", rest: "strong" };
    if (right?.kind === "noOutput") return { parts: sentences(t("msg.noOutputMeter")), first: "accent", rest: "accent" };
    return null;
  });

  // Fitting across: measure the uncut widths with a hidden copy (ruler).
  let row = $state<HTMLElement>();
  let ruler = $state<HTMLElement>();
  let fit = $state.raw<MeterFit>({
    nameWidth: "size.meter.name",
    pitchBend: true,
    modulation: true,
    narrowKeys: false,
    instrument: true,
    targetLabel: true,
    sustain: true,
    sentences: Infinity,
    typed: Infinity,
    arp: true,
    inOverflow: new Set(),
  });
  let nameNatural = $state(0);

  function measure(): void {
    if (!row || !ruler || pack) return;
    if (split) {
      measureSplit();
      return;
    }
    const style = getComputedStyle(row);
    const gap = parseFloat(style.columnGap) || 0;
    const available = row.clientWidth - (parseFloat(style.paddingLeft) || 0) - (parseFloat(style.paddingRight) || 0);
    const width = (part: string) => ruler!.querySelector<HTMLElement>(`[data-part="${part}"]`)?.offsetWidth ?? 0;
    const nameW = width("name");
    const bendW = keyboard ? width("bend") + gap : 0;
    const modW = keyboard ? width("mod") + gap : 0;
    const typedW = [width("typed") + gap, ...(typedOn ? [width("octave") + gap] : [])];
    const keyW = (n: string) => metrics.px(`mock.input-meter.key-${n}-w`);
    // The label and value are stacked, so the target width is the wider of the two.
    const labelW = width("target-label");
    const valueW = width("target-value");
    let instrumentW = 0;
    for (const el of ruler.querySelectorAll<HTMLElement>('[data-part="target-instrument"]')) instrumentW += el.offsetWidth;
    const trackW = valueW - instrumentW;
    nameNatural = nameW;
    const next = meterFit({
      meter: slim ? "slim" : "full",
      scale,
      nameChars: charCount(name + (more ? ` ${more}` : "")),
      available,
      rest: ruler.scrollWidth - nameW - bendW - modW,
      name: nameW,
      pitchBend: bendW,
      modulation: modW,
      narrowKeys: (keyW("full") - keyW("slim")) * WHITE_KEYS,
      instrument: Math.max(labelW, valueW) - Math.max(labelW, trackW),
      targetLabel: Math.max(0, labelW - trackW),
      sustain: keyboard ? width("sustain") + gap : 0,
      sentences: message ? message.parts.map((_, i) => width(`msg-${i}`)) : undefined,
      typed: typedW,
      arp: width("arp") + gap,
      overflow: metrics.px("part.songmenu.width") + gap,
    });
    if (!sameMeterFit(next, fit)) fit = next;
  }

  /**
   * Split form: whether the uncut widths fit in each half box. If not, hide 「弾くと鳴る先」, then the 「モニター」 text, then the keyboard picture
   * (keyboard name up to 88), in that order, and stop when both halves fit.
   * 「チューナー」 is fitted after that, only in the room the right half has left: while it is on, the 「モニター」 text gives it
   * its room first (it is the first thing the right half hides); where its reading still does not fit, only its switch shows.
   * 「効果 ▾」 is fitted as if it were not there and shown only in the room the 「チューナー」 has left (as 「アルペジオ」 in
   * the full form).
   */
  function measureSplit(): void {
    // Unrounded widths: offsetWidth and clientWidth round, and a half less than a pixel too wide cuts its target with 「…」.
    const width = (part: string) => ruler!.querySelector<HTMLElement>(`[data-part="${part}"]`)?.getBoundingClientRect().width ?? 0;
    const box = (part: string) => {
      const el = row!.querySelector<HTMLElement>(`:scope > [data-part="${part}"]`);
      if (!el) return 0;
      const style = getComputedStyle(el);
      return el.getBoundingClientRect().width - (parseFloat(style.borderLeftWidth) || 0) - (parseFloat(style.borderRightWidth) || 0);
    };
    const half = ruler!.querySelector<HTMLElement>('[data-part="left"]');
    const gap = half ? parseFloat(getComputedStyle(half).columnGap) || 0 : 0;
    const left = [width("left")];
    left.push(left[0]! - (width("target") > 0 ? width("target") + gap : 0));
    left.push(left[1]!);
    left.push(left[2]! - width("keys") - gap - Math.max(0, width("who") - metrics.px("part.meter.name.split-narrow")));
    const tuner = width("tuner") + gap;
    const monitor = width("monitor") + gap;
    const fxW = width("fx") > 0 ? width("fx") + gap : 0;
    const rest = width("right") - tuner - fxW;
    const right = [rest, rest, rest - monitor, rest - monitor];
    const boxL = box("left");
    const tunerSwitch = width("tuner-switch") + gap;
    const need = tunerOn ? tuner : tunerSwitch;
    const fitIn = (boxR: number) => {
      let stage = 0;
      while (stage < 3 && (left[stage]! > boxL || right[stage]! > boxR)) stage++;
      const room = boxR - right[stage]!;
      const giveWay = stage < 2 && room < need && room + monitor >= need;
      const whole = room >= need || giveWay;
      const tunerShown = whole || room >= tunerSwitch;
      const fxRoom = room + (giveWay ? monitor : 0) - (whole ? need : tunerShown ? tunerSwitch : 0);
      return {
        target: stage < 1,
        monitor: stage < 2 && !giveWay,
        keys: stage < 3,
        tuner: tunerShown,
        tunerReading: whole,
        fx: fxRoom >= fxW,
        fxOut: false,
      };
    };
    let next = fitIn(box("right"));
    // 「効果 ▾」 with no room goes into the overflow part, whose button takes its room from the right half.
    if (!next.fx && fxW > 0) {
      next = fitIn(box("right") - metrics.px("part.songmenu.width") - gap);
      next.fxOut = !next.fx;
    }
    if ((Object.keys(next) as (keyof typeof next)[]).some((k) => next[k] !== splitFit[k])) splitFit = next;
  }

  $effect(() => {
    const r = row;
    const u = ruler;
    if (!r || !u) return;
    const observer = new ResizeObserver(() => measure());
    observer.observe(r);
    observer.observe(u);
    return () => observer.disconnect();
  });
  $effect(() => {
    // Measure again when the state changes (so it follows the rules even where there is no ResizeObserver).
    void [slim, scale, name, more, keyboard, right, message, split, vocal, typedOn, tunerOn, app?.song.knobTies.length];
    measure();
  });

  const cssVar = (w: NameWidth) => `var(--${w.replaceAll(".", "-")})`;
  const truncated = $derived(nameNatural > 0 && nameNatural > nameWidthPx(fit.nameWidth, scale));
  // meterFit may have left sentences out before the CSS "…", so the tip gives the whole message, not the text shown.
  const messageTip = (el: HTMLElement): string | null =>
    message && el.scrollWidth > el.clientWidth ? message.parts.join("") : null;
  const nameTip = $derived(others > 0 ? allNames : truncated ? name : null);

  // ---- The overflow part at the right end of the row (spec 3 "Fitting in the smallest window", Input meter) ----

  const platform = platformOf(navigator);
  const typedKey = $derived.by(() => {
    const set = shortcutMap(app?.workspace.shortcuts ?? []).get("menu.typedKeys");
    return set !== undefined ? chordText(set, platform) : keyNames(platform).mod(t("key.playByKeys"));
  });
  const sustainText = $derived(`${sustain >= SUSTAIN_ON ? t("meter.on") : t("meter.off")}${slim ? "" : ` ${pad3(sustain)}`}`);
  /** The rows in row order. The readings are made again as their values change, at the rate the row shows them. */
  const overflowRows = $derived.by((): ListEntry[] => {
    if (!app || pack) return [];
    if (split) {
      if (!splitFit.fxOut || !vocal) return [];
      const monitor = vocal.monitor;
      return [
        {
          kind: "row",
          label: t("meter.monitorFxMenu"),
          usable: monitor,
          hint: monitor ? undefined : t("meter.monitorFxOff"),
          run: () => {
            const under = overflowButton();
            if (under) fxPart?.openUnder(under);
          },
        },
      ];
    }
    const out = fit.inOverflow;
    if (out.size === 0) return [];
    const rows: ListEntry[] = [];
    if (out.has("typed")) rows.push({ kind: "row", label: t("input.typedKeys"), key: typedKey, usable: true, checked: typedOn, run: toggleTyped });
    if (out.has("octave") && typedOn) rows.push({ kind: "reading", label: t("input.octave"), value: noteName(octaveNote()) });
    if (out.has("arp")) {
      rows.push({ kind: "row", label: t("input.arp"), usable: arpUsable, checked: arpTrack?.arp.on ?? false, run: toggleArp });
      rows.push({ kind: "row", label: t("input.arpMenu"), usable: arpTrack !== null, run: openArpFromOverflow });
    }
    if (keyboard) {
      if (out.has("sustain")) rows.push({ kind: "reading", label: t("meter.sustain"), value: sustainText });
      if (out.has("pitchBend")) rows.push({ kind: "reading", label: t("meter.pitchBend"), value: signed4(bend) });
      if (out.has("modulation")) rows.push({ kind: "reading", label: t("meter.modulation"), value: pad3(modulation) });
    }
    return rows;
  });
</script>

{#snippet who(measuring: boolean, fixedWidth: boolean)}
  <div
    class="who"
    data-part={fixedWidth ? null : "who"}
    style:width={!measuring && !slim && fixedWidth ? cssVar(fit.nameWidth) : null}
    style:max-width={!measuring && !fixedWidth && !splitFit.keys ? "var(--part-meter-name-split-narrow)" : null}
  >
    {#if !slim}<span class="label">{t("meter.input")}</span>{/if}
    <span
      class="who-name"
      data-part="name"
      style:max-width={!measuring && slim ? cssVar(fit.nameWidth) : null}
    >
      <span class="mark" class:on={keyboard !== null}></span>
      <span class="name-text" data-test="keyboard-name" use:tip={measuring ? null : nameTip}>{name}</span>
      {#if more}<span class="more" data-test="other-keyboards" use:tip={measuring ? null : nameTip}>{` ${more}`}</span>{/if}
    </span>
  </div>
{/snippet}

{#snippet heldItem()}
  <div class="item">
    {#if !slim}<span class="label">{t("meter.held")}</span>{/if}
    <span class="value" class:held={live} class:none={!live} data-test="held">
      {live ? keysLabel(held, drums) : t("meter.heldNone")}
    </span>
  </div>
{/snippet}

{#snippet reading(measuring: boolean)}
  {#if fixed.on}
    {#if measuring}
      <span class="value">{fixed.value}</span>
    {:else}
      <NumberField
        value={String(fixed.value)}
        parse={readVelocity}
        step={stepFixed}
        commit={commitFixed}
        reject={rejectFixed}
        label={t("meter.velocity")}
        chars={3}
        test="velocity-fixed-value"
        small={slim}
      />
    {/if}
  {:else if keyboard}
    <!-- In the full meter that is not split, the reading is in the box of the reading and its bar, which keeps its width. -->
    {@const own = slim || split}
    <span class="value" class:live class:room={own} style:width={own ? velocityRoom.width : null} use:underKeys={measuring}>{measuring ? velocityRoom.text : velocity}</span>
  {/if}
{/snippet}

{#snippet fixedToggle(measuring: boolean)}
  {#if measuring}
    <span class="fixed">{t("input.velocityFixed")}</span>
  {:else}
    <button class="fixed" class:on={fixed.on} aria-pressed={fixed.on} data-test="velocity-fixed" use:term={"ベロシティ固定"} onclick={toggleFixed}
      >{t("input.velocityFixed")}</button
    >
  {/if}
{/snippet}

{#snippet typedPart(measuring: boolean)}
  {#if measuring}
    <span class="switch" data-part="typed">{t("input.typedKeys")}</span>
  {:else if fit.typed > 0}
    <button class="switch" class:on={typedOn} aria-pressed={typedOn} data-test="typed-keys" onclick={toggleTyped}>{t("input.typedKeys")}</button>
  {/if}
  {#if typedOn && (measuring || fit.typed > 1)}
    <div class="item" data-part="octave">
      <span class="label">{t("input.octave")}</span>
      <span class="value live room" data-test="typed-octave" style:width={octaveRoom.width}>{measuring ? octaveRoom.text : noteName(octaveNote())}</span>
    </div>
  {/if}
{/snippet}

{#snippet arpPart(measuring: boolean)}
  {#if measuring}
    <span class="arp" data-part="arp"><span class="switch">{t("input.arp")}</span><span class="switch stub">▾</span></span>
  {:else if fit.arp}
    {@const on = arpTrack?.arp.on ?? false}
    <span class="arp">
      <button
        class="switch"
        class:on={arpTrack !== null && on}
        aria-pressed={arpTrack !== null ? on : undefined}
        aria-disabled={!arpUsable || undefined}
        data-test="arp"
        onclick={toggleArp}>{t("input.arp")}</button
      ><button
        class="switch stub"
        class:on={arpTrack !== null && on}
        class:open={arpOpen}
        aria-haspopup="dialog"
        aria-expanded={arpOpen}
        aria-label={t("input.arpMenu")}
        aria-disabled={arpTrack === null || undefined}
        data-test="arp-open"
        bind:this={arpStub}
        onclick={toggleArpWindow}>▾</button
      >
    </span>
  {/if}
{/snippet}

{#snippet body(measuring: boolean)}
  {@render who(measuring, true)}
  {@render typedPart(measuring)}
  {@render arpPart(measuring)}

  {#if measuring}
    <div class="keys"></div>
  {:else}
    <div
      class="keys"
      class:narrow={!slim && fit.narrowKeys}
      use:glSlot={{
        kind: "keyboard",
        size: slim ? "slim" : "full",
        narrow: !slim && fit.narrowKeys,
        firstNote: FIRST_NOTE,
        lastNote: LAST_NOTE,
        disabled: keyboard === null,
      }}
    ></div>
  {/if}

  {#if keyboard}
    <div class="item">
      {#if !slim}<span class="label">{t("meter.held")}</span>{/if}
      <span class="value room" class:held={live} class:none={!live} data-test="held" style:width={heldRoom.width} use:underKeys={measuring}>
        {measuring ? heldRoom.text : live ? keysLabel(held, drums) : t("meter.heldNone")}
      </span>
    </div>
  {/if}

  <div class="item velocity" data-test="velocity">
    <span class="label" use:term={"ベロシティ"}>{t("meter.velocity")}</span>
    {#if slim}
      {@render reading(measuring)}
      {@render fixedToggle(measuring)}
    {:else}
      <span class="velocity-row">
        <span class="velocity-main" class:wide={keyboard !== null}>
          {@render reading(measuring)}
          {#if keyboard}
            {#if measuring}
              <span class="velocity-bar"></span>
            {:else}
              <span class="velocity-bar" use:glSlot={{ kind: "velocity" }}></span>
            {/if}
          {/if}
        </span>
        {@render fixedToggle(measuring)}
      </span>
    {/if}
  </div>

  {#if keyboard}
    {#if measuring || fit.sustain}
      <div class="item" data-part="sustain">
        <span class="label" use:term={"サステイン"}>{t("meter.sustain")}</span>
        <span class="value room" class:live data-test="sustain" style:width={sustainRoom.width} use:underKeys={measuring}>
          {measuring ? sustainRoom.text : sustainText}
        </span>
      </div>
    {/if}

    {#if measuring || fit.pitchBend}
      <div class="item" data-part="bend" data-test="pitch-bend">
        <span class="label" use:term={"ピッチベンド"}>{t("meter.pitchBend")}</span>
        <span class="value room" class:live style:width={bendRoom.width} use:underKeys={measuring}>{measuring ? bendRoom.text : signed4(bend)}</span>
      </div>
    {/if}
    {#if measuring || fit.modulation}
      <div class="item" data-part="mod" data-test="modulation">
        <span class="label" use:term={"モジュレーション"}>{t("meter.modulation")}</span>
        <span class="value room" class:live style:width={modulationRoom.width} use:underKeys={measuring}>{measuring ? modulationRoom.text : pad3(modulation)}</span>
      </div>
    {/if}
  {/if}

  <div class="spacer"></div>

  {#if message}
    <span class="message" data-test="meter-right" data-part="msg" use:tipOf={measuring ? () => null : messageTip}>
      {#each message.parts as part, i (i)}
        {#if measuring || i < fit.sentences}<span class={i === 0 ? message.first : message.rest} data-part="msg-{i}">{part}</span>{/if}
      {/each}
    </span>
  {:else if right?.kind === "audition"}
    <div class="item target" data-test="meter-right" data-part="target">
      {#if measuring || fit.targetLabel}<span class="label" data-part="target-label">{t("meter.playTarget")}</span>{/if}
      <span class="target-value accent" data-part="target-value" data-test="meter-target"
        >{t("meter.auditionTarget", { instrument: right.name })}</span
      >
    </div>
  {:else if right?.kind === "none"}
    <div class="item target" data-test="meter-right" data-part="target">
      {#if measuring || fit.targetLabel}<span class="label" data-part="target-label">{t("meter.playTarget")}</span>{/if}
      <span class="target-value" data-part="target-value" data-test="meter-target">{t("meter.playTargetNone")}</span>
    </div>
  {:else if right?.kind === "target"}
    <div class="item target" data-test="meter-right" data-part="target">
      {#if measuring || fit.targetLabel}<span class="label" data-part="target-label">{t("meter.playTarget")}</span>{/if}
      <span class="target-value" data-part="target-value" data-test="meter-target">
        {#if right.take !== null}
          {#each recordingPieces(right.track.name, right.take) as piece, i (i)}
            {#if piece.kind === "number"}<span class="mono">{right.track.number}</span
              >{:else if piece.kind === "rec"}<span class="rec">{piece.text}</span>{:else}{piece.text}{/if}
          {/each}
        {:else}
        {#each targetPieces(right.track.name) as piece, i (i)}
          {#if piece.instrument}
            {#if !slim && (measuring || fit.instrument)}
              <span data-part="target-instrument"
                >{#each piece.text.split(new RegExp(`(${INSTRUMENT})`)) as bit, j (j)}{#if bit === INSTRUMENT}{@const standIn = right.track.standIn}{@const name = standIn
                      ? t("track.standIn")
                      : soundViewName(right.track.sound)}{#if standIn}<span class="stand-in" use:tip={standInTip(standIn, right.track.sound)}
                        >{name}</span
                      >{:else if findTerm(name)}<span use:term={name}>{name}</span>{:else}<span>{name}</span>{/if}{:else}{bit}{/if}{/each}</span
              >
            {/if}
          {:else if piece.text === TRACK}
            <span class="mono">{right.track.number}</span>
          {:else}{piece.text}{/if}
        {/each}
        {/if}
      </span>
    </div>
  {/if}
  <KnobTies {measuring} />
  {#if !measuring}<Overflow rows={overflowRows} test="meter-overflow" />{/if}
{/snippet}

{#snippet splitBody(measuring: boolean)}
  <div class="half" data-part="left" data-test="meter-keys-half">
    {@render who(measuring, false)}
    {#if measuring}
      <div class="keys narrow" class:slim-keys={slim} data-part="keys"></div>
    {:else if splitFit.keys}
      <div
        class="keys narrow"
        class:slim-keys={slim}
        use:glSlot={{
          kind: "keyboard",
          size: slim ? "slim" : "full",
          narrow: !slim,
          firstNote: FIRST_NOTE,
          lastNote: LAST_NOTE,
          disabled: keyboard === null,
        }}
      ></div>
    {/if}
    {#if keyboard}
      <div class="item">
        {#if !slim}<span class="label">{t("meter.held")}</span>{/if}
        <span class="value room" class:held={live} class:none={!live} data-test="held" style:width={heldRoom.width}>
          {measuring ? heldRoom.text : live ? keysLabel(held, drums) : t("meter.heldNone")}
        </span>
      </div>
    {/if}
    <div class="item velocity" data-test="velocity">
      <span class="label" use:term={"ベロシティ"}>{t("meter.velocity")}</span>
      {#if slim}
        {@render reading(measuring)}
        {@render fixedToggle(measuring)}
      {:else}
        <span class="velocity-row">
          {@render reading(measuring)}
          {@render fixedToggle(measuring)}
        </span>
      {/if}
    </div>
    <div class="spacer"></div>
    {#if message}
      {#if measuring || splitFit.target}
        <span class="message" data-test="meter-right" data-part="target">
          <span class={message.first}>{message.parts[0]}</span>
        </span>
      {/if}
    {:else if measuring || splitFit.target}
      <div class="item target" data-test="meter-right" data-part="target">
        {#if !slim}<span class="label">{t("meter.playTarget")}</span>{/if}
        <span class="target-value" class:accent={right?.kind === "audition"} data-test="meter-target">
          {#if right?.kind === "audition"}
            {t("meter.auditionTarget", { instrument: right.name })}
          {:else if right?.kind === "target"}
            {#each t("track.label", { number: TRACK, name: right.track.name }).split(new RegExp(`(${TRACK})`)) as piece, i (i)}{#if piece === TRACK}<span
                  class="mono">{right.track.number}</span
                >{:else}{piece}{/if}{/each}
          {:else}
            {t("meter.playTargetNone")}
          {/if}
        </span>
      </div>
    {/if}
  </div>
  <div class="half mic" data-part="right" data-test="meter-mic-half">
    <div class="item mic-who">
      <span class="label" data-test="mic-input">{t(`vocal.input.${vocal!.input}`)}</span>
      <span class="strong" data-test="mic-track"
        >{#each t("track.label", { number: TRACK, name: vocal!.track.name }).split(new RegExp(`(${TRACK})`)) as piece, i (i)}{#if piece === TRACK}<span
              class="mono">{vocal!.track.number}</span
            >{:else}{piece}{/if}{/each}</span
      >
    </div>
    <div class="mic-meter">
      {#if measuring}
        <div class="mic-bar"></div>
      {:else}
        <div class="mic-bar" data-test="mic-bar" use:glSlot={{ kind: "meter", source: { mic: vocal!.track.id }, gap: 0, mic: { peakDb: micDb } }}></div>
      {/if}
      {#if !slim}
        <div class="mic-scale">
          <span>{t("meter.micScaleLow")}</span><span>{t("meter.micScaleMid")}</span><span>{t("meter.micScaleTop")}</span>
        </div>
      {/if}
    </div>
    {#if measuring}
      <span class="value mic-db">{t("common.db", { value: t("meter.micScaleLow") })}</span>
    {:else}
      <!-- In frames where the text changes, the canvas is also drawn (the cover stamp). The box width is set by the text 「−60 dB」; the current value is an out-of-flow box. -->
      <span class="value mic-db" use:glSlot={{ kind: "cover", stamp: (micClipped ? 1000 : 0) + (Number.isFinite(micDb) ? micDb : -999) }}>
        <span class="hidden-width">{t("common.db", { value: t("meter.micScaleLow") })}</span>
        <span class="mic-db-in" class:rec={micClipped} data-test="mic-db" use:term={"dB"}>{micText}</span>
      </span>
    {/if}
    {#if measuring || splitFit.tuner}
      <MicTuner track={vocal!.track.id} {slim} {measuring} reading={splitFit.tunerReading} />
    {/if}
    <div class="spacer"></div>
    {#if measuring || splitFit.monitor}
      <span class="label" data-part="monitor" data-test="mic-monitor">{vocal!.monitor ? t("meter.monitorOn") : t("meter.monitorOff")}</span>
    {/if}
    {#if measuring}
      <MonitorFxButton track={vocal!.track} monitor={vocal!.monitor} measuring />
    {:else}
      <MonitorFxButton track={vocal!.track} monitor={vocal!.monitor} measuring={false} button={splitFit.fx} bind:this={fxPart} />
    {/if}
    <KnobTies {measuring} />
    {#if !measuring}<Overflow rows={overflowRows} test="meter-overflow" />{/if}
  </div>
{/snippet}

{#if app}
  <div
    class="meter"
    class:slim
    class:split
    class:pack={pack !== null}
    class:empty={keyboard === null}
    style:--white-keys={WHITE_KEYS}
    bind:this={row}
    use:glRegion={"inputMeter"}
  >
    {#if pack}
      <div class="pack-left">
        {@render who(false, false)}
        {#if keyboard}{@render heldItem()}{/if}
      </div>
      <PackBand band={pack} {slim} />
    {:else if split}
      {@render splitBody(false)}
      <div class="meter ruler split" class:slim aria-hidden="true" bind:this={ruler}>
        {@render splitBody(true)}
      </div>
    {:else}
      {@render body(false)}
      <div class="meter ruler" class:slim aria-hidden="true" bind:this={ruler}>
        {@render body(true)}
      </div>
    {/if}
  </div>
  {#if arpOpen && arpTrack}
    <div
      class="popup"
      style:left={arpAnchor.left === null ? null : `${arpAnchor.left}px`}
      style:right={arpAnchor.right === null ? null : `${arpAnchor.right}px`}
      style:top="{arpAnchor.top}px"
      use:toBody
      bind:this={arpPopup}
    >
      <ArpWindow track={arpTrack.id} arp={arpTrack.arp} busy={app ? arpBusy(app) : false} label={t("input.arpMenu")} />
    </div>
  {/if}
{/if}


<style>
  .meter {
    position: relative;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: var(--space-5);
    height: var(--size-meter-full);
    padding: 0 var(--space-3);
    background: var(--color-gray-0);
    border-bottom: var(--line-hair) solid var(--color-gray-6);
    color: var(--color-gray-9);
    font-family: var(--font-sans);
    font-size: var(--text-s-size);
    line-height: var(--text-s-line-height);
    font-weight: var(--text-s-weight-400);
    white-space: nowrap;
    overflow: hidden;
  }
  .meter.slim {
    gap: var(--space-4);
    height: var(--size-meter-slim);
  }
  /* The sound pack hint (mock F8-PackAsk): the input and held notes on the left. PackBand on the right. */
  .meter.pack {
    gap: 0;
    padding: 0;
  }
  .pack-left {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-3);
  }
  .ruler {
    position: absolute;
    left: 0;
    top: 0;
    width: max-content;
    padding: 0;
    border: 0;
    visibility: hidden;
    pointer-events: none;
    overflow: visible;
  }
  .who {
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
    min-width: 0;
  }
  .slim .who {
    flex-shrink: 1;
  }
  .label {
    color: var(--color-gray-8);
  }
  .who-name {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
    color: var(--color-gray-10);
    font-weight: var(--text-s-weight-500);
  }
  .name-text {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .mark {
    flex-shrink: 0;
    box-sizing: border-box;
    width: var(--part-endpoint-link);
    height: var(--part-endpoint-link);
    border: var(--line-hair) solid var(--color-gray-8);
  }
  .more {
    flex-shrink: 0;
    margin-left: calc(-1 * var(--space-2));
    white-space: pre;
  }
  .mark.on {
    background: var(--color-accent-ink);
    border: 0;
  }
  .keys {
    flex-shrink: 0;
    width: calc(var(--mock-input-meter-key-full-w) * var(--white-keys) + var(--line-hair));
    height: var(--mock-input-meter-keys-full-h);
  }
  .keys.narrow {
    width: calc(var(--mock-input-meter-key-slim-w) * var(--white-keys) + var(--line-hair));
  }
  .slim .keys {
    width: calc(var(--mock-input-meter-key-slim-w) * var(--white-keys) + var(--line-hair));
    height: var(--mock-input-meter-keys-slim-h);
  }
  .item {
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
  }
  .slim .item {
    flex-direction: row;
    align-items: baseline;
    gap: var(--space-1);
  }
  .value {
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--text-m-size);
    line-height: var(--text-m-line-height);
    font-weight: var(--text-m-weight-400);
    color: var(--color-gray-8);
  }
  .slim .value {
    font-size: var(--text-s-size);
    line-height: var(--text-s-line-height);
    font-weight: var(--text-s-weight-400);
  }
  .value.live {
    color: var(--color-gray-10);
  }
  .value.held {
    color: var(--color-accent-ink);
  }
  .value.none {
    color: var(--color-gray-7);
  }
  .value.room {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .velocity-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  /* Reading and bar (width 96 in mock F-Connect3). 「固定」 is to the right. */
  .velocity-main {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .velocity-main.wide {
    width: var(--mock-input-meter-velocity);
  }
  /* The 「固定」 switch (same shape and height as M, S, ●; accent when on; spec 2). */
  .fixed,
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
  .fixed:hover,
  .switch:hover {
    border-color: var(--color-gray-8);
    color: var(--color-gray-10);
  }
  .fixed:active,
  .switch:active {
    background: var(--color-gray-2);
    border-color: var(--color-gray-8);
  }
  /* Disabled (no keys track, or counting in and recording); one that is on stays lit (the rule below). */
  .switch[aria-disabled="true"],
  .switch[aria-disabled="true"]:hover,
  .switch[aria-disabled="true"]:active {
    border-color: var(--color-gray-5);
    background: var(--color-gray-4);
    color: var(--color-gray-7);
    cursor: default;
  }
  .fixed.on,
  .switch.on,
  .switch.on[aria-disabled="true"]:hover,
  .switch.on[aria-disabled="true"]:active {
    border-color: var(--color-accent-ink);
    background: var(--color-accent);
    color: var(--color-accent-fg);
  }
  /* 「アルペジオ」 and its ▾: one line between them, as the metronome and its ▾ in the transport. */
  .arp {
    display: flex;
    flex-shrink: 0;
  }
  .switch.stub {
    border-left: 0;
  }
  .switch.open {
    background: var(--color-gray-4);
    border-color: var(--color-gray-8);
    color: var(--color-gray-10);
  }
  .popup {
    position: fixed;
    z-index: 40;
  }
  /* The overflow part keeps its 28 at the right end; the target gives way first. */
  .meter :global([data-test="meter-overflow"]) {
    flex-shrink: 0;
  }
  .slim .velocity {
    align-items: center;
  }
  .velocity-bar {
    flex: 1;
    height: var(--mock-input-meter-velocity-bar);
  }
  .spacer {
    flex: 1;
    min-width: 0;
  }
  .ruler .spacer {
    flex: none;
    width: 0;
  }
  .message {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .strong {
    color: var(--color-gray-10);
  }
  .dim {
    color: var(--color-gray-8);
  }
  .accent {
    color: var(--color-accent-ink);
  }
  .target {
    align-items: flex-end;
    flex-shrink: 1;
    min-width: 0;
    overflow: hidden;
  }
  .target .label {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .target-value {
    color: var(--color-gray-10);
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .slim .target-value {
    color: var(--color-gray-8);
  }
  .target-value.accent {
    color: var(--color-accent-ink);
  }
  /* 「サイン波で代わり」 (spec 3 85: gray.8). */
  .stand-in {
    color: var(--color-gray-8);
  }
  .mono {
    font-family: var(--font-mono);
  }
  .rec {
    color: var(--color-rec);
  }
  /* The split form (mock F7-VocalTrack): half each, the right divided by a gray.6 line. The keyboard always has narrow keys (width 8). */
  .meter.split {
    gap: 0;
    padding: 0;
  }
  .half {
    flex: 1 1 0;
    min-width: 0;
    height: 100%;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-3);
    overflow: hidden;
  }
  /* In the split form the name field is up to 108. A name that does not fit is cut with 「…」 (spec 3). */
  .half .who {
    flex-shrink: 0;
    max-width: var(--size-meter-name);
  }
  .half.mic {
    border-left: var(--line-hair) solid var(--color-gray-6);
  }
  .ruler .half {
    flex: none;
    height: auto;
  }
  .keys.slim-keys {
    height: var(--mock-input-meter-keys-slim-h);
  }
  .strong {
    color: var(--color-gray-10);
  }
  .mic-who {
    flex-shrink: 0;
  }
  .mic-meter {
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    width: var(--part-meter-mic);
  }
  /* The two bars of the horizontal meter (left and right; mono has the same value). */
  .mic-bar {
    height: calc(var(--part-meter-horizontal) * 2);
  }
  /* −12 is the middle of the meter (38-B). */
  .mic-scale {
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    color: var(--color-gray-8);
    font-family: var(--font-mono);
  }
  .mic-scale > :last-child {
    text-align: right;
  }
  .mic-db {
    position: relative;
    flex-shrink: 0;
    color: var(--color-gray-10);
  }
  .hidden-width {
    visibility: hidden;
  }
  .mic-db-in {
    position: absolute;
    left: 0;
    top: 0;
  }
  .mic-db-in.rec {
    color: var(--color-rec);
  }
</style>

