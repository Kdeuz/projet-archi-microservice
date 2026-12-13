---
title: "Backend : retrait d'un message et journal d'audit"
type: feature
ticket: '2'
created: '2026-12-13'
status: built
baseline_revision: 'e01d223f9a8b34c5e659ad21879acd39779875b7'
route: full
route_source: pinned
risk: high
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-groupes-prives/tickets/story-backend-retrait-d-un-message-et-journal-d-audit.md
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E03-REQ-33, E03-REQ-34, E03-REQ-35, E03-REQ-36, E03-REQ-37, E03-REQ-38, INV-1, INV-2, INV-7, INV-8

**Problem:** A group admin cannot take a message down: no `removed` state, no removal route, and no audit journal exists in `core`.

**Approach:** Add state `removed` (`0012_messages_removed`) and table `audit_log` (`0013_audit_log`), and serve `POST /conversations/{id}/messages/{message_id}/removal`. One transaction erases the content, bumps `seq`, and writes the `message.removed` audit row (AD-14, AD-41, AD-42); `message.updated` reaches every member after commit. Author edit and delete refuse a removed message.

## Boundaries & Constraints

**Always:** `INV-1`, `INV-2`, `INV-7`, `INV-8`; AD-14, AD-39, AD-41, AD-42. Removal check order: `Access::load` (`404`), DM (`403 permission_denied`), then in one transaction: space `FOR SHARE`, `lock_actor`, membership (`404`), caller is `groups.admin_id` (`403 permission_denied`), message of the conversation `FOR UPDATE` (`404`), already `removed` (`204`, nothing written, no frame), `deleted` (`409 message_deleted`), `bump_seq`, `UPDATE messages`, `INSERT audit_log`, read recipients, commit, publish. Any refusal leaves `messages`, `conversations.seq` and `audit_log` unchanged. Audit `details` never holds message text, a name, a nickname or a user id. `audit_log` has no foreign key. Decision 2026-12-13 (database rights): `core` runs as the `messagerie` superuser, which bypasses privileges; `0013` creates a `BEFORE DELETE OR TRUNCATE` statement trigger on `audit_log` that raises an error, then `REVOKE DELETE, TRUNCATE, REFERENCES, TRIGGER ON audit_log FROM CURRENT_USER`, leaving `SELECT`, `INSERT`, `UPDATE`. Message JSON keeps the E02 shape (no `removed_at` field). Frames leave after commit through NATS core `delivery.<user_id>`.

**Never:** `member.excluded`, `admin.transferred`, exclusion, transfer, `0014_read_markers_cascade` (story 3.3). Space settings and images (story 3.4). Audit anonymization, export (story 3.5). Any read route for the journal (E05). Changes to the send path, `gateway`, DM behavior other than the `403` on removal. New crates.

## I/O & Edge-Case Matrix

A admin, B and C members, T stranger; `m` sent by B. "Every member" = `delivery.<A>`, `<B>`, `<C>`.

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E03-REQ-33, E03-REQ-34 | Remove | A removes `m` (`sent`); same on an `edited` message | `204`; `m` `state: removed`, `content: null`, `removed_at` set; conversation `seq` + 1 = `m.last_change_seq`; `message.updated {conversation_id, seq, message}` (`removed`, no content) to every member | — |
| INV-7 | Read after | B `GET /messages`; `GET /changes?after_seq=0` | `m` `state: removed`, `content: null` | — |
| E03-REQ-37, E03-REQ-38 | Audit row | same removal | one row: `space_id`, `actor_kind: user`, `actor_id: A`, `action: message.removed`, `target_message_id: m`, `target_user_id: null`, `details: {}` | — |
| — | Repeat | A removes `m` again | `204`; `seq` unchanged; still one row; no frame | — |
| — | Deleted | B deletes `m`, then A removes it | — | `409 message_deleted`; no row |
| E03-REQ-35, INV-1 | Not admin | B removes C's message | message unchanged; no row; no frame | `403 permission_denied` |
| — | DM | A removes a message of the A–B DM | — | `403 permission_denied` |
| INV-2 | Not member | T removes `m`; A removes an unknown, malformed or other-conversation message id | — | `404 not_found` |
| E03-REQ-36 | Frozen | B edits `m`; B deletes `m` after removal | — | `409 message_removed` each |
| INV-8 | Audit fails | audit insert forced to fail | `m` still `sent` with content; `seq` unchanged; no frame | `500` |
| — | No FK | `pg_constraint` of `audit_log` | zero foreign keys | — |
| — | Rights | `DELETE FROM audit_log`; `TRUNCATE audit_log`; owner grants in `information_schema.role_table_grants` | `DELETE` and `TRUNCATE` fail; ACL grants only `SELECT`, `INSERT`, `UPDATE` to the owner | error from the trigger |
| — | Migration | DB at version 11 with DM messages `sent`, `edited`, `deleted` | `0012`, `0013` apply; rows unchanged | — |

