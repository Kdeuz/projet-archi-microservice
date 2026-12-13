#!/usr/bin/env bash
# Test de charge E02 et E03 : monte la pile `compose`, joue `load/messagerie.js` (k6), écrit
# `docs/charge/<date>-<commit court>.md`. Sort avec le code de k6.
# `P95_MAX_MS` (défaut 1000) fixe le seuil de p95.
set -euo pipefail
export LC_ALL=C

cd "$(dirname "$0")/.."
export P95_MAX_MS="${P95_MAX_MS:-1000}"
compose=(docker compose -f compose.yaml -f compose.load.yaml)

date_utc=$(date -u +%FT%TZ)
day=$(date -u +%F)
commit=$(git rev-parse HEAD)
short=$(git rev-parse --short HEAD)
command_line="P95_MAX_MS=$P95_MAX_MS load/run.sh"
if [ -n "$(git status --porcelain --untracked-files=no)" ]; then
  commit_note="$commit + modifications locales"
else
  commit_note="$commit"
fi

mkdir -p load/out docs/charge
chmod 777 load/out
rm -f load/out/summary.json

"${compose[@]}" up -d --build --wait
start=$(date -u +%FT%TZ)

k6_code=0
"${compose[@]}" --profile load run --rm k6 run /load/messagerie.js || k6_code=$?

max_conn=$("${compose[@]}" logs --no-color --since "$start" gateway 2>/dev/null \
  | sed 's/\x1b\[[0-9;]*m//g' | grep -o 'connections=[0-9]*' | cut -d= -f2 | sort -n | tail -1 || true)

if [ -s load/out/summary.json ]; then
  p95=$(jq -r '.p95_ms // empty' load/out/summary.json)
  count=$(jq -r '.count' load/out/summary.json)
  threshold=$(jq -r '.threshold' load/out/summary.json)
  threshold_ok=$(jq -r '.threshold_ok' load/out/summary.json)
  refused=$(jq -r '.refused_sends // 0' load/out/summary.json)
  gp95=$(jq -r '.groups_p95_ms // empty' load/out/summary.json)
  gcount=$(jq -r '.groups_count // 0' load/out/summary.json)
  gthreshold_ok=$(jq -r '.groups_threshold_ok // false' load/out/summary.json)
  grefused=$(jq -r '.groups_refused_sends // 0' load/out/summary.json)
else
  p95=""; count=0; threshold="p(95)<$P95_MAX_MS"; threshold_ok=false; refused=0
  gp95=""; gcount=0; gthreshold_ok=false; grefused=0
fi

gap() {
  if [ -n "$1" ]; then
    awk -v p="$1" 'BEGIN { printf "%+.1f ms (cible Bon : 300 ms ; positif : au-dessus)", p - 300 }'
  else
    echo "non calculable"
  fi
}
if [ -n "$p95" ]; then p95_line="$(printf '%.1f' "$p95") ms ($count mesures)"; else p95_line="aucune mesure"; fi
if [ -n "$gp95" ]; then gp95_line="$(printf '%.1f' "$gp95") ms ($gcount mesures)"; else gp95_line="aucune mesure"; fi
gap_line=$(gap "$p95" | tr -d '\n')
ggap_line=$(gap "$gp95" | tr -d '\n')
ok_word() { [ "$1" = true ] && echo "ok" || echo "dépassé"; }
if [ -n "$max_conn" ]; then
  conn_line="$max_conn (lignes \`connexions WebSocket\` du journal de \`gateway\`)"
else
  conn_line="aucune ligne \`connexions WebSocket\` trouvée dans le journal de \`gateway\`"
fi
conn_ok=false
if [ -n "$max_conn" ] && [ "$max_conn" -ge 50 ]; then conn_ok=true; fi
verdict=$([ "$threshold_ok" = true ] && [ "$gthreshold_ok" = true ] && [ "$k6_code" -eq 0 ] && [ "$conn_ok" = true ] && echo "réussi" || echo "échoué")
if [ "$k6_code" -eq 0 ] && [ "$conn_ok" != true ]; then k6_code=1; fi

report="docs/charge/$day-$short.md"
n=2
while [ -e "$report" ]; do report="docs/charge/$day-$short-$n.md"; n=$((n + 1)); done
cat > "$report" <<REPORT
# Rapport de test de charge

- Date : $date_utc
- Commande : \`$command_line\`
- Commit : $commit_note
- Script : \`load/messagerie.js\` (k6 \`grafana/k6:2.4.0\`), 50 utilisateurs connectés, un message toutes les 2 s, deux phases de 60 s : 25 paires de MP, puis 10 groupes de 5.
- Résultat : $verdict (code de sortie k6 : $k6_code)

| Mesure | Valeur |
|---|---|
| p95 de livraison, MP | $p95_line |
| p95 de livraison, groupes | $gp95_line |
| Écart à 300 ms, MP (OKR-1 Bon) | $gap_line |
| Écart à 300 ms, groupes (OKR-1 Bon) | $ggap_line |
| Seuil MP | \`$threshold\` : $(ok_word "$threshold_ok") (OKR-1 Passable : 1000 ms) |
| Seuil groupes | \`$threshold\` : $(ok_word "$gthreshold_ok") (OKR-1 Passable : 1000 ms) |
| Envois refusés, MP | $refused |
| Envois refusés, groupes | $grefused |
| Connexions max (OKR-2) | $conn_line |
REPORT
echo "Rapport : $report"
exit "$k6_code"
