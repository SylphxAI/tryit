# ADR-170 — Clean-break north star: sole Connect, sole Rust executor, content tool

- **Status:** Accepted
- **Date:** 2026-08-09
- **Supersedes:** ADR-169 transitional residual sections (job I/O authority,
  dual REST surface, "sole Connect" partial claims)
- **Relates to:** ADR-168 (transport north star), ADR-169 (capability shape)

## Product North Star (related)

Engineering stack decisions in this ADR serve the product North Star package:

- [docs/north-star/README.md](../north-star/README.md) — daily puzzle completers, free daily ritual floor, module protocol.
- Player product floors outrank clean-break convenience: [DELIVERY-AUTHORITY.md](../north-star/DELIVERY-AUTHORITY.md).

This ADR does **not** redefine the product NSM; it defines the sole play and transport authority required for honest finishes and entitlements.

## Context

The strangler cutover left dual authorities: a hand-rolled REST `/api/v1`
surface on the Rust server plus a Hono REST client layer in the web app, a web
residual job executor, orphaned generated-code trees, an unwired Connect
transport, and client-trusted play results (solutions leaked, submissions
accepted unvalidated, completion flags client-supplied). This ADR records the
clean-break end state that replaces all of it.

## Decision

### 1. Transport: sole Connect

- The only app↔api protocol is Connect RPC (`proto/puzzled/v1`).
- The REST `/api/v1` surface and the Hono client layer are deleted.
- Browser identity: the Platform session cookie (`__sylphx_<env>_session`,
  HttpOnly 5-minute JWT) is verified by the api service; Bearer tokens remain
  for service callers. `x-user-id`-style client identity is never trusted.
- Transport resolution: production browser = same-origin (edge-routed
  path_prefixes); server = `API_INTERNAL_URL`; explicit
  no public override; dev = `127.0.0.1:3001`.

### 2. Play: server-authoritative

- Solutions never leave the server (`solution_json` deleted from the contract).
- Puzzles are served from the content store (`daily_puzzles`) with solutions
  held server-side; sudoku additionally has deterministic on-server
  generation as a fallback.
- `SubmitGuess` requires verified identity or a server-issued guest credential,
  derives the
  served puzzle (`puzzle_id`/`puzzle_date`, never a client seed), validates the
  final submission against the server's frozen puzzle constraints via the pure per-game dispatch
  (all 17 games), rejects already-played, and persists verified results.
  Guests count toward daily puzzle completers on qualifying finishes; archive
  finishes never count.
- Completion is server-derived; `has_completed` client input is deleted.
- Sudoku accepts any complete 9×9 integer grid with digits 1–9 once in each
  row, column and 3×3 box that preserves every frozen given clue. Existing
  daily puzzles can admit multiple solutions; the generated canonical answer
  is not an exclusive win condition. No puzzle rotation or progress rewrite
  is required. Scoring, one-finish guards and guest completion counting stay
  unchanged. Sudoku, Nonogram and Crowns presentations wait for server acceptance before
  celebration/result/signup affordances; a rejected finish displays the
  authoritative error and keeps the board for an explicit retry.

### 3. Services (Connect)

| Service | Responsibility |
| --- | --- |
| HealthService | liveness/readiness |
| PuzzleService | GetPuzzle (practice), GetDaily (daily/archive), GetTodayProgress (one batched read of the caller's finishes for the server's product day, used by home), SubmitGuess |
| StatsService | leaderboard, percentile, user stats, history, today overview |
| PreferencesService | profile, username, push/email preferences |
| GamificationService | streak info (reading it settles earned freezes: one per 7 played days, at most 2 held, a held freeze covers up to 3 missed days unless the player turns auto-freeze off; rules in `personal_streak.rs`), admin freeze grant |
| AdminService | announcements, settings, audit logs, DLQ, games overview/analytics, system health (exact admin scope) |
| AnnouncementService | public read of the active announcements behind the site banner (copy and window live in the admin-written row) |
| JobsService | retention jobs (daily-reminder, win-back-emails) via Platform BaaS HTTP; `x-app-secret` auth. The daily reminder also runs as the `puzzled-daily-reminders` Compute schedule every 15 minutes: each player is sent it once per local day at their own `daily_reminder_time` in their own `timezone`, never after finishing the day's puzzle |

