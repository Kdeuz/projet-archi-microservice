---
id: 2
type: story
title: "Backend : réponses citées et mentions"
parent: epic-messages-enrichis
covers: [E06-REQ-07, E06-REQ-08, E06-REQ-21, E06-REQ-22, E06-REQ-23, E06-REQ-24, E06-REQ-25, E06-REQ-26, E06-REQ-27, E06-REQ-28, E06-REQ-29, E06-REQ-30, E06-REQ-31, E06-REQ-32, E06-REQ-33]
invariants: [INV-1, INV-2, INV-7]
context: [docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/contract.yaml, docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/arch-epic-messages-enrichis.md, docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/contract.yaml]
after: [1]
refined: true
hitl: false
risk: medium
---

# Backend : réponses citées et mentions

## Description

Un membre répond en citant un message de la même conversation ; la citation se calcule à la lecture et suit l'état du message cité. `core` lit à l'envoi et à l'édition les jetons `<@user_id>`, `<@&role_id>` et `@everyone` hors du code, et retient les seules cibles permises. Le droit `mention_everyone` s'ajoute aux huit droits de E05. Migration `0025_replies_and_mentions`.

## Requirements

Corps et codes : [contract.yaml](../arch-epic-messages-enrichis/contract.yaml) (`http.core` `POST …/messages`, `PATCH …/messages/{message_id}` ; `types.message.reply_to`, `mentions` ; `mentions` ; `enums.permission` ; `limits`). Règles : [arch-epic](../arch-epic-messages-enrichis/arch-epic-messages-enrichis.md#component-and-state-flows), AD-71, AD-72, AD-78.

Réponses citées

- **E06-REQ-21 — Répondre :** QUAND un membre envoie un message avec `reply_to_id` d'un message de la même conversation, `core` doit enregistrer le lien et rendre `reply_to`.
- **E06-REQ-22 — Autre conversation :** SI `reply_to_id` vise un message d'une autre conversation ou inconnu, ALORS `core` doit répondre `422 validation_failed`.
- **E06-REQ-07 — Message effacé :** SI `reply_to_id` vise un message `deleted` ou `removed`, ALORS `core` doit répondre `409 message_deleted` ou `409 message_removed`.
- **E06-REQ-23 — Citation effacée (INV-7) :** QUAND le message cité est `deleted` ou `removed`, `core` doit rendre `reply_to` avec son état et `content` à `null`.
- **E06-REQ-24 — Extrait :** `core` doit couper `reply_to.content` à 200 valeurs scalaires.
- **Lien stable :** QUAND un auteur édite une réponse, `core` doit garder `reply_to_id`.

Mentions

- **E06-REQ-25 — Mention d'un membre :** QUAND le contenu porte `<@user_id>` d'un utilisateur qui lit la conversation, `core` doit l'écrire dans `mention_user_ids`.
- **E06-REQ-26 — Mention hors accès (INV-2) :** SI l'utilisateur mentionné ne lit pas la conversation ou le salon, ALORS `core` doit l'omettre de `mentions` et accepter l'envoi.
- **E06-REQ-27 — Mention d'un rôle :** QUAND un détenteur de `mention_everyone` écrit `<@&role_id>` d'un rôle du serveur dans un salon, `core` doit l'écrire dans `mention_role_ids`.
- **E06-REQ-28 — Mention de tous :** QUAND un détenteur de `mention_everyone` écrit `@everyone` dans un groupe ou un salon, `core` doit poser `mention_everyone` à vrai.
- **E06-REQ-29 — Mention sans droit :** SI l'auteur n'a pas `mention_everyone`, ALORS `core` doit omettre rôles et `@everyone` de `mentions` et accepter l'envoi.
- **MP :** SI un message de MP porte `@everyone` ou `<@&role_id>`, ALORS `core` doit les omettre de `mentions`.
- **E06-REQ-30 — Plafond de mentions :** SI les cibles retenues dépassent 20 identifiants distincts, ALORS `core` doit répondre `422 validation_failed` sur `content`.
- **E06-REQ-31 — Mention dans le code :** `core` doit ignorer un jeton dans un span ou un bloc de code.
- **E06-REQ-32 — Mentions éditées :** QUAND un auteur édite un message, `core` doit recalculer `mention_*` dans la transaction de l'édition.
- **Coût (AD-78) :** QUAND un message ne porte ni jeton ni `reply_to_id`, `core` doit n'ajouter aucune requête à l'envoi.

Droit `mention_everyone`

- **E06-REQ-33 — Neuvième droit :** `core` doit accepter `mention_everyone` dans les droits par défaut, les rôles et les droits en propre d'un serveur ou d'un groupe.
- **Défaut :** QUAND un serveur est créé, `core` doit lui donner des droits par défaut sans `mention_everyone`.
- **Droits effectifs :** QUAND un membre détient `mention_everyone`, `core` doit le porter dans `my_permissions`.

Effacement

- **E06-REQ-08 — Effacement (INV-7) :** QUAND un message est supprimé ou retiré, `core` doit vider ses `mention_*` dans la même transaction.

## Invariants & Boundaries

- Binding invariants: `INV-1` (droit relu par `core`), `INV-2` (mention retenue pour un lecteur seul), `INV-7` (citation lue à l'état courant) ; AD-58, AD-71, AD-72, AD-78.
- Must not change: hiérarchie et rang de E05 (ADR-0007) ; corps des requêtes de E02 hors champs ajoutés.
- Hors story : notification de mention (E08) ; rendu des mentions et des citations (story 8).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E06-REQ-21, E06-REQ-24 | A répond à un message de B de 300 caractères | `201` ; `reply_to.content` de 200 valeurs scalaires | `cargo test -p core` |
| E06-REQ-22 | `reply_to_id` d'une autre conversation | `422 validation_failed` | `cargo test -p core` |
| E06-REQ-07 | réponse à un message `deleted` | `409 message_deleted` | `cargo test -p core` |
| E06-REQ-23 | B supprime le message cité | historique : `reply_to.state` = `deleted`, `content` `null` | `cargo test -p core` |
| E06-REQ-25, E06-REQ-26 | A mentionne B (lecteur) et C (sans accès au salon privé) | `mentions.user_ids` = [B] ; `201` | `cargo test -p core` |
| E06-REQ-27, E06-REQ-28 | B, avec `mention_everyone`, écrit `<@&modo>` et `@everyone` | `role_ids` = [modo] ; `everyone` vrai | `cargo test -p core` |
| E06-REQ-29 | C, sans le droit, écrit `@everyone` | `everyone` faux ; `201` | `cargo test -p core` |
| E06-REQ-30 | 21 cibles retenues | `422 validation_failed` | `cargo test -p core` |
| E06-REQ-31 | jeton dans un span et dans un bloc de code | aucune mention | `cargo test -p core` |
| E06-REQ-32 | édition qui retire la mention de B | `user_ids` vide | `cargo test -p core` |
| E06-REQ-33 | défaut d'un nouveau serveur ; rôle avec `mention_everyone` | `{invite_members}` ; `my_permissions` le porte | `cargo test -p core` |
| E06-REQ-08 | retrait d'un message qui mentionne | `mention_*` vides | `cargo test -p core` |

Verify: sur la pile `compose`, avec `curl` : A répond à un message de B, `reply_to` porte l'extrait ; B supprime son message, `reply_to.content` devient `null` ; dans un salon privé, A mentionne C sans accès, `mentions.user_ids` vide, `201` ; B, sans `mention_everyone`, envoie `@everyone`, non retenu ; le propriétaire accorde `mention_everyone` à B, `@everyone` et `<@&role_id>` sont retenus. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-messages-enrichis/epic-messages-enrichis.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/arch-epic-messages-enrichis.md (AD-71, AD-72, AD-78), sections Data schema and migrations, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/contract.yaml, sections http.core, mentions, enums.permission
- architecture — docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md (AD-58, AD-60)
