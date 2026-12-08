---
type: epic
title: Modération automatique
parent: initiative-messagerie
covers: [E09, CAP-11]
okrs: [OKR-3, OKR-4, OKR-5]
invariants: [INV-8, INV-9, INV-10, INV-11]
sources:
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
companions:
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
  - docs/veille/classifieur-moderation.md
after: []
refined: false
risk: high
---

# Modération automatique

## Description

Dans les serveurs, le classifieur juge chaque message et alerte un modérateur ou supprime le message ([Epic map, E09](../../prd-messagerie/prd-messagerie.md#e09-modération-automatique)). Le `classifier` rend un score ; `core` décide et écrit ([AI and probabilistic boundaries](../../arch-spine-messagerie/arch-spine-messagerie.md#ai-and-probabilistic-boundaries)). Le banc d'essai est une story sans `after` : il démarre en parallèle de E01 dès que OQ-3 est tranchée ([initiative, Notes](../../initiative-messagerie.md#notes)).

## Outcome

Dans les serveurs, un message bannissable ouvre une alerte qu'un modérateur traite, et le modèle en service atteint au moins OKR-3 Passable.

## OKRs

Bandes et mesure en production : [initiative, OKRs](../../initiative-messagerie.md#okrs).

| ID | Measure | Baseline | Passable | Good | Excellent | How Measured | Owning Stories |
| --- | --- | --- | --- | --- | --- | --- | --- |
| OKR-3 | Rappel du classifieur sur le jeu de test maison | aucune | ≥ 0,70 | ≥ 0,85 | ≥ 0,95 | Jeu de test maison à chaque version du modèle ; en production, lecture chaque semaine | à découper |
| OKR-4 | Part des alertes du classifieur qu'un modérateur confirme | aucune | ≥ 60 % | ≥ 80 % | ≥ 95 % | Verdicts des modérateurs au journal d'audit, chaque semaine | à découper |
| OKR-5 | Délai entre l'envoi d'un message bannissable détecté et son masquage, p95 | aucune | ≤ 10 s | ≤ 1 s | 0 s | Horodatages d'envoi et de masquage au journal d'audit, chaque semaine | à découper |

## Invariants

Texte dans l'[initiative](../../initiative-messagerie.md#invariants).

- **INV-8 — Journal d'audit.**
- **INV-9 — Livraison sans verdict.**
- **INV-10 — Alerte sans verdict.**
- **INV-11 — Édition jugée.**

## Done when

- Sur le jeu de test maison, la version du modèle atteint OKR-3 Passable (rappel ≥ 0,70) et une précision de 0,60. Au banc d'essai, le p95 du temps de score reste sous le budget de verdict.
- En service, un message bannissable ouvre une alerte qu'un modérateur traite, et chaque action entre au journal d'audit (INV-8).
- Sans verdict dans le budget, le backend livre le message et ouvre une alerte (INV-9, INV-10).
- Une édition d'un message de serveur repasse par le classifieur (INV-11).
- Le journal d'audit fournit chaque semaine les verdicts et les horodatages de OKR-4 et OKR-5.

## Boundaries

- Non-goal: classifieur dans les groupes privés, sauf réponse contraire à OQ-1.
- Non-goal: entraînement sur des messages de production sans décision du porteur du produit (arch-spine, Explicitly deferred decisions).
- Touch point: modèle du classifieur — poids et jeux de données de Hugging Face, sous licence ; owner: epic-moderation-automatique

## References

- parent — docs/initiative-messagerie/initiative-messagerie.md, sections Capabilities, OKRs, Invariants, Notes
- prd — docs/initiative-messagerie/prd-messagerie/prd-messagerie.md, sections Epic map E09, Journeys UJ-3, Deferred decisions and risks
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md, sections AI and probabilistic boundaries, AD-8, AD-14
- research — docs/veille/classifieur-moderation.md

## Notes

- Open question: OQ-1 — Les groupes privés n'ont-ils aucun classifieur ? Porteur du produit, à l'inception de cet epic.
- Open question: OQ-2 — Mode du classifieur et budget de verdict. Porteur du produit, à l'inception de cet epic.
- Open question: OQ-3 — Définition de « bannissable » et jeu de test maison. Porteur du produit, avant le banc d'essai.
- Open question: OQ-4 — Moteur d'inférence et modèle. Winston, par ADR après le banc d'essai.
