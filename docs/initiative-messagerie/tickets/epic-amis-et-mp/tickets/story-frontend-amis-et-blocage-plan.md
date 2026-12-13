---
title: 'Frontend : amis et blocage'
type: feature
ticket: '6'
created: '2026-12-13'
status: built
baseline_revision: '3e56060adc00d891be4fdd5695f5b249dd365eda'
route: full
route_source: pinned
risk: medium
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/DESIGN.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/EXPERIENCE.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E02-REQ-01, E02-REQ-02, E02-REQ-03, E02-REQ-04, E02-REQ-05, E02-REQ-06, E02-REQ-07, E02-REQ-08, E02-REQ-09, E02-REQ-10, E02-REQ-11, E02-REQ-14, E02-REQ-15, E02-REQ-16, E02-REQ-17, E01-REQ-33

**Problem:** L'API d'amitié et de blocage de `core` (story 1) existe, mais le client Lit n'appelle que `identity` et n'ouvre aucune WebSocket. Un utilisateur ne peut ni demander un ami, ni bloquer, ni voir la présence de ses amis.

**Approach:** `api.ts` gagne les appels de `core`. Un module `live.ts` ouvre `/ws`, se reconnecte et diffuse les trames. Un composant `friends-panel`, dans la zone de contenu de l'accueil, affiche le formulaire de demande et quatre listes : reçues, envoyées, amis avec présence, bloqués. Il recharge ses listes à chaque `friendship.updated` ou `block.updated` et corrige la présence à chaque `presence.updated`.

## Boundaries & Constraints

**Always:** `contract.yaml` (E02 `http.core`, `websocket` ; E01 `websocket.close_codes`, `activity`) fait foi. Jetons de DESIGN.md, ton et règles d'état d'EXPERIENCE.md : tutoiement, `role="alert"` pour une erreur, `role="status"` pour une info, un seul bouton `accent` à l'écran, couleur jamais seule. Aucun jeton lu : cookies `httpOnly`, chemin `/`. Le client n'affiche jamais un blocage subi : chez B, un blocage par A se voit comme un retrait (E02-REQ-14). Décision du 2026-12-13, à l'invocation de la story : l'`ux-epic` de E02 reste ouvert ; les écrans suivent le DESIGN.md et l'EXPERIENCE.md de E01. La dépendance 1.11 est ignorée.

**Never:** MP, conversations, `/changes`, sonde (story 2.7) ; « vu », `typing` (story 2.8) ; choix de sa propre présence, profil, image d'avatar (1.6, 1.8) ; export et suppression (1.11) ; groupes. Aucun changement de backend, de `contract.yaml`, de `web/Caddyfile` ni du routeur. Aucune dépendance d'exécution autre que `lit`.

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E02-REQ-01 | Demande | pseudo saisi, normalisé (`trim`, minuscules) | `POST /friend-requests` ; `201` → « Demande envoyée à x. » ; x dans « Envoyées » | `404` → « Aucun compte ne porte ce pseudo. » |
| — | Pseudo invalide | `usernameError` non nul | erreur sous le champ, aucune requête | — |
| E02-REQ-05 | Demande croisée | réponse `200`, `status: accepted` | « x et toi êtes maintenant amis. » ; x dans « Amis » | — |
| E02-REQ-06 | Soi-même | son propre pseudo | — | `422 cannot_target_self` → « Tu ne peux pas t'ajouter toi-même. » |
| E02-REQ-07, 08 | Déjà amis, en double | — | — | `409 already_friends` → « Vous êtes déjà amis. » ; `409 request_pending` → « Ta demande attend déjà une réponse. » |
| E02-REQ-15 | Auteur du blocage demande | A bloque x | — | `403 friend_request_refused` → « Tu bloques ce compte. Débloque-le d'abord. » |
| E02-REQ-02, 03, 04 | Accepter, refuser, annuler | bouton d'une ligne | appel, puis listes rechargées | `404` (demande périmée) → listes rechargées, « Cette demande n'existe plus. » |
| E02-REQ-09 | Listes | ouverture de l'accueil | amis (pseudo, présence), reçues, envoyées ; liste vide → texte d'état | échec de chargement → `role="alert"` et bouton « Réessayer » |
| E02-REQ-10, 11 | Retirer, bloquer | ligne d'ami ; « Bloquer » aussi sur une demande reçue | `confirm()`, puis `DELETE /friends/{id}` ou `PUT /blocks/{id}` ; listes rechargées | — |
| E02-REQ-14 | B bloqué par A | trame `friendship.updated` `removed` chez B | A disparaît des amis de B, aucun texte de blocage | — |
| E02-REQ-16, 17 | Débloquer, liste | section « Bloqués » | `DELETE /blocks/{id}` ; listes rechargées | — |
| E01-REQ-33 | Présence en direct | trame `presence.updated` | pastille et libellé de l'ami changent sans rechargement ; `null` → « Présence inconnue » | — |
| — | Fermeture `4003` | session révoquée | `/login` | — |
| — | Autre fermeture | `4001`, `1013`, réseau | attente (1 s, doublée, 30 s au plus), `me()` (renouvelle la session), reconnexion ; listes rechargées à `presence.self` | `me()` refusé → gestionnaire de session perdue, plus de reconnexion |
| — | Réseau, quota | `NetworkError` ; `429` | « Connexion impossible. Vérifie ton réseau et réessaie. » ; « Trop de tentatives. Réessaie dans N s. » | — |

