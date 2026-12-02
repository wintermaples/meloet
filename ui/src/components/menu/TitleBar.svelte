<!-- The window's title bar (B-106): a row size.menubar high with what the caller puts at the left (the menu bar's names),
     the title in the empty part, which moves the window (a double press maximizes it or puts it back), and the window's
     buttons at the right end. The same text is the window's own title (the task bar, the desktop's window list).
     With `quit`, 「閉じる」 ends meloet without the core (the screen shown when the core cannot be reached). -->
<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import { windowFrame } from "../../bridge";
  import { tip } from "../../lib/tip.svelte";
  import { t } from "../../text";

  let {
    title,
    quit = false,
    test,
    row = $bindable(),
    children,
  }: { title: string; quit?: boolean; test?: string; row?: HTMLElement; children?: Snippet } = $props();

  const frame = windowFrame();
  let maximized = $state(false);
  onMount(() => {
    void frame.watch((now) => (maximized = now));
  });
  // Runs only when the text changes (the song's name, or whether it has unsaved changes).
  $effect(() => {
    void frame.setTitle(title);
  });
  // As GTK's own title bar: a press starts moving the window, the second press of a double press maximizes it or puts it back.
  function onTitleDown(ev: MouseEvent): void {
    if (ev.button !== 0 || (ev.detail !== 1 && ev.detail !== 2)) return;
    ev.preventDefault();
    void (ev.detail === 2 ? frame.toggleMaximize() : frame.startMove());
  }
</script>

<div class="menubar" bind:this={row} data-test={test}>
  {@render children?.()}
  <div class="title" role="presentation" data-test="window-title" onmousedown={onTitleDown}><span class="title-text">{title}</span></div>
  <!-- Not in the Tab order, so the screen's keys stay as they were; the desktop's own keys work the window. -->
  <div class="frame">
    <button class="m-plain frame-button" tabindex="-1" aria-label={t("window.minimize")} use:tip={t("window.minimize")} data-test="window-minimize" onclick={() => frame.minimize()}>
      <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M0 5.5h10" /></svg>
    </button>
    <button
      class="m-plain frame-button"
      tabindex="-1"
      aria-label={t(maximized ? "window.restore" : "window.maximize")}
      use:tip={t(maximized ? "window.restore" : "window.maximize")}
      data-test="window-maximize"
      onclick={() => frame.toggleMaximize()}
    >
      {#if maximized}
        <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M2.5 2.5v-2h7v7h-2M0.5 2.5h7v7h-7z" /></svg>
      {:else}
        <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M0.5 0.5h9v9h-9z" /></svg>
      {/if}
    </button>
    <button
      class="m-plain frame-button"
      tabindex="-1"
      aria-label={t("window.close")}
      use:tip={t("window.close")}
      data-test="window-close"
      onclick={() => (quit ? frame.quit() : frame.close())}
    >
      <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M0.5 0.5l9 9M9.5 0.5l-9 9" /></svg>
    </button>
  </div>
</div>

<style>
  .menubar {
    height: var(--size-menubar);
    flex-shrink: 0;
    display: flex;
    align-items: stretch;
    background: var(--color-gray-1);
    border-bottom: var(--line-hair) solid var(--color-line-thin);
    white-space: nowrap;
    overflow: hidden;
  }
  .title {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 0 var(--space-2);
    color: var(--color-gray-9);
    cursor: default;
  }
  .title-text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .frame {
    flex-shrink: 0;
    display: flex;
    align-items: stretch;
  }
  .frame-button {
    width: calc(2 * var(--size-menubar));
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--color-gray-9);
  }
  .frame-button:hover,
  .frame-button:active {
    background: var(--color-gray-4);
    color: var(--color-gray-10);
  }
  .frame-button:focus-visible {
    outline-offset: calc(-2 * var(--line-hair));
  }
  .frame-button svg {
    width: var(--part-button-icon);
    height: var(--part-button-icon);
    fill: none;
    stroke: currentColor;
    stroke-width: 1;
  }
  .frame-button svg * {
    vector-effect: non-scaling-stroke;
  }
</style>
