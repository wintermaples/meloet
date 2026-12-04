<!-- The row of the chords of the key, under the tool row (mock P10-ChordTable, option A). 24 high.
     With the scale fixed, a button for each chord of the key: pressing one sounds it while held and makes it the chord of
     the draw tool. Otherwise the row says how to get them. Disabled on drums and on a vocal clip, which have no chords to write.
     With the scale fixed, 「進行から並べる ▾」 at the right end opens the list of progressions. 「並べる」 also puts the chords
     into the 「コード」 lane, in the same step. -->
<script lang="ts">
  import { onDestroy } from "svelte";
  import { menuOpened } from "../../parts/menu/openMenu";
  import { mapOf } from "../../time/bars";
  import { term } from "../../parts/tipState.svelte";
  import { current, send } from "../../state/app.svelte";
  import { t } from "../../text";
  import { scaleName } from "../../model/format";
  import { Auditioner, fixedOr100 } from "./audition";
  import { chooseChord, chordPick } from "./chordPick.svelte";
  import { auditionKeys, keyChords, listenKeys, progressionChords, samePick, triadName, type ChordPick, type Progression, type Voicing } from "./chords";
  import { rollShowsDrums } from "../../model/drums";
  import { ChordSequence, chordMs, firstBar, progressionLane, progressionNotes } from "./progression";
  import ProgressionMenu from "./ProgressionMenu.svelte";
  import { shown } from "../../state/shown.svelte";
  import { holdPointer } from "../../state/drag.svelte";

  const app = $derived(current.state!);
  const scale = $derived(app.pianoRoll.scale);
  /** Drums, or a vocal clip. */
  const noChords = $derived(!!rollShowsDrums(app, shown.clip, shown.track) || (shown.clip !== null && shown.clip.audio !== null));
  const chords = $derived(
    keyChords(scale).map((c) => ({ pick: { kind: "key", root: c.root, triad: c.triad } satisfies ChordPick, name: triadName(c.root, c.triad) })),
  );

  const audition = new Auditioner((c) => void send(c));
  let letGo: (() => void) | null = null;
  onDestroy(() => {
    letGo?.();
    audition.stop();
  });

  function press(e: PointerEvent, pick: Extract<ChordPick, { kind: "key" }>): void {
    if (e.button !== 0) return;
    letGo = holdPointer(e.currentTarget as HTMLElement, e, {
      end: () => {
        letGo = null;
        audition.stop();
      },
    });
    chooseChord(pick);
    audition.play(auditionKeys(pick.root, pick.triad), fixedOr100(app));
  }

  // ---- 「進行から並べる ▾」 ----

  let open = $state(false);
  let opener = $state<HTMLButtonElement>();
  let popup = $state<HTMLElement>();
  let place = $state({ right: 0, top: 0, maxHeight: 0 });
  let playing = $state<Progression | null>(null);
  const sequence = new ChordSequence(
    (c) => void send(c),
    (id) => (playing = id as Progression | null),
  );
  onDestroy(() => sequence.stop());

  function placeMenu(): void {
    if (!opener) return;
    const r = opener.getBoundingClientRect();
    place = { right: window.innerWidth - r.right, top: r.bottom, maxHeight: Math.max(0, window.innerHeight - r.bottom) };
  }

  function closeList(): void {
    const hadFocus = popup?.contains(document.activeElement) ?? false;
    open = false;
    if (hadFocus) opener?.focus();
  }

  function listen(id: Progression, voicing: Voicing): void {
    if (playing === id) sequence.stop();
    else sequence.play(id, listenKeys(progressionChords(id, scale), voicing), fixedOr100(app), chordMs(app.timeline.tempoBpm));
  }

  function placeChords(id: Progression, voicing: Voicing): void {
    const clip = shown.clip;
    const map = mapOf(app.timeline);
    const first = firstBar(map, app.transport.position, clip);
    const chords = progressionChords(id, scale);
    const notes = progressionNotes(chords, first, map, fixedOr100(app), voicing);
    send({ type: "placeProgression", take: clip?.takeId ?? null, notes, chords: progressionLane(chords, first, map) });
    closeList();
  }

  function toBody(node: HTMLElement): { destroy(): void } {
    document.body.append(node);
    return { destroy: () => node.remove() };
  }

  $effect(() => {
    if (!open) return;
    placeMenu();
    window.addEventListener("resize", placeMenu);
    const forget = menuOpened(() => closeList());
    const onDown = (ev: PointerEvent) => {
      const target = ev.target as Node | null;
      if (target && (popup?.contains(target) || opener?.contains(target))) return;
      closeList();
    };
    document.addEventListener("pointerdown", onDown, true);
    return () => {
      sequence.stop();
      forget();
      window.removeEventListener("resize", placeMenu);
      document.removeEventListener("pointerdown", onDown, true);
    };
  });
  // The list is only there with the scale fixed and off drums (and off a vocal clip).
  $effect(() => {
    if (open && (!scale.lock || noChords)) open = false;
  });
