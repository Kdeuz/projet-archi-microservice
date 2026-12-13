---
title: "UX — inscription, activation, connexion, accueil connecté"
template: ux-epic
label: "Epic UX Design"
version: 1.1.0
category: ux-product
description: "Epic UX design: inherits system DESIGN.md; defines epic screens, flows, states, microcopy, and mockups."
not_for: "Initiative-wide design tokens and global IA (`ux-system`); public marketing site (`website-design`); a standalone small tool with no parent system (`ux-quick`); a single story fitting existing screens and tokens (`bmad-build`)."
agents: [bmad-agent-ux-designer]
companions: [EXPERIENCE.md]
facilitation_order: [context-and-inherited-system, screens-and-ia, flows-and-journeys, states-and-edge-cases, component-and-visual-deltas, microcopy-and-accessibility, mockups-and-visual-references, system-impact-and-deferred, open-questions]
guidance: /home/kdeuzx/Documents/ING3/archi_microservice/projet-archi-microservice/.claude/skills/bmod-method/doc-templates/guidance-method.md
rubric: /home/kdeuzx/Documents/ING3/archi_microservice/projet-archi-microservice/.claude/skills/bmod-method/doc-templates/rubric-ux.md
lint: uv run "{project-root}/_bmad/method/scripts/spec_lint.py" "{doc}" "{run}/EXPERIENCE.md"
status: draft
created: "2026-12-12"
updated: "2026-12-12"
view: never
mode: freeform
---

# UX — inscription, activation, connexion, accueil connecté

Design limité à la story 2 de l'epic [Comptes et profils](../epic-comptes-et-profils.md). Contrat détaillé : [EXPERIENCE.md](EXPERIENCE.md). Jetons : [DESIGN.md](DESIGN.md). Maquette interactive : [mockups/comptes-ecrans.html](mockups/comptes-ecrans.html).

## Table of Contents

- [Context and inherited system](#context-and-inherited-system)
- [Screens and IA](#screens-and-ia)
- [Flows and journeys](#flows-and-journeys)
- [States and edge cases](#states-and-edge-cases)
- [Component and visual deltas](#component-and-visual-deltas)
- [Microcopy and accessibility](#microcopy-and-accessibility)
- [Mockups and visual references](#mockups-and-visual-references)
- [System impact and deferred](#system-impact-and-deferred)
- [Open questions](#open-questions)

## Context and inherited system

Sources : [story 2](../tickets/story-frontend-inscription-activation-et-connexion.md), [epic](../epic-comptes-et-profils.md), [contract.yaml](../arch-epic-comptes-et-profils/contract.yaml) (`errors`, `limits`, `http.identity`), ADR-0003 et ADR-0004. Aucun `ux-system` parent n'existe. [DESIGN.md](DESIGN.md) est donc inclus et pose les jetons de base : thème sombre, un accent. Direction visuelle choisie par le porteur du produit le 2026-12-12.

## Screens and IA

Cinq surfaces : inscription, lien envoyé, activation, connexion, accueil connecté. Table complète avec routes et exigences : [EXPERIENCE.md#information-architecture](EXPERIENCE.md#information-architecture). Le renouvellement de session n'a pas d'écran.

## Flows and journeys

Un parcours nominal et quatre branches d'échec : [EXPERIENCE.md#key-flows](EXPERIENCE.md#key-flows).

## States and edge cases

Matrice par surface : vide, règle violée, envoi, erreurs du contrat, lien périmé, compte non vérifié, limite de débit, réseau coupé, session expirée, déconnexion : [EXPERIENCE.md#state-patterns](EXPERIENCE.md#state-patterns).

## Component and visual deltas

Composants posés : carte, champ, mot de passe, bouton primaire, message d'état, décompte : [EXPERIENCE.md#component-patterns](EXPERIENCE.md#component-patterns). Jetons : [DESIGN.md](DESIGN.md).

## Microcopy and accessibility

Tutoiement, phrases courtes, messages uniformes qui ne révèlent aucun compte (E01-REQ-06, E01-REQ-10) : [EXPERIENCE.md#microcopy](EXPERIENCE.md#microcopy). Focus visible et rôles `alert`/`status` tenus ; WCAG formel non demandé.

## Mockups and visual references

| Fichier | Contenu | Lié depuis |
|---|---|---|
| [mockups/racconnect-sur-fond-sombre.png](mockups/racconnect-sur-fond-sombre.png), [mockups/racconnect-sur-fond-clair.png](mockups/racconnect-sur-fond-clair.png) | Logos recadrés, copies de `web/public/brand/`. | [DESIGN.md#logo](DESIGN.md#logo) |
| [mockups/comptes-ecrans.html](mockups/comptes-ecrans.html) | Prototype des cinq surfaces. Le panneau « Démo » force `invalid_credentials`, `account_unverified`, `rate_limited`, `username_taken`, `link_invalid` et la coupure réseau. | [EXPERIENCE.md#information-architecture](EXPERIENCE.md#information-architecture) |

La maquette est jetable : `identity` n'est pas appelé, les réponses sont simulées. En cas de conflit, `EXPERIENCE.md` gagne.

## System impact and deferred

- Les jetons de [DESIGN.md](DESIGN.md) sont nouveaux et partagés : les epics E02 à E10 les héritent. À promouvoir en `ux-system` de l'initiative si le porteur du produit le décide.
- Différé : mot de passe oublié, changement d'e-mail et de mot de passe, profil, présence, export, suppression (stories 4, 6, 8, 11). Chacune ajoute ses écrans sur ces jetons.
- Différé : barre de force du mot de passe, thème clair, WCAG formel.

## Open questions

- Porteur du produit, avant `bmad-build` : ajouter `docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/ux-epic-inscription-et-connexion.md` à `context:` et à References de la story 2 (Notes de la story).
- Décision 2026-12-12 : le bouton « Afficher/Masquer » du mot de passe reste (porteur du produit).
- Décision 2026-12-12 : le produit s'appelle Racconnect (porteur du produit). Le titre de l'onglet et l'en-tête de `web/public/index.html` disent encore « Messagerie » : la story 2 les remplace en construisant le client. Les gabarits d'e-mail de `services/identity/src/mail.rs` ne citent aucun nom de produit : rien à changer.
