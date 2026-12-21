---
name: bump-version
description: Raise meloet's app version (for example to 0.2.0) everywhere it is written, check nothing was missed, verify, and build the deb and the Windows installer. Use when the owner asks to change the version or to prepare a release.
---

# Raising the meloet version

The version is written in many places. Do not edit them by hand: `scripts/bump-version.sh` changes all of them and then checks that the old version is gone.

## Where the version lives (what the script changes)

- `version = "X.Y.Z"` in every `crates/*/Cargo.toml` (all product crates carry the same version). `crates/meloet-app/tauri.conf.json` has no version: Tauri takes the app crate's version, so the deb name `meloet_X.Y.Z_amd64.deb` and the Windows installer's name `meloet_X.Y.Z_x64-setup.exe` follow it (`packaging/windows/tauri.conf.json` has no version either).
- `Cargo.lock`, workspace members only (`cargo update --workspace --offline`).
- `NOTICE` (line 2) and `ui/src/features/help/generated/licenses.json` (shown in 「meloet について」), rebuilt with `node tools/licenses/inventory.mjs write`.
- The deb name and the current version in `README.md`, `README.ja.md`, `docs/development/ubuntu.md`, `docs/development/install-check.md`, `docs/user/README.ja.md` and `docs/user/README.en.md`; the Windows installer's name in `docs/development/windows.md`.
- The example in the "meloet version" field of the issue forms (`.github/ISSUE_TEMPLATE/*.yml`).
- The app version also reaches the song files (`"app": "meloet X.Y.Z"`) and the sound pack download's user agent through `CARGO_PKG_VERSION`; nothing to edit there.
- Left as they are on purpose: the note on the first shipped version in `docs/architecture.md` 23, examples in docs, and fake data in `ui/tests/`.

## Steps

1. Do this last, after all other work of the round is merged into `main`, and with no helper running.
2. `source scripts/env.sh`, then `scripts/bump-version.sh X.Y.Z`. It stops with an error if any place still says the old version; fix that place (or the script, if a new place appeared) and run it again.
3. Look at `git diff --stat`: about 34 files, each with only the version lines changed. Both READMEs (`README.md` and `README.ja.md`) must be in the list, with the deb name in the install steps changed; `grep -n "meloet_X.Y.Z_amd64" README.md README.ja.md` shows two lines in each.
4. If a new place that names the version was added in this round, add it to `scripts/bump-version.sh` (both the change and the check) and to the list above. Look at the READMEs every time: they are the first thing users read, and a version written in a new way there (a version line, a badge, a link to a Release) must follow too. The English and Japanese READMEs are kept in step, so a place added to one is added to the other.
5. `scripts/check-all.sh --release` must pass.
6. Commit: `Version X.Y.Z` (small, on its own).
7. After the owner merges the version's pull request, ask the owner to push the tag `vX.Y.Z` on that commit of `main` (or push it when the owner asks). The workflow `.github/workflows/release.yml` builds the deb and the Windows installer and makes a draft Release with both and `SHA256SUMS`; it fails when the tag and the version of the files differ. Download the two files (`gh release download vX.Y.Z --dir <dir>`) and check the deb: `dpkg-deb -I` (control is ASCII only), `dpkg-deb -c` (the binaries `meloet`, `meloet-plughost`, `meloet-mcp`, the Windows plugin host `/usr/lib/meloet/wine/meloet-plughost.exe`, the MIME XML, the .desktop, the icons). `build-windows-installer.sh` already failed the run if a program carried a development hook name or needed `VCRUNTIME140.dll`; `scripts/check-release.sh` checks the release build on Linux.
   To build by hand instead (to try a change of the packaging before the tag): `MELOET_DOCKER_SG=1 scripts/build-deb.sh` on Linux (target/deb/), `scripts/build-windows-installer.sh` on Windows in Git Bash (target/windows-installer/; to try it: `docs/development/windows.md`, "Build the installer"), or run the workflow by hand (`gh workflow run release.yml --ref <branch>`), which keeps both files as the run's artifacts.
8. Tell the owner the version, the sizes of the deb and of the installer, their sha256 (`SHA256SUMS` in the draft), and the draft's link.
9. Do not push a tag, and do not publish the draft or upload anything else to a Release, without asking the owner.
