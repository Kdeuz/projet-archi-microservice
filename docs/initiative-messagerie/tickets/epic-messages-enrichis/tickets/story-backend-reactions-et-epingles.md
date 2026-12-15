---
id: 1
type: story
title: "Backend : réactions et épingles"
parent: epic-messages-enrichis
covers: [E06-REQ-01, E06-REQ-02, E06-REQ-03, E06-REQ-04, E06-REQ-05, E06-REQ-06, E06-REQ-07, E06-REQ-08, E06-REQ-10, E06-REQ-11, E06-REQ-12, E06-REQ-13, E06-REQ-14, E06-REQ-15, E06-REQ-16, E06-REQ-17, E06-REQ-18, E06-REQ-19, E06-REQ-20]
invariants: [INV-1, INV-2, INV-4, INV-5, INV-7]
context: [docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/contract.yaml, docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/arch-epic-messages-enrichis.md, docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml, docs/veille/messages-enrichis.md]
after: ["2.5", "3.6", "4.6", "5.9"]
refined: true
hitl: false
risk: high
---

# Backend : réactions et épingles

## Description

Un membre réagit à un message par un emoji Unicode et retire sa réaction. Un modérateur épingle et désépingle dans un groupe ou un salon ; chacun des deux participants le fait dans un MP. Chaque changement avance `seq` et part en `message.updated`, avec `reactions[].me` calculé pour chaque destinataire. La story pose le chemin commun des écritures enrichies (AD-68) et l'étape d'effacement de l'état enrichi, que les stories 2 à 6 étendent. Migration `0024_reactions_and_pins`. Crate ajoutée : `emojis` 0.9.1.

## Requirements

