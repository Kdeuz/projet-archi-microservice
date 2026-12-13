---
id: 7
type: story
title: "Backend : présence"
parent: epic-comptes-et-profils
covers: [E01-REQ-13, E01-REQ-18, E01-REQ-28, E01-REQ-29, E01-REQ-30, E01-REQ-31, E01-REQ-32, E01-REQ-45]
context: [docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml, docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md]
after: [5]
refined: true
hitl: false
risk: high
---

# Backend : présence

## Description

Un utilisateur choisit son état et `gateway` calcule son état effectif, le livre à ses propres connexions et ne le livre à personne d'autre. La story crée le service `gateway` et son WebSocket `/ws`, ajoute à `identity` l'état choisi, le répondeur `identity.session.check` et la révocation à la déconnexion, et ferme les WebSocket d'une session révoquée.

## Requirements

Sujets, trames, codes de fermeture et bornes : [contract.yaml](../arch-epic-comptes-et-profils/contract.yaml) (`nats_core`, `websocket`, `limits`). Diagramme de l'état effectif : [arch-epic, Présence](../arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md#component-and-state-flows).

État choisi, dans `identity`

- **E01-REQ-28 — États choisis :** QUAND un utilisateur connecté soumet `PUT /me/presence` avec un `presence_status`, `identity` doit enregistrer cet état choisi et répondre `204`.
- **E01-REQ-28 — Événement :** QUAND `identity` enregistre un état choisi, `identity` doit écrire `identity.presence.chosen` dans `outbox_events`, dans la même transaction.
- **E01-REQ-28 — État invalide :** SI le corps de `PUT /me/presence` porte un état hors de `presence_status`, ALORS `identity` doit répondre `422 validation_failed`.
- **Vérification de session :** QUAND `identity` reçoit `identity.session.check` pour une session existante d'un compte `active`, `identity` doit répondre `active: true` et l'état choisi.
- **Session inconnue :** QUAND `identity` reçoit `identity.session.check` pour une session absente, `identity` doit répondre `active: false`.
- **E01-REQ-13 — Déconnexion :** QUAND un utilisateur appelle `DELETE /sessions/current`, `identity` doit écrire `identity.session.revoked` avec cette session, dans la transaction de la suppression.

Ouverture du WebSocket, dans `gateway`

- **Origine :** SI l'en-tête `Origin` d'une ouverture de `/ws` diffère de l'origine de `web`, ALORS `gateway` doit refuser la poignée de main en `403`.
- **Jeton invalide :** SI le jeton d'accès manque, porte une clé inconnue ou une audience fausse, ALORS `gateway` doit refuser la poignée de main en `401`.
- **Jeton expiré :** SI le jeton d'accès d'une ouverture a expiré, ALORS `gateway` doit accepter la poignée de main puis fermer en `4001`.
- **Vérification à l'ouverture :** QUAND `gateway` accepte un WebSocket, `gateway` doit envoyer `identity.session.check` avec le `sid` du jeton, délai 500 ms (AD-26).
- **Session fermée :** SI `identity` répond `active: false`, ALORS `gateway` doit fermer le WebSocket en `4003`.
- **Session non vérifiable :** SI `identity.session.check` reste sans réponse après 500 ms, ALORS `gateway` doit fermer le WebSocket en `1013` sans publier de présence.
- **Jeton en cours :** PENDANT QU'un WebSocket est ouvert, `gateway` doit le garder ouvert après l'expiration de son jeton d'accès.

État effectif, dans `gateway`

