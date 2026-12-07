# Developing on Ubuntu

Ubuntu 24.04 or later (amd64). Checked on Ubuntu Studio 26.04; the deb is built in an Ubuntu 24.04 container. What is the same on every OS (checks, the sound pack for development, development hooks, documents) is in [`README.md`](README.md).

## Setup

```bash
sudo apt install build-essential pkg-config curl \
  libwebkit2gtk-4.1-dev libxdo-dev libayatana-appindicator3-dev librsvg2-dev \
  libasound2-dev libpipewire-0.3-dev libspa-0.2-dev clang libclang-dev libudev-dev \
  liblilv-dev libdbus-1-dev
# Rust (rustup, 1.100) and Node.js (26) on PATH
cargo install cargo-deny          # used by the license check
cargo fetch --locked              # the crates of Linux and of Windows: `npm run build` lists them offline
(cd ui && npm ci)
```

`packaging/Dockerfile` installs the same packages and the same Rust and Node.js versions (Rust 1.100.0, Node.js 26.13.1).

## Run

```bash
(cd ui && npm run build)          # builds the screen; meloet-app takes in ui/dist when it is built
cargo build --release -p meloet-plughost   # the plugin host meloet starts from its own folder
cargo run --release -p meloet-app
```

- Settings are kept in `~/.config/meloet/settings.json` (under `$XDG_CONFIG_HOME/meloet` if it is set). `"render_threads"` there sets how many threads render the tracks: left out = auto (physical cores − 2, at most 8), `"off"`, or a number (1–8); read at start (architecture chapter 8).
- Unsaved changes are written to `~/.local/state/meloet/recovery.json` (under `$XDG_STATE_HOME/meloet` if it is set); the changes dropped with 「戻さない」 wait beside it in `recovery-kept.json` (architecture chapter 15).
- The sound comes through PipeWire, and keyboards through the ALSA sequencer.

To see only the screen in a browser (no Tauri, fake state), open the page of the fake scenes, `scenes.html`:

```bash
(cd ui && npm run dev)            # http://localhost:1420/scenes.html?scene=connect2&scale=100
```

The scene names are in `ui/scenes/fake.ts`. Add `&theme=light` (or another theme id of `ui/src/design/themes.ts`) to see a scene in another theme, `&lang=en` to see it in English. `http://localhost:1420/` is the product page: outside meloet it only says that it is not inside meloet. `(cd ui && npm run build:scenes)` builds the page of the fake scenes into `ui/dist-scenes` (`tools/design/shoot_ui.py` builds and serves it by itself).

## VS Code

`.vscode/` has the settings (the CodeLLDB extension is needed):

- "meloet (debug)" starts vite, then builds Rust for debugging and runs it. The screen comes from vite, not from `ui/dist`, so changes in `ui/` show in the window at once.
- "meloet-mcp (debug)" builds and runs the bridge of the AI link (`crates/meloet-mcp`) under the debugger, in the integrated terminal. It speaks MCP on stdin and stdout: paste one JSON line per request (an example is in `.vscode/launch.json`). It finds a running meloet with 「AI とつなぐ」 on by itself.
- "UI only (browser, fake scenes)" opens a scene at a scale you choose in Chrome.
- "Build the deb (docker, on Linux)" runs `scripts/build-deb.sh`.
- Tasks such as "meloet: run release", "Check: all" and "Write the protocol types (Rust → TS)".

## Build the deb

```bash
MELOET_DOCKER_SG=1 scripts/build-deb.sh   # needs docker; puts the deb in target/deb/
sudo apt install ./target/deb/meloet_0.9.0_amd64.deb
```

- `scripts/build-deb.sh` builds in an Ubuntu 24.04 container (`packaging/Dockerfile`). It copies the files git knows (committed, changed, and new files that are not ignored) to `target/deb-work/src` and builds `-p meloet-app`, `-p meloet-plughost` and `-p meloet-mcp` only, with the default features.
- `MELOET_DOCKER_SG=1` runs docker through `sg docker` (for a user who is in the docker group only for the moment). Leave it out if you can run `docker` directly.
- The tauri-cli is `@tauri-apps/cli` in the devDependencies of `ui`. `meloet-plughost` and `meloet-mcp` are added as `bundle.externalBin` only while the deb is built, and go to `/usr/bin/` in the deb. They are not written in `tauri.conf.json`: there, a normal `cargo build` would overwrite `target/*/meloet-plughost` with an old copy.
- The steps to test the deb on a real PC are in [`install-check.md`](install-check.md).
- To raise the version everywhere it is written, use `scripts/bump-version.sh X.Y.Z`.

