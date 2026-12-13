---
title: "ADR-0003 — Jetons et session"
template: decision-record
version: 1.4.0
category: decisions
status: final
created: "2026-12-08"
updated: "2026-12-08"
---

# ADR-0003 — Jetons et session

## Status

Accepted. Le porteur du produit a validé le jeton d'accès de 15 minutes le 2026-12-08. Tranche AD-7 de l'[arch-spine](../initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md).

## Context

- Cinq services vérifient l'identité de l'acteur à chaque requête ([ADR-0001](ADR-0001-decoupage-en-services.md)).
- Le client est une application web. Il ouvre aussi un WebSocket vers `gateway`.
- `web` sert le client et l'API sur une seule origine (AD-15).
- `identity` ne stocke jamais un mot de passe en clair (INV-12).
- Versions lues par la [veille](../veille/pile-backend-rust.md) : `jsonwebtoken` 12.0.0, `pasetors` 0.8.1, `argon2` 0.6.0. OWASP recommande Argon2id avec 19 Mio, t=2, p=1.

## Decision drivers

1. Vérification sans appel réseau vers `identity`.
2. Jeton illisible par le JavaScript du client.
3. Déconnexion et révocation possibles.
4. Même mécanisme pour HTTP et WebSocket.

## Options considered

| Option | Pour | Contre |
|---|---|---|
| Jeton d'accès JWT signé, court, et jeton de renouvellement opaque, en cookies `HttpOnly` | Vérification locale. Le cookie part aussi à l'ouverture du WebSocket. | Un jeton d'accès reste valable jusqu'à son expiration. |
| Session opaque, vérifiée par `identity` à chaque requête | Révocation immédiate. | Un appel réseau par requête. `identity` devient un point de panne unique. |
| PASETO au lieu de JWT | Moins de choix d'algorithme risqués. | Bibliothèques moins répandues ; même compromis que JWT sur la révocation. |
| Jetons dans `localStorage`, en-tête `Authorization` | Simple côté serveur. | Une faille XSS lit le jeton. Le WebSocket du navigateur n'envoie pas d'en-tête `Authorization`. |

## Decision

`identity` émettra un jeton d'accès JWT, signé par une clé asymétrique et valable 15 minutes. `identity` émettra aussi un jeton de renouvellement opaque, stocké haché et remplacé à chaque usage. Les deux jetons voyagent en cookie `HttpOnly`, `Secure`, `SameSite=Strict`. Chaque service vérifie le jeton d'accès avec la clé publique de `identity`. `identity` hache chaque mot de passe en Argon2id, aux paramètres OWASP.

## Consequences

- Plus simple : aucun service n'appelle `identity` pour vérifier une requête.
- Plus simple : `gateway` lit le même cookie à l'ouverture du WebSocket.
- Plus dur : après une déconnexion, le jeton d'accès reste valable 15 minutes au plus.
- Plus dur : `identity` remplace le jeton de renouvellement à chaque usage. Elle doit gérer deux renouvellements simultanés.
- Coût : chaque service reçoit la clé publique par configuration. Une rotation de clé demande une période où deux clés sont valides.
- Suite : algorithme de signature, revendications du jeton et fermeture d'un WebSocket à l'expiration, dans l'`arch-epic` de E01.

## Confirmation

- Un test d'intégration vérifie qu'un jeton expiré, ou signé par une autre clé, reçoit un refus dans chaque service.
- Un test vérifie qu'un jeton de renouvellement déjà utilisé reçoit un refus.

## Links

- [Veille backend](../veille/pile-backend-rust.md).
- [Arch-spine](../initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md) : AD-7, AD-15.
- [PRD](../initiative-messagerie/prd-messagerie/prd-messagerie.md) : INV-1, INV-12.
