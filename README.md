![Tryit](https://mark.sylphx.com/api/v1/mark/hero.svg?type=grid&color=0%3A9a3412%2C50%3Af97316%2C100%3Afb923c&text=Tryit&desc=Short%20daily%20brain%20games)

# Tryit: nineteen daily puzzles, any three free every day. [tryit.fun](https://tryit.fun/?utm_source=github&utm_medium=readme)

[![website](https://mark.sylphx.com/badge/play-tryit.fun-f97316?style=flat-square&labelColor=1a1712)](https://tryit.fun/?utm_source=github&utm_medium=readme)
[![Tryit Plus](https://mark.sylphx.com/badge/Tryit%20Plus-%245%2Fmo-f97316?style=flat-square&labelColor=1a1712)](https://tryit.fun/pricing?utm_source=github&utm_medium=readme)
[![stars](https://mark.sylphx.com/github/stars/SylphxAI/tryit?style=flat-square&labelColor=1a1712&color=f97316)](https://github.com/SylphxAI/tryit/stargazers)
[![license](https://mark.sylphx.com/badge/license-MIT-f97316?style=flat-square&labelColor=1a1712)](LICENSE)

Short daily brain games for anyone with a few minutes: one shared puzzle for
everyone each day, and a result card you can share without spoiling the answer.
Any three games a day are free with no account. [Tryit Plus](https://tryit.fun/pricing?utm_source=github&utm_medium=readme)
opens all 19 daily games, the full archive, and ad-free play (Individual, Family
4 seats, and 3-Day Weekend Pass; [pricing and policy](docs/monetization.md)).

A public product overview and curated page links are available at
[`/llms.txt`](https://tryit.fun/llms.txt), with every game drawn from the game
registry and the public contact address. Homepage JSON-LD describes the web app
and its free daily offer and Plus subscriptions using the commercial catalogue;
the organization identifies the legal operator separately from the Tryit brand.
Browser coverage for discovery and statutory disclosures lives in
`apps/puzzled/e2e-tests/discovery.e2e.ts` and `llms.e2e.ts`.

- Goal, users and what we will not do: [docs/vision.md](docs/vision.md)
- Capabilities and their status: [docs/capabilities.md](docs/capabilities.md)
- [Metrics](docs/metrics.md), [game rules](docs/game-protocol.md), [growth](docs/growth.md), and [design](docs/design/README.md)

## How it is built

```text
browser -> /puzzled.v1.*, /healthz, /readyz -> api (Rust)
Compute -> /internal/compute/*              -> api (Rust)  scheduled jobs
ops     -> /observability/test              -> api (Rust)
        -> everything else (/api/health)    -> web (SolidStart)
```

- **api** ([crates/puzzled-server](crates/puzzled-server)): a
  [Connect](https://connectrpc.com) RPC server shell (HTTP router, protobuf
  codegen, process lifecycle, operator CLI, and external edge adapters for
  Platform Auth/JWKS, Apple/Play IAP, Web Push, and account erasure). It is the
  only service that decides game results and the only one that writes to the
  database.
- **capabilities** ([crates/puzzled-capabilities](crates/puzzled-capabilities)):
  PostgreSQL-backed application capabilities and Money integration (daily-puzzle
  pipeline, puzzle play, gamification, billing/entitlements, Money checkout,
  guest custody, funnel/metrics, stats, announcements, admin, and
  observability).
- **core** ([crates/puzzled-core](crates/puzzled-core)): the game rules,
  answer checking and scoring, with no I/O.
- **web** ([apps/puzzled](apps/puzzled)): the SolidStart site. It renders pages
  and calls the api through a generated Connect client.
- **db**: PostgreSQL. [Atlas SQL migrations](apps/puzzled/atlas/migrations) are the schema source of truth.

Server and browser errors go to Sylphx Observability through the Sylphx SDK,
with no third-party error service; see [docs/observability.md](docs/observability.md). Every
page is served with a strict Content Security Policy (fresh nonces for private
documents, exact script hashes for the anonymous shared home)
([docs/reference/csp.md](docs/reference/csp.md)). CI runs on our own runners.

Every game follows one protocol: a daily puzzle keyed to the date in Hong Kong
time, a run, a finish and a result card ([docs/game-protocol.md](docs/game-protocol.md)).

## Develop

Requires [Bun](https://bun.sh) and a Rust toolchain.

```bash
bun install
bun run lint
bun run typecheck
bun run test
cargo test -p puzzled-core -p puzzled-capabilities -p puzzled-server
```

A local full stack (api, web and a scratch Postgres) is described in
[docs/reference/local-stack.md](docs/reference/local-stack.md).

## Test and deploy

Pull requests go through the merge queue, which runs the [fast CI gate](.github/workflows/ci.yml).
The [full verification suite](.github/workflows/verify.yml) runs after merge. A
merged commit that passes is deployed by the platform from `sylphx.toml`, with
schema migrations applied by an Atlas job first. After a deploy, run
`bun run verify:live` to check production
([docs/reference/live-verification.md](docs/reference/live-verification.md)).
`bun run verify:locale` reads every public page in every locale and fails on a
raw message key or a wrong `<html lang>`
([docs/reference/locale-verification.md](docs/reference/locale-verification.md)).
The [public landing delivery contract](docs/reference/public-page-delivery.md)
records locale-cookie, private HTML and cold-start verification boundaries.

### Daily Web Push configuration

The existing manifest/icons and install prompt are reused; `/sw.js` adds
notification reception without caching puzzles or account data. Daily browser
reminders use the existing Compute job and the player's saved local time/time
zone (#299), but send RFC 8291 encrypted Web Push directly from the Rust api
rather than the legacy Events device adapter. Services confirms the platform
has no Web Push yet. `PushSender` separates delivery from the reminder job;
`DirectVapidSender` is its only implementation. A future platform Notify sender
can replace it without changing reminder targeting or the job. Events still
sends win-back email.

Ops must set these on the **api** service (not the web build):

- `VAPID_PUBLIC_KEY`: URL-safe unpadded base64 of the 65-byte uncompressed P-256
  public key. `GetWebPushConfig` exposes only this public value to the browser.
- `VAPID_PRIVATE_KEY`: matching URL-safe unpadded base64 32-byte private key.
  Store it as a secret; never commit it or print it in logs.
- `VAPID_SUBJECT`: operator contact URI (`mailto:` or `https:`), used as the
  VAPID JWT subject.

A signed-in player opts in from Settings > Notifications, chooses a reminder
time, and can disable notifications there. iOS requires home-screen installation
(iOS 16.4+). A denied permission is not retried automatically. Subscriptions use
the existing player-keyed table with UUIDv7 ids minted in code; no new migration
is needed. Account erasure removes them through the existing erasure inventory;
unsubscribe/sign-out revoke the browser endpoint, and 404/410 deliveries prune
expired endpoints. The reminder claim is once per player per local day: if any
browser receives it, the claim stays held even when another endpoint fails.
Only a retryable failure with no successful delivery releases the claim for the
next tick. The keys are set on the production api. On 2026-10-05 a real
browser (Firefox, Mozilla push service) on a test account received the 18:45
UTC reminder and opened it: the click closed the notification and opened
`https://tryit.fun/`. The test account was then deleted in Settings.
