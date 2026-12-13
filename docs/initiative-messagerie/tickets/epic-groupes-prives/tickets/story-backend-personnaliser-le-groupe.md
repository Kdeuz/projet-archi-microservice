---
id: 4
type: story
title: "Backend : personnaliser le groupe"
parent: epic-groupes-prives
covers: [E03-REQ-13, E03-REQ-14, E03-REQ-15, E03-REQ-16]
okrs: []
invariants: [INV-1, INV-2]
context: [docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml, docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md, docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml]
after: [3, '1.5']
refined: true
hitl: false
risk: medium
---

# Backend : personnaliser le groupe

## Description

L'admin donne au groupe un nom, une photo et un fond, que chaque membre reçoit. Une image remplacée, retirée ou orpheline d'un groupe supprimé est effacée par `media`. `core` signe les billets d'envoi des images d'espace avec sa propre clé.

## Requirements

Routes, billet, événement et bornes : [contract.yaml](../arch-epic-groupes-prives/contract.yaml) (`http.core`, `http.media`, `media_ticket`, `jetstream`, `events`, `limits`). Billet de E01 : [contract.yaml de E01](../../epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml). Flux : [arch-epic, Images d'espace](../arch-epic-groupes-prives/arch-epic-groupes-prives.md#component-and-state-flows). Migration `media` `0006_space_images` : [arch-epic, Data schema and migrations](../arch-epic-groupes-prives/arch-epic-groupes-prives.md#data-schema-and-migrations).

Réglages de l'espace

- **E03-REQ-13 — Nom :** QUAND l'admin soumet `PATCH /spaces/{id}` avec `name`, `core` doit enregistrer ce nom et répondre `200` avec l'espace.
- **Nom effacé :** QUAND l'admin soumet `name` à `null`, `core` doit effacer le nom du groupe.
- **Nom invalide :** SI le nom rogné sort de 1 à 100 caractères, ALORS `core` doit répondre `422 validation_failed`.
- **E03-REQ-14 — Photo et fond :** QUAND l'admin soumet `icon_file_id` ou `background_file_id`, `core` doit enregistrer ce fichier, ou son absence pour `null`.
- **Livraison des réglages :** QUAND `core` a commité un changement de nom, de photo ou de fond, `core` doit livrer `space.updated` à chaque membre.
- **E03-REQ-16 — Réglages réservés :** SI un membre autre que l'admin soumet `PATCH /spaces/{id}` ou demande un billet d'image, ALORS `core` doit répondre `403 permission_denied`.

Billet d'envoi

- **Billet :** QUAND l'admin soumet `POST /spaces/{id}/image-upload-tickets` avec `slot`, `core` doit rendre `201` avec un billet `upload` signé par sa clé Ed25519.
- **Contenu du billet :** QUAND `core` signe un billet d'image, `core` doit y poser le but du `slot`, `owner_id` = `space_id`, la taille et les types de `limits`.
- **Billet reconnu :** QUAND `media` reçoit un billet signé par `core` avec le but `space_icon` ou `space_background`, `media` doit accepter l'envoi dans ses bornes.
- **But refusé :** SI le but d'un billet n'est pas permis à son émetteur (`media_ticket.issuers`), ALORS `media` doit refuser l'envoi.

Lecture des images

- **Lecture :** QUAND un porteur d'un jeton d'accès valide appelle `GET /api/media/space-images/{file_id}` pour un fichier `space_icon` ou `space_background`, `media` doit rendre ses octets.
- **Cache :** QUAND `media` rend une image d'espace, `media` doit poser `Cache-Control: private, max-age=86400, immutable`.
- **Autre but :** SI le fichier est inconnu ou d'un autre but, ALORS `media` doit répondre `404 not_found`.
- **Sans jeton :** SI la requête n'a pas de jeton d'accès valide, ALORS `media` doit répondre `401`.

Libération

- **E03-REQ-15 — Image libérée :** QUAND `core` remplace ou efface une photo ou un fond, `core` doit publier `core.file.released` pour l'ancien fichier par l'outbox.
- **Groupe supprimé :** QUAND `core` supprime un groupe, `core` doit publier `core.file.released` pour sa photo et son fond.
- **Consommateur :** `media` doit consommer `core.file.released` par un consommateur durable sur le flux `CORE`.
- **Effacement :** QUAND `media` reçoit `core.file.released`, `media` doit effacer le fichier seulement si son but est un but d'espace et son `owner_id` égal.

## Invariants & Boundaries

- Binding invariants: `INV-1` (autorisation côté backend), `INV-2` (lecture réservée ; une image d'espace n'est pas une conversation, AD-43) ; AD-10 amendé, AD-27, AD-43.
- Must not change: avatars et exports de `media` (E01) ; consommateur `IDENTITY` de `media`, dont l'effacement sur `identity.user.deleted`.
- Hors story : écran de personnalisation (story 8).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E03-REQ-13 | l'admin pose « Projet » | `200` ; `space.updated` à chaque membre | `cargo test -p core` |
| Nom invalide | 101 caractères ; espaces seuls | `422 validation_failed` | `cargo test -p core` |
| E03-REQ-16 | B demande un billet ; B change le nom | `403 permission_denied` | `cargo test -p core` |
| INV-2 | un tiers demande un billet | `404 not_found` | `cargo test -p core` |
| Billet | l'admin demande `slot: icon` | billet `space_icon`, `owner_id` = espace, 2 Mio, JPEG et PNG | `cargo test -p core` |
| Billet reconnu | PNG de 1 Mio avec ce billet | `201 {file_id}` | `cargo test -p media` |
| But refusé | billet de `core` au but `avatar` ; billet de `identity` au but `space_icon` | envoi refusé | `cargo test -p media` |
| Lecture | autre utilisateur connecté lit l'image | `200` ; en-tête de cache attendu | `cargo test -p media` |
| Autre but | `/space-images` d'un avatar | `404 not_found` | `cargo test -p media` |
| E03-REQ-15 | l'admin remplace la photo | `core.file.released` pour l'ancienne ; ancienne en `404` après consommation par `media` | `cargo test -p core`, `cargo test -p media` |
| Effacement | `core.file.released` avec un `owner_id` faux | fichier gardé | `cargo test -p media` |
| Groupe supprimé | dernier membre part | `core.file.released` pour photo et fond | `cargo test -p core` |

Verify: sur la pile `compose`, avec `curl` et `websocat` : l'admin obtient un billet `icon`, envoie un PNG à `media`, pose `icon_file_id` ; chaque membre reçoit `space.updated` ; un autre utilisateur connecté lit l'image par `/api/media/space-images/{file_id}` ; l'admin remplace la photo ; l'ancienne répond `404` une fois `core.file.released` consommé (attente bornée à 10 s). `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-groupes-prives/epic-groupes-prives.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md (AD-43), sections Codebase grounding, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml, sections http.core, http.media, media_ticket, jetstream, events, limits
- architecture — docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml, section media_ticket
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md (AD-10)

## Notes

- Decision: 2026-12-11 — une requête sans jeton valide sur `/space-images` reçoit `401`, comme les autres routes authentifiées de `media`. Porteur du produit.
