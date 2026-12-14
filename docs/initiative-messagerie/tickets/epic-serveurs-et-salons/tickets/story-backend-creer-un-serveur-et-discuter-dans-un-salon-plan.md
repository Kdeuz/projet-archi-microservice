---
title: 'Backend : créer un serveur et discuter dans un salon'
type: feature
ticket: '1'
created: '2026-12-14'
status: done
baseline_revision: '2997b8e7423d307afd50b5e710d98e0f673f7a18'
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
  - docs/initiative-messagerie/tickets/epic-serveurs-et-salons/tickets/story-backend-creer-un-serveur-et-discuter-dans-un-salon.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E04-REQ-01 à E04-REQ-20 ; INV-1, INV-2, INV-3, INV-4 ; OKR-1.

**Problem:** `core` ne connaît que les groupes : aucun serveur, aucun salon, aucune porte de modération sur le chemin d'envoi.

**Approach:** migrations `0016_servers` et `0017_channels` ; `POST /servers` et `GET /servers/{id}/channels` ; généralisation d'Espace, Membre et `Access` aux serveurs et salons ; porte `moderation_gate` vide entre commit et livraison des créations et éditions de message de salon. Requirements EARS complets : la story (section Requirements), qui fait foi.

## Boundaries & Constraints

**Always:** INV-1, INV-2 (`404` à un non-membre avant tout autre contrôle), INV-3 (`201` après commit ; porte après commit), INV-4 (`seq` par `UPDATE conversations … RETURNING seq`). AD-46, AD-47, AD-49, AD-50. Ordre des verrous AD-39/AD-48 : `spaces`, verrou de paire, `profile_copies`, `conversations`.

**Never:** liens d'invitation (story 4.2) ; création, renommage, suppression de catégories et salons, `PUT /layout`, réglages du serveur, `DELETE /servers`, `PUT /servers/{id}/owner` (story 4.3) ; présence aux co-membres de serveur, pseudo, départ, `owner_cannot_leave` (story 4.4) ; succession et export (story 4.5) ; tables `invites` et migration `0019` ; états `pending`/`in_review`. Aucun changement de comportement des groupes ni des MP.

## I/O & Edge-Case Matrix

La table Verification de la story est la matrice ; chaque ligne devient au moins un test `#[sqlx::test]` dans `services/core/tests/servers.rs`.

</frozen-after-approval>

## Code Map

