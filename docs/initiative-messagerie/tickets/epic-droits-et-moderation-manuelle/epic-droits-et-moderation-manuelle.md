---
type: epic
title: Droits et modération manuelle
parent: initiative-messagerie
covers: [E05, CAP-6, CAP-7]
okrs: [OKR-4, OKR-5]
invariants: [INV-1, INV-2, INV-6, INV-7, INV-8]
sources:
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
companions:
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
after: []
refined: false
risk: medium
---

# Droits et modération manuelle

## Description

Admins et modérateurs règlent rôles et droits et sanctionnent, dans les serveurs et les groupes privés ([Epic map, E05](../../prd-messagerie/prd-messagerie.md#e05-droits-et-modération-manuelle)). L'epic introduit Rôle et Droit, et y range les règles d'admin de E03. Il étend le journal d'audit ouvert par E03 et crée l'alerte de modération, que E09 reprend.

## Outcome

Un modérateur sanctionne un membre et traite un signalement, et chaque action reste au journal d'audit avec ce qu'il faut pour mesurer OKR-4 et OKR-5.

## OKRs

Bandes et mesure en production : [initiative, OKRs](../../initiative-messagerie.md#okrs). Lecture chaque semaine après la mise en service de E09.

| ID | Measure | Baseline | Passable | Good | Excellent | How Measured | Owning Stories |
| --- | --- | --- | --- | --- | --- | --- | --- |
| OKR-4 | Part des alertes du classifieur qu'un modérateur confirme | aucune | ≥ 60 % | ≥ 80 % | ≥ 95 % | Verdicts des modérateurs au journal d'audit | à découper |
| OKR-5 | Délai entre l'envoi d'un message bannissable détecté et son masquage, p95 | aucune | ≤ 10 s | ≤ 1 s | 0 s | Horodatages d'envoi et de masquage au journal d'audit | à découper |

## Invariants

Texte dans l'[initiative](../../initiative-messagerie.md#invariants).

- **INV-1 — Autorisation côté backend.**
- **INV-2 — Lecture réservée.**
- **INV-6 — Bannissement.**
- **INV-7 — Suppression et retrait effectifs.**
- **INV-8 — Journal d'audit.**

## Done when

- Un admin crée un rôle et ses droits, et accorde un droit en propre à un membre, dans un serveur et dans un groupe privé.
- Un modérateur rend un membre muet pour une durée, l'exclut et le bannit. Le banni ne revient pas, lien d'invitation compris (INV-6).
- Un membre banni ou exclu ne reçoit plus aucune livraison sur ses connexions ouvertes (AD-3).
- Un membre signale un message. Un modérateur confirme l'alerte et retire le message, ou la rejette et rétablit le message (INV-7).
- Chaque action de modération entre au journal d'audit, avec le verdict et les horodatages que OKR-4 et OKR-5 lisent (INV-8).

## Boundaries

- Non-goal: alertes ouvertes par le classifieur : epic-moderation-automatique.
- Touch point: droit de gérer les webhooks — créé ici, utilisé par epic-webhooks-entrants ; owner: epic-droits-et-moderation-manuelle

## References

- parent — docs/initiative-messagerie/initiative-messagerie.md, sections Capabilities, OKRs, Invariants, Notes
- prd — docs/initiative-messagerie/prd-messagerie/prd-messagerie.md, sections Epic map E05, Shared nouns and seams, Journeys UJ-3
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md, sections Capability map, AD-3, AD-8, AD-14
