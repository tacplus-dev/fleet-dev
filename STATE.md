# State: fleet-dev

Overwritten to stay current (loopers and agents). Last updated: 2026-12-17 (tacplus-dev/operator#105): relocked with
tacplus 2.8.1 (launcher 0.1.1, build/proto/dependencies.yaml from the root pins).

- **Version / line:** no release (no vX.Y.Z tag); tacplus floor 2.8
- **Works:** `tacplus fleet build` (2.8.1) resolves the eleven services on their 0.1 lines and the launcher 0.1 (#1);
  the gates of `gates.yaml`, one set per check (node, plugins, shade, java, rust, go, testidp) and full, in the image
  `build.lock` pins, tacplus main's 20261207-5728ae2 (#42); the build pipeline runs each set (#47); the four check
  workflows and `planning-files.yml` stay until GitLab parity is linked (looper#18); the `lang.go`, `lang.java` and `lang.rust` pins past
  their advisories, each check red on the old pins (#7, #12, #11, #9, #13, #35), chrono accepted for rmcp alone in
  `security-exceptions.yaml` until 2027-03-10 (#35); the test IdP, `testidp/` (#3)
- **Released / deployed:** nothing from this repository; deploys stay with the hub
- **Known gaps:** the services' own `proto/dependencies.yaml` copies are behind (PROPOSALS.md); `images: source` (five
  services publish no release image); the rest of the test fleet (deploy tree, cluster job, suite, triggers, #3)
- **Blocked on:** nothing
