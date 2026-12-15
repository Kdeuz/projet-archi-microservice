# Messagerie — projet-archi-microservice

Application de messagerie communautaire du genre de Discord : messages privés, groupes privés, serveurs à salons, rôles, modération. Backend Rust en microservices, client web Lit, base PostgreSQL, bus NATS.

Projet ING3 du cours Architecture microservices et du cours Cloud Front. Dépôt : [github.com/Kdeuz/projet-archi-microservice](https://github.com/Kdeuz/projet-archi-microservice).

**Sommaire**

1. [Le projet](#1-le-projet)
2. [Architecture](#2-architecture)
3. [Prérequis](#3-prérequis)
4. [Démarrage rapide](#4-démarrage-rapide)
5. [Le fichier `.env`](#5-le-fichier-env)
6. [Façons de lancer](#6-façons-de-lancer)
7. [Compiler](#7-compiler)
8. [Tester](#8-tester)
9. [Surveiller, arrêter, remettre à zéro](#9-surveiller-arrêter-remettre-à-zéro)
10. [Dépannage](#10-dépannage)
11. [Arborescence](#11-arborescence)
12. [État du projet](#12-état-du-projet)
13. [Reprendre le projet](#13-reprendre-le-projet)

---

## 1. Le projet

**Pour qui.** Des amis et des communautés qui veulent discuter en temps réel, en privé ou dans un serveur public modéré.

**Ce que fait l'application aujourd'hui.**

- Créer un compte, l'activer par e-mail, se connecter, changer son mot de passe, son e-mail, son pseudo, son avatar.
- Choisir sa présence (en ligne, absent, ne pas déranger, hors ligne), voir celle de ses amis.
- Ajouter des amis, bloquer un utilisateur.
- Discuter en message privé (MP) en temps réel, avec « vu » et « en train d'écrire ».
- Créer des groupes privés, gérer leurs membres, leur nom, leur photo, leur fond.
- Créer des serveurs, avec salons, catégories et liens d'invitation.
- Rôles et droits, salons privés, muet, exclusion, bannissement, signalement, journal d'audit (backend).
- Réactions, épingles, réponses citées, mentions, fils (backend).
- Exporter ses données et supprimer son compte (RGPD).

**Objectifs chiffrés** (OKR, détail dans l'[initiative](docs/initiative-messagerie/initiative-messagerie.md#okrs)) : livraison d'un message en moins de 300 ms au p95, avec 500 utilisateurs connectés en même temps.

Le périmètre complet, codé ou seulement conçu, est dans le [PRD](docs/initiative-messagerie/prd-messagerie/prd-messagerie.md). La section [État du projet](#12-état-du-projet) dit ce qui est fait et ce qui reste.

---

## 2. Architecture

Quatre services backend en Rust (`identity`, `core`, `media`, `gateway`) derrière `web`, découpés par propriété des données ([ADR-0001](docs/adr/ADR-0001-decoupage-en-services.md)). Un cinquième, `classifier`, est prévu pour la modération automatique (E09). Chaque service a sa propre base. Aucun service n'appelle un autre en HTTP : ils échangent par NATS ([ADR-0002](docs/adr/ADR-0002-bus-nats-et-outbox.md)).

| Service | Rôle | Base |
|---|---|---|
| `web` | Caddy. Sert le client Lit et route `/api/*` et `/ws`. Seul point d'entrée. | aucune |
| `identity` | Comptes, connexion, jetons JWT, e-mails, présence choisie, export et suppression RGPD. | `identity` |
| `core` | Cœur métier : amis, MP, groupes, serveurs, salons, messages, rôles, modération, audit. Seul service qui décide d'un droit. | `core` |
| `gateway` | Connexions WebSocket, présence effective, livraison en temps réel. | aucune |
| `media` | Stockage des fichiers (avatars, images, exports). | `media` |
| `postgres` | PostgreSQL 18, une base par service. | — |
| `nats` | NATS JetStream : événements, livraisons. | — |
| `mailpit` | Faux serveur SMTP local, qui capture les e-mails. | — |

```mermaid
flowchart LR
  NAV[Navigateur] -->|HTTP, WebSocket| WEB[web : Caddy + client Lit]
  WEB -->|/api/identity| ID[identity]
  WEB -->|/api/core| CO[core]
  WEB -->|/api/media| ME[media]
  WEB -->|/ws| GW[gateway]
  ID --> BUS[(nats)]
  CO --> BUS
  ME --> BUS
  GW <--> BUS
  ID --> PG[(postgres)]
  CO --> PG
  ME --> PG
  ID -->|SMTP| MP[mailpit]
```

Architecture détaillée et décisions transverses `AD-1` à `AD-18` : [arch-spine](docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md). Les décisions propres à un epic (`AD-19` et suivantes) sont dans son `arch-epic`. Décisions argumentées : [`docs/adr/`](docs/adr/).

---

## 3. Prérequis

| Outil | Version | Sert à | Obligatoire ? |
|---|---|---|---|
| [Docker Engine](https://docs.docker.com/engine/install/) avec [Docker Compose](https://docs.docker.com/compose/install/) v2 | Compose v2 (commande `docker compose`) | Lancer toute la pile | **Oui** |
| `openssl` et `base64` | toute version récente | Générer les clés du `.env` | **Oui** |
| `git` | toute version | Récupérer le dépôt | **Oui** |
| [Rust](https://rustup.rs/) (`rustup`, `cargo`) | 1.100 (édition 2024) | Compiler et tester le backend hors Docker | Pour développer le backend |
| [Node.js](https://nodejs.org/) et `npm` | Node ≥ 24 | Développer et tester le client hors Docker | Pour développer le front |
| `jq` | toute version | Test de charge (`load/run.sh`) | Pour le test de charge |

Docker suffit pour lancer et utiliser l'application. Rust et Node ne servent qu'à développer.

Matériel : environ 8 Go de RAM et 15 Go de disque libre. La première compilation Rust prend 5 à 10 minutes.

Sous Windows : utiliser WSL 2 avec Docker Desktop, et lancer toutes les commandes dans le terminal WSL.

---

## 4. Démarrage rapide

Cinq commandes, dans l'ordre, depuis un terminal.

**1. Récupérer le dépôt.**

```bash
git clone https://github.com/Kdeuz/projet-archi-microservice.git
cd projet-archi-microservice
```

**2. Créer le `.env` avec des clés neuves.** Ce bloc copie `.env.example` vers `.env`, puis remplit le mot de passe PostgreSQL et les deux paires de clés Ed25519. Le coller tel quel dans le terminal (détails à la section [5](#5-le-fichier-env)).

```bash
cp .env.example .env
gen() { openssl genpkey -algorithm ed25519 -outform DER -out "$1"; }
pub() { openssl pkey -inform DER -in "$1" -pubout -outform DER | tail -c 32 | base64 -w0; }
d=$(mktemp -d); gen "$d/id.der"; gen "$d/core.der"
sed -i \
  -e "s|^POSTGRES_PASSWORD=.*|POSTGRES_PASSWORD=$(openssl rand -hex 16)|" \
  -e "s|^IDENTITY_JWT_PRIVATE_KEY=.*|IDENTITY_JWT_PRIVATE_KEY=$(base64 -w0 "$d/id.der")|" \
  -e "s|^IDENTITY_JWT_PUBLIC_KEYS=.*|IDENTITY_JWT_PUBLIC_KEYS=dev-1=$(pub "$d/id.der")|" \
  -e "s|^CORE_MEDIA_TICKET_PRIVATE_KEY=.*|CORE_MEDIA_TICKET_PRIVATE_KEY=$(base64 -w0 "$d/core.der")|" \
  -e "s|^CORE_MEDIA_TICKET_PUBLIC_KEYS=.*|CORE_MEDIA_TICKET_PUBLIC_KEYS=core-1=$(pub "$d/core.der")|" \
  .env
rm -rf "$d"
```

Sur macOS, `base64 -w0` n'existe pas : remplacer `base64 -w0` par `base64` et `sed -i` par `sed -i ''`.

**3. Construire et lancer toute la pile.** La première fois, la compilation prend 5 à 10 minutes.

```bash
docker compose -f compose.yaml -f compose.dev.yaml up --build -d --wait
```

**4. Vérifier que tout tourne.** Chaque service doit être `Up`, et `healthy` quand il a un test de santé (`web` n'en a pas).

```bash
docker compose ps
```

**5. Ouvrir l'application.**

| Adresse | Contenu |
|---|---|
| <http://localhost:8080> | L'application |
| <http://127.0.0.1:8025> | Mailpit : les e-mails envoyés par l'application |

**Premier compte.** Créer un compte sur <http://localhost:8080>. L'e-mail d'activation n'arrive pas dans une vraie boîte : il arrive dans Mailpit. Ouvrir <http://127.0.0.1:8025>, cliquer sur le lien d'activation, puis se connecter. Pour essayer les MP, créer un deuxième compte dans une fenêtre de navigation privée.

---

## 5. Le fichier `.env`

`docker compose` lit `.env` à la racine du dépôt. Ce fichier est ignoré par git : il contient des secrets. Le modèle est [`.env.example`](.env.example), sans aucune valeur réelle.

| Variable | Rôle | Valeur en local |
|---|---|---|
| `WEB_PORT` | Port de l'application sur la machine | `8080` |
| `PUBLIC_BASE_URL` | Adresse publique, utilisée dans les liens des e-mails et pour vérifier l'origine des WebSocket | `http://localhost:8080` |
| `POSTGRES_USER`, `POSTGRES_PASSWORD` | Compte PostgreSQL | mot de passe aléatoire |
| `IDENTITY_JWT_KID` | Identifiant de la clé qui signe les jetons d'accès | `dev-1` |
| `IDENTITY_JWT_PRIVATE_KEY` | Clé privée Ed25519 d'`identity`, DER en base64 | générée |
| `IDENTITY_JWT_PUBLIC_KEYS` | Clés publiques acceptées, au format `kid=clé` | `dev-1=…` |
| `CORE_MEDIA_TICKET_KID` | Identifiant de la clé de `core` pour les billets d'envoi d'image | `core-1` |
| `CORE_MEDIA_TICKET_PRIVATE_KEY` | Clé privée Ed25519 de `core` | générée |
| `CORE_MEDIA_TICKET_PUBLIC_KEYS` | Clé publique correspondante, lue par `media` | `core-1=…` |
| `COOKIE_SECURE` | Cookie de session réservé au HTTPS | **`false` en local**, `true` en production |
| `SMTP_*` | Serveur d'e-mail | Mailpit, sans TLS ni compte |
| `RUST_LOG` | Niveau de journal des services | `info` (ou `debug`) |

À retenir :

- Les deux clés `*_KID` doivent correspondre au préfixe des clés publiques : `dev-1=` et `core-1=`.
- `COOKIE_SECURE=true` en HTTP local empêche toute connexion : le navigateur refuse le cookie.
- Changer les clés déconnecte tout le monde. Les comptes et les messages restent.
- D'autres variables (limites, durées) ont une valeur par défaut. La liste est en fin de `.env.example`.

---

## 6. Façons de lancer

Trois façons, selon ce qu'on veut faire.

### A. Toute la pile dans Docker (pour utiliser ou montrer l'application)

C'est la [section 4](#4-démarrage-rapide). Après un changement de code, relancer la même commande : `--build` reconstruit seulement les images touchées.

```bash
docker compose -f compose.yaml -f compose.dev.yaml up --build -d --wait
```

`compose.dev.yaml` ajoute à `compose.yaml` l'accès depuis la machine à `postgres` (5432), `nats` (4222, 8222) et `mailpit` (1025, 8025), sur `127.0.0.1` seulement. Sans lui, Mailpit n'est pas joignable.

### B. Un service Rust sur la machine, le reste dans Docker (pour développer le backend)

Exemple avec `core`. Même principe pour `identity`, `media` et `gateway` : chaque service lit sa configuration dans les variables d'environnement listées pour lui dans `compose.yaml`.

**1. Lancer l'infrastructure et les autres services, sans `core`.** Si la pile complète tourne déjà, arrêter d'abord son `core`, sinon deux `core` se partagent la même base et les mêmes événements :

```bash
docker compose -f compose.yaml -f compose.dev.yaml stop core
```

```bash
docker compose -f compose.yaml -f compose.dev.yaml up -d --wait postgres nats mailpit identity media gateway
```

**2. Lancer `core` sur la machine.** Le port 8080 est pris par `web` : `core` écoute sur 8081. Le bloc lit les clés dans `.env`, puis remplace les noms Docker (`postgres`, `nats`) par `127.0.0.1`.

```bash
set -a; source <(grep -E '^(POSTGRES_USER|POSTGRES_PASSWORD|IDENTITY_JWT_PUBLIC_KEYS|CORE_MEDIA_TICKET_PRIVATE_KEY)=' .env); set +a
DATABASE_URL="postgres://$POSTGRES_USER:$POSTGRES_PASSWORD@127.0.0.1:5432/core" \
NATS_URL=nats://127.0.0.1:4222 \
BIND_ADDR=0.0.0.0:8081 \
cargo run -p core
```

Le service est prêt quand le journal affiche `core à l'écoute addr=0.0.0.0:8081`. Il applique ses migrations au démarrage.

**3. Dans un autre terminal, lancer `web` en le faisant pointer vers ce `core`.**

```bash
CORE_UPSTREAM=host.docker.internal:8081 docker compose -f compose.yaml -f compose.dev.yaml up -d web
```

Les variables de renvoi sont `IDENTITY_UPSTREAM`, `CORE_UPSTREAM`, `MEDIA_UPSTREAM` et `GATEWAY_UPSTREAM`.

**Ne pas sourcer tout le `.env`** (`source .env`) : la ligne `SMTP_FROM=Messagerie <no-reply@…>` casse le shell. Le `grep` ci-dessus ne prend que les lignes utiles.

### C. Le client web seul, avec rechargement à chaud (pour développer le front)

Le client tourne sous Vite sur la machine et parle au backend de la pile Docker.

**1. Lancer la pile complète** (façon A). Vite renvoie `/api` vers `http://localhost:8080`.

**2. Lancer Vite.**

```bash
cd web
npm ci
npm run dev
```

Ouvrir l'adresse affichée par Vite, en général <http://localhost:5173>. Chaque modification de `web/src/` s'affiche sans recharger la page.

**Limite : pas de temps réel dans ce mode.** Vite ne relaie que `/api`, pas le WebSocket `/ws`, et `gateway` n'accepte que l'origine `PUBLIC_BASE_URL` (`http://localhost:8080`). Les écrans, les formulaires et les appels HTTP marchent ; les messages et la présence n'arrivent qu'en rechargeant. Pour tester le temps réel, reconstruire l'image `web` (`docker compose up --build -d web`) et ouvrir <http://localhost:8080>.

---

## 7. Compiler

| Quoi | Commande | Résultat |
|---|---|---|
| Tout le backend, en debug | `cargo build --workspace` | `target/debug/` |
| Un service, en release | `cargo build --release -p core` | `target/release/core` |
| Vérifier le backend sans compiler | `cargo check --workspace` | erreurs seulement |
| Lint du backend | `cargo clippy --workspace --all-targets` | avertissements |
| Format du backend | `cargo fmt --all` | code reformaté |
| Le client, vérification des types | `cd web && npm run typecheck` | erreurs seulement |
| Le client, build de production | `cd web && npm run build` | `web/dist/` |
| Toutes les images Docker | `docker compose build` | images `messagerie-*` |
| Une seule image | `docker compose build core` | image `messagerie-core` |

Les Dockerfile compilent dans l'image : Rust n'est pas requis sur la machine pour construire les images. `cargo build --locked` y garantit les versions de `Cargo.lock`.

Le dossier `target/` grossit vite (plus de 10 Go). `cargo clean` le vide.

---

## 8. Tester

### Tests du backend (unitaires et d'intégration)

Les tests d'intégration ont besoin d'un PostgreSQL et d'un NATS jetables. `compose.test.yaml` les lance en mémoire, sur d'autres ports (5433 et 4223) : ils ne gênent pas la pile de développement. Chaque test crée sa propre base.

**1. Lancer les bases de test.**

```bash
docker compose -f compose.test.yaml up -d --wait
```

**2. Lancer tous les tests.** La première fois, la compilation prend plusieurs minutes. Les tests trouvent NATS sur `127.0.0.1:4223` par défaut.

```bash
DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test --workspace
```

Un seul service ou un seul fichier de test :

```bash
DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test -p core --test threads
```

**3. Arrêter les bases de test.** Leurs données disparaissent.

```bash
docker compose -f compose.test.yaml down
```

Le test `event_is_applied_once_after_a_database_outage_over_a_minute` d'`identity` dure environ deux minutes : il simule une panne de base. C'est normal.

Si `NATS_URL` est exporté dans le shell, les tests l'utilisent à la place de `4223`. Faire `unset NATS_URL` avant.

### Tests du client

```bash
cd web && npm ci && npm test
```

Ces tests couvrent la logique de `web/src/lib/` (API, routeur, temps réel, validation). Les composants sont vérifiés à la main : aucun outil de test du DOM n'est encore choisi.

### Test de charge

`load/run.sh` monte la pile avec `compose.load.yaml`, joue `load/messagerie.js` avec k6, puis écrit un rapport dans `docs/charge/<date>-<commit court>.md`. Le scénario : MP (50 connectés), groupes (50), un serveur de 50, puis 10 serveurs de 50 (500 connectés). Le script sort en erreur si le p95 dépasse le seuil.

```bash
load/run.sh
```

```bash
P95_MAX_MS=300 load/run.sh
```

Il faut `jq`. k6 tourne dans Docker, rien à installer. Les rapports existants sont dans [`docs/charge/`](docs/charge/).

---

## 9. Surveiller, arrêter, remettre à zéro

| Besoin | Commande |
|---|---|
| État des conteneurs | `docker compose ps` |
| Journaux de tous les services, en continu | `docker compose logs -f` |
| Journaux d'un service | `docker compose logs -f core` |
| Redémarrer un service | `docker compose restart core` |
| Ouvrir `psql` sur une base | `docker compose exec postgres psql -U messagerie -d core` |
| Santé de NATS | <http://127.0.0.1:8222/healthz> (avec `compose.dev.yaml`) |
| Arrêter la pile, garder les données | `docker compose -f compose.yaml -f compose.dev.yaml down` |
| Arrêter et **effacer** les données (comptes, messages, fichiers) | `docker compose -f compose.yaml -f compose.dev.yaml down -v` |

Les données vivent dans trois volumes Docker : `postgres-data`, `nats-data` et `media-files`. Les e-mails de Mailpit ne sont pas gardés à l'arrêt.

Chaque service Rust expose `/health`, utilisé par le test de santé de Docker.

---

## 10. Dépannage

| Symptôme | Cause | Remède |
|---|---|---|
| `required variable POSTGRES_PASSWORD is missing` ou `copier .env.example vers .env` | Pas de `.env` | [Étape 2](#4-démarrage-rapide) |
| `générer une clé, voir .env.example` | Une clé est vide dans `.env` | Relancer le bloc de l'étape 2 |
| Connexion impossible, sans message d'erreur clair | `COOKIE_SECURE=true` en HTTP | Mettre `COOKIE_SECURE=false`, puis `up -d` |
| Aucun e-mail d'activation | Mailpit sans `compose.dev.yaml` | Relancer avec `-f compose.dev.yaml`, ouvrir <http://127.0.0.1:8025> |
| `identity`, `core` ou `media` redémarre en boucle, journal `database "core" does not exist` | Volume `postgres-data` créé avant l'ajout de cette base : `postgres/init/` ne tourne que sur un volume vide | `docker compose exec postgres createdb -U messagerie core` (ou `media`), ou `down -v` |
| `port is already allocated` sur 8080 ou 5432 | Port pris par un autre programme | Changer `WEB_PORT` dans `.env`, ou arrêter l'autre programme |
| `Found orphan containers` | Conteneur d'une autre branche (ex. `classifier`) | Ajouter `--remove-orphans` à `up` |
| Tests : `connection refused` sur 5433 ou 4223 | Bases de test arrêtées | `docker compose -f compose.test.yaml up -d --wait` |
| `npm ci` avertit `EBADENGINE` | Node trop ancien | Installer Node 24 |
| Disque plein | `target/` et images Docker | `cargo clean`, puis `docker image prune` |

---

## 11. Arborescence

| Chemin | Contenu |
|---|---|
| `services/identity/`, `core/`, `media/`, `gateway/` | Un service Rust chacun : `src/`, `migrations/` (SQL), `tests/`, `Dockerfile` |
| `crates/common/` | Code partagé entre services : outbox, consommateur NATS, authentification, billets signés, erreurs, journaux |
| `web/` | Client Lit (`src/components/`, `src/lib/`, `src/styles/`), `Caddyfile`, `Dockerfile` |
| `postgres/init/` | Création des bases `media` et `core` au premier démarrage |
| `load/` | Test de charge k6 |
| `compose.yaml` | Pile complète, valable en local et sur un serveur |
| `compose.dev.yaml` | Surcharge locale : ports de l'infrastructure ouverts sur `127.0.0.1` |
| `compose.test.yaml` | PostgreSQL et NATS jetables pour les tests |
| `compose.load.yaml` | Surcharge du test de charge |
| `docs/` | Toute la documentation de conception, voir [`docs/README.md`](docs/README.md) |
| `_bmad/`, `.claude/`, `AGENTS.md`, `CLAUDE.md` | Outillage du flux de travail assisté (BMAD, agents) |

---

## 12. État du projet

État au 15 décembre 2026, branche `main`.

### Méthode

Chaque étape produit un document, qui sert d'entrée à la suivante : brief, puis [PRD](docs/initiative-messagerie/prd-messagerie/prd-messagerie.md), puis [arch-spine](docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md) et [ADR](docs/adr/), puis un `arch-epic` par epic (conception technique et `contract.yaml`), puis les user stories et leur plan (`tickets.toml`), puis le code, une story par commit `feat(...)`.

Le produit est découpé en 10 epics. L'ordre de construction est dans [`tickets.toml`](docs/initiative-messagerie/tickets/tickets.toml).

### Avancement par epic

| Epic | Contenu | Conception | Backend | Frontend |
|---|---|---|---|---|
| E01 [Comptes et profils](docs/initiative-messagerie/tickets/epic-comptes-et-profils/epic-comptes-et-profils.md) | Inscription, connexion, profil, présence, export, suppression | ✅ | ✅ | ✅ |
| E02 [Amis et MP](docs/initiative-messagerie/tickets/epic-amis-et-mp/epic-amis-et-mp.md) | Amis, blocage, MP en temps réel, « vu », « en train d'écrire » | ✅ | ✅ | ✅ |
| E03 [Groupes privés](docs/initiative-messagerie/tickets/epic-groupes-prives/epic-groupes-prives.md) | Groupes, membres, personnalisation, retrait de message | ✅ | ✅ | ✅ |
| E04 [Serveurs et salons](docs/initiative-messagerie/tickets/epic-serveurs-et-salons/epic-serveurs-et-salons.md) | Serveurs, salons, catégories, invitations, propriétaire | ✅ | ✅ | 🟡 story 4.7 faite, 4.8 à faire |
| E05 [Droits et modération manuelle](docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/epic-droits-et-moderation-manuelle.md) | Rôles, droits, salons privés, sanctions, signalement, audit | ✅ | ✅ | ❌ stories 5.7, 5.8 |
| E06 [Messages enrichis](docs/initiative-messagerie/tickets/epic-messages-enrichis/epic-messages-enrichis.md) | Réactions, épingles, réponses, mentions, fils, sondages, aperçus | ✅ | 🟡 6.1 à 6.3 faites, 6.4 à 6.7 à faire | ❌ stories 6.8 à 6.10 |
| E07 [Pièces jointes](docs/initiative-messagerie/tickets/epic-pieces-jointes/epic-pieces-jointes.md) | Photos, documents, GIF | 🟡 epic seul | ❌ | ❌ |
| E08 [Notifications et recherche](docs/initiative-messagerie/tickets/epic-notifications-et-recherche/epic-notifications-et-recherche.md) | Notifications, non-lus, sourdine, recherche | 🟡 epic seul | ❌ | ❌ |
| E09 [Modération automatique](docs/initiative-messagerie/tickets/epic-moderation-automatique/epic-moderation-automatique.md) | Classifieur de messages offensifs | 🟡 sur une branche | 🟡 sur une branche | ❌ |
| E10 [Webhooks entrants](docs/initiative-messagerie/tickets/epic-webhooks-entrants/epic-webhooks-entrants.md) | Service externe qui poste dans un salon | 🟡 epic seul | ❌ | ❌ |

✅ fait · 🟡 partiel · ❌ à faire. « Epic seul » : l'epic décrit le besoin et les exigences, mais l'`arch-epic` et les stories restent à écrire.

Le détail de chaque story est dans le dossier `tickets/` de son epic : la story, son plan (`-plan.md`) et son commit `feat(...) (story N.M)` dans `git log`.

### Ce qui marche aujourd'hui

- Les quatre services backend tournent, avec leurs migrations et leurs tests d'intégration. Tous les tests passent sur `main`.
- Le client couvre E01 à E03 et le début de E04 : un utilisateur peut s'inscrire, ajouter des amis, discuter en MP, en groupe et dans les salons d'un serveur, en temps réel.
- Les droits, sanctions, réactions, épingles, mentions et fils existent côté backend, sans écran.
- Test de charge du 14 décembre ([rapport](docs/charge/2026-12-14-9ef379d.md)) : p95 de livraison de 36 ms en MP, 51 ms en groupe, 143 ms dans un serveur de 50. À 500 connectés (10 serveurs de 50), le p95 monte à 953 ms : l'objectif « Passable » (1 s) tient, l'objectif « Bon » (300 ms) non.

### Travail en cours, sur des branches de `origin` non fusionnées

| Branche | Contenu |
|---|---|
| `docs/arch-epic-moderation-automatique` | Conception technique de E09 et découpage en stories |
| `feat/classifier-4cdf0f` | Service `classifier` : score de modération d'un message |
| `feat/jeux-maison-9d0e8b` | Outillage des jeux de test maison du classifieur |
| `docs/rfc-passage-a-l-echelle` | RFC-0001 : passage à l'échelle, disponibilité, observabilité |

### Ce qui reste à faire, par priorité

1. **Fusionner le travail en cours** : relire et fusionner les quatre branches ci-dessus.
2. **Écrans manquants pour les fonctions déjà codées** : stories 4.8, 5.7, 5.8, puis 6.8 à 6.10. Le backend et son contrat (`contract.yaml` de chaque `arch-epic`) sont prêts.
3. **Exigences du cours Cloud Front encore ouvertes** : le client n'a qu'un thème sombre, sans bascule vers un thème clair ([`tokens.css`](web/src/styles/tokens.css)). Aucun outil de test des composants n'est choisi : il faut une veille, puis un ADR.
4. **Fin de E06** : sondages (6.4), crate `egress-guard` (6.5), aperçus des liens (6.6), compte supprimé, export et test de charge (6.7). Les stories et leurs exigences sont écrites.
5. **Tenue à 500 connectés** : le test de charge a déclenché la décision reportée « livraison par conversation plutôt que par destinataire » (arch-spine, [Explicitly deferred decisions](docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md#explicitly-deferred-decisions)). Elle attend son ADR. La RFC-0001 (branche ci-dessus) traite le passage à l'échelle.
6. **E07 à E10** : écrire l'`arch-epic`, découper en stories, puis construire. L'epic de chacun fixe déjà le besoin et les exigences.
7. **Dette connue** : la liste sourcée est dans [`docs/deferred-work.md`](docs/deferred-work.md) et [`docs/initiative-messagerie/deferred-work.md`](docs/initiative-messagerie/deferred-work.md). Exemples : `Entrée` ne soumet pas certains formulaires ; le client recharge la liste des conversations à chaque message de salon ; risque non vérifié : avec plusieurs répliques de `gateway`, la requête de présence garde la première réponse et pourrait rendre `offline` à tort.
8. **Décisions reportées** : fournisseur cloud (OQ-6), service d'e-mail de production, pile de métriques. Liste et déclencheurs dans l'arch-spine.

---

## 13. Reprendre le projet

**Par où commencer la lecture.**

1. Ce README, pour lancer le projet.
2. Le [PRD](docs/initiative-messagerie/prd-messagerie/prd-messagerie.md) : le produit, les exigences, les OKR, les questions ouvertes.
3. L'[arch-spine](docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md) : les services, les règles `AD-n` que tout le code respecte, les conventions.
4. Les [ADR](docs/adr/) : pourquoi ces choix et pas d'autres.
5. L'`arch-epic` et le `contract.yaml` de l'epic sur lequel on travaille : routes, charges utiles, événements NATS.

**Règles à respecter.**

- Un service ne lit jamais la base d'un autre. Il écoute ses événements NATS (AD-1, AD-6).
- `core` seul décide d'un droit (AD-3).
- Tout nouveau choix d'architecture passe par un ADR, ou une RFC s'il est encore ouvert. Le contrat de la documentation est dans [`docs/README.md`](docs/README.md).
- Commits au format [Conventional Commits](https://www.conventionalcommits.org/fr/), une story par commit `feat(<service>): ... (story N.M)`.
- Aucun secret dans le dépôt : `.env` reste local.

**Construire une story.** Lire la story et son epic, écrire ou relire son plan (`story-…-plan.md`), coder, ajouter les tests, faire passer `cargo test --workspace` et `npm test`, puis cocher les exigences de la story. Le contexte du flux assisté par agents (BMAD) est dans [`AGENTS.md`](AGENTS.md).
