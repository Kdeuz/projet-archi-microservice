---
title: "Messagerie — PRD de l'initiative"
template: prd
label: "Initiative PRD"
version: 1.5.0
status: final
created: "2026-12-07"
updated: "2026-12-08"
sources:
  - AGENTS.md
  - docs/README.md
  - docs/veille/classifieur-moderation.md
  - "demande du porteur du produit (session du 2026-12-07)"
---

# Messagerie — PRD de l'initiative

## Table of Contents

- [Problem and users](#problem-and-users) : problème, utilisateurs, lecteurs.
- [OKRs](#okrs) : objectifs, résultats clés `OKR-N` et leurs trois bandes, contre-mesures.
- [Scope and non-goals](#scope-and-non-goals) : dans le périmètre, plus tard, jamais.
- [Invariants](#invariants) : règles `INV-N` que tout epic respecte.
- [Shared nouns and seams](#shared-nouns-and-seams) : noms partagés, cycle de vie du message, systèmes externes.
- [Journeys](#journeys) : parcours `UJ-N` de bout en bout.
- [Capabilities Matrix](#capabilities-matrix) : capacités `CAP-N`, epics, OKR.
- [Epic map](#epic-map) : epics `E01` à `E10`, détails réservés à chaque epic, premier epic.
- [Deferred decisions and risks](#deferred-decisions-and-risks) : questions ouvertes `OQ-N`, risques.

## Problem and users

Lecteurs : Winston (architecture), Sofia (découpage en stories), agents codeurs. Entrées : [AGENTS.md](../../../AGENTS.md) (pile : Rust, Lit, PostgreSQL, cloud), [veille sur le classifieur](../../veille/classifieur-moderation.md), demande du porteur du produit du 2026-12-07.

Le **porteur du produit** est l'auteur de la demande ; il tranche les décisions produit. John (agent PM de BMAD) a rédigé ce document avec lui.

Produit neuf : aucun code n'existe. La messagerie couvre les fonctions d'un Discord de base. Elle sert deux usages : discuter en privé entre amis, et animer une communauté dans un serveur, avec ses salons et sa modération.

Le problème qui distingue ce produit est la modération. Dans un serveur, un message offensif reste visible tant qu'un modérateur ne le voit pas. Le classifieur réduit ce délai.

Utilisateurs :

- **Membre** : discute en MP, en groupe privé et dans les salons des serveurs qu'il rejoint.
- **Admin de groupe privé** : règle le groupe, gère les droits des membres, retire un message.
- **Admin et modérateur de serveur** : gèrent rôles, droits, exclusions et bannissements. Ils reçoivent les alertes du classifieur.
- **Service externe** : poste dans un salon par webhook entrant.

## OKRs

Objectifs, résultats clés et bandes proposés par John, validés par le porteur du produit le 2026-12-08.

Aujourd'hui : produit neuf, aucune mesure n'existe.

**O1 — Temps réel.** Les membres discutent en temps réel, comme sur un Discord de base.

| ID | Mesure | Passable | Bon | Excellent | Mesure en production, lecture | Epics |
|---|---|---|---|---|---|---|
| **OKR-1 — Latence de livraison** | Délai entre l'envoi d'un message et son affichage chez un destinataire connecté, p95 | ≤ 1 s | ≤ 300 ms | ≤ 100 ms | Production : horodatage backend à la réception et horodatage client à l'affichage, sur un échantillon de messages. Lu chaque semaine. Pré-production : test de charge en fin de chaque epic temps réel. | E02, E03, E04 |
| **OKR-2 — Tenue en charge** | Utilisateurs connectés en même temps pendant que OKR-1 reste au niveau Bon | 50 | 500 | 5 000 | Production : pic hebdomadaire de connexions simultanées, croisé avec OKR-1. Pré-production : test de charge avec clients simulés en fin de E02, E03, E04 et E08. | E02, E03, E04, E08 |

**O2 — Modération.** Les serveurs exposent moins leurs membres aux messages offensifs.

| ID | Mesure | Passable | Bon | Excellent | Mesure en production, lecture | Epics |
|---|---|---|---|---|---|---|
| **OKR-3 — Rappel du classifieur** | Part des messages bannissables que le classifieur détecte, sur le jeu de test maison (OQ-3) | ≥ 0,70 | ≥ 0,85 | ≥ 0,95 | Pré-production : jeu de test maison à chaque version du modèle. Production : messages détectés, rapportés aux messages détectés plus les messages qu'un modérateur retire sans alerte du classifieur. Lu chaque semaine. | E09 |
| **OKR-4 — Alertes confirmées** | Part des alertes du classifieur qu'un modérateur confirme | ≥ 60 % | ≥ 80 % | ≥ 95 % | Verdicts des modérateurs au journal d'audit. Lu chaque semaine après la mise en service de E09. | E05, E09 |
| **OKR-5 — Délai d'exposition** | Délai entre l'envoi d'un message bannissable détecté et son masquage, p95 | ≤ 10 s | ≤ 1 s | 0 s : le message n'est jamais diffusé | Horodatages d'envoi et de masquage au journal d'audit. Lu chaque semaine après la mise en service de E09. | E05, E09 |

Contre-mesures :

- OKR-4 garde OKR-3 honnête : un classifieur qui signale tout atteint un fort rappel, mais ses alertes confirmées chutent.
- La part des messages masqués puis rétablis par un modérateur garde OKR-5 honnête : un masquage automatique trop large réduit l'exposition, mais fait monter cette part.
- OKR-1, mesuré dans un serveur où le classifieur est actif, garde OKR-5 honnête si le classifieur juge avant diffusion (OQ-2).
- OKR-5 ne mesure que les messages détectés. Un message que le classifieur n'a pas jugé passe (INV-9, INV-10) et entre dans le calcul de OKR-3 en production.

## Scope and non-goals

Deux espaces de conversation distincts : le **serveur** (communauté, salons, rôles) et le **groupe privé** (MP à plusieurs, un admin, réglages simples).

### Dans le périmètre

- Comptes : inscription, connexion, mot de passe oublié. Suppression du compte et export des données (RGPD).
- Profils et présence : en ligne, absent, ne pas déranger, hors ligne.
- Amis : demande d'ami que l'autre accepte. Blocage d'un utilisateur.
- Messages privés (MP) entre deux utilisateurs.
- Groupes privés : un admin désigné. Réglage « seul l'admin ajoute des membres » ou « tout membre ajoute des membres ». L'admin supprime un message.
- Serveurs : salons textuels, catégories, liens d'invitation, ajout de membre, kick, ban, rôles.
- Personnalisation, dans les serveurs et les groupes privés : nom, photo, fond, pseudo des membres propre à l'espace.
- Droits personnalisables par membre, dans les serveurs et les groupes privés : inviter, mute temporaire, bannir.
- Messages : envoi, édition, suppression, épinglage, réactions, mentions, réponse citée, fils de discussion, Markdown, aperçu des liens, sondages.
- Accusé de lecture (« vu ») et indicateur « en train d'écrire ».
- Pièces jointes : GIF, documents, photos.
- Notifications, compteur de non-lus, sourdine d'un salon ou d'un serveur.
- Recherche dans l'historique.
- Modération manuelle : signalement d'un message par un membre, journal d'audit des actions de modération.
- Modération automatique, dans les serveurs seulement : un classifieur juge chaque message à l'envoi. Il alerte un modérateur ou supprime le message.
- Webhooks entrants : un service externe poste dans un salon.

### Plus tard

- Vocal, vidéo, partage d'écran. Ils entrent quand E01 à E10 sont livrés.

### Jamais

- Emojis personnalisés par serveur.
- Mode lent.
- Application mobile native. Le client web sert aussi sur mobile, dans le navigateur.
- Abonnement payant ou paiement.
- API publique pour bots. Les webhooks entrants restent la seule intégration.
- Chiffrement de bout en bout des messages.

## Invariants

Liste proposée par John, validée par le porteur du produit le 2026-12-08.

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

## Shared nouns and seams

Un seul epic définit chaque nom : son epic propriétaire, le premier à le construire. Les epics suivants l'étendent sans le redéfinir. Le service qui détient l'enregistrement se décide dans l'arch-spine (OQ-5).

| Nom | Définition | États majeurs | Epic propriétaire |
|---|---|---|---|
| **Utilisateur** | Compte d'une personne. | actif, supprimé | E01 |
| **Profil** | Pseudo global, avatar, présence d'un utilisateur. | en ligne, absent, ne pas déranger, hors ligne | E01 |
| **Amitié** | Lien accepté entre deux utilisateurs. | demandée, acceptée, refusée, annulée, retirée | E02 |
| **Blocage** | Refus de contact d'un utilisateur envers un autre. | actif, levé | E02 |
| **Espace** | Serveur ou groupe privé. Il porte des membres, des droits et une personnalisation. | actif, supprimé | E03 |
| **Conversation** | Lieu des messages : MP, groupe privé ou salon. Un MP est une conversation hors espace. Y ont accès : les deux participants d'un MP, les membres d'un groupe privé, les membres d'un serveur que leurs droits autorisent sur le salon. | active, supprimée | E02 |
| **Salon** | Conversation d'un serveur, rangée dans une catégorie. | actif, supprimé | E04 |
| **Membre** | Appartenance d'un utilisateur à un espace, avec son pseudo propre. | membre, muet jusqu'à une date, exclu, banni | E03 |
| **Rôle** | Ensemble nommé de droits dans un serveur. | — | E05 |
| **Droit** | Permission élémentaire : inviter, mute temporaire, bannir, supprimer un message, gérer les rôles, gérer les webhooks. | accordé, retiré | E05 |
| **Message** | Texte d'un auteur dans une conversation, avec ses pièces jointes. | voir le diagramme d'états | E02 |
| **Pièce jointe** | Photo, document ou GIF lié à un message. | — | E07 |
| **Alerte de modération** | Message soumis à un modérateur par le classifieur ou par un signalement. | ouverte, confirmée, rejetée | E05 |
| **Journal d'audit** | Liste des actions de modération d'un espace. | — | E05 |
| **Lien d'invitation** | URL qui fait entrer dans un serveur, avec expiration et nombre d'utilisations. | actif, expiré, révoqué | E04 |

```mermaid
erDiagram
  UTILISATEUR ||--o{ MEMBRE : "devient"
  ESPACE ||--o{ MEMBRE : "compte"
  ESPACE |o--o{ CONVERSATION : "contient"
  MEMBRE }o--o{ ROLE : "porte"
  ROLE }o--o{ DROIT : "accorde"
  MEMBRE }o--o{ DROIT : "reçoit en propre"
  CONVERSATION ||--o{ MESSAGE : "contient"
  UTILISATEUR ||--o{ MESSAGE : "écrit"
  MESSAGE ||--o{ PIECE_JOINTE : "porte"
  MESSAGE ||--o{ ALERTE : "déclenche"
```

Cycle de vie d'un message. Quatre epics le font avancer.

```mermaid
stateDiagram-v2
  [*] --> Envoye
  Envoye --> Edite : auteur (E02)
  Edite --> Edite : auteur (E02)
  Envoye --> EnRevue : classifieur ou signalement (E09, E05)
  Edite --> EnRevue : classifieur ou signalement (E09, E05)
  EnRevue --> Envoye : modérateur rejette l'alerte (E05)
  EnRevue --> Retire : modérateur confirme (E05)
  Envoye --> Retire : admin ou modérateur (E03, E05)
  Envoye --> Supprime : auteur (E02)
  Edite --> Supprime : auteur (E02)
  Retire --> [*]
  Supprime --> [*]
```

Coutures avec l'extérieur :

| Système | Ce qui passe | Propriétaire de l'autre côté | Epic |
|---|---|---|---|
| Stockage objet | Fichiers des pièces jointes | Fournisseur cloud (OQ-6) | E07 |
| Service d'e-mail | E-mails de vérification et de mot de passe oublié | Service tiers | E01 |
| API de GIF | Recherche et liens de GIF | Service tiers (OQ-7) | E07 |
| Pages web externes | Métadonnées lues pour l'aperçu des liens | Sites tiers | E06 |
| Web Push | Notifications hors de l'onglet | Navigateur et son service push | E08 |
| Service externe | Message posté par webhook entrant | Propriétaire du webhook | E10 |
| Modèle du classifieur | Poids du modèle, jeux de données | Hugging Face et auteurs du modèle (licence) | E09 |

```mermaid
flowchart LR
  CLIENT[Client web Lit] <-- "messages temps réel, API" --> BACK[Backend Rust]
  BACK --> PG[(PostgreSQL)]
  BACK --> OBJ[(Stockage objet)]
  BACK --> MAIL[Service d'e-mail]
  BACK --> GIF[API de GIF]
  BACK --> WEB[Pages web externes]
  BACK --> PUSH[Web Push]
  EXT[Service externe] -- "webhook entrant" --> BACK
  BACK <-- "texte, verdict" --> CLF[Classifieur]
  HF[Hugging Face] -. "modèle, données" .-> CLF
```

## Journeys

Parcours rédigés par John à partir de la liste de fonctions, validés par le porteur du produit le 2026-12-08.

- **UJ-1 — Rejoindre une communauté.** Une nouvelle membre reçoit un lien d'invitation (E04). Elle crée son compte (E01) et rejoint le serveur (E04). Elle lit un salon, répond en citant, réagit et mentionne un autre membre (E06). Le membre mentionné reçoit une notification (E08).
- **UJ-2 — Amis et groupe privé.** Un utilisateur envoie une demande d'ami ; l'autre accepte (E02). Ils échangent en MP et voient « vu » et « en train d'écrire » (E02). L'un crée un groupe privé avec un troisième ami, le nomme, lui donne une photo et un fond (E03). Il y partage une photo et un GIF (E07).
- **UJ-3 — Message offensif dans un serveur.** Un membre envoie un message offensif dans un salon. Le classifieur le juge (E09). Une modératrice reçoit l'alerte, confirme, retire le message et rend le membre muet pour une durée (E05). Le journal d'audit garde chaque étape (E05).

```mermaid
flowchart TD
  A[Un membre envoie un message dans un salon] --> B{Verdict du classifieur}
  B -- sain --> C[Message visible]
  B -- bannissable --> D{Mode du classifieur, OQ-2}
  D -- avant diffusion --> E[Message retenu, alerte ouverte]
  D -- après diffusion --> F[Message visible puis masqué, alerte ouverte]
  E --> G[Une modératrice traite l'alerte]
  F --> G
  G -- confirme --> H[Message retiré, sanction, entrée au journal d'audit]
  G -- rejette --> I[Message rétabli, entrée au journal d'audit]
```

## Capabilities Matrix

| ID | Capability | Owning Epics | OKRs Moved |
|---|---|---|---|
| **CAP-1** | Comptes et profils | E01 | — |
| **CAP-2** | Signaux de présence : présence, « en train d'écrire », « vu » | E01, E02 | — |
| **CAP-3** | Relations : amis, blocage | E02 | — |
| **CAP-4** | Messagerie de base : envoi, édition, suppression, historique ordonné | E02, E03, E04 | OKR-1, OKR-2 |
| **CAP-5** | Espaces : groupes privés, serveurs, salons, invitations, personnalisation | E03, E04 | OKR-1, OKR-2 |
| **CAP-6** | Rôles et droits | E05 | — |
| **CAP-7** | Modération manuelle : sanctions, signalement, journal d'audit | E05 | OKR-4, OKR-5 |
| **CAP-8** | Messages enrichis | E06 | — |
| **CAP-9** | Pièces jointes | E07 | — |
| **CAP-10** | Notifications et recherche | E08 | OKR-2 |
| **CAP-11** | Modération automatique | E09 | OKR-3, OKR-4, OKR-5 |
| **CAP-12** | Webhooks entrants | E10 | — |

## Epic map

Découpage et contenu des epics validés par le porteur du produit le 2026-12-08.

### E01: Comptes et profils

- CAP-1, CAP-2. Un visiteur crée un compte, se connecte, règle son profil et sa présence.
- Fini quand : un utilisateur crée un compte, se connecte, réinitialise son mot de passe et voit la présence d'un autre utilisateur. Il exporte ses données et supprime son compte.
- OKR : aucun. Dépend de : rien.

Saved for this epic:
- « profiles ».
- Mot de passe oublié.
- Suppression du compte et export des données (RGPD).
- Présence : en ligne, absent, ne pas déranger, hors ligne.

### E02: Amis et MP

- CAP-2, CAP-3, CAP-4. Deux utilisateurs deviennent amis et discutent en MP, en temps réel.
- Fini quand : A envoie une demande, B accepte, ils échangent, éditent et suppriment des messages en temps réel. Un blocage coupe le contact. OKR-1 atteint Passable en test de charge à 50 utilisateurs connectés.
- OKR-1, OKR-2. Dépend de : E01.

Saved for this epic:
- « amis, mp, édition de message, suppression ».
- « demande d'ami à accepter ».
- « bloquer utilisateur ».
- « mentionner si le message est vu par le destinataire ». « vu » vaut dans les MP et les groupes privés, pas dans les salons.
- Indicateur « en train d'écrire ».

### E03: Groupes privés

- CAP-4, CAP-5. Des amis discutent à plusieurs dans un groupe que son admin règle.
- Fini quand : un admin crée un groupe, le personnalise, règle qui ajoute des membres et retire un message.
- OKR-1, OKR-2. Dépend de : E02.

Saved for this epic:
- « customiser le nom du groupe, la photo du groupe, les pseudos des membres au sein du groupe, le background ».
- « définir l'admin du groupe ».
- « choisir si seul l'admin a le droit d'ajouter des membres ou bien tous les membres ont le droit aussi ».
- « suppression des messages par l'admin du groupe ».

### E04: Serveurs et salons

- CAP-4, CAP-5. Une communauté a son serveur, ses salons, ses catégories, et invite par lien.
- Fini quand : un admin crée un serveur et des salons. Un membre rejoint par lien et discute dans un salon. OKR-1 atteint Passable en test de charge à 50 utilisateurs connectés.
- OKR-1, OKR-2. Dépend de : E01, E02 (cœur des messages).

Saved for this epic:
- « ajouter au serveur ».
- Liens d'invitation, avec expiration et nombre d'utilisations.
- Catégories de salons.
- Personnalisation du serveur : nom, photo, fond, pseudo propre au serveur.

### E05: Droits et modération manuelle

- CAP-6, CAP-7. Admins et modérateurs règlent rôles et droits et sanctionnent, dans les serveurs et les groupes privés.
- Fini quand : un admin crée un rôle et ses droits. Un modérateur rend un membre muet pour une durée, l'exclut, le bannit. Chaque action entre au journal d'audit.
- OKR-4, OKR-5. Dépend de : E03, E04.

Saved for this epic:
- « kick du serveur, ban du serveur ».
- « rôle utilisateur du serveur ».
- « customiser droits d'utilisateur dans le groupe (inviter utilisateurs, mute temporairement, bannir) ». Ces droits valent aussi dans les serveurs.
- Signalement d'un message par un membre.
- Journal d'audit des actions de modération.
- Droit de gérer les webhooks, utilisé par E10.

### E06: Messages enrichis

- CAP-8. Les membres enrichissent leurs échanges dans toutes les conversations.
- Fini quand : un membre réagit, épingle, mentionne, répond en citant, ouvre un fil, met en forme et crée un sondage.
- OKR : aucun. Dépend de : E02, E03, E04.

Saved for this epic:
- « épingler un message », « réaction aux messages », « mentions ».
- Réponse citée, fils de discussion.
- Markdown.
- Aperçu des liens. Le backend lit des URL que les membres fournissent : risque de SSRF.
- Sondages.

### E07: Pièces jointes

- CAP-9. Les membres partagent des fichiers dans toutes les conversations.
- Fini quand : un membre envoie une photo, un document et un GIF dans un MP, un groupe et un salon.
- OKR : aucun. Dépend de : E02, E03, E04.

Saved for this epic:
- « envoyer des gifs, ajouter des documents, des photos ».

### E08: Notifications et recherche

- CAP-10. Un membre ne rate rien et retrouve un ancien message.
- Fini quand : un membre hors de l'onglet reçoit une notification de mention. Il voit ses non-lus, met un salon en sourdine et retrouve un ancien message par la recherche.
- OKR-2. Dépend de : E02, E04, E06 (mentions).

Saved for this epic:
- Notifications, compteur de non-lus, sourdine d'un salon ou d'un serveur.
- Recherche dans l'historique.

### E09: Modération automatique

- CAP-11. Dans les serveurs, le classifieur juge chaque message et alerte un modérateur ou supprime le message.
- Fini quand : sur le jeu de test maison, OKR-3 atteint Passable. En service, un message bannissable ouvre une alerte qu'un modérateur traite.
- OKR-3, OKR-4, OKR-5. Dépend de : E04, E05 (alertes, journal d'audit).

Saved for this epic:
- « un petit classifieur entraîné sur des messages bannissables et non bannissables afin d'alerter un modérateur/supprimer le message, qui agit à l'envoi de chaque message ».
- Serveurs seulement.
- « vérifier si c'est faisable, niveau serveur, ram, fluidité » : banc d'essai local en premier. Aucune source ne mesure latence ni RAM ([veille](../../veille/classifieur-moderation.md)).
- Les F1 français publiés sont mesurés en domaine, hors chat : à vérifier sur le jeu de test maison.
- Licence OpenRAIL++ de plusieurs modèles : restrictions d'usage à lire avant le choix.

### E10: Webhooks entrants

- CAP-12. Un service externe poste dans un salon.
- Fini quand : un service externe poste par l'URL d'un webhook. Un admin révoque le webhook.
- OKR : aucun. Dépend de : E04, E05 (droit de gérer les webhooks).

### Premier epic

E01 d'abord : chaque parcours commence par un compte. Le banc d'essai de E09 démarre en parallèle, car E09 porte la plus grande incertitude.

## Deferred decisions and risks

| ID | Décision ou question | Qui tranche | Pour quand |
|---|---|---|---|
| **OQ-1 — Classifieur dans les groupes** | Confirmer que les groupes privés n'ont pas de classifieur. La demande initiale disait « notifier l'admin si un message est offensif au sein du groupe ». La réponse suivante limite le classifieur aux serveurs. | Porteur du produit | Inception de E09 |
| **OQ-2 — Mode du classifieur** | Avant diffusion, après diffusion ou mixte. Budget de verdict par message, cité par INV-9 et INV-10. En mode avant diffusion, ce budget tient dans OKR-1 Passable. Le banc d'essai de E09 éclaire ces choix. | Porteur du produit | Inception de E09 |
| **OQ-3 — Définition de « bannissable »** | Aucun jeu public ne porte cette étiquette. Il faut une définition et un jeu de test maison de messages de chat en français. | Porteur du produit | Avant le banc d'essai de E09 |
| **OQ-4 — Exécution du classifieur** | Inférence en Rust (`ort`, `tract`, `candle`, `fasttext`) ou service séparé. `ort` n'a pas de version stable. | Winston, par ADR | Arch-spine |
| **OQ-5 — Découpage en services** | Services, détenteur de chaque nom partagé, transport temps réel. | Winston, arch-spine et ADR | Avant E01 |
| **OQ-6 — Fournisseur cloud et stockage objet** | Hébergement et stockage des pièces jointes. | Winston, par ADR | Avant le premier déploiement |
| **OQ-7 — Source des GIF** | API de GIF tierce, ou GIF envoyés comme fichiers seulement. | Porteur du produit, après veille | Inception de E07 |
| **OQ-8 — Messages d'un compte supprimé** | Effacés ou anonymisés, et dans quel délai. | Porteur du produit | Inception de E01 |
| **OQ-9 — Limites des pièces jointes** | Taille maximale et types acceptés. | Porteur du produit | Inception de E07 |

Risques pour l'ensemble :

- **Latence du classifieur non mesurée.** Si le mode « avant diffusion » est retenu, le classifieur se place sur le chemin d'envoi de E04. Réponse : banc d'essai au début de E09, avant tout choix de mode (OQ-2).
- **Périmètre large.** Dix epics couvrent un Discord de base. Réponse : E06, E08 et E10 sont les plus reportables. Aucun epic ne dépend de E08 ni de E10, et seul E08 dépend de E06. Reporter E06 et E08 retire de UJ-1 les mentions et la notification.
