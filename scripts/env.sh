# Puts the tools the commands of this repository use (cargo, node, npm, python3, claude) on PATH, on every OS.
#   source scripts/env.sh
# For bash (on Windows: Git Bash). Sourcing it twice changes nothing. scripts/check-all.sh sources it by itself.

_meloet_path() {
  if [ -d "$1" ]; then
    case ":$PATH:" in
      *":$1:"*) ;;
      *) PATH="$1:$PATH" ;;
    esac
  fi
}

# rustup writes this file on Linux and Mac only.
if [ -f "$HOME/.cargo/env" ]; then
  . "$HOME/.cargo/env"
fi
_meloet_path "$HOME/.cargo/bin"
_meloet_path "$HOME/.local/node/bin"
_meloet_path "$HOME/.local/bin"

case "$(uname -s)" in
  MINGW* | MSYS*)
    # Node.js unpacked from the zip of nodejs.org has no bin folder.
    _meloet_path "$HOME/.local/node"
    # A program installed after the parent of this shell started is not on its PATH yet: read the
    # PATH Windows keeps for this user and for the PC. A caller may run under `set -euo pipefail`:
    # a key with no Path value (or reg failing) only adds nothing.
    for _meloet_key in 'HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment' 'HKCU\Environment'; do
      _meloet_list="$(reg query "$_meloet_key" //v Path 2>/dev/null | sed -n 's/^ *Path  *REG_[A-Z_]*  *//p' | tr -d '\r' || true)"
      while IFS= read -r -d ';' _meloet_dir; do
        case "$_meloet_dir" in
          '' | *%*) ;;
          *) _meloet_path "$(cygpath -u "$_meloet_dir")" ;;
        esac
      done <<<"$_meloet_list;"
    done
    unset _meloet_key _meloet_list _meloet_dir
    # Python for Windows installs `python` and `py`; `python3` is then missing, or is the Store's
    # stand-in that runs nothing. The commands here say `python3` on every OS.
    if ! python3 -c "" >/dev/null 2>&1; then
      if python -c "" >/dev/null 2>&1; then
        python3() { python "$@"; }
        export -f python3
      elif py -3 -c "" >/dev/null 2>&1; then
        python3() { py -3 "$@"; }
        export -f python3
      fi
    fi
    ;;
esac

unset -f _meloet_path
export PATH
