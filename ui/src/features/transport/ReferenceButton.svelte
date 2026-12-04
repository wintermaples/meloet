<!-- 「参考曲」 in the top band, a toggle with its ▾ (「参考曲を選ぶ…」, 「外す」), in the form of 「メトロノーム」 and its ▾.
     The toggle is usable only while the reference is ready; the ▾ always. Only intents are sent; core decides. -->
<script lang="ts">
  import type { Command, ReferenceView } from "../../bridge";
  import { menuOpened } from "../../parts/menu/openMenu";
  import { tip } from "../../parts/tipState.svelte";
  import { send } from "../../state/app.svelte";
  import { t } from "../../text";
  import ChoiceMenu from "../../parts/ChoiceMenu.svelte";

  interface Props {
    reference: ReferenceView;
  }
  let { reference }: Props = $props();

  const usable = $derived(reference.state === "ready");
  const note = $derived(
    reference.state === "missing"
      ? t("transport.referenceMissing")
      : reference.state === "unreadable"
        ? t("transport.referenceUnreadable")
        : reference.state === "loading"
          ? t("transport.referenceLoading")
          : null,
  );

  function toggle(): void {
    if (usable) send({ type: "setReference", on: !reference.on });
  }

  let open = $state(false);
  let stub = $state<HTMLButtonElement>();
  let popup = $state<HTMLElement>();
  let anchor = $state({ left: 0, top: 0 });
  const rows = $derived([
    ...(reference.file === null ? [] : [{ heading: reference.file }]),
    ...(note === null ? [] : [{ heading: note }]),
    { value: { type: "chooseReference" } as Command, label: t("transport.referenceChoose") },
    { value: { type: "removeReference" } as Command, label: t("transport.referenceRemove"), usable: reference.file !== null },
  ]);
  function pick(command: Command): void {
    send(command);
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
</script>

<div class="reference">
  <button
    class="m-btn"
    class:on={reference.on}
    aria-pressed={reference.on}
    aria-disabled={!usable}
    data-test="transport-reference"
    use:tip={note ?? t("transport.referenceTip")}
    onclick={toggle}>{t("transport.reference")}</button
  >
  <button
    class="m-btn stub"
    class:on={reference.on}
    class:open
    aria-haspopup="menu"
    aria-expanded={open}
    aria-label={t("transport.referenceMenu")}
    data-test="transport-reference-stub"
    bind:this={stub}
    onclick={() => (open = !open)}>▾</button
  >
</div>

{#if open}
  <div class="popup" style:left="{anchor.left}px" style:top="{anchor.top}px" use:toBody bind:this={popup}>
    <ChoiceMenu heading={null} label={t("transport.referenceMenu")} {rows} onpick={pick} test="reference-menu" />
  </div>
{/if}

<style>
  .reference {
    display: flex;
    flex-shrink: 0;
  }
  .m-btn.on,
  .m-btn.on:hover {
    border-color: var(--color-accent-ink);
    background: var(--color-accent);
    color: var(--color-accent-fg);
  }
  .m-btn.open {
    background: var(--color-gray-4);
    border-color: var(--color-gray-8);
    color: var(--color-gray-10);
  }
  /* The ▾: width 20, right of the toggle with no gap and one line between them, as the metronome's. */
  .stub {
    width: calc(var(--part-metronomemenu-width) - var(--line-hair));
    padding: 0;
    border-left: 0;
  }
  /* Stacking: above dialogs (30), below term tips (1000). */
  .popup {
    position: fixed;
    z-index: 40;
  }
</style>
