---
title: 'Backend : compte supprimé et export dans core'
type: feature
ticket: '4'
created: '2026-12-11'
status: done
baseline_revision: '9664f1a1c5430eb7bc6d5ebdad37f19fefb8750e'
route: full
route_source: pinned
risk: high
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 1
context:
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/tickets/story-backend-compte-supprime-et-export-dans-core.md
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md
  - docs/adr/ADR-0005-consommateur-sans-perte.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E02-REQ-38, E02-REQ-39, E02-REQ-40, E02-REQ-41, E01-REQ-36, E01-REQ-42

**Problem:** `core` ignores `identity.user.deleted` and `identity.export.requested`. A deleted account stays identifiable in `core`: author of its messages, friendships, blocks, read markers. An export holds nothing from `core`.

**Approach:** The `core` durable on `IDENTITY` gains both subjects. On `identity.user.deleted`, `core` anonymizes the account in one transaction (AD-34): author set to `null`, relations deleted, profile copy emptied and marked deleted, no frame delivered. On `identity.export.requested`, `core` writes `core.friendships`, `core.blocks` and `core.messages` to the `export-parts` bucket and publishes `core.export.part_ready` through its outbox. `identity` expects the three `core.*` parts and consumes `core.export.part_ready` from the `CORE` stream.

## Boundaries & Constraints

**Always:** `INV-7`; AD-28, AD-34; ADR-0005. One transaction per event, with `profile_copies` of the account taken `FOR UPDATE` before any other step. Every `core` write keeps `lock_actor` (`FOR SHARE`, `deleted_at` → `403 dm_refused`). Message content kept. An event replayed has one effect, and a part rewritten keeps the same object name. After deletion, the only remaining `core` row that holds the account id is its tombstone in `profile_copies` (no username, no avatar, `deleted_at` set).

**Decision (2026-12-11, porteur du produit):** a late write by a deleted account to its old DM answers `404 not_found`, as INV-2 checks participation first and the account no longer sits in `dm_pairs`. Paths without a conversation (`POST /dms`, friend requests, blocks) answer `403 dm_refused` through `lock_actor`. The send path is not changed.

**Never:** a frame on deletion; changes to the anonymization or export of `identity` and `media` (E01 stories 9, 10, 12); changes to the ZIP format; "Utilisateur supprimé" display (story 2.8); the load test (story 2.5); a new crate.

## I/O & Edge-Case Matrix

A and B are friends with a DM; C is a third user. "Delete A" = `identity.user.deleted {user_id: A}` processed by `core`.

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E02-REQ-38, 39 | Messages kept | A and B exchanged; delete A | B reads `/messages` and `/changes`: A's messages with `author_id: null`, content unchanged | — |
| E02-REQ-38 | Survivor's DM | delete A; B `GET /conversations` | DM listed, `peer.user_id: null`, `peer.username: null` | — |
| E02-REQ-40 | Relations erased | A has friendships, pending requests, blocks set and received, read markers, latency samples | no row with A's id in `friendships`, `blocks`, `read_markers`, `latency_samples`, `dm_pairs`, `messages.author_id`; B `GET /friends` without A | — |
| AD-34 | Profile copy | delete A | `username` and `avatar_file_id` null, `deleted_at` set | — |
| AD-34 | Concurrent write | A sends while deletion runs | no message left with `author_id = A`; the send got `201` or a refusal | — |
| AD-34 | Late write | A sends to the old DM after deletion; A calls `POST /dms` | — | old DM: `404 not_found` (INV-2 first); `POST /dms`: `403 dm_refused` |
| AD-34 | Late profile | `identity.profile.updated` of A replayed after deletion | copy stays empty | — |
| AD-34 | No delivery | delete A | no frame to B or C | — |
| ADR-0005 | Replay | same `identity.user.deleted` twice | one effect, no error | — |
| E02-REQ-41 | Parts | `identity.export.requested {export_id, user_id: B}` | three objects `<export_id>/core.*.csv` in `export-parts`; three `core.export.part_ready` in `outbox_events` | — |
| E02-REQ-41 | Written messages | B wrote 3 messages, A 2 in their DM | `core.messages` of B: 3 rows | — |
| E01-REQ-36 | Parts expected | `identity`, `media` and two `core.*` parts recorded, then the third `core.*` | export `assembling` only after the third `core.*` part | unknown part: noted nowhere |

</frozen-after-approval>

## Code Map

