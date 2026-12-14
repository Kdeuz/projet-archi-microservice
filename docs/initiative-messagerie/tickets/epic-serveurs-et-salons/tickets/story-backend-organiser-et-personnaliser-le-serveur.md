---
id: 3
type: story
title: "Backend : organiser et personnaliser le serveur"
parent: epic-serveurs-et-salons
covers: [E04-REQ-14, E04-REQ-31, E04-REQ-32, E04-REQ-33, E04-REQ-34, E04-REQ-35, E04-REQ-36, E04-REQ-37, E04-REQ-38, E04-REQ-39, E04-REQ-40, E04-REQ-41, E04-REQ-42, E04-REQ-43, E04-REQ-44]
okrs: []
invariants: [INV-1, INV-2]
context: [docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml, docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md, docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml]
after: [2, '1.5']
refined: true
hitl: false
risk: high
---

# Backend : organiser et personnaliser le serveur

## Description

Le propriétaire crée, renomme, supprime et réordonne catégories et salons. Il règle le nom, la photo et le fond du serveur, et il supprime le serveur. Chaque membre reçoit la nouvelle organisation, le changement de réglage ou la fin d'accès.

## Requirements

Routes, codes, bornes et types : [contract.yaml](../arch-epic-serveurs-et-salons/contract.yaml) (`http.core` `/servers/{id}/categories…`, `/channels…`, `/layout`, `DELETE /servers/{id}`, `changed_by_e04`, `types.server_layout`, `limits`, `websocket`). Organisation et suppression du serveur : [arch-epic, Component and state flows](../arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md#component-and-state-flows). Billets d'image : [contrat de E03](../../epic-groupes-prives/arch-epic-groupes-prives/contract.yaml) (AD-43).

Verrou

- **Verrou d'espace :** QUAND `core` change l'organisation, un réglage ou l'existence d'un serveur, `core` doit prendre la ligne `spaces` en `FOR UPDATE` (AD-39).

Catégories et salons

- **E04-REQ-31 — Catégories :** QUAND le propriétaire crée, renomme ou supprime une catégorie, `core` doit livrer `server.layout.updated` avec l'organisation complète à chaque membre.
- **E04-REQ-32 — Salons :** QUAND le propriétaire crée, renomme ou supprime un salon, `core` doit livrer `server.layout.updated` avec l'organisation complète à chaque membre.
- **Place d'un ajout :** QUAND le propriétaire crée une catégorie ou un salon, `core` doit le placer en dernier dans sa liste.
- **Catégorie d'un autre serveur :** SI `POST /servers/{id}/channels` nomme une `category_id` d'un autre serveur, ALORS `core` doit répondre `422 validation_failed`.
- **Nom invalide :** SI un nom rogné de catégorie ou de salon sort de 1 à 100 caractères, ALORS `core` doit répondre `422 validation_failed`.
- **Caractère de contrôle :** SI un nom de catégorie ou de salon contient un caractère de contrôle, ALORS `core` doit répondre `422 validation_failed`.
- **E04-REQ-33 — Ordre :** QUAND le propriétaire soumet `PUT /servers/{id}/layout` complet, `core` doit réécrire toutes les positions, à partir de 0, sans trou.
- **E04-REQ-34 — Ordre périmé :** SI le corps de `PUT /layout` omet, répète, ajoute ou emprunte à un autre serveur un identifiant, ALORS `core` doit répondre `409 layout_outdated` sans changer aucune position.
- **E04-REQ-35 — Catégorie supprimée :** QUAND le propriétaire supprime une catégorie, `core` doit placer ses salons à la fin de la liste hors catégorie, dans leur ordre.
- **E04-REQ-36 — Salon supprimé :** QUAND le propriétaire supprime un salon, `core` doit effacer sa conversation, ses messages et ses positions de lecture.
- **Dernier salon :** QUAND le propriétaire supprime le dernier salon, « général » compris, `core` doit garder le serveur, sans salon.
- **E04-REQ-37 — Plafonds d'organisation :** SI le serveur compte déjà 100 salons ou 50 catégories, ALORS `core` doit refuser la création par `409 layout_full`.
- **E04-REQ-14 — Serveur d'autrui :** SI un non-membre appelle une route de catégorie ou de salon, ALORS `core` doit répondre `404 not_found` avant tout autre contrôle.

Réglages

- **E04-REQ-38 — Nom :** QUAND le propriétaire soumet `PATCH /spaces/{id}` avec un nom, `core` doit l'enregistrer et livrer `space.updated` à chaque membre.
- **E04-REQ-39 — Photo et fond :** QUAND le propriétaire pose ou retire `icon_file_id` ou `background_file_id`, `core` doit l'enregistrer et livrer `space.updated` à chaque membre.
- **Billet d'image :** QUAND le propriétaire demande `POST /spaces/{id}/image-upload-tickets`, `core` doit signer un billet `icon` ou `background` avec l'identifiant du serveur en `owner_id`.
- **E04-REQ-40 — Image libérée :** QUAND une photo ou un fond de serveur est remplacé ou retiré, `core` doit écrire `core.file.released` pour l'ancien fichier dans l'outbox.

Suppression du serveur

- **E04-REQ-42 — Suppression du serveur :** QUAND le propriétaire soumet `DELETE /servers/{id}`, `core` doit supprimer le serveur avec ses membres, salons, messages, catégories et liens, et répondre `204`.
- **E04-REQ-40 — Images du serveur supprimé :** QUAND `core` supprime un serveur, `core` doit écrire `core.file.released` pour sa photo et son fond dans la même transaction.
- **E04-REQ-43 — Suppression livrée :** QUAND `core` a commité la suppression d'un serveur, `core` doit livrer `space.removed` à chaque ancien membre.
- **E04-REQ-44 — Suppression hors journal :** QUAND `core` supprime un serveur, `core` doit laisser `audit_log` inchangé.

Actions réservées

- **E04-REQ-41 — Actions réservées :** SI un membre autre que le propriétaire change l'organisation, un réglage ou supprime le serveur, ALORS `core` doit répondre `403 permission_denied`.

## Invariants & Boundaries

- Binding invariants: `INV-1` (autorisation côté backend), `INV-2` (lecture réservée) ; AD-43, AD-46, AD-47.
- Must not change: réglages et images des groupes de E03 (`admin_id`) ; service `media`, repris sans changement.
- Hors story : transfert du rôle de propriétaire (story 4) ; suppression d'un serveur par la suppression du compte de son seul membre (story 5).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E04-REQ-31, E04-REQ-32 | A crée une catégorie, puis un salon dedans | `201` ; `server.layout.updated` à chaque membre, salon en dernier | `cargo test -p core` |
| Catégorie d'un autre serveur | `POST /channels` avec la catégorie d'un autre serveur ; `PUT /layout` avec elle | `422 validation_failed` ; `409 layout_outdated` | `cargo test -p core` |
| E04-REQ-33 | `PUT /layout` complet, ordre inversé | `200` ; positions 0 à n sans trou ; trame à chaque membre | `cargo test -p core` |
| E04-REQ-34 | `PUT /layout` sans un salon | `409 layout_outdated` ; aucune position changée | `cargo test -p core` |
| E04-REQ-35 | A supprime une catégorie de deux salons | salons en fin de liste hors catégorie, dans leur ordre | `cargo test -p core` |
| E04-REQ-36 | A supprime un salon avec messages | `204` ; messages et positions de lecture effacés | `cargo test -p core` |
| Dernier salon | A supprime « général », seul salon | serveur gardé, aucun salon | `cargo test -p core` |
| Suppression et envoi | suppression d'un salon et envoi concurrents | soit le message existait avant, soit `404` | `cargo test -p core` |
| E04-REQ-37 | 101e salon ; 51e catégorie | `409 layout_full` | `cargo test -p core` |
| E04-REQ-38, E04-REQ-39 | A change le nom, pose une photo | `space.updated` à chaque membre | `cargo test -p core` |
| E04-REQ-40 | A remplace la photo | `core.file.released` pour l'ancienne | `cargo test -p core` |
| E04-REQ-41 | B renomme un salon, change le nom, supprime le serveur | `403 permission_denied` à chaque appel | `cargo test -p core` |
| E04-REQ-14 | non-membre crée un salon | `404 not_found` | `cargo test -p core` |
| E04-REQ-42, E04-REQ-43 | A supprime un serveur de 3 membres | `204` ; membres, salons, messages, catégories, liens disparus ; `space.removed` à chacun | `cargo test -p core` |
| E04-REQ-40 | suppression d'un serveur avec photo et fond | deux `core.file.released` | `cargo test -p core` |
| E04-REQ-44 | suppression d'un serveur | `audit_log` inchangé | `cargo test -p core` |

Verify: sur la pile `compose`, avec `curl` et `websocat` : A crée une catégorie et deux salons, réordonne, chaque membre reçoit `server.layout.updated` ; A supprime la catégorie, ses salons passent hors catégorie ; A pose une photo, chaque membre reçoit `space.updated` ; B renomme un salon et reçoit `403 permission_denied` ; A supprime le serveur, chaque membre reçoit `space.removed`, puis `404`. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/epic-serveurs-et-salons.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md (AD-46, AD-47), sections Data schema and migrations, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml, sections http.core, changed_by_e04, types, limits, websocket
- architecture — docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md (AD-43)

## Notes

- Vérification au-delà des critères (risque élevé) : après la suppression d'un serveur, aucune ligne orpheline dans les tables de `core` qui citent son `space_id` ou ses conversations.
