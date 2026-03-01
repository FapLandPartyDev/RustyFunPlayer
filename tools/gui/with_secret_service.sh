#!/usr/bin/env bash
set -euo pipefail

test_profile=$(mktemp -d)
trap 'rm -rf -- "$test_profile"' EXIT
export XDG_CONFIG_HOME="$test_profile/config"
export XDG_CACHE_HOME="$test_profile/cache"
export XDG_DATA_HOME="$test_profile/data"
export XDG_RUNTIME_DIR="$test_profile/runtime"
export GNOME_KEYRING_CONTROL="$XDG_RUNTIME_DIR/keyring"
mkdir -m 700 "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME" "$XDG_DATA_HOME" "$XDG_RUNTIME_DIR"

dbus-run-session -- bash -euo pipefail -c '
  printf "%s" "rfp-synthetic-unlock" | gnome-keyring-daemon --login --components=secrets
  gnome-keyring-daemon --start --components=secrets
  exec "$@"
' bash "$@"
