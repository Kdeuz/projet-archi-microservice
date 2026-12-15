---
title: 'Backend : signalement et alertes'
type: feature
ticket: '5'
created: '2026-12-15'
status: built
baseline_revision: '543ddca04572404ad89a8df25fd7d8343e971c87'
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
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E05-REQ-51, E05-REQ-52, E05-REQ-53, E05-REQ-54, E05-REQ-55, E05-REQ-56, E05-REQ-57, E05-REQ-58, E05-REQ-59, E05-REQ-60, E05-REQ-61, E05-REQ-62, E05-REQ-63, E05-REQ-64, E05-REQ-65, E05-REQ-66, E05-REQ-67 ; INV-1, INV-2, INV-7, INV-8 ; OKR-4, OKR-5

**Problem:** Un membre ne peut pas signaler un message, et un modérateur n'a ni alerte à traiter ni retrait dans un salon (AD-62, AD-63). E09 attend un module `alerts` dans `core`.

**Approach:** Migration `0023_moderation_alerts`. Module `alerts` de `core` : fonctions internes `open`, `attach_late_score`, `confirm`, `reject` dans la transaction de l'appelant ; routes de signalement, de lecture et de décision. Le retrait de AD-41 devient une fonction partagée par la route `…/removal`, ouverte aux salons, et par `confirm`.

## Boundaries & Constraints

**Always:** INV-1 (droit et accès décidés par `core`), INV-2 (non-membre et salon non lu : `404` avant tout autre contrôle ; alerte lue par `manage_messages` et lecture du salon), INV-7 (confirmer retire par la fonction de AD-41 : contenu `null`, `seq` avancé), INV-8 (`message.removed` puis `alert.confirmed`, ou `alert.rejected`, dans la transaction de la décision). AD-41, AD-60, AD-62, AD-63, AD-64. Signalement sous `spaces` `FOR SHARE` ; décision sous `spaces` `FOR UPDATE`. Trames après le commit.

**Never:** masquer un message par un signalement ; écrire un signalement au journal ; montrer l'identité d'un reporter ; changer `moderation_gate` (rend toujours `Deliver`) ou les états de message de E02 et E03 ; appliquer la hiérarchie au retrait ; alertes du classifieur, `alert.opened`, états `pending` et `in_review`, restauration au rejet (E09) ; lecture du journal, export `core.reports`, effacement des signalements et `decided_by` à `null` d'un compte supprimé (story 5.6) ; limite de débit des signalements.

## I/O & Edge-Case Matrix

