---
title: 'Backend : créer un groupe et y discuter'
type: feature
ticket: '1'
created: '2026-12-12'
status: built
baseline_revision: 'f80eaed221979b1fbd21aa58db8f4b3e258a6ecc'
route: full
route_source: pinned
risk: high
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-groupes-prives/tickets/story-backend-creer-un-groupe-et-y-discuter.md
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E03-REQ-01, E03-REQ-02, E03-REQ-03, E03-REQ-04, E03-REQ-05, E03-REQ-06, E03-REQ-12, E03-REQ-27, E03-REQ-28, E03-REQ-29, E03-REQ-30, E03-REQ-31, E03-REQ-32, INV-1, INV-2, INV-3, INV-4, OKR-1

**Problem:** `core` only knows DMs: `Access` reads `dm_pairs`, recipients are two users, and every write needs a friendship. Nobody can create a group, and no route serves a conversation with more than two participants.

**Approach:** Add `spaces`, `groups`, `members` (`0010_spaces`) and `conversations.space_id` (`0011_conversations_space`), and serve `POST /groups`, `GET /spaces`, `GET /spaces/{id}` from a new module. Generalize `Access` so membership opens a group conversation: the E02 message, read-marker and typing paths serve groups under the space lock instead of the pair lock, with no friendship rule, and deliver to every member read in the transaction (AD-37, AD-38, AD-39).

## Boundaries & Constraints

**Always:** `INV-1`, `INV-2`, `INV-3`, `INV-4`; AD-37, AD-38, AD-39, AD-40, AD-45. A non-member gets `404 not_found` on every space route and group-conversation route, before any other check (body, key, limit). A group write (send, edit, delete, read marker) runs in this order: `SELECT … FROM spaces WHERE id = $1 FOR SHARE` (row absent: `404`), then `profiles::lock_actor`, then the membership check inside the transaction (`404`, rollback), then the idempotency key (send only), then the E02 rules, then `bump_seq`. A group takes no pair lock and checks no friendship or block. Recipients are the members read in that transaction, author included. Frames leave after commit only, through NATS core `delivery.<user_id>`, never the outbox or JetStream (AD-30, OKR-1). `seq` moves only through `bump_seq`. DM behavior stays unchanged: pair lock, friendship rule, E02 codes, peer-only frames, DM summary shape.

**Never:** member add, leave, exclusion, nicknames, `/spaces/{id}/members` routes, co-member presence, `PATCH /groups/{id}`, admin transfer, migration `0014_read_markers_cascade` (story 3.3). Message removal, state `removed`, `audit_log`, migrations `0012` and `0013` (story 3.2). `PATCH /spaces/{id}`, image tickets, `media`, `core.file.released` (story 3.4). Account deletion and export in groups: `deletion.rs`, `exports.rs` (story 3.5). Load test (story 3.6). Changes to `probe.rs` (`/clock`, `/latency-samples`), `gateway`, `Pair::lock`, friendship or block routes. Problem codes this story never returns (`permission_denied`, `already_member`, `space_full`, `message_removed`). New crates.

## I/O & Edge-Case Matrix

