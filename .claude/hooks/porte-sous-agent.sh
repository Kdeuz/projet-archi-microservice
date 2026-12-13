#!/usr/bin/env bash
# N'admet que les sous-agents du projet, chacun avec son modèle et son effort (CLAUDE.md,
# « Modèles et agents »). Un généraliste (`general-purpose`, `claude`, `Explore`, `Plan`, `fork`,
# ou aucun type) hérite d'opus xhigh du fil principal et relit tout depuis zéro.
#
# Échappatoire : écrire GENERALISTE-ASSUME dans l'invite. C'est alors une décision, pas un défaut.
set -euo pipefail

charge=$(cat)
type=$(printf '%s' "$charge" | jq -r '.tool_input.subagent_type // ""')
invite=$(printf '%s' "$charge" | jq -r '.tool_input.prompt // ""')

case "$type" in
  codeur | relecteur | verificateur | localise | veille) exit 0 ;;
  claude-code-guide | statusline-setup) exit 0 ;;
esac

if printf '%s' "$invite" | grep -q 'GENERALISTE-ASSUME'; then
  exit 0
fi

motif="Sous-agent « ${type:-sans type} » refusé. Les agents de ce projet (CLAUDE.md) :

  codeur        (sonnet)  implémenter un plan bmad-build
  relecteur     (haiku)   relire un diff ou un document : toute lentille de relecture
  verificateur  (haiku)   jouer tests, lint, build : vert ou rouge, ligne décisive
  localise      (haiku)   trouver du code, graphe puis grep : tableau chemin:ligne
  veille        (sonnet)  chercher sur le web (SearXNG), résultat dans docs/veille/

Relance avec le subagent_type adapté. Un skill qui demande « un sous-agent » sans type prend
la ligne de sa tâche. Si aucune ligne ne convient, fais-le dans le fil.

Si un généraliste est vraiment le bon outil, écris GENERALISTE-ASSUME dans l invite."

jq -n --arg motif "$motif" '{
  hookSpecificOutput: {
    hookEventName: "PreToolUse",
    permissionDecision: "deny",
    permissionDecisionReason: $motif
  }
}'
