---
title: "ADR-0001 — Découpage en services"
template: decision-record
version: 1.5.0
category: decisions
status: final
created: "2026-12-08"
updated: "2026-12-15"
---

# ADR-0001 — Découpage en services

## Status

Accepted. Le porteur du produit a choisi l'option « B ajusté » le 2026-12-08. Tranche AD-1, AD-2 et AD-8 de l'[arch-spine](../initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md), et OQ-5 du [PRD](../initiative-messagerie/prd-messagerie/prd-messagerie.md#deferred-decisions-and-risks). Tranche OQ-4 sur un point : le classifieur est un service séparé.

## Context

- Cadre fixé par l'équipe, pas par le sujet du cours : un Dockerfile par service et `docker compose`, sans Kubernetes ni CI/CD. Les tests tournent en local avant chaque pull request.
- L'équipe vise un frontend, un backend, PostgreSQL et un classifieur en service séparé, plus deux ou trois autres services au besoin. Le classifieur porte la modération automatique, le trait qui distingue le produit ([PRD](../initiative-messagerie/prd-messagerie/prd-messagerie.md#problem-and-users)).
- Les droits (Membre, Rôle, Droit) décident chaque lecture et chaque écriture de message : autorisation côté backend (INV-1), lecture réservée (INV-2), bannissement (INV-6).
- La charge visée reste modeste : OKR-2 Bon vaut 500 connectés simultanés.
- Le code se développe sur un PC local : 12 threads, 15 Gio de RAM, environ 12 Go de disque libre.

## Decision drivers

1. Respect du cadre fixé par l'équipe.
2. Calcul des droits en un seul service.
3. Coût d'exploitation sur le PC local et sur le serveur du porteur du produit.
4. Charge réelle : OKR-1 et OKR-2 aux niveaux Passable et Bon.

## Options considered

| Option | Pour | Contre |
|---|---|---|
| A. Monolithe modulaire, plus `classifier` et `media` | Le plus simple. Droits en un lieu. Tient largement OKR-2 Bon. | Trop peu de services pour le cadre fixé. |
| B. Six services : `identity`, `spaces`, `messaging`, `gateway`, `moderation`, `media` | Découpage net par nom partagé. | Dépasse le cadre fixé. `messaging` doit garder une copie des droits de `spaces`, alimentée par événements : un bannissement arrive en retard sur les messages. |
| B ajusté. Cinq services : `identity`, `core`, `gateway`, `media`, `classifier` | Tient le cadre fixé : backend (`core`), classifieur, trois autres. Droits en un seul service. | `core` porte la plupart des epics et doit garder des modules internes nets. |
| C. Un binaire, plusieurs rôles au déploiement | Découpe sans réécrire. | Les services partagent le code : le cours risque de le lire comme un monolithe. |
| D. Un service par epic | Aucun. | Dix services pour 500 connectés. Les droits se dispersent dans plusieurs services. |

## Decision

Nous découpons le backend en cinq services : `identity`, `core`, `gateway`, `media` et `classifier`. `web` (Caddy), `postgres` et `nats` complètent la pile `compose`. L'instance `postgres` porte une base et un rôle par service, sans aucun accès croisé. `core` regroupe espaces, conversations, messages, droits et modération manuelle, pour décider chaque droit en un seul lieu (INV-1, INV-2, INV-6). Le `classifier` rend un score et ne décide rien.

## Consequences

- Plus simple : un bannissement prend effet dès la diffusion suivante, car seul `core` calcule les destinataires.
- Plus simple : un seul service teste les règles de droit.
- Plus dur : `core` porte E02 à E06, E08, E10 et les décisions de E09. Il lui faut des modules internes nets.
- Plus dur : `core` garde une copie des profils, alimentée par `identity` (AD-12).
- Plus dur : export et suppression d'un compte traversent tous les services (AD-11).
- Coût : huit conteneurs sur le PC local, et environ 12 Go de disque libre pour la chaîne Rust et les images.
- Suite : bus d'événements ([ADR-0002](ADR-0002-bus-nats-et-outbox.md)) ; frontières des modules de `core` dans l'`arch-epic` de E02.

## Confirmation

- Le test de charge de fin de E02 atteint OKR-1 Passable à 50 connectés, comme le fixe le PRD.
- Revue en fin de E04 : si un module de `core` gêne les autres epics, une RFC propose de le séparer.

## Links

- [Arch-spine](../initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md) : AD-1, AD-2, AD-8.
- [PRD](../initiative-messagerie/prd-messagerie/prd-messagerie.md) : OQ-4, OQ-5, INV-1, INV-2, INV-6, OKR-1, OKR-2.
