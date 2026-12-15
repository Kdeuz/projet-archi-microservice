---
title: "Messagerie — Arch-spine de l'initiative"
template: arch-spine
label: "Architecture Spine"
version: 1.2.0
category: delivery
status: final
created: "2026-12-08"
updated: "2026-12-15"
sources:
  - AGENTS.md
  - docs/README.md
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
  - docs/veille/classifieur-moderation.md
  - docs/veille/pile-backend-rust.md
  - docs/veille/pile-front-et-bus.md
  - docs/veille/proxy-crates-email.md
  - "réponses du porteur du produit (session du 2026-12-08)"
---

# Messagerie — Arch-spine de l'initiative

## Table of Contents

- [Context and inherited invariants](#context-and-inherited-invariants) : entrées, cadre fixé par l'équipe, bornes `OKR-N`, invariants `INV-N`, questions héritées.
- [Coupling radar](#coupling-radar) : signaux transverses tirés des notes « Saved for this epic ».
- [Design paradigm and boundaries](#design-paradigm-and-boundaries) : services, propriété des noms partagés, chemin d'envoi, sondes des OKR.
- [AI and probabilistic boundaries](#ai-and-probabilistic-boundaries) : classifieur, repli, critère d'entrée en service.
- [Invariants and decisions](#invariants-and-decisions) : décisions `AD-1` à `AD-18`.
- [Consistency conventions](#consistency-conventions) : langue, nommage, formats, règles transverses, glossaire.
- [Stack](#stack) : versions vérifiées par veille.
- [Structural seed and operations](#structural-seed-and-operations) : environnements, boucle locale, tests, enveloppe, arborescence, entités.
- [Contract index](#contract-index) : contrats partagés entre epics.
- [Capability map](#capability-map) : epic vers services et `AD-n`.
- [Explicitly deferred decisions](#explicitly-deferred-decisions) : ce qui attend un `arch-epic`, un banc d'essai ou le porteur du produit.
- [Open questions](#open-questions) : questions ouvertes du spine.

## Context and inherited invariants

Entrées : [initiative](../initiative-messagerie.md), [PRD](../prd-messagerie/prd-messagerie.md), [veille classifieur](../../veille/classifieur-moderation.md), [veille backend](../../veille/pile-backend-rust.md), [veille front et bus](../../veille/pile-front-et-bus.md), [veille proxy, crates, e-mail](../../veille/proxy-crates-email.md), [AGENTS.md](../../../AGENTS.md). Aucun `arch-enterprise` parent. Produit neuf : aucun code n'existe, aucune convention à ratifier.

Pile imposée par [AGENTS.md](../../../AGENTS.md) : backend Rust, frontend Lit, PostgreSQL, monorepo. AGENTS.md prévoit un hébergement cloud, tranché par ADR. Le porteur du produit reporte ce choix (OQ-6) : son serveur Linux reste une cible possible.

Cadre fixé par l'équipe le 2026-12-08. Le sujet du cours n'impose aucun de ces points : ce sont des choix.

- Un Dockerfile par service et `docker compose`. Ni Kubernetes, ni CI/CD : les tests tournent en local avant chaque pull request.
- Services visés : frontend, backend, PostgreSQL, classifieur en service séparé, plus deux ou trois autres au besoin.
- Budget d'hébergement : 0 €.
- Le code se développe et se teste sur le PC local, conteneurs de test compris.

Bornes chiffrées héritées du [PRD](../prd-messagerie/prd-messagerie.md#okrs) :

| OKR | Mesure | Passable | Bon |
|---|---|---|---|
| Latence de livraison (OKR-1) | envoi vers affichage, p95 | ≤ 1 s | ≤ 300 ms |
| Tenue en charge (OKR-2) | connectés simultanés, OKR-1 au niveau Bon | 50 | 500 |
| Rappel du classifieur (OKR-3) | messages bannissables détectés | ≥ 0,70 | ≥ 0,85 |
| Alertes confirmées (OKR-4) | alertes confirmées par un modérateur | ≥ 60 % | ≥ 80 % |
| Délai d'exposition (OKR-5) | envoi vers masquage, p95 | ≤ 10 s | ≤ 1 s |

Invariants hérités du [PRD](../prd-messagerie/prd-messagerie.md#invariants), cités par leur nom : autorisation côté backend (INV-1), lecture réservée (INV-2), message confirmé, message persisté (INV-3), ordre unique (INV-4), blocage (INV-5), bannissement (INV-6), suppression et retrait effectifs (INV-7), journal d'audit (INV-8), livraison sans verdict (INV-9), alerte sans verdict (INV-10), édition jugée (INV-11), mot de passe (INV-12).

Noms partagés : voir [Shared nouns and seams](../prd-messagerie/prd-messagerie.md#shared-nouns-and-seams). Ce spine fixe le service qui détient chacun.

Questions du PRD que ce spine tranche : exécution du classifieur (OQ-4), en partie, et découpage en services (OQ-5). Le mode du classifieur (OQ-2) reste au porteur du produit ; ce spine ne ferme aucune de ses options.

## Coupling radar

Balayage des notes « Saved for this epic » et des dépendances du [PRD](../prd-messagerie/prd-messagerie.md#epic-map). Chaque ligne est un signal qui traverse plusieurs epics. Les notes propres à un seul epic restent à son `arch-epic`.

| Signal | Epics | Conséquence pour le spine | Décision |
|---|---|---|---|
| Identité et session | tous | Un seul émetteur d'identité. Chaque service vérifie l'identité sans rappeler cet émetteur à chaque requête. | AD-7 |
| Calcul des droits (INV-1, INV-2) | E02 à E10 | Membre, Rôle et Droit (E03, E04, E05) décident chaque lecture et chaque écriture de message. C'est le couplage le plus fort. | AD-1, AD-3 |
| Événements temps réel | E01, E02, E03, E04, E05, E06, E09 | Messages, éditions, suppressions, « vu », « en train d'écrire », présence, réactions, masquages : un seul canal vers le client. | AD-3, AD-4, AD-6 |
| Cycle de vie du message | E02, E03, E05, E09 | Quatre epics font avancer le même diagramme d'états. Un seul service possède ces états. | AD-1, AD-8 |
| Porte de modération sur le chemin d'envoi | E04, E09 | Le mode « avant diffusion » (OQ-2) place le classifieur entre persistance et livraison. Le chemin d'envoi garde une étape entre ces deux points. | AD-8 |
| Effets asynchrones d'un message | E06, E08, E09 | Un message créé ou édité déclenche classifieur, mentions, notifications, index de recherche, aperçu des liens. | AD-6 |
| Effacement propagé (INV-7) | E02, E05, E07, E08 | Une suppression ou un retrait doit atteindre lecture, recherche, notifications et fichiers. | AD-3, AD-10, AD-13 |
| Sanction sur connexion ouverte (INV-2, INV-6) | E04, E05 | Un bannissement ou une exclusion arrête aussi les livraisons vers les connexions déjà ouvertes. | AD-3 |
| Journal d'audit (INV-8) | E03, E05, E09 | Admin de groupe, modérateur et classifieur écrivent dans le même journal. | AD-14 |
| Position de lecture | E02, E08 | « vu » (E02) et compteur de non-lus (E08) lisent la même position de lecture par membre. | AD-1 |
| Fichiers en stockage | E01, E03, E04, E07 | Avatar, photo et fond d'espace, pièces jointes : un seul chemin d'envoi de fichier. | AD-10 |
| Appels sortants vers une URL fournie | E06, E07, E08 | Aperçu des liens (risque de SSRF), API de GIF, Web Push : une seule garde de sortie réseau. | AD-9 |
| Auteur non humain | E10 | Un webhook entrant crée un message sans utilisateur connecté. | AD-16 |
| Données d'un utilisateur dispersées (RGPD) | E01 et tous | Export et suppression du compte touchent les données de chaque service (OQ-8). | AD-11 |
| Recherche filtrée (INV-2, INV-7) | E08 | La recherche applique les mêmes droits de lecture que l'historique. | AD-13 |

## Design paradigm and boundaries

Paradigme : cinq services backend découpés par propriété des données. C'est l'option « B ajusté » de [ADR-0001](../../adr/ADR-0001-decoupage-en-services.md), choisie par le porteur du produit le 2026-12-08. Chaque service à état possède sa base et publie des événements. Aucun service ne lit la base d'un autre. `core` regroupe espaces, messages et modération manuelle : le calcul des droits reste ainsi dans un seul service.

| Service | Rôle | Noms partagés détenus | Epics |
|---|---|---|---|
| `web` | Conteneur Caddy. Sert le client Lit. Seul point d'entrée HTTP et WebSocket. | aucun | tous |
| `identity` | Comptes, connexion, jetons, e-mails, statut de présence choisi, orchestration RGPD. | Utilisateur, Profil | E01 |
| `core` | Backend métier. Seul service qui décide un droit. | Amitié, Blocage, Espace, Membre, Rôle, Droit, Lien d'invitation, Conversation, Salon, Message, Pièce jointe (référence), Position de lecture, Webhook entrant, Alerte de modération, Journal d'audit | E02 à E10 |
| `gateway` | Connexions WebSocket, présence effective, livraison temps réel. Aucune base. | aucun ; présence en mémoire | E01, E02 |
| `media` | Stockage des fichiers, aperçu des liens, GIF. | Fichier | E01, E03, E04, E06, E07 |
| `classifier` | Rend un score pour un texte. Aucun état. | aucun | E09 |
| `postgres` | Une instance, une base par service à état. | — | — |
| `nats` | Événements de domaine, livraisons, requêtes entre services. | — | — |

Sens des dépendances : le client ne parle qu'à `web`. Les services ne s'appellent pas en HTTP entre eux. Ils échangent par `nats`.

```mermaid
flowchart LR
  NAV[Client Lit] -->|HTTPS, WebSocket| WEB[web]
  WEB -->|/api/identity| ID[identity]
  WEB -->|/api/core| CO[core]
  WEB -->|/api/media| ME[media]
  WEB -->|/ws| PA[gateway]
  ID -->|événements| BUS[(nats)]
  CO -->|événements, livraisons, requête de score| BUS
  ME -->|événements| BUS
  PA -->|signaux de présence et de saisie| BUS
  BUS -->|livraisons| PA
  BUS -->|événements, signaux| CO
  BUS -->|événements| ME
  BUS -->|requête de score| CL[classifier]
  ID --> PG[(postgres)]
  CO --> PG
  ME --> PG
  ME --> FS[(volume de fichiers)]
```

Chemin d'envoi d'un message de salon, en mode « avant diffusion » :

```mermaid
sequenceDiagram
  participant C as Client
  participant CO as core
  participant N as nats
  participant CL as classifier
  participant P as gateway
  C->>CO: POST message (via web)
  CO->>CO: commit du message en pending, seq, outbox
  CO-->>C: 201 (INV-3)
  CO->>CL: requête de score, délai = budget de verdict
  CL-->>CO: score, version du modèle
  CO->>N: livraison par destinataire autorisé
  N->>P: livraison
  P->>C: événement WebSocket
```

En mode « après diffusion » (OQ-2), le message est commité en `sent` et la livraison part avant la requête de score. Le reste du chemin ne change pas.

Sondes des OKR :

| OKR | Sonde | Service |
|---|---|---|
| OKR-1 | `core` horodate la réception du message. Le client envoie un échantillon de délais d'affichage par `POST /api/core/latency-samples` (AD-35 de l'[arch-epic de E02](../tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md)). | `core`, client |
| OKR-2 | `gateway` compte les connexions ouvertes. | `gateway` |
| OKR-3, OKR-4, OKR-5 | Scores, horodatages d'envoi et de masquage, décisions des modérateurs au journal d'audit. | `core` |

## AI and probabilistic boundaries

Seul composant probabiliste : le `classifier`. Aucun LLM, aucun RAG, aucun outil appelé par un modèle : l'injection de prompt est sans objet.

- **Partage des rôles.** Le `classifier` rend un score et la version de son modèle. `core` compare le score à ses seuils et décide : rien, alerte ou masquage. `core` écrit chaque état, chaque alerte et chaque entrée du journal d'audit. Le `classifier` n'écrit rien.
- **Repli.** Délai dépassé, erreur, réponse invalide ou `classifier` arrêté : `core` livre le message (INV-9) et ouvre une alerte (INV-10). AD-8 fixe le sort d'un score tardif.
- **Surcharge.** Le `classifier` borne sa file d'attente. File pleine : il refuse tout de suite, et `core` applique le repli. Une limite de CPU dans `compose.yaml` empêche le `classifier` de priver les autres services.
- **Modèle en configuration.** Le nom et la version du modèle viennent de la configuration du `classifier`. Le fichier du modèle vit dans un volume, hors de l'image et hors du dépôt. Les seuils de décision vivent dans la configuration de `core`.
- **Critère d'entrée en service.** Une version du modèle entre en service si, sur le jeu de test maison (OQ-3), son rappel atteint OKR-3 Passable (≥ 0,70) et sa précision atteint 0,60. La précision sert d'indicateur avancé de OKR-4. Le p95 du temps de score, mesuré au banc d'essai sur le PC local, reste sous le budget de verdict. Le porteur du produit a validé ces seuils le 2026-12-08 et les revoit après les premiers résultats.
- **Données personnelles.** Le `classifier` ne journalise jamais le texte d'un message. `core` journalise l'identifiant du message, jamais son texte.
- **Exécution.** Le `classifier` est un service séparé, par choix de l'équipe : il isole l'inférence, avec sa propre limite de CPU ([ADR-0001](../../adr/ADR-0001-decoupage-en-services.md)). Le moteur d'inférence (`ort`, `tract`, `candle`, `fasttext`) et le modèle se choisissent par ADR après le banc d'essai de E09.

## Invariants and decisions

### AD-1 — Propriété des données par service

- **Binds:** all
- **Prevents:** deux services qui écrivent le même nom partagé ; une règle métier codée dans deux services.
- **Rule:** chaque nom partagé a un seul service propriétaire, fixé dans [Design paradigm and boundaries](#design-paradigm-and-boundaries). Seul ce service écrit ce nom. Un autre service obtient la donnée par événement ou par l'API du propriétaire.
- **Why:** le cadre fixé par l'équipe demande des services, et `core` garde le calcul des droits en un seul lieu. Voir [ADR-0001](../../adr/ADR-0001-decoupage-en-services.md).

### AD-2 — Une base par service à état

- **Binds:** all
- **Prevents:** une jointure entre services ; une migration d'un service qui casse un autre service.
- **Rule:** l'instance `postgres` porte une base et un rôle par service à état. Le rôle d'un service n'a aucun droit sur la base d'un autre service. Chaque service applique ses propres migrations au démarrage.
- **Why:** une seule instance tient dans le budget de 0 € et sur le PC local. Voir [ADR-0001](../../adr/ADR-0001-decoupage-en-services.md).

### AD-3 — `core` seul décide un droit et calcule les destinataires

- **Binds:** all
- **Prevents:** un droit vérifié dans `gateway` ou `media` ; un événement livré à un membre banni, exclu ou bloqué.
- **Rule:** `core` vérifie les droits de l'acteur à chaque requête (INV-1, INV-2).
- **Rule:** `core` refuse un MP et une demande d'ami d'un utilisateur bloqué (INV-5). `core` refuse l'entrée d'un banni, lien d'invitation compris (INV-6).
- **Rule:** `core` calcule les destinataires de chaque événement au moment de la livraison, puis publie une livraison par destinataire autorisé. `gateway` livre sans vérifier aucun droit.
- **Rule:** la présence et la saisie suivent ce chemin : `gateway` publie le signal, `core` calcule les destinataires.
- **Rule:** après un bannissement ou une exclusion, `core` arrête les livraisons vers ce membre et lui livre un dernier événement de retrait de l'espace.
- **Why:** une sanction prend effet sur les connexions ouvertes dès la livraison suivante. Le coût d'une livraison par destinataire se mesure au test de charge de E04 (voir [Explicitly deferred decisions](#explicitly-deferred-decisions)).

### AD-4 — Écriture par HTTP, poussée par WebSocket

- **Binds:** all
- **Prevents:** une écriture métier sur le WebSocket ; une confirmation avant persistance.
- **Rule:** toute écriture métier est une requête HTTP vers le service propriétaire, par `web`. Le service répond en succès après le commit seulement (INV-3).
- **Rule:** le WebSocket porte les événements du serveur vers le client. Dans l'autre sens, il porte deux signaux éphémères seulement : saisie en cours et activité de présence.
- **Why:** une seule voie d'écriture donne des codes HTTP, des reprises et une clé d'idempotence.

### AD-5 — Séquence par conversation

- **Binds:** E02, E03, E04, E05, E06, E08
- **Prevents:** un ordre différent entre membres (INV-4) ; un client figé après un événement perdu.
- **Rule:** `core` incrémente le compteur `seq` de la ligne de conversation par `UPDATE … RETURNING`, dans la transaction de chaque changement. Le verrou de ligne sérialise les changements d'une conversation. Un rollback annule l'incrément, donc la suite n'a aucun trou.
- **Rule:** l'ordre des messages est le `seq` de leur création. Un client qui voit un trou dans `seq`, ou qui se reconnecte, recharge les changements manquants par HTTP.
- **Why:** la livraison temps réel peut alors perdre ou doubler un événement sans fausser l'affichage.

### AD-6 — Événements par outbox et NATS

- **Binds:** all
- **Prevents:** un événement perdu entre commit et publication ; un double traitement d'un événement rejoué.
- **Rule:** un service écrit chaque événement dans sa table outbox, dans la transaction du changement. Un relais, dans le processus de ce service, publie l'outbox vers NATS JetStream.
- **Rule:** le relais se réveille par `LISTEN/NOTIFY` après chaque commit. Un balayage de l'outbox, chaque seconde, rattrape une notification perdue.
- **Rule:** chaque consommateur ignore un `id` d'événement déjà traité. Les livraisons vers `gateway` et les requêtes de score passent par NATS core, sans persistance.
- **Rule:** une requête NATS core prend le sujet `rpc.<service>.<nom>`. Aucun sujet NATS core ne tombe sous le sujet d'un flux JetStream.
- **Rule:** un consommateur n'accuse jamais un événement dont le traitement échoue. Un effet hors base se note en base avec l'événement, puis se rejoue jusqu'à réussite.
- **Why:** JetStream livre au moins une fois, et un relais d'outbox peut publier deux fois ([veille front et bus](../../veille/pile-front-et-bus.md)). Le réveil par `LISTEN/NOTIFY` garde le relais hors du budget de OKR-1. Voir [ADR-0002](../../adr/ADR-0002-bus-nats-et-outbox.md), [ADR-0005](../../adr/ADR-0005-consommateur-sans-perte.md) et [ADR-0006](../../adr/ADR-0006-sujets-nats-core-hors-des-flux.md).

### AD-7 — Jetons émis par `identity`

- **Binds:** all
- **Prevents:** un appel à `identity` à chaque requête ; un jeton lisible par le JavaScript du client ; un WebSocket ouvert depuis un autre site.
- **Rule:** `identity` émet un jeton d'accès JWT, signé par clé asymétrique et valable 15 minutes. `identity` émet aussi un jeton de renouvellement opaque, stocké haché et remplacé à chaque usage.
- **Rule:** les deux jetons voyagent en cookie `HttpOnly`, `Secure`, `SameSite=Strict`. Chaque service vérifie le jeton d'accès avec la clé publique de `identity`, reçue par configuration.
- **Rule:** `gateway` refuse l'ouverture d'un WebSocket dont l'en-tête `Origin` diffère de l'origine de `web`. `gateway` ferme le WebSocket à l'expiration du jeton ; le client renouvelle son jeton, puis se reconnecte.
- **Rule:** `identity` hache chaque mot de passe en Argon2id, avec m = 19456 Kio, t = 2, p = 1, le minimum OWASP (INV-12).
- **Why:** la vérification reste locale et le renouvellement reste révocable. Le porteur du produit a validé la durée de 15 minutes le 2026-12-08. Voir [ADR-0003](../../adr/ADR-0003-jetons-et-session.md).

### AD-8 — Porte de modération sur le chemin d'envoi

- **Binds:** E04, E05, E09, E10
- **Prevents:** un `classifier` qui modifie un état ; un message bloqué par une panne du `classifier` ; un score tardif ignoré.
- **Rule:** dans un serveur, le chemin d'envoi de `core` passe par une étape `moderation_gate`, entre le commit et la livraison. E04 construit cette étape, vide. E09 y branche le `classifier`.
- **Rule:** `core` envoie le texte au `classifier` par requête NATS, avec un délai égal au budget de verdict (OQ-2). Une édition repasse par la porte (INV-11).
- **Rule:** en mode « avant diffusion », le message attend son score dans l'état `pending`, invisible des autres membres. Un score sous le seuil libère la livraison. Un score au-dessus du seuil de masquage passe le message en `in_review` et ouvre une alerte.
- **Rule:** sans réponse valide dans le délai, `core` livre le message (INV-9) et ouvre une alerte (INV-10).
- **Rule:** un score reçu après le délai compte comme un verdict. Au-dessus du seuil de masquage, `core` passe le message en `in_review`, rattache le score à l'alerte ouverte et écrit l'action au journal d'audit (INV-8).
- **Rule:** en mode « avant diffusion », le budget de verdict plus le reste du chemin d'envoi tient sous 300 ms au p95 (OKR-1 Bon). Si le banc d'essai de E09 ne tient pas cette borne, OQ-2 acte que les salons modérés visent OKR-1 Passable (1 s).
- **Why:** les deux modes d'OQ-2 ne diffèrent que par la place de la livraison autour de la porte. Voir [ADR-0001](../../adr/ADR-0001-decoupage-en-services.md).

### AD-9 — Garde de sortie réseau

- **Binds:** E06, E07, E08
- **Prevents:** une SSRF vers le réseau interne par un aperçu de lien, une URL de GIF ou un point de terminaison Web Push.
- **Rule:** toute requête vers une URL fournie par un utilisateur passe par la crate `egress-guard`. Seul `media` lit une page web externe.
- **Rule:** la garde résout le nom, refuse les adresses privées, de boucle locale et lien-local, puis se connecte à l'adresse validée. La garde revalide chaque redirection de la même façon.
- **Rule:** la garde plafonne la durée et la taille de chaque réponse. L'`arch-epic` de E06 fixe ces plafonds en configuration.
- **Why:** une seule implémentation de la garde, testée une fois, ferme le risque de SSRF signalé par le PRD.

### AD-10 — Fichiers stockés par `media`, autorisés ailleurs

- **Binds:** E01, E03, E04, E07
- **Prevents:** un fichier lu sans droit (INV-2) ; un fichier encore lisible après suppression (INV-7) ; un calcul de droit dans `media`.
- **Rule:** seul `media` accède au stockage des fichiers. Le stockage est un volume Docker ; un stockage objet ne change que l'intérieur de `media` (OQ-6).
- **Rule:** `core` (pièces jointes) et `identity` (export) émettent des URL de lecture signées, valables 15 min. Chacun signe avec sa propre clé. `media` reçoit les clés de vérification par configuration. `media` vérifie signature, audience et expiration, et refuse un billet d'envoi déjà servi.
- **Rule:** une image d'espace (photo, fond) n'est pas privée. `media` la sert à tout porteur d'un jeton d'accès valide, sans URL signée. `core` signe son billet d'envoi (AD-43 de l'[arch-epic de E03](../tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md)).
- **Rule:** un avatar n'est pas privé. `media` le sert à tout porteur d'un jeton d'accès valide, sans URL signée (AD-27 de l'[arch-epic de E01](../tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md#ad-27--avatar-lisible-par-tout-utilisateur-connecté)).
- **Rule:** quand un service supprime une référence de fichier, il publie un événement de suppression. `media` efface alors le fichier, et toute URL signée vers lui échoue.
- **Rule:** E01 définit l'envoi de fichier par billet signé et l'URL signée ([contract.yaml](../tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml)). E07 étend ce contrat aux pièces jointes.
- **Why:** les droits restent dans `core` (AD-3), sans appel de `media` vers `core`.

### AD-11 — Export et suppression répartis (RGPD)

- **Binds:** all
- **Prevents:** des données d'un compte supprimé oubliées dans un service ; un journal d'audit qui garde l'identité d'un compte supprimé.
- **Rule:** `identity` publie la demande d'export et la suppression d'un compte. Chaque service exporte ses propres données sur ce compte. `media` assemble l'export en ZIP. Le transport est fixé par AD-28 de l'[arch-epic de E01](../tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md).
- **Rule:** chaque service efface ou anonymise ses propres données, selon OQ-8. Dans le journal d'audit, `core` remplace l'identifiant du compte supprimé par un pseudonyme fixe ; la ligne reste.

### AD-12 — Copie des profils dans `core`

- **Binds:** E02 à E10
- **Prevents:** un appel à `identity` pour chaque mention, recherche ou notification.
- **Rule:** `core` garde une copie en lecture seule de l'identifiant, du pseudo et de l'avatar de chaque Profil. Les événements de `identity` alimentent cette copie. `core` n'écrit jamais un Profil.

### AD-13 — Recherche dans PostgreSQL

- **Binds:** E08
- **Prevents:** un moteur de recherche en plus ; une recherche qui montre un message illisible ou effacé.
- **Rule:** `core` indexe les messages avec la recherche plein texte de PostgreSQL et le dictionnaire Snowball `french`. La requête de recherche applique les filtres de lecture de l'historique (INV-2, INV-7).
- **Why:** le dictionnaire `french` est natif ([veille backend](../../veille/pile-backend-rust.md)). Voir [ADR-0004](../../adr/ADR-0004-pile-technique.md).

### AD-14 — Audit dans la transaction de l'action

- **Binds:** E03, E05, E09
- **Prevents:** une action de modération sans trace (INV-8).
- **Rule:** `core` écrit l'entrée du journal d'audit dans la transaction de l'action de modération. Le journal d'audit est en ajout seul ; seule l'anonymisation d'AD-11 modifie une ligne.

### AD-15 — Entrée unique, même origine

- **Binds:** all
- **Prevents:** CORS et cookies inter-sites ; un service exposé sans passer par `web`.
- **Rule:** `web` sert le client et route `/api/<service>/` et `/ws` vers les services. Le client et l'API partagent une origine.
- **Rule:** sur le serveur, `web` publie le seul port ouvert. En local, `compose.dev.yaml` publie aussi les ports de `postgres`, `nats` et `mailpit`. Le client passe toujours par `web`.
- **Why:** Caddy sert les fichiers, relaie le WebSocket et gère HTTPS seul. Voir [ADR-0004](../../adr/ADR-0004-pile-technique.md).

### AD-16 — Auteur d'un message

- **Binds:** E02, E10
- **Prevents:** un chemin d'envoi parallèle pour les webhooks.
- **Rule:** l'auteur d'un message est un Utilisateur ou un webhook. Un message de webhook suit le chemin d'envoi d'un message de membre, porte de modération comprise.

### AD-17 — Pile backend

- **Binds:** all
- **Prevents:** deux frameworks web ou deux couches d'accès à la base dans le dépôt.
- **Rule:** chaque service Rust utilise `axum` sur `tokio` et accède à sa base par `sqlx`. La base est PostgreSQL 18.
- **Why:** `axum` intègre le WebSocket et la pile `tower`. `sqlx` vérifie les requêtes à la compilation et gère `LISTEN/NOTIFY`. La compatibilité de PostgreSQL 19 avec `sqlx` n'est pas confirmée. Voir [ADR-0004](../../adr/ADR-0004-pile-technique.md).

### AD-18 — Développement et tests en local

- **Binds:** all
- **Prevents:** un environnement local qui diverge du serveur ; un test qui dépend d'un état laissé par un autre test.
- **Rule:** `compose.yaml` décrit la pile sur le PC local et sur le serveur. `compose.dev.yaml` ajoute les réglages locaux d'AD-15.
- **Rule:** `compose.test.yaml` lance `postgres` et `nats` sur `tmpfs`. Chaque test d'intégration crée sa propre base par `#[sqlx::test]`.
- **Why:** le porteur du produit veut coder et tester sur le PC local.

## Consistency conventions

| Concern | Convention |
|---|---|
| Langue du code | Anglais, choisi par le porteur du produit le 2026-12-08 : identifiants, tables, routes, sujets NATS, commentaires. Un nom partagé du PRD prend l'identifiant du glossaire ci-dessous, et aucun autre. La documentation reste en français. |
| Vocabulaire | « livraison » : envoi d'un événement vers un client. « masquer » : passer un message en `in_review`. « retirer » : passer un message en `removed`, après confirmation d'un modérateur. « diffusion » ne sert que dans les noms des modes d'OQ-2. |
| Noms de services | `identity`, `core`, `gateway`, `media`, `classifier`, `web` : dossiers, conteneurs, préfixes d'URL et de sujets NATS. |
| Identifiants | UUIDv7, générés par le service propriétaire. |
| Dates | UTC. `timestamptz` en base, RFC 3339 en JSON. |
| JSON | Champs en `snake_case`. |
| Tables | `snake_case`, au pluriel : `users`, `messages`. Le pluriel évite les mots réservés de PostgreSQL comme `user` et `group` ([liste des mots-clés](https://www.postgresql.org/docs/current/sql-keywords-appendix.html)). |
| Routes HTTP | `/api/<service>/<resource>/...`, ressource au pluriel et en `kebab-case`. Aucun numéro de version dans le chemin. |
| Erreurs HTTP | `application/problem+json` (RFC 9457), avec un champ `code` stable. |
| Sujets NATS | Événement : `<service>.<entity>.<event>`, par exemple `core.message.created`. Livraison : `delivery.<user_id>`. Requête : `<service>.<action>`, par exemple `classifier.score`. |
| Enveloppe d'événement | `id`, `type`, `version`, `occurred_at`, `producer`, `data`. |
| Idempotence | Chaque consommateur garde les `id` d'événements traités. L'envoi d'un message porte une clé d'idempotence fournie par le client. |
| Rendu du contenu utilisateur | Le client ne rend jamais de HTML fourni par un utilisateur. Le Markdown devient des éléments Lit, par une liste blanche d'éléments. `unsafeHTML` est interdit sur un contenu utilisateur. |
| Journaux | JSON structuré sur la sortie standard. En-tête W3C `traceparent` propagé dans HTTP et NATS. Jamais de texte de message, de mot de passe, de jeton ni d'e-mail. |
| Configuration | Variables d'environnement. `.env.example` est versionné ; `.env` est ignoré par git. Clés de signature hors du dépôt. |
| Migrations | `services/<service>/migrations/`, en avant seulement, appliquées au démarrage du service. |
| Santé | Chaque service expose `GET /health`, utilisé par le `healthcheck` de `compose`. |

Glossaire : nom partagé du PRD vers identifiant du code.

| Nom partagé | Identifiant |
|---|---|
| Utilisateur | `user` |
| Profil | `profile` ; sa copie dans `core` : `profile_copy` |
| Amitié | `friendship` |
| Blocage | `block` |
| Espace | `space` ; serveur : `server` ; groupe privé : `group` |
| Conversation | `conversation` ; MP : `dm` |
| Salon | `channel` ; catégorie de salons : `category` |
| Membre | `member` |
| Rôle | `role` |
| Droit | `permission` |
| Message | `message` |
| États du message | `pending` (attente du score, mode « avant diffusion »), `sent`, `edited`, `in_review`, `removed`, `deleted` |
| Pièce jointe | `attachment` ; fichier stocké par `media` : `file` |
| Alerte de modération | `moderation_alert` |
| Journal d'audit | `audit_log` |
| Lien d'invitation | `invite` |
| Webhook entrant | `webhook` |
| Position de lecture | `read_marker` |
| Fil | `thread` |
| Réaction | `reaction` |
| Sondage | `poll` |
| Aperçu de lien | `link_preview` |
| Porte de modération | `moderation_gate` |
| Livraison temps réel | `delivery` |

## Stack

Versions lues par veille le 2026-12-08. Les choix avec alternatives passent par [ADR-0004](../../adr/ADR-0004-pile-technique.md).

| Name | Version | Source |
|---|---|---|
| Rust | 1.100.1, édition 2024 | [veille backend](../../veille/pile-backend-rust.md) |
| `tokio` | 1.54.1 | idem |
| `axum` | 0.8.9 | idem |
| `sqlx` | 0.9.1 | idem |
| PostgreSQL | 18.7 | idem |
| `argon2` | 0.6.0 | idem |
| `jsonwebtoken` | 12.0.0 | idem |
| `reqwest` | 0.13.5 | idem |
| NATS (serveur) | 2.15.3 | [veille front et bus](../../veille/pile-front-et-bus.md) |
| `async-nats` | 0.53.0 | idem |
| `lit` | 3.3.3 | idem |
| `vite` | 8.4.2 | idem |
| `typescript` | 7.0.2, compatibilité avec Lit et Vite non confirmée | idem |
| `uuid` (feature `v7`) | 1.29.3 | [veille proxy, crates, e-mail](../../veille/proxy-crates-email.md) |
| `tracing`, `tracing-subscriber` (feature `json`) | 0.1.44, 0.3.23 | idem |
| `serde`, `serde_json` | 1.0.229, 1.0.157 | idem |
| Caddy | 2.11.9 | idem |
| Mailpit | 1.34.1 | idem |
| Docker, Docker Compose | 29.1.3, v2.26.1 (PC local) | `docker --version`, `docker compose version` |

`#[sqlx::test]` crée une base neuve par test dans `sqlx` 0.9.1 ([veille proxy, crates, e-mail](../../veille/proxy-crates-email.md)). `testcontainers` reste écarté : la compatibilité entre `testcontainers` 0.28.0 et `testcontainers-modules` 0.15.0 n'est pas confirmée.

## Structural seed and operations

**Environnements.**

| Environnement | Machine | Rôle |
|---|---|---|
| Local | PC du porteur du produit : x86_64, 12 threads, 15 Gio de RAM, environ 12 Go de disque libre | Développement, tests d'intégration, banc d'essai du classifieur |
| Serveur | Serveur Linux du porteur du produit, sous Ubuntu 26 d'après lui ; caractéristiques à relever | Démonstration et service |
| Cloud | reporté (OQ-6) | — |

**Boucle locale.** `docker compose -f compose.yaml -f compose.dev.yaml up web postgres nats mailpit` lance l'infrastructure. Un service tourne par `cargo run` sur l'hôte, ou en conteneur avec les mêmes variables d'environnement. `web` joint un service de l'hôte par `host.docker.internal`. En local, `identity` envoie ses e-mails à Mailpit, jamais à un service réel. La chaîne Rust n'est pas encore installée sur le PC local.

**Tests.** Tests unitaires par `cargo test`. Tests d'intégration contre `compose.test.yaml`. Tests de bout en bout contre la pile `compose` complète. Les tests de charge de OKR-1 et OKR-2 suivent le calendrier du [PRD](../prd-messagerie/prd-messagerie.md#okrs).

**Enveloppe d'exploitation.**

- Coût : 0 €. Aucun service tiers payant. Le service d'e-mail (E01) et l'API de GIF (OQ-7) doivent avoir une offre gratuite.
- Disque local : environ 12 Go libres. Un seul espace de travail Cargo partage le dossier `target`. Les images Docker se construisent en plusieurs étapes.
- Mémoire : une limite de mémoire et de CPU par conteneur dans `compose.yaml`. Le `classifier` a la plus grande.
- Sauvegardes : `pg_dump` quotidien sur le serveur, à fixer au premier déploiement.
- Portes avant mise en service : critère d'entrée en service du modèle ([AI and probabilistic boundaries](#ai-and-probabilistic-boundaries)) ; tests de charge du PRD.

**Arborescence de départ.**

```text
/
├── compose.yaml
├── compose.dev.yaml
├── compose.test.yaml
├── .env.example
├── Cargo.toml              # Cargo workspace
├── services/
│   ├── identity/
│   ├── core/
│   ├── gateway/
│   ├── media/
│   └── classifier/
├── crates/
│   ├── common/             # event envelope, outbox relay, errors, token checks, tracing
│   └── egress-guard/       # SSRF guard (AD-9)
├── web/                    # Lit client and Caddy configuration
└── docs/
```

**Entités principales.** Noms et relations seulement, avec les identifiants du glossaire. Entre deux services, le lien passe par un identifiant, jamais par une clé étrangère.

```mermaid
erDiagram
  USER ||--|| PROFILE : "a (identity)"
  PROFILE ||--|| PROFILE_COPY : "copié dans core"
  USER ||--o{ FRIENDSHIP : "demande ou reçoit"
  USER ||--o{ BLOCK : "pose"
  USER ||--o{ MEMBER : "devient"
  SPACE ||--o{ MEMBER : "compte"
  SPACE ||--o{ ROLE : "définit"
  SPACE ||--o{ INVITE : "émet"
  SPACE |o--o{ CONVERSATION : "contient"
  CONVERSATION ||--o| CHANNEL : "est"
  MEMBER }o--o{ ROLE : "porte"
  ROLE }o--o{ PERMISSION : "accorde"
  MEMBER }o--o{ PERMISSION : "reçoit en propre"
  MEMBER ||--o{ READ_MARKER : "pose"
  CONVERSATION ||--o{ MESSAGE : "contient"
  MESSAGE ||--o{ ATTACHMENT : "référence"
  ATTACHMENT ||--|| FILE : "stocké dans media"
  MESSAGE ||--o{ MODERATION_ALERT : "déclenche"
  SPACE ||--o{ AUDIT_LOG : "trace"
```

## Contract index

| Contract | Status | Owning epic | Canonical path |
|---|---|---|---|
| Enveloppe d'événement, sujets NATS, flux JetStream | écrit | E01 | [contract.yaml](../tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml) |
| Jeton d'accès : revendications, algorithme, clé publique | écrit | E01 | [contract.yaml](../tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml) |
| API HTTP de `identity` | écrit | E01 | [contract.yaml](../tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml) |
| Événements de Profil et RGPD, transport de l'export | écrit | E01 | [contract.yaml](../tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml) |
| Envoi de fichier, URL signée, suppression de fichier | écrit | E01 ; E07 l'étend | [contract.yaml](../tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml) |
| Signaux de présence et de saisie | écrit | E01, E02 | [contract.yaml de E01](../tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml), [contract.yaml de E02](../tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml) |
| Événements WebSocket vers le client | écrit | E02 | [contract.yaml](../tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml) |
| Événements de Message, `seq`, resynchronisation | écrit | E02 ; E06 l'étend | [contract.yaml de E02](../tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml), [contract.yaml de E06](../tickets/epic-messages-enrichis/arch-epic-messages-enrichis/contract.yaml) |
| API HTTP de `core` | écrit | E02 ; E03 à E10 l'étendent | [contract.yaml de E02](../tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml), [contract.yaml de E03](../tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml), [contract.yaml de E04](../tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml), [contract.yaml de E05](../tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/contract.yaml), [contract.yaml de E06](../tickets/epic-messages-enrichis/arch-epic-messages-enrichis/contract.yaml) |
| Espace, Membre, images d'espace, journal d'audit | écrit | E03 ; E04 et E05 l'étendent | [contract.yaml de E03](../tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml), [contract.yaml de E04](../tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml), [contract.yaml de E05](../tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/contract.yaml) |
| Serveurs, salons, catégories, liens d'invitation | écrit | E04 ; E05 l'étend | [contract.yaml](../tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml) |
| Rôles, droits, salons privés, sanctions, alertes, lecture du journal | écrit | E05 ; E09 et E10 l'étendent | [contract.yaml](../tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/contract.yaml) |
| Message enrichi, fils, sondages, aperçu des liens, garde de sortie | écrit | E06 | [contract.yaml](../tickets/epic-messages-enrichis/arch-epic-messages-enrichis/contract.yaml) |
| Porte de modération : états `pending` et `in_review` | écrit (couture vide ; états réservés à E09) | E04 ; E09 y branche le score | [contract.yaml](../tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml) |
| Requête de score du `classifier` | à écrire | E09 | `arch-epic` de E09 (à créer) |
| Webhook entrant | à écrire | E10 | `arch-epic` de E10 (à créer) |

## Capability map

Les décisions qui lient `all` valent pour chaque epic : AD-1, AD-2, AD-3, AD-4, AD-6, AD-7, AD-11, AD-15, AD-17, AD-18. S'y ajoutent trois décisions de l'[arch-epic de E01](../tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md) : flux JetStream par producteur (AD-19), jeton d'accès EdDSA (AD-20), export par Object Store (AD-28). L'avatar lisible par tout utilisateur connecté (AD-27) lie E02 à E10. De l'[arch-epic de E02](../tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md) : changement numéroté et resynchronisation (AD-29), livraison directe après le commit (AD-30), messages d'un compte supprimé anonymisés (AD-34) et envoi idempotent (AD-36) lient E02 à E10 selon leurs `Binds`. De l'[arch-epic de E03](../tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md) : Espace et Membre génériques (AD-37), accès par l'appartenance (AD-38), verrou d'espace (AD-39), retrait par l'état `removed` (AD-41) et journal d'audit (AD-42) lient E03 à E09 selon leurs `Binds`. De l'[arch-epic de E04](../tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md) : propriétaire du serveur (AD-46), salons et catégories (AD-47), liens d'invitation (AD-48), porte de modération vide (AD-49), signaux dans un serveur (AD-50) et taille d'un serveur (AD-51) lient E04 à E10 selon leurs `Binds`. De l'[arch-epic de E05](../tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md) : droits élémentaires et droits effectifs (AD-58), salons privés (AD-60), sanctions (AD-61), alertes de modération (AD-63) et journal d'audit lisible (AD-64) lient E03 à E10 selon leurs `Binds`. De l'[arch-epic de E06](../tickets/epic-messages-enrichis/arch-epic-messages-enrichis/arch-epic-messages-enrichis.md) : état enrichi porté par le message (AD-67), mentions et droit `mention_everyone` (AD-72), fils en conversations filles (AD-73), plafonds de `egress-guard` (AD-75) et rendu Markdown par liste blanche (AD-77) lient E06 à E10 selon leurs `Binds`. La colonne « Décisions propres » liste les autres, d'après leurs `Binds`.

| Epic | Services | Décisions propres |
|---|---|---|
| E01 Comptes et profils | `identity`, `gateway`, `media`, `web` | AD-10 |
| E02 Amis et MP | `core`, `gateway` | AD-5, AD-12, AD-16 |
| E03 Groupes privés | `core`, `media` | AD-5, AD-10, AD-12, AD-14 |
| E04 Serveurs et salons | `core`, `gateway`, `media` | AD-5, AD-8, AD-10, AD-12 |
| E05 Droits et modération manuelle | `core` | AD-5, AD-8, AD-12, AD-14 |
| E06 Messages enrichis | `core`, `media` | AD-5, AD-9, AD-12 |
| E07 Pièces jointes | `media`, `core` | AD-9, AD-10, AD-12 |
| E08 Notifications et recherche | `core`, `gateway` | AD-5, AD-9, AD-12, AD-13 |
| E09 Modération automatique | `classifier`, `core` | AD-8, AD-12, AD-14 |
| E10 Webhooks entrants | `core` | AD-8, AD-12, AD-16 |

## Explicitly deferred decisions

| Décision | Propriétaire | Déclencheur |
|---|---|---|
| Schémas de tables, routes et charges utiles | chaque epic | `arch-epic` de l'epic |
| Service d'e-mail du serveur : Brevo ou Mailjet, offres gratuites sans carte d'après la [veille](../../veille/proxy-crates-email.md) ; Resend non confirmé | E01 | Premier envoi d'e-mail hors du PC local |
| Livraison par conversation plutôt que par destinataire | E04 | Le test de charge de E04 manque OKR-1 Bon à 500 connectés, en 10 serveurs de 50 membres (AD-51 de l'`arch-epic` de E04) |
| Diffusion vers un serveur de plus de 50 membres, et présence d'un utilisateur dans beaucoup de serveurs | E08 | Le test de charge de E08, ou un p95 de production au-dessus de 300 ms |
| Service qui envoie les Web Push | E08 | `arch-epic` de E08 |
| Bornes en configuration : file du `classifier` (E09). Les plafonds de la garde de sortie sont tranchés par AD-75 de l'[arch-epic de E06](../tickets/epic-messages-enrichis/arch-epic-messages-enrichis/arch-epic-messages-enrichis.md) | E09 | `arch-epic` de E09 |
| Moteur d'inférence et modèle du classifieur | E09 | Banc d'essai de E09, puis ADR |
| Seuils de décision de `core` : alerte et masquage | E09 | Premiers résultats sur le jeu de test maison |
| Réutilisation de messages de production pour l'entraînement | porteur du produit, E09 | Avant tout entraînement sur ces messages |
| Questions produit du PRD : OQ-1, OQ-2, OQ-3, OQ-7, OQ-8, OQ-9 | porteur du produit | Échéances fixées dans le [PRD](../prd-messagerie/prd-messagerie.md#deferred-decisions-and-risks) |
| Fournisseur cloud et stockage objet (OQ-6) | Winston et porteur du produit | Décision d'héberger hors du serveur du porteur du produit |
| Caractéristiques du serveur, limites par conteneur, sauvegardes | porteur du produit | Premier déploiement sur le serveur |
| Pile de métriques (Prometheus, OpenTelemetry) | Winston, par ADR | Un test de charge exige une mesure que journaux et échantillons de latence ne donnent pas (AD-35 de l'`arch-epic` de E02) |

## Open questions

- TypeScript 7 avec Lit 3 et Vite 8 : E01 vérifie la compatibilité au démarrage du client, avec repli sur TypeScript 5.x ([arch-epic de E01](../tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md#open-questions)).
- AGENTS.md annonce un hébergement cloud. Winston le met à jour quand OQ-6 est tranché.
