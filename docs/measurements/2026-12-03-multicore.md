# Multi-core rendering in the real app (2026-12-03)

Step 8 of the multi-core plan (architecture 27-41, `target/r14-shared/multicore-plan.md`): the real app with the render workers on (`auto`, this PC: 5 workers beside the audio thread, used only while the tracks' work is over 25 % of a block) against the audio thread alone (`MELOET_ENGINE_WORKERS=0`, the dev hook). The commands and songs are those of `docs/measurements/2026-12-02-round14-fixes.md` ("before" below: the last run before multi-core, `fea/round14` at `db4855e5`), so the numbers compare. No product code was changed. Each part has the command, the numbers, and a reading that says only what the numbers say.

## Conditions

- Commit: `fea/multicore` at `b11e9d23`, working tree clean (only this file added). Release with the development hooks (`tools/measure/build-dev.sh` at 11:36 to 11:37, the page built with `MELOET_DEV_HOOKS=1`), in the real working tree's `target/release` (`target/release/sounds` → `target/sounds/dev`). Every tool ran with `--no-build` or builds nothing; the test binaries were built before their runs (11:57, 13:09, 13:44). For section 3 the commit before multi-core (`41648811`, the code of "before") was built in a worktree with its own target folder.
- Time: 11:38 to 14:40 (2026-12-02). Each run's start time, load average and the variables are in `target/mc8meas/cond/*.txt`.
- PC: AMD Ryzen 7 7700 (8 cores, 16 threads), 60 GB, kernel 7.0.0-44, PipeWire 1.6.2, WebKitGTK 2.52.6-0ubuntu0.26.04.2 on the CPU path, window 1920×1080 at 100 %. Surge XT 1.3.4.
- Workers: `auto` = the settings file's default (no setting written; stderr: "6 render threads (Auto; 8 physical cores, 16 usable)", "5 render workers run at real-time priority 20 (limit)"); "0" = `MELOET_ENGINE_WORKERS=0` (stderr: "0 render workers"); "15" = `MELOET_ENGINE_WORKERS=15` (every logical CPU but the audio thread's); "always" = `MELOET_ENGINE_SHARE=always`. Every worker ran `SCHED_FIFO` 20, the audio thread's priority, through the limits (not rtkit).
- Quantum: `clock.force-quantum` 256 (read with `pw-metadata -n settings 0` before every run; **not changed**), 48000 Hz. meloet ran 256 frames (asked 256) in every latency run. The private PipeWire of the record tests sets its own quantum and does not touch the PC's.
- Quiet: the only helper running; no `cargo` or `rustc` during a measurement; the owner's meloet not running (`pgrep -u wintermaples -x meloet`: none before all 67 runs; only the two idle `meloet-mcp` bridges of the owner's AI app). During the long record-timing runs only light commands of this helper ran beside them (file edits, small Python summaries). **Unlike before, the owner's screen was not locked** (`LockedHint=no`, `IdleHint=no`) and the owner's Chrome had an audio stream open on the line output (silent when that output was recorded). The 1-minute load average at a run's start was 0.06 to 11.0; it mostly shows the run before (meloet's own threads; 11.0 a minute after the 1024-track run with 15 workers).
- **Sound went to the HDMI output** 「HDMI / DisplayPort 2」 (the DELL S2725DC monitor, `alsa_output.pci-0000_01_00.1.hdmi-stereo-extra1`), the chooser's first choice now; before it was the line output. The PC's default output is still the line output, so a recording of "the default output's monitor" is silent (the first 10-minute run, section 4); the recordings of sections 4 and 5 name the HDMI output. Nothing was listened to.
- Run by `meloet-agent` with `~/.config/meloet-agent/env.sh`.
- Songs: `target/r14real/songs/r14real-N.meloet` (N = 16, 64, 128, 1024), round 12's `band8` and `band64` (`target/r12meas-songs/`, deleted after this run in a disk clean-up), and new ones in `target/mc8meas/songs/` (sections 1, 4 and 5).
- Raw numbers, logs and the scratch scripts: `target/mc8meas/` (not in git): `cond/`, one folder per run, `scripts/` (`aw.sh`, `awsum.sh`, `lat.sh`, `rt4.sh`, `ab.sh`, `absum.py`, `awplug.sh`, `plugsum.sh`, `sidewatch.py`, `sidesum.py`, `rec_check.py`, `export_keep.py`, `smoke.py`), Fable's answer `fable-1.txt`.

## Summary

"One thread" is `MELOET_ENGINE_WORKERS=0` on this commit, measured beside `auto` in the same hour.

