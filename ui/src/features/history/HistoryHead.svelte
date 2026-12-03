<!-- The right side of the undo history band's heading row, after the name (mock F-History): the step count, the current step, and the undo and redo buttons.
     「型にする」 turns the row into the picker's (how many rows are picked, the name field, 「残す」 and 「やめる」); Enter in the field keeps, Esc ends. -->
<script lang="ts">
  import { MACRO_NAME_MAX } from "../../bridge";
  import { platformOf } from "../../commands/chords";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import { textParts, type TextPart } from "../../model/format";
  import { endMacroPick, macroPick, startMacroPick } from "../../state/macroPick.svelte";
  import { keepMacroCommand } from "./macros";
  import { charLimit } from "../../parts/charLimit";

  const history = $derived(current.state!.history);
  const mod = platformOf(navigator) === "mac" ? t("key.cmd") : t("key.ctrl");
  // The heading text (spec 6, "History heading"). Only the key names use the digit face (mock R11-Answers92).
  const head = $derived.by((): TextPart[] => {
    const { total, current: now, redo } = history;
    if (total === 0) return textParts("history.headEmpty", {});
    if (redo === 0) return textParts("history.headLatest", { total, current: now });
    if (now === 0) return textParts("history.headAllUndone", { total, redoKey: `${mod} ${t("key.shift")} ${t("key.undo")}` });
    return textParts("history.head", { total, current: now, redo });
  });

  const keep = $derived(keepMacroCommand(macroPick.picked, macroPick.name));

  function keepIt(): void {
    if (!keep) return;
    send(keep);
    endMacroPick();
  }

  function nameKey(e: KeyboardEvent): void {
    if (e.isComposing) return;
    if (e.key === "Enter") keepIt();
    else if (e.key === "Escape") endMacroPick();
    else return;
    e.preventDefault();
    // Neither the band's Enter (「ここまで戻す」) nor its Esc (fold the band) is meant.
    e.stopPropagation();
  }
</script>

{#if macroPick.on}
  <span class="m-lbl" data-test="history-macro-pick">{t("history.macroPick", { count: macroPick.picked.length })}</span>
  <span class="m-spacer"></span>
  <input
    class="field"
    type="text"
    use:charLimit={MACRO_NAME_MAX}
    spellcheck="false"
    autocomplete="off"
    placeholder={t("history.macroName")}
    aria-label={t("history.macroName")}
    data-test="history-macro-name"
    bind:value={macroPick.name}
    onkeydown={nameKey}
  />
  <button type="button" class="m-btn" aria-disabled={keep === null} data-test="history-macro-keep" onclick={keepIt}>{t("history.macroKeep")}</button>
  <button type="button" class="m-btn" data-test="history-macro-cancel" onclick={() => endMacroPick()}>{t("button.cancel")}</button>
{:else}
  <span class="m-lbl" data-test="history-head"
    >{#each head as part, i (i)}{#if part.hole === "redoKey"}<span class="m-num">{part.text}</span>{:else}{part.text}{/if}{/each}</span
  >
  <span class="m-spacer"></span>
  <button type="button" class="m-btn" aria-disabled={history.total === 0} data-test="history-make-macro" onclick={() => history.total > 0 && startMacroPick()}>
    {t("history.makeMacro")}
  </button>
  <button type="button" class="m-btn" aria-disabled={history.current === 0} data-test="history-undo" onclick={() => history.current > 0 && send({ type: "undo" })}>
    {t("history.undo")} <span class="m-num m-lbl">{mod} {t("key.undo")}</span>
  </button>
  <button type="button" class="m-btn" aria-disabled={history.redo === 0} data-test="history-redo" onclick={() => history.redo > 0 && send({ type: "redo" })}>
    {t("history.redo")} <span class="m-num m-lbl">{mod} {t("key.shift")} {t("key.undo")}</span>
  </button>
{/if}

<style>
  /* The name field: the one-field boxes' (the template name box), as wide as the list's name column. */
  .field {
    width: var(--mock-history-name);
    min-width: 0;
    height: var(--part-toggle-size);
    padding: 0 var(--space-1);
    background: var(--color-gray-0);
    border: var(--line-hair) solid var(--color-gray-10);
    border-radius: var(--radius-1);
    color: var(--color-gray-10);
    font: inherit;
    font-weight: var(--text-s-weight-600);
    outline: none;
  }
</style>
