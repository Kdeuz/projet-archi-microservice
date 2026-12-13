---
id: 2
type: story
title: "Backend : retrait d'un message et journal d'audit"
parent: epic-groupes-prives
covers: [E03-REQ-33, E03-REQ-34, E03-REQ-35, E03-REQ-36, E03-REQ-37, E03-REQ-38]
okrs: []
invariants: [INV-1, INV-2, INV-7, INV-8]
context: [docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml, docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md]
after: [1]
refined: true
hitl: false
risk: high
---

# Backend : retrait d'un message et journal d'audit

## Description

L'admin retire un message du groupe. Son contenu disparaît de toute lecture ultérieure, chaque membre reçoit le retrait, et l'action entre au journal d'audit dans la même transaction. La story crée la table `audit_log`, que les stories 3 et 5 puis E05 et E09 étendent.

## Requirements

Route et codes : [contract.yaml](../arch-epic-groupes-prives/contract.yaml) (`http.core`, `http.changed_by_e03`, `enums.audit_action`). Migrations `0012_messages_removed` et `0013_audit_log` : [arch-epic, Data schema and migrations](../arch-epic-groupes-prives/arch-epic-groupes-prives.md#data-schema-and-migrations). Flux : [arch-epic, Retrait par l'admin](../arch-epic-groupes-prives/arch-epic-groupes-prives.md#component-and-state-flows).

Retrait

- **E03-REQ-33 — Retrait :** QUAND l'admin soumet `POST …/messages/{message_id}/removal` sur un message `sent` ou `edited`, `core` doit passer ce message à `removed`, mettre `content` à `null` et répondre `204`.
- **Seq du retrait :** QUAND `core` retire un message, `core` doit incrémenter le `seq` de la conversation et le poser en `last_change_seq` du message.
- **E03-REQ-34 — Retrait livré :** QUAND `core` a commité un retrait, `core` doit livrer `message.updated` à l'état `removed`, sans contenu, à chaque membre.
- **Lecture après retrait :** QUAND un membre lit `/messages` ou `/changes` après un retrait, `core` doit rendre ce message à l'état `removed` avec `content` à `null`.
- **Retrait répété :** SI le message est déjà `removed`, ALORS `core` doit répondre `204` sans nouveau `seq` ni nouvelle ligne au journal.
- **Message supprimé :** SI l'auteur a déjà supprimé le message, ALORS `core` doit répondre `409 message_deleted`.
- **E03-REQ-35 — Retrait réservé :** SI un membre autre que l'admin demande le retrait, ALORS `core` doit répondre `403 permission_denied`.
- **Retrait hors groupe :** SI la conversation est un MP, ALORS `core` doit répondre `403 permission_denied`.
- **Non-membre :** SI l'appelant n'est pas membre, ou si le message n'est pas dans la conversation, ALORS `core` doit répondre `404 not_found`.
- **E03-REQ-36 — Message retiré figé :** SI l'auteur édite ou supprime un message `removed`, ALORS `core` doit répondre `409 message_removed`.

Journal d'audit

- **E03-REQ-37 — Journal :** QUAND `core` retire un message, `core` doit insérer une ligne `message.removed` dans `audit_log` dans la transaction du retrait (AD-14).
- **Contenu de la ligne :** QUAND `core` insère une ligne d'audit, `core` doit y poser `space_id`, `actor_kind = user`, `actor_id`, `action` et `target_message_id`.
- **E03-REQ-38 — Journal discret :** QUAND `core` insère une ligne d'audit, `core` doit tenir `details` libre du texte du message, de tout nom, pseudo et identifiant d'utilisateur.
- **Retrait refusé :** SI `core` refuse un retrait, ALORS `core` doit laisser `audit_log` inchangé.
- **Journal sans lien :** `audit_log` ne doit porter aucune clé étrangère.
- **Droits de la base :** Le rôle de `core` doit garder sur `audit_log` les seuls droits `INSERT`, `SELECT` et `UPDATE`.

## Invariants & Boundaries

- Binding invariants: `INV-1` (autorisation côté backend), `INV-2` (lecture réservée), `INV-7` (suppression et retrait effectifs), `INV-8` (journal d'audit) ; AD-14, AD-41, AD-42.
- Must not change: édition et suppression par l'auteur des messages `sent` et `edited` (E02) ; le chemin d'envoi de la story 1.
- Hors story : lignes `member.excluded` et `admin.transferred` (story 3) ; anonymisation du journal (story 5) ; lecture du journal (E05).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E03-REQ-33, E03-REQ-34 | l'admin retire un message de B | `204` ; `message.updated` `removed` à chaque membre ; `seq` + 1 | `cargo test -p core` |
| INV-7 | `/messages` et `/changes` après le retrait | état `removed`, `content` `null` | `cargo test -p core` |
| E03-REQ-37 | même retrait | une ligne `message.removed` avec `target_message_id` | `cargo test -p core` |
| Retrait répété | second retrait du même message | `204` ; toujours une seule ligne ; `seq` inchangé | `cargo test -p core` |
| Message supprimé | retrait d'un message supprimé par B | `409 message_deleted` ; aucune ligne | `cargo test -p core` |
| E03-REQ-35 | B, simple membre, retire | `403 permission_denied` ; aucune ligne | `cargo test -p core` |
| Retrait hors groupe | retrait dans un MP | `403 permission_denied` | `cargo test -p core` |
| INV-2 | un tiers retire | `404 not_found` | `cargo test -p core` |
| E03-REQ-36 | B édite ; B supprime le message retiré | `409 message_removed` | `cargo test -p core` |
| E03-REQ-38 | `details` de la ligne | aucun texte de message, nom, pseudo ni identifiant d'utilisateur | `cargo test -p core` |
| Migration | base avec des MP existants | migrations `0012` et `0013` passent ; messages intacts | `cargo test -p core` |

Verify: sur la pile `compose`, avec `curl` et deux `websocat` : l'admin retire un message de B ; B reçoit `message.updated` à l'état `removed` ; `GET /messages` rend ce message sans contenu ; B qui l'édite reçoit `409 message_removed` ; `psql` montre une ligne `message.removed` dans `audit_log`. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-groupes-prives/epic-groupes-prives.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md (AD-41, AD-42), sections Data schema and migrations, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml, sections http.core, http.changed_by_e03, enums
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md (AD-14)

## Notes

- Decision: 2026-12-11 — le retrait dans un MP répond `403 permission_denied`. Porteur du produit.
- Vérification au-delà des critères (risque élevé) : un retrait dont l'insertion d'audit échoue n'efface rien (transaction annulée).
