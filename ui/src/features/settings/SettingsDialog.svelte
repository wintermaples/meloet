<!-- Sound settings (front: mock F-Settings; 「くわしい設定」: F7-SettingsAdv; spec 2 "Dialog", spec 3 33-A).
     Advanced settings are input, buffer, sample rate, recording format, latency alignment and plugin locations. Buffer and sample rate are the asked numbers,
     with the running number on the right. If they differ, 「頼んだ 128 ではなく、256 で動いています…」 below. 「音のしくみ」 and the 64–1024 row from F-SettingsAdv are not here.
     The ▾ lists are the same part as the context menu (ContextMenu). -->
<script lang="ts">
  import { RECORD_FORMATS, type EndpointView, type VocalInput } from "../../bridge";
  import { space, type Scale } from "../../design/tokens";
  import { keyboardLayout } from "../../gl/keyboard";
  import { glRegion, glSlot } from "../../gl/slot";
  import { movableDialog } from "../../parts/dialogMove";
  import { packMb } from "../../model/pack";
  import ScrollArea from "../../parts/ScrollArea.svelte";
  import { term } from "../../parts/tipState.svelte";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import Button from "../../parts/Button.svelte";
  import EndpointRow from "./EndpointRow.svelte";
  import UnusableEndpoints from "./UnusableEndpoints.svelte";
  import { endpointGroups, type EndpointLook } from "./endpoint";
  import { metrics } from "../../state/metrics.svelte";
  import { msText } from "../../model/format";
  import { tidy } from "../../model/valueClamp";
  import { openContextMenu, type MenuEntry } from "../../parts/menu/contextMenuState.svelte";
  import { PluginPlaces, StartupCommands } from "../plugins";
  import ValueField from "../../parts/ValueField.svelte";
  import { keyboardName } from "../../model/keyboardName";
  import { keyboardTroubleText } from "../../model/keyboardTrouble";

  const FIRST_NOTE = 36;
  const LAST_NOTE = 84;
  const WHITE_KEYS = keyboardLayout(FIRST_NOTE, LAST_NOTE).whiteCount;
  const CHANNELS: Record<number, VocalInput> = { 1: "mono1", 2: "stereo12" };

  const app = $derived(current.state);
  const settings = $derived(app?.workspace.settings ?? null);
  const advanced = $derived(settings?.advancedOpen ?? false);
  const scale = $derived((app?.workspace.scale ?? 100) as Scale);
  const meterGap = $derived(space["space.1"][scale === 100 ? 0 : 1]);

  const groups = $derived(endpointGroups(app?.outputs.list ?? []));
  const notUsed: EndpointLook = { name: t("settings.notUsed"), side: null, link: null };
  const inputGroups = $derived(endpointGroups(app?.inputs.list ?? [], "input"));
  const inputs = $derived([...inputGroups.usable, { id: "", look: notUsed }]);
  const dash = t("meter.playTargetNone");
  const packMbAll = $derived(packMb(app?.sounds.packBytes ?? 0));

  function testTone(): void {
    if (settings?.draftOutput) send({ type: "testTone", output: settings.draftOutput });
  }

  // ---- advanced settings ----

  /** 「入口 1 ・ 2（USB マイク）」. An input whose channel count is unknown shows only its name. */
  function inputName(input: EndpointView): string {
    const channels = input.channels === null ? undefined : CHANNELS[Math.min(input.channels, 2)];
    return channels ? t("settings.inputChoice", { channels: t(`vocal.inputShort.${channels}`), name: input.name }) : input.name;
  }
  const chosenInput = $derived(app?.inputs.list.find((i) => i.id === app.inputs.chosen) ?? null);
  const audio = $derived(app?.audio ?? null);
  /** The running buffer size and the length of one block (「動いている 256 ・ 5.3 ms」 in mock F7-SettingsAdv). */
  const running = $derived.by(() => {
    if (!audio?.running || audio.actualFrames === null) return null;
    const ms = audio.sampleRate ? msText((audio.actualFrames / audio.sampleRate) * 1000) : null;
    return ms === null ? t("settings.running", { value: audio.actualFrames }) : t("settings.runningLatency", { frames: audio.actualFrames, ms });
  });
  const bufferDiffers = $derived(!!audio?.running && audio.actualFrames !== null && audio.actualFrames !== audio.requestedFrames);
  const rateDiffers = $derived(!!audio?.running && audio.sampleRate !== null && audio.sampleRate !== audio.requestedSampleRate);
  const latencyText = $derived.by(() => {
    const l = audio?.latency;
    if (!l) return "";
    const ms = l.usedMs === null ? dash : msText(l.usedMs);
    if (l.used === "measured") return t("settings.latencyMeasured", { ms });
    if (l.used === "manual") return t("latency.ms", { ms });
    return t("settings.latencyReported", { ms });
  });

  /** The startup commands' box is unfolded (screen only). */
  let startupOpen = $state(false);

  /** 「手で決める…」: the number in the latency alignment row becomes an input box in place (spec 3 94-19; core keeps it within 0–500 ms). */
  let typingLatency = $state(false);
  /** Typed text to ms. Empty clears the hand-set number (null). Unreadable gives undefined. */
  function parseLatency(text: string): number | null | undefined {
    const s = tidy(text).replace(/\s+/g, "").replace(/ms$/i, "");
    if (s === "") return null;
    if (!/^(\d+(\.\d*)?|\.\d+)$/.test(s)) return undefined;
    return Number(s);
  }
  function submitLatency(text: string): void {
    typingLatency = false;
    const ms = parseLatency(text);
    if (ms !== undefined) send({ type: "settingsSetManualLatency", ms });
  }

  /** Pressing ▾ opens a list under it (the same form as the context menu). */
  function choose(e: MouseEvent, entries: MenuEntry[]): void {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    openContextMenu(r.left, r.bottom, entries);
  }
  function inputRows(): MenuEntry[] {
    const usable = inputGroups.usable.flatMap((u) => app!.inputs.list.filter((i) => i.id === u.id));
    return [
      ...usable.map(
        (i): MenuEntry => ({
          kind: "row",
          label: "settings.input",
          text: inputName(i),
          usable: true,
          checked: i.id === app!.inputs.chosen,
          run: () => send({ type: "settingsSelectInput", input: i.id }),
        }),
      ),
      { kind: "row", label: "settings.notUsed", usable: true, checked: app!.inputs.chosen === null, run: () => send({ type: "settingsSelectInput", input: null }) },
    ];
  }
  function bufferRows(): MenuEntry[] {
    return audio!.bufferChoices.map((frames) => ({
      kind: "row",
      label: "settings.buffer",
      text: String(frames),
      usable: true,
      checked: frames === audio!.requestedFrames,
      run: () => send({ type: "settingsSetBuffer", frames }),
    }));
  }
  function rateRows(): MenuEntry[] {
    return audio!.sampleRateChoices.map((hz) => ({
      kind: "row",
      label: "settings.rateHz",
      text: t("settings.rateHz", { rate: hz }),
      usable: true,
      checked: hz === audio!.requestedSampleRate,
      run: () => send({ type: "settingsSetSampleRate", hz }),
    }));
  }
  function formatRows(): MenuEntry[] {
    return RECORD_FORMATS.map((f) => ({
      kind: "row",
      label: "settings.bits",
      text: t("settings.bits", { bits: f.bits }),
      usable: true,
      checked: f.format === audio!.recordFormat,
      run: () => send({ type: "settingsSetRecordFormat", format: f.format }),
    }));
  }
  const bits = $derived(RECORD_FORMATS.find((f) => f.format === audio?.recordFormat)?.bits ?? 24);
  // 「MIDI クロックを送る」, a port of the PC's MIDI or none.
  function clockRows(): MenuEntry[] {
    const clock = audio!.midiClock;
    const ports: MenuEntry[] = audio!.midiOuts.map((p) => ({
      kind: "row",
      label: "settings.midiClockPort",
      text: p.name,
      usable: true,
      checked: clock?.port === p.id,
      run: () => send({ type: "setMidiClock", port: p.id }),
    }));
    return [{ kind: "row", label: "settings.midiClockOff", usable: true, checked: clock === null, run: () => send({ type: "setMidiClock", port: null }) }, ...ports];
  }
  const clockName = $derived.by(() => {
    const clock = audio?.midiClock;
    if (!clock) return t("settings.midiClockOff");
    return clock.connected ? clock.name : t("outside.missing", { name: clock.name });
  });
