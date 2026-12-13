---
title: "ADR-0005 — Consommateur sans perte"
template: decision-record
version: 1.4.0
category: decisions
status: final
created: "2026-12-09"
updated: "2026-12-09"
---

# ADR-0005 — Consommateur sans perte

## Status

Accepted. Le porteur du produit a choisi l'option « sans abandon et effets notés » le 2026-12-09. Précise AD-19 de l'[arch-epic de E01](../initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md#ad-19--flux-jetstream-par-producteur) et tient la promesse d'[ADR-0002](ADR-0002-bus-nats-et-outbox.md) : aucun événement de domaine perdu.

## Context

- `crates/common/src/consumer.rs` ouvre chaque consommateur durable avec `max_deliver` 10 et un `Nak` de `delivered × 1 s`. Au dixième échec, il journalise une erreur et accuse le message. Le contrat de E01 le demande : `on_last_failure: "log error, then ack"`.
- Une panne de PostgreSQL de plus de 45 s environ fait donc perdre un événement, par exemple `media.file.stored` ou `identity.file.released`. ADR-0002 promet le contraire (driver 1).
- `process` commite la transaction qui porte `processed_events`, puis appelle `after_commit`. L'effet hors base de `after_commit` se perd si le processus tombe entre les deux : l'événement est déjà noté, et un rejeu ne fait plus rien.
- Effets hors base en E01 : `media` efface un fichier du volume (`/data/files/<id>`) ; `identity` efface des objets du seau `export-parts`. Un objet du seau expire au bout de 72 h. Un fichier du volume reste pour toujours, ce qui casse INV-7 après une suppression de compte.

## Decision drivers

1. Aucun événement de domaine perdu (ADR-0002).
2. Un effet hors base finit par avoir lieu, même après un arrêt brutal.
3. Une seule mécanique, dans `common`, pour tous les services.
4. Un événement empoisonné reste visible et ne bloque pas les autres.

## Options considered

| Option | Pour | Contre |
|---|---|---|
| A. Livraisons sans limite et effets notés en base | Rien ne se perd. Un seul mécanisme couvre volume et seau. Même forme que l'outbox. | Une table commune de plus. `after_commit` doit être idempotent. |
| B. Livraisons sans limite et balayage des orphelins | Pas de table. | Balayage du volume en O(fichiers). Les objets du seau d'un compte supprimé restent jusqu'à 72 h. Chaque nouvel effet hors base demande son propre balayage. |
| C. Statu quo : abandon après 10 livraisons | Aucun code. | Contredit ADR-0002. |
| D. Effet avant le commit | Pas de table. | Un commit raté laisse une ligne `files` sans fichier : pire que l'orphelin. |

## Decision

Option A.

- **Livraison.** Le consommateur durable n'accuse jamais un message dont le traitement échoue. Il n'a pas de limite de livraisons. Le délai de `Nak` double à chaque livraison, de 1 s à 60 s au plus. Chaque échec écrit un `warn` ; à partir de la dixième livraison, il écrit un `error`. Seule une enveloppe illisible est accusée et écartée, comme aujourd'hui.
- **Effets notés.** Une table commune `pending_effects` s'ajoute à `outbox_events` et `processed_events` : `event_id uuid pk`, `done jsonb`, `created_at timestamptz`. `process` y écrit le `Done` sérialisé de `handle`, dans la transaction qui porte `processed_events`.
- **Exécution.** Après le commit, `process` appelle `after_commit`, puis supprime la ligne si l'appel réussit. Une boucle du consommateur rejoue chaque minute les lignes de plus d'une minute. `after_commit` rend un `Result` et reste idempotent : un fichier ou un objet déjà absent compte comme effacé.

## Consequences

- Plus simple : une panne de base, de seau ou de volume retarde un événement, sans le perdre.
- Plus simple : un nouvel effet hors base hérite de la reprise sans code de plus.
- Plus dur : un événement empoisonné revient toutes les 60 s jusqu'au correctif. Il occupe une place de `max_ack_pending`, sans bloquer les autres messages.
- Limite : le flux garde un message 7 jours au plus (`max_age`). Une panne de plus de 7 jours perd encore l'événement. Elle sort du cadre du projet.
- Code, dans une story backend :
  - `crates/common/src/consumer.rs` : `max_deliver` sans limite, `Nak` exponentiel plafonné, plus d'accusé sur échec. `EventHandler::Done` devient `Serialize + DeserializeOwned` ; `after_commit` rend `Result<(), BoxError>`. Écriture et rejeu de `pending_effects`.
  - Migrations `identity` et `media` : table `pending_effects`.
  - `services/identity/src/events.rs`, `services/media/src/events.rs` : `after_commit` rend son erreur au lieu de la journaliser.
  - Tests : un `after_commit` qui échoue est rejoué ; un échec de `handle` au-delà de 10 livraisons n'est pas accusé.
- La valeur de `max_deliver` qui signifie « sans limite » dans `async-nats` 0.53.0 n'est pas vérifiée ici. La story la lit dans la documentation de la crate et cite sa source.
- Hors de ce choix : `DELETE /me` efface aussi les objets du seau après son commit, hors du consommateur. Ces objets expirent en 72 h ; la route garde son comportement.

## Confirmation

- Un test d'intégration arrête PostgreSQL plus de 60 s pendant un traitement, puis vérifie que l'événement s'applique au retour de la base.
- Un test simule un arrêt entre commit et `after_commit`, puis vérifie que le fichier finit effacé.

## Links

- [ADR-0002](ADR-0002-bus-nats-et-outbox.md) : bus NATS et outbox.
- [Arch-epic de E01](../initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md) : AD-19, schéma des tables communes.
- [Contrat de E01](../initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml) : `durable_consumers.policy`.