- `services/core/src/main.rs:42-51` -- consumer `core` on `IDENTITY` filtered on `identity.profile.updated` only; handler `profiles::Handler`. Add both subjects, the bucket (`common::export::ensure_bucket`), the new handler; drop the "Story 2.4" comment.
- `services/core/src/profiles.rs:22-50` -- `Handler` upsert (already ignores a copy with `deleted_at`). Keep the SQL, move it to a function called by the new handler. `lock_actor:54` unchanged.
- `services/core/src/conversations.rs:50-70,189-196` -- `Access::of` and `list_conversations` already handle a `null` column of `dm_pairs`. Do not change.
- `crates/common/src/export.rs` -- `BUCKET`, `ensure_bucket`, `object_name`, `put_part`, `csv`, `read_part`. Reuse.
- `crates/common/src/outbox.rs` -- `outbox::write(tx, subject, data)`. Reuse.
- `crates/common/src/consumer.rs:268` -- `open` calls `create_consumer`. In `async-nats` 0.53.0 it is `ConsumerAction::CreateOrUpdate` (`jetstream/context.rs:1465`): the existing durable takes the new filter. No change; prove it by a test.
- `services/media/src/events.rs:110` -- `export_requested`: put the object in `handle`, then `outbox::write` of `part_ready` in the same tx. Template for `core`.
- `services/identity/src/exports.rs:60-75` -- date format `to_char(... AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"')` and `text_rows`. Mirror for the CSV.
- `services/identity/src/events.rs:61` -- arm `"media.export.part_ready"`; same payload for `core.export.part_ready`.
- `services/identity/src/config.rs:144` -- default `EXPORT_PARTS`; `compose.yaml` does not set it.
- `services/identity/src/main.rs:56-70` -- consumer `identity` on `MEDIA`. A consumer belongs to one stream: add a second `consumer::run` on `CORE`.
- `services/identity/tests/api.rs:1881,1950,2043-2104` -- handler built from `config.export_parts`; `media_part` helper; tests counting parts until `assembling`.
- `services/core/tests/support/mod.rs:195` -- `feed` calls `consumer::process(&pool, &profiles::Handler, ...)`. Switch to the new handler; `Core` keeps the bucket.
- `services/core/src/blocks.rs:61-66`, `friends.rs:257-270`, `conversations.rs:141-146` -- writers that INSERT a row naming another user (`blocks`, new `friendships` row, `dm_pairs`) check the target by plain read (`is_known`, `find_by_username`, `friends`). An uncommitted INSERT escapes the consumer's `DELETE`/`UPDATE`. Add the target lock here (Design Notes, "Target lock"). UPDATEs of existing rows (accept, refuse, remove) need nothing: the consumer waits on the row lock.

## Tasks & Acceptance

**Execution:**
- [x] `services/core/src/events.rs` -- `Handler { store: ObjectStore }`, `Done = ()`; dispatch on `envelope.kind` to `profiles::apply_update`, `deletion::anonymize`, `exports::write_parts`; other subject: `Ok(())`.
- [x] `services/core/src/deletion.rs` -- `anonymize(tx, user_id)` per Design Notes.
- [x] `services/core/src/exports.rs` -- `write_parts(tx, store, export_id, user_id)` per Design Notes.
- [x] `services/core/src/profiles.rs`, `lib.rs`, `main.rs` -- `Handler` replaced by `apply_update`; new modules; durable filter with three subjects; bucket opened at startup.
- [x] `crates/common/src/consumer.rs` -- test (test NATS): a durable created with one filter, then `open` with two filters, has two filters.
- [x] `services/identity/src/config.rs`, `events.rs`, `main.rs` -- default `EXPORT_PARTS` adds `core.friendships,core.blocks,core.messages`; arm `"media.export.part_ready" | "core.export.part_ready"`; `Handler` derives `Clone`; second consumer `identity` on `CORE`, filter `core.export.part_ready`.
- [x] `services/identity/tests/api.rs` -- existing export tests feed the three `core.*` parts where they expect `assembling`; new test: export `assembling` only after the third `core.*` part.
- [x] `services/core/tests/support/mod.rs`, `services/core/tests/deletion.rs`, `services/core/tests/exports.rs` -- one test per core row of the I/O Matrix and of the story Verification table; the privacy check is one SQL query over every column that holds a user id.
- [x] `services/core/src/profiles.rs`, `blocks.rs`, `friends.rs`, `conversations.rs` -- `lock_target` and its three call sites (Design Notes, "Target lock").
- [x] `services/core/tests/deletion.rs` -- target race test: open a tx, run `deletion::anonymize` in it without commit; meanwhile spawn B `PUT /blocks/A`, D `POST /friend-requests {username of A}`, B `POST /dms {A}`; commit; await the three; then `leftovers(A) = 0`, and each answer is `404 not_found` (block, request) or `403 dm_refused` (DM). Fails on the pass-1 code.

