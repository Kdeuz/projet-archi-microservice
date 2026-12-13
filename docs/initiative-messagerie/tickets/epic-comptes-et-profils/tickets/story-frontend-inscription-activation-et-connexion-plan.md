---
title: 'Frontend : inscription, activation et connexion'
type: feature
ticket: 2
created: '2026-12-12'
status: built
baseline_revision: '1b8e2255c62c0642ddf9812501e38f465f0baa55'
route: full
route_source: pinned
risk: medium
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md
  - docs/adr/ADR-0003-jetons-et-session.md
  - docs/adr/ADR-0004-pile-technique.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/DESIGN.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/EXPERIENCE.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/mockups/comptes-ecrans.html
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E01-REQ-01, E01-REQ-03, E01-REQ-04, E01-REQ-05, E01-REQ-06, E01-REQ-07, E01-REQ-44, E01-REQ-08, E01-REQ-09, E01-REQ-10, E01-REQ-11, E01-REQ-13, E01-REQ-23

**Problem:** `web` ne sert qu'une page vide. Aucun visiteur ne peut s'inscrire, activer son compte, se connecter ni se déconnecter, alors que l'API d'`identity` (story 1) existe.

**Approach:** Un client Lit minimal (Vite, TypeScript 5.x, routeur sur `URLPattern`) avec cinq écrans fixés par le design : inscription, activation, connexion, accueil. L'image de `web` construit le client, puis Caddy le sert.

## Boundaries & Constraints

**Always:** `contract.yaml` fait foi pour les codes d'erreur et les bornes. Les textes viennent de la Microcopy d'EXPERIENCE.md. Le client ne lit ni ne stocke aucun jeton (cookies `httpOnly`). Une erreur garde les champs saisis.

**Never:** routes `/reset-password`, `/change-password`, `/confirm-email` et mot de passe oublié (story 1.4) ; pseudo, avatar (1.6) ; présence et WebSocket (1.8) ; export et suppression (1.11) ; amis et MP (stories 2.6 à 2.8). Aucune modification de l'API d'`identity`, des routes de `web/Caddyfile` ni des gabarits de `mail.rs`. Aucune dépendance d'exécution autre que `lit`. Pas de TypeScript 7, pas de thème clair.

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E01-REQ-01, E01-REQ-06 | Inscription valide | E-mail, pseudo `lea.k`, mot de passe conformes ; `202` | Écran « Vérifie ta boîte mail », même texte pour tout e-mail | Aucune erreur |
| E01-REQ-05 | Pseudo pris | `409 username_taken` | « Ce pseudo est déjà pris. » sous le pseudo, champs conservés | — |
| E01-REQ-07, E01-REQ-44, E01-REQ-08 | Règle violée | Pseudo `A!` ou de 2 caractères ; mot de passe de 3 | Erreur sous le champ, aucune requête partie | Mot de passe compté en caractères Unicode |
| E01-REQ-08 | Refus du serveur | `422` avec `errors[{field, code}]` | Erreur sous le champ nommé | `validation_failed` sans champ : message en tête de carte |
| E01-REQ-03 | Activation | `/verify-email?token=…` ; `204` | « Compte activé », bouton vers `/login` | — |
| E01-REQ-23 | Lien périmé ou absent | `410 link_invalid`, ou jeton absent de l'URL | « Lien expiré ou déjà utilisé », bouton vers `/login` ; sans jeton, aucun appel | — |
| E01-REQ-09 | Connexion | Pseudo ou e-mail et bon mot de passe ; `204` | Accueil avec « Bienvenue, lea.k » (lu par `GET /me`) | — |
| E01-REQ-09 | Session expirée | `401 unauthenticated` sur un appel | Un renouvellement, appel rejoué, écran inchangé | Renouvellement refusé : `/login` avec « Ta session a expiré. Reconnecte-toi. » |
| E01-REQ-10 | Identifiants faux | `401 invalid_credentials` | « Identifiant ou mot de passe incorrect. » | Ne dit pas lequel |
| E01-REQ-04 | Compte non activé | `403 account_unverified` | Avertissement et « Recevoir un nouveau lien » ; renvoi : même texte pour toute adresse | — |
| E01-REQ-11 | Trop de tentatives | `429 rate_limited`, `Retry-After` | Décompte en secondes ; à zéro, le formulaire revient rempli | — |
| E01-REQ-13 | Déconnexion | Clic sur « Déconnexion » | `/login` après l'appel de fermeture | Réseau coupé : « Connexion impossible. Vérifie ton réseau et réessaie. » |

