<!-- The settings of an outside device, under the name rows of ParamsPanel: the port (gray.8 with 「（つながっていません）」
     while it is not there; the song keeps it), 「チャンネル」 1–16 and 「早めに出す」 0–500 ms (typed with NumberField; one step
     「外の機械の設定を変える」 each), 「外の音を録る準備」 (the first of the two steps of recording the device's sound back; R is the second),
     and that its sound is not in an export or a freeze. Nothing while counting in or recording. -->
<script lang="ts">
  import { OUTSIDE_EARLY_MAX_MS, type OutsideView } from "../../bridge";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import Button from "../../parts/Button.svelte";
  import NumberField from "../../parts/NumberField.svelte";
  import { readWhole } from "./outside";

  let { track, view }: { track: number; view: OutsideView } = $props();

  const busy = $derived(current.state!.transport.state === "recording" || current.state!.transport.state === "countIn");
  const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

  function set(channel: number, earlyMs: number): void {
    if (busy || (channel === view.channel && earlyMs === view.earlyMs)) return;
    send({ type: "setOutside", track, channel, earlyMs });
  }
</script>

<div class="outside" data-test="outside-panel">
  <div class="row">
    <span class="m-lbl name">{t("outside.port")}</span>
    <span class="port" class:missing={!view.connected} data-test="outside-port">{view.connected ? view.name : t("outside.missing", { name: view.name })}</span>
  </div>
  <div class="row">
    <span class="m-lbl name">{t("outside.channel")}</span>
    <NumberField
      value={t("outside.channelValue", { channel: view.channel + 1 })}
      parse={(s) => readWhole(s, 1, 16)}
      step={(v, d) => String(clamp(v + d, 1, 16))}
      commit={(v) => set(v - 1, view.earlyMs)}
      reject={() => {}}
      label={t("outside.channel")}
      chars={3}
      test="outside-channel"
      disabled={busy}
    />
  </div>
  <div class="row">
    <span class="m-lbl name">{t("outside.early")}</span>
    <NumberField
      value={String(view.earlyMs)}
      parse={(s) => readWhole(s, 0, OUTSIDE_EARLY_MAX_MS)}
      step={(v, d) => String(clamp(v + d, 0, OUTSIDE_EARLY_MAX_MS))}
      commit={(v) => set(view.channel, v)}
      reject={() => {}}
      label={t("outside.early")}
      chars={4}
      test="outside-early"
      disabled={busy}
    />
    <span class="m-lbl">{t("outside.earlyUnit")}</span>
  </div>
  <span class="m-lbl note">{t("outside.earlyHint")}</span>
  <div class="prepare">
    <span><Button disabled={busy} onclick={() => send({ type: "prepareOutsideRecording", track })} test="outside-prepare">{t("button.prepareOutside")}</Button></span>
    <span class="m-lbl note">{t("outside.prepareHint")}</span>
  </div>
  <span class="m-lbl note" data-test="outside-silent">{t("outside.silent")}</span>
</div>

<style>
  .outside {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-bottom: var(--line-hair) solid var(--color-line-row);
  }
  .row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .name {
    flex-shrink: 0;
    width: var(--part-param-name);
  }
  .port {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .port.missing {
    color: var(--color-gray-8);
  }
  .prepare {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }
  .note {
    white-space: normal;
  }
</style>