| Measurement | One thread | `auto` | Before | Reading |
|---|---|---|---|---|
| Engine load playing, 64 / 128 tracks (mean, mixer closed) | 36.2 / 65.4 % | **19.7 / 26.7 %** | 37.4 / 71.5 % | about half / 40 % |
| Engine load playing, 256 / 512 tracks | 122 / 245 % (thousands of xruns) | **30.5 / 57.8 %, no xrun** | – | 512 dense tracks play |
| Engine load playing, 768 / 1024 tracks | – / 451 to 519 % | 77 to 79 % (6 xruns) / 95 to 99 % (about 3000 xruns) | – / 575 to 736 % | 1024 still does not play |
| `band8` / `band64` playing | 6.27 / 42.4 % | 6.04 / 23.1 % | 6.07 / 44.2 % | `band8` stays on one thread |
| Page frames while playing (busyMs p95, gaps over 25 ms) | 64 to 1024 tracks: 8 to 10 ms, no gap (but 2 at 512 with the mixer open) | up to 512: 8 to 11 ms, no gap; **768 / 1024: 12 to 16 ms, 4 to 9 gaps (max 116 ms)** | 10 ms, no gap | the workers take CPU from the page at 768 and 1024 |
| Engine load stopped (1024 tracks) | 6.88 % | 6.78 % | 4.6 % | the workers sleep |
| Key → DAC p95, playing (new song / 64 / 128) | 15.80 / 15.73 / 15.55 ms | 15.77 / 15.65 / 15.83 ms | 15.58 / 15.90 / 15.69 ms | same |
| Key → drawn, within 2 frames (new song / 64 / 128) | 100 % | 100 % | 100 % | same |
| R1 two keyboards | – | 8 of 8 pass (≤ 0.627 ms; 7 of them ≤ 0.275) | 4 of 4 (≤ 0.229) | passes |
| R1 `record-timing.sh private` | – | **4 of 4 fail** (one q64 key 1.2 to 1.47 ms from where it was heard, after the map moved) | 4 of 4 pass | the build from before fails the same way now (3 of 3): the PC, not the change |
| 10 min of recording over 128 dense tracks | 9 xruns in one burst; callback 3.67 ms | 12 xruns in two bursts; callback 1.45 ms; no back-off; memory flat | – (not run) | xruns with and without workers |
| 64 Surge XT tracks: unanswered plugin blocks, load | 17, 32.9 % | **0, 22.6 %** | – | |
| All 16 CPUs as workers (15), plugins with 1024 tracks | – | no plugin starved, no xrun; **the page fell to about 36 frames a second** | – | the risk is the page, not the hosts |
| CPU of meloet, small songs (new, 16 tracks, `band8`), stopped and playing | 1.5 to 25.5 % | the same (workers 0.0 %) | – | small songs cost nothing more |
| CPU of meloet playing 128 tracks | 84 % of a core | 102 % | – | more CPU in all where the workers work |
| Export of 64 tracks (50 s of song) | 12.3 s | **2.8 s** | – | 4.4 times faster, the same file bit for bit |
| meloet RSS at 64 / 128 tracks | 955 / 957 MB | 957 / 957 MB | 931 / 936 MB | +21 to 26 MB (27-41's buffers) |
| Smoke run (128 tracks: open, play, record, undo, fader drag while playing, EQ drag, save, WAV, pack, open again) | – | every step did what it should | – | works |

## 1. Tracks: engine load, frames, memory

The command of "before": `tools/measure/app-watch.sh --seconds 40 --song SONG --commands '{"afterMs":8000,"command":{"type":"playStop"}},{"afterMs":24000,"command":{"type":"toggleBand","band":"mixer"}}'` (50 s for 1024), once with the workers on `auto` and once with `MELOET_ENGINE_WORKERS=0` (scratch `target/mc8meas/scripts/aw.sh`). Frames from `tools/measure/frame_stats.py RAW 10 22` (playing, mixer closed) and `RAW 26 38` (playing, mixer open; `26 48` for 1024), page seconds; the engine load split by page seconds as before (`loadsplit.py`). Beside each run a side watcher (`target/mc8meas/scripts/sidewatch.py`, reads `/proc` and `pw-top -b` once a second) wrote the CPU time of every thread of meloet, each thread's scheduling policy, and PipeWire's error count (ERR: xruns) of the `meloet` stream. "CPU" is meloet's process CPU time over launch seconds 12 to 23 as a share of one core.

The songs are those of before (`r14real-N.meloet`, `make_song.py OUT --tracks N --notes 200 --bars 16`) and, new, the same command for N = 256, 512, 768 (`target/mc8meas/songs/mc8-N.meloet`; the generator gives byte for byte the files of before for 64 and 128).

| Tracks | Workers | Load playing, mean (max): mixer closed / open | ERR while playing | busyMs mean / p50 / p95 / max (gaps > 25 ms): closed / open | CPU | RSS meloet / WebKit (MB) |
|---|---|---|---|---|---|---|
| 64 | auto | **19.7 (35.7) / 19.8 (34.5)** | 0 | 6.86 / 7 / 8 / 11 (0); 7.67 / 8 / 10 / 18 (0) | 56.0 % | 957 / 400 |
| 64 | 0 | 36.2 (50.3) / 36.4 (50.0) | 0 | 6.77 / 7 / 8 / 12 (0); 7.31 / 7 / 9 / 16 (0) | 52.5 % | 955 / 400 |
| 64 | before | 37.4 (52.1) | – | 7.68 / 7 / 10 / 13 (0); 8.45 / 8 / 11 / 18 (0) | – | 931 / 398 |
| 128 | auto | **26.7 (38.9) / 26.9 (40.4)** | 0 | 7.59 / 7 / 10 / 15 (0); 8.44 / 8 / 10 / 15 (0) | 101.6 % | 957 / 410 |
| 128 | 0 | 65.4 (79.1) / 66.2 (86.7) | 0 | 7.62 / 7 / 9 / 22 (0); 8.22 / 8 / 10 / 15 (0) | 84.4 % | 957 / 413 |
| 128 | before | 71.5 (96.7) | – | 8.3 / 8 / 10 / 15 (0); 9.06 / 9 / 12 / 19 (0) | – | 936 / 408 |
| 256 | auto | **30.5 (37.9) / 30.4 (40.7)** | **0** | 7.49 / 7 / 10 / 12 (0); 7.76 / 8 / 10 / 13 (0) | 177 % | 963 / 385 |
| 256 | 0 | 121.5 (182.9) / 123.2 (156.5) | 6404 in the run | 6.88 / 7 / 8 / 11 (0); 7.22 / 7 / 9 / 14 (0) | 122 % | 963 / 385 |
| 512 | auto | **57.8 (65.8) / 56.0 (69.2)** | **0** | 7.81 / 7 / 10 / 36 (0); 8.32 / 8 / 11 / 33 (0) | 376 % | 973 / 386 |
| 512 | 0 | 244.7 (288.0) / 261.3 (666.3) | 9029 | 6.62 / 7 / 8 / 10 (0); 7.0 / 7 / 9 / 23 (2, max 54) | 130 % | 974 / 385 |
| 768 | auto | 78.7 (106.2) / 76.7 (95.5) | **6** | 9.03 / 8 / 16 / 64 (**8**, max 37); 9.19 / 9 / 13 / 52 (**4**, max 43) | 508 % | 982 / 388 |
| 1024 | auto | 95.3 (129.6) / 98.6 (142.3) | about 3000 | 8.94 / 8 / 12 / 39 (**4**, max 37); 9.46 / 9 / 12 / 126 (**9**, max 116) | 609 % | 987 / 391 |
| 1024 | 0 | 451.0 (595.3) / 518.7 (640.4) | about 13 500 | 6.69 / 7 / 8 / 12 (0); 7.19 / 7 / 9 / 12 (0) | 148 % | 986 / 398 |
| 1024 | before | 575 (804) / 736 (949) | – | 8.11 / 8 / 10 / 23 (0); 8.63 / 8 / 11 / 17 (0) | – | 968 / 387 |

ERR counts PipeWire's errors of the `meloet` stream from the press of play to the end of the run; every run of 512 tracks or more also had one at the start, while stopped, with workers or without (not counted above). Every gap and busy number is over 720 to 1370 frames.

What the workers did (side watcher, launch seconds 12 to 23, each `meloet-crew-N` thread's CPU as a share of one core; all five ran `SCHED_FIFO` at priority 20, the audio thread's, in every `auto` run; the audio thread is `pw_out`):

| Tracks | Each worker | Audio thread, auto / 0 | `pw-top` BUSY of the stream (one reading), auto / 0 |
|---|---|---|---|
| 8 (`band8`) | 0.0 % | – | 364 / 379 µs |
| 64 | 4.1 % | 19.6 / 36.7 % | 1.0 / 1.9 ms |
| 128 | 10.5 to 11.3 % | 27.3 / 65.6 % | 1.5 / 3.7 ms |
| 256 | 24.7 to 25.1 % | 30.8 % / – | 1.5 ms / – |
| 512 | 56.9 to 57.1 % | 58.4 % / – | 3.2 ms / – |
| 768 | 77.2 to 77.4 % | – | 4.3 ms |
| 1024 | 91.4 % | 96.1 / 99.9 % | – |

No run wrote the line of a back-off (`meloet: tracks back on one thread …`), so no run had three late blocks within a second. The other crew meters (`crew_threads`, `crew_late`, `crew_waited_ns`) are not shown by the real app; they were not read.

Stopped (the engine load the screen got; the telemetry tells only steps of 1 %): 64 tracks below 1 % with both; 128 tracks 2.0 % (4 messages) with `auto`, no message with 0 in the stopped seconds; 1024 tracks in a run of its own that stays stopped 18 s (`--commands '{"afterMs":20000,"command":{"type":"playStop"}}'`): **6.78 % (max 22.8) with `auto`, 6.88 % (max 17.9) with 0** over page 2 to 17 s, before 4.6 % (max 7.4). The workers used no CPU while stopped in any run (0.0 % each).

Round 12's songs (`app-watch.sh --seconds 45`, mixer at 2.5 s, play at 7 s, page 15 to 40 s, as before):

| Song | Workers | Load playing, mean / max | busyMs mean / p50 / p95 / max (gaps > 25 ms) | CPU (launch 16 to 41 s) | ERR | RSS meloet / WebKit (MB) |
|---|---|---|---|---|---|---|
| `band8` | auto | 6.04 / 10.3 % | 5.52 / 5 / 7 / 9 (0) | 19.1 % | 0 | 957 / 376 |
| `band8` | 0 | 6.27 / 11.6 % | 5.53 / 5 / 7 / 9 (0) | 19.2 % | 0 | 956 / 375 |
| `band8` | before | 6.07 / 11.4 % | 6.53 / 6 / 9 / 12 (0) | – | – | 935 / 375 |
| `band64` | auto | **23.05 / 41.9 %** | 7.76 / 8 / 10 / 25 (0) | 63.0 % | 0 | 959 / 404 |
| `band64` | 0 | 42.38 / 56.5 % | 7.52 / 7 / 9 / 19 (0) | 58.1 % | 0 | 959 / 405 |
| `band64` | before | 44.24 / 64.2 % | 8.64 / 8 / 12 / 30 (0) | – | – | 936 / 406 |

Reading:
- **With the workers the engine load while playing is about half at 64 tracks (36 → 20 %), 40 % at 128 (65 → 27 %) and a quarter at 256 to 1024** (122 → 30 %, 245 → 58 %, 451 → 95 %). `band64` goes 42 → 23 %; `band8` stays on the audio thread alone (the workers used no CPU) with the same load as before.
- **The densest song that played without an xrun is 512 tracks** (load 56 to 58 %, max 69 %, no ERR while playing). 768 tracks had 6 xruns in about 30 s of playing (load 77 to 79 %, max 106 %); 1024 tracks about 3000 (load 95 to 99 %, max 142 %), against about 13 500 with the audio thread alone. With the audio thread alone, 256 tracks already did not play (122 %, 6404 errors).
- The audio thread alone is lighter than before at 128 and 1024 (65 against 71.5 %, 451 to 519 against 575 to 736 %; 27-41 step 3's track stretches) and the same at 64 and `band64`.
- **The page with the workers at 768 and 1024 tracks**: frame gaps over 25 ms (8 and 4 to 9, at most 37 and 116 ms) and longer busy frames (max 64 and 126 ms), where the audio thread alone at 1024 tracks has none. At those sizes each worker is busy 77 to 92 % of a core at real-time priority (six threads with the audio thread). Up to 512 tracks the frames are as with the audio thread alone (no gap over 25 ms; busy p95 10 to 11 ms; the max 33 to 36 ms at 512 against 10 to 23 ms).
- With few tracks the page's frames are the same with and without the workers, and about 1 ms lighter at the mean than before in both (64: 6.8 against 7.7 ms; 128: 7.6 against 8.3 ms); that is not from the workers (with 0 it is the same).
- Memory: meloet's RSS is 21 to 26 MB higher than before at 64 and 128 tracks, with the workers and without (955 to 957 against 931 to 936 MB); the plan's estimate for the tracks' own buffers was about 20 MB. WebKit's is as before.
- Stopped, the workers sleep (0 % CPU) and the load is the same with and without them. At 1024 tracks the stopped load is 6.8 to 6.9 % in both, against 4.6 % before (one run each; not looked into).

## 2. Key → screen and key → sound while playing

`tools/measure/latency.sh --no-build --state playing [--song r14real-N.meloet]`, 120 spaced keys each, spread up to 17 ms late at random (the default), as before; `auto` and `MELOET_ENGINE_WORKERS=0` (scratch `lat.sh`, the side watcher beside it). "During a frame": keys Rust got while the page was still on a frame, with their Rust → JS p50 / p95. Every run: buffer 256 frames (asked 256), "callback → DAC exactly one quantum" 0 of 120, clock offset good to ±0.50 ms, ERR 0.

| Song | Workers | Rust → DAC (planned) mean / p95 / max | Rust → JS p50 / p95 / max | Rust → drawn p50 / p95 / max | Within 2 frames | During a frame | busyMs mean / p95 (page 10 to 40 s) |
|---|---|---|---|---|---|---|---|
| new song | auto | 13.26 / 15.77 / 15.97 | 0.62 / 3.24 / 5.25 | 1.00 / 3.91 / 5.25 | 100 % | 26: 2.37 / 4.33 | 2.74 / 5 |
| new song | 0 | 13.19 / 15.80 / 15.97 | −0.07 / 1.79 / 3.08 | 0.56 / 2.43 / 4.08 | 100 % | 17: 1.27 / 3.08 | 2.72 / 5 |
| new song | before | 13.29 / 15.58 / 15.96 | 0.17 / 2.40 / 3.84 | 0.69 / 3.04 / 4.78 | 100 % | 30: 1.10 / 3.78 | 3.10 / 6 |
| 64 tracks | auto | 13.34 / 15.65 / 15.81 | 0.70 / 6.09 / 8.08 | 1.34 / 8.40 / 10.92 | 100 % | 56: 3.38 / 7.40 | 7.77 / 12 |
| 64 tracks | 0 | 13.28 / 15.73 / 15.96 | 0.33 / 5.72 / 7.11 | 0.96 / 6.72 / 8.11 | 100 % | 48: 3.47 / 6.25 | 7.45 / 11 |
| 64 tracks | before | 13.57 / 15.90 / 15.97 | 0.36 / 7.61 / 9.51 | 1.05 / 8.72 / 10.51 | 100 % | 53: 2.76 / 8.08 | 8.41 / 12 |
| 128 tracks | auto | 13.55 / 15.83 / 15.96 | 0.99 / 6.67 / 7.76 | 1.86 / 7.67 / 13.53 | 100 % | 62: 3.36 / 7.03 | 8.52 / 13 |
| 128 tracks | 0 | 12.98 / 15.55 / 15.96 | 0.89 / 7.41 / 11.35 | 1.74 / 9.10 / 12.35 | 100 % | 63: 4.23 / 8.10 | 8.35 / 13 |
| 128 tracks | before (run 1) | 13.35 / 15.69 / 15.94 | 0.60 / 7.44 / 10.29 | 1.49 / 8.44 / 11.29 | 100 % | 59: 3.42 / 8.49 | 9.32 / 14 |

Reading:
- Key → sound is the same with and without the workers and as before (p95 15.55 to 15.83 ms; the planned time is set by the buffer, which did not change).
- Key → screen: every key was drawn within 2 frames in all six runs (720 keys). Between `auto` and 0 the p50s differ by 0.1 to 0.7 ms and the p95s go both ways (64: 8.4 against 6.7 ms with `auto`; 128: 7.7 against 9.1 ms); the keys that came during a frame (17 to 63 of 120) set the p95, as before. In the new song the workers take no part (the song is far under 25 % of a block), so its 0.4 ms at the p50 is what two runs of the same thing differ by here, within the ±0.5 ms of the clock offset.

## 3. R1: record timing

R1's tests four runs each, as before, with the workers on `auto` (the tests' engine reads the same setting; stderr: "6 render threads (Auto …)", "5 render workers run at real-time priority 20"). The test song is a new song with one track and the metronome: a batch of one job wakes no worker, so the workers never take part here; the engine's own path is the one of 27-41 steps 1 to 3.

`cargo test -p meloet-core --features dev-hooks --test record_two_keyboards_private -- --ignored --nocapture` (load average at the starts 1.8 to 3.2; run 1 a minute after its test binary was built):

| Run | Result | Time | Distance between the tracks off by at most |
|---|---|---|---|
| 1 | ok | 18.32 s | 0.627 ms |
| 2 | ok | 18.24 s | 0.275 ms |
| 3 | ok | 18.24 s | 0.229 ms |
| 4 | ok | 18.25 s | 0.032 ms |
| 5 to 8 (14:13, load 1.6 to 2.8, no build before) | 4 of 4 ok | – | 0.034, 0.033, 0.117, 0.033 ms |
| before | 4 of 4 ok | 18.23 to 18.27 s | 0.117 to 0.229 ms |

The test's limit is 1 ms plus a tick. Runs 5 to 8 were run after run 1's 0.627 ms, to see whether it comes again: it did not.

`tools/measure/record-timing.sh private` (30 rows of 64 keys a run, 1038 to 1039 s each, 11:59 to 13:09; scratch `rt4.sh`, `rtsum.py`):

| Run | Result | Max abs error, constant tempo / map | 95 % abs error (all rows) | Mean error | Map moved | vkeys sent late, max |
|---|---|---|---|---|---|---|
| 1 | **failed** (q64 96 +5 ms: a key 3.71 ticks = 1.209 ms from where it was heard; the limit is 3.57) | 1.202 / 0.312 ms | 0.118 to 0.177 ms | +0.010 to +0.032 ms | **6** | 102 µs |
| 2 | **failed** (q64 96 +5 ms: 3.66 ticks) | 1.458 / 1.284 ms | 0.118 to 0.181 ms | −0.025 to +0.036 ms | **4** | 16 µs |
| 3 | **failed** (q64 137.5 +5 ms: 5.87 ticks = 1.334 ms; the limit there 4.9) | 1.401 / 1.367 ms | 0.123 to 0.181 ms | −0.007 to +0.046 ms | **8** | 710 µs |
| 4 | **failed** (q64 96 +0 ms: 3.87 ticks = 1.260 ms) | 1.250 / 0.514 ms | 0.118 to 0.188 ms | +0.000 to +0.046 ms | **7** | 231 µs |
| before (4 runs) | 4 of 4 ok | 0.374 to 0.430 / 0.285 to 1.314 ms | 0.118 to 0.261 ms | −0.004 to +0.061 ms | 0, 0, 1, 0 | 11 to 26 µs |

Every failing key is in a row at quantum 64 (1.33 ms a block) and is a key whose "map moved" (the listener's place read after the key is not the place the plan read before it): the key was recorded where the plan put it (within 0.45 tick) while the reading after it says the listener was 3.7 to 6.3 ticks (1.2 to 1.47 ms, about one block of 64 frames) earlier. Keys of the same rows show the other side of the same thing: recorded 3.8 to 6.2 ticks before the plan, within 0.4 tick of where they were heard. Outside q64 a few single keys were 1 to 1.5 ticks late against both the plan and where they were heard (at most 3.49 ticks = 1.135 ms, run 3's q1024 96 +0 ms, under its limit of 3.57); before, the largest such key was 0.784 ms. The 95 % columns are as before.

**Is it the multi-core change?** Fable (asked, read-only) read the change as not touching how a key's place or the listener's place is worked out (both go through the same `segment_at`), and the pattern (only at q64, about one block, one way) as the private PipeWire losing a block (an xrun); its guess was the PC, not the engine (its confidence: C, from reading). So the q64 rows were run alone (`MELOET_TIMING_QUANTA=64`: 6 rows of 64 keys, about 3.5 min) with three builds in turn, three rounds, 13:12 to 13:43: **old** = the commit before multi-core (`41648811`, built in a worktree with its own target folder), **new** = this commit with the workers on `auto`, **new0** = this commit with `MELOET_ENGINE_WORKERS=0` (no crew threads at all). Scratch `ab.sh`, `absum.py`; raw `target/mc8meas/ab/`.

| Build | Round 1 | Round 2 | Round 3 |
|---|---|---|---|
| old (before multi-core) | failed; map moved 18; 8 keys over the limit | failed; 17; 8 | failed; 9; 4 |
| new, `auto` | failed; 16; 12 | failed; 32; 15 | **ok**; 0; 0 |
| new, 0 workers | failed; 19; 8 | failed; 6; 3 | failed; 6; 3 |

The worst key against where it was heard was 1.24 to 1.43 ms in every failed run of every build.

Reading:
- **R1 does not pass on this PC now, and it did not pass with the build from before multi-core either**: on the same PC at the same time, the old build failed the q64 rows 3 of 3 with as many moved maps (9 to 18) as the new one (0 to 32) and the new one without workers (6 to 19). What changed since the passing runs of before is the PC, not the engine, as far as these runs can tell: before, the owner's screen was locked; this time it was not (`LockedHint=no`, `IdleHint=no`) and the owner's PipeWire had a Chrome stream (seen in `pw-top`). What exactly in the PC moved the maps was not found: the private PipeWire's own error count could not be read (`pw-top` on its socket gave no lines).
- **Cause found afterwards (2026-12-02, investigation inv1; raw data `target/inv1-scratch/`)**: two things. (1) On this PC threads sometimes wake 0.5 to 3 ms late; then the private PipeWire's graph misses a cycle (a "triggered" xrun, seen with `PIPEWIRE_DEBUG="3,pw.node:4"`: 16 of 18 keys whose map moved had one between plan and reading; keys with only "awake" xruns did not move), and the time → position map moves by exactly one block. A small C program without PipeWire (a driver thread every 1333 µs waking a FIFO 20 client) shows the same late wake-ups, also with the driver at FIFO 20 and with idle states blocked; they cluster within 10 ms of gnome-shell's main thread (84 % against 12 % by chance), not of `nvidia-smi` (confidence C for the reason: the NVIDIA display path when the unlocked screen redraws; proving it needs a root kernel trace). Not the engine. (2) The test's `check()` judged a key against a reading taken 0.4 beat after it, so a key recorded right was failed when the map moved after the press. Fixed (`6884eea5`): each key is judged on the map of its press (the readings 2 ms before sending and the first one 2 blocks after; if they differ, the one nearer the key); limits unchanged; 3 unit tests. With the new check the q64 rows passed 2 of 3; the one failure was a key really recorded 1.41 ms late with no map move (a late wake-up on the MIDI path, C). So on this PC with the screen unlocked q64 can still fail now and then.
- The two-keyboards test passed 8 of 8; its run 1 (0.627 ms, a minute after a build) is larger than any before, the other seven are as before or smaller (0.032 to 0.275 ms).
- What the test fails on is the check against the reading taken after the key: when the map moves between the key and that reading (0.4 of a beat later), a key recorded at the right place is judged off (Fable's reading of `check`, mod.rs:551 to 571). That is the test's own weak point, not a fault of the recording; not changed here.

## 4. Ten minutes of recording

`tools/measure/long-record.sh --no-build --mixer --song SONG [--monitor alsa_output.pci-0000_01_00.1.hdmi-stereo-extra1]`: 600 s of keys from the virtual keyboard recorded onto track 1 while the song's other tracks play, the mixer open; then the take is played back for 20 s and the output recorded; the side watcher beside it. First with `r14real-128.meloet` as the plan says; that song is 16 bars (40 s), so the workers took part only in the first 40 s (each 11 % of a core over launch seconds 8 to 48, 0.0 % from 50 to 600 s). So it was run again with a 128-track song as long as the recording (`long128.meloet` = `make_song.py OUT --tracks 128 --notes 3250 --bars 260`), with `auto` and with 0 workers.

| Run | ERR of the stream | BUSY of the stream (pw-top, once a second) mean / p95 / max | Workers, each | RSS meloet; WebKit (MB), start → end (max) | Keys sent / notes in the take | Keys around a straight line: mean abs / 95 % / max | Playback |
|---|---|---|---|---|---|---|---|
| `r14real-128` (16 bars), `auto` | 0 | 266 / 1400 / 2100 µs | 11 % for 40 s, then 0 | 84 → 960 (961); 426 → 445 (446) | 2106 / 2106 | 0.084 / 0.168 / 0.248 ms; none more than half a tick + 0.25 ms off | not checked (the default output's monitor was recorded, and it was silent: Conditions) |
| `long128` (10 min), `auto` | **12, in seconds 378 (7) and 425 (5)** | 1450 / 1800 / 2200 µs | 11.1 to 11.3 % over 584 s | 125 → 1010 (1011); 475 → 517 (573) | 2106 / 2106 | 5.1 / 11.8 / 13.6 ms (the line goes through two steps, below) | −13 dB RMS a second, as it plays |
| `long128` (10 min), 0 | **9, in second 108** | 3672 / 4100 / 4700 µs | – | 121 → 1009 (1010); 646 → 482 (**664**, over the tool's 600) | 2106 / 2106 | 5.0 / 11.1 / 12.0 ms (one step) | the same |

The keys' place against the time they were sent, per minute (`ticks.md`, "no line taken off", against the first minute): with `auto` −0.55 ms a minute (the two clocks' slope, as in the first run's −0.53) and **steps of −15.6 ms at minute 7 and −12.2 ms at minute 8**, the minutes of the two bursts of xruns; with 0 workers steps of −8.6 and −13.9 ms in minutes 2 and 3 (the burst at 108 s), then −0.6 ms a minute. No back-off line in either run; the stderr has nothing but the render threads, the sounds and the priority.

Reading:
- With the workers on all through a 10-minute recording over 128 dense tracks, every key was recorded (2106 of 2106), meloet's memory stayed flat (1010 to 1011 MB), the workers never backed off, and the stream's callback took 1.45 ms at the mean against 3.67 ms on the audio thread alone.
- **Both 10-minute runs had xruns**, 12 with the workers (in 2 seconds) and 9 without (in 1 second), each a burst of 5 to 9 in one second while the rest of the run had none. After each burst the keys land the lost time earlier in the song (the steps above): the place that reached the ear moved, as the rule says. What caused the bursts was not found; they came with and without workers. In the `auto` run meloet's CPU went up by 13 to 18 points for a few seconds around both bursts (its main thread `meloet` from 9 to 12 to 15 to 18 % of a core, the rest in other threads, the workers and the audio thread unchanged); in the run without workers nothing of meloet's CPU moved around its burst. The first run (16 bars, workers for 40 s) had none.
- **Cause found afterwards (2026-12-02, investigation inv2; raw data `target/inv2-scratch/`)**: each burst is a `fork()` of meloet's whole process by glycin (gdk-pixbuf 2.44's image loader), which GTK3 uses to redraw the title bar's symbolic icons when the window loses or gets focus; glycin starts its loader with `pre_exec`, so Rust's std forks instead of `posix_spawn`, and the loader is kept only 30 s after its last use. With about 1 GB of meloet (830 MB anonymous, mostly sample PCM) the fork takes 17 to 21 ms, the audio callback stops as long (19 to 23 ms), and meloet's node gets 5 to 7 errors (9 without workers). Shown by measuring: a forced fork, a forced image load and a forced BACKDROP each gave 5 to 7 errors, on the HDMI and on the line output alike; `posix_spawn` gave none; 10 minutes with the window not changing focus gave 0 errors in 119 000 callbacks (max work 2.35 ms). In the step 8 data a `gly-hdl-loader` thread appears one second before each of the three bursts and at no other time. Not the engine, not the output device; before, the owner's screen was locked, so focus did not move (confidence B for that). Possible fixes (none made): sample PCM in its own mmap with `MADV_DONTFORK`; a report to glycin; a title bar not drawn by GTK.
- WebKit's memory went over the tool's 600 MB limit once in the run without workers (664 MB at its start); not looked into (the page is the same in both runs).

## 5. Plugins

Songs: `make_song.py OUT --scan ~/.cache/meloet/plugins/scan.json --tracks N --notes 540 --bars 72 --stagger 7 --instruments plugin --plugin "Surge XT" --effect-plugin ZamComp` (the `surge16` of earlier rounds, and the same at 64 tracks; Surge XT 1.3.4 and ZamComp, both VST3; besides ZamComp each track has the built-in EQ and compressor), and two mixed songs, `mix512` and `mix1024`: `make_song.py OUT --tracks 512|1024 --notes 200 --bars 16 --instruments plugin×16,builtin --plugin "Surge XT" --effect-plugin ZamComp` (16 Surge XT tracks with ZamComp, the rest the dense built-in tracks of section 1). `app-watch.sh --seconds 50`, mixer at 2.5 s, play at 12 s (scratch `awplug.sh`); load and frames over page 15 to 47 s (playing). Beside it the side watcher, and a recording of the output's monitor from 20 to 45 s after the start (`rec_check.py`: `pw-record` of the sink meloet played to; "silent pieces" are 5 ms pieces of digital silence between the first and the last sound). "Unanswered" and "waited" are from meloet's `plugins.json` (blocks a plugin process did not answer by the deadline; the time the engine's threads slept for answers, summed over threads). "always" is `MELOET_ENGINE_SHARE=always` (every block shared). No run wrote a line about a plugin process that stopped.

| Song | Workers | Load playing, mean (max) | Unanswered: Surge XT / ZamComp | ERR while playing | Recording: RMS, silent pieces | busyMs mean / p50 / p95 / max (gaps > 25 ms) | CPU of meloet | Each worker |
|---|---|---|---|---|---|---|---|---|
| `surge16` | auto | 8.96 (41.4) % | 0 / 0 | 0 | −17.9 dB, 0 | 6.76 / 7 / 8 / 70 (1, max 49) | 17.8 % | 0.0 % |
| `surge16` | 0 | 8.92 (43.3) % | 0 / 0 | 0 | −18.0 dB, 0 | 6.92 / 7 / 9 / 13 (0) | 19.7 % | – |
| `surge16` | auto, always | 6.57 (43.5) % | 0 / 0 | 0 | −17.9 dB, 0 | 7.01 / 7 / 9 / 16 (0) | 31.9 % | 2.7 to 2.8 % |
| `surge64` | auto | **22.6 (83.6) %** | **0 / 0** | 0 | −12.1 dB, 0 | 9.03 / 9 / 11 / 33 (0) | 37.8 % | 1.8 % |
| `surge64` | 0 | 32.9 (86.3) % | **2 / 15** | 0 | −12.0 dB, 0 | 9.2 / 9 / 11 / 26 (0) | 34.5 % | – |
| `surge64` | 15 | 22.3 (67.4) % | 0 / 0 | 0 | −12.0 dB, 0 | 9.2 / 9 / 11 / 26 (0) | 38.0 % | 0.6 % |
| `surge64` | 15, always | 16.1 (62.6) % | 0 / 0 | 0 | −12.1 dB, 0 | 9.24 / 9 / 12 / 26 (0) | 72.9 % | 3.1 to 3.2 % |
| `mix512` | auto | 61.0 (90.9) % | 0 / 0 | 0 | −9.9 dB, 0 | 9.68 / 9 / 15 / 45 (1, max 29) | 364 % | 55 % |
| `mix512` | 15 | 37.4 (54.2) % | 0 / 0 | 0 | −9.9 dB, 0 | 12.38 / 12 / 15 / 55 (1, max 34) | 529 % | 31 % |
| `mix1024` | auto | 113.8 (163.6) % | **103 / 170** | about 6000 | −9.9 dB, **69** | 10.93 / 10 / 20 / 61 (16, max 44) | 603 % | 91 % |
| `mix1024` | 15 | 68.1 (79.0) % | 0 / 0 | **0** | −9.4 dB, 0 | **38.46 / 30 / 59 / 95 (961 of 1147 frames, max 53)** | 973 % | 58 % |

Plugin processes: `surge16` and the mixed songs one Surge XT process and one ZamComp process (16 plugins each); `surge64` four of each (16 plugins each). Each Surge XT process used 16 to 28 % of a core and each ZamComp process 2.4 to 4.1 %, about the same with every worker count. The engine's threads slept for Surge XT's answers for 1.2 s (`surge16`, alone) to 20 s (`mix512`/`mix1024` with 15 workers) over a run: the sum grows with the threads that wait at once. meloet's RSS was 285 to 298 MB with the Surge songs (no built-in sound loaded) and 977 to 1008 MB with the mixed ones; WebKit's 386 to 392 MB at 16 Surge tracks and 594 to 627 MB at 64 (with and without workers).

Reading:
- **With workers no plugin block went unanswered in any song but the overloaded `mix1024` with 5 workers**, and no plugin process stopped in any run. `surge64` with the audio thread alone left 17 blocks unanswered (2 of Surge XT, 15 of ZamComp) at a mean load of 33 %; with the workers 0. `surge16` stays on the audio thread alone with `auto` (its load is under 25 %); forced to share ("always") it played the same (no unanswered block, the same loudness).
- **The plan's risk, all 16 logical CPUs (`MELOET_ENGINE_WORKERS=15`) with plugins**: the plugin hosts were not starved (no unanswered block, no stop, no xrun, sound in every piece), also with 1024 tracks, which 15 workers play without an xrun where 5 workers cannot (114 % load, about 6000 xruns, 273 unanswered blocks, 69 silent pieces). **What starved was the page**: at `mix1024` with 15 workers each worker was busy 58 % of a core at real-time priority (meloet 973 % in all), and the page drew 1147 frames in 32 s (about 36 a second) with 961 gaps over 25 ms and busyMs 38 ms at the mean. With 15 workers at `mix512` (workers 31 % each) the page was slower than with 5 (busyMs mean 12.4 against 9.7 ms) but kept 60 Hz.

## 6. CPU use and power

meloet's process CPU (side watcher; % of one core; the workers' own CPU in brackets). Small songs: `app-watch.sh --seconds 40 [--song …] --commands '{"afterMs":20000,"command":{"type":"playStop"}}'`, stopped over launch seconds 4 to 19, playing 24 to 39; the new song plays an empty song (one grand piano track, no notes). The others are from the runs of sections 1 and 5 (playing).

| Song | Stopped, auto / 0 | Playing, auto / 0 |
|---|---|---|
| new song | 1.5 / 1.5 % (0.0) | 7.4 / 7.4 % (0.0) |
| `r14real-16` (16 tracks; load 10.2 / 10.3 %) | 1.6 / 1.6 % (0.0) | 25.4 / 25.5 % (0.0) |
| `band8` | – | 19.1 / 19.2 % (0.0) |
| `surge16` (with its two plugin processes not counted) | – | 17.8 / 19.7 % (0.0) |
| 64 tracks | 2.0 / 1.8 % | 56.0 / 52.5 % (5 × 4.1) |
| `band64` | – | 63.0 / 58.1 % (5 × 4.7 to 5.4) |
| 128 tracks | 2.5 / 2.2 % | 101.6 / 84.4 % (5 × 10.5 to 11.3) |
| 1024 tracks | 9.9 / 10.3 % | 609 / 148 % (5 × 91) |

Reading:
- **Small songs cost the same with `auto`**: the new song, 16 tracks, `band8` and `surge16` stay on the audio thread alone (each worker 0.0 %), stopped and playing, with the same CPU within 0.1 points (`surge16` 1.9 points less with `auto`, inside what two runs differ by).
- Where the workers take part, the same song costs more CPU in all: 64 tracks +3.5 points, `band64` +4.9, 128 tracks +17 points (101.6 against 84.4 %). The workers spin about 100 µs after a batch before they sleep (27-41); that and waking are the likely part of it (not separated).
- Stopped, the workers use no CPU.
- **Power was not measured**: `/sys/class/powercap/intel-rapl:0/energy_uj` cannot be read without root here ("Permission denied"), `perf` is closed (`kernel.perf_event_paranoid` 4) and `turbostat` needs root. No sudo was asked for.

## 7. Export

`python3 -I tools/measure/export_app.py speed OUT --song r14real-64.meloet --times 3` through a scratch wrapper that keeps the written file (`export_keep.py`; the tool removes it): the dialog is opened three times (each time the check writes the song's audio: 50 s, WAV 32-bit float, until silence), then 「書き出す」. `auto` and `MELOET_ENGINE_WORKERS=0` (the export takes the playing engine's number of workers, 27-41), two runs each; the first run with 0 workers had a plugin scan of its own going on (39.7 s, its new cache folder), so both were run again with that cache.

| Workers | Check done (s), three opens | meloet's CPU during the check (cores) | The file |
|---|---|---|---|
| auto, run 1 | 2.85 / 2.84 / 2.82 | 6.01 to 6.07 | 50.0 s, 19 200 104 bytes |
| auto, run 2 | 2.79 / 2.81 / 2.81 | 6.00 to 6.05 | the same |
| 0, run 1 (a scan beside it) | 12.34 / 12.24 / 12.30 | 1.12 to 1.13 | the same |
| 0, run 2 | 12.39 / 12.35 / 12.53 | 1.11 to 1.13 | the same |

The four written files are **equal bit for bit** (`cmp`). ERR of the stream 0 before and after in every run. meloet's RSS 984 to 992 MB in both.

Reading: the export of 64 tracks is 4.4 times faster with the workers (12.3 → 2.8 s for 50 s of song: from 4 to 18 times as fast as it plays) and writes the same samples.

## 8. Smoke run

`target/mc8meas/scripts/smoke.py` (the scratch smoke run of before, through `tools/measure/remote.py`), workers `auto`, on a copy of `r14real-128.meloet` (128 tracks, so the workers take part while it plays; section 1), then the saved song opened in a second start.

| Part | What was done | What came back |
|---|---|---|
| Open | the 128-track song | 128 tracks, the output running, no steps |
| Play | play 3 s, stop | playing after 3 s |
| Record | track 1 chosen, `record`, 8 keys from the virtual keyboard, `playStop` | one step; the take went into the song's clip at bar 1 (one clip on track 1), as before |
| Undo | `undo` | the step undone; "one step can be redone" |
| Mixer drag while playing | the mixer opened, play, pointer down on strip 1's fader, 12 moves of 6 px up (one a frame), up, stop | one step; `gainDb` −9.0 → +0.3 in the saved file; the transport was playing during the drag |
| EQ drag | track 1's EQ chosen; a point dragged up (7 tries every 6 px until one was taken) | one step; band 1 100 Hz 0 dB → 83.5 Hz +11.1 dB in the saved file; 「選択：帯域 1 ・ 84 Hz ・ +11.1 dB」 |
| Save | `saveSong` | version 7, 128 tracks, `.prev` beside it |
| Export WAV | range 「曲」, WAV, `startExport` | done in 4.7 s: 50 s, 48 000 Hz, 24 bit, 14.4 MB |
| Pack (X7) | `openPack`, `startExport` | done in 0.20 s: the song file and the readme |
| Open again | the saved song in a new start, played 2 s | 128 tracks, no steps, playing |

Nothing errored, hung or crashed; meloet's stderr in both starts has only the render threads, the sounds read and the audio thread's priority. The status line said 「出口をHDMI / DisplayPort 2にしました」: see Conditions.

## Not measured

- The crew's own meters (`crew_threads`, `crew_late`, `crew_waited_ns`, `crew_batches`, `crew_woken`): the real app does not show them; only a back-off writes a line, and none came. Which workers took part was read from each thread's CPU time instead.
- Power (section 6).
- The private PipeWire's error count during the record tests (`pw-top` on its socket gave no lines), so "the map moved because the private PipeWire lost a block" is Fable's reading, not a measured fact. What moved the maps, and what caused the bursts of xruns in the 10-minute runs, was not found.
- R1 with the owner's screen locked, as in the runs of before.
- The plan's step 8 items 1 and 8: `tracks_speed.rs` with `MELOET_WORKERS=0,1,3,5,7`, and the experiments (4 / 6 / 8 / 12 threads, pinned workers, spin lengths, thresholds). Only 5 (`auto`) and 15 workers were run in the real app.
- The rtkit path: on this PC the workers get their priority through the limits, so rtkit's limits, `RLIMIT_RTTIME` and the SIGXCPU handler were not reached.
- Key latency at 256 tracks and more; `webkit-damage.sh` with the workers; the mixer scrolled or opened at 768 and 1024 tracks with the workers.
- An export with plugins and workers; an export of more than 64 tracks.
- Listening: no run was listened to. The Surge XT runs were checked by recording the output (loudness, silent pieces), the others only by xruns.
- Whether the stopped load at 1024 tracks (6.8 % now, 4.6 % before) moved because of 27-41's steps 1 to 3 or between two runs.
