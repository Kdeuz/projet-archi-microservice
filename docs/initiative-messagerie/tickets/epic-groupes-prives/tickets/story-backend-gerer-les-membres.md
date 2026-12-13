---
id: 3
type: story
title: "Backend : gérer les membres"
parent: epic-groupes-prives
covers: [E03-REQ-04, E03-REQ-05, E03-REQ-06, E03-REQ-07, E03-REQ-08, E03-REQ-09, E03-REQ-10, E03-REQ-11, E03-REQ-16, E03-REQ-17, E03-REQ-18, E03-REQ-19, E03-REQ-20, E03-REQ-21, E03-REQ-22, E03-REQ-23, E03-REQ-24, E03-REQ-25, E03-REQ-26, E03-REQ-37, E03-REQ-39, E03-REQ-40, E01-REQ-31, E01-REQ-33, E01-REQ-45]
okrs: []
invariants: [INV-1, INV-2, INV-8]
context: [docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml, docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md]
after: [2]
refined: true
hitl: false
risk: high
---

# Backend : gérer les membres

## Description

Les membres d'un groupe s'ajoutent selon le réglage d'ajout, partent ou sont exclus, se donnent un pseudo et voient la présence les uns des autres. L'admin transfère son rôle, un successeur le reprend à son départ, et le départ du dernier membre supprime le groupe.

## Requirements

Routes, codes, trames et bornes : [contract.yaml](../arch-epic-groupes-prives/contract.yaml) (`http.core`, `types.member`, `limits`, `websocket`). Vie d'un membre, table des trames, présence : [arch-epic, Component and state flows](../arch-epic-groupes-prives/arch-epic-groupes-prives.md#component-and-state-flows). Migration `0014_read_markers_cascade` : [arch-epic, Data schema and migrations](../arch-epic-groupes-prives/arch-epic-groupes-prives.md#data-schema-and-migrations).

Verrou

- **Verrou d'espace :** QUAND `core` change un membre, l'admin ou un réglage du groupe, `core` doit prendre la ligne `spaces` en `FOR UPDATE` (AD-39).

Ajout

- **E03-REQ-08 — Ajout :** QUAND un membre autorisé soumet `POST /spaces/{id}/members` avec un ami, `core` doit inscrire cet ami comme membre et répondre `201`.
- **Livraison de l'ajout :** QUAND `core` a commité un ajout, `core` doit livrer `member.updated` à chaque membre, nouveau membre compris.
- **Espace au nouveau membre :** QUAND `core` a commité un ajout, `core` doit livrer `space.updated` au nouveau membre.
- **E03-REQ-04 — Amis seuls :** SI l'utilisateur ajouté n'est pas un ami de l'acteur, ALORS `core` doit répondre `403 member_add_refused`.
- **E03-REQ-05 — Blocage invisible :** SI un blocage a mis fin à l'amitié avec l'utilisateur ajouté, ALORS `core` doit rendre le même corps `403 member_add_refused` qu'envers un non-ami.
- **E03-REQ-06 — Taille :** SI le groupe compte déjà 10 membres, ALORS `core` doit répondre `409 space_full`.
- **E03-REQ-07 — Déjà membre :** SI l'utilisateur ajouté est déjà membre, ALORS `core` doit répondre `409 already_member`.
- **Soi-même :** SI l'acteur s'ajoute lui-même, ALORS `core` doit répondre `422 cannot_target_self`.
- **E03-REQ-11 — Historique complet :** QUAND un nouveau membre lit `/messages` ou `/changes`, `core` doit rendre l'historique depuis le premier message du groupe.

Réglage d'ajout

- **E03-REQ-09 — Réglage d'ajout :** QUAND l'admin soumet `PATCH /groups/{id}` avec `add_policy`, `core` doit enregistrer ce réglage et livrer `space.updated` à chaque membre.
- **E03-REQ-10 — Ajout réservé :** SI un membre autre que l'admin ajoute un membre pendant `add_policy = admin_only`, ALORS `core` doit répondre `403 permission_denied`.
- **Ajout ouvert :** PENDANT QUE `add_policy` vaut `all_members`, `core` doit accepter l'ajout d'un ami par tout membre.
- **E03-REQ-16 — Réglage réservé :** SI un membre autre que l'admin soumet `PATCH /groups/{id}`, ALORS `core` doit répondre `403 permission_denied`.

Pseudo

