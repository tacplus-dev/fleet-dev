#!/usr/bin/env bash
# The Python floor check (#8): resolve the lang.python pins of dependencies.yaml, each floor as an exact version,
# for the lowest Python tools.python admits (pip checks each package's Requires-Python against it), and check
# that no resolved package is below the version that fixes an advisory the floors must not allow.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
command -v python3 >/dev/null && python3 -m pip --version >/dev/null 2>&1 ||
	{ echo "python check: needs python3 with pip on PATH" >&2; exit 1; }

# Advisories the floors must not allow: "package fixed-in advisory", one per line.
denied="urllib3 2.8.0 GHSA-8988-9cw3-xx77
urllib3 2.8.0 GHSA-vxq7-64xx-v4gw
urllib3 2.7.0 GHSA-qccp-gfcp-xxvc
urllib3 2.6.3 GHSA-38jv-5279-wg99
urllib3 2.6.0 GHSA-2xpw-w6gg-jr37
urllib3 2.6.0 GHSA-gm62-xv2j-4w53
urllib3 2.5.0 GHSA-pq67-6m6q-mj2v
urllib3 2.2.2 GHSA-34jh-p97f-mpxf
urllib3 2.0.7 GHSA-g4mx-q9vg-27p4
urllib3 2.0.6 GHSA-v845-jxx5-vc9f
cryptography 50.0.0 GHSA-g6cj-pr64-35w5
cryptography 49.0.0 GHSA-jwv3-5hgf-82ww
cryptography 49.0.0 GHSA-m2h6-j472-rp4c
cryptography 48.0.1 GHSA-537c-gmf6-5ccf
cryptography 46.0.6 GHSA-m959-cc7f-wv43
cryptography 46.0.5 GHSA-r6ph-v2qm-q3c2
cryptography 44.0.1 GHSA-79v4-65xg-pq4g
cryptography 43.0.1 GHSA-h4gh-qq45-vh27
cryptography 42.0.4 GHSA-6vqw-3v5j-54x4
cryptography 42.0.2 GHSA-9v9h-cgj8-h64p
requests 2.33.0 GHSA-gc5v-m9x4-r6x2
requests 2.32.4 GHSA-9hjg-9r4m-mvj7
requests 2.32.0 GHSA-9wx4-h78v-vm56
strawberry-graphql 0.327.2 GHSA-m952-2w3f-6r8h
strawberry-graphql 0.326.1 GHSA-pfvf-fwfp-25mp
strawberry-graphql 0.315.7 GHSA-qfwv-87qj-98xq
strawberry-graphql 0.315.7 GHSA-fr49-mhgj-crfc
strawberry-graphql 0.315.4 GHSA-x97m-qp5c-w9xj
strawberry-graphql 0.312.3 GHSA-vpwc-v33q-mq89
strawberry-graphql 0.312.3 GHSA-hv3w-m4g2-5x77"

tools=$(sed -n "s/^    python: *['\"]\{0,1\}>=\([0-9.]*\)['\"]\{0,1\} *$/\1/p" "$root/dependencies.yaml")
[ -n "$tools" ] || { echo "python check: no tools.python '>=X.Y' in dependencies.yaml" >&2; exit 1; }

# The lang.python.dependencies block, one "name==floor" per line.
awk '
	/^    python:$/ { py = 1; next }
	py && /^        dependencies:$/ { on = 1; next }
	on && /^            / { print; next }
	{ on = 0; if (!/^        /) py = 0 }' "$root/dependencies.yaml" |
	sed "s/^ *['\"]\{0,1\}\([^'\":]*\)['\"]\{0,1\}: *['\"]\{0,1\}>=\([^'\"]*\)['\"]\{0,1\} *$/\1==\2/" >"$tmp/floors.txt"
[ -s "$tmp/floors.txt" ] || { echo "python check: no lang.python.dependencies in dependencies.yaml" >&2; exit 1; }

python3 -m pip install --quiet --disable-pip-version-check --dry-run --ignore-installed --report "$tmp/report.json" \
	--only-binary=:all: --python-version "$tools" --implementation cp --platform manylinux_2_28_x86_64 \
	--platform manylinux_2_17_x86_64 --platform manylinux2014_x86_64 -r "$tmp/floors.txt" 2>"$tmp/pip.log" || {
	grep -v '^ERROR: Ignored the following versions' "$tmp/pip.log" | cut -c1-300 >&2
	echo "python check: the lang.python floors do not resolve together on Python $tools (tools.python)" >&2
	exit 1
}
echo "python check: the lang.python floors resolve on Python $tools (tools.python)"

python3 -I - "$tmp/report.json" "$denied" <<-'EOF'
	import json, sys
	from pip._vendor.packaging.utils import canonicalize_name
	from pip._vendor.packaging.version import Version
	resolved = {canonicalize_name(i["metadata"]["name"]): i["metadata"]["version"]
	            for i in json.load(open(sys.argv[1]))["install"]}
	found = []
	for line in sys.argv[2].splitlines():
	    name, fixed, advisory = line.split()
	    v = resolved.get(canonicalize_name(name))
	    if v is not None and Version(v) < Version(fixed):
	        found.append(f"{name} {v} ({advisory}, fixed in {fixed})")
	for f in found:
	    print(f"python check: the lang.python floors resolve {f}", file=sys.stderr)
	if found:
	    sys.exit(1)
	print("python check: the lang.python floors resolve none of the denied advisories")
EOF
