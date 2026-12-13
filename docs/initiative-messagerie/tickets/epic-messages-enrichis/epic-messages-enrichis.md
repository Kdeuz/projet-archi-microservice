---
type: epic
title: Messages enrichis
parent: initiative-messagerie
covers: [E06, CAP-8]
okrs: []
invariants: [INV-1, INV-2]
sources:
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
companions:
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
after: []
refined: false
risk: medium
---

# Messages enrichis

## Description

Les membres enrichissent leurs échanges dans toutes les conversations ([Epic map, E06](../../prd-messagerie/prd-messagerie.md#e06-messages-enrichis)). L'epic construit la crate `egress-guard` (AD-9) pour l'aperçu des liens. E08 la réutilise, et E07 aussi si OQ-7 retient une API de GIF.

## Outcome

Les membres réagissent, épinglent, mentionnent, répondent en citant, ouvrent un fil, mettent en forme et votent, dans les MP, les groupes et les salons.

## OKRs

Aucun OKR porté par cet epic.

## Invariants

Texte dans l'[initiative](../../initiative-messagerie.md#invariants).

- **INV-1 — Autorisation côté backend.**
- **INV-2 — Lecture réservée.**

## Done when

- Un membre réagit, épingle, mentionne, répond en citant, ouvre un fil, met en forme en Markdown et crée un sondage, dans un MP, un groupe et un salon.
- Le client rend le Markdown par une liste blanche d'éléments Lit, sans HTML fourni par un utilisateur (arch-spine, Consistency conventions).
- L'aperçu d'un lien vers une adresse privée, de boucle locale ou lien-local échoue, redirections comprises (AD-9).

## Boundaries

- Non-goal: notification de mention : epic-notifications-et-recherche.
- Touch point: pages web externes — métadonnées lues pour l'aperçu des liens ; owner: epic-messages-enrichis

## References

- parent — docs/initiative-messagerie/initiative-messagerie.md, sections Capabilities, Invariants
- prd — docs/initiative-messagerie/prd-messagerie/prd-messagerie.md, section Epic map E06
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md, sections Capability map, AD-9, Consistency conventions

## Notes

- Unknown: l'`arch-epic` de cet epic fixe les plafonds de durée et de taille de la garde de sortie (arch-spine, AD-9).
