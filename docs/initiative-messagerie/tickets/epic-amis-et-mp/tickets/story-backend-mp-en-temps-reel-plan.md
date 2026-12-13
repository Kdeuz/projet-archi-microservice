---
title: 'Backend : MP en temps réel'
type: feature
ticket: '2'
created: '2026-12-10'
status: done
baseline_revision: '3d5686844a5ca141a70d1ed070b45b6e239b4de6'
route: full
route_source: pinned
risk: high
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/tickets/story-backend-mp-en-temps-reel.md
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E02-REQ-06, E02-REQ-18, E02-REQ-19, E02-REQ-20, E02-REQ-21, E02-REQ-22, E02-REQ-23, E02-REQ-24, E02-REQ-25, E02-REQ-26, E02-REQ-27, E02-REQ-28, E02-REQ-29, E02-REQ-30, E02-REQ-31, E02-REQ-32, E02-REQ-43, OKR-1

**Problem:** `core` knows friends and blocks but has no conversation. Two friends cannot open a DM, exchange messages in real time, or catch up on a lost delivery; the OKR-1 probe has no route.

**Approach:** Add conversations, DM pairs, messages and latency samples to `core`. Every message write runs under the pair lock of story 2.1, bumps the conversation `seq` (AD-5, AD-29), commits, then publishes `message.created` or `message.updated` on `delivery.<user_id>` to both participants (AD-30). Reads (`/messages`, `/changes`, `/conversations`) serve current state; a deleted message has `content: null` in storage. `/clock` and `/latency-samples` serve the probe (AD-35).

## Boundaries & Constraints

**Always:** `INV-1`, `INV-2`, `INV-3`, `INV-4`, `INV-5`, `INV-7`. Every conversation route checks participation first and answers `404 not_found` to a non-participant (also for an unknown or malformed-in-body id). Every message write: `pg_advisory_xact_lock` on the pair, then `profiles::lock_actor` (`403 dm_refused` for a deleted actor), then the rules. `seq` moves only by `UPDATE conversations SET seq = seq + 1 … RETURNING seq` inside that transaction. Delete sets `content = NULL` in the same transaction; no read path ever returns content of a `deleted` row. Frames leave after commit only; a failed publish logs `warn`, the HTTP answer stays (AD-30). Send, edit, open require an accepted friendship; read and author delete do not (AD-31). The idempotency key is looked up under the pair lock before any other rule except participation (AD-36).

**Never:** read markers, `read_markers` table, `read_markers` field of `conversation_summary`, typing (story 2.3). Account-deletion consumer, anonymisation, export parts (story 2.4). Load test (story 2.5). A Message event on JetStream or in the outbox (AD-30). Changing friendship or block routes, `Pair::lock`, or `gateway` (it already forwards `delivery.*`). New crates outside the workspace (`governor` is already a workspace dependency).

## I/O & Edge-Case Matrix

