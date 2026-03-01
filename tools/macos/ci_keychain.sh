#!/usr/bin/env bash
# Imports the release signing identity into a temporary keychain on a CI Mac
# and prints its SHA-1 for RFP_CODESIGN_IDENTITY.
#
#   MACOS_CODESIGN_P12=<base64 .p12> MACOS_CODESIGN_PASSWORD=<password> \
#     bash tools/macos/ci_keychain.sh KEYCHAIN
#
# The keychain gets a random password, joins the search list so codesign
# finds the identity, and lets codesign use the key without a prompt.
set -euo pipefail

keychain=$1
: "${MACOS_CODESIGN_P12:?}" "${MACOS_CODESIGN_PASSWORD:?}"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
umask 077

password=$(openssl rand -hex 16)
security create-keychain -p "$password" "$keychain"
security set-keychain-settings -lut 21600 "$keychain"
security unlock-keychain -p "$password" "$keychain"
printf '%s' "$MACOS_CODESIGN_P12" | base64 --decode > "$work/identity.p12"
security import "$work/identity.p12" -k "$keychain" -P "$MACOS_CODESIGN_PASSWORD" \
  -T /usr/bin/codesign > /dev/null
security set-key-partition-list -S apple-tool:,apple: -s -k "$password" "$keychain" > /dev/null
# Keep the existing keychains searchable after this one.
existing=()
while IFS= read -r line; do
  line=${line#"${line%%[![:space:]]*}"}
  existing+=("${line//\"/}")
done < <(security list-keychains -d user)
security list-keychains -d user -s "$keychain" "${existing[@]}"

# The certificate is self-signed, so it is not "valid" for find-identity -v;
# codesign accepts it all the same.
identity=$(security find-identity -p codesigning "$keychain" |
  awk '/^ *[0-9]+\) [0-9A-F]{40} /{print $2; exit}')
[ -n "$identity" ] || { echo "No code signing identity in the .p12" >&2; exit 1; }
printf '%s\n' "$identity"
