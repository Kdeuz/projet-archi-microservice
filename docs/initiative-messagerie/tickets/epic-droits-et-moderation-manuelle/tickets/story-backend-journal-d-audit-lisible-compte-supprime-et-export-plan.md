---
title: "Backend : journal d'audit lisible, compte supprimé et export"
type: feature
ticket: '6'
created: '2026-12-15'
status: built
baseline_revision: 'b15a506ad937bfbcc39901a547bfeb873660b8c8'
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
  - docs/initiative-messagerie/tickets/epic-serveurs-et-salons/tickets/story-backend-compte-supprime-et-export-dans-les-serveurs.md
  - docs/adr/ADR-0005-consommateur-sans-perte.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E05-REQ-68, E05-REQ-69, E05-REQ-70, E05-REQ-71, E05-REQ-72 ; INV-1, INV-2, INV-8

**Problem:** Le journal d'audit s'écrit mais ne se lit pas. Un compte supprimé laisse ses bannissements, ses signalements et son identifiant de décideur d'alerte. L'export ignore rôles, muet et signalements.

**Approach:** Route `GET /spaces/{id}/audit-log` paginée sur `(created_at, id)` avec pseudos lus dans `profile_copies`. Le consommateur `identity.user.deleted` efface `bans` et `alert_reports` et met `decided_by` à `null`. L'export enrichit `core.memberships` et ajoute `core.reports`. Aucune migration.

## Boundaries & Constraints

**Always:** INV-1 (droit `view_audit_log` vérifié par `core`) ; INV-2 (non-membre : `404`) ; INV-8 (`audit_log` en ajout seul ; lignes du compte supprimé gardées sous pseudonyme par `audit::pseudonymize`, AD-42). Ordre des verrous de E03 à la suppression : espaces `FOR UPDATE` par `id`, puis `profile_copies`. Rejeu sans écriture (ADR-0005).

**Never:** aucune migration ; aucun changement du déclencheur `audit_log_append_only` ; aucun changement de la succession propriétaire/admin ni des cinq parts d'export existantes (colonnes ajoutées à `core.memberships` seulement en fin de ligne) ; aucun nom ni texte stocké dans `audit_log` ; lecture des lignes de E09 hors story ; frontend (stories 7 et 8).

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E05-REQ-69 | Pages | B avec `view_audit_log`, `limit=2`, puis `before=<dernier id>` | deux lignes les plus récentes, puis les deux suivantes ; `200` | — |
| E05-REQ-69 | Défaut | aucun `limit` | 50 lignes au plus | — |
| E05-REQ-69 | Limite hors borne | `limit=0`, `limit=101`, `limit=x` | — | `422 validation_failed` |
| E05-REQ-69 | Pseudos courants | C change de pseudo, puis lecture | `actor_username`/`target_username` = nouveau pseudo ; `null` pour un pseudonyme | — |
| E05-REQ-70 | Sans droit | C, membre sans `view_audit_log` | — | `403 permission_denied` |
| INV-2 | Non-membre | D hors de l'espace | — | `404 not_found` |
| E05-REQ-68 | Journal sobre | chaque action de E05 jouée, puis lecture | aucun `details` ne contient un id ou un pseudo d'utilisateur ni un texte de message | — |
| E05-REQ-71 | Compte supprimé | B banni d'un serveur, reporter, décideur d'une alerte, supprime son compte | `decided_by` `null` ; aucune ligne `bans` ni `alert_reports` de B ; aucun id de B dans `audit_log` ; rôles et droits de B partis avec `members` | — |
| E05-REQ-71 | Rejeu | même `identity.user.deleted` deux fois | aucune écriture de plus | — |
| E05-REQ-72 | Export | C muet, avec un rôle, a signalé un message | `core.memberships` porte `role_names` et `muted_until` ; `core.reports` : `message_id`, `conversation_id`, `created_at`, `alert_status`, sans texte | — |

</frozen-after-approval>

## Code Map