- **E03-REQ-17 — Pseudo :** QUAND un membre soumet `PUT …/members/{son id}/nickname`, `core` doit enregistrer ce pseudo et livrer `member.updated` à chaque membre.
- **E03-REQ-18 — Pseudo par l'admin :** QUAND l'admin soumet le pseudo d'un autre membre, `core` doit enregistrer ce pseudo et livrer `member.updated` à chaque membre.
- **E03-REQ-19 — Pseudo d'autrui :** SI un membre autre que l'admin soumet le pseudo d'un autre membre, ALORS `core` doit répondre `403 permission_denied`.
- **Pseudo invalide :** SI le pseudo rogné sort de 1 à 32 caractères ou contient un caractère de contrôle, ALORS `core` doit répondre `422 validation_failed`.
- **Pseudo effacé :** QUAND un pseudo `null` est soumis, `core` doit effacer le pseudo de groupe du membre.

Départ et exclusion

- **E03-REQ-20 — Départ :** QUAND un membre soumet `DELETE /spaces/{id}/members/me`, `core` doit supprimer sa ligne `members` et répondre `204`.
- **E03-REQ-21 — Exclusion :** QUAND l'admin soumet `DELETE /spaces/{id}/members/{user_id}` pour un membre, `core` doit supprimer sa ligne `members` et répondre `204`.
- **Livraison du départ :** QUAND `core` a commité un départ ou une exclusion, `core` doit livrer `member.left` aux membres restants.
- **Fin d'accès :** QUAND `core` a commité un départ ou une exclusion, `core` doit livrer `space.removed` au membre parti, en dernière livraison de cet espace.
- **Accès perdu :** QUAND un ancien membre appelle une route de l'espace ou de sa conversation, `core` doit répondre `404 not_found`.
- **E03-REQ-22 — Exclusion réservée :** SI un membre autre que l'admin exclut un membre, ALORS `core` doit répondre `403 permission_denied`.
- **Exclusion de soi :** SI l'admin s'exclut par `DELETE …/members/{son id}`, ALORS `core` doit répondre `422 cannot_target_self`.
- **E03-REQ-23 — Messages gardés :** QUAND un membre part ou est exclu, `core` doit garder ses messages dans la conversation du groupe.
- **E03-REQ-37 — Journal de l'exclusion :** QUAND `core` exclut un membre, `core` doit insérer une ligne `member.excluded` avec `target_user_id` dans la transaction de l'exclusion.
- **Départ hors journal :** QUAND un membre part, `core` doit laisser `audit_log` inchangé.

Admin

- **E03-REQ-24 — Transfert :** QUAND l'admin soumet `PUT /groups/{id}/admin` avec un membre, `core` doit faire de ce membre le seul `admin_id` et livrer `space.updated` à chaque membre.
- **E03-REQ-37 — Journal du transfert :** QUAND `core` transfère le rôle d'admin, `core` doit insérer une ligne `admin.transferred` avec `target_user_id` dans la transaction.
- **Transfert vers un non-membre :** SI `user_id` n'est pas membre du groupe, ALORS `core` doit répondre `404 not_found`.
- **E03-REQ-25 — Succession :** QUAND l'admin part, `core` doit donner le rôle au `successor_id` fourni, sinon au membre au `joined_at` le plus ancien, puis au plus petit `user_id`.
- **Successeur invalide :** SI `successor_id` n'est pas membre du groupe, ALORS `core` doit répondre `422 validation_failed`.
- **Succession hors journal :** QUAND `core` désigne un successeur, `core` doit laisser `audit_log` inchangé.
- **Livraison de la succession :** QUAND `core` a commité une succession, `core` doit livrer `space.updated` aux membres restants.
- **E03-REQ-26 — Dernier membre :** QUAND le dernier membre part, `core` doit supprimer l'espace, son groupe, sa conversation, ses messages et ses positions de lecture.
- **E03-REQ-39 — Journal gardé :** QUAND `core` supprime un groupe, `core` doit garder ses lignes `audit_log`.

Membres et présence

- **E03-REQ-40 — Liste des membres :** QUAND un membre appelle `GET /spaces/{id}/members`, `core` doit rendre chaque membre avec pseudo du compte, pseudo de groupe, `is_admin` et présence.
- **Présence demandée :** QUAND `core` répond à `GET /spaces/{id}/members`, `core` doit lire la présence par `rpc.gateway.presence.query`, avec un délai de 500 ms.
- **Présence absente :** SI `gateway` ne répond pas dans le délai, ALORS `core` doit rendre `presence` à `null`.
- **E01-REQ-33 — Présence aux co-membres :** QUAND l'état affiché d'un utilisateur change, `core` doit livrer `presence.updated` une seule fois à chaque ami et à chaque co-membre de groupe.
- **E01-REQ-31 — Invisible :** PENDANT QU'un membre a choisi l'état hors ligne, `core` doit le montrer `offline` à ses co-membres.
- **E01-REQ-45 — Présence cachée :** SI un utilisateur n'a avec un autre ni amitié ni groupe commun, ALORS `core` doit lui taire la présence de cet autre.

