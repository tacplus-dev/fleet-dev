#!/usr/bin/env bash
# The Go resolve check (#7, #12). Every lang.go pin must resolve as written, on tools.go.
# Check the resolved modules against their advisory floors and build the pins together.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export GOTOOLCHAIN=local GOWORK=off

# Stable floors from the OSV Go data, including GHSA entries without a GO- id.
# The containerd fix spans its 2.2, 2.3 and 2.4 lines. The grpc fix spans development releases through 1.85.
floors="github.com/cilium/ebpf v0.22.0 GO-2026-6238
github.com/containerd/containerd/v2 v2.4.2 GHSA-vwhp-8p66-mq4f
github.com/go-jose/go-jose/v4 v4.1.6 GHSA-mgcc-cww5-fp2q
github.com/klauspost/compress v1.20.2 GO-2026-6865
github.com/moby/spdystream v0.5.1 GO-2026-4958
github.com/moby/sys/user v0.4.1 GO-2026-6686
github.com/quic-go/quic-go v0.59.1 GO-2026-5676
github.com/ulikunitz/xz v0.5.15 GO-2025-3922
github.com/yuin/goldmark v1.7.17 GO-2026-5320
go.opentelemetry.io/otel v1.47.0 GO-2026-6975
go.opentelemetry.io/otel/exporters/otlp/otlptrace v1.45.0 GO-2026-6505
go.opentelemetry.io/otel/exporters/otlp/otlptrace/otlptracegrpc v1.45.0 GO-2026-6505
go.opentelemetry.io/otel/exporters/otlp/otlptrace/otlptracehttp v1.45.0 GO-2026-6505
go.opentelemetry.io/otel/sdk v1.47.0 GHSA-q7gw-24fr-5p69
go.opentelemetry.io/otel/trace v1.47.0 GHSA-q7gw-24fr-5p69
golang.org/x/crypto v0.59.0 GO-2026-5932
golang.org/x/mod v0.40.0 GO-2026-6180
golang.org/x/net v0.62.0 GO-2026-6866
golang.org/x/sys v0.44.0 GO-2026-5024
golang.org/x/text v0.41.0 GO-2026-6629
google.golang.org/grpc v1.85.0 GO-2026-6443
oras.land/oras-go/v2 v2.6.2 GO-2026-6499"

tools=$(sed -n "/^tools:$/,/^[^ ]/s/^    go: *['\"]\{0,1\}\([0-9.]*\)['\"]\{0,1\} *$/\1/p" "$root/dependencies.yaml")
[ -n "$tools" ] || { echo "go check: no tools.go in dependencies.yaml" >&2; exit 1; }

# The lang.go.dependencies block, one "module version" per line.
deps=$(awk '
	/^    go:$/ { g = 1; next }
	g && /^        dependencies:$/ { on = 1; next }
	on && /^            / { print; next }
	{ on = 0; if (!/^        /) g = 0 }' "$root/dependencies.yaml" |
	sed "s/^ *['\"]\{0,1\}\([^'\":]*\)['\"]\{0,1\}: *['\"]\{0,1\}\([^'\"]*\)['\"]\{0,1\} *$/\1 \2/")
[ -n "$deps" ] || { echo "go check: no lang.go.dependencies in dependencies.yaml" >&2; exit 1; }

cd "$tmp"
printf 'module go-check\n\ngo %s\n\nrequire (\n%s\n)\n' "$tools" "$deps" >go.mod
go mod download

# Use a library package for the pins with no buildable package at the module root.
pkgs=()
while read -r mod _; do
	case $mod in
	golang.org/x/crypto) pkgs+=("$mod/ssh") ;;
	golang.org/x/net) pkgs+=("$mod/http2") ;;
	golang.org/x/sync) pkgs+=("$mod/errgroup") ;;
	google.golang.org/genproto/googleapis/rpc) pkgs+=("$mod/status") ;;
	google.golang.org/protobuf) pkgs+=("$mod/proto") ;;
	*) pkgs+=("$mod") ;;
	esac
done <<<"$deps"
go list -mod=mod -deps "${pkgs[@]}" >/dev/null
go list -mod=readonly -m -f '{{if not .Main}}{{.Path}} {{.Version}} {{.GoVersion}}{{end}}' all >graph

# A prerelease sorts below the corresponding release. Build metadata has no precedence.
below() {
	local version=${1%%+*} fixed=$2
	local release=${version%%-*}
	if [ "$release" = "$fixed" ]; then
		[ "$version" != "$release" ]
	else
		printf '%s\n' "$release" "$fixed" | sort -V -C
	fi
}

# tools.go names a release line (1.N starts at 1.N.0) or a patch release.
patch() {
	case $1 in
	*.*.*) echo "$1" ;;
	*) echo "$1.0" ;;
	esac
}
limit=$(patch "$tools")
fail=0
while read -r mod version directive; do
	[ -n "$directive" ] && below "$limit" "$(patch "$directive")" || continue
	echo "go check: $mod $version needs go $directive, above tools.go $tools" >&2
	fail=1
done <graph
while read -r mod pin; do
	version=$(awk -v m="$mod" '$1 == m { print $2 }' graph)
	[ "$version" != "$pin" ] || continue
	echo "go check: $mod is pinned at $pin but resolves to ${version:-no version}" >&2
	fail=1
done <<<"$deps"
while read -r mod fixed advisory; do
	version=$(awk -v m="$mod" '$1 == m { print $2 }' graph)
	[ -n "$version" ] && below "$version" "$fixed" || continue
	echo "go check: $mod $version is below $fixed ($advisory)" >&2
	fail=1
done <<<"$floors"
[ "$fail" = 0 ] || exit 1
echo "go check: $(wc -l <<<"$deps") exact pins, $(wc -l <graph) modules within tools.go $tools and the advisory floors"

go build -mod=readonly "${pkgs[@]}"
echo "go check: the resolved lang.go pins build together"
