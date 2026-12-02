#!/usr/bin/env bash
# The test IdP check (#3): the test fleet's OIDC provider (testidp/) builds from its lockfile and its tests
# pass: discovery, the JWKS (with and without alg), the code flow with PKCE, each provider shape's client
# authentication and the ID token's signature and claims. The tests make their RSA key with openssl.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
command -v openssl >/dev/null || { echo "testidp check: needs openssl on PATH (the tests make their RSA key with it)" >&2; exit 1; }
cd "$root/testidp"
cargo test --locked --quiet
echo "testidp check: the test IdP builds and its tests pass"
