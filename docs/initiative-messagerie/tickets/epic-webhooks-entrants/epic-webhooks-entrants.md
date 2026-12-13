---
type: epic
title: Webhooks entrants
parent: initiative-messagerie
covers: [E10, CAP-12]
okrs: []
invariants: [INV-1, INV-3]
sources:
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
companions:
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
after: []
refined: false
risk: low
---

# Webhooks entrants

## Description

Un service externe poste dans un salon ([Epic map, E10](../../prd-messagerie/prd-messagerie.md#e10-webhooks-entrants)). Un message de webhook suit le chemin d'envoi d'un message de membre, porte de modération comprise (AD-16).

## Outcome

Un service externe poste dans un salon par l'URL d'un webhook, et un admin révoque ce webhook.

## OKRs

Aucun OKR porté par cet epic.

## Invariants

Texte dans l'[initiative](../../initiative-messagerie.md#invariants).

- **INV-1 — Autorisation côté backend.**
- **INV-3 — Message confirmé, message persisté.**

## Done when

- Un admin qui a le droit de gérer les webhooks crée un webhook pour un salon.
- Un service externe poste par l'URL du webhook, et le message traverse `moderation_gate` (AD-8, AD-16).
- Après la révocation, le backend refuse chaque requête sur l'URL du webhook.

## Boundaries

- Non-goal: API publique pour bots. Les webhooks entrants restent la seule intégration.
- Touch point: service externe — message posté par webhook entrant ; owner: epic-webhooks-entrants

## References

- parent — docs/initiative-messagerie/initiative-messagerie.md, sections Capabilities, Invariants
- prd — docs/initiative-messagerie/prd-messagerie/prd-messagerie.md, section Epic map E10
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md, sections Capability map, Contract index, AD-8, AD-16