</frozen-after-approval>

## Code Map

- `services/core/migrations/0007_messages.sql` -- inline state CHECK (Postgres name `messages_state_check`) and `messages_deleted_content`; alter both in `0012`, never edit `0007`.
- `services/core/src/messages.rs` -- `begin` (group: space `FOR SHARE`, `lock_actor`, membership), `lock_message`, `bump_seq`, `fetch_message`, `publish`, `edit`, `delete`, `routes`. Reuse all; add the handler here.
- `services/core/src/conversations.rs` -- `Access`, `Scope`, `recipients`, `not_found`, `internal`; `message_columns` and `message_json` null the content only for `deleted`.
- `services/core/src/spaces.rs` -- group logic owner (`groups.admin_id`).
- `services/core/src/lib.rs` -- module list; `MIGRATOR`.
- `crates/common/src/error.rs` -- `ProblemCode` enum with `as_str`, `status`, `title`.
- `services/core/src/exports.rs` -- `COALESCE(content, '')`; a removed message exports empty. No change.
- `services/core/src/deletion.rs` -- `UPDATE messages SET author_id = NULL`; compatible. No change.
- `services/core/tests/groups.rs` -- `trio`, `msg_path`, `post_key`, `raw`; `support`: `Core::call/get/count/say/frames`, `Frames::next/drain/none`.
- sqlx 0.9.1: `Migrator::run_to(target, &pool)` and `run(&pool)` are public.

## Tasks & Acceptance

**Execution:**
- [x] `services/core/migrations/0012_messages_removed.sql` -- state CHECK gains `removed`; add `removed_at timestamptz`; replace `messages_deleted_content` with `messages_erased_content CHECK ((state IN ('deleted', 'removed')) = (content IS NULL))` -- AD-41.
- [x] `services/core/migrations/0013_audit_log.sql` -- table per Design Notes; index `(space_id, created_at)`; trigger function and statement trigger first, then the `REVOKE` (Always) -- AD-42, AD-14.
- [x] `crates/common/src/error.rs` -- add `PermissionDenied` (`permission_denied`, 403) and `MessageRemoved` (`message_removed`, 409), with titles.
- [x] `services/core/src/audit.rs` (new), `services/core/src/lib.rs` -- `record(conn, space_id, actor_id, action, target_user_id, target_message_id)` inserts one `actor_kind = 'user'` row with `details '{}'`; story 3.3 reuses it.
- [x] `services/core/src/spaces.rs` -- `require_admin(conn, space_id, me)`: `403 permission_denied` unless `me` is `groups.admin_id`.
- [x] `services/core/src/conversations.rs` -- `message_columns` and `message_json` null the content for `deleted` and `removed` (INV-7, defense in depth).
- [x] `services/core/src/messages.rs` -- route `POST …/messages/{message_id}/removal` and handler in the Always order; `edit` and `delete`: after the author check, `removed` answers `409 message_removed`; module doc mentions groups and removal.
- [x] `services/core/tests/removal.rs` (new) -- one `#[sqlx::test]` per matrix row; the migration row uses `#[sqlx::test(migrations = false)]`, `MIGRATOR.run_to(11, &pool)`, raw DM inserts, then `MIGRATOR.run(&pool)`; the audit-failure row adds `CHECK (false) NOT VALID` to `audit_log` before the call.

**Acceptance Criteria:**
- INV-8: WHEN `core` answers `204` to a first removal, the system shall have committed the state change and its audit row together.
- IF `core` refuses a removal, THEN the system shall leave `audit_log` unchanged and deliver no frame.
- WHEN `cargo test --workspace` runs on the test stack, the system shall pass every E02 and `groups.rs` test without edits to their assertions.

