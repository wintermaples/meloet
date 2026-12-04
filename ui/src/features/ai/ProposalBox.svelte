<!-- The box while proposals of an AI wait (`WorkspaceView.proposals`): the title, 「今の曲」 and one button for each
     proposal (what is heard), 「音量をそろえる」 and 「範囲」 with the line of the result, the parts of the proposal shown with
     「もらう」 or 「いらない」 each, and 「えらんだ N つを曲に入れる」「この案をやめる」「ぜんぶやめる」. The look of MixListenBox.svelte.
     It stands fixed at the right, just above the row of bands and the status line. Rust keeps the proposals and what is heard;
     which parts are chosen is the screen's and goes with each intent. Nothing here is a step but 「曲に入れる」. Only one in App. -->
<script lang="ts">
  import type { MixMatchOver } from "../../bridge";
  import { menuOpened } from "../../parts/menu/openMenu";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import { mapOf } from "../../time/bars";
  import ChoiceMenu from "../../parts/ChoiceMenu.svelte";
  import { mixRangeRows, mixRangeText } from "../mixer";
  import { acceptCommand, heardNow, hearCommand, hearSongCommand, partCounts, partText, proposalLevelLine, shownProposal, togglePart } from "./proposal";
  import { forgetGone, pickedOf, proposalUi, setPicked } from "./proposalUi.svelte";

  const view = $derived(current.state?.workspace.proposals ?? null);
  const song = $derived(current.state?.song ?? null);
  const library = $derived(current.state?.library ?? null);
  const timeline = $derived(current.state?.timeline ?? null);
  const shown = $derived(view ? shownProposal(view, proposalUi.looked) : null);
  const picked = $derived(shown ? pickedOf(shown) : []);
  const heard = $derived(view?.heard ?? null);
  const now = $derived(heardNow(heard));
  const accept = $derived(view && shown ? acceptCommand(view, shown, picked) : null);
  const boxes = $derived(timeline?.sections.boxes ?? []);
  const range = $derived(heard ? mixRangeText(heard.level, boxes) : "");
  const line = $derived(heard ? proposalLevelLine(heard) : null);
  const rows = $derived(heard && song && timeline ? mixRangeRows(heard.level, song.loopRange, boxes, mapOf(timeline)) : []);

  $effect(() => forgetGone(view));

  function hear(index: number): void {
    const proposal = view?.list[index];
    if (!proposal || view?.stale) return;
    proposalUi.looked = proposal.id;
    send(hearCommand(proposal, pickedOf(proposal)));
  }
  function hearSong(): void {
    const command = hearSongCommand(heard);
    if (command) send(command);
  }
  function toggle(index: number): void {
    if (!shown) return;
    const parts = togglePart(shown, picked, index);
    setPicked(shown, parts);
    // What is heard is what is chosen.
    if (now === shown.id) send(hearCommand(shown, parts));
  }

  let open = $state(false);
  let stub = $state<HTMLButtonElement>();
  let popup = $state<HTMLElement>();
  let anchor = $state({ left: 0, top: 0 });
  function pick(over: MixMatchOver): void {
    send({ type: "measureListenMix", over });
    close();
  }
  function place(): void {
    if (!stub) return;
    const r = stub.getBoundingClientRect();
    anchor = { left: r.left, top: r.bottom };
  }
  // The list is in front of dialogs, so it is put outside the .app stacking (in body), as the transport's lists are.
  function toBody(node: HTMLElement): { destroy(): void } {
    document.body.append(node);
    return { destroy: () => node.remove() };
  }
  function close(): void {
    const hadFocus = popup?.contains(document.activeElement) ?? false;
    open = false;
    if (hadFocus) stub?.focus();
  }
  $effect(() => {
    if (!open) return;
    place();
    window.addEventListener("resize", place);
    const forget = menuOpened(close);
    const onDown = (ev: PointerEvent) => {
      const target = ev.target as Node | null;
      if (target && (popup?.contains(target) || stub?.contains(target))) return;
      close();
    };
    document.addEventListener("pointerdown", onDown, true);
    return () => {
      forget();
      window.removeEventListener("resize", place);
      document.removeEventListener("pointerdown", onDown, true);
    };
  });
  $effect(() => {
    if (!heard) open = false;
  });
</script>

