---
id: 2
type: story
title: "Backend : rejoindre par lien d'invitation"
parent: epic-serveurs-et-salons
covers: [E04-REQ-03, E04-REQ-08, E04-REQ-09, E04-REQ-21, E04-REQ-22, E04-REQ-23, E04-REQ-24, E04-REQ-25, E04-REQ-26, E04-REQ-27, E04-REQ-28, E04-REQ-29, E04-REQ-30]
okrs: []
invariants: [INV-1, INV-2, INV-6]
context: [docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml, docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md]
after: [1]
refined: true
hitl: false
risk: high
---

# Backend : rejoindre par lien d'invitation

## Description

Un membre crée un lien d'invitation, avec la durée et le nombre d'utilisations qu'il choisit. Un utilisateur connecté voit l'aperçu du serveur, puis le rejoint par ce lien ; le propriétaire ou le créateur peut révoquer le lien. L'acceptation passe par la fonction d'entrée de la story 1, et la story crée la table `invites`.

## Requirements

Routes, codes, valeurs proposées : [contract.yaml](../arch-epic-serveurs-et-salons/contract.yaml) (`http.core` `/servers/{id}/invites` et `/invites/{code}`, `types.invite`, `types.invite_preview`, `limits`). Migration `0018_invites` : [arch-epic, Data schema and migrations](../arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md#data-schema-and-migrations). Vie d'un lien, entrée par lien et ordre des verrous : [arch-epic, Component and state flows](../arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md#component-and-state-flows) et AD-48.

Création et liste

- **E04-REQ-21 — Création d'un lien :** QUAND un membre soumet `POST /servers/{id}/invites`, `core` doit créer un lien avec un code de 12 caractères alphanumériques et répondre `201`.
- **Valeurs par défaut :** QUAND le corps omet `max_age_seconds` ou `max_uses`, `core` doit appliquer 1 jour et « sans limite ».
- **E04-REQ-22 — Choix proposés :** SI `max_age_seconds` ou `max_uses` sort des listes de `limits`, ALORS `core` doit répondre `422 validation_failed`.
- **E04-REQ-30 — Liens visibles :** QUAND le propriétaire appelle `GET /servers/{id}/invites`, `core` doit rendre chaque lien actif du serveur.
- **E04-REQ-30 — Ses liens seuls :** QUAND un autre membre appelle `GET /servers/{id}/invites`, `core` doit rendre ses seuls liens actifs.
- **Serveur d'autrui :** SI un non-membre appelle une route `/servers/{id}/invites…`, ALORS `core` doit répondre `404 not_found`.

Aperçu et entrée

- **E04-REQ-23 — Aperçu :** QUAND un utilisateur connecté appelle `GET /invites/{code}` d'un lien actif, `core` doit rendre nom, photo et nombre de membres du serveur, et `is_member`.
- **Aperçu restreint (INV-2) :** QUAND `core` rend un aperçu, `core` doit omettre toute conversation et tout message du serveur.
- **Aperçu inactif :** SI un utilisateur lit l'aperçu d'un lien expiré, révoqué ou épuisé, ALORS `core` doit répondre `410 invite_expired`.
- **Lien inconnu :** SI le code ne désigne aucun lien, ALORS `core` doit répondre `404 not_found`.
- **E04-REQ-24 — Entrée par lien :** QUAND un non-membre soumet `POST /invites/{code}/accept` d'un lien actif, `core` doit l'inscrire comme membre et répondre `201`.
- **E04-REQ-25 — Utilisation comptée :** QUAND `core` inscrit un membre par un lien, `core` doit ajouter une utilisation au lien dans la même transaction.
- **E04-REQ-26 — Membre qui accepte :** QUAND un membre accepte un lien de son serveur, même expiré, révoqué ou épuisé, `core` doit répondre `200` sans compter d'utilisation.
- **E04-REQ-27 — Lien inactif :** SI un non-membre lit ou accepte un lien expiré, révoqué ou épuisé, ALORS `core` doit répondre `410 invite_expired`, avec le même corps pour les trois cas.
- **E04-REQ-08 — Taille :** SI le serveur compte déjà 1 000 membres, ALORS `core` doit refuser l'entrée par `409 space_full`.
- **E04-REQ-03 — Plafond de serveurs :** SI l'utilisateur qui entre appartient déjà à 100 serveurs, ALORS `core` doit répondre `409 server_limit_reached`.
- **E04-REQ-09 — Arrivée livrée :** QUAND `core` a commité une entrée par lien, `core` doit livrer `member.updated` à chaque membre et `space.updated` au nouveau membre.
- **Entrée unique (INV-6) :** `core` doit rendre les mêmes refus de taille et de plafond à l'acceptation d'un lien et à l'ajout direct (AD-48).
- **Ordre des refus :** QUAND une acceptation cumule plusieurs cas, `core` doit répondre dans cet ordre : `404` inconnu, `200` membre, `410` inactif, `409` taille ou plafond.
- **Entrées concurrentes :** QUAND deux non-membres acceptent en même temps un lien à une utilisation, `core` doit en inscrire un seul et répondre `410 invite_expired` à l'autre.

Révocation

- **E04-REQ-28 — Révocation :** QUAND le propriétaire ou le créateur soumet `DELETE /servers/{id}/invites/{code}`, `core` doit marquer le lien révoqué et répondre `204`.
- **Révocation rejouée :** QUAND un lien déjà révoqué est révoqué de nouveau, `core` doit répondre `204` sans écriture.
- **E04-REQ-29 — Révocation réservée :** SI un membre révoque un lien qu'il n'a pas créé sans être propriétaire, ALORS `core` doit répondre `403 permission_denied`.

## Invariants & Boundaries

- Binding invariants: `INV-1` (autorisation côté backend), `INV-2` (lecture réservée : l'aperçu ne montre aucune conversation), `INV-6` (bannissement : fonction d'entrée unique où E05 ajoute le refus d'un banni) ; AD-48, AD-51.
- Must not change: ajout direct d'un ami de la story 1 ; ordre des verrous de E03, complété par `invites` après le verrou de paire (AD-48).
- Hors story : lien d'un créateur parti (story 4) ; lien d'un compte supprimé (story 5) ; purge des liens inactifs, exclue par le porteur du produit le 2026-12-14.

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E04-REQ-21 | B crée un lien sans corps | `201` ; code de 12 caractères ; `expires_at` à 1 jour ; `max_uses` `null` | `cargo test -p core` |
| E04-REQ-22 | `max_age_seconds` = 120 ; `max_uses` = 3 | `422 validation_failed` | `cargo test -p core` |
| E04-REQ-30 | A, propriétaire, puis B listent les liens | A voit tous les liens actifs ; B voit les siens | `cargo test -p core` |
| E04-REQ-23, INV-2 | D, non-membre, lit l'aperçu | nom, `icon_file_id`, `member_count`, `is_member` faux ; aucun `conversation_id` ni message | `cargo test -p core` |
| Aperçu inactif | aperçu d'un lien révoqué | `410 invite_expired` | `cargo test -p core` |
| Ordre des refus | non-membre accepte un lien expiré d'un serveur plein | `410 invite_expired` | `cargo test -p core` |
| Lien inconnu | code inventé | `404 not_found` | `cargo test -p core` |
| E04-REQ-24, E04-REQ-25, E04-REQ-09 | D accepte | `201` ; `uses` + 1 ; `member.updated` à tous ; `space.updated` à D | `cargo test -p core` |
| E04-REQ-26 | B, membre, accepte un lien expiré | `200` ; `uses` inchangé | `cargo test -p core` |
| E04-REQ-27 | lien expiré, révoqué, épuisé, accepté par un non-membre | `410 invite_expired`, même corps | `cargo test -p core` |
| Entrées concurrentes | deux acceptations d'un lien à 1 utilisation | un `201`, un `410` | `cargo test -p core` |
| E04-REQ-08 | 1 001e membre accepte | `409 space_full` | `cargo test -p core` |
| E04-REQ-03 | utilisateur à 99 serveurs accepte deux liens en même temps | un `201`, un `409 server_limit_reached` | `cargo test -p core` |
| Entrée unique | serveur plein ; par lien puis par ajout direct | même `409 space_full` | `cargo test -p core` |
| E04-REQ-28 | A révoque le lien de B, puis D l'accepte | `204` ; `410 invite_expired` | `cargo test -p core` |
| E04-REQ-29 | C révoque le lien de B | `403 permission_denied` | `cargo test -p core` |
| INV-2 | non-membre liste les liens du serveur | `404 not_found` | `cargo test -p core` |

Verify: sur la pile `compose`, avec `curl` et `websocat` : B crée un lien à 1 utilisation ; D lit l'aperçu, accepte, reçoit `space.updated`, et chaque membre reçoit `member.updated` ; E accepte le même lien et reçoit `410 invite_expired` ; B accepte et reçoit `200` ; C révoque le lien de B et reçoit `403 permission_denied`. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/epic-serveurs-et-salons.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md (AD-48, AD-51), sections Data schema and migrations, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml, sections http.core, types, limits

## Notes

- Vérification au-delà des critères (risque élevé) : aucun interblocage entre acceptation, ajout direct et envoi concurrents sur le même serveur, test répété 50 fois.
