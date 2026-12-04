#!/usr/bin/env bash
# Makes <link> a link to the folder <target>, the same way on every OS.
#   scripts/link-dir.sh <target> <link>
#   scripts/link-dir.sh ../../../ui/node_modules ui/node_modules   a helper's worktree uses the main checkout's packages
#   scripts/link-dir.sh target/sounds/dev target/debug/sounds      the development build finds the sound pack
# Linux and Mac: a symlink. Windows: a junction, which needs neither administrator rights nor Developer
# Mode (`ln -s` in Git Bash copies the folder instead). A link already at <link> is replaced; a real
# folder or file there is left alone and the script fails.
set -euo pipefail

if [ "$#" -ne 2 ]; then
  echo "usage: scripts/link-dir.sh <target> <link>" >&2
  exit 2
fi
if [ ! -d "$1" ]; then
  echo "link-dir: $1 is not a folder" >&2
  exit 1
fi
target="$(cd "$1" && pwd)"
link=$2

case "$(uname -s)" in
  MINGW* | MSYS*)
    if [ -L "$link" ]; then
      # rmdir takes away the junction and never what it points at.
      cmd //c rmdir "$(cygpath -w "$link")"
    elif [ -e "$link" ]; then
      echo "link-dir: $link is there and is not a link" >&2
      exit 1
    fi
    MELOET_LINK="$(cygpath -w "$link")" MELOET_TARGET="$(cygpath -w "$target")" powershell.exe -NoProfile -NonInteractive -Command \
      'New-Item -ItemType Junction -Path $env:MELOET_LINK -Target $env:MELOET_TARGET | Out-Null'
    ;;
  *)
    if [ -e "$link" ] && [ ! -L "$link" ]; then
      echo "link-dir: $link is there and is not a link" >&2
      exit 1
    fi
    ln -sfn "$target" "$link"
    ;;
esac
echo "link-dir: $link -> $target"
