---
title: "Backend : personnaliser le groupe"
type: feature
ticket: '4'
created: '2026-12-13'
status: built
baseline_revision: 'f226ab6904212c24202e5a02ccf9355920459bcb'
route: full
route_source: pinned
risk: medium
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-groupes-prives/tickets/story-backend-personnaliser-le-groupe.md
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E03-REQ-13, E03-REQ-14, E03-REQ-15, E03-REQ-16, INV-1, INV-2

**Problem:** A group has no name, photo or background that its admin can set, `core` cannot sign an image upload ticket, `media` accepts only `identity` avatar tickets and consumes nothing from `CORE`, and nothing erases a replaced or orphaned space image.

**Approach:** `core` serves `PATCH /spaces/{id}` and `POST /spaces/{id}/image-upload-tickets` under the space lock (AD-39), signs tickets with its own Ed25519 key, and writes `core.file.released` to its outbox when a file is replaced, cleared or its group deleted. `media` accepts the two space purposes from `core` only, serves `GET /space-images/{file_id}` to any access-token holder, and erases on `core.file.released` through a durable consumer on `CORE` (AD-43).

## Boundaries & Constraints

**Always:** `INV-1`, `INV-2`; AD-10 amended, AD-27, AD-39, AD-43. Both `core` routes start with `lock_space` (missing space or non-member: `404`, INV-2), then `require_admin` (`403 permission_denied`), then the body. `PATCH` updates only the fields present in the body: absent keeps, `null` clears. `name` is trimmed, 1 to 100 Unicode scalar values (`space_name_max_chars`), else `422 validation_failed`. `core` trusts the `file_id` it is given. Delivery of `space.updated` to every member leaves after commit, recipients read in the transaction. `core.file.released` payload `{ file_id, owner_id = space_id }` is written by `common::outbox::write` in the transaction of the change; a refusal writes nothing. Ticket: purpose of the slot (`icon` → `space_icon`, `background` → `space_background`), `owner_id` = `space_id`, bounds 2 097 152 and 5 242 880 bytes, types `image/jpeg` and `image/png`, TTL `MEDIA_UPLOAD_TICKET_TTL_SECONDS` (300). `media` allows `iss = identity` the purpose `avatar` only and `iss = core` the purposes `space_icon` and `space_background` only, else `403 ticket_invalid`. `media` erases on `core.file.released` only a file whose purpose is `space_icon` or `space_background` and whose `owner_id` equals the event's.

**Never:** The screen (story 8). Account deletion and export effects (story 3.5). Changes to avatars, exports, the `IDENTITY` consumer of `media`, or its deletion on `identity.user.deleted`. Any `core` read of the `media` database. New crates. A signed read URL for space images (AD-43).

## I/O & Edge-Case Matrix