Serveur « Club » : A propriétaire ; B rôle « mod » avec `manage_messages` ; C, D, E membres sans rôle. Salon public `conv` ; salon privé `staff` réservé à un rôle que B n'a pas. Groupe : admin A, B avec `manage_messages` en propre, C.

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E05-REQ-51, E05-REQ-53 | Signaler | C : `POST …/messages/{m}/reports`, `m` de D | `201` ; alerte `open`, `source` = `reason` = `report` ; une ligne `alert_reports` ; message inchangé (`state`, `content`, `seq`) | — |
| E05-REQ-52 | Concurrence | C et E signalent `m` ensemble, sans alerte ; ×50 | deux `201` ; une alerte `open` ; deux lignes `alert_reports` | jamais `500` |
| E05-REQ-57 | Répété | C signale `m` de nouveau | `200` ; aucune ligne nouvelle ; aucune trame | — |
| E05-REQ-54 | Soi | D signale `m` | `422 cannot_target_self` | aucune écriture |
| E05-REQ-55 | Disparu | `m` `deleted` ; `m` `removed` | `409 message_deleted` ; `409 message_removed` | aucune écriture |
| E05-REQ-56 | MP | participant signale un message de MP | `404 not_found` | — |
| INV-2 | Hors accès | T non membre ; C sur `staff` | `404 not_found` | avant tout autre contrôle |
| Journal | Hors journal | tout signalement | aucune ligne `audit_log` | — |
| E05-REQ-58 | Sans droit | C : `GET /spaces/{id}/alerts`, `GET …/alerts/{a}`, `confirm`, `reject` | `403 permission_denied` | non-membre : `404` |
| Salon hors accès | Modérateur sans lecture | alerte d'un message de `staff` ; B liste, lit, confirme | absente de la liste ; `404` ×3 | — |
| Liste | Statut, page | `?status=confirmed`, `?before=`, `?limit=` ; défaut `open` | plus récente d'abord ; 50 par défaut, 100 au plus | statut ou `limit` invalides : `422 validation_failed` |
| E05-REQ-59, E05-REQ-63 | Lecture, trame | C et E ont signalé ; B lit ; trames | `report_count` = 2 ; aucun identifiant de reporter dans l'alerte ni dans `alert.updated` ; `alert.updated` à A et B à chaque signalement, à nul autre | — |
| E05-REQ-60, E05-REQ-66, E05-REQ-67 | Confirmer | B : `POST …/alerts/{a}/confirm` | `204` ; message `removed`, contenu `null`, `seq` avancé ; `message.removed` puis `alert.confirmed`, `details` = `{alert_id, source, reason, opened_at}` ; `decided_at`, `decided_by` = B ; `message.updated` à chaque destinataire du salon ; `alert.updated` aux modérateurs | — |
| Déjà supprimé | Message `deleted` | D supprime `m`, puis B confirme | `204` ; message inchangé ; `alert.confirmed` seul | — |
| E05-REQ-61 | Rejeter | B : `…/reject` | `204` ; message inchangé ; `alert.rejected` ; `decided_at`, `decided_by` | — |
| Soi | Son message | B décide l'alerte d'un message de B | `422 cannot_target_self` | aucune écriture |
| E05-REQ-62 | Fermée | B décide une alerte `confirmed` ou `rejected` | `409 alert_closed` | aucune écriture |
| E05-REQ-62 | Concurrence | A et B confirment ensemble ; ×20 | un `204`, un `409 alert_closed` ; une ligne `alert.confirmed` | — |
| Groupe | Alertes d'un groupe | C signale dans le groupe ; B liste | alerte rendue ; `alert.updated` à A et B | — |
| E05-REQ-64 | Retrait par droit | B : `POST …/removal` dans `conv` ; C sans droit | `204`, `message.updated` en `removed` à chaque destinataire ; C : `403 permission_denied` | — |
| E05-REQ-65 | Interface E09 | `alerts::open` ×2 pour un message (`classifier`, `no_verdict`) ; `attach_late_score` | une alerte ; score posé ; sur une alerte `report` ou sans alerte : aucune écriture | — |
| Note du ticket | Signalement contre confirmation | C signale pendant que B confirme ; ×50 | jamais deux alertes `open` ; un reporter n'est rattaché à une alerte fermée que s'il l'était avant la décision | — |

</frozen-after-approval>

## Code Map

- `services/core/migrations/0022_sanctions.sql` -- forme de la réécriture `audit_log_action_check` à recopier, plus `alert.confirmed`, `alert.rejected`.
- `crates/common/src/error.rs` -- `ProblemCode` : ajouter `AlertClosed` (`alert_closed`, 409) dans `as_str`, `status`, titre, comme `RolesOutdated`.
- `services/core/src/messages.rs` -- `remove` l.352 : refuse tout salon (l.358), prend `begin(…, Write::Other)` (`spaces` `FOR SHARE`), `permissions::require("manage_messages")`, `lock_message`, `UPDATE … removed`, `audit::record("message.removed")`, `publish`. `lock_message` l.257, `bump_seq`, `fetch_message`, `publish`.
- `services/core/src/conversations.rs` -- `Access::of` (non-membre, salon non lu : `404`), `Scope`, `reads_channel`, `reads_channel_sql("ch", user)`, `recipients`, `message_columns`, `message_json`.
- `services/core/src/permissions.rs` -- `require`, `all_members` (droits de chaque membre en une requête). Ne pas changer.
- `services/core/src/spaces.rs` -- `parse_space_id`, `lock_space` (`FOR UPDATE`, `404` non-membre).
- `services/core/src/audit.rs` -- `record`, `record_details`.
- `services/core/src/config.rs` -- `history_page_default`/`max` l.41 et l.103 : modèle de `alerts_page_default` (50) et `alerts_page_max` (100).
- `services/core/src/lib.rs` -- `pub mod`, fusion des routes.
- `services/core/tests/support/mod.rs` -- `Core`, `club`, `trio`, `frames`, `drain`, `none`, `count`, `say`. `tests/sanctions.rs` `setup` : modèle d'un rôle donné à B.
- `services/core/tests/servers.rs` l.490 `removal_is_closed_in_a_channel` -- contredit E05-REQ-64 : à réécrire (B sans droit : `403` ; A : `204`).

