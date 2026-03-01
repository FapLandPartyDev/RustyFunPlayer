#!/usr/bin/env bash
# Before a release: mutate the library code changed since BASE (default: the
# latest version tag, else the upstream merge base) and fail when a test
# misses a mutant. A mutant that makes the tests hang counts as caught.
# Run from `nix develop`; it takes hours for a large diff.
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"

head=${2:-HEAD}
base=${1:-$(git describe --tags --abbrev=0 --match 'v*' "$head" 2>/dev/null || true)}
if [ -z "$base" ]; then
  upstream=$(git rev-parse --abbrev-ref --symbolic-full-name '@{upstream}' 2>/dev/null || echo origin/main)
  base=$(git merge-base "$upstream" "$head")
fi

diff=$(mktemp)
trap 'rm -f "$diff"' EXIT
git diff "$base...$head" -- 'crates/rfp-core/*.rs' 'crates/rfp-adapters/*.rs' 'crates/rfp-detect/*.rs' >"$diff"
if [ "$(git rev-parse "$base^{commit}")" = "$(git rev-parse "$head^{commit}")" ]; then
  # Before the first release tag the merge base is usually HEAD itself,
  # which would pass without testing anything.
  echo "$base is $head; pass the base to compare with." >&2
  exit 1
fi
if [ ! -s "$diff" ]; then
  echo "No library code changed between $base and $head; nothing to mutate."
  exit 0
fi

# rfp-ui is left out: each mutant would rebuild GPUI and the whole interface.
# rfp-sr6-emu is left out too: it is a test tool, not shipped to users.
status=0
cargo mutants --in-diff "$diff" --jobs "${MUTANTS_JOBS:-4}" "${@:3}" \
  -p rfp-core -p rfp-adapters -p rfp-detect || status=$?
# 2 means missed mutants; 3 means timeouts only, which the tests caught by hanging.
if [ "$status" -eq 3 ]; then
  status=0
fi
exit "$status"
