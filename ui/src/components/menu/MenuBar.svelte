<!-- Menu bar (spec 2 "Menu bar", mock R5-Menus). Above the transport, height size.menubar. From the left 「ファイル 編集 表示 再生 ノート トラック」.
     A press opens the list right below (MenuList). While open, hovering another name switches to it. F10 is in keys/attach.ts.
     Esc takes the 「用語の説明やメニュー」 turn in the Esc order (keys/attach.ts). A press outside closes it.
     The same row is the window's title bar (B-106): the window's title in the empty part, which moves the window (a double
     press maximizes it or puts it back), and the window's buttons at the right end. -->
<script lang="ts">
  import { onMount } from "svelte";
  import { windowFrame } from "../../bridge";
  import { platformOf } from "../../keys/keys";
  import { menuOpened } from "../../lib/menu";
  import { tip } from "../../lib/tip.svelte";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import MenuList from "./MenuList.svelte";
  import { closeMenuBar, menuBar, openMenuBar } from "./menuBar.svelte";
  import { TOP_MENUS, topMenus, type ListRow } from "./menus";

  const platform = platformOf(navigator);
  const deps = { state: () => current.state, send };

  // The content is built only while a menu is open.
  const menus = $derived(menuBar.open !== null && current.state ? topMenus(current.state, deps, platform) : null);
  const open = $derived(menuBar.open);

  let row = $state<HTMLElement>();
  let bar = $state<HTMLElement>();
  const names: (HTMLButtonElement | undefined)[] = $state([]);
  let popup = $state<HTMLElement>();
  let anchor = $state({ left: 0, top: 0 });

  function place(): void {
    if (open === null || !row) return;
    const name = names[open];
    anchor = { left: name?.getBoundingClientRect().left ?? 0, top: row.getBoundingClientRect().bottom };
  }
  // The list is shown above dialogs, so it is put outside the stacking of .app (in body).
  function toBody(node: HTMLElement): { destroy(): void } {
    document.body.append(node);
    return { destroy: () => node.remove() };
  }

  function toggle(i: number): void {
    if (open === i) closeMenuBar();
    else openMenuBar(i, false);
  }
  function step(by: number): void {
    if (open === null) return;
    openMenuBar((open + by + TOP_MENUS.length) % TOP_MENUS.length, true);
  }
  function run(row: ListRow): void {
    closeMenuBar();
    row.run?.();
  }

  const frame = windowFrame();
  let maximized = $state(false);
  onMount(() => {
    void frame.watch((now) => (maximized = now));
  });
  // As GTK's own title bar: a press starts moving the window, the second press of a double press maximizes it or puts it back.
  function onTitleDown(ev: MouseEvent): void {
    if (ev.button !== 0 || (ev.detail !== 1 && ev.detail !== 2)) return;
    ev.preventDefault();
    void (ev.detail === 2 ? frame.toggleMaximize() : frame.startMove());
  }

  // Where the focus was before opening. If closing leaves the focus nowhere, it goes back there.
  let before: Element | null = null;
  let was: number | null = null;
  $effect.pre(() => {
    const now = open;
    if (was === null && now !== null) before = document.activeElement;
    if (was !== null && now === null) {
      const back = before;
      before = null;
      queueMicrotask(() => {
        const active = document.activeElement;
        if (active && active !== document.body) return;
        if (back instanceof HTMLElement && back.isConnected) back.focus();
      });
    }
    was = now;
  });
  $effect(() => {
    if (open === null) return;
    place();
    const forget = menuOpened(() => closeMenuBar());
    const onDown = (ev: PointerEvent) => {
      const target = ev.target as Node | null;
      if (target && (popup?.contains(target) || bar?.contains(target))) return;
      closeMenuBar();
    };
    document.addEventListener("pointerdown", onDown, true);
    window.addEventListener("resize", place);
    return () => {
      forget();
      document.removeEventListener("pointerdown", onDown, true);
      window.removeEventListener("resize", place);
    };
  });
</script>

<div class="menubar" bind:this={row} data-test="menubar-row">
  <div class="names" role="menubar" tabindex="-1" bind:this={bar} data-test="menubar">
    {#each TOP_MENUS as label, i (label)}
      <button
        class="m-plain name"
        class:open={open === i}
        role="menuitem"
        aria-haspopup="menu"
        aria-expanded={open === i}
        data-menu={i}
        bind:this={names[i]}
        onclick={() => toggle(i)}
        onpointerenter={() => {
          if (open !== null && open !== i) openMenuBar(i, false);
        }}>{t(label)}</button
      >
    {/each}
  </div>
  <div class="title" role="presentation" data-test="window-title" onmousedown={onTitleDown}><span class="title-text">{t("window.title")}</span></div>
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
    <button class="m-plain frame-button" tabindex="-1" aria-label={t("window.close")} use:tip={t("window.close")} data-test="window-close" onclick={() => frame.close()}>
      <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M0.5 0.5l9 9M9.5 0.5l-9 9" /></svg>
    </button>
  </div>
</div>
{#if open !== null && menus}
  <div class="popup" style:left="{anchor.left}px" style:top="{anchor.top}px" use:toBody bind:this={popup}>
    {#key open}
      <MenuList
        entries={menus[open]!.entries}
        onrun={run}
        onleft={() => step(-1)}
        onright={() => step(1)}
        focus={menuBar.byKeys ? "first" : "list"}
        test="menubar-list"
      />
    {/key}
  </div>
{/if}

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
  .names {
    flex-shrink: 0;
    display: flex;
    align-items: stretch;
    padding-left: var(--space-1);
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
  .name {
    display: inline-flex;
    align-items: center;
    padding: 0 var(--space-2);
    color: var(--color-gray-9);
  }
  .name:hover {
    color: var(--color-gray-10);
  }
  .name.open {
    background: var(--color-gray-4);
    color: var(--color-gray-10);
  }
  .name:focus-visible {
    outline-offset: calc(-2 * var(--line-hair));
  }
  .popup {
    position: fixed;
    z-index: 40;
  }
</style>