</frozen-after-approval>

## Code Map

- `web/src/lib/api.ts` -- `raw` préfixe tout chemin par `BASE` (`/api/identity`) : le passer en chemin complet ; `call` garde le renouvellement partagé (`sharedRefresh`, `/api/identity/sessions/refresh`) pour `core` aussi. `ApiError.code`, `retryAfter`, `NetworkError` réutilisés.
- `web/src/lib/api.test.ts` -- harnais `setFetch`, `problem`, `json` à réutiliser ; l'attente `['/api/identity/me', …]` doit rester verte.
- `web/src/lib/validation.ts` -- `usernameError` réutilisé tel quel.
- `web/src/components/home-page.ts` -- accueil trois colonnes ; `.feed` montre « Bienvenue, x » (garder ce titre) ; `out()` = déconnexion.
- `web/src/components/app-root.ts` -- `setSessionLostHandler` → `/login?expired=1` ; ne pas modifier.
- `web/src/styles/shared.ts` -- `.btn`, `.btn.ghost`, `.alert.err|ok`, `.link`, `.hint`, `.spin`.
- `web/src/components/text-field.ts` -- champ avec libellé, aide et erreur `aria-describedby` : le réutiliser pour le pseudo (`.value`, `.error`, `@field-input`, comme `login-page.ts:124`).
- `services/gateway/src/ws.rs` -- `/ws` : `Origin` doit valoir `WEB_ORIGIN` (`http://localhost:8080` en `compose`) ; trame `presence.self` envoyée quand la connexion devient prête (`presence.rs:156`) ; trames client `activity`.
- `services/core/src/friends.rs` -- `find_by_username` en égalité exacte : pseudos en minuscules.

## Tasks & Acceptance

**Execution:**
- [x] `web/src/lib/api.ts` -- `raw(method, url, body)` prend l'URL complète ; appels `identity` préfixés par `BASE` ; ajouter `CORE = '/api/core'`, types `Presence`, `Friend`, `FriendRequest`, `Block`, et `friends`, `friendRequests`, `sendFriendRequest(username)`, `acceptRequest`, `refuseRequest`, `cancelRequest`, `removeFriend`, `blocks`, `block`, `unblock` -- client de `core`.
- [x] `web/src/lib/friends.ts` -- fonctions pures : `normalizeUsername`, `presenceLabel` (online « En ligne », away « Absent », dnd « Ne pas déranger », offline « Hors ligne », null « Présence inconnue »), `requestErrorText(e)` selon la matrice -- textes testables.
- [x] `web/src/lib/live.ts` -- `startLive()` → fonction d'arrêt ; `onFrame(listener)` → désabonnement ; `closeAction(code)` (`4003` → `login`, sinon `retry`) et `backoff(attempt)` exportées ; `activity` envoyé au plus une fois par 60 s sur `pointerdown` ou `keydown` -- WebSocket unique de l'onglet.
- [x] `web/src/components/friends-panel.ts` -- formulaire (seul bouton `accent`) et sections « Demandes reçues », « Demandes envoyées », « Amis », « Bloqués » ; boutons de ligne en `ghost` compact, désactivés pendant leur appel ; message d'état en tête -- écran de la story.
- [x] `web/src/components/home-page.ts` -- `startLive` à la connexion du composant, arrêt à sa déconnexion et avant `logout` ; `<friends-panel>` dans `.feed`, sous le titre -- branchement.
- [x] `web/src/lib/api.test.ts`, `web/src/lib/friends.test.ts`, `web/src/lib/live.test.ts` -- URL, méthode et corps de chaque appel de `core` ; `401` sur `core` → renouvellement `identity` puis rejeu ; chaque ligne d'erreur de la matrice ; `closeAction`, `backoff` -- tests.

