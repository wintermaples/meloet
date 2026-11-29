# Round 14: the track limit of 1024 (2026-11-29)

The most tracks of a song went from 64 to 1024; speed is promised up to 128 tracks (user:2026-11-29). How it is built: architecture 27-1.

## Conditions

- The PC was busy: other helpers were building at the same time (load average 2 to 17 during the runs, 16 threads). Numbers that differ by less than about 2× between runs are noise here; the large differences below repeat.
- **The real app was not run.** The screen and sound of the owner's session (`/run/user/1000`) were closed to the agent user, so GTK could not start (`Failed to initialize GTK`). `app-watch.sh`, `ui-script.sh` and `latency.sh` have no numbers here; see "Not measured" at the end.
- In their place: the engine and the core in Rust tests (release build), and the screen in headless Chrome (Google Chrome 158.0.8127.88, `--headless=new --disable-gpu`) with fake scenes (`manyTracks64`, `manyTracks128`, `manyTracks1024` in `ui/src/bridge/fake.ts`: the band's clips repeated, playing, every meter lit, the mixer open; 1920×1080 at 100 %, `?measure=1` keeps the frame profile of `ui/src/gl/profile.ts`). Chrome is not WebKitGTK: read these as how the work grows with the tracks, not as the app's frame times.
- Songs for later runs in the real app: `python3 -I tools/measure/make_song.py OUT --tracks N --notes 200 --bars 16` (N = 64, 128, 1024; built-in instruments; 0.27 MB, 0.53 MB, 4.2 MB).

## Engine

An engine made by `Engine::new`, instruments that give a constant, blocks of 256 frames, release.

| Seats | Tracks used | RSS of the new engine |
|---|---|---|
| 64 | – | +1.2 MB |
| 128 | – | +1.8 MB |
| 1024 | – | +9.9 MB |

Every seat is made at the start (no growing in chunks): 8.7 MB more than 64 seats, and nothing grows while the engine runs.

Time per block, before and after the loops of every stretch went over the seats in use only (27-1):

| Seats | Tracks used | Notes | Before | After |
|---|---|---|---|---|
| 64 | 4 | none | 4.0 µs | 3.4–3.9 µs |
| 1024 | 4 | none | 14.8 µs | 3.9–4.0 µs |
| 64 | 4 | on and off every 120 ticks | 5.9 µs | 5.2–6.5 µs |
| 1024 | 4 | on and off every 120 ticks | 30.1 µs | 4.5–8.5 µs |
| 1024 | 4 | on and off every 3 ticks | 256 µs | 17.7–29 µs |
| 64 | 64 | none | 25.7 µs | 25.8–26.0 µs |
| 128 | 128 | none | 49.6 µs | 50.0–51.3 µs |
| 1024 | 128 | none | 61.7 µs | 49.9–50.4 µs |
| 1024 | 1024 | none | 384 µs | 386–390 µs |

A block of 256 frames is 5.3 ms. 1024 tracks that each sound take 7 % of it with this trivial instrument; with real instruments it is the instruments that decide.

## Core

Release; the songs above, opened as from a file.

| Tracks | Read the file | Open | Make the whole state | `song` as JSON | One fader step | State after it |
|---|---|---|---|---|---|---|
| 64 | 2.9 ms | 0.8 ms | 0.22 ms | 45 KB | 0.03 ms | 0.04 ms |
| 128 | 4.5 ms | 1.4 ms | 0.07 ms | 90 KB | 0.05 ms | 0.07 ms |
| 1024 | 36.4 ms | 11.5 ms | 2.37 ms | 723 KB | 1.62 ms | 2.35 ms |

Adding empty vocal tracks one at a time: 0.01 ms each up to 64, 0.03 ms up to 128, 1.06 ms on average up to 1024 (the seats are looked up one track at a time, so a step grows with the square of the tracks; later work). Every change to the song sends the `song` section whole (3-2): 723 KB at 1024 tracks.

## Screen (headless Chrome, fake scenes)

`busyMs` and `measureMs` as in `ui/src/gl/profile.ts` (`measureMs` is the measuring of the WebGL slot boxes). Before and after the WebGL engine measured only the meters that show in a region with more than 160 meters, and put a new slot in its place by halves (27-1).

| Tracks | | Page ready | busyMs mean (p95) | measureMs mean | Frames a second |
|---|---|---|---|---|---|
| 64 | before | 0.42 s | 3.4 (5.7) | 0.35 | 60 |
| 64 | after | 0.31–0.33 s | 3.5–3.8 (5.9) | 0.36–0.49 | 60 |
| 128 | before | 0.44 s | 6.1 (10.1) | 0.84 | 60 |
| 128 | after | 0.41–0.43 s | 8.2–9.9 (21–23, noisy) | 1.1–1.3 | 60 |
| 1024 | before | 13.6 s | 8.8 (12.7) | 3.6 | 60 |
| 1024 | after | 2.4–7.0 s | 6.2–8.7 (9.6–15.8) | 0.2–0.3 | 60 |

Scrolling the arrange rows with the wheel, one step a frame, for 6 s:

| Tracks | | busyMs mean (p95) | measureMs mean | Frames a second |
|---|---|---|---|---|
| 64 | before | 7.1 (8.4) | 0.55 | 60 |
| 64 | after | 8.7–10.7 (12–22) | 0.8–0.9 | 58–60 |
| 128 | before | 7.5 (8.8) | 0.79 | 60 |
| 128 | after | 8.3–8.7 (9.5–11) | 0.9–1.1 | 60 |
| 1024 | before | 16.4 (20.1) | 4.3 | 58 |
| 1024 | after | 15.0–28.8 (22–68) | 0.8–1.4 | 33–58 |

- Of the 13.6 s it took to show 1024 tracks, 9.9 s were `compareDocumentPosition` in the engine's `resolve()` (each new slot looked for its place from the start: 2052 meters). The rest of the 2.4 s: Svelte's `bind:clientHeight` and `bind:clientWidth` of each strip's fader and send bars (each reads its size at once, 1.2 s for 1024 strips) and the first layout of 94 000 elements (0.9 s).
- While scrolling 1024 tracks, the page's own JavaScript is small (the profile: about 0.5 ms a frame in `place()` of the mixer's tiles); the rest is Chrome's style, layout and painting of a page of 94 000 elements. WebKitGTK on the CPU repaints the area that scrolls (23-13), so this part is not known for the app.
- A change to the song (「M」 of the first track) to the frame that shows it: 64 tracks 19–41 ms, 128 tracks 24–43 ms, 1024 tracks 164–249 ms (the fake's own copy of the state is in it; the app adds 723 KB of JSON).
- The telemetry of 1024 tracks is 8.3 KB a message (0.6 KB at 64). Reading it and moving the levels (`decodeTelemetry`, `Levels.onTelemetry`, `Levels.advance`) in Node: 5.4 µs at 64 tracks, 8.5 µs at 128, 56 µs at 1024.

## Not measured

- The real app: frame times and RSS of meloet and WebKitWebProcess at 64, 128 and 1024 tracks, scrolling and zooming the arrange, key → sound while playing. When the screen and sound are open again:
  - `tools/measure/build-dev.sh`, then for N in 64, 128, 1024: `tools/measure/app-watch.sh --seconds 40 --song target/r14tracks-songs/r14tracks-N.meloet --commands '{"afterMs":8000,"command":{"type":"playStop"}},{"afterMs":24000,"command":{"type":"toggleBand","band":"mixer"}}'`
  - `python3 -I tools/measure/arrange_parts.py OUT --song <song>` (sideways and zoom of the arrange) and `tools/measure/latency.sh --song <song> --state playing --no-build` at 64 and 128.
  - `tools/measure/webkit-damage.sh` with the mixer open at 1024 tracks (the meter canvas now covers only the meters that show, so its size changes while scrolling).
- Real instruments on 1024 tracks. From the code: the samples of a sound are read once and shared by every track that plays it (`Arc<SampleBank>`, `crates/meloet-core/src/sounds.rs`; the grand piano is 340 MiB once), and a track's own sampler holds its voices (twice the sound's polyphony). The RSS of 1024 such tracks was not measured. Plugins: a host process holds 16 instances and a 17th starts another (`DEFAULT_GEOMETRY` in `crates/meloet-core/src/plugins/hosts.rs`), so 1024 tracks of one plugin are 64 processes; not tried.
