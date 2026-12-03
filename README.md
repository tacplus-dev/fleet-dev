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

`tools.go` is Go 1.26, at least the `go` directive of every module the `lang.go` pins resolve (#7). Besides
the direct pins, `lang.go` pins three transitive modules as floors past their advisories (#12): go-jose/v4
4.1.6 (grpc), quic-go 0.59.1 (gin 1.12.0 asks for 0.59.0) and xz 0.5.17 (dsnet/compress 0.0.1, its newest
release). opa 1.23.0 brings otel 1.47.0 and klauspost/compress 1.20.4, and no containerd. A floor holds only
in a module that has it in its build graph: `go mod tidy` drops the require of one nothing imports.
`checks/go.sh` resolves the `lang.go` pins as exact requires on `tools.go` and fails if a module needs a newer
Go, if the graph has one of the modules it floors below its fix, or if the pins do not build together.

`build.lock` pins the image the gates (`gates.yaml`: the five checks) run in, by digest, so the build pipeline
(tacplus-dev/build) builds this repository with no Docker (#24). Moving it is a change like any other: a new
`build_image:` digest, landed on the full gates.
