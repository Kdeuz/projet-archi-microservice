---
title: "Backend : gérer les membres"
type: feature
ticket: '3'
created: '2026-12-13'
status: built
baseline_revision: '55663f7a5b0d941edd1d50837d378c42dc0fe9aa'
route: full
route_source: pinned
risk: high
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-groupes-prives/tickets/story-backend-gerer-les-membres.md
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E03-REQ-04, E03-REQ-05, E03-REQ-06, E03-REQ-07, E03-REQ-08, E03-REQ-09, E03-REQ-10, E03-REQ-11, E03-REQ-16, E03-REQ-17, E03-REQ-18, E03-REQ-19, E03-REQ-20, E03-REQ-21, E03-REQ-22, E03-REQ-23, E03-REQ-24, E03-REQ-25, E03-REQ-26, E03-REQ-37, E03-REQ-39, E03-REQ-40, E01-REQ-31, E01-REQ-33, E01-REQ-45, INV-1, INV-2, INV-8

**Problem:** A group's membership is frozen at creation: nobody can add, leave, exclude, rename themselves, transfer the admin role or list members with presence, and presence reaches friends only.

**Approach:** Serve the member routes of `contract.yaml` (`/spaces/{id}/members…`, `PATCH /groups/{id}`, `PUT /groups/{id}/admin`) under the space lock `FOR UPDATE` (AD-39), audit exclusion and transfer in the same transaction (AD-42), deliver the frames after commit, cascade group deletion to read markers (`0014`), and extend `presence::fan_out` to co-members (AD-44).

## Boundaries & Constraints

**Always:** `INV-1`, `INV-2`, `INV-8`; AD-38, AD-39, AD-40, AD-42, AD-44, AD-45. Every change of a member, the admin or a setting starts with `SELECT … FROM spaces WHERE id = $1 FOR UPDATE` (missing: `404`), then the caller's membership (`404`), before any other check or body parse. Add only: then pair lock (actor, target), `lock_actor`, `lock_target`, as `create_group`. Check order — add: self `422 cannot_target_self`, `add_policy` `403 permission_denied`, target member `409 already_member`, friendship `403 member_add_refused`, count `409 space_full`; exclude: self `422`, admin `403`, target member `404`; nickname: other target and not admin `403`, target member `404`, value `422 validation_failed`; transfer: admin `403`, target member `404`; `PATCH /groups`: admin `403`, value `422`. Frames leave after commit through `delivery.<user_id>`, recipients read in the transaction: add → `member.updated` to every member (new one included) and `space.updated` to the new one; nickname → `member.updated` to every member; leave or exclude → `member.left` to the remaining, `space.removed` to the one gone; transfer, succession, `add_policy` → `space.updated` to every (remaining) member. Audit rows: `member.excluded` and `admin.transferred`, `target_user_id` set, `details {}`; nothing for leave or succession. Any refusal writes nothing and sends no frame. Group deletion keeps `audit_log`. Presence fan-out: union of accepted friends and group co-members, no duplicate, sender excluded.

**Never:** Image release on group deletion, `PATCH /spaces/{id}`, image tickets (story 3.4). Account deletion effects, audit anonymization, export (story 3.5). System messages. Server co-members in presence (E04). Changes to the send path, `gateway`, DM behavior or `message.removed` rows. New crates.

## I/O & Edge-Case Matrix

