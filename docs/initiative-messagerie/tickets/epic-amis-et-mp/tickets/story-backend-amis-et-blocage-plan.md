---
title: 'Backend : amis et blocage'
type: feature
ticket: '1'
created: '2026-12-09'
status: done
baseline_revision: '06952aabadfad41ac9c059b6694373834cddb0d9'
route: full
route_source: pinned
risk: high
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/tickets/story-backend-amis-et-blocage.md
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md
  - docs/adr/ADR-0006-sujets-nats-core-hors-des-flux.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E02-REQ-01, E02-REQ-02, E02-REQ-03, E02-REQ-04, E02-REQ-05, E02-REQ-06, E02-REQ-07, E02-REQ-08, E02-REQ-09, E02-REQ-10, E02-REQ-11, E02-REQ-12, E02-REQ-13, E02-REQ-14, E02-REQ-15, E02-REQ-16, E02-REQ-17, E01-REQ-31, E01-REQ-33, E01-REQ-45

**Problem:** No `core` service exists. Users cannot befriend, unfriend or block each other, and friends do not see each other's presence.

**Approach:** Create `core` from the `media` template (axum, sqlx, outbox, durable consumer). It keeps a profile copy fed by `identity.profile.updated`, serves the friendship and block API of `contract.yaml` `http.core`, and publishes frames on `delivery.<user_id>` after commit. `gateway` forwards `delivery.*` to ready WebSockets and answers `rpc.gateway.presence.query`.

## Boundaries & Constraints

**Always:** `INV-1` (every check in `core`, from the token's `sub`), `INV-5` (blocking, AD-31). Every write on a pair takes `pg_advisory_xact_lock` on `(user_low, user_high)` first, then `profile_copies` of the actor `FOR SHARE` (row absent: `INSERT … ON CONFLICT DO NOTHING`). Each transition is `UPDATE … WHERE status = <expected>`. Frames leave only after commit; a failed publish logs `warn` and keeps the HTTP answer (AD-30). The blocked user never gets a frame or answer that differs from an unfriend or an unanswered request. `block.updated` goes to the blocker only. Package `core` builds lib `core_service` (a lib named `core` would shadow Rust's `core`).

**Never:** conversations, messages, DMs, read markers, typing, latency samples, `/clock` (stories 2.2, 2.3, 2.5). `identity.user.deleted`, `identity.export.requested`, export parts and `core.export.part_ready` (story 2.4). Screens (story 2.6). Changing `presence.self`, the effective-state computation of `gateway`, the `IDENTITY` stream or its existing consumers. Keeping presence in `core` (AD-32). New crates.

## I/O & Edge-Case Matrix

A, B, C: users known to `core`. "Both" means `delivery.<A>` and `delivery.<B>`.

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E02-REQ-01 | Request | A `POST /friend-requests {username: b}` | `201` `requested`; `friendship.updated` to both | — |
| E02-REQ-01 | Unknown name | username of nobody known | — | `404 not_found` |
| E02-REQ-02 | Accept | B accepts A's request | `200` `accepted`; `friendship.updated` to both, then each gets the other's `presence.updated` | stale, foreign or hidden id: `404` |
| E02-REQ-03, 04 | Refuse, cancel | B refuses ; A `DELETE /friend-requests/{id}` | `204` `refused` ; `204` `cancelled`; frames to both | other user cancels: `404` |
| E02-REQ-05 | Cross request | B requests A while A→B is `requested`, also concurrent | `200` `accepted`, one friendship | — |
| E02-REQ-06, 07, 08 | Self, friend, duplicate | request or block of self; request to a friend; second request | — | `422 cannot_target_self`; `409 already_friends`; `409 request_pending` |
| — | New request after end | pair `refused`/`cancelled`/`removed` | row rewritten with a new `friendship_id`, `201` | old id then answers `404` |
| E02-REQ-09 | Lists | `GET /friends`, `GET /friend-requests` | friends with username, avatar, presence, since; incoming and outgoing `requested` | — |
| E02-REQ-10 | Unfriend | A `DELETE /friends/{B}` | `204` `removed`; frames to both | not a friend: `404` |
| E02-REQ-11, 12 | Block | A `PUT /blocks/{B}` | `204`; friendship → `removed`, A's request → `cancelled`, frames to both; `block.updated` to A only; repeat: `204`, nothing more | unknown user: `404`; self: `422` |
| E02-REQ-13, 14 | Blocked user requests | A blocks B; B requests A | `201` `requested` for B; frame to B only; absent from A's `GET /friend-requests`; A's accept: `404`; B's earlier request stays `requested` for B | — |
| E02-REQ-15 | Blocker requests | A blocks B; A requests B | — | `403 friend_request_refused` |
| E02-REQ-16, 17 | Unblock, list | A `DELETE /blocks/{B}`; `GET /blocks` | `204` even without block; friendship stays `removed`; list shows blocked users | — |
| INV-5 | Block vs accept race | concurrent | final status `removed`, never `accepted` | — |
| INV-1 | Deleted actor | actor's copy has `deleted_at` | no write | `403 dm_refused` |
| E01-REQ-33, 45 | Presence fan-out | `gateway.presence.changed` for B | `presence.updated` to accepted friends only | — |
| E01-REQ-31 | Invisible friend | B chose `offline` | `offline` in `GET /friends` and `presence.updated` | — |
| — | Presence unknown | no responder within 500 ms | `GET /friends` with `presence: null` | — |
| — | Token | no, expired, unknown-key or wrong-audience token | — | `401` |