A and B are friends unless stated; C is a third user. "Both" = `delivery.<A>` and `delivery.<B>`. Frames carry `{conversation_id, seq, message}`, `seq` = conversation seq after the change.

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E02-REQ-18 | Open DM | A `POST /dms {user_id: B}` twice | `201 {conversation_id}`, then `200` same id | — |
| E02-REQ-06 | DM with self | A `POST /dms {user_id: A}` | — | `422 cannot_target_self` |
| E02-REQ-19 | Open, not friends | A and C never friends, or removed, or blocked either way | — | `403 dm_refused` |
| E02-REQ-32, INV-2 | Third party | C reads `/messages`, `/changes`, sends, edits, deletes in A–B DM | — | `404 not_found` each time, before key, body or friendship checks |
| E02-REQ-21, INV-3 | Send | A posts `{content}` with `Idempotency-Key` | `201` message, `seq` = previous + 1, row committed; `message.created` to both | — |
| INV-4 | Concurrent sends | 20 parallel sends | message `seq` 1..20, no gap, no duplicate | — |
| E02-REQ-22, 23 | Invalid content | `"   "`; 2 001 Unicode scalar values (2 000 passes) | — | `422 message_empty`; `422 message_too_long` |
| — | Key | header missing or not a UUID | — | `400 idempotency_key_required` |
| E02-REQ-24 | Replay | same key twice in the conversation, content may differ | `201` with the first message; one row, one `seq`, one delivery | — |
| E02-REQ-25 | Edit | A `PATCH` own message | `200` message `state: edited`, content replaced, `last_change_seq` = new conversation seq; `message.updated` to both | not friends: `403 dm_refused` |
| E02-REQ-26, INV-7 | Delete | A `DELETE` own message | `204`; `content: null`, `state: deleted`, new `last_change_seq`, one tx; `message.updated` to both; null in `/messages`, `/changes`, `/conversations` | — |
| E02-REQ-26 | Delete replay, no friendship | delete again; delete after A removes B | `204` without new `seq` or frame; `204` | — |
| E02-REQ-27, 28 | Wrong author, deleted | B edits or deletes A's message; A edits deleted message | — | `403 not_author`; `409 message_deleted` |
| — | Message elsewhere | `message_id` of another conversation | — | `404 not_found` |
| E02-REQ-20, INV-5 | After unfriend or block | A blocks B; A and B read, send, delete | reads `200`; author delete `204` | send `403 dm_refused` |
| INV-5 | Block vs send race | concurrent | message committed before the block, or `403 dm_refused` | — |
| E02-REQ-29 | History | 120 messages, `limit=50`, then `before_seq` | pages of 50 by `seq` desc, no overlap; body `{messages, seq}`; default limit 50 | `limit` > 100 or < 1, non-integer query: `422 validation_failed` |
| E02-REQ-30 | Changes | `/changes?after_seq=N` | `{seq, reset: false, messages}`: current state of each message with `N < last_change_seq ≤ seq`, read in one `REPEATABLE READ` tx | `after_seq` missing or invalid: `422 validation_failed` |
| E02-REQ-30 | Send during changes; lost delivery | concurrent send; nobody subscribed | message returned by the next `/changes` | — |
| E02-REQ-30 | Reset | 501 messages changed since N | `reset: true`, `messages: []`, `seq` | — |
| E02-REQ-31 | Conversation list | A `GET /conversations` | each DM of A: `conversation_id`, `kind: dm`, `seq`, `peer {user_id, username, avatar_file_id}`, `last_message` (highest `seq`, tombstone if deleted, or null) | — |
| OKR-1 | Clock | `GET /clock` | `200 {now}`, RFC 3339 UTC, milliseconds | no token: `401` |
| E02-REQ-43, OKR-1 | Samples | B sends samples for A's message; A for own; C; 70 000 ms; −1 ms; unknown id | `204`; only B's in-range sample stored, `recipient_id = B` | — |
| E02-REQ-43 | Batch limits | 51 samples; second valid batch within 60 s | — | `422 validation_failed`; `429 rate_limited` with `Retry-After` |
| OKR-1 | Purge | sample older than 30 days | deleted by the hourly worker | — |

</frozen-after-approval>

## Code Map

- `services/core/src/pairs.rs` -- `Pair::new`, `Pair::lock`; reuse as is.
- `services/core/src/profiles.rs` -- `lock_actor` (after the pair lock, as in `friends.rs::begin`).
- `services/core/src/delivery.rs` -- `Deliveries::push/publish`; reuse.
- `services/core/src/friends.rs:70` -- `begin` pattern: pool tx, pair lock, actor lock. Mirror it, do not edit friends.
- `services/core/src/lib.rs` -- `ts(column)` for RFC 3339 ms dates; `router` merges route modules.
- `services/core/src/config.rs`, `state.rs`, `main.rs` -- add limits, limiter and purge worker.
- `services/identity/src/limits.rs` -- `governor` keyed limiter pattern (`quota`, `check` → `429` with `retry_after`, `retain_recent` sweep). Copy the pattern, keyed by `Uuid`.
- `services/identity/src/purge.rs:30` -- hourly worker loop shape.
- `crates/common/src/error.rs` -- add `NotAuthor` 403, `MessageDeleted` 409, `MessageTooLong` 422, `MessageEmpty` 422, `IdempotencyKeyRequired` 400 (code strings from `contract.yaml` `errors`).
- `crates/common/src/json.rs` -- `ApiJson`; add `ApiQuery` beside it (axum `Query` rejection → `422 validation_failed`, field `query`).
- `services/core/tests/api.rs:29-290` -- harness (`token`, `Core`, `call`, `user`, `frames`, `make_friends`); move to `tests/support/mod.rs`.

