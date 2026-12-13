---
id: 5
type: story
title: "Backend : test de charge"
parent: epic-amis-et-mp
covers: [E02-REQ-42]
okrs: [OKR-1, OKR-2]
invariants: []
context: [docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md, docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml, docs/veille/k6-test-de-charge.md]
after: [4]
refined: true
hitl: false
risk: medium
---

# Backend : test de charge

## Description

Un test k6 rejouable mesure la latence de livraison d'un MP à 50 utilisateurs connectés et échoue au-dessus de 1 s au p95 (OKR-1 Passable). `gateway` journalise son nombre de connexions, que le rapport reprend (OKR-2).

## Requirements

Outil et version : [arch-epic, Stack](../arch-epic-amis-et-mp/arch-epic-amis-et-mp.md#stack) et [veille k6](../../../../veille/k6-test-de-charge.md). Mesure : AD-35.

- **Lancement :** la pile `compose` doit lancer le test k6, image `grafana/k6` 2.4.0, par une seule commande documentée.
- **Comptes :** QUAND le test démarre, le test doit préparer 50 comptes actifs, rangés en 25 paires d'amis avec un MP chacune.
- **Essai unitaire :** le test doit d'abord ouvrir une seule connexion WebSocket et échanger un message, avant de lancer les 50 utilisateurs.
- **E02-REQ-42 (OKR-1, OKR-2) — Charge :** PENDANT QUE 50 utilisateurs restent connectés, le test doit faire envoyer à chacun des messages dans son MP.
- **E02-REQ-42 (OKR-1) — Mesure :** QUAND un destinataire reçoit `message.created`, le test doit enregistrer la latence depuis l'envoi, mesurée par la seule horloge de k6.
- **E02-REQ-42 (OKR-1) — Seuil :** SI le p95 de la latence dépasse 1 000 ms, ALORS le test doit finir en échec.
- **OKR-1 Bon :** QUAND le test finit, le rapport doit donner le p95 et son écart à 300 ms.
- **OKR-2 — Connexions :** `gateway` doit journaliser son nombre de connexions WebSocket toutes les 10 s.
- **OKR-2 — Rapport :** QUAND le test finit, le rapport doit donner le nombre maximal de connectés lu dans les journaux de `gateway`.
- **Résultat gardé :** QUAND le test finit, le rapport doit être écrit dans un fichier du dépôt, avec la date, la commande et le commit testé.

## Invariants & Boundaries

- Binding invariants: aucun `INV-N` ; AD-35 (aucune pile de métriques).
- Must not change: les routes et trames des stories 1 à 4 ; le test les consomme seulement.
- Hors story : charge au-delà de 50 connectés (OKR-2 Bon) ; Prometheus ou OpenTelemetry (AD-35).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| Essai unitaire | une connexion, un message | trame `message.created` reçue ; test poursuivi | `docker compose run k6` |
| E02-REQ-42 | 50 connectés, pile saine | seuil `p(95)<1000` vert ; p95 et écart à 300 ms au rapport | `docker compose run k6` |
| Seuil | seuil abaissé à 1 ms pour l'essai | k6 finit avec un code de sortie non nul | `docker compose run k6` |
| OKR-2 | journaux de `gateway` pendant le test | une ligne de comptage toutes les 10 s ; maximum ≥ 50 au rapport | lecture des journaux |

Verify: sur la pile `compose`, la commande documentée lance d'abord l'essai unitaire, puis 50 utilisateurs ; le rapport écrit dans le dépôt donne le p95, l'écart à 300 ms et le maximum de connectés ; le seuil de 1 000 ms passe.

## References

- parent — docs/initiative-messagerie/tickets/epic-amis-et-mp/epic-amis-et-mp.md, sections OKRs, Done when
- architecture — docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md (AD-35), section Stack
- architecture — docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml, section limits
- research — docs/veille/k6-test-de-charge.md

## Notes

- Assumption: le test tourne sur la pile `compose` locale, pas en production ; la mesure en production passe par les échantillons du client (story 7).
