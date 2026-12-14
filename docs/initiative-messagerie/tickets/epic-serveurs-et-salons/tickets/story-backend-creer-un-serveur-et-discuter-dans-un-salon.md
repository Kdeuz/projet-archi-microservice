---
id: 1
type: story
title: "Backend : créer un serveur et discuter dans un salon"
parent: epic-serveurs-et-salons
covers: [E04-REQ-01, E04-REQ-02, E04-REQ-03, E04-REQ-04, E04-REQ-05, E04-REQ-06, E04-REQ-07, E04-REQ-08, E04-REQ-09, E04-REQ-10, E04-REQ-11, E04-REQ-12, E04-REQ-13, E04-REQ-14, E04-REQ-15, E04-REQ-16, E04-REQ-17, E04-REQ-18, E04-REQ-19, E04-REQ-20]
okrs: [OKR-1]
invariants: [INV-1, INV-2, INV-3, INV-4]
context: [docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml, docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md, docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml]
after: ['3.5', '2.2']
refined: true
hitl: false
risk: high
---

# Backend : créer un serveur et discuter dans un salon

## Description

Un utilisateur crée un serveur, dont il devient propriétaire, avec son salon « général ». Un membre y ajoute un ami, et les membres discutent dans le salon en temps réel ; chaque message de salon passe par la porte de modération vide. La story crée dans `core` les tables des serveurs, des catégories et des salons, et la fonction d'entrée que la story 2 réutilise ; la gestion des catégories et des salons vient en story 3.

## Requirements