</frozen-after-approval>

## Code Map

- `services/media/{Cargo.toml,Dockerfile,src/main.rs,src/config.rs,src/state.rs,src/lib.rs}` -- template for `core`: config by lookup, `MIGRATOR`, `ensure_stream`, `run_relay`, `consumer::run`, `/health`, `--healthcheck`.
- `crates/common/src/outbox.rs` -- `ensure_stream`, `run_relay` (also purges published outbox rows after `OUTBOX_PUBLISHED_RETENTION_SECONDS`, default 7 days). Reuse, do not edit.
- `crates/common/src/consumer.rs` -- `EventHandler`, `Envelope` (`occurred_at: String`), `run` (purges `processed_events` > 7 days). Reuse, do not edit.
- `crates/common/src/auth.rs` -- `AuthUser` extractor (`401`), `TokenVerifier::from_env_value`. `json.rs` -- `ApiJson`.
- `crates/common/src/error.rs` -- `ProblemCode`: add `DmRefused` 403, `FriendRequestRefused` 403, `AlreadyFriends` 409, `RequestPending` 409, `CannotTargetSelf` 422 (string = snake_case code of `contract.yaml`).
- `services/identity/migrations/0001_common_tables.sql`, `0007_pending_effects.sql` -- copy as `core` migrations 0001, 0002.
- `services/identity/src/routes/me.rs:107` -- shape of `identity.profile.updated` data: `{user_id, username, avatar_file_id}`. Usernames are lowercase ASCII: exact match.
- `services/identity/tests/api.rs` -- test helpers to mirror: `Api`, `.handler()`, `.feed()`, token minting.
- `services/gateway/src/presence.rs` -- `Registry` (`users: Mutex<HashMap<Uuid, UserEntry>>`, `Conn.ready`, `Conn.revoked`, `UserEntry.published`). Add methods only; keep `recompute`, `mark_ready`, `set_chosen` untouched.
- `services/gateway/src/lib.rs`, `main.rs` -- `run_publisher` pattern; spawn new tasks next to it. Frame format: `{"type": …, "data": {…}}`.
- `services/gateway/tests/{ws.rs,support/mod.rs}` -- `Harness::start`, `connect`, `frame`; NATS of `compose.test.yaml`.
- `compose.yaml:99` (service `media`), `web/Caddyfile:14`, `postgres/init/10-media.sql` -- infra to mirror.

## Tasks & Acceptance

