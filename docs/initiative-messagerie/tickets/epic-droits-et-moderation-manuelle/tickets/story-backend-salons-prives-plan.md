---
title: 'Backend : salons privés'
type: feature
ticket: '3'
created: '2026-12-15'
status: built
baseline_revision: '672c6a9df9ab5a8349d7aac66d0bbda31ae3b5db'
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
  - docs/initiative-messagerie/tickets/epic-serveurs-et-salons/tickets/story-backend-test-de-charge-des-serveurs.md
  - docs/veille/k6-test-de-charge.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E05-REQ-26, E05-REQ-27, E05-REQ-28, E05-REQ-29, E05-REQ-30, E05-REQ-31, E05-REQ-32, E05-REQ-33, E05-REQ-66 ; INV-1, INV-2, INV-8 ; OKR-1

**Problem:** Chaque salon d'un serveur est lu et écrit par chaque membre. Le propriétaire ne peut pas réserver un salon à des rôles (AD-60).

**Approach:** Migration `0021_private_channels` (`channels.private`, `channel_roles`, action `channel.access_changed`). Une seule règle SQL « lit le salon » sert `Access::of`, la relecture sous verrou de l'envoi, `recipients` et l'organisation filtrée. Route `PUT /servers/{id}/channels/{conversation_id}/access`, propriétaire seul. `server.layout.updated` devient propre à chaque membre. Le scénario k6 de E04 rend un salon sur cinq privé et se rejoue.

## Boundaries & Constraints

**Always:** INV-1 (autorisation côté backend), INV-2 (lecture réservée : `Access::of` et `recipients` seuls décident un salon ; hors accès = `404`, comme un salon inexistant), INV-8 (`channel.access_changed` dans la transaction du changement). AD-60, AD-66. Un salon privé : lu et écrit par le propriétaire et par chaque porteur d'un rôle de `channel_roles`. Un salon privé sans rôle : propriétaire seul. Écritures sous `spaces` `FOR UPDATE` ; envoi sous `spaces` `FOR SHARE` (AD-39).

**Never:** changer catégories, ordre ou `PUT /layout` de E04 ; changer la requête de destinataires d'un salon public ; appeler `moderation_gate` plus d'une fois par message de salon ; un second endroit en Rust qui décide l'accès d'un salon ; signalement et lecture d'alerte (story 5.5) ; muet (story 5.4) ; recherche, notifications, réactions, pièces jointes (E06, E07, E08) ; un nouveau palier k6.

## I/O & Edge-Case Matrix

A propriétaire ; B porteur de « modo » ; C sans rôle ; « staff » salon du serveur.

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E05-REQ-26 | Réserver | A : `PUT …/access` `{private:true, role_ids:[modo]}` | `200` `channel` avec `private` vrai, `role_ids` = [modo] | — |
| INV-2 | Non-membre | T hors serveur appelle la route d'accès | `404 not_found` | avant tout contrôle de droit |
| Accès réservé | Pas propriétaire | B, avec `manage_roles`, appelle la route | `403 permission_denied` | aucune écriture |
| Rôle d'autrui | Rôle d'un autre serveur | A passe un `role_id` étranger ou inconnu | `422 validation_failed`, champ `role_ids` | aucune écriture |
| E05-REQ-27, E05-REQ-29 | Porteur écrit | B envoie dans « staff » | `201` ; `message.created` à A et B seuls | — |
| E05-REQ-28 | Hors accès | C : historique, `/changes`, envoi, édition, position de lecture, saisie | `404 not_found` partout ; aucune trame de « staff » à C | — |
| E05-REQ-30 | Liste | C : `GET /servers/{id}/channels` | « staff » absent de `layout.channels` et de `channels` | — |
| E05-REQ-31 | Perte d'accès | A retire « modo » à B ; A supprime « modo » | B reçoit `server.layout.updated` sans « staff » | — |
| E05-REQ-32 | Retour au public | A : `{private:false}` | `channel_roles` vide ; C reçoit `server.layout.updated` avec « staff » ; C lit l'historique `200` | `role_ids` ignoré |
| Salon sans rôle | Privé sans rôle | A : `{private:true, role_ids:[]}` | A lit ; B et C `404` | — |
| Suppression d'un rôle | Rôle supprimé | « modo » supprimé | plus aucune ligne `channel_roles` pour « modo » | cascade |
| E05-REQ-66 | Journal | chaque `PUT …/access` réussi | ligne `channel.access_changed`, `details` = `{conversation_id, private, role_ids}` | aucune ligne si `4xx` |
| Concurrence | Retrait concurrent d'un envoi, ×50 | A retire « modo » à B pendant que A envoie m1 ; puis A envoie m2 ; puis B envoie pendant un nouveau retrait | B ne reçoit jamais m2 ; B reçoit `201` ou `404`, jamais `500` | — |
| E05-REQ-33 (OKR-1) | Charge | k6 palier 50, un salon sur cinq privé | seuil `p(95)<1000` passe ; aucune fuite ; écart à 300 ms au rapport | test rouge au-delà |

