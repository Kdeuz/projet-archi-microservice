---
title: 'Backend : organiser et personnaliser le serveur'
type: feature
ticket: '3'
created: '2026-12-14'
status: done
baseline_revision: '8103125b27b3a71b104af2ccc61fe82de32b99a3'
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
  - docs/initiative-messagerie/tickets/epic-serveurs-et-salons/tickets/story-backend-organiser-et-personnaliser-le-serveur.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E04-REQ-14, E04-REQ-31, E04-REQ-32, E04-REQ-33, E04-REQ-34, E04-REQ-35, E04-REQ-36, E04-REQ-37, E04-REQ-38, E04-REQ-39, E04-REQ-40, E04-REQ-41, E04-REQ-42, E04-REQ-43, E04-REQ-44

**Problem:** un serveur n'a que son salon « général » : personne ne crée, renomme, supprime ni réordonne catégories et salons, le propriétaire ne règle ni nom ni images (le contrôle lit `groups.admin_id`), et personne ne supprime un serveur.

**Approach:** routes `/servers/{id}/categories…`, `/channels…`, `/layout`, `DELETE /servers/{id}` dans `servers.rs`, toutes sous `spaces` `FOR UPDATE` (AD-39) et contrôle du propriétaire ; `PATCH /spaces/{id}` et les billets d'image passent au propriétaire pour un serveur. Les règles exactes sont celles de la story (Requirements), qui fait foi.

## Boundaries & Constraints

**Always:** INV-1 (autorisation côté backend), INV-2 (lecture réservée) : non-membre → `404` avant tout autre contrôle ; membre non propriétaire → `403 permission_denied`. Verrou d'espace `FOR UPDATE` sur tout changement d'organisation, de réglage ou d'existence. Trames après le commit seulement. AD-43, AD-46, AD-47.

**Never:** toucher les réglages et images des groupes (`admin_id`), ni `media` ; transfert du propriétaire, pseudo, départ (story 4.4) ; suppression d'un serveur par suppression de compte (story 4.5) ; écrire dans `audit_log` ; modifier les tests existants.

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E04-REQ-31, E04-REQ-32 | création | A crée une catégorie puis un salon dedans | `201` ; placé en dernier ; `server.layout.updated` à chaque membre | — |
| E04-REQ-32 | catégorie d'autrui | `POST /channels` avec `category_id` d'un autre serveur | — | `422 validation_failed` |
| E04-REQ-32 | nom | vide après rognage, > 100, caractère de contrôle | — | `422 validation_failed` |
| E04-REQ-33 | ordre | `PUT /layout` complet, inversé | `200 server_layout` ; positions 0..n sans trou ; trame à chaque membre | — |
| E04-REQ-34 | ordre périmé | id omis, répété, ajouté ou d'un autre serveur | aucune position changée | `409 layout_outdated` |
| E04-REQ-35 | catégorie supprimée | catégorie de deux salons | `204` ; salons en fin de la liste hors catégorie, dans leur ordre | — |
| E04-REQ-36 | salon supprimé | salon avec messages, positions de lecture | `204` ; conversation, messages, `read_markers` effacés | — |
| E04-REQ-36 | dernier salon | « général », seul salon | serveur gardé, aucun salon | — |
| E04-REQ-36 | course | suppression et envoi concurrents | message existant avant, ou `404` ; jamais `500` | — |
| E04-REQ-37 | plafonds | 101e salon ; 51e catégorie | — | `409 layout_full` |
| E04-REQ-38, E04-REQ-39 | réglages | A change le nom, pose une photo | `space.updated` à chaque membre | — |
| E04-REQ-40 | image remplacée | A remplace la photo | `core.file.released` de l'ancienne dans l'outbox | — |
| E04-REQ-41 | réservé | B (membre) renomme un salon, change le nom, demande un billet, réordonne, supprime le serveur | — | `403 permission_denied` |
| E04-REQ-14, INV-2 | non-membre | toute route de catégorie, salon, layout, `DELETE /servers` | — | `404 not_found` |
| E04-REQ-42, E04-REQ-43 | suppression | serveur de 3 membres | `204` ; aucune ligne orpheline ; `space.removed` à chacun | — |
| E04-REQ-40 | images du serveur supprimé | photo et fond posés | deux `core.file.released` | — |
| E04-REQ-44 | journal | suppression | `audit_log` inchangé | — |

</frozen-after-approval>

## Code Map

