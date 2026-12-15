#!/usr/bin/env bash
# Test de charge E02, E03 et E04 : monte la pile `compose`, joue `load/messagerie.js` (k6), écrit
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

gateway_logs=$("${compose[@]}" logs --no-color --timestamps --since "$start" gateway 2>/dev/null \
  | sed 's/\x1b\[[0-9;]*m//g' | grep 'connections=[0-9]' || true)
max_conn=$(printf '%s\n' "$gateway_logs" | grep -o 'connections=[0-9]*' | cut -d= -f2 | sort -n | tail -1 || true)

# Max de `connections=` dont l'horodatage tombe dans la fenêtre [début, fin] (ms epoch) d'un palier.
conn_in_window() {
  local from="$1" to="$2" best="" line ts n ms
  { [ -n "$from" ] && [ -n "$to" ]; } || return 0
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    ts=$(printf '%s\n' "$line" | grep -o '[0-9]\{4\}-[0-9-]*T[0-9:.]*Z' | head -1)
    n=$(printf '%s\n' "$line" | sed -n 's/.*connections=\([0-9]*\).*/\1/p')
    [ -n "$ts" ] && [ -n "$n" ] || continue
    ms=$(date -u -d "$ts" +%s%3N 2>/dev/null || true)
    [ -n "$ms" ] || continue
    if [ "$ms" -ge "$from" ] && [ "$ms" -le "$to" ]; then
      if [ -z "$best" ] || [ "$n" -gt "$best" ]; then best="$n"; fi
    fi
  done <<< "$gateway_logs"
  echo "$best"
}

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
  s50_p95=$(jq -r '.servers50_p95_ms // empty' load/out/summary.json)
  s50_count=$(jq -r '.servers50_count // 0' load/out/summary.json)
  s50_sends=$(jq -r '.servers50_sends // 0' load/out/summary.json)
  s50_refused=$(jq -r '.servers50_refused_sends // 0' load/out/summary.json)
  s50_from=$(jq -r '.servers50_window_start_ms // empty | floor' load/out/summary.json)
  s50_to=$(jq -r '.servers50_window_end_ms // empty | floor' load/out/summary.json)
  s50_ok=$(jq -r '.servers50_threshold_ok // false' load/out/summary.json)
  s500_p95=$(jq -r '.servers500_p95_ms // empty' load/out/summary.json)
  s500_count=$(jq -r '.servers500_count // 0' load/out/summary.json)
  s500_sends=$(jq -r '.servers500_sends // 0' load/out/summary.json)
  s500_refused=$(jq -r '.servers500_refused_sends // 0' load/out/summary.json)
  private_per_server=$(jq -r '.private_channels_per_server // 0' load/out/summary.json)
  private_leaks=$(jq -r '.private_channel_leaks // 0' load/out/summary.json)
  s500_from=$(jq -r '.servers500_window_start_ms // empty | floor' load/out/summary.json)
  s500_to=$(jq -r '.servers500_window_end_ms // empty | floor' load/out/summary.json)
else
  p95=""; count=0; threshold="p(95)<$P95_MAX_MS"; threshold_ok=false; refused=0
  gp95=""; gcount=0; gthreshold_ok=false; grefused=0
  s50_p95=""; s50_count=0; s50_sends=0; s50_refused=0; s50_from=""; s50_to=""; s50_ok=false
  private_per_server=0; private_leaks=0
  s500_p95=""; s500_count=0; s500_sends=0; s500_refused=0; s500_from=""; s500_to=""
fi
s50_conn=$(conn_in_window "$s50_from" "$s50_to")
s500_conn=$(conn_in_window "$s500_from" "$s500_to")

gap() {
  if [ -n "$1" ]; then
    awk -v p="$1" 'BEGIN { printf "%+.1f ms (cible Bon : 300 ms ; positif : au-dessus)", p - 300 }'
  else
    echo "non calculable"
  fi
}
if [ -n "$p95" ]; then p95_line="$(printf '%.1f' "$p95") ms ($count mesures)"; else p95_line="aucune mesure"; fi
if [ -n "$gp95" ]; then gp95_line="$(printf '%.1f' "$gp95") ms ($gcount mesures)"; else gp95_line="aucune mesure"; fi
if [ -n "$s50_p95" ]; then s50_p95_line="$(printf '%.1f' "$s50_p95") ms ($s50_count mesures)"; else s50_p95_line="aucune mesure"; fi
if [ -n "$s500_p95" ]; then s500_p95_line="$(printf '%.1f' "$s500_p95") ms ($s500_count mesures)"; else s500_p95_line="aucune mesure"; fi
s50_gap_line=$(gap "$s50_p95" | tr -d '\n')
s500_gap_line=$(gap "$s500_p95" | tr -d '\n')
if [ -z "$s500_p95" ]; then
  adr_line="non calculable (aucune mesure au palier 500)"
