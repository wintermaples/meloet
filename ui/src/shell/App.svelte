<!-- The order of the screen (spec 3), from the top: menu bar, transport, input meter,
     the strip of the line being sung (while playing), arrange, the open lower bands, band tab row, status line. On the right, the open panels and their vertical headings.
     Stacking order: the parts of the screen (WebGL surfaces inside their own boxes) < hints and the output chooser (20)
     < dialogs (30) < lists (menu bar, context menu; 40) < term tips. -->
<script lang="ts">
  import { onMount } from "svelte";
  import { AboutDialog, KeyListDialog, keyList } from "../features/help";
  import { AiRecordBox, ProposalBox, AiPointBox } from "../features/ai";
  import { about } from "../state/about.svelte";
  import { Palette } from "../features/palette";
  import { palette } from "../state/palette.svelte";
  import { Arrange, FileDropNotice } from "../features/arrange";
  import AutoClock from "./AutoClock.svelte";
  import BandRow from "./BandRow.svelte";
  import { ExportDialog, ExportedDialog, exportedOpen } from "../features/export";
  import { InputMeter } from "../features/input";
  import { LatencyDialog, OutputChooser, SettingsDialog, SoundHint } from "../features/settings";
  import LowerBand from "./LowerBand.svelte";
  import { LyricsStrip } from "../features/timeline";
  import ContextMenu from "../parts/menu/ContextMenu.svelte";
  import { MuteSetBox, MixListenBox, mixSnapshotBoxUse, CompareBox } from "../features/mixer";
  import { RetakeBox, TakeTableBox } from "../features/takes";
  import { FavoriteBox, ScanStoppedDialog } from "../features/plugins";
  import { TemplateBox } from "../features/tracks";
  import MenuBar from "./menu/MenuBar.svelte";
  import TitleBar from "./menu/TitleBar.svelte";
  import { metrics, watchDevicePixelRatio } from "../state/metrics.svelte";
  import PaneBorder from "./PaneBorder.svelte";
  import { shownRows } from "./panes.svelte";
  import { RecoveryHint, SongDialog, MidiAskDialog } from "../features/song";
  import RightRail from "./RightRail.svelte";
  import { UnaddDialog } from "../features/shelf";
  import { StatusLine } from "../features/status";
  import { Transport } from "../features/transport";
  import { palettes } from "../design/themes";
  import { writeCssVariables } from "../design/tokens";
  import Surface from "./Surface.svelte";
  import { attachKeys } from "../commands/keydown";
  import "./ops";
  import Tip from "../parts/Tip.svelte";
  import { current, post, send, start } from "../state/app.svelte";
  import { t } from "../text";

  const state = $derived(current.state);

  // Derived first, so the variables are written again only when one of these changes, not with every state.
  const scale = $derived(metrics.scale);
  const theme = $derived(metrics.theme);
  $effect(() => writeCssVariables(scale, metrics.dpr, palettes[theme]));

  const sendViewport = () => {
    if (current.connected) send({ type: "setViewport", width: window.innerWidth, height: window.innerHeight });
  };
  $effect(() => {
    if (current.connected) sendViewport();
  });

  onMount(() => {
    start();
    const stopDpr = watchDevicePixelRatio();
    const stopKeys = attachKeys({ state: () => current.state, send, post });
    window.addEventListener("resize", sendViewport);
    return () => {
      stopDpr();
      stopKeys();
      window.removeEventListener("resize", sendViewport);
    };
  });
</script>

{#if state}
  {@const layout = state.workspace.layout}
  <div class="app">
    <MenuBar />
    <Transport />
    <div class="meter" style:height={layout.meter === "full" ? "var(--size-meter-full)" : "var(--size-meter-slim)"}>
      <InputMeter />
    </div>
    {#if layout.lyricsStrip}<LyricsStrip />{/if}
    <div class="middle">
      <div class="work">
        <Arrange>
          {#if state.workspace.chooser}<OutputChooser />{/if}
          {#if state.workspace.hint}<SoundHint />{/if}
          {#if state.workspace.recovery}<RecoveryHint />{/if}
        </Arrange>
        {#each shownRows(layout).lower as lower, i (lower.band)}
          <PaneBorder border={i === 0 ? 0 : 1} />
          <LowerBand band={lower.band} height={lower.height} />
        {/each}
      </div>
      <RightRail />
    </div>
    <BandRow />
    <StatusLine />
  </div>
  <AutoClock />
  {#if state.workspace.songDialog}
    <div class="dialog">
      <SongDialog />
    </div>
  {/if}
  {#if state.workspace.midiAsk}
    <div class="dialog">
      <MidiAskDialog />
    </div>
  {/if}
  {#if state.shelf.unadd.ask}
    <div class="dialog">
      <UnaddDialog />
    </div>
  {/if}
  {#if state.workspace.latencyDialog}
    <!-- The latency dialog goes over the sound settings (in mock F7-Latency the sound settings are not seen). -->
    <div class="dialog">
      <LatencyDialog />
    </div>
  {:else if state.workspace.settings}
    <div class="dialog">
      <SettingsDialog />
    </div>
  {/if}
  {#if state.export.dialog}
    <div class="dialog">
      <ExportDialog />
    </div>
  {/if}
  {#if exportedOpen(state)}
    {@const run = exportedOpen(state)!}
    <div class="dialog">
      <ExportedDialog {run} />
    </div>
  {/if}
  {#if about.open}
    <div class="dialog">
      <AboutDialog />
    </div>
  {/if}
  {#if keyList.open}
    <div class="dialog">
      <KeyListDialog />
    </div>
  {/if}
  {#if state.aiHelp.record}
    <div class="dialog">
      <AiRecordBox />
    </div>
  {/if}
  {#if state.plugins.stoppedOpen}
    <div class="dialog">
      <ScanStoppedDialog />
    </div>
  {/if}
  {#if state.workspace.fileDrop}<FileDropNotice drop={state.workspace.fileDrop} />{/if}
{:else if current.failure}
  <!-- The core cannot be reached: the window's row alone, so the window can still be moved and closed (closing ends meloet). -->
  <div class="app" data-test="failure-screen">
    <TitleBar title={t("window.title")} quit />
    <pre class="failure">{current.failure}</pre>
  </div>
{/if}
{#if palette.open && current.state}<Palette />{/if}
<ContextMenu />
<MuteSetBox />
<MuteSetBox use={mixSnapshotBoxUse} />
<FavoriteBox />
<TemplateBox />
<AiPointBox />
<CompareBox />
<MixListenBox />
<ProposalBox />
<RetakeBox />
<TakeTableBox />
<Tip />
<Surface />

<style>
  .app {
    position: fixed;
    inset: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .meter {
    flex-shrink: 0;
    overflow: hidden;
  }
  .middle {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .work {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--color-gray-1);
  }
  .dialog {
    position: fixed;
    inset: 0;
    z-index: 30;
    pointer-events: none;
  }
  .failure {
    flex: 1;
    min-height: 0;
    overflow: auto;
    margin: var(--space-4);
    color: var(--color-gray-10);
    white-space: pre-wrap;
  }
</style>