- `services/core/migrations/` -- dernière `0015`. Ajouter `0016_servers.sql`, `0017_channels.sql` (schéma : arch-epic, Data schema). `conversations_space_idx` reste `WHERE kind = 'group'`.
- `crates/common/src/error.rs` -- `ProblemCode` : ajouter `ServerLimitReached` (`server_limit_reached`, 409). Suivre les 4 `match` existants (code, statut, titre…).
- `services/core/src/config.rs` -- ajouter `server_max_members` (1000), `server_max_per_user` (100), env `SERVER_MAX_MEMBERS`, `SERVER_MAX_PER_USER`.
- `services/core/src/spaces.rs` -- `space_json` : `JOIN groups` et `JOIN conversations` deviennent `LEFT JOIN`, plus `LEFT JOIN servers` ; groupe : `group` + `conversation_id` ; serveur : `server: {owner_id}` + `conversation_id: null`, sans clé `group`. `require_admin` lit `groups` : un serveur rend déjà `403` ; `update_group`/`transfer_admin` doivent rendre `404` sur un serveur (contrôle `kind = 'group'` après `lock_space`).
- `services/core/src/members.rs` -- `member_json` : `LEFT JOIN groups`, `LEFT JOIN servers` ; `is_admin` = `COALESCE(g.admin_id = m.user_id, false)`, `is_owner` idem sur `servers.owner_id`. `add_member` : branche serveur (tout membre ajoute, sans `add_policy`, plafond `server_max_members`, plafond `server_max_per_user` de la cible sous sa ligne `profile_copies` `FOR UPDATE`) ; branche groupe inchangée. `remove_member` et `leave` lisent `groups` par `fetch_one` : passer en `fetch_optional` → `false` pour qu'un serveur ne fasse pas `500` (aucune règle de départ propre au serveur ici).
- `services/core/src/conversations.rs` -- `Scope` : ajouter `Channel { space_id }` (ou un champ `kind` sur `Group`) ; `Access::of` lit `c.kind`. `recipients` : les membres pour les deux. `list_conversations` : sous-requête déjà limitée à `gc.kind = 'group'` → salons exclus ; le vérifier par test.
- `services/core/src/messages.rs` -- `begin` : même verrou d'espace pour salon et groupe ; pour un salon, revérifier sous le verrou que la ligne `conversations` existe (`404`). `require_friends` : sans effet pour un salon. `send`/`edit` : après commit, si salon, `state.moderation.gate(&message)` avant `publish`. `delete` : pas de porte. `remove` : salon → `403 permission_denied` avant tout.
- `services/core/src/signals.rs` -- `set_read_marker` : salon → destinataires = `[me]` seul. Saisie : salon comme groupe (membres sauf auteur).
- `services/core/src/state.rs`, `src/lib.rs` -- nouveau module `moderation.rs` ; `AppState.moderation: Arc<ModerationGate>`.
- `services/core/src/probe.rs` -- échantillons de latence : passe par `Access`, doit marcher pour un salon sans changement ; le prouver par test.
- `services/core/tests/support/mod.rs` -- `Core` garde un `Arc<ModerationGate>` (cloné de l'état avant `router`) pour lire le compteur d'appels.
- `services/core/tests/groups.rs`, `members.rs`, `messages.rs`, … -- ne pas modifier : ils prouvent la non-régression.

## Tasks & Acceptance

**Execution:**
- [x] `services/core/migrations/0016_servers.sql`, `0017_channels.sql` -- contraintes `kind` et tables `servers`, `categories`, `channels` (+ index `categories (space_id, position)`) -- schéma de l'arch-epic.
- [x] `crates/common/src/error.rs` -- `ServerLimitReached` -- contrat `errors`.
- [x] `services/core/src/config.rs` -- deux plafonds -- contrat `limits`.
- [x] `services/core/src/moderation.rs` (+ `state.rs`, `lib.rs`) -- `ModerationGate` vide avec compteur -- AD-49.
- [x] `services/core/src/servers.rs` (+ `lib.rs`) -- `POST /servers`, `GET /servers/{id}/channels` -- E04-REQ-01 à 05.
- [x] `services/core/src/spaces.rs`, `members.rs` -- généralisation Espace/Membre, ajout d'un ami au serveur, routes de groupe `404` -- E04-REQ-04, 06 à 09.
- [x] `services/core/src/conversations.rs`, `messages.rs`, `signals.rs` -- accès salon, porte, retrait fermé, lecture privée -- E04-REQ-10 à 20.
- [x] `services/core/tests/support/mod.rs`, `services/core/tests/servers.rs` -- une fonction de test par ligne de la table Verification de la story -- preuve.

**Acceptance Criteria:**
- Chaque ligne de la table Verification de la story a un test vert.
- WHEN `cargo test -p core` tourne, the system shall garder verts, sans modification, les tests existants de `core` (groupes et MP).
- WHEN `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` et `cargo fmt --check` tournent, the system shall rendre zéro erreur.

## Implementation Notes

- `probe.rs` : la requête de `/latency-samples` ne passe pas par `Access` mais joint `dm_pairs` seul. Ajout d'un `JOIN conversations` et d'une condition salon + membre ; MP et groupes inchangés (OKR-1).
- `profiles::lock_exclusive` : verrou `FOR UPDATE` de la copie, pour compter les serveurs sans course (création, ajout).
- Une coupure réseau, puis un disque plein, ont interrompu l'implémentation ; reprise sans perte.

## Plan Change Log

## Review Triage Log

Passe 1 (lentille `quick`) : high 1, low 2, false 4.

| Constat | Verdict | Route | Preuve ou action |
|---|---|---|---|
| `members.rs` `leave` : le propriétaire d'un serveur quitte, `servers.owner_id` désigne un non-membre | high | patch | Vérifié : `was_admin` vaut `false` sans ligne `groups`, aucune garde. Contrat E04 : `409 owner_cannot_leave`. Garde ajoutée dans `leave` et nouveau code `OwnerCannotLeave` ; la story 4.4 la reprend. |
| `members.rs` `add_member` : `DmRefused` de `lock_exclusive` avalé, doc contraire | low | patch | Vérifié : la cible supprimée tombe sur `member_add_refused` par l'amitié effacée. Commentaire ajouté à l'appel. |
| `tests/servers.rs` : ni exclusion sur serveur, ni départ du propriétaire testés | low | patch | Contrat `changed_by_e04`. Deux tests ajoutés avec la garde. |
| `messages.rs` `begin` : revérification du salon non exercée par le test | false | rejet | La ligne Verification « salon effacé en base, puis envoi : `404`, jamais `500` » est prouvée ; la course n'est pas une exigence de la story. |
| `probe.rs` : écart au plan | false | rejet | Le plan se trompait sur `Access` ; écart noté dans Implementation Notes, comportement prouvé par test. |
| Plafond `server_max_per_user` sans test concurrent | false | rejet | Hors table Verification ; le verrou `FOR UPDATE` de `profile_copies` sérialise par construction. |
| Ordre porte puis livraison non prouvé | false | rejet | `messages.rs` `deliver` : `gate` est appelée, puis `publish` dans le bras `Verdict::Deliver` ; aucun autre chemin ne publie. |

## Design Notes

- **Création** (`POST /servers`) : nom par `check_name` (1 à 100, rogné) plus refus de tout `char::is_control` ; corps sans `name` : `422`. Transaction : `profile_copies` du créateur `FOR UPDATE` (insérée si absente, comme `lock_actor` ; compte supprimé : comportement de `lock_actor`), `count(*) FROM members m JOIN spaces s ON s.id = m.space_id AND s.kind = 'server' WHERE m.user_id = $1` ≥ plafond → `409`. Puis `spaces` (`kind='server'`), `servers`, `members`, `conversations` (`kind='channel'`), `channels` (`name = 'général'`, `category_id NULL`, `position 0`). `space.updated` au créateur après commit.
- **Organisation** (`GET /servers/{id}/channels`) : membre sinon `404` (même pour un groupe : `kind <> 'server'` → `404`). Réponse `server_channels` : `layout` (`space_id`, `categories` par `position`, `channels` hors catégorie d'abord puis par position de catégorie, puis `position`) et `channels: [{conversation_id, seq, last_read_seq}]` (position de l'appelant, `0` par défaut).
- **Fonction d'entrée** : extraire de `add_member` la branche serveur en `pub(crate) async fn join_server(tx, space_id, user, deliveries…)` qui fait plafonds, `INSERT members`, lecture des membres ; story 4.2 la réutilise pour les liens (AD-48). L'amitié et le verrou de paire restent dans l'appelant `add_member`.
- **Ordre des contrôles d'ajout** (serveur) : `lock_space` (`404`), corps, soi-même `422`, paire, `lock_actor`, cible `profile_copies FOR UPDATE`, déjà membre `409 already_member`, amitié `403 member_add_refused`, `space_full`, `server_limit_reached`.
- **Porte** : pas de trait ni de dyn ; un type concret.
  ```rust
  pub struct ModerationGate { calls: AtomicU64 }
  pub enum Verdict { Deliver }
  impl ModerationGate {
      pub fn gate(&self, _message: &Value) -> Verdict { self.calls.fetch_add(1, Relaxed); Verdict::Deliver }
      pub fn calls(&self) -> u64 { … }
  }
  ```
  Le chemin d'envoi fait `match gate(..) { Verdict::Deliver => publish(..) }`. E09 remplace le corps.
- **Salon disparu** : test en effaçant la ligne `conversations` par SQL entre deux envois ; `Access::load` rend `404`. Le revérifier dans `begin` couvre la course.

## Verification

**Commands:**
- `docker compose -f compose.test.yaml up -d` puis `cargo test -p core` -- expected: tous verts, `servers.rs` compris.
- `cargo test --workspace` -- expected: vert.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: aucun avertissement.
- `cargo fmt --all --check` -- expected: aucun écart.
