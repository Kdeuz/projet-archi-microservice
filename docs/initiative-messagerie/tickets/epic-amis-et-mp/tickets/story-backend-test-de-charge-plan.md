---
title: 'Backend : test de charge'
type: feature
ticket: '5'
created: '2026-12-11'
status: done
baseline_revision: '77019bb9f18b43f3a599a9ac5cdb78b0f5376bc2'
route: full
route_source: pinned
risk: medium
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/tickets/story-backend-test-de-charge.md
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml
  - docs/veille/k6-test-de-charge.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E02-REQ-42, OKR-1, OKR-2

**Problem:** Nothing measures DM delivery latency under load. OKR-1 (p95 ≤ 1 s Passable, ≤ 300 ms Bon) and OKR-2 (50 connected) have no number, and `gateway` does not log its connection count.

**Approach:** `gateway` logs its WebSocket connection count every 10 s. A k6 script (`grafana/k6:2.4.0`, `k6/websockets`) seeds 50 accounts through the public API, runs a one-connection smoke trial, then 50 connected users sending DMs, and fails when p95 > 1 000 ms. One documented script runs it on the `compose` stack and writes a report into the repository: date, command, commit, p95, gap to 300 ms, max connections read from `gateway` logs.

## Boundaries & Constraints

**Always:** AD-35: one clock (k6), no metrics stack. Routes and frames of stories 2.1 to 2.4 consumed as they are. Seeding goes through the public API behind `web` (register, verification link from Mailpit, login, friend request, accept, `POST /dms`). Each run creates its own 50 accounts (unique run prefix), so a rerun never collides. Image pinned `grafana/k6:2.4.0`.

**Never:** Prometheus, OpenTelemetry (AD-35); more than 50 users (OKR-2 Bon); client latency samples (story 2.7); a change to `compose.yaml` services other than through the load override file; seeding by direct SQL; a change to identity rate-limit code (the override raises the login-per-IP quota by environment only).

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E02-REQ-42 | Seed | test starts | 50 active accounts, 25 friend pairs, one DM each | a seeding step fails: test aborts, non-zero exit |
| E02-REQ-42 | Smoke trial | one WebSocket, one message | `message.created` received by the peer; load scenario starts after | no frame within 10 s: `exec.test.abort()`, non-zero exit |
| E02-REQ-42, OKR-1 | Load | 50 connected, each sends in its DM | latency recorded per received `message.created` (author ≠ self), from k6 clock | — |
| E02-REQ-42 | Threshold | p95 > 1 000 ms, or `P95_MAX_MS=1` | k6 exits non-zero; report still written | — |
| OKR-1 Bon | Report | test ends | p95 and its gap to 300 ms | — |
| OKR-2 | Connection log | `gateway` running | one info line every 10 s with the connection count | — |
| OKR-2 | Report | test ends | max connections read from `gateway` logs over the run, ≥ 50 | no line found: report says so |
| E02-REQ-42 | Kept result | test ends | report file in `docs/charge/` with date, command, commit | — |

</frozen-after-approval>

## Code Map

- `services/gateway/src/presence.rs:244` -- `Registry::user_count` counts users. Add `connection_count()`: sum of `conns.len()` over users (pending and ready).
- `services/gateway/src/lib.rs:40` -- `run_sweeper` pattern (interval loop). Add `run_connection_log(registry)`: `interval(10 s)`, `tracing::info!(connections = n, "connexions WebSocket")`. `contract.yaml` `limits.gateway_connection_log_interval_seconds: 10`: a constant, no config.
- `services/gateway/src/main.rs:34-40` -- spawn the new task next to `run_sweeper`.
- `services/gateway/src/ws.rs:55` -- `/ws` needs `Origin` = `WEB_ORIGIN` (`PUBLIC_BASE_URL`, default `http://localhost:8080`) and cookie `access_token`. Unchanged.
- `services/identity/src/routes/mod.rs:21-24` -- `POST /accounts {email, username, password}` → 202; `POST /accounts/verify {token}` → 204 and `identity.profile.updated` (async copy into `core`); `POST /sessions {identifier, password}` sets `access_token` cookie (TTL 900 s). Unchanged.
- `services/identity/src/mail.rs:65` -- verification mail body holds `{public_base_url}/verify-email?token=<token>`. Read through Mailpit API (`http://mailpit:8025/api/v1/search`, `/api/v1/message/{ID}`).
- `services/identity/src/config.rs:155` -- `RATE_LOGIN_PER_IP_COUNT` default 20 per 15 min; all k6 logins come from one IP through `web`. `validation.rs:7` -- username `[a-z0-9_.]`, length from config.
- `services/core/src/friends.rs:30-32`, `conversations.rs:21`, `messages.rs:30` -- `POST /friend-requests {username}` (404 until the profile copy arrives: retry), `POST /friend-requests/{id}/accept`, `POST /dms {user_id}`, `POST /conversations/{id}/messages {content}` with `Idempotency-Key` UUID. Frame `message.created {conversation_id, seq, message}` goes to both participants.
- `web/Caddyfile` -- `/api/<service>/*` and `/ws` on `web:80`. Unchanged.
- `compose.yaml` -- unchanged. `README.md` -- add the documented command. `docs/README.md` -- add the report row.

