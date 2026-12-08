---
type: epic
title: Comptes et profils
parent: initiative-messagerie
covers: [E01, CAP-1, CAP-2]
okrs: []
invariants: [INV-12]
sources:
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
companions:
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
after: []
refined: false
risk: medium
---

# Comptes et profils

## Description

Un visiteur crée un compte, se connecte, règle son profil et sa présence ([Epic map, E01](../../prd-messagerie/prd-messagerie.md#e01-comptes-et-profils)). L'epic pose aussi le socle des epics suivants : pile `compose`, services `web`, `identity`, `gateway` et `media`, outbox vers NATS (AD-6), jeton d'accès (AD-7), envoi de fichier avec URL signée (AD-10). Ses contrats sont listés dans le [Contract index](../../arch-spine-messagerie/arch-spine-messagerie.md#contract-index).

## Outcome

Un visiteur devient un utilisateur connecté, avec profil et présence, et garde la maîtrise de ses données par l'export et la suppression du compte.

## OKRs

Aucun OKR porté par cet epic.

## Invariants

Texte dans l'[initiative](../../initiative-messagerie.md#invariants).

- **INV-12 — Mot de passe.**

## Done when

- Un utilisateur crée un compte, se connecte et réinitialise son mot de passe. En local, l'e-mail arrive dans Mailpit.
- Un utilisateur voit la présence d'un autre utilisateur : en ligne, absent, ne pas déranger, hors ligne.
- Un utilisateur règle son pseudo global et son avatar.
- Un utilisateur exporte ses données, puis supprime son compte, selon la réponse à OQ-8.
- `identity` stocke chaque mot de passe haché en Argon2id (INV-12, AD-7).

## Boundaries

- Non-goal: amis, blocage, « vu » et « en train d'écrire » : epic-amis-et-mp.
- Touch point: service d'e-mail — vérification et mot de passe oublié ; Mailpit en local ; owner: epic-comptes-et-profils
- Touch point: stockage des fichiers — avatar ; owner: epic-comptes-et-profils

## References

- parent — docs/initiative-messagerie/initiative-messagerie.md, sections Capabilities, Invariants, Notes
- prd — docs/initiative-messagerie/prd-messagerie/prd-messagerie.md, section Epic map, E01
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md, sections Capability map, Contract index, Explicitly deferred decisions
- adr — docs/adr/ADR-0002-bus-nats-et-outbox.md
- adr — docs/adr/ADR-0003-jetons-et-session.md
- adr — docs/adr/ADR-0004-pile-technique.md

## Notes

- Open question: OQ-8 — Messages d'un compte supprimé : effacés ou anonymisés, et dans quel délai. Porteur du produit, à l'inception de cet epic.
- Unknown: l'`arch-epic` de cet epic tranche qui voit la présence, le routeur du client Lit, la durée des URL signées et la compatibilité de TypeScript 7 avec Lit 3 et Vite 8 (arch-spine, Explicitly deferred decisions, Open questions).
