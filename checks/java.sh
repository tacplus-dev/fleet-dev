#!/usr/bin/env bash
# The Java runtime tree check (#11, #9): resolve dependencies.yaml's lang.java pins, the Maven plugins left out,
# as the dependencies of one throwaway pom, and fail on an affected Jetty or Hazelcast.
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
for pin in 'io.javalin javalin' 'com.hazelcast hazelcast'; do
	cut -d' ' -f1,2 <<<"$pins" | grep -Fxq "$pin" || { echo "java check: no pin for ${pin/ /:} in dependencies.yaml" >&2; exit 1; }
done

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

# Resolve from Central without adding repositories declared by transitive dependencies.
if ! mvn -B -itr -f "$dir/pom.xml" "$dependency_plugin:list" -DoutputFile="$dir/list" -DincludeScope=runtime \
	>"$dir/log" 2>&1; then
	tail -40 "$dir/log" >&2
	echo "java check: mvn dependency:list failed" >&2
	exit 1
fi

# Jetty's own artifacts (not its toolchain's, versioned apart), "<artifactId> <version>". The fixed lines:
# 12.0.36 and 12.1.10 (the highest fix of each line among the advisories above), and 13 on.
jetty=$(awk '/^ *org\.eclipse\.jetty[.:]/ && !/^ *org\.eclipse\.jetty\.toolchain:/ {
	n = split($1, a, ":"); print a[2], a[n-1] }' "$dir/list" | sort -u)
[ -n "$jetty" ] || { echo "java check: no Jetty in the resolved tree (javalin brings it)" >&2; exit 1; }
hazelcast=$(awk '/^ *com\.hazelcast:hazelcast:jar:/ { n = split($1, a, ":"); print a[n-1] }' "$dir/list" | sort -u)
[ -n "$hazelcast" ] || { echo "java check: no Hazelcast in the resolved tree" >&2; exit 1; }

# Maven pre-releases such as 5.7.0-BETA sort after the bare version under sort -V.
below_release() {
	local qualifier=${1#"$2"}
	lt "$1" "$2" || { [ "$qualifier" != "$1" ] && [[ ${qualifier,,} =~ ^[.-]?(alpha|beta|m|rc|cr|snapshot) ]]; }
}
fail=0
while read -r a v; do
	if below_release "$v" 12.0.36 || { [[ $v == 12.1.* ]] && below_release "$v" 12.1.10; }; then
		echo "java check: $a $v is on an affected Jetty release (#11)" >&2
		fail=1
	fi
done <<<"$jetty"
while read -r v; do
	if below_release "$v" 5.7.0; then
		echo "java check: hazelcast $v has known advisories (GHSA-6v25-8wq6-xq4j, GHSA-w294-6q5q-53p8)" >&2
		fail=1
	fi
done <<<"$hazelcast"
[ "$fail" = 0 ] || exit 1
javalin=$(sed -n 's/^io\.javalin javalin //p' <<<"$pins")
echo "java check: javalin $javalin resolves Jetty $(awk '{ print $2 }' <<<"$jetty" | sort -uV | paste -sd, -) ($(wc -l <<<"$jetty") artifacts); hazelcast $hazelcast passes the 5.7.0 floor"
