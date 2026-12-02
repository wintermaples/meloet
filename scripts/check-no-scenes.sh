#!/usr/bin/env bash
# Fails when a built page holds the fake scenes (the fake transport of the screen and its scenes).
#   scripts/check-no-scenes.sh ui/dist
# Today it fails on ui/dist (bridge/index.ts still imports bridge/fake.ts); it goes into check-all.sh when the fakes leave the bundle.
#
# The markers are names of fake scenes: strings minifying keeps (object keys) and nothing but the fakes holds. So that
# the search does not go stale, each marker must still be in the fakes' source.
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "usage: scripts/check-no-scenes.sh <built page folder>" >&2
  exit 2
fi
dist=$1
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

markers=(settingsAdvFixedEnd r14M1Mixer mixerMuteSetsFull)

sources=()
for d in "$root/ui/scenes" "$root/ui/src/bridge"; do
  [ -d "$d" ] && sources+=("$d")
done
for m in "${markers[@]}"; do
  if ! grep -rqF -- "$m" "${sources[@]}"; then
    echo "check-no-scenes: the marker $m is in no fake any more: choose another scene name" >&2
    exit 2
  fi
done

if [ ! -d "$dist" ] || [ -z "$(find "$dist" -type f -print -quit)" ]; then
  echo "check-no-scenes: $dist holds no built page" >&2
  exit 2
fi

found=0
for m in "${markers[@]}"; do
  while IFS= read -r f; do
    echo "check-no-scenes: $f holds the fake scene $m" >&2
    found=1
  done < <(grep -rlF -- "$m" "$dist" || true)
done
while IFS= read -r f; do
  echo "check-no-scenes: $f is a chunk of the fakes" >&2
  found=1
done < <(find "$dist" -type f \( -name 'scenes-*' -o -name 'fake-*' -o -name 'fake[A-Z]*' \))

if [ "$found" = 1 ]; then
  exit 1
fi
echo "check-no-scenes: $dist holds no fake scene"
