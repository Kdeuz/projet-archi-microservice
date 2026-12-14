---
title: 'Backend : droits en propre dans un groupe privé'
type: feature
ticket: '2'
created: '2026-12-14'
status: built
baseline_revision: '1df4d0d3c0f794ab5a09f6272c8825d4d047c333'
route: full
route_source: pinned
risk: medium
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/contract.yaml
  - docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml
  - docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/tickets/story-backend-droits-en-propre-dans-un-groupe-prive.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E05-REQ-64, E05-REQ-03, E05-REQ-04, E05-REQ-05, E05-REQ-09, E05-REQ-18, E05-REQ-19, E05-REQ-20, E05-REQ-21, E05-REQ-22, E05-REQ-24, E05-REQ-25, E05-REQ-66 ; INV-1, INV-8

**Problem:** Dans un groupe, exclusion, retrait de message et ajout se décident par l'identité de l'admin ou par `add_policy` ; `PUT …/permissions` répond `404` sur un groupe. Aucun membre ne peut agir par un droit.

**Approach:** `PUT /spaces/{id}/members/{user_id}/permissions` sert aussi le groupe, admin seul, sans `manage_roles` ni `manage_webhooks`. L'exclusion d'un groupe exige `kick_members` et la hiérarchie, le retrait d'un message de groupe `manage_messages`, l'ajout à un groupe `invite_members`, tous lus par `permissions` (5.1), qui calcule déjà les droits de groupe. Aucune migration.

## Boundaries & Constraints

**Always:** INV-1 : chaque contrôle lit `permissions::effective`/`require` dans la transaction qui tient déjà `spaces` (`FOR UPDATE` pour membres et droits, `FOR SHARE` pour le retrait). INV-8 : `member.permissions_changed` (`details.permissions`) et `member.excluded` écrits dans la transaction de l'action. Trames après le commit. Ordre des verrous de E03 inchangé.

**Never:** tests de E03 sur l'admin (réglages, images, transfert, exclusion, retrait, `add_policy`, ajout) : verts sans modification de leurs assertions ; transfert de l'admin réservé à l'admin. Serveur : exclusion et retrait gardent leur `403` actuel (exclusion par droit et bannissement : 5.4 ; retrait en salon : 5.5). `PUT …/roles` sur un groupe : `404` inchangé. Muet, bannissement (`403 banned`) : 5.4. Signalement : 5.5. Le retrait n'applique pas la hiérarchie. Aucune migration, aucune crate.

## I/O & Edge-Case Matrix

A admin ; B, C, D membres ; D a `view_audit_log` en propre sauf mention.

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E05-REQ-18, E05-REQ-09 | accord | A accorde `kick_members` à B | `200 member`, `permissions` = `[kick_members]` ; `member.updated` à chacun ; B reçoit `space.updated`, `my_rank` = 1 | — |
| E05-REQ-66 | journal | même accord | une ligne `member.permissions_changed`, cible B, `details` = `{permissions}` | — |
| Exclusion par droit | exclusion | B (`kick_members`) exclut C, sans droit en propre | `204` ; `member.left` aux restants ; `space.removed` à C ; `member.excluded` au journal | — |
| E05-REQ-21 | rang | B exclut D | refus | `403 permission_denied` |
| E05-REQ-22 | sommet | B exclut A | refus | `403 permission_denied` |
| E05-REQ-05 | sans droit | C exclut D ; C retire un message | refus | `403 permission_denied` |
| E05-REQ-19 | admin seul | B accorde un droit à C ; B règle les droits de A | refus | `403 permission_denied` |
| E05-REQ-20 | sans rôles | A accorde `manage_roles` ou `manage_webhooks` | aucune écriture | `422 validation_failed` |
| E05-REQ-24 | droits détenus | A accorde `ban_members` à B | `200` | — |
| E05-REQ-25 | soi | A règle ses droits ; A s'exclut | refus | `422 cannot_target_self` |
| E05-REQ-03 | ajout | `admin_only` ; C ajoute un ami ; puis A accorde `invite_members` à C | `403`, puis `201` | `403 permission_denied` |
| E05-REQ-03, E05-REQ-09 | politique | A passe `add_policy` à `all_members` | `space.updated` : `my_permissions` de C contient `invite_members`, `my_rank` 0 | — |
| E05-REQ-04 | sommet | `space` de A | huit droits ; `my_rank` `null` | — |
| E05-REQ-64 | retrait | B (`manage_messages`) retire un message de C | `204` ; message `removed` ; `message.removed` au journal | — |
| Rôles d'un groupe | route | `PUT …/roles` sur un groupe | refus | `404 not_found` |
| INV-1 | non-membre | T règle des droits ou exclut | refus | `404 not_found` |

