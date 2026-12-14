---
title: "Backend : rejoindre par lien d'invitation"
type: feature
ticket: '2'
created: '2026-12-14'
status: done
baseline_revision: '902a12e26c36a764f16afe1311cc72b0525261ed'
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
  - docs/initiative-messagerie/tickets/epic-serveurs-et-salons/tickets/story-backend-rejoindre-par-lien-d-invitation.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E04-REQ-03, E04-REQ-08, E04-REQ-09, E04-REQ-21, E04-REQ-22, E04-REQ-23, E04-REQ-24, E04-REQ-25, E04-REQ-26, E04-REQ-27, E04-REQ-28, E04-REQ-29, E04-REQ-30 ; INV-1, INV-2, INV-6.

**Problem:** un serveur ne s'agrandit que par l'ajout direct d'un ami ; aucun lien d'invitation n'existe.

**Approach:** migration `0018_invites` ; module `invites.rs` avec les cinq routes du contrat (`/servers/{id}/invites…`, `/invites/{code}…`) ; l'acceptation passe par `members::join_server`, la fonction d'entrée unique de la story 4.1 (AD-48). Requirements EARS complets : la story (section Requirements), qui fait foi.

## Boundaries & Constraints

**Always:** INV-1 (membre, puis propriétaire ou créateur pour la révocation), INV-2 (`404` à un non-membre sur `/servers/{id}/invites…` avant tout autre contrôle ; l'aperçu ne porte ni conversation ni message), INV-6 (refus de taille et de plafond rendus par `join_server`, partagé avec l'ajout direct). AD-48, AD-51. Ordre des verrous : `spaces`, verrou de paire (ajout direct seulement), `invites`, `profile_copies`, `conversations`. Ordre des réponses d'acceptation : `404` inconnu, `200` membre, `410` inactif, `409` taille ou plafond.

**Never:** lien d'un créateur parti (story 4.4) ; `creator_id` à `null` à la suppression du compte et part d'export `core.invites` (story 4.5) ; purge des liens inactifs ; refus d'un banni (E05). Aucun changement de comportement de l'ajout direct ni des groupes et MP.

## I/O & Edge-Case Matrix

La table Verification de la story est la matrice ; chaque ligne devient au moins un test `#[sqlx::test]` dans `services/core/tests/invites.rs`. S'y ajoute la note de risque : acceptation, ajout direct et envoi concurrents sur un même serveur, 50 tours, aucun `500` ni interblocage.

</frozen-after-approval>

## Code Map

- `services/core/migrations/` -- dernière `0017_channels`. Ajouter `0018_invites.sql` : `code text PK`, `space_id uuid NOT NULL REFERENCES spaces ON DELETE CASCADE`, `creator_id uuid` (sans FK, comme `servers.owner_id`), `created_at timestamptz NOT NULL DEFAULT now()`, `expires_at timestamptz`, `max_uses int`, `uses int NOT NULL DEFAULT 0 CHECK (uses >= 0)`, `revoked_at timestamptz` ; index `invites (space_id)`, `invites (creator_id)`.
- `crates/common/src/error.rs` -- `ProblemCode::InviteExpired` (`invite_expired`, `410 GONE`, titre « Invite expired »). Suivre les `match` existants, comme `OwnerCannotLeave`.
- `services/core/Cargo.toml` -- `rand.workspace = true` (racine : `rand = "0.10.4"`). API de rand 0.10 à lire dans `~/.cargo/registry/src/*/rand-0.10.4/`, pas de mémoire.
- `services/core/src/members.rs` -- `join_server` (l. ~240) : fonction d'entrée, réutilisée telle quelle. Elle attend `spaces` et la copie de l'entrant en `FOR UPDATE`, l'absence d'appartenance contrôlée ; elle pousse `member.updated` à tous et `space.updated` à l'entrant. Ne pas toucher `add_member`.
- `services/core/src/spaces.rs` -- réutiliser `parse_space_id`, `space_json`, `validation`. `lock_space` rend `404` pour un non-membre : bon pour création et révocation, pas pour l'acceptation (l'acteur n'est pas membre) : y prendre `SELECT … FROM spaces WHERE id = $1 FOR UPDATE` directement.
- `services/core/src/profiles.rs` -- `lock_exclusive` : copie de l'entrant en `FOR UPDATE` (plafond de serveurs sans course).
- `services/core/src/servers.rs` -- modèle des handlers (contrôle membre + `kind = 'server'` en une requête, `404` sinon).
- `services/core/src/lib.rs` -- `pub mod invites;` et `.merge(invites::routes())`.
- `services/core/tests/servers.rs` -- helpers `fill_servers`, `create`, remplissage à 999 membres par `generate_series` : à recopier dans `tests/invites.rs`. `Core::call(.., None)` envoie un corps vide sans `Content-Type`.
- `services/core/tests/{servers,members,groups,…}.rs` -- ne pas modifier : non-régression.