A is friends with B and C; B and C are not friends; T is not a member. "Every member" = `delivery.<A>`, `delivery.<B>`, `delivery.<C>`.

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E03-REQ-01, E03-REQ-02 | Create | A `POST /groups {member_ids: [B, C], name: null}` | `201 space`: `kind: group`, `name: null`, `member_count: 3`, `group: {admin_id: A, add_policy: admin_only}`, `conversation_id` set; rows in `spaces`, `groups`, `members` (A, B, C), one `conversations` row `kind: group`; `space.updated {space}` to every member after commit | — |
| — | Name | `name: "  Projet  "`; `""`, `"   "`, 101 scalar values | `"Projet"` stored and returned | `422 validation_failed` |
| E03-REQ-03 | No friend | `member_ids: []` | — | `422 validation_failed` |
| E03-REQ-06 | Size | 10 ids; a duplicate id | — | `422 validation_failed` |
| — | Self | `member_ids` contains A | — | `422 cannot_target_self` |
| E03-REQ-04, E03-REQ-05 | Not a friend | an id never friends with A, or unknown; an id whose friendship a block ended, either direction | no row in any table, no frame | `403 member_add_refused`, identical body in both cases |
| E03-REQ-12 | Spaces list | B `GET /spaces`; T `GET /spaces` | `{spaces: [group]}`; `{spaces: []}` | — |
| — | One space | B `GET /spaces/{id}` | `200 space` | T, unknown or malformed id: `404 not_found` |
| — | Conversations list | B `GET /conversations` | DM summaries unchanged, plus `{conversation_id, kind: group, space_id, seq, last_message, read_markers}`, no `peer` | — |
| E03-REQ-30, INV-2 | Third party | T reads `/messages`, `/changes`, sends (with and without key), edits, deletes, puts read marker | — | `404 not_found` each time |
| E03-REQ-27, E03-REQ-29, INV-3 | Send, no friendship | C sends | `201` message after commit; `message.created {conversation_id, seq, message}` to every member | — |
| E03-REQ-28 | E02 rules | 2 001 scalar values; blank; missing key; B edits C's message; C edits, then deletes own message | `200` then `204`; `message.updated` to every member | `422 message_too_long`; `422 message_empty`; `400 idempotency_key_required`; `403 not_author`; edit after delete `409 message_deleted` |
| E03-REQ-29 | Block | B blocks C; C sends and edits; B reads history | `201`; `200`; `200` | never `dm_refused` |
| — | Replay | same member, same `Idempotency-Key` twice | `201` same message; one row, one `seq`, one frame per member | — |
| INV-4 | Concurrent sends | group of 5 (A and 4 friends), 20 parallel sends by all 5 | message `seq` 1 to 20, no gap, no duplicate; conversation `seq` 20 | — |
| E03-REQ-31 | Read marker | B `PUT read-marker {seq}` | `204`; `read_marker.updated` to every member; `GET /conversations` shows B's position | T: `404` |
| E03-REQ-32 | Typing | `gateway.typing.started` from B; from T | `typing.started {conversation_id, user_id: B}` to A and C only; nothing to anyone | — |
| — | DM non-regression | E02 suites | green, unchanged | — |

</frozen-after-approval>

## Code Map

- `services/core/migrations/0006_conversations.sql` -- `conversations` with inline `CHECK (kind IN ('dm'))`, which Postgres names `conversations_kind_check`. Never edit an applied migration; alter in `0011`.
- `services/core/migrations/0009_read_markers.sql` -- FK to `conversations` without cascade; leave it (story 3.3).
- `services/core/src/conversations.rs` -- `Access` (`load`, `of`, `pair`, l.33-76); `friends`; `message_columns` and `message_json` (reuse as is); `list_conversations` (l.182-263: DM-only query, `kind: "dm"` hard-coded, markers filtered by friendship).
- `services/core/src/messages.rs` -- `begin` (pair lock, then `lock_actor`), `require_friends`, `publish` (`me` + `other`), `send` (key lookup right after `begin`, then `check_content`, `require_friends`, `bump_seq`), `edit`, `delete`, `lock_message`. `history` and `changes` need only `Access::load`.
- `services/core/src/signals.rs` -- `set_read_marker` (uses `begin`; frame to `me`, and to the peer with a friendship); `deliver_typing` (uses `Access::of`; peer with a friendship).
- `services/core/src/profiles.rs` -- `lock_actor` (actor copy `FOR SHARE`, `403 dm_refused` when deleted), `lock_target`. Reuse unchanged.
- `services/core/src/pairs.rs` -- `Pair::new`, `Pair::lock`. Reuse for group creation.
- `services/core/src/delivery.rs` -- `Deliveries::push` and `publish`. Reuse.
- `services/core/src/config.rs` -- env limits through the `number(...)` helper.
- `services/core/src/lib.rs` -- module list and `router` merges.
- `crates/common/src/error.rs` -- `ProblemCode` with `as_str`, `status`, `title`.
- `services/core/src/probe.rs` -- `/latency-samples` joins `dm_pairs`; group samples stay ignored (Never).
- `services/core/tests/support/mod.rs` -- `Core::new`, `call`, `get`, `user`, `make_friends`, `say`, `frames` with `Frames::next/drain/none`, `count`.
- `services/core/tests/messages.rs`, `services/core/tests/signals.rs` -- E02 suites; patterns for concurrency (`join_all`), raw requests with or without key (`raw`), typing (`signal`), block (`PUT /blocks/{id}`).
- `services/gateway` -- forwards `delivery.*` frames opaquely; `space.updated` needs no change there.

