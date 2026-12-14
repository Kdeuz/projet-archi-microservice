---
title: 'Backend : rôles et droits dans un serveur'
type: feature
ticket: '1'
created: '2026-12-14'
status: built
baseline_revision: 'a69f107cf40471c183fb0fac1c08f41ccc05b358'
route: full
route_source: pinned
risk: high
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/contract.yaml
  - docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md
  - docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml
  - docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/tickets/story-backend-roles-et-droits-dans-un-serveur.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E05-REQ-01, E05-REQ-02, E05-REQ-04, E05-REQ-05, E05-REQ-06, E05-REQ-07, E05-REQ-08, E05-REQ-09, E05-REQ-10, E05-REQ-11, E05-REQ-12, E05-REQ-13, E05-REQ-14, E05-REQ-15, E05-REQ-16, E05-REQ-17, E05-REQ-21, E05-REQ-22, E05-REQ-23, E05-REQ-24, E05-REQ-25, E05-REQ-66 ; INV-1, INV-2, INV-8

**Problem:** `core` décide chaque action privilégiée d'un serveur par l'identité du propriétaire ; aucun rôle ni droit n'existe, et tout membre invite.

**Approach:** migration `0020_roles`, module `permissions` (droits effectifs et rang, AD-58, AD-59), module `roles` (routes des rôles, de l'ordre, des droits par défaut, des rôles et droits en propre d'un membre). Invitation et ajout d'un ami au serveur passent par `invite_members`. `space` porte `my_permissions` et `my_rank` ; `member` porte `role_ids` et `permissions` (AD-65).

## Boundaries & Constraints

**Always:** INV-1 : chaque route privilégiée lit les droits par `permissions` sous le verrou `spaces` de la route (AD-39, AD-58). INV-2 : un non-membre reçoit `404 not_found` avant tout contrôle de droit. INV-8 : chaque action réussie écrit sa ligne `audit_log` dans sa transaction, `details` selon `audit_details`, sans nom ni identifiant d'utilisateur. Trames après le commit. Valeurs de droit hors des huit : `422 validation_failed` et `CHECK` en base. Ordre des verrous de E03 et E04 inchangé.

**Never:** réglages, organisation, transfert, suppression réservés au propriétaire (AD-46) : inchangés. Tests E04 des liens d'invitation : verts sans modification. Hors story : droits en propre et contrôles d'admin d'un groupe (5.2 ; `PUT …/permissions` et `…/roles` sur un groupe répondent `404` ici), salons privés et `server.layout.updated` filtré (5.3), muet, exclusion par droit, bannissement (5.4), signalement, retrait par droit (5.5), lecture du journal et export (5.6). Aucune crate ajoutée.

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E05-REQ-02 | union | C sans rôle ; défaut `{invite_members}` ; rôle `mute_members` ; `view_audit_log` en propre | `my_permissions` = union des trois | — |
| E05-REQ-04 | sommet | A propriétaire sans rôle | huit droits ; `my_rank` `null` | — |
| Nom d'un rôle | validation | vide, 101 scalaires, caractère de contrôle ; deux « modo » | `422` ×3 ; `201` ×2 | `validation_failed` |
| E05-REQ-07 | migration | serveur créé avant `0020`, puis un nouveau | `default_permissions` = `{invite_members}` pour les deux | — |
| E05-REQ-10, E05-REQ-16 | création | A crée « modo » puis « admin » | `201` ; « admin » position 1, « modo » 2 ; `server.roles.updated` à chaque membre | — |
| E05-REQ-11 | plafond | 51e rôle | refus | `409 roles_full` |
| E05-REQ-01 | droit inconnu | `fly` dans un rôle | refus | `422 validation_failed` |
| E05-REQ-05 | sans droit | C sans `manage_roles` crée un rôle | aucun rôle créé | `403 permission_denied` |
| E05-REQ-15, E05-REQ-09 | attribution | A attribue « modo » (`kick_members`) à B | `200` membre ; B reçoit `space.updated` avec `kick_members` et `my_rank` | — |
| E05-REQ-13, E05-REQ-14 | ordre | ordre complet ; puis ordre sans un rôle | `200` ; positions inchangées au second | `409 roles_outdated` |
| E05-REQ-21, E05-REQ-23 | hiérarchie | B rang 2 attribue un rôle de position 2 à C, ou règle les rôles d'un membre de rang 2 | refus | `403 permission_denied` |
| E05-REQ-24 | droits détenus | B, `manage_roles` sans `ban_members`, crée un rôle avec `ban_members` | refus | `403 permission_denied` |
| E05-REQ-22, E05-REQ-25 | sommet, soi | B règle les rôles de A ; B, ou A, règle les siens | `403` ; `422` | `cannot_target_self` avant le sommet |
| E05-REQ-06, E05-REQ-08 | défaut | A retire `invite_members` des défauts ; C crée un lien ; C ajoute un ami | refus ×2 ; autre que A sur la route : `403` | `403 permission_denied` |
| E05-REQ-17 | en propre | A accorde `invite_members` en propre à C | `200` ; C crée un lien, `201` ; `my_rank` = 1 | — |
| E05-REQ-12 | suppression | A supprime « modo » | `204` ; B n'a plus le rôle ; positions sans trou | — |
| E05-REQ-66 | journal | chaque action | une ligne par action dans la transaction ; aucun nom dans `details` | — |
| INV-2 | non-membre | liste des rôles | refus | `404 not_found` |

