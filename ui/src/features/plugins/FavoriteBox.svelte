<!-- The small window of 「設定ごとお気に入りに…」 (spec 3), where the slot's right-click menu was
     opened: 「名前」 (at first 「（プラグイン） ・ 1」, the next free number), 「カテゴリ」 (▾: the categories made so far, 「カテゴリなし」 and
     「新しく作る…」, which turns the row into a field for the new name; 「カテゴリなし」 at first), 「残す」 and 「やめる」. Enter in a field is
     「残す」; Esc or a press outside closes it without sending; so does the slot's plugin going away.
     The same place holds the one-field boxes of a favorite's 「名前を変える」 and of 「新しく作る…」 in 「カテゴリを変える ▸」 (the look of the
     mute set name box): Enter sends, Esc or leaving the field closes it. So does the box of 「カテゴリの名前を変える」 of a category heading of
     the shelf, over the heading. Only one in App. -->
<script lang="ts">
  import { tick } from "svelte";
  import { PLUGIN_FAVORITE_CATEGORY_MAX, PLUGIN_FAVORITE_NAME_MAX, type AppState, type PluginSlotRef } from "../../bridge";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import Button from "../../parts/Button.svelte";
  import { openContextMenu, type MenuEntry } from "../../parts/menu/contextMenu.svelte";
  import { closeFavoriteBox, defaultFavoriteName, favoriteBox, favoriteText, keepCommand, renameCategoryCommand } from "./favorites.svelte";
  import { charLimit } from "../../parts/charLimit";

  const open = $derived(favoriteBox.open);
  const app = $derived(current.state);
  let name = $state("");
  /** The category chosen: a name, or null for 「カテゴリなし」. */
  let category = $state<string | null>(null);
  /** 「新しく作る…」 was chosen: the row is a field for the new category's name. */
  let making = $state(false);
  let made = $state("");
  let at = $state({ x: 0, y: 0 });
  let popup = $state<HTMLElement>();
  let first = $state<HTMLInputElement>();
  let madeField = $state<HTMLInputElement>();
  let drop = $state<HTMLButtonElement>();

  const keep = $derived(open?.kind === "keep" ? keepCommand(open.slot, name, making ? made : category) : null);

  function toBody(node: HTMLElement): { destroy(): void } {
    document.body.append(node);
    return { destroy: () => node.remove() };
  }

  let was: typeof open = null;
  $effect(() => {
    if (open === was) return;
    was = open;
    if (!open || !app) return;
    name =
      open.kind === "keep"
        ? defaultFavoriteName(open.plugin, app.library.favorites.list)
        : open.kind === "rename" || open.kind === "renameCategory"
          ? open.from
          : "";
    category = null;
    making = false;
    made = "";
    at = open.at;
    void tick().then(() => {
      // Inside the window, as the lists are.
      const r = popup?.getBoundingClientRect();
      if (r) at = { x: Math.max(0, Math.min(at.x, window.innerWidth - r.width)), y: Math.max(0, Math.min(at.y, window.innerHeight - r.height)) };
      first?.focus();
      first?.select();
    });
  });

  /** Whether the slot still holds a plugin (undo can take it away). */
  function slotHasPlugin(state: AppState, slot: PluginSlotRef): boolean {
    if (slot.kind === "instrument") return state.song.tracks.find((tr) => tr.id === slot.track)?.sound.kind === "plugin";
    const strip = slot.insert.strip;
    const slots =
      strip.kind === "track"
        ? state.song.tracks.find((tr) => tr.id === strip.id)?.slots
        : strip.kind === "return"
          ? state.song.returns.find((r) => r.bus === strip.bus)?.slots
          : state.song.master.slots;
    return slots?.[slot.insert.slot]?.effect.kind === "plugin";
  }

  $effect(() => {
    if (!open || !app) return;
    const favorites = app.library.favorites;
    const gone =
      open.kind === "keep"
        ? !slotHasPlugin(app, open.slot)
        : open.kind === "renameCategory"
          ? !favorites.categories.includes(open.from)
          : !favorites.list.some((f) => f.id === open.id);
    if (gone) closeFavoriteBox();
  });

  // A press outside the window (not in the list of 「カテゴリ」 it opened) closes it.
  $effect(() => {
    if (open?.kind !== "keep") return;
    const onDown = (ev: PointerEvent) => {
      const target = ev.target as Element | null;
      if (target && (popup?.contains(target) || target.closest?.('[data-test="context-menu"]'))) return;
      closeFavoriteBox();
    };
    document.addEventListener("pointerdown", onDown, true);
    return () => document.removeEventListener("pointerdown", onDown, true);
  });

  function chooseCategory(): void {
    if (!app || !drop) return;
    const r = drop.getBoundingClientRect();
    const row = (value: string | null): MenuEntry => ({
      kind: "row",
      label: value === null ? "favorite.noCategory" : "favorite.category",
      text: value ?? undefined,
      checked: category === value,
      usable: true,
      run: () => {
        category = value;
        drop?.focus();
      },
    });
    openContextMenu(r.left, r.bottom, [
      ...app.library.favorites.categories.map(row),
      row(null),
      { kind: "separator" },
      {
        kind: "row",
        label: "favorite.newCategory",
        usable: true,
        run: () => {
          making = true;
          void tick().then(() => madeField?.focus());
        },
      },
    ]);
  }

  function keepIt(): void {
    // Read before closing: closing empties what it is made from.
    const command = keep;
    if (!command) return;
    closeFavoriteBox();
    send(command);
  }

  /** Enter of the one-field boxes. */
  function decide(): void {
    if (!open) return;
    if (open.kind === "rename") {
      const to = favoriteText(name);
      if (to !== null && to !== open.from) send({ type: "renamePluginFavorite", id: open.id, name: to });
    } else if (open.kind === "category") {
      const to = favoriteText(name, PLUGIN_FAVORITE_CATEGORY_MAX);
      if (to !== null) send({ type: "setPluginFavoriteCategory", id: open.id, category: to });
    } else if (open.kind === "renameCategory") {
      const command = renameCategoryCommand(open.from, name);
      if (command) send(command);
    }
    closeFavoriteBox();
  }

  function key(e: KeyboardEvent): void {
    if (e.isComposing) return;
    const field = e.target instanceof HTMLInputElement;
    if (e.key === "Enter" && field) {
      if (open?.kind === "keep") keepIt();
      else decide();
    } else if (e.key === "Escape") {
      closeFavoriteBox();
    } else {
      return;
    }
    e.preventDefault();
    // The box is in body, where Svelte hears its keys on document: the document's key handler (commands/keydown.ts) is the next listener there.
    e.stopImmediatePropagation();
  }
