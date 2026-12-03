#!/usr/bin/env bash
# The Go resolve check (#12, #7): resolve the lang.go pins of dependencies.yaml, each as an exact require of
# a module on tools.go, check that tools.go is at least every resolved module's go directive, that the
# resolved graph has none of the modules below the version that fixes the advisory named for it, and that
# the pins' packages build together. It runs the go on PATH as is (GOTOOLCHAIN=local): one older than
# tools.go fails.
set -euo pipefail
command -v go >/dev/null || { echo "go check: needs go on PATH" >&2; exit 1; }
root=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export GOTOOLCHAIN=local GOFLAGS=-mod=mod

# Modules the resolved pins must not have below a fixed version, each with the advisory that version fixes
# (the newest, where there are several). A module the graph does not have passes.
floors="golang.org/x/crypto v0.59.0 GO-2026-5932
golang.org/x/net v0.62.0 GO-2026-6866
google.golang.org/grpc v1.83.2 GO-2026-6443
github.com/quic-go/quic-go v0.59.1 GO-2026-5676
go.opentelemetry.io/otel v1.47.0 GO-2026-6975
go.opentelemetry.io/otel/sdk v1.47.0 GHSA-q7gw-24fr-5p69
go.opentelemetry.io/otel/trace v1.47.0 GHSA-q7gw-24fr-5p69
golang.org/x/text v0.41.0 GO-2026-6629
oras.land/oras-go/v2 v2.6.2 GO-2026-6499
github.com/containerd/containerd/v2 v2.2.10 GHSA-vwhp-8p66-mq4f
github.com/go-jose/go-jose/v4 v4.1.6 GHSA-mgcc-cww5-fp2q
github.com/ulikunitz/xz v0.5.15 GO-2025-3922
github.com/klauspost/compress v1.20.2 GO-2026-6865
golang.org/x/mod v0.40.0 GO-2026-6180
golang.org/x/sys v0.44.0 GO-2026-5024
github.com/cilium/ebpf v0.22.0 GO-2026-6238
github.com/moby/spdystream v0.5.1 GO-2026-4958
github.com/moby/sys/user v0.4.1 GO-2026-6686"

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

printf 'module go-check\n\ngo %s\n\nrequire (\n%s\n)\n' "$tools" "$(sed 's/^/\t/' <<<"$deps")" >"$tmp/go.mod"
(cd "$tmp" && go mod download)

# lt <a> <b>: version a is older than b.
lt() { [ "$1" != "$2" ] && [ "$(printf '%s\n%s\n' "$1" "$2" | sort -V | head -1)" = "$1" ]; }

# minor <go directive>: its 1.N, which is what tools.go names.
minor() { cut -d. -f1-2 <<<"$1"; }

graph=$(cd "$tmp" && go list -m -f '{{if not .Main}}{{.Path}} {{.Version}} {{.GoVersion}}{{end}}' all)
found=
while read -r mod version gov; do
	[ -n "$gov" ] && lt "$(minor "$tools")" "$(minor "$gov")" || continue
	echo "go check: $mod $version needs go $gov, above tools.go $tools" >&2
	found=1
done <<<"$graph"
[ -z "$found" ] || exit 1
echo "go check: tools.go $tools is at least the go directive of every module the lang.go pins resolve"

while read -r mod fixed advisory; do
	version=$(awk -v m="$mod" '$1 == m { print $2 }' <<<"$graph")
	[ -n "$version" ] && lt "$version" "$fixed" || continue
	echo "go check: the lang.go pins resolve $mod $version, below $fixed ($advisory):" >&2
	(cd "$tmp" && go mod graph | grep " $mod@$version$") >&2 || true
	found=1
done <<<"$floors"
[ -z "$found" ] || exit 1
echo "go check: the lang.go pins resolve none of these below their fix: $(cut -d' ' -f1 <<<"$floors" | xargs)"

# Each pin's root package, where it has one with Go files to build.
pkgs=$(cd "$tmp" && go list -e -f '{{if and (not .Error) .GoFiles}}{{.ImportPath}}{{end}}' $(cut -d' ' -f1 <<<"$deps") 2>/dev/null)
(cd "$tmp" && go build $pkgs) || { echo "go check: the resolved lang.go pins do not build" >&2; exit 1; }
echo "go check: the resolved lang.go pins build: $(xargs <<<"$pkgs")"