## Tasks & Acceptance

**Execution:**
- [x] `services/core/migrations/0023_moderation_alerts.sql` -- tables `moderation_alerts` et `alert_reports`, index, contraintes, actions -- schéma de l'arch-epic.
- [x] `crates/common/src/error.rs` -- `AlertClosed` -- contrat `errors`.
- [x] `services/core/src/config.rs` -- `alerts_page_default`, `alerts_page_max` (env `ALERTS_PAGE_DEFAULT`, `ALERTS_PAGE_MAX`) -- contrat `limits.alerts_page`.
- [x] `services/core/src/messages.rs` -- extraire `pub(crate) async fn remove_message(tx, space_id, conversation_id, message_id, actor) -> Option<(i64, Value)>` (retrait AD-41 et `message.removed` ; `None` si l'état n'est ni `sent` ni `edited`) ; `remove` l'appelle et s'ouvre à `Scope::Channel` -- E05-REQ-64, INV-7.
- [x] `services/core/src/alerts.rs` (nouveau, `pub mod`, routé) -- fonctions internes `open`, `attach_late_score`, `confirm`, `reject` ; `alert_json` ; `moderators` ; routes `POST …/reports`, `GET /spaces/{id}/alerts`, `GET`, `POST …/confirm`, `POST …/reject` -- E05-REQ-51 à 63, 65 à 67.
- [x] `services/core/tests/servers.rs` -- réécrire `removal_is_closed_in_a_channel` selon E05-REQ-64.
- [x] `services/core/tests/alerts.rs` -- un test par ligne de la matrice ; concurrences répétées comme indiqué.

**Acceptance Criteria:**
- E05-REQ-65: QUAND E09 appelle `alerts::open`, `confirm` ou `reject` dans sa transaction, la fonction doit écrire dans cette transaction, sans commit ni trame.
- OKR-5: QUAND `core` ferme une alerte, `opened_at`, `decided_at` et `decided_by` doivent rester lisibles dans `moderation_alerts`.
- Les tests existants de `core` restent verts sans changer leurs assertions, hors `removal_is_closed_in_a_channel`.

## Implementation Notes

- `bump_seq`, `fetch_message`, `publish` et `lock_message` de `messages.rs` passent en `pub(crate)` pour `alerts.rs`.
- Choix de `codeur` là où le plan ne tranche pas : `attach_late_score` laisse `reason` à `no_verdict` ; un `before` illisible rend `422`, un `before` inconnu une page vide.
- La décision lit la portée du message (`scope_of`, par `conversations.kind`) pour construire l'`Access` de `recipients`.
- Vérification : `cargo fmt`, `cargo clippy -D warnings`, `cargo test --workspace` verts (15 tests dans `alerts`). Scénario manuel `compose` + `curl`/`websocat` non joué.

## Plan Change Log

## Review Triage Log

Passe 1, lentille `quick` : high 0, medium 0, low 3, false 4, maybe-false 0 ; un constat rejeté en `low` (non bloquant, correctif qui ajoute une branche).

| Constat | Verdict | Route | Preuve ou action |
|---|---|---|---|
| `reads_conversation` : conversation sans ligne `channels` tenue pour lue | false | rejet | `channels.conversation_id` référence `conversations ON DELETE CASCADE` (`0017`) et seul `DELETE FROM conversations` (`servers.rs`) retire un salon ; ses messages, donc ses alertes, partent avec. Un salon sans ligne `channels` n'existe pas. |
| Un membre muet signale (`Write::Other`) | false | rejet | AD-61 et AD-66 coupent l'écriture d'un message seule (`Write::Author`) ; un signalement n'écrit aucun message. |
| `open` fait trois tours, le plan en dit deux | low | patch | `0..2`, par `codeur`. |
| `before` inconnu : page vide | low | rejet | Cas rare ; une erreur demanderait une branche de plus, et le contrat ne fixe pas ce code. |
| Alerte ouverte après un retrait direct ou une suppression | false | rejet | Voulu : l'arch-epic (« Vie d'une alerte ») garde l'alerte ouverte d'un message supprimé ; confirmer ferme sans toucher au message. |
| Défaut `limit` = 50 non testé | low | patch | Test de la page par défaut ajouté par `codeur` (ligne « Liste » de la matrice). |
| Course signalement/confirmation : `409` sans code vérifié | low | patch | Le test exige `message_removed`. |
| `contract.yaml` non touché | false | rejet | Le contrat porte déjà `alert_closed`, `limits.alerts_page` et les routes `alerts` (l.37, l.49, l.81 à 91). |

