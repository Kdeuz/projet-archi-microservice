---
id: 5
type: story
title: "Backend : signalement et alertes"
parent: epic-droits-et-moderation-manuelle
covers: [E05-REQ-51, E05-REQ-52, E05-REQ-53, E05-REQ-54, E05-REQ-55, E05-REQ-56, E05-REQ-57, E05-REQ-58, E05-REQ-59, E05-REQ-60, E05-REQ-61, E05-REQ-62, E05-REQ-63, E05-REQ-64, E05-REQ-65, E05-REQ-66, E05-REQ-67]
okrs: [OKR-4, OKR-5]
invariants: [INV-1, INV-2, INV-7, INV-8]
context: [docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/contract.yaml, docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md, docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md]
after: [4]
refined: true
hitl: false
risk: high
---

# Backend : signalement et alertes

## Description

Un membre signale un message de groupe ou de salon sans le masquer ; le signalement ouvre l'alerte du message ou s'y rattache. Un modérateur qui lit le salon voit l'alerte, la confirme et le message est retiré, ou la rejette et le message reste. Le module `alerts` de `core` offre à E09 l'ouverture d'une alerte et le rattachement d'un score tardif ; le retrait par `manage_messages` s'ouvre aux salons.

## Requirements

Routes, codes, interface interne : [contract.yaml](../arch-epic-droits-et-moderation-manuelle/contract.yaml) (`http.core` `…/reports`, `/spaces/{id}/alerts…`, `internal`, `types.alert`, `limits.alerts_page`). Migration `0023_moderation_alerts` : [arch-epic, Data schema and migrations](../arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md#data-schema-and-migrations). Vie d'une alerte : [arch-epic, Component and state flows](../arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md#component-and-state-flows), AD-62, AD-63.

Signalement

- **E05-REQ-51 — Signaler :** QUAND un membre qui lit le message soumet `POST /conversations/{id}/messages/{message_id}/reports`, `core` doit rattacher le signalement à l'alerte ouverte, ou en ouvrir une, et répondre `201`.
- **E05-REQ-52 — Une alerte ouverte :** `core` doit garder au plus une alerte `open` par message, par l'index unique partiel.
- **Signalements concurrents :** QUAND deux signalements d'un message sans alerte arrivent ensemble, `core` doit reprendre une fois la transaction rejetée et rattacher son auteur à l'alerte.
- **E05-REQ-53 — Aucun masquage :** QUAND `core` enregistre un signalement, `core` doit laisser l'état et le contenu du message inchangés.
- **E05-REQ-54 — Son propre message :** SI l'auteur du message le signale, ALORS `core` doit répondre `422 cannot_target_self`.
- **E05-REQ-55 — Message disparu :** SI le message est `deleted` ou `removed`, ALORS `core` doit répondre `409 message_deleted` ou `409 message_removed`.
- **E05-REQ-56 — MP :** SI le message appartient à un MP, ALORS `core` doit répondre `404 not_found`.
- **Hors accès (INV-2) :** SI le membre ne lit pas le salon du message, ALORS `core` doit répondre `404 not_found`.
- **E05-REQ-57 — Signalement répété :** QUAND un membre signale de nouveau un message qu'il a signalé, `core` doit répondre `200` sans écriture.
- **Signalement hors journal :** QUAND `core` enregistre un signalement, `core` doit écrire `alert_reports` et aucune ligne au journal d'audit (AD-62).

Lecture des alertes

- **E05-REQ-58 — Lecture réservée (INV-2) :** SI un membre sans `manage_messages` appelle `GET /spaces/{id}/alerts…`, ALORS `core` doit répondre `403 permission_denied`.
- **Salon hors accès :** SI un modérateur ne lit pas le salon de l'alerte, ALORS `core` doit l'omettre de la liste et répondre `404 not_found` à sa lecture.
- **Alertes d'un groupe :** QUAND un détenteur de `manage_messages` lit les alertes d'un groupe, `core` doit rendre chaque alerte du groupe.
- **Liste des alertes :** QUAND un modérateur appelle `GET /spaces/{id}/alerts`, `core` doit rendre les alertes du statut demandé, `open` par défaut, la plus récente d'abord, 50 par page.
- **E05-REQ-59 — Reporters anonymes :** QUAND `core` rend une alerte, `core` doit porter `report_count` et aucun identifiant de reporter.
- **E05-REQ-63 — Alerte livrée :** QUAND `core` a commité une ouverture, un signalement ou une décision, `core` doit livrer `alert.updated` à chaque détenteur de `manage_messages` qui lit le salon.

Décisions

- **E05-REQ-60 — Confirmer (INV-7) :** QUAND un modérateur confirme une alerte ouverte, `core` doit retirer un message `sent` ou `edited` par AD-41, fermer l'alerte en `confirmed` et répondre `204`.
- **Message déjà supprimé :** QUAND le message d'une alerte confirmée est `deleted`, `core` doit fermer l'alerte sans toucher le message.
- **Retrait livré :** QUAND `core` a commité une confirmation qui retire le message, `core` doit livrer `message.updated` en `removed` à chaque destinataire du salon.
- **E05-REQ-61 — Rejeter :** QUAND un modérateur soumet `POST …/alerts/{alert_id}/reject` d'une alerte ouverte, `core` doit fermer l'alerte en `rejected` sans changer le message et répondre `204`.
- **Son propre message :** SI un modérateur décide l'alerte de son propre message, ALORS `core` doit répondre `422 cannot_target_self` sans écriture.
- **E05-REQ-62 — Décision unique :** SI l'alerte n'est plus `open`, ALORS `core` doit répondre `409 alert_closed` sans écriture.
- **Décisions concurrentes :** QUAND deux modérateurs décident la même alerte ensemble, `core` doit en appliquer une et répondre `409 alert_closed` à l'autre.
- **E05-REQ-64 — Retrait par droit (INV-7) :** QUAND un détenteur de `manage_messages` soumet `POST …/messages/{message_id}/removal` dans un salon ou un groupe, `core` doit retirer le message par la fonction de AD-41.

Interface pour E09

- **E05-REQ-65 — Alertes pour E09 :** Le module `alerts` doit exposer `open`, `attach_late_score`, `confirm` et `reject`, chacune dans la transaction de l'appelant, selon `internal`.
- **Score tardif :** QUAND `attach_late_score` vise un message sans alerte ouverte de raison `no_verdict`, `core` doit n'écrire rien.

Journal

- **E05-REQ-66 — Action journalisée (INV-8) :** QUAND une décision aboutit, `core` doit écrire `alert.confirmed` ou `alert.rejected` dans la transaction, après `message.removed` pour une confirmation qui retire.
- **E05-REQ-67 (OKR-4, OKR-5) — Décision journalisée :** QUAND `core` écrit une décision, `details` doit porter `alert_id`, `source`, `reason` et `opened_at`.
- **Horodatages (OKR-5) :** QUAND `core` ferme une alerte, `core` doit poser `decided_at` et `decided_by` sur l'alerte.

## Invariants & Boundaries

- Binding invariants: `INV-1` (autorisation côté backend), `INV-2` (alerte lue par `manage_messages` et accès au salon), `INV-7` (confirmer passe par le retrait de AD-41), `INV-8` (décision journalisée) ; AD-41, AD-60, AD-62, AD-63, AD-64.
- Must not change: fonction de retrait de E03 (contenu `null`, `seq` avancé) ; états du message de E02 et E03 ; `moderation_gate`, qui rend toujours `Deliver`.
- Hors story : alertes du classifieur, `alert.opened`, états `pending` et `in_review`, restauration à un rejet (E09) ; lecture du journal (story 6). La hiérarchie ne s'applique pas au retrait (contrat, `permissions.hierarchy`).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E05-REQ-51, E05-REQ-53 | C signale un message de D dans un salon | `201` ; alerte `open`, `source` = `reason` = `report` ; message inchangé | `cargo test -p core` |
| E05-REQ-52 | deux signalements concurrents de C et E | une alerte `open`, deux lignes `alert_reports` | `cargo test -p core` |
| E05-REQ-57 | C signale de nouveau | `200` ; aucune écriture | `cargo test -p core` |
| E05-REQ-54, E05-REQ-55, E05-REQ-56 | D signale son message ; message `removed` ; message de MP | `422 cannot_target_self` ; `409 message_removed` ; `404` | `cargo test -p core` |
| E05-REQ-58 | C, sans `manage_messages`, lit les alertes | `403 permission_denied` | `cargo test -p core` |
| Salon hors accès | B, modérateur sans rôle du salon privé | alerte absente de la liste ; `404` à sa lecture | `cargo test -p core` |
| E05-REQ-59, E05-REQ-63 | B lit l'alerte ; reçoit `alert.updated` | `report_count` = 2 ; aucun identifiant de reporter | `cargo test -p core` |
| E05-REQ-60, E05-REQ-66, E05-REQ-67 | B confirme | `204` ; message `removed`, contenu `null` ; `message.removed` puis `alert.confirmed` dans la transaction ; `details` complet | `cargo test -p core` |
| E05-REQ-61 | B rejette une autre alerte | `204` ; message inchangé ; `alert.rejected` | `cargo test -p core` |
| Son propre message | B décide l'alerte d'un message de B | `422 cannot_target_self` | `cargo test -p core` |
| Alertes d'un groupe | C signale dans un groupe ; B, avec `manage_messages` en propre, liste | alerte rendue ; `alert.updated` à B et à l'admin | `cargo test -p core` |
| E05-REQ-62 | double confirmation concurrente | un `204`, un `409 alert_closed` | `cargo test -p core` |
| Message déjà supprimé | D supprime, puis B confirme | `204` ; message `deleted` inchangé | `cargo test -p core` |
| E05-REQ-64 | B retire un message de salon | `204` ; `message.updated` en `removed` à chaque destinataire | `cargo test -p core` |
| E05-REQ-65 | `alerts::open` deux fois pour un message, puis `attach_late_score` | une alerte ; score posé sur `no_verdict` seul | `cargo test -p core` |

Verify: sur la pile `compose`, avec `curl` et `websocat` : C et E signalent le même message ; B, modérateur, reçoit `alert.updated` avec `report_count` = 2 et sans identité ; le message reste visible ; B confirme, chaque membre reçoit `message.updated` en `removed`, et le journal porte `message.removed` et `alert.confirmed` avec `source`, `reason` et `opened_at` ; B confirme de nouveau et reçoit `409 alert_closed`. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/epic-droits-et-moderation-manuelle.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md (AD-60, AD-62, AD-63, AD-64), sections Data schema and migrations, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/contract.yaml, sections http.core, internal, types.alert
- architecture — docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md (AD-41)

## Notes

- Vérification au-delà des critères (risque élevé) : un signalement concurrent d'une confirmation ne laisse ni deux alertes ouvertes ni un reporter rattaché à une alerte fermée sans nouvelle alerte, test répété 50 fois.
