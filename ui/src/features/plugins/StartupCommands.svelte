<!-- Sound settings ▸ advanced settings ▸ startup commands: programs meloet starts as its children when it starts and ends
     when it ends (crates/meloet-protocol/src/startup_commands.rs). No mock: the same box and heading as 「プラグインの場所」.
     Each command has two lines: the command and 「今すぐ動かす」「外す」; Linux / Windows (Wine), the wait and its state.
     The command is sent when its edit is decided (Enter or leaving the box), not on each key; Esc puts it back. -->
<script lang="ts">
  import { STARTUP_WAIT_MAX_S, type PluginsView, type StartupCommandView } from "../../bridge";
  import { send } from "../../state/app.svelte";
  import { t } from "../../text";
  import Button from "../../parts/Button.svelte";
  import NumberField from "../../parts/NumberField.svelte";
  import { readWaitS, startupStateText } from "../../model/loading";

  let { plugins, open, ontoggle }: { plugins: PluginsView; open: boolean; ontoggle: () => void } = $props();

  const list = $derived(plugins.startupCommands);
  const clampWait = (s: number) => Math.max(0, Math.min(STARTUP_WAIT_MAX_S, Math.round(s)));

  function set(c: StartupCommandView, change: Partial<Pick<StartupCommandView, "line" | "wine" | "waitS">>): void {
    const next = { line: c.line, wine: c.wine, waitS: c.waitS, ...change };
    if (next.line === c.line && next.wine === c.wine && next.waitS === c.waitS) return;
    send({ type: "setStartupCommand", id: c.id, ...next });
  }

  /** The text being typed into a command's box, by its id; only while the box has the focus. */
  let drafts = $state<Record<number, string>>({});
  function decideLine(c: StartupCommandView): void {
    const draft = drafts[c.id];
    delete drafts[c.id];
    if (draft === undefined || draft.trim() === "") return;
    set(c, { line: draft });
  }
  function lineKey(ev: KeyboardEvent, c: StartupCommandView | null): void {
    if (ev.isComposing || ev.ctrlKey || ev.metaKey || ev.altKey || ev.shiftKey) return;
    if (ev.key === "Enter") {
      ev.preventDefault();
      ev.stopPropagation();
      if (c) (ev.currentTarget as HTMLInputElement).blur();
      else add();
    } else if (ev.key === "Escape" && c) {
      // The key handler takes the focus away next; the box goes back to the command as it was.
      drafts[c.id] = c.line;
    }
  }

  // ---- The line that adds one ----
  let newLine = $state("");
  let newWine = $state(false);
  let newWait = $state(0);
  function add(): void {
    if (newLine.trim() === "") return;
    send({ type: "addStartupCommand", line: newLine, wine: newWine && plugins.wineUsable, waitS: newWait });
    newLine = "";
  }
</script>