## Tasks & Acceptance

**Execution:**
- [x] `services/core/migrations/0010_spaces.sql` -- create `spaces`, `groups`, `members` per the arch-epic schema: `spaces.kind CHECK (kind IN ('group'))`; `groups.admin_id NOT NULL`; `groups.add_policy CHECK (add_policy IN ('admin_only', 'all_members'))`; `groups` and `members` reference `spaces` `ON DELETE CASCADE`; `members` PK `(space_id, user_id)`, index on `user_id`; `created_at` and `joined_at` default `now()` -- AD-37.
- [x] `services/core/migrations/0011_conversations_space.sql` -- drop `conversations_kind_check`; add `kind IN ('dm', 'group')`; add `space_id uuid REFERENCES spaces (id) ON DELETE CASCADE`; add `CHECK ((kind = 'dm') = (space_id IS NULL))`; unique partial index on `space_id WHERE kind = 'group'` -- existing DM rows stay valid.
- [x] `crates/common/src/error.rs` -- add `MemberAddRefused` (`member_add_refused`, 403, title); extend any exhaustive test of codes in the file.
- [x] `services/core/src/config.rs` -- add `group_max_members` (`GROUP_MAX_MEMBERS`, default 10) and `space_name_max_chars` (`SPACE_NAME_MAX_CHARS`, default 100) -- contract `limits` are env defaults.
- [x] `services/core/src/conversations.rs` -- generalize `Access` (Design Notes); `of` reads `conversations` LEFT JOIN `dm_pairs`, and a group conversation needs a `members` row of `me` or answers `404`. Add `recipients(conn, &Access)`: DM gives `me` and `other`, group gives the members read on `conn`. Extend `list_conversations` to the group conversations of the caller's spaces: one list, same ordering rule, group summary per contract `conversation_summary_group`, DM summaries unchanged.
- [x] `services/core/src/messages.rs` -- `begin`: group takes the space row `FOR SHARE` (absent: `404`), `lock_actor`, then re-checks membership in the transaction (`404`); DM unchanged. `require_friends` passes for a group. `publish` sends to recipients read in the transaction before commit. Send, edit and delete keep their check order.
- [x] `services/core/src/signals.rs` -- `set_read_marker`: group delivers to every member read in the transaction; DM unchanged. `deliver_typing`: group delivers to every member but the sender, with no friendship check; a non-member is already dropped by `Access::of`.
- [x] `services/core/src/spaces.rs` (new), `services/core/src/lib.rs` -- `POST /groups`, `GET /spaces`, `GET /spaces/{space_id}`, shared `space_json`; register the module and merge its routes.
- [x] `services/core/tests/groups.rs` (new) -- `#[sqlx::test(migrator = "MIGRATOR")]` tests covering every I/O matrix row, reusing `support`; local helpers for the A, B, C group and the group of 5.

**Acceptance Criteria:**
- INV-3: WHEN `core` answers `201` to `POST /groups` or to a group send, the system shall have committed every row the answer describes.
- E03-REQ-04: IF any `member_ids` entry is refused, THEN the system shall leave `spaces`, `groups`, `members` and `conversations` unchanged and deliver no frame.
- WHILE a group write runs, the system shall lock the space row, then `profile_copies`, then the `conversations` row, and take no pair lock (AD-39).
- WHEN `cargo test --workspace` runs on the test stack, the system shall pass every E02 test without edits to its assertions.

## Implementation Notes

- Audit of the matrix in step 3: the "Not a friend" row ("either direction") had only the target-blocks-creator case. `friend_blocked_by_the_creator_gets_the_same_refusal` adds the creator-blocks-friend case.