## Tasks & Acceptance

**Execution:**
- [x] `services/core/migrations/0018_invites.sql` -- table et index -- arch-epic, Data schema.
- [x] `crates/common/src/error.rs` -- `InviteExpired` 410 -- contrat `errors`.
- [x] `services/core/Cargo.toml`, `services/core/src/invites.rs`, `services/core/src/lib.rs` -- les cinq routes -- E04-REQ-21 à 30, E04-REQ-03, 08, 09.
- [x] `services/core/tests/invites.rs` -- un test par ligne de la table Verification de la story, plus le test de concurrence répété 50 fois -- preuve.

**Acceptance Criteria:**
- Chaque ligne de la table Verification de la story a un test vert.
- WHEN acceptations, ajouts directs et envois tournent en concurrence sur un serveur, 50 tours, the system shall ne rendre aucun `500` et ne bloquer aucune requête.
- WHEN `cargo test -p core` tourne, the system shall garder verts, sans modification, les tests existants de `core`.
- WHEN `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` et `cargo fmt --all --check` tournent, the system shall rendre zéro erreur.

## Implementation Notes

- `codeur` : plan suivi sans écart. Les requêtes SQL à format dynamique passent par `sqlx::AssertSqlSafe`, déjà employé dans `core`. 17 tests dans `tests/invites.rs`.
- Après relecture : dans `accept`, les contrôles membre (`200`) et lien inactif (`410`) passent avant `profiles::lock_exclusive`. L'ordre des verrous `spaces`, `invites`, `profile_copies` ne change pas.

## Plan Change Log

## Review Triage Log

Passe 1 (lentille `quick`) : high 0, medium 0, low 6, false 0.

| Constat | Verdict | Route | Preuve ou action |
|---|---|---|---|
| `list_invites` : `ORDER BY created_at` vise l'alias texte de `to_char`, pas la colonne `timestamptz` | low | patch | Vérifié : PostgreSQL résout d'abord un nom simple de `ORDER BY` sur les colonnes de sortie. Le tri porte donc sur un texte à la milliseconde. Correctif : table aliasée, tri sur `i.created_at, i.code`. |
| `accept` : `lock_exclusive` avant le contrôle d'appartenance ; un compte en cours de suppression reçoit `403 dm_refused` au lieu de `200` ou `410` | low | patch | Vérifié dans `profiles.rs` (`deleted_at`). Correctif : contrôles membre et lien inactif avant le verrou de la copie. |
| Test du membre qui accepte : seul le lien expiré est essayé (E04-REQ-26) | low | patch | Correctif : boucle sur les liens expiré, révoqué et épuisé. |
| Lien inconnu : `accept` n'est essayé qu'avec des codes mal formés | low | patch | Correctif : `accept` d'un code bien formé et inconnu → `404`. |
| `422` : le champ fautif n'est jamais vérifié | low | patch | Correctif : le champ est vérifié pour les deux valeurs hors liste et pour un corps illisible. |
| Aperçu (INV-2) : seule l'absence de sous-chaînes est vérifiée | low | patch | Correctif : test sur l'ensemble exact des clés de l'aperçu et de `space`. |

