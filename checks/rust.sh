#!/usr/bin/env bash
# The Rust resolve check (#21): resolve the lang.rust pins of dependencies.yaml as exact versions.
# Check the lockfile for denied crates (#9, #13, #35) and build the pins together (#22).
# No pin runs protoc since prost-wkt-types left lang.rust (#35).
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Each entry is a crate, its advisory and an optional fixed release. Without a fix, deny every version.
# serde_yaml is archived (#13). The three protobuf crates bring chrono outside the rmcp exception (#35).
denied="pin-utils RUSTSEC-2026-0441
jsonwebtoken GHSA-h395-gr6q-cpjc 10.3.0
rustls-pemfile RUSTSEC-2025-0134
serde_yaml deprecated
unsafe-libyaml RUSTSEC-2024-0449
pbjson-types RUSTSEC-2026-0543
prost-wkt-types RUSTSEC-2026-0543
prost-wkt RUSTSEC-2026-0543"

# below_fix <version> <fixed release>: ignore build metadata. A prerelease precedes its release.
below_fix() {
	local version=${1%%+*} release
	release=${version%%-*}
	if [ "$release" = "$2" ]; then
		[ "$version" != "$release" ]
	else
		[ "$(printf '%s\n%s\n' "$release" "$2" | sort -V | head -1)" = "$release" ]
	fi
}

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
cd "$tmp"

# Check the plain pins first so jsonwebtoken 9 fails on its advisory. Check again with the backend enabled.
resolve() {
	local crate advisory fixed versions version found=
	printf '[package]\nname = "rust-check"\nversion = "0.0.0"\nedition = "2021"\n\n[dependencies]\n%s\n' "$1" >Cargo.toml
	cargo generate-lockfile --quiet
	while read -r crate advisory fixed; do
		versions=$(awk -F'"' -v crate="$crate" '/^name = / { name = $2 } /^version = "/ && name == crate { print $2 }' Cargo.lock)
		for version in $versions; do
			[ -z "$fixed" ] || below_fix "$version" "$fixed" || continue
			echo "rust check: the lang.rust pins resolve $crate $version ($advisory${fixed:+, fixed in $fixed}):" >&2
			cargo tree --locked --quiet --target all -e normal,build -i "$crate@$version" >&2
			found=1
		done
	done <<<"$denied"

	# Check every dependency edge in the lockfile, including target-specific dependencies (#35).
	awk -F'"' '/^name = / { package = $2 }
		/^ "chrono[ "]/ && package != "rust-check" {
			print "rust check: " package " pulls chrono outside the rmcp exception (RUSTSEC-2026-0543)" > "/dev/stderr"
			found = 1
		}
		END { exit found }' Cargo.lock || found=1
	[ -z "$found" ]
}

resolve "$deps"
# jsonwebtoken 10 needs a crypto backend. The generated chassis and rustls use aws-lc-rs (#9).
deps=$(sed 's/^jsonwebtoken = \(".*"\)$/jsonwebtoken = { version = \1, features = ["aws_lc_rs"] }/' <<<"$deps")
resolve "$deps"
echo "rust check: the lang.rust pins resolve no denied crate versions"

cargo check --locked --quiet --keep-going || { echo "rust check: the resolved lang.rust pins do not build" >&2; exit 1; }
echo "rust check: the resolved lang.rust pins build"