## Plan Change Log

## Review Triage Log

| # | Lens | Location | Finding | Verdict | Evidence | Route |
|---|---|---|---|---|---|---|
| 1 | quick | `services/core/src/conversations.rs` `list_conversations` | `OR` across `dm_pairs` and `members` in the WHERE makes every `GET /conversations` scan all of `conversations` | medium | The old query started from `dm_pairs` with `dm_pairs_pair_key` and `dm_pairs_high_idx`. The new `LEFT JOIN` plus a cross-table `OR` leaves no index to narrow the rows, so the cost grows with every conversation in the system. | patch |
| 2 | quick | `services/core/src/messages.rs` `begin`; `tests/groups.rs` | No test reaches the in-transaction membership re-check, the missing-space `404` or the lock order | low | The code matches the plan on reading: space `FOR SHARE`, `lock_actor`, membership, then `bump_seq`. The path is unreachable in this story because `Access::of` stops every non-member and no removal exists before story 3.3. Testing it would need fault injection. | reject |
| 3 | quick | `services/core/tests/groups.rs` `creation_validation` | `\0` in the name is refused by `check_name` but untested | low | Without the refusal, a `\0` reaches Postgres `text` and the answer is 500. The fix is one more case in the existing loop. | patch |
| 4 | quick | new files in `services/core` | New files carry mode `100755` | false | `core.fileMode` is `false`, so `git add` records new regular files as `100644`. The `100755` comes from `git diff --no-index`, which reads the NTFS mode. | reject |

## Design Notes

**`Access` shape.** An enum keeps the compiler on every DM-only use (`pair`, `other`):

```rust
pub enum Scope { Dm { other: Option<Uuid> }, Group { space_id: Uuid } }
pub struct Access { pub conversation_id: Uuid, pub me: Uuid, pub scope: Scope }
// pair(): Some only for Dm with other
```

**Two membership checks.** `Access::of` checks on the pool, which gives the early `404` before body, key or limit. `begin` re-checks under the space lock, because AD-39 ties the recipients to the members at commit and story 3.3 adds removal. `history` and `changes` keep the single pool check and take no lock.

**Creation locks.** No space row exists yet. Take the pair locks of (A, each member), sorted by `(low, high)`, then `lock_actor(A)`, then `lock_target` for each member in ascending id, then one accepted-friendship query for all members. This is the `open_dm` order. Sorting avoids deadlock between concurrent creations. A concurrent block either commits first, which gives `403`, or waits for the creation to commit.

**`POST /groups` validation order.** Body shape (`ApiJson`, `422`), then empty, then more than `group_max_members - 1` ids, then duplicate, then self, then name, then the transaction. The refusal is a bare `Problem::new(ProblemCode::MemberAddRefused)`, with no field detail, so a non-friend and a blocked friend get the same body.

**Name.** Trimmed, 1 to `space_name_max_chars` Unicode scalar values; `\0` refused. Error: `422 validation_failed`, field `name`. Null or absent: `NULL`.

**Path ids.** `GET /spaces/{space_id}` takes `Path<String>` and parses it: an unparsable id answers `404`, as `Access::load` does, not axum's `400`.

**`space_json`.** One query: `spaces` JOIN `groups` JOIN the group `conversations` row, `member_count` from `members`. POST, both GET routes and the `space.updated` frame share it. `GET /spaces` returns creation order (`spaces.id`, UUIDv7).

**Group `read_markers`.** One entry per current member, `last_read_seq` 0 when the member never set one. The contract says "every current member", and "vu par N" counts from it.

## Verification

**Commands:**
- `docker compose -f compose.test.yaml up -d --wait` -- expected: postgres and nats healthy.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test --workspace` -- expected: all green, `services/core/tests/groups.rs` included.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: no warning.
- `cargo fmt --all -- --check` -- expected: no diff.

**Manual checks (if no CLI):**
- Story "Verify" scenario on the `compose` stack with `curl` and three `websocat`: A creates a group with B and C, each gets `space.updated`; C sends, A and B get `message.created`; T reading the conversation gets `404`.
