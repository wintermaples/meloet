<!-- The note box of 「AI に見せる…」, where the menu was opened (under the menu bar for the 「編集」 menu and the
     command palette). The look of the one-field boxes (the template name box). Enter shows what is selected to the AI with the
     note (`pointForAi`; an empty note is fine); Esc or leaving the field closes it without sending. Only one in App. -->
<script lang="ts">
  import { tick } from "svelte";
  import { AI_NOTE_MAX } from "../../bridge";
  import { send } from "../../state/app.svelte";
  import { charLimit } from "../../parts/charLimit";
  import { t } from "../../text";
  import { aiPointBox, closeAiPointBox, pointCommand } from "./aiPoint.svelte";

  const open = $derived(aiPointBox.open);
  let note = $state("");
  let at = $state({ x: 0, y: 0 });
  let popup = $state<HTMLElement>();
  let field = $state<HTMLInputElement>();

  function toBody(node: HTMLElement): { destroy(): void } {
    document.body.append(node);
    return { destroy: () => node.remove() };
  }

  let was: typeof open = null;
  $effect(() => {
    if (open === was) return;
    was = open;
    if (!open) return;
    note = open.start;
    at = open.at;
    void tick().then(() => {
      const r = popup?.getBoundingClientRect();
      if (r) at = { x: Math.max(0, Math.min(at.x, window.innerWidth - r.width)), y: Math.max(0, Math.min(at.y, window.innerHeight - r.height)) };
      field?.focus();
      field?.select();
    });
  });

  function key(e: KeyboardEvent): void {
    if (e.isComposing) return;
    if (e.key === "Enter") {
      const command = open ? pointCommand(note) : null;
      closeAiPointBox();
      if (command) send(command);
    } else if (e.key === "Escape") {
      closeAiPointBox();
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
    <div class="frame" role="presentation">
      <input
        class="field"
        type="text"
        use:charLimit={AI_NOTE_MAX}
        spellcheck="false"
        autocomplete="off"
        placeholder={t("aiPoint.noteLabel")}
        aria-label={t("aiPoint.noteLabel")}
        data-test="ai-point-note"
        bind:this={field}
        bind:value={note}
        onkeydown={key}
        onblur={() => closeAiPointBox()}
      />
    </div>
  </div>
{/if}

<style>
  .popup {
    position: fixed;
    z-index: 40;
  }
  /* The one-field box: the look of the list (spec 2 "List") with one row, as the template name box. */
  .frame {
    width: var(--part-list-width);
    display: flex;
    align-items: center;
    height: calc(var(--part-list-row) + 2 * var(--space-1));
    padding: 0 var(--space-3);
    background: var(--color-gray-3);
    border: var(--line-hair) solid var(--color-gray-8);
  }
  .field {
    flex: 1;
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
  .field::placeholder {
    color: var(--color-gray-7);
  }
</style>
