#!/usr/bin/env bash
# The build that is handed out carries none of the development hooks (docs/architecture.md 23-11)
# and none of the fake scenes (scripts/check-no-scenes.sh, docs/architecture.md chapter 7).
#   scripts/check-release.sh            the page and the release programs without the hooks
#   scripts/check-release.sh --no-dev   only that (skips the build with the hooks and the page of the
#                                       fake scenes, which show that the names looked for are the right ones)
# Builds ui/dist, ui/dist-scenes and target/release/{meloet,meloet-plughost,meloet-mcp}, and with
# mingw-w64 the Windows plugin host of the deb. The build with the hooks comes first, so that both are
# left as they are handed out.
set -euo pipefail

dev=1
for arg in "$@"; do
  case "$arg" in
    --no-dev) dev=0 ;;
    *) echo "usage: scripts/check-release.sh [--no-dev]" >&2; exit 2 ;;
  esac
done

cd "$(dirname "${BASH_SOURCE[0]}")/.."
root=$PWD
target=${CARGO_TARGET_DIR:-$root/target}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# Every MELOET_ name is a hook but the person's settings for Windows plugins under Wine
# (docs/architecture.md 20-17), which are taken out first; the other names are the hooks' own.
rust_names='MELOET_|devhooks|measure_enabled|measure_report|ui_script|key-to-sound\.json|vocal-faults\.log|urn:meloet:fake'
person_names='MELOET_WINE(_PLUGHOST_EXE|_PREFIX|_HOST)?'
page_names='MELOET_|measure_enabled|measure_report|ui_script|uiScript|__meloetMeasure|key-to-screen|frame-times|pr-scroll'
# What the build with the hooks must show, one name from each place.
rust_must=(MELOET_PIPE MELOET_UI_SCRIPT MELOET_MEASURE_DIR MELOET_STATE_DIR MELOET_ACCEPT_VIRTUAL MELOET_PACK_ORIGIN MELOET_UPDATE_URL MELOET_ENGINE_RT MELOET_ENGINE_WORKERS MELOET_ENGINE_SHARE devhooks measure_report)
plughost_must=(MELOET_PLUGHOST_FAKE MELOET_PLUGHOST_RT urn:meloet:fake)
page_must=(measure_report ui_script pr-scroll)

failed=0
fail() { echo "check-release: $*" >&2; failed=1; }

build_page() {
  # $1: 1 with the hooks.
  (cd ui && if [ "$1" = 1 ]; then MELOET_DEV_HOOKS=1 npm run build; else env -u MELOET_DEV_HOOKS npm run build; fi) >"$work/page.log" 2>&1 ||
    { cat "$work/page.log" >&2; exit 1; }
}

build_programs() {
  # One package at a time: features of packages built together are joined.
  local features=()
  [ "$1" = 1 ] && features=(--features dev-hooks)
  cargo build --release -p meloet-app "${features[@]}"
  cargo build --release -p meloet-plughost "${features[@]}"
  # It has no features: what is handed out is the only form.
  cargo build --release -p meloet-mcp
}

# The page inside the program, as it reads it (brotli undone).
embedded_page() {
  rm -rf "$work/embedded"
  mkdir -p "$work/embedded"
  MELOET_ASSETS_OUT="$work/embedded" cargo test --release -p meloet-app "$@" --quiet -- \
    --ignored --exact embedded_page::write_the_embedded_page >"$work/embedded.log" 2>&1 ||
    { cat "$work/embedded.log" >&2; exit 1; }
}

has_all() {
  # $1: what; $2: file of text; the rest: names.
  local what=$1 text=$2; shift 2
  for name in "$@"; do
    grep -qF -- "$name" "$text" || fail "$what has no $name: the names looked for are out of date"
  done
}

if [ "$dev" = 1 ]; then
  echo "== with the hooks (the names must be there)"
  build_page 1
  cat ui/dist/assets/*.js >"$work/page.txt"
  has_all "the page built with MELOET_DEV_HOOKS=1" "$work/page.txt" "${page_must[@]}"
  build_programs 1
  strings -n 6 "$target/release/meloet" >"$work/meloet.txt"
  strings -n 6 "$target/release/meloet-plughost" >"$work/plughost.txt"
  has_all "meloet built with dev-hooks" "$work/meloet.txt" "${rust_must[@]}"
  has_all "meloet-plughost built with dev-hooks" "$work/plughost.txt" "${plughost_must[@]}"
  embedded_page --features dev-hooks
  cat "$work"/embedded/assets/*.js >"$work/embedded.txt"
  has_all "the page inside meloet built with dev-hooks" "$work/embedded.txt" "${page_must[@]}"
  ls -l "$target/release/meloet" "$target/release/meloet-plughost"
  # The page of the fake scenes holds them: the guard must find them there.
  (cd ui && env -u MELOET_DEV_HOOKS npm run build:scenes) >"$work/scenes.log" 2>&1 || { cat "$work/scenes.log" >&2; exit 1; }
  found=0
  scripts/check-no-scenes.sh ui/dist-scenes >"$work/scenes.txt" 2>&1 || found=$?
  [ "$found" = 1 ] || { cat "$work/scenes.txt" >&2; fail "scripts/check-no-scenes.sh finds no fake scene in ui/dist-scenes: the names looked for are out of date"; }
fi

echo "== as handed out (no name may be there)"
build_page 0
if ls ui/dist/assets | grep -q '^start-'; then fail "ui/dist has the chunk of ui/src/dev (start-*.js)"; fi
if grep -rnoE "$page_names" ui/dist; then fail "ui/dist has the names above"; fi
scripts/check-no-scenes.sh ui/dist || fail "ui/dist holds the fake scenes"
build_programs 0
for program in meloet meloet-plughost meloet-mcp; do
  if strings -n 6 "$target/release/$program" | sed -E "s/$person_names//g" | grep -E "$rust_names" | sort | uniq -c; then
    fail "target/release/$program has the names above"
  fi
done
# The Windows plugin host the deb carries (scripts/build-deb.sh), where it can be built here.
wine_exe="$target/x86_64-pc-windows-gnu/release/meloet-plughost.exe"
if rustup target list --installed 2>/dev/null | grep -qx x86_64-pc-windows-gnu &&
  command -v x86_64-w64-mingw32-gcc >/dev/null; then
  scripts/build-wine-plughost.sh --release >"$work/wine.log" 2>&1 || { cat "$work/wine.log" >&2; exit 1; }
  if strings -n 6 "$wine_exe" | grep -E "$rust_names" | sort | uniq -c; then
    fail "$wine_exe has the names above"
  fi
else
  echo "check-release: skipped meloet-plughost.exe (needs rustup target x86_64-pc-windows-gnu and x86_64-w64-mingw32-gcc)"
  wine_exe=
fi
embedded_page
if ls "$work/embedded/assets" | grep -q '^start-'; then fail "the page inside meloet has the chunk of ui/src/dev"; fi
if grep -rnoE "$page_names" "$work/embedded"; then fail "the page inside meloet has the names above"; fi
scripts/check-no-scenes.sh "$work/embedded" || fail "the page inside meloet holds the fake scenes"
ls -l "$target/release/meloet" "$target/release/meloet-plughost" "$target/release/meloet-mcp" ${wine_exe:+"$wine_exe"}

if [ "$failed" = 1 ]; then exit 1; fi
echo "== the release carries no development hook"
