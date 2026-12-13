---
title: 'Backend : « vu » et « en train d''écrire »'
type: feature
ticket: '3'
created: '2026-12-10'
status: done
baseline_revision: '5f18e1f94f96220b75067f6338145262e183dd70'
route: full
route_source: pinned
risk: medium
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/tickets/story-backend-vu-et-en-train-d-ecrire.md
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E02-REQ-33, E02-REQ-34, E02-REQ-35

**Problem:** A DM has no read position and no typing signal. A friend cannot see "seen" under messages, nor "typing" while the other types.

**Approach:** `core` stores a monotonic read position per participant (`read_markers`, AD-33), serves `PUT /conversations/{id}/read-marker`, adds `read_markers` to `GET /conversations`, and delivers `read_marker.updated`. `gateway` accepts a client `typing` frame, throttles it per connection, and publishes `gateway.typing.started` on NATS core; `core` checks access and friendship, then delivers `typing.started` to the peer (AD-32). Neither signal touches `seq` (AD-29).

## Boundaries & Constraints

**Always:** `INV-1`, `INV-2`, `INV-5`; AD-29, AD-32, AD-33. Read-marker route checks participation first (`Access::load`, `404 not_found`). Stored position = `GREATEST(old, LEAST(submitted, conversation seq))`, written under the pair lock of story 2.1 in one tx; `conversations.seq` never changes on this path. Frames leave after commit; a failed publish logs `warn`, the HTTP answer stays (AD-30). The peer gets `read_marker.updated`, a `read_markers` entry, or `typing.started` only with an accepted friendship (a block ends the friendship, AD-31). `gateway` never checks the conversation (AD-32).

**Never:** clearing the typing indicator after 5 s or on message arrival (E02-REQ-36, 37: client, story 2.8). Deleting read markers on account deletion, export (story 2.4). Changing `activity` handling or presence computation in `gateway` (E01). Changing the send/edit/delete path of story 2.2. Unread counters (E08). New crates.

## I/O & Edge-Case Matrix

A and B are friends unless stated; C is a third user; DM A–B has conversation `seq` 7.

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E02-REQ-33 | Set position | B `PUT /read-marker {seq: 5}` | `204`; `read_marker.updated {conversation_id, user_id: B, last_read_seq: 5}` to A and B; conversation `seq` still 7 | — |
| E02-REQ-34 | No step back | B sets 5, then 3 | position 5; second call `204`, no frame | — |
| E02-REQ-33 | Bound | B sets 999 | position 7 | — |
| E02-REQ-33 | Not friends | A removes B (or blocks B), B sets 5 | `204`; frame to B only | — |
| E02-REQ-33 | List | A `GET /conversations` | `read_markers` holds A's entry, and B's entry only while friends; no row stored: no entry | — |
| INV-2 | Third party | C `PUT` on A–B DM; unknown or malformed id | — | `404 not_found` |
| — | Bad body | `seq` missing, not an integer, or negative | — | `422 validation_failed` |
| E02-REQ-35 | Typing | `gateway.typing.started {user_id: B, conversation_id}` | `typing.started {conversation_id, user_id: B}` to A only; `seq` unchanged | — |
| E02-REQ-35, INV-5 | Typing refused | signal from C; from B after removal or block; unknown conversation; unreadable payload | no delivery | unreadable: `warn` |
| — | Gateway frame | `{"type":"typing","data":{"conversation_id":X}}` on a ready socket | one `gateway.typing.started {user_id, conversation_id: X}` | — |
| — | Throttle | two `typing` frames within 1 s on one connection | one publication; next accepted 3 s after the last published one | missing or invalid `conversation_id`: frame ignored, throttle untouched |

</frozen-after-approval>

## Code Map

- `services/core/src/conversations.rs` -- `Access::load` (404 rule), `friends(tx, pair)`, `list_conversations` (add `read_markers`). Split `Access::load` into parse + `Access::of(pool, Uuid, me)` so the typing subscriber reuses it.
- `services/core/src/messages.rs:69` -- `begin` (pool tx, pair lock, `lock_actor`); make `pub(crate)` and reuse. Do not touch send/edit/delete.
- `services/core/src/delivery.rs` -- `Deliveries::push/publish`; reuse.
- `services/core/src/presence.rs:296` -- `run_subscriber` loop shape (queue group, resubscribe after 5 s, `warn` on unreadable payload). Mirror it for typing.
- `services/core/src/main.rs:391`, `lib.rs` -- spawn the typing subscriber with group `core`; merge new routes.
- `services/core/tests/support/mod.rs:103-145` -- `Core` spawns `presence::run_subscriber` with a per-test group and aborts it on `Drop`; do the same for typing. `Frames::next/none`, `make_friends`, `call` exist.
- `services/gateway/src/ws.rs:41,148` -- `ClientFrame { kind }`, `serve` loop: only `activity` handled. Add `typing` here.
- `services/gateway/src/config.rs` -- add `typing_min_interval` (env `TYPING_MIN_INTERVAL_SECONDS`, default 3), carried in `AppState`.
- `services/gateway/tests/support/mod.rs:304` -- `activity(ws)` frame helper; add `typing(ws, id)` beside it.

## Tasks & Acceptance

