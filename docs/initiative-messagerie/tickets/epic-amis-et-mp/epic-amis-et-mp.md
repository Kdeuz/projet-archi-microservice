---
type: epic
title: Amis et MP
parent: initiative-messagerie
covers: [E02, CAP-2, CAP-3, CAP-4]
okrs: [OKR-1, OKR-2]
invariants: [INV-1, INV-2, INV-3, INV-4, INV-5, INV-7]
sources:
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
companions:
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
after: []
refined: false
risk: high
---

# Amis et MP

## Description

Deux utilisateurs deviennent amis et discutent en MP, en temps réel ([Epic map, E02](../../prd-messagerie/prd-messagerie.md#e02-amis-et-mp)). L'epic pose le cœur des messages que E03 à E10 réutilisent : conversation, `seq` par conversation (AD-5), chemin d'envoi, position de lecture, copie des profils dans `core` (AD-12), événements WebSocket vers le client.

## Outcome

Deux amis échangent en MP en temps réel, avec « vu » et « en train d'écrire », et un blocage coupe le contact.

## OKRs

Bandes et mesure en production : [initiative, OKRs](../../initiative-messagerie.md#okrs).

| ID | Measure | Baseline | Passable | Good | Excellent | How Measured | Owning Stories |
| --- | --- | --- | --- | --- | --- | --- | --- |
| OKR-1 | Latence de livraison, p95 | aucune | ≤ 1 s | ≤ 300 ms | ≤ 100 ms | Test de charge en fin d'epic ; sonde de `core` et du client (route fixée par l'`arch-epic` de cet epic) | à découper |
| OKR-2 | Connectés simultanés avec OKR-1 au niveau Bon | aucune | 50 | 500 | 5 000 | Test de charge en fin d'epic, clients simulés ; `gateway` compte les connexions | à découper |

## Invariants

Texte dans l'[initiative](../../initiative-messagerie.md#invariants).

- **INV-1 — Autorisation côté backend.**
- **INV-2 — Lecture réservée.**
- **INV-3 — Message confirmé, message persisté.**
- **INV-4 — Ordre unique.**
- **INV-5 — Blocage.**
- **INV-7 — Suppression et retrait effectifs.**

## Done when

- A envoie une demande d'ami et B l'accepte. Ils échangent, éditent et suppriment des messages en MP, en temps réel.
- Un MP affiche « vu » et « en train d'écrire ».
- Deux amis voient la présence l'un de l'autre ; un ami invisible apparaît hors ligne (E01-REQ-33).
- Quand A bloque B, le backend refuse chaque MP et chaque demande d'ami de B vers A (INV-5).
- Un message supprimé n'apparaît plus dans aucune lecture ultérieure (INV-7).
- Après la suppression d'un compte, ses messages restent lisibles et leur auteur n'est plus identifiable (OQ-8, E01-REQ-42).
- Le test de charge à 50 utilisateurs connectés tient OKR-1 Passable (≤ 1 s au p95) et rapporte OKR-2.

## Boundaries

- Non-goal: « vu » dans les salons. Il ne vaut que dans les MP et les groupes privés.
- Non-goal: groupes privés (epic-groupes-prives), salons (epic-serveurs-et-salons), réactions et mentions (epic-messages-enrichis), pièces jointes (epic-pieces-jointes).

## References

- parent — docs/initiative-messagerie/initiative-messagerie.md, sections Capabilities, OKRs, Invariants
- prd — docs/initiative-messagerie/prd-messagerie/prd-messagerie.md, sections Epic map E02, Shared nouns and seams
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md, sections Capability map, Contract index, AD-5, AD-12, AD-16
- adr — docs/adr/ADR-0002-bus-nats-et-outbox.md

## Notes

- Unknown: l'`arch-epic` de cet epic tranche la forme de la resynchronisation après un trou de `seq`, la route de la sonde OKR-1 et les métriques au-delà des journaux (arch-spine, Explicitly deferred decisions).
