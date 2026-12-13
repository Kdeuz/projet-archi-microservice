---
id: 6
type: story
title: "Backend : test de charge des groupes"
parent: epic-groupes-prives
covers: [E03-REQ-44]
okrs: [OKR-1, OKR-2]
invariants: []
context: [docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md, docs/initiative-messagerie/tickets/epic-amis-et-mp/tickets/story-backend-test-de-charge.md, docs/veille/k6-test-de-charge.md]
after: [5, '2.5']
refined: true
hitl: false
risk: medium
---

# Backend : test de charge des groupes

## Description

Le test k6 rejouable de E02 gagne un scénario de groupes : 50 connectés répartis en 10 groupes de 5. Il échoue au-dessus de 1 s au p95 (OKR-1 Passable) et place le p95 des groupes à côté de celui des MP, avec le nombre de connectés (OKR-2).

## Requirements

Cible et répartition : [arch-epic, Vérification contre OKR et invariants](../arch-epic-groupes-prives/arch-epic-groupes-prives.md#invariants-and-decisions). Outil et version : [veille k6](../../../../veille/k6-test-de-charge.md). Test de E02 : [story 2.5](../../epic-amis-et-mp/tickets/story-backend-test-de-charge.md).

- **Semis :** QUAND le test démarre, le script de semis doit créer 50 comptes actifs répartis en 10 groupes de 5 amis.
- **E03-REQ-44 (OKR-1, OKR-2) — Latence en charge :** PENDANT QUE 50 utilisateurs sont connectés en 10 groupes de 5, k6 doit mesurer la latence de livraison de chaque message de groupe.
- **(OKR-1) Seuil :** SI le p95 de la latence des messages de groupe dépasse 1 000 ms, ALORS k6 doit finir en échec.
- **(OKR-1) Rapport :** QUAND le test finit, le rapport doit donner le p95 des groupes, le p95 des MP et l'écart de chacun à 300 ms.
- **(OKR-2) Connectés :** QUAND le test finit, le rapport doit donner le nombre de connectés lu dans les journaux de `gateway`.
- **Une seule horloge :** k6 doit mesurer l'envoi et la réception sur la même horloge, comme le test de E02.
- **Rejouable :** QUAND le test est relancé sur une pile neuve, le test doit produire un rapport de même forme.

## Invariants & Boundaries

- Binding invariants: aucun au-delà de l'epic ; AD-30, AD-35.
- Must not change: le scénario MP de la story 2.5 et son seuil.
- Hors story : test des serveurs (E04).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| Semis | pile `compose` neuve | 50 comptes, 10 groupes de 5 | `load/run.sh` |
| E03-REQ-44 (OKR-1) | 50 connectés, 10 groupes de 5 | seuil `p(95)<1000` des groupes passe | `docker compose run k6` |
| (OKR-1) Rapport | fin du test | p95 groupes, p95 MP, écarts à 300 ms | lecture du rapport |
| (OKR-2) Connectés | fin du test | nombre de connectés de `gateway` | lecture du rapport |
| Seuil | `gateway` ralenti artificiellement au-delà de 1 s | k6 finit en échec | `docker compose run k6` |

Verify: `docker compose run k6` sur la pile `compose` : 50 utilisateurs en 10 groupes de 5 ; le rapport donne le p95 des groupes, celui des MP, l'écart à 300 ms et le nombre de connectés lu dans les journaux de `gateway` ; le seuil `p(95)<1000` passe.

## References

- parent — docs/initiative-messagerie/tickets/epic-groupes-prives/epic-groupes-prives.md, sections Requirements, OKRs
- architecture — docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md, sections Invariants and decisions, Stack
- story — docs/initiative-messagerie/tickets/epic-amis-et-mp/tickets/story-backend-test-de-charge.md
- research — docs/veille/k6-test-de-charge.md