## Tasks & Acceptance

**Execution:**
- [x] `services/gateway/src/presence.rs` -- `connection_count()` + unit test (two connections of one user, one of another: 3; after `close`: 2).
- [x] `services/gateway/src/lib.rs`, `main.rs` -- `run_connection_log`, spawned at startup.
- [x] `load/messagerie.js` -- k6 script per Design Notes.
- [x] `compose.load.yaml` -- override: service `k6` (`grafana/k6:2.4.0`, profile `load`, mounts `./load` read-only and `./load/out`, env `BASE_URL=http://web`, `ORIGIN=${PUBLIC_BASE_URL:-http://localhost:8080}`, `P95_MAX_MS`); `identity` env `RATE_LOGIN_PER_IP_COUNT: "200"`.
- [x] `load/run.sh` -- the single command per Design Notes; `load/out/` git-ignored.
- [x] `docs/README.md`, `README.md` -- row "Rapport de test de charge | aucun | `load/run.sh` | `docs/charge/<date>-<commit court>.md`"; README section with the command and `P95_MAX_MS`.
- [x] Run `load/run.sh` once: commit the first report in `docs/charge/`.

**Acceptance Criteria:**
- WHEN `load/run.sh` runs on a stack built from the working tree, the smoke trial shall pass before the load scenario starts.
- WHEN `P95_MAX_MS=1 load/run.sh` runs, the script shall exit non-zero and still write its report.
- WHEN the run ends, the report shall give p95, gap to 300 ms, max connections ≥ 50, date, command, full commit id.

## Implementation Notes

- Pass 1 (codeur): all tasks done. First run: p95 24 ms over 1 450 deliveries, max 50 connections; `P95_MAX_MS=1` exits 99 with a report.
- Deviations: `handleSummary` prints a one-line summary instead of the default k6 summary (keeping it needs the remote `jslib.k6.io`). Additions: `Counter` `livraisons` with threshold `count>0` (a run with no delivery passed), ANSI codes stripped from `gateway` logs in `run.sh`, `LC_ALL=C` for a dot decimal.
- Verification (verificateur): `cargo test -p gateway` green with `connection_count_sums_connections_of_all_users`; clippy, fmt, `bash -n load/run.sh` clean.
- Review patches (pass 1): ready on first `presence.self`; `essai` aborts on socket error; `Counter` `envois_refuses` with `count==0`; verdict and exit require max connections ≥ 50; `e.error` read either way. Re-run: exit 0, p95 54 ms over 1 450 deliveries, 0 refused sends, max 50 connections. Failure paths (socket error in `essai`, refused send, < 50 connections) not exercised.

## Plan Change Log

## Review Triage Log

Pass 1 (lens `quick`): high 0, medium 4, low 3, false 4, maybe-false 0.

