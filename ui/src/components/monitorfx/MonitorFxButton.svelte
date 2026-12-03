<!-- 「効果 ▾」 right of 「モニター」 in the right part of the input meter (spec 3). Usable only while the track's 「モニター」 is on;
     it opens the small window MonitorFxWindow. Only the screen holds "open" (as the arpeggio's window): Esc, a press outside, the
     monitor going off or another vocal track close it. `measuring`: the copy the input meter measures its widths with. -->
<script lang="ts">
  import type { TrackView } from "../../bridge";
  import { menuOpened } from "../../parts/menu/openMenu";
  import { tip } from "../../parts/tip.svelte";
  import { t } from "../../text";
  import MonitorFxWindow from "./MonitorFxWindow.svelte";
  import { monitorFxOf } from "./monitorFx";

  interface Props {
    track: TrackView;
    monitor: boolean;
    measuring: boolean;
  }
  let { track, monitor, measuring }: Props = $props();

  let open = $state(false);
  let openFor: number | null = null;
  let stub = $state<HTMLButtonElement>();
  let popup = $state<HTMLElement>();
  let anchor = $state({ left: 0, top: 0 });

  function close(): void {
    const hadFocus = popup?.contains(document.activeElement) ?? false;
    open = false;
    if (hadFocus) stub?.focus();
  }
  function toggle(): void {
    if (!monitor) return;
    open = !open;
    openFor = track.id;
  }
  function toBody(node: HTMLElement): { destroy(): void } {
    document.body.append(node);
    return { destroy: () => node.remove() };
  }
  $effect(() => {
    if (open && (!monitor || track.id !== openFor)) close();
  });
  $effect(() => {
    if (!open) return;
    const place = () => {
      const r = stub?.getBoundingClientRect();
      if (r) anchor = { left: r.left, top: r.bottom };
    };
    place();
    window.addEventListener("resize", place);
    const forget = menuOpened(close);
    const onDown = (ev: PointerEvent) => {
      const target = ev.target as Node | null;
      if (target && (popup?.contains(target) || stub?.contains(target))) return;
      close();
    };
    document.addEventListener("pointerdown", onDown, true);
    return () => {
      forget();
      window.removeEventListener("resize", place);
      document.removeEventListener("pointerdown", onDown, true);
    };
  });
</script>

{#if measuring}
  <span class="switch" data-part="fx">{t("meter.monitorFx")}</span>
{:else}
  <button
    class="switch"
    class:open
    aria-haspopup="dialog"
    aria-expanded={open}
    aria-label={t("meter.monitorFxMenu")}
    aria-disabled={!monitor || undefined}
    data-test="monitor-fx-open"
    use:tip={monitor ? null : t("meter.monitorFxOff")}
    bind:this={stub}
    onclick={toggle}>{t("meter.monitorFx")}</button
  >
  {#if open}
    <div class="popup" style:left="{anchor.left}px" style:top="{anchor.top}px" use:toBody bind:this={popup}>
      <MonitorFxWindow track={track.id} effects={monitorFxOf(track)} label={t("meter.monitorFxMenu")} />
    </div>
  {/if}
{/if}

<style>
  /* The same shape as the switches of the input meter (「固定」, 「アルペジオ」 and its ▾). */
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
  .switch:hover {
    border-color: var(--color-gray-8);
    color: var(--color-gray-10);
  }
  .switch:active {
    background: var(--color-gray-2);
    border-color: var(--color-gray-8);
  }
  .switch[aria-disabled="true"],
  .switch[aria-disabled="true"]:hover,
  .switch[aria-disabled="true"]:active {
    border-color: var(--color-gray-5);
    background: var(--color-gray-4);
    color: var(--color-gray-7);
    cursor: default;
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
</style>
