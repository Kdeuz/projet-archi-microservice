---
type: epic
title: Groupes privés
parent: initiative-messagerie
covers: [E03, CAP-4, CAP-5]
okrs: [OKR-1, OKR-2]
invariants: [INV-1, INV-2, INV-3, INV-4, INV-7, INV-8]
sources:
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
companions:
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
after: []
refined: false
risk: medium
---

# Groupes privés

## Description

Des amis discutent à plusieurs dans un groupe privé que son admin règle ([Epic map, E03](../../prd-messagerie/prd-messagerie.md#e03-groupes-privés)). L'epic définit Espace et Membre, que E04 reprend. Il ouvre aussi le journal d'audit, que E05 étend ([initiative, Notes](../../initiative-messagerie.md#notes)).

## Outcome

Un admin crée un groupe privé, le personnalise, règle qui ajoute des membres et retire un message, et les membres y discutent en temps réel.

## OKRs

Bandes et mesure en production : [initiative, OKRs](../../initiative-messagerie.md#okrs).

| ID | Measure | Baseline | Passable | Good | Excellent | How Measured | Owning Stories |
| --- | --- | --- | --- | --- | --- | --- | --- |
| OKR-1 | Latence de livraison, p95 | aucune | ≤ 1 s | ≤ 300 ms | ≤ 100 ms | Test de charge en fin d'epic | à découper |
| OKR-2 | Connectés simultanés avec OKR-1 au niveau Bon | aucune | 50 | 500 | 5 000 | Test de charge en fin d'epic, clients simulés | à découper |

## Invariants

Texte dans l'[initiative](../../initiative-messagerie.md#invariants).

- **INV-1 — Autorisation côté backend.**
- **INV-2 — Lecture réservée.**
- **INV-3 — Message confirmé, message persisté.**
- **INV-4 — Ordre unique.**
- **INV-7 — Suppression et retrait effectifs.**
- **INV-8 — Journal d'audit.**

## Done when

- Un admin crée un groupe avec des amis et lui donne un nom, une photo et un fond. Chaque membre y porte un pseudo propre au groupe.
- Les membres d'un groupe voient la présence les uns des autres ; un membre invisible apparaît hors ligne (E01-REQ-33).
- L'admin choisit « seul l'admin ajoute des membres » ou « tout membre ajoute des membres », et le backend applique ce réglage (INV-1).
- L'admin retire un message. Son contenu n'apparaît plus dans aucune lecture ultérieure (INV-7), et l'action entre au journal d'audit (INV-8, AD-14).
- Le test de charge en fin d'epic tient OKR-1 Passable (≤ 1 s au p95) avec 50 connectés et rapporte OKR-2.

## Boundaries

- Non-goal: droits personnalisables par membre (inviter, mute temporaire, bannir) : epic-droits-et-moderation-manuelle.
- Non-goal: classifieur dans les groupes privés (OQ-1).
- Touch point: stockage des fichiers — photo et fond du groupe ; owner: epic-comptes-et-profils

## References

- parent — docs/initiative-messagerie/initiative-messagerie.md, sections Capabilities, Invariants, Notes
- prd — docs/initiative-messagerie/prd-messagerie/prd-messagerie.md, sections Epic map E03, Shared nouns and seams
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md, sections Capability map, AD-10, AD-14
