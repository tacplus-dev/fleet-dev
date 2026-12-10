# fleet-dev

The deployment repo of the dev fleet: the small cluster the new design is proven on, with
doppelganger as the first service built outside the platform tree.

It is becoming the test fleet of tacplus-dev (#3): every service in a throwaway cluster for each run, with
its own OIDC provider, and the end-to-end suite run against it. [docs/test-fleet.md](docs/test-fleet.md) is
the design and each part's state. The first part is the test IdP, [testidp/](testidp/README.md), which
`checks/testidp.sh` tests.

`fleet.yaml` names the registries this fleet trusts, the tacplus floor, and every service the
fleet runs with the repo implementing it. `dependencies.yaml` holds the language and tool pins for
everything generated from the fleet's merged protos. `tacplus fleet build` resolves it all and
writes `fleet.lock`, the exact commits; `build/proto` is the merged tree the fleet-side services are
generated from.

Maven resolves each plugin's own dependencies apart from the pins: the Java services override the ones a
pinned plugin brings vulnerable, as [docs/java-plugins.md](docs/java-plugins.md) says, and
`checks/shade.sh` checks that a shaded jar still builds with them, and `checks/plugins.sh` what the antrun,
exec and build-helper plugins run on.

`tools.node` is Node 24 or later without the end-of-life lines (25): `checks/node.sh` resolves the
`lang.typescript` pins at the latest versions in range and at their floors, and checks that it admits only a
Node every resolved package's `engines.node` allows and no line past its end of life in nodejs/Release's
`schedule.json` (#20).

`lang.typescript` pins `@apollo/server` at exactly 5.5.1 (#26): 5.5.2 caps `@graphql-tools/utils` below 12.0.2
(apollographql/apollo-server#8232, for Node 20), which brings 12.0.1 and its prototype pollution
(GHSA-c4qx-w738-7hr3, HIGH); 5.5.1's tree resolves 12.1.0. Move it back to a `^` range once an @apollo/server
release allows `@graphql-tools/utils` 12.0.2 or later. A service whose lockfile already has 5.5.2 can override
`@graphql-tools/utils` to `^12.1.0` (npm `overrides`).

`lang.java` pins Javalin 7.2.4, which kernel, eventbus and stratum already build on (#11). Javalin 6 brings Jetty 11,
past community support. Its request smuggling and Digest auth bypass fixes (GHSA-355h-qmc2-wpwf,
GHSA-2fvj-hgj9-j2gr) are unavailable on Maven Central for that line. Javalin 7.2.4 brings Jetty 12.1.14.
`checks/java.sh` resolves the runtime pins with the Maven plugins left out and fails on an affected Jetty or
Hazelcast. Moving a Hazelcast Community Edition cluster from 5.5 to the 5.7.0 pin requires a full restart,
with members and clients upgraded together (#9).

`checks/rust.sh` resolves the `lang.rust` pins as exact versions (#21) and builds them together with
`cargo check` (#22). Hyper 1.9.0 or later avoids pin-utils, and toml 0.8.23 builds against a fresh
toml_edit. The check denies every version of pin-utils and rustls-pemfile because both are unmaintained. It denies
jsonwebtoken below 10.3.0 (GHSA-h395-gr6q-cpjc) and builds it with the `aws_lc_rs` crypto backend (#9).
It also denies the archived serde_yaml and its unmaintained unsafe-libyaml dependency (#13), and
pbjson-types, prost-wkt-types and prost-wkt because they pull chrono. Only the direct chrono pin remains
for services that use rmcp. `security-exceptions.yaml` records that exception for RUSTSEC-2026-0543 (#35).

`tools.go` is Go 1.26, the highest `go` directive in the graph of the 23 `lang.go` pins (#7).
Three pins set transitive floors (#12). grpc v1.85.0 needs the go-jose/v4 floor at v4.1.6, gin v1.12.0
the quic-go floor at v0.59.1, and dsnet/compress v0.0.1 the xz floor at v0.5.17. A floor holds only while
the service keeps it in its graph. `go mod tidy` can drop an unused require. `checks/go.sh` verifies every
pin resolves as written, checks the Go directives and recorded advisory floors, and builds the pins together.
The tidied graph also includes rsc.io/pdf v0.1.1 through the x/arch specification tools (GO-2026-5781, no fix).

`build.lock` pins the image the gates (`gates.yaml`: the checks of `checks/`) run in, by digest, so the build pipeline
(tacplus-dev/build) builds this repository with no Docker (#24). Moving it is a change like any other: a new
`build_image:` digest, landed on the full gates.

The build pipeline is this repository's CI (#47, tacplus-dev/looper#18): each check of `checks/` is a set of
`gates.yaml`, run when its own files change, and `full` runs them all, on any change to `dependencies.yaml` or
`build.lock` and on every nightly build. The GitHub workflows that ran the four checks stay until a GitLab build of each
set is linked as their equivalent (Jody, 2026-12-10: parity before removal); `planning-files.yml` stays until the build
pipeline's security job runs `planning-files-check` (looper#18).
