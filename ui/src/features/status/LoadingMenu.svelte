<!-- The list of 「読みこみ中」 on the status line (no mock; the same box as the 「窓」 list): the song's plugins still loading and
     where they are, the scan's progress, the seconds left of the wait for the startup commands, and each startup command with
     its state. Nothing in it is pressed. On Esc or a press outside, StatusLine closes it (the same turn as menus). -->
<script lang="ts">
  import { clockOffsetUs, type PluginSlotRef, type PluginsView } from "../../bridge";
  import { t } from "../../text";
  import { scanStripText } from "../plugins";
  import { startupStateText, startupWaitLeft, type LoadingPlugin } from "../../model/loading";

  interface Props {
    plugins: PluginsView;
    loading: readonly LoadingPlugin[];
    /** Where a plugin is (「1 ピアノ」「A リバーブ」). */
    placeOf: (slot: PluginSlotRef) => string;
  }
  let { plugins, loading, placeOf }: Props = $props();

  const scan = $derived(plugins.scan.state === "running" ? scanStripText(plugins.scan.done, plugins.scan.total) : null);

  // The seconds left are counted on the screen's clock from Rust's (startupWaitUntilUs); there is no message every second.
  let offsetUs: number | null = null;
  let nowUs = $state<number | null>(null);
  const waiting = $derived(plugins.startupWaitUntilUs !== null);
  $effect(() => {
    if (!waiting) return;
    const tickNow = () => {
      if (offsetUs !== null) nowUs = performance.now() * 1000 + offsetUs;
    };
    if (offsetUs === null)
      clockOffsetUs().then(
        (v) => {
          offsetUs = v;
          tickNow();
        },
        () => {},
      );
    tickNow();
    const timer = setInterval(tickNow, 250);
    return () => clearInterval(timer);
  });
  const waitLeft = $derived(nowUs === null ? null : startupWaitLeft(plugins, nowUs));
</script>

<div class="loading-menu" role="dialog" aria-label={t("loading.heading")} data-test="loading-menu">
  <div class="head"><span class="m-lbl">{t("loading.heading")}</span></div>
  {#if loading.length > 0}
    <div class="sub"><span class="m-lbl">{t("loading.plugins")}</span></div>
    {#each loading as p, i (i)}
      <div class="row" data-test="loading-plugin">
        <span class="name">{p.name}</span>
        <span class="m-spacer"></span>
        <span class="m-lbl place">{placeOf(p.slot)}</span>
      </div>
    {/each}
  {/if}
  {#if scan}
    <div class="row" data-test="loading-scan">
      <span class="name">{scan.label}</span>
      <span class="m-num m-hi">{scan.count}</span>
    </div>
  {/if}
  {#if waiting && waitLeft !== null}
    <div class="row" data-test="loading-wait">
      <span class="name">{t("loading.wait", { seconds: waitLeft })}</span>
    </div>
  {/if}
  {#if plugins.startupCommands.length > 0}
    <div class="sub"><span class="m-lbl">{t("startup.title")}</span></div>
    {#each plugins.startupCommands as c (c.id)}
      <div class="row" data-test="loading-startup">
        <span class="name m-num">{c.line}</span>
        <span class="m-spacer"></span>
        <span class="m-lbl place state" class:failed={c.state.kind === "startFailed" || c.state.kind === "unsupported"}>{startupStateText(c.state)}</span>
      </div>
    {/each}
  {/if}
</div>

<style>
  .loading-menu {
    width: var(--part-windowlist-width);
    display: flex;
    flex-direction: column;
    background: var(--color-gray-3);
    border: var(--line-hair) solid var(--color-gray-8);
  }
  .head,
  .sub {
    height: var(--size-row);
    display: flex;
    align-items: center;
    padding: 0 var(--space-3);
    flex-shrink: 0;
  }
  .head {
    background: var(--color-gray-4);
  }
  .row {
    height: var(--part-windowlist-row);
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-3);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    white-space: nowrap;
    flex-shrink: 0;
  }
  .row:last-child {
    border-bottom: 0;
  }
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--color-gray-10);
  }
  .place {
    min-width: 0;
    flex-shrink: 1;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* A command line gives way to its state, which is short unless it could not start. */
  .place.state {
    flex-shrink: 0;
    max-width: 50%;
  }
  .place.failed {
    color: var(--color-rec);
  }
</style>