## Design Notes

- **Lien actif** (SQL, une seule définition, constante du module) : `revoked_at IS NULL AND (expires_at IS NULL OR expires_at > now()) AND (max_uses IS NULL OR uses < max_uses)`.
- **Corps de création** : `Bytes` ; vide → objet vide ; sinon objet JSON (`422 validation_failed` champ `body` si illisible). Clé absente → défaut (86400 ; `null`). Clé à `null` → sans limite. Entier hors `[1800, 3600, 21600, 43200, 86400, 604800]` ou `[1, 5, 10, 25, 50, 100]`, ou non entier → `422` avec le champ fautif. Les listes vivent en constantes du module.
- **Code** : 12 caractères tirés de `[A-Za-z0-9]` par `rand` (distribution `Alphanumeric`). `INSERT … ON CONFLICT (code) DO NOTHING`, nouvel essai jusqu'à 3 fois, puis `500`. Un code de chemin qui n'a pas 12 caractères alphanumériques → `404` sans requête.
- **Création** : membre d'un serveur (`kind = 'server'`) sinon `404`, en une requête sans verrou ; puis corps. `201` + `invite` (`code`, `space_id`, `creator_id`, `created_at`, `expires_at`, `max_uses`, `uses`, dates par `crate::ts`).
- **Liste** : membre sinon `404` ; propriétaire (`servers.owner_id`) : tous les liens actifs ; autre membre : `creator_id = me`. Tri `created_at, code`. Réponse `{ "invites": [...] }`.
- **Révocation** : membre sinon `404` ; lien de ce serveur sinon `404` ; ni propriétaire ni créateur → `403` ; `UPDATE invites SET revoked_at = now() WHERE code = $1 AND revoked_at IS NULL` (déjà révoqué : 0 ligne, `204`). Un seul verrou de ligne : aucun interblocage avec l'acceptation.
- **Aperçu** : lien inconnu `404` ; inactif `410` pour tous ; sinon `{ code, expires_at, space: { space_id, name, icon_file_id, member_count }, is_member }`. Rien d'autre (INV-2).
- **Acceptation**, une transaction :
  1. `space_id` du lien sans verrou ; inconnu → `404`.
  2. `spaces` `FOR UPDATE` (disparu → `404`), puis `invites` `FOR UPDATE` avec l'état actif calculé (disparu → `404`).
  3. `profiles::lock_exclusive(acteur)`.
  4. Déjà membre → commit, `200` + `space_json`, aucune trame.
  5. Inactif → `410`.
  6. `members::join_server` (`409 space_full`, `409 server_limit_reached`) ; `UPDATE invites SET uses = uses + 1` ; `space_json` ; commit ; publier les trames ; `201` + `space`.
- **Entrée unique** : aucune copie des plafonds dans `invites.rs` ; seul `join_server` les contrôle. Le test « Entrée unique » compare les deux corps `409`.
- **Concurrence** (tests) : `tokio::join!` de deux `core.call`, comme `concurrent_sends_get_consecutive_seq` de `tests/servers.rs`. Test de 50 tours : par tour, un nouvel utilisateur accepte, un ami est ajouté, un membre envoie, en parallèle ; aucun statut `5xx`, le tout sous `tokio::time::timeout`.

## Verification

**Commands:**
- `docker compose -f compose.test.yaml up -d` puis `cargo test -p core --test invites` -- expected: tous verts.
- `cargo test -p core` -- expected: vert, anciens tests inchangés.
- `cargo test --workspace` -- expected: vert.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: aucun avertissement.
- `cargo fmt --all --check` -- expected: aucun écart.