</frozen-after-approval>

## Code Map

- `services/core/migrations/0020_roles.sql` -- forme de la réécriture `audit_log_action_check` ; `member_roles (space_id, user_id, role_id)`, index `member_roles_role_idx`.
- `services/core/src/conversations.rs` -- `Access::of` l.59 (appartenance puis `Scope::Channel`) ; `is_member` l.120 ; `recipients` l.130 (branche `Group | Channel` : tous les membres). Seuls points de décision d'un salon.
- `services/core/src/messages.rs` -- `begin` l.79 : `spaces` `FOR SHARE`, puis relecture de l'appartenance (l.102) ; y ajouter la relecture « lit le salon » pour `Scope::Channel`. `send` l.202, `deliver` l.184 (porte une fois), `history`, `changes`, édition, suppression, retrait passent tous par `Access::load`.
- `services/core/src/signals.rs` -- `set_read_marker` l.47 et `deliver_typing` l.144 passent par `Access` et `recipients` : rien à changer.
- `services/core/src/servers.rs` -- `layout_json` l.139 (seul appelant : ce fichier), `list_channels` l.177, `owner_tx` l.227, `commit_layout` l.261 (livre la même organisation à tous), `path_id`, `channel_category` l.301, `transfer_owner` l.673. Les routes de E04 rendent `pick(&layout, …)` : la vue complète, celle du propriétaire.
- `services/core/src/roles.rs` -- `deliver` l.148 (appelé par chaque écriture de rôle, d'attribution et de droit en propre), `set_default_permissions` l.450 (pousse `space.updated` lui-même), `delete_role` l.351.
- `services/core/src/audit.rs` -- `record_details`.
- `services/core/tests/support/mod.rs` -- `Core`, `club` (A propriétaire, B, C), `frames`, `drain`, `none`, `count`, `say`. `tests/roles.rs` l.34-90 : `make_role`, `role`, `give`, `defaults` à recopier dans le nouveau fichier de tests.
- `load/messagerie.js` -- `setup` l.189-220 (5 salons, `server_channels` identique pour tous) ; `serverPhase` l.382 (`% CHANNELS` en dur l.400 ; filtre de réception l.389) ; `options.thresholds`, `handleSummary`.
- `load/run.sh` -- rapport `docs/charge/<date>-<commit>.md` ; lit `load/out/summary.json`.

## Tasks & Acceptance

**Execution:**
- [x] `services/core/migrations/0021_private_channels.sql` -- `channels.private boolean NOT NULL DEFAULT false` ; `channel_roles (conversation_id → channels ON DELETE CASCADE, role_id → roles ON DELETE CASCADE, PK (conversation_id, role_id))`, index `(role_id)` ; `audit_log_action_check` = liste de `0020` + `channel.access_changed` -- schéma de AD-60.
- [x] `services/core/src/conversations.rs` -- fragment SQL unique `reads_channel(channel_alias, user_param)` ; `Access::of` refuse un salon non lu par `404` ; `recipients` : salon privé = propriétaire ∪ porteurs d'un rôle du salon, salon public = requête actuelle inchangée -- AD-60, AD-66.
- [x] `services/core/src/messages.rs` -- `begin` : pour `Scope::Channel`, relire sous le verrou que l'appelant lit le salon, sinon `404` -- concurrence avec un retrait d'accès.
- [x] `services/core/src/servers.rs` -- `layout_json` ajoute `private` et `role_ids` à chaque salon ; `list_channels` filtre organisation et `channels` par le fragment ; `push_layouts(tx, deliveries, space_id)` livre à chaque membre son organisation filtrée ; `commit_layout` et `transfer_owner` l'emploient ; route `PUT /servers/{space_id}/channels/{conversation_id}/access` -- E05-REQ-26, 30, 31, 32, 66.
- [x] `services/core/src/roles.rs` -- `deliver` et `set_default_permissions` appellent `push_layouts` avant le commit -- E05-REQ-31.
- [x] `services/core/tests/private_channels.rs` -- un test par ligne de la matrice (hors k6) ; test de concurrence répété 50 fois -- preuve.
- [x] `load/messagerie.js` -- `PRIVATE_CHANNELS` (défaut 1) : en `setup`, le salon 0 de chaque serveur devient privé au rôle « charge », donné à la moitié paire des membres ; `server_channels` = salons lus ; modulo sur `server_channels.length` ; compteur `fuites_salons_prives` (seuil `count==0`) pour toute trame d'un salon non lu -- E05-REQ-33.
- [x] `load/run.sh` -- le rapport nomme le nombre de salons privés par serveur et les fuites ; p95 et écart à 300 ms gardés -- rapport OKR-1.

**Acceptance Criteria:**
- E05-REQ-33: QUAND `load/run.sh` joue le palier 50 avec un salon privé sur cinq, k6 doit passer le seuil `p(95)<1000` et le rapport doit donner le p95 et son écart à 300 ms.
- INV-2: PENDANT QU'un membre ne lit pas un salon privé, k6 doit compter zéro trame de ce salon reçue par ce membre.
- Les tests existants de `core` (`layout.rs`, `roles.rs`, `messages.rs`, `signals.rs`) restent verts sans changer leurs assertions, hors ajout des champs `private` et `role_ids` à une valeur attendue littérale.

## Implementation Notes

- Écart de `codeur`, accepté : `push_layouts_if_private`. `roles.rs` (`deliver`, `set_default_permissions`) et `transfer_owner` ne livrent `server.layout.updated` que si le serveur a au moins un salon privé. Sans salon privé, l'organisation de chaque membre ne change pas, et livrer toujours cassait des assertions de `tests/roles.rs` et `tests/owner.rs`. La route d'accès et `commit_layout` livrent toujours.
- Le fragment `reads_channel_sql(channel_alias, user_expr)` retrouve l'espace par `conversations` ; `Access::of` et `begin` l'appellent par `reads_channel`.
- `role_ids` absent du corps vaut `[]` ; `private` absent : `422`.
- k6 : le rôle « charge » s'attribue par 25 appels HTTP par serveur dans `setup`.
- Vérification : `cargo fmt`, `cargo clippy -D warnings`, `cargo test --workspace` verts (405 tests, dont 10 dans `private_channels`). `load/run.sh` vert : palier serveurs 50, p95 95 ms (écart -205 ms à 300 ms), seuil `p(95)<1000` ok, 0 fuite, 0 envoi refusé ; rapport [docs/charge/2026-12-14-672c6a9.md](../../../../charge/2026-12-14-672c6a9.md). Palier 500, sans seuil : p95 1383 ms, contre 953 ms au rapport précédent (`9ef379d`) ; le déclencheur de l'ADR sur la livraison par conversation était déjà atteint.
- Scénario manuel `compose` + `curl`/`websocat` non joué.

## Plan Change Log

## Review Triage Log

Passe 1, lentille `quick` : high 0, medium 1, low 2, false 3, maybe-false 0.

| Constat | Verdict | Route | Preuve ou action |
|---|---|---|---|
| `recipients` : `unwrap_or(false)` traite un salon sans ligne comme public | low | patch | `begin` et `reads_channel` rendent le cas improbable, mais le défaut ouvre sur le point de décision de INV-2 ; correction directe : `not_found()`. |
| Test de concurrence : rien n'échoue sans la relecture sous verrou de `begin` | medium | patch | m2 est refusé par `Access::of` avant `begin` ; ajout d'un test déterministe (transaction de test en `FOR UPDATE`, retrait non commité, envoi de B, commit, `404` sans ligne `messages`). |
| `push_layouts_if_private` s'écarte de la lettre de E05-REQ-31 / AD-60 | low | rejet | Sans salon privé, l'organisation de chaque membre est identique avant et après : aucune trame utile perdue. L'aligner changerait des assertions de `tests/roles.rs` et `tests/owner.rs`, que le plan interdit. AD-60 décrit le contenu de la trame, pas chaque déclencheur. |
| `PRIVATE_CHANNELS` non borné dans k6 | low | patch | Valeur ≥ 5 : `server_channels` vide et `% 0` ; correction directe : `fail` hors de `0..CHANNELS-1`. |
| `list_conversations` fuirait les salons privés | false | rejet | La requête ne liste que `gc.kind = 'group'` (`conversations.rs:332`) : aucun salon n'y entre. |
| Rapport sans écart à 300 ms | false | rejet | `load/run.sh:146` donne déjà « Écart à 300 ms, serveurs (50) ». |

## Design Notes

**Une règle, en SQL.** Le fragment vit dans `conversations.rs` et s'insère partout où un salon se décide. Aucun code Rust ne refait la règle.

```sql
-- ch : channels ; $u : lecteur ; space : c.space_id
(NOT ch.private
 OR EXISTS (SELECT 1 FROM servers s WHERE s.space_id = c.space_id AND s.owner_id = $u)
 OR EXISTS (SELECT 1 FROM channel_roles cr JOIN member_roles mr ON mr.role_id = cr.role_id
            WHERE cr.conversation_id = ch.conversation_id
              AND mr.space_id = c.space_id AND mr.user_id = $u))
```

`recipients` d'un salon privé : `SELECT user_id FROM members m … WHERE m.space_id = $1 AND <fragment avec m.user_id>` ; d'un salon public : la requête de E04 telle quelle. `recipients` lit `channels.private` pour choisir.

**Organisation par membre.** `push_layouts` lit l'organisation complète une fois, puis les couples `(user_id, conversation_id)` lus (une requête : `members` × salons du serveur, filtrée par le fragment), et livre à chaque membre la liste filtrée. Les catégories restent toutes visibles. La réponse HTTP d'une route d'organisation garde la vue complète (propriétaire).

**Route d'accès.** Ordre : `owner_tx` (`404` non-membre ou groupe, `403` non-propriétaire) → `path_id` + salon du serveur, sinon `404` → corps (`private` requis, `role_ids` tableau d'UUID, sinon `422`) → si privé, chaque rôle dédoublonné appartient au serveur, sinon `422 validation_failed` champ `role_ids` → `UPDATE channels SET private`, `DELETE channel_roles`, `INSERT` des rôles → `audit::record_details("channel.access_changed", {conversation_id, private, role_ids triés})` → `push_layouts` → commit → `200` `channel` de la vue complète. Même état soumis deux fois : écrit et journalise quand même (simple ; aucune exigence d'idempotence).

**Trames.** E05-REQ-31 est lu à la lettre : chaque écriture de `roles.rs` (rôle, ordre, attribution, droit en propre) et `set_default_permissions` livrent `server.layout.updated` par membre, en plus de leurs trames actuelles. `transfer_owner` aussi, car l'ancien propriétaire peut perdre des salons.

**Concurrence.** Changement d'accès, de rôle et d'attribution prennent `spaces` en `FOR UPDATE` ; l'envoi prend `FOR SHARE`, relit « lit le salon » et calcule `recipients` sous ce verrou. Un message commité après un retrait ne part donc qu'aux lecteurs d'après. Le test, 50 tours : rendre « modo » à B ; `tokio::join!(retrait de « modo » à B, envoi de m1 par A)` ; envoi de m2 par A ; B reçoit au plus m1, jamais m2. Puis `join!(B envoie, A retire « modo »)` : `201` ou `404`, jamais `500`.

## Verification

**Commands:**
- `cargo test -p core --test private_channels` -- expected: vert.
- `cargo test --workspace` -- expected: vert.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: aucun avertissement.
- `cargo fmt --all -- --check` -- expected: rien à reformater.
- `load/run.sh` -- expected: code de sortie 0 ; seuil `p(95)<1000` du palier 50 passe ; `fuites_salons_prives` = 0 ; rapport écrit dans `docs/charge/`.