</script>

<div class="chords" class:unusable={noChords} aria-disabled={noChords || undefined} data-test="pr-chord-row">
  {#if noChords}
    <span class="name">{t("pr.keyChords")}</span>
  {:else}
    <span class="m-lbl name"
      ><span use:term={"調の和音"}>{t("pr.keyChords")}</span>{#if scale.lock}{" "}<span class="m-num">{scaleName(scale.root, scale.mode)}</span>{/if}</span
    >
    {#if scale.lock}
      <div class="buttons">
        {#each chords as chord (chord.name)}
          {@const on = samePick(chordPick.pick, chord.pick)}
          <button
            class="m-btn m-num chord"
            class:on
            aria-pressed={on}
            onpointerdown={(e) => press(e, chord.pick)}
            onclick={() => chooseChord(chord.pick)}
            data-test="pr-key-chord">{chord.name}</button
          >
        {/each}
      </div>
      <span class="m-spacer"></span>
      <button
        class="m-btn"
        class:on={open}
        aria-haspopup="listbox"
        aria-expanded={open}
        bind:this={opener}
        onclick={() => (open = !open)}
        data-test="pr-progression-open">{t("pr.progressionOpen")}</button
      >
    {:else}
      <span class="off" data-test="pr-key-chords-off">{t("pr.keyChordsOff")}</span>
    {/if}
  {/if}
</div>

{#if open}
  <div class="popup" use:toBody bind:this={popup} style:right="{place.right}px" style:top="{place.top}px" style:max-height="{place.maxHeight}px">
    <ProgressionMenu {scale} {playing} onlisten={listen} onplace={placeChords} />
  </div>
{/if}

<style>
  .chords {
    height: var(--size-row);
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 0 var(--space-3);
    background: var(--color-gray-3);
    border-bottom: var(--line-hair) solid var(--color-gray-6);
    white-space: nowrap;
    overflow: hidden;
  }
  .name {
    flex-shrink: 0;
  }
  .unusable .name {
    color: var(--color-gray-7);
  }
  .buttons {
    display: flex;
    gap: var(--space-1);
  }
  .chord {
    height: var(--part-toggle-size);
    min-width: var(--space-6);
    padding: 0 var(--space-1);
  }
  .chord.on,
  .chord.on:hover {
    border-color: var(--color-accent-ink);
    background: var(--color-accent);
    color: var(--color-accent-fg);
  }
  .m-btn.on {
    border-color: var(--color-accent-ink);
    background: var(--color-accent);
    color: var(--color-accent-fg);
  }
  /* Stacking: the same as the lists of the 「選んだノート」 panel. */
  .popup {
    position: fixed;
    z-index: 40;
    max-width: 100vw;
    display: flex;
    flex-direction: column;
  }
  .off {
    color: var(--color-gray-7);
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
