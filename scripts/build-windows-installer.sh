#!/usr/bin/env bash
# Makes the Windows installer of meloet and puts it in target/windows-installer/: the Windows twin
# of scripts/build-deb.sh. Builds `-p meloet-app`, `-p meloet-plughost` and `-p meloet-mcp` only,
# release, with no features beyond the default ones, and the page without MELOET_DEV_HOOKS.
#
#   scripts/build-windows-installer.sh
#
# Runs on Windows in Git Bash, in this checkout (ui/node_modules installed: `cd ui && npm ci`),
# and builds into $CARGO_TARGET_DIR (default target/). The installer is the bundler's NSIS one,
# installed for the current user without administrator rights; its settings are
# packaging/windows/tauri.conf.json and packaging/windows/hooks.nsh (docs/development/windows.md).
# The first time, the bundler fetches NSIS and its plugin into %LOCALAPPDATA%\tauri.
#
# Signing: nothing is signed yet. Give the bundler a way to sign in
# packaging/windows/tauri.conf.json (bundle > windows > signCommand, or certificateThumbprint
# with digestAlgorithm and timestampUrl) and it signs meloet.exe, meloet-plughost.exe,
# meloet-mcp.exe, the NSIS plugins, the uninstaller and the installer.
set -euo pipefail

case "$(uname -s)" in
  MINGW* | MSYS* | CYGWIN*) ;;
  *) echo "build-windows-installer: Windows only (scripts/build-deb.sh on Linux)" >&2; exit 2 ;;
esac

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
# shellcheck source=scripts/env.sh
source scripts/env.sh
# Absolute: the bundler runs cargo from crates/meloet-app.
target="$(mkdir -p "${CARGO_TARGET_DIR:-target}" && cd "${CARGO_TARGET_DIR:-target}" && pwd)"
export CARGO_TARGET_DIR="$(cygpath -m "$target")"
triple="$(rustc -vV | sed -n 's/^host: //p')"
bin="$target/windows-installer-bin"
out="$root/target/windows-installer"

# The names of the development hooks, as scripts/check-release.sh looks for them.
rust_names='MELOET_[A-Z0-9_]*|devhooks|measure_enabled|measure_report|ui_script|key-to-sound\.json|vocal-faults\.log|urn:meloet:fake'

[ -x ui/node_modules/.bin/tauri ] || { echo "build-windows-installer: run (cd ui && npm ci) first" >&2; exit 1; }

(cd ui && env -u MELOET_DEV_HOOKS npm run build)
scripts/check-no-scenes.sh ui/dist

# One package at a time: features of packages built together are joined. The C runtime goes
# inside them (crt-static), as tauri-build puts it inside meloet.exe: a PC need not have the
# Visual C++ runtime (VCRUNTIME140.dll). With --target the flag reaches neither build scripts
# nor proc macros, and the programs go to $target/$triple/release, apart from the other builds.
for package in meloet-plughost meloet-mcp; do
  RUSTFLAGS="-C target-feature=+crt-static" cargo build --release --locked --target "$triple" -p "$package"
done
rm -rf "$bin"
mkdir -p "$bin"
for package in meloet-plughost meloet-mcp; do
  cp "$target/$triple/release/$package.exe" "$bin/$package-$triple.exe"
done
externals="{\"bundle\":{\"externalBin\":[\"$(cygpath -m "$bin/meloet-plughost")\",\"$(cygpath -m "$bin/meloet-mcp")\"]}}"

rm -rf "$target/release/bundle/nsis"
(cd crates/meloet-app && ../../ui/node_modules/.bin/tauri build --bundles nsis \
  --config ../../packaging/windows/tauri.conf.json --config "$externals" -- --locked)

failed=0
for program in "$target/release/meloet.exe" "$bin"/*.exe; do
  # MELOET_AI_PIPE is the bridge's own setting on Windows, kept in the shipped bridge as the owner
  # decided (architecture 10, "MELOET_AI_PIPE in the shipped bridge").
  if grep -aoE "$rust_names" "$program" | grep -vx 'MELOET_AI_PIPE' | sort | uniq -c | grep .; then
    echo "build-windows-installer: $(basename "$program") has the names of the development hooks above" >&2
    failed=1
  fi
  if grep -aqi 'vcruntime140' "$program"; then
    echo "build-windows-installer: $(basename "$program") needs VCRUNTIME140.dll" >&2
    failed=1
  fi
done
[ "$failed" = 0 ] || exit 1

mkdir -p "$out"
rm -f "$out"/*.exe
cp "$target"/release/bundle/nsis/*-setup.exe "$out/"
ls -l "$out"/*.exe