**Acceptance Criteria:**
- WHEN A demande B et que B accepte, the client of each shall show the other in « Amis » with a presence label, without reload.
- WHEN B ferme son dernier onglet, the client of A shall show B « Hors ligne » without reload.
- WHEN A bloque B, the client of B shall remove A from « Amis » and show no blocking text.
- WHILE the WebSocket is closed for a reason other than `4003`, the client shall retry with the backoff and reload its lists once ready.

## Implementation Notes

- `friends.ts` porte aussi `sentText`, `frameEffect` et `actionErrorText(e, kind)`, sortis du composant pour que chaque ligne de la matrice ait un test. Un 404 sur retirer, bloquer ou débloquer n'affiche rien : la recharge montre l'état réel.
- `live.test.ts` teste la reconnexion avec de faux `WebSocket`, `location` et `window`, et `mock.timers`.
- `home-page.ts` relance `startLive` si `logout` échoue, pour garder la présence. Le plan ne le disait pas.
- Le dépôt stocke ses fichiers en CRLF : chaque fichier touché sous `web/src` reste en CRLF.
- Node n'est pas installé sous WSL : tests et build tournent dans `node:24-alpine`. `graphify` n'est pas installé : graphe ni lu ni mis à jour.

## Plan Change Log

## Review Triage Log

Pass 1 (lens `quick`): high 0, medium 0, low 3, false 1, maybe-false 0.

| Finding | Verdict | Route | Evidence / action |
|---|---|---|---|
| `friends-panel.ts` : premier chargement en échec, les sections affichent leurs textes vides (« Tu n'as pas encore d'ami. ») alors qu'aucune liste n'a été lue | low | patch | Réel : `loading` repasse à `false` et les listes restent `[]`. Les sections sont masquées tant qu'aucun chargement n'a réussi. |
| `friends-panel.ts` : spinner `role="status"` sans texte | low | patch | Réel : rien à annoncer. Texte « Chargement… » ajouté. |
| `live.ts` `reconnect` : un 401 de `me()` dont le code n'est pas `unauthenticated` arrête la reconnexion sans session perdue | false | reject | `/me` passe par l'extracteur `AuthUser`, qui ne rend que `unauthenticated` (`crates/common/src/auth.rs:62`) ; `invalid_credentials` ne sort que de `POST /sessions`. |
| `live.ts` : la limite d'`activity` (60 s) n'a aucun test | low | reject | Aucun défaut : quatre lignes, vérifiées à la lecture ; un test demande un faux `WebSocket` ouvert et des événements de `window`. |

## Design Notes

**Rechargement plutôt que patch.** `friendship.updated` et `block.updated` ne portent pas le pseudo : le panneau recharge `GET /friends`, `/friend-requests`, `/blocks` (un `Promise.all`, une seule recharge en vol, la suivante rejouée une fois). Seul `presence.updated` modifie l'état en place. Le panneau recharge aussi à `presence.self`, qui marque une connexion prête, ce qui rattrape les trames perdues pendant une coupure.

**Reconnexion.** Avant chaque nouvel essai, `await me()` : un jeton expiré est renouvelé par `call`, et un renouvellement refusé déclenche déjà la redirection. Pas de proxy `/ws` dans Vite : `gateway` refuserait l'`Origin` du serveur de développement. La vérification se fait sur la pile `compose`.

```ts
ws.onclose = (e) => {
  if (stopped) return;
  if (closeAction(e.code) === 'login') return navigate('/login');
  setTimeout(reconnect, backoff(attempt++));
};
```

## Verification

**Commands:**
- `docker run --rm -v "$PWD/web":/ro:ro node:24-alpine sh -c 'cp -r /ro /src && cd /src && npm ci && npm test && npm run build'` -- expected: tests verts, `tsc` et `vite build` sans erreur.
- `docker compose up -d --build web` -- expected: `web` redémarre ; `curl -s http://localhost:8080/ | grep -c app-root` vaut au moins 1.

**Manual checks (if no CLI):**
- Scénario « Verify » de la story dans deux navigateurs sur `http://localhost:8080` : demande, acceptation, présence des deux côtés ; B ferme son onglet, A voit « Hors ligne » ; A bloque B, A disparaît chez B.
