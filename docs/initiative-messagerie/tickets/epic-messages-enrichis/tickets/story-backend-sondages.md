---
id: 4
type: story
title: "Backend : sondages"
parent: epic-messages-enrichis
covers: [E06-REQ-03, E06-REQ-05, E06-REQ-08, E06-REQ-43, E06-REQ-44, E06-REQ-45, E06-REQ-46, E06-REQ-47, E06-REQ-48, E06-REQ-49, E06-REQ-50, E06-REQ-51, E06-REQ-52, E06-REQ-53, E06-REQ-54]
invariants: [INV-1, INV-2, INV-4, INV-7]
context: [docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/contract.yaml, docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/arch-epic-messages-enrichis.md]
after: [3]
refined: true
hitl: false
risk: medium
---

# Backend : sondages

## Description

Un membre envoie un sondage : la question est le contenu du message, avec 2 à 10 options, un choix unique ou multiple, et une durée de la liste. Chacun vote et change son vote jusqu'à la clôture, voit les comptes sans les votants, et l'auteur clôt avant l'échéance. Aucun travail de fond ne clôt un sondage. Un message à sondage ne s'édite pas. Migration `0027_polls`.

## Requirements

Corps et codes : [contract.yaml](../arch-epic-messages-enrichis/contract.yaml) (`http.core` `POST …/messages` champ `poll`, `…/poll/votes`, `…/poll/close` ; `types.message.poll` ; `limits.poll`). Cycle : [arch-epic, Component and state flows](../arch-epic-messages-enrichis/arch-epic-messages-enrichis.md#component-and-state-flows), AD-74.

Création

- **E06-REQ-43 — Créer un sondage :** QUAND un membre envoie un message avec `poll` valide, `core` doit créer le sondage et poser `closes_at` = maintenant plus `duration_hours`.
- **E06-REQ-44 — Sondage invalide :** SI le nombre d'options, un libellé ou la durée sort de `limits.poll`, ALORS `core` doit répondre `422 validation_failed`.
- **E06-REQ-54 — Sondage modéré :** QUAND un membre envoie un sondage dans un salon, `core` doit soumettre à `moderation_gate` la question suivie des libellés.
- **E06-REQ-53 — Sondage figé :** SI l'auteur édite un message à sondage, ALORS `core` doit répondre `409 poll_not_editable`.

Votes

- **E06-REQ-45 — Voter :** QUAND un lecteur soumet `PUT …/poll/votes` avec des positions valides, `core` doit remplacer ses votes et répondre `200` avec le message.
- **E06-REQ-46 — Choix unique :** SI un vote non vide d'un sondage à choix unique porte plus d'une position, ALORS `core` doit répondre `422 validation_failed`.
- **Position invalide :** SI un vote porte une position inconnue ou répétée, ALORS `core` doit répondre `422 validation_failed`.
- **E06-REQ-47 — Retrait du vote :** QUAND un membre vote par une liste vide, `core` doit effacer ses votes.
- **E06-REQ-48 — Sondage clos :** SI le sondage est clos, ALORS `core` doit répondre `409 poll_closed` sans écriture.
- **Sans sondage :** SI le message n'a pas de sondage, ALORS `core` doit répondre `404 not_found`.
- **E06-REQ-05 — Muet :** SI le votant est muet, ALORS `core` doit répondre `403 member_muted`.
- **Livraison (INV-4) :** QUAND un vote ou une clôture est commité, `core` doit avancer `seq` et livrer `message.updated`.

Clôture

- **E06-REQ-49 — Échéance :** QUAND `now()` de la base dépasse `closes_at`, `core` doit rendre `closed` vrai sans écriture.
- **E06-REQ-50 — Clôture :** QUAND l'auteur soumet `POST …/poll/close` d'un sondage ouvert, `core` doit poser `closed_at` et rendre `closed` vrai.
- **E06-REQ-51 — Clôture d'autrui :** SI un autre membre clôt le sondage, ALORS `core` doit répondre `403 not_author`.
- **Clôture répétée :** SI l'auteur clôt un sondage déjà clos, ALORS `core` doit répondre `409 poll_closed`.

Lecture

- **E06-REQ-52 — Votants anonymes :** `core` doit rendre le compte de chaque option et aucun identifiant de votant.
- **E06-REQ-03 — Propre au lecteur :** QUAND `core` livre ou rend un sondage, `core` doit calculer `my_votes` pour chaque destinataire ou pour l'appelant.

Effacement

- **E06-REQ-08 — Effacement (INV-7) :** QUAND un message à sondage est supprimé ou retiré, `core` doit effacer le sondage, ses options et ses votes dans la même transaction.

## Invariants & Boundaries

- Binding invariants: `INV-1` (auteur relu par `core`), `INV-2` (votants jamais livrés), `INV-4` (`seq` sous le verrou), `INV-7` (effacement dans la transaction) ; AD-67, AD-68, AD-74.
- Must not change: édition d'un message sans sondage ; règle de la porte vide de E04 hors du texte jugé.
- Hors story : trame à l'échéance (aucune : le client compare `closes_at` à son horloge) ; écrans (story 9) ; export des votes (story 7).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E06-REQ-43 | 3 options, choix unique, 1 h | `201` ; `poll.closes_at` = création + 1 h | `cargo test -p core` |
| E06-REQ-44 | 1 option ; 11 options ; 2 h | `422` chaque fois | `cargo test -p core` |
| E06-REQ-54 | sondage dans un salon | `moderation_gate` reçoit la question puis les libellés | `cargo test -p core` |
| E06-REQ-45, E06-REQ-03 | B vote [1] | `count` de l'option 1 = 1 ; `my_votes` [1] pour B, [] pour C | `cargo test -p core` |
| Vote remplacé | B vote [1] puis [2] | option 1 = 0 ; option 2 = 1 | `cargo test -p core` |
| Libellé | libellé de 101 valeurs ; 10 options | `422` ; `201` | `cargo test -p core` |
| E06-REQ-46 | B vote [0, 2] en choix unique | `422 validation_failed` | `cargo test -p core` |
| E06-REQ-47 | B vote [] | votes de B effacés | `cargo test -p core` |
| E06-REQ-49, E06-REQ-48 | vote après `closes_at` | `closed` vrai ; `409 poll_closed` | `cargo test -p core` |
| E06-REQ-50, E06-REQ-51 | C clôt ; A clôt | `403 not_author` ; `200`, `closed_at` posé | `cargo test -p core` |
| E06-REQ-53 | A édite son sondage | `409 poll_not_editable` | `cargo test -p core` |
| E06-REQ-52 | lecture du message par C | aucun identifiant de votant dans le JSON | `cargo test -p core` |
| E06-REQ-05 | C, muet, vote | `403 member_muted` | `cargo test -p core` |
| E06-REQ-08 | suppression du message | `polls`, `poll_options`, `poll_votes` vides | `cargo test -p core` |

Verify: sur la pile `compose`, avec `curl` et `websocat` : A envoie un sondage à 3 options en choix unique, 1 h ; B vote l'option 1, chaque lecteur reçoit `message.updated`, B voit `my_votes` = [1] ; B vote [0, 2] et reçoit `422` ; C clôt et reçoit `403 not_author` ; A clôt, B vote et reçoit `409 poll_closed` ; A édite et reçoit `409 poll_not_editable`. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-messages-enrichis/epic-messages-enrichis.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/arch-epic-messages-enrichis.md (AD-67, AD-68, AD-74), sections Data schema and migrations, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/contract.yaml, sections http.core, types.message, limits.poll
