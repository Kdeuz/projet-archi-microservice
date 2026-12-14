---
title: 'Backend : compte supprimé et export dans les serveurs'
type: feature
ticket: '5'
created: '2026-12-14'
status: built
baseline_revision: '90cfdd6395ac110144a1190bc9b40710c43145d2'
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
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md
  - docs/adr/ADR-0005-consommateur-sans-perte.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E04-REQ-40, E04-REQ-56, E04-REQ-57, E04-REQ-58, E04-REQ-59, E04-REQ-60, E04-REQ-61, E01-REQ-36, E01-REQ-42, INV-8

**Problem:** Le consommateur `identity.user.deleted` de `core` retire déjà le compte de chaque espace, mais la succession ne connaît que l'admin d'un groupe : un propriétaire de serveur supprimé laisse `servers.owner_id` sur un non-membre. Ses liens gardent son `creator_id`, et l'export ignore la propriété d'un serveur et les liens créés.

**Approach:** Étendre la règle de départ unique (`remove_member`) à la propriété d'un serveur, passer `invites.creator_id` à `null` dans `anonymize`, ajouter `is_owner` à `core.memberships` et une part `core.invites`, que `identity` attend.

## Boundaries & Constraints

**Always:** INV-8 : aucun identifiant du compte supprimé ne reste dans `audit_log`, `owner.transferred` compris. Verrous dans l'ordre de AD-39 (espaces `FOR UPDATE` par `id` croissant, puis copie de profil). Une seule transaction ; trames après le commit. Rejeu sans effet.

**Never:** Écrire au journal d'audit pour une succession. Refuser le départ d'un propriétaire supprimé (`owner_cannot_leave` reste propre à `leave`). Changer la suppression d'un compte dans les MP et les groupes, ou les colonnes existantes des parts de E02 et E03. Toucher la suppression d'un serveur par son propriétaire (story 4.3), le départ volontaire (story 4.4) ou le test de charge (story 4.6).

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E04-REQ-56 | Membre supprimé | B, membre d'un serveur avec A, C | B absent de `members` ; `member.left` à A et C | aucune |
| E04-REQ-57 | Propriétaire supprimé | A propriétaire ; B, C entrés au même `joined_at` | plus petit `user_id` de B, C devient `owner_id` ; `space.updated` aux restants ; `audit_log` inchangé | aucune |
| E04-REQ-58, E04-REQ-40 | Seul membre | D seul membre, photo et fond posés | serveur supprimé ; deux `core.file.released` dans l'outbox | aucune |
| E04-REQ-59 | Lien du compte supprimé | A a créé un lien ; A supprimé ; E accepte | `creator_id` `null` ; acceptation `201` | aucune |
| E01-REQ-42 | Messages de salon | A a écrit dans un salon | messages gardés, `author_id` `null` | aucune |
| E01-REQ-42, INV-8 | Transfert puis suppression | A a transféré le rôle, puis est supprimé | aucun identifiant de A dans `audit_log` | aucune |
| E01-REQ-36 | Export assemblé | `identity` reçoit toutes les parts sauf `core.invites`, puis elle | archive close seulement après `core.invites` | aucune |
| E04-REQ-60, E04-REQ-61 | Export de B | B membre d'un serveur, créateur d'un lien | `core.memberships` liste le serveur, `kind` `server`, `is_owner` ; `core.invites` liste le lien | aucune |
| Rejeu | Double consommation | même `identity.user.deleted` deux fois | état identique, aucune trame au second passage | aucune erreur |
| Concurrence | Suppression et envois concurrents | compte membre de plusieurs serveurs ; envois concurrents dans ces serveurs | aucun interblocage ; aucun message au nom du compte après le commit | aucune |

</frozen-after-approval>

## Code Map

- `services/core/src/members.rs` -- `remove_member` (~L270) : règle de départ unique, appelée par `leave` et `deletion::anonymize`. `was_admin` ne lit que `groups.admin_id`. `member_ids` (dans `spaces.rs`, trié `joined_at, user_id`) donne le successeur en `remaining[0]`. Espace vide : `settings::release_images` puis `DELETE FROM spaces` (cascade : `servers`, `invites`, `channels`, `conversations`, `messages`, `members`). `leave` refuse déjà le propriétaire avant d'appeler `remove_member` : ne pas changer `leave`.
- `services/core/src/deletion.rs` -- `anonymize` : liste des `UPDATE`/`DELETE` par compte ; ajouter `invites.creator_id`. `audit::pseudonymize` couvre déjà `actor_id` et `target_user_id` de toute action.
- `services/core/src/servers.rs` -- `transfer_owner` (L674) : modèle de l'`UPDATE servers SET owner_id`. `delete_server` (L637) : ne pas modifier.
- `services/core/src/exports.rs` -- `write_parts` : quatre parts ; requête `memberships` avec `LEFT JOIN groups`. Ajouter `LEFT JOIN servers` et une cinquième part.
- `services/core/migrations/0018_invites.sql` -- `invites` : `code, space_id, creator_id (nullable, sans FK), created_at, expires_at, max_uses, uses, revoked_at`. Aucune migration nécessaire.
- `services/core/src/invites.rs` -- lit `creator_id` en `Option<Uuid>` : un lien sans créateur s'accepte déjà.
- `services/identity/src/config.rs` (L144-146) -- défaut de `EXPORT_PARTS` : ajouter `core.invites`. Aucun fichier compose ne fixe `EXPORT_PARTS`.
- `services/core/tests/{deletion.rs,owner.rs,exports.rs}`, `services/core/tests/support` -- harnais `#[sqlx::test(migrator = "MIGRATOR")]`, constante `PARTS` dans `exports.rs`.
- `services/identity/tests/api.rs` (L1966 `CORE_PARTS`, L2081-2112) -- tests d'assemblage d'un export ; nombre attendu de lignes `export_parts` à revoir.

