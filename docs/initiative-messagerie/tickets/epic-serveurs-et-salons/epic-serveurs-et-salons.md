---
type: epic
title: Serveurs et salons
parent: initiative-messagerie
covers: [E04, CAP-4, CAP-5]
okrs: [OKR-1, OKR-2]
invariants: [INV-1, INV-2, INV-3, INV-4, INV-6]
sources:
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
companions:
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
after: []
refined: false
risk: high
---

# Serveurs et salons

## Description

Une communauté a son serveur, ses salons, ses catégories, et invite par lien ([Epic map, E04](../../prd-messagerie/prd-messagerie.md#e04-serveurs-et-salons)). L'epic reprend Espace et Membre de E03. Le chemin d'envoi de `core` reçoit l'étape `moderation_gate`, vide ; E09 y branche le classifieur (AD-8).

## Outcome

Un admin crée un serveur et ses salons, et un membre rejoint par lien d'invitation puis discute dans un salon en temps réel.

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
- **INV-6 — Bannissement.**

## Done when

- Un admin crée un serveur, des catégories et des salons. Il personnalise le serveur : nom, photo, fond, pseudo propre au serveur.
- Un membre rejoint le serveur par un lien d'invitation, qui porte une expiration et un nombre d'utilisations, puis discute dans un salon.
- Les membres d'un serveur voient la présence les uns des autres ; un membre invisible apparaît hors ligne (E01-REQ-33).
- Chaque message de salon traverse l'étape `moderation_gate`, vide (AD-8).
- Le test de charge à 50 utilisateurs connectés tient OKR-1 Passable (≤ 1 s au p95) et rapporte OKR-2.
- Le même test mesure OKR-1 à 500 connectés. S'il manque OKR-1 Bon, la livraison par conversation se décide par ADR (arch-spine, Explicitly deferred decisions).

## Boundaries

- Non-goal: rôles, droits, kick et ban : epic-droits-et-moderation-manuelle.
- Non-goal: classifieur branché sur `moderation_gate` : epic-moderation-automatique.
- Touch point: stockage des fichiers — photo et fond du serveur ; owner: epic-comptes-et-profils

## References

- parent — docs/initiative-messagerie/initiative-messagerie.md, sections Capabilities, Invariants, Notes
- prd — docs/initiative-messagerie/prd-messagerie/prd-messagerie.md, sections Epic map E04, Shared nouns and seams
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md, sections Capability map, Contract index, AD-3, AD-8
- adr — docs/adr/ADR-0001-decoupage-en-services.md