A admin; B member; T not a member. "Every member" = current `members` rows after commit.

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E03-REQ-13 | Name | A `PATCH /spaces/{id}` `{name: " Projet "}` | `200` space with `name` `Projet`; `space.updated` to every member | — |
| E03-REQ-13 | Clear name | A sends `{name: null}` | `200`, `name` null; `space.updated` | — |
| E03-REQ-13 | Bad name | 101 characters; spaces only; `""` | nothing written, no frame | `422 validation_failed` |
| E03-REQ-14 | Image set | A sends `{icon_file_id: F}` then `{background_file_id: G}` | `200`; fields stored; `space.updated` each time; no `core.file.released` | — |
| E03-REQ-14 | Bad file id | A sends `{icon_file_id: "x"}`, `12`, or an object | nothing written, no frame | `422 validation_failed` |
| E03-REQ-13 | Name only | A sends `{name: "Projet"}` while icon is F | icon stays F; no `core.file.released` | — |
| — | Empty body | A sends `{}` | nothing written, no frame | `422 validation_failed` |
| E03-REQ-15 | Replace | A sends `{icon_file_id: F2}` while icon is F | `core.file.released` `{file_id: F, owner_id: space_id}` in the outbox | — |
| E03-REQ-15 | Clear | A sends `{icon_file_id: null}` while icon is F | `core.file.released` for F | — |
| E03-REQ-15 | Same file | A sends the icon already set | `200`; no `core.file.released` | — |
| E03-REQ-15 | Group deleted | the last member leaves a group with icon F and background G | `core.file.released` for F and for G | — |
| E03-REQ-16 | Admin only | B `PATCH`; B asks a ticket | nothing written | `403 permission_denied` |
| INV-2 | Stranger | T `PATCH` or asks a ticket | — | `404 not_found` |
| E03-REQ-14 | Ticket | A `POST …/image-upload-tickets` `{slot: "icon"}` then `"background"` | `201 {ticket, upload_url, expires_at}`; `media` verifier reads purpose `space_icon` / `space_background`, `owner_id` = space, 2 Mio / 5 Mio, JPEG and PNG | `422 validation_failed` on another `slot` |
| E03-REQ-14 | Upload | PNG of 1 Mio with the icon ticket | `201 {file_id}` | — |
| INV-1 | Purpose refused | `core` ticket with purpose `avatar`; `identity` ticket with purpose `space_icon` | nothing stored | `403 ticket_invalid` |
| E03-REQ-14 | Read | any signed-in user `GET /space-images/{file_id}` | `200` bytes, `Cache-Control: private, max-age=86400, immutable` | — |
| INV-2 | Read refused | an avatar or export id; unknown id; no token | — | `404 not_found`; `401` |
| E03-REQ-15 | Erase | `core.file.released` for a stored icon | row and volume file gone; `/space-images` `404`; event replayed: no failure | — |
| INV-1 | Foreign owner | `core.file.released` with a wrong `owner_id`; or for an avatar id | file kept | — |

</frozen-after-approval>

## Code Map