</frozen-after-approval>

## Code Map

- `web/Caddyfile` -- routes `/api/identity/*`, `/ws`, repli SPA (`try_files … /index.html`) déjà prêts ; ne pas modifier.
- `web/public/index.html` -- page vide à supprimer. `web/public/brand/` -- logos ; `racconnect-sur-fond-sombre.png` sert le thème sombre. Vite copie `public/` dans `dist`.
- `compose.yaml:5-19` -- service `web` : image `caddy:2.11.9-alpine`, deux volumes (`Caddyfile`, `public`) à remplacer par `build: ./web`.
- `services/media/Dockerfile` -- modèle de Dockerfile multi-étapes du dépôt (commentaires en français).
- `.dockerignore` -- vaut pour le contexte racine seulement ; `web/` a besoin du sien. `.gitignore` ignore déjà `node_modules/`.
- `services/identity/src/routes/mod.rs:21-25` et `mail.rs:56-110` -- routes et liens d'e-mail (`/verify-email?token=`, `/login`) ; lecture seule.
- `contract.yaml` -- `errors`, `limits`, `http.identity`. EXPERIENCE.md et la maquette -- textes, états, composition ; EXPERIENCE.md gagne en cas de conflit.
- Hôte : Node v24.22.3 (`node --test` lit le TypeScript sans compilateur).

## Tasks & Acceptance

**Execution:**
- [x] `web/package.json`, `web/tsconfig.json`, `web/vite.config.ts` -- Vite, Lit, TypeScript 5.x ; scripts `build`, `typecheck`, `test` (`node --test`) ; `experimentalDecorators`, `useDefineForClassFields: false` ; versions relues sur npm, pas de mémoire -- pile de l'ADR-0004.
- [x] `web/index.html`, `web/public/index.html` -- point d'entrée Vite, titre « Racconnect » ; supprimer la page vide -- elle serait copiée dans `dist`.
- [x] `web/src/lib/validation.ts` et son test -- règles pseudo et mot de passe de `limits`, en syntaxe effaçable pour `node --test` -- matrice, lignes de règle.
- [x] `web/src/lib/api.ts` et son test -- appels `/api/identity`, lecture `problem+json` et `Retry-After`, un seul renouvellement partagé puis rejeu -- matrice, lignes de session.
- [x] `web/src/lib/router.ts` -- routeur sur `URLPattern` pour `/register`, `/login`, `/verify-email`, `/` ; `/` sans session va sur `/login`.
- [x] `web/src/styles/tokens.css` et `web/src/components/` -- jetons de DESIGN.md ; un composant par écran et la carte d'authentification ; bouton Afficher/Masquer, rôles `alert` et `status`, focus.
- [x] `web/Dockerfile`, `web/.dockerignore`, `compose.yaml`, `.gitignore`, `README.md` -- Node construit, Caddy 2.11.9 sert `dist` avec le `Caddyfile` ; `build: ./web` ; ignorer `web/dist/` ; ligne de README sur l'URL du client et Mailpit.

**Acceptance Criteria:**
- E01-REQ-09: WHEN un navigateur ouvre `/login` après `docker compose up --build`, le service `web` shall répondre avec le client, sans `404`.
- E01-REQ-03: WHEN un visiteur ouvre `/verify-email?token=…` directement, le service `web` shall servir le client et activer le compte.
- E01-REQ-09: WHILE un visiteur est connecté, le client shall laisser les cookies illisibles par son JavaScript.
- E01-REQ-01: WHEN l'écran d'authentification s'affiche, le client shall montrer le logo `racconnect-sur-fond-sombre.png`, de 44 px de haut, avec `alt="Racconnect"`.

