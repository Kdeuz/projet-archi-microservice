---
title: 'Backend : rang plancher des droits en propre'
type: bugfix
ticket: '9'
created: '2026-12-15'
status: built
baseline_revision: 'adb7fceb1f8d69c2ed5d06b6cc534f146c634ac0'
route: full
route_source: pinned
risk: medium
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/adr/ADR-0007-rang-plancher-des-droits-en-propre.md
  - docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md
  - docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/contract.yaml
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E05-REQ-09, E05-REQ-10, E05-REQ-21, E05-REQ-23 ; INV-1

**Problem:** Le rang d'un membre vaut la plus haute position de ses rôles, et les droits en propre seuls donnent le rang 1. Une création de rôle décale les positions : le détenteur du rôle le plus bas passe au-dessus d'un membre à droits en propre seuls, et une suppression produit l'effet inverse.

**Approach:** Appliquer ADR-0007 dans `core` : le rang d'un rôle vaut sa position plus 1, le rang d'un membre vaut le plus haut rang de ses rôles, et les droits en propre seuls restent au rang 1. `Rank::manages_role` compare le rang du rôle au rang de l'acteur.

## Boundaries & Constraints

**Always:** INV-1 — chaque contrôle de hiérarchie reste dans `core`. Le sommet reste `Rank::Top` (`my_rank` `null`). Le rang 0 (aucun rôle, aucun droit en propre) et le rang 1 (droits en propre seuls) ne changent pas. Le rang de groupe ne change pas. Le type de `my_rank` (`int | null`) ne change pas.

**Never:** Ne pas changer les positions stockées, `create_role`, `delete_role` ni l'ordre des rôles. Aucune migration. Aucune modification de l'arch-epic, de `contract.yaml` ni de l'ADR : ils décrivent déjà la règle. Pas de frontend : la story 5.7 lit `my_rank`.

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E05-REQ-09 | Rang d'un détenteur | B porte le seul rôle du serveur (position 1) ; C a `kick_members` en propre, sans rôle | `my_rank` de B = 2, de C = 1 | — |
| E05-REQ-21 | Création sans effet | B (seul rôle, `kick_members`) et C (`kick_members` en propre) ; A crée un rôle | B exclut C avant et après la création (`204`) ; C exclut B, avant et après : refus | `403 permission_denied` |
| E05-REQ-21 | Suppression sans effet | Un rôle sous celui de B ; A le supprime | B exclut toujours C (`204`) | — |
| E05-REQ-23 | Frontière du rang de rôle | B de rang R | B règle un rôle de rang R - 1 (`200`) ; un rôle de rang R : refus | `403 permission_denied` |
| E05-REQ-09 | Livraison du rang | Création d'un rôle qui décale le rôle d'un détenteur | Chaque détenteur décalé reçoit `space.updated` avec son nouveau `my_rank` | — |
| INV-1 | Sommet | Propriétaire | `my_rank` `null`, inchangé | — |

</frozen-after-approval>

## Code Map

- `services/core/src/permissions.rs` -- `query` : `role_rank` vient de `max(r.position)` (SQL) puis `Some(position) => position`. `Rank::manages_role(self, position)` : `position < rank`. Seuls points à changer.
- `services/core/src/roles.rs:303,362,565` -- appelants de `manages_role` (réglage, suppression, attribution) : ne pas toucher, ils passent la position brute.
- `services/core/src/roles.rs:516`, `members.rs:498`, `sanctions.rs:70,87` -- `Rank::acts_on` : inchangé.
- `services/core/src/spaces.rs:134-143` -- sérialise `my_rank` par `Rank::json` : inchangé.
- `services/core/tests/roles.rs` -- `club` (A propriétaire, B, C ; défauts `invite_members`), `ladder` (rôles c pos 3, b pos 2, a pos 1 ; B et T portent b), aides `role`, `give`, `own`, `space_of`, `positions`, `types`, `core.frames`. Rangs attendus des détenteurs de rôle à monter de 1 : lignes 128 (1→2), 368 (1→2), 485 (2→3), 748 (3→4), 764 (2→3). Les lignes 136, 713, 724 (sans rôle) restent.
- `services/core/tests/sanctions.rs` -- route d'exclusion `DELETE /spaces/{id}/members/{user_id}` à réutiliser ; ses tests de hiérarchie peuvent dépendre de l'ancienne égalité rôle bas / droit en propre.

