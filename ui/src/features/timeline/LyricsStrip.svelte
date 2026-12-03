<!-- The line being sung, under the input meter (spec 3 V1): while playing, counting in and recording, when the song has lines and
     「表示 ▸ 再生中に歌詞を大きく出す」 is on (Rust decides it: `layout.lyricsStrip`, which also gives it its height size.meter.slim). The line is
     text.l in gray.8, its characters up to the play position in accent.ink (one at a time, linearly in time to the next line's start); the next
     line small on the right. Before the first line it shows the first one, nothing lit; after the last one ended, nothing.
     The position is read each frame, but the page changes only when a character lights or the line changes: one span's class, so WebKit
     repaints that character's box (no layout), in a band of its own between the top band and the arrange. -->
<script lang="ts">
  import { onMount } from "svelte";
  import { clockOffsetUs } from "../../bridge";
  import { current } from "../../state/app.svelte";
  import { t } from "../../text";
  import { mapOf } from "../../time/bars";
  import { characters, lyricsAt, type LyricsNow } from "./lyrics";
  import { shownTick } from "../../time/position";

  const lyrics = $derived(current.state?.timeline.lyrics ?? []);
  const chars = $derived(lyrics.map((l) => characters(l.text)));
  const counts = $derived(chars.map((c) => c.length));

  let now = $state<LyricsNow>({ line: null, next: null, lit: 0 });
  let offsetUs = 0;
  $effect(() => {
    if (!current.connected) return;
    clockOffsetUs()
      .then((us) => (offsetUs = us))
      .catch(() => {});
  });

  onMount(() => {
    let raf = requestAnimationFrame(function loop() {
      const app = current.state;
      if (app) {
        const tick = shownTick(app.transport, current.telemetry, performance.now() * 1000 + offsetUs);
        const at = lyricsAt(lyrics, counts, tick, mapOf(app.timeline));
        if (at.line !== now.line || at.next !== now.next || at.lit !== now.lit) now = at;
      }
      raf = requestAnimationFrame(loop);
    });
    return () => cancelAnimationFrame(raf);
  });

  const line = $derived(now.line === null ? null : (chars[now.line] ?? null));
  const next = $derived(now.next === null ? null : (lyrics[now.next]?.text ?? null));
</script>

<div class="strip" data-test="lyrics-strip">
  {#if line}
    <span class="line" data-test="lyrics-line">{#each line as c, i (i)}<span class:lit={i < now.lit}>{c}</span>{/each}</span>
  {/if}
  <span class="m-spacer"></span>
  {#if next !== null}
    <span class="next m-lbl" data-test="lyrics-next">{t("lyrics.next", { text: next })}</span>
  {/if}
</div>

<style>
  .strip {
    flex-shrink: 0;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: var(--space-4);
    height: var(--size-meter-slim);
    padding: 0 var(--space-3);
    background: var(--color-gray-0);
    border-bottom: var(--line-hair) solid var(--color-gray-6);
    font-size: var(--text-s-size);
    line-height: var(--text-s-line-height);
    white-space: nowrap;
    overflow: hidden;
  }
  /* The next line gives way first, then the end of this one is cut with 「…」. */
  .line {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: var(--text-l-size);
    line-height: var(--text-l-line-height);
    font-weight: var(--text-l-weight-600);
    color: var(--color-gray-8);
  }
  .lit {
    color: var(--color-accent-ink);
  }
  .next {
    flex: 0 100 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
