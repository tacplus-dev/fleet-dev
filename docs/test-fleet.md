# The test fleet

fleet-dev is becoming the test fleet of tacplus-dev (#3). The end-to-end suite will run against every service
in a throwaway Kubernetes cluster made for each run. It needs no SeaBeam, no long-lived cluster, no public
DNS, no Let's Encrypt, and no outside identity provider. tacplus-dev must work by itself (Jody, 2026-10-27).
Every run is its own cluster, so runs go in parallel, and a fix is proven without a seatrials deploy
(the hub, 2026-12-01).

This page is the design, with each part's state. It grows as the parts land.

## The parts

| Part | Where | State |
| --- | --- | --- |
| The test IdP | [`testidp/`](../testidp/README.md) | **Done.** Our own OIDC provider, with Google, Microsoft (no JWKS `alg`, an issuer per directory) and Apple (ES256 client-secret JWT, `form_post`) realms, and the suite's users. Tested by `checks/testidp.sh`. |
| The fleet | `fleet.yaml`, `fleet.lock`, `build/proto` | Ten services on the 0.1 release line, with a tacplus 2.8 floor (#1); blobstore is not in 3.0 (tacplus-dev/operator#105). Still to add: tenantecho, coop and pigeon, redo, and people once it ships. The tenants `alpha` and `beta`, and the reserved `people` (00000001) and `restore` (00000002), go in the deploy tree. |
| The deploy tree | `deploy/` (to come) | The operator built from the library against `build/proto`, and its render of the fleet with deploymentproxy (formerly nsproxy). It follows seatrials' `deploy/` (tacplus-dev/fleet-seatrials), less what a throwaway cluster does not need: Secret Manager, WIF, Cloud Build, and the Google client. |
| The cluster job | `ci/` (to come) | Makes a cluster, builds and loads the images, deploys, runs the suite, deletes the cluster. |
| The suite | `e2e/` (to come) | The cases below, each a named test with a pass or a fail, reported as JUnit. |
| When it runs | the job's triggers (to come) | Each release of a service, nightly and on demand. A failure files an issue on the repository whose release broke it. |

## A run

1. **The cluster.** The job runs on the autoscaled runner (tacplus-dev's GitLab runners, arm64, which the fleet
   runs on) and makes a kind cluster on its VM, named for the run. Nothing outlives the job. The last step
   deletes the cluster, whatever happened before.
2. **The images.** Each service is built from the commit `fleet.lock` records (`images: source`, as seatrials
   builds them, until every line publishes its image), together with the test IdP's image. They are loaded
   into the cluster with `kind load` and never pushed to a registry.
3. **The secrets.** They are made for the run and go with it: the fleet's CA and PKI, the root credential, the
   test IdP's RSA key (`openssl genpkey`), and its `config.json` and `clients.json` (`testidp init`). Nothing
   is read from a secret store, and nothing is committed. There are no certificates from Let's Encrypt.
   letsencrypt left the fleet (Jody on #1, 2026-11-07: certificates come from the pipeline), and here the
   run's CA issues them.
4. **The deploy.** deploymentproxy, then the operator in the fleet's namespace with the render. The render
   names the test IdP's realms as oauth's providers (from `clients.json`), with the claim matchers that route
   alpha.test to `alpha` and beta.test to `beta`. The tenants are made as seatrials' client steps make them.
5. **The suite**, and then the cluster's logs and the JUnit report kept as the job's artifacts.

## The suite

These are the cases seatrials proved by hand on 2026-10-26 and 2026-10-27, each signed in through the test IdP
as a user of [`testidp/realms.json`](../testidp/realms.json):

| Case | How |
| --- | --- |
| Sign-in for each provider shape | `ada` at google, `bo` at microsoft (its JWKS has no `alg`), `cy` at apple (the ES256 client secret and `form_post`) |
| Routing by claim | `ada@alpha.test` to `alpha` (google's `hd`), `bo@beta.test` to `beta` (microsoft's `email_domain`) |
| A personal sign-in routed to no tenant | `una` (email not verified), `max` (a personal Microsoft account), `rae` (an Apple relay email) |
| A second sign-in, and merging people | `ada` at google, then `ada` at microsoft: one person |
| Signing out of one provider | `ada` signs out of microsoft and keeps google |
| Switching tenants | a person in `alpha` and `beta` switches between them |
| A service-to-service call in each tenant | tenantecho in `alpha` and in `beta`, each reached as that tenant's |
| The `restore` tenant | reached from the tenants, and from nothing else |
| Step-up | a fresh sign-in (`auth_time`) where a call asks for one |

## Why our own IdP

See [`testidp/README.md`](../testidp/README.md#why-our-own-and-not-keycloak). In short, Keycloak cannot serve
Microsoft's JWKS without `alg`, or its issuer per directory, or take Apple's client-secret JWT. Those are the
shapes oauth has code for, and a test IdP that cannot produce them leaves that code untested.