## Tasks & Acceptance

**Execution:**
- [x] `crates/common/src/error.rs`, `crates/common/src/json.rs` -- five codes; `ApiQuery<T>` extractor -- shared error format.
- [x] `services/core/migrations/0006_conversations.sql` -- `conversations (id, kind CHECK in ('dm'), seq bigint NOT NULL DEFAULT 0, created_at)`; `dm_pairs (conversation_id PK FK, user_low uuid NULL, user_high uuid NULL, UNIQUE (user_low, user_high), CHECK user_low < user_high)`; index on `user_high`.
- [x] `services/core/migrations/0007_messages.sql` -- columns of arch-epic "Data schema"; `state CHECK in ('sent','edited','deleted')`; `CHECK ((state = 'deleted') = (content IS NULL))`; unique `(conversation_id, seq)`; index `(conversation_id, last_change_seq)`; unique `(conversation_id, author_id, idempotency_key)`; index `author_id`.
- [x] `services/core/migrations/0008_latency_samples.sql` -- `message_id FK`, `recipient_id`, `latency_ms int`, `recorded_at DEFAULT now()`; index `recorded_at`.
- [x] `services/core/src/conversations.rs` -- `Access { conversation_id, me, other: Option<Uuid> }` loaded from `dm_pairs` (`None` → `404`); `POST /dms`; `GET /conversations`; message JSON builder shared with `messages.rs`.
- [x] `services/core/src/messages.rs` -- `GET …/messages`, `GET …/changes`, `POST …/messages`, `PATCH|DELETE …/messages/{message_id}`; order of checks per Design Notes.
- [x] `services/core/src/probe.rs` -- `GET /clock`, `POST /latency-samples` (limiter per user), `run_purge_worker` (samples older than retention, limiter sweep, every interval).
- [x] `services/core/src/config.rs`, `state.rs`, `lib.rs`, `main.rs` -- env `MESSAGE_MAX_CHARS` 2000, `HISTORY_PAGE_DEFAULT` 50, `HISTORY_PAGE_MAX` 100, `CHANGES_RESET_AFTER` 500, `LATENCY_BATCH_MAX` 50, `LATENCY_BATCH_INTERVAL_SECONDS` 60, `LATENCY_SAMPLE_RETENTION_SECONDS` 30 d, `PURGE_INTERVAL_SECONDS` 3600; limiter `Arc` in state; merge routes; spawn worker.
- [x] `services/core/Cargo.toml` -- `governor = { workspace = true }`.
- [x] `services/core/tests/support/mod.rs`, `tests/api.rs` -- move the harness unchanged; `api.rs` keeps its tests.
- [x] `services/core/tests/messages.rs` -- one test per I/O Matrix row and per story Verification row; reset case seeded by SQL; purge case by back-dating a row and calling the purge function once.

**Acceptance Criteria:**
- WHEN `core` commits a message write, `core` shall answer only after the commit (INV-3).
- WHEN `delivery.<user_id>` publication fails after commit, `core` shall log `warn` and keep the HTTP answer.
- WHEN the purge worker runs, `core` shall delete `latency_samples` older than 30 days, every hour.
- `core` shall never return non-null `content` for a message whose `state` is `deleted`, on any route or frame (INV-7).

## Implementation Notes

## Plan Change Log

## Review Triage Log

Pass 1 (lens `quick`): high 0, medium 1, low 5, false 2, maybe-false 0.

