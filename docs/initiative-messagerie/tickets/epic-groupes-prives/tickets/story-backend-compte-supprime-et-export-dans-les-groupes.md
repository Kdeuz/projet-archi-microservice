---
id: 5
type: story
title: "Backend : compte supprimé et export dans les groupes"
parent: epic-groupes-prives
covers: [E03-REQ-41, E03-REQ-42, E03-REQ-43, E01-REQ-36, E01-REQ-42]
okrs: []
invariants: [INV-7, INV-8]
context: [docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml, docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md, docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md, docs/adr/ADR-0005-consommateur-sans-perte.md]
after: [4]
refined: true
hitl: false
risk: high
---

# Backend : compte supprimé et export dans les groupes

## Description

Un compte supprimé quitte chacun de ses groupes, avec succession d'admin et suppression d'un groupe vide, et son identifiant disparaît du journal d'audit. Un export contient les appartenances de l'utilisateur à ses groupes.

## Requirements

Étapes du consommateur : [arch-epic, Suppression d'un compte](../arch-epic-groupes-prives/arch-epic-groupes-prives.md#component-and-state-flows). Ordre des verrous : AD-39. Règle de base : AD-34 de l'[arch-epic de E02](../../epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md). Part d'export : [contract.yaml](../arch-epic-groupes-prives/contract.yaml) (`export_parts`).

Suppression d'un compte

- **Ordre des verrous :** QUAND `core` traite `identity.user.deleted`, `core` doit verrouiller en `FOR UPDATE` les espaces du compte par `id` croissant, puis `profile_copies` du compte.
- **E03-REQ-41 — Compte supprimé :** QUAND `core` traite `identity.user.deleted`, `core` doit supprimer chaque ligne `members` du compte.
- **Succession :** QUAND le compte supprimé est admin d'un groupe, `core` doit appliquer la succession sans successeur désigné de la story 3.
- **Groupe vide :** QUAND le compte supprimé est le dernier membre d'un groupe, `core` doit supprimer ce groupe comme au départ du dernier membre.
- **Livraisons :** QUAND `core` a commité le traitement, `core` doit livrer `member.left` puis, après une succession, `space.updated` aux membres restants.
- **Hors journal :** QUAND `core` traite `identity.user.deleted`, `core` doit laisser sans ligne nouvelle `audit_log` pour ces départs et successions.
- **E03-REQ-42 — Journal anonymisé :** QUAND `core` traite `identity.user.deleted`, `core` doit remplacer chaque `actor_id` et chaque `target_user_id` du compte par un même UUID aléatoire.
- **Pseudonyme non gardé :** QUAND `core` a remplacé l'identifiant du compte dans `audit_log`, `core` doit ne garder aucun lien entre ce pseudonyme et le compte.
- **E01-REQ-42 — Messages de groupe :** QUAND `core` traite `identity.user.deleted`, `core` doit garder les messages de groupe du compte avec un auteur anonyme, comme en MP (AD-34).
- **Rejeu :** SI `core` reçoit de nouveau `identity.user.deleted` pour un compte déjà traité, ALORS `core` doit acquitter le message sans autre changement.

Export

- **E03-REQ-43 — Export :** QUAND `core` traite `identity.export.requested`, `core` doit produire la part `core.memberships` en CSV.
- **E01-REQ-36 — Contenu de la part :** QUAND `core` produit `core.memberships`, `core` doit y écrire une ligne par espace de l'utilisateur, avec identifiant, type, nom, pseudo de groupe, `is_admin` et date d'entrée.
- **Part attendue :** `identity` doit compter `core.memberships` parmi les parts attendues d'un export.
- **Messages de groupe :** QUAND `core` produit `core.messages`, `core` doit y inclure les messages de groupe écrits par l'utilisateur.

## Invariants & Boundaries

- Binding invariants: `INV-7` (suppression et retrait effectifs), `INV-8` (journal d'audit) ; AD-11, AD-34 amendé, AD-39, AD-42 ; ADR-0005.
- Must not change: anonymisation des MP et effacement des relations (story 2.4) ; parts d'export `core.friendships`, `core.blocks`, `core.messages` pour les MP.
- Hors story : écran d'export (story 1.11).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E03-REQ-41 | A, membre de deux groupes, supprime son compte | aucune ligne `members` de A ; `member.left` aux restants | `cargo test -p core` |
| Succession | A était admin avec B et C | membre le plus ancien admin ; `space.updated` ; aucune ligne d'audit | `cargo test -p core` |
| Groupe vide | A, seul membre restant | groupe supprimé ; `core.file.released` pour ses images | `cargo test -p core` |
| E03-REQ-42 | A avait retiré un message et exclu D | `actor_id` de ces lignes = même pseudonyme ; identifiant de A absent de `audit_log` | `cargo test -p core` |
| E01-REQ-42 | messages de A dans un groupe | lisibles par B ; `author_id` `null` | `cargo test -p core` |
| Ordre des verrous | suppression de A concurrente d'un envoi de A dans le groupe | aucun interblocage ; message final anonymisé | `cargo test -p core` |
| Rejeu | `identity.user.deleted` reçu deux fois | état identique après le second | `cargo test -p core` |
| E03-REQ-43, E01-REQ-36 | export de B | `core.memberships` avec une ligne par groupe ; messages de groupe dans `core.messages` | `cargo test -p core`, `cargo test -p identity` |

Verify: sur la pile `compose`, avec `curl` : A, admin d'un groupe avec B et C, retire un message puis supprime son compte ; B devient admin ; les messages de A restent avec `author_id` `null` ; `psql` montre que `audit_log` ne contient plus l'identifiant de A ; un export de B contient `core.memberships`. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-groupes-prives/epic-groupes-prives.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md (AD-39, AD-42), section Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml, section export_parts
- architecture — docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md (AD-34)
- adr — docs/adr/ADR-0005-consommateur-sans-perte.md

## Notes

- Vérification au-delà des critères (risque élevé) : `grep` de l'identifiant de A sur un dump de la base `core` après traitement ne trouve que `profile_copies` anonymisée, ou rien.