**Execution:**
- [x] `crates/common/src/error.rs` -- add the five codes with status and string; extend its unit test if one lists codes -- shared error format.
- [x] `services/core/Cargo.toml`, `Dockerfile`, `src/main.rs`, `src/lib.rs`, `src/config.rs`, `src/state.rs` -- service skeleton from `media`: package `core`, `[lib] name = "core_service"`, bin `core`; config `DATABASE_URL`, `NATS_URL`, `BIND_ADDR`, `IDENTITY_JWT_PUBLIC_KEYS`, outbox settings, `PRESENCE_QUERY_TIMEOUT_MS` (500); state holds pool, verifier, NATS client, timeout; main runs migrations, `ensure_stream("CORE", ["core.>"])`, relay, consumer `core` on `IDENTITY` filtered on `identity.profile.updated`, presence subscriber, `/health` -- tracer bullet.
- [x] `services/core/migrations/0001_common_tables.sql`, `0002_pending_effects.sql`, `0003_profile_copies.sql`, `0004_friendships.sql`, `0005_blocks.sql` -- schema of arch-epic "Data schema": `friendships` unique `(user_low, user_high)`, `CHECK (user_low < user_high)`, status check on the five values; `blocks` PK `(blocker_id, blocked_id)`.
- [x] `services/core/src/profiles.rs` -- `Handler` for `identity.profile.updated`: upsert only when `occurred_at > source_occurred_at` and `deleted_at IS NULL`; `lock_actor(tx, user_id)` (insert-if-absent, `FOR SHARE`, `deleted_at` → `403 dm_refused`); `find_by_username`, `is_known(user_id)` (row with username and no `deleted_at`).
- [x] `services/core/src/pairs.rs` -- `Pair { low, high }`, `lock(tx)` with `pg_advisory_xact_lock(hashtextextended(low::text || high::text, 0))`, `blocked(tx, blocker, blocked)`.
- [x] `services/core/src/delivery.rs` -- `Outbox`-free frame list: `Deliveries(Vec<(Uuid, Value)>)`, `push(user, type, data)`, `publish(nats)` after commit, `warn` on error.
- [x] `services/core/src/friends.rs` -- routes `GET /friends`, `DELETE /friends/{user_id}`, `GET|POST /friend-requests`, `POST …/accept`, `POST …/refuse`, `DELETE /friend-requests/{id}`; rules and frames per Design Notes.
- [x] `services/core/src/blocks.rs` -- routes `GET /blocks`, `PUT|DELETE /blocks/{user_id}`.
- [x] `services/core/src/presence.rs` -- `query(nats, ids, timeout) -> Option<HashMap<Uuid, Status>>` over `rpc.gateway.presence.query`; subscriber of `gateway.presence.changed` (queue group `core`) delivering `presence.updated` to accepted friends.
- [x] `services/gateway/src/presence.rs` -- `Registry::deliver(user_id, frame: String)` to ready, non-revoked connections; `Registry::statuses(ids) -> Vec<(Uuid, Status)>` = `published`, else `offline`; unit tests.
- [x] `services/gateway/src/lib.rs`, `main.rs` -- `run_delivery` (subscribe `delivery.*`, user id from the last subject token, invalid → drop) and `run_presence_responder` (`rpc.gateway.presence.query`); spawn both; resubscribe after a lost subscription like the existing tasks do.
- [x] `services/gateway/tests/ws.rs` -- delivery reaches every ready WebSocket of the user and no other user; responder answers published status and `offline` for unknown users.
- [x] `services/core/tests/api.rs` -- one test per I/O Matrix row and per story Verification row; deliveries observed by subscribing `delivery.<user>` on the test NATS; presence answered by a test responder that replies only when every requested id is its own (parallel tests share NATS); concurrency tests for cross requests and block vs accept.
- [x] `compose.yaml`, `web/Caddyfile`, `postgres/init/20-core.sql` -- service `core` (like `media`, no volume), `CORE_UPSTREAM`, `handle_path /api/core/*`, `CREATE DATABASE core;`.