</frozen-after-approval>

## Code Map

- `services/core/migrations/0019_audit_log_owner.sql` -- forme de la réécriture `audit_log_action_check` à reprendre ; quatre actions actuelles.
- `services/core/src/spaces.rs` -- `lock_space` (verrou `FOR UPDATE` + `404`), `space_json` (forme `space`), `push_space_updated`, `member_ids`, `require_owner`, `check_name`. Appelants de `space_json`/`push_space_updated` : `spaces.rs`, `members.rs` (`add_member`, `join_server`, `remove_member`), `settings.rs` (`update_space`), `servers.rs` (`create_server`, `transfer_owner`), `invites.rs` (`accept`, aperçu).
- `services/core/src/members.rs` -- `member_json`/`one_member` (forme `member`), `add_member` (branche serveur : tout membre aujourd'hui), `is_member`.
- `services/core/src/invites.rs` -- `create_invite` : connexion simple sans verrou, `require_server_member` ; à passer en transaction.
- `services/core/src/servers.rs` -- `owner_tx` (modèle verrou + serveur `404` + propriétaire `403`), `same_set` (comparaison d'ensembles, à rendre `pub(crate)` et réutiliser).
- `services/core/src/audit.rs` -- `record` écrit `details = {}` ; il faut une variante avec `details`.
- `crates/common/src/error.rs` -- `ProblemCode` et son statut ; ajouter `RolesFull` (409 `roles_full`), `RolesOutdated` (409 `roles_outdated`).
- `services/core/src/config.rs` -- modèle des plafonds par variable d'environnement.
- `services/core/tests/support/mod.rs` -- `Core`, `club` (A propriétaire, B, C), `frames`, `drain`, `none`, `count`.
- Tests qui comparent `data.space` d'une trame au corps HTTP pour chaque membre : `tests/groups.rs:108`, `tests/settings.rs:62`, `tests/settings.rs:114`.

## Tasks & Acceptance

**Execution:**
- [x] `services/core/migrations/0020_roles.sql` -- `servers.default_permissions text[] NOT NULL DEFAULT '{invite_members}'` ; `members.permissions text[] NOT NULL DEFAULT '{}'` ; table `roles (id uuid PK, space_id uuid NOT NULL REFERENCES spaces ON DELETE CASCADE, name text NOT NULL, position int NOT NULL CHECK (position >= 1), permissions text[] NOT NULL DEFAULT '{}', created_at)` avec `UNIQUE (space_id, position) DEFERRABLE INITIALLY DEFERRED` ; table `member_roles (space_id, user_id, role_id)`, PK des trois, FK `(space_id, user_id)` vers `members` et `role_id` vers `roles`, `ON DELETE CASCADE`, index sur `role_id` ; `CHECK (col <@ ARRAY[huit droits])` sur les trois `text[]` ; `audit_log_action_check` réécrit avec les quatre actions plus `role.created`, `role.updated`, `role.deleted`, `roles.reordered`, `member.roles_changed`, `member.permissions_changed`, `server.permissions_changed` -- schéma AD-58, AD-59, AD-64.
- [x] `crates/common/src/error.rs` -- codes `roles_full`, `roles_outdated` (409).
- [x] `services/core/src/config.rs` -- `server_max_roles` (`SERVER_MAX_ROLES`, 50), `role_name_max_chars` (`ROLE_NAME_MAX_CHARS`, 100).
- [x] `services/core/src/permissions.rs` (nouveau, déclaré dans `lib.rs`) -- liste canonique des huit droits ; `parse` d'une liste (inconnu : `422`, doublons ôtés, ordre canonique) ; `Rank` (`Top` ou niveau) et règle « agit sur » ; `Effective { permissions, rank }` ; une requête pour des couples (espaces, utilisateur optionnel) ; `effective(conn, space, user)` et `require(conn, space, user, droit)` (`403`) ; `all_members(conn, space)` pour comparer avant/après -- AD-58, AD-59.
- [x] `services/core/src/spaces.rs` -- `space_json` prend le spectateur et ajoute `my_permissions`, `my_rank`, `server.default_permissions` ; `push_space_updated` devient asynchrone, lit les droits de chaque destinataire dans la transaction ; mettre à jour chaque appelant (Code Map) pour que corps et trames portent la vue de leur destinataire -- AD-65.
- [x] `services/core/src/members.rs` -- `member` gagne `role_ids` (position croissante) et `permissions` ; `add_member` sur un serveur exige `invite_members` (`403`) après le contrôle de soi -- E05-REQ-08.
- [x] `services/core/src/invites.rs` -- `create_invite` en transaction : `lock_space`, serveur (`404`), `invite_members` (`403`), puis corps et insertion ; liste et révocation inchangées -- E05-REQ-08, INV-1.
- [x] `services/core/src/roles.rs` (nouveau, routes fusionnées dans `lib.rs`) -- `GET`, `POST /servers/{id}/roles` ; `PATCH`, `DELETE /servers/{id}/roles/{role_id}` ; `PUT /servers/{id}/roles/order` ; `PATCH /servers/{id}/default-permissions` ; `PUT /spaces/{id}/members/{user_id}/roles` et `…/permissions` (serveur seul ici). Contrôles, audit et trames : Design Notes -- E05-REQ-06, E05-REQ-10 à E05-REQ-17, E05-REQ-21 à E05-REQ-25, E05-REQ-66.
- [x] `services/core/tests/groups.rs`, `services/core/tests/settings.rs` -- aux trois lignes du Code Map, comparer la trame au corps sans `my_permissions` ni `my_rank`, et vérifier ces deux champs pour le destinataire. Aucun autre test existant ne change.
- [x] `services/core/tests/roles.rs` (nouveau) -- une fonction par ligne de la matrice, plus le test de concurrence (Design Notes). E05-REQ-07 : base nue, `sqlx::raw_sql` de chaque migration de `MIGRATOR`, insertion d'un serveur juste avant la version 20, puis comparaison avec un serveur créé après.

**Acceptance Criteria:**
- INV-1 : QUAND une route de cette story vérifie un droit, `core` doit le lire dans la transaction qui tient `spaces` en `FOR UPDATE`.
- E05-REQ-09 : QUAND `core` a commité un changement de rôle, d'ordre, d'attribution, de droit en propre ou de défaut, `core` doit livrer `space.updated` avec `my_permissions` et `my_rank` à chaque membre dont les droits ou le rang changent.
- QUAND deux réordonnancements et une création concurrents se terminent, les positions des rôles du serveur doivent valoir exactement 1 à n (test répété 50 fois).
- QUAND `cargo test --workspace`, `cargo clippy` et `cargo fmt --check` tournent, ils doivent être verts.

## Implementation Notes

- Écarts de `codeur`, acceptés : `without_rights` ajouté à `tests/support/mod.rs` ; `PATCH` d'un rôle sans `name` ni `permissions` : `422` ; `permissions` optionnel à la création ; l'attribution exige les droits de chaque rôle ajouté (AD-59, « n'accorde que des droits qu'il détient ») ; défauts identiques : `200` sans écriture ; suppression et réordonnancement n'envoient pas `member.updated` (le client lit `server.roles.updated`).
- `create_invite` prend `spaces` en `FOR UPDATE` : création de liens sérialisée par serveur.
- Scénario manuel `compose` + `curl`/`websocat` non joué.

## Plan Change Log

## Review Triage Log

Passe 1 (lentille `quick`, `relecteur`) : high 0, medium 1, low 2, false 1, maybe-false 0.

| Verdict | Route | Constat | Preuve ou action |
|---|---|---|---|
| medium | defer | Le décalage des positions à la création ou suppression d'un rôle change le rang des détenteurs de rôle ; un acteur de rang 1 qui crée un rôle passe rang 2 et dépasse les membres à droits en propre (rang fixe 1). | Vrai, mais c'est la règle AD-59 (position 1 + décalage, rang = position max, en propre = 1), que le code applique à la lettre. À trancher par Winston ; reporté dans `docs/deferred-work.md`. |
| low | patch | Sous-requêtes `member_roles` ⋈ `roles` sans `r.space_id = mr.space_id`. | Inatteignable par le code (`set_member_roles` filtre), correction directe : ajout de la condition dans `permissions.rs` et `members.rs`. |
| low | patch | `tests/roles.rs`, fin de `nobody_grants_a_permission_it_does_not_hold` : commentaire faux, assertion sans objet. | Commentaire et appel retirés. |
| false | reject | Contrat `422` pour `manage_roles` en groupe contre `404` ici. | Le plan (Never) renvoie les groupes à 5.2 ; le contrat décrit l'état final de l'epic. |

## Design Notes

**Droits effectifs, une requête.** Par couple (espace, membre) : sommet = `servers.owner_id` ou `groups.admin_id` ; droits = `members.permissions` ∪ `servers.default_permissions` ∪ droits des rôles (`member_roles` ⋈ `roles`) ∪ `{invite_members}` si `groups.add_policy = 'all_members'` ; rang = `max(roles.position)` des rôles du membre, sinon 1 si `members.permissions` non vide, sinon 0. Le groupe est calculé ici pour que `space` ait une seule forme ; ses routes restent à 5.2. Sommet : les huit droits, `my_rank` `null`.

**Ordre des contrôles d'une route de rôle.** `lock_space` (`404`) → serveur, sinon `404` → [`…/members/{user_id}/…` : cible égale à l'appelant, `422 cannot_target_self`] → droit (`manage_roles`, ou sommet pour `…/order` et `…/default-permissions`) `403` → objet visé : rôle du serveur ou membre, sinon `404` → cible au sommet `403` → hiérarchie `403` → corps `422` → droits ajoutés non détenus `403` → plafond `409`. Un identifiant illisible dans le chemin vaut `404`.

**Hiérarchie.** `acts_on(actor, target)` : acteur `Top` et cible non `Top`, ou deux niveaux avec acteur strictement supérieur. Rôle réglable si acteur `Top` ou `position < rang acteur`. Attribution : chaque rôle ajouté ou retiré passe ce test ; un rôle d'un autre serveur : `422 validation_failed` (champ `role_ids`). « Droits détenus » porte sur les droits ajoutés (nouvelle liste moins l'ancienne).

