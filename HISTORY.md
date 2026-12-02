# History: fleet-dev

Append-only: add entries at the end, never edit or remove one (CI enforces it). One line each:
`- <YYYY-MM-DD> <who: looper|agent|jody> <kind: issue|decision|release|deploy> <one line> (<links>)`

- 2026-10-28 looper issue dependencies.yaml: Guava 33.5.0-android (via grpc-java) has GHSA-xxph-c9ww-hj94; pin 33.7.2 (#10, 951518f)
- 2026-11-02 looper issue dependencies.yaml: maven-compiler-plugin 3.15.0 pulls plexus-utils 4.0.2 (GHSA-6fmv-xxpf-w3cw, HIGH); pin 3.16.0 (#16, e57013e)
- 2026-11-02 looper issue dependencies.yaml: maven-shade-plugin 3.6.1 pulls plexus-utils 3.5.1 (GHSA-6fmv-xxpf-w3cw, HIGH); no fixed shade release (#17, 162ec36)
- 2026-11-03 looper issue dependencies.yaml: exec-maven-plugin 3.5.0, maven-antrun-plugin 3.1.0 and build-helper-maven-plugin 3.6.0 run on vulnerable plexus-utils (GHSA-6fmv-xxpf-w3cw) and commons-io; bump exec/build-helper, override antrun (#18, 8c2f6ec)
- 2026-11-04 looper issue dependencies.yaml: tools.node '>=18.0.0' allows end-of-life Node 18 and 20, and the TypeScript pins need Node >=22.15.0 (#20, 36b1149)
- 2026-11-05 looper issue dependencies.yaml: hyper 1.8.1 pulls unmaintained pin-utils (RUSTSEC-2026-0441); pin hyper 1.12.0 (#21, bf9c7c2)
- 2026-11-06 looper issue dependencies.yaml: toml 0.8.22 does not compile on a fresh resolve (toml_edit 0.22.27); pin toml 0.8.23 (#22, 2ef69c1)
- 2026-11-08 looper issue Pin the build: a committed build.lock naming this repository's build image by digest (#24)
- 2026-11-12 looper issue dependencies.yaml: @apollo/server ^5.5.1 now resolves 5.5.2, which caps @graphql-tools/utils at 12.0.1 (GHSA-c4qx-w738-7hr3, HIGH); pin 5.5.1 (#26, 02f902d; gates: full)
- 2026-11-15 looper issue rust-check fails on main: the CI runner has no protoc, which prost-wkt-types 0.7.1 needs to build (since #22) (#23)
- 2026-11-15 looper issue Security checks: 7 new non-blocking findings (semgrep github-actions-mutable-action-tag in node-check, plugins-check, rust-check, shade-check .yml) (#25)
- 2026-11-17 looper issue dependencies.yaml: Maven's default-lifecycle plugins are unpinned, and clean 3.2.0, resources 3.4.0, jar 3.5.0, install/deploy 3.1.4 run on vulnerable plexus-utils, commons-io, aircompressor; pin clean 3.5.0, resources 3.5.0, jar 3.5.1, install/deploy 3.2.0 (#27)
- 2026-11-21 looper issue build.lock pins tacplus build 2.6.1, whose image has 86 fixed HIGH/CRITICAL CVEs (libopenexr, linux-libc-dev, libpq, zlib, ASP.NET, gh x/net); relock to v2.6.13 (#29)
- 2026-11-23 looper issue Pinned images behind their lines: relock (build.lock: ghcr.io/tacplus-dev/tacplus/build:2.6.13 → ghcr.io/tacplus-dev/tacplus/build:2.6.14) (#31)
- 2026-11-25 looper issue Pinned images behind their lines: relock (build.lock: ghcr.io/tacplus-dev/tacplus/build:2.6.14 → ghcr.io/tacplus-dev/tacplus/build:20261123-57a6521) (#32)
- 2026-11-27 looper issue Pinned images behind their lines: relock (build.lock: ghcr.io/tacplus-dev/tacplus/build:20261123-57a6521 → ghcr.io/tacplus-dev/tacplus/build:20261126-57a6521) (#33)
- 2026-11-28 looper issue Pinned images behind their lines: relock (build.lock: ghcr.io/tacplus-dev/tacplus/build:20261126-57a6521 → ghcr.io/tacplus-dev/tacplus/build:20261128-7319ce5) (#36)
- 2026-11-29 looper issue Pinned images behind their lines: relock (build.lock: ghcr.io/tacplus-dev/tacplus/build:20261128-7319ce5 → ghcr.io/tacplus-dev/tacplus/build:20261128-336b3fa) (#37)
- 2026-11-29 looper issue Build image: docker-buildx in every tacplus build 2.6 image vendors containerd v2.4.1 (CVE-2026-95839, HIGH); relock once tacplus 2.6 ships buildx 0.39.1 (#30)
- 2026-11-30 looper issue Pinned images behind their lines: relock (build.lock: ghcr.io/tacplus-dev/tacplus/build:20261128-336b3fa → ghcr.io/tacplus-dev/tacplus/build:20261129-d295f75) (#38)
- 2026-12-01 looper issue build.lock follows the tacplus 2.6 line; 2.7 is released (v2.7.0), and its build image waits on v2.7.1 (#34)
- 2026-12-01 looper issue Pinned images behind their lines: relock (build.lock: ghcr.io/tacplus-dev/tacplus/build:20261129-d295f75 → ghcr.io/tacplus-dev/tacplus/build:20261130-d295f75) (#39)
