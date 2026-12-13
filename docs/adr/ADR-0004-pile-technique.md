---
title: "ADR-0004 — Pile technique"
template: decision-record
version: 1.4.0
category: decisions
status: final
created: "2026-12-08"
updated: "2026-12-08"
---

# ADR-0004 — Pile technique

## Status

Accepted. Le porteur du produit a choisi Caddy, puis validé `axum`, `sqlx` et PostgreSQL 18, le 2026-12-08. Tranche AD-17 de l'[arch-spine](../initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md).

## Context

- [AGENTS.md](../../AGENTS.md) impose Rust, Lit et PostgreSQL, sans choisir de version ni de bibliothèque.
- Cinq services Rust partagent un espace de travail Cargo ([ADR-0001](ADR-0001-decoupage-en-services.md)). Deux frameworks ou deux couches d'accès à la base doubleraient le code commun.
- `gateway` tient les WebSocket. Le relais d'outbox utilise `LISTEN/NOTIFY` ([ADR-0002](ADR-0002-bus-nats-et-outbox.md)).
- `web` sert le client, relaie `/api/<service>/` et `/ws`, puis gère HTTPS sur le serveur.
- Versions lues par veille le 2026-12-08 : [backend](../veille/pile-backend-rust.md), [front et bus](../veille/pile-front-et-bus.md), [proxy, crates, e-mail](../veille/proxy-crates-email.md).

## Decision drivers

1. WebSocket et `LISTEN/NOTIFY` pris en charge.
2. Requêtes SQL vérifiées avant l'exécution.
3. Maintenance active.
4. Une seule configuration simple pour le proxy.

## Options considered

| Choix | Options | Faits qui départagent |
|---|---|---|
| Framework web | `axum` 0.8.9 ; `actix-web` 4.21.0 | `axum` a le WebSocket intégré et partage `tower` avec `tonic`. Aucune release depuis 8 mois, et une 0.9 cassante se prépare. `actix-web` publie souvent, mais son WebSocket vit dans `actix-ws`. |
| Accès à la base | `sqlx` 0.9.1 ; `diesel` 2.4.1 avec `diesel-async` 0.10.1 ; `sea-orm` 2.0.4 | `sqlx` vérifie les requêtes à la compilation et gère `LISTEN/NOTIFY`. `#[sqlx::test]` crée une base neuve par test. `LISTEN/NOTIFY` n'est pas confirmé pour les deux autres. |
| PostgreSQL | 18.7 ; 19 | La 19 est sortie le 2026-11-19. Sa compatibilité avec `sqlx` n'est pas confirmée. La 18 est supportée jusqu'au 2030-11-14. |
| Proxy de `web` | Caddy 2.11.9 ; nginx 1.30.8 ; Traefik 3.8.1 | Caddy sert les fichiers statiques, relaie le WebSocket et gère HTTPS seul. nginx demande une configuration WebSocket explicite. Traefik ne sert probablement pas de fichiers statiques. |
| Client | Lit 3.3.3, Vite 8.4.2, TypeScript 7.0.2 | Lit est imposé. La compatibilité de TypeScript 7 avec Lit et Vite 8 n'est pas confirmée. |
| Recherche (E08) | Plein texte PostgreSQL avec le dictionnaire `french` ; moteur de recherche dédié | Le dictionnaire Snowball `french` est natif. Un moteur dédié ajoute un conteneur et une copie des droits de lecture (INV-2, INV-7). |

## Decision

Chaque service Rust utilisera `axum` sur `tokio`, et `sqlx` pour sa base. La base est PostgreSQL 18. `core` cherche dans les messages par la recherche plein texte de PostgreSQL. `web` est un conteneur Caddy. Le client utilise Lit et Vite ; E01 confirme la version de TypeScript.

## Consequences

- Plus simple : un seul modèle de handler, de middleware et de test dans les cinq services.
- Plus simple : `#[sqlx::test]` isole chaque test d'intégration (AD-18).
- Plus dur : la vérification de `sqlx` demande une base à la compilation. Les images Docker doivent utiliser le mode hors ligne de `sqlx`, à vérifier en 0.9.
- Coût : `axum` 0.9 imposera une migration. Le dépôt fixe `axum` en 0.8 jusqu'à une décision.
- Coût : passer à PostgreSQL 19 plus tard demande une montée de version majeure de la base.

## Confirmation

- E01 compile un service `axum` et `sqlx` contre PostgreSQL 18 dans une image Docker, sans base à la compilation.
- E01 construit le client Lit avec Vite et la version de TypeScript retenue.

## Links

- [Veille backend](../veille/pile-backend-rust.md), [veille front et bus](../veille/pile-front-et-bus.md), [veille proxy, crates, e-mail](../veille/proxy-crates-email.md).
- [Arch-spine](../initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md) : AD-13, AD-15, AD-17, AD-18.
