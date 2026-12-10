# Proposals: fleet-dev

Written by loopers. Each proposal: what, why, links. Jody promotes accepted ones into ROADMAP.md (via an agent);
the looper then marks it `promoted` or `declined` here with the date.

## Open
- **<title>** (<date>, <issue/run link>): <what and why>
- **build.lock: the tacplus 2.8 line** (2026-12-01, #34): #34 moved `build_image:` to the 2.7 line
  (`build:2.7`/`2.7.2`, `20261201-b0bbae9`), as it asked. tacplus v2.8.0 was released the same day (12:41Z,
  `Latest`) and `build:2.8`/`2.8.0` are already published, so the pin is one line behind again; the relock moves
  only within a line. The next move is the same mechanical one, to the 2.8 line's newest build by digest, on the
  full gates.
  Filed as a bug, #42 (2026-12-02, nightly scan): `2.8` is `20261202-7b5a97d` (sha256:94122edc…) today, and
  tacplus-dev/tacplus#1205 reports release/2.7's build red at 1ce1c7b, tonight's 2.7 relock target. A move to the
  next line still needs an issue each time; a relock that follows the latest line, not the pinned one, would not.
- **CI: an advisory scan of the resolved dependency trees** (2026-10-28, #10): a workflow that resolves the
  `lang.*` pins in `dependencies.yaml` (for Java, a throwaway `pom.xml` and `mvn dependency:list`, plugins
  excluded) and queries OSV (`https://api.osv.dev/v1/querybatch`) for the resolved artifacts, transitive ones
  included. Each advisory so far (#6, #9, #10, #11, #12, #13) was found by hand. Guava in #10 was a transitive
  one, invisible to a scan of the pins alone. Advisories already tracked by an open issue would need an allow-list.
  OSV also covers what an ecosystem auditor misses: block-buffer GHSA-qwgh-2vcv-g2f7 (#14) is not in RustSec, so
  `cargo audit` passed while OSV flagged it (2026-10-29).
  Two more things it should cover (2026-11-02): the Maven plugins' own dependencies, not excluded, since
  maven-compiler-plugin 3.15.0 pulls a vulnerable plexus-utils (#16); and the `>=`/`^` floors resolved as exact
  versions, not just a fresh resolve, since starlette under the fastapi floor (#15) is invisible to a latest-version
  `pip-audit`/`npm audit`.
  And each plugin resolved on its own (`mvn dependency:resolve-plugins` in a pom that binds them), not all the pins
  as dependencies of one pom (2026-11-02, #16): Maven gives each plugin its own classpath, but one pom mediates them
  into a single tree, nearest wins. That hides the plexus-utils 3.5.1 of maven-shade-plugin 3.6.1 behind
  maven-compiler-plugin 3.16.0's 4.0.3, and it is vulnerable to the same GHSA-6fmv-xxpf-w3cw.
  `dependency:resolve-plugins` lists a plugin's own pom dependencies, not a service pom's override of them
  (docs/java-plugins.md, #17): the scan needs the allow-list for those, or reads the realm from `mvn -X`.
  For Rust, run osv-scanner and `cargo-deny check advisories` on the lockfile checks/rust.sh resolves (#21).
  The denylist caught rustls-pemfile through reqwest 0.12.15 even after the direct pin was removed (#9).
  A scan also finds advisories outside the denylist. Both scanners found three on serde_json 1.0.149,
  fixed in 1.0.157 (2026-12-10). The fixes for #9 and #13 need no exception. Apply the exception in
  `security-exceptions.yaml` to the chrono pin in `dependencies.yaml` for the rmcp path (#28, #35).
  For TypeScript, checks/node.sh already resolves both trees (latest and floors) into lockfiles. An
  `npm audit --package-lock-only` of each would have caught #26 the day it appeared (2026-11-12, nightly scan).
  @apollo/server 5.5.2, released the day before, caps @graphql-tools/utils at 12.0.1 (GHSA-c4qx-w738-7hr3,
  HIGH), and only the latest tree pulls it in. The build's security checks miss it, because the repository has
  no lockfile for them to read.
  For Go, query OSV's API over `go list -m all`, not `osv-scanner --lockfile go.mod` alone (2026-11-15, nightly scan,
  #12): on a module with `go.opentelemetry.io/otel/sdk` 1.46.0 in its go.mod, osv-scanner 2.7.0 reported nothing while
  `POST /v1/query` returned GHSA-q7gw-24fr-5p69 (fixed 1.47.0), which has no GO- id yet, so `govulncheck` misses it too.
  And a transitive floor pin only holds where the module is in the build graph: `go mod tidy` dropped a
  `github.com/ulikunitz/xz v0.5.17` require that nothing imported, and the graph fell back to v0.5.6.
  For Python, resolve the floors with pip (`pip install --dry-run --report`), not osv-scanner's transitive
  enricher on a requirements.txt (2026-11-28, nightly scan). On the `lang.python` floors as exact versions,
  osv-scanner 2.7.1's enricher picked anyio 4.9.0, certifi 2026.7.22 and idna 3.9.0 and reported their
  advisories (GHSA-82r6-8w77-94w6, CRITICAL; GHSA-6q48-6c7w-9gw2, CRITICAL; GHSA-65pc-fj4g-8rjx). A pip
  resolve of the same floors gets anyio 4.16.0, certifi 2026.11.20 and idna 3.20, all of them fixed.
  The enricher's resolve does not match what an install gets, so the scan would file false findings.
  For Java, `checks/java.sh` already resolves the runtime tree (#11, #9). An OSV querybatch over its
  `dependency:list` found no advisories in the 90 resolved artifacts (2026-12-10).
- **Javalin 7.3.0** (2026-12-10, #11): kernel and stratum build on the 7.2.4 pin. Move the pin with the
  services when they take 7.3.0, which resolves Jetty 12.1.15 and still supports Java 17.
- **tacplus: crate features in `dependencies.yaml`** (2026-12-10, #9): let `lang.rust` name the features
  a service needs with a pinned crate. jsonwebtoken 10 needs a crypto backend and has none by default.
  checks/rust.sh selects `aws_lc_rs`. A feature on the pin would let tacplus carry that choice into the
  generated manifests.
- **tacplus: plugin dependencies in `dependencies.yaml`** (2026-11-02, #17): `lang.java.dependencies` pins a
  Maven plugin's version but cannot say what it runs on, so the plexus-utils 3.6.1 override under
  maven-shade-plugin is a convention each Java service's pom keeps by hand (docs/java-plugins.md). A way to
  express it (a plugin's `dependencies:`, say) would let tacplus carry it. A tacplus proposal, as the hub
  said on #17, not a change here.
- **The default-lifecycle plugins bring affected plexus-utils too** (2026-11-02, #17): Maven 3.9.16's
  defaults, which `dependencies.yaml` does not pin, are resources 3.4.0 and jar 3.5.0 (plexus-utils 4.0.2),
  install/deploy 3.1.4 (4.0.1) and site 3.12.1 (3.4.2), all under GHSA-6fmv-xxpf-w3cw. They come from the
  Maven that runs the build unless a pom pins them. Pin releases on 4.0.3 here (and in the service poms) or
  override them as #17 does shade; checks/plugins.sh's realm check (#18) could cover them.
  Filed as a bug, #27 (2026-11-17, nightly scan): clean, resources, jar, install and deploy, with the fix tested.
  Fixed here by #27: dependencies.yaml pins clean 3.5.0, resources 3.5.0, jar 3.5.1, install/deploy 3.2.0,
  docs/java-plugins.md gives clean and resources their overrides, and both checks read every plugin realm.
  Left: a `bug` on each service pom (kernel pins jar 3.5.0 and resources 3.4.0, and not clean, install or
  deploy; stratum and eventbus to check) and on tacplus if it generates those blocks.
- **The service poms still pin maven-compiler-plugin 3.15.0** (2026-11-02, #17): #16 moved the pin here to
  3.16.0 past GHSA-6fmv-xxpf-w3cw, but the root poms of kernel, stratum and eventbus still set
  `maven-compiler-plugin.version` to 3.15.0, on the affected plexus-utils. The shade overrides (kernel#33,
  stratum#25, eventbus#18) did not touch it, and no issue tracks it: each service needs a `bug` issue to bump it.
- **Drop the shade override when shade is fixed** (2026-11-02, #17): maven-shade-plugin 3.6.2 still asks for
  plexus-utils 3.6.0. Once a release asks for 3.6.1 or later, pin it and remove the override from
  docs/java-plugins.md, checks/shade and the service poms.
- **Drop the antrun override when antrun is fixed** (2026-11-03, #18): maven-antrun-plugin 3.2.0, the newest
  release, still asks for plexus-utils 4.0.2. Once a release asks for 4.0.3 or later, pin it and remove the
  override from docs/java-plugins.md, checks/plugins and the service poms.
- **Drop the plexus-archiver override when jar and plugin-plugin are fixed** (2026-11-03, kernel#37):
  maven-jar-plugin 3.5.0 and maven-plugin-plugin 3.15.1 load aircompressor 0.27 through plexus-archiver 4.10.x
  (GHSA-vx9q-rhv9-3jvg), and only their 4.0.0 betas move past it. Once a release of each asks for plexus-archiver
  4.15.0 or later, pin it and remove the override from docs/java-plugins.md and the service poms. checks/plugins.sh
  could run a jar goal and fail on any aircompressor below 2.0.3 in its realm.
  maven-jar-plugin 3.5.1 (2026-07-19) is past it: plexus-archiver 4.12.0, plexus-utils 4.0.3, no aircompressor, so
  jar needs neither override at 3.5.1 (#27, 2026-11-17). maven-plugin-plugin still does.
- **Release-line pins need the 2.6 floor, not 2.4** (2026-10-29, #2): settled by Jody on #1 (2026-11-07): #1
  pins every service by release line (`version: "0.1"`) and absorbs #2. #1 (2026-12-02) moved the floor to 2.8
  (blobstore's v0.1.15 declares it) and relocked with `images: source`.
- **Drop `images: source` once the release images are published** (2026-12-02, #1): stratum, oauth, blobstore,
  messaging and mailbox publish no `ghcr.io/tacplus-dev/<repo>` image yet (stratum#3, oauth#5, blobstore#2,
  messaging#2, mailbox#2), and opa and eventbus publish only their newer lines (0.3, 0.2), not 0.1. So #1 locked
  the fleet by release tag, the tacplus bridge seatrials uses (roadmap decisions/ci-on-gitlab-2026-10-27.md,
  2026-11-22 addendum). Once each line the fleet runs has its image, public or readable by the tacplus-reader App,
  delete the line and relock, so `fleet.lock` records every image by digest.
- **Every service but blobstore, messaging and mailbox has a newer release line** (2026-12-02, #1):
  `tacplus fleet build --check` lists kernel 0.2, opa 0.3, gateway 0.3, stratum 0.2, eventbus 0.2, oauth 0.2,
  llmproxy 0.2 and doppelganger 0.2. A new minor is a `fleet.yaml` change; Jody set "0.1" on #1, so moving the
  lines (and to which) is a decision of its own.
- **The deploy tree is not in this repo** (2026-10-29, #2): #1 and #2 cite `images/build.sh`, `images/pins.yaml`
  and `deploy/build-operator.sh`, but main has none of them and no deploy docs. Image pull secrets for the private
  release images (#2's note: in every namespace running them, including the tenant namespaces nsproxy creates)
  need a home there. Either bring the tree here (with #3's ephemeral cluster) or say where it lives.
- **The generated TypeScript packages still declare Node 18** (2026-11-04, #20): tacplus's chassis templates
  hardcode `engines.node: '>=18.0.0'` and do not read `tools.node`, so gateway's webapp, generated from the fleet
  tree on Node 24, has seven packages claiming Node 18. A tacplus bug, filed as tacplus-dev/tacplus#318.
- **The fleet has no Node image, and its TypeScript packages declare no engines** (2026-11-04, #20): gateway's
  webapp and webapp-login are its only TypeScript, built on the host's Node (`just webapp`, no `FROM node` in any
  service, no `engines`, no `.nvmrc`), and its image only serves the built files. So nothing pins the Node the
  fleet builds on. gateway could declare `engines.node` (the `tools.node` here) in both package.json files and set
  `engine-strict` in an `.npmrc`, and the build image could carry a Node in the range.
- **Each service's `proto/dependencies.yaml` still says `node: '>=18.0.0'`** (2026-11-04, #20): the copies in
  the service repos (kernel, gateway, oauth and the other ten) are not this file, and #20 moved only this one. If
  they are meant to follow it, they need the same raise (or to be synced from here).
- **Run checks/node.sh on a schedule** (2026-11-04, #20): an end-of-life date passes with no push (24's is
  2028-04-30, 26's later), and a new release in a `^` range can raise an `engines.node` floor. A weekly run would
  catch both before a build does.
- **The default clean and site plugins run on vulnerable commons-io too** (2026-11-05, nightly scan, #18): the
  default-lifecycle entry above lists plexus-utils only. Maven 3.9.16's default maven-clean-plugin 3.2.0 runs on
  commons-io 2.6 (GHSA-78wr-2p64-hpwj, the advisory #18 moved build-helper off), through maven-shared-utils 3.3.4,
  and every `mvn clean` loads it, checks/shade.sh's and checks/plugins.sh's included
  (`mvn -X -f checks/plugins/pom.xml clean`: `Populating class realm plugin>...:maven-clean-plugin:3.2.0`,
  `Included: commons-io:commons-io:jar:2.6`). clean 3.5.0, the newest release, drops commons-io but asks for
  plexus-utils 4.0.2 (GHSA-6fmv-xxpf-w3cw), so it needs the 4.0.3 override that antrun has. The default site
  plugin 3.12.1 brings far more under `mvn site` (Jetty 9.4.46, jsoup 1.10.2, velocity 1.7, commons-compress 1.20,
  dom4j 1.1, commons-beanutils 1.7.0, guava 16.0.1, per `mvn dependency:resolve-plugins` and OSV; and, per the
  2026-11-16 nightly scan, commons-lang 2.4 and commons-lang3 3.8.1 (GHSA-j288-q9x7-2f5v), maven-core 3.2.5
  (GHSA-2f88-5hg8-9x2x), snappy 0.4 (GHSA-8wh2-6qhj-h7j9), plexus-archiver 4.2.7 (GHSA-wh3p-fphp-9h2m) and
  plexus-utils 3.4.2 (GHSA-6fmv-xxpf-w3cw)). Pin clean
  (and site, if the services run it) with overrides here and in the service poms, and have checks/plugins.sh's
  realm check cover clean.
  Clean is in #27 (2026-11-17); site stays here, as no gate or service build seen runs `mvn site`.
- **Run the checks in one toolchain image, locally and in CI** (2026-11-06, nightly scan, #23): #22's
  `cargo check` passed when the land verified it, on a machine that had `protoc`. It failed in GitHub Actions,
  where `ubuntu-latest` has none. The checks rely on whatever tools the host has: cargo, protoc, Maven, a JDK,
  Node. A pinned image with those tools (or a `checks/Dockerfile`), used by every `*-check.yml` and by the land's
  gate run, would make the two runs match. Then a gate cannot pass locally and fail on main.
- **Move build.lock to its line's latest patch on a schedule** (2026-11-08, nightly scan, #24): `build.lock` pins
  `tacplus/build:2.6.1` by digest (sha256:91f42995…, the 2.6.1 tag's), and the 2.6 line was at v2.6.4 by 2026-11-08
  (2.6.2, 2.6.3 and 2.6.4 all released that day; ghcr's `2.6` tag is now sha256:3c5d7fe2…). It is on the latest
  MAJOR.MINOR, so the pin rule holds, but nothing moves the digest: the gates keep running on whatever tools 2.6.1
  shipped while the line's patches fix the image. The repository loopers run the compiler image of the declared
  line at its latest patch (Jody, 2026-10-26, on #1). A scheduled job (or the manager) could relock `build_image:`
  to the line's newest patch digest and land it on the full gates, as the README says a move must.
  It now costs: on 2026-11-21 (nightly scan) the 2.6.1 image had 86 HIGH/CRITICAL CVEs that v2.6.13's image fixes
  (libopenexr, linux-libc-dev, libpq, zlib, ASP.NET, gh's x/net), filed by hand as #29, plus buildx's containerd
  (#30, waiting on tacplus-dev/tacplus#933). The build pipeline's security report said 0 findings, because its trivy
  does not scan `build_image`. The scan of `build.lock`'s image by digest is looper-scan's half of the accepted
  suggestion behind tacplus-dev/tacplus#930, not a change here. With the relock scheduled, a fixed line patch
  would reach this repository without a nightly scan having to find it.
- **Keep the workflows' action SHA pins moving** (2026-11-11, nightly scan, #25): #25 pins actions/checkout,
  setup-node and setup-java to commit SHAs (semgrep `github-actions-mutable-action-tag`). Pinned, they no longer
  pick up their own fixes. Dependabot's `github-actions` ecosystem (a `.github/dependabot.yml`), or a platform
  equivalent run by the manager, would propose each new release's SHA, landed on the full gates like any change.
  llmproxy's looper proposed the same on tacplus-dev/llmproxy#56, so it may be better decided once for every
  tacplus-dev repository. The PRs would touch `.github/workflows/`, so they need `workflows` permission
  (tacplus-dev/looper#115).
  #47 (2026-12-10) made the four checks gates.yaml sets; their workflows (the ones with action pins) go once a
  GitLab build of each set is linked (Jody: parity before removal); `planning-files.yml` pins no action.
- **Audit the lang.typescript trees in checks/node.sh** (2026-11-12, #26): with no lockfile here, the build's
  security checks did not see that `@apollo/server` 5.5.2 pulled in `@graphql-tools/utils` 12.0.1
  (GHSA-c4qx-w738-7hr3, HIGH). checks/node.sh already resolves both trees (latest and floors); an
  `npm audit --package-lock-only --audit-level=high` on each would catch the next one. It would also fail every
  land on a new advisory that has nothing to do with the change, so the gate policy is a decision, not a fix.
- **Move `@apollo/server` back to a `^` range** (2026-11-12, #26): it is pinned at 5.5.1 because 5.5.2 caps
  `@graphql-tools/utils` below 12.0.2. Watch apollographql/apollo-server for a release that lifts the cap
  (after #8232), and go back to `^` with that release as the floor.
- **Relock `build/proto/dependencies.yaml`** (2026-12-10, #7, #12). The copy from the fleet build (#1)
  still has Go 1.23, x/crypto v0.47.0 and Python >=3.8. Run `tacplus fleet build` to carry the Go pins
  and the Python floor (#15) into the merged tree.
- **Sync the Go pins in the services' `proto/dependencies.yaml` copies** (2026-12-10, #7, #12). Kernel,
  opa, gateway, stratum, eventbus, oauth, blobstore, messaging and mailbox still have Go 1.23 and
  grpc v1.78.0. Doppelganger has Go 1.25 and the same grpc pin. Update the copies that follow this fleet.
- **Floor the next Go advisory in `checks/go.sh`** (2026-12-10, #12). Query OSV over the selected modules,
  including GHSA entries without a Go advisory ID. Add the affected module and its fixed version to the
  check. Retire a transitive floor pin once its parent requires a fixed version and the graph stays clean.

- **Drop the chrono pin and its exception when rmcp lets chrono go** (2026-12-10, #35): oauth and mailbox
  resolve rmcp 3.9.0 and messaging resolves 3.4.1. Both releases require chrono. Drop the pin and the
  entry in `security-exceptions.yaml` when the services can use rmcp without chrono or stop using rmcp.
  Review the service lockfiles before the exception expires on 2027-03-10.
- **Refresh messaging's generated protobuf crates** (2026-12-10, #35): oauth and mailbox have dropped
  prost-wkt-types. Messaging's `Cargo.lock` still resolves it through messaging-model-types and service_im.
  Move messaging past tacplus 2.6.1 and relock it to drop those paths to chrono.
- **The test fleet's next parts** (2026-12-02, #3): #3's first change is the test IdP (`testidp/`) and the design,
  docs/test-fleet.md. Its next runs bring the deploy tree (the operator built against `build/proto`, its render with
  deploymentproxy and the tenants), the cluster job (kind on the autoscaled runner), the suite, and the triggers.
  Also `fleet.yaml`'s missing services: tenantecho (the service-to-service case), coop and pigeon, and redo.
  #3 lists letsencrypt "in a test mode", but Jody took it out of the fleet on #1 (2026-11-07): certificates come
  from the pipeline, and here from the run's CA.
- **seatrials' test IdP could be this one** (2026-12-02, #3): tacplus-dev/fleet-seatrials `test-idp/` is Keycloak,
  and its Test Apple uses a static secret, because Keycloak does not take Apple's ES256 client-secret JWT. Its JWKS
  always names `alg`, and it has one issuer per realm. So seatrials cannot test oauth's Apple path, its JWKS
  without `alg`, or its `issuer_template` against the test IdP. `testidp/` produces all three. seatrials would
  still need TLS in front of it (its haproxy) and the removed-user case (`gone@personal.test`), which `testidp/`
  does not have yet. That is a seatrials feature, for its looper to propose.
- **The test IdP's own image, published** (2026-12-02, #3): the planned cluster job builds `testidp/Dockerfile` for each
  run. If seatrials or fleetbox take it up, a release workflow publishing it to ghcr, public, by tag, would save
  each of them the build.

## Promoted / declined