**Acceptance Criteria:**
- WHEN the `compose` stack starts, `core` shall answer `200` to `GET /api/core/health` through `web`, and `401` to `GET /api/core/friends` without cookie.
- WHEN `core` starts, it shall create JetStream stream `CORE` on `core.>` if missing.
- WHEN `delivery.<user_id>` publication fails after commit, `core` shall log `warn` and keep the HTTP answer.
- `core` shall purge published `outbox_events` and `processed_events` older than 7 days, by the `common` relay and consumer.
- For every route of friends and blocks, no `delivery.<B>` other than `friendship.updated` `removed` (friendship ended) or `cancelled` (A's own request withdrawn, as a plain cancel) shall be sent to B because A blocked B.

## Implementation Notes

## Plan Change Log

## Review Triage Log

Pass 1 (lens `quick`): high 0, medium 2, low 4, false 3, maybe-false 0.

| Finding | Verdict | Route | Evidence / action |
|---|---|---|---|
| `friends.rs` `exchange_presence`: presence published after a 500 ms query without re-checking the friendship; a block in that window leaks `presence.updated` to the blocked user | medium | patch | Real: query runs after commit, outside the pair lock. Fix: re-read the pair status after the query, publish only if still `accepted`. |
| `presence.rs` `fan_out`: accepted friends read outside the pair lock; a concurrent block can still receive one frame | low | reject | Window is the microseconds between read and publish, inherent to publish-after-commit (AD-30); a fix needs a lock per friend on every presence change. |
| `presence::query` keeps the first reply; several `gateway` replicas can answer `offline` first | medium | defer | One `gateway` in `compose.yaml` today; recorded in `deferred-work.md`. |
| `tests/api.rs` presence tests wait 300 ms for `queue_subscribe` | low | reject | No flake seen over several runs; a fix adds a readiness signal to the subscriber. |
| `tests/api.rs` block-vs-accept race not forced | low | reject | Correctness comes from the pair lock and `WHERE status = …`; forcing interleaving needs test hooks in production code. |
| AC "delivery publish failure logs warn" and purge not tested | low | reject | `Deliveries::publish` only logs and returns nothing to the handler; purge is `common` code with its own callers. Checked by inspection. |
| `profile_copies.username` not unique; a name lookup may pick another account | false | reject | `identity` keeps usernames unique; duplicates exist only between two out-of-order rename events, and the index stays non-unique on purpose so the consumer never fails there. |
| Contract lists three consumer filters, code one | false | reject | Plan Design Notes choose this; story 2.4 got a ticket note. No code defect. |
| `error.rs` unit test not extended | false | reject | `crates/common/src/error.rs` has no test listing codes. |

## Design Notes

**POST /friend-requests** (caller A, target from username), in this order: self → `422`; open tx, `lock_actor(A)` → `403 dm_refused`; target unknown → `404`; pair lock; A blocks target → `403 friend_request_refused`; read the pair row:
- `accepted` → `409 already_friends`; `requested` by A → `409 request_pending`;
- `requested` by target → `UPDATE … SET status='accepted'` → `200`, frames to both, then presence exchange;
- none → insert; `refused|cancelled|removed` → `UPDATE … SET id = new v7, requester_id = A, status='requested', created_at = now()` → `201`.
Frame `friendship.updated` to A always; to target unless target blocks A.

**Hidden request**: an incoming request whose requester the caller blocks. Excluded from the caller's lists; `accept`/`refuse` → `404`. `DELETE` by the requester still works; its frame goes to the requester only.

**PUT /blocks/{B}**: self → `422`; unknown → `404`; lock actor and pair; already blocked → `204`, nothing. Else insert; `accepted` → `removed` (frames to both); `requested` by A → `cancelled` (frames to both); `requested` by B → unchanged, no frame. Then `block.updated {user_id: B, blocked: true}` to A. `DELETE /blocks/{B}` deletes, `204`, `block.updated` `blocked: false` to A when a row was deleted.

**Presence exchange** after `accepted`: after commit, one `query` for both ids; `presence.updated` of B to A and of A to B; no answer → no presence frame.

**Consumer filter**: only `identity.profile.updated` now. Story 2.4 adds `identity.user.deleted` and `identity.export.requested` to the same durable `core`; a ticket note warns it that `create_consumer` must accept the changed filter on the existing durable.

**Repetition**: `core` repeats `media`'s main/config shape; keep repeating, three small services do not justify a shared bootstrap.

## Verification

**Commands:**
- `docker compose -f compose.test.yaml up -d --wait` -- expected: postgres and nats healthy.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test -p core -p gateway -p common` -- expected: all green.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test --workspace` -- expected: all green.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: no warning.

**Manual checks (if no CLI):**
- Story "Verify" scenario on the `compose` stack with `curl` and two `websocat`: request, accept, `friendship.updated` then `presence.updated` on both sides; block; blocked user's new request `201` and absent for the blocker.
- Read every `Deliveries::push` call in `friends.rs` and `blocks.rs`: none targets the blocked user except `friendship.updated` `removed` (story risk note).