Routes, codes, trames et bornes : [contract.yaml](../arch-epic-serveurs-et-salons/contract.yaml) (`http.core`, `changed_by_e04`, `types`, `limits`, `moderation_gate`, `websocket`). Migrations `0016_servers` et `0017_channels` : [arch-epic, Data schema and migrations](../arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md#data-schema-and-migrations). Création et envoi : [arch-epic, Component and state flows](../arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md#component-and-state-flows).

Création

- **E04-REQ-01 — Création :** QUAND un utilisateur soumet `POST /servers` avec un nom valide, `core` doit créer le serveur et son salon « général » hors catégorie, et répondre `201`.
- **E04-REQ-02 — Créateur propriétaire :** QUAND `core` crée un serveur, `core` doit inscrire le créateur comme membre et comme `owner_id` du serveur.
- **Livraison de la création :** QUAND `core` a commité une création, `core` doit livrer `space.updated` au créateur.
- **Nom invalide :** SI le nom rogné sort de 1 à 100 caractères ou contient un caractère de contrôle, ALORS `core` doit répondre `422 validation_failed`.
- **E04-REQ-03 — Plafond de serveurs :** SI le créateur appartient déjà à 100 serveurs, ALORS `core` doit répondre `409 server_limit_reached`.
- **E04-REQ-04 — Liste des serveurs :** QUAND un utilisateur appelle `GET /spaces`, `core` doit rendre chaque serveur dont il est membre, avec `server.owner_id` et `conversation_id` à `null`.
- **E04-REQ-05 — Liste des salons :** QUAND un membre appelle `GET /servers/{id}/channels`, `core` doit rendre l'organisation du serveur, le `seq` de chaque salon et son `last_read_seq`.
- **Routes de groupe :** SI un appelant soumet `PATCH /groups/{id}` ou `PUT /groups/{id}/admin` avec l'identifiant d'un serveur, ALORS `core` doit répondre `404 not_found`.

Ajout d'un ami

- **E04-REQ-06 — Ajout d'un ami :** QUAND un membre soumet `POST /spaces/{id}/members` avec un ami, `core` doit inscrire cet ami comme membre et répondre `201`.
- **Ajout ouvert :** PENDANT QU'un espace est un serveur, `core` doit accepter l'ajout d'un ami par tout membre, sans réglage d'ajout.
- **E04-REQ-07 — Amis seuls :** SI l'utilisateur ajouté n'est pas un ami de l'acteur, ALORS `core` doit répondre `403 member_add_refused`.
- **Blocage invisible :** SI un blocage a mis fin à l'amitié avec l'utilisateur ajouté, ALORS `core` doit rendre le même corps `403 member_add_refused` qu'envers un non-ami.
- **E04-REQ-08 — Taille :** SI le serveur compte déjà 1 000 membres, ALORS `core` doit répondre `409 space_full`.
- **E04-REQ-03 — Plafond à l'ajout :** SI l'utilisateur ajouté appartient déjà à 100 serveurs, ALORS `core` doit répondre `409 server_limit_reached`.
- **Déjà membre :** SI l'utilisateur ajouté est déjà membre, ALORS `core` doit répondre `409 already_member`.
- **E04-REQ-09 — Arrivée livrée :** QUAND `core` a commité un ajout, `core` doit livrer `member.updated` à chaque membre, nouveau membre compris.
- **Espace au nouveau membre :** QUAND `core` a commité un ajout, `core` doit livrer `space.updated` au nouveau membre.
- **E04-REQ-10 — Historique complet :** QUAND un nouveau membre lit `/messages` ou `/changes` d'un salon, `core` doit rendre l'historique depuis le premier message du salon.

Messages dans un salon

- **E04-REQ-11 — Envoi :** QUAND un membre soumet un message conforme à `POST /conversations/{id}/messages` d'un salon, `core` doit répondre `201` après le commit.
- **INV-3 — Persisté avant confirmation :** QUAND `core` répond `201` à un envoi dans un salon, `core` doit avoir commité le message.
- **Livraison :** QUAND `core` a commité un message de salon et que la porte rend « livrer », `core` doit publier une `delivery.<user_id>` par membre, auteur compris.
- **E04-REQ-12 — Règles des MP :** `core` doit appliquer aux messages de salon les règles de E02-REQ-22 à E02-REQ-30 : contenu, idempotence, édition, suppression, historique, rattrapage.
- **Ordre :** QUAND plusieurs membres envoient en même temps dans un salon, `core` doit attribuer des `seq` consécutifs, sans trou ni doublon.
- **E04-REQ-13 — Sans amitié :** PENDANT QU'un utilisateur est membre du serveur, `core` doit accepter sa lecture et son écriture dans chaque salon, sans amitié ni effet de blocage.
- **E04-REQ-14 — Serveur d'autrui :** SI un non-membre appelle une route du serveur ou d'un de ses salons, ALORS `core` doit répondre `404 not_found` avant tout autre contrôle.
- **Salon disparu :** SI le salon n'existe plus sous le verrou d'espace au moment d'un envoi, ALORS `core` doit répondre `404 not_found`.
- **E04-REQ-15 — Retrait fermé :** SI un utilisateur soumet `POST …/messages/{id}/removal` dans un salon, ALORS `core` doit répondre `403 permission_denied`.
- **Salons hors liste :** QUAND un utilisateur appelle `GET /conversations`, `core` doit omettre chaque salon.
- **(OKR-1) Échantillons de latence :** QUAND un membre soumet `POST /latency-samples` pour un message de salon, `core` doit garder ces échantillons selon les règles de E02 (AD-35).

Signaux

- **E04-REQ-16 — Saisie :** QUAND un membre signale qu'il tape dans un salon, `core` doit livrer `typing.started` à chaque membre du serveur, sauf l'auteur.
- **E04-REQ-17 — Lecture privée :** QUAND un membre soumet `PUT /conversations/{id}/read-marker` dans un salon, `core` doit enregistrer la position et livrer `read_marker.updated` aux seules connexions de ce membre.

Porte de modération

- **E04-REQ-18 — Porte de modération :** QUAND `core` a commité la création ou l'édition d'un message de salon, `core` doit appeler `moderation_gate` une fois, avant toute livraison de ce changement.
- **E04-REQ-19 — Porte vide :** QUAND `moderation_gate` reçoit un message, la porte doit rendre « livrer », sans requête NATS, sans délai et sans changer l'état du message.
- **E04-REQ-20 — MP et groupes hors porte :** QUAND `core` envoie ou édite un message de MP ou de groupe, `core` doit livrer ce changement sans appeler `moderation_gate`.
- **Suppression hors porte :** QUAND l'auteur supprime un message de salon, `core` doit livrer la suppression sans appeler `moderation_gate`.

## Invariants & Boundaries

- Binding invariants: `INV-1` (autorisation côté backend), `INV-2` (lecture réservée), `INV-3` (message confirmé, message persisté), `INV-4` (ordre unique) ; AD-46, AD-47, AD-49, AD-50.
- Must not change: comportement des groupes de E03 (routes, `add_policy`, succession) ; chemin d'envoi des MP et des groupes ; échantillons de latence (AD-35), qui couvrent aussi les salons.
- Hors story : liens d'invitation (story 2) ; création, renommage et suppression de catégories et de salons, réglages du serveur (story 3) ; présence entre co-membres, pseudo, départ, transfert (story 4).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E04-REQ-01, E04-REQ-02 | A crée « Club » | `201` ; `space.server.owner_id` = A ; salon « général » hors catégorie ; `space.updated` à A | `cargo test -p core` |
| Nom invalide | nom vide ; 101 caractères | `422 validation_failed` | `cargo test -p core` |
| E04-REQ-03 | A à 100 serveurs crée un serveur ; ajout de D à 100 serveurs | `409 server_limit_reached` ; `409 server_limit_reached` | `cargo test -p core` |
| E04-REQ-04 | A appelle `GET /spaces` | le serveur, `conversation_id` `null` | `cargo test -p core` |
| E04-REQ-05 | B appelle `GET /servers/{id}/channels` | « général », `seq`, `last_read_seq` de B | `cargo test -p core` |
| E04-REQ-06, E04-REQ-09 | A ajoute son ami B | `201` ; `member.updated` à A et B ; `space.updated` à B | `cargo test -p core` |
| E04-REQ-07 | B ajoute un non-ami ; un ami devenu bloqué | `403 member_add_refused`, même corps | `cargo test -p core` |
| E04-REQ-08 | ajout dans un serveur de 1 000 membres | `409 space_full` | `cargo test -p core` |
| E04-REQ-10 | B ajouté lit `/messages` | messages antérieurs à son ajout | `cargo test -p core` |
| E04-REQ-11, E04-REQ-13 | C, non ami de A, envoie dans « général » | `201` ; `message.created` à A, B, C | `cargo test -p core` |
| INV-3 | lecture en base juste après le `201` | message présent | `cargo test -p core` |
| OKR-1 | B envoie un échantillon pour un message de A dans un salon | échantillon gardé | `cargo test -p core` |
| E04-REQ-12 | message vide ; édition par un autre ; renvoi avec la même clé | refus de E02 ; même message rendu | `cargo test -p core` |
| INV-4 | 20 envois concurrents par 5 membres | `seq` de 1 à 20, sans trou ni doublon | `cargo test -p core` |
| E04-REQ-14, INV-2 | un tiers lit le salon ou `GET /servers/{id}/channels` | `404 not_found` | `cargo test -p core` |
| Salon disparu | salon effacé en base, puis envoi | `404 not_found`, jamais `500` | `cargo test -p core` |
| E04-REQ-15 | A retire le message de B | `403 permission_denied` | `cargo test -p core` |
| Salons hors liste | B appelle `GET /conversations` | aucun salon | `cargo test -p core` |
| E04-REQ-16 | B tape dans « général » | `typing.started` à A et C, pas à B | `cargo test -p core` |
| E04-REQ-17 | B pose sa position de lecture | `read_marker.updated` aux connexions de B seules | `cargo test -p core` |
| E04-REQ-18, E04-REQ-19 | création puis édition d'un message de salon | porte appelée deux fois ; livraison sans délai ; aucune requête NATS de la porte ; état du message inchangé | `cargo test -p core` |
| Suppression hors porte | l'auteur supprime un message de salon | porte non appelée ; suppression livrée | `cargo test -p core` |
| E04-REQ-20 | message de MP ; message de groupe | porte jamais appelée | `cargo test -p core` |
| Routes de groupe | `PATCH /groups/{id}` avec un serveur | `404 not_found` | `cargo test -p core` |

Verify: sur la pile `compose`, avec `curl` et `websocat` : A crée un serveur, reçoit `space.updated` et voit « général » dans `GET /servers/{id}/channels` ; A ajoute son ami B ; B ajoute son ami C, non ami de A ; C écrit et A reçoit `message.created` ; un tiers reçoit `404`. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/epic-serveurs-et-salons.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md (AD-46, AD-47, AD-49, AD-50), sections Codebase grounding, Data schema and migrations, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml, sections http.core, changed_by_e04, moderation_gate, websocket
- architecture — docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml, sections http.core, errors

## Notes

- Vérification au-delà des critères (risque élevé) : les tests de `core` des groupes de E03 restent verts sans changement, preuve que la généralisation de l'accès ne touche pas aux groupes.
- La fin de l'indicateur « en train d'écrire » suit les règles de E02 côté client (`typing_display_seconds`).