</frozen-after-approval>

## Code Map

- `services/core/src/roles.rs` -- `begin` (verrou + serveur sinon `404`), `target_member` (soi `422` → `manage_roles` `403` → cible `404` → hiérarchie `403`), `require_held`, `added_to`, `deliver`, `deliver_member`, `set_member_permissions` (l.611, serveur seul), `set_member_roles` (reste serveur seul).
- `services/core/src/permissions.rs` -- `effective`, `require`, `Rank::acts_on`, `all_members`, `changed`. Le calcul de groupe (droits en propre ∪ `invite_members` si `all_members`, rang 1/0, admin sommet) existe déjà : ne pas le changer.
- `services/core/src/members.rs` -- `add_member` l.157 (branche groupe : `admin_id`/`add_policy` l.178-187) ; `exclude` l.441 (`require_admin` l.462) ; `is_member`.
- `services/core/src/messages.rs` -- `remove` l.352 (`spaces::require_admin` l.362 ; `begin` prend `spaces` en `FOR SHARE`).
- `services/core/src/spaces.rs` -- `require_admin` (gardé : réglages, images, transfert, `add_policy`), `update_group` l.413 pousse déjà `space.updated` à chaque membre avec la vue de chacun (E05-REQ-09 pour `add_policy` : rien à coder).
- `services/core/src/audit.rs` -- `record`, `record_details`.
- `services/core/tests/support/mod.rs` -- `trio` (A admin, B, C ; T ami de personne), `frames`, `drain`, `none`, `count`, `make_friends`, `say`.
- `services/core/tests/roles.rs:928` -- `groups_answer_404_to_role_and_permission_routes` : seul test existant à modifier (retirer la ligne `…/permissions`, garder le reste).
- Tests E03 à garder verts tels quels : `tests/members.rs` (`add_policy_gates_member_adds`, `exclusion_*`, `admin_transfer_*`), `tests/removal.rs`.

## Tasks & Acceptance

**Execution:**
- [x] `services/core/src/roles.rs` -- `set_member_permissions` sert serveur et groupe : préambule commun (`lock_space`), puis branche groupe (Design Notes) ; branche serveur inchangée. `PUT …/roles` garde `begin` (groupe `404`) -- E05-REQ-18 à E05-REQ-20, E05-REQ-22, E05-REQ-24, E05-REQ-25, E05-REQ-66.
- [x] `services/core/src/members.rs` -- `exclude` sur un groupe : `require_admin` devient `permissions::require(…, "kick_members")`, puis cible membre `404`, puis `Rank::acts_on` `403`. `add_member` sur un groupe : `permissions::require(…, "invite_members")` remplace le test `admin_only`. Branches serveur inchangées -- E05-REQ-03, E05-REQ-05, E05-REQ-21, E05-REQ-22.
- [x] `services/core/src/messages.rs` -- `remove` : `spaces::require_admin` devient `permissions::require(&mut tx, space_id, access.me, "manage_messages")` -- E05-REQ-64.
- [x] `services/core/tests/roles.rs` -- retirer le cas `…/permissions` de `groups_answer_404_to_role_and_permission_routes`.
- [x] `services/core/tests/group_permissions.rs` (nouveau) -- une fonction par ligne de la matrice ; D = T rendu ami de A puis ajouté au groupe, avec `view_audit_log` accordé par A.

