---
title: 'Backend : membres, présence et propriétaire'
type: feature
ticket: '4'
created: '2026-12-14'
status: done
baseline_revision: 'd17f289cd86c9b64ed56b695e428104f6e0475be'
route: full
route_source: pinned
risk: high
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml
  - docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E04-REQ-41, E04-REQ-45, E04-REQ-46, E04-REQ-47, E04-REQ-48, E04-REQ-49, E04-REQ-50, E04-REQ-51, E04-REQ-52, E04-REQ-53, E04-REQ-54, E04-REQ-55, E01-REQ-31, E01-REQ-33, E01-REQ-45 ; INV-1, INV-2, INV-8

**Problem:** Dans un serveur, le propriétaire ne peut ni régler le pseudo d'un membre ni transférer son rôle, la présence ne part qu'aux co-membres de groupe, et l'exclusion sur soi répond `422` au lieu de `403`.

**Approach:** Ajouter `PUT /servers/{id}/owner` avec sa ligne d'audit `owner.transferred` (migration `0019_audit_log_owner`), passer le pseudo par `require_manager`, fermer l'exclusion d'un serveur avant tout autre contrôle, et élargir `presence::fan_out` à tous les espaces. Le reste (liste, départ, `409 owner_cannot_leave`, liens) existe déjà : on le prouve par des tests.

## Boundaries & Constraints

**Always:** INV-1 (autorisation côté backend), INV-2 (non-membre : `404` avant toute autre règle), INV-8 (la ligne d'audit s'écrit dans la transaction du transfert). Toute écriture prend `spaces` en `FOR UPDATE` par `lock_space` avant tout contrôle (AD-39). Les trames partent après le commit. AD-46, AD-50.

**Never:** changer membres, départ, exclusion, succession ou pseudo des groupes de E03 ; changer la présence entre amis ; toucher la succession à la suppression du compte (story 4.5) ; ouvrir l'exclusion ou le bannissement (E05) ; ajouter `member.updated` au transfert (le contrat ne livre que `space.updated`).

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E04-REQ-45 | liste | B appelle `GET /spaces/{id}/members` ; `gateway` muet | pseudos, `is_owner` vrai pour A seul ; `presence` `null` | — |
| E04-REQ-45 | 1 000 membres | serveur de 1 000 membres | 1 000 entrées en une réponse | — |
| E01-REQ-33 | co-membre de serveur | C, non ami de B, change d'état ; B et C partagent aussi un groupe | B reçoit un seul `presence.updated` | — |
| E01-REQ-31 | invisible | C passe `offline` | `offline` chez ses co-membres de serveur | — |
| E01-REQ-45 | ancien co-membre | C quitte le serveur, puis change d'état | B ne reçoit rien | — |
| E04-REQ-46 | pseudo de soi | B règle son pseudo | `200`, `member.updated` à chaque membre | — |
| E04-REQ-47 | pseudo par le propriétaire | A règle celui de C | `200`, `member.updated` à chaque membre | — |
| E04-REQ-48 | pseudo d'autrui | B règle celui de C | — | `403 permission_denied` |
| E04-REQ-49, E04-REQ-51 | départ | C part avec `successor_id` | `204` ; `member.left` aux restants ; `space.removed` à C ; messages de C gardés ; paramètre ignoré | — |
| INV-2 | accès perdu | C, parti, lit un salon | — | `404 not_found` |
| E04-REQ-50 | propriétaire retenu | A part | A reste membre | `409 owner_cannot_leave` |
| E04-REQ-52 | lien gardé | C crée un lien, part ; D l'accepte | `201` | — |
| E04-REQ-52 | révocation après départ | A révoque le lien de C parti | `204` | — |
| E04-REQ-53 | exclusion fermée | A exclut C ; A cible son propre id | — | `403 permission_denied` les deux fois |
| E04-REQ-54, E04-REQ-55 | transfert | A transfère à B | `200` ; `owner_id` = B ; `space.updated` à chaque membre ; une ligne `owner.transferred`, `target_user_id` = B | — |
| E04-REQ-54 | vers soi | A se nomme | `200`, aucune ligne d'audit, aucune trame | — |
| E04-REQ-54 | vers un non-membre | A nomme D | — | `404 not_found` |
| E04-REQ-41 | transfert réservé | B transfère | — | `403 permission_denied` |
| AD-46 | concurrence | A transfère à B pendant que B part, 50 fois | un seul propriétaire, membre du serveur | l'un des deux reçoit `409` ou `404` |

</frozen-after-approval>

## Code Map

- `services/core/src/servers.rs` -- routes `/servers…` ; `owner_tx` (L222) ouvre la transaction, verrouille, vérifie serveur (`404`) et propriétaire (`403`) : à réutiliser pour le transfert.
- `services/core/src/spaces.rs` -- `transfer_admin` (L408) : modèle du transfert (soi → `200` sans écriture, audit, `push_space_updated`). `require_manager` (L86), `space_json`, `member_ids`, `push_space_updated`.
- `services/core/src/members.rs` -- `set_nickname` (L486 `require_admin`) ; `exclude` (L424) ; `leave` déjà conforme (propriétaire `409`, `successor_id` lu seulement pour un admin de groupe).
- `services/core/src/presence.rs` -- `fan_out` (L99) filtre `s.kind = 'group'`.
- `services/core/src/audit.rs` -- `record` à réutiliser.
- `services/core/migrations/0015_audit_log_actions.sql` -- modèle de `0019`.
- `services/core/src/invites.rs` -- `revoke_invite` (L214) : propriétaire ou créateur, déjà conforme ; acceptation indépendante du créateur.
- `services/core/tests/servers.rs` -- `club(&core)` (A propriétaire, B, C), tests `the_owner_cannot_leave_a_server` et `exclusion_is_closed_on_a_server` à garder.
- `services/core/tests/members.rs` -- `members_list_carries_presence_or_null`, `presence_reaches_co_members_once_and_stops_after_leaving` : modèles pour les groupes.
- `services/core/tests/support/mod.rs` -- `Core`, `frames`, `presence_changed`, `responder`, `club`, `trio`.