### 4. Content model

- Since 2026-09-26 (#246) the api owns generation: every game has a pure,
  seeded Rust generator (`puzzled-core` `puzzle_play::generate`, byte parity
  with the (since deleted) TS generators, each puzzle self-checked by its validator and
  killer-sudoku proven unique). The daily pipeline stores 14 days ahead and
  the 30-day archive on a Compute schedule (signed tick receipt) and at
  start-up, generates and stores a missing day on first read, and alerts
  when fewer than 3 days are stored ahead. The TS content tool is deleted.
- Word games are graded per guess on the server (`PuzzleService.CheckGuess`,
  capped at the game's guess limit), and the answer is returned only with an
  accepted finish (`SubmitGuessResponse.reveal_json`).
- `streak-at-risk` is not an app job: streak state is platform-owned and
  campaigns belong to platform engagement tooling.

### 5. Play admission (server-enforced)

- A future `puzzle_date` is refused (`future_puzzle_date`) so no one reads
  tomorrow's solution early.
- Today's featured game (**product day-key** day-of-year rotation in
  `Asia/Hong_Kong`, same SSOT as daily puzzle completers) is free to every
  player, guests included, and never reads billing.
- Since 2026-09-26 (issue #235), every other game and every past day needs
  Puzzled Plus once it is on sale: `PuzzleConnectService::enforce_play_access`
  reads the account's entitlement from the api's own billing tables (Stripe
  read-backs; `docs/north-star/MONETIZATION.md`) and refuses with
  `plus_required` / `plus_required_archive`. A failed read refuses (fail closed
  to the free floor). While Stripe is not configured nothing is sold and
  nothing is locked. The 2026-09-25 removal of the old Sylphx commerce gate
  stands; this gate reads no Sylphx service.

### 5.1 Ritual completion / daily puzzle completers instrumentation (S0)

- After server-validated `SubmitGuess`, the api persists the finish on
  `game_sessions` with `day_key`, `module_class`, `is_ritual`, `finish_kind`
  when the finish qualifies as a daily `puzzle_ritual` (sole path — no client
  emission, no dual event bus).
- \(\texttt{daily\_puzzle\_completers}(D)\) recomputes as distinct `user_id` where
  `day_key = D AND is_ritual AND module_class = 'puzzle_ritual'`.

### 6. Lifecycle and evidence

- The repo is **dev-phase until live proof**: both images must build from the
  Dockerfiles, tests green, and an end-to-end play→save→leaderboard→premium
  round trip must be demonstrated on a deployed environment before any
  production claim.

## Residual register

The transitional residuals registered in ADR-169 are **zeroed**:

| Former residual | Disposition |
| --- | --- |
| `/api/v1` REST + Hono client | deleted |
| web residual job executor (`platform-jobs` webhook, `lib/jobs`, `lib/dlq`) | deleted; JobsService is sole executor |
| `api/cron/*`, `api/jobs/*`, `vercel.json`, `x-internal-call` | deleted |
| `/api/flags` stub | deleted; Platform SDK flags are authority |
| retired `packages/sdk` fork | deleted |
| solution leakage / accept-any submit / client `has_completed` / client score | deleted (server-authoritative play) |
| root `src/` orphan tree | moved into the app workspace |
| broken PWA (`sw.ts` absent) | removed |
| legacy locale redirects / dead game slugs | removed |
| `INITIAL_SUPERADMIN_EMAIL` / `ADMIN_SECRET` / `INIT_SECRET` / VAPID / QStash / CRON_SECRET | removed from docs/env |
| monitoring console shim | removed (SDK error tracking) |

## Validation

- `cargo test -p puzzled-core -p puzzled-server`, `cargo clippy -D warnings`
- `bun run test:unit`, `bunx tsc --noEmit`, `next build` (typecheck enforced)
- `bun run check:proto-buf` (baseline-first breaking gate), `check:platform-boundary`
- CI builds web + Rust release images; clippy without `-A dead_code`
- Architecture tests: sole-Connect router, jobs executor is sole Rust,
  server-only boundary, no REST reintroduction
