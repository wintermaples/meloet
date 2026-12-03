# meloet — to you, who come next

meloet is a DAW for people who have just bought a MIDI keyboard. The owner decides the design and the direction.
Read this document first. Then read [`CONTRIBUTING.md`](CONTRIBUTING.md) (branches, pull requests, what belongs in `main`), [`docs/architecture.md`](docs/architecture.md) (the structure, the promises and the reasons), and [`docs/spec/README.md`](docs/spec/README.md) (the design spec, the source of truth). If a `CLAUDE.local.md` is there, it holds what is true only for this PC and its user.

You are not the first one here, and you will not be the last. Leave things so the next one can pick them up.

## How to work

- You are the lead. You design, split the work, ask helpers, receive and check their work, and put it together. **Do not write large pieces of code yourself.**
- The helpers are the five in `.claude/agents/` (four for building, one for research; the owner). Helper files and the commands helpers use to consult another model pin the full model name (`model: claude-opus-5-5`, `claude -p --model claude-fable-5-2` …); in the prose of documents the short names (`opus`, `sonnet`, `haiku`, `fable`) are fine (the owner).
  - `meloet-light` (haiku, effort medium): light, mechanical work with exact instructions: running checks and returning only what failed, gathering facts from the code, small edits whose form is fully given, screenshots and counts. Never designs or decides. When stuck it asks sonnet, then opus, then returns to the lead.
  - `meloet-impl` (opus, effort medium): screen parts, band frames, settings, wording, tests, tools and scripts, documents and translations, plain Rust with no tricky logic. When it is stuck, it may ask Fable how to implement or fix.
  - `meloet-hard` (opus, effort xhigh): the audio thread, unsafe and FFI, communication between threads and processes, WebGL, the core of the promise between Rust and the screen, the data shapes of core, measuring speed and memory. As soon as it feels even a little stuck, it asks Fable how to implement or fix.
  - `meloet-very-hard` (fable, effort medium): work whose logic is complex, not easy Rust code (timing and position rules, recording and take rules, undo and merge rules over several clips, real-time engine changes with subtle invariants, signal processing algorithms, concurrency protocols, tricky state machines).
  - `meloet-research` (sonnet, effort high): searches the internet. Writes no code.
  - Helpers ask Fable through the Claude Code command line, read-only, always with effort medium: `claude -p --model claude-fable-5-2 --effort medium --tools "Read,Grep,Glob" --allowedTools "Read,Grep,Glob" -- "<question>"` from the root of their worktree (the owner). The helper files say how.
  - Choosing: if you cannot tell whether a job is normal or hard, choose hard; if a hard job also holds complex logic, choose very-hard.
  - If you create or change a helper file in the middle of a conversation, you cannot call it by name in that conversation. Then call the general helper with the same model and effort, and have it read the helper file first.