**Acceptance Criteria:**
- WHEN `core` processes `identity.user.deleted`, `core` shall apply every anonymization step or none (one transaction).
- WHEN `core` processes `identity.export.requested` twice, `core` shall write the same three objects and keep one effect per event.
- WHEN `core` writes the `core.messages` part, `core` shall include only rows whose `author_id` is the requester.

## Implementation Notes

- Loop 1: pass-1 diff re-applied, `lock_target` added in `blocks.rs`, `friends.rs`, `conversations.rs`.
- Race test `writers_targeting_the_account_wait_for_the_deletion`: the three writers run together through `tokio::join!` (sequential writers reached the deletion only after its commit). Proven red without `lock_target` (`deletion.rs:262`, `204` instead of `404`), green with it.
- `identity` tests adapted to six expected parts: `completeness_writes_parts_ready_once_even_for_simultaneous_parts`, `stored_zip_makes_the_export_ready_sends_the_mail_and_clears_parts`, `unknown_part_or_export_is_noted_nowhere` (unknown part is now `core.unknown`).
- Verification after loop 1: `cargo test --workspace` 213 passed, clippy and fmt clean.
- Pass-2 patches: `probe.rs` takes `lock_actor` in a tx (deleted actor: `204`, nothing stored), test `latency_sample_of_the_account_waits_for_the_deletion`; `exports.rs` test contents made non-hex. Final verification: 214 passed, clippy and fmt clean.

## Plan Change Log

**Loop 1 (2026-12-11).** Trigger: review finding "a writer targeting the deleted account can leave a row with its id" (blocks, new friend request, `POST /dms`). Amended: Code Map (writers' target check), Tasks (`lock_target`, race test), Design Notes ("Target lock"). Known-bad state avoided: a `blocks`, `friendships` or `dm_pairs` row naming A committed after a successful anonymization (breaks the Always rule "only the tombstone remains", E02-REQ-40). KEEP: the whole pass-1 diff, saved at `/tmp/claude-1000/-home-antonin-Bureau-ING3-microservices-projet-archi-microservice/a897647b-8bf7-4044-9b0d-8c114ffaa067/scratchpad/keep-2-4-pass1.patch`; it was green (212 tests, clippy, fmt). Re-apply it with `git apply`, then add only the target lock and the race test.

## Review Triage Log

Pass 1 (lens `quick`): high 0, medium 1, low 2, false 0, maybe-false 0.

| Finding | Verdict | Route | Evidence / action |
|---|---|---|---|
| Writer targeting deleted A (`PUT /blocks/A`, friend request to A, `POST /dms` to A) can commit a row with A's id after the anonymization | medium | bad_plan | Real: `blocks.rs:65` `is_known` and `conversations.rs:145` `friends` are plain reads; under READ COMMITTED the consumer's `DELETE` does not see an uncommitted INSERT and does not wait for it. Plan only ordered the actor's locks. Loopback 1. |
| No test runs a third party's write against A during the deletion; the concurrent send test is sequential per round | low | bad_plan (same root cause) | Real for the target side; grouped with the finding above: the race test is added by loop 1. The actor side (A's send) is guarded by `lock_actor` from story 2.1, unchanged. |
| Story Verification table expects `403 dm_refused` for A's late send; the test checks `404` | low | defer | Code follows the decision of 2026-12-11 in the frozen block. The ticket file is not written by `bmad-build`; the story line goes to `deferred-work.md` for Sofia. |

Pass 2 (lens `quick`, after loop 1): high 0, medium 2, low 4, false 0, maybe-false 0.

