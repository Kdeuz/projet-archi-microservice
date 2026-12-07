@AGENTS.md

# Claude Code

Ce fichier vaut pour Claude Code seul. Le contexte du projet est dans `AGENTS.md`, importé ci-dessus.

## Modèles et agents

| Rôle | Défini dans | Modèle | Effort |
|---|---|---|---|
| Session principale : planifie, orchestre, tranche | `.claude/settings.json` | opus | xhigh |
| `codeur` : implémente un plan `bmad-build` | `.claude/agents/codeur.md` | sonnet | medium |
| `relecteur` : relit un diff ou un document | `.claude/agents/relecteur.md` | haiku | medium |
| `verificateur` : joue tests, lint, build | `.claude/agents/verificateur.md` | haiku | medium |
| `localise` : trouve du code ou un fait, graphe puis grep | `.claude/agents/localise.md` | haiku | medium |
| `veille` : recherche web par SearXNG | `.claude/agents/veille.md` | sonnet | medium |

- La session principale n'écrit pas le code d'une story : `bmad-build` le confie à `codeur` (`_bmad/custom/bmad-build.toml`, `route = "full"`).
- Tests, lint et build lancés depuis la session principale passent par `verificateur`.
- Un skill qui demande « un sous-agent » sans type prend la ligne de sa tâche : implémenter → `codeur`, relire → `relecteur`, tester → `verificateur`, chercher dans le dépôt → `localise`, chercher sur le web → `veille`.
- `.claude/hooks/porte-sous-agent.sh` refuse tout autre type (`general-purpose`, `Explore`, `Plan`, `fork`, aucun type). Seule échappatoire : écrire `GENERALISTE-ASSUME` dans l'invite.

## Hooks (`.claude/settings.json`)

- `graphify hook-guard --strict` sur `Bash|Grep` et `Read|Glob` : il refuse la première recherche ou la première lecture d'une session tant qu'aucune requête au graphe n'a eu lieu. Il reste muet tant que `graphify-out/graph.json` n'existe pas.
- La porte des sous-agents : voir ci-dessus.

## Veille

Le web passe par l'agent `veille` uniquement. Ses outils SearXNG sont déclarés dans son frontmatter (`mcpServers`) et n'existent pas dans le fil principal. L'instance `https://searxng.hearthfaber.cloud` ne répond que depuis le tailnet : une session cloud (claude.ai/code) n'a pas de veille. Les rapports vont dans `docs/veille/`.

## Caveman

Le plugin `caveman@caveman` est activé par `.claude/settings.json`.

- Réponses dans le terminal : niveau `full` (défaut du plugin).
- Documentation écrite : niveau `lite`, c'est-à-dire phrases complètes et aucun remplissage. Il est imposé par `voice_guide` dans `_bmad/custom/bmad-facilitate.toml`.
- Le code, les commits et les PR restent en prose normale.