- Helpers do not know what was said before. When you ask, write everything: which files, under which rules, and how to check. When several work at the same time, give each a separate directory, and use `CARGO_TARGET_DIR=target/<name>` and `cargo -p` so builds do not clash. One `target/<name>` grows to 4 to 9 GB. After you merge a helper's work, delete its target (keep `debug/` and `release/`). Check after a merge in the real working tree's `target/` (no `CARGO_TARGET_DIR`). Do not reuse a helper's `target/<name>` (even with a different path, the same crate is taken as the same thing, and things built on the helper's old base are used as if new).
- Do not work on `main`, and do not merge into `main` yourself. Before starting a piece of work, make a branch from `main` and switch to it (`git switch -c <name>`); the name starts with the kind of work (the owner): `fea/...` adds a feature, `fix/...` fixes a feature, `doc/...` changes only documents, `refactor/...` is refactoring, `chore/...` is anything else. Commit on that branch. When the work is ready, push the branch and open a pull request (`gh pr create`, following `.github/pull_request_template.md`); the checks on GitHub (`.github/workflows/ci.yml`, the same as `scripts/check-all.sh`) must pass. Only the owner merges pull requests (the owner). Release only when the owner asks.
- `main` holds only the product and what is needed to build, test, measure and document it ([`CONTRIBUTING.md`](CONTRIBUTING.md) has the list). Working notes, bug reports of a sweep (`docs/bugs/`), measurement logs, research notes, screenshots for checking, prototypes and scratch programs may live on a work branch while the work goes on; remove them before the pull request is ready (the owner).
- When several work at the same time, put each helper in its own worktree (the Agent tool's `isolation: "worktree"`). Worktrees are made **from main**, so write `git reset -q --hard <the work branch's head now>` at the start of the request. Have the helper make a symlink for `ui/node_modules`, and do not let helpers commit. When they finish, the lead checks in the helper's worktree, commits, and merges into the work branch.
- After a merge, look over the whole thing, not only the places that clashed. git sometimes puts an arm added at the end of an enum into a different enum next to it. `scripts/check-all.sh` does not read the Python tools (`tools/`), so if you touched them, also run `python3 -c "import ast; ast.parse(open('<file>').read())"`.
- When two screen helpers build at the same time, the lead first puts the seam in place, small, and commits it, before asking (the seam: a state module both read, or a part where one makes the container and the other makes the content; for example `ui/src/state/view.svelte.ts`, `shown.svelte.ts`, an empty `NoteListPanel.svelte`, and so on).
- Check what you get from helpers yourself (build, test, run). Do not take "done" as it is.
- In requests to helpers, write: "do not use a background wait (a loop like `until ! pgrep -f …; do sleep …`)". `pgrep -f "<text>"` also matches the line of the `bash -c` that runs the loop itself, so it never ends. The helper stops there, waiting. When a helper does not come back, or after it ends, look with `ps -u "$USER" -o pid,ppid,etime,args | grep -E "sleep|until"` and stop any loops left (do not stop the parent `claude`).
- When several work at the same time, half-written changes get mixed in the same files. Write in each request which files that helper may touch ("read it again first, and add to it", too). When they get mixed, make a scratch worktree with `git worktree add --detach <dir> HEAD`, copy in only that helper's files, check there, commit there, then `git update-ref refs/heads/<the work branch> <commit>` and `git reset -q` (do not touch the other helpers' half-written files). A symlink for `ui/node_modules` is enough.
- Ask for large work that changes the promise in two passes: first, have one helper make only the shape of the promise, the TS types and the fake scenes, and commit; second, ask core and the screen of two different helpers at the same time.
- When you measure speed, make the PC quiet (stop other helpers' builds and apps, and check that no other meloet is running). Write down numbers taken in unclean conditions together with the conditions. The memory trend (RSS) can be read even if a little unclean.
- To measure things that move only on the screen (scrolling, zoom, drag) in the real app, use `MELOET_UI_SCRIPT` (an automatic helper inside the page that runs only when measuring) and `MELOET_OPEN_SONG` (start with a song open) (`tools/measure/ui-script.sh`).
- When a helper says it "was stopped", ask the owner before starting a new helper.
- When a helper stops at the usage limit, call it back after the limit resets with `SendMessage` (the helper's id): "continue from where you stopped". Its worktree and conversation stay as they were. **While you may call it back, do not clean up its worktree** (if you do, you cannot call it back). If the owner asks, make a one-time `CronCreate` booking for the time the limit resets (it works only during this conversation).
- Helpers' scratch files can end up in a place shared with other helpers. In the request, have each helper put its own mark at the start of file names (`k3core2-` and so on).
- Research goes to meloet-research. Primary sources first. Have it return the source and the confidence (A, B, C).
- Do not write from memory. For fast-moving parts such as Tauri, Svelte, cpal, pipewire and alsa, read the docs or the source of the installed version first (`~/.cargo/registry/src/`, `ui/node_modules/`).

## When to stop and ask, and what you may decide

- Ask: looks or wording that are in neither the spec nor the mocks. Places where you cannot go on without breaking a rule. sudo. When you want to make the scope wider. Write questions for the owner in the pull request ("Open questions for the owner").
- You may decide: inner structure, names, how to write tests, how to split work among helpers. When you decide, leave one line with the reason (in chapter 10 of `docs/architecture.md`). Decisions about how to read the spec, or made where the spec and the mocks say nothing, go in `docs/spec/7-readings.md`.

## Rules

- Rust, Tauri 2, Svelte 5 and TypeScript.
- Code is under both MIT and Apache-2.0. Do not bring in GPL or AGPL parts. Keep watching with `node licenses/check.mjs`. Do not change files of MPL-2.0 parts. The font (IBM Plex) stays OFL-1.1; use the @fontsource woff2 files as they are, without changes.
- The screen runs at 60 Hz. Large faces (piano roll, arrange clips, meters) use WebGL. Do not use Canvas 2D for large faces. Text and small parts are plain HTML.
- While dragging, only the screen moves first, and on release one intent is sent (one drag is one step). The original position is shown with a gray.7 border. Esc is first in the key order and stops the drag (`cancelDrag` in `ui/src/state/drag.svelte.ts`). Only the mixer changes the sound during a drag: it sends a "change only the sound" intent (`commit: false`, at most one per frame), "decides" on release (`commit: true`, one step), and Esc sends `CancelMixPreview` (`ui/src/parts/mixDrag.ts`).
- Only `ui/src/bridge/` (and `crates/meloet-app` on the Rust side) knows Tauri.
- The promise between Rust and the screen: greeting, get ready to listen and then fetch the whole state, rev, the screen sends only intents, Channel, telemetry in binary, urgent news at once. Details are in chapter 3 of `docs/architecture.md`.
- The crate split is in chapter 1 of `docs/architecture.md`.
- OS-specific code lives in `<crate>/src/linux/` or `<crate>/src/<module>/linux/` (and `windows/` beside it, which answers "not supported" until it is written), shared primitives in `meloet-os`. Nothing outside those folders calls an OS API directly (`libc::`, `/proc`, XDG variables), except tests marked Linux-only. Every crate but `meloet-app` is checked for Windows (`x86_64-pc-windows-msvc`) in CI.
- Keyboards are plugged and unplugged through the ALSA sequencer. Output and input names come from PipeWire Routes. Sound goes through cpal.
- Show the buffer that is really running. PC-wide settings (such as PipeWire's quantum) are not changed, neither by meloet nor by you. Only read them.
- On the audio thread and the render workers, do not allocate memory and do not wait on locks. Tests watch this by machine (`crates/meloet-engine`, `crates/meloet-sound`). Values move smoothly over 20 ms; when swapping effects or instruments, overlap 10 ms. Stop NaN where signals are summed, and set denormal small values to 0 in loops (do not set FTZ or DAZ).
- Write the built-in effects ourselves (`crates/meloet-sound/src/effects/`). Sound material is only CC0, CC BY or MIT (not CC BY-SA). Credits are in `NOTICE` and in 「meloet について」; `node licenses/check.mjs` watches the material too. How the material is made lives in the repository (`tools/sounds/`); the built packs go on GitHub Releases (ask the owner before uploading).
- Plugins run in a separate process (`meloet-plughost`; the same plugin goes in one process). Do not use stdout or stderr for communication. Watch for a stop by time (chapter 20 of `docs/architecture.md`). Start child processes one at a time with `meloet_plugin::launch::spawn` (because of LLDB in VS Code). Formats are VST3 and LV2 (CLAP is not in).
- Use numbers by their names in the spec (`color.gray.4`, `size.meter.slim`, `space.3` …), as they are, from `ui/src/design/tokens.ts`. Do not add colors, text sizes or spaces on your own.
- Screen wording lives in one place, `ui/src/text/`: `ja.ts` is the source (Japanese, with sources), `en.ts` follows it key by key with the same holes; the screen reads them through `index.ts` (`t()`). Do not change a single character of the spec's wording (`docs/spec/`). Text found only in a mock is used as written in the mock (with its source). Text the owner decided has the source `user`.
- When the mocks and the spec disagree, the spec is right. Make a list of what you fixed.
- Parts with no content yet are not removed; show them in the "disabled" state.
- Positions in a song are in ticks (a quarter note = 1920). Tempo is always quarter notes per minute (whatever the time signature). A recorded key is put at "the position that was reaching the ear at the moment it was pressed". Quantize is only an edit (chapters 11 and 12 of `docs/architecture.md`).
- Every operation that changes the song is one "undoable step" (`meloet_model::History`). A take, once made, never changes its content. Editing notes puts a new take with a new id in the same place, and the number of takes does not grow. Intents point at a take by its id and an index inside it; an intent with an old id does nothing. The selection is held by core and comes back with undo (chapter 16 of `docs/architecture.md`).
- The screen keeps only the takes in use and the 16 newest (`keepOnly` in `ui/src/bridge/take.ts`). What undo can go back to is held by Rust's undo history.
- The song file is versioned JSON (now version 7; version 6 still reads, and meloet 0.3.x and older do not open 7. Optional fields inside version 7: `arp`, `knobs`, `comp`, `tune`, `mixer.master.automation`, a master entry in `foldedLanes`, the scale's `highlight`, the effect kinds `gate`, `deEsser`, `saturation`, a plugin instrument's `outputs`; each is left out at its default (architecture 14). Versions 5 and older cannot be read. Plugin state is base64. Fields for plugins or SF2 that are not found are written back as they were read. Mute sets are an optional field `muteSets` inside version 6, left out when there are none; meloet 0.2.x opens such a song but drops the sets when it saves). Keep the safe way of writing and `.prev` (chapter 14). When you change the shape, decide how the version is handled.
- Unsaved changes are written to the recovery file (when the PC shuts down, and 2 seconds after a change), with the same safe way of writing (chapter 15).
- The WebGL context budget is 12 (WebKitGTK allows up to 16, and dropped canvases count until GC). One per region, reused (chapter 7). Contexts are made when a region's box arrives (at start, when a band opens) (`getContext` stops for 50 to 200 ms each time, so do not make one while a person is playing). Things that change at 60 Hz go in small regions; no layout every frame. There are at most 10 regions now (8 in the real app).
- meloet sets `WEBKIT_DISABLE_COMPOSITING_MODE=1` at start and draws the page on the CPU (from WebKitGTK `2.52.6-0ubuntu0.26.04.2`, without it the page goes the compositing-layer way and key → screen is 8 to 10 ms longer; see the note in chapter 7 of architecture). On the CPU way, when one frame has 11 or more dirty rectangles, or 25 % or more of the bounding rectangle, the whole bounding rectangle is drawn again ("WebKit drawing on the CPU" in chapter 7 of `docs/architecture.md`). When you add something that changes at 60 Hz: in the top band, put it under the `masterMeter` canvas with `use:glSlot={{ kind: "cover" }}`; elsewhere, put it under the same canvas as things that change in the same frame, or line up its top and bottom edges with them. After adding, check with `tools/measure/webkit-damage.sh`.
- Comments only where the intent is hard to see. Do not write why something changed or its history. Commits small and often.
- Do not record when something was decided, in documents, comments or source marks; write only the decision and, where it helps, who made it. git keeps the dates (the owner).
- Documents and code comments are written in English (the owner). Use the words of `docs/spec/glossary.md`.
- When sudo is needed, show the command and ask.

## Structure (at a glance)

```
crates/
  meloet-os        what the crates share of the operating system, in linux/ and windows/: the one clock (clock.rs), futex sleeps (futex.rs), whole-file writes, folder syncs, free room and private folders (fs.rs), meloet's folders (dirs.rs), whether a process is gone (process.rs), real-time priority and the SIGXCPU guard (rt.rs), the user this process runs as (user.rs), the file of a local socket (socket.rs)
  meloet-model     song, track, clip, take, note (pure data), the tempo map (tempo_map.rs), undoable steps (History), the rules that turn recorded events into takes (Recorder), editing notes (notes.rs), quantize (quantize.rs), CC points (controls.rs), moving clips (arrange.rs), sounds and groups (instrument.rs), drum kits (drums.rs), mixer and effect parameters (mixer.rs, effects.rs), whole sections (sections.rs), factory effect presets (presets.rs), the arpeggio setting (arp.rs), the knobs of built-in sounds (knobs.rs), comping (audio/comp.rs), turning keys into audio (audio/bounce.rs)
  meloet-protocol  the promise between Rust and the screen (version 42; the telemetry binary is version 6). TS types are written out to ui/src/bridge/generated/. The intents: `Command` and how an intent is read by its `type` in command.rs, one enum per feature in command/. Plugin windows and parameter shapes in params.rs, things added later in added.rs, tempo, time signature and markers in timeline.rs
  meloet-engine    when the audio threads ask for priority (priority.rs), the sound flow, the instrument interface (Instrument), track seats, the mixer signal path (mixer.rs), meters, the cpal output, transport (transport.rs), the position reaching the ear (clock.rs), the ring of the master's sound for analysis (analysis.rs), the arpeggio (engine/arp.rs), the knobs of built-in sounds (knobs.rs), the render workers (crew.rs) and when they take part (engine/sharing.rs), the cpal host and finding a device by name (linux/host.rs)
  meloet-sound     sound parts: the sample player (sampler/), SF2 reader (sf2/), 9 effects (effects/), sounds made by calculation (synth/), the phrases of a sample's ▶ (phrases.rs), malloc_trim and memory counts (memory.rs, linux/memory.rs)
  meloet-plugin    plugin keys and the keys that group them, kinds, the scan record (the usual plugin places in linux/places.rs), shared memory (ipc/, linux/shm.rs), communication with the plugin host (wire.rs, version 10), starting children (launch.rs, linux/launch.rs), plugin presets (presets.rs, presets/: .vstpreset files and LV2 preset bundles), Surge XT patches inside states, .fxp files and modulation (surge.rs, surge/), where presets and Surge XT's data are on Linux (linux/presets.rs)
  meloet-plughost  the plugin host process (host and scan). VST3 (formats/vst3.rs, linux/vst3.rs), LV2 (linux/lv2.rs, linux/lv2/), windows (window.rs, X11 in linux/window.rs), the audio thread (rt.rs), the main thread (control.rs, its poll in linux/main_loop.rs), VST3's run loop (linux/runloop.rs)
  meloet-stretch   stretch and pitch (the Signalsmith Stretch C++ headers copied into vendor/ without changes, a C interface and a safe Stretcher, Follower that follows step by step, and render), the pitch detector and the tuning curve of 「音程を寄せる」 (pitch.rs, tune.rs). C++ and unsafe only here
  meloet-midi      ALSA sequencer (linux/). Plugging and unplugging keyboards. meloet-vkeys (a virtual keyboard for tests. --name)
  meloet-devices   reads PipeWire Routes (human names) and settings (the fixed quantum), in linux/
  meloet-songfile  the song file (lib.rs: versioned JSON, reading, saving whole with .prev; a file per part of the shape, such as routing.rs, freeze.rs), the recovery file (recovery.rs: its place, its shape and the thread that writes it), songs that core's tests build on (test_help.rs, feature test-help)
  meloet-analysis  what meloet measures of sound: the FFT (fft.rs, by rustfft), a rendering heard as numbers (hearing.rs: BS.1770 loudness, K-weighting, band levels; the true peak in hearing/true_peak.rs, the clash map in hearing/clash.rs) and the analysis thread for the spectrum, the finishing meters, the tuner and 「聞きくらべ」 (live.rs, live/)
  meloet-soundfiles  the sound files on this PC that are not part of a song: the sound pack (its catalog catalog.rs, the fetch over HTTPS fetch.rs, unpacking untar.rs, its samples read into memory on a thread of their own lib.rs) and the SF2 and SFZ files the person added (copied in, listed, read: sf2store.rs, sfzstore.rs), a tiny pack for core's tests (test_help.rs, feature test-help)
  meloet-export    the file half of the export: wav, flac and mp3 files (sink.rs), the head of every wav meloet writes (wav.rs), song information in the files (tags.rs, info.rs), the waveform of 「書き出しました」 (wave.rs), folders put in place the safe way (outfolder.rs, folder.rs), the disk a file is on (linux/), the picture its users' tests put in a file (test_help.rs, feature test-help)
  meloet-smf       standard MIDI files (not meloet-midi): the reader and writer (smf.rs), the song or a part of it as a file of format 1, shared by the export dialog and the AI (lib.rs), a file brought into the song as one step (import.rs), the song its users' tests build on (test_help.rs, feature test-help)
  meloet-testkit   the test helpers several crates share (temp_dir, wait_until, write_wav); only ever a dev-dependency
  meloet-core      the owner of the state. Plugin scanning and plugin host processes (plugins/: scanner.rs, hosts.rs, housed.rs), the shelf's "added later" (catalog.rs), loading plugins (play/plugs.rs), windows and 15-C (play/windows.rs), plugin parameters (play/params.rs), command → state → diff with rev (state/commands.rs: what every intent does first, then one arm per feature; a feature's arms in state/commands/<feature>.rs). Band rules (layout.rs), intents for play, record, undo and the piano roll (play.rs), the save flow (state/songs.rs), export (the rules exporting.rs; the jobs export.rs, export/job.rs; plugins/export.rs), when the recovery file is written (state/recovery.rs), connecting again (service.rs), what the rules know of the sounds (instruments.rs), the rules of the sound pack's fetch (state/pack.rs), engine seats (play/seats.rs), the shelf (play/shelf.rs), mixer intents and sending them to the engine (play/mixer.rs, play/mixsync.rs, feed/mixbook.rs), what the rules tell an engine (feed.rs), AI asks and answers (ai.rs, state/ai.rs, play/ai.rs) and the door for a rule (ai/rule.rs), batches of steps made one or taken back and the inputs held while one is open (state/batch.rs, play/batch.rs), songs opened or saved lately (recent.rs), mute sets (play/mute_sets.rs), key names for the AI (play/keynames.rs), reading and putting a plugin's whole state (play/plugs/stateput.rs), the MIDI export dialog's part (exporting/midi.rs, exporting/numbers.rs) and MIDI import's intents (play/midi_import.rs, state/midi_import.rs), 「音が大きすぎます」 (tooloud.rs), the new-version notice (updates.rs), the person's effect presets (presets.rs), drum patterns (patterns.rs), keeping what was just played (play/recent.rs), the gain that matches a loudness target (exporting/loudness.rs), the key of a baked sound (bakekey.rs), the number of render workers (render_threads.rs), what needs the OS (plugins/linux/control.rs, export/linux/)
  meloet-app       the Tauri shell. The web process watcher (linux/webprocess.rs), the PC file window (pcwindow.rs, linux/pcwindow.rs), the logind delay lock (linux/logind.rs), one meloet per user (single.rs, linux/single.rs), hooks only for development (devhooks.rs, linux/devhooks.rs)
  meloet-ai        the AI link: the socket (port.rs, linux/port.rs) and the MCP tools (tools.rs, tools/*.rs; batch.rs, plugstate.rs, presets.rs, surge.rs …), the writes that are rules (rules.rs, rules/*.rs: notes, clips, timeline, automation), tracks by number or id (trackref.rs), the private temporary folder (scratch.rs), a file heard as the link hears a rendering (heard.rs). Tools listed in docs/development/ai-tools.md
  meloet-mcp       the bridge an AI app starts (/usr/bin/meloet-mcp): copies stdio to meloet's socket, answers by itself while meloet is not there (linux/ and windows/ of its own)
ui/
  scenes/          the fake transport and the fake scenes: a page of their own (scenes.html, `npm run build:scenes` into dist-scenes/), never in the product page (scripts/check-no-scenes.sh)
  src/bridge/      the only place that knows Tauri (a page outside meloet puts its transport in with installTransport)
  src/design/      numbers (by their names in the spec)
  src/text/        wording (ja.ts the source, en.ts the English that follows it, index.ts what the screen reads)
  src/gl/          the WebGL helper (regions, reuse, budget)
  src/time/        the screen's tempo map (tempoMap.ts. Tested with the table of Rust's answers, tempoMap.table.json), bar and beat lines, loops in bars (bars.ts), the shown position (position.ts), the position while another order of sections is heard (heard.ts)
  src/model/       pure readings of the state shapes that two parts or more share: names, words, clamps, no px, no DOM (mix.ts, params.ts, notes.ts, lanes.ts …)
  src/geom/        the lanes' coordinates: tick ↔ x and the rows (lanes.ts), the ruler (ruler.ts), folders and the tempo band (folders.ts, tempoGeom.ts), the fader scale (faderScale.ts)
  src/state/       the state two groups or more share: the app state (app.svelte.ts), the range in view (view.svelte.ts), the drag in progress and its cancel (drag.svelte.ts), the take shown (shown.svelte.ts) …
  src/parts/       parts two features or more use that know no feature: buttons, fields, scroll bars, term tips (tip.svelte.ts), menu lists and context menus (menu/: contextMenu.svelte.ts), where a floating box opens (place.ts), the mixer's drag intents (mixDrag.ts), hiding parts by width (fit.ts) …
  src/commands/    keys and operations: the default keys (chords.ts), the key handler and the Esc order (keydown.ts), the dialog that has the keys (back.ts), the keys the person sets (shortcuts.ts), the key list (keyList.ts), the command palette's table (palette.ts)
  src/features/    one folder per feature (arrange, tracks, pianoroll, mixer, params, shelf, timeline, automation, history, transport, input, status, settings, export, song, plugins, ai, takes, pack, help, palette); its face index.ts re-exports what the shell and other features import from it
  src/features/pianoroll/  the piano roll band (what is open in it band.svelte.ts, drag drag.ts, CC lanes cc.ts)
  src/features/mixer/      the mixer band (strips, faders, pan, sends, inserts)
  src/features/params/     the params panel on the right (built-in effects BuiltinList, plugins PluginList. The table is bridge/paramTable.ts)
  src/features/takes/      the comping band (「いいとこ取り」)
  src/features/help/       the about dialog and the key list dialog (the table is src/commands/keyList.ts)
  src/shell/       App.svelte and what only it places: the band frames, the borders a person drags (panes.svelte.ts), the WebGL engine's start (Surface.svelte), the menu bar (menu/: menus.ts)
  src/dev/         an automatic helper inside the page that runs only when measuring (MELOET_UI_SCRIPT)
  tests/           the screen tests, in the folders of src/ (<layer>/, features/<feature>/, shell/), named by what they check; scenes/ for tests of the fake scenes, support/ for what tests share (setup.ts), fixtures/ (some written by Rust's tests)
docs/
  spec/            the design spec, the source of truth (README.md, chapters 1-6, 7-readings.md, glossary.md; checked by tools/design/spec_check.py)
  design/mock/     copies of the mocks
  architecture.md  the structure and the reasons
  development/     for developers: setup, run, checks, the dev sound pack, development hooks, building the deb (README.md for every OS, ubuntu.md), the steps to install and try the deb on a real PC (install-check.md)
  user/            documents for users (README.ja.md)
tools/sounds/      makes the sound packs (URLs and sha256 in sources.json, build.py, the SF2 reader sf2.py, split.py that splits by sound, the built-in catalog catalog.json)
tools/patterns/    the drum patterns of the shelf (drums.json, built in)
tools/arch/        the module graph of meloet-core and the check of its layers (core_graph.py, core_layers.toml); the import graph of the screen code and the check of its layers, runes and vi.mock paths (ui_graph.mjs, ui_layers.json; --self-test checks the tool)
packaging/         the container that builds the deb we ship (Dockerfile. Used by scripts/build-deb.sh)
licenses/          the license watcher (check.mjs) and copies of the material licenses
vendor/livi/       livi 0.9.0 with one function added (instantiate_with_features, for the LV2 midnam update feature); raise it by hand
```

## Common commands

```bash
source ~/.cargo/env; export PATH=$HOME/.local/node/bin:$PATH
scripts/check-all.sh             # fmt, clippy, Rust tests, type check, screen tests, license watcher
scripts/check-all.sh --devices   # plus tests that need a keyboard or PipeWire
scripts/check-all.sh --release   # plus: no development hooks and no fake scenes left in the shipped form (scripts/check-release.sh. Heavy)
tools/measure/build-dev.sh [--keep-ui]  # before measuring: build release with the development hooks (feature dev-hooks + MELOET_DEV_HOOKS=1). With only `cargo build --release -p meloet-app`, MELOET_* does not work
cargo test --features dev-hooks  # Rust tests (check-all uses this form. They pass without the feature too, but the devhooks tests do not run)
MELOET_DOCKER_SG=1 scripts/build-deb.sh  # build the deb we ship in an Ubuntu 24.04 container (target/deb/. Needs the docker group)
MELOET_APT_KEY_ID=<key id> scripts/make-apt-repo.sh <deb> <output dir>  # make or add to the apt repository (docs/development/apt-repo.md; publishing is the owner's)
scripts/bump-version.sh X.Y.Z    # raise the app version everywhere and check nothing still says the old one (the skill .claude/skills/bump-version has the whole release steps)
python3 -I tools/design/render_mocks.py target/mock-png   # mocks to PNG
python3 -I tools/design/shoot_ui.py <output> [--jobs=N] [--theme=a,b|all] [--build] [--keep-going] <scene>  # fake scenes side by side with mocks (N at a time, default 8; builds ui/dist-scenes only when ui/ changed; --keep-going lists the failed shots at the end)
python3 -I tools/design/shoot_ui.py <output> --dom [<scene> ...]  # also write each shot's DOM (normalized) next to it, for moves that must not change the page
(cd ui && npm run build:scenes)  # the page of the fake scenes into ui/dist-scenes; in a browser: /scenes.html?scene=<name>&scale=100 of the dev server (npm run dev)
python3 -I tools/design/shots_diff.py <before> <after> [--png]    # the shots whose DOM (and pixels) differ between two --dom outputs
node tools/arch/ui_graph.mjs [--check | edges A B | users A | allowed]  # the layers of the screen code (ui_layers.json)
python3 -I tools/design/shoot_app.py <state>                # take pictures of the real app (target/shots/app/)
tools/measure/latency.sh --state stopped|playing|recording  # key → screen, key → sound
tools/measure/latency.sh --pattern mixed --piano-roll      # chords and fast keys, with the piano roll open
tools/measure/record-timing.sh private                      # error of recorded positions (our own PipeWire)
tools/measure/latency.sh --mixer --song <song> --state playing  # with the mixer open (show the virtual keyboard before start)
tools/measure/long-record.sh [--piano-roll] [--mixer --song <song>]  # record for 10 minutes
tools/measure/ui-script.sh                                  # scroll, zoom and drag automatically in the real app (frame times and memory)
tools/measure/app-watch.sh                                  # watch frames (busyMs) and memory of the real app
tools/measure/webkit-damage.sh                              # rectangles WebKit drew again (under gdb)
python3 -I tools/measure/remote.py ...                      # drive the real app from outside one step at a time (MELOET_PIPE, fake X events, record the output)
# AI link with real plugins (ignored by default; no DISPLAY needed; tests use their own runtime dir and temp folders):
cargo test -p meloet-ai --test plugstate -- --ignored       # Surge XT and ZamComp (VST3, LV2): state back, undo, save and open (about 30 s)
cargo test -p meloet-ai --test presets -- --ignored         # ZamComp (LV2, VST3) and ZynAddSubFX presets
cargo test -p meloet-ai --test keynames -- --ignored        # avldrums.lv2 (Black Pearl) key names
cargo test -p meloet-ai --test surge -- --ignored --test-threads 1  # Surge XT patches, modulation, effect types. real_with_the_sound_running plays (silent) through a real output: source env.sh, PIPEWIRE_RUNTIME_DIR=/run/user/1000 PIPEWIRE_REMOTE=/run/user/1000/pipewire-0, MELOET_SURGE_OUTPUT=<output id> (else the first usable one)
MELOET_PARAMS_OUTPUT=<output id> cargo test -p meloet-ai --test params -- --ignored  # choices and 50 sets on Surge XT and ZamComp; the sound runs only when MELOET_PARAMS_OUTPUT names an output (=list prints the ids); also effects_of_this_pc
cargo test -p meloet-ai --release --test analyze -- --ignored --nocapture  # time of analyze_bands and measure_mix (16 bars × 6 tracks)
cargo test -p meloet-plughost --features dev-hooks --test real_keynames -- --ignored  # also --test real_params, --test presets: the same in the plugin host alone
tools/measure/plugin-stop.sh / open-play-save.sh            # tests that stop plugins, tests that save and open
python3 -I tools/measure/window-rounds.py ...               # plugin windows dozens of times, 15-C hundreds of times
python3 -I tools/measure/make_song.py ... [--tracks N] [--instruments plugin,sf2,builtin --plugin <name> --sf2 <file> --effect-plugin <name>]  # songs for tests
python3 -I tools/measure/audio_app.py play|load|same|record-save|position|arrange ...  # audio clips (play 16, loading speed, same sound after save, recorded position, arrange frames)
python3 -I tools/measure/stretch_app.py position|prepare|load|kept|splice ...          # stretch (position, load while making, no remaking, swapping)
python3 -I tools/measure/export_app.py same|speed|flow ...                              # export (same as the output's sound, speed, the check flow)
python3 -I tools/measure/arrange_parts.py ...                                           # arrange frames part by part (--how task draws every frame)
python3 -I tools/sounds/build.py --out target/sounds/dev    # build the sound pack (material in ~/.cache/meloet/sounds-src, sources in sources.json)
ln -sfn ../sounds/dev target/debug/sounds                   # the development build finds the pack (release too)
python3 -I tools/sounds/split.py target/sounds/dev --out <dir> --pack <version> [--previous <previous catalog>] [--catalog tools/sounds/catalog.json]  # the shipped form: a tar per sound and the catalog (architecture 23-1, 23-9)
```

How to set up and run it: [`docs/development/`](docs/development/README.md) (per OS: [`ubuntu.md`](docs/development/ubuntu.md)). The READMEs for users: [`README.md`](README.md) (English) and [`README.ja.md`](README.ja.md) (Japanese); keep the two in step.

## Things to know on Linux

- Tests that bring PipeWire down use our own PipeWire and WirePlumber (`crates/meloet-engine/tests/private_pw/`). Do not stop the PC's own PipeWire. Socket paths are limited to 108 bytes, so put them under `$XDG_RUNTIME_DIR`.
- In the shell, writing `a && b && ( … ) & c` makes `&` send the whole list before it into the background. Put the line that sets variables and the line that runs in the background on separate lines.
- Helper worktrees are made in `.claude/worktrees/` (left out by `.git/info/exclude`). The clippy of `meloet-app` needs `ui/dist`, so in a worktree make an empty `ui/dist` for a short time.
- When the PC shuts down, the app's scope gets SIGKILL 5 seconds after SIGTERM (Ubuntu 26.04, GNOME 50 is Wayland only). Before power off, logind's PrepareForShutdown comes (if you hold a delay lock).
- The JavaScriptCore of WebKitGTK 2.52 runs only Eden GC when idle, and Full GC rarely comes. On a page that moves at 60 Hz, the WebKitWebProcess memory keeps growing. meloet sets `JSC_useGenerationalGC=0` at the very start of startup and does Full every time (`set_env()` in `crates/meloet-app/src/linux/webprocess.rs`, first in `main`). If the same variable is set from outside, that one wins. GC can be watched with `JSC_logGC=1` (writing the log is heavy, so stops look a little longer).
- The output chooser appears only when "no output has been decided yet + at least one keyboard". Measuring tools show a virtual keyboard (`meloet-vkeys appear`) before start.
- Even in debug builds, symphonia and `meloet-sound` are opt-level 3 (`Cargo.toml`). Without it, loading the grand piano takes 8 seconds.
- VS Code's 「meloet（デバッグ）」 uses CodeLLDB. When several child processes were started at the same time, lldb-server kept spinning with meloet stopped (no window appeared). Fixed by starting children one at a time and starting the scan after the screen's greeting. If either is removed, it happens again. A stopped meloet shows as STAT `t` in `ps` and in TracerPid of `/proc/<pid>/status`.
