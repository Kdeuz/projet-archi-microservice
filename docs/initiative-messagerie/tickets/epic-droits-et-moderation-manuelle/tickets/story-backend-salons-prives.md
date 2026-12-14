---
id: 3
type: story
title: "Backend : salons privés"
parent: epic-droits-et-moderation-manuelle
covers: [E05-REQ-26, E05-REQ-27, E05-REQ-28, E05-REQ-29, E05-REQ-30, E05-REQ-31, E05-REQ-32, E05-REQ-33, E05-REQ-66]
okrs: [OKR-1]
invariants: [INV-1, INV-2, INV-8]
context: [docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/contract.yaml, docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md, docs/initiative-messagerie/tickets/epic-serveurs-et-salons/tickets/story-backend-test-de-charge-des-serveurs.md, docs/veille/k6-test-de-charge.md]
after: [2, "4.6"]
refined: true
hitl: false
risk: high
---

# Backend : salons privés

## Description

Le propriétaire réserve un salon à des rôles. Seuls le propriétaire et les porteurs de ces rôles le voient, le lisent, y écrivent et en reçoivent les livraisons ; chaque membre reçoit son organisation filtrée à chaque changement qui touche ses salons. Le test de charge de E04 est rejoué à 50 connectés pour garder OKR-1.

## Requirements

Routes et types : [contract.yaml](../arch-epic-droits-et-moderation-manuelle/contract.yaml) (`http.core` `PUT /servers/{id}/channels/{conversation_id}/access`, `changed_by_e05`, `types.channel`). Migration `0021_private_channels` : [arch-epic, Data schema and migrations](../arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md#data-schema-and-migrations). Flux : [arch-epic, Component and state flows](../arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md#component-and-state-flows), AD-60, AD-66.

- **E05-REQ-26 — Salon privé :** QUAND le propriétaire soumet `PUT /servers/{id}/channels/{conversation_id}/access` avec `private` vrai et des rôles, `core` doit réserver le salon à ces rôles et répondre `200`.
- **Serveur d'autrui (INV-2) :** SI un non-membre soumet la route d'accès, ALORS `core` doit répondre `404 not_found` avant tout contrôle de droit.
- **Accès réservé :** SI un autre membre que le propriétaire soumet cette route, ALORS `core` doit répondre `403 permission_denied`.
- **Rôle d'autrui :** SI la liste contient un rôle d'un autre serveur, ALORS `core` doit répondre `422 validation_failed`.
- **E05-REQ-27 — Accès privé :** PENDANT QU'un salon est privé, `Access::of` doit ouvrir le salon au propriétaire et à chaque porteur d'un rôle de `channel_roles`, et à personne d'autre.
- **Salon sans rôle :** PENDANT QU'un salon privé n'a aucun rôle, `core` doit le réserver au propriétaire.
- **E05-REQ-28 — Hors accès (INV-2) :** SI un membre sans accès appelle l'historique, `/changes`, l'envoi, l'édition, la position de lecture ou la saisie d'un salon privé, ALORS `core` doit répondre `404 not_found`.
- **E05-REQ-29 — Livraison réservée :** QUAND un message ou une saisie part dans un salon privé, `recipients` doit retenir les seuls membres qui lisent le salon.
- **Salon public inchangé :** PENDANT QU'un salon est public, `core` doit garder la requête de destinataires de E04 (AD-66).
- **E05-REQ-30 — Organisation filtrée :** QUAND un membre appelle `GET /servers/{id}/channels`, `core` doit rendre les seuls salons qu'il lit.
- **E05-REQ-31 — Perte d'accès :** QUAND `core` a commité un changement d'accès, de rôle, d'attribution ou de `default_permissions`, `core` doit livrer à chaque membre `server.layout.updated` avec son organisation filtrée.
- **E05-REQ-32 — Retour au public :** QUAND le propriétaire soumet `private` faux, `core` doit vider `channel_roles` du salon et l'ouvrir à chaque membre.
- **Suppression d'un rôle :** QUAND `core` supprime un rôle, `core` doit le retirer de chaque salon privé qui le portait.
- **E05-REQ-66 — Action journalisée (INV-8) :** QUAND un changement d'accès aboutit, `core` doit écrire `channel.access_changed` au journal dans la même transaction, avec `conversation_id`, `private` et `role_ids`.
- **E05-REQ-33 (OKR-1) — Coût mesuré :** QUAND le test k6 de E04 rejoue 50 connectés avec des salons privés, la livraison doit tenir 1 s au p95, et le test échouer au-delà.
- **Rapport (OKR-1) :** QUAND le test s'achève, le rapport doit donner le p95 et son écart à 300 ms.

## Invariants & Boundaries

- Binding invariants: `INV-1` (autorisation côté backend), `INV-2` (lecture réservée : `Access::of` et `recipients` seuls décident un salon), `INV-8` (journal) ; AD-60, AD-66.
- Must not change: catégories, ordre et `PUT /layout` de E04 ; requête de destinataires d'un salon public ; `moderation_gate` appelée une fois par message de salon.
- Hors story : lecture d'une alerte d'un salon privé (story 5) ; recherche, notifications, réactions et pièces jointes (E06, E07, E08, par `Access::of`).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E05-REQ-26 | A réserve « staff » au rôle « modo » | `200` ; `private` vrai ; `role_ids` = [modo] | `cargo test -p core` |
| INV-2 | non-membre change l'accès | `404 not_found` | `cargo test -p core` |
| Accès réservé | B, avec `manage_roles`, change l'accès | `403 permission_denied` | `cargo test -p core` |
| E05-REQ-27, E05-REQ-29 | B, porteur de « modo », écrit dans « staff » | `201` ; `delivery` à A et B seuls | `cargo test -p core` |
| E05-REQ-28 | C, sans rôle : historique, `/changes`, envoi, saisie | `404 not_found` partout ; aucune `delivery` | `cargo test -p core` |
| E05-REQ-30 | C liste les salons | « staff » absent | `cargo test -p core` |
| E05-REQ-31 | A retire « modo » à B | B reçoit `server.layout.updated` sans « staff » | `cargo test -p core` |
| E05-REQ-32 | A rend « staff » public | C reçoit `server.layout.updated` avec « staff » ; lit l'historique | `cargo test -p core` |
| Salon sans rôle | salon privé sans rôle | lu par A seul | `cargo test -p core` |
| E05-REQ-66 | chaque changement d'accès | ligne `channel.access_changed` dans la transaction | `cargo test -p core` |
| E05-REQ-33 | `docker compose run k6`, palier 50 | seuil `p(95)<1000` passe ; écart à 300 ms rapporté | k6 |

Verify: sur la pile `compose`, avec `curl` et `websocat` : A réserve « staff » au rôle « modo » ; B, porteur, écrit et C, sans rôle, ne reçoit aucune `delivery` ; C reçoit `404` sur l'historique et l'envoi, et `server.layout.updated` sans « staff » ; A retire « modo » à B, B reçoit l'organisation sans « staff ». `docker compose run k6` au palier 50 passe le seuil `p(95)<1000`. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/epic-droits-et-moderation-manuelle.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md (AD-60, AD-65, AD-66), sections Data schema and migrations, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md (AD-47, AD-51)
- research — docs/veille/k6-test-de-charge.md

## Notes

- Vérification au-delà des critères (risque élevé) : un retrait de rôle concurrent d'un envoi dans le salon privé ne livre aucun message commité après le retrait au membre qui a perdu l'accès, test répété 50 fois.
- Assumption: le scénario k6 de E04 se règle par variable pour rendre un salon sur cinq privé ; sinon `bmad-build` l'étend sans changer les paliers.
