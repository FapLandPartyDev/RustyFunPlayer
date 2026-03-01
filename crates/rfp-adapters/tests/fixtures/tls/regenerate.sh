#!/bin/sh
# Regenerates the throwaway TLS fixtures used by tests/native_tls.rs.
# The keys are public test material; never trust this CA outside the tests.
# Run from this directory: `nix shell nixpkgs#openssl -c sh regenerate.sh`.
set -eu
days=36500
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# A typical self-signed setup: a private CA that issues the server certificate.
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes \
  -keyout "$work/ca.key" -out ca.pem -days "$days" -sha256 \
  -subj "/CN=RustyFunPlayer test CA" \
  -addext "basicConstraints=critical,CA:TRUE" \
  -addext "keyUsage=critical,keyCertSign,cRLSign"

openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:prime256v1 -out server.key

# Current server certificate: identities in subjectAltName.
openssl req -new -key server.key -subj "/CN=localhost" -out "$work/server.csr"
printf '%s\n' \
  "basicConstraints=critical,CA:FALSE" \
  "keyUsage=critical,digitalSignature" \
  "extendedKeyUsage=serverAuth" \
  "subjectAltName=DNS:localhost,IP:127.0.0.1,IP:::1" >"$work/server.ext"
openssl x509 -req -in "$work/server.csr" -CA ca.pem -CAkey "$work/ca.key" \
  -CAcreateserial -CAserial "$work/ca.srl" -days "$days" -sha256 -extfile "$work/server.ext" -out server.pem

# Legacy server certificate: identity only in the subject common name. OpenSSL
# clients accepted this; rustls (like current browsers) rejects it.
printf '%s\n' \
  "basicConstraints=critical,CA:FALSE" \
  "keyUsage=critical,digitalSignature" \
  "extendedKeyUsage=serverAuth" >"$work/cn-only.ext"
openssl x509 -req -in "$work/server.csr" -CA ca.pem -CAkey "$work/ca.key" \
  -CAcreateserial -CAserial "$work/ca.srl" -days "$days" -sha256 -extfile "$work/cn-only.ext" -out cn-only.pem

# Home-lab self-signed server certificate: the default `openssl req -x509`
# output, which marks the certificate CA:TRUE. Clients that trust this exact
# certificate accept it as the server certificate, as OpenSSL did. Its names
# omit 127.0.0.1 so the tests can check that the server name is still verified.
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes \
  -keyout self-signed.key -out self-signed.pem -days "$days" -sha256 \
  -subj "/CN=localhost" -addext "subjectAltName=DNS:localhost,IP:::1"