A admin; B, C members; A friend of B, C, D, E; B and C not friends; T stranger. "Every member" = current `members` rows after commit.

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E03-REQ-08 | Add | A adds D | `201` member (no `presence`); `member.updated` to A, B, C, D; `space.updated` to D | — |
| E03-REQ-04, E03-REQ-05 | Not a friend | A adds T; A adds E after A blocks E | same body both times; no row; no frame | `403 member_add_refused` |
| E03-REQ-06 | Full | 9 members, A adds D and E concurrently | one `201`, one refusal; 10 members | `409 space_full` |
| E03-REQ-07 | Already member | A adds B | — | `409 already_member` |
| — | Self | A adds A | — | `422 cannot_target_self` |
| E03-REQ-10 | Admin only | `admin_only`, B adds his friend | — | `403 permission_denied` |
| E03-REQ-09 | Open policy | A sets `all_members`; B adds his friend | `200` space + `space.updated` to every member; then `201` | — |
| E03-REQ-16 | Policy reserved | B `PATCH /groups/{id}`; A sends a bad value | — | `403 permission_denied`; `422 validation_failed` |
| E03-REQ-11 | History | D added after 3 messages reads `/messages`, `/changes?after_seq=0` | the 3 messages | — |
| E03-REQ-17, E03-REQ-18 | Nickname | B sets his own; A sets C's; B sets `null` | `200` member; `member.updated` to every member; stored trimmed; `null` clears | — |
| E03-REQ-19 | Other's nickname | B sets C's | — | `403 permission_denied` |
| — | Bad nickname | empty after trim, 33 chars, control char | — | `422 validation_failed` |
| E03-REQ-21, E03-REQ-37 | Exclude | A excludes C | `204`; `member.left` to A, B; `space.removed` to C only; one `member.excluded` row, `target_user_id` C | — |
| INV-2, E03-REQ-23 | Lost access | C reads `/messages`, `GET /spaces/{id}`, `GET /members` | C's messages stay | `404 not_found` each |
| E03-REQ-22 | Exclude reserved | B excludes C | no row; no frame | `403 permission_denied` |
| — | Exclude self | A `DELETE /members/{A}` | — | `422 cannot_target_self` |
| — | Exclude vs send | C sends while A excludes C | message exists and C got `message.created`, or C gets `404` | — |
| E03-REQ-20 | Leave | B `DELETE /members/me` | `204`; `member.left` to A, C; `space.removed` to B; `audit_log` unchanged | — |
| E03-REQ-24, E03-REQ-37 | Transfer | A `PUT /groups/{id}/admin` B | `200` space, `admin_id` B; `space.updated` to every member; one `admin.transferred` row | — |
| — | Transfer to non-member | A transfers to T | — | `404 not_found` |
| E03-REQ-25 | Succession | A leaves, no `successor_id`; then same with `successor_id` C | oldest `joined_at` (tie: smallest `user_id`) admin; then C; `space.updated` to the remaining; no audit row | — |
| — | Bad successor | `successor_id` T or malformed | nothing changes | `422 validation_failed` |
| E03-REQ-26, E03-REQ-39 | Last members | the two last members leave concurrently | `spaces`, `groups`, `members`, conversation, messages, `read_markers`, `latency_samples` of the group gone; earlier `audit_log` rows kept | — |
| E03-REQ-40 | Members list | B `GET /members`; responder up; then no responder | each member with `username`, `nickname`, `is_admin`, `joined_at`, `presence`; `presence: null` in ≤ 3 s | — |
| E01-REQ-33 | Co-member presence | C (not B's friend) changes status; A friend and co-member of C | B gets one `presence.updated`; A gets exactly one | — |
| E01-REQ-31 | Invisible | C `offline` (chosen) | co-members get `offline` frame and `GET /members` shows `offline` | — |
| E01-REQ-45 | Former co-member | B leaves; C changes status | B gets no `presence.updated` | — |
| — | No deadlock | 50 rounds: add, exclude and two sends concurrently on one group | every answer in its expected set; no `500` | — |

</frozen-after-approval>

## Code Map

- `services/core/src/spaces.rs` -- `routes`, `require_admin`, `space_json` (format `space`), `create_group` (lock order and friendship query to reuse for add), `check_name`, `get_space` (raw id → `404`). Group settings land here.
- `services/core/src/messages.rs` -- `begin` takes `spaces … FOR SHARE` then re-reads membership: a send after an exclusion commit gets `404`; no change. `parse_body` is private; make it `pub(crate)`.
- `services/core/src/conversations.rs` -- `Access::of` checks membership (INV-2 for history, changes, signals); `history` and `changes` never filter by `joined_at` (E03-REQ-11 already holds); `not_found`, `internal`; `list_conversations` lists read markers of current members only. No change.
- `services/core/src/audit.rs` -- `record(conn, space_id, actor, action, target_user_id, target_message_id)`; reuse.
- `services/core/src/presence.rs` -- `query(nats, ids, timeout)` returns `None` on timeout; `fan_out` reads accepted friends only.
- `services/core/src/friends.rs` -- `list_friends`: pattern for `presence::query` with `state.presence_timeout`.
- `services/core/src/pairs.rs`, `profiles.rs` -- `Pair::new(..).lock`, `lock_actor`, `lock_target`.
- `services/core/src/delivery.rs` -- `Deliveries::push/publish`.
- `services/core/src/config.rs` -- env defaults (`GROUP_MAX_MEMBERS` 10, `SPACE_NAME_MAX_CHARS` 100).
- `services/core/src/blocks.rs` -- a block sets the friendship `removed`: the friendship query alone gives E03-REQ-05.
- `services/core/migrations/0009_read_markers.sql` -- FK `read_markers_conversation_id_fkey` has no cascade. `0013_audit_log.sql` -- inline `audit_log_action_check` allows `message.removed` only. `messages` and `latency_samples` already cascade.
- `crates/common/src/error.rs` -- `ProblemCode`: `MemberAddRefused`, `PermissionDenied`, `CannotTargetSelf` exist; `already_member`, `space_full` missing.
- `services/core/tests/groups.rs`, `tests/removal.rs` -- identical `Trio`/`trio`; `tests/api.rs` -- `changed()` publishes `gateway.presence.changed`; `support`: `Core::responder`, `frames`, `count`, `make_friends`, `say`. Presence tests sleep 300 ms before publishing.
- axum 0.8.9: static `/members/me` and `/members/{user_id}` coexist; the static segment wins.

## Tasks & Acceptance

**Execution:**
- [x] `services/core/migrations/0014_read_markers_cascade.sql` -- re-create `read_markers_conversation_id_fkey` with `ON DELETE CASCADE` -- E03-REQ-26.
- [x] `services/core/migrations/0015_audit_log_actions.sql` -- `audit_log_action_check` allows `message.removed`, `member.excluded`, `admin.transferred` -- AD-42.
- [x] `crates/common/src/error.rs` -- add `AlreadyMember` (`already_member`, 409) and `SpaceFull` (`space_full`, 409), with titles.
- [x] `services/core/src/config.rs` -- `nickname_max_chars` from `NICKNAME_MAX_CHARS`, default 32 (contract `limits`).
- [x] `services/core/src/messages.rs` -- `parse_body` becomes `pub(crate)`.
- [x] `services/core/src/spaces.rs` -- `parse_space_id(raw)` (unreadable: `404`) and `lock_space(tx, space_id, me)`: `FOR UPDATE` + membership, `404` otherwise; `get_space` reuses `parse_space_id`; `PATCH /groups/{space_id}` and `PUT /groups/{space_id}/admin` in the Always order, answer `space_json`.
- [x] `services/core/src/members.rs` (new), `services/core/src/lib.rs` -- `GET`/`POST /spaces/{space_id}/members`, `DELETE …/members/me`, `DELETE …/members/{user_id}`, `PUT …/members/{user_id}/nickname`; one `member_json` query for all of them.
- [x] `services/core/src/presence.rs` -- `fan_out` reads friends `UNION` group co-members; module doc updated.
- [x] `services/core/tests/support/mod.rs`, `tests/groups.rs`, `tests/removal.rs`, `tests/api.rs` -- move `Trio`/`trio` and `changed` into `support` (as `Core::presence_changed`); callers switch, assertions untouched.
- [x] `services/core/tests/members.rs` (new) -- one `#[sqlx::test]` per matrix row; concurrency rows use `tokio::join!`; the deadlock row loops 50 rounds on fresh groups.

**Acceptance Criteria:**
- INV-8: WHEN `core` answers `204` to an exclusion or `200` to a transfer, the system shall have committed the change and its audit row together.
- IF `core` refuses a membership change, THEN the system shall leave `members`, `groups` and `audit_log` unchanged and deliver no frame.
- WHILE a group holds 10 members, the system shall refuse every add with `409 space_full`.
- WHEN `cargo test --workspace` runs on the test stack, the system shall pass every existing test without edits to its assertions.

## Implementation Notes

## Plan Change Log

## Review Triage Log

Pass 1 (quick): 3 findings. Verdicts: high 0, medium 0, low 1, false 2, maybe-false 0. One entry is routed to patch. Two findings are rejected as false.

| # | Lens | Location | Finding | Verdict | Evidence | Route |
|---|---|---|---|---|---|---|
| 1 | quick | `services/core/src/members.rs` `exclude` | An unreadable `user_id` returns `404` before the self check (`422`) and the admin check (`403`). | low | Confirmed: the target is parsed right after `lock_space`. A non-admin who sends a malformed id gets `404` instead of `403`, which departs from the Always order (self, admin, target member). Nothing leaks, because the caller is already a member. The fix is a direct reorder, the same pattern as `set_nickname`. | patch |
| 2 | quick | `services/core/src/members.rs` `leave`, `exclude` | The `read_markers` row of a member who leaves or is excluded is kept, so a member added back gets the old `last_read_seq`. | false | The kept row is the member's true read position, and it stays monotone (AD-33). While the user is not a member, nothing exposes it: `list_conversations` lists the markers of current members only, and `set_read_marker` goes through `Access`. No requirement asks to delete it. | reject |
| 3 | quick | `services/core/tests/members.rs` tie case of `succession_picks_the_oldest_or_the_given_successor` | The test expects `min(user_id)`, which holds only if both members get the same `joined_at`. | false | `create_group` inserts every member in one statement (`INSERT INTO members … SELECT $1, unnest($2::uuid[])`), so `joined_at DEFAULT now()` takes the transaction timestamp and is identical for all rows. The test is deterministic. | reject |

## Design Notes

**Module split.** `spaces.rs` keeps the space and group settings; `members.rs` owns member rows. `lock_space` lives in `spaces.rs` and both use it.

**Member JSON.** One query, filtered by optional `user_id`:

```sql
SELECT m.space_id, m.user_id, p.username, p.avatar_file_id, m.nickname,
       g.admin_id = m.user_id AS is_admin, <ts(m.joined_at)> AS joined_at
FROM members m JOIN groups g ON g.space_id = m.space_id
LEFT JOIN profile_copies p ON p.user_id = m.user_id
WHERE m.space_id = $1 AND ($2::uuid IS NULL OR m.user_id = $2)
ORDER BY m.joined_at, m.user_id
```

`GET /members` adds `presence` from one `presence::query` on all member ids after the read; other routes and `member.updated` omit the field.

**Leave.** Delete own row, then count the rest. Zero: `DELETE FROM spaces` (cascade). Else, if the leaver was admin: `successor_id` must be a remaining member, otherwise the oldest by `(joined_at, user_id)`. A non-admin's `successor_id` is ignored. `successor_id` is read as a string and parsed after the membership check.

**Transfer to self.** `200` with the space, no row, no frame: the caller already is the only admin.

**Nickname.** Trim; 1 to `nickname_max_chars` scalar values; reject any `char::is_control`; `null` stores `NULL`.

**Presence fan-out.**

```sql
SELECT CASE WHEN user_low = $1 THEN user_high ELSE user_low END
  FROM friendships WHERE status = 'accepted' AND (user_low = $1 OR user_high = $1)
UNION
SELECT o.user_id FROM members me JOIN spaces s ON s.id = me.space_id AND s.kind = 'group'
  JOIN members o ON o.space_id = me.space_id AND o.user_id <> $1
  WHERE me.user_id = $1
```

**Frame order.** A message committed just before an exclusion may reach C after `space.removed`: both publishes run after their own commits. The client drops frames of an unknown space (contract `client_rules`). Accepted, as for E02.

**Test helpers.** `trio` exists twice already; a third copy would be worse, so it moves to `support`.

## Verification

**Commands:**
- `docker compose -f compose.test.yaml up -d --wait` -- expected: postgres and nats healthy.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test --workspace` -- expected: all green, `services/core/tests/members.rs` included.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: no warning.
- `cargo fmt --all -- --check` -- expected: no diff.

**Manual checks (if no CLI):**
- Story "Verify" on the `compose` stack with `curl` and `websocat`: `admin_only`, B adds D → `403`; A adds D, D reads the whole history; A excludes C, C gets `space.removed` then `404`; A leaves, oldest member becomes admin; a non-friend co-member gets `presence.updated`.