## Implementation Notes

Versions relues sur npm le 2026-12-12 : `typescript` 5.9.3 (la dernière est 7.0.2, écartée par décision du 2026-12-12), `vite` 8.4.2, `lit` 3.3.3. Le plan demandait `web/dist/` dans `.gitignore` : la règle `dist/` existante suffit.

## Plan Change Log

## Review Triage Log

Passe 1, lentille `quick` : 12 constats, 1 `medium`, 3 `low` corrigés, 3 `low` rejetés, 5 `false`.

| Verdict | Route | Constat | Preuve ou action |
|---|---|---|---|
| low | patch | Double navigation à la déconnexion quand le renouvellement est refusé | `api.ts` appelle `onSessionLost`, puis `home-page` renavigue : corrigé, plus de navigation dans ce cas |
| low | patch | `verify-page` affiche un texte réseau pour une erreur serveur | Corrigé : texte réseau réservé à `NetworkError` |
| low | patch | `resend()` retire le bandeau sur réseau coupé | Corrigé : bandeau retiré seulement sur `rate_limited` |
| low | defer | Textes hors Microcopy (erreur générique, « Saisis ton e-mail. »…) | Ajoutés à `deferred-work.md` : à valider dans EXPERIENCE.md |
| low | rejeté | Trois formulations de la règle du pseudo | Aucun défaut visible ; la règle ne change que par configuration |
| low | rejeté | Réseau coupé sur `me()` envoie vers `/login` sans message | Le premier envoi du formulaire affiche déjà le message réseau ; le correctif ajouterait un paramètre d'URL |
| low | rejeté | Versions sans source dans le diff | `typescript` 5.9.3, `vite` 8.4.2 et `lit` 3.3.3 relus sur npm le 2026-12-12 ; `@types/node` suit la majeure de Node 24 |
| false | rejeté | Test du routeur sauté sur Node 24 | `npm test` : 12 passés, 0 sauté ; `URLPattern` est global sur Node 24.22.3 |
| false | rejeté | `URLPattern` sans source de support navigateur | Choix tranché dans l'arch-epic, section Stack (Baseline 2025) |
| false | rejeté | `canResend` jamais lu | Le contrat l'envoie toujours à `true` avec `account_unverified` ; aucun défaut |
| false | rejeté | `.gitignore` non modifié | La règle `dist/` couvre déjà `web/dist/` |
| false | rejeté | `compose.dev.yaml` introuvable | Le fichier existe à la racine |
| false | rejeté | Cookies lisibles par le JavaScript | Aucun `document.cookie` ni stockage local dans `web/src` ; les cookies sont posés par `identity` |

## Design Notes

Le test automatique couvre les modules purs (`validation.ts`, `api.ts`, `router.ts`) : syntaxe TypeScript effaçable (ni `enum`, ni propriété de paramètre) et imports en `.ts`. Les composants à décorateurs se vérifient dans le navigateur, faute de dépendance de test (arch-epic : « aucune dépendance ajoutée »).

## Verification

**Commands:**
- `cd web && npm ci && npm run typecheck && npm test` -- expected: types corrects, tests verts.
- `cd web && npm run build` -- expected: `web/dist/index.html` et `web/dist/brand/` présents.
- `docker compose build web` -- expected: image construite sans erreur.

**Manual checks (if no CLI):**
- `docker compose -f compose.yaml -f compose.dev.yaml up --build`, puis `http://localhost:8080` : inscription, lien lu dans Mailpit (`http://127.0.0.1:8025`), connexion par pseudo, accueil, déconnexion ; un pseudo pris, un mot de passe de 3 caractères et un compte non activé affichent chacun leur message.