## Design Notes

**Schéma.** `moderation_alerts (id uuid PK, space_id → spaces ON DELETE CASCADE, conversation_id uuid NOT NULL, message_id → messages ON DELETE CASCADE, source, reason, status DEFAULT 'open', opened_at DEFAULT now(), decided_at, decided_by uuid sans clé, classes text[] NOT NULL DEFAULT '{}', max_score real, model_version text)`. `CHECK` sur `source`, `reason`, `status` ; `(reason = 'report') = (source = 'report')` ; `(status = 'open') = (decided_at IS NULL)`. Index unique `(message_id) WHERE status = 'open'` ; index `(space_id, status, opened_at)`. `alert_reports (alert_id → moderation_alerts ON DELETE CASCADE, reporter_id uuid, created_at DEFAULT now(), PK (alert_id, reporter_id))`.

**`open`.** `INSERT … ON CONFLICT (message_id) WHERE status = 'open' DO NOTHING`, puis `SELECT id … WHERE message_id = $1 AND status = 'open' FOR UPDATE` ; au plus deux tours si la ligne a fermé entre-temps. Reporter : `INSERT INTO alert_reports … ON CONFLICT DO NOTHING`. Rend `{alert_id, opened, attached}`. Ce chemin remplit « reprendre une fois » sans rejouer la transaction de l'appelant, ce que E09 exige.

**Signalement.** `Access::load` (`404`) ; `Scope::Dm` : `404` ; `begin(…, Write::Other)` (`FOR SHARE`, relit appartenance et lecture du salon) ; `lock_message` (`FOR UPDATE` : deux signalements du même message se suivent) ; auteur = moi : `422` ; `removed` : `409 message_removed` ; `deleted` : `409 message_deleted` ; `open(…, reporter_id)` ; `opened || attached` : `201` et `alert.updated`, sinon `200` sans trame. Corps de la réponse : `{alert_id}` seul, jamais l'alerte (le reporter n'a pas `manage_messages`).

**Décision.** `lock_space` (`404`) ; `permissions::require("manage_messages")` (`403`) ; alerte `FOR UPDATE` par `id` et `space_id` (`404`) ; salon non lu : `404` ; auteur du message = moi : `422` ; `status <> 'open'` : `409 alert_closed`. `confirm` : `remove_message` si `sent` ou `edited`, `UPDATE … status = 'confirmed', decided_at = now(), decided_by`, `record_details("alert.confirmed", {alert_id, source, reason, opened_at}, target_message_id)`. `reject` : même chose sans retrait. `opened_at` au format de `ts`. Interne : `confirm` et `reject` relisent l'alerte `FOR UPDATE` et rendent `409 alert_closed` eux-mêmes.

**Destinataires de `alert.updated`.** `moderators(conn, space_id, conversation_id)` : `permissions::all_members` filtrés sur `manage_messages`, puis, pour un salon, `reads_channel` de chacun. Lus dans la transaction, envoyés après le commit.

**Lecture.** `GET` : appartenance (`404`), `require` (`403`), puis filtre `LEFT JOIN channels ch … WHERE ch.conversation_id IS NULL OR <reads_channel_sql>` ; clé de page `(opened_at, id) < (celle de before)` ; tri `opened_at DESC, id DESC`. `alert_json` joint `message_columns` et `(SELECT count(*) FROM alert_reports)` ; aucun `reporter_id` lu.

**Retrait partagé.** Une seule fonction de retrait, appelée par la route et par `confirm` : pas de copie du `UPDATE`. Le retrait d'un message `removed` reste `204` sans écriture, d'un `deleted` `409`, comme en E03.

## Verification

**Commands:**
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test -p core --test alerts` -- expected: vert.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test --workspace` -- expected: vert.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: aucun avertissement.
- `cargo fmt --all -- --check` -- expected: rien à reformater.