</script>

{#if open}
  <div class="popup" style:left="{at.x}px" style:top="{at.y}px" use:toBody bind:this={popup}>
    {#if open.kind === "keep"}
      <div class="window" role="dialog" tabindex="-1" aria-label={t("favorite.keep")} data-test="favorite-keep" onkeydown={key}>
        <label class="row">
          <span class="m-lbl">{t("favorite.name")}</span>
          <input
            class="field"
            type="text"
            use:charLimit={PLUGIN_FAVORITE_NAME_MAX}
            spellcheck="false"
            autocomplete="off"
            data-test="favorite-name"
            bind:this={first}
            bind:value={name}
          />
        </label>
        <div class="row">
          <span class="m-lbl">{t("favorite.category")}</span>
          {#if making}
            <input
              class="field"
              type="text"
              use:charLimit={PLUGIN_FAVORITE_CATEGORY_MAX}
              spellcheck="false"
              autocomplete="off"
              aria-label={t("favorite.categoryLabel")}
              data-test="favorite-new-category"
              bind:this={madeField}
              bind:value={made}
            />
          {:else}
            <button type="button" class="drop" aria-haspopup="menu" data-test="favorite-category" bind:this={drop} onclick={chooseCategory}
              ><span class="drop-text">{category ?? t("favorite.noCategory")}</span><span class="m-lbl">▾</span></button
            >
          {/if}
        </div>
        <div class="row buttons">
          <Button primary disabled={keep === null} onclick={keepIt} test="favorite-keep-confirm"
            >{t("favorite.keepButton")} <span class="m-num m-lbl">{t("key.enter")}</span></Button
          >
          <Button onclick={() => closeFavoriteBox()} test="favorite-keep-cancel"
            >{t("button.cancel")} <span class="m-num m-lbl">{t("key.esc")}</span></Button
          >
        </div>
      </div>
    {:else}
      <div class="frame" role="presentation">
        <input
          class="field one"
          type="text"
          use:charLimit={open.kind === "rename" ? PLUGIN_FAVORITE_NAME_MAX : PLUGIN_FAVORITE_CATEGORY_MAX}
          spellcheck="false"
          autocomplete="off"
          aria-label={t(open.kind === "rename" ? "favorite.nameLabel" : "favorite.categoryLabel")}
          data-test={open.kind === "rename" ? "favorite-rename" : open.kind === "renameCategory" ? "favorite-category-rename" : "favorite-category-name"}
          bind:this={first}
          bind:value={name}
          onkeydown={key}
          onblur={() => closeFavoriteBox()}
        />
      </div>
    {/if}
  </div>
{/if}

<style>
  .popup {
    position: fixed;
    z-index: 40;
  }
  /* The look of the small windows (the arpeggio and metronome windows): rows like a small toolbar, labels on the left, the fields
     lined up after the longer label. */
  .window {
    width: var(--part-zoomlist-width);
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    background: var(--color-gray-3);
    border: var(--line-hair) solid var(--color-gray-8);
    outline: none;
  }
  .row {
    grid-column: 1 / -1;
    display: grid;
    grid-template-columns: subgrid;
    column-gap: var(--space-2);
    height: var(--size-toolbar);
    align-items: center;
    padding: 0 var(--space-3);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    white-space: nowrap;
  }
  .row:last-child {
    border-bottom: 0;
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
  }
  .field {
    min-width: 0;
    height: var(--part-input-height);
    padding: 0 var(--part-input-pad-x);
    background: var(--color-gray-0);
    border: var(--line-hair) solid var(--color-gray-6);
    border-radius: var(--radius-1);
    color: var(--color-gray-10);
    font: inherit;
    outline: none;
  }
  .field:focus {
    border-color: var(--color-gray-8);
  }
  /* The ▾ of a choice, as in the settings and export dialogs. */
  .drop {
    min-width: 0;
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
  .drop:focus-visible {
    outline: var(--line-hair) solid var(--color-gray-10);
    outline-offset: var(--line-hair);
  }
  .drop-text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    text-align: left;
  }
  /* The one-field box: the look of the list (spec 2 "List") with one row, as the mute set name box. */
  .frame {
    width: var(--part-list-width);
    display: flex;
    align-items: center;
    height: calc(var(--part-list-row) + 2 * var(--space-1));
    padding: 0 var(--space-3);
    background: var(--color-gray-3);
    border: var(--line-hair) solid var(--color-gray-8);
  }
  .field.one {
    flex: 1;
    height: var(--part-toggle-size);
    padding: 0 var(--space-1);
    border-color: var(--color-gray-10);
    font-weight: var(--text-s-weight-600);
  }
</style>
