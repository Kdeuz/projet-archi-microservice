---
id: 1
type: story
title: "Backend : créer un groupe et y discuter"
parent: epic-groupes-prives
covers: [E03-REQ-01, E03-REQ-02, E03-REQ-03, E03-REQ-04, E03-REQ-05, E03-REQ-06, E03-REQ-12, E03-REQ-27, E03-REQ-28, E03-REQ-29, E03-REQ-30, E03-REQ-31, E03-REQ-32]
okrs: [OKR-1]
invariants: [INV-1, INV-2, INV-3, INV-4]
context: [docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml, docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md, docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml]
after: ['2.4']
refined: true
hitl: false
risk: high
---

# Backend : créer un groupe et y discuter

## Description

Un utilisateur crée un groupe avec 1 à 9 amis et en devient l'admin. Les membres y envoient, éditent et suppriment des messages livrés en temps réel, avec « vu » et « en train d'écrire ». La story crée Espace et Membre dans `core` (AD-37) et ouvre aux membres d'un groupe les routes de message de E02.

## Requirements

Routes, corps, codes et bornes : [contract.yaml](../arch-epic-groupes-prives/contract.yaml) (`http.core`, `http.changed_by_e03`, `types`, `limits`, `websocket`). Schéma et ordre des migrations (`0010_spaces`, `0011_conversations_space`) : [arch-epic, Data schema and migrations](../arch-epic-groupes-prives/arch-epic-groupes-prives.md#data-schema-and-migrations). Chemin d'envoi : [arch-epic, Component and state flows](../arch-epic-groupes-prives/arch-epic-groupes-prives.md#component-and-state-flows).

Création

- **E03-REQ-01 — Création :** QUAND un utilisateur soumet `POST /groups` avec 1 à 9 amis distincts, `core` doit créer espace, groupe, membres et conversation, et répondre `201`.
- **E03-REQ-02 — Créateur admin :** QUAND `core` crée un groupe, `core` doit inscrire le créateur comme membre et comme `admin_id`.
- **Réglage initial :** QUAND `core` crée un groupe, `core` doit poser `add_policy` à `admin_only`.
- **Nom initial :** SI `name` est fourni hors de 1 à 100 caractères après rognage, ALORS `core` doit répondre `422 validation_failed`.
- **Livraison de la création :** QUAND `core` a commité la création, `core` doit livrer `space.updated` à chaque membre, créateur compris.
- **E03-REQ-03 — Groupe sans ami :** SI `member_ids` est vide, ALORS `core` doit répondre `422 validation_failed`.
- **E03-REQ-06 — Taille :** SI `member_ids` compte plus de 9 identifiants ou un doublon, ALORS `core` doit répondre `422 validation_failed`.
- **Soi-même :** SI `member_ids` contient le créateur, ALORS `core` doit répondre `422 cannot_target_self`.
- **E03-REQ-04 — Amis seuls :** SI un identifiant de `member_ids` n'est pas un ami du créateur, ALORS `core` doit répondre `403 member_add_refused` sans créer de groupe.
- **E03-REQ-05 — Blocage invisible :** SI un blocage a mis fin à l'amitié avec un identifiant de `member_ids`, ALORS `core` doit rendre le même corps `403 member_add_refused` qu'envers un non-ami.

Espaces de l'appelant

- **E03-REQ-12 — Liste des groupes :** QUAND un utilisateur appelle `GET /spaces`, `core` doit rendre chaque espace dont il est membre, et aucun autre.
- **Un espace :** QUAND un membre appelle `GET /spaces/{id}`, `core` doit rendre cet espace.
- **Liste des conversations :** QUAND un membre appelle `GET /conversations`, `core` doit rendre chaque conversation de groupe au format `conversation_summary_group`.

Messages dans un groupe

- **E03-REQ-30 — Groupe d'autrui :** SI un non-membre appelle une route d'un espace ou de sa conversation, ALORS `core` doit répondre `404 not_found` avant tout autre contrôle.
- **E03-REQ-27 — Envoi :** QUAND un membre envoie un message conforme dans la conversation du groupe, `core` doit livrer `message.created` à chaque membre lu dans la transaction, auteur compris.
- **E03-REQ-28 — Règles des MP :** QUAND un membre appelle une route de message de E02 dans un groupe, `core` doit appliquer les codes et bornes de E02.
- **E03-REQ-29 — Sans amitié :** QUAND un membre écrit ou lit dans un groupe, `core` doit ignorer toute amitié et tout blocage entre membres.
- **Envoi rejoué :** SI un membre renvoie un `Idempotency-Key` déjà reçu dans le groupe, ALORS `core` doit rendre `201` avec le message existant, sans nouveau `seq`.
- **Verrou d'espace :** QUAND `core` écrit un message dans un groupe, `core` doit prendre la ligne `spaces` en `FOR SHARE` avant `profile_copies` et l'incrément de `seq` (AD-39).
- **Exclusion du MP :** QUAND un membre écrit dans un groupe, `core` doit omettre le verrou de paire (AD-31).

Signaux

- **E03-REQ-31 — « Vu par N » :** QUAND un membre pose sa position de lecture dans un groupe, `core` doit livrer `read_marker.updated` à chaque membre.
- **E03-REQ-32 — Saisie :** QUAND `core` reçoit `gateway.typing.started` d'un membre du groupe, `core` doit livrer `typing.started` à chaque autre membre.
- **Saisie d'un non-membre :** SI l'émetteur de `gateway.typing.started` n'est pas membre du groupe, ALORS `core` doit ignorer le signal.

## Invariants & Boundaries

- Binding invariants: `INV-1` (autorisation côté backend), `INV-2` (lecture réservée), `INV-3` (message confirmé, message persisté), `INV-4` (ordre unique) ; AD-37, AD-38, AD-39, AD-40, AD-45.
- Must not change: le comportement des MP (règle d'amitié, verrou de paire, codes de E02) ; la sonde OKR-1 (`/clock`, `/latency-samples`).
- Hors story : ajout, départ, exclusion, pseudo et présence des membres (story 3) ; retrait par l'admin (story 2) ; nom, photo et fond modifiables (story 4).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E03-REQ-01, E03-REQ-02 | A crée un groupe avec B et C, amis | `201` ; `admin_id` = A ; `add_policy` = `admin_only` ; `space.updated` à A, B, C | `cargo test -p core` |
| E03-REQ-03 | `member_ids` vide | `422 validation_failed` | `cargo test -p core` |
| E03-REQ-06 | 10 identifiants ; un doublon | `422 validation_failed` | `cargo test -p core` |
| E03-REQ-04, E03-REQ-05 | un non-ami ; un ami devenu bloqué | `403 member_add_refused`, même corps ; aucun groupe créé | `cargo test -p core` |
| E03-REQ-12 | `GET /spaces` de B ; d'un tiers | le groupe ; liste vide | `cargo test -p core` |
| E03-REQ-30 | un tiers lit, écrit, pose sa position | `404 not_found` | `cargo test -p core` |
| E03-REQ-27, E03-REQ-29 | C, non ami de B, envoie | `201` ; `message.created` à A, B, C | `cargo test -p core` |
| INV-4 | 20 envois concurrents par 5 membres | `seq` de 1 à 20, sans trou ni doublon | `cargo test -p core` |
| Envoi rejoué | même `Idempotency-Key` deux fois | un seul message | `cargo test -p core` |
| E03-REQ-28 | message de 2 001 caractères dans le groupe | code de E02 pour un message trop long | `cargo test -p core` |
| E03-REQ-31 | B pose sa position | `read_marker.updated` à A, B, C ; `GET /conversations` montre la position de chaque membre | `cargo test -p core` |
| E03-REQ-32 | `gateway.typing.started` de B ; d'un tiers | `typing.started` à A et C seuls ; rien | `cargo test -p core` |
| Non-régression MP | suite de tests de E02 | verte | `cargo test -p core` |

Verify: sur la pile `compose`, avec `curl` et trois `websocat` : A crée un groupe avec B et C, chacun reçoit `space.updated` ; C, non ami de B, envoie un message, A et B reçoivent `message.created` ; un tiers qui lit la conversation reçoit `404`. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-groupes-prives/epic-groupes-prives.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md (AD-37, AD-38, AD-39, AD-40, AD-45), sections Codebase grounding, Data schema and migrations, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml, sections http.core, http.changed_by_e03, types, limits, websocket
- architecture — docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml, sections http.core, limits

## Notes

- Decision: 2026-12-11 — un groupe naît avec `add_policy = admin_only`. Porteur du produit.
- Vérification au-delà des critères (risque élevé) : la suite de tests de E02 reste verte après la généralisation de l'accès aux conversations.
