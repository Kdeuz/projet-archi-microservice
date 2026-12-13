---
id: 4
type: story
title: "Backend : compte supprimé et export dans core"
parent: epic-amis-et-mp
covers: [E02-REQ-38, E02-REQ-39, E02-REQ-40, E02-REQ-41, E01-REQ-36, E01-REQ-42]
okrs: []
invariants: [INV-7]
context: [docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml, docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md, docs/adr/ADR-0005-consommateur-sans-perte.md]
after: [3, "1.12"]
refined: true
hitl: false
risk: high
---

# Backend : compte supprimé et export dans core

## Description

Après la suppression d'un compte, ses messages restent lisibles sans auteur identifiable et ses relations disparaissent de `core` ; un export contient ses amitiés, ses blocages et ses messages. `core` consomme `identity.user.deleted` et `identity.export.requested`, et `identity` attend les parts de `core`.

## Requirements

Événements, parts d'export et consommateurs : [contract.yaml](../arch-epic-amis-et-mp/contract.yaml) (`jetstream`, `events`, `export_parts`). Étapes de l'anonymisation : [arch-epic, Suppression d'un compte](../arch-epic-amis-et-mp/arch-epic-amis-et-mp.md#component-and-state-flows).

Suppression d'un compte (AD-34)

- **E01-REQ-42 — Consommateur :** QUAND `core` reçoit `identity.user.deleted`, `core` doit appliquer toute l'anonymisation de ce compte dans une seule transaction.
- **E02-REQ-38 — Messages gardés :** QUAND `core` anonymise un compte, `core` doit garder le contenu de ses messages.
- **E02-REQ-39 — Auteur anonyme :** QUAND `core` anonymise un compte, `core` doit mettre `author_id` à `null` sur ses messages.
- **E02-REQ-38 — MP du survivant :** QUAND `core` anonymise un compte, `core` doit retirer ce compte de ses MP et laisser la lecture à l'autre participant.
- **E02-REQ-40 — Relations effacées :** QUAND `core` anonymise un compte, `core` doit supprimer ses amitiés, ses demandes, ses blocages posés ou reçus et ses positions de lecture.
- **Copie du profil :** QUAND `core` anonymise un compte, `core` doit vider le pseudo et l'avatar de sa copie de profil et la marquer supprimée.
- **Écriture concurrente :** SI une écriture du compte commite avant l'anonymisation, ALORS `core` doit couvrir cette écriture par l'anonymisation.
- **Écriture tardive :** SI le compte envoie un message après l'anonymisation, ALORS `core` doit répondre `403 dm_refused`.
- **Profil après suppression :** SI `core` reçoit `identity.profile.updated` pour un compte marqué supprimé, ALORS `core` doit ignorer l'événement.
- **Aucune livraison :** QUAND `core` anonymise un compte, `core` ne doit livrer aucune trame aux autres utilisateurs.

Export

- **E02-REQ-41 — Parts :** QUAND `core` reçoit `identity.export.requested`, `core` doit écrire les parts `core.friendships`, `core.blocks` et `core.messages` de cet utilisateur dans le seau `export-parts`.
- **E02-REQ-41 — Messages écrits :** `core` doit inclure dans `core.messages` les seuls messages dont l'utilisateur est l'auteur.
- **E02-REQ-41 — Part prête :** QUAND `core` a écrit une part, `core` doit publier `core.export.part_ready` par son outbox.
- **E01-REQ-36 — Parts attendues :** `identity` doit attendre les trois parts `core.*` avant de marquer un export prêt.
- **E01-REQ-36 — Consommateur d'`identity` :** `identity` doit consommer `core.export.part_ready` depuis le flux `CORE`.

## Invariants & Boundaries

- Binding invariants: `INV-7` (suppression effective) ; AD-28, AD-34 ; ADR-0005 (consommateur sans perte).
- Must not change: l'anonymisation et l'export de `identity` et `media` (E01, stories 9, 10 et 12) ; le format ZIP de l'export.
- Hors story : affichage « Utilisateur supprimé » (story 8).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E02-REQ-38, 39 | A et B échangent ; `identity.user.deleted` de A | messages de A lisibles par B, `author_id: null`, contenu gardé | `cargo test -p core` |
| E02-REQ-38 | B appelle `GET /conversations` | MP présent, `peer.user_id: null` | `cargo test -p core` |
| E02-REQ-40 | A avait amis, demandes, blocages, positions | aucune ligne de A restante ; `GET /friends` de B sans A | `cargo test -p core` |
| Écriture concurrente | envoi de A concurrent de la suppression | message final anonymisé | `cargo test -p core` |
| Écriture tardive | envoi de A après la suppression | `403 dm_refused` | `cargo test -p core` |
| Profil après suppression | `identity.profile.updated` de A rejoué après | copie toujours vide | `cargo test -p core` |
| E02-REQ-41 | `identity.export.requested` de B | trois parts dans `export-parts` ; trois `core.export.part_ready` | `cargo test -p core` |
| E02-REQ-41 | B a écrit 3 messages, A 2 dans leur MP | `core.messages` de B : 3 lignes | `cargo test -p core` |
| E01-REQ-36 | parts `identity`, `media`, `core` publiées | export `ready` seulement après la troisième part `core.*` | `cargo test -p identity` |

Verify: sur la pile `compose`, avec `curl` : A et B échangent, A supprime son compte ; B lit toujours le MP, chaque message de A porte `author_id: null`, `GET /friends` de B ne montre plus A ; B demande un export et le ZIP téléchargé contient `core.friendships`, `core.blocks` et `core.messages`. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-amis-et-mp/epic-amis-et-mp.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md (AD-34), sections Story seam contracts, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml, sections jetstream, events, export_parts
- architecture — docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md (AD-28)
- adr — docs/adr/ADR-0005-consommateur-sans-perte.md

## Notes

- Decision: 2026-12-09 — La story change aussi `identity` (parts `core.*` attendues, consommateur de `core.export.part_ready`), touch point de l'epic. `after` pointe 1.12 (consommateur sans perte), dernière story qui touche ce code.
- Risque haut : un auteur encore identifiable après suppression touche la vie privée (OQ-8). Contrôle en plus des critères : chercher en base `core`, après suppression, toute colonne qui porte encore le `user_id` du compte.
- Durable consumer core on IDENTITY filters only identity.profile.updated since story 2.1. This story adds identity.user.deleted and identity.export.requested to the same durable: check that common::consumer's create_consumer accepts the changed filter on the existing durable, or update it, and update the contract note.