**Execution:**
- [x] `services/core/migrations/0009_read_markers.sql` -- `read_markers (conversation_id FK conversations, user_id uuid, last_read_seq bigint NOT NULL CHECK (>= 0), updated_at timestamptz NOT NULL DEFAULT now(), PK (conversation_id, user_id))`; index on `user_id` (story 2.4 deletes by user).
- [x] `services/core/src/signals.rs` -- `PUT /conversations/{conversation_id}/read-marker`; `run_typing_subscriber(nats, pool, group)` on `gateway.typing.started`.
- [x] `services/core/src/conversations.rs` -- `Access::of`; `read_markers` in each summary.
- [x] `services/core/src/messages.rs`, `lib.rs`, `main.rs` -- `begin` `pub(crate)`; `pub mod signals`; merge routes; spawn subscriber.
- [x] `services/core/tests/support/mod.rs`, `services/core/tests/signals.rs` -- spawn typing subscriber per test; one test per core row of the I/O Matrix and per core row of the story Verification table; `seq` unchanged checked by SQL.
- [x] `services/gateway/src/ws.rs`, `config.rs`, `state.rs`, `lib.rs` -- parse `typing`, throttle per connection, publish `gateway.typing.started` (const subject in `lib.rs`).
- [x] `services/gateway/tests/support/mod.rs`, `services/gateway/tests/ws.rs` -- throttle test (two frames in 1 s, one publication), invalid-id test.

**Acceptance Criteria:**
- WHEN `core` records a read position or delivers `typing.started`, `core` shall leave `conversations.seq` unchanged (AD-29).
- WHEN `read_marker.updated` publication fails after commit, `core` shall log `warn` and keep the `204`.
- WHEN `gateway` receives a `typing` frame, `gateway` shall leave presence and `activity` state unchanged.

## Implementation Notes

- `set_read_marker` reads the body as `Bytes` instead of `ApiJson`: an extractor would answer `422` before `Access::load`, and INV-2 needs `404` first. `messages.rs` (`parse_body`) does the same.
- `services/core/tests/messages.rs` (story 2.2) asserted that `read_markers` was absent; it now expects `[]`, as the contract adds the field.
- After implementation: the gateway throttle test also checks that a frame passes again after 3 s; the core typing test also covers a block; `cargo fmt`.

## Plan Change Log

## Review Triage Log

Pass 1 (lens `quick`): high 0, medium 0, low 5, false 2, maybe-false 0.

| Finding | Verdict | Route | Evidence / action |
|---|---|---|---|
| `tests/signals.rs` block case puts seq 0 in an empty DM: no frame can be sent, `none(a)` proves nothing | low | patch | Real: `new = 0 = old`, so `new > old` is false. Fix: one message in `conv2` before the block, then C puts 1, frame to C only. |
| `signals.rs` reads `Bytes` instead of `ApiJson` (Design Notes) | false | reject | `ApiJson` as an extractor runs before the handler and would answer `422` to a third party before the `404` that INV-2 requires; `messages.rs::parse_body` follows the same rule. `from_slice` ignores `Content-Type`, so the answer stays `422 validation_failed`. |
| `contract.yaml` `read-marker` route lists no `422` | false | reject | `contract.yaml` line 22: `validation_failed (422)` comes from the E01 contract and applies to every route. |
| `deliver_typing` drops a database error from `Access::of` without `warn` | low | reject | Rare (database down), and the fix adds a branch on the `Problem` code. Plan: silent drop. |
| `ws.rs` `typing` arms the throttle before `publish`; a failed publish consumes the 3 s window | low | reject | The throttle bounds the client's rate (AD-32), whatever the publish result. A failed publish means NATS is down; a retry would fail too. |
| `ws.rs` `publish(...).await` in the `select!` branch can stall outbound frames | low | reject | `async_nats` `publish` only queues into the client buffer; it waits only when the buffer is full, i.e. when NATS is down, and outbound deliveries also come from NATS then. |
| No test for a failed `read_marker.updated` publication, nor for presence untouched by `typing` | low | reject | `Deliveries::publish` only logs (same verdict as stories 2.1 and 2.2). The `typing` branch never calls `registry`: checked by reading `ws.rs`. |

## Design Notes

**Read marker** (caller B): `Access::load` → `404`; `ApiJson<{seq: i64}>`, `seq < 0` → `422 validation_failed` field `seq`; `messages::begin` (pair lock, actor lock); `SELECT last_read_seq … FOR UPDATE` (old, default 0); upsert `last_read_seq = GREATEST(old, LEAST($seq, (SELECT seq FROM conversations WHERE id = $c)))`, `updated_at = now()`; friendship via `friends`; commit. Frame only when the value grew: to B always, to A only if friends. `204`.

**List:** one extra query `SELECT conversation_id, user_id, last_read_seq FROM read_markers WHERE conversation_id = ANY($1)`, plus an `accepted` flag per row of the main query (`EXISTS` on `friendships` for the pair). Keep own entry; keep peer entry only if flag.

**Typing in core:** queue group like presence (one instance handles each signal). Payload `{user_id, conversation_id}`; `Access::of` error or `other` `None` → drop silently; `friends` false → drop. Deliver to `other` only. Read only: no pair lock.

**Gateway:** `ClientFrame { kind, data: Option<Value> }`. In `serve`, `last_typing: Option<Instant>` local to the connection. `typing` with a valid `data.conversation_id` and `last_typing` absent or older than the interval → set, publish `{user_id, conversation_id}`; publish error → `warn`. `activity` path unchanged.

## Verification

**Commands:**
- `docker compose -f compose.test.yaml up -d --wait` -- expected: postgres and nats healthy.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test --workspace` -- expected: all green.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: no warning.

**Manual checks (if no CLI):**
- Story "Verify" scenario on the `compose` stack with `curl` and two `websocat`.