## Tasks & Acceptance

**Execution:**
- [x] `services/core/src/members.rs` -- dans `remove_member`, lire aussi `servers.owner_id = user` ; si le partant était propriétaire et qu'il reste des membres, `UPDATE servers SET owner_id = remaining[0]` puis `space.updated` aux restants, sans audit. Mettre à jour le commentaire de doc. -- E04-REQ-57 par la règle de départ unique.
- [x] `services/core/src/deletion.rs` -- ajouter `UPDATE invites SET creator_id = NULL WHERE creator_id = $1` à la liste ; mettre à jour le commentaire de doc. -- E04-REQ-59.
- [x] `services/core/src/exports.rs` -- `core.memberships` : septième colonne `is_owner` (`COALESCE(sv.owner_id = m.user_id, false)`), colonnes existantes inchangées. Nouvelle part `core.invites` : `code, space_id, created_at, expires_at, max_uses, uses` des liens où `creator_id = user`, triés `created_at, code`, cellules vides pour `null`. Mettre à jour le commentaire de module. -- E04-REQ-60, E04-REQ-61.
- [x] `services/identity/src/config.rs` -- ajouter `core.invites` au défaut de `EXPORT_PARTS`. -- E01-REQ-36.
- [x] `services/core/tests/deletion.rs` (ou un nouveau `services/core/tests/server_deletion.rs`) -- un test par ligne de la matrice côté `core` : membre, succession (égalité de `joined_at` forcée par SQL), serveur vide avec images, lien accepté après suppression du créateur, messages de salon, `audit_log` après transfert, rejeu, concurrence suppression/envois sur plusieurs serveurs (borne de temps, aucun interblocage). -- Preuves de la story.
- [x] `services/core/tests/exports.rs` -- `PARTS` à cinq ; vérifier `is_owner` et `kind` d'un serveur dans `core.memberships`, et le lien dans `core.invites`. -- E04-REQ-60, E04-REQ-61.
- [x] `services/identity/tests/api.rs` -- `CORE_PARTS` à cinq ; un test : sans `core.invites` l'export reste ouvert, avec elle il se ferme ; ajuster les comptes de lignes `export_parts`. -- E01-REQ-36.

**Acceptance Criteria:**
- QUAND un groupe perd son admin par suppression de compte, `core` doit garder le comportement de E03 (tests de groupe existants verts).
- QUAND le propriétaire quitte volontairement son serveur, `core` doit toujours répondre `409 owner_cannot_leave`.
- QUAND `cargo test --workspace` tourne, il doit finir vert, `cargo clippy --workspace --all-targets -- -D warnings` et `cargo fmt --check` compris.

## Implementation Notes

- Tests de la matrice côté `core` dans un nouveau `services/core/tests/server_deletion.rs` (option prévue par le plan).
- `remove_member` : `UPDATE groups` gardé sous `was_admin` ; `space_json` et `space.updated` sous `was_admin || was_owner`.

## Plan Change Log

## Review Triage Log

Passe 1 (lentille `quick`) : high 0, medium 0, low 2, false 4, maybe-false 0.

| Constat | Verdict | Route | Preuve |
|---|---|---|---|
| `server_deletion.rs` : lignes `UPDATE members SET joined_at` trop longues, `fmt` échouerait | false | rejet | `cargo fmt --all --check` passe. |
| Test de concurrence : `owner_of == Some(t.b)` dépend de l'ordre d'entrée dans `club` | false | rejet | `club` ajoute b puis c par deux requêtes séquentielles : `joined_at` (`now()` de transaction) de b est strictement antérieur. |
| Commentaires de doc > 100 colonnes (`deletion.rs`, `members.rs`) | low | patch | Commentaires rompus. |
| Cases d'exécution du plan non cochées | false | rejet | Porte sur le plan, aucun défaut de code ; cases cochées. |
| Lien sans créateur visible du seul propriétaire et révocable par lui seul | false | rejet | Règle AD-46 voulue : le propriétaire voit et révoque tout lien ; un membre ne voit que les siens. |
| (session) `UPDATE groups SET admin_id` exécuté aussi pour un serveur | low | patch | No-op sur un serveur ; placé sous `was_admin`. |

## Design Notes

- Succession dans `remove_member`, pas dans `anonymize` : une seule règle de départ (AD-39, story 4.4). `leave` filtre déjà le propriétaire, donc la branche serveur n'est atteinte que par la suppression de compte. Un espace est soit groupe, soit serveur : un seul des deux `SELECT` rend une ligne.
- Golden sketch :
  ```rust
  let was_owner: bool = sqlx::query_scalar("SELECT owner_id = $2 FROM servers WHERE space_id = $1")
      .bind(space_id).bind(user).fetch_optional(&mut *tx).await.map_err(internal)?.unwrap_or(false);
  // … après le DELETE et `remaining` non vide :
  if was_owner { UPDATE servers SET owner_id = remaining[0] … }  // pas d'audit (Never)
  ```
- `core.memberships` gagne `is_owner` en dernière colonne : les six colonnes de E03 gardent nom et ordre (le contrat laisse les colonnes exactes à `bmad-build`). `is_admin` reste `false` pour un serveur.
- `core.invites` exporte le `code` : le contrat le liste, et le lien appartient à l'utilisateur qui l'a créé.

## Verification

**Commands:**
- `cargo test -p core` -- expected: vert, nouveaux tests compris.
- `cargo test -p identity` -- expected: vert.
- `cargo test --workspace` -- expected: vert.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: aucun avertissement.
- `cargo fmt --all --check` -- expected: aucun écart.