**Acceptance Criteria:**
- INV-1 : QUAND une route de cette story vérifie un droit de groupe, `core` doit le lire dans la transaction qui tient le verrou `spaces` de la route.
- QUAND l'admin accorde à un membre des droits identiques aux siens, `core` doit répondre `200` sans écriture, journal ni trame.
- QUAND `cargo test --workspace`, `cargo clippy` et `cargo fmt --check` tournent, ils doivent être verts, `tests/members.rs` et `tests/removal.rs` compris sans modification.

## Implementation Notes

- `set_member_permissions` garde une seule fonction : préambule par genre d'espace, queue commune (lecture, écriture, audit, trames).
- `add_member` appelle `permissions::require(…, "invite_members")` pour les deux genres ; la branche `admin_only` disparaît.
- Scénario manuel `compose` + `curl` non joué.

## Plan Change Log

## Review Triage Log

Passe 1 (lentille `quick`, `relecteur`) : high 0, medium 0, low 1, false 4, maybe-false 0 ; un constat rejeté (plan seul).

| Verdict | Route | Constat | Preuve ou action |
|---|---|---|---|
| low | patch | `PUT …/permissions` en groupe : cible non-membre `404` sans test. | Cas ajouté à `non_members_get_404` (`404`, aucune ligne `member.permissions_changed`). |
| false | reject | `exclude` en groupe : cible non-membre `404` sans test. | `tests/members.rs`, `exclusion_is_reserved_to_the_admin_and_never_self` : A exclut T, `404`. |
| false | reject | Ajout réussi sous `all_members` non exercé. | `tests/members.rs`, `add_policy_gates_member_adds` : `201` sous `all_members`. |
| false | reject | Design Notes : fonction partagée non extraite. | Écriture, audit et trames forment déjà une queue commune ; aucun doublon. |
| false | reject | INV-1 : aucun verrou sur `members`. | Le plan exige le verrou `spaces` de la route ; `lock_space` (`FOR UPDATE`) ou `begin` (`FOR SHARE`) précède chaque lecture de droits. |
| reject | — | Cases et notes du plan vides en `in-review`. | Plan seul, aucun défaut de code ; remplies à l'étape 5. |

## Design Notes

**Ordre des contrôles, `PUT …/permissions` en groupe.** `lock_space` (`404` non-membre) → genre : serveur → chemin actuel de 5.1 ; groupe → cible = appelant `422 cannot_target_self` → appelant admin (rang `Top`) sinon `403` → cible illisible ou non-membre `404` → corps : `permissions::parse` (`422`), puis `manage_roles` ou `manage_webhooks` présent `422 validation_failed` (champ `permissions`) → droits identiques : `200` sans écriture → écriture, `member.permissions_changed`, `member.updated` à chacun, `space.updated` aux membres changés (`deliver(…, false)`). Cible au sommet et droits détenus : satisfaits par construction (seul l'admin passe, il détient tout) ; pas de code dédié. Extraire le chargement des droits courants, l'écriture et les trames en une fonction partagée par les deux branches plutôt que dupliquer.

**Exclusion de groupe.** `lock_space` → serveur `403` (inchangé) → soi `422` → `kick_members` `403` → cible illisible ou non-membre `404` → `acts_on(acteur, cible)` sinon `403` → chemin E03 actuel (suppression, `member.excluded`, trames). L'ordre garde `B exclut pas-un-uuid` → `403` du test E03.

**Ajout à un groupe.** `invite_members` vaut `add_policy = all_members` ou droit en propre ; l'admin l'a toujours. Le reste du chemin ne change pas.

## Verification

**Commands:**
- `docker compose -f compose.test.yaml up -d` -- expected: postgres 5433 et NATS 4223 prêts.
- `cargo fmt --all -- --check` -- expected: aucun écart.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: aucun avertissement.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test -p core --test group_permissions --test members --test removal --test roles` -- expected: vert.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test --workspace` -- expected: vert.

**Manual checks (if no CLI):**
- Pile `compose` et `curl` : scénario « Verify » de la story.
