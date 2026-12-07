#!/usr/bin/env bash
# Every check in one command. Stops at the first failure with a non-zero exit code.
#   scripts/check-all.sh            formatting, the layers of meloet-core and of the screen code, lints, tests, the UI checks, licenses
#   scripts/check-all.sh --devices  also the tests that need real devices (#[ignore])
#   scripts/check-all.sh --release  also scripts/check-release.sh (two release builds, minutes)
set -euo pipefail

devices=0
release=0
for arg in "$@"; do
  case "$arg" in
    --devices) devices=1 ;;
    --release) release=1 ;;
    *) echo "usage: scripts/check-all.sh [--devices] [--release]" >&2; exit 2 ;;
  esac
done

cd "$(dirname "${BASH_SOURCE[0]}")/.."
# shellcheck source=scripts/env.sh
. scripts/env.sh

# On Windows `built` is every crate, and clippy looks at all of them. `tests` would leave out, with
# `--exclude <crate>`, the crates whose tests wait for their Windows code; none does. The list only
# shrinks (docs/development/windows.md).
built=()
tests=()
case "$(uname -s)" in
  MINGW* | MSYS*)
    built=(--workspace)
    tests=("${built[@]}")
    ;;
esac

step() {
  printf '\n== %s\n' "$*"
  "$@"
}

# The protocol tests write ui/src/bridge/generated and ui/tests/fixtures; the UI reads them,
# and meloet-app embeds ui/dist at compile time. So: protocol first, then the UI, then all of Rust.
step cargo test -p meloet-protocol
(
  cd ui
  step npm run check
  step npm test
  step npm run build
  # The product page holds no fake scene (they are a page of their own, ui/scenes.html).
  step ../scripts/check-no-scenes.sh dist
)
# Only the product crates (vendor/livi is kept as it came).
product=(); for d in crates/*/; do product+=(-p "$(basename "$d")"); done
step cargo fmt --check "${product[@]}"
# The layers of meloet-core (docs/architecture.md chapter 1, tools/arch/core_layers.toml).
step python3 -I tools/arch/core_graph.py --check
# meloet-testkit is for tests: no crate holds it as a normal dependency.
testkit_only_in_tests() {
  [ "$(cargo tree -q -e normal -i meloet-testkit | wc -l)" = 1 ]
}
step testkit_only_in_tests
# The layers of the screen code, its runes and vi.mock paths (docs/architecture.md chapter 7, tools/arch/ui_layers.json).
step node tools/arch/ui_graph.mjs --check
step node tools/arch/ui_graph.mjs --self-test
# The tests reach the development hooks (docs/architecture.md 23-11); the second clippy looks at
# the programs as they are handed out, without them.
step cargo clippy "${built[@]}" --all-targets --features dev-hooks -- -D warnings
step cargo clippy "${built[@]}" -- -D warnings
# The plugin host meloet runs under Wine on Linux is the Windows program built with mingw-w64
# (architecture 20-17, scripts/build-wine-plughost.sh): only looked at here, never run.
case "$(uname -s)" in
  Linux)
    if rustup target list --installed 2>/dev/null | grep -qx x86_64-pc-windows-gnu &&
      command -v x86_64-w64-mingw32-gcc >/dev/null; then
      step cargo clippy -p meloet-plugin -p meloet-plughost --all-targets \
        --target x86_64-pc-windows-gnu -- -D warnings
    else
      printf '\n== skipped: the host under Wine (needs rustup target x86_64-pc-windows-gnu and x86_64-w64-mingw32-gcc)\n'
    fi
    ;;
esac
step cargo test "${tests[@]}" --features dev-hooks
if [ "$devices" = 1 ]; then
  # One test at a time: tests of our own PipeWire and of real plugins clash side by side.
  # The page inside the program is written only by scripts/check-release.sh (MELOET_ASSETS_OUT).
  step cargo test "${tests[@]}" --features dev-hooks -- --ignored --test-threads 1 \
    --skip embedded_page::write_the_embedded_page
fi
step node licenses/check.mjs
if [ "$release" = 1 ]; then
  step scripts/check-release.sh
fi

printf '\n== all checks passed\n'
