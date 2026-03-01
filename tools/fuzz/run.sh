#!/usr/bin/env bash
# Fuzz every target for the given seconds each (default 120), seeded from the
# parity fixtures. Run from `nix develop .#fuzz`.
set -euo pipefail

seconds=${1:-120}
root=$(cd "$(dirname "$0")/../.." && pwd)

python3 "$root/tools/fuzz/seed.py" "$root/fuzz/corpus"
cd "$root/fuzz"
cargo fetch --locked
for target in $(cargo fuzz list); do
  cargo fuzz run "$target" -- -max_total_time="$seconds" -timeout=10 -rss_limit_mb=2048
done
