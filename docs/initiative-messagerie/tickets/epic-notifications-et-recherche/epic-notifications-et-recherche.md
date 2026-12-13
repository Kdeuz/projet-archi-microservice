---
type: epic
title: Notifications et recherche
parent: initiative-messagerie
covers: [E08, CAP-10]
okrs: [OKR-2]
invariants: [INV-1, INV-2, INV-7]
sources:
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
companions:
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
after: []
refined: false
risk: medium
---

# Notifications et recherche

## Description

Un membre ne rate rien et retrouve un ancien message ([Epic map, E08](../../prd-messagerie/prd-messagerie.md#e08-notifications-et-recherche)). La recherche utilise le plein texte de PostgreSQL (AD-13). Le Web Push passe par la crate `egress-guard` de E06 (AD-9).

## Outcome

Un membre ne rate aucune mention, voit ses non-lus et retrouve un ancien message par la recherche.

## OKRs

Bandes et mesure en production : [initiative, OKRs](../../initiative-messagerie.md#okrs).

| ID | Measure | Baseline | Passable | Good | Excellent | How Measured | Owning Stories |
| --- | --- | --- | --- | --- | --- | --- | --- |
| OKR-2 | Connectés simultanés avec OKR-1 au niveau Bon | aucune | 50 | 500 | 5 000 | Test de charge en fin d'epic, clients simulés | à découper |

## Invariants

Texte dans l'[initiative](../../initiative-messagerie.md#invariants).

- **INV-1 — Autorisation côté backend.**
- **INV-2 — Lecture réservée.**
- **INV-7 — Suppression et retrait effectifs.**

## Done when

- Un membre hors de l'onglet reçoit une notification de mention.
- Un membre voit ses non-lus et met un salon ou un serveur en sourdine.
- Un membre retrouve un ancien message. La recherche ne montre jamais un message illisible pour lui, supprimé ou retiré (INV-2, INV-7).
- Le test de charge en fin d'epic tient OKR-1 Passable (≤ 1 s au p95) avec 50 connectés et rapporte OKR-2.

## Boundaries

- Non-goal: moteur de recherche hors de PostgreSQL (AD-13).
- Touch point: Web Push — notifications hors de l'onglet ; owner: epic-notifications-et-recherche

## References

- parent — docs/initiative-messagerie/initiative-messagerie.md, sections Capabilities, OKRs, Invariants
- prd — docs/initiative-messagerie/prd-messagerie/prd-messagerie.md, section Epic map E08
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md, sections Capability map, AD-9, AD-13
- adr — docs/adr/ADR-0004-pile-technique.md

## Notes

- Unknown: l'`arch-epic` de cet epic choisit le service qui envoie les Web Push (arch-spine, Explicitly deferred decisions).
