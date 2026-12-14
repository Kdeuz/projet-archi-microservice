---
title: 'Frontend : mot de passe et e-mail'
type: feature
ticket: '4'
created: '2026-12-14'
status: built
baseline_revision: '7ab0b084b9e09150750ca2b359f9731c6b8d00c4'
route: full
route_source: pinned
risk: low
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/DESIGN.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/EXPERIENCE.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E01-REQ-14, E01-REQ-15, E01-REQ-16, E01-REQ-17, E01-REQ-19, E01-REQ-20, E01-REQ-21, E01-REQ-23

**Problem:** L'API d'`identity` (story 1.3) gère la réinitialisation, le changement de mot de passe et le changement d'e-mail. Mais le client n'a aucun écran pour eux, et les liens des e-mails (`/reset-password`, `/change-password`, `/confirm-email`) tombent sur `/login`.

**Approach:** Ajouter quatre routes au client Lit : `/forgot-password`, `/reset-password` et `/change-password` (un seul composant), `/confirm-email`, plus une page `/settings` « Mon compte ». Elle est ouverte depuis l'accueil et sert aux demandes de changement. Les écrans réutilisent la carte, les champs, le décompte et les jetons de la story 1.2.

## Boundaries & Constraints

**Always:** `contract.yaml` fait foi pour les routes, les codes et les bornes. Le ton suit EXPERIENCE.md : tutoiement, phrases courtes, erreur sous le champ, `role="alert"` ou `role="status"`, focus sur le message après un refus. Le client ne lit ni ne stocke aucun jeton de session. Une erreur garde les champs saisis.

**Never:** pseudo et avatar (story 1.6), présence (1.8), export et suppression (1.11) : `/settings` ne reçoit que l'e-mail et le mot de passe. Aucune modification de l'API d'`identity`, de `web/Caddyfile` ni de `mail.rs`. Aucune dépendance npm ajoutée. Pas de champ de confirmation du mot de passe : le bouton Afficher/Masquer suffit, comme à l'inscription. Ne pas toucher à `friends-panel.ts`, `live.ts`, ni au code des MP (story 2.7, construite en parallèle).

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E01-REQ-14, E01-REQ-15 | Mot de passe oublié | `/forgot-password`, e-mail ; `202` | « Si un compte existe pour cette adresse, un lien vient d'y être envoyé. » Même texte pour toute adresse | `422 validation_failed` : erreur sous le champ ; `429` : décompte, puis formulaire rempli |
| E01-REQ-17 | Nouveau mot de passe par réinitialisation | `/reset-password?token=…`, mot de passe conforme ; `204` | « Mot de passe changé », bouton « Se connecter » vers `/login` | Mot de passe hors bornes : erreur sous le champ, aucune requête ; `422 invalid_password` : même erreur |
| E01-REQ-16 | Lien de changement de mot de passe | `/settings`, « Changer mon mot de passe » ; `202` | « Un lien vient d'être envoyé à ton adresse e-mail. » | `429` : décompte |
| E01-REQ-17 | Nouveau mot de passe par changement | `/change-password?token=…` ; `204` | « Mot de passe changé. Tes autres sessions sont fermées. », bouton « Continuer » vers `/` | Comme la réinitialisation |
| E01-REQ-19 | Changement d'e-mail | `/settings`, nouvelle adresse ; `202` | « Un lien de confirmation vient d'être envoyé à <nouvelle adresse>. » | `422 validation_failed` : erreur sous le champ ; `429` : décompte |
| E01-REQ-20 | Adresse prise | `409 email_taken`, à la demande ou à la confirmation | « Cette adresse est déjà utilisée. » sous le champ, ou sur l'écran de confirmation | — |
| E01-REQ-21 | Confirmation d'e-mail | `/confirm-email?token=…`, ouvert ; `204` | Spinner, puis « Adresse e-mail changée », bouton « Continuer » vers `/` | — |
| E01-REQ-23 | Lien périmé | `410 link_invalid`, ou jeton absent de l'URL | « Lien expiré ou déjà utilisé » ; sans jeton, aucun appel. Bouton vers `/forgot-password` (réinitialisation), `/settings` (changements) | — |
| E01-REQ-16, E01-REQ-19 | Session perdue sur `/settings` | Pas de session, ou renouvellement refusé | `/login`, comme l'accueil | — |