## Tasks & Acceptance

**Execution:**
- [x] `services/core/migrations/0019_audit_log_owner.sql` -- `DROP` puis `ADD` de `audit_log_action_check` avec les quatre actions -- E04-REQ-55.
- [x] `services/core/src/servers.rs` -- route `PUT /servers/{space_id}/owner` : `owner_tx`, corps `{ user_id }` (`422` illisible), cible non membre `404`, soi `200` sans écriture, sinon `UPDATE servers SET owner_id`, `audit::record(.., "owner.transferred", Some(target), None)`, `space_json`, `member_ids`, commit, `push_space_updated` -- E04-REQ-41, E04-REQ-54, E04-REQ-55.
- [x] `services/core/src/members.rs` -- `set_nickname` : `require_manager` au lieu de `require_admin` ; `exclude` : juste après `lock_space`, `403 permission_denied` si l'espace est un serveur -- E04-REQ-47, E04-REQ-48, E04-REQ-53.
- [x] `services/core/src/presence.rs` -- `fan_out` : co-membres de tout espace ; mettre à jour les doc-commentaires -- E01-REQ-33, E01-REQ-31, E01-REQ-45.
- [x] `services/core/tests/owner.rs` (nouveau) -- un test par ligne de la matrice, dont le test de concurrence répété 50 fois -- preuve.

**Acceptance Criteria:**
- WHEN le transfert échoue (`403`, `404`, `422`), the system shall laisser `owner_id` et `audit_log` inchangés.
- WHILE un membre est dans un groupe, the system shall garder le comportement E03 du pseudo et de l'exclusion (tests `groups.rs` et `members.rs` verts sans changement).

## Implementation Notes

- `transfer_owner` est en fin de `servers.rs` et passe par `owner_tx`, comme les routes d'organisation.
- `tests/owner.rs` : 11 tests, un par ligne de la matrice ; la course transfert contre départ tourne 50 fois.
- Verdict de `verificateur` : fmt, clippy, `cargo test -p core` (185 tests) et `cargo test --workspace` (349 tests) sont verts.

## Plan Change Log

## Review Triage Log

Passe 1 (lentille quick, plus audit de la matrice) : 0 high, 1 medium, 2 low, 3 false, 0 maybe-false.

| Constat | Verdict | Route | Preuve ou action |
|---|---|---|---|
| Test du départ : `successor_id` passé dans le corps, alors que `leave` le lit dans la query | medium | patch | La ligne « successeur ignoré » n'était pas prouvée. Le test appelle maintenant `?successor_id=`. |
| Test de présence : départ du groupe simulé par un `DELETE` SQL | low | patch | Correction directe : départ par `DELETE /spaces/{group}/members/me`. |
| `PUT /servers/{id}/owner` rend `422` sur corps illisible, absent de `contract.yaml` | low | defer | Le contrat appartient à l'architecte. Entrée ajoutée à `docs/deferred-work.md`. |
| Invisible non exercé : le test publie `offline` | false | rejet | `gateway` publie `offline` pour un invisible ; `core` relaie sans transformer, comme le test E01 `invisible_friend_shows_offline_in_list_and_frame`. |
| Course transfert contre départ : `tokio::join!` sans recouvrement garanti | false | rejet | Les deux requêtes tournent en même temps sur le routeur, et le verrou `spaces` `FOR UPDATE` les sérialise. La note de la story exige l'invariant final, que le test vérifie à chacun des 50 tours. |
| Coût de la diffusion de présence dans un serveur de 1 000 membres | false | rejet | AD-50 impose cette diffusion, et la story 4.6 (test de charge) mesure le coût. |

## Design Notes

- Ordre du transfert, comme `transfer_admin` : verrou et appartenance de l'appelant (`404`), serveur (`404`), propriétaire (`403`), corps, appartenance de la cible (`404`), puis soi. Le verrou `FOR UPDATE` de `spaces` sérialise transfert et départ : le test de concurrence n'exige aucun verrou de plus.
- La fermeture de l'exclusion d'un serveur passe avant `cannot_target_self` : « 403 pour tout le monde » vaut aussi pour son propre id.
- Pas de nouvelle requête de présence : `presence::query` sert déjà la liste ; l'état `offline` d'un invisible vient de `gateway`.

## Verification

**Commands:**
- `docker compose -f compose.test.yaml up -d` -- expected: postgres 5433 et NATS 4223 prêts.
- `cargo fmt --all -- --check` -- expected: aucun écart.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: aucun avertissement.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test -p core` -- expected: vert, dont `tests/owner.rs`.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test --workspace` -- expected: vert.
