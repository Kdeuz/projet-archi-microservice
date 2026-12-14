---
id: 1
type: story
title: "Backend : rôles et droits dans un serveur"
parent: epic-droits-et-moderation-manuelle
covers: [E05-REQ-01, E05-REQ-02, E05-REQ-04, E05-REQ-05, E05-REQ-06, E05-REQ-07, E05-REQ-08, E05-REQ-09, E05-REQ-10, E05-REQ-11, E05-REQ-12, E05-REQ-13, E05-REQ-14, E05-REQ-15, E05-REQ-16, E05-REQ-17, E05-REQ-21, E05-REQ-22, E05-REQ-23, E05-REQ-24, E05-REQ-25, E05-REQ-66]
okrs: []
invariants: [INV-1, INV-2, INV-8]
context: [docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/contract.yaml, docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md, docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml]
after: ["4.5", "3.5"]
refined: true
hitl: false
risk: high
---

# Backend : rôles et droits dans un serveur

## Description

`core` gagne le calcul des droits effectifs et du rang d'un membre, et chaque route privilégiée d'un serveur passe par lui. Un gestionnaire des rôles crée, règle, supprime et attribue des rôles et accorde des droits en propre ; le propriétaire réordonne les rôles et règle les droits par défaut. Le droit d'inviter remplace la règle de E04 « tout membre invite », gardée par la valeur par défaut.

## Requirements