## Tasks & Acceptance

**Execution:**
- [x] `services/core/src/permissions.rs` -- `Some(position) => position + 1` ; `manages_role` : `position + 1 < rank` ; doc-commentaires des deux à jour (rang du rôle = position + 1, ADR-0007) -- règle d'ADR-0007.
- [x] `services/core/tests/roles.rs` -- monter de 1 les rangs attendus listés au Code Map et corriger les commentaires qui parlent de positions et de rangs (« rang 2 » de `hierarchy_blocks_equal_or_higher_ranks_and_roles` devient 3, rôle b de rang 3, rôle a de rang 2) -- contrat `my_rank` changé.
- [x] `services/core/tests/roles.rs` -- nouveaux tests : (1) `my_rank` 2 pour le seul détenteur, 1 pour C à droits en propre ; (2) création : C n'exclut pas B (`403`), B exclut C (`204`), A rajoute C et lui rend `kick_members`, A crée un rôle, C n'exclut pas B, B exclut C ; (3) suppression d'un rôle sous celui de B : B exclut C ; (4) frontière R - 1 / R par `PATCH` d'un rôle ; (5) après une création, chaque détenteur décalé reçoit `space.updated` avec `my_rank` + 1 -- matrice.
- [x] `services/core/tests/*.rs` -- tout autre test rouge à cause du nouveau rang : corriger la valeur attendue si le test fixe un rang ; si son scénario reposait sur l'égalité rôle le plus bas / droit en propre, l'adapter et le noter dans Implementation Notes -- effet voulu par ADR-0007.

**Acceptance Criteria:**
- E05-REQ-21: WHEN a role is created or deleted, the system shall keep every comparison between two members whose roles did not change.
- E05-REQ-23: IF an actor outside the top edits a role whose position + 1 is equal to or above its rank, THEN the system shall refuse with `403 permission_denied`.
- E05-REQ-09: WHEN a role holder's highest position changes, the system shall deliver `space.updated` with `my_rank` = highest position + 1.

## Implementation Notes

- Seuls `permissions.rs` et `tests/roles.rs` changent. Aucun autre fichier de `tests/` n'a viré au rouge : dans `sanctions.rs`, B et D portent le même rôle (égalité inchangée), et les tests de groupe n'ont aucun rôle.
- Un nouveau rôle prend la position 1 : l'ordre de création des rôles d'un test fixe leurs positions à rebours.

## Plan Change Log

## Review Triage Log

Passe 1 (lentille `quick`) : high 0, medium 1, low 1, false 1, maybe-false 0.

- medium, patch — `deleting_a_lower_role_changes_no_comparison_between_members` supprimait un rôle au-dessus de celui de B (`held` créé après `under` prend la position 1), donc la position de B ne bougeait pas. Correctif : créer `held` d'abord, vérifier `my_rank` 2 après la suppression, puis les exclusions dans les deux sens.
- low, patch — le doc-commentaire de `ladder` laissait croire que a est créé en premier. Correctif : il décrit les positions finales.
- false — cases non cochées et Implementation Notes vides : constat sur le plan seul, sans défaut du code. Le frontend ne lit pas encore `my_rank` (aucune occurrence hors `services/`) : la story 5.7 l'utilisera.

## Design Notes

Le `+ 1` vit dans le Rust, pas dans le SQL : la colonne `role_rank` garde la position brute, et le `match` la convertit, à côté des rangs 0 et 1.

```rust
Some(position) => position + 1,
// manages_role
Rank::Level(rank) => position + 1 < rank,
```

## Verification

**Commands:**
- `cargo fmt --all -- --check` -- expected: aucun écart
- `cargo clippy -p core --all-targets -- -D warnings` -- expected: aucun avertissement
- `cargo test -p core` -- expected: vert, dont les nouveaux tests de `tests/roles.rs`
