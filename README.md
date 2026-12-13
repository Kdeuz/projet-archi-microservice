# projet-archi-microservice

Application de messagerie du genre de Discord. Backend en Rust, frontend en Lit, base PostgreSQL, hébergement cloud.

Dépôt : [github.com/Kdeuz/projet-archi-microservice](https://github.com/Kdeuz/projet-archi-microservice).

- Contexte et règles : [`AGENTS.md`](AGENTS.md)
- Documentation : [`docs/README.md`](docs/README.md)

## Test de charge

`load/run.sh` monte la pile `compose` avec `compose.load.yaml`, joue `load/messagerie.js` (k6, 50 utilisateurs connectés qui s'écrivent en messages directs) et écrit le rapport `docs/charge/<date>-<commit court>.md` : p95, écart à 300 ms, connexions max lues dans le journal de `gateway`. Le script sort avec le code de k6 : non nul si p95 dépasse le seuil.

```
load/run.sh                  # seuil p95 : 1000 ms
P95_MAX_MS=300 load/run.sh   # seuil p95 choisi
```

Prérequis : Docker Compose, `jq`, un `.env` copié de `.env.example`.

## Client web

`docker compose up --build` construit le client Lit (`web/`) et Caddy le sert sur `http://localhost:8080` (`WEB_PORT`). Les e-mails d'activation arrivent dans Mailpit, `http://127.0.0.1:8025` avec `compose.dev.yaml`. Développement du client seul : `cd web && npm ci && npm run dev`.
