<!-- 「効果 ▾」 right of 「モニター」 in the right part of the input meter (spec 3). Usable only while the track's 「モニター」 is on;
     it opens the small window MonitorFxWindow. Only the screen holds "open" (as the arpeggio's window): Esc, a press outside, the
     monitor going off or another vocal track close it. `measuring`: the copy the input meter measures its widths with.
     `button`: false while the button is in the overflow part; its row opens the window with openUnder. -->
<script lang="ts">
  import type { TrackView } from "../../bridge";
  import { menuOpened } from "../../parts/menu/openMenu";
  import { tip } from "../../parts/tipState.svelte";
  import { t } from "../../text";
  import MonitorFxWindow from "./MonitorFxWindow.svelte";
  import { monitorFxOf } from "./monitorFx";

  interface Props {
    track: TrackView;
    monitor: boolean;
    measuring: boolean;
    button?: boolean;
  }
  let { track, monitor, measuring, button = true }: Props = $props();

  let open = $state(false);
  let openFor: number | null = null;
  let stub = $state<HTMLButtonElement>();
  let popup = $state<HTMLElement>();
  /** The overflow button the window was opened under (right edges lined up), or null for the button's own ▾. */
  let under = $state<HTMLElement | null>(null);
  let anchor = $state<{ left: number | null; right: number | null; top: number }>({ left: 0, right: null, top: 0 });

  function close(): void {
    const hadFocus = popup?.contains(document.activeElement) ?? false;
    open = false;
    if (hadFocus) (under ?? stub)?.focus();
  }
  function toggle(): void {
    if (!monitor) return;
    under = null;
    open = !open;
    openFor = track.id;
  }
  /** Opens the window under `el` (the overflow button), right edges lined up. */
  export function openUnder(el: HTMLElement): void {
    if (!monitor) return;
    under = el;
    open = true;
    openFor = track.id;
  }
  function toBody(node: HTMLElement): { destroy(): void } {
    document.body.append(node);
    return { destroy: () => node.remove() };
  }
  $effect(() => {
    if (open && (!monitor || track.id !== openFor || (under === null) !== button)) close();
  });
  $effect(() => {
    if (!open) return;
    const place = () => {
      const r = (under ?? stub)?.getBoundingClientRect();
      if (!r) return;
      anchor = under ? { left: null, right: window.innerWidth - r.right, top: r.bottom } : { left: r.left, right: null, top: r.bottom };
    };
    place();
    window.addEventListener("resize", place);
    const forget = menuOpened(close);
    const onDown = (ev: PointerEvent) => {
      const target = ev.target as Node | null;
      if (target && (popup?.contains(target) || (under ?? stub)?.contains(target))) return;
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
  {#if button}<button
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
  >{/if}
  {#if open}
    <div
      class="popup"
      style:left={anchor.left === null ? null : `${anchor.left}px`}
      style:right={anchor.right === null ? null : `${anchor.right}px`}
      style:top="{anchor.top}px"
      use:toBody
      bind:this={popup}
    >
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