- `crates/common/src/error.rs` -- `ProblemCode` : ajouter `LayoutFull` (`layout_full`) et `LayoutOutdated` (`layout_outdated`), tous deux `409` ; suivre les `match` comme `ServerLimitReached`.
- `services/core/src/config.rs` -- `server_max_channels` (100, `SERVER_MAX_CHANNELS`), `server_max_categories` (50, `SERVER_MAX_CATEGORIES`), `layout_name_max_chars` (100, `LAYOUT_NAME_MAX_CHARS`), comme `server_max_per_user` (l. 88).
- `services/core/src/spaces.rs` -- réutiliser `lock_space`, `parse_space_id`, `space_json`, `member_ids`, `push_space_updated`, `check_name`, `validation`. Ajouter `require_owner(conn, space_id, me)` (`servers.owner_id`, sinon `403`) et `require_manager` : groupe → `require_admin`, serveur → `require_owner`. Ne pas toucher `require_admin`.
- `services/core/src/settings.rs` -- `update_space`, `create_image_ticket` : `require_admin` → `require_manager`. Serveur : `name: null` → `422` (nom requis). Extraire `release_images(tx, space_id)` (outbox `core.file.released` pour photo et fond non nuls).
- `services/core/src/members.rs` (l. ~328-343) -- la libération d'images du dernier départ appelle `release_images` ; comportement inchangé.
- `services/core/src/servers.rs` -- `layout_json` (organisation), `create_server` (modèle d'insertion de salon). Ajouter les routes et `DELETE /servers/{id}` ; `pub(crate) async fn delete_server(tx, space_id) -> Vec<Uuid>` (anciens membres) réutilisable par la story 4.5.
- `services/core/src/messages.rs` `begin` -- `spaces` `FOR SHARE` puis revérification du salon : la suppression sous `FOR UPDATE` s'y sérialise déjà. Ne pas modifier.
- Cascades existantes : `conversations.space_id`, `channels`, `messages`, `read_markers` (0014), `latency_samples`, `categories`, `servers`, `members`, `invites` → `DELETE FROM spaces` ou `DELETE FROM conversations` suffit. `audit_log` n'a aucune FK (0013).
- `services/core/tests/servers.rs` -- helpers `create`, `uid`, `types`, `fill_servers` et le harnais `tests/support/mod.rs` (`Core`, `Frames`) : à recopier dans un nouveau `tests/layout.rs`. Ne pas modifier les fichiers de test existants.

## Tasks & Acceptance

**Execution:**
- [x] `crates/common/src/error.rs` -- `LayoutFull`, `LayoutOutdated` -- contrat `errors`.
- [x] `services/core/src/config.rs` -- trois réglages -- contrat `limits`.
- [x] `services/core/src/spaces.rs`, `settings.rs`, `members.rs` -- `require_owner`, `require_manager`, `release_images` -- E04-REQ-38 à 41.
- [x] `services/core/src/servers.rs` -- catégories, salons, `PUT /layout`, `DELETE /servers/{id}` -- E04-REQ-14, 31 à 37, 40 à 44.
- [x] `services/core/tests/layout.rs` -- un test par ligne de la table Verification de la story, plus l'absence de ligne orpheline -- preuve.

**Acceptance Criteria:**
- Chaque ligne de la table Verification de la story a un test vert.
- WHEN un serveur est supprimé, the system shall ne laisser aucune ligne de `members`, `servers`, `categories`, `channels`, `conversations`, `messages`, `read_markers`, `invites` qui cite ce serveur ou ses salons.
- WHEN `cargo test -p core` tourne, the system shall garder verts, sans modification, les tests existants (groupes compris).
- WHEN `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` et `cargo fmt --all --check` tournent, the system shall rendre zéro erreur.

## Implementation Notes

- `codeur` : plan suivi sans écart. `tests/layout.rs` compte 18 tests après relecture.
- Les tests demandent `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres` (en-tête de `compose.test.yaml`). Sans cette variable, `tests/api.rs` échoue avant toute requête.

## Plan Change Log

## Review Triage Log

Passe 1 (lentille `quick`, agent `relecteur`) : high 0, medium 1, low 4, false 2.

| Constat | Verdict | Route | Preuve ou action |
|---|---|---|---|
| `tests/layout.rs` course suppression/envoi : `break` au tour 0, la course ne se joue qu'une fois | medium | patch | Vérifié l. 403-427. Correctif : un salon neuf par tour, 20 tours, envois `201` ou `404`. |
| Aucun test d'un id de salon ou de catégorie d'un autre serveur sur `PATCH`/`DELETE` | low | patch | Le code filtre par `space_id` (`channel_category`, `category_exists`). Test ajouté. |
| Règles de nom testées sur `POST` seul | low | patch | Les deux `PATCH` passent par `check_layout_name`. Cas répétés sur les `PATCH`. |
| Retrait d'image d'un serveur non testé (E04-REQ-39, E04-REQ-40) | low | patch | `set_image` libère l'ancien fichier. Test du retrait ajouté. |
| `PUT /layout` sans salon réel d'un autre serveur (E04-REQ-34) | low | patch | `same_set` le refuse déjà. Test ajouté. |
| `ChannelBody.category_id` `#[serde(default)]` contraire au contrat | false | rejet | serde traite déjà un champ `Option` absent comme `None`. Le retrait de l'attribut ne change rien. Le contrat type la valeur et ne fixe pas la présence de la clé. |
| Plan : signature `delete_server` sans `Result` | false | rejet | Notation abrégée du plan ; aucun défaut ni écart dans le code. |

## Design Notes

- **Ordre des contrôles**, chaque route d'écriture : `parse_space_id` (`404`) → transaction → `lock_space` (`404` non-membre) → `kind = 'server'` sinon `404` → `require_owner` (`403`) → corps (`422`, `parse_body`) → existence de la catégorie ou du salon dans ce serveur (`404`) → règles (`409`, `422`) → écriture → `layout_json` + `member_ids` → commit → `server.layout.updated` `{ layout }` à chaque membre. Une `category_id` de corps étrangère au serveur → `422` (pas `404`).
- **Nom** : `check_layout_name` = refus de tout `char::is_control`, puis `check_name(Some(..), layout_name_max_chars)` ; réutilisé par catégorie et salon.
- **Ajout** : position `COALESCE(max(position) + 1, 0)` dans la liste visée (catégories du serveur ; salons de la même `category_id`, `IS NOT DISTINCT FROM`). Plafond compté sous le verrou ; `>= max` → `409 layout_full`. Salon : `INSERT conversations (kind 'channel')` puis `channels`, comme `create_server`. Réponses `201` `category` ou `channel` (types du contrat).
- **Suppression de catégorie** : avant le `DELETE`, ses salons prennent `category_id = NULL` et `position = (max hors catégorie + 1) + rang dans leur ordre` (`ROW_NUMBER() OVER (ORDER BY position, conversation_id) - 1`) ; puis `DELETE`, puis recompacter les positions des catégories.
- **Suppression de salon** : `DELETE FROM conversations WHERE id = $1` (cascade), puis recompacter les positions de sa liste. Le dernier salon peut partir.
- **Recompacter** : `UPDATE … SET position = r.n FROM (SELECT id, ROW_NUMBER() OVER (ORDER BY position, id) - 1 AS n …) r` ; une fonction par liste.
- **`PUT /layout`** : corps illisible → `422`. Sous le verrou, lire les ids actuels ; `categories` doit être une permutation exacte des catégories, `channels` des salons, et chaque `category_id` de salon doit être `null` ou dans `categories` ; sinon `409 layout_outdated`, rien écrit. Puis positions = index dans `categories`, et index dans l'ordre du corps au sein de chaque `category_id`. Réponse `200 server_layout`.
- **`DELETE /servers/{id}`** : `lock_space`, serveur, propriétaire, puis `delete_server` : `member_ids`, `release_images`, `DELETE FROM spaces`. Commit, puis `space.removed` `{ space_id }` à chaque ancien membre. Aucune écriture d'audit.
- **Réglages** : `require_manager` lit `spaces.kind` ; `name` présent et `null` sur un serveur → `422` champ `name`. Le reste de `update_space` reste tel quel (`space.updated` à chaque membre, `set_image` libère l'ancien fichier).
- **Consolidation** : la libération d'images existe dans `members.rs` ; elle devient `release_images` partagée plutôt qu'une troisième copie.

## Verification

**Commands:**
- `docker compose -f compose.test.yaml up -d`, puis `cargo test -p core --test layout` -- expected: tous verts.
- `cargo test -p core` -- expected: vert, anciens tests inchangés.
- `cargo test --workspace` -- expected: vert.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: aucun avertissement.
- `cargo fmt --all --check` -- expected: aucun écart.
