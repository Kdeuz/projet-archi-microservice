---
title: "Backend : compte supprimé et export dans les groupes"
type: feature
ticket: '5'
created: '2026-12-14'
status: built
baseline_revision: '20509fd4165ba3de4cd55c3cee5b6e0a2b88085b'
route: full
route_source: pinned
risk: high
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-groupes-prives/tickets/story-backend-compte-supprime-et-export-dans-les-groupes.md
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md
  - docs/adr/ADR-0005-consommateur-sans-perte.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E03-REQ-41, E03-REQ-42, E03-REQ-43, E01-REQ-36, E01-REQ-42, INV-7, INV-8

**Problem:** `deletion::anonymize` ignores groups: the deleted account stays in `members`, keeps admin rights, and its id stays in `audit_log`. `core` writes no `core.memberships` export part and `identity` does not expect one.

**Approach:** `anonymize` locks the account's spaces by ascending `id`, then `profile_copies`, removes every `members` row with the story-3 succession and empty-group rules, replaces the account id in `audit_log` by one random pseudonym, and delivers `member.left` then `space.updated` after commit. `exports::write_parts` writes a fourth part `core.memberships`, and `identity` lists it in its default `EXPORT_PARTS`.

## Boundaries & Constraints

**Always:** `INV-7`, `INV-8`; AD-11, AD-34 amended, AD-39, AD-42; ADR-0005. The handler stays one transaction with `processed_events`; frames leave from `after_commit`, never from `handle`. The pseudonym is drawn per processing, used in that transaction only, and never stored, logged or derivable from the account id. A group's `details` never carries a user id. Replay finds no `members` row and no `audit_log` row of the account: no change, no frame.

**Never:** Any new `audit_log` row for a departure or succession. Change to MP anonymisation, relation erasure, or the parts `core.friendships`, `core.blocks`; change to the `messages.author_id = NULL` statement. The export screen (story 1.11). A route or read of `audit_log` (E05). New crates. A schema migration (`audit_log` already grants `UPDATE`).

## I/O & Edge-Case Matrix

A, B, C members of group G (A admin, joined first, B before C), D excluded earlier by A, F a second group.

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E03-REQ-41 | Member in two groups | A (non-admin of F) deleted | no `members` row of A; `member.left` to the remaining members of each group | — |
| E03-REQ-41 | Admin succession | A admin of G with B, C deleted | `groups.admin_id` = B (oldest `joined_at`, then smallest `user_id`); `space.updated` to B and C after `member.left`; no new `audit_log` row | — |
| E03-REQ-41 | Last member | A alone in G with icon I | G, its conversation and messages gone; `core.file.released` for I; no frame | — |
| E03-REQ-42 | Pseudonym | A had removed a message and excluded D | those rows: `actor_id` equals one same UUID, `target_user_id` too; A's id in no `audit_log` row; the UUID differs from A's and appears in no other table | — |
| E01-REQ-42 | Group messages | A wrote messages in G | B reads them; `author_id` `null` | — |
| INV-7 | Lock order | A's deletion concurrent with A sending in G | no deadlock; final message has `author_id` `null` | — |
| E03-REQ-41 | Replay | same event twice | second run changes nothing, delivers nothing | — |
| E03-REQ-43, E01-REQ-36 | Export of B | B in G (nickname "bob", admin) and F (no name) | `core.memberships` CSV: `space_id, kind, name, nickname, is_admin, joined_at`, one row per space, ordered by `joined_at, space_id`; empty cell for null | — |
| E03-REQ-43 | Group messages in export | B wrote in G | rows of G in `core.messages` | — |
| E03-REQ-43 | Expected part | default `EXPORT_PARTS` | contains `core.memberships` | — |

</frozen-after-approval>

## Code Map

- `services/core/src/deletion.rs:16-40` -- `anonymize`: today inserts and locks `profile_copies`, then erases. Reorder: space locks first; add member removal and audit pseudonymisation; return `Deliveries`.
- `services/core/src/events.rs:13-28` -- `Handler { store }`, `type Done = ()`. Add `nats: async_nats::Client`; `Done = Deliveries`; `after_commit` publishes. Other arms return `Deliveries::default()`.
- `services/core/src/delivery.rs` -- `Deliveries` (private `Vec<(Uuid, Value)>`): derive `Serialize, Deserialize` so it can be a `Done` (the consumer persists `Done` in `pending_effects`, `0002_pending_effects.sql`).
- `services/core/src/members.rs:219-315` -- `leave`: tail from `DELETE FROM members` to the deliveries is the departure logic. Extract `pub(crate) async fn remove_member(tx, space_id, user, successor: Option<Uuid>, deliveries: &mut Deliveries) -> Result<bool /*was_admin*/, Problem>` (delete row, empty group → `core.file.released` for icon/background + `DELETE FROM spaces`, else succession, `member.left`, `space.updated`); `leave` keeps its checks and `space.removed`.
- `services/core/src/spaces.rs:284-302` -- `member_ids`, `space_json`, `push_space_updated`: reuse.
- `services/core/src/main.rs:57` -- builds `events::Handler { store }`; pass `nats.clone()`. `services/core/tests/support/mod.rs:226` builds it too.
- `services/core/src/audit.rs` -- write path only; add `pseudonymize(tx, user) -> Result<()>` (`UPDATE … SET actor_id = $2 WHERE actor_id = $1`, same for `target_user_id`). Trigger `audit_log_append_only` blocks only `DELETE`/`TRUNCATE`.
- `services/core/src/exports.rs:33-107` -- `write_parts`: add the fourth query and part; `core.messages` already selects by `author_id` (covers groups). Update header comment and `.bind`/loop only.
- `services/identity/src/config.rs:146` -- default `EXPORT_PARTS`: append `core.memberships`. `services/identity/tests/api.rs:1966` `CORE_PARTS`: add it.
- Tests: `services/core/tests/deletion.rs` (`leftovers`, `deletion_delivers_no_frame` stays for MPs), `exports.rs`, `members.rs` helpers for groups, `tests/support/mod.rs` (`process`, `delete_account`, `event`).

