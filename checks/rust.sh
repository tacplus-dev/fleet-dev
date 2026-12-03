#!/usr/bin/env bash
# The Rust resolve check (#21): resolve the lang.rust pins of dependencies.yaml, each as an exact version,
# check that the lockfile has none of the crates RustSec flags that the pins must not pull, and that the
# resolved pins build together (#22), which needs protoc: prost-wkt-types runs it in its build script (#23).
set -euo pipefail
if [ -n "${PROTOC:-}" ]; then
	[ -x "$PROTOC" ] || { echo "rust check: PROTOC=$PROTOC is not an executable protoc" >&2; exit 1; }
else
	command -v protoc >/dev/null || { echo "rust check: needs protoc on PATH or in PROTOC (prost-wkt-types builds with it)" >&2; exit 1; }
fi
root=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Crates the resolved pins must not contain, each with its advisory and the version that fixes it: every
# resolved version below it is denied, and every version of a crate with none (unmaintained ones, #9).
denied="pin-utils RUSTSEC-2026-0441
rustls-pemfile RUSTSEC-2025-0134
jsonwebtoken GHSA-h395-gr6q-cpjc 10.3.0"

# The crypto backend features the pins build with: jsonwebtoken 10 has none by default (#9), and aws_lc_rs is
# the provider rustls and the generated chassis already use.
features="jsonwebtoken aws_lc_rs"

# lt <a> <b>: version a is below version b.
lt() { [ "$1" != "$2" ] && [ "$(printf '%s\n%s\n' "$1" "$2" | sort -V | head -1)" = "$1" ]; }

# The lang.rust.dependencies block, one "name = "=version"" per line.
deps=$(awk '
	/^    rust:$/ { rs = 1; next }
	rs && /^        dependencies:$/ { on = 1; next }
	on && /^            / { print; next }
	{ on = 0; if (!/^        /) rs = 0 }' "$root/dependencies.yaml" |
	sed "s/^ *['\"]\{0,1\}\([^'\":]*\)['\"]\{0,1\}: *['\"]\{0,1\}=\{0,1\}\([^'\"]*\)['\"]\{0,1\} *$/\1 = \"=\2\"/")
[ -n "$deps" ] || { echo "rust check: no lang.rust.dependencies in dependencies.yaml" >&2; exit 1; }

mkdir -p "$tmp/src"
echo 'fn main() {}' >"$tmp/src/main.rs"

# resolve <deps>: write the check crate with these dependencies and resolve its lockfile, then fail, saying
# which and through what, if it has a denied crate below its fix.
resolve() {
	local found= crate advisory fixed v
	printf '[package]\nname = "rust-check"\nversion = "0.0.0"\nedition = "2021"\n\n[dependencies]\n%s\n' "$1" >"$tmp/Cargo.toml"
	(cd "$tmp" && cargo generate-lockfile --quiet)
	while read -r crate advisory fixed; do
		for v in $(awk -v n="name = \"$crate\"" '$0 == n { getline; gsub(/^version = "|"$/, ""); print }' "$tmp/Cargo.lock"); do
			[ -z "$fixed" ] || lt "$v" "$fixed" || continue
			echo "rust check: the lang.rust pins resolve $crate $v ($advisory${fixed:+, fixed in $fixed}):" >&2
			(cd "$tmp" && cargo tree --quiet -e normal -i "$crate@$v") >&2
			found=1
		done
	done <<<"$denied"
	[ -z "$found" ]
}

# The pins as they are first, so that a denied pin fails on its advisory, not on a feature it predates; then
# with the backend features, which may pull in more.
resolve "$deps" || exit 1
while read -r crate feature; do
	deps=$(sed "s/^$crate = \(\"[^\"]*\"\)$/$crate = { version = \1, features = [\"$feature\"] }/" <<<"$deps")
done <<<"$features"
resolve "$deps" || exit 1
echo "rust check: the lang.rust pins resolve none of: $(while read -r c _ f; do echo "$c${f:+ <$f}"; done <<<"$denied" | paste -sd, - | sed 's/,/, /g')"

(cd "$tmp" && cargo check --quiet --keep-going) || { echo "rust check: the resolved lang.rust pins do not build" >&2; exit 1; }
echo "rust check: the resolved lang.rust pins build"