- `services/core/src/spaces.rs` -- `routes` (add `patch(settings::update_space)` to `/spaces/{space_id}`, `post` of the tickets route), `lock_space`, `require_admin`, `space_json`, `member_ids`, `push_space_updated`, `check_name` (private: make `pub(crate)`), `validation`, `parse_space_id`; `update_group` is the model (lock, admin, body, UPDATE, `space_json`, deliver after commit). `PATCH /groups/{id}` (add_policy) stays.
- `services/core/src/members.rs:219-299` -- `leave`: the `remaining.is_empty()` branch runs `DELETE FROM spaces`; read `icon_file_id`, `background_file_id` before it and write `core.file.released` for each non-null.
- `services/core/src/exports.rs:99-104` -- only `outbox::write` use in `core`; same call shape. The `core` relay and stream `CORE` (`core.>`) already run in `services/core/src/main.rs`.
- `services/core/src/config.rs`, `state.rs` -- `space_name_max_chars` already exists; the image types (`image/jpeg`, `image/png`) are a constant in `settings.rs`, not configurable. Add `CORE_MEDIA_TICKET_PRIVATE_KEY` (required, base64 PKCS#8 DER), `CORE_MEDIA_TICKET_KID` (default `core-1`), `MEDIA_UPLOAD_TICKET_TTL_SECONDS` (300), `SPACE_ICON_MAX_BYTES`, `SPACE_BACKGROUND_MAX_BYTES`; the key is parsed in `AppState::new` (model: `TokenSigner::new`, `services/identity/src/security.rs:65`).
- `services/core/src/settings.rs` (new) -- `update_space`, `create_image_ticket`; module declared in `lib.rs`.
- `services/identity/src/routes/avatar.rs:8-27` -- model of the ticket route and its `expires_at` format (`to_char … YYYY-MM-DDTHH24:MI:SSZ`).
- `crates/common/src/ticket.rs` -- `sign_upload`, `TicketVerifier` (already accepts `iss` `identity` and `core`); add `ISSUER_CORE`, `PURPOSE_SPACE_ICON`, `PURPOSE_SPACE_BACKGROUND` constants next to `PURPOSE_AVATAR`, and `pub fn purpose_allowed(issuer, purpose) -> bool`.
- `services/media/src/routes.rs:44-54` -- `upload`: refuse with `ticket_invalid` when `purpose_allowed` is false, right after the `Upload` match; add `read_space_image` beside `read_avatar` (`routes.rs:193`) and its route `/space-images/{file_id}`.
- `services/media/src/events.rs:58-70` -- `Handler::handle`: add `core.file.released` (`DELETE … WHERE id = $1 AND owner_id = $2 AND purpose IN ('space_icon','space_background') RETURNING id`; `Done` = the returned ids only, so `after_commit` removes only rows actually deleted). The existing `identity.file.released` arm is unchanged.
- `services/media/src/main.rs:45-61` -- second `common::consumer::run` on stream `CORE`, durable `media`, filter `core.file.released`, a clone of the handler fields.
- `services/media/migrations/0002_files.sql` -- `files.purpose` CHECK (`files_purpose_check`) allows `avatar`, `export` only; last migration is `0005_pending_effects.sql`: add `0006_space_images.sql`.
- `compose.yaml` (`core` service from line 125; `MEDIA_TICKET_PUBLIC_KEYS` of `media` at line 107), `.env.example` -- `core` gets the three new variables; `MEDIA_TICKET_PUBLIC_KEYS` default becomes `identity` keys plus `CORE_MEDIA_TICKET_PUBLIC_KEYS` (`kid=base64`).
- Tests: `services/core/tests/support/mod.rs:124` (`Config::from_lookup`: pass a test key), `tests/groups.rs`, `tests/members.rs` (`last_two_members_leaving…`); `services/media/tests/api.rs` (`ticket`, `custom_ticket`, `insert_file`, `released`, `handler`, `get_avatar` helpers).

## Tasks & Acceptance

**Execution:**
- [x] `crates/common/src/ticket.rs` -- constants and `purpose_allowed`, with unit tests -- one rule shared by `media` and the tests
- [x] `services/media/migrations/0006_space_images.sql` -- drop and recreate `files_purpose_check` (the name Postgres gave to the unnamed inline CHECK of `0002_files.sql`; a test inserts both new purposes and rejects another) with `space_icon`, `space_background` -- new purposes
- [x] `services/media/src/routes.rs` -- purpose check on upload; `GET /space-images/{file_id}` -- E03-REQ-14, AD-43
- [x] `services/media/src/events.rs`, `main.rs` -- `core.file.released` handling and the `CORE` consumer -- E03-REQ-15
- [x] `services/core/src/config.rs`, `state.rs`, `compose.yaml`, `.env.example` -- signing key and bounds -- ticket signing
- [x] `services/core/src/settings.rs`, `spaces.rs` -- `PATCH /spaces/{id}`, image ticket route, `space.updated`, release on replace or clear -- E03-REQ-13, 14, 15, 16
- [x] `services/core/src/members.rs` -- release photo and background when the last member leaves -- E03-REQ-15
- [x] `services/core/tests/*`, `services/media/tests/api.rs` -- one test per I/O row, plus a replace-then-erase run through both handlers -- every row of the matrix, including a name-only `PATCH` that keeps the icon and a malformed file id

**Acceptance Criteria:**
- E03-REQ-13: WHEN the admin submits a valid `name`, `core` shall store it, answer `200` with the space and deliver `space.updated` to every member.
- E03-REQ-14: WHEN the admin submits `icon_file_id` or `background_file_id`, `core` shall store that file or its absence for `null`.
- E03-REQ-15: WHEN `core` replaces or clears an image, or deletes a group, `core` shall write `core.file.released` for each old file in the same transaction.
- E03-REQ-16: IF a member other than the admin submits `PATCH /spaces/{id}` or asks an image ticket, THEN `core` shall answer `403 permission_denied`.
- INV-2: IF the caller is not a member, THEN `core` shall answer `404 not_found` before any other check on both routes.
- INV-1: IF a ticket purpose is not allowed to its issuer, or an event `owner_id` differs, THEN `media` shall refuse the upload or keep the file.

## Implementation Notes

## Plan Change Log

## Review Triage Log

Pass 1 (quick) : 0 high, 0 medium, 2 low retained, 5 rejected.

| # | Verdict | Route | Evidence |
|---|---------|-------|----------|
| 1 | low | patch | `services/media/tests/api.rs` replace test name and comment overclaim; it covers only the `media` handler. Fixed by rename and comment. |
| 2 | low | patch | `services/core/tests/settings.rs` has no `space.updated` check after an image PATCH, no background replace or clear, and a weak `expires_at` check; the matrix row asks for the frame. Tests added. |
| 3 | false | rejected | `parse_keys` (`crates/common/src/auth.rs:87`) filters empty entries, so a trailing comma is accepted; an explicit `MEDIA_TICKET_PUBLIC_KEYS` is the operator's choice. |
| 4 | low | rejected | `TicketSigner::new` does not validate the DER, as `TokenSigner::new` in `identity` does not; a bad key fails at the first ticket. Same convention, fix adds a probe signature. |
| 5 | false | rejected | A `file_id` of another purpose gives `404` on `/space-images`, which AD-43 and the plan's decision of 2026-12-13 accept; no leak. |
| 6 | false | rejected | The `422` on `slot` is a recorded plan decision (Design Notes); the contract is not amended in this story. |
| 7 | low | rejected | `SPACE_ICON_MAX_BYTES` and `SPACE_BACKGROUND_MAX_BYTES` have code defaults; the plan names no compose entry for them. |

## Design Notes

- `PATCH` distinguishes absent from `null` with a double option (`#[serde(default, deserialize_with = "…")]` returning `Option<Option<T>>`). An empty body is `422 validation_failed`: the contract does not define it and a silent no-op would hide a client bug.
- Release rule: for each image field present, `old` is read under the space lock; release `old` when `old` is not null and differs from the new value. Same value: nothing.
- The purpose rule keys on the `iss` claim. The verifier already accepts only the `identity` and `core` issuers and checks the signature by `kid`; a key that signs as the wrong issuer is a trusted-service fault, out of scope.
- `media` keeps one `Handler` type: the `CORE` consumer gets a handler built from the same `files_dir` and a clone of the bucket handle.
- Decision (human, 2026-12-13): `core` keeps trusting the `file_id` it is given, with no attachment table. A `file_id` of another space, or the same id in icon and background, can be erased when its real owner releases it; the effect is a broken image, no data leak. Recorded in `docs/deferred-work.md`.
- Accepted residuals: a file uploaded with a ticket but never attached, or replaced before any `PATCH`, is never released (AD-43 releases only files `core` has stored). The `slot` `422` is not listed in the contract for the ticket route; the plan keeps it and the contract is not amended here. The AD-10 amendment already stands in the arch-epic (Spine impact and deferred); the spine file is out of scope.
- Keep repeating the `lock_space` then `require_admin` pair as `update_group` does; two call sites do not justify a helper.

## Verification

**Commands:**
- `cargo fmt --all --check` -- expected: no diff
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: no warning
- `cargo test -p common` -- expected: green
- `cargo test -p core` -- expected: green, with a test per matrix row
- `cargo test -p media` -- expected: green, with a test per matrix row
- `cargo test --workspace` -- expected: green (story Verify)

**Manual checks (if no CLI):**
- On the `compose` stack with `curl` and `websocat`: the admin gets an `icon` ticket, uploads a PNG to `media`, sets `icon_file_id`; every member gets `space.updated`; another signed-in user reads `/api/media/space-images/{file_id}`; the admin replaces the photo and the old id answers `404` within 10 s.
