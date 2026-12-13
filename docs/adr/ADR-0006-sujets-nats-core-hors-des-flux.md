---
title: "ADR-0006 — Sujets NATS core hors des flux"
template: decision-record
version: 1.4.0
category: decisions
status: final
created: "2026-12-09"
updated: "2026-12-09"
---

# ADR-0006 — Sujets NATS core hors des flux

## Status

Accepted. Le porteur du produit a choisi le préfixe `rpc.` le 2026-12-09. Précise AD-19 de l'[arch-epic de E01](../initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md#ad-19--flux-jetstream-par-producteur) et AD-6 de l'[arch-spine](../initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md#ad-6--événements-par-outbox-et-nats).

## Context

- AD-19 donne à chaque service producteur un flux JetStream sur `<service>.>`. Le flux `IDENTITY` couvre donc `identity.>`.
- `gateway` envoie la requête NATS core `identity.session.check` à chaque ouverture de WebSocket. Ce sujet tombe sous `IDENTITY`.
- Effets constatés : le flux stocke chaque requête 7 jours ; JetStream répond un PubAck à l'adresse de réponse. `gateway` filtre les réponses par leur forme (`services/gateway/src/ws.rs`, `check_session`). « No responders » n'arrive jamais : sans `identity`, `gateway` attend les 500 ms complètes.
- E09 ajoutera une requête de score vers le `classifier`. E02 ajoutera le flux `CORE` sur `core.>`. Le même piège guette chaque nouveau sujet NATS core.

## Decision drivers

1. Une requête NATS core n'est jamais stockée par JetStream.
2. Un nouvel événement de domaine ne demande aucune modification de flux.
3. Une règle simple à vérifier en relecture.

## Options considered

| Option | Pour | Contre |
|---|---|---|
| A. Préfixe `rpc.` pour les requêtes NATS core | Les flux gardent `<service>.>`. Une règle par préfixe, lisible dans le sujet. | Renommer un sujet déjà en service. |
| B. Flux restreints aux sujets d'événement listés | Aucun renommage. | Chaque nouvel événement doit aussi entrer dans la liste du flux. Un oubli perd l'événement sans bruit. |

## Decision

Option A. Une requête NATS core prend le sujet `rpc.<service répondant>.<nom>`. `identity.session.check` devient `rpc.identity.session.check`. Règle générale : aucun sujet NATS core ne tombe sous le sujet d'un flux JetStream. Les signaux NATS core déjà en place, `gateway.presence.changed` et `delivery.<user_id>`, ne tombent sous aucun flux et gardent leur nom.

## Consequences

- Plus simple : une requête sans répondeur reçoit « no responders » tout de suite, et `gateway` ferme en `1013` sans attendre le délai.
- Plus simple : `gateway` ne trie plus les réponses par leur forme.
- La requête de score de E09 suit la règle : `rpc.classifier.<nom>`.
- Les requêtes déjà stockées dans `IDENTITY` partent avec l'âge maximal de 7 jours. Les consommateurs filtrent des sujets exacts et ne les lisent pas.
- Code, dans une story backend :
  - `services/identity/src/session_check.rs` : `SUBJECT` vaut `rpc.identity.session.check`.
  - `services/gateway/src/ws.rs` : même sujet ; `check_session` passe par la requête du client NATS et traite « no responders » comme une absence de réponse.
  - `services/gateway/tests/ws.rs` : les répondeurs de test s'abonnent au nouveau sujet.

## Confirmation

- Un test vérifie qu'une ouverture de WebSocket n'ajoute aucun message au flux `IDENTITY`.
- Un test sans répondeur vérifie la fermeture en `1013` avant 500 ms.

## Links

- [ADR-0002](ADR-0002-bus-nats-et-outbox.md) : NATS core pour les requêtes, JetStream pour les événements.
- [Contrat de E01](../initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml) : `nats_core`.
