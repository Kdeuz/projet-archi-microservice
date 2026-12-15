# projet-archi-microservice

Application de messagerie du genre de Discord. Backend en Rust, frontend en Lit, base PostgreSQL, hébergement cloud.

Dépôt : [github.com/Kdeuz/projet-archi-microservice](https://github.com/Kdeuz/projet-archi-microservice).

- Contexte et règles : [`AGENTS.md`](AGENTS.md)
- Documentation : [`docs/README.md`](docs/README.md)

## Démarrage

Prérequis : Docker avec Compose v2, `openssl`.

```
scripts/init-env.sh
docker compose -f compose.yaml -f compose.dev.yaml up --build -d --wait
```

`scripts/init-env.sh` crée `.env` depuis `.env.example` : il génère les clés Ed25519 d'`identity` et de `core` et un mot de passe PostgreSQL. Il refuse d'écraser un `.env` existant.

- Client web : `http://localhost:8080` (`WEB_PORT`).
- E-mails : Mailpit, `http://127.0.0.1:8025`. Le lien d'activation d'un nouveau compte y arrive.
- Premier parcours : créer un compte, ouvrir le lien reçu dans Mailpit, se connecter.
- Arrêt : `docker compose down`. `docker compose down -v` efface aussi les données.

Tests du backend : `docker compose -f compose.test.yaml up -d --wait`, puis `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test --workspace`. Tests du client : `cd web && npm ci && npm test`.

## Conception

- Spécification : [`prd-messagerie.md`](docs/initiative-messagerie/prd-messagerie/prd-messagerie.md). Elle sépare ce qui est livré de ce qui vient plus tard.
- Architecture : [`arch-spine-messagerie.md`](docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md), avec ses diagrammes.
- Décisions : [`docs/adr/`](docs/adr/).
- Epics, conception technique par epic et user stories : [`docs/initiative-messagerie/tickets/`](docs/initiative-messagerie/tickets/). Plan d'implémentation : [`tickets.toml`](docs/initiative-messagerie/tickets/tickets.toml).
- Rapports de charge : [`docs/charge/`](docs/charge/).

## Test de charge

`load/run.sh` monte la pile `compose` avec `compose.load.yaml`, joue `load/messagerie.js` (k6, 50 utilisateurs connectés qui s'écrivent en messages directs) et écrit le rapport `docs/charge/<date>-<commit court>.md` : p95, écart à 300 ms, connexions max lues dans le journal de `gateway`. Le script sort avec le code de k6 : non nul si p95 dépasse le seuil.

```
load/run.sh                  # seuil p95 : 1000 ms
P95_MAX_MS=300 load/run.sh   # seuil p95 choisi
```

Prérequis : Docker Compose, `jq`, un `.env` copié de `.env.example`.

## Client web

`docker compose up --build` construit le client Lit (`web/`) et Caddy le sert sur `http://localhost:8080` (`WEB_PORT`). Les e-mails d'activation arrivent dans Mailpit, `http://127.0.0.1:8025` avec `compose.dev.yaml`. Développement du client seul : `cd web && npm ci && npm run dev`.
