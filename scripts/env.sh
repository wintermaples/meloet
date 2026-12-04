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
    # A program installed after the parent of this shell started is not on its PATH yet.
    _meloet_path "/c/Program Files/nodejs"
    if [ -n "${LOCALAPPDATA:-}" ]; then
      for _meloet_dir in "$(cygpath -u "$LOCALAPPDATA")"/Programs/Python/Python3*; do
        _meloet_path "$_meloet_dir"
      done
      unset _meloet_dir
    fi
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