Routes et codes : [contract.yaml](../arch-epic-messages-enrichis/contract.yaml) (`http.core` `…/reactions/{emoji}`, `…/pin`, `/pins` ; `types.message` ; `limits`). Schéma : [arch-epic, Data schema and migrations](../arch-epic-messages-enrichis/arch-epic-messages-enrichis.md#data-schema-and-migrations). Chemin et ordre des contrôles : [arch-epic, Component and state flows](../arch-epic-messages-enrichis/arch-epic-messages-enrichis.md#component-and-state-flows), AD-67 à AD-70.

Écriture enrichie

- **E06-REQ-04 — Hors accès (INV-2) :** SI l'appelant ne lit pas la conversation ou le salon, ALORS `core` doit répondre `404 not_found` à une réaction ou une épingle.
- **E06-REQ-05 — Muet :** SI l'appelant est muet dans l'espace, ALORS `core` doit répondre `403 member_muted` avec `muted_until`.
- **E06-REQ-06 — MP sans amitié (INV-5) :** SI l'amitié des deux participants d'un MP n'est pas acceptée, ALORS `core` doit répondre `403 dm_refused`.
- **E06-REQ-07 — Message effacé :** SI le message visé est `deleted` ou `removed`, ALORS `core` doit répondre `409 message_deleted` ou `409 message_removed`.
- **Ordre des contrôles :** `core` doit appliquer l'ordre accès, muet, amitié, droit, état du message, forme, plafond, du contrat (`http.changed_by_e06`).
- **E06-REQ-01 — État porté (INV-4) :** QUAND une réaction ou une épingle change, `core` doit avancer `seq`, réécrire `last_change_seq` du message et livrer `message.updated` après le commit.
- **E06-REQ-03 — Propre au lecteur :** QUAND `core` livre ou rend un message, `core` doit calculer `reactions[].me` pour chaque destinataire ou pour l'appelant.
- **E06-REQ-02 — Rattrapage :** QUAND un client appelle `/changes` après une réaction manquée, `core` doit rendre le message avec ses réactions.
- **Message JSON :** `core` doit porter `reactions` et `pinned_at` dans chaque message rendu par l'historique, `/changes`, l'envoi et la livraison.

Réactions

- **E06-REQ-10 — Réagir :** QUAND un lecteur soumet `PUT …/reactions/{emoji}` avec un emoji Unicode, `core` doit ajouter sa réaction et répondre `200` avec le message.
- **E06-REQ-11 — Retirer :** QUAND un membre soumet `DELETE …/reactions/{emoji}`, `core` doit retirer sa seule réaction.
- **E06-REQ-12 — Emoji invalide :** SI `{emoji}` n'est pas un seul emoji reconnu par `emojis`, ALORS `core` doit répondre `422 validation_failed`.
- **E06-REQ-13 — Une par emoji :** `core` doit garder au plus une ligne par `(message_id, user_id, emoji)`.
- **E06-REQ-14 — Plafond d'emoji :** SI un emoji nouveau porte le message au-delà de 20 emoji distincts, ALORS `core` doit répondre `409 reactions_full`.
- **Emoji présent :** QUAND un membre ajoute un emoji déjà posé sur un message plein, `core` doit ajouter sa réaction.
- **E06-REQ-15 — Geste répété :** QUAND un membre pose une réaction déjà posée ou retire une réaction absente, `core` doit répondre `200` sans avancer `seq`.
- **Tri :** `core` doit trier `reactions` par la date de la première réaction de chaque emoji.

Épingles

- **E06-REQ-16 — Épingle d'espace :** QUAND un détenteur de `manage_messages` soumet `PUT` ou `DELETE …/pin` dans un groupe ou un salon, `core` doit poser ou effacer `pinned_at` et `pinned_by`.
- **E06-REQ-17 — Épingle sans droit :** SI l'appelant n'a pas `manage_messages` dans un groupe ou un salon, ALORS `core` doit répondre `403 permission_denied`.
- **E06-REQ-18 — Épingle de MP :** QUAND un participant d'un MP soumet `PUT` ou `DELETE …/pin`, `core` doit appliquer le changement.
- **E06-REQ-19 — Plafond d'épingles :** SI une épingle porte la conversation au-delà de 50 épingles, ALORS `core` doit répondre `409 pins_full`.
- **Épingles concurrentes :** `core` doit compter les épingles après `bump_seq`, sous le verrou de la conversation.
- **Épingle répétée :** QUAND un membre épingle un message épinglé ou désépingle un message libre, `core` doit répondre `200` sans avancer `seq`.
- **E06-REQ-20 — Liste des épingles :** QUAND un lecteur appelle `GET /conversations/{id}/pins`, `core` doit rendre les messages épinglés, `pinned_at` le plus récent d'abord.
- **Épingle hors journal :** QUAND `core` épingle un message, `core` doit n'écrire aucune ligne au journal d'audit.

Effacement

- **E06-REQ-08 — Effacement (INV-7) :** QUAND un message est supprimé ou retiré, `core` doit effacer ses réactions et son épingle dans la même transaction.

## Invariants & Boundaries

- Binding invariants: `INV-1` (droit relu par `core`), `INV-2` (`Access::of` d'abord), `INV-4` (`seq` sous le verrou), `INV-5` (amitié d'un MP), `INV-7` (effacement dans la transaction) ; AD-67, AD-68, AD-69, AD-70.
- Must not change: JSON des champs de E02 ; trames WebSocket (aucune trame nouvelle) ; `moderation_gate`, que les écritures enrichies ne traversent pas.
- Hors story : réponses et mentions (story 2), fils (story 3), sondages (story 4), aperçus (story 6), compte supprimé et export (story 7), écrans (story 9).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E06-REQ-10, E06-REQ-03 | A réagit 👍 à un message de salon | `200` ; `message.updated` : `me` vrai pour A, faux pour B, `count` = 1 | `cargo test -p core` |
| Concurrence | A et B réagissent 👍 ensemble | `count` = 2 ; deux `seq` distincts | `cargo test -p core` |
| E06-REQ-12 | `a`, deux emoji, texte, chaîne de 4 Kio | `422 validation_failed` |
| Formes d'emoji | `❤` sans U+FE0F ; séquence ZWJ 👩‍💻 | réponse fixée par le test, identique à chaque appel | `cargo test -p core` |
| E06-REQ-14 | 21e emoji distinct ; emoji présent sur message plein | `409 reactions_full` ; `200` | `cargo test -p core` |
| E06-REQ-15 | même réaction deux fois ; retrait absent | `200` ; `seq` inchangé | `cargo test -p core` |
| E06-REQ-05, ordre | C, muet, pose `a` | `403 member_muted`, avant le `422` | `cargo test -p core` |
| E06-REQ-04 | membre sans accès au salon privé | `404` sur réaction, épingle et `/pins` | `cargo test -p core` |
| E06-REQ-06 | MP après retrait d'ami | `403 dm_refused` | `cargo test -p core` |
| E06-REQ-07 | réaction sur un message `removed` | `409 message_removed` | `cargo test -p core` |
| E06-REQ-16, E06-REQ-17 | B sans `manage_messages` épingle ; A modérateur épingle | `403 permission_denied` ; `200`, `pinned_at` posé | `cargo test -p core` |
| E06-REQ-18 | chaque participant d'un MP épingle | `200` | `cargo test -p core` |
| E06-REQ-19 | deux épingles concurrentes à 49 | une `200`, une `409 pins_full` | `cargo test -p core` |
| E06-REQ-20 | `GET /pins` | épingle la plus récente d'abord | `cargo test -p core` |
| E06-REQ-02 | `/changes` après une réaction manquée | le message revient avec `reactions` | `cargo test -p core` |
| E06-REQ-08 | suppression, puis retrait, d'un message réagi et épinglé | réactions et épingle effacées | `cargo test -p core` |

Verify: sur la pile `compose`, avec `curl` et `websocat` : A réagit 👍 à un message de salon, A reçoit `me` vrai, B `me` faux ; B réagit 👍, `count` = 2 ; C, muet, réagit et reçoit `403 member_muted` ; B épingle et reçoit `403` ; A, modérateur, épingle, `GET /pins` rend le message ; A supprime le message, réactions et épingle disparaissent. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-messages-enrichis/epic-messages-enrichis.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/arch-epic-messages-enrichis.md (AD-67, AD-68, AD-69, AD-70), sections Data schema and migrations, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/contract.yaml, sections http.core, types.message, limits
- architecture — docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md (AD-29, AD-30, AD-31)
- research — docs/veille/messages-enrichis.md, crate `emojis`

## Notes

- Vérification au-delà des critères (risque élevé) : 20 clients réagissent ensemble au même message pendant qu'un modérateur le retire ; aucune réaction ne survit au retrait et aucun `seq` n'est dupliqué. Test répété 50 fois.
- L'emoji arrive encodé en pourcentage dans le chemin. Chaîne bornée en octets avant `emojis::get`.
- E06-REQ-08 est couvert en partie : la story pose l'étape d'effacement pour réactions et épingle ; les stories 2, 4 et 6 y ajoutent mentions, sondage et aperçus, chacune avec son test dans la même transaction.