## Implementation Notes

## Plan Change Log

## Review Triage Log

Pass 1 (quick): 5 findings in 4 entries. Verdicts: high 0, medium 1, low 4, false 0, maybe-false 0. All four entries are routed to patch.

| # | Lens | Location | Finding | Verdict | Evidence | Route |
|---|---|---|---|---|---|---|
| 1 | quick | `services/core/migrations/0013_audit_log.sql` | The `REVOKE` list leaves the `MAINTAIN` privilege on the owner, so `audit_log` keeps more than `SELECT`, `INSERT` and `UPDATE`. | medium | PostgreSQL 17 added the `MAINTAIN` table privilege, and the stack runs 18.7. The owner's default ACL holds every privilege, and the four listed revokes leave `arwm`. The frozen decision states the outcome "leaving `SELECT`, `INSERT`, `UPDATE`", so only one reading exists. Fix: `REVOKE ALL`, then `GRANT SELECT, INSERT, UPDATE`. | patch |
| 2 | quick | `services/core/tests/removal.rs` `audit_log_rights_are_reduced` | `information_schema.role_table_grants` lists only the SQL-standard privileges, so the test cannot see `MAINTAIN`. | medium (grouped with 1) | Same root cause as finding 1: the plan's model of privileges left out `MAINTAIN`. Fix: assert on `aclexplode(relacl)` for the owner. | patch |
| 3 | quick | `services/core/tests/removal.rs` deleted, DM and 404 tests | These refusals never check "no frame", and the DM and 404 tests never check that `seq` is unchanged. | low | The code is correct by inspection: every refusal returns before `commit` and `publish`. The tests still leave the acceptance criterion "IF `core` refuses a removal, THEN … deliver no frame" unproven on three paths. Adding the assertions is a direct fix. | patch |
| 4 | quick | `services/core/tests/removal.rs` `removed_message_reads_without_content` | The `/changes` half matches the text "removed" anywhere in the body. It never checks `m`'s `state` or its `content: null`. | low | The matrix row (INV-7) asks for `state: removed` and `content: null`. The current oracle would pass on any body that contains that word. | patch |
| 5 | quick | `services/core/tests/removal.rs` `audit_failure_rolls_everything_back` | No assertion that `audit_log` stays empty. | low | The Always clause covers `audit_log`. The fix is one line. | patch |

## Design Notes

**`audit_log`.** `id uuid PK` (UUIDv7), `space_id uuid NOT NULL`, `actor_kind text NOT NULL CHECK (actor_kind IN ('user'))`, `actor_id uuid NOT NULL`, `action text NOT NULL CHECK (action IN ('message.removed'))`, `target_user_id uuid`, `target_message_id uuid`, `details jsonb NOT NULL DEFAULT '{}'`, `created_at timestamptz NOT NULL DEFAULT now()`. Story 3.3 widens `action`; E09 widens `actor_kind`. No foreign key, so group deletion keeps rows.

**`target_user_id` stays `NULL`** for `message.removed`: the story lists `target_message_id` only, and the message row keeps its author.

**Admin before message.** The arch-epic flow checks the admin before the message: a non-admin gets `403` whatever the message id.

**Repeat is a no-op.** Already `removed` returns `204` before `bump_seq`; the transaction rolls back with nothing written.

**Rights test.** A superuser passes `has_table_privilege` for everything, so the test reads the ACL instead: `SELECT privilege_type FROM information_schema.role_table_grants WHERE table_name = 'audit_log' AND grantee = current_user` gives exactly `SELECT`, `INSERT`, `UPDATE`.

## Verification

**Commands:**
- `docker compose -f compose.test.yaml up -d --wait` -- expected: postgres and nats healthy.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test --workspace` -- expected: all green, `services/core/tests/removal.rs` included.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: no warning.
- `cargo fmt --all -- --check` -- expected: no diff.

**Manual checks (if no CLI):**
- Story "Verify" on the `compose` stack with `curl` and two `websocat`: A removes B's message; B gets `message.updated` `removed`; `GET /messages` shows no content; B's edit gets `409 message_removed`; `psql` shows one `message.removed` row.
