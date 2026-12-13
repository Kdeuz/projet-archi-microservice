# Veille k6 pour le test de charge E02

Date de lecture : 2026-12-09. Moteurs : recherche générale OK une fois, le reste par pages brutes (GitHub API, Docker Hub API, k6-docs et sources k6 sur raw.githubusercontent.com).

## 1. Version et image Docker

- Dernière version stable : **k6 v2.4.0**, publiée le **2026-11-12** (13:27 UTC). Non brouillon, non préversion.
  Source : https://api.github.com/repos/grafana/k6/releases/latest (et https://api.github.com/repos/grafana/k6/releases/tags/v2.4.0).
- Image officielle : tag **`grafana/k6:2.4.0`** présent, poussé le 2026-11-12, amd64 et arm64.
  Source : https://hub.docker.com/v2/repositories/grafana/k6/tags/2.4.0.
- Variante `2.4.0-with-browser` existe aussi (inutile ici, 367 Mo contre environ 36 Mo pour l'image `master` de base).
  Source : https://hub.docker.com/v2/repositories/grafana/k6/tags?name=2.4&page_size=10.
- Les tags `master` et `master-with-browser` sont reconstruits chaque jour : à éviter pour un test reproductible.
  Source : https://hub.docker.com/v2/repositories/grafana/k6/tags?page_size=15&ordering=last_updated.
- Non confirmé : l'existence d'un tag `latest` ou `2` n'a pas été lue. Épingler `2.4.0`.
- Les sources de la v2 importent `go.k6.io/k6/v2/...` : la majeure 2 est bien en cours.
  Source : https://raw.githubusercontent.com/grafana/k6/master/internal/js/modules/k6/websockets/websockets.go.

## 2. Module WebSocket

- **`k6/websockets` est le module recommandé.** Il implémente l'API WebSocket du navigateur avec des ajouts k6 (cookies, tags, en-têtes).
  Source : https://grafana.com/docs/k6/latest/javascript-api/k6-websockets/.
- Il utilise une boucle d'événements globale : un seul VU peut tenir plusieurs connexions concurrentes. `k6/ws` est qualifié de « legacy » sur la même page.
  Même source.
- `k6/experimental/websockets` est **déprécié** : « Use `k6/websockets` instead ». Même source.
- Statut de `k6/ws` : la page de la doc le qualifie d'ancien. Je n'ai lu aucune mention « déprécié » pour lui. Non confirmé au-delà de « legacy ».
- Limite : le constructeur lève une erreur dans le contexte init (à créer dans `default` ou une fonction de scénario).
  Source : websockets.go ci-dessus (`errWSInInitContext`).
- `k6/websockets` compte `ws_msgs_sent`, `ws_msgs_received`, `ws_sessions`, `ws_session_duration`, `ws_connecting`, `ws_ping` (métriques émises dans le code).
  Source : websockets.go ci-dessus.

## 3. Cookies et en-tête Origin sur l'ouverture WebSocket

- **Cookies : oui.** `Params.jar` donne le `http.CookieJar` utilisé pour la requête HTTP d'ouverture. Sans `jar`, le jar par défaut du VU est utilisé.
  Source : https://raw.githubusercontent.com/grafana/k6-docs/main/docs/sources/k6/next/javascript-api/k6-websockets/params.md.
- Comment : `http.post(login)` avec le jar du VU, puis `new WebSocket(url, null, { jar })`. Le code le confirme : `wsd.Jar = params.cookieJar`, et gorilla ajoute les cookies du jar à la requête.
  Sources : websockets.go ci-dessus ; https://raw.githubusercontent.com/gorilla/websocket/main/client.go.
- Autre voie : `Params.headers` avec un en-tête `Cookie` écrit à la main.
- **Origin : oui, par `Params.headers`.** La doc dit que `headers` ajoute des en-têtes HTTP personnalisés à la requête d'ouverture (même page params.md).
  Le code passe `params.headers` tel quel à gorilla `DialContext`. Gorilla recopie tout en-tête, sauf `Upgrade`, `Connection`, `Sec-Websocket-Key`, `Sec-Websocket-Version`, `Sec-Websocket-Extensions` (et `Sec-Websocket-Protocol` si des sous-protocoles sont donnés), qui font échouer l'ouverture. `Origin` n'est pas dans cette liste.
  Sources : websockets.go et client.go ci-dessus.
- Exemple, déduit de ces sources et non exécuté : `new WebSocket(url, null, { headers: { Origin: 'https://app.exemple.test' }, jar })`.
- Non confirmé : aucune page de doc ne cite `Origin` nommément. La preuve est le code. Un essai de 5 lignes contre le gateway le tranche.
- Piège : sans en-tête `Origin`, k6 n'en envoie pas (la requête est construite à la main, sans navigateur). Un serveur qui vérifie l'origine rejettera la connexion.
  Source : client.go ci-dessus (seuls les en-têtes listés sont posés).

## 4. Trend et thresholds

- **Oui, supportés.** `import { Trend } from 'k6/metrics'`, création dans le contexte init, `add()` dans l'itération.
  Source : https://raw.githubusercontent.com/grafana/k6-docs/main/docs/sources/k6/next/using-k6/metrics/create-custom-metrics.md.
- Les thresholds s'appliquent à toute métrique personnalisée ; un seuil dépassé fait échouer le test. Exemple de la doc : « 95% of requests have a response time below 200ms ».
  Source : https://raw.githubusercontent.com/grafana/k6-docs/main/docs/sources/k6/next/using-k6/thresholds.md.
- Syntaxe `p(95)` : non relue textuellement dans les extraits lus, mais l'exemple de la doc (95 % sous 200 ms) la présuppose. À confirmer par un run : `thresholds: { 'ws_latence_envoi_reception': ['p(95)<300'] }`.
- Un Trend rapporte min, max, moyenne, médiane et percentiles ; l'unité est celle qu'on passe à `add()` (millisecondes si on mesure avec `Date.now()`).
  Non confirmé par une page lue, à vérifier sur https://grafana.com/docs/k6/latest/javascript-api/k6-metrics/trend/.

## Écarts et inconnues

- Aucune version donnée par l'invite : pas d'écart à signaler.
- Inconnue qui pèse : `Origin` custom repose sur le code et non sur la doc. Écrire un smoke test d'une connexion avant les 50 clients.
