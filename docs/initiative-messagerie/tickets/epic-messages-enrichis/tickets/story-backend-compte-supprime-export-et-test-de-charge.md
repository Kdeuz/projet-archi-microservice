---
id: 7
type: story
title: "Backend : compte supprimé, export et test de charge"
parent: epic-messages-enrichis
covers: [E06-REQ-70, E06-REQ-71, E06-REQ-72]
okrs: [OKR-1]
invariants: [INV-7]
context: [docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/contract.yaml, docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/arch-epic-messages-enrichis.md, docs/initiative-messagerie/tickets/epic-serveurs-et-salons/tickets/story-backend-test-de-charge-des-serveurs.md, docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/tickets/story-backend-journal-d-audit-lisible-compte-supprime-et-export.md, docs/veille/k6-test-de-charge.md]
after: [6]
refined: true
hitl: false
risk: medium
---

# Backend : compte supprimé, export et test de charge

## Description

Un compte supprimé perd ses réactions et ses votes, sort des mentions retenues, et reste anonyme comme auteur d'une épingle ou d'un fil. Un export joint ses réactions et ses votes. Le test de charge de E04 est rejoué à 50 connectés avec un message enrichi sur cinq, pour mesurer le coût de E06 sur le chemin d'envoi (AD-78).

## Requirements

Effacements et parts d'export : [contract.yaml](../arch-epic-messages-enrichis/contract.yaml) (`account_deleted`, `export_parts`). Coût : [arch-epic](../arch-epic-messages-enrichis/arch-epic-messages-enrichis.md#component-and-state-flows), AD-78.

Compte supprimé

- **E06-REQ-70 — Compte supprimé :** QUAND `core` reçoit `identity.user.deleted`, `core` doit effacer les réactions et les votes du compte.
- **Mentions retirées :** QUAND `core` traite la suppression, `core` doit retirer l'identifiant du compte de `mention_user_ids`.
- **Auteur anonyme :** QUAND `core` traite la suppression, `core` doit mettre `pinned_by` et `conversations.created_by` du compte à `null`.
- **Sans séquence :** QUAND `core` efface ces lignes, `core` doit garder `seq` inchangé.
- **Jeton gardé :** QUAND `core` traite la suppression, `core` doit garder le jeton `<@user_id>` dans le contenu des messages d'autrui.

Export

- **E06-REQ-71 — Export :** QUAND un utilisateur exporte ses données, `core` doit fournir les parts `core.reactions` et `core.poll_votes`.
- **Contenu :** `core.reactions` doit porter message, conversation, emoji et date ; `core.poll_votes` message, conversation, libellé et date.

Test de charge

- **E06-REQ-72 (OKR-1) — Coût mesuré :** QUAND le test k6 de E04 tourne à 50 connectés, un message sur cinq avec mention, réponse et lien, il doit tenir `p(95)<1000`.
- **Écart rapporté :** QUAND le test se termine, il doit rapporter l'écart du p95 à 300 ms.
- **Lien neutre :** Le test doit utiliser `https://example.invalid/` comme lien.

## Invariants & Boundaries

- Binding invariants: `INV-7` (effacement des données d'un compte supprimé) ; AD-34, AD-28, AD-78, ADR-0005.
- Must not change: consommateur `identity.user.deleted` de E02 à E05 ; seuil du test de E04 pour un message simple.
- Hors story : écrans (stories 8 à 10).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E06-REQ-70 | B réagit, vote, est mentionné, épingle, ouvre un fil, puis supprime son compte | réactions et votes de B effacés ; B absent de `mention_user_ids` ; `pinned_by` et `created_by` `null` ; `seq` inchangé | `cargo test -p core` |
| Jeton gardé | lecture d'un message de A qui mentionnait B | contenu inchangé ; `mentions.user_ids` vide | `cargo test -p core` |
| E06-REQ-71 | export de C après une réaction et un vote | `core.reactions` et `core.poll_votes` présents et remplis | `cargo test -p core` |
| E06-REQ-72 | `docker compose run k6` au palier 50, un message sur cinq enrichi | seuil `p(95)<1000` passé ; écart à 300 ms rapporté | k6 |

Verify: sur la pile `compose`, avec `curl` : B réagit, vote et est mentionné, puis supprime son compte ; les comptes baissent à la lecture suivante et B sort des mentions ; un export de C contient `core.reactions` et `core.poll_votes`. `cargo test --workspace` est vert. `docker compose run k6` au palier 50, un message sur cinq avec mention, réponse et lien `https://example.invalid/`, passe le seuil `p(95)<1000` et rapporte l'écart à 300 ms.

## References

- parent — docs/initiative-messagerie/tickets/epic-messages-enrichis/epic-messages-enrichis.md, sections Requirements, OKRs
- architecture — docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/arch-epic-messages-enrichis.md (AD-78), section Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/contract.yaml, sections account_deleted, export_parts
- architecture — docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md (AD-34)
- architecture — docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md (AD-28)
- story — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/tickets/story-backend-test-de-charge-des-serveurs.md
