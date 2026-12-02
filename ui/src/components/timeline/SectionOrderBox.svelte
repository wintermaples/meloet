<!-- The box of 「並べかえの試し聞き」 (spec 3, round 14 K1): the sections in a small row, each a box with its name and 「×2」 when it
     comes twice. A press chooses a box; the buttons move it, repeat it and take it out, and the names under the row put a section in
     after it. 「聞く」 plays the song in that order from the chosen box without changing it (the box that sounds is lit; 「止める」 ends
     it); 「この順にする」 makes it the song, as one step. The row itself is the screen's: nothing of it is kept. A press outside does not
     close it (the play line is watched while it is open): 「閉じる」 and Esc do. The look of the small windows. -->
<script lang="ts">
  import { SECTION_ORDER_MAX } from "../../bridge";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import Button from "../Button.svelte";
  import {
    boxColor,
    entryOfFlat,
    flatOrder,
    flatStart,
    movedEntry,
    orderUsable,
    pruned,
    retimed,
    sameOrder,
    TIMES_MAX,
    type OrderEntry,
  } from "./sectionLane";
  import { closeSectionOrder, sectionOrder, sectionOrderBack, showHeardOrder } from "./sectionOrder.svelte";

  const lane = $derived(current.state?.timeline.sections ?? null);
  const boxes = $derived(lane?.boxes ?? []);
  const transport = $derived(current.state?.transport.state ?? "stopped");
  const busy = $derived(transport === "recording" || transport === "countIn");
  const heard = $derived(lane?.heard ?? null);

  let popup = $state<HTMLElement>();
  let left = $state(0);

  const entries = $derived(sectionOrder.entries);
  const chosen = $derived(Math.min(sectionOrder.chosen, entries.length - 1));
  const usable = $derived(!busy && orderUsable(boxes, entries, SECTION_ORDER_MAX));
  const same = $derived(sameOrder(boxes, entries));
  const sounding = $derived(heard && current.heardEntry !== null ? entryOfFlat(entries, current.heardEntry) : -1);
  const nameOf = (marker: number) => boxes.find((b) => b.marker === marker)?.name ?? "";
  const colorOf = (marker: number) => boxColor(boxes.find((b) => b.marker === marker)?.color ?? null);

  function toBody(node: HTMLElement): { destroy(): void } {
    document.body.append(node);
    return { destroy: () => node.remove() };
  }

  // What is heard always has its box: the way to see it and to end it.
  $effect(() => {
    if (!heard) sectionOrder.shut = false;
    if (!heard || sectionOrder.open || sectionOrder.shut) return;
    const r = document.querySelector('[data-test="sections-order"]')?.getBoundingClientRect();
    showHeardOrder(heard.order, { x: r?.left ?? 0, y: r?.bottom ?? 0 });
  });

  // A step in between took a section away: its boxes go. With no section left there is nothing to put in order.
  $effect(() => {
    if (!sectionOrder.open) return;
    if (boxes.length === 0) {
      closeSectionOrder();
      return;
    }
    const kept = pruned(sectionOrder.entries, boxes);
    if (kept.length !== sectionOrder.entries.length) sectionOrder.entries = kept;
  });

  $effect(() => {
    const at = sectionOrder.open;
    if (!at) return;
    left = at.x;
    queueMicrotask(() => {
      const width = popup?.offsetWidth ?? 0;
      if (left + width > window.innerWidth) left = Math.max(0, window.innerWidth - width);
    });
  });

  /** The row changed: what is heard is not it any more. */
  function put(next: OrderEntry[], pick: number): void {
    if (heard) send({ type: "endHearSections" });
    sectionOrder.entries = next;
    sectionOrder.chosen = Math.max(0, Math.min(pick, next.length - 1));
  }
  const move = (by: number) => put(movedEntry(entries, chosen, by), chosen + by);
  const retime = (by: number) => put(retimed(entries, chosen, by), chosen);
  const remove = () => put(entries.filter((_, i) => i !== chosen), chosen);
  function add(marker: number): void {
    const at = entries.length === 0 ? 0 : chosen + 1;
    put([...entries.slice(0, at), { marker, times: 1 }, ...entries.slice(at)], at);
  }

  function hear(): void {
    if (heard) send({ type: "endHearSections" });
    else send({ type: "hearSections", order: flatOrder(entries), from: flatStart(entries, Math.max(0, chosen)) });
  }
  function apply(): void {
    const order = flatOrder(entries);
    closeSectionOrder();
    send({ type: "reorderSections", order });
  }