| Finding | Verdict | Route | Evidence / action |
|---|---|---|---|
| `messages.rs` `check_content`: content with U+0000 passes, PostgreSQL rejects NUL in `text`, send and edit answer 500 | medium | patch | Real: `trim` and `chars().count()` accept `\0`. Fix: `422 validation_failed` on `content`, with a test assertion. |
| `conversations.rs` `list_conversations`: one `profile_copies` query per conversation, last message found by linear scan | low | patch | Real on every list call. Direct fix: `LEFT JOIN profile_copies` and a `HashMap` keyed by conversation. |
| `probe.rs` `Sample.latency_ms: i64`: a non-integer value rejects the whole batch with `422` | false | reject | `contract.yaml` types `latency_ms` as `int`; a malformed body is `422 validation_failed`. Only out-of-range integers are ignored, as planned. |
| `probe.rs` `Limiter::check`: a fresh `DefaultClock` may skew `Retry-After` | low | reject | The finding only touches the `Retry-After` value, never the `429` decision; `identity/src/limits.rs` uses the same pattern. |
| `messages.rs` `publish`: frames of concurrent sends can leave out of order | false | reject | Client rules of `contract.yaml`: a frame with `seq > V + 1` triggers `/changes`, and a later frame with `seq ≤ V` is ignored. No message is lost. |
| No test for a failed publish after commit | low | reject | `Deliveries::publish` (story 2.1) only logs; same verdict as story 2.1's triage. |
| Block-vs-send race test does not force interleaving | low | reject | The pair lock serialises; forcing interleaving needs test hooks in production code. Same as story 2.1. |
| `run_purge_worker` loop never run by a test | low | reject | The loop is a `tokio::time::interval` around the tested `purge_once`; a test adds timing for no defect found. |

## Design Notes

**Send** (`POST /conversations/{id}/messages`, caller A): `Access` → `404`; header → `400`; tx: pair lock (when `other` is `Some`), `lock_actor(A)`; key lookup → `201` existing, no frame; content → `422`; `other` absent or friendship not `accepted` → `403 dm_refused`; `UPDATE conversations SET seq = seq + 1 … RETURNING seq`; insert with `seq = last_change_seq = S`, `state = sent`; commit; `message.created` to both.

**Edit**: `Access` → `404`; tx, locks; message `FOR UPDATE` in this conversation → `404`; author ≠ A → `403 not_author`; deleted → `409 message_deleted`; content → `422`; friendship → `403 dm_refused`; seq bump; `content`, `state = edited`, `edited_at = now()`, `last_change_seq = S`.

**Delete**: same up to author; already deleted → `204`, nothing; else seq bump, `content = NULL`, `state = deleted`, `deleted_at = now()`, `last_change_seq = S`; frame `message.updated`. No friendship check.

**Open**: self → `422`; tx, pair lock, `lock_actor`; friendship not `accepted` → `403`; existing `dm_pairs` row → `200`; else insert both → `201`.

**Changes**: `BEGIN ISOLATION LEVEL REPEATABLE READ`; read `seq`; `SELECT … WHERE last_change_seq > N ORDER BY seq LIMIT reset_after + 1`; more than `reset_after` rows → `reset: true, messages: []`.

**Samples**: validate length first (`422` does not spend the quota), then limiter (`429`), then one `INSERT … SELECT FROM unnest($ids, $ms)` joined to `messages` and `dm_pairs`, filtered by participant, `author_id IS DISTINCT FROM caller`, `0 ≤ ms ≤ 60000`. `latency_ms` parsed as `i64` so out-of-range values are ignored, not `422`.

**Limiter in memory**: one `core` instance in `compose.yaml`, same choice as `identity` (AD-25). Recorded as a limit for scaling.

**Tests split**: `api.rs` is 907 lines; a shared `support` module (like `gateway/tests`) avoids a second copy of the harness.

## Verification

**Commands:**
- `docker compose -f compose.test.yaml up -d --wait` -- expected: postgres and nats healthy.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test -p core -p common` -- expected: all green.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test --workspace` -- expected: all green.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: no warning.

**Manual checks (if no CLI):**
- Story "Verify" scenario on the `compose` stack with `curl` and two `websocat`.
- Read every SQL that selects `content`: each reads the stored column, which is `NULL` for `deleted` (CHECK constraint); every `seq` change sits after `Pair::lock` in the same tx.
