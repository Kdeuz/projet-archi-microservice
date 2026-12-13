---
title: "ADR-0002 — Bus NATS et outbox"
template: decision-record
version: 1.4.0
category: decisions
status: final
created: "2026-12-08"
updated: "2026-12-08"
---

# ADR-0002 — Bus NATS et outbox

## Status

Accepted. Le porteur du produit a choisi NATS le 2026-12-08. Tranche AD-6 de l'[arch-spine](../initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md).

## Context

- Les services de [ADR-0001](ADR-0001-decoupage-en-services.md) n'appellent jamais la base d'un autre service. Ils échangent des événements.
- Un événement perdu casse INV-7 (suppression et retrait effectifs) ou la copie des profils (AD-12).
- `core` envoie un texte au `classifier` et attend un score dans le budget de verdict. Sans réponse dans ce délai, `core` livre le message (INV-9) et ouvre une alerte (INV-10).
- La livraison temps réel doit tenir OKR-1 : 1 s en Passable, 300 ms en Bon, au p95.
- Garanties lues par la [veille](../veille/pile-front-et-bus.md) : NATS core et Redis pub/sub livrent au plus une fois. JetStream et RabbitMQ (ack manuel) livrent au moins une fois. `NOTIFY` porte moins de 8000 octets, sans rejeu documenté.

## Decision drivers

1. Aucun événement de domaine perdu.
2. Requête avec délai vers le `classifier`.
3. Un seul conteneur léger de plus.
4. Client Rust maintenu.

## Options considered

| Option | Pour | Contre |
|---|---|---|
| NATS : JetStream et NATS core | Persistance et requête-réponse dans un seul serveur. Serveur 2.15.3, crate `async-nats` 0.53.0. | `async-nats` reste en pré-1.0, avec de nombreuses versions cassantes. |
| RabbitMQ | Au moins une fois avec ack manuel. Crate `lapin` 4.13.0. | Requête-réponse à monter soi-même. Serveur plus lourd. Licence non lue. |
| Redis Streams ou Valkey | Streams persistés. | Redis 8 a changé de licence. Compatibilité de la crate `redis` avec Valkey non lue. |
| PostgreSQL seul : outbox et `LISTEN/NOTIFY` | Aucun conteneur de plus. | Chaque consommateur lit l'outbox d'un autre service, ce qui contredit AD-2. File, rejeu et requête-réponse à écrire. |
| HTTP direct entre services | Aucun broker. | Un service arrêté perd l'événement. Chaque service doit connaître les autres. |

## Decision

Les services échangent par NATS. JetStream porte les événements de domaine. NATS core porte les livraisons vers `gateway` et les requêtes de score. Chaque producteur écrit ses événements dans une outbox PostgreSQL, dans la transaction du changement. Un relais publie l'outbox vers JetStream et se réveille par `LISTEN/NOTIFY` après chaque commit.

## Consequences

- Plus simple : la requête de score avec délai existe en natif.
- Plus simple : un service arrêté rattrape ses événements au redémarrage.
- Plus dur : chaque consommateur doit ignorer un `id` d'événement déjà traité, car le relais peut publier deux fois.
- Plus dur : le relais d'outbox reste à écrire, une fois, dans la crate `common`.
- Coût : `async-nats` en pré-1.0. Le dépôt fixe sa version exacte, et chaque montée de version passe par une décision.
- Suite : flux JetStream, rétention et consommateurs durables dans l'`arch-epic` de E01.

## Confirmation

- Un test d'intégration arrête le relais au milieu d'une publication, puis vérifie qu'aucun événement ne manque et qu'aucun effet n'est doublé.
- Le test de charge de fin de E02 mesure la part du relais dans OKR-1.

## Links

- [Veille front et bus](../veille/pile-front-et-bus.md).
- [Arch-spine](../initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md) : AD-5, AD-6, AD-8.
