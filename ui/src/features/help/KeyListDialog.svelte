<!-- The key list: the keys of spec 4 by group, a filter box on top, and the link to the user guide.
     Built like 「meloet について」 (spec 2 "Dialog"). Only the screen holds it (keyList.svelte.ts).
     The key of a row that is one operation is a button; pressed, the next key pressed becomes that operation's key
     (Esc gives up), unless another operation has it. Rust keeps the keys (WorkspaceView.shortcuts). -->
<script lang="ts">
  import { movableDialog } from "../../parts/dialogMove";
  import ScrollArea from "../../parts/ScrollArea.svelte";
  import { keyListGroups, type ShownGroupId } from "../../commands/keyList";
  import { keyInputOf, platformOf, type Platform } from "../../commands/chords";
  import { checkChord, checkReset, chordOf } from "../../commands/shortcuts";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import Button from "../../parts/Button.svelte";
  import { keyNames } from "../../shell/menu/menus";
  import { metrics } from "../../state/metrics.svelte";
  import { paletteOperations, type Operation } from "../../commands/palette";
  import { closeKeyList, keyList, toggleKeyGroup } from "./keyList.svelte";

  let { platform = platformOf(navigator) }: { platform?: Platform } = $props();

  const deps = { state: () => current.state, send };
  const ops = $derived(keyList.open && current.state ? paletteOperations(current.state, deps, platform) : []);
  const shortcuts = $derived(current.state?.workspace.shortcuts ?? []);
  const searching = $derived(keyList.query.trim() !== "");
  const groups = $derived(keyListGroups(keyNames(platform), keyList.query, { ops, shortcuts, platform }));
  // While searching, every group with a match is open.
  const open = (g: ShownGroupId): boolean => searching || !keyList.folded.includes(g);

  const MODIFIERS = new Set(["Shift", "Control", "Alt", "Meta", "AltGraph", "CapsLock", "OS"]);

  function startEdit(op: Operation): void {
    keyList.notice = null;
    keyList.editing = keyList.editing === op.id ? null : op.id;
  }

  /** The key pressed while a row waits for one. It goes no further (not to the keys of the app, not to 「キーで弾く」). */
  function onKey(ev: KeyboardEvent, op: Operation): void {
    if (keyList.editing !== op.id || ev.isComposing || MODIFIERS.has(ev.key)) return;
    if (ev.key === "Tab") {
      keyList.editing = null;
      return;
    }
    ev.preventDefault();
    ev.stopPropagation();
    keyList.editing = null;
    if (ev.key === "Escape") return;
    const check = checkChord(op, chordOf(keyInputOf(ev), platform), ops, shortcuts, platform);
    if (!check.ok) keyList.notice = { id: op.id, text: check.why };
    else send({ type: "setShortcut", id: op.id, key: check.key });
  }

  function reset(op: Operation): void {
    keyList.editing = null;
    const check = checkReset(op, ops, shortcuts, platform);
    keyList.notice = check.ok ? null : { id: op.id, text: check.why };
    if (check.ok) send({ type: "setShortcut", id: op.id, key: null });
  }

  function resetAll(): void {
    keyList.editing = null;
    keyList.notice = null;
    send({ type: "resetShortcuts" });
  }
</script>

