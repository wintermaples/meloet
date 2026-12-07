#!/usr/bin/env bash
# Builds, on Linux, the Windows host process that meloet runs under Wine (meloet-plughost.exe)
# and the test VST3 of crates/meloet-plughost/tests/vst3_plugin (test_vst3.dll), for
# x86_64-pc-windows-gnu (mingw-w64), and checks that they need no DLL a Windows PC (or a Wine
# prefix) does not have: no runtime of mingw-w64 may be left to load at run time.
#
#   scripts/build-wine-plughost.sh [--release] [--locked] [--features <list>]
#
# Needs `rustup target add x86_64-pc-windows-gnu` and mingw-w64 (gcc-mingw-w64-x86-64, which
# brings x86_64-w64-mingw32-objdump). Builds into $CARGO_TARGET_DIR (default target/) and prints
# where the two files are.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
# shellcheck source=scripts/env.sh
source scripts/env.sh

triple=x86_64-pc-windows-gnu
profile=debug
args=()
while [ $# -gt 0 ]; do
  case "$1" in
    --release) profile=release; args+=(--release) ;;
    --locked) args+=(--locked) ;;
    --features)
      [ $# -ge 2 ] || { echo "build-wine-plughost: --features needs a list" >&2; exit 2; }
      args+=(--features "$2"); shift ;;
    --features=*) args+=("$1") ;;
    *) echo "build-wine-plughost: unknown argument $1" >&2; exit 2 ;;
  esac
  shift
done

objdump=x86_64-w64-mingw32-objdump
command -v "$objdump" >/dev/null || { echo "build-wine-plughost: $objdump is missing (install gcc-mingw-w64-x86-64)" >&2; exit 1; }
rustup target list --installed 2>/dev/null | grep -qx "$triple" || { echo "build-wine-plughost: run rustup target add $triple first" >&2; exit 1; }

cargo build -p meloet-plughost --target "$triple" "${args[@]}"
cargo build -p meloet-plughost --target "$triple" "${args[@]}" --example test_vst3

out="$(cd "${CARGO_TARGET_DIR:-target}" && pwd)/$triple/$profile"
exe="$out/meloet-plughost.exe"
dll="$out/examples/test_vst3.dll"

# DLLs every Windows PC and every Wine prefix has. A name not here fails the check, so that one
# that is only on some PCs (a mingw-w64 runtime above all) is seen before it is shipped.
system='^(advapi32|avrt|bcrypt|bcryptprimitives|comctl32|comdlg32|combase|crypt32|d2d1|d3d11|d3d9|dbghelp|dwmapi|dwrite|dxgi|gdi32|gdiplus|imm32|kernel32|kernelbase|msimg32|msvcrt|ncrypt|ntdll|ole32|oleaut32|opengl32|powrprof|propsys|psapi|rpcrt4|secur32|setupapi|shcore|shell32|shlwapi|ucrtbase|userenv|user32|uxtheme|version|winhttp|winmm|winspool\.drv|ws2_32|api-ms-win-[a-z0-9-]+|ext-ms-win-[a-z0-9-]+)(\.dll)?$'

bad=0
for file in "$exe" "$dll"; do
  [ -f "$file" ] || { echo "build-wine-plughost: $file was not built" >&2; exit 1; }
  while IFS= read -r name; do
    lower="$(printf '%s' "$name" | tr '[:upper:]' '[:lower:]')"
    if ! [[ "$lower" =~ $system ]]; then
      echo "build-wine-plughost: $(basename "$file") needs $name, which is not a Windows system DLL" >&2
      bad=1
    fi
  done < <("$objdump" -p "$file" | sed -n 's/^[[:space:]]*DLL Name: //p')
done
[ "$bad" = 0 ] || exit 1

echo "meloet-plughost.exe: $exe"
echo "test_vst3.dll:       $dll"
