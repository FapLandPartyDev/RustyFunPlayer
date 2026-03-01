#!/usr/bin/env bash
# Creates the self-signed code signing identity RustyFunPlayer releases are
# signed with, and prints its SHA-1 for RFP_CODESIGN_IDENTITY.
#
#   bash tools/macos/signing_identity.sh [DIRECTORY]
#
# It writes DIRECTORY/macos-codesign.p12 and DIRECTORY/macos-codesign.password
# (default: the current directory). On a Mac it also imports the identity
# into the login keychain for tools/macos/bundle.py; elsewhere, such as on
# the machine that stores release secrets, it only writes the files.
#
# macOS ties Input Monitoring and Keychain access to the app's designated
# requirement. An ad hoc signature names one build's hash, so every update
# would lose those permissions; a certificate keeps the requirement the same
# across releases. Keep both files safe and sign every release with them.
# It is no Apple Developer ID: Gatekeeper still treats the app as
# unidentified, which the Homebrew cask handles.
set -euo pipefail

directory=${1:-.}
name=${RFP_CODESIGN_NAME:-RustyFunPlayer Code Signing}
p12="$directory/macos-codesign.p12"
secret="$directory/macos-codesign.password"
[ -e "$p12" ] && { echo "$p12 exists; keep using it." >&2; exit 1; }
mkdir -p "$directory"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
umask 077

# Only the common name goes into the certificate.
cat > "$work/openssl.cnf" <<EOF
[req]
distinguished_name = dn
x509_extensions = ext
prompt = no
[dn]
CN = $name
[ext]
basicConstraints = critical,CA:false
keyUsage = critical,digitalSignature
extendedKeyUsage = critical,codeSigning
subjectKeyIdentifier = hash
EOF
openssl req -x509 -newkey rsa:3072 -nodes -days 7300 \
  -keyout "$work/key.pem" -out "$work/cert.pem" -config "$work/openssl.cnf" 2>/dev/null
password=$(openssl rand -hex 16)
# macOS reads only the legacy PKCS#12 encryption; OpenSSL 1.1 and LibreSSL
# write it by default and reject -legacy.
openssl pkcs12 -export -legacy -inkey "$work/key.pem" -in "$work/cert.pem" \
  -out "$p12" -passout "pass:$password" 2>/dev/null ||
  openssl pkcs12 -export -inkey "$work/key.pem" -in "$work/cert.pem" \
    -out "$p12" -passout "pass:$password"
printf '%s\n' "$password" > "$secret"
if command -v security > /dev/null; then
  keychain=${KEYCHAIN:-$HOME/Library/Keychains/login.keychain-db}
  security import "$p12" -k "$keychain" -P "$password" -T /usr/bin/codesign > /dev/null
fi
echo "Wrote $p12 and $secret; store both safely." >&2
openssl x509 -in "$work/cert.pem" -noout -fingerprint -sha1 | sed 's/.*=//; s/://g'
