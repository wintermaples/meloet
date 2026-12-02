#!/usr/bin/env bash
# Fails when the tree holds what does not belong in main (CONTRIBUTING.md, "What does not belong in
# main"). Not part of scripts/check-all.sh: these files may live on a work branch while work goes on.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

paths=(
  spikes/
  docs/history/
  docs/screenshots/
  docs/measurements/
  docs/research/
  docs/bugs/
  docs/progress.md
  docs/spec/open-questions.md
)

found="$(git ls-files -- "${paths[@]}")"
if [[ -n "$found" ]]; then
  echo "These tracked files do not belong in main:" >&2
  printf '%s\n' "$found" >&2
  exit 1
fi
echo "OK  nothing left that does not belong in main"
