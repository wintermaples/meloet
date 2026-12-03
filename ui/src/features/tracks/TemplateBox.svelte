<!-- The name box of 「雛形として残す…」 (a track's, the song's) and of 「エフェクトの並びを残す…」 (a strip's), where the menu was
     opened (under the menu bar for the 「ファイル」 menu). The look of the one-field boxes (the mute set name box): the field starts with the
     track's, the strip's or the song's name, selected. Enter keeps (`keepTemplate`); Esc or leaving the field closes it without sending.
     Only one in App. -->
<script lang="ts">
  import { tick } from "svelte";
  import { TEMPLATE_NAME_MAX } from "../../bridge";
  import { send } from "../../state/app.svelte";
  import { t } from "../../text";
  import { closeTemplateBox, keepTemplateCommand, templateBox } from "./templates.svelte";
  import { charLimit } from "../../parts/charLimit";

  const open = $derived(templateBox.open);
  let name = $state("");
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
    name = open.start;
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
      const command = open ? keepTemplateCommand(open.from, name) : null;
      closeTemplateBox();
      if (command) send(command);
    } else if (e.key === "Escape") {
      closeTemplateBox();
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
        use:charLimit={TEMPLATE_NAME_MAX}
        spellcheck="false"
        autocomplete="off"
        aria-label={t("template.nameLabel")}
        data-test="template-name"
        bind:this={field}
        bind:value={name}
        onkeydown={key}
        onblur={() => closeTemplateBox()}
      />
    </div>
  </div>
{/if}

<style>
  .popup {
    position: fixed;
    z-index: 40;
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
</style>