{#if keyList.open}
  <div class="place">
    <div class="lead"></div>
    <div class="dialog" role="dialog" aria-label={t("keyList.title")} data-test="keylist-dialog" style:color-scheme={metrics.colorScheme} use:movableDialog>
      <div class="head" data-dialog-head>
        <span class="title">{t("keyList.title")}</span>
        <span class="spacer"></span>
        <button type="button" class="close" onclick={closeKeyList} data-test="keylist-close-head">
          {t("button.close")}<span class="mono">{t("key.esc")}</span>
        </button>
      </div>
      <div class="search-bar">
        <input class="search" type="text" placeholder={t("keyList.search")} bind:value={keyList.query} data-test="keylist-search" />
      </div>
      <ScrollArea data-test="keylist-body">
        {#each groups as g (g.group)}
          {@const opened = open(g.group)}
          <button type="button" class="hd m-focus-in" onclick={() => toggleKeyGroup(g.group)} data-test="keylist-group" data-group={g.group}>
            <span class={opened ? "strong" : "label"}>{opened ? "▾" : "▸"}</span>
            <span class="strong grow">{g.label}</span>
          </button>
          {#if opened}
            {#each g.rows as r, i (i)}
              {@const op = r.op}
              <div class="row" data-test="keylist-row">
                <span class="grow">{r.label}{#if r.where}<span class="label where">{r.where}</span>{/if}</span>
                {#if op}
                  {#if keyList.notice?.id === op.id}<span class="notice" data-test="keylist-notice">{keyList.notice.text}</span>{/if}
                  {#if r.set}
                    <button type="button" class="link small" onclick={() => reset(op)} data-test="keylist-reset">{t("keyList.reset")}</button>
                  {/if}
                  <button
                    type="button"
                    class="keyset mono m-focus-in"
                    class:waiting={keyList.editing === op.id}
                    title={t("keyList.setKey")}
                    onclick={() => startEdit(op)}
                    onkeydown={(ev) => onKey(ev, op)}
                    onblur={() => keyList.editing === op.id && (keyList.editing = null)}
                    data-test="keylist-key"
                    data-id={op.id}
                  >
                    {#if keyList.editing === op.id}{t("keyList.pressKey")}{:else if r.keys}<span class={r.set ? "strong" : "label"}>{r.keys}</span>{:else}<span class="dim">{t("keyList.noKey")}</span>{/if}
                  </button>
                {:else}
                  <span class="mono label key">{r.keys}</span>
                {/if}
              </div>
            {/each}
          {/if}
        {/each}
      </ScrollArea>
      <div class="foot">
        <button type="button" class="link" onclick={() => void send({ type: "openUserGuide" })} data-test="keylist-guide">{t("keyList.openGuide")}</button>
        <span class="spacer"></span>
        <Button test="keylist-reset-all" disabled={shortcuts.length === 0} onclick={resetAll}>{t("keyList.resetAll")}</Button>
        <Button primary test="keylist-close" onclick={closeKeyList}>{t("button.close")}</Button>
      </div>
    </div>
    <div class="lead"></div>
  </div>
{/if}

<style>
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
  .head:hover {
    background: var(--color-gray-4);
  }
  .title {
    color: var(--color-gray-10);
    font-weight: var(--text-s-weight-600);
  }
  .close,
  .link {
    padding: 0;
    border: 0;
    background: none;
    font: inherit;
    cursor: pointer;
  }
  .close {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    color: var(--color-gray-8);
  }
  .close:hover {
    color: var(--color-gray-10);
  }
  .link {
    color: var(--color-accent-ink);
  }
  .link:hover {
    text-decoration: underline;
  }
  .spacer,
  .grow {
    flex: 1;
    min-width: 0;
  }
  .grow {
    overflow: hidden;
    text-overflow: ellipsis;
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
  .search-bar {
    flex-shrink: 0;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    height: var(--mock-about-search);
    padding: 0 var(--space-4);
    border-bottom: var(--line-hair) solid var(--color-line-thin);
  }
  .search {
    flex: 1;
    min-width: 0;
    height: var(--part-input-height);
    padding: 0 var(--part-input-pad-x);
    background: var(--color-gray-0);
    border: var(--line-hair) solid var(--color-gray-6);
    border-radius: var(--radius-1);
    color: var(--color-gray-9);
    font: inherit;
    outline: none;
  }
  .search::placeholder {
    color: var(--color-gray-7);
  }
  .search:focus {
    border-color: var(--color-gray-8);
  }
  .hd,
  .row {
    width: 100%;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    height: var(--size-row);
    white-space: nowrap;
  }
  .hd {
    padding: 0 var(--space-3);
    border: 0;
    border-bottom: var(--line-hair) solid var(--color-line-thin);
    background: var(--color-gray-4);
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .hd:hover {
    box-shadow: inset 0 0 0 var(--line-hair) var(--color-gray-8);
  }
  .row {
    padding: 0 var(--space-4) 0 var(--mock-about-indent);
    border-bottom: var(--line-hair) solid var(--color-line-row);
  }
  .key {
    flex-shrink: 0;
  }
  .where {
    margin-left: var(--space-2);
  }
  .keyset {
    flex-shrink: 0;
    height: 100%;
    padding: 0 0 0 var(--space-1);
    border: 0;
    background: none;
    color: var(--color-gray-8);
    font-size: inherit;
    cursor: pointer;
  }
  .keyset:hover {
    color: var(--color-gray-10);
  }
  .keyset.waiting {
    color: var(--color-accent-ink);
    font-family: var(--font-sans);
  }
  .dim {
    color: var(--color-gray-7);
  }
  .notice {
    flex-shrink: 0;
    color: var(--color-accent-ink);
  }
  .small {
    flex-shrink: 0;
  }
  .foot {
    flex-shrink: 0;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    height: var(--part-dialog-foot);
    padding: 0 var(--space-4);
    border-top: var(--line-hair) solid var(--color-gray-6);
  }
</style>
