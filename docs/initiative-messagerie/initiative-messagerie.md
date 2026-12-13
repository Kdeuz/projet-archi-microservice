---
type: initiative
title: Messagerie
okrs: [OKR-1, OKR-2, OKR-3, OKR-4, OKR-5]
sources:
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
companions:
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
risk: high
---

# Messagerie

## Description

Une messagerie du genre de Discord : messages privés, groupes privés, serveurs à salons, rôles et modération. Un classifieur juge chaque message de serveur et réduit le temps d'exposition des membres aux messages offensifs. Le [PRD](prd-messagerie/prd-messagerie.md) fixe le périmètre ; l'[arch-spine](arch-spine-messagerie/arch-spine-messagerie.md) fixe les services et les décisions `AD-1` à `AD-18`.

## Outcome

Les membres discutent en temps réel en MP, en groupe privé et en salon, et les serveurs les exposent moins aux messages offensifs.

## OKRs

Bandes validées par le porteur du produit le 2026-12-08 ([PRD, OKRs](prd-messagerie/prd-messagerie.md#okrs)). Contre-mesures : même section du PRD.

| ID | Measure | Baseline | Passable | Good | Excellent | How Measured | Owning Children |
| --- | --- | --- | --- | --- | --- | --- | --- |
| OKR-1 | Latence de livraison : délai entre l'envoi d'un message et son affichage chez un destinataire connecté, p95 | aucune, produit neuf | ≤ 1 s | ≤ 300 ms | ≤ 100 ms | Production : horodatage backend à la réception et horodatage client à l'affichage, sur un échantillon, lu chaque semaine. Pré-production : test de charge en fin de chaque epic temps réel. | E02, E03, E04 |
| OKR-2 | Tenue en charge : utilisateurs connectés en même temps pendant que OKR-1 reste au niveau Bon | aucune, produit neuf | 50 | 500 | 5 000 | Production : pic hebdomadaire de connexions simultanées, croisé avec OKR-1. Pré-production : test de charge avec clients simulés en fin de E02, E03, E04 et E08. | E02, E03, E04, E08 |
| OKR-3 | Rappel du classifieur : part des messages bannissables détectés, sur le jeu de test maison (OQ-3) | aucune, produit neuf | ≥ 0,70 | ≥ 0,85 | ≥ 0,95 | Pré-production : jeu de test maison à chaque version du modèle. Production : détectés rapportés aux détectés plus les messages retirés sans alerte, lu chaque semaine. | E09 |
| OKR-4 | Alertes confirmées : part des alertes du classifieur qu'un modérateur confirme | aucune, produit neuf | ≥ 60 % | ≥ 80 % | ≥ 95 % | Verdicts des modérateurs au journal d'audit, lus chaque semaine après la mise en service de E09. | E05, E09 |
| OKR-5 | Délai d'exposition : délai entre l'envoi d'un message bannissable détecté et son masquage, p95 | aucune, produit neuf | ≤ 10 s | ≤ 1 s | 0 s, message jamais diffusé | Horodatages d'envoi et de masquage au journal d'audit, lus chaque semaine après la mise en service de E09. | E05, E09 |

## Capabilities

Capacités et epics repris tels quels du [PRD](prd-messagerie/prd-messagerie.md#capabilities-matrix). Le contenu de chaque epic est dans l'[Epic map](prd-messagerie/prd-messagerie.md#epic-map).

| ID | Capability / Workstream | Owning Children | OKRs Moved |
| --- | --- | --- | --- |
| CAP-1 | Comptes et profils | E01 | — |
| CAP-2 | Signaux de présence : présence, « en train d'écrire », « vu » | E01, E02 | — |
| CAP-3 | Relations : amis, blocage | E02 | — |
| CAP-4 | Messagerie de base : envoi, édition, suppression, historique ordonné | E02, E03, E04 | OKR-1, OKR-2 |
| CAP-5 | Espaces : groupes privés, serveurs, salons, invitations, personnalisation | E03, E04 | OKR-1, OKR-2 |
| CAP-6 | Rôles et droits | E05 | — |
| CAP-7 | Modération manuelle : sanctions, signalement, journal d'audit | E05 | OKR-4, OKR-5 |
| CAP-8 | Messages enrichis | E06 | — |
| CAP-9 | Pièces jointes | E07 | — |
| CAP-10 | Notifications et recherche | E08 | OKR-2 |
| CAP-11 | Modération automatique | E09 | OKR-3, OKR-4, OKR-5 |
| CAP-12 | Webhooks entrants | E10 | — |
| E01 | Comptes et profils : un visiteur crée un compte, se connecte, règle son profil et sa présence. | epic-comptes-et-profils | — |
| E02 | Amis et MP : deux utilisateurs deviennent amis et discutent en MP, en temps réel. | epic-amis-et-mp | OKR-1, OKR-2 |
| E03 | Groupes privés : des amis discutent à plusieurs dans un groupe que son admin règle. | epic-groupes-prives | OKR-1, OKR-2 |
| E04 | Serveurs et salons : une communauté a son serveur, ses salons, ses catégories, et invite par lien. | epic-serveurs-et-salons | OKR-1, OKR-2 |
| E05 | Droits et modération manuelle : admins et modérateurs règlent rôles et droits et sanctionnent. | epic-droits-et-moderation-manuelle | OKR-4, OKR-5 |
| E06 | Messages enrichis : les membres enrichissent leurs échanges dans toutes les conversations. | epic-messages-enrichis | — |
| E07 | Pièces jointes : les membres partagent des fichiers dans toutes les conversations. | epic-pieces-jointes | — |
| E08 | Notifications et recherche : un membre ne rate rien et retrouve un ancien message. | epic-notifications-et-recherche | OKR-2 |
| E09 | Modération automatique : dans les serveurs, le classifieur juge chaque message et alerte un modérateur ou supprime le message. | epic-moderation-automatique | OKR-3, OKR-4, OKR-5 |
| E10 | Webhooks entrants : un service externe poste dans un salon. | epic-webhooks-entrants | — |

## Invariants

Repris tels quels du [PRD](prd-messagerie/prd-messagerie.md#invariants), validés par le porteur du produit le 2026-12-08.

- **INV-1 — Autorisation côté backend :** Le backend doit vérifier les droits de l'acteur avant chaque action sur un message, un membre ou un espace.
- **INV-2 — Lecture réservée :** SI un utilisateur n'a pas accès à une conversation, ALORS le backend doit refuser la lecture de cette conversation.
- **INV-3 — Message confirmé, message persisté :** Le backend doit persister chaque message avant de confirmer son envoi à l'auteur.
- **INV-4 — Ordre unique :** Le backend doit fixer, pour chaque conversation, un ordre des messages identique pour tous ses membres.
- **INV-5 — Blocage :** SI un utilisateur A bloque un utilisateur B, ALORS le backend doit refuser chaque MP et chaque demande d'ami de B vers A.
- **INV-6 — Bannissement :** SI un utilisateur est banni d'un espace, ALORS le backend doit refuser son retour dans cet espace, lien d'invitation compris.
- **INV-7 — Suppression et retrait effectifs :** SI un auteur supprime un message ou un modérateur le retire, ALORS le backend doit exclure son contenu de toute lecture, recherche et notification ultérieure.
- **INV-8 — Journal d'audit :** Le backend doit inscrire au journal d'audit chaque action de modération, humaine ou automatique.
- **INV-9 — Livraison sans verdict :** SI le classifieur ne rend aucun verdict dans le budget de verdict (OQ-2), ALORS le backend doit livrer le message.
- **INV-10 — Alerte sans verdict :** SI le classifieur ne rend aucun verdict dans le budget de verdict (OQ-2), ALORS le backend doit ouvrir une alerte de modération pour ce message.
- **INV-11 — Édition jugée :** QUAND un membre édite un message de serveur, le backend doit soumettre le nouveau texte au classifieur.
- **INV-12 — Mot de passe :** Le backend ne doit jamais stocker un mot de passe en clair.

## Done when

- Les parcours UJ-1, UJ-2 et UJ-3 du [PRD](prd-messagerie/prd-messagerie.md#journeys) se jouent de bout en bout sur la pile `compose`.
- Le test de charge de fin de E02, E03, E04 et E08 tient OKR-1 Passable (≤ 1 s au p95) avec 50 clients simulés connectés, et rapporte OKR-2 : le nombre de connectés pour lequel OKR-1 reste ≤ 300 ms.
- Sur le jeu de test maison, la version du modèle en service atteint OKR-3 Passable (rappel ≥ 0,70) et une précision de 0,60, selon le critère d'entrée en service de l'[arch-spine](arch-spine-messagerie/arch-spine-messagerie.md#ai-and-probabilistic-boundaries).
- Le journal d'audit fournit, chaque semaine après la mise en service de E09, les verdicts et les horodatages qui calculent OKR-4 et OKR-5.

## Boundaries

- Non-goal, plus tard : vocal, vidéo, partage d'écran. Ils entrent quand E01 à E10 sont livrés.
- Non-goal, jamais : emojis personnalisés par serveur, mode lent, application mobile native, abonnement payant ou paiement, API publique pour bots, chiffrement de bout en bout.
- Non-goal : classifieur dans les groupes privés, en attente de OQ-1.
- Touch point: service d'e-mail — e-mails de vérification et de mot de passe oublié ; owner: epic-comptes-et-profils
- Touch point: pages web externes — métadonnées lues pour l'aperçu des liens ; owner: epic-messages-enrichis
- Touch point: stockage des fichiers, volume Docker puis stockage objet si OQ-6 le retient — avatar (E01), photo et fond d'espace (E03, E04), pièces jointes (E07) ; owner: epic-comptes-et-profils
- Touch point: API de GIF — recherche et liens de GIF (OQ-7) ; owner: epic-pieces-jointes
- Touch point: Web Push — notifications hors de l'onglet ; owner: epic-notifications-et-recherche
- Touch point: modèle du classifieur — poids et jeux de données de Hugging Face, sous licence ; owner: epic-moderation-automatique
- Touch point: service externe — message posté par webhook entrant ; owner: epic-webhooks-entrants

## References

- prd — docs/initiative-messagerie/prd-messagerie/prd-messagerie.md, sections Capabilities Matrix, Epic map, Shared nouns and seams
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md, sections Capability map, Contract index
- adr — docs/adr/ADR-0001-decoupage-en-services.md
- adr — docs/adr/ADR-0002-bus-nats-et-outbox.md
- adr — docs/adr/ADR-0003-jetons-et-session.md
- adr — docs/adr/ADR-0004-pile-technique.md

## Notes

- Open question: OQ-1 — Les groupes privés n'ont-ils aucun classifieur ? Porteur du produit, à l'inception de E09.
- Open question: OQ-2 — Mode du classifieur (avant diffusion, après diffusion ou mixte) et budget de verdict. Porteur du produit, à l'inception de E09.
- Decision: 2026-12-08 — OQ-3, définition : le classifieur range chaque message de serveur en « normal » ou dans une de quatre classes : injure, sexisme, racisme, homophobie. L'admin de chaque serveur choisit les classes que son serveur refuse. Un message est bannissable dans ce serveur si sa classe est refusée. Porteur du produit.
- Decision: 2026-12-08 — OQ-3, jeu de test maison : 25 % de messages sains clairs, 25 % de sains ambigus, 10 % pour chacune des quatre classes en cas clair, 10 % de messages ambigus rangés dans une des quatre classes. Porteur du produit.
- Decision: 2026-12-08 — OKR-3 se mesure sur le jeu de test en rappel global : les quatre classes comptent comme bannissables. Porteur du produit.
- Open question: OQ-3, reste — Taille du jeu de test, provenance des messages et personne qui les étiquette. Porteur du produit, avant le banc d'essai de E09.
- Open question: OQ-4 — Moteur d'inférence et modèle du classifieur. Winston, par ADR après le banc d'essai de E09.
- Open question: OQ-6 — Fournisseur cloud et stockage objet. Winston et porteur du produit, quand le porteur décide d'héberger hors de son serveur (arch-spine, Explicitly deferred decisions ; le PRD disait « avant le premier déploiement »).
- Open question: OQ-7 — API de GIF tierce, ou GIF envoyés comme fichiers seulement. Porteur du produit après veille, à l'inception de E07.
- Decision: 2026-12-08 — OQ-8 : les messages d'un compte supprimé sont anonymisés, pas effacés, dès la suppression du compte. Leur contenu reste ; leur auteur n'est plus identifiable. Porteur du produit.
- Open question: OQ-9 — Taille maximale et types acceptés des pièces jointes. Porteur du produit, à l'inception de E07.
- Source conflict: le PRD (Shared nouns) donne le Journal d'audit à E05. INV-8 et AD-14 exigent pourtant qu'E03 l'écrive quand l'admin de groupe retire un message, avant E05.
- Assumption: E03 décide par le statut d'admin du Membre et par le réglage d'ajout du groupe. E05 introduit Droit et Rôle et y range ces règles.
- Decision: 2026-12-08 — Découpage repris tel quel de l'Epic map du PRD : E01 à E10, dans l'ordre du PRD.
- Decision: 2026-12-08 — E04 attend E03, propriétaire d'Espace et de Membre. L'Epic map du PRD ne donnait à E04 que E01 et E02.
- Decision: 2026-12-08 — E03 construit le journal d'audit (table et écriture dans la transaction de l'action, AD-14). E05 l'étend aux actions des modérateurs. Résout le conflit de source ci-dessus.
- Decision: 2026-12-08 — E07 n'attend pas E06, pour garder E06 reportable comme le PRD le prévoit. Si OQ-7 retient une API de GIF, E07 ajoute E06 (crate egress-guard, AD-9) à son `after` à son inception.
- Decision: 2026-12-08 — Le banc d'essai de E09 est une story sans `after`, découpée en avance. Il démarre en parallèle de E01 dès que OQ-3 est tranchée.
- Decision: 2026-12-08 — E06 et E07, puis E09 et E10, se construisent dans l'ordre des tables, jamais en parallèle : ils touchent le même code de `core`.
- Decision: 2026-12-08 — Suggestions de relecture écartées : E07 et E08 n'attendent pas E05, car l'état `removed` naît dans E03 (retrait par l'admin de groupe) ; OQ-5 reste hors des Notes, car ADR-0001 l'a tranchée ; les définitions du PRD (Conversation, Message, noms absents) restent à John.
- Decision: 2026-12-08 — Règle de découpage des stories, pour chaque epic : une story est backend ou frontend, jamais les deux. Une story frontend dépend de la story backend dont elle consomme le contrat (`contract.yaml` de l'arch-epic). Porteur du produit, appliquée d'abord à epic-comptes-et-profils.
