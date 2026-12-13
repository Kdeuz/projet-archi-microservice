---
type: epic
title: Pièces jointes
parent: initiative-messagerie
covers: [E07, CAP-9]
okrs: []
invariants: [INV-1, INV-2, INV-3, INV-7]
sources:
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
companions:
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
after: []
refined: false
risk: medium
---

# Pièces jointes

## Description

Les membres partagent des fichiers dans toutes les conversations ([Epic map, E07](../../prd-messagerie/prd-messagerie.md#e07-pièces-jointes)). L'epic étend aux pièces jointes l'envoi de fichier et l'URL signée posés par E01 (AD-10).

## Outcome

Un membre partage une photo, un document et un GIF dans un MP, un groupe et un salon.

## OKRs

Aucun OKR porté par cet epic.

## Invariants

Texte dans l'[initiative](../../initiative-messagerie.md#invariants).

- **INV-1 — Autorisation côté backend.**
- **INV-2 — Lecture réservée.**
- **INV-3 — Message confirmé, message persisté.**
- **INV-7 — Suppression et retrait effectifs.**

## Done when

- Un membre envoie une photo, un document et un GIF dans un MP, un groupe et un salon.
- Un utilisateur sans accès à la conversation ne lit pas la pièce jointe : `media` refuse une URL expirée ou mal signée (INV-2, AD-10).
- Après la suppression ou le retrait du message, `media` efface le fichier et toute URL signée vers lui échoue (INV-7).
- Le backend refuse un fichier hors des limites fixées par OQ-9.

## Boundaries

- Touch point: API de GIF — recherche et liens de GIF, si OQ-7 la retient ; owner: epic-pieces-jointes
- Touch point: stockage des fichiers — pièces jointes ; owner: epic-comptes-et-profils

## References

- parent — docs/initiative-messagerie/initiative-messagerie.md, sections Capabilities, Invariants, Notes
- prd — docs/initiative-messagerie/prd-messagerie/prd-messagerie.md, section Epic map E07
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md, sections Capability map, AD-9, AD-10

## Notes

- Open question: OQ-7 — API de GIF tierce, ou GIF envoyés comme fichiers seulement. Porteur du produit après veille, à l'inception de cet epic. Une API ajoute epic-messages-enrichis (crate `egress-guard`) à l'`after` de cet epic.
- Open question: OQ-9 — Taille maximale et types acceptés des pièces jointes. Porteur du produit, à l'inception de cet epic.