| Finding | Verdict | Route | Evidence / action |
|---|---|---|---|
| `openSocket` treats `onopen` as ready; `gateway` delivers only to ready connections | medium | patch | Real: `ws.rs` keeps the connection pending until `session.check`, `presence.rs` `deliver` skips pending. Fix: ready on first `presence.self` (sent by `mark_ready`). |
| Socket error in `essai` calls `fail()`: iteration ends, guard timer dies, `charge` starts anyway | medium | patch | Real: `fail()` ends the iteration only. Fix: `exec.test.abort` on error in `essai`. |
| `charge` never checks send status | medium | patch | Real: refused sends leave no trace in verdict or report. Fix: `Counter` `envois_refuses`, threshold `count==0`, count in report. |
| `run.sh` verdict ignores max connections ≥ 50 | medium | patch | Real: frozen matrix row OKR-2 requires ≥ 50; a 30-connection run says `réussi`. Fix: verdict and exit code include it. |
| `e.error()` called as a function | low | patch | Possible TypeError hides the message; direct correction (`typeof` check). |
| `handleSummary` replaces default stdout summary | low | reject | Known deviation; keeping it needs remote `jslib.k6.io`. Noted in Implementation Notes. |
| `charge` waits 5 s after its own open, not for the peer's socket | low | reject | With ready-on-`presence.self`, a late peer only loses measurements, never skews latency; a cross-VU wait adds coordination code. |
| `chmod 777 load/out` | low | reject | Git-ignored local output dir on a dev machine; k6 container UID differs from host user. |
| `iterationInTest` may count `essai`'s iteration | false | reject | `exec.scenario.iterationInTest` is scoped to the scenario; first run reached 50 connections with no `undefined` user. |
| Token regex may miss characters | false | reject | `security.rs:49` encodes tokens `URL_SAFE_NO_PAD`, alphabet `[A-Za-z0-9_-]`. |
| `connection_count` counts pending connections | false | reject | Plan Code Map says "pending and ready"; the pending window lasts one NATS round trip. |
| `RATE_LOGIN_PER_IP_COUNT` may not be read | false | reject | `identity/src/config.rs:156` reads it. |

## Design Notes

**k6 script** (`load/messagerie.js`):
- `setup()`: run prefix from `Date.now()` in base 36. For i in 0..49: register `lt<prefix>_<i>`, email `<username>@charge.test`, fixed password; poll Mailpit for the mail to that address, extract `token=`, verify; login and keep the `access_token` value from `res.cookies`. Pairs (2k, 2k+1): request by username (retry on 404 every 500 ms, 20 s max), accept, `POST /dms`. Returns `[{user_id, token, conversation_id, peer}]`. Any non-expected status: `fail()`.
- Auth: header `Cookie: access_token=<value>` on HTTP and WebSocket (jar skipped: cookie may be `Secure` over `http`). WebSocket params: `{ headers: { Origin: ORIGIN, Cookie } }`.
- Scenario `essai`: 1 VU, 1 iteration, pair 0: open both sockets, A sends, wait for B's `message.created`; 10 s timeout → `exec.test.abort()`.
- Scenario `charge`: `per-vu-iterations`, 50 VUs, 1 iteration, `startTime` after `essai` (`20s`), `maxDuration` ~2 min. VU n is user n-1: opens its socket, waits for every peer's socket (sleep 5 s after open), then sends one message every 2 s for 60 s, then closes. Content `t=<Date.now()>`; receiver with `message.author_id !== self` parses `t` and adds `Date.now() - t` to `Trend('latence_livraison', true)`.
- `thresholds: { latence_livraison: ['p(95)<' + (__ENV.P95_MAX_MS || 1000)] }`.
- `handleSummary`: writes `/out/summary.json` with p95, count, threshold verdict; keeps the default stdout summary.

**Run script** (`load/run.sh`, bash, `set -euo pipefail`): record `date -u`, `git rev-parse HEAD`, the command line; `docker compose -f compose.yaml -f compose.load.yaml up -d --build --wait`; `start=$(date -u +%FT%TZ)`; `docker compose ... --profile load run --rm k6 run /load/messagerie.js` (keep exit code); max of `connections=N` in `docker compose logs --since "$start" gateway`; write `docs/charge/<date>-<short commit>.md` from `load/out/summary.json` (`jq`); exit with k6's code. Uncommitted changes: the report notes `commit + modifications locales`.

## Verification

**Commands:**
- `cargo test -p gateway` -- expected: green, new `connection_count` test included.
- `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --check` -- expected: clean.
- `load/run.sh` -- expected: exit 0, threshold `p(95)<1000` green, report written.
- `P95_MAX_MS=1 load/run.sh` -- expected: non-zero exit, report written (then delete that report).

**Manual checks (if no CLI):**
- `docker compose logs gateway`: one `connexions WebSocket` line every 10 s.