{#snippet choices(wine: boolean, pick: (wine: boolean) => void, test: string)}
  <span class="choices">
    <Button on={!wine} onclick={() => pick(false)} test="{test}-linux">{t("startup.linux")}</Button>
    <Button on={wine} disabled={!plugins.wineUsable} onclick={() => pick(true)} test="{test}-wine">{t("startup.wine")}</Button>
  </span>
{/snippet}

{#snippet wait(value: number, commit: (s: number) => void, test: string)}
  <span class="wait">
    <span class="m-lbl">{t("startup.wait")}</span>
    <NumberField
      value={String(value)}
      parse={readWaitS}
      step={(v, d) => String(clampWait(v + d))}
      commit={(v) => commit(clampWait(v))}
      reject={() => {}}
      label={t("startup.wait")}
      chars={3}
      test="{test}-wait"
    />
    <span class="m-lbl">{t("startup.waitUnit")}</span>
  </span>
{/snippet}

<div class="startup" data-test="startup-commands">
  <button type="button" class="hd m-focus-in" onclick={ontoggle} aria-expanded={open} data-test="startup-head">
    <span class={open ? "m-hi" : "m-lbl"}>{open ? "▾" : "▸"}</span>
    <span class="m-hi name">{t("startup.title")}</span>
    <span class="m-num m-lbl">{list.length}</span>
  </button>
  {#if open}
    <div class="note" data-test="startup-note">{t("startup.note")}</div>
    {#each list as c (c.id)}
      {@const stateText = startupStateText(c.state)}
      <div class="command" data-test="startup-command">
        <div class="line">
          <input
            class="field mono"
            type="text"
            spellcheck="false"
            autocomplete="off"
            aria-label={t("startup.line")}
            value={drafts[c.id] ?? c.line}
            onfocus={() => (drafts[c.id] = c.line)}
            oninput={(ev) => (drafts[c.id] = ev.currentTarget.value)}
            onblur={() => decideLine(c)}
            onkeydown={(ev) => lineKey(ev, c)}
            data-test="startup-line"
          />
          <Button disabled={c.state.kind === "running"} onclick={() => send({ type: "runStartupCommand", id: c.id })} test="startup-run"
            >{t("button.runNow")}</Button
          >
          <Button onclick={() => send({ type: "removeStartupCommand", id: c.id })} test="startup-remove">{t("button.remove")}</Button>
        </div>
        <div class="line">
          {@render choices(c.wine, (wine) => set(c, { wine }), "startup")}
          {@render wait(c.waitS, (waitS) => set(c, { waitS }), "startup")}
          <span
            class="state"
            class:running={c.state.kind === "running"}
            class:failed={c.state.kind === "startFailed" || c.state.kind === "unsupported"}
            data-test="startup-state">{stateText}</span
          >
        </div>
      </div>
    {/each}
    <div class="command add" data-test="startup-add-line">
      <div class="line">
        <input
          class="field mono"
          type="text"
          spellcheck="false"
          autocomplete="off"
          placeholder={t("startup.line")}
          aria-label={t("startup.line")}
          bind:value={newLine}
          onkeydown={(ev) => lineKey(ev, null)}
          data-test="startup-new-line"
        />
      </div>
      <div class="line">
        {@render choices(newWine && plugins.wineUsable, (wine) => (newWine = wine), "startup-new")}
        {@render wait(newWait, (s) => (newWait = s), "startup-new")}
        <span class="m-spacer"></span>
        <Button disabled={newLine.trim() === ""} onclick={add} test="startup-add">{t("button.addStartup")}</Button>
      </div>
    </div>
  {/if}
</div>

<style>
  .startup {
    display: flex;
    flex-direction: column;
    background: var(--color-gray-3);
    border: var(--line-hair) solid var(--color-gray-6);
    white-space: nowrap;
  }
  .hd {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    height: var(--size-row);
    padding: 0 var(--space-3);
    border: 0;
    background: var(--color-gray-4);
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .hd:hover {
    box-shadow: inset 0 0 0 var(--line-hair) var(--color-gray-8);
  }
  .name {
    flex: 1;
    min-width: 0;
  }
  .note {
    padding: var(--space-2) var(--space-3);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    color: var(--color-gray-8);
    white-space: normal;
  }
  .command {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding: var(--space-2) var(--space-3);
    border-bottom: var(--line-hair) solid var(--color-line-row);
  }
  .command.add {
    border-bottom: 0;
  }
  .line {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }
  .field {
    flex: 1;
    min-width: 0;
    box-sizing: border-box;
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
  .mono {
    font-family: var(--font-mono);
  }
  .choices {
    display: inline-flex;
    gap: var(--space-1);
    flex-shrink: 0;
  }
  .wait {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    flex-shrink: 0;
  }
  /* A reason it could not start may be long: it wraps. */
  .state {
    flex: 1;
    min-width: 0;
    white-space: normal;
    color: var(--color-gray-8);
  }
  .state.running {
    color: var(--color-gray-10);
  }
  .state.failed {
    color: var(--color-rec);
  }
</style>
