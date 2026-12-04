<!-- 「何の音で下げるか」 at the head of the parameters of a compressor or a gate on a track (spec 3). The row has the height and
     the name column of a parameter row; its button says what the effect hears (「このトラック」, or the track by number and name) and opens
     the list: 「このトラック」 and every other track in the order of the tracks. A track whose sound comes from this one is disabled (Rust says
     which: SelectedInsert.keyChoices). Choosing sends SetKey, one step; not while counting in or recording, as Rust. -->
<script lang="ts">
  import type { KeyChoice, SelectedInsert } from "../../bridge";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import Button from "../../parts/Button.svelte";
  import { openContextMenu, type MenuEntry } from "../../parts/menu/contextMenuState.svelte";
  import { stripSlots } from "../../model/mix";

  /** `locked`: the effect of a frozen track; nothing is chosen. */
  let { sel, choices, locked = false }: { sel: SelectedInsert; choices: readonly KeyChoice[]; locked?: boolean } = $props();

  const app = $derived(current.state!);
  const busy = $derived(app.transport.state === "recording" || app.transport.state === "countIn");
  const track = $derived.by(() => {
    const strip = sel.insert.strip;
    return strip.kind === "track" ? (app.song.tracks.find((tr) => tr.id === strip.id) ?? null) : null;
  });
  const key = $derived(track?.slots[sel.insert.slot]?.key ?? null);
  function trackName(id: number): string {
    const tr = app.song.tracks.find((x) => x.id === id);
    return tr ? t("track.label", { number: tr.number, name: tr.name }) : "";
  }
  const shown = $derived(key === null ? t("params.keyOwn") : trackName(key));

  let box = $state<HTMLElement>();

  function open(): void {
    const r = box?.getBoundingClientRect();
    // The rows act on the effect the list was opened for, as long as it is still in that slot.
    const insert = sel.insert;
    const id = stripSlots(app.song, insert.strip)?.[insert.slot]?.id;
    const choose = (source: number | null) => {
      const now = stripSlots(current.state!.song, insert.strip)?.[insert.slot];
      if (now && now.id === id && source !== now.key) send({ type: "setKey", insert, source });
    };
    const entries: MenuEntry[] = [
      { kind: "row", label: "params.keyOwn", checked: key === null, usable: true, run: () => choose(null) },
      { kind: "separator" },
      ...choices.map(
        (c): MenuEntry => ({
          kind: "row",
          label: "params.key",
          text: trackName(c.track),
          checked: key === c.track,
          usable: c.usable,
          hint: c.usable ? undefined : t("params.keyLoop"),
          run: () => choose(c.track),
        }),
      ),
    ];
    openContextMenu(r?.left ?? 0, r?.bottom ?? 0, entries);
  }
</script>

<div class="row" data-test="param-key">
  <span class="name">{t("params.key")}</span>
  <div class="control" bind:this={box}>
    <Button on={key !== null} disabled={busy || locked} onclick={open} test="param-key-button">
      <span class="choice">{t("params.keyChoice", { name: shown })}</span>
    </Button>
  </div>
  <span class="mark" aria-hidden="true"></span>
</div>

<style>
  /* A parameter row (ParamRow): 8 left and right, gap 8, a line.row line below; nothing to choose with ↑ ↓, nothing to automate. */
  .row {
    height: var(--part-param-height);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-2);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    white-space: nowrap;
  }
  .name {
    width: var(--part-param-name);
    flex-shrink: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .control {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
  }
  .control :global(button) {
    max-width: 100%;
  }
  .choice {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .mark {
    width: var(--part-param-automation);
    flex-shrink: 0;
  }
</style>