</script>

{#snippet dropdown(label: string, test: string, open: (e: MouseEvent) => void)}
  <button type="button" class="drop" aria-haspopup="menu" data-test={test} onclick={open}>{label}<span class="label">▾</span></button>
{/snippet}

{#snippet keyboardRows()}
  {#each app?.keyboards.list ?? [] as k (k.id)}
    <EndpointRow
      look={{ name: keyboardName(k), side: t("friendly.keyboard"), link: "connected" }}
      selected={k.id === app?.keyboards.active}
      disabled={false}
      still
      size="settings"
    />
  {/each}
{/snippet}

{#if app && settings}
  <div class="place">
    <div class="lead"></div>
    <div class="dialog" role="dialog" aria-label={advanced ? t("settings.advTitle") : t("settings.title")} data-test="settings-dialog" style:color-scheme={metrics.colorScheme} use:movableDialog>
      <div class="head" data-dialog-head>
        <span class="title">{advanced ? t("settings.advTitle") : t("settings.title")}</span>
        <span class="spacer"></span>
        <button type="button" class="close" data-test="settings-close" onclick={() => send({ type: "settingsCancel" })}>
          {t("settings.close")}<span class="mono">{t("key.esc")}</span>
        </button>
      </div>
      {#if advanced}
        <!-- Heading of the second page (where spec 2 "Row to the second page of a dialog" leads; mock F7-SettingsAdv). -->
        <div class="crumb">
          <button type="button" class="back" data-test="settings-advanced" onclick={() => send({ type: "settingsToggleAdvanced" })}>{t("settings.advBack")}</button>
          <span class="title">{t("settings.advanced")}</span>
        </div>
      {/if}

      <ScrollArea data-gl-scroll data-test="settings-body">
        <!-- The whole scrolling content is one slot (one canvas for the meters and the keyboard). The slot stays even when advanced settings has no slot. -->
        <div use:glRegion={"settings"}>
          {#if !advanced}
            <section>
              <span class="label">{t("settings.outputs")}</span>
              {#each groups.usable as output (output.id)}
                <EndpointRow
                  look={output.look}
                  selected={settings.draftOutput === output.id}
                  disabled={false}
                  size="settings"
                  onpick={() => send({ type: "settingsSelectOutput", output: output.id })}
                />
              {/each}
              <div class="line">
                <Button test="settings-test-tone" disabled={!settings.draftOutput} onclick={testTone}>
                  {t("endpoint.testTone")}
                </Button>
                <div class="level" use:glSlot={{ kind: "meter", source: "master", gap: meterGap }}></div>
              </div>
              <UnusableEndpoints
                rows={groups.unusable}
                heading={t("msg.unusableHeading")}
                size="settings"
                note={t("msg.unusableHeadingSettings")}
              />
            </section>

            <section>
              <span class="label">{t("settings.voiceInput")}</span>
              {#each inputs as input (input.id)}
                <EndpointRow
                  look={input.look}
                  selected={input.id === (app.inputs.chosen ?? "")}
                  disabled={false}
                  size="settings"
                  onpick={() => send({ type: "settingsSelectInput", input: input.id || null })}
                />
              {/each}
              {#if app.inputs.open}
                <div class="line" data-test="input-level">
                  <span class="label">{t("settings.level")}</span>
                  <div class="level one" use:glSlot={{ kind: "meter", source: "input", gap: 0 }}></div>
                </div>
              {:else}
                <div class="line disabled" data-test="input-level">
                  <span>{t("settings.level")}</span>
                  <div class="level off"></div>
                </div>
              {/if}
              <UnusableEndpoints rows={inputGroups.unusable} heading={t("msg.unusableInputHeading")} size="settings" />
            </section>

            <section>
              <span class="label">{t("settings.keyboard")}</span>
              {#if app.keyboards.list.length > 0}
                {@render keyboardRows()}
              {:else}
                <div class="line"><span class="label">{t("meter.noKeyboard")}</span></div>
              {/if}
              {#each app.keyboards.trouble as trouble, i (i)}
                <div class="trouble label" data-test="keyboard-trouble">{keyboardTroubleText(trouble)}</div>
              {/each}
              <div class="line">
                <span class="label">{t("settings.keysLight")}</span>
                <div
                  class="keys"
                  style:--white-keys={WHITE_KEYS}
                  use:glSlot={{ kind: "keyboard", size: "slim", firstNote: FIRST_NOTE, lastNote: LAST_NOTE }}
                ></div>
              </div>
            </section>

            <section>
              <span class="label" use:term={"遅れ（レイテンシ）"}>{t("settings.latency")}</span>
              <div class="line">
                <span class="label field">{t("settings.keyToSound")}</span>
                {#if app.audio.latencyMs !== null}
                  <span class="mono strong" data-test="latency">{t("settings.aboutMs", { ms: msText(app.audio.latencyMs) })}</span>
                {/if}
                <span class="label">{t("settings.latencyHint")}</span>
              </div>
              <div class="line disabled">
                <span class="field">{t("settings.recordedPosition")}</span>
                <span>{t("settings.autoFixOn")}</span>
                <span>{t("settings.autoFixHint")}</span>
              </div>
            </section>
            <button
              type="button"
              class="adv"
              data-test="settings-advanced"
              onclick={() => send({ type: "settingsToggleAdvanced" })}
            >
              <span class="label">▸</span>
              <span class="strong">{t("settings.advanced")}</span>
              <span class="label">
                {t("settings.advancedSummary", {
                  system: app.audio.system,
                  rate: app.audio.sampleRate ?? dash,
                  buffer: app.audio.actualFrames ?? dash,
                })}
              </span>
              <span class="spacer"></span>
              <span class="label">{t("settings.advancedHint")}</span>
            </button>
          {:else}
            <div class="adv-body" data-test="settings-adv">
              <div class="row">
                <span class="strong name">{t("settings.input")}</span>
                {@render dropdown(chosenInput ? inputName(chosenInput) : t("settings.notUsed"), "settings-input", (e) => choose(e, inputRows()))}
              </div>
              <div class="row" class:joined={bufferDiffers}>
                <span class="strong name" use:term={"バッファ"}>{t("settings.buffer")}</span>
                {@render dropdown(String(app.audio.requestedFrames), "settings-buffer", (e) => choose(e, bufferRows()))}
                {#if running}<span class="label" data-test="buffer-actual">{running}</span>{/if}
              </div>
              {#if bufferDiffers}
                <div class="note" data-test="buffer-differs">
                  {t("settings.notAsRequested", { requested: app.audio.requestedFrames, actual: app.audio.actualFrames! })}
                </div>
              {/if}
              <div class="row" class:joined={rateDiffers}>
                <span class="strong name" use:term={"サンプルレート"}>{t("settings.sampleRate")}</span>
                {@render dropdown(t("settings.rateHz", { rate: app.audio.requestedSampleRate }), "settings-rate", (e) => choose(e, rateRows()))}
                {#if app.audio.running && app.audio.sampleRate !== null}
                  <span class="label" data-test="rate-actual">{t("settings.running", { value: app.audio.sampleRate })}</span>
                {/if}
              </div>
              {#if rateDiffers}
                <div class="note" data-test="rate-differs">
                  {t("settings.notAsRequested", { requested: app.audio.requestedSampleRate, actual: app.audio.sampleRate! })}
                </div>
              {/if}
              <div class="row">
                <span class="strong name">{t("settings.recordFormat")}</span>
                {@render dropdown(t("settings.bits", { bits }), "settings-format", (e) => choose(e, formatRows()))}
              </div>
              <div class="row joined" data-test="settings-midi-clock">
                <span class="strong name">{t("settings.midiClock")}</span>
                {@render dropdown(clockName, "settings-midi-clock-port", (e) => choose(e, clockRows()))}
              </div>
              <div class="note" data-test="settings-midi-clock-note">{t("settings.midiClockNote")}</div>
              <div class="row">
                <span class="strong name" use:term={"遅れの補正"}>{t("settings.latencyAlign")}</span>
                {#if typingLatency}
                  <span class="latency-field">
                    <ValueField
                      initial={app.audio.latency.usedMs === null ? "" : msText(app.audio.latency.usedMs)}
                      label={t("settings.latencyAlign")}
                      unit={t("settings.latencyUnit")}
                      onsubmit={submitLatency}
                      oncancel={() => (typingLatency = false)}
                    />
                  </span>
                {:else}
                  <span class="mono strong m-typable" role="presentation" data-test="latency-used" ondblclick={() => (typingLatency = true)}>{latencyText}</span>
                {/if}
                <Button test="settings-measure" onclick={() => send({ type: "openLatencyMeasure" })}>{t("button.measureLatency")}</Button>
                <Button test="settings-manual" on={typingLatency} onclick={() => (typingLatency = true)}>{t("button.manualLatency")}</Button>
              </div>
              <!-- Sound pack (spec 3, the place to fetch the sound pack later; mock F8-PackSettings): 「ある数 / ぜんぶ」 and 「取りにいく」, the location below. -->
              <div class="row" data-test="settings-pack">
                <span class="strong name">{t("settings.packRow")}</span>
                {#if app.sounds.have >= app.sounds.total}
                  <span class="strong" data-test="settings-pack-state">{t("settings.packAll", { mb: packMbAll })}</span>
                {:else}
                  <span class="strong" data-test="settings-pack-state">{t("settings.packNotYet", { have: app.sounds.have, total: app.sounds.total })}</span>
                  <Button primary test="settings-fetch-pack" disabled={app.sounds.fetch.state === "fetching"} onclick={() => send({ type: "fetchPack" })}
                    >{t("button.fetchPack")}</Button
                  >
                {/if}
              </div>
              <div class="note pack-place mono" data-test="settings-pack-place">{app.sounds.place}</div>
              <div class="row">
                <span class="strong name">{t("plugin.places")}</span>
                <Button test="settings-places" on={app.plugins.placesOpen} onclick={() => send({ type: "togglePluginPlaces" })}>{t("button.openPlaces")}</Button>
              </div>
              {#if app.plugins.placesOpen}
                <PluginPlaces plugins={app.plugins} />
              {/if}
              <!-- Startup commands (no mock): the same row and box as 「プラグインの場所」; only the screen holds "open". -->
              <div class="row" data-test="settings-startup">
                <span class="strong name">{t("startup.title")}</span>
                <Button test="settings-startup-open" on={startupOpen} onclick={() => (startupOpen = !startupOpen)}>{t("button.openPlaces")}</Button>
              </div>
              {#if startupOpen}
                <StartupCommands plugins={app.plugins} open={startupOpen} ontoggle={() => (startupOpen = !startupOpen)} />
              {/if}
              <!-- AI link (mock P10-AiLink B): a choice mark, and on the right the state of the port (the plugged-in mark). -->
              <div class="row" data-test="settings-ai">
                <span class="strong name" use:term={"AI とつなぐ"}>{t("settings.aiLink")}</span>
                <button
                  type="button"
                  class="pick"
                  role="checkbox"
                  aria-checked={app.aiLink.on}
                  data-test="settings-ai-link"
                  onclick={() => send({ type: "setAiLink", on: !app.aiLink.on })}
                >
                  <span class="mark" class:on={app.aiLink.on}><span class="dot"></span></span>
                  <span class="strong">{app.aiLink.on ? t("settings.aiLinkOn") : t("settings.aiLinkOff")}</span>
                </button>
                {#if app.aiLink.port === "closed"}
                  <span class="label port" data-test="settings-ai-port">{t("settings.aiClosed")}</span>
                {:else}
                  <span class="port strong" data-test="settings-ai-port">
                    <span class="port-mark" class:yes={app.aiLink.port === "connected"}></span>
                    {app.aiLink.port === "connected" ? t("settings.aiConnected") : t("settings.aiWaiting")}
                  </span>
                {/if}
              </div>
              <div class="note ai-note" data-test="settings-ai-note">{t("settings.aiLinkNote")}<br />{t("settings.aiLinkCan")}</div>
              <!-- 「新しい版をたしかめる」: the same choice mark as 「AI とつなぐ」. -->
              <div class="row" data-test="settings-updates">
                <span class="strong name">{t("settings.checkUpdates")}</span>
                <button
                  type="button"
                  class="pick"
                  role="checkbox"
                  aria-checked={app.updates.check}
                  data-test="settings-check-updates"
                  onclick={() => send({ type: "setCheckUpdates", on: !app.updates.check })}
                >
                  <span class="mark" class:on={app.updates.check}><span class="dot"></span></span>
                  <span class="strong">{app.updates.check ? t("settings.checkUpdatesOn") : t("settings.checkUpdatesOff")}</span>
                </button>
              </div>
            </div>
          {/if}
        </div>
      </ScrollArea>

      <div class="foot">
        <Button test="settings-export" onclick={() => send({ type: "exportSettings" })}>{t("button.exportSettings")}</Button>
        <Button test="settings-import" onclick={() => send({ type: "importSettings" })}>{t("button.importSettings")}</Button>
        <span class="spacer"></span>
        {#if advanced}
          <Button primary test="settings-done" onclick={() => send({ type: "settingsCancel" })}>{t("button.close")}</Button>
        {:else}
          <Button test="settings-cancel" onclick={() => send({ type: "settingsCancel" })}>{t("button.cancel")}</Button>
          <Button primary test="settings-apply" onclick={() => send({ type: "settingsApply" })}>{t("settings.ok")}</Button>
        {/if}
      </div>
    </div>
    <div class="lead"></div>
  </div>
{/if}

<style>
  /* Centred vertically in the window (spec 3). The height follows the content, up to a gap of 24 above and below the window. Past that, the content scrolls. */
  .place {
    position: absolute;
    inset: 0;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: var(--part-dialog-margin) 0;
  }
  .lead {
    flex: 1 1 0;
  }
  .dialog {
    flex-shrink: 0;
    pointer-events: auto;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    width: var(--part-dialog-width);
    max-height: 100%;
    background: var(--color-gray-3);
    border: var(--line-hair) solid var(--color-gray-8);
    border-radius: var(--radius-1);
    color: var(--color-gray-9);
    font-family: var(--font-sans);
    font-size: var(--text-s-size);
    line-height: var(--text-s-line-height);
    font-weight: var(--text-s-weight-400);
    white-space: nowrap;
  }
  .head {
    flex-shrink: 0;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    height: var(--part-dialog-head);
    padding: 0 var(--space-4);
    border-bottom: var(--line-hair) solid var(--color-gray-6);
    cursor: move;
  }
  /* Hovering or moving the heading row: bg gray.4 (spec 2 "Dialog heading row (moving)"). */
  .head:hover {
    background: var(--color-gray-4);
  }
  .title {
    color: var(--color-gray-10);
    font-weight: var(--text-s-weight-600);
  }
  .close {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: 0;
    border: 0;
    background: none;
    color: var(--color-gray-8);
    font: inherit;
    cursor: pointer;
  }
  .close:hover {
    color: var(--color-gray-10);
  }
  section {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding: var(--space-3) var(--space-4);
    border-bottom: var(--line-hair) solid var(--color-line-thin);
  }
  .line {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    height: var(--size-row);
  }
  .line.disabled {
    color: var(--color-gray-7);
  }
  /* Why a keyboard may not be heard: a sentence that may be longer than the row, so it wraps. */
  .trouble {
    white-space: normal;
  }
  .field {
    flex-shrink: 0;
    width: var(--mock-settings-label);
  }
  .label {
    color: var(--color-gray-8);
  }
  .strong {
    color: var(--color-gray-10);
  }
  .mono {
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
  }
  .spacer {
    flex: 1;
  }
  .level {
    width: var(--mock-settings-meter);
    height: calc(var(--part-meter-horizontal) * 2 + var(--space-1));
  }
  /* 「いまの大きさ」 is one bar: both bars of the slot carry the same level and fill its height. */
  .level.one {
    height: var(--part-meter-horizontal);
  }
  .level.off {
    height: var(--part-meter-horizontal);
    background: var(--color-meter-ground);
  }
  .keys {
    flex-shrink: 0;
    width: calc(var(--mock-input-meter-key-slim-w) * var(--white-keys) + var(--line-hair));
    height: var(--mock-input-meter-keys-slim-h);
  }
  .adv {
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    height: var(--size-toolbar);
    padding: 0 var(--space-3);
    border: 0;
    background: var(--color-gray-4);
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .adv:focus-visible,
  .back:focus-visible,
  .drop:focus-visible,
  .close:focus-visible {
    outline: var(--line-hair) solid var(--color-gray-10);
    outline-offset: var(--line-hair);
  }
  /* Advanced settings (mock F7-SettingsAdv): rows with a 120 name column. Rows are at least 32 high with a line.row line below. */
  .crumb {
    flex-shrink: 0;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    height: var(--part-dialognext-height);
    padding: 0 var(--space-4);
    border-bottom: var(--line-hair) solid var(--color-line-thin);
  }
  .back {
    padding: 0;
    border: 0;
    background: none;
    color: var(--color-gray-8);
    font: inherit;
    cursor: pointer;
  }
  .back:hover {
    color: var(--color-gray-10);
  }
  .adv-body {
    display: flex;
    flex-direction: column;
    padding: var(--space-1) var(--space-4) var(--space-2);
  }
  .row {
    box-sizing: border-box;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--space-2);
    min-height: var(--size-toolbar);
    padding: var(--space-1) 0;
    border-bottom: var(--line-hair) solid var(--color-line-row);
  }
  .row.joined {
    border-bottom: 0;
  }
  /* The 「手で決める…」 box (「8.0」 and 「ms」). The box width is the same as the typing box of the panel. */
  .latency-field {
    display: flex;
  }
  .latency-field :global(input) {
    flex: none;
    width: var(--mock-inspector-bulk-field);
  }
  .name {
    flex-shrink: 0;
    width: var(--mock-settings-adv-label);
  }
  .drop {
    box-sizing: border-box;
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    height: var(--part-button-height);
    padding: 0 var(--part-button-pad-x);
    border: var(--line-hair) solid var(--color-gray-6);
    border-radius: var(--radius-1);
    background: var(--color-gray-1);
    color: var(--color-gray-10);
    font: inherit;
    cursor: pointer;
  }
  .drop:hover {
    border-color: var(--color-gray-8);
  }
  .note {
    padding: var(--space-1) 0 var(--space-2) calc(var(--mock-settings-adv-label) + var(--space-2));
    border-bottom: var(--line-hair) solid var(--color-line-row);
    color: var(--color-gray-8);
    white-space: normal;
  }
  /* Choice mark (spec 2 "Choice mark (in settings)") and the port state mark (the same as the plugged-in mark of the output and input row). */
  .pick {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    height: var(--part-button-height);
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }
  .pick:focus-visible {
    outline: var(--line-hair) solid var(--color-gray-10);
    outline-offset: var(--line-hair);
  }
  .mark {
    box-sizing: border-box;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: var(--part-choice-size);
    height: var(--part-choice-size);
    border: var(--line-hair) solid var(--color-gray-8);
  }
  .mark.on {
    border-color: var(--color-accent-ink);
  }
  .dot {
    width: var(--part-choice-dot);
    height: var(--part-choice-dot);
  }
  .mark.on .dot {
    background: var(--color-accent-ink);
  }
  /* The mock puts an empty cell before the state, so the gap there is two gaps. */
  .port {
    margin-left: var(--space-2);
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
  }
  .port-mark {
    box-sizing: border-box;
    flex-shrink: 0;
    width: var(--part-endpoint-link);
    height: var(--part-endpoint-link);
    border: var(--line-hair) solid var(--color-gray-7);
  }
  .port-mark.yes {
    border: 0;
    background: var(--color-gray-10);
  }
  .note.ai-note {
    border-bottom: 0;
  }
  .note.pack-place {
    padding-top: 0;
    border-bottom: 0;
  }
  .foot {
    flex-shrink: 0;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--space-2);
    height: var(--part-dialog-foot);
    padding: 0 var(--space-4);
    border-top: var(--line-hair) solid var(--color-gray-6);
  }
</style>