- **E01-REQ-28 — État appliqué :** QUAND `gateway` reçoit un état choisi, par `identity.session.check` ou `identity.presence.chosen`, `gateway` doit recalculer l'état effectif selon le diagramme de l'arch-epic.
- **E01-REQ-29 — Absent :** QUAND un utilisateur à l'état choisi `online` n'envoie aucune trame `activity` pendant 300 s, `gateway` doit passer son état effectif à `away`.
- **E01-REQ-30 — Retour d'activité :** QUAND un utilisateur absent par inactivité envoie une trame `activity`, `gateway` doit rétablir son état effectif à son état choisi.
- **E01-REQ-31 — Invisible :** PENDANT QU'un utilisateur a choisi `offline`, `gateway` doit publier `offline` comme état vu par les autres.
- **E01-REQ-32 — Sans connexion :** QUAND un utilisateur ferme son dernier WebSocket, `gateway` doit publier `offline` dans `gateway.presence.changed`.
- **Signal :** QUAND l'état vu par les autres change, `gateway` doit publier un seul `gateway.presence.changed` sur NATS core (AD-26).
- **Pas de battement :** SI une trame `activity` ne change pas l'état vu par les autres, ALORS `gateway` ne doit rien publier sur NATS.
- **État inconnu :** PENDANT QUE `gateway` ne connaît pas l'état choisi d'un utilisateur, `gateway` ne doit publier aucune présence pour lui (AD-26).
- **Trame à soi :** QUAND l'état choisi ou l'état effectif d'un utilisateur change, `gateway` doit envoyer `presence.self` à chacun de ses WebSocket ouverts.
- **Trame initiale :** QUAND la vérification d'ouverture réussit, `gateway` doit envoyer `presence.self` à ce WebSocket.
- **E01-REQ-45 — Présence cachée :** `gateway` doit envoyer `presence.self` aux seuls WebSocket dont le jeton porte le `sub` de cet utilisateur.

Révocation, dans `gateway`

- **E01-REQ-18 — Sessions fermées :** QUAND `gateway` reçoit `identity.session.revoked`, `gateway` doit fermer en `4003` chaque WebSocket dont le `sid` figure dans `session_ids`.
- **Consommateur :** `gateway` doit lire `identity.presence.chosen` et `identity.session.revoked` par un consommateur JetStream éphémère, livraison `new` (contrat, `ephemeral_consumers`).

Socle

- **Service :** la pile `compose` doit lancer `gateway`, joignable par la route `/ws` de `web` déjà posée.
- **Santé :** `gateway` doit répondre `200` à `GET /health`.

## Invariants & Boundaries

