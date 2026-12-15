---
id: 4
type: story
title: "Backend : membres, présence et propriétaire"
parent: epic-serveurs-et-salons
covers: [E04-REQ-41, E04-REQ-45, E04-REQ-46, E04-REQ-47, E04-REQ-48, E04-REQ-49, E04-REQ-50, E04-REQ-51, E04-REQ-52, E04-REQ-53, E04-REQ-54, E04-REQ-55, E01-REQ-31, E01-REQ-33, E01-REQ-45]
okrs: []
invariants: [INV-1, INV-2, INV-8]
context: [docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml, docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md, docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml]
after: [3]
refined: true
hitl: false
risk: high
---

# Backend : membres, présence et propriétaire

## Description

Les membres d'un serveur se voient avec leur pseudo et leur présence, règlent leur pseudo et partent ; le lien d'un créateur parti reste valide. Le propriétaire règle tout pseudo et transfère son rôle, et le transfert entre au journal d'audit. Le propriétaire ne part pas, et personne n'exclut avant E05.

## Requirements

Routes et codes : [contract.yaml](../arch-epic-serveurs-et-salons/contract.yaml) (`http.core` `PUT /servers/{id}/owner`, `changed_by_e04`, `types.member`, `enums.audit_action`, `websocket`) et [contrat de E03](../../epic-groupes-prives/arch-epic-groupes-prives/contract.yaml) (routes `/spaces/{id}/members…`, `limits.nickname`). Migration `0019_audit_log_owner` : [arch-epic, Data schema and migrations](../arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md#data-schema-and-migrations). Vie d'un membre, transfert, signaux : [arch-epic, Component and state flows](../arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md#component-and-state-flows).

Membres et présence

- **E04-REQ-45 — Liste des membres :** QUAND un membre appelle `GET /spaces/{id}/members` d'un serveur, `core` doit rendre chaque membre avec pseudo du compte, pseudo de serveur, `is_owner` et présence.
- **Taille de la liste :** QUAND un serveur compte 1 000 membres, `core` doit rendre les 1 000 membres en une réponse, sans pagination.
- **Présence absente :** SI `gateway` ne répond pas dans le délai de `rpc.gateway.presence.query`, ALORS `core` doit rendre `presence` à `null`.
- **E01-REQ-33 — Présence aux co-membres :** QUAND l'état affiché d'un utilisateur change, `core` doit livrer `presence.updated` une seule fois à chaque ami et à chaque co-membre de groupe ou de serveur.
- **E01-REQ-31 — Invisible :** PENDANT QU'un membre a choisi l'état hors ligne, `core` doit le montrer `offline` à ses co-membres de serveur.
- **E01-REQ-45 — Présence cachée :** SI un utilisateur n'a avec un autre ni amitié, ni groupe, ni serveur commun, ALORS `core` doit lui taire la présence de cet autre.

Pseudo

- **E04-REQ-46 — Pseudo :** QUAND un membre soumet `PUT …/members/{son id}/nickname` dans un serveur, `core` doit enregistrer ce pseudo et livrer `member.updated` à chaque membre.
- **E04-REQ-47 — Pseudo par le propriétaire :** QUAND le propriétaire soumet le pseudo d'un autre membre, `core` doit enregistrer ce pseudo et livrer `member.updated` à chaque membre.
- **E04-REQ-48 — Pseudo d'autrui :** SI un membre autre que le propriétaire soumet le pseudo d'un autre membre, ALORS `core` doit répondre `403 permission_denied`.

Départ et exclusion

- **E04-REQ-49 — Départ :** QUAND un membre autre que le propriétaire soumet `DELETE /spaces/{id}/members/me`, `core` doit supprimer sa ligne `members` et répondre `204`.
- **Livraison du départ :** QUAND `core` a commité un départ, `core` doit livrer `member.left` aux membres restants et `space.removed` au membre parti.
- **Successeur ignoré :** QUAND un membre d'un serveur part avec `successor_id`, `core` doit ignorer ce paramètre.
- **E04-REQ-50 — Propriétaire retenu :** SI le propriétaire soumet `DELETE /spaces/{id}/members/me`, ALORS `core` doit répondre `409 owner_cannot_leave` sans rien changer.
- **E04-REQ-51 — Messages gardés :** QUAND un membre quitte le serveur, `core` doit garder ses messages dans les salons.
- **Accès perdu :** QUAND un ancien membre appelle une route du serveur ou d'un salon, `core` doit répondre `404 not_found`.
- **E04-REQ-52 — Liens gardés :** QUAND le créateur d'un lien quitte le serveur, `core` doit garder ce lien acceptable par un non-membre.
- **Révocation après départ :** QUAND le créateur d'un lien a quitté le serveur, `core` doit laisser le seul propriétaire révoquer ce lien.
- **E04-REQ-53 — Exclusion fermée :** SI un utilisateur soumet `DELETE /spaces/{id}/members/{user_id}` dans un serveur, ALORS `core` doit répondre `403 permission_denied`. Remplacée par E05 : l'exclusion d'un serveur est ouverte au droit `kick_members` et à la hiérarchie des rangs (contrat E05, `DELETE /spaces/{id}/members/{user_id}`).

Propriétaire

- **E04-REQ-54 — Transfert :** QUAND le propriétaire soumet `PUT /servers/{id}/owner` avec un membre, `core` doit faire de ce membre le seul `owner_id` et livrer `space.updated` à chaque membre.
- **E04-REQ-55 — Journal du transfert :** QUAND `core` transfère le rôle de propriétaire, `core` doit insérer une ligne `owner.transferred` avec `target_user_id` dans la transaction du transfert.
- **Transfert vers soi :** QUAND le propriétaire se nomme lui-même, `core` doit répondre `200` sans écriture.
- **Transfert vers un non-membre :** SI `user_id` n'est pas membre du serveur, ALORS `core` doit répondre `404 not_found`.
- **E04-REQ-41 — Transfert réservé :** SI un membre autre que le propriétaire soumet `PUT /servers/{id}/owner`, ALORS `core` doit répondre `403 permission_denied`.

## Invariants & Boundaries

- Binding invariants: `INV-1` (autorisation côté backend), `INV-2` (lecture réservée), `INV-8` (journal d'audit) ; AD-42, AD-46, AD-48, AD-50.
- Must not change: membres, départ, exclusion et succession des groupes de E03 ; présence entre amis (E01, E02).
- Hors story : succession à la suppression du compte du propriétaire (story 5) ; exclusion et bannissement (E05).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E04-REQ-45 | B appelle `GET /members` ; `gateway` muet | pseudos, `is_owner` vrai pour A seul, présence ; `presence` `null` | `cargo test -p core` |
| E01-REQ-33 | co-membre de serveur non ami change d'état | un seul `presence.updated`, même avec un groupe commun | `cargo test -p core` |
| E01-REQ-31 | membre invisible | `offline` chez ses co-membres | `cargo test -p core` |
| E01-REQ-45 | ancien co-membre non ami | aucun `presence.updated` | `cargo test -p core` |
| E04-REQ-46, E04-REQ-47, E04-REQ-48 | B règle son pseudo ; A celui de C ; B celui de C | `200` ; `200` ; `403 permission_denied` | `cargo test -p core` |
| E04-REQ-49, E04-REQ-51 | C part | `204` ; `member.left` aux restants ; `space.removed` à C ; messages de C gardés | `cargo test -p core` |
| Accès perdu | C, parti, lit un salon | `404 not_found` | `cargo test -p core` |
| E04-REQ-50 | A, propriétaire, part | `409 owner_cannot_leave` ; A reste membre | `cargo test -p core` |
| E04-REQ-52 | C crée un lien, part ; D accepte | `201` | `cargo test -p core` |
| Révocation après départ | A révoque le lien de C parti | `204` | `cargo test -p core` |
| E04-REQ-53 | A exclut C | `403 permission_denied` jusqu'à E05 ; depuis E05, régi par `kick_members` | `cargo test -p core` (`tests/sanctions.rs`) |
| E04-REQ-54, E04-REQ-55 | A transfère à B | `200` ; `owner_id` = B ; `space.updated` à chaque membre ; une ligne `owner.transferred` | `cargo test -p core` |
| Transfert vers soi | A se nomme | `200` ; aucune ligne d'audit | `cargo test -p core` |
| Transfert vers un non-membre | A nomme D, non membre | `404 not_found` | `cargo test -p core` |
| E04-REQ-41 | B, non propriétaire, transfère | `403 permission_denied` | `cargo test -p core` |

Verify: sur la pile `compose`, avec `curl` et `websocat` : `GET /spaces/{id}/members` rend `is_owner` et la présence ; un co-membre non ami reçoit `presence.updated` ; A transfère le rôle à B, chaque membre reçoit `space.updated` ; A part ensuite, B part et reçoit `409 owner_cannot_leave` ; B, sans `kick_members` (E05), exclut C et reçoit `403 permission_denied`. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/epic-serveurs-et-salons.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md (AD-46, AD-48, AD-50), sections Data schema and migrations, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml, sections http.core, changed_by_e04, types, enums, websocket
- architecture — docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml, sections http.core, limits

## Notes

- Vérification au-delà des critères (risque élevé) : un transfert et un départ concurrents du même serveur laissent toujours un seul propriétaire, membre du serveur, test répété 50 fois.
- La story 4.1 pose déjà 409 owner_cannot_leave dans members.rs (leave) et son test the_owner_cannot_leave_a_server : à reprendre, pas à refaire.