elif awk -v p="$s500_p95" 'BEGIN { exit !(p > 300) }'; then
  adr_line="atteint (p95 du palier 500 au-dessus de 300 ms)"
else
  adr_line="non atteint (p95 du palier 500 à 300 ms ou moins)"
fi
tier_conn() {
  if [ -n "$1" ]; then echo "$1 (journal de \`gateway\`, dans la fenêtre du palier)"; else echo "aucune ligne \`connections=\` dans la fenêtre du palier"; fi
}
gap_line=$(gap "$p95" | tr -d '\n')
ggap_line=$(gap "$gp95" | tr -d '\n')
ok_word() { [ "$1" = true ] && echo "ok" || echo "dépassé"; }
if [ -n "$max_conn" ]; then
  conn_line="$max_conn (lignes \`connexions WebSocket\` du journal de \`gateway\`)"
else
  conn_line="aucune ligne \`connexions WebSocket\` trouvée dans le journal de \`gateway\`"
fi
conn_ok=false
if [ -n "$s50_conn" ] && [ "$s50_conn" -ge 50 ]; then conn_ok=true; fi
verdict=$([ "$threshold_ok" = true ] && [ "$gthreshold_ok" = true ] && [ "$s50_ok" = true ] && [ "$k6_code" -eq 0 ] && [ "$conn_ok" = true ] && echo "réussi" || echo "échoué")
if [ "$k6_code" -eq 0 ] && [ "$conn_ok" != true ]; then k6_code=1; fi

report="docs/charge/$day-$short.md"
n=2
while [ -e "$report" ]; do report="docs/charge/$day-$short-$n.md"; n=$((n + 1)); done
cat > "$report" <<REPORT
# Rapport de test de charge

- Date : $date_utc
- Commande : \`$command_line\`
- Commit : $commit_note
- Script : \`load/messagerie.js\` (k6 \`grafana/k6:2.4.0\`), un message toutes les 2 s par utilisateur, quatre phases de 60 s : 25 paires de MP (50 connectés), 10 groupes de 5 (50 connectés), 1 serveur de 50 (palier 50), 10 serveurs de 50 (palier 500, 5 salons chacun).
- Résultat : $verdict (code de sortie k6 : $k6_code)

| Mesure | Valeur |
|---|---|
| p95 de livraison, MP | $p95_line |
| p95 de livraison, groupes | $gp95_line |
| Écart à 300 ms, MP (OKR-1 Bon) | $gap_line |
| Écart à 300 ms, groupes (OKR-1 Bon) | $ggap_line |
| p95 de livraison, serveurs (50) | $s50_p95_line |
| p95 de livraison, serveurs (500) | $s500_p95_line |
| Écart à 300 ms, serveurs (50) (OKR-1 Bon) | $s50_gap_line |
| Écart à 300 ms, serveurs (500) (OKR-1 Bon) | $s500_gap_line |
| Envois, serveurs (50) | $s50_sends |
| Envois, serveurs (500) | $s500_sends |
| Envois refusés, serveurs (50) | $s50_refused |
| Envois refusés, serveurs (500) | $s500_refused |
| Connexions max, serveurs (50) (OKR-2) | $(tier_conn "$s50_conn") |
| Connexions max, serveurs (500) (OKR-2) | $(tier_conn "$s500_conn") |
| Salons privés par serveur (sur 5) | $private_per_server |
| Fuites de salons privés (INV-2, cible 0) | $private_leaks |
| Seuil serveurs (50) | \`p(95)<$P95_MAX_MS\` : $(ok_word "$s50_ok") (OKR-1 Passable : 1000 ms) |
| Déclencheur de l'ADR (livraison par conversation) | $adr_line |
| Seuil MP | \`$threshold\` : $(ok_word "$threshold_ok") (OKR-1 Passable : 1000 ms) |
| Seuil groupes | \`$threshold\` : $(ok_word "$gthreshold_ok") (OKR-1 Passable : 1000 ms) |
| Envois refusés, MP | $refused |
| Envois refusés, groupes | $grefused |
| Connexions max (OKR-2) | $conn_line |
REPORT
echo "Rapport : $report"
exit "$k6_code"