## Windows plugins through Wine

meloet on Linux can run 64-bit Windows VST3 plugins in its Windows plugin host (`meloet-plughost.exe`) under Wine (architecture 20-17). Wine is not part of meloet: install Wine 11.0 or later yourself, from WineHQ or from the distribution.

```bash
sudo apt install gcc-mingw-w64-x86-64        # the Windows host is built with mingw-w64
rustup target add x86_64-pc-windows-gnu
scripts/build-wine-plughost.sh --features dev-hooks   # meloet-plughost.exe and the test VST3 (test_vst3.dll); prints where they are
```

`scripts/build-wine-plughost.sh` also fails when the `.exe` or the `.dll` needs a DLL that is not part of Windows (a mingw-w64 runtime). `scripts/check-all.sh` runs clippy on `meloet-plugin` and `meloet-plughost` for `x86_64-pc-windows-gnu` when the target and `x86_64-w64-mingw32-gcc` are there, and says it skipped them otherwise; CI does the same, without Wine.

The tests of the host under Wine (`crates/meloet-plughost/tests/wine.rs`) are ignored, and pass doing nothing unless `MELOET_WINE` and `MELOET_WINE_PLUGHOST_EXE` are set:

```bash
MELOET_WINE=/usr/bin/wine \
MELOET_WINE_PLUGHOST_EXE=$PWD/target/x86_64-pc-windows-gnu/debug/meloet-plughost.exe \
MELOET_WINE_TEST_PREFIX=$HOME/.cache/meloet-wine-test-prefix \
  cargo test -p meloet-plughost --features dev-hooks --test wine -- --ignored --test-threads 1
```

- `MELOET_WINE` is the `wine` program to test (for example `/opt/wine-stable/bin/wine` for another version).
- `MELOET_WINE_TEST_PREFIX` is the Wine prefix of the tests; without it they make one of their own in the temporary folder with `wineboot -u` (10 to 30 seconds the first time) and use it again later. Never point it at `~/.wine` or at meloet's own prefix.
- `MELOET_WINE_MEASURE=1` prints the round trips of ten thousand blocks.

To try it in the app, start meloet with `MELOET_WINE_HOST=1`. meloet then uses its own Wine prefix, `~/.local/share/meloet/wine` (under `$XDG_DATA_HOME/meloet/wine` if it is set; made the first time), and finds `wine` by `MELOET_WINE`, else on `PATH`. It starts the `.exe` named by `MELOET_WINE_PLUGHOST_EXE`, else the one next to its own program, else `/usr/lib/meloet/wine/meloet-plughost.exe`. Install a Windows plugin into that prefix by running its installer there, then scan again:

```bash
WINEPREFIX=~/.local/share/meloet/wine wine <Setup.exe>
MELOET_WINE_HOST=1 MELOET_WINE_PLUGHOST_EXE=$PWD/target/x86_64-pc-windows-gnu/debug/meloet-plughost.exe \
  cargo run --release -p meloet-app
```

To try plugins already installed in a prefix of your own (`~/.wine`, with their licences), set `MELOET_WINE_PREFIX` to it: meloet then uses that prefix as it is, without `wineboot`, and writes nothing into it. Its Wine server must be of the same Wine as `MELOET_WINE`.

When the same plugin (the same class id) is installed for Linux too, the shelf offers the Linux one (spec 7-readings A-16).

### Wine versions checked

| Wine | Tests of `tests/wine.rs` | Round trip p99 (16-CPU PC, real-time priority) |
|---|---|---|
| 11.0 | 14 of 14 pass | 11 to 15 µs |
| 12.0-rc1 | 14 of 14 pass | 11 to 15 µs |
