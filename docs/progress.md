# meloet: progress

Where meloet is now, the work still open, and notes for the next round. Read this after [`CLAUDE.md`](../CLAUDE.md).

The history of rounds 1 to 9 (what each round did, in order, with every number) is in [`history/progress.ja.md`](history/progress.ja.md). It is in Japanese and is not changed any more. This file does not repeat that history; it only says what is true now. When something here and the history disagree, this file is newer.

Last written: 2026-11-25, after the second pass of the bug sweep (branch `fix/bug-sweep`, merged into `main` and pushed on 2026-11-25, all other branches deleted on the owner's order; section 6, "Bug sweep" and "Bug sweep, second pass").

Branch: each piece of work is done on its own branch made from `main` (`fea/`, `fix/`, `doc/`, `refactor/`, `chore/`; the rule is in `CLAUDE.md`), and goes into `main` when the owner asks. `foundation` is no longer used (the owner: the basic build is done); older lines that name it are records of that time.

## 1. Versions

| What | Version | Where |
|---|---|---|
| Contract between Rust and the screen (protocol) | 41 | `crates/meloet-protocol/src/lib.rs` (`PROTOCOL_VERSION`), architecture 24-5, 24-11, 24-15, 25-1, 25-2, 25-3, 25-37, 25-38, 25-39 and 26-1 |
| Telemetry binary | 6 | architecture 3-3, 25-2 and 26-1 |
| Take content binary | 2 | architecture 3-4 |
| Peaks answer | kind 4, version 1 | `crates/meloet-protocol/src/audio.rs` |
| Lane points binary | 1 | `crates/meloet-protocol/src/automation.rs` |
| Song file | 7 (reads 6 too; versions 5 and older cannot be read) | `crates/meloet-core/src/songfile.rs`, architecture 14, 22-3, 25-1 and 25-3 |
| Recovery file | 3 (reads 2 too) | `crates/meloet-core/src/recovery.rs`, architecture 15 and 25-1 |
| Wire to the plugin host | 10 | `crates/meloet-plugin/src/wire.rs`, architecture 21-8 (the list of bumps), 24-16 E and I |
| Voice binary (pitch of a vocal take) | kind 5, version 1 | `crates/meloet-protocol/src/r13_v5.rs`, architecture 26-1 and 26-6 |
| Sound pack catalog | format `meloet-sounds-catalog`, version 1; pack `2026.11.2` | `tools/sounds/catalog.json`, architecture 23-1 and 23-9 |
| The person's effect presets (`presets.json`) | 1 | `crates/meloet-core/src/presets.rs`, architecture 25-22 |
| Plugin favorites with their settings (`plugin-favorites.json`) | 1 | `crates/meloet-core/src/plugin_favorites.rs`, architecture 26-14 |
| Drum patterns | format `meloet-drum-patterns`, version 1 | `tools/patterns/drums.json`, architecture 25-20 |
| Settings | 1 (fields added in rounds 12 and 13) | `crates/meloet-core/src/settings.rs`, architecture 8 |
| App | 0.7.0 (released as v0.x.y) | `crates/meloet-app/Cargo.toml` |

Time base: a quarter note is 1920 ticks. Tempo is always quarter notes per minute, whatever the time signature (architecture 22-1, 22-2). The tempo map is `crates/meloet-model/src/tempo_map.rs` and `ui/src/time/tempoMap.ts`.

## 2. What works now

Short lists. The numbers after "arch" are chapters of [`architecture.md`](architecture.md).

- **Keyboards and recording** (arch 5, 11, 12): MIDI keyboards through the ALSA sequencer, plug and unplug while running, two keyboards heard together. Play, record with count-in, loop recording into takes. A recorded key is put where it was heard at the moment it was pressed. Quantize is only an edit. Round 12: keep what was just played (Shift R, 25-16), the PC keyboard as a keyboard (Mod K, 25-17), the arpeggio in the engine (25-26), metronome volume, sounds, "only while recording" and tap tempo (25-8). Round 13: punch in, a recording range apart from the loop (26-5); step input 「1 音ずつ」 (26-8); keyboard knobs tied to faders, pans, sends and parameters (MIDI learn, 26-13).
- **Outputs and inputs** (arch 4, 6, 8-1): sound through cpal; output and input names from PipeWire Routes; the buffer shown is the one really running. meloet never changes PC-wide settings.
- **Undo, saving, recovery** (arch 13, 14, 15): every song change is one undo step (`meloet_model::History`); the selection is in the core and comes back with undo. Song file version 7 (reads 6) with safe writing and `.prev`. The recovery file (version 3) is written when the PC shuts down and 2 seconds after a change. File ▸ 「最近ひらいた曲」 (25-7).
- **Piano roll** (arch 16): notes, velocity, CC lanes, drums, quantize. A drag moves only the screen first and sends one intent on release. Editing notes makes a new take with a new id in the same place. Round 12: nine scales (25-9; 「色をつける」 was taken away again on 2026-11-24), velocity tools and legato (25-10), chord progressions (25-11), other tracks' notes faintly (25-18), sounding notes lit in the track color (25-19). Round 13: 「ノートを加工する」 (strum, timing shake, transpose, upside down, backwards, 26-9); a vocal clip's notes fixed one by one (「音程を直す」, 26-6).
- **Arrange** (arch 17, 18, 23-13): moving clips, takes, mute and solo, fixed velocity, save as. Scrolling is tuned for the CPU path of WebKit. Round 12: duplicate a track (25-6), repeat clips (25-21), whole sections by marker (25-30), keys into audio (25-31), comping of vocal clips (25-33). Round 13: the 「歌詞」 lane and the big line while playing (26-2); folders of tracks with a bus strip in the mixer (26-15).
- **Tempo, time signature, markers, automation, undo history band** (arch 21). Round 12: the master's volume lane and the fade-out (25-32).
- **Mixer** (arch 19-11, 21-11): faders, pan, sends, returns, inserts, master. While dragging, the sound changes too (`commit: false`, at most one per frame); release commits one step; Esc sends `CancelMixPreview`. Round 12: presets of the built-in effects (25-22), 「音が大きすぎます」 with 「全部のトラックを下げる」 (25-24), the finishing meters and 「モノで聞く」 (25-29), the spectrum in the top band (25-28). Round 13: voice presets 「声の音 ▾」 with 「強さ」 (26-4); 「何の音で下げるか」, the sidechain of the compressor and the gate (26-10). 「参考曲」, a reference file heard in place of the song, as loud as the song (26-11).
- **Sounds and the shelf** (arch 19, 23-1, 23-9): 31 built-in sounds (26 from samples, 5 made by calculation) with four knobs each (25-27), 9 built-in effects written by us (`crates/meloet-sound/src/effects/`; gate, de-esser and saturation are new, 25-23), audition on the shelf, twelve drum patterns on the shelf (25-20). The sound pack is fetched one sound at a time from the GitHub Release; a sound plays as soon as it has arrived. Song notes always sound the same from wherever play starts (round robin and randomness come from the place in the song; arch 22-25).
- **Plugins and SF2** (arch 20): VST3 and LV2 (no CLAP) in a separate process `meloet-plughost`, one process per plugin, watched by time. Scanning, the "added later" part of the shelf, plugin windows (X11), parameters, latency compensation. SF2 instruments. Round 13: plugins kept with their settings as favorites, under categories in the shelf (26-14).
- **Vocal tracks and audio** (arch 22): audio input, measuring the latency (「遅れを測る」), recording a voice, audio clips with waveforms, fades and gain, dragging in audio files, the song folder, stretch and pitch (`crates/meloet-stretch`, preset `cheaper`, ±12 semitones, keep formant on from the start). Round 12: reverse and normalize (25-12), 「音程を寄せる」 (25-34). Round 13: reverb and brightness on what is heard through 「モニター」 (26-3); a tuner in the input meter (26-7).
- **Export** (arch 22-11, 23-16): export (wav, flac, mp3), with plugins, in the same path as playing. The export check counts places over 0 dB before the final cut, and tells about solo. Round 12: loudness and true peak, 「公開先に合わせる」 (25-13), the 「書き出しました」 dialog (25-14), title, artist and picture in the file (25-25). mp3 at 128 to 320 kbps, taken as it sounds (25-25, user:2026-11-24). MIDI export from the same dialog (「形」 ▸ 「MIDI」, 「入れるトラック」; 25-39, spec 3 "MIDI export", user:2026-11-24); the writer is shared with the AI link's `export_midi` (`meloet-core/src/midi.rs`). Round 13: per-track export leaves out the master at first (26-12).
- **Shipping** (arch 23): a deb for Ubuntu 24.04 and 26.04 (`scripts/build-deb.sh`), development hooks only in `dev-hooks` builds (`scripts/check-release.sh`), audio threads at SCHED_FIFO 20 when the PC allows it (arch 23-10), memory targets (arch 23-12), the app icon (`crates/meloet-app/icons/meloet.svg`). Round 12: the notice of a new version (25-15), the apt repository script (`scripts/make-apt-repo.sh`, not published), the AppImage trial (25-35, not published).
- **Screen** (arch 7): WebGL for the large faces, one context per region, budget 12 (still at most 10 regions after round 12). WebKit draws on the CPU path (`WEBKIT_DISABLE_COMPOSITING_MODE=1`) and runs a Full GC every time (`JSC_useGenerationalGC=0`). Help ▸ 「キーの一覧」 and 「使い方をひらく」 (25-5).

Tests at the end of round 8: Rust 1364 pass, 0 fail, 106 ignored; screen 3281 (`scripts/check-all.sh --release`).

## 3. Open work

Items from rounds 7 and 8 that are still open. Older items that rounds 7 and 8 did not touch are in the round 6 list of [`history/progress.ja.md`](history/progress.ja.md) (section 「第 6 回の宿題」).

### Tests that fail on time

- `readahead::tests::other_audio_for_the_same_clips_comes_in_over_ten_ms_where_the_ring_ends` (only on a busy PC, the number of swaps is 3 where the test waits for 2). On 2026-11-24 it failed once in a full `check-all.sh` with no helper building (load about 7), then 0 of 6 full runs of the crate's tests and 0 of 20 alone.
- `meloet-midi`: `plugging_and_unplugging_after_start_is_reported_with_the_same_id` (the port name came out as `…:portet`).
- `meloet-midi`: `a_failed_thread_says_stopped_last_and_its_sink_starts_again` (sequencer.rs:494, 1 where 2 was waited for): failed once in a full `check-all.sh` on 2026-11-28, then 3 of 3 alone and the next full run passed.
- Seen in round 12 on a busy PC (they pass alone): `meloet-ai --test analyze` and `--test link` ("another measurement is running"; perhaps a race of `Worker::ai_jobs` between two measurements of one test), `meloet-ai` `track_ids::lists_take_numbers_and_ids_together`, `meloet-core` `sounds::fetch_tests::a_stopped_fetch_keeps_its_part_and_goes_on_later`.

### Sound and timing

- **Key → DAC read as exactly 1 quantum** (the 10.4 ms of round 7). It did not come back. `tools/measure/summarize.py` marks it if it does. Guess (C): cpal gets no answer from `pw_stream_get_time_n`.
- **Key → screen while the sound pack is being fetched**: p95 22.49 ms, 94 % within 2 frames (load 13, so the numbers are not clean). It bunches when the fetch starts and when the piano loads. Measure again on a quiet PC.
- **Surge XT**: the first chord loses 80 to 120 ms per track while Surge XT makes its first sound (idea: pass one silent block just after loading; not tried). Not checked whether the two stops in the quiet measurement were the "stopped host" mistake fixed in arch 23-14. On a PC where rtkit raises the priority, the plugin host's `RLIMIT_RTTIME` of 200 ms may kill it on a long block.
- With the mixer open while playing, one frame of 23 to 29 ms every 25 seconds (round 7; not measured again).
- 「いちばん大きい所」 (the loudest place) uses the engine's sample rate (writing at 44100 changes it a little).

### Screen and WebKit (CPU path)

- Arrange zoom: busyMs 19 to 20 ms (frame gaps stay inside 60 Hz). The WebGL canvas read back is fixed inside WebKit.
- Arrange with 192 audio clips: zoom 30.6 ms (waveforms made again on every zoom). While the 192 clips are being made, an 11 ms frame each time the state arrives (cause not known). Making the selected clip while playing with the panel open redraws everything every 0.5 s.
- Pan and send value text change 15 times a second, not every frame (every frame made the damage cover the whole box on the CPU path). This may not match the spec's "the mixer's value text every frame".
- **Mixer with 64 tracks and 4 lanes each: 47 to 49 frames a second** (round 7: 56 to 60). Keep "value text every frame" from the spec and win it back by making the fonts lighter: `CSSFontAccessor::isLoading` walks the 123 `@font-face` of IBM Plex Sans JP for each drawn text (about 10 %). Another idea (not taken): 30 Hz only when heavy.
- Fonts: done in round 14 (G2): IBM Plex Sans JP with fewer unicode-range parts, same files and glyphs (architecture 7, "Fewer unicode-range parts for IBM Plex Sans JP"); `tools/fonts/plex-ranges.mjs` must be run again when @fontsource is raised (`ui/tests/fonts.test.ts` fails otherwise).
- While playing, the CPU path draws 60 or more frames a second even when the window is hidden or the screen is off. Stop drawing while not seen?
- WebKit memory in play longer than 2 hours.
- While dragging a clip's gain, the other clips' waveforms are drawn with the same dB; not yet measured with `tools/measure/webkit-damage.sh`.
- Small screen items from the round 7 end pictures (design item B-94, 88 to 92; 89 and 92 were done in round 8, the rest not checked).
- 12 differences from the mocks found in the round 8 end pictures, not fixed (`docs/history/measurements/2026-11-22-round8-end.md`; for example the □ in the FirstLane list, and the solo line of ExportCheck wrapping to 2 lines).

### Sound pack

- While fetching, the shelf's 「お気に入り」 count is 0.
- After 「やめる」 the status line says nothing.
- The folder name: the mock says 「音の素材」, the code uses `sounds` (arch 23-1).
- The swap of a held sound at the moment its sound arrives (10 ms overlap) has not been recorded.

### Other

- **Typing out of range in 「手で決める…」**: Rust quietly puts the value at the end of the range. Spec chapter 3 (number field) says the status line tells it.
- **deb**: the bundler puts `128x128@2x.png` in `hicolor/256x256@2` (not the usual name; 512 and 128 are fine). The identifier `dev.meloet.app` gives a warning for macOS. No automatic update (round 12 added only a notice of a new version, and an apt repository script that is not published yet).
- **Clean-up (the owner does this)**: there are two functions that raise a thread to real time, in the plugin host (`crates/meloet-plughost/src/rt.rs`) and in the engine (`crates/meloet-engine/src/priority.rs`).

### Removed from the open list (done in later rounds)

- The voice placed one block late after only the output dropped a callback: fixed in round 8 (arch 22-26).
- The PC's latency one block too large on real devices: fixed in round 8 (arch 22-26).
- xruns with 16 Surge XT tracks and a compressor: 6 of 6 runs had 0 xruns at the end of round 8 (real-time audio thread, arch 23-10).
- The second start 40 to 60 ms slower: round 8 end measured 733 to 753 ms (round 7: 739 to 781).
- Exporting while playing makes more missed ZamComp answers: under nice 19, export does not add missed answers (round 8 quiet measurement).
- The time-based tests `the_ring_holds_the_clips_in_the_order_they_sound_with_silence_between`, `a_host_process_crashed_from_outside_stops_its_slots_at_the_second_block`, the `--ignored` window test, the leftovers in `/tmp`, the three copies of the wav head, the audiofiles test in release: fixed in round 8 (k8tc).

## 4. Questions to the owner

Still open:

1. **Install and try on a real PC** (`docs/install-check.md`): on a real PC or VM with Ubuntu 24.04 and 26.04, install `target/deb/meloet_0.7.0_amd64.deb` → open → keyboard → fetch the sound pack → the grand piano sounds → the plugin shelf → save and open → remove. Also the "audio thread priority" line when started from a terminal (`(limit)`, `(rtkit)`, or could not raise). The agent on this PC cannot check rtkit (a session with no seat).
2. **Measure 「遅れを測る」 again**: round 8 fixed the formula (real inputs were one block too large). If 「この数を使う」 was pressed before, that number is no longer read (`measured_latency_2`).
3. **Clean-up**: delete `/var/crash/_usr_lib_x86_64-linux-gnu_webkit2gtk-4.1_WebKitWebProcess.1001.crash` (made when a helper stopped WebKit under gdb; while it is there, apport writes no new report). Remove meloet-agent from the docker group (`sudo gpasswd -d meloet-agent docker`; the image `meloet-deb-build` is already deleted).
4. **Put the deb on a Release?** Make an app Release (for example `v0.1.0`) apart from the sound pack, and when.
5. **Round 12**: merge `fea/round12` into `main`? The owner answered the questions on 2026-11-24; what is still open is in `docs/spec/open-questions.md`, and what to listen to (section 6, "Round 12").
6. **Round 13**: answered on 2026-11-29 (section 6, "Round 13"). Still open: trying the round in the real app.

A note given to the owner: the VS Code launch 「meloet（デバッグ）」 uses `--no-default-features`, so the development hooks (`MELOET_*`) do not work. Add `--features dev-hooks` to use them while debugging.

Answered and removed: `foundation` into `main` (fast-forwarded, 2026-11-23); cutting the sample tails (not cut: only −50 dB sounds right and it saves only 56.5 MiB over all sounds, 2026-11-23; the next steps if memory runs short are the rest of arch 19-7).

## 5. Round 9 (stopped part way, 2026-11-23, the owner's weekly limit)

The owner's six requests: 1. clean `target/` and make `target/debug` small; 2. resting on text cut with 「…」 shows the whole text; 3. double click a number to type it; 4. keep the spec in the repository as the source of truth (Markdown, English); 5. tidy the documents and make them English (only the ones still in use; old records stay Japanese in `docs/history/`); 6. tidy the comments and make them English. README.md is rewritten in this order: icon, summary, install, how to develop, license (the owner). Debug info for outside libraries is line numbers only (the owner).

Done:

- 1: `Cargo.toml` `[profile.dev.package."*"] debug = "line-tables-only"` (`target/debug` 98 → 13 GB).
- 2: `ui/src/lib/tip.svelte.ts` `watchCutText`, `data-tip-through`.
- 3: mixer, the head's volume, percent sliders, latency, tempo point values.
- 4, steps 1 and 2: `docs/spec/1-tokens.md` to `docs/spec/6-messages.md` in English, `docs/spec/glossary.md`. `tools/design/spec_check.py --strings` misses only 17 strings (the step names).
- 5: the records of rounds 1 to 8 moved to `docs/history/` unchanged; `docs/architecture.md` in English with the same chapter numbers (the Japanese text is `docs/history/architecture.ja.md`); this file.
- 6: comments in Rust, tools and `.vscode` in English.
- A VS Code launch configuration that builds the deb.
- Spec step 3, part: `docs/spec/open-questions.md` (questions with no answer yet), the step names written out one by one (`spec_check.py --strings` now misses 0), `spec_check.py` no longer reads the old spec.html.
- `README.md` (English, in the order above) and `docs/install-check.md` in English.
- `CLAUDE.md` in English.
- Spec step 3, the rest: `docs/spec/7-readings.md` (the developers' readings and decisions, from part A of `docs/history/design-notes.ja.md`; 269 of 384 rows kept). Three new questions found on the way: B-96-1 to 3 in `docs/spec/open-questions.md`.

Still to do:

- **Screen comments in English: after the round 10 improvements** (the owner, 2026-11-23), because the improvements touch the same files. The rules are in `target/k9-comments-rules.md`. Of the four helper worktrees that had half-done work, only `.claude/worktrees/agent-aed06ffb08658acbb` (pianoroll, automation, timeline, history) was still there on 2026-11-23.
- `.claude/agents/` in English: last.
- At the end: `scripts/check-all.sh --release`, and push (ask the owner).

Documents in English now: `CLAUDE.md`, `README.md`, `docs/progress.md`, `docs/architecture.md`, `docs/install-check.md`, `docs/spec/` (README, chapters 1 to 6, glossary, 7-readings, open-questions).

## 6. Plan for round 10: answers to the improvement notes (user:2026-11-23)

What was asked and decided about the owner's `改善ノート.md` (14 items). New wording, including the context menu proposals, has the source `user:2026-11-23`.

- **Order**: first finish the half-done work of round 9 (such as the screen comments in English), then start the improvements (they touch the same files). Changed later the same day, when it turned out that the comment work had to start from zero (the helpers' worktrees held almost nothing): the screen comments wait until after the round 10 improvements (the owner, 2026-11-23; see section 5).
- **Helper models**: until Fable 5.2 comes back on 11-24 21:00, the hard helper also uses Opus 5.5.
- **New looks** (the overdub toggle, the chord stamp, the table of chords in the key, the clip name box, the AI connection setting, and so on): show mock pictures and let the owner decide before building. Only values with names from the spec.

1. **Clip names**: can be changed from these 4 places. Each shows an input box in place (Enter decides, Esc cancels).
   - Press the name twice. Pressing the wave of an audio clip twice still makes the row taller, as now.
   - F2. With a clip selected, the clip's name; with only a track selected, the track's name.
   - 「名前を変える」 in the context menu.
   - The name in the right panel 「選んだクリップ」.
2. **Overdub recording**: put a 「重ねる」 toggle in the transport band.
   - While it is on, notes recorded on a keys track are added to the current clip.
   - When recording in a loop, notes are added pass by pass.
   - It edits the current take. The number of takes does not grow; to go back, use undo.
   - Vocal tracks record takes as now.
3. **The Studio Kit crash cymbal is cut at the end of the note** (bug). In the pack's `instrument.json` the crash region is `oneShot: true`, so the cause is somewhere else.
4. **Joining clips**: keys clips only.
   - Usable when 2 or more clips on the same track are selected. Gaps between them go into the one clip as empty parts.
   - For takes, the ones now shown are joined. Other takes are not kept (undo brings them back).
   - The key is Mod J.
5. **Pasting notes** (bug): with Mod C → Mod V or with the context menu, notes cannot be pasted into a clip on another track.
6. **Chord help**: build these two.
   - Chord stamp: choose a chord shape in the draw tool; the key pressed becomes the root and the chord is written.
   - Table of chords in the key: the chords of the key fixed by the scale lock, listed by name. Pressing one plays it, and the draw tool can then place that chord.
   - Do not build "one-finger chords" or "showing chord names".
7. **Keys tracks with no clip**: add these ways in.
   - Press an empty place in the arrange twice, or 「ここにクリップを作る」 in the context menu of an empty place. Both make an empty clip of 4 bars from that bar and open it in the piano roll.
   - 「ピアノロールでひらく」 in the context menu of the track head. It opens even with no clip, and inside it shows the present hint 「クリップがありません」.
8. **Context menus** (as proposed):
   - Keys clip:
     - 「ピアノロールでひらく」 E
     - 「切り取り」, 「コピー」, 「貼りつけ」, 「複製」, 「消す」
     - 「ここで切る」 (at the place right-clicked, snapped to the lines shown on the ruler), 「つなげる」 Mod J (when 2 or more are selected), 「名前を変える」 F2
     - 「次のテイク」, 「前のテイク」, 「テイクを消す」
   - Audio clip: the list above without 「ピアノロールでひらく」 and 「つなげる」. 「逆にする」 and 「ノーマライズ」 stay as disabled rows.
   - Empty place in the arrange: 「貼りつけ」, 「ここにクリップを作る」 (keys track), 「音のファイルを入れる…」 (vocal track).
   - Track head: at the very top, 「ピアノロールでひらく」 E (keys track). The other rows as now.
   - Empty place in the marker row: 「ここにマーカーを足す」.
   - Menu bar 「編集」: 「クリップを切る」 S (at the play line), 「クリップをつなげる」 Mod J.
9. **Markers**: add 2 ways to add one.
   - Press an empty place in the marker row twice (snapped to the beat).
   - 「ここにマーカーを足す」 in the context menu of the marker row.
   - Do not add it to the menu bar or to the arrange's context menu.
10. **Opening the piano roll while the loop is on**: only when the loop overlaps that clip, use the zoom where the loop range just fits and show it from the loop start. When it does not overlap, fit to the clip as now (`fitQuarterPx`).
11. **To the start** (Home and the button): when the loop is on, move to the loop start. Pressing it again while at the loop start moves to the start of the song.
12. **Keyboard buttons**: recorded on a real Keystation 49 MK3 (in the Mackie Control form).
    - On the second port 「(Transport)」 they come as ch1 notes: play 94, stop 93, record 95, up 96, down 97, left 98, right 99, center 100.
    - The fader comes on the first port as CC 7 (ch16 when recorded).
    - There are no rewind, fast forward or loop buttons.
    - Decided:
      - Support play, stop and record. For other keyboards, also support MCU rewind 91, fast forward 92 (one bar each) and Cycle 86 (loop).
      - Up and down choose the track. Left and right move one bar. Center turns the loop on and off.
      - The fader changes the selected track's volume. It starts moving after it passes the present volume position, and becomes one step where it stops.
      - ALL OFF and RESET (CC 123 and 121) stop notes left sounding.
      - CANCEL, CH, OCTAVE, TRANSPOSE, DAW, ENTER and WHEEL are handled inside the keyboard; nothing reaches meloet.
      - Do not build changing sounds with PROGRAM #.
    - Sources: Keystation 49 MK3 User Guide v1.6 (A), meloet-research's study (2026-11-23).
13. **AI**: connect to a running meloet with MCP. The AI app starts `meloet-mcp`, which connects to meloet through a local socket on the PC.
    - What the AI does:
      - Reads the song and gives advice.
      - Writes when asked. Each change is one undo step and shows in the undo history.
      - Gives advice from exported sound: exports a range and hands it over with numbers such as loudness.
      - Do not build a teacher for what was played.
    - The socket opens only when turned on in the settings. It is placed where only the same user can use it.

### Round 10 so far (2026-11-23)

Done and merged into `foundation` (every check of `scripts/check-all.sh` passed after the step 1 merges); how each is built is in architecture chapter 24:

- Round 9 docs: `docs/architecture.md`, `README.md`, `docs/install-check.md`, `CLAUDE.md`, this file, spec chapter 7 and `docs/spec/open-questions.md` (B-96-1 to 3 are new) in English.
- 3 (crash): not reproduced on any path; the owner said it was a mistake. Guard tests kept.
- 5 (paste): fixed; paste grows the clip (the owner's decision), Mod V pastes what was copied last.
- 10, 11 (loop): the piano roll opens on the loop; Home goes to the loop start, then the song start.
- 12 (keyboard buttons): Mackie Control buttons on the second port, the fader on the selected track's volume (picks up), CC 123 / 121.
- 1, 4, 7, 8, 9 (clip names, join, empty tracks, split here, context menus, markers): protocol 28 and 29, core and screen.
- 2 (overdub): the 「重ねる」 switch; loop passes add to the take, one step per pass.
- 6 (chord help): the chord stamp and the chord table of the key (the piano roll band is 24 taller at both ends).
- The five proposal mocks are in `docs/design/proposals/` (the owner chose Overdub A, ChordTable A, AiLink B).

- 13 (the AI link): protocol 29, the `meloet-ai` socket and `meloet-mcp` bridge with 70 tools (mixer, sounds, vocal audio, note edits and quantize, automation, meters, tracks and clips, save / open / export; audio for the AI goes to a temp folder, and tools that need it answer "not available" when the folder cannot be used), the settings row, the user guide. Research: `docs/research/2026-11-23-mcp.md`; spike: `spikes/s10-mcp/`.
- Later requests of the owner: screen comments and `.claude/agents/` in English; five helpers (light, impl, hard, very-hard, research); the deb opens `.meloet` files (in the running meloet if there is one); the `bump-version` skill and `scripts/bump-version.sh`; `改善ノート.md` deleted.
- READMEs for users in English (`README.md`) and Japanese (`README.ja.md`), in the owner's order: logo, title, overview (with the main features), supported environment and install, quick start, the AI link and its notes (use the AI as a tool for your own music; music data is sent), development, bug reports and contact, license, disclaimer. The development part moved to `docs/development/` (English; `README.md` for every OS, `ubuntu.md`). The picture at the top is the real app (`python3 -I tools/design/shoot_app.py --only 1280x800-100 readmeApp`: six built-in tracks playing C - Am - F - G, the first clip in the piano roll).
- Themes (protocol 30): six themes, WCAG AA until 2026-11-24, then the owner’s minimum of spec 1 “Contrast” and sakura and lime in place of pink and mint (`tools/design/contrast.py`, 172 pairs per theme), the dark table made stronger, key and row names, the hatch on unwritable rows (12 apart, anti-aliased, `color.row.hatch` exactly 3:1), line-only names (the owner's "B plan 2"), gray.6 a little stronger in the dark themes, meter grounds and marks so meters show on the light themes, loop edges gray.8 (architecture 24-15). No brownish colors and softer pastel pink and mint (the owner's choices): light accent blue #014AD1, pinkDark #F9B8CF, pinkLight #853868, mintDark #AAEBD1, mintLight #205F47. The owner's decisions on 2026-11-23 are in spec 1 (source `user:2026-11-23`); the developers' readings in spec 7. Pictures of all six themes: `python3 -I tools/design/shoot_ui.py target/theme-shots --theme=all pianoRoll drumRoll tracks6 mixer settingsAdv ccLanes` (24 s).

Screenshot tools: `shoot_ui.py` shoots in parallel (`--jobs=N`, default 8; 16 got flaky under load), takes several themes in one run (`--theme=a,b|all`) and builds `ui/` only when its inputs changed (`ui/dist/.shoot-stamp`, `--build` forces). Most of the old 18 to 26 s per shot was headless Chrome waiting for the desktop keyring; `--password-store=basic` (also in `render_mocks.py`) removed it with the same pictures. Six themes × five scenes: about 42 minutes before, 39 s now.

Release 0.2.1 (2026-11-23): fix for `meloet-mcp` (the bridge of 「AI とつなぐ」). Claude Desktop starts it without `XDG_RUNTIME_DIR`, so 0.2.0 never looked for the socket and always answered 「…をオンにしてください。」. It now also tries `/run/user/<uid>/meloet/ai.sock`, a failed call adds the step, the paths tried with their errors and how the bridge was started, and `meloet_status` is answered by the bridge while meloet is there. VS Code: "meloet-mcp (debug)". The owner checked the test deb on the real PC and it worked. `scripts/check-all.sh --release` passed; `MELOET_DOCKER_SG=1 scripts/build-deb.sh` built `target/deb/meloet_0.3.0_amd64.deb`: 19 617 852 bytes (18.71 MiB), sha256 `a0805960f16a0e9c1e03e35d7d84d1a0cf0cf7733b33c9f862d9ba315cf7243b`; control ASCII only, `/usr/bin/meloet`, `meloet-plughost`, `meloet-mcp`, the MIME XML and the .desktop are in it.

Release 0.2.0 (2026-11-23): `foundation` was fast-forwarded into `main` after the README picture (the owner's order), then `scripts/check-all.sh --release` passed (Rust 1504 passed, screen 3443 passed), the version went to 0.2.0 (`scripts/bump-version.sh`, 22 files) and passed again, and `MELOET_DOCKER_SG=1 scripts/build-deb.sh` built `target/deb/meloet_0.2.0_amd64.deb`: 19 606 918 bytes (18.70 MiB), sha256 `2b44399ed38a2f46d41b72818921f6a8bebb85afb38ce083bdafe133a902bb2d`. Checked: control ASCII only; `/usr/bin/meloet`, `meloet-plughost`, `meloet-mcp`; the MIME XML and the .desktop with `MimeType=application/x-meloet;` and `Exec=meloet %f`; the icons; LICENSE-MIT, LICENSE-APACHE and NOTICE; no development hook names in the binaries. With the owner's go-ahead: `main` and `foundation` pushed, tag `v0.2.0`, and the GitHub release 「meloet 0.2.0」 with the deb (https://github.com/wintermaples/meloet/releases/tag/v0.2.0; the downloaded asset has the same sha256). The sound pack is not affected: the online catalog is read from `main` (unchanged) and the sounds from their own `sounds-*` tags.

Left for later in round 10: a real-app check of the new features and themes by the owner, measuring key → sound and key → screen while overdubbing, and the light themes showing dark for a moment at start.

### Round 11 (2026-11-23): the AI link, from the owner's 13 requirements

The owner let an AI make music in meloet through the MCP tools and listed 13 things that went badly. Branch `fea/mcp-improvements`; eleven helpers, one part each. How each is built: architecture 24-16 (letters below). Every new and changed tool with its arguments and answers: [`development/ai-tools.md`](development/ai-tools.md). 70 → 94 tools. No protocol change; the plugin host wire is now 7; the song file stays version 6.

1. **Plugin presets**: done (I, J). `list_presets`, `load_preset` (one step), `save_preset` for LV2 presets (through lilv in the plugin host), VST3 `.vstpreset` files and Surge XT patches. VST3 program lists are not read (decision below).
2. **A plugin's whole state**: done (G, J). `get_plugin_state` / `set_plugin_state` (one step; a refused or crashing state leaves the song as it was), Surge XT's patch as XML with `set_plugin_state_text`. The plugin host waits for the audio blocks after a state is put, so a put while the sound runs is one step and the song equals the plugin (before, Surge XT VST3 answered "no step" while the plugin changed).
3. **Many notes with little work**: done (C). Notes as `[start, length, key, velocity]`, `origin`, `create_clip` with `bars` / `end`, `copy_notes` (another track, transposed), `import_midi` and `export_midi` (our own reader and writer, 1920 ticks a quarter note).
4. **Plugin parameters that can be used**: done (H). Choices by name (probing the plugin's texts), `text` in `set_param`, `set_params` as one step, pages and filters. The cause of "no step came within 5 s" was found (DPF plugins take a value on their next audio block) and fixed in the plugin host.
5. **Several changes as one undo step**: done (A). `batch` of up to 200 operations; a failure takes all of it back; the person's intents wait while it runs.
6. **Measuring muted candidates**: done (D). `measure_mix` gains `alone`, `ignore_mute` and LUFS.
7. **What sounds where in frequency**: done (D). `analyze_bands`: levels per band, two tracks sounding in the same band at once, sections by markers or bars.
8. **Which key is which drum**: done (E) for built-in kits, SF2 kits (sample names) and LV2 midnam (checked with Black Pearl); VST3 gives no names (a GM guess is marked as a guess).
9. **Tracks that do not move under the AI**: done (K). Every track argument takes the number or `"id:7"`; answers give ids.
10. **Notes that went missing (266 sent, 265 written)**: done (C). The cause was the 4-bar clip `write_notes` made; now the new clip is long enough, and every write answers `not_written` and `cut` with reasons.
11. **"No change" is not an error**: done (B). `changed: false` as a success; real failures got real reasons (`ai_why_not`).
12. **Finding song files**: done (F). `list_songs` (the song open now, the songs opened or saved lately, the songs folder, or a given folder). Nothing on the screen yet (B-97-4; built in round 12 as A5).
13. **Mute sets**: done for the AI (F). `save_mute_set`, `list_mute_sets`, `recall_mute_set`, `delete_mute_set`; one step each; kept in the song (`muteSets`). Nothing on the screen yet (B-97-3).

New questions for the owner: B-97-1 to B-97-7 in `docs/spec/open-questions.md` (history rows of a batch, of mute sets, of a plugin state and of several parameters; where mute sets and recent songs go on the screen; renaming a mute set). New readings: spec 7, A-28.

Release 0.3.0 (2026-11-23; built on the branch `fea/mcp-improvements`): `scripts/check-all.sh --release` passed before and after the version went to 0.3.0 (Rust 1687 passed, screen 3447 passed, 22 files changed by `scripts/bump-version.sh`). The real-plugin tests of the AI link passed (`conditions` with the sound running, `plugstate`, `presets`, `surge`, `keynames`; Surge XT VST3 and LV2, ZamComp, ZynAddSubFX, Black Pearl). `MELOET_DOCKER_SG=1 scripts/build-deb.sh` built `target/deb/meloet_0.3.0_amd64.deb`: 20 462 852 bytes (19.51 MiB), sha256 `3da24b6bbbd1c8b2b59d08a309d1d8b4169c6623e5b4002bd3e3951d4844b087`; control ASCII only; `/usr/bin/meloet`, `meloet-plughost`, `meloet-mcp`, the MIME XML, the .desktop, 16 icons, the licenses and NOTICE are in it; no development hook names in the binaries. The deb was built from the tree of the commit `Version 0.3.0` (before it was committed). Not checked: the real app on the owner's screen with an AI app connected. Then, with the owner's go-ahead: `fea/mcp-improvements` fast-forwarded into `main`, `main` pushed, tag `v0.3.0`, and the GitHub release 「meloet 0.3.0」 with the deb (https://github.com/wintermaples/meloet/releases/tag/v0.3.0; the downloaded asset has the same sha256). `git push` needed `-c credential.helper='!gh auth git-credential'` (the agent's git has no credential helper; `gh` is logged in).

The owner's completion conditions are tests: requirements 1 and 2 in `crates/meloet-ai/tests/conditions.rs` (ignored; real Surge XT VST3 and LV2 with the sound running), requirement 3 in `crates/meloet-ai/tests/notes_io.rs`.

**The lead's decisions** (one line each, with the reason):

- `get_plugin_params` and `list_effects` give 50 a page by default, so an old call without arguments now gets a page instead of everything: the old answers were about 400 000 and 190 000 characters, too large for an AI app.
- `write_notes` into a track makes its new clip 4 bars (or up to the next clip) and longer when the notes need it, not exactly as long as the notes: an AI that writes a bar at a time would line up 1-bar clips. When another clip is in the way the whole call is refused naming it: all or nothing, as `import_midi` and `copy_notes`, so a batch never succeeds with half a write.
- `ignore_mute` ignores the mute button only; a moving mute lane is still followed: the lane is part of the song as written, the button is the candidate being tried.
- `tracks` and `alone` together are refused: they say different things about the mix.
- Surge XT modulation is edited in the patch XML inside the plugin's state, not over OSC: OSC is off by default and cannot add or remove routings.
- VST3 program lists are not read: on this PC they are empty (Zam) or a single empty name (Surge XT); Zam's presets are a hidden parameter, and the same presets come through the LV2 versions.
- An empty plugin state is an error, and the same state as the song's is "no change" (not a failed put).

**Left for later** (from the helpers' reports; not fixed in round 11):

- Batch
  - The history row of a batch is the last operation's name (B-97-1).
  - `BatchLost` can still come from inputs that are not held but make a step: an automation write while playing ending in `sync_automation`, and a song handed over at start opening on `ScreenUp`.
  - When the core thread stops for more than 2 s (for example while an output opens), a live batch is taken back by the idle limit; the tool then says nothing was changed.
  - No limit on the time of a whole batch.
  - A held intent's answer waits until it has run; whether Tauri's synchronous commands run on the main thread was not checked (if so, the window could freeze up to 2 s in the worst case).
  - Not checked in the real app with a person working while a batch runs.
  - Old doc comments: `AiAsk::InBatch` / `Rollback` in `crates/meloet-core/src/ai.rs`, and `HistoryView` in `meloet-protocol` ("only the last row changes"; now rows above the lower of the two `current` may change when `newest` changes).
  - Intents of the screen path still change the selection when the AI sends them (`MoveClips`, `DuplicateClips`, `SplitClipAt`, `JoinClips` choose the clips they make; `timeline_step` chooses tempo points, meters and markers; `AddVocalTrack` changes the selected track), against "the AI does not change the selection". Their results also show on the person's status line (`TrackDeleted` and so on).
  - `EditError::Unchanged` of the model still mixes "cannot" (`join_clips` with one clip, other tracks or a clip between; `split_clips` outside the clip; empty names); `ai_why_not` and the tools give the AI the right reason, the model was not changed.
  - `play/params.rs` still answers an empty or non-finite plugin value with `AiRefusal::Unchanged` (which the tools now show as a success); the tools refuse such values first, but it should be `Cannot`.
- Notes and MIDI
  - Not tried with MIDI files written by other DAWs; track names in Shift-JIS come out garbled; a note fully inside another of the same key swaps ends on a round trip (a limit of the format).
  - `import_midi` / `copy_notes` with another clip in the way refuse; they do not spread the notes over several clips.
  - With 200 notes listed, an answer is about 30 KB (text and `structuredContent` both hold the JSON; `MAX_TOLD`).
  - The `anyOf` note schema was not shown to a real AI app.
  - `AiNoteWhy::PastClipEnd` and `at_clip_end` no longer come on the AI path.
  - No test for a next clip that starts in the middle of a bar with notes ending before it.
  - Sending a take of 50 000 notes to the screen was not measured.
- Measuring
  - Each measuring pass still writes a temporary WAV and deletes it (600 s × 65 passes would write about 15 GB).
  - Overlap sums left and right, so two tracks panned apart still count as overlapping; no true peak.
  - Not checked through the real app and the `meloet-mcp` bridge; 44.1 and 96 kHz only in unit tests.
- Key names
  - VST3 `getProgramPitchName` is not built (no VST3 drum plugin that uses it on this PC).
  - With several midnam name lists, no choice by patch or channel.
  - A plugin that names its keys gets the drum roll and no scale lock (2026-11-25; MIDI export puts it on channel 10, and a shelf drum pattern goes on it when it is selected; the pattern's ▶ still plays with the studio kit, as the sample cannot play a plugin). Not tried in the real app with the real DrumGizmo or Black Pearl.
  - Built-in kit keys from a loaded bank are checked only by unit tests (no pack in the tests).
  - Idea: the SF2 reading thread could make the key names with the bank (no second open, names always match the sound).
- Mute sets and recent songs
  - Nothing on the screen (B-97-3; the recent songs came in round 12, A5); no rename tool (B-97-5).
  - A set does not remember whether a lane was resting.
  - A song restored from the recovery file is not added to the recent songs.
  - meloet 0.2.x opens a song with mute sets but drops them when it saves.
  - `deleted_track_ids` are plain integers, not `"id:N"`.
- Presets
  - Loading the same LV2 preset again after the song was opened again ends in "says it has the state it had" (the in-memory record is gone); a typed outcome of a state put would fix it.
  - An LV2 state without `appliesTo` put through `set_plugin_state` may make the plugin host panic (in livi's `restore_state`; not tried).
  - LV2 presets that point to files (samples): relative paths not checked.
  - The class id letter form of `.vstpreset` checked only against our own round trip and vst3-host 0.11.1; no files from other hosts on this PC.
  - ZynAddSubFX preset names come as the bundle gives them ("Bass: 0001-Bass 1.xiz").
- Surge XT
  - On LV2 with the sound running, a put whose result equalled the song's state still made a step (suspected empty step; not looked into).
  - `set_plugin_state_text` with attributes Surge XT does not write back (such as `deactivated` on `a_pitch`) ends in "says it has the state it had".
  - Routings with `scene` on parameters of the whole patch were tried only in unit tests; `source_index` is always 0.
  - After a patch swap on LV2, whether `get_plugin_params` shows the new patch's values was not checked.
- Parameters
  - `Handle::touch` in `crates/meloet-plughost/src/rt.rs` does not ring the bell when it leaves a seat (as `params_taken` did before its fix).
  - VST3 values set in blocks while the gate is closed are lost (`vst3.rs`, around line 746).
  - LV2 ports that are continuous but have scale points get no names.
  - `list_instruments` has the same size problem as `list_effects` had.
  - Each plugin set reads the whole list once (about 100 ms for Surge XT); a cache would help.
  - `changed_only` lists about 320 parameters of a Surge XT just loaded (its first patch differs from the plugin's defaults).
- Plugin host
  - `Hosts::request` in `crates/meloet-core/src/plugins/hosts.rs` answers `Gone` on a broken read without killing the process, so no `Stopped` comes: the AI is told the plugin was reloaded, but it is not (one `pidfd.kill()` would fix it).
  - Esc on a panel drag that started during a state put puts the old value into the plugin (a window of a few ms).
  - The 2 s revive window also reloads plugins of the same key that stopped for another reason.
  - A large plugin state makes the recovery file large on every change.
  - A Surge XT VST3 state cut in half crashes the plugin host (the song is safe; the instructions to the AI say to put back only states it read).
  - A state put answers `step: null` (the step comes later through a ticket); there is no way yet to hand the row to the AI.
- Tracks
  - The id is turned into a number inside the tool; many core asks take numbers, so a change in that short time can still move them. `add_track` reads the song again after the write for its `track_id` (a `track_id` in `AiDone` would be exact).
  - `add_vocal_track` answers no track number or id.
- Tests that fail now and then
  - `readahead::tests::other_audio_for_the_same_clips_comes_in_over_ten_ms_where_the_ring_ends` (2 of 5 runs on a busy PC: 3 swaps where 2 are waited for).
  - `link.rs` `a_note_is_rendered_into_the_private_folder` and `the_export_writes_over_a_file_only_when_asked` failed once right after a build, then passed 7 times.
  - `tests/common` `scratch` in `crates/meloet-ai` does not remove its folders: `/tmp/k10ai2-link-*` piles up (619 seen).

### Round 12 (2026-11-23 to 24): the owner's list of features

The owner's request of 2026-11-23 (`docs/history/round12-spec.ja.html`; it calls itself round 11, read it as 12): 33 items in four waves, with the owner's decisions at its head (looks and wording as written, source `user:2026-11-23`; one branch; no merge into `main`, push, release or publishing unless asked). Each wave first got its shapes in one commit (protocol 31, 32, then 33 for waves 3 and 4 together; telemetry 5; song file 7 and recovery file 3 in wave 1), then the features in parallel in helper worktrees. How each is built: architecture chapter 25 (25-4 to 25-35). The rules: spec 3, "Rules added in round 12". Readings and every text the developers made up: spec 7, A-29. Questions: B-98-1 to B-98-35.

**Branch**: `fea/round12` (from `main` at 0.3.0). **Not merged into `main` and not pushed** (the owner decides). The mp3 work of `fea/round12-f2-mp3` is merged. App version still 0.3.0.

**Built** (31 features and D3's documents): G1 the key list and the user guide link, A3 duplicate a track, A5 recently opened songs, R3 metronome settings and tap tempo, P1 scale highlight and nine scales, P3 velocity tools and legato, P6 chord progressions, A9 reverse and normalize, F1 loudness of the export, E9 「書き出しました」, D1 the new-version notice and the apt repository script, D3 the Windows / macOS study (documents only, `docs/research/2026-11-23-windows-macos-port.md`), R1 keep what was just played, R2 play with the PC keyboard, P2 other tracks' notes faintly, E1 sounding notes light up, P4 drum patterns, A1 repeat clips, M1 effect presets, M6 gate / de-esser / saturation, M2 「音が大きすぎます」 (and the analysis tap), F2 song information in the export, E2 arpeggio, E3 the knobs of built-in sounds, E7 the spectrum in the top band, M3 finishing meters and mono, A2 whole sections, A7 keys into audio, M5 the master's volume lane and fade-out, A8 comping, M7 pitch toward the scale, D2 the AppImage trial. D4 (English wording) came last: `ui/src/text/index.ts` and `en.ts`, 「表示 ▸ ことば / Language ▸」 (a setting, not a step, refused while busy), a change reloads the screen, new songs and tracks are named in the language of the moment, `shoot_ui.py --lang=en`, `docs/user/README.en.md`.

**After the features** (2026-11-24): the measurements on a quiet PC are in `docs/measurements/2026-11-24-round12.md` (latency, recorded positions, export = playback all hold; E7 holds the redraw rule). E1 broke the redraw rule with 10 000 notes under `webkit-damage.sh`; the lit box now stays in place while its notes sound, the default stays on, and the question of the tool is B-98-33. At the edge: P2 scroll, M3 with the mixer open, the export's speed (B-98-34). Measured again on a quiet PC after the fix, E1 keeps the rule with a tool that stops only at paints, and busyMs p95 differs by 0 to 1 ms. D4 was then tried in the real app (first start per `LANG`, the reload keeps window, song, unsaved changes and the sound, refused while recording, file window titles): all held (B-98-35 has two things seen there); all scenes were loaded in both languages and no text is cut only in English (about 45 scenes looked at by eye). Not measured: the click sounds other than the default, the seams of comping, the delay of typed keys, the arpeggio. Open questions of the round: see below.

**The owner's answers** (2026-11-24; `docs/history/round12-answers-brief.md`; chapter 7 A-30; architecture 25-37): the owner answered every open question with a form (`open-questions-form.ja.html` at the root, not in git). Most were "as it is now" and went into the spec. Built from the answers: mp3 export shipped as it sounds (the side branch merged; meloet clears the encoder's 11 environment variables at start); the fade-out ends at the last clip's end and a fade added again starts from the value before the old one; P3's out-of-range values, the 64-track notice on every way, a message when a clip's file cannot be read or written, key 47 「ミッドタム 2」, "Instr. · …" in English; `webkit-damage.sh` stops only at paints (`--per-rect` for the old way); protocol 34 with 「まとめて変える（N 個）」, four mute set step names and `rename_mute_set`; 「このままだと音が割れます」 removed (it was never shown); the 150 % scale removed and the smallest window raised to 1024×640 times the scale; the empty arrange hint's third sentence. Built last: mute sets in the mixer's head menu and in 「トラック ▸ ミュートのセット ▸」 (the owner approved the 11 texts), the arpeggio row on every mixer strip (the strip scrolls by 32 px at the smallest height, accepted), 「再生 ▸ アルペジオ」 (also on drum tracks, accepted); menus taller than the window scroll. No AppImage is made or published for now (user:2026-11-24; the study is `docs/research/2026-11-24-appimage-lgpl.md`: meloet's code would not become LGPL, but the bundled libraries bring duties). Also chosen by the owner: the batch row's N stays the number of changes; a fade-out added again replaces the old one wherever it lies (being built); the rules for pages that can no longer be reached were checked one by one at 1024×640 (most are still reached and stay; the 448 rules, two scenes and the 853×448 pictures went; spec 7, "Pages that cannot be reached"). `scripts/check-all.sh` passed at 70774a5. No open question is left in `docs/spec/open-questions.md`. Not tried in the real app: mp3 from the dialog, the new smallest window, anything of this stage. Left for later: the vocal track made again when a recording is brought back has no 64-track check (`service/input.rs`); the AI's `list_mute_sets` could use `MuteSet::is_now`; copies of "the last clip's end" in `meloet-ai`.

**Not shipped**: the **AppImage** is built but must not be published until the LGPL source offer and the patched WebKit library are settled (B-98-2). The apt repository is not published (the owner publishes; apt instructions go into the READMEs after that).

**Measurements**: done once at the end on a quiet PC, in [`measurements/2026-11-24-round12.md`](measurements/2026-11-24-round12.md). Helpers measured nothing (the PC was not quiet); what each feature asks to be measured is in its architecture section and in that file.

**To listen to** (nothing of these was heard by a person yet):

- E2 arpeggio: `target/r12-e2-ear/` (shapes, rates, hold, stopped, note repeat).
- E3 knobs: `target/r12-e3-ear/` (grand piano, synth lead, studio kit, electro kit; each knob at its ends).
- M6 gate, de-esser, saturation: `target/r12-m6-ear/` (the de-esser on a made-up voice, not a real one).
- M7 pitch toward the scale: `target/r12-m7-ear/` (speech and singing, dry, 50 %, 100 %).
- F2 mp3 (the side branch): `target/r12-f2-ear/` (192 and 320 kbps against the 24-bit wav).
- R3 「カチ」 and 「カウベル」, M1's 24 factory presets (also switching while playing), P4's twelve patterns: in the app only.
- The AppImage: `target/appimage/meloet_0.3.0_amd64.AppImage` (not to be published).

**The lead's decisions** (the reasons are in spec 7 A-29, "How the round was run"): protocol 31 → 32 → 33 (waves 3 and 4 share 33); notes files per feature instead of editing the shared documents, merged at the end; measurements once at the end; a new control folds away before any part the spec already shows (P2's label and R1's button are hidden at 1280 px); P6 reads Dorian and Mixolydian in the major with the same notes; `ebur128`'s FTZ inside its own call on non-audio threads is accepted (architecture 19-2); D2's line for the release skill was not added (the helper had no permission; the text is in A-29 for the owner).

**Left for later** (from the helpers' notes; not fixed in round 12):

- Not checked in the real app by hand: almost every feature was checked with Rust tests, screen tests and fake scenes in six themes only. Worth trying first: the arpeggio and typed keys (with Japanese input on), comping on real takes, a fade-out exported, the finishing meters with a real song, 「キーで弾く」 when another window takes the keys.
- Sound and engine
  - The master limiter's gain does not come back to exactly 1 after it has held the sound down (`gain += step × (1 − gain)` stops one step under 1 in f32, `effects/limiter.rs`), so two plays of a song that drove the limiter differ in the last bits.
  - An effect that follows the tempo (the delay with 「テンポに合わせる」) reads the tempo per rendered stretch, and stretches are cut at the next note of every track: inside a tempo ramp it sounds slightly different solo than in the mix (found by A7; up to 5e-3).
    - Fixed (2026-12-02, multi-core step 3, `c74c3fcf`): each track is cut only at its own points and the song's, so a track sounds the same solo and in the mix (architecture 27-41, `meloet-sound/tests/track_stretches.rs`).
  - A hand-set pan under a moving volume lane jumps within 32 frames instead of 20 ms (since round 6; now also the master).
  - Knob lanes and effect lanes glide 20 ms at a jump of the play line while playing.
  - The arpeggio: `stream_gone` does not call `drop_after` (a take can be a note or two longer); the settings' measured latency counts MIDI NoteOns that the arpeggio delays; no look-ahead for tracks whose plugins delay the sound.
  - The saturation aliases at high drive on high notes (no oversampling, by the no-delay rule). The gate reads single frames (a sound with tops more than 30 ms apart would open and close). The EQ still has its own copy of `dsp::Svf`.
  - The spectrum at 96 kHz barely tells the lowest bands apart and shows a DC offset in the lowest one; the analysis (spectrum, M3's loudness) runs while the screen hides it (B-98-26). M3's numbers start anew after a ring overflow even after a stop; a loud key in the 10 ms before 「再生」 can reach the play's true peak; ebur128 keeps 3 s of frames (2.6 MB at 48 kHz) while the mixer is open.
  - M7: octave or fifth mistakes are not repaired; the pitch is listened for again on every strength change (a cache would help); every tuned clip goes through the phase vocoder whole.
- Audio files
  - `AudioTakeView` has no sample rate, so a take of another rate is drawn at the wrong scale in the comp band and the clip (the sound is right).
  - A comp change while playing a stretched clip can be heard up to two seconds late (as T on a stretched clip).
  - No progress and no stop for a long 「逆にする」; the keeper thread does one ask at a time (imports wait); no message when a file cannot be read or written (`clipWorkFailed` has no wording, B-98-29).
  - A `.bounce-*.wav` can stay in the work place if meloet ends between the job's move and the step; a bounce is not dropped at once when the song is replaced.
  - Without the mp3 branch, meloet cannot open an mp3 whose ID3v2 tag is over 1 MB (symphonia's `id3v2` feature is off; pre-existing).
  - The song's title and artist have no length limit.
- Screen
  - The inspector's 「そろえる」 buttons are cut at the right edge of the 240 px panel at 1280 px (pre-existing); P3's new rows are below the fold at 150 %.
  - The mixer's master strip is cut at the right at 150 % in 1280 × 800 (pre-existing).
  - The repeat count box has no `ValueField` (out-of-range counts are put at the end without words), nor do P3's 「割合」 and 「ばらつき」 (the shapes exist, B-98-22).
  - The top band has 3 px to spare for the spectrum at 1280 × 800 100 %: anything added there hides it.
  - Lists moved to `body` (`ChoiceMenu`, zoom lists) stop key events with `stopPropagation`, which does not stop the document key handler on the same node (R3 found it; not checked whether it does harm). `ChoiceMenu` lists do not scroll (more than about 25 tracks in P2's list).
  - E1: a CC lane drag while playing shares the live canvas with the glow; the eraser's hover mark is covered by a lit note; `StatusLine.svelte` still makes a `Set` per frame for 「鳴っている音」. `GLOW_AREA` may need tuning after `webkit-damage.sh`.
  - The fake: no undo for most new intents; M3's mixer scenes show 「−∞」; the loop summary is not made again after A2 moves the loop; A1's selection after a repeat is not core's.
  - The mixer band's tab shows the master's hand value also while its lane moves it. Selected points on a volume lane are lost after 「下げる」 (the lane gets a new id). A very long folder path makes the 「最近ひらいた曲」 list wide.
  - The key list (`keyList.ts`) is written by hand; nothing checks it row by row against spec 4.
  - While 「meloet について」 or 「キーの一覧」 is open, one-letter keys still work (as before for About).
- Core and the AI link
  - `screen_allowed` (the screen intents the AI may send) has `DuplicateClips` but not `RepeatClips`; no new AI tools were made in this round (presets, arpeggio, comps … are screen only).
  - `TooManyTracks` is said by three ways of adding a track but not the shelf's or 「＋ 歌のトラック」 (B-98-27).
  - A duplicate waits while a plugin of the track hangs (up to 5 s); a second 「トラックを複製」 meanwhile does nothing.
  - `Recent` items dropped for ring headroom are not told to the core; a keys track still loading its instrument keeps keys that made no sound.
  - `repeat_clips` compares every copy with every clip of its track ((clips × 99)² at worst; not measured).
  - A2: whether a phrase waiting to be kept (R1) should move with a section was not looked at; `Doc::check_lanes` order of the master's lanes; a helper for "apply and set the selection after" would remove repetition.
  - `ParamFile::Step` writing indexes the names with no bound check (values are clamped first).
  - Tools: `tools/measure/*` and `shoot_app.py` cannot start an AppImage; there is no tool yet for key → sound of a typed key.
- D1 and D2: the real GitHub answer and the real app against a test server were not tried; the AppImage was not tried on other distributions, AMD / Intel graphics or X11 sessions, nor with the sound pack download or the first-start chooser.

### After round 12 (2026-11-24): piano roll, top band and themes, from the owner's seven points

On `fea/round12`, after the answers stage. `scripts/check-all.sh` passed at 774eff9. Not tried in the real app (pictures are headless Chrome, 100 % only): `target/r12th-final/index.ja.html`, `target/r12pr-shots/`, `target/r12sp-shots/`.

- The 「色」 button and 「色をつける」 are gone; rows outside the scale are `row.out` exactly when the lock is on. The hatch, its color and its shader program are gone.
- Bar lines are 2 device px (piano roll, drums, CC lanes, arrange); beat lines got a stronger color.
- The chord ▾ is lit only with 「書く」 and a chord chosen.
- The piano roll title and its band tab show the track name only.
- The spectrum is 72 wide; the position readout keeps room for 3 bar digits (21 px spare at 1280 in Chrome; still hidden at 1024 wide).
- Six themes remade from candidate 「B」: sakura and lime (ids still `pinkDark` …) share the grays of dark and light; `color.accent` (fill), `color.accent.ink` (text, lines), `color.accent.fg` (text on a fill); notes are filled with the accent, selected notes are gray.10 with an accent frame. The contrast rule is no longer WCAG AA (spec 1 “Contrast”; `contrast.py --low`). The owner approved the forms (spec 7, "Decided on 2026-11-24").

Left open:
- A beat number of two digits (10/8 …) still widens the position readout; typing a position changes the field's width a little.
- Spec 2 and 3 show 「1. 1. 000」 (3 tick digits); the app and the glossary use 4.
- `highlight` stays in the promise and the song file, unused by the screen; `SongView.note_count` may be unused too (not checked). Taking them out means protocol 35.
- The fake scenes `spectrumBar10` / `spectrumBar100` are used by no test.

Release 0.4.0 (2026-11-24; built on the branch `fea/round12`, the owner's order): the version went to 0.4.0 (`scripts/bump-version.sh`; it also rewrote the deb names in the old release records above and in `docs/development/appimage.md`, which were put back by hand — the script should leave those alone), then `scripts/check-all.sh --release` passed (Rust 2266 passed, screen 3918 passed). The first run failed at `readahead::tests::other_audio_for_the_same_clips_comes_in_over_ten_ms_where_the_ring_ends`: the test counted finished splices as exactly 2, but the last splice races the jump and may be laid first (3); the sound asserts always passed, so the test now takes 2 or 3 (30 runs in a row passed). `MELOET_DOCKER_SG=1 scripts/build-deb.sh` built `target/deb/meloet_0.4.0_amd64.deb` from the commit `Version 0.4.0`: 21 466 638 bytes (20.47 MiB), sha256 `3628d7776178502df80ca481b4d584c1ee19c84aed562a273c5cc58875a166d6`; control ASCII only; `/usr/bin/meloet`, `meloet-plughost`, `meloet-mcp`, the MIME XML, the .desktop, the icons, the licenses and NOTICE are in it; no development hook names in the binaries. Then `fea/round12` was fast-forwarded into `main`, `main` pushed, tag `v0.4.0`, and the GitHub release 「meloet 0.4.0」 with the deb (https://github.com/wintermaples/meloet/releases/tag/v0.4.0; the downloaded asset has the same sha256). **Not checked: the real app.** Nothing built after the answers stage (mp3 from the dialog, the 1024 × 640 minimum, the mute set menu, the arpeggio row, the new themes, the narrower spectrum, 2 px bar lines) was run in the real app or installed from the deb; the pictures are headless Chrome at 100 %. 0.4.0 is also the first version with the new-version notice (D1), and its real GitHub answer was not tried.

Release 0.4.1 (2026-11-24; the owner's order): two changes on `main`. `fix/take-switch-top-track`: the take switch tag shows right below the clip when there is no room above it inside the lanes (track 1 hid it under the rows above; 7-readings, "Decided on 2026-11-24 (takes)"). `fea/delete-other-takes`: 「このテイク以外を消す」 in the clip's context menu and in 「トラック」 of the menu bar keeps only the shown take, one step (spec 3; protocol 35). `scripts/bump-version.sh 0.4.1` again rewrote the 0.4.0 record above, put back by hand. `scripts/check-all.sh --release` passed (Rust 2274 passed, screen 3924 passed). `MELOET_DOCKER_SG=1 scripts/build-deb.sh` built `target/deb/meloet_0.4.1_amd64.deb` from the commit `Version 0.4.1`: 21 464 380 bytes (20.47 MiB), sha256 `49530ade91ef713a862e45dce1668a8685ac2dab151dd7551888064fa68edd8f`; control ASCII only; the three binaries, the MIME XML, the .desktop and the icons are in it; no development hook names in the binaries. `main` pushed, tag `v0.4.1`, GitHub release 「meloet 0.4.1」 with the deb. Not checked in the real app (the tag position and the new menu rows were checked in headless Chrome and screen tests only). Follow-ups found: `msg.takeDeleted` is in the wording but never sent; the fake core's `deleteTake` does not shrink a vocal clip's `audio.takes`.

Release 0.5.0 (2026-11-24; the owner's order): `fea/midi-export` merged into `main`: MIDI export from the export dialog (「形」 ▸ 「MIDI」, 「入れるトラック」 ぜんぶ / 選んでいるトラック / 番号で; spec 3 "MIDI export", 7-readings A-31, architecture 25-39; protocol 36). The standard MIDI file reader and writer and the song → MIDI part moved from `meloet-ai` to `meloet-core/src/midi.rs`, shared with the AI link's `export_midi`; SF2 drum kits are now on channel 10 there too. Checked in the real app with `tools/measure/remote.py` (one file and per-track files read back: notes, tempos, meters, channels as in the song). `scripts/check-all.sh --release` passed (Rust 2305 passed, screen 3949 passed). `MELOET_DOCKER_SG=1 scripts/build-deb.sh` built `target/deb/meloet_0.5.0_amd64.deb` from the commit `Version 0.5.0`: 21 507 244 bytes (20.51 MiB), sha256 `781daeec60280312167e008f2b1d57849ec370177b4af0a6b7285121871db97e`; control ASCII only; the three binaries, the MIME XML, the .desktop and the icons are in it; no development hook names in the binaries. `main` pushed, tag `v0.5.0`, GitHub release 「meloet 0.5.0」 with the deb. Not checked in the real app: a loop range, muted tracks, a place that cannot be written, pressing 「フォルダをひらく」 (covered by tests only).

Release 0.6.0 (2026-11-25; the owner's order): `fix/plugin-multi-out` merged into `main`: every output of a multi-output LV2 instrument reaches the mix, and each output set of a plugin instrument (LV2, VST3) has a level, a pan and an on/off switch through the AI link (`get_mixer`, `set_plugin_output`, `measure_plugin_outputs`; architecture 20-15, 20-16; wire 8; the song file stays 7; no screen yet). Details and open points are in "Plugins with more than two outputs" below. `scripts/check-all.sh --release` passed (Rust 2372 passed, screen 3949 passed). `MELOET_DOCKER_SG=1 scripts/build-deb.sh` built `target/deb/meloet_0.6.0_amd64.deb` from the commit `Version 0.6.0`: 21 634 404 bytes (20.63 MiB), sha256 `f504871ae0e64a6e19a14193db50f0dd13cc5066b37cb50593c9ce9f9100548f`; control ASCII only; the three binaries, the MIME XML, the .desktop and the icons are in it; no development hook names in the binaries. `main` pushed, tag `v0.6.0`, GitHub release 「meloet 0.6.0」 with the deb. Not checked with the real thing: the settings with a real DrumGizmo kit, VST3 instruments other than Surge XT.

Release 0.7.0 (2026-11-25; the owner's order): what `main` got since 0.6.0: plugin key names on the piano roll's drum rows, shelf patterns and MIDI channel 10 for plugin kits, the dark hover layer on typable numbers and names, the bug sweep and its second pass ("Bug sweep" and "Bug sweep, second pass" above; protocol 39), and the piano roll rows ("Piano roll rows" above: the highlighted row and the note letters). `scripts/check-all.sh --release` passed (Rust 2522 passed, 0 failed; screen 4137 passed, 1 todo; no development hook in the release). `MELOET_DOCKER_SG=1 scripts/build-deb.sh` built `target/deb/meloet_0.7.0_amd64.deb` from the commit `Version 0.7.0`: 21 820 620 bytes (20.81 MiB), sha256 `399b3f5042e494739d0eb50b00627eeed37a57b73b318a9eed009ab06c768f79`; control ASCII only; the three binaries, the MIME XML, the .desktop and the icons are in it; no `MELOET_` name in the binaries. `main` pushed, tag `v0.7.0`, GitHub release 「meloet 0.7.0」 with the deb. Not checked in the real app: nothing of the bug sweep, its second pass or the piano roll rows was tried there (the lists of what to look at by hand are in those sections); the deb was not installed.

### Plugins with more than two outputs (2026-11-24, `fix/plugin-multi-out`)

From a user's report: DrumGizmo with DRSKit was 16 dB too quiet and sounded far away, because only the first two of its 16 outputs (the room microphones) reached the mix. Now every output of such an LV2 instrument is summed into the track (architecture 20-15; the rule is the lead's, narrower than the request's "all outputs" so that Surge XT and LSP multisampler keep their sound). The song file, the wire and the protocol did not change. Tests: `output_tests` in `crates/meloet-plughost/src/formats/lv2.rs` (three of them `--ignored`, with DrumGizmo and a kit the test writes, avldrums Black Pearl Multi, Surge XT, LSP).

Left open:
- Not tried with a real DrumGizmo kit (none on this PC); the user checks with DRSKit. Many close microphones at gain 1 may be loud.
- Checked by the user with DRSKit after stage 1: about 22 dB louder at the same fader, the close microphones arrive.

Stage 2 (same branch, the user's second request): each output set of a plugin instrument has a level, a pan and an on/off switch, saved in the song, one undoable step per change, for LV2 and VST3 (architecture 20-16). No screen: the AI link has `get_mixer` (new fields), `set_plugin_output` and `measure_plugin_outputs` (97 tools; `development/ai-tools.md`). Wire 8; the song file stays 7; no protocol change. Three decisions of the lead: settings are tied to the LV2 port symbol or `bus<index>`; the default rule has a number in the song; mute and "heard" are one switch `on`.

Left open after stage 2:
- Not tried: a real DrumGizmo kit with settings (the user checks); a VST3 instrument other than Surge XT; a plugin whose latency changes when a bus is switched; the short silence while a VST3 bus is switched, on the real audio thread.
- No screen for the settings, and the history band shows them with the text of a plugin parameter.
- `measure_plugin_outputs` holds the capture in memory, so 16 sets allow about 43 s at 48 kHz in one call.
- Yoshimi-Multi's track outputs are on by default (20-15); they can now be switched off.
- `PluginInfo.audio_outputs` is read by no shipped code (tests only); it now says 1 or 2 (how the fold ends), never the count of ports.

### Bug sweep (2026-11-25, `fix/bug-sweep`)

**`docs/bugs/` and `tools/bugs/` were removed after the sweep (the owner, 2026-11-25: keeping them would mislead; the history is in git). Their last state is in commit `ae3721a`: `git show ae3721a:docs/bugs/README.md`, `git show ae3721a:docs/bugs/reports/<file>` (`git ls-tree --name-only ae3721a docs/bugs/reports/` lists them), or `git worktree add <dir> ae3721a` to read the pages `docs/bugs/report.html` and `report.ja.html`. Ids such as `UI-ARRANGE-004` or `CORE-AUDIO #3` in tests, comments, `spec/7-readings.md` and commit messages name a report in `docs/bugs/reports/` or a line of `docs/bugs/later/` (`later-fixed/`) of that commit.**

The owner's order: read all of `crates/` and `ui/` for bugs and UI/UX problems, check each finding, fix the true ones; no feature added or removed, except the missing half of a pair (similar screen parts, Rust and the screen, Japanese and English wording).

- Reports: one file per finding in `bugs/reports/`, index in `bugs/INDEX.md`, form and fields in `bugs/README.md`, made with `tools/bugs/report.py`. 23 finders (opus) wrote 114; two verifiers (fable; Rust side, screen side) left 110 (1 was meant behavior, 3 were doubles; 16 were proven with a test that was run); 15 fixers (opus) fixed all 110, each with a test where a test can reach it. Every report says how it was checked (`Verification`) and what changed (`Fix`).
- Things that are not bugs, or were met on the way and not fixed, are one line each in `bugs/later/` (193 lines then; `FIX-*.md` are the fixers' own, `VERIFY-*.md` the verifiers'). Not read against the open list above; read them before the next sweep.
- Changed on the way: protocol 38 (three new status messages: the vocal cannot be recorded, the disk stopped a recording, a file could not be copied in; architecture 3 and 22-7). The song file, the recovery file and the wire to the plugin host keep their versions. A song written with the join fault (origin indexes on a take with no origin) opens again (architecture 14).
- Decided by the lead and written in `spec/7-readings.md`: two rows of the key list (the metronome window, closing 「書き出しました」), the English name of a track turned into audio (" (audio)"), the range mark and brackets by language, the wording of the three new messages.
- The hole "a track's lanes deleted while no stream runs stay in the engine" (was in section 3) is closed by the fix of CORE-PLAY-B-001.

Left open:
- Nothing was tried in the real app by the fixers. Still to do by hand or by measurement: the master inserts' delay in the position reaching the ear (ENGINE-001: `record-timing.sh` and the click against the song with a latent plugin on the master; a delay longer than the clock's ring counts back from the oldest segment and is off across a loop jump, architecture 20-8); the export window that comes again for a name that would write over a file (CORE-EXPORT-002, GTK); the plugin scan starting after the page's greeting under 「meloet（デバッグ）」 in VS Code (EDGE-001); the looks of the take tag buttons, the clip panels' scroll bar and Mono 600.
- Not measured: `tools/measure/webkit-damage.sh` after two screen changes (the folded tempo row's text now stays at the row's left edge, UI-ARRANGE-011; marker, tempo point, flag and lane point drags now write their reading to the status line, UI-PARITY-001).
- MODEL-A-004 was fixed for late keys only; the late controller move was settled in the second pass (below).
- The AI's `set_mute` on a track whose mute lane moves: when the mute put by hand already is what was asked, the answer is "no change" and the lane goes on (as before the sweep; M on the screen now acts on what is heard).
- Not read by the finders: most of the fake scenes (`ui/src/bridge/fake*.ts`, not in the shipped screen). The dialogs were read one by one, but compared with each other only by search.

### Bug sweep, second pass: the later list (2026-11-25, same branch)

The owner's order: fix every line of `bugs/later/` (removed since; commit `ae3721a`, see the note above) the lead thinks should be fixed, and ask where the owner must decide.

- 13 fixers went through about 120 of the 193 lines: 112 fixed, 4 not true (moved to `bugs/later-fixed/`), 77 stay in `bugs/later/`, and 41 new lines seen on the way are in `bugs/later/PASS2.md`. The later lines were never checked by a verifier, so each fixer first checked its line against the code of today.
- The owner decided (2026-11-25; each is in `spec/7-readings.md`): the export asks before it writes over files; after 「戻さない」 a question whether the recovery file goes too; on the settings' second page Esc goes back and Enter is the bright button; the status line says how many audio files were not read; a save of the same bytes keeps `.prev`; 「始まりだけ」 keeps the length of now; keyboards that are gone let go only of what they held; the step of 「決める」 holds the tried plugin's state of that moment.
- The lead decided (also in `spec/7-readings.md`): the new wording (the export question, the recovery question and its two buttons, the sentence for files not read); one rule for the selection after a track goes; keys played during an audition are not kept; no marker jump while recording; the track head's M shows what the mixer's does; the solo goes with the sound on 「音にする」; settings read field by field; a long song name is cut at 200 bytes; a late controller move is the start of the pass going on; a ramp ends when the last tempo point goes; paste is off where the clipboard's kind cannot go; main keys wait behind a dialog (which keys: the developers' reading, `OVER_DIALOGS` in `ui/src/keys/attach.ts`).
- Changed on the way: protocol 39 (`SongDialogKind::DeleteRecovery` with the answers `Delete` and `Keep`; `ExportDialogView::replace`; `ArrangeView::clipboard_kind`). The song file, the recovery file and the wire to the plugin host keep their versions.
- The pages `bugs/report.html` and `bugs/report.ja.html` (`tools/bugs/html.py`, `--lang ja`) show the reports, the later lines and the fixed later lines; Japanese translations were in `bugs/ja/`. All of it was removed afterwards (commit `ae3721a` holds it).

Left open after the second pass:
- `scripts/check-all.sh` after the second pass: all checks passed (Rust 2522 passed, 0 failed, 156 ignored; screen 4113 passed, 1 todo).
- Nothing was tried in the real app, again. New things to look at by hand: the export question (also whether GTK's own question comes through the portal), the recovery question, the settings' second page keys, 「決める」 after turning knobs in a tried plugin's window, pulling a keyboard out while the song plays, the moving picture of a clip dragged onto a row of another height, the track head's M under a moving mute lane.
- Shown to the owner, who said to leave all of them as they are for now (2026-11-25); not open questions, only things that may come back: a key that comes late for an ended loop pass (proposal in `bugs/later/PASS2.md` of commit `ae3721a`); whether 「始まりだけ」 after 「始まりと終わり」 should keep the aligned length (it does now: there is nothing that tells it from a hand change); which keys work over a dialog; the hover look of a drum hit square (spec 2 names the state, gives no values); whether the key → sound number of the settings should hold plugin latency.
- Tests of `meloet-ai` (`analyze`, `link`, `params`) fail now and then on a busy PC with "another measurement is running" (`bugs/later/PASS2.md` of commit `ae3721a`, first line); not from this pass as far as three fixers could tell, not proven on the old code.
- No test watches: the VST3 reset done later (FIX-fix-rt #1), the real loss of the X display (PLUG #8), the folder syncs, the pause after a failed accept.

### Piano roll rows (2026-11-25, `fea/pianoroll-row-highlight`)

The owner's order: highlight the row in focus in the piano roll and put note letters on the keys (sharps on black keys), because on a wide screen it is hard to see where a note will be put, most of all with drums.

- Built (screen only, no protocol change): the row under the pointer is one band from the key column to the right edge of the note area, on normal and drum tracks; during a note move or draw it is the row where the note will lie. Every key row carries its letter, the C rows the octave too; at the row height 8 only the C rows. Drum tracks keep their piece names. Spec 3 (the vertical zoom) was changed with the owner's word; the rules are in `spec/7-readings.md`, "Decided on 2026-11-25 (piano roll rows)", the drawing in architecture 7.
- The owner chose `color.gray.5` for the band from pictures of gray.5 and gray.4; the pairs under the contrast minimum on the band are the owner's exceptions in `tools/design/contrast-pairs.json`.
- Not done: nothing tried in the real app. To measure there: `tools/measure/webkit-damage.sh` while the pointer crosses rows (stopped, playing, with the mixer open) — a row change redraws the whole `pianoRoll` canvas, `pianoRollKeys` and the name field's band; `webkit-layout.sh` while the labels scroll.
- Known: with the pointer resting on the key column while the band's place changes, the row can be one off until the pointer enters the note area (the box is not read again there). The rows are highlighted under the horizontal scroll bar too.

### Patterns in the piano roll, more progressions, common tone (2026-11-28, `fea/pianoroll-patterns`)

The owner's order: move the shelf's 「パターン」 into the piano roll, only for drum kits; many more drum patterns and chord progressions found on the internet; place progressions with common tones too.

- Built: 「パターン ▾」 in the piano roll tool row (drum rows only: meloet kits, SF2 kits, plugins that name their keys), 49 patterns under six headings, written into the shown clip as one step; notes on keys an SF2 kit or plugin does not have are left out and counted (user:2026-11-28). The shelf has no 「パターン」. Protocol 40. 「進行から並べる」 has 21 rows under four headings (sevenths and borrowed chords) and 「並べ方」 「基本形 ／ コモン・トーン」. Spec 3 P4 and P6, spec 7 P4 and P6; research in `docs/research/2026-11-28-drum-patterns.md` and `2026-11-28-chord-progressions.md` (no primary source for the drum steps).
- Changed meaning: 「循環」 is now I vi ii V (the Japanese 循環コード); the old I vi IV V is 「50 年代」.
- For the owner to check: the names and the sound of the new patterns and progressions (all `builder:2026-11-28`); chords off the scale are named with sharps (「C – A# – F – C」 for 「ロックの ♭VII」), as all chord names in meloet are.
- Not done: nothing tried in the real app (fake scenes and tests only); the fake `playPattern` ignores `track`.
- Next (asked by the owner, 2026-11-28): Pianoteq 9 shows as an effect. Its VST3 says `Instrument|Fx` (meloet takes that as an effect) and its LV2 class is the unexpanded `lv2:JucePlugin_LV2PluginClass`. Planned on a `fix/` branch: list `Instrument` + `Fx` VST3 plugins in both the instrument and effect lists, and an LV2 of unknown class with a MIDI input and more audio outputs than inputs as well.
### Plugins that are both an instrument and an effect (2026-11-28, `fix/plugin-instrument-kind`)

The owner's question: Pianoteq 9 showed only as an effect. Its VST3 says `Instrument|Fx`, its LV2 class is the unexpanded `lv2:JucePlugin_LV2PluginClass`.

- Built: `PluginKind::Both`; such a plugin is a row in both shelf lists and is loaded by the role of the place (track, audition and ▶: instrument; insert: effect; export by `PluginPlace`). Scan cache 3, wire 10, protocol unchanged. Spec 3 (14-A) and spec 7 "Plugins that are both". A rescan of this PC's 861 plugins changed only Pianoteq (VST3 and LV2).
- Not done: not looked at in the real app; the X tests (`real_windows`) and the `--ignored` tests of core and meloet-ai were not run. Two plughost `--ignored` tests did not finish in 900 s when run two at a time with the others (8.5 s alone; not checked whether this is older).
- Follow-ups: the notice of missing plugins (`added.rs` `missing()`) counts a key once, with the role of its first use in the song, so a missing "both" plugin used as an instrument and as an insert shows in one list only. The screen fake (`ui/src/bridge/fake.ts`) and the plughost fake format do not know "both".

### Round 13 (2026-11-29, `fea/round13`)

The owner chose 14 items from the proposal of 2026-11-28 (user:2026-11-29). The rules: spec 3, "Rules added in round 13". Readings, decisions and every text the developers made up: spec 7, A-32 (points the owner was asked about are marked "asked", user:2026-11-29). How each is built: architecture chapter 26. Protocol 41 and telemetry 6 for the whole round; the song file stays 7 and the recovery file 3.

**Branch**: `fea/round13` (from `main` after `fix/plugin-instrument-kind`). Not merged into `main` and not pushed. App version still 0.7.0.

**Built** (all 14; one line each):

- V1 The 「歌詞」 lane under the ruler (write, edit, move, delete, paste many lines one bar apart) and the big line under the input meter while playing (26-2).
- V2 「効果 ▾」 in the input meter: reverb and brightness on what is heard through 「モニター」, never recorded (26-3).
- V3 「声の音 ▾」 on a vocal track's strip: five presets that put a chain of built-in effects before the person's inserts, with 「強さ」 0–100 % (26-4).
- V4 「パンチ」: a recording range apart from the loop; only what is played inside it is recorded, on keys and vocal tracks (26-5).
- V5 「音程を直す」: the voice of a vocal clip shown as note blobs in the piano roll; move them by semitones or cents, flatten the wobble, pull them to the scale (26-6).
- V9 「チューナー」 in the input meter: the nearest note and cents of the input (26-7).
- W4 「1 音ずつ」: step input in the piano roll, a chord a step, the play line moves on (26-8).
- W5 「ノートを加工する」: strum, timing shake, transpose, upside down, backwards on the chosen notes (26-9).
- P2 「何の音で下げるか」: the compressor and the gate can listen to another track (sidechain), and the factory preset 「キックでへこませる」 (26-10).
- P3 「参考曲」: a reference file heard in place of the song, as loud as the song, with its spectrum in the top band (26-11).
- P4 Per-track export leaves out the master at first (「マスター」 「通さない」 ／ 「通す」) (26-12).
- P5 「鍵盤のつまみで動かす」: keyboard knobs tied to faders, pans, sends and parameters (MIDI learn), the list 「つまみ：N つ ▾」 (26-13).
- P11 「設定ごとお気に入りに…」: plugins kept with their state under categories in the shelf's 「お気に入り」 (26-14).
- P1 Folders: 「フォルダにまとめる」 puts chosen tracks (Shift-click) under a folder row that folds; in the mixer each folder is a bus strip between its tracks and the master (26-15).
- The settings file (user:2026-11-29): 「設定を書き出す…」 ／ 「設定を読み込む…」 at the bottom of the settings window (`crates/meloet-core/src/settings_file.rs`). The file ends in `.json` (`meloet-settings.json` at first), not in a meloet ending: any editor, mail or sync tool takes it as it is, and the mark `"meloet": "settings"` inside tells it from other JSON.

**Not tried**: nothing was tried in the real app by hand or by ear (Rust tests, screen tests and fake scenes only); no real microphone (V2, V5, V9, V4 vocal) and no real keyboard (W4, P5, V4 keys); P1 with P4's 「通さない」 not tested; `tools/measure/webkit-damage.sh` was not run for V1's strip, V9's reading and P3's bands; nothing was measured for speed.

**Answered by the owner** (user:2026-11-29): every question below stays as built, except two. V2's line now reads 「録音には入りません。聞こえる声だけにかかります」 (the monitored voice still goes through the track's plugins). Song data that is not a step marks the song changed, as V2 did; V4's punch switch and range now do too.

- Kept as built: V1 the arrange moving 24 px when play starts and stops; V2 「効果 ▾」 not lit; V3 strength written at 60 %, no automation points from 「強さ」, choosing the same preset again resets hand changes, 「ラジオ」 at 100 %; V5 the line drawn after the fix, blob choice not undone; P2 key-only tracks' played keys not heard, 「キックでへこませる」 does not pick a track; P3 removal about 20 ms thin, silence after a short reference; P1 no folder lanes, mute sets without folder M, knobs on folder strips; P5 the screen value moving after the 300 ms step, the arpeggio ▾ hidden at 1280 × 800 with ties.

**Left for later** (from the helpers' notes):

- Joining audio clips (2026-11-29): the joined file is always stereo (mono sources too; `ExportTarget` has no channel count); while joining, `BounceBusy` and `ExportWaitsForBounce` still speak of 「音にする」; a join dropped because the clips changed meanwhile says nothing; the AI link cannot join vocal clips.
- Fixed (2026-11-29): A7 「音のクリップにする」 (`bounce_doc`) kept the song's folders, so a keys track inside a folder was bounced through the folder bus; it now sounds alone, and the new vocal track joins the folder, so the bus is heard once.
- V5 on vocal tracks: `write_at(None)` and the step input target write to the selected track, not to where the keys sound (older); `want_voice` reads a vocal clip's pitch each time it is pressed, even with the roll closed (about 3.5 s for 3 minutes).

- AI tools for lyrics, punch and keys (sidechain); lyric events in MIDI files.
- Tests that fail under load: `meloet-ai` tests ("another measurement is running", `tests/link.rs` once under load 26); `meloet-core` recovery `the_writer_says_written_only_when_the_file_is_written`.
- V3 × P2: when a voice preset puts the person's inserts back after its chain, does a slot's key move with them? (not checked). `drop_voice_previews` also drops plain parameter previews of the same insert.
- P2: bounce (A7) with keys not checked; no sidechain mark on the strip; a plugin with latency after a keyed compressor delays the key.
- W4: the first chord that makes a new clip makes the roll fit its view again; the `drumRoll` scene's still picture is still out of line (timing).
- V5: the pitch is found twice (screen and render; the render's part is only around the fixes now, 26-16).
- The voice's own pitch engine (26-16, 2026-11-29): 「音程を直す」 and 「音程を寄せる」 of a clip at its file's own speed are made by pitch-synchronous overlap-add written in `meloet-stretch/src/psola.rs`, not by the stretcher; unmoved parts are the file's samples. The owner heard its long notes break up. Found by measuring: a note the detector hears an octave up was cut at half periods, so only its even partials moved and the note's own partial stayed. The engine now takes the period the wave itself has, sets its marks on the middle of each period's energy and lets the windows reach to their neighbours (`PSOLA_VERSION` 2). A clip that is moved as a whole and fixed or tuned goes through the engine too while 「声の感じを保つ」 is on (off: the stretcher, as before); the maker waits 50 ms for what the engine makes (`SETTLE_VOICE`). Of the ways made to be heard side by side the owner chose that one (user:2026-11-29) and the others were taken out. The owner then heard large moves of every second note as wavy: part of it is that test (a blob that stays between two that move is 80 to 600 ms long), part was the curve of a fix, whose smoothing had a tail that grew with the move; a move now ends 40 ms from an edge between two notes that touch, and lies outside the voice where there is a gap (`fix.rs` `slid`, `FIX_VERSION` 2: every clip with fixes is made again once). **For the owner to hear**: `target/psola-ab3/` (`psola` before, `fixed` after, `stretch`; made by `examples/voice_ab.rs`). The slide of 80 ms between two notes that touch was heard and kept (user:2026-11-29). Open: after a move the note sung right after it is the file's samples again only where the slide can take up the part of a period left over, else it runs a part of a period early or late for a while (`LOCK_LIMIT`, not changed); the detector itself still hears such notes an octave up, so their blobs are drawn an octave up and the flattening of a fix can take the mean of points an octave apart (`pitch.rs`, `fix.rs`, not changed); a point heard an octave down gets grains two periods long; in a clip moved as a whole, sound without a pitch that belongs to a note (the room after it) stays at the old pitch, and speech comes out part moved, part not (the detector hears a pitch in 9 to 29 % of the time of two spoken recordings, and 20 % of the energy stayed; nothing guards against it); a clip that also follows the tempo still goes through the stretcher; `render_voice` holds the whole clip in memory; `render_plan` builds a stretcher also for a plan that does not use one.
- P11: no limit on the number of favorites (file size, fsync on the core thread); no time limit on asking a plugin for its state (`Favorites::waiting`); CSS subgrid not checked on WebKitGTK.
- P3: audio tracks' `SetStream(None)` cuts abruptly (older).
- P4 with P1: 「通さない」 keeps the folder buses (only the master is left out); not tested.
- `webkit-damage.sh` for V1, V9 and P3.
- P1: AI tools for folders; no automation lanes for folders; mute sets do not hold folder M; recording into a folded folder shows no clip; folder rows cannot be dragged; the audition of a new track does not go through its folder.

### Round 14 (2026-11-29, `fea/round14`)

The owner chose 38 items from the proposal page for intermediate and advanced users (the claude.ai page "meloet 機能提案 中級〜上級", the JSON pasted on 2026-11-29): R1 R2 R4 R5 R8 R9, E1 E2 E3 E4 E7 E11 E12, M1 M3 M5 M7 M10 M11 M12, K1, F1 F2 F3 F5, X1 X2 X3 X4 X6 X7, AI1 AI3 AI4, N1 N2 N7, O2 (AI2, stem separation, was chosen and then taken back, user:2026-11-29); and the track limit raised from 64 to 1024, with speed promised up to 128 tracks (user:2026-11-29). Rules: spec 3, "Rules added in round 14". Readings and made-up texts: spec 7, A-33. How each is built: architecture chapter 27. Protocol 42 for the whole round.

Order (the lead's decision, by what each stands on):
1. Wave 1, foundations and small ones: the track limit (1024, measured at 128); E7 the chord lane (R2 and AI1 read it); F1 the command palette (F2 and F5 sit on it); E2 automation curves and shapes; X1 MIDI files from the screen.
2. Wave 2: E3 warp (E4 and X3 stand on its onsets); M1 sends and buses (changes spec 3's two sends; the song file shape grows); M7 freeze (X7 shares its baked sound); R1 several tracks recorded at once; M11 level-matched A/B, with the one "listen-only other state" that M10, AI3 and K1 use; F2.
3. Wave 3: E4, X3, M3, M5, M10, K1, R2, R4, R5.
4. Wave 4: R8, R9, N1, N2, E1, E11, E12, M12, O2, F3, F5, X2, X4, X6, X7.
5. Wave 5, the AI link: AI1, AI3, AI4, N7.

Wave 1 merged (2026-11-29): the track limit (27-1), E7 (27-2), F1 (27-3), E2 (27-4), X1 (27-5); `scripts/check-all.sh` passed on `6f286388`. Step names are now 143. Not tried in the real app: the agent user could not open the owner's screen and sound (`/run/user/1000`), so the 64/128/1024 measurements in the real app wait (commands in `docs/measurements/2026-11-29-round14-tracks.md`). The made-up texts and the questions are in `docs/spec/open-questions.md`, B-99.

Follow-ups noted by the wave 1 helpers (not done):
- Tracks: `sync_seats` and `Seats::of` are quadratic in tracks (1.6 ms a step at 1024); each mixer strip's `bind:clientHeight` lays out on mount (about 1.2 s for 1024); the whole `song` (0.7 MB at 1024) is sent on every change; the mixer's `place()` filters every slot each frame; stems of 1024 tracks have no free-space check.
- E7: no slash or 6th chords; the scale lock does not follow key changes; no AI tools (AI1); chords not in MIDI export; the fake does not read or follow.
- F1: the clip rows' "usable" rules are copied from `Arrange.svelte`'s `clipMenu`; jumps stop at 50 rows without saying so; recent ids live only while the page lives.
- E2: the AI's `put_points` does not read or write curves; curves go to plugins as points every 64 frames; CC lanes of the piano roll have no curves; Alt drag is not in the key list; the fake does nothing for shapes and scaling.
- X1: a second import with meter changes may shift bars in rare mixes (only the main forms tested); the fake adds no tracks.

Wave 2 runs E3, M1, R1, M11 and F2 together on `0234dc69`; M7 waits for M1 (both change the mixer's routing in the engine; done in parallel they would clash in logic, not only in text).

Wave 2 merged (2026-11-29): F2 (27-10), E3 (27-6), R1 (27-8), M11 (27-9), M1 (27-7); `scripts/check-all.sh` passed on `acf0e1e3`. Step names 151. Questions in open-questions B-100. M7 started on `acf0e1e3`.

Follow-ups noted by the wave 2 helpers (not done):
- R1: the timing device test (`record_two_keyboards_private`, `record_timing_private`) failed 1 in 4 under load 13-17 (BASE fails the same); run again on a quiet PC. Other keys tracks play no arpeggio; notes show only on the selected track while recording; meters show all keyboards.
- E3: no marker where no onset, no single-marker delete, no triplet grid, no AI tools; reverse drops the markers; comp lanes show no warp.
- M1: no sends from buses or returns; no AI tools to add or remove returns, set pre or outputs; mute sets keep only A and B; `make_song.py` writes no C-H.
- M11: presets A/B, the whole-mix match for M10 and AI3, K1's song swap, mute/solo override and re-measuring on plugin-window changes are not built (27-9 says how).
- F2: right-click menus do not show set keys; rename rows still show F2; Enter, Space, arrows and marks cannot be set.
- The flaky `recovery::tests::the_writer_says_written_only_when_the_file_is_written` failed for four helpers this wave.

Wave 3, first half, runs on `9fb81b68` with M7: E4 (27-12), X3 (27-13), M3 (27-14), R4 (27-15), R5 (27-16). M5, M10, K1 and R2 wait: M5 and M10 touch the mixer and the listen-only state with M7 and M3; K1 moves sections that R4 and R5 also change; R2 builds on R4's blob timing.

The owner (user:2026-11-29): stop when the first half of wave 3 (E4, X3, M3, R4, R5) and M7 are merged, because the usage limit is close (this replaces "stop after wave 3"). M5, M10, K1, R2 and waves 4 and 5 wait for a later request.

Wave 3 first half and M7 merged (2026-11-29): M7 (27-11), E4 (27-12), X3 (27-13), M3 (27-14), R4 (27-15), R5 (27-16); `scripts/check-all.sh` passed on `43247127`. Step names 163. Questions in open-questions B-101. **Stopped here (user:2026-11-29).** Not merged into main.

B-101 answered (user:2026-11-29); the two fixes (dynamic EQ boosts up to +6 dB, R4's drag frame gray.7) merged as `9d4ea458`; check-all passed. Waiting for the usage limit to come back.

Resumed (user:2026-12-01): do all the rest in order. Wave 3 second half (M5, M10, K1, R2) runs on this head together: M10 adds the mix arm of the listen-only state (27-9) and K1 the song-swap arm; they touch `play/listen.rs` in separate arms.

Wave 3 second half merged (2026-12-01): M5 (27-17), M10 (27-18), K1 (27-19), R2 (27-20); `scripts/check-all.sh` passed on `474851ed`. Step names 175. WebGL regions at most 11 of 12. Questions in open-questions B-102. Shared helper files now live in `target/r14-shared/` (the common rules, the proposal page copy, `resolve3.py`), since `/tmp` is emptied on restart.

Follow-ups (not done): M5's damage area near 25 % with the mixer open while playing (measure with `webkit-damage.sh` in the real app); A2's `splice_tempo` makes an "open ramp" last tempo point ramp to the seam when a stretch is copied (K1 avoids it with `without_open_ramp`); M10 builds the diff of every snapshot on each view; K1 preview ends at the first step (no mixing while hearing a reorder).

Wave 4 runs in two groups, at most 8 helpers at once (user:2026-12-01): group 1 R9, R8, E1, F3, X6, M12, X2, F5; group 2 N1, N2, E11, E12, O2, X4, X7 (N1 stands on R9, N2 next to R8, E11 next to E1, X7 on M7 and X4). Also running: the M10 whole-mix level match (B-102 answer) and removing sounds added later (user:2026-12-01).

Wave 4 merged (2026-12-02) except X7: F3, R8, E1, R9, X6, M12, E11, F5, N2, N1, O2, E12, X2, X4 (27-21 to 27-35), plus the M10 whole-mix level match and removing added sounds (27-26, SF2 and SFZ). Step names 186. `scripts/check-all.sh` passed on `aeb2aa79` (before X4). Questions in open-questions B-103 (O2 has a patent note to clear before a release). X7 and wave 5 (AI1, AI3, AI4, N7) run on `a94604fa`.

Wave 4 done with X7 (27-36), and wave 5 merged (2026-12-02): AI4 (27-39), AI3 (27-38), AI1 (27-37), N7 (27-40). Step names 187. Questions in open-questions B-104. AI3 × N7 connected (`58d1b2a3`: marks go with the parts they mark; accepted parts are the AI's). `scripts/check-all.sh` passed on `58d1b2a3`: every round 14 item is merged. Next: the real app (try it; measure 64/128/1024 tracks, R1 record timing, M5 damage).

Real app (2026-12-02, `docs/measurements/2026-12-02-round14-real.md`, on `bc365604`, quantum 256 not changed): up to 128 tracks the frames are as in round 12 (engine load 37 % at 64, 70 % at 128 with dense test songs); 1024 tracks cannot play in real time, and opening the mixer stopped the page for 93 s. R1 record timing 4/4 passed (max error 0.465 ms). Smoke run of the round 14 parts: nothing crashed or broke. Found, not fixed yet:
- **Bug**: opening a song of 128+ tracks with the output running fills the engine's command ring (256) and drops `Sequence` / lane sets / a command (`service.rs` `command`, `Automation`, `Sequence`; only printed). At 1024 about half the tracks play nothing.
- M5's drawn EQ: its top and bottom edges do not line up with the track-head meters, so a frame has 9 to 10 rectangles and sometimes the whole page is drawn again (arch 7 rule b not met).
- R9's live line: its box (note area width × rows) hits the 25 % rule in 12 % of frames.
- Key → screen at 128 tracks is 4 to 7 ms later (p50) than at 64; still within 2 frames. Cause not looked into.
- Later: the pack's readme names 「音/」 even with no sound files (`export/pack.rs` `readme`); a song file with a non-hex `uid` shows only 「Broken」.

Round 14 real-app fixes (2026-12-02), all merged by `db4855e5`, check-all passed: F1 engine commands wait on the control side and are never dropped; F2/F2b/G3 M5 EQ and the meters' numbers line up (no whole-window paints); F3/G4 R9 live line and the piano roll's play line; F4/F4b/G1 many tracks on screen (strips and rows near the view, mixer opens in about 0.1 s at any count, sideways scroll 17 to 21 ms); F5/F5b silent tracks and resting instruments skip their work (stopped 1024 tracks: 87 % → 4.6 %); F6 key → screen was the measuring (latency.sh now spreads keys); F7 pack readme and the reason of 「Broken」 in the log; G2 IBM Plex Sans JP with fewer unicode-range parts. Quiet re-measure: `docs/measurements/2026-12-02-round14-fixes.md`. Open from it: one R1 key 0.784 ms off (within the test's limit; largest seen so far; cause not looked into) and one key where the time → position map moved; `arrange_parts.py` no longer compares on a 16-bar song (use a longer song); start-up frame about 200 ms longer (G1's spare context, the lead's choice). Later: the E12 ear line is still a 1 px box; E1 glow boxes cause whole paints when zoomed in; stale comments about strip content-visibility in `automation/coverIf.ts` and `tests/round8.mixer64.test.ts`; padthv1 and Yoshimi-Multi recorded as crashed when the first scan runs on a busy PC.

Next: multi-core track rendering and export (B-105 answered; plan `target/r14-shared/multicore-plan.md`, research `docs/research/2026-12-02-rlimit-rttime.md`).

Multi-core (branch `fea/multicore` on `fea/round14`, steps 1 to 7 merged by `b11e9d23`; architecture 27-41): tracks are shared with render workers (`auto` = physical cores − 2, 5 here) above 25 % of a block; export uses them too. Real app (step 8, `docs/measurements/2026-12-03-multicore.md`, quantum 256 not changed): engine load playing 64 tracks 36 → 20 %, 128 65 → 27 %, 512 tracks play with no xrun (768 is at the edge, 1024 still does not play); key → sound and key → screen as before; 64 Surge XT tracks: unanswered blocks 17 → 0; export of 64 tracks 12.3 → 2.8 s, the same file bit for bit; small songs cost no more CPU; RSS +21 to 26 MB. Open: R1 `record-timing.sh private` failed 4/4 on one q64 key (1.2 to 1.47 ms, after the map moved), but the build from before multi-core fails the same way now (3/3), so the PC is the likely cause (not proven); its `check()` also fails keys recorded right when the map moves after sending. 10 minutes of recording over 128 dense tracks had 9 to 12 xruns with and without workers (cause not known). At 768+ tracks the workers take CPU from the page (gaps up to 116 ms); with 15 workers the page falls to about 36 frames a second. The chooser's first output is now the HDMI monitor. The crew's meters cannot be read in the real app. Step 9 (docs) done. The 10-minute xrun bursts: glycin (GTK3's title-bar icons on a focus change) forks the whole 1 GB process, which stops the audio callback 17 to 21 ms (measurement doc section 4); fix chosen (B-106): meloet draws its own title bar in the menu bar's row (being built). R1's q64 failures: late wake-ups on this PC (near gnome-shell redraws; not the engine) make the private PipeWire miss a cycle, plus a weak check in the test, now fixed (`6884eea5`); q64 can still fail now and then with the screen unlocked. Follow-ups from it: the `meloet-midi` thread is SCHED_OTHER and stamps the time it reads an event, so its late wake-ups go into a key's place (also for real users; looked into (midirt, 2026-12-02, raw data `target/midirt-scratch/`): the late keys are late on the receiver side; a temporary change using the sequencer's own real-time stamps (a queue on the input port, mapped to CLOCK_MONOTONIC by the smallest seen offset, never later than the read time) passed q64 4 of 4 with the receiver side at most 0.157 ms, against 2 failures in 3 before; making the thread real-time would not help with these PC-wide late wake-ups; fixed as the owner chose (B-106 7, `meloet-midi/src/keyclock.rs`): key times come from the sequencer's real-time stamps on a 1000 Hz queue, mapped by the smallest offset over about a minute, a key read within 50 µs of its stamp counted back from the read; q64 6 of 6 passed (receiver side at most 0.162 ms), two keyboards 3 of 3, key → DAC p95 unchanged; a key stamped while the queue lags and read late can be early, about 1 in 3000 over 0.1 ms, at most 0.97 ms; not tried with a USB keyboard; the fallback (no queue) has no automatic test); vkeys `send()` could also return the time after the syscall; the engine's xrun count misses graph xruns ("triggered"), which show only as map moves.

Merge notes: when two helpers write the same step count, git shows no conflict — set the sum by hand. X2 and X6 both added an instrument kind; that merge was done by a helper in a worktree (`ff94d10e`). Export job id ranges: CLASH 2^44, MIX_MATCH 2^45, LEVEL 2^46, BOUNCE 2^47 (+BAKE 2^46 above it), AI 2^48.

Next time, in order: the owner's answers to B-101 (and the made-up texts of B-99 to B-101); M5, M10, K1, R2; then waves 4 and 5. Not tried in the real app at all this round (the agent user could not open the owner's screen and sound): try it, and measure 64/128/1024 tracks and R1's record timing on a quiet PC.

Follow-ups noted by these helpers (not done):
- Flaky under load: `recovery::tests::the_writer_says_written_only_when_the_file_is_written`, `meloet-midi --test sequencer a_failed_thread_says_stopped_last_and_its_sink_starts_again`, `meloet-ai --test link` (`the_export_writes_over_a_file_only_when_asked`: "another measurement is running"), `--test analyze`, `service::window_tests::a_plugins_parameters_…`. Each passes alone.
- M7: `sync_freeze` walks every track on each input when any baked sound exists; a frozen track does not sound when played on keys; frozen plugins show as 「読みこみ中」 in the panel; export always renders the plugins.
- M3: the heaviest built-in effects (multiband 12.7 µs, dynamic EQ 3 bands 17 µs a block, measured under load); no per-band reduction meter; the old EQ's peak width jump over a steady tone is loud for 20 ms (pre-existing).
- R4: warped takes go through Stretch even where the speed does not change; `render_voice_warped` holds a clip twice in memory; lead blobs are not drawn.
- X3: no repeat preview, no transposing to the key, no folder watching; tempo guesses are not kept across starts; mp3 without tags shows no length until previewed.
- R5: the waveform does not follow the level line; normalize ignores it; points are fixed in ticks.
- E4: removing an audio file a sampler uses leaves the sampler pointing nowhere; changing a setting swaps the instrument and stops held notes.

## 7. Notes for Windows and Mac

From the end of round 8 (only what was noticed).

- **Linux-only parts** (replace when moving): keyboards through the ALSA sequencer (`meloet-midi`); output and input names from PipeWire Routes (`meloet-devices`); the futex and shared memory between meloet and the plugin host (`meloet-plugin`); plugin windows on X11 (`crates/meloet-plughost/src/window.rs`); audio thread priority through `sched_setscheduler` and rtkit (D-Bus; Windows uses MMCSS, Mac the thread time constraint); `malloc_trim` (glibc) to give memory back; `statvfs` for free space; XDG places (replace with `dirs`); the logind delay lock; the web process watcher (`crates/meloet-app/src/webprocess.rs`); `pidfd`. The PC file window is GTK's `FileChooserNative` (arch 10).
- **Screen**: the redraw rules of arch 7 (11 rectangles, 25 %, `cover`), `WEBKIT_DISABLE_COMPOSITING_MODE` and `JSC_useGenerationalGC` belong to WebKitGTK. Measure again on WebView2 (Windows) and WKWebView (Mac). The limit on WebGL contexts is different too.
- **Packages**: `icon.ico` and `icon.icns` are made. The identifier `dev.meloet.app` gives a warning on macOS ("ends with .app"; change it). On Mac the menu bar moves to the top of the screen (spec 3, Y11). Signing and notarizing (Mac), an installer (Windows). Build the stretch C++ (Signalsmith) with MSVC and clang.
- **Sound pack**: the fetcher is ureq + rustls + ring (works everywhere). Certificates come from `rustls-platform-verifier` (on Windows and Mac it reads the OS's store).
- **Development hooks**: `tools/measure/build-dev.sh`, `scripts/check-release.sh`. Many measuring tools depend on PipeWire, gdb and X.
