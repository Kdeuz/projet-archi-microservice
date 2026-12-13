---
id: 1
type: story
title: "Backend : amis et blocage"
parent: epic-amis-et-mp
covers: [E02-REQ-01, E02-REQ-02, E02-REQ-03, E02-REQ-04, E02-REQ-05, E02-REQ-06, E02-REQ-07, E02-REQ-08, E02-REQ-09, E02-REQ-10, E02-REQ-11, E02-REQ-12, E02-REQ-13, E02-REQ-14, E02-REQ-15, E02-REQ-16, E02-REQ-17, E01-REQ-31, E01-REQ-33, E01-REQ-45]
okrs: []
invariants: [INV-1, INV-5]
context: [docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml, docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md, docs/adr/ADR-0006-sujets-nats-core-hors-des-flux.md]
after: ["1.13"]
refined: true
hitl: false
risk: high
---

# Backend : amis et blocage

## Description

Deux utilisateurs deviennent amis par demande et acceptation, se retirent ou se bloquent, et voient la présence l'un de l'autre, par l'API de `core` que la story 6 consomme. La story crée le service `core` et branche `gateway` sur `delivery.<user_id>` et `rpc.gateway.presence.query`.

## Requirements

Routes, codes d'erreur, trames et sujets : [contract.yaml](../arch-epic-amis-et-mp/contract.yaml) (`http.core`, `errors`, `websocket`, `nats_core`, `jetstream`). États de l'amitié : [arch-epic, Amitié](../arch-epic-amis-et-mp/arch-epic-amis-et-mp.md#component-and-state-flows).

Socle de `core`

- **Service :** la pile `compose` doit lancer `core`, avec sa base `core`, joignable sous `/api/core/*` par `web`.
- **Santé :** `core` doit répondre `200` à `GET /api/core/health`.
- **Jeton :** SI une route de `core` hors `/health` reçoit un jeton d'accès absent, expiré, de clé inconnue ou d'audience fausse, ALORS `core` doit répondre `401`.
- **Flux :** au démarrage, `core` doit créer le flux JetStream `CORE` sur `core.>` s'il manque.
- **Copie des profils :** QUAND `core` reçoit `identity.profile.updated` plus récent que sa copie, `core` doit enregistrer le pseudo et l'avatar de cet utilisateur.
- **Copie hors ordre :** SI un `identity.profile.updated` porte un `occurred_at` antérieur ou égal à celui de la copie, ALORS `core` doit garder la copie (AD-34).
- **Purge :** `core` doit purger chaque heure les `outbox_events` publiés et les `processed_events` de plus de 7 jours.

Demandes et amitié

- **E02-REQ-01 — Demande :** QUAND un utilisateur soumet `POST /friend-requests` avec le pseudo d'un autre utilisateur, `core` doit créer une demande `requested` et répondre `201`.
- **E02-REQ-01 — Pseudo inconnu :** SI le pseudo soumis n'appartient à aucun compte connu de `core`, ALORS `core` doit répondre `404 not_found`.
- **E02-REQ-02 — Acceptation :** QUAND le destinataire soumet `accept` sur une demande `requested`, `core` doit passer l'amitié à `accepted` et répondre `200`.
- **E02-REQ-02 — Demande périmée :** SI `accept` ou `refuse` vise un `friendship_id` inconnu, d'un autre destinataire ou caché par un blocage, ALORS `core` doit répondre `404 not_found`.
- **E02-REQ-03 — Refus :** QUAND le destinataire soumet `refuse` sur une demande `requested`, `core` doit passer l'amitié à `refused` et répondre `204`.
- **E02-REQ-04 — Annulation :** QUAND l'auteur soumet `DELETE /friend-requests/{friendship_id}` sur sa demande `requested`, `core` doit passer l'amitié à `cancelled` et répondre `204`.
- **E02-REQ-05 — Demande croisée :** QUAND un utilisateur demande en ami l'auteur d'une demande `requested` vers lui, `core` doit passer cette amitié à `accepted` et répondre `200`.
- **E02-REQ-06 — Soi-même :** SI un utilisateur se vise lui-même par une demande d'ami ou un blocage, ALORS `core` doit répondre `422 cannot_target_self`.
- **E02-REQ-07 — Déjà amis :** SI la paire a déjà une amitié `accepted`, ALORS `core` doit répondre `409 already_friends` à la demande.
- **E02-REQ-08 — Demande en double :** SI l'appelant a déjà une demande `requested` vers ce destinataire, ALORS `core` doit répondre `409 request_pending`.
- **Nouvelle demande :** QUAND une paire a une amitié `refused`, `cancelled` ou `removed`, `core` doit réécrire cette ligne avec un nouveau `friendship_id` à la nouvelle demande.
- **E02-REQ-09 — Liste des amis :** QUAND un utilisateur appelle `GET /friends`, `core` doit rendre ses amitiés `accepted`, avec pseudo, avatar et présence de chaque ami.
- **E02-REQ-09 — Demandes :** QUAND un utilisateur appelle `GET /friend-requests`, `core` doit rendre ses demandes `requested` reçues et envoyées.
- **E02-REQ-10 — Retrait d'ami :** QUAND un utilisateur appelle `DELETE /friends/{user_id}` sur un ami, `core` doit passer l'amitié à `removed` et répondre `204`.
- **E02-REQ-10 — Pas ami :** SI `DELETE /friends/{user_id}` vise un utilisateur qui n'est pas ami, ALORS `core` doit répondre `404 not_found`.
- **Trame d'amitié :** QUAND une amitié change d'état, `core` doit livrer `friendship.updated` aux deux utilisateurs, sauf à l'utilisateur à qui elle révélerait un blocage.

Blocage (AD-31)

- **E02-REQ-11 — Blocage et amitié :** QUAND A appelle `PUT /blocks/{user_id}` sur un ami B, `core` doit passer leur amitié à `removed`.
- **E02-REQ-12 — Blocage et demande :** QUAND A bloque B, `core` doit passer la demande `requested` de A vers B à `cancelled`.
- **Blocage idempotent :** QUAND A bloque un utilisateur déjà bloqué, `core` doit répondre `204` sans autre changement.
- **E02-REQ-13 — Demande cachée :** PENDANT QUE A bloque B, `core` doit exclure chaque demande de B de `GET /friend-requests` de A.
- **E02-REQ-14 — Demande du bloqué :** QUAND B, bloqué par A, demande A en ami, `core` doit répondre `201` avec une demande `requested`.
- **E02-REQ-14 — Demande existante du bloqué :** PENDANT QUE A bloque B, `core` doit garder `requested` la demande de B vers A dans `GET /friend-requests` de B.
- **E02-REQ-14 — Trame au bloqué :** QUAND A bloque son ami B, `core` doit livrer à B le même `friendship.updated` `removed` qu'après un retrait.
- **E02-REQ-14 — Rien d'autre au bloqué :** `core` doit livrer `block.updated` aux seules connexions de l'auteur du blocage.
- **E02-REQ-15 — Demande de l'auteur du blocage :** SI A demande en ami un utilisateur qu'il bloque, ALORS `core` doit répondre `403 friend_request_refused`.
- **E02-REQ-16 — Levée :** QUAND A appelle `DELETE /blocks/{user_id}`, `core` doit supprimer le blocage et répondre `204`, même sans blocage existant.
- **E02-REQ-16 — Amitié non rétablie :** QUAND A lève son blocage de B, `core` doit laisser leur amitié `removed`.
- **Blocage d'un inconnu :** SI `PUT /blocks/{user_id}` vise un utilisateur inconnu de `core`, ALORS `core` doit répondre `404 not_found`.
- **Annulation par un autre :** SI un autre utilisateur que l'auteur appelle `DELETE /friend-requests/{friendship_id}`, ALORS `core` doit répondre `404 not_found`.
- **E02-REQ-17 — Liste des blocages :** QUAND un utilisateur appelle `GET /blocks`, `core` doit rendre les utilisateurs qu'il bloque.
- **Verrou de paire :** `core` doit sérialiser chaque écriture sur une paire d'utilisateurs par un verrou transactionnel sur `(user_low, user_high)` (AD-31).
- **Acteur supprimé :** SI l'acteur d'une écriture a une copie de profil marquée supprimée, ALORS `core` doit répondre `403 dm_refused` (AD-34).

Présence entre amis

- **E01-REQ-33 — Livraison :** QUAND `core` reçoit `gateway.presence.changed`, `core` doit livrer `presence.updated` à chaque ami de cet utilisateur.
- **E01-REQ-45 — Présence cachée :** `core` doit livrer `presence.updated` aux seuls amis `accepted` de cet utilisateur.
- **Présence à l'acceptation :** QUAND une amitié passe à `accepted`, `core` doit livrer à chacun la présence de l'autre, lue par `rpc.gateway.presence.query`.
- **Présence inconnue :** SI `rpc.gateway.presence.query` reste sans réponse après 500 ms, ALORS `core` doit rendre `presence: null` dans `GET /friends`.
- **E01-REQ-31 — Invisible :** PENDANT QU'un ami a choisi `offline`, `core` doit le montrer `offline` dans `GET /friends` et `presence.updated`.
- **Répondeur :** QUAND `gateway` reçoit `rpc.gateway.presence.query`, `gateway` doit répondre l'état vu par les autres de chaque utilisateur demandé.

Livraison par `gateway`

- **Abonnement :** QUAND `gateway` reçoit une trame sur `delivery.<user_id>`, `gateway` doit l'envoyer à chaque WebSocket prêt de cet utilisateur.
- **Livraison perdue :** SI la publication d'une `delivery.<user_id>` échoue après le commit, ALORS `core` doit journaliser l'échec en `warn` sans changer la réponse HTTP (AD-30).

## Invariants & Boundaries

- Binding invariants: `INV-1` (autorisation côté backend), `INV-5` (blocage) ; AD-30, AD-31, AD-32, AD-34.
- Must not change: `presence.self` et le calcul de l'état effectif de `gateway` (E01, story 7) ; le flux `IDENTITY` et ses consommateurs existants.
- Hors story : conversations et messages (story 2) ; `identity.user.deleted` et `identity.export.requested` dans `core` (story 4) ; écrans (story 6).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| Socle | `GET /api/core/health` ; route sans cookie | `200` ; `401` | `curl` |
| Copie des profils | `identity.profile.updated` puis un plus ancien rejoué | la copie garde le plus récent | `cargo test -p core` |
| E02-REQ-01, 02 | A demande `bob`, B accepte | `201` puis `200` ; `friendship.updated` `accepted` aux deux | `cargo test -p core` |
| E02-REQ-01 | pseudo inconnu | `404 not_found` | `cargo test -p core` |
| E02-REQ-03, 04 | B refuse ; A annule une autre demande | `204` ; état `refused` ; état `cancelled` | `cargo test -p core` |
| E02-REQ-05 | demandes croisées concurrentes | une seule amitié `accepted` | `cargo test -p core` |
| E02-REQ-06, 07, 08 | demande à soi ; à un ami ; en double | `422 cannot_target_self` ; `409 already_friends` ; `409 request_pending` | `cargo test -p core` |
| E02-REQ-02 | `accept` d'un `friendship_id` réécrit par une nouvelle demande | `404 not_found` | `cargo test -p core` |
| E02-REQ-10 | A retire B | `204` ; `friendship.updated` `removed` aux deux | `cargo test -p core` |
| E02-REQ-11, 14 | A bloque son ami B | trames reçues par B identiques à celles d'un retrait ; `block.updated` à A seul | `cargo test -p core` |
| E02-REQ-12 | A a une demande vers B, puis bloque B | demande `cancelled` | `cargo test -p core` |
| E02-REQ-13, 14 | B bloqué demande A | `201` `requested` chez B ; absente de `GET /friend-requests` de A ; `accept` par A, `404` | `cargo test -p core` |
| E02-REQ-15 | A demande B qu'il bloque | `403 friend_request_refused` | `cargo test -p core` |
| Inconnu, autre | `PUT /blocks` d'un `user_id` inconnu ; B annule la demande de A | `404 not_found` ; `404 not_found` |  `cargo test -p core` |
| Acteur supprimé | copie de profil de A marquée supprimée en base, puis A demande B | `403 dm_refused` ; aucune demande créée | `cargo test -p core` |
| E02-REQ-16, 17 | A lève le blocage ; `GET /blocks` | `204` ; liste vide ; amitié toujours `removed` | `cargo test -p core` |
| AD-31 | blocage et acceptation concurrents | amitié finale `removed`, jamais `accepted` | `cargo test -p core` |
| E01-REQ-33 | B change d'état | A, ami, reçoit `presence.updated` | `cargo test -p core` |
| E01-REQ-45 | C, sans amitié avec B | C ne reçoit aucune présence de B | `cargo test -p core` |
| E01-REQ-31 | B choisit `offline` | `GET /friends` de A et `presence.updated` montrent `offline` | `cargo test -p core` |
| Présence inconnue | aucun répondeur `rpc.gateway.presence.query` | `GET /friends` rend `presence: null` après 500 ms | `cargo test -p core` |
| Livraison | publication sur `delivery.<user_id>` | chaque WebSocket prêt de l'utilisateur reçoit la trame | `cargo test -p gateway` |

Verify: sur la pile `compose`, avec `curl` et deux `websocat` : A demande B, B accepte, chacun reçoit `friendship.updated` puis `presence.updated` de l'autre ; A bloque B, B reçoit `friendship.updated` `removed` ; la demande suivante de B répond `201` et n'apparaît pas chez A. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-amis-et-mp/epic-amis-et-mp.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md (AD-30, AD-31, AD-32, AD-34), sections Codebase grounding, Data schema and migrations, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml, sections http.core, errors, websocket, nats_core, jetstream
- adr — docs/adr/ADR-0006-sujets-nats-core-hors-des-flux.md

## Notes

- Decision: 2026-12-09 — Les livrables backend de E01 (présence de `gateway`, `identity.profile.updated` à l'activation, préfixe `rpc.` de ADR-0006) sont faits au commit 494705f ; `after` pointe la dernière story de cette voie (1.13).
- Decision: 2026-12-09 — `core` ne connaît un utilisateur que par `identity.profile.updated`. Le flux `IDENTITY` garde 7 jours. Un compte activé plus de 7 jours avant le premier démarrage de `core`, sans changement de profil depuis, reste inconnu (`404` à la demande). Aucun rattrapage : cas accepté par le porteur du produit.
- Risque haut : un blocage révélé ou une présence livrée hors amitié touche la vie privée. Contrôle en plus des critères : relire chaque `delivery.<user_id>` publiée par une route d'amitié ou de blocage, et vérifier qu'aucune ne part vers l'utilisateur bloqué hors `friendship.updated` `removed`.
