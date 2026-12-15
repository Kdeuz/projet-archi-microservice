---
id: 3
type: story
title: "Backend : fils"
parent: epic-messages-enrichis
covers: [E06-REQ-04, E06-REQ-05, E06-REQ-06, E06-REQ-09, E06-REQ-34, E06-REQ-35, E06-REQ-36, E06-REQ-37, E06-REQ-38, E06-REQ-39, E06-REQ-40, E06-REQ-41, E06-REQ-42]
invariants: [INV-1, INV-2, INV-4, INV-5]
context: [docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/contract.yaml, docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/arch-epic-messages-enrichis.md, docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md, docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md]
after: [2]
refined: true
hitl: false
risk: high
---

# Backend : fils

## Description

Un membre ouvre un fil nommé sur un message d'un MP, d'un groupe ou d'un salon. Le fil est une conversation `kind = 'thread'` avec son `seq`, son historique, sa saisie et sa position de lecture. Seuls les lecteurs du parent le lisent et y écrivent, et ses messages de salon passent la porte de modération. `Access` gagne `channel_id` : `begin`, `reads_channel`, `recipients`, la saisie et `alerts.rs` lisent le salon par lui. Migration `0026_threads`.

## Requirements

Routes et types : [contract.yaml](../arch-epic-messages-enrichis/contract.yaml) (`http.core` `…/thread`, `/threads` ; `http.changed_by_e06` ; `types.thread` ; `limits.thread_name`, `threads_page`). Schéma et flux : [arch-epic, Data schema and migrations](../arch-epic-messages-enrichis/arch-epic-messages-enrichis.md#data-schema-and-migrations), [Component and state flows](../arch-epic-messages-enrichis/arch-epic-messages-enrichis.md#component-and-state-flows), AD-68, AD-73.

Ouverture

- **E06-REQ-34 — Ouvrir un fil :** QUAND un membre qui écrit dans la conversation soumet `POST …/messages/{message_id}/thread` avec un nom valide, `core` doit créer le fil et répondre `201`.
- **Racine livrée :** QUAND `core` a commité un fil, `core` doit livrer `message.updated` de la racine, avec `thread`, à chaque lecteur du parent.
- **E06-REQ-35 — Un fil par message :** QUAND la racine a déjà un fil, `core` doit répondre `200` avec ce fil sans écriture.
- **E06-REQ-36 — Pas de fil de fil :** SI la racine appartient à un fil, ALORS `core` doit répondre `422 validation_failed`.
- **Nom invalide :** SI le nom sort de 1 à 100 valeurs scalaires, ALORS `core` doit répondre `422 validation_failed`.
- **E06-REQ-04, E06-REQ-05, E06-REQ-06 — Contrôles :** `core` doit refuser l'ouverture par `404`, `403 member_muted` ou `403 dm_refused`, dans l'ordre du contrat.
- **Racine effacée :** SI la racine est `deleted` ou `removed`, ALORS `core` doit répondre `409 message_deleted` ou `409 message_removed`.

Accès

- **E06-REQ-37 — Accès hérité (INV-2) :** `Access::of` doit calculer la portée d'un fil sur sa conversation parente.
- **Salon du fil :** `core` doit lire l'accès et les destinataires d'un fil de salon par `channel_id`, égal à `parent_id`.
- **E06-REQ-38 — Perte d'accès :** QUAND un membre perd l'accès au salon parent, `core` doit lui répondre `404` sur le fil et cesser ses livraisons.
- **Fil de MP (INV-5) :** SI l'amitié d'un MP n'est plus acceptée, ALORS `core` doit refuser l'envoi dans son fil par `403 dm_refused`.
- **Alerte d'un fil :** QUAND un modérateur lit l'alerte d'un message de fil, `core` doit lire l'accès au salon parent.

Conversation du fil

- **E06-REQ-39 — Conversation complète (INV-4) :** `core` doit servir historique, `/changes`, envoi, édition, suppression, retrait, réactions, épingles, saisie et position de lecture du fil par les routes existantes.
- **Séquence propre :** QUAND un message entre dans un fil, `core` doit avancer le `seq` du fil seul.
- **Liste masquée :** QUAND un membre appelle `GET /conversations`, `core` doit omettre les fils.
- **E06-REQ-40 — Liste des fils :** QUAND un lecteur appelle `GET /conversations/{id}/threads`, `core` doit rendre ses fils, le plus récent d'abord, par page de `before` et `limit`.
- **E06-REQ-41 — Fil de salon modéré :** QUAND un membre envoie dans le fil d'un salon, `core` doit passer le message par `moderation_gate`.

Fin d'un fil

- **E06-REQ-09 — Fil gardé :** QUAND la racine est supprimée ou retirée, `core` doit garder le fil et ses messages, accepter l'écriture et mettre `thread_name` à `null`.
- **Racine gardée :** `core` doit effacer une racine par son état seul, sans supprimer sa ligne de `messages`.
- **E06-REQ-42 — Cascade :** QUAND la conversation parente est supprimée, `core` doit supprimer ses fils et leurs messages.

## Invariants & Boundaries

- Binding invariants: `INV-1` (accès relu par `core`), `INV-2` (fil par l'accès du parent), `INV-4` (`seq` propre au fil), `INV-5` (fil de MP lié à l'amitié) ; AD-60, AD-63, AD-68, AD-73.
- Must not change: comportement de `Access::of`, `recipients` et `alerts.rs` pour un MP, un groupe ou un salon ; trames WebSocket (aucune trame nouvelle).
- Hors story : compteur de non-lus d'un fil (E08) ; nom d'un fil dans la porte (rouvert en E09) ; écrans (story 10).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E06-REQ-34 | A ouvre « suite » sur un message de salon | `201` ; `message.updated` de la racine avec `thread` | `cargo test -p core` |
| E06-REQ-35 | A ouvre de nouveau | `200` ; même `conversation_id` | `cargo test -p core` |
| E06-REQ-36 | fil sur un message du fil | `422 validation_failed` | `cargo test -p core` |
| Nom invalide | nom vide ; 101 valeurs | `422` | `cargo test -p core` |
| E06-REQ-05 | C, muet, ouvre un fil | `403 member_muted` | `cargo test -p core` |
| E06-REQ-37, E06-REQ-04 | C sans rôle du salon privé | `404` sur le fil, son historique et `GET /threads` ; aucune `delivery` | `cargo test -p core` |
| E06-REQ-38 | A retire le rôle de B | B reçoit `404` sur le fil ; plus de `delivery` | `cargo test -p core` |
| Fil de MP | envoi après un retrait d'ami | `403 dm_refused` | `cargo test -p core` |
| E06-REQ-39 | envoi, saisie, réaction et `/changes` dans le fil | `seq` du fil avancé, `seq` du salon inchangé | `cargo test -p core` |
| E06-REQ-40 | `GET /threads?limit=1` puis `before` | deux pages, plus récent d'abord | `cargo test -p core` |
| E06-REQ-41 | envoi dans un fil de salon ; message refusé par la porte | `moderation_gate` appelée ; aucune `delivery` du refus | `cargo test -p core` |
| E06-REQ-09 | retrait de la racine, puis envoi dans le fil | `thread.name` `null` ; `201` | `cargo test -p core` |
| E06-REQ-42 | suppression du salon | fil et messages supprimés | `cargo test -p core` |
| Alerte d'un fil | C signale un message de fil ; B, modérateur sans le rôle | `404` à la lecture de l'alerte | `cargo test -p core` |

Verify: sur la pile `compose`, avec `curl` et `websocat` : A ouvre le fil « suite » sur un message de salon privé ; chaque lecteur reçoit `message.updated` avec `thread` ; B écrit dans le fil, C sans le rôle reçoit `404` et aucune `delivery` ; A retire le rôle de B, B reçoit `404` ; la racine est retirée, `thread.name` devient `null` et A envoie encore dans le fil (`201`). `cargo test --workspace` est vert, dont les tests de E05 sur les salons privés et les alertes sans changement.

## References

- parent — docs/initiative-messagerie/tickets/epic-messages-enrichis/epic-messages-enrichis.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/arch-epic-messages-enrichis.md (AD-68, AD-73), sections Data schema and migrations, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/contract.yaml, sections http.core, types.thread
- architecture — docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md (AD-60, AD-63)
- architecture — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md (AD-49)

## Notes

- Vérification au-delà des critères (risque élevé) : le test de couture de AD-73 parcourt chaque route existante avec l'identifiant d'un fil de salon privé et un membre sans le rôle, et attend `404` partout.
