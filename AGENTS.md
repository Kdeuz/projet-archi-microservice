# Messagerie — contexte des agents

Application de messagerie du genre de Discord, avec quelques fonctions en moins et quelques-unes en plus. Le brief BMAD fixe le périmètre exact (voir « Flux BMAD »).

## Pile

- Backend : Rust.
- Frontend : Lit (Web Components).
- Base de données : PostgreSQL.
- Hébergement : cloud. Le fournisseur se tranche par un ADR.
- Dépôt : un seul dépôt GitHub (monorepo), `github.com/Kdeuz/projet-archi-microservice`.

Ni version, ni crate, ni paquet npm, ni fournisseur n'est encore choisi. Chaque choix passe par une veille sourcée, puis par un ADR. Aucune version ne s'écrit de mémoire.

Cadre : projet ING3, cours de microservices (le dépôt s'appelle `projet-archi-microservice`). Le découpage en services se décide dans l'arch-spine et ses ADR, pas avant.

## Arborescence

- `docs/` : toute la documentation. Le contrat est dans `docs/README.md` : quel document, où, quel gabarit, qui l'écrit.
- `_bmad/` : configuration BMAD. On surcharge uniquement dans `_bmad/custom/`, jamais dans un fichier que l'installeur réécrit.
- `.claude/` : agents, hooks, skills et réglages Claude Code (voir `CLAUDE.md`).
- Code : son arborescence se fixe dans l'arch-spine.

## Règles

- Langue : français pour la documentation et les échanges.
- Style des textes (documentation, terminal) : caveman. Ne se compressent jamais : le code, les commandes, les chemins, les identifiants (`AD-n`, `REQ`, `OKR-N`…), les exigences EARS, les erreurs citées.
- La documentation décrit l'état présent. Un fait vit à un seul endroit ; ailleurs, on met un lien. Git garde l'historique.
- Une décision d'architecture s'écrit en ADR. Une proposition encore ouverte s'écrit en RFC. Pas de changement d'architecture sans l'un des deux.
- Une version, une option ou une API de logiciel s'affirme avec sa source : la pile est plus récente que la connaissance du modèle.
- Aucun secret dans le dépôt. `.env` est ignoré par git.

## Graphe

Le graphe de connaissance du dépôt vit dans `graphify-out/`, en local, ignoré par git. Il contient le code (par AST) et la documentation (par LLM). Toute recherche commence par lui, dans le fil principal comme dans un sous-agent.

1. D'abord `graphify query "<question>"`. Ensuite `graphify explain "<nœud>"` pour un symbole ou un concept, `graphify path "<A>" "<B>"` pour un lien, `graphify affected "<nœud>"` pour ce qu'un changement touche.
2. Puis `Read` ou `grep -R`, aux lignes que le graphe a situées. Si le graphe est muet ou absent, on passe directement à `grep -R`.
3. Après une écriture de code : `graphify update .` (AST seul, sans LLM). Après une suppression ou un déplacement : `graphify update . --force`.
4. Fin de chaque session `bmad-build`, ou après une écriture de documentation : `GRAPHIFY_CLAUDE_CLI_MODEL=sonnet graphify extract . --backend claude-cli --token-budget 20000`. L'extraction est incrémentale. Sans `graphify-out/`, la même commande construit le graphe.
5. `.graphifyignore` écarte l'outillage tiers : `.claude/skills/`, `_bmad/`, `skills-lock.json`.

## Flux BMAD

BMAD v7 (`npx bmad-method`), modules `core-tools` et `method`. Une étape par session neuve : elles se passent la main par des fichiers, jamais par le contexte.

1. Brief : Mary (`bmad-agent-analyst`), gabarit `brief`.
2. Spécification : John (`bmad-agent-pm`), gabarit `prd`.
3. Architecture : Winston (`bmad-agent-architect`), gabarit `arch-spine`, plus les ADR et les RFC.
4. Découpage : Sofia (`bmad-agent-po`) écrit l'initiative, les epics, les user stories et `tickets.toml` (le plan d'implémentation).
5. Construction : `bmad-build`, une story par session. Elle se termine par la mise à jour du graphe.
6. Fin d'epic : `bmad-retrospective`.

`bmad` (« bmad help ») conseille la prochaine étape. `bmad-customize` modifie un skill via `_bmad/custom/`.
