# State: fleet-dev

Overwritten to stay current (loopers and agents). Last updated: 2026-12-03 by looper (#7).

- **Version / line:** no release (no vX.Y.Z tag); tacplus floor 2.8
- **Works:** `tacplus fleet build` (2.8.0) resolves the eleven services on their 0.1 lines (kernel, opa, gateway,
  stratum, eventbus, oauth, blobstore, messaging, mailbox, llmproxy, doppelganger) and the launcher 0.1, and writes
  `fleet.lock` and `build/proto` (#1); the gates of `gates.yaml` (node, plugins, shade, rust, go) in the image
  `build.lock` pins; `tools.go` 1.26, and the `lang.go` pins have no OSV advisory (`checks/go.sh`, #7)
- **Released / deployed:** nothing from this repository; deploys stay with the hub
- **Known gaps:** `images: source`: five services publish no release image yet, so `fleet.lock` records no image
  digests (PROPOSALS.md); every service but blobstore, messaging and mailbox has a newer line than 0.1; the deploy
  tree (operator build, image pins) is not here (#3); `build/proto/dependencies.yaml` predates #15 and #7 (a relock);
  the modules the `lang.go` pins pull in have advisories (#12)
- **Blocked on:** nothing
