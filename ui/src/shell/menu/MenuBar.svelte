<!-- Menu bar (spec 2 "Menu bar", mock R5-Menus). Above the transport, height size.menubar. From the left 「ファイル 編集 表示 再生 ノート トラック」.
     A press opens the list right below (MenuList). While open, hovering another name switches to it. F10 is in commands/keydown.ts.
     Esc takes the 「用語の説明やメニュー」 turn in the Esc order (commands/keydown.ts). A press outside closes it.
     The same row is the window's title bar (TitleBar): "<song name> — meloet" in the empty part, and the window's buttons. -->
<script lang="ts">
  import { platformOf } from "../../commands/chords";
  import { menuOpened } from "../../parts/menu/openMenu";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import MenuList from "../../parts/menu/MenuList.svelte";
  import TitleBar from "./TitleBar.svelte";
  import { windowTitle } from "./windowTitle";
  import { closeMenuBar, menuBar, openMenuBar } from "../../state/menuBar.svelte";
  import { TOP_MENUS, topMenus, type ListRow } from "./menus";

  const platform = platformOf(navigator);
  const deps = { state: () => current.state, send };

  // The content is built only while a menu is open.
  const menus = $derived(menuBar.open !== null && current.state ? topMenus(current.state, deps, platform) : null);
  const open = $derived(menuBar.open);
  // A new string only when the name or the unsaved mark changes, so the window title is not set with every state.
  const title = $derived(windowTitle(current.state?.song));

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

<TitleBar {title} test="menubar-row" bind:row>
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
</TitleBar>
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
  .names {
    flex-shrink: 0;
    display: flex;
    align-items: stretch;
    padding-left: var(--space-1);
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