- `services/core/src/audit.rs` -- `record`, `record_details`, `pseudonymize`. Ajouter ici la route de lecture et `routes()`.
- `services/core/src/alerts.rs:447` (`list`) -- modèle à copier : `permissions::require`, parse de `before`/`limit`, tri `(opened_at, id) <` sous-requête ; `before` illisible `422`, inconnu : page vide.
- `services/core/src/permissions.rs:181` (`require`) -- non-membre `404`, sans droit `403` ; sommet a tous les droits (groupe : admin).
- `services/core/src/lib.rs:44` (`router`) -- `.merge(audit::routes())`.
- `services/core/src/config.rs:43,107` -- calquer `alerts_page_default`/`max` : `audit_log_page_default`/`max`, env `AUDIT_LOG_PAGE_DEFAULT` (50), `AUDIT_LOG_PAGE_MAX` (100).
- `services/core/src/deletion.rs` (`anonymize`) -- la boucle `for sql in [...]` après les verrous. Ne pas toucher l'ordre des verrous ni `remove_member`.
- `services/core/src/sanctions.rs:224` (`ban`) -- accepte tout `user_id`, membre ou non ; course possible avec la suppression du compte.
- `services/core/src/exports.rs` (`write_parts`) -- requête `memberships`, tableau `parts`, doc du module.
- `services/core/migrations/0013,0020,0022,0023` -- schéma `audit_log`, `roles`/`member_roles` (cascade de `members`), `bans`, `moderation_alerts.decided_by` (sans FK), `alert_reports`.
- `services/identity/src/config.rs:146` -- défaut de `EXPORT_PARTS`.
- Tests : `services/core/tests/exports.rs` (`PARTS`, `part()`), `services/core/tests/deletion.rs`, `services/core/tests/alerts.rs`, `services/core/tests/sanctions.rs`, `services/core/tests/support/mod.rs` (`Core`, `club()`, `trio()`, `.event()`), `services/identity/tests/api.rs:1966` (`CORE_PARTS`, test `export_stays_open_without_core_invites_and_closes_with_it`).

## Tasks & Acceptance

**Execution:**
- [x] `services/core/src/config.rs` -- ajouter `audit_log_page_default`/`audit_log_page_max` -- borne du contrat `limits.audit_log_page`.
- [x] `services/core/src/audit.rs`, `services/core/src/lib.rs` -- route `GET /spaces/{space_id}/audit-log` : `permissions::require(view_audit_log)` sur une connexion du pool, `before`/`limit` comme `alerts::list`, requête `audit_log a LEFT JOIN profile_copies pa ON pa.user_id = a.actor_id LEFT JOIN profile_copies pt ON pt.user_id = a.target_user_id WHERE a.space_id = $1 [AND (a.created_at, a.id) < (SELECT ... WHERE id = $before AND space_id = $1)] ORDER BY a.created_at DESC, a.id DESC LIMIT $n` ; réponse `{ entries: [audit_entry] }` (champs exacts du contrat, `created_at` au format des autres routes) -- E05-REQ-69, E05-REQ-70, INV-2.
- [x] `services/core/src/deletion.rs` -- ajouter à la boucle, après les verrous : `DELETE FROM bans WHERE user_id = $1`, `DELETE FROM alert_reports WHERE reporter_id = $1`, `UPDATE moderation_alerts SET decided_by = NULL WHERE decided_by = $1` ; doc de la fonction à jour -- E05-REQ-71.
- [x] `services/core/src/sanctions.rs` (`ban`) -- après le verrou d'espace, lire `profile_copies` du `target` en `FOR SHARE` ; `deleted_at` posé : `204` sans écriture -- ferme la course avec la suppression (voir Design Notes).
- [x] `services/core/src/exports.rs` -- `core.memberships` gagne en fin de ligne `role_names` et `muted_until` ; nouvelle part `core.reports` (`message_id`, `conversation_id`, `created_at`, `alert_status`) depuis `alert_reports r JOIN moderation_alerts a` où `reporter_id = $1`, triée par `created_at, alert_id` ; doc du module : six parts -- E05-REQ-72.
- [x] `services/identity/src/config.rs` -- ajouter `core.reports` au défaut de `EXPORT_PARTS` -- l'export ne se ferme qu'avec la nouvelle part.
- [x] `services/core/tests/audit_log.rs` (nouveau) -- lignes de la matrice E05-REQ-68, 69, 70, INV-2 ; le test E05-REQ-68 joue chaque action de E05 (rôle créé/réglé/réordonné/supprimé, rôles et droits d'un membre, droits par défaut, accès d'un salon, muet/levée, exclusion, ban/levée, alerte confirmée et rejetée) puis vérifie chaque `details`.
- [x] `services/core/tests/deletion.rs` -- lignes E05-REQ-71 et rejeu (compter les lignes de `bans`, `alert_reports`, `moderation_alerts.decided_by`, `audit_log` avant et après le second événement) ; un ban d'un compte supprimé n'écrit rien.
- [x] `services/core/tests/exports.rs`, `services/identity/tests/api.rs` -- six parts ; colonnes `role_names`, `muted_until` ; contenu de `core.reports` ; `CORE_PARTS` à six, l'export reste ouvert sans `core.reports`.