## Tasks & Acceptance

**Execution:**
- [x] `services/core/src/delivery.rs`, `events.rs`, `main.rs`, `tests/support/mod.rs` -- `Deliveries` serializable; handler holds `nats`, `Done = Deliveries`, `after_commit` publishes -- frames after commit
- [x] `services/core/src/members.rs` -- extract `remove_member` from `leave`, behaviour unchanged -- one departure rule (E03-REQ-41)
- [x] `services/core/src/audit.rs` -- `pseudonymize` -- E03-REQ-42
- [x] `services/core/src/deletion.rs` -- lock spaces by `id` then `profile_copies`; `remove_member` per space; pseudonymize; return deliveries -- E03-REQ-41, 42, E01-REQ-42
- [x] `services/core/src/exports.rs`, `services/identity/src/config.rs` -- `core.memberships` part and default expected part -- E03-REQ-43, E01-REQ-36
- [x] `services/core/tests/*`, `services/identity/tests/api.rs` -- one test per matrix row, including a concurrent send/deletion run and a replay; grep of A's id over `audit_log` -- every row

**Acceptance Criteria:**
- E03-REQ-41: WHEN `core` processes `identity.user.deleted`, `core` shall lock the account's spaces by ascending `id`, then `profile_copies`, and delete every `members` row of the account with succession and empty-group deletion.
- E03-REQ-41: WHEN `core` has committed the processing, `core` shall deliver `member.left` then `space.updated` to the remaining members, and write no `audit_log` row.
- E03-REQ-42: WHEN `core` processes `identity.user.deleted`, `core` shall replace the account id in `actor_id` and `target_user_id` by one random UUID kept nowhere.
- E01-REQ-42: WHEN `core` processes `identity.user.deleted`, `core` shall keep group messages with `author_id` `null`.
- E03-REQ-43, E01-REQ-36: WHEN `core` processes `identity.export.requested`, `core` shall write `core.memberships`, one row per space of the user.
- E03-REQ-43: WHEN `identity` is configured by default, `identity` shall expect `core.memberships`.

## Implementation Notes

## Plan Change Log

## Review Triage Log

Pass 1 (quick) : 0 high, 1 medium, 4 low retained, 1 rejected.

| # | Verdict | Route | Evidence |
|---|---------|-------|----------|
| 1 | medium | patch | `deletion.rs`: the space list is read before the `profile_copies` lock. An add of A into another space committed between the two survives (INV-7). Fix: after the `profile_copies` lock, re-read `members`; a space missing from the locked list returns an error (rollback, the consumer redelivers), never a late lock (it would deadlock with a sender holding the space `FOR SHARE`). |
| 2 | low | patch | `remove_member` ignores `rows_affected`: A having left between the SELECT and the lock gives a `member.left` with no change. Fix: return without frame at 0 rows. |
| 3 | medium | patch | `replayed_group_deletion_changes_and_delivers_nothing` builds two events with distinct ids, so `processed_events` is never exercised. Fix: reuse one `Envelope`, expect `false` the second time. |
| 4 | low | patch | `memberships_part…` never asserts `is_admin = true` (matrix row: B admin of G). |
| 5 | low | patch | `(g.admin_id = m.user_id)::text` is NULL without a `groups` row; plan says `true`/`false`. `COALESCE(…, false)`. |
| 6 | low | patch | the pseudonym test checks five tables, the matrix says "no other table". Check every `public` table but `audit_log`. |

## Design Notes

- Lock query: `SELECT id FROM spaces WHERE id IN (SELECT space_id FROM members WHERE user_id = $1) ORDER BY id FOR UPDATE`. A concurrent add into another space waits on `profile_copies` held by the deletion and then finds `deleted_at`: no row survives.
- `remove_member` is shared rather than copied: `leave` and the deletion must never drift on succession or empty-group rules. The pseudonym is `Uuid::new_v4()`, a local variable of `anonymize`.
- Order of frames per space: `member.left` to every remaining member, then `space.updated` when the admin changed. `Deliveries` keeps push order.
- `core.memberships` columns, left to `bmad-build` by the arch-epic: `space_id, kind, name, nickname, is_admin, joined_at` (UTC ISO 8601, as the other parts); `is_admin` is `true` or `false`.
- Notes line of the story: after processing, a `grep` of A's id over a `core` dump finds nothing outside the anonymised `profile_copies` row (which keeps `user_id`).

## Verification

**Commands:**
- `cargo fmt --all --check` -- expected: no diff
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: no warning
- `cargo test -p core` -- expected: green, a test per matrix row
- `cargo test -p identity` -- expected: green
- `cargo test --workspace` -- expected: green (story Verify)

**Manual checks (if no CLI):**
- On the `compose` stack with `curl` and `psql`: A admin of a group with B and C removes a message, then deletes the account; B is admin, A's messages stay with `author_id` `null`, `audit_log` holds no id of A, an export of B contains `core.memberships`.
