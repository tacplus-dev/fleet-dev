# testidp: the test fleet's OIDC provider

The OpenID Connect provider the test fleet signs in through (#3). It runs inside each run's throwaway cluster,
so sign-in, claim matchers, tenant routing, merging people and step-up are tested with no Google, Microsoft or
Apple, and with no outside identity provider. Its realms sign people in the way those three do: the same claim
shapes, the same JWKS quirks, the same client authentication. It is a test fixture and nothing more. tacplus is
not an identity provider (tacplus-dev/roadmap ROADMAP.md, Not doing), and this provider holds no password and no
real account, and never runs outside a test.

## Why our own, and not Keycloak

The issue asks for one we own where we can. seatrials' test IdP (tacplus-dev/fleet-seatrials `test-idp/`) and
fleetbox's (`init --keycloak`, roadmap decisions/fleetbox-2026-11-22.md) are Keycloak. For this suite, a small
provider of our own is the better fit:

- **The shapes the suite must prove are ones Keycloak cannot produce.** Microsoft's JWKS keys name no `alg`, so
  oauth takes it from discovery (`accepted_algs` in tacplus-dev/oauth `src/auth.rs`). Keycloak always writes
  `alg`. Microsoft's `iss` names the user's directory (`.../{tid}/v2.0`), which oauth checks with
  `issuer_template`. Keycloak has one issuer per realm. Apple's client secret is an ES256 JWT the client signs
  with its .p8 key (oauth's `apple.rs`). Keycloak takes `client_secret_jwt` and `private_key_jwt`, not that,
  so seatrials' Test Apple uses a static secret, and oauth's Apple path is never exercised.
- **Nothing outside to pull or pin.** It has seven runtime dependencies, six of them at
  `dependencies.yaml`'s pins (ring is the seventh). It builds in the image `build.lock` pins and runs on the base
  oauth's image runs on. Keycloak is a JVM image of its own to pin by digest, scan and move.
- **It starts in milliseconds and holds nothing.** Codes live in memory. The config and the signing key are
  made fresh for each run.

What it leaves out: users removed at runtime and admin APIs, refresh tokens, userinfo, consent and real
logins. The suite signs in as a named user (`login_hint`). A case that needs more adds it here, with its test.

## What it serves

Each realm is a provider of its own, at `<base_url>/<realm>`:

| Path | What |
| --- | --- |
| `/<realm>/.well-known/openid-configuration` | Discovery: issuer, endpoints, `id_token_signing_alg_values_supported: ["RS256"]`, S256 only |
| `/<realm>/jwks` | The RSA signing key (`kty`, `use`, `kid`, `n`, `e`, and `alg` unless the realm sets `jwks_alg: false`) |
| `/<realm>/authorize` | The code flow. With `login_hint`, it signs that user in and redirects back (302, or a self-submitting form for `response_mode=form_post`). Without it, a page links each of the realm's users. An unknown user is `access_denied`. An unknown client or an unregistered `redirect_uri` is a 400 that never redirects. PKCE is S256 only. |
| `/<realm>/token` | `authorization_code` only. The client authenticates in the body or with HTTP Basic, or, for an Apple client, with the ES256 client-secret JWT (`iss` the team, `sub` the client, `aud` `https://appleid.apple.com`, not expired, signed with the key the realm holds). A code is good once, for two minutes, for its realm, client and `redirect_uri`, and with its PKCE verifier. |
| `/healthz` | `ok` |

The ID token is RS256 with `kid` and `typ: JWT`. It carries the user's claims as configured, and then the
provider's own, which always win: `iss`, `aud` and `azp` (the client), `iat`, `exp` (an hour), `auth_time` and
`nonce`.

## The realms and users (realms.json)

[`realms.json`](realms.json) is the fixture: the realms, their clients (with no secret) and their users, with the
same users and domains as seatrials' test IdP, so the two fleets test the same cases.

| Realm | Shape | Users |
| --- | --- | --- |
| `google` | `alg` in the JWKS; `hd` for Workspace accounts; `email_verified` a boolean | `ada@alpha.test` (alpha.test's Workspace), `una@personal.test` (email not verified), `gone@personal.test` |
| `microsoft` | No `alg` in the JWKS; `iss` per directory, `<base>/microsoft/<tid>/v2.0`; `tid`, `oid`, pairwise `sub`, `xms_edov`, no `email_verified` | `ada@alpha.test` (the same person as at google: merging), `bo@beta.test` (beta.test's directory: routing to beta), `nomail@beta.test` (no email), `max@personal.test` (a personal account: the consumers `tid`) |
| `apple` | ES256 client-secret JWT; `form_post`; `is_private_email`, `real_user_status`; no name | `cy@personal.test` (their own email), `rae@personal.test` (a relay email) |

## A run's config

```sh
run_dir=$(mktemp -d)
openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:2048 -out "$run_dir/key.pem"
testidp init --realms realms.json --base-url http://127.0.0.1:8080 \
  --redirect-uri "https://fleet.test/oauth/callback" --out "$run_dir"
testidp --config "$run_dir/config.json" --key "$run_dir/key.pem"
```

The default listener is `127.0.0.1:8080`. Anyone who can reach it can sign in as any fixture user.
In the throwaway cluster, set `--base-url` to the internal Service URL at init and pass
`--listen 0.0.0.0:8080 --allow-non-loopback` to the server. Keep that Service cluster-internal.

`init` writes two files, mode 0600, and never over an existing one:

- `config.json`: the provider's. Every client gets a fresh 32-byte secret, or, for an Apple client, a fresh
  P-256 key whose public half (`x`, `y`) the realm holds. Every client may redirect to `--redirect-uri`.
- `clients.json`: oauth's side, a realm each: `issuer` (where discovery is), `issuer_template` for `microsoft`,
  `client_id`, and `client_secret`, or `apple` with `team_id`, `key_id` and the client's .p8 key (`p8_pem`).

Neither file, nor the key, is ever committed: they are made for one run and go with its cluster.

## Building and testing

`checks/testidp.sh` runs `cargo test --locked` in the full gate. The tests cover the listener, discovery,
the JWKS, the code flow with each client authentication, the ID token's signature and claims, and `init`.
They make their RSA key with `openssl`. The cluster job will build the image from [`Dockerfile`](Dockerfile)
for each run.
