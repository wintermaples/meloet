<!-- The overflow part (spec 3 "Fitting in the smallest window"): a 28×24 button 「…▾」 at the right end of a row, holding the
     parts the row had no room for, as the rows of a 「一覧」 (List) that opens under it, its right edge under the button's.
     The row's owner decides what goes in (parts/fit.ts fold) and gives the rows in row order. Nothing is drawn with no rows.
     Esc closes it at the menus' turn (openMenu.ts); a row closes it, then acts. -->
<script lang="ts">
  import { t } from "../text";
  import type { BoxAt } from "./place";
  import { tip } from "./tipState.svelte";
  import { menuOpened } from "./menu/openMenu";
  import MenuList from "./menu/MenuList.svelte";
  import type { ListEntry, ListRow } from "./menu/list";

  interface Props {
    rows: readonly ListEntry[];
    /** Called as the list opens, with the button's bottom left (where a small box opened by a row goes). */
    onopen?: (at: BoxAt) => void;
    test?: string;
  }
  let { rows, onopen, test }: Props = $props();

  let open = $state<"first" | "list" | null>(null);
  let button = $state<HTMLButtonElement>();
  let popup = $state<HTMLElement>();
  let anchor = $state({ right: 0, top: 0 });

  // In front of dialogs: placed outside the .app stacking (in body), as the other lists.
  function toBody(node: HTMLElement): { destroy(): void } {
    document.body.append(node);
    return { destroy: () => node.remove() };
  }
  function place(): void {
    if (!button) return;
    const r = button.getBoundingClientRect();
    anchor = { right: window.innerWidth - r.right, top: r.bottom };
  }
  function show(focus: "first" | "list"): void {
    if (button) {
      const r = button.getBoundingClientRect();
      onopen?.({ x: r.left, y: r.bottom });
    }
    open = focus;
  }
  function close(): void {
    const hadFocus = popup?.contains(document.activeElement) ?? false;
    open = null;
    if (hadFocus) button?.focus();
  }
  function run(row: ListRow): void {
    close();
    row.run?.();
  }
  function onkeydown(ev: KeyboardEvent): void {
    if (ev.altKey || ev.ctrlKey || ev.metaKey || ev.shiftKey || ev.isComposing) return;
    if (ev.key !== "Enter" && ev.key !== " " && ev.key !== "ArrowDown") return;
    ev.preventDefault();
    ev.stopPropagation();
    if (open) close();
    else show("first");
  }

  $effect(() => {
    if (rows.length === 0 && open) close();
  });
  $effect(() => {
    if (!open) return;
    place();
    window.addEventListener("resize", place);
    const forget = menuOpened(close);
    const onDown = (ev: PointerEvent) => {
      const target = ev.target as Node | null;
      if (target && (popup?.contains(target) || button?.contains(target))) return;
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

{#if rows.length > 0}
  <button
    class="m-btn ov"
    class:open={open !== null}
    aria-label={t("parts.overflow")}
    aria-haspopup="menu"
    aria-expanded={open !== null}
    data-test={test}
    bind:this={button}
    use:tip={t("parts.overflow")}
    onclick={() => (open ? close() : show("list"))}
    {onkeydown}>…▾</button
  >
{/if}

{#if open}
  <div class="popup" style:right="{anchor.right}px" style:top="{anchor.top}px" use:toBody bind:this={popup}>
    <MenuList entries={rows} onrun={run} focus={open} test={test ? `${test}-list` : undefined} />
  </div>
{/if}

<style>
  /* The size of the Song ▾ (spec 2), no size of its own. */
  .ov {
    width: var(--part-songmenu-width);
    padding: 0;
  }
  /* Open: background gray.4, border gray.8, as 「窓」 of the status line. */
  .ov.open {
    background: var(--color-gray-4);
    border-color: var(--color-gray-8);
    color: var(--color-gray-10);
  }
  /* Stacking: above dialogs (30), below term tips (1000). */
  .popup {
    position: fixed;
    z-index: 40;
  }
</style>
