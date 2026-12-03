# fleet-dev

The deployment repo of the dev fleet: the small cluster the new design is proven on, with
doppelganger as the first service built outside the platform tree.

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

`lang.rust` pins hyper 1.9.0 or later, past the unmaintained pin-utils (RUSTSEC-2026-0441): `checks/rust.sh`
resolves the `lang.rust` pins as exact versions and fails on any crate it denies (#21) or if they do not build
together (`cargo check`, #22: toml 0.8.23, as 0.8.22 does not build against a fresh toml_edit). It needs
`protoc` on PATH (or `PROTOC`), which prost-wkt-types runs in its build script (#23).

`lang.rust` pins jsonwebtoken 10.3.0 or later (GHSA-h395-gr6q-cpjc) and no rustls-pemfile, which is unmaintained
(RUSTSEC-2025-0134): PEM is parsed with rustls-pki-types' `PemObject` (`rustls::pki_types::pem`), as the
generated chassis does (tacplus-dev/tacplus#308). reqwest is 0.12.16 or later, whose rustls path no longer
brings rustls-pemfile. `checks/rust.sh` denies both below their fix (#9). jsonwebtoken 10 has no crypto backend
by default: a service that uses it enables one, `aws_lc_rs`, the provider rustls and the chassis already use
(`jsonwebtoken = { workspace = true, features = ["aws_lc_rs"] }`), and the check builds it so.

`lang.java` pins com.hazelcast:hazelcast 5.7.0 (GHSA-6v25-8wq6-xq4j, GHSA-w294-6q5q-53p8; #9), Apache-2.0 and
built for Java 17. Moving a running Community Edition cluster from 5.5 across minors is a full restart, not a
rolling upgrade (that is Enterprise only): members and clients move together.

`build.lock` pins the image the gates (`gates.yaml`: the four checks) run in, by digest, so the build pipeline
(tacplus-dev/build) builds this repository with no Docker (#24). Moving it is a change like any other: a new
`build_image:` digest, landed on the full gates.
