# Developing on Windows

Windows 11 (x64). **meloet itself does not run on Windows yet**: `meloet-app` is not built there, and the `windows/` folders of the crates answer "not supported" until they are written. What works today is the development setup: the checks of every crate but `meloet-app`, the screen's checks and build, the fake scenes in a browser, and the helpers of `CLAUDE.md`. What is the same on every OS (checks, development hooks, documents) is in [`README.md`](README.md).

## Setup

Every command of this repository is bash. On Windows that is Git Bash, which comes with [Git for Windows](https://gitforwindows.org/).

Only the C++ build tools need administrator rights; the rest installs for one user.

```powershell
# As an administrator: the MSVC compiler and linker and the Windows SDK (Rust links with them; meloet-stretch compiles C++).
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --source winget --override "--passive --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

When winget cannot open its source there (`0x8a15000f`), take the installer from Microsoft and give it the same arguments:

```powershell
Invoke-WebRequest https://aka.ms/vs/17/release/vs_BuildTools.exe -OutFile "$env:TEMP\vs_BuildTools.exe"
& "$env:TEMP\vs_BuildTools.exe" --passive --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended
```

```powershell
# As the developer.
winget install --id Rustlang.Rustup -e --source winget
winget install --id Python.Python.3.13 -e --source winget --scope user
winget install --id Anthropic.ClaudeCode -e --source winget   # only for the helpers of CLAUDE.md, which ask a stronger model through `claude -p`
```

Node.js 26.13.1 (the version of CI): the Windows installer needs administrator rights; the zip of [nodejs.org](https://nodejs.org/dist/v26.13.1/) (`node-v26.13.1-win-x64.zip`, checked against `SHASUMS256.txt`) unpacked as `~/.local/node` does not. `scripts/env.sh` finds either.

Then, in Git Bash at the root of the checkout:

```bash
source scripts/env.sh             # cargo, node, npm, python3 and claude on PATH (also what was installed after this shell started)
rustup toolchain install 1.100.0 --profile minimal --component rustfmt,clippy
rustup default 1.100.0
cargo install --locked cargo-deny@0.20.2   # used by the license check
git config core.longpaths true    # worktrees and node_modules make long paths
(cd ui && npm ci)
```

The versions are those of `.github/workflows/ci.yml` (Rust 1.100.0, Node.js 26.13.1, cargo-deny 0.20.2).

## What differs from Linux

- **Line endings.** `.gitattributes` keeps text LF in every checkout. Leave it so: a bash script with CRLF does not run, and the files Rust's tests write for the screen would differ from what git holds.
- **`source scripts/env.sh`** in place of `source ~/.cargo/env`. It is the same file on every OS; `scripts/check-all.sh` sources it by itself. It also gives bash the name `python3` (Python for Windows installs `python` and `py`).
- **Links.** `ln -s` in Git Bash copies the folder. `scripts/link-dir.sh <target> <link>` makes a symlink on Linux and a junction on Windows (no administrator rights, no Developer Mode): for `ui/node_modules` in a worktree and for the sound pack beside a build.
- **File names.** The disk does not tell `Tip.svelte` from `tip.svelte`. Two files of one folder whose names differ only in case, or whose import names do (`Tip.svelte` and `tip.svelte.ts`), break the screen's checks on Windows; `node tools/arch/ui_graph.mjs --check` fails on them on every OS.
- **Paths in tests.** `new URL(import.meta.url).pathname` is `/C:/…` on Windows. The screen's tests use `filePath(import.meta.url)` of `ui/tests/support/here.ts`.
- **The license list.** `NOTICE` and the list of 「meloet について」 name the parts of the Linux build, the only one shipped. On Windows `tools/licenses/inventory.mjs` lists the parts of the Linux target too, so `node licenses/check.mjs` gives the same answer on both.

## Checks

```bash
scripts/check-all.sh
```

On Windows it runs the screen's checks, formatting, the layers and the licenses as on Linux and clippy on every crate but `meloet-app`, and leaves out of the Rust tests the crates that wait for their Windows code. The list is at the top of `scripts/check-all.sh` and only shrinks; a crate comes off it in the change that makes its tests pass.

| Crate | Left out of | What it waits for |
|---|---|---|
| `meloet-app` | everything | the Windows shell (WebView2) |
| `meloet-core` | tests | 29 tests: paths shown with `\` after `~/`, `sync_all` on files opened for reading (also in `meloet-export`), characters of a track name a Windows file name cannot hold, tests that write Unix paths where the rules ask for an absolute one, and what waits for `meloet-midi`, `meloet-os` and `meloet-plugin` |
| `meloet-engine` | tests | shared memory and the plugin host (`meloet-plugin`'s `windows/` answers "not supported") |
| `meloet-os` | tests | the free room of a disk |
| `meloet-export` | tests | folders put in place the safe way |
| `meloet-songfile` | tests | the safe way of writing (a write killed in the middle), paths kept in a song |
| `meloet-sound` | tests | memory counts, file names found in another case |
| `meloet-soundfiles` | tests | copying SFZ files |

Linux only, for now: `scripts/check-all.sh --devices` and `--release` (`scripts/check-release.sh`), the measuring tools (`tools/measure/`, `tools/design/shoot_app.py`), `scripts/build-deb.sh` and `scripts/make-apt-repo.sh`.

## The screen in a browser

The same as on Linux:

```bash
(cd ui && npm run dev)            # http://localhost:1420/scenes.html?scene=connect2&scale=100
```