</frozen-after-approval>

## Code Map

- `web/src/lib/api.ts:126-133` -- appels `identity`. Ajouter `requestPasswordReset(email)`, `setPassword(token, newPassword)`, `confirmEmailChange(token)` avec `retry = false` (sans session), `requestPasswordChange()` et `requestEmailChange(newEmail)` avec renouvellement. `call` rend déjà `undefined` sur `202` et `204`. Corps exacts de `contract.yaml:88-98` : `{ email }`, `{ token, new_password }`, `{ new_email }`, `{ token }`.
- `web/src/lib/router.ts` -- ajouter `forgot-password`, `reset-password`, `change-password`, `confirm-email`, `settings` à `RouteName` et à `patterns`.
- `web/src/components/app-root.ts:42-56` -- la sonde `me()` de `home` vaut aussi pour `settings`. Garder le `Me` sondé et passer `.email` à `settings-page`. L'attribut `home` reste réservé à l'accueil.
- `web/src/components/verify-page.ts` -- modèle de `confirm-email-page` : jeton lu dans `location.search`, appel à l'ouverture, états `loading`, `ok`, `invalid`, `error`, `network`.
- `web/src/components/login-page.ts` -- modèle de formulaire : `busy`, `wait` vers `<rate-limit>`, `focusMessage`, `go()`. Ajouter le lien « Mot de passe oublié ? » sous le champ mot de passe.
- `web/src/components/register-page.ts` -- erreurs par champ depuis `ApiError.errors[].field` ; validation avant envoi par `passwordError`.
- `web/src/components/home-page.ts:78-84` -- barre `.me` : ajouter un lien « Mon compte » vers `/settings`, et rien d'autre.
- `web/src/components/{auth-card,text-field,rate-limit}.ts`, `web/src/styles/shared.ts` -- à réutiliser tels quels.
- `web/src/lib/validation.ts` -- `passwordError`, `isEmail` : à réutiliser, sans les changer.
- `services/identity/src/mail.rs:78-106` -- les liens pointent vers `/reset-password?token=`, `/change-password?token=`, `/confirm-email?token=`. Lecture seule.
- `web/Caddyfile` -- le repli SPA sert déjà toute route. Ne pas le modifier.

## Tasks & Acceptance

**Execution:**
- [x] `web/src/lib/api.ts`, `web/src/lib/api.test.ts` -- les cinq appels ; tests : corps et chemin envoyés, aucun renouvellement sur `401` pour les appels sans session, renouvellement pour `/me/*`, `410` lu comme `link_invalid`.
- [x] `web/src/lib/router.ts`, `web/src/lib/router.test.ts` -- les cinq routes ; leur `match` est testé.
- [x] `web/src/components/forgot-password-page.ts`, `login-page.ts` -- formulaire e-mail, réponse uniforme, décompte ; lien depuis la connexion.
- [x] `web/src/components/password-page.ts` -- propriété `mode: 'reset' | 'change'` ; un seul formulaire, textes et bouton de fin selon le mode ; page de lien périmé.
- [x] `web/src/components/confirm-email-page.ts` -- confirmation à l'ouverture, sur le modèle de `verify-page`.
- [x] `web/src/components/settings-page.ts`, `home-page.ts` -- « Mon compte » : adresse actuelle, formulaire de nouvelle adresse, bouton de lien de changement de mot de passe, lien « Retour » vers `/` ; lien d'entrée depuis l'accueil.
- [x] `web/src/components/app-root.ts` -- importer et rendre les nouvelles pages ; sonder la session pour `settings`.

**Acceptance Criteria:**
- E01-REQ-23: WHEN un navigateur ouvre directement `/reset-password?token=…`, `/change-password?token=…` ou `/confirm-email?token=…`, le client shall afficher l'écran de la route, sans renvoi vers `/login`.
- E01-REQ-17: WHEN le nouveau mot de passe compte moins de 4 ou plus de 15 caractères Unicode, le client shall afficher l'erreur sous le champ sans envoyer de requête.
- E01-REQ-15: WHEN `/forgot-password` reçoit `202`, le client shall afficher le même texte, que l'adresse ait un compte ou non.

