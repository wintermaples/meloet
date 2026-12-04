<!-- 「スペクトル」 and 「＋ 帯域」 of the drawn EQ (EqGraph), on the left of the row of 「プリセット ▾」. `locked`: the EQ of a frozen track; no band is added. -->
<script lang="ts">
  import type { SelectedInsert } from "../../bridge";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import Button from "../../parts/Button.svelte";
  import { freeBand } from "../../model/eq";

  let { sel, locked = false }: { sel: SelectedInsert; locked?: boolean } = $props();

  const spectrumOn = $derived(current.state!.workspace.eqSpectrum);
</script>

<Button on={spectrumOn} onclick={() => void send({ type: "setEqSpectrum", on: !spectrumOn })} test="eq-spectrum">{t("eq.spectrum")}</Button>
<Button disabled={freeBand(sel.values) === null || locked} onclick={() => void send({ type: "addEqBand", insert: sel.insert, at: null })} test="eq-add"
  >{t("eq.addBand")}</Button
>