**Acceptance Criteria:**
- WHEN `core` rend une page du journal, the system shall trier par `(created_at, id)` décroissant et rendre au plus `limit` lignes antérieures à `before`.
- WHEN `core` produit un export, the system shall publier six `core.export.part_ready`, et `identity` shall fermer l'export à la réception de la sixième.
- WHEN un ban vise un compte supprimé, the system shall répondre `204` sans écrire de ligne `bans` ni `audit_log`.

## Implementation Notes

- `codeur` : route dans `audit.rs` (`routes()`, `list`), fusionnée dans `lib.rs` ; `before` illisible `422`, inconnu : page vide, comme `alerts::list`.
- Tests existants ajustés au contrat : en-tête de `core.memberships`, parts 5 → 6 côté `core`, 8 → 9 côté `identity` ; test renommé `export_stays_open_without_core_reports_and_closes_with_it`.
- Vérification (`verificateur`) : fmt, clippy `-D warnings`, build, `cargo test --workspace` verts ; `audit_log` 6, `deletion` 14, `exports` 5, `identity api` 71 tests passés. Scénario manuel `compose` + `curl` non joué.

## Plan Change Log

## Review Triage Log

Passe 1, lentille `quick` (`relecteur`) : high 0, medium 0, low 4, false 1, maybe-false 0.

| Constat | Verdict | Route | Preuve ou action |
|---|---|---|---|
| `tests/audit_log.rs` : appels multi-lignes, `cargo fmt --check` échouerait | false | rejet | `cargo fmt --all -- --check` vert chez `verificateur`. |
| Alerte `report` ouverte sans signalement après la suppression du reporter | low | rejet | E05-REQ-71 exige l'effacement des signalements ; l'alerte reste décidable par un modérateur. Fermer ou supprimer l'alerte ajouterait une branche ; cas rare. |
| Doc de `ban` muette sur le compte supprimé | low | patch | Clause ajoutée par `codeur`. |
| Doc de `anonymize` au-delà de 100 colonnes | low | patch | Doc recoupée par `codeur`. |
| Test de suppression : `assert_eq!(kept, 2)` ne vérifie pas le contenu | low | patch | Comparaison par `action`, par `codeur`. |

## Design Notes

- `role_names` : tableau JSON des noms, du rang le plus haut au plus bas (`COALESCE((SELECT json_agg(r.name ORDER BY r.position DESC) FROM member_roles mr JOIN roles r ON r.id = mr.role_id WHERE mr.space_id = m.space_id AND mr.user_id = m.user_id), '[]')::text`). Un nom de rôle peut contenir n'importe quel séparateur ; le JSON reste sans ambiguïté. Groupe : `[]`. `muted_until` : même `to_char` que les autres dates, vide si `NULL`.
- Course ban/suppression : `PUT /bans/{id}` accepte tout `user_id`. Sans garde, un ban commité après la suppression laisserait une ligne `bans` du compte. Le ban tient l'espace puis `profile_copies` en `FOR SHARE` ; la suppression tient les espaces du compte puis `profile_copies` en `FOR UPDATE`. Même ordre, aucun cycle : le ban attend la suppression et voit `deleted_at`, ou la suppression attend le ban et efface sa ligne. Pas de ligne `profile_copies` : le ban passe comme avant.
- Signalements et décisions : la route de signalement et la décision tiennent l'espace (`FOR SHARE`/`FOR UPDATE`) et exigent l'appartenance. La suppression prend ces espaces avant ses `DELETE`/`UPDATE` : aucune garde de plus.
- Route du journal en lecture simple (pas de transaction ni de verrou), comme `alerts::list`. Copier la forme de `alerts::list` plutôt que factoriser : deux appels, paramètres différents.

## Verification

**Commands:**
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test -p core --test audit_log --test deletion --test exports` -- expected: vert.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test --workspace` -- expected: vert.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: aucun avertissement.
- `cargo fmt --all -- --check` -- expected: rien à reformater.
- `cargo build --workspace` -- expected: vert.