{#if view && shown && song && library}
  <div class="window" role="dialog" aria-label={t("proposal.title")} data-test="proposal-box">
    <div class="row">
      <span class="m-name" data-test="proposal-title">{t("proposal.title")}</span>
    </div>
    <div class="row">
      <button class="m-btn" class:on={now === null} aria-pressed={now === null} data-test="proposal-song" onclick={hearSong}
        >{t("proposal.song")}</button
      >
      {#each view.list as proposal, index (proposal.id)}
        <button
          class="m-btn"
          class:on={now === proposal.id && !view.stale}
          class:shown={now !== proposal.id && shown.id === proposal.id && !view.stale}
          aria-pressed={now === proposal.id}
          aria-disabled={view.stale}
          data-test="proposal-hear"
          onclick={() => hear(index)}>{t("proposal.name", { number: index + 1 })}</button
        >
      {/each}
      <span class="m-lbl">{t("proposal.hint")}</span>
    </div>
    {#if view.stale}
      <div class="row">
        <span class="m-lbl" data-test="proposal-stale">{t("proposal.stale")}</span>
      </div>
    {/if}
    {#if heard}
      <div class="row">
        <button
          class="m-btn"
          class:on={heard.level.matched}
          aria-pressed={heard.level.matched}
          data-test="proposal-match"
          onclick={() => send({ type: "setListenMixMatch", on: !heard.level.matched })}>{t("compare.match")}</button
        >
        <span class="m-lbl">{t("export.range")}</span>
        <button
          class="m-btn"
          class:open
          aria-haspopup="menu"
          aria-expanded={open}
          data-test="proposal-range"
          bind:this={stub}
          onclick={() => (open = !open)}>{range} ▾</button
        >
      </div>
      {#if line}
        <div class="row" data-test="proposal-level">
          {#if line.kind === "differs"}
            <span>{line.before}</span><span class="m-num amount">{line.amount}</span><span>{line.after}</span>
          {:else}
            <span>{line.text}</span>
          {/if}
        </div>
      {/if}
      {#if heard.lost > 0}
        <div class="row">
          <span class="m-lbl" data-test="proposal-lost">{t("proposal.lost", { count: heard.lost })}</span>
        </div>
      {/if}
    {/if}
    <div class="parts" data-test="proposal-parts">
      {#each shown.parts as part, index (index)}
        {@const taken = picked.includes(index)}
        <div class="row" data-test="proposal-part">
          <button
            class="m-btn take"
            class:on={taken}
            aria-pressed={taken}
            data-test="proposal-part-take"
            onclick={() => toggle(index)}>{t(taken ? "proposal.take" : "proposal.leave")}</button
          >
          <span class="what">{partText(part, song, library)}</span>
          {#each partCounts(part) as piece (piece)}
            <span class="m-lbl">{piece}</span>
          {/each}
          {#if !part.heard}
            <span class="m-lbl" data-test="proposal-part-unheard">{t("proposal.notHeard")}</span>
          {/if}
        </div>
      {/each}
    </div>
    <div class="row">
      <button class="m-btn" aria-disabled={accept === null} data-test="proposal-accept" onclick={() => accept && send(accept)}
        >{t("proposal.accept", { count: picked.length })}</button
      >
      {#if view.list.length > 1}
        <button class="m-btn" data-test="proposal-drop-one" onclick={() => send({ type: "dropProposals", proposal: shown.id })}
          >{t("proposal.dropOne")}</button
        >
      {/if}
      <button class="m-btn" data-test="proposal-drop-all" onclick={() => send({ type: "dropProposals", proposal: null })}
        >{t("proposal.dropAll")}</button
      >
    </div>
  </div>
  {#if open}
    <div class="popup" style:left="{anchor.left}px" style:top="{anchor.top}px" use:toBody bind:this={popup}>
      <ChoiceMenu heading={null} label={t("export.range")} {rows} onpick={pick} test="proposal-range-menu" />
    </div>
  {/if}
{/if}

<style>
  .window {
    position: fixed;
    z-index: 40;
    right: var(--space-3);
    bottom: calc(var(--size-status) + var(--size-bandrow) + var(--space-2));
    min-width: var(--part-list-width);
    max-width: calc(100vw - 2 * var(--space-3));
    width: max-content;
    display: flex;
    flex-direction: column;
    background: var(--color-gray-3);
    border: var(--line-hair) solid var(--color-gray-8);
  }
  /* Rows of buttons, like a small toolbar (MixListenBox). */
  .row {
    height: var(--size-toolbar);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: 0 var(--space-3);
    border-bottom: var(--line-hair) solid var(--color-line-row);
    white-space: nowrap;
    overflow: hidden;
  }
  .window > .row:last-child {
    border-bottom: 0;
  }
  .row > span {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* The parts scroll inside the box once there are more than eight. */
  .parts {
    max-height: calc(8 * var(--size-toolbar));
    overflow-y: auto;
    flex-shrink: 1;
  }
  .what {
    color: var(--color-gray-10);
  }
  .m-btn.on,
  .m-btn.on:hover {
    border-color: var(--color-accent-ink);
    background: var(--color-accent);
    color: var(--color-accent-fg);
  }
  .m-btn.shown,
  .m-btn.open {
    background: var(--color-gray-4);
    border-color: var(--color-gray-8);
    color: var(--color-gray-10);
  }
  .amount {
    color: var(--color-gray-10);
    font-weight: var(--text-s-weight-600);
  }
  /* Stacking: above dialogs (30), below term tips (1000). */
  .popup {
    position: fixed;
    z-index: 40;
  }
</style>
