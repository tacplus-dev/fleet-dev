#!/usr/bin/env bash
# The Java runtime tree check (#11): resolve dependencies.yaml's lang.java pins, the Maven plugins left out,
# as the dependencies of one throwaway pom, and fail if the tree has a Jetty that a known advisory affects.
# Javalin 6 is on Jetty 11, past its community support: GHSA-2fvj-hgj9-j2gr (Digest auth bypass, HIGH)
# and GHSA-355h-qmc2-wpwf (request smuggling, HIGH) have no fix on Maven Central for it, and
# GHSA-7p3p-8qv8-m2vh, GHSA-qh8g-58pp-2wxh and GHSA-wjpw-4j6x-6rwh none at all. Javalin 7 is on Jetty 12.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
. "$root/checks/lib/realms.sh"
# The plugin that lists the tree: the check's own tool, not a pin the services build with.
dependency_plugin=org.apache.maven.plugins:maven-dependency-plugin:3.11.0
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT

# The lang.java pins, "<groupId> <artifactId> <version>", without the Maven plugins (docs/java-plugins.md).
pins=$(awk '
	/^    [a-z]/ { java = ($1 == "java:") ; next }
	java && /^            [^ ]/ { print $1, $2 }' "$root/dependencies.yaml" |
	sed 's/: / /; s/"//g; s/:/ /' |
	awk '$1 != "org.apache.maven.plugins" && $1 != "org.codehaus.mojo"')
[ -n "$pins" ] || { echo "java check: no lang.java pins in dependencies.yaml" >&2; exit 1; }
grep -q '^io.javalin javalin ' <<<"$pins" || { echo "java check: no pin for io.javalin:javalin in dependencies.yaml" >&2; exit 1; }

{
	cat <<-'EOF'
	<?xml version="1.0" encoding="UTF-8"?>
	<project xmlns="http://maven.apache.org/POM/4.0.0">
		<modelVersion>4.0.0</modelVersion>
		<groupId>com.github.tacplusdev.fleetdev</groupId>
		<artifactId>java-check</artifactId>
		<version>0-SNAPSHOT</version>
		<packaging>pom</packaging>
		<dependencies>
	EOF
	while read -r g a v; do
		printf '\t\t<dependency><groupId>%s</groupId><artifactId>%s</artifactId><version>%s</version></dependency>\n' "$g" "$a" "$v"
	done <<<"$pins"
	printf '\t</dependencies>\n</project>\n'
} >"$dir/pom.xml"

if ! mvn -B -f "$dir/pom.xml" "$dependency_plugin:list" -DoutputFile="$dir/list" -DincludeScope=runtime \
	>"$dir/log" 2>&1; then
	tail -40 "$dir/log" >&2
	echo "java check: mvn dependency:list failed" >&2
	exit 1
fi

# Jetty's own artifacts (not its toolchain's, versioned apart), "<artifactId> <version>". The fixed lines:
# 12.0.36 and 12.1.10 (the highest fix of each line among the advisories above), and 13 on.
jetty=$(grep -v '^ *org\.eclipse\.jetty\.toolchain:' "$dir/list" |
	sed -n 's/^ *org\.eclipse\.jetty[^:]*:\([^:]*\):jar:\([^:]*\):.*/\1 \2/p' | sort -u)
[ -n "$jetty" ] || { echo "java check: no Jetty in the resolved tree (javalin brings it)" >&2; exit 1; }
fail=0
while read -r a v; do
	if lt "$v" 12.0.36 || { ! lt "$v" 12.1.0 && lt "$v" 12.1.10; }; then
		echo "java check: $a $v has known advisories (Jetty 11 or an unpatched 12: #11)" >&2
		fail=1
	fi
done <<<"$jetty"
[ "$fail" = 0 ] || exit 1
javalin=$(sed -n 's/^io\.javalin javalin //p' <<<"$pins")
echo "java check: javalin $javalin resolves Jetty $(awk '{ print $2 }' <<<"$jetty" | sort -uV | paste -sd, -) ($(wc -l <<<"$jetty") artifacts): no affected Jetty"