</script>

{#if sectionOrder.open}
  <div class="popup" style:left="{left}px" style:top="{sectionOrder.open.y}px" use:toBody bind:this={popup} data-test="section-order">
    <div class="window" role="presentation">
      <div class="line">
        <span class="m-name">{t("sections.orderTitle")}</span>
        <span class="end"><Button onclick={sectionOrderBack} test="section-order-close">{t("sections.close")}</Button></span>
      </div>
      <div class="order" data-test="section-order-row">
        {#each entries as e, i (i)}
          <button
            type="button"
            class="entry m-focus-in"
            class:chosen={i === chosen}
            class:sounding={i === sounding}
            style:border-left-color={colorOf(e.marker)}
            aria-pressed={i === chosen}
            onclick={() => (sectionOrder.chosen = i)}
            data-test="section-order-entry"
            >{nameOf(e.marker)}{#if e.times > 1}<span class="m-num times">{t("sections.times", { count: e.times })}</span>{/if}</button
          >
        {/each}
      </div>
      <div class="line">
        <Button disabled={busy || chosen <= 0} onclick={() => move(-1)} test="section-order-earlier">{t("sections.earlier")}</Button>
        <Button disabled={busy || chosen < 0 || chosen >= entries.length - 1} onclick={() => move(1)} test="section-order-later">{t("sections.later")}</Button>
        <Button disabled={busy || chosen < 0 || entries[chosen]!.times <= 1} onclick={() => retime(-1)} test="section-order-fewer">{t("sections.fewer")}</Button>
        <Button disabled={busy || chosen < 0 || entries[chosen]!.times >= TIMES_MAX} onclick={() => retime(1)} test="section-order-more">{t("sections.more")}</Button>
        <Button disabled={busy || chosen < 0} onclick={remove} test="section-order-remove">{t("sections.remove")}</Button>
      </div>
      <div class="line wrap">
        <span class="m-lbl">{t("sections.add")}</span>
        {#each boxes as b (b.marker)}
          <Button disabled={busy} onclick={() => add(b.marker)} test="section-order-add">{b.name}</Button>
        {/each}
      </div>
      <div class="line buttons">
        <Button disabled={!usable && !heard} on={heard !== null} onclick={hear} test="section-order-hear">{t(heard ? "sections.stop" : "sections.hear")}</Button>
        <Button primary disabled={!usable || same} onclick={apply} test="section-order-apply">{t("sections.apply")}</Button>
      </div>
    </div>
  </div>
{/if}

<style>
  .popup {
    position: fixed;
    z-index: 40;
  }
  .window {
    box-sizing: border-box;
    min-width: var(--size-shelf);
    max-width: calc(2 * var(--size-shelf));
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-3);
    background: var(--color-gray-3);
    border: var(--line-hair) solid var(--color-gray-8);
  }
  .line {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .line.wrap {
    flex-wrap: wrap;
  }
  .end {
    margin-left: auto;
  }
  .buttons {
    justify-content: flex-end;
  }
  .order {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
    padding: var(--space-1);
    background: var(--color-gray-2);
    border: var(--line-hair) solid var(--color-line-thin);
  }
  .entry {
    box-sizing: border-box;
    height: var(--part-toggle-size);
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    padding: 0 var(--space-2);
    background: var(--color-gray-4);
    border: var(--line-hair) solid var(--color-line-thin);
    border-left: var(--line-mark) solid var(--color-gray-7);
    color: var(--color-gray-10);
    font: inherit;
    white-space: nowrap;
    cursor: default;
  }
  .entry.chosen {
    border-top-color: var(--color-accent-ink);
    border-right-color: var(--color-accent-ink);
    border-bottom-color: var(--color-accent-ink);
  }
  .entry.sounding {
    background: var(--color-gray-5);
  }
  .times {
    color: var(--color-gray-8);
  }
</style>