## Implementation Notes

- `codeur` a suivi le plan sans écart. `npm ci`, `typecheck`, `npm test` (30 verts, aucun sauté) et `npm run build` sont verts.
- Audit de la matrice : les tests automatiques couvrent les appels (chemins, corps, renouvellement, `410` lu comme `link_invalid`), les routes et les bornes du mot de passe (`validation.test.ts`). Les textes et états affichés par ligne se vérifient dans le navigateur, comme le disent les Design Notes. La vérification manuelle reste à faire.
- `graphify` n'est pas installé dans cet environnement : `graphify update .` n'a pas tourné.

## Plan Change Log

## Review Triage Log

Passe 1, lentille `quick` (agent `relecteur`) : 4 constats, 1 `low` corrigé, 3 `false`.

| Verdict | Route | Constat | Preuve ou action |
|---|---|---|---|
| low | patch | `home-page.ts` : le lien « Mon compte » n'a que la classe `out` et prend la couleur de lien du navigateur | `tokens.css` règle `a` hors de la racine fantôme, sans effet dedans. Ajout de la classe `link`, comme le bouton « Déconnexion » |
| false | rejeté | `password-page.ts` : le jeton lu à la construction resterait périmé si l'URL change par `popstate` sur la même route | Aucune navigation du client ne pousse `/reset-password` ni `/change-password`. Un lien d'e-mail charge un nouveau document, donc un nouvel élément lit son jeton |
| false | rejeté | `confirm-email-page.ts` : une reconnexion du même élément relancerait la confirmation | `app-root` ne reconnecte jamais une instance : quitter la route jette l'élément. `verify-page` suit le même modèle |
| false | rejeté | `api.test.ts` ne teste ni `409 email_taken` ni `422 invalid_password` | Aucun défaut : `api.ts` lit tout `problem+json` de la même façon (test « problem+json et Retry-After lus »). La traduction en texte vit dans les composants |

## Design Notes

- **Un seul composant de mot de passe.** `/reset-password` et `/change-password` appellent la même route `POST /passwords`. Seuls changent le titre, le texte de succès et la cible du bouton : réinitialisation → `/login`, puisque toutes les sessions sont fermées ; changement → `/`, et l'accueil renvoie sur `/login` si ce navigateur n'a pas la session demandeuse.
- **Lien rejoué.** `/confirm-email` consomme le jeton à l'ouverture : un lien rejoué affiche tout de suite l'écran périmé. `/reset-password` et `/change-password` ne le consomment qu'à l'envoi, et l'API n'offre aucun test du jeton : l'écran périmé vient après l'envoi. Un mot de passe non conforme ne brûle pas le lien (Design Notes de la story 1.3).
- **`/settings`.** La page ne porte que ce que cette story couvre. Les stories 1.6, 1.8 et 1.11 y ajouteront leurs sections. Une carte `auth-card` par page, comme les autres écrans.
- **Fusion avec 2.7.** Dans `api.ts`, `router.ts`, `app-root.ts` et `home-page.ts`, les modifications sont des ajouts courts, placés dans le bloc `identity` ou à côté des lignes existantes, pour limiter les conflits avec la branche de 2.7.
- **Tests.** Les tests automatiques couvrent les modules purs, comme à la story 1.2. Les composants se vérifient dans le navigateur.

## Verification

**Commands:**
- `cd web && npm ci && npm run typecheck && npm test` -- expected: types corrects, tests verts.
- `cd web && npm run build` -- expected: build sans erreur.

**Manual checks (if no CLI):**
- `docker compose -f compose.yaml -f compose.dev.yaml up --build`, puis `http://localhost:8080`, e-mails dans Mailpit (`http://127.0.0.1:8025`). Mot de passe oublié → lien → nouveau mot de passe → connexion avec lui. Depuis `/settings` : changement d'e-mail confirmé par le lien, puis « Mon compte » montre la nouvelle adresse. Changement de mot de passe par le lien. Chaque lien rouvert ou renvoyé affiche « Lien expiré ou déjà utilisé ».
