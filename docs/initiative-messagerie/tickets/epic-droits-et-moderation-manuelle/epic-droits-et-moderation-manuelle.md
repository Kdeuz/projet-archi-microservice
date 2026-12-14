---
type: epic
title: Droits et modération manuelle
parent: initiative-messagerie
covers: [E05, CAP-6, CAP-7]
okrs: [OKR-1, OKR-4, OKR-5]
invariants: [INV-1, INV-2, INV-6, INV-7, INV-8]
sources:
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
companions:
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
  - docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md
  - docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/contract.yaml
after: []
refined: true
risk: high
---

# Droits et modération manuelle

## Description

Admins et modérateurs règlent rôles et droits et sanctionnent, dans les serveurs et les groupes privés ([Epic map, E05](../../prd-messagerie/prd-messagerie.md#e05-droits-et-modération-manuelle)). L'epic introduit Rôle et Droit, et y range les règles d'admin de E03 et de propriétaire de E04. Il étend le journal d'audit ouvert par E03 et crée l'alerte de modération, que E09 reprend. Ses contrats sont dans l'[arch-epic](arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md) et son [contract.yaml](arch-epic-droits-et-moderation-manuelle/contract.yaml).

## Outcome

Un modérateur sanctionne un membre et traite un signalement, et chaque action reste au journal d'audit avec ce qu'il faut pour mesurer OKR-4 et OKR-5.

## OKRs

Bandes et mesure en production : [initiative, OKRs](../../initiative-messagerie.md#okrs). OKR-4 et OKR-5 se lisent chaque semaine après la mise en service de E09 ; E05 fournit les lignes du journal.

| ID | Measure | Baseline | Passable | Good | Excellent | How Measured | Owning Stories |
| --- | --- | --- | --- | --- | --- | --- | --- |
| OKR-1 | Latence de livraison, p95 | aucune | ≤ 1 s | ≤ 300 ms | ≤ 100 ms | Test de charge k6 de E04 rejoué à 50 connectés après les salons privés (AD-66) | 3 |
| OKR-4 | Part des alertes du classifieur qu'un modérateur confirme | aucune | ≥ 60 % | ≥ 80 % | ≥ 95 % | Lignes `alert.confirmed` et `alert.rejected` avec `reason = score` au journal d'audit (AD-63) | 5 |
| OKR-5 | Délai entre l'envoi d'un message bannissable détecté et son masquage, p95 | aucune | ≤ 10 s | ≤ 1 s | 0 s | Horodatages d'envoi et de masquage au journal d'audit ; E05 garde `opened_at` et `decided_at` | 5 |

## Invariants

Texte dans l'[initiative](../../initiative-messagerie.md#invariants).

- **INV-1 — Autorisation côté backend.**
- **INV-2 — Lecture réservée.**
- **INV-6 — Bannissement.**
- **INV-7 — Suppression et retrait effectifs.**
- **INV-8 — Journal d'audit.**

## Requirements

Règles tranchées par le porteur du produit le 2026-12-14 ([arch-epic, Invariants and decisions](arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md#invariants-and-decisions)). Bornes et valeurs : [contract.yaml](arch-epic-droits-et-moderation-manuelle/contract.yaml) (`limits`, `enums.permission`). Dans ces lignes, « modérateur » veut dire un détenteur du droit que l'action demande, « gestionnaire des rôles » un détenteur du droit de gérer les rôles, « sommet » le propriétaire d'un serveur ou l'admin d'un groupe, et « rang » le rang de AD-59.

Droits

- **E05-REQ-01 — Huit droits :** Le système doit reconnaître huit droits : inviter, rendre muet, exclure, bannir, gérer les messages, lire le journal, gérer les rôles, gérer les webhooks.
- **E05-REQ-02 — Droits en serveur :** Le système doit donner à un membre de serveur les droits par défaut, ceux de ses rôles et ses droits en propre.
- **E05-REQ-03 — Droits en groupe :** Le système doit donner à un membre de groupe ses droits en propre, plus le droit d'inviter si la règle d'ajout ouvre l'ajout à tous.
- **E05-REQ-04 — Sommet :** Le système doit donner chaque droit de l'espace au propriétaire d'un serveur et à l'admin d'un groupe.
- **E05-REQ-05 — Action sans droit :** SI un membre lance une action privilégiée sans le droit qu'elle demande, ALORS le système doit refuser l'action.
- **E05-REQ-06 — Droits par défaut :** QUAND le propriétaire règle les droits par défaut d'un serveur, le système doit les appliquer à chaque membre du serveur.
- **E05-REQ-07 — Règle de E04 gardée :** Le système doit donner le droit d'inviter à chaque membre d'un serveur tant que le propriétaire ne change pas les droits par défaut.
- **E05-REQ-08 — Inviter par droit :** SI un membre sans le droit d'inviter crée un lien d'invitation ou ajoute un ami, ALORS le système doit refuser l'action.
- **E05-REQ-09 — Droits visibles :** QUAND les droits effectifs d'un membre changent, le système doit lui livrer ses nouveaux droits et son rang.

Rôles d'un serveur

- **E05-REQ-10 — Création d'un rôle :** QUAND un gestionnaire des rôles crée un rôle avec un nom et des droits, le système doit le placer au rang le plus bas.
- **E05-REQ-11 — Plafond de rôles :** SI une création porte un serveur au-delà de 50 rôles, ALORS le système doit refuser la création.
- **E05-REQ-12 — Réglage d'un rôle :** QUAND un détenteur du droit de gérer les rôles renomme un rôle, change ses droits ou le supprime, le système doit appliquer le changement.
- **E05-REQ-13 — Ordre des rôles :** QUAND le propriétaire soumet l'ordre complet des rôles, le système doit appliquer cet ordre.
- **E05-REQ-14 — Ordre périmé :** SI l'ordre soumis ne contient pas exactement les rôles courants, ALORS le système doit refuser l'ordre sans changer aucune position.
- **E05-REQ-15 — Attribution :** QUAND un détenteur du droit de gérer les rôles attribue ou retire des rôles à un membre, le système doit appliquer l'attribution.
- **E05-REQ-16 — Rôles livrés :** QUAND les rôles d'un serveur changent, le système doit livrer la liste complète des rôles à chaque membre.

Droits en propre

- **E05-REQ-17 — En propre, serveur :** QUAND un détenteur du droit de gérer les rôles accorde des droits en propre à un membre de serveur, le système doit les appliquer.
- **E05-REQ-18 — En propre, groupe :** QUAND l'admin d'un groupe accorde des droits en propre à un membre, le système doit les appliquer.
- **E05-REQ-19 — Groupe, admin seul :** SI un membre de groupe autre que l'admin accorde un droit en propre, ALORS le système doit refuser l'action.
- **E05-REQ-20 — Groupe sans rôles :** SI un droit en propre de groupe contient le droit de gérer les rôles ou les webhooks, ALORS le système doit refuser l'action.

Hiérarchie

- **E05-REQ-21 — Rang supérieur :** SI un acteur hors sommet agit sur un membre de rang égal ou supérieur au sien, ALORS le système doit refuser l'action.
- **E05-REQ-22 — Sommet intouchable :** SI une sanction, un rôle ou un droit en propre vise le propriétaire ou l'admin, ALORS le système doit refuser l'action.
- **E05-REQ-23 — Rôle inférieur :** SI un acteur hors sommet règle, attribue ou supprime un rôle de rang égal ou supérieur au sien, ALORS le système doit refuser l'action.
- **E05-REQ-24 — Droits détenus :** SI un acteur accorde à un rôle ou à un membre un droit qu'il ne détient pas, ALORS le système doit refuser l'action.
- **E05-REQ-25 — Soi-même :** SI un acteur se sanctionne, ou règle ses propres rôles ou droits en propre, ALORS le système doit refuser l'action.

Salons privés

- **E05-REQ-26 — Salon privé :** QUAND le propriétaire réserve un salon à des rôles, le système doit rendre ce salon privé.
- **E05-REQ-27 — Accès privé :** PENDANT QU'un salon est privé, le système doit le réserver en lecture et en écriture au propriétaire et aux porteurs de ses rôles.
- **E05-REQ-28 — Hors accès :** SI un membre sans accès lit, écrit, signale ou suit un salon privé, ALORS le système doit répondre comme pour un salon inexistant.
- **E05-REQ-29 — Livraison réservée :** PENDANT QU'un salon est privé, le système doit livrer ses messages et sa saisie aux seuls membres qui le lisent.
- **E05-REQ-30 — Organisation filtrée :** QUAND un membre ouvre le serveur, le système doit lui rendre les seuls salons qu'il lit.
- **E05-REQ-31 — Perte d'accès :** QUAND un membre perd l'accès d'un salon, le système doit lui livrer l'organisation du serveur sans ce salon.
- **E05-REQ-32 — Retour au public :** QUAND le propriétaire rend un salon public, le système doit ouvrir ce salon à chaque membre du serveur.
- **E05-REQ-33 (OKR-1) — Coût mesuré :** QUAND les salons privés sont livrés, le test de charge de E04 à 50 connectés doit tenir 1 s au p95.

Muet

- **E05-REQ-34 — Rendre muet :** QUAND un modérateur rend un membre muet pour 5 min, 1 h, 6 h, 1 j ou 7 j, le système doit appliquer la durée.
- **E05-REQ-35 — Durée hors liste :** SI la durée demandée sort de cette liste, ALORS le système doit refuser l'action.
- **E05-REQ-36 — Muet n'écrit pas :** SI un membre muet envoie ou édite un message, ALORS le système doit refuser l'écriture et donner l'échéance du muet.
- **E05-REQ-37 — Muet lit :** PENDANT QU'un membre est muet, le système doit lui livrer les messages de l'espace et lui permettre de supprimer ses messages.
- **E05-REQ-38 — Saisie muette :** PENDANT QU'un membre est muet, le système doit écarter sa saisie sans la livrer.
- **E05-REQ-39 — Échéance :** QUAND l'échéance d'un muet passe, le système doit permettre au membre d'écrire sans action d'un modérateur.
- **E05-REQ-40 — Levée du muet :** QUAND un détenteur du droit de rendre muet lève le muet d'un membre, le système doit lui permettre d'écrire.
- **E05-REQ-41 — Nouveau muet :** QUAND un modérateur rend muet un membre déjà muet, le système doit remplacer l'échéance en cours.

Exclusion et bannissement

- **E05-REQ-42 — Exclusion :** QUAND un détenteur du droit d'exclure exclut un membre d'un serveur ou d'un groupe, le système doit retirer ce membre.
- **E05-REQ-43 — Retour d'un exclu :** QUAND un exclu entre de nouveau par un lien ou un ajout, le système doit l'accepter comme membre.
- **E05-REQ-44 — Bannissement :** QUAND un détenteur du droit de bannir bannit un utilisateur, le système doit le retirer s'il est membre et le marquer banni.
- **E05-REQ-45 — Entrée d'un banni (INV-6) :** SI un banni entre par un lien d'invitation ou par un ajout, ALORS le système doit refuser l'entrée.
- **E05-REQ-46 — Bannir un absent :** QUAND un modérateur bannit un utilisateur qui n'est pas membre, le système doit refuser ses entrées futures.
- **E05-REQ-47 — Levée du bannissement :** QUAND un détenteur du droit de bannir lève un bannissement, le système doit permettre une nouvelle entrée.
- **E05-REQ-48 — Liste des bannis :** QUAND un détenteur du droit de bannir ouvre la liste des bannis, le système doit rendre chaque banni de l'espace.
- **E05-REQ-49 — Fin de livraison :** QUAND le système retire un membre exclu ou banni, le système doit cesser toute livraison de l'espace sur ses connexions ouvertes.
- **E05-REQ-50 — Messages gardés :** QUAND un membre est muet, exclu ou banni, le système doit garder ses messages dans l'espace.

Signalement

- **E05-REQ-51 — Signaler :** QUAND un membre signale un message de groupe ou de salon qu'il lit, le système doit rattacher le signalement à une alerte ouverte du message.
- **E05-REQ-52 — Une alerte ouverte :** Le système doit garder au plus une alerte ouverte par message.
- **E05-REQ-53 — Aucun masquage :** QUAND un membre signale un message, le système doit laisser ce message visible jusqu'à la décision d'un modérateur.
- **E05-REQ-54 — Son propre message :** SI un membre signale son propre message, ALORS le système doit refuser le signalement.
- **E05-REQ-55 — Message disparu :** SI un membre signale un message supprimé ou retiré, ALORS le système doit refuser le signalement.
- **E05-REQ-56 — MP :** SI un membre signale un message privé entre deux amis, ALORS le système doit refuser le signalement.
- **E05-REQ-57 — Signalement répété :** QUAND un membre signale de nouveau un message qu'il a déjà signalé, le système doit répondre sans rien ajouter.

Alertes

- **E05-REQ-58 — Lecture réservée (INV-2) :** Le système doit réserver la lecture d'une alerte et de son message aux détenteurs du droit de gérer les messages qui lisent le salon.
- **E05-REQ-59 — Reporters anonymes :** QUAND un modérateur lit une alerte, le système doit montrer le nombre de signalements sans l'identité des membres qui ont signalé.
- **E05-REQ-60 — Confirmer (INV-7) :** QUAND un modérateur confirme une alerte, le système doit fermer l'alerte et retirer le message pour chaque membre.
- **E05-REQ-61 — Rejeter :** QUAND un modérateur rejette une alerte, le système doit fermer l'alerte sans changer le message.
- **E05-REQ-62 — Décision unique :** SI un modérateur décide une alerte déjà fermée, ALORS le système doit refuser la décision.
- **E05-REQ-63 — Alerte livrée :** QUAND une alerte s'ouvre, reçoit un signalement ou se ferme, le système doit la livrer aux modérateurs qui la lisent.
- **E05-REQ-64 — Retrait par droit (INV-7) :** QUAND un détenteur du droit de gérer les messages retire un message d'un salon ou d'un groupe, le système doit retirer ce message.
- **E05-REQ-65 — Alertes pour E09 :** Le système doit offrir au classifieur l'ouverture d'une alerte et le rattachement d'un score tardif, dans la transaction de l'appelant.

Journal d'audit

- **E05-REQ-66 — Action journalisée (INV-8) :** QUAND une action sur un rôle, un droit, un salon privé, une sanction ou une alerte aboutit, le système doit la journaliser dans sa transaction.
- **E05-REQ-67 (OKR-4, OKR-5) — Décision journalisée :** QUAND un modérateur décide une alerte, le système doit journaliser la décision avec la source, la raison et l'heure d'ouverture de l'alerte.
- **E05-REQ-68 — Journal sobre :** Le système doit exclure du journal tout texte de message, tout nom et tout identifiant d'utilisateur hors des colonnes d'acteur et de cible.
- **E05-REQ-69 — Lire le journal :** QUAND un détenteur du droit de lire le journal l'ouvre, le système doit rendre ses lignes par page, la plus récente d'abord.
- **E05-REQ-70 — Lecture refusée :** SI un membre sans le droit de lire le journal l'ouvre, ALORS le système doit refuser la lecture.

Compte supprimé et export

- **E05-REQ-71 — Compte supprimé :** QUAND un compte est supprimé, le système doit effacer ses rôles, droits en propre, bannissements et signalements, et l'anonymiser comme décideur d'alerte.
- **E05-REQ-72 — Export :** QUAND un utilisateur exporte ses données, le système doit y joindre ses rôles, son échéance de muet et les signalements qu'il a faits.

## Done when

- Un admin crée un rôle avec ses droits dans un serveur, et accorde un droit en propre à un membre dans un serveur et dans un groupe privé (AD-58).
- Le propriétaire réserve un salon à un rôle ; un membre sans ce rôle ne le voit pas et n'en reçoit rien (INV-2).
- Un modérateur rend un membre muet pour une durée, l'exclut et le bannit, sans atteindre un membre de rang égal ou supérieur. Le banni ne revient pas, lien d'invitation compris (INV-6).
- Un membre banni ou exclu ne reçoit plus aucune livraison sur ses connexions ouvertes (AD-3).
- Un membre signale un message sans le masquer. Un modérateur confirme l'alerte et le message est retiré, ou la rejette et le message reste inchangé (INV-7).
- Chaque action de modération entre au journal d'audit, avec le verdict et les horodatages que OKR-4 et OKR-5 lisent, et un modérateur autorisé lit ce journal (INV-8).
- Le test de charge de E04 rejoué à 50 connectés après les salons privés tient OKR-1 Passable (≤ 1 s au p95).

## Boundaries

- Non-goal: alertes ouvertes par le classifieur, états `pending` et `in_review`, réglage des classes refusées : epic-moderation-automatique.
- Non-goal: lecture seule dans un salon privé : un salon privé n'a qu'un niveau, lire et écrire (AD-60).
- Non-goal: rôles dans un groupe privé : choix du porteur du produit du 2026-12-14.
- Non-goal: limite de débit des signalements par membre (arch-epic, Open questions).
- Non-goal: masquage d'un message par un signalement : choix du porteur du produit du 2026-12-14.
- Touch point: droit de gérer les webhooks — créé ici, utilisé par epic-webhooks-entrants ; owner: epic-droits-et-moderation-manuelle
- Touch point: module `alerts` de `core` (`open`, `attach_late_score`, `confirm`, `reject`) — créé ici, appelé par epic-moderation-automatique ; owner: epic-droits-et-moderation-manuelle
- Touch point: accès d'un salon privé par `Access::of` et `recipients` — suivi par epic-messages-enrichis, epic-pieces-jointes, epic-notifications-et-recherche, epic-webhooks-entrants (AD-60) ; owner: epic-droits-et-moderation-manuelle
- Touch point: `identity` — part d'export `core.reports` et ajouts à `core.memberships` (story 6) ; owner: epic-comptes-et-profils

## References

- parent — docs/initiative-messagerie/initiative-messagerie.md, sections Capabilities, OKRs, Invariants, Notes
- prd — docs/initiative-messagerie/prd-messagerie/prd-messagerie.md, sections Epic map E05, Shared nouns and seams, Journeys UJ-3
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md, sections Capability map, Contract index, AD-3, AD-8, AD-14
- architecture — docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md (AD-58 à AD-66)
- architecture — docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/contract.yaml
- architecture — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md (AD-46 à AD-51)
- architecture — docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md (AD-37 à AD-44)

## Notes

- Decision: 2026-12-14 — `prd-epic` sauté : le PRD (Epic map, E05), les règles du porteur du produit du 2026-12-14 et l'arch-epic final tranchent le comportement. Source de E05-REQ-01 à E05-REQ-72.
- Decision: 2026-12-14 — Rôles dans les serveurs, droits en propre dans les groupes ; salons privés réservés à des rôles, un seul niveau ; hiérarchie par position de rôle ; un signalement ouvre une alerte sans masquer ; muet de 5 min à 7 j, qui coupe l'écriture seule. Porteur du produit.
- Decision: 2026-12-14 — « Done when » corrigé : un rôle dans un serveur, un droit en propre dans un serveur et dans un groupe (AD-58) ; « rétablit le message » devient « le message reste inchangé », car un signalement ne masque rien (AD-62).
- Decision: 2026-12-14 — OKR-1 lie E05 par le chemin d'envoi : la story 3 rejoue le test de charge de E04 à 50 connectés (AD-66).
- Decision: 2026-12-14 — Découpage : voie backend 1 à 6, en chaîne, car chaque story touche les contrôles de `core` ; voie frontend 7 et 8, en entrées fines. Stories backend détaillées à l'inception, frontend au démarrage.
- Decision: 2026-12-14 — La story 1 pose le calcul des droits et la hiérarchie dans un serveur ; la story 2 range les règles d'admin de E03 dessous. Les sanctions (story 4) viennent après, car elles lisent rang et droits pour les deux genres d'espace.
- Decision: 2026-12-14 — Les salons privés (story 3) précèdent le signalement (story 5) : la lecture d'une alerte suit l'accès au salon (AD-60, AD-63).
- Decision: 2026-12-14 — Chaque migration de E05 étend `audit_log_action_check` avec les actions de sa story ; l'arch-epic est corrigé en ce sens (aucune migration `0024`).
- Decision: 2026-12-14 — La voie backend attend la story 4.5, dernière story backend de E04 sur le code de `core`, et la story 3.5 pour les groupes. La voie frontend attend la story 4.8.
- Decision: 2026-12-14 — Les `AD-n` de E05 vont de AD-58 à AD-66 ; l'arch-epic de E09, non fusionné, doit renuméroter les siens au-dessus de AD-66 avant sa fusion.
- Open question: `ux-epic` de E05 (Sally, `bmad-agent-ux-designer`) absent. Sans lui, les stories 7 et 8 laissent les écrans au développeur. À trancher avant la story 7.