- Binding invariants: aucun `INV-N` propre à cette story ; AD-19 (`gateway` sans base, effets idempotents), AD-20 (jeton), AD-26 (présence).
- Must not change: la route `/ws` de `web/Caddyfile` (story 1) ; `gateway` se branche sur l'amont existant.
- Must not change: les révocations déjà écrites par les stories 1 et 3 (vol présumé au renouvellement, réinitialisation, changement de mot de passe).
- Hors story : `identity.user.deleted` dans `gateway` (story 10) ; destinataires de `gateway.presence.changed` et `delivery.<user_id>` (`core`, E02) ; écrans et reconnexion du client (story 8).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E01-REQ-28 | `PUT /me/presence` `{status: dnd}` | `204` ; `GET /me` rend `dnd` ; ligne `identity.presence.chosen` en outbox | `cargo test -p identity` |
| E01-REQ-28 | `PUT /me/presence` `{status: busy}` | `422 validation_failed` | `cargo test -p identity` |
| session.check | session existante ; session supprimée | `active: true` + état choisi ; `active: false` | `cargo test -p identity` |
| E01-REQ-13 | `DELETE /sessions/current` | ligne `identity.session.revoked` avec ce `sid` en outbox | `cargo test -p identity` |
| Origine | `Origin` étranger | `403`, pas d'upgrade | `cargo test -p gateway` |
| AD-20 | jeton de clé inconnue ; `aud` faux ; sans cookie | `401`, pas d'upgrade | `cargo test -p gateway` |
| Jeton expiré | jeton `exp` passé | upgrade, puis fermeture `4001` | `cargo test -p gateway` |
| Ouverture | jeton valide, `identity` répond `online` | trame `presence.self` `{chosen: online, effective: online}` ; un `gateway.presence.changed` `online` | `cargo test -p gateway` |
| 4003 à l'ouverture | `sid` absent de `sessions` | fermeture `4003` ; aucune présence publiée | `cargo test -p gateway` |
| 1013 | aucun répondeur `identity.session.check` | fermeture `1013` après 500 ms ; aucune présence publiée | `cargo test -p gateway` |
| E01-REQ-28 | `identity.presence.chosen` `dnd` | `presence.self` `{dnd, dnd}` ; `gateway.presence.changed` `dnd` | `cargo test -p gateway` |
| E01-REQ-29 | `online`, 300 s sans `activity` (horloge simulée) | `presence.self` `{online, away}` ; `gateway.presence.changed` `away` | `cargo test -p gateway` |
| E01-REQ-30 | trame `activity` après l'absence | `presence.self` `{online, online}` ; `gateway.presence.changed` `online` | `cargo test -p gateway` |
| Pas de battement | deux `activity` à l'état `online` | aucun `gateway.presence.changed` | `cargo test -p gateway` |
| E01-REQ-31 | `identity.presence.chosen` `offline` | `presence.self` `{offline, offline}` ; `gateway.presence.changed` `offline` | `cargo test -p gateway` |
| E01-REQ-32 | deux WebSocket ouverts, fermeture d'un, puis de l'autre | un seul `gateway.presence.changed` `offline`, après le second | `cargo test -p gateway` |
| E01-REQ-45 | comptes A et B ouverts ; A change d'état | B ne reçoit aucune trame | `cargo test -p gateway` |
| E01-REQ-18 | `identity.session.revoked` avec le `sid` de A1 | A1 fermé en `4003` ; A2, autre session de A, reste ouvert | `cargo test -p gateway` |
| Expiration en cours | jeton expiré pendant la connexion | WebSocket toujours ouvert | `cargo test -p gateway` |

Verify: sur la pile `compose`, un client WebSocket (`websocat`) ouvre `/ws` avec le cookie d'une session, reçoit `presence.self` ; `PUT /me/presence` `dnd` par `curl` pousse `{dnd, dnd}` ; `DELETE /sessions/current` ferme le WebSocket en `4003`. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-comptes-et-profils/epic-comptes-et-profils.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md (AD-19, AD-20, AD-26), sections Story seam contracts, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml, sections nats_core, websocket, jetstream, limits
- adr — docs/adr/ADR-0003-jetons-et-session.md

## Notes

- Decision: 2026-12-09 — Jeton à l'ouverture : expiré, poignée de main acceptée puis fermeture `4001` (le client renouvelle) ; clé inconnue, audience fausse ou absent, refus `401` avant l'upgrade. Porteur du produit.
- Decision: 2026-12-09 — Un WebSocket ouvert reste ouvert après l'expiration de son jeton d'accès ; seules une révocation (`4003`) ou un redémarrage le ferment. `4001` ne sert qu'à l'ouverture. Porteur du produit.
- Decision: 2026-12-09 — La story touche aussi `identity` : `PUT /me/presence` et `identity.presence.chosen`, répondeur `identity.session.check`, `identity.session.revoked` à la déconnexion. Porteur du produit.
- Decision: 2026-12-09 — `presence.self` part à l'ouverture et à chaque changement de l'état choisi ou de l'état effectif, pas seulement de l'état effectif : le client doit afficher un `away` choisi distinct d'un `away` par inactivité. Porteur du produit.
- Decision: 2026-12-09 — Un état choisi hors de `presence_status` répond `422 validation_failed`, code générique du contrat. Porteur du produit.
- Risque haut : une fuite de présence ou une session révoquée encore ouverte touche la vie privée. Contrôle en plus des critères : relire que `gateway` ne publie rien entre l'acceptation du WebSocket et la réponse de `identity.session.check`.
