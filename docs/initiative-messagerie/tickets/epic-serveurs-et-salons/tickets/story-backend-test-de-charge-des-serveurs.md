---
id: 6
type: story
title: "Backend : test de charge des serveurs"
parent: epic-serveurs-et-salons
covers: [E04-REQ-62, E04-REQ-63]
okrs: [OKR-1, OKR-2]
invariants: []
context: [docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md, docs/initiative-messagerie/tickets/epic-groupes-prives/tickets/story-backend-test-de-charge-des-groupes.md, docs/veille/k6-test-de-charge.md]
after: [4, '3.6']
refined: true
hitl: false
risk: medium
---

# Backend : test de charge des serveurs

## Description

Le test k6 rejouable mesure la latence de livraison en salon à deux paliers : 50 connectés en 1 serveur de 50, puis 500 connectés en 10 serveurs de 50. Il échoue au-dessus de 1 s au p95 à 50 connectés (OKR-1 Passable), et son rapport donne de quoi juger OKR-2 et le déclencheur de l'ADR sur la livraison par conversation.

## Requirements

Forme du test et seuils : [arch-epic, AD-51](../arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md#invariants-and-decisions). Outillage et rapport : [story 3.6](../../epic-groupes-prives/tickets/story-backend-test-de-charge-des-groupes.md) et [veille k6](../../../../veille/k6-test-de-charge.md).

- **Palier 50 :** QUAND le test joue le palier 50, k6 doit connecter 50 utilisateurs, membres d'un serveur de 50 qui compte 5 salons.
- **Palier 500 :** QUAND le test joue le palier 500, k6 doit connecter 500 utilisateurs, répartis en 10 serveurs de 50 qui comptent chacun 5 salons.
- **Rythme :** PENDANT QU'un palier tourne, chaque utilisateur simulé doit envoyer un message toutes les 2 s dans un salon de son serveur.
- **E04-REQ-62 (OKR-1) — Latence en charge :** SI le p95 de livraison en salon du palier 50 dépasse 1 s, ALORS k6 doit terminer le test en échec.
- **E04-REQ-63 (OKR-1, OKR-2) — Rapport de charge :** QUAND le test finit, le rapport doit donner, pour chaque palier, le p95 de livraison en salon et son écart à 300 ms.
- **E04-REQ-63 (OKR-2) — Connexions :** QUAND le test finit, le rapport doit donner, pour chaque palier, le nombre de connexions lu dans les journaux de `gateway`.
- **Palier 500 sans seuil :** QUAND le p95 du palier 500 dépasse 1 s, k6 doit garder le test vert (AD-51).
- **Scénarios gardés :** QUAND le test complet tourne, le rapport doit garder le p95 des MP et celui des groupes.
- **Déclencheur d'ADR :** SI le p95 du palier 500 dépasse 300 ms, ALORS le rapport doit signaler le déclencheur de l'ADR sur la livraison par conversation.

## Invariants & Boundaries

- Must not change: scénarios MP et groupes du test, et leur seuil (stories 2.5 et 3.6).
- Hors story : serveur de plus de 50 membres et présence d'un utilisateur dans beaucoup de serveurs, reportés à E08 (arch-spine, Explicitly deferred decisions) ; écriture de l'ADR, à Winston si le déclencheur tombe.

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E04-REQ-62 | palier 50, pile `compose` | seuil `p(95)<1000` du palier 50 évalué ; test vert sous 1 s | `docker compose run k6` |
| E04-REQ-62 | seuil abaissé à 1 ms pour l'essai | test rouge, code de sortie non nul | `docker compose run k6` |
| E04-REQ-63 | fin du test | p95 et écart à 300 ms pour 50 et 500 | rapport dans `docs/charge/` |
| E04-REQ-63 | fin du test | connexions de chaque palier, lues dans les journaux de `gateway` | rapport dans `docs/charge/` |
| Scénarios gardés | fin du test | p95 des MP et des groupes présents | rapport dans `docs/charge/` |
| Rythme | fin du test | messages envoyés ≈ connectés × durée ÷ 2 s, par palier | résumé k6 |
| Déclencheur d'ADR | p95 du palier 500 au-dessus de 300 ms | ligne « déclencheur de l'ADR » dans le rapport | rapport dans `docs/charge/` |

Verify: `docker compose run k6` sur la pile `compose` : deux paliers, 50 et 500 connectés, 5 salons par serveur, un message par utilisateur toutes les 2 s ; le rapport donne les deux p95, leurs écarts à 300 ms et les connexions lues dans les journaux de `gateway` ; le seuil `p(95)<1000` du palier 50 passe.

## References

- parent — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/epic-serveurs-et-salons.md, sections Requirements, Done when
- architecture — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md (AD-51), section Invariants and decisions
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md, section Explicitly deferred decisions
- research — docs/veille/k6-test-de-charge.md

## Notes

- AD-51 retient 10 serveurs de 50 pour que le palier 500 tienne sur le PC local (choix du porteur du produit du 2026-12-14). S'il ne tient pas, le rapport le dit, et le palier 50 reste le seuil.