Droits, routes, codes, valeurs : [contract.yaml](../arch-epic-droits-et-moderation-manuelle/contract.yaml) (`permissions`, `errors`, `limits`, `http.core` `/servers/{id}/roles…`, `/servers/{id}/default-permissions`, `/spaces/{id}/members/{user_id}/roles` et `…/permissions`, `changed_by_e05`, `types.role`, `types.space`, `types.member`). Migration `0020_roles` : [arch-epic, Data schema and migrations](../arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md#data-schema-and-migrations). Calcul des droits et hiérarchie : [arch-epic, Component and state flows](../arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md#component-and-state-flows), AD-58, AD-59, AD-65.

Calcul des droits

- **E05-REQ-01 — Huit droits :** `core` doit refuser par `422 validation_failed` toute valeur de droit hors de la liste `permissions`, et la base doit la refuser par `CHECK`.
- **E05-REQ-02 — Droits en serveur :** QUAND `core` calcule les droits d'un membre de serveur, `core` doit unir `default_permissions`, les droits de ses rôles et ses droits en propre.
- **Rang en serveur :** QUAND `core` calcule le rang d'un membre de serveur, `core` doit rendre la plus haute position de ses rôles ; sans rôle, 1 avec un droit en propre, 0 sinon.
- **E05-REQ-04 — Sommet :** QUAND `core` calcule les droits du propriétaire, `core` doit rendre les huit droits et un rang sommet.
- **E05-REQ-05 — Action sans droit :** SI un membre appelle une route privilégiée sans le droit qu'elle demande, ALORS `core` doit répondre `403 permission_denied` sans écriture.
- **Calcul sous verrou (INV-1) :** QUAND une route privilégiée vérifie un droit, `core` doit le lire sous le verrou d'espace de la route (AD-39, AD-58).
- **Serveur d'autrui (INV-2) :** SI un non-membre appelle une route de cette story, ALORS `core` doit répondre `404 not_found` avant tout contrôle de droit.

Droits par défaut et invitation

- **E05-REQ-07 — Règle de E04 gardée :** QUAND la migration `0020_roles` s'applique, `core` doit donner `{invite_members}` à `default_permissions` de chaque serveur, existant ou nouveau.
- **E05-REQ-06 — Droits par défaut :** QUAND le propriétaire soumet `PATCH /servers/{id}/default-permissions`, `core` doit remplacer `default_permissions` et répondre `200` avec l'espace.
- **Défaut réservé :** SI un autre membre que le propriétaire soumet `PATCH /servers/{id}/default-permissions`, ALORS `core` doit répondre `403 permission_denied`.
- **E05-REQ-08 — Inviter par droit :** SI un membre sans `invite_members` crée un lien d'invitation ou ajoute un ami au serveur, ALORS `core` doit répondre `403 permission_denied`.

Rôles

- **E05-REQ-10 — Création d'un rôle :** QUAND un détenteur de `manage_roles` soumet `POST /servers/{id}/roles`, `core` doit créer le rôle en position 1, décaler les autres et répondre `201`.
- **Nom d'un rôle :** SI le nom coupé de ses blancs compte moins de 1 ou plus de 100 scalaires Unicode, ou un caractère de contrôle, ALORS `core` doit répondre `422 validation_failed`.
- **E05-REQ-11 — Plafond de rôles :** SI un serveur compte déjà 50 rôles, ALORS `core` doit refuser la création par `409 roles_full`.
- **Noms répétés :** QUAND deux rôles d'un serveur portent le même nom, `core` doit accepter les deux.
- **Liste des rôles :** QUAND un membre appelle `GET /servers/{id}/roles`, `core` doit rendre chaque rôle du serveur avec sa position et ses droits.
- **E05-REQ-12 — Réglage d'un rôle :** QUAND un détenteur de `manage_roles` soumet `PATCH` ou `DELETE /servers/{id}/roles/{role_id}`, `core` doit appliquer le changement.
- **Suppression d'un rôle :** QUAND `core` supprime un rôle, `core` doit le retirer de chaque membre et refermer les positions sans trou.
- **E05-REQ-13 — Ordre des rôles :** QUAND le propriétaire soumet `PUT /servers/{id}/roles/order` avec chaque rôle une fois, `core` doit réécrire les positions dans cet ordre et répondre `200`.
- **E05-REQ-14 — Ordre périmé :** SI la liste soumise ne contient pas exactement les rôles courants, ALORS `core` doit répondre `409 roles_outdated` sans changer aucune position.
- **Ordre réservé :** SI un autre membre que le propriétaire soumet `PUT /servers/{id}/roles/order`, ALORS `core` doit répondre `403 permission_denied`.
- **E05-REQ-15 — Attribution :** QUAND un détenteur de `manage_roles` soumet `PUT /spaces/{id}/members/{user_id}/roles`, `core` doit remplacer les rôles du membre et répondre `200` avec le membre.
- **Rôle d'autrui :** SI la liste d'attribution contient un rôle d'un autre serveur, ALORS `core` doit répondre `422 validation_failed`.
- **E05-REQ-16 — Rôles livrés :** QUAND `core` a commité un changement de rôles ou de leur ordre, `core` doit livrer `server.roles.updated` avec la liste complète à chaque membre.

Droits en propre

- **E05-REQ-17 — En propre, serveur :** QUAND un détenteur de `manage_roles` soumet `PUT /spaces/{id}/members/{user_id}/permissions` dans un serveur, `core` doit remplacer les droits en propre du membre.
- **E05-REQ-09 — Droits visibles :** QUAND `core` a commité un changement qui modifie les droits effectifs d'un membre, `core` doit lui livrer `space.updated` avec `my_permissions` et `my_rank`.
- **Membre étendu :** QUAND `core` rend un membre, `core` doit y joindre `role_ids` et `permissions` (AD-65) ; la story 4 ajoute `muted_until`.

Hiérarchie

- **E05-REQ-21 — Rang supérieur :** SI un acteur hors sommet règle les rôles ou les droits en propre d'un membre de rang égal ou supérieur, ALORS `core` doit répondre `403 permission_denied`.
- **E05-REQ-22 — Sommet intouchable :** SI un acteur règle les rôles ou les droits en propre du propriétaire, ALORS `core` doit répondre `403 permission_denied`.
- **E05-REQ-23 — Rôle inférieur :** SI un acteur hors sommet règle, attribue, retire ou supprime un rôle de position égale ou supérieure à son rang, ALORS `core` doit répondre `403 permission_denied`.
- **E05-REQ-24 — Droits détenus :** SI un acteur donne à un rôle ou à un membre un droit qu'il ne détient pas, ALORS `core` doit répondre `403 permission_denied`.
- **E05-REQ-25 — Soi-même :** SI un acteur règle ses propres rôles ou droits en propre, ALORS `core` doit répondre `422 cannot_target_self`, avant le contrôle du sommet.

Journal

- **E05-REQ-66 — Action journalisée (INV-8) :** QUAND une action de cette story aboutit, `core` doit écrire sa ligne au journal dans la même transaction.
- **Actions de la story :** `core` doit écrire `role.created`, `role.updated`, `role.deleted`, `roles.reordered`, `member.roles_changed`, `member.permissions_changed` et `server.permissions_changed`, avec les `details` de `audit_details`.

## Invariants & Boundaries

- Binding invariants: `INV-1` (autorisation côté backend : `permissions::effective` sous le verrou d'espace), `INV-2` (non-membre : `404` avant tout contrôle), `INV-8` (journal dans la transaction) ; AD-58, AD-59, AD-64, AD-65.
- Must not change: actions réservées au propriétaire par AD-46 (réglages, organisation, transfert, suppression) ; ordre des verrous de E03 et E04 ; tests de E04 sur les liens d'invitation, verts sans changement avec `default_permissions` par défaut.
- Hors story : droits en propre dans un groupe (story 2) ; salons privés (story 3) ; sanctions (story 4) ; retrait par droit (story 5) ; lecture du journal (story 6).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E05-REQ-02 | C sans rôle ; défaut `{invite_members}` ; rôle avec `mute_members` ; `view_audit_log` en propre | `my_permissions` = union des trois | `cargo test -p core` |
| E05-REQ-04 | A, propriétaire, sans rôle | huit droits ; `my_rank` `null` | `cargo test -p core` |
| Nom d'un rôle | nom vide, 101 scalaires, caractère de contrôle ; deux rôles « modo » | `422` trois fois ; `201` deux fois | `cargo test -p core` |
| E05-REQ-25, précédence | A règle ses propres rôles | `422 cannot_target_self` | `cargo test -p core` |
| E05-REQ-07 | serveur créé avant `0020`, puis un nouveau | `default_permissions` = `{invite_members}` pour les deux | `cargo test -p core` |
| E05-REQ-10, E05-REQ-16 | A crée « modo » puis « admin » | `201` ; « admin » en position 1, « modo » en 2 ; `server.roles.updated` à chaque membre | `cargo test -p core` |
| E05-REQ-11 | 51e rôle | `409 roles_full` | `cargo test -p core` |
| E05-REQ-01 | droit `fly` dans un rôle | `422 validation_failed` | `cargo test -p core` |
| E05-REQ-05 | C, sans `manage_roles`, crée un rôle | `403 permission_denied` ; aucun rôle créé | `cargo test -p core` |
| E05-REQ-15, E05-REQ-09 | A attribue « modo » (`kick_members`) à B | `200` ; B reçoit `space.updated` avec `kick_members` et `my_rank` | `cargo test -p core` |
| E05-REQ-13, E05-REQ-14 | ordre complet, puis ordre sans un rôle | `200` ; puis `409 roles_outdated`, positions inchangées | `cargo test -p core` |
| E05-REQ-21, E05-REQ-23 | B, rang 2, attribue un rôle de position 2 à C, ou règle les rôles d'un membre de rang 2 | `403 permission_denied` | `cargo test -p core` |
| E05-REQ-24 | B, avec `manage_roles` sans `ban_members`, crée un rôle avec `ban_members` | `403 permission_denied` | `cargo test -p core` |
| E05-REQ-22, E05-REQ-25 | B règle les rôles de A ; B règle les siens | `403` ; `422 cannot_target_self` | `cargo test -p core` |
| E05-REQ-06, E05-REQ-08 | A retire `invite_members` des défauts ; C crée un lien ; C ajoute un ami | `403 permission_denied` deux fois | `cargo test -p core` |
| E05-REQ-17 | A accorde `invite_members` en propre à C | `200` ; C crée un lien, `201` ; C a `my_rank` = 1 | `cargo test -p core` |
| E05-REQ-12 | A supprime « modo » | `204` ; B n'a plus le rôle ; positions sans trou | `cargo test -p core` |
| E05-REQ-66 | chaque action de la story | une ligne par action, dans la transaction ; aucun nom dans `details` | `cargo test -p core` |
| INV-2 | non-membre liste les rôles | `404 not_found` | `cargo test -p core` |

Verify: sur la pile `compose`, avec `curl` et `websocat` : A, propriétaire, crée le rôle « modo » avec `kick_members` et l'attribue à B ; chaque membre reçoit `server.roles.updated`, B reçoit `space.updated` avec `my_rank` = 1 ; B crée un rôle et reçoit `403 permission_denied` ; A retire `invite_members` des droits par défaut, C crée un lien et reçoit `403`. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/epic-droits-et-moderation-manuelle.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md (AD-58, AD-59, AD-64, AD-65), sections Data schema and migrations, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/contract.yaml, sections permissions, http.core, types
- architecture — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md (AD-46, AD-48)

## Notes

- Vérification au-delà des critères (risque élevé) : deux réordonnancements concurrents et une création concurrente ne laissent ni position en double ni trou, test répété 50 fois.
