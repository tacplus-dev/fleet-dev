#!/usr/bin/env bash
# The Go pin check (#7): every lang.go pin of dependencies.yaml declares a go directive tools.go admits (its
# go.mod at the Go module proxy), is at least the version any other pin's go.mod requires of it (so the pins are
# what resolves, not what minimal version selection raises them to), and has no advisory in OSV (ecosystem Go:
# the vuln.go.dev data govulncheck reads). The modules the pins pull in are not pinned and not checked here (#12).
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

tools=$(sed -n "s/^    go: *['\"]\{0,1\}\([^'\"]*\)['\"]\{0,1\} *$/\1/p" "$root/dependencies.yaml")
[ -n "$tools" ] || { echo "go check: no tools.go in dependencies.yaml" >&2; exit 1; }

# The lang.go.dependencies block, one "module version" per line.
deps=$(awk '
	/^    go:$/ { g = 1; next }
	g && /^        dependencies:$/ { on = 1; next }
	on && /^            / { print; next }
	{ on = 0; if (!/^        /) g = 0 }' "$root/dependencies.yaml" |
	sed "s/^ *['\"]\{0,1\}\([^'\":]*\)['\"]\{0,1\}: *['\"]\{0,1\}\([^'\"]*\)['\"]\{0,1\} *$/\1 \2/")
[ -n "$deps" ] || { echo "go check: no lang.go.dependencies in dependencies.yaml" >&2; exit 1; }

# minor <version>: its major.minor, without a leading v (1.26.0 -> 1.26).
minor() { sed 's/^v//; s/^\([0-9]*\.[0-9]*\).*/\1/' <<<"$1"; }
# older <a> <b>: a is a lower version than b.
older() { [ "$1" != "$2" ] && [ "$(printf '%s\n%s\n' "$1" "$2" | sort -V | head -1)" = "$1" ]; }

fail=0
i=0
while read -r mod ver; do
	i=$((i + 1))
	curl -fsS "https://proxy.golang.org/$mod/@v/$ver.mod" -o "$tmp/$i.mod" ||
		{ echo "go check: no go.mod for $mod@$ver at proxy.golang.org" >&2; fail=1; continue; }
	directive=$(sed -n 's/^go \([0-9.]*\).*$/\1/p' "$tmp/$i.mod")
	if [ -n "$directive" ] && older "$(minor "$tools")" "$(minor "$directive")"; then
		echo "go check: $mod@$ver declares go $directive, above tools.go '$tools'" >&2
		fail=1
	fi
	ids=$(curl -fsS https://api.osv.dev/v1/querybatch -H 'Content-Type: application/json' \
		-d "{\"queries\":[{\"package\":{\"ecosystem\":\"Go\",\"name\":\"$mod\"},\"version\":\"${ver#v}\"}]}" |
		{ grep -o '"id": *"[^"]*"' || true; } | sed 's/.*"\([^"]*\)"$/\1/' | xargs)
	[ -z "$ids" ] || { echo "go check: $mod@$ver has OSV advisories: $ids" >&2; fail=1; }
done <<<"$deps"

# Every requirement a pin's go.mod has of another pinned module, against that pin.
while read -r mod ver; do
	req=$(cat "$tmp"/*.mod | awk -v m="$mod" '$1 == "require" && $2 == m { print $3 } $1 == m && $2 ~ /^v/ { print $2 }' |
		sort -V | tail -1)
	if [ -n "$req" ] && older "$ver" "$req"; then
		echo "go check: $mod is pinned at $ver, below the $req another pin requires" >&2
		fail=1
	fi
done <<<"$deps"
[ "$fail" = 0 ] || exit 1
echo "go check: the $(wc -l <<<"$deps") lang.go pins declare go $(minor "$tools") or lower, are what they require of each other," \
	"and have no OSV advisory"
