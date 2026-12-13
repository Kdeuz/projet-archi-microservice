# Documentation

Contrat de la documentation du projet. Pour chaque type de document, ce fichier fixe son chemin, son gabarit et son auteur. BMAD le charge avant d'écrire un document (`_bmad/custom/`). Pour ajouter un nouveau type, on ajoute d'abord sa ligne ici, puis on écrit le document.

## Carte

| Document | Gabarit BMAD | Auteur | Chemin |
|---|---|---|---|
| Brief produit | `brief` | Mary, `bmad-agent-analyst` | arbre BMAD : `docs/initiative-<i>/brief-<slug>/` |
| Spécification (PRD) | `prd` | John, `bmad-agent-pm` | arbre BMAD : `docs/initiative-<i>/prd-<slug>/` |
| Architecture : spine, invariants `AD-n`, diagrammes Mermaid | `arch-spine` | Winston, `bmad-agent-architect` | arbre BMAD : `docs/initiative-<i>/arch-spine-<slug>/` |
| ADR | `decision-record` | Winston | `docs/adr/ADR-NNNN-<slug>.md` |
| RFC | `solution-design` | Winston | `docs/rfc/RFC-NNNN-<slug>.md` |
| Epics et user stories | gabarits du PO | Sofia, `bmad-agent-po` | arbre BMAD : `docs/initiative-<i>/tickets/epic-<e>/`, stories dans son `tickets/` |
| Plan d'implémentation | `tickets.toml` | Sofia | `tickets/tickets.toml` de chaque conteneur ; l'ordre des tables est l'ordre de construction |
| Plan d'une story | `plan-template` | `bmad-build` | à côté de sa story, `story-<slug>-plan.md` |
| Veille | aucun | agent `veille` | `docs/veille/<sujet>.md` |
| Rapport de test de charge | aucun | `load/run.sh` | `docs/charge/<date>-<commit court>.md` |

L'arbre BMAD (`docs/initiative-*`) appartient aux skills BMAD et à leurs scripts (`tickets.py`). Personne ne déplace ni ne renomme ses dossiers à la main.

## Chemins imposés

Ces chemins remplacent la sortie par défaut de BMAD (`output`), même quand une initiative est active.

- `decision-record` s'écrit dans `docs/adr/ADR-NNNN-<slug>.md`.
- `solution-design` s'écrit dans `docs/rfc/RFC-NNNN-<slug>.md`.

`NNNN` vaut le plus grand numéro déjà présent dans le dossier, plus un, sur quatre chiffres. Un numéro n'est jamais réutilisé.

## Règles

- Un ADR accepté ne se réécrit pas, sauf son statut. Pour changer une décision, on écrit un nouvel ADR qui remplace l'ancien, et l'ancien prend le statut « remplacé par ADR-NNNN ».
- Un `AD-n` de l'arch-spine qui a eu de vraies alternatives renvoie à son ADR. L'ADR cite l'`AD-n` qu'il tranche. La règle vit dans le spine ; le raisonnement vit dans l'ADR.
- Une RFC acceptée produit un ou plusieurs ADR. La RFC renvoie vers eux et n'est plus modifiée.
- Les diagrammes sont en Mermaid, dans le document qu'ils illustrent.
- Une affirmation sur une version ou une API de logiciel renvoie à un rapport de `docs/veille/` ou à sa source.
- Les documents sont en Markdown uniquement : pas de rendu HTML commité.
- Style : caveman `lite`. Phrases complètes, courtes, à la voix active, et aucun remplissage. Un terme par concept. Le code, les identifiants et les exigences EARS restent verbatim.