**Positions.** Liste et trame `server.roles.updated` `{ space_id, roles }` par position croissante. Création : `UPDATE roles SET position = position + 1 WHERE space_id = $1`, puis insertion en 1 ; la contrainte différée accepte le décalage. Suppression : `position - 1` au-dessus de l'ancienne. Ordre : `role_ids` du plus bas au plus haut ; ensemble différent ou doublon : `409 roles_outdated` sans écriture ; position = index + 1.

**Trames et journal.** Avant l'écriture, `permissions::all_members` ; après, de nouveau ; `space.updated` aux membres dont `(droits, rang)` change. Rôles et ordre : `server.roles.updated` à chaque membre. Rôles ou droits d'un membre : `member.updated` à chaque membre. Défauts : `space.updated` à chaque membre (`server.default_permissions` change pour tous). Attribution ou droits inchangés : `200` sans écriture, journal ni trame. `audit::record_details` porte `details` ; `roles.reordered` : `{}` ; `target_user_id` = membre visé pour `member.*`.

```rust
// Golden : rang
match (actor, target) {
    (Rank::Top, Rank::Top) => false,
    (Rank::Top, _) => true,
    (Rank::Level(a), Rank::Level(t)) => a > t,
    (Rank::Level(_), Rank::Top) => false,
}
```

**Concurrence.** Chaque écriture prend `spaces` en `FOR UPDATE` : création et ordres se sérialisent. Le test lance deux `PUT …/order` et un `POST …/roles` par `tokio::join!`, 50 fois, et vérifie `SELECT array_agg(position ORDER BY position)` = `1..n` ; un `409 roles_outdated` est attendu et accepté.

## Verification

**Commands:**
- `docker compose -f compose.test.yaml up -d` -- expected: postgres 5433 et NATS 4223 prêts.
- `cargo fmt --all -- --check` -- expected: aucun écart.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: aucun avertissement.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test -p core --test roles` -- expected: vert.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test --workspace` -- expected: vert, `tests/invites.rs` compris sans modification.

**Manual checks (if no CLI):**
- Pile `compose`, `curl` et `websocat` : scénario « Verify » de la story.
