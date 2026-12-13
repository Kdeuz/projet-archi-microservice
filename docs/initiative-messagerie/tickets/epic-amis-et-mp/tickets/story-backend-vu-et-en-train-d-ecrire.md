---
id: 3
type: story
title: "Backend : « vu » et « en train d'écrire »"
parent: epic-amis-et-mp
covers: [E02-REQ-33, E02-REQ-34, E02-REQ-35]
okrs: []
invariants: [INV-1, INV-2, INV-5]
context: [docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml, docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md]
after: [2]
refined: true
hitl: false
risk: medium
---

# Backend : « vu » et « en train d'écrire »

## Description

Un ami voit « vu » sous ses messages lus par l'autre et reçoit « en train d'écrire » quand l'autre tape, sans que ces signaux touchent `seq`. La story ajoute la trame client `typing` à `gateway`.

## Requirements

Route, trames, sujet et bornes : [contract.yaml](../arch-epic-amis-et-mp/contract.yaml) (`http.core`, `websocket`, `nats_core`, `limits`). Flux : [arch-epic, Saisie en cours et « Vu »](../arch-epic-amis-et-mp/arch-epic-amis-et-mp.md#component-and-state-flows).

« Vu »

- **E02-REQ-33 — Position de lecture :** QUAND un participant soumet `PUT /read-marker` avec un `seq`, `core` doit enregistrer sa position de lecture et répondre `204`.
- **E02-REQ-33 — Livraison entre amis :** QUAND un participant ami change sa position de lecture, `core` doit livrer `read_marker.updated` aux deux participants.
- **E02-REQ-33 — Sans amitié :** PENDANT QUE les participants ne sont pas amis, `core` doit livrer `read_marker.updated` aux seules connexions de son auteur.
- **E02-REQ-33 — Liste :** QUAND un participant appelle `GET /conversations`, `core` doit rendre la position de l'autre participant seulement avec une amitié acceptée.
- **E02-REQ-34 — Sans recul :** SI le `seq` soumis est inférieur à la position enregistrée, ALORS `core` doit garder la position enregistrée (AD-33).
- **Borne :** SI le `seq` soumis dépasse le `seq` courant de la conversation, ALORS `core` doit enregistrer le `seq` courant.
- **Seq inchangé :** QUAND `core` enregistre une position de lecture, `core` doit laisser le `seq` de la conversation inchangé (AD-29).

« En train d'écrire »

- **Trame client :** QUAND `gateway` reçoit une trame `typing`, `gateway` doit publier `gateway.typing.started` avec l'utilisateur et la conversation.
- **Débit de saisie :** SI une connexion envoie une seconde trame `typing` moins de 3 s après la précédente, ALORS `gateway` doit l'ignorer.
- **Abonnement :** `core` doit s'abonner à `gateway.typing.started` sur NATS core.
- **E02-REQ-35 — Saisie :** QUAND `core` reçoit `gateway.typing.started` d'un participant ami, `core` doit livrer `typing.started` à l'autre participant.
- **E02-REQ-35 — Saisie refusée :** SI l'émetteur n'est pas participant, ou n'est pas ami de l'autre participant, ALORS `core` doit ignorer le signal.
- **Seq de saisie :** QUAND `core` livre `typing.started`, `core` doit laisser le `seq` de la conversation inchangé (AD-29).

## Invariants & Boundaries

- Binding invariants: `INV-1` (autorisation côté backend), `INV-2` (lecture réservée), `INV-5` (blocage) ; AD-29, AD-32, AD-33.
- Must not change: `activity` et le calcul de la présence dans `gateway` (E01) ; le chemin d'envoi de la story 2.
- Hors story : effacement de l'indicateur après 5 s ou à l'arrivée d'un message (E02-REQ-36, E02-REQ-37), règle du client, story 8.

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E02-REQ-33 | B pose `seq` 5 | `204` ; `read_marker.updated` à A et B ; `seq` de la conversation inchangé | `cargo test -p core` |
| E02-REQ-34 | B pose 5, puis 3 | position 5 | `cargo test -p core` |
| Borne | B pose 999 dans une conversation à `seq` 7 | position 7 | `cargo test -p core` |
| E02-REQ-33 | A retire B, puis B pose sa position | `204` ; trame aux seules connexions de B ; `GET /conversations` de A sans position de B | `cargo test -p core` |
| INV-2 | un tiers pose une position | `404 not_found` | `cargo test -p core` |
| E02-REQ-35 | `gateway.typing.started` de B, ami | `typing.started` à A | `cargo test -p core` |
| E02-REQ-35 | signal d'un tiers ; d'un ancien ami | aucune livraison | `cargo test -p core` |
| Débit | deux trames `typing` en 1 s sur une connexion | un seul `gateway.typing.started` | `cargo test -p gateway` |

Verify: sur la pile `compose`, avec `curl` et deux `websocat` : B pose sa position de lecture, A reçoit `read_marker.updated` ; B envoie une trame `typing`, A reçoit `typing.started` ; une seconde trame dans les 3 s ne livre rien. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-amis-et-mp/epic-amis-et-mp.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md (AD-29, AD-32, AD-33), section Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml, sections http.core, websocket, nats_core, limits