| Finding | Verdict | Route | Evidence / action |
|---|---|---|---|
| `probe.rs:96` `POST /latency-samples` by A during the anonymization can commit a `latency_samples` row with `recipient_id = A` | medium | patch | Real: single `INSERT ... SELECT ... JOIN dm_pairs` on the pool, no tx, no `lock_actor`; it reads the old `dm_pairs` row without waiting, and the consumer's `DELETE` already ran. Fix: tx + `lock_actor(me)` before the INSERT; deleted actor → `204`, samples ignored silently (contract). |
| `tests/exports.rs:68` `!messages.contains("a0")` matches hex of the random `conversation_id` UUID about one run in ten | medium | patch | Real: every CSV row starts with a UUID v7 in hex. Flaky test for developers. Fix: message contents with non-hex letters, checked per row. |
| `tests/deletion.rs` concurrent send test: sends are sequential, deletion may not overlap a send | low | reject | carried from pass 1 (row 2). The actor side is guarded by `lock_actor` (`FOR SHARE` vs the consumer's `FOR UPDATE`, story 2.1); the late-write test proves the deleted actor is refused. A stronger test needs a held lock harness, more than a direct correction. |
| Race test relies on `sleep(500ms)`; on a slow host it could pass without racing | low | reject | Real but the failure mode is a vacuous pass, not a false failure; proven red without `lock_target` on this host (Implementation Notes). Asserting a waiting backend (`pg_locks`) adds a probe loop, more than a direct correction. |
| No test sends an unexpected part through `core.export.part_ready` | low | reject | Both subjects share one arm and `record_part`; the subject only selects the arm (`identity/src/events.rs:62`). Coverage gap without a reachable defect. |
| `core.friendships` part has no direction column (`requester_id`) | low | reject | The code matches `contract.yaml` `export_parts` ("other user id, status, dates") and the Design Notes. Adding a column changes the contract: an architecture change, out of this build. Reported to the user. |

## Design Notes

**Anonymize** (one tx, the consumer's): `INSERT INTO profile_copies (user_id) ... ON CONFLICT DO NOTHING`, then `SELECT ... FOR UPDATE`; then `DELETE FROM friendships WHERE user_low = $1 OR user_high = $1`; `DELETE FROM blocks WHERE blocker_id = $1 OR blocked_id = $1`; `DELETE FROM read_markers WHERE user_id = $1`; `DELETE FROM latency_samples WHERE recipient_id = $1`; `UPDATE messages SET author_id = NULL WHERE author_id = $1`; `UPDATE dm_pairs SET user_low = NULL WHERE user_low = $1`, same for `user_high`; `UPDATE profile_copies SET username = NULL, avatar_file_id = NULL, deleted_at = COALESCE(deleted_at, now())`. `latency_samples` is not in the arch-epic list, but `recipient_id` is a user id, and AD-34 requires each table linked to a user: delete its rows. Lock order: the consumer takes only the profile row lock then row locks; writers take the pair lock then `FOR SHARE`. A deadlock fails the tx and the consumer retries (ADR-0005).

**Target lock.** `profiles::lock_target(tx, user_id)`: `INSERT INTO profile_copies (user_id) ... ON CONFLICT DO NOTHING`, then `SELECT ... FOR SHARE`; no error of its own. Called after the pair lock and `lock_actor`, before the target check, in `block`, in the friend request (on the id found by pseudo; then re-check the target, deleted → `404 not_found`), and in `open_dm`. A writer that reaches it during the anonymization waits for the consumer's commit, then its existing check reads the committed state (A deleted: `is_known` false, pseudo absent, no friendship). Lock cycle: none, the consumer never takes a pair lock. Two writers on the same pair already serialize on the pair lock. In the friend request, keep the existing `Pair::new(me, me)` branch for an unknown pseudo.

**Export parts** (CSV via `export::csv`, dates UTC as `identity`):
- `core.friendships`: `user_id` (the other user), `status`, `created_at`, `updated_at`; every row of the user.
- `core.blocks`: `user_id` (blocked), `created_at`; rows where the user is `blocker_id`.
- `core.messages`: `conversation_id`, `seq`, `state`, `content`, `created_at`, `edited_at`, `deleted_at`; `author_id = user`, ordered by `conversation_id, seq`. A deleted message keeps its row with empty content.

Read through the consumer tx, `put_part` each object, then `outbox::write(tx, "core.export.part_ready", {export_id, part, object_name})` three times. Replay: same names, same events; `identity` notes a part once.

## Verification

**Commands:**
- `docker compose -f compose.test.yaml up -d --wait` -- expected: postgres and nats healthy.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test --workspace` -- expected: all green.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: no warning.

**Manual checks (if no CLI):**
- Story "Verify" scenario on the `compose` stack with `curl`: deletion, then B's export ZIP holds `core.friendships`, `core.blocks`, `core.messages`.