## Invariants & Boundaries

- Binding invariants: `INV-1` (autorisation côté backend), `INV-2` (lecture réservée), `INV-8` (journal d'audit) ; AD-38, AD-39, AD-40, AD-42, AD-44, AD-45.
- Must not change: présence entre amis (E01, E02) ; chemin d'envoi de la story 1 ; lignes `message.removed` de la story 2.
- Hors story : libération des images d'un groupe supprimé (story 4) ; effets de la suppression d'un compte (story 5) ; messages système, exclus par le porteur du produit le 2026-12-11.

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E03-REQ-08 | l'admin ajoute D, ami | `201` ; `member.updated` à tous, D compris ; `space.updated` à D | `cargo test -p core` |
| E03-REQ-04, E03-REQ-05 | ajout d'un non-ami ; d'un ami devenu bloqué | `403 member_add_refused`, même corps | `cargo test -p core` |
| E03-REQ-06 | deux ajouts concurrents dans un groupe de 9 membres | un `201`, un `409 space_full` | `cargo test -p core` |
| E03-REQ-07 | ajout d'un membre | `409 already_member` | `cargo test -p core` |
| E03-REQ-10 | `admin_only`, B ajoute un ami | `403 permission_denied` | `cargo test -p core` |
| E03-REQ-09 | l'admin passe à `all_members`, B ajoute un ami | `201` | `cargo test -p core` |
| E03-REQ-16 | B soumet `PATCH /groups/{id}` | `403 permission_denied` | `cargo test -p core` |
| E03-REQ-11 | D ajouté lit `/messages` | messages antérieurs à son ajout | `cargo test -p core` |
| E03-REQ-17, E03-REQ-18, E03-REQ-19 | B règle son pseudo ; l'admin celui de C ; B celui de C | `200` ; `200` ; `403 permission_denied` | `cargo test -p core` |
| E03-REQ-21, E03-REQ-37 | l'admin exclut C | `204` ; `member.left` aux restants ; `space.removed` à C ; une ligne `member.excluded` | `cargo test -p core` |
| INV-2 | C, exclu, lit la conversation | `404 not_found` ; ses messages restent | `cargo test -p core` |
| E03-REQ-22 | B exclut C | `403 permission_denied` ; aucune ligne | `cargo test -p core` |
| Concurrence | exclusion de C et envoi de C concurrents | soit le message existe et C l'a reçu, soit `404` | `cargo test -p core` |
| E03-REQ-24 | l'admin transfère à B | `200` ; `admin_id` = B ; une ligne `admin.transferred` | `cargo test -p core` |
| E03-REQ-25 | l'admin part sans successeur | membre le plus ancien admin ; aucune ligne d'audit | `cargo test -p core` |
| Successeur invalide | `successor_id` non membre | `422 validation_failed` | `cargo test -p core` |
| E03-REQ-26, E03-REQ-39 | départ concurrent des deux derniers membres | groupe supprimé ; aucune ligne orpheline ; lignes d'audit gardées | `cargo test -p core` |
| E03-REQ-40 | `GET /members` ; `gateway` muet | pseudo, `is_admin`, présence ; `presence` `null` | `cargo test -p core` |
| E01-REQ-33 | co-membre non ami change d'état | un seul `presence.updated` | `cargo test -p core` |
| E01-REQ-31 | membre invisible | `offline` chez ses co-membres | `cargo test -p core` |
| E01-REQ-45 | ancien co-membre non ami | aucun `presence.updated` | `cargo test -p core` |

Verify: sur la pile `compose`, avec `curl` et `websocat` : avec `admin_only`, B ajoute D et reçoit `403 permission_denied` ; l'admin ajoute D, qui lit tout l'historique ; l'admin exclut C, C reçoit `space.removed` puis `404` ; l'admin part, le plus ancien membre devient admin ; un co-membre non ami reçoit `presence.updated`. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-groupes-prives/epic-groupes-prives.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md (AD-38, AD-39, AD-40, AD-42, AD-44, AD-45), sections Data schema and migrations, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml, sections http.core, types, limits, websocket

## Notes

- Vérification au-delà des critères (risque élevé) : aucun interblocage entre ajout, exclusion et envoi concurrents sur le même groupe, test répété 50 fois.
