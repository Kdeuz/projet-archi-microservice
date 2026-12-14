---
title: 'Frontend : export et suppression du compte'
type: feature
ticket: '11'
created: '2026-12-14'
status: built
baseline_revision: '8103125b27b3a71b104af2ccc61fe82de32b99a3'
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

**Traces:** E01-REQ-34, E01-REQ-37, E01-REQ-39, E01-REQ-40

**Problem:** `identity` expose l'export (`POST` et `GET /me/exports`, `GET /me/exports/{id}/download`) et la suppression (`DELETE /me`) depuis les stories 9 et 10. Le client n'offre ni l'un ni l'autre. Le lien de l'e-mail `export_ready` vise `/settings/exports`, que le client ne sert pas.

**Approach:** « Mon compte » gagne deux sections, chacune dans son composant : « Mes données » (demande, délai annoncé, état, téléchargement) et « Supprimer mon compte » (mot de passe, puis retour à `/login` déconnecté). `/settings/exports` ouvre « Mon compte » sur la section export.

## Boundaries & Constraints

**Always:** `contract.yaml` de E01 fait foi : routes, `export_status` = `requested | assembling | ready | failed | expired`, `403 password_incorrect`, `409 export_not_ready`, `410 export_unavailable`, `429 rate_limited`. Jetons de DESIGN.md ; `--danger` en texte et bordure, jamais en aplat ; texte toujours présent à côté de la couleur ; `role="status"` pour un état, `role="alert"` pour une erreur (EXPERIENCE.md). Le client ne lit aucun jeton.

**Never:** Aucun changement de backend, de `Caddyfile`, ni de dépendance npm. Ne pas toucher `home-page.ts`, `friends-panel.ts`, `dm-view.ts`. Dans `settings-page.ts`, ne pas toucher l'import ni l'appel de `uploadFile` : la branche `refactor/front-un-seul-envoi-de-fichier` les renomme. Pas de dialogue de confirmation en plus du mot de passe. Pas de retour vers `/settings/exports` après la connexion (la connexion mène à `/`). Anonymisation des messages (OQ-8) : hors client.

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E01-REQ-34 | Demande | clic « Exporter mes données » | `POST /me/exports` ; `202` : « Ton export sera prêt avant le 17 décembre 2026 à 17:05. Un e-mail te préviendra. » (`role="status"`) ; liste relue | réseau : `NETWORK_TEXT` ; `401` : rien ; autre : « Une erreur est survenue. Réessaie. » (`role="alert"`) |
| E01-REQ-34 | Export en cours | une ligne `requested` ou `assembling` | ligne « En préparation. Prêt avant le … » ; bouton de demande désactivé ; liste relue toutes les 5 s | échec de relecture : ignoré, essai suivant |
| E01-REQ-37 | Export prêt | ligne `ready` | bouton « Télécharger » ; clic : le navigateur enregistre `export.zip` | `409` : « L'export n'est pas encore prêt. » ; `410` : « Cet export n'est plus disponible. Demande un nouvel export. » |
| E01-REQ-37 | Export perdu | ligne `failed` ou `expired` | « Échec. Demande un nouvel export. » ou « Expiré. » ; aucun bouton | — |
| E01-REQ-37 | Lien de l'e-mail | `/settings/exports`, connecté | « Mon compte », section « Mes données » amenée à l'écran | non connecté : `/login` (sonde existante) |
| E01-REQ-39 | Champ vide | clic sans mot de passe | « Saisis ton mot de passe. » sous le champ, aucune requête | — |
| E01-REQ-39 | Mot de passe faux | `DELETE /me` → `403 password_incorrect` | « Mot de passe incorrect. » sous le champ, focus sur le champ ; aucun renouvellement de session | — |
| E01-REQ-39 | Limite | `429`, `Retry-After: 60` | « Trop d'essais. Réessaie dans 60 s. » (`role="alert"`) | — |
| E01-REQ-40 | Suppression | bon mot de passe → `204` | navigation vers `/login?deleted=1`, « Ton compte est supprimé. » (`role="status"`) | réseau : `NETWORK_TEXT` ; autre : texte générique |

</frozen-after-approval>

## Code Map

- `web/src/lib/api.ts:103-124` -- `call()` : renouvellement sur `401 unauthenticated`, puis `toError`. Il rend `undefined` sur `202` sans lire le corps : or `POST /me/exports` rend `202 { export_id, deadline_at }`. `raw()` suit la redirection `302` par défaut.
- `web/src/lib/api.test.ts` -- harnais `setFetch`, `problem`, `json`, `record` ; test `202` vide l. 251 (doit rester vert).
- `web/src/lib/friends.ts:3` -- `NETWORK_TEXT`, à réutiliser.
- `web/src/lib/router.ts:22`, `router.test.ts` -- motifs `URLPattern` ; un nom de route peut porter deux motifs.
- `web/src/components/app-root.ts:51` -- sonde `me()` pour `settings` : rien à changer.
- `web/src/components/settings-page.ts` -- `render()` finit par le lien « Retour » ; `go()` pour la navigation.
- `web/src/components/text-field.ts` -- `type="password"` géré (l. 53), `error` sous le champ.
- `web/src/components/login-page.ts:25` -- `expired` lu dans `location.search`, effacé à l'envoi : modèle pour `deleted`.
- `web/src/styles/shared.ts:18` -- `.btn.ghost`, modèle de `.btn.danger`.
- Backend, lecture seule : `services/identity/src/routes/exports.rs` (`download` : `302` vers `/api/media/files/{id}?ticket=…`), `services/media/src/routes.rs:287` (`Content-Disposition: attachment; filename="export.zip"`).

## Tasks & Acceptance

**Execution:**
- [x] `web/src/lib/api.ts` -- extraire de `call()` un `send()` qui rend la `Response` (renouvellement et `toError` compris) ; `call()` lit le corps aussi sur `202` (vide : `undefined`) ; ajouter `ExportStatus`, `AccountExport`, `requestExport()`, `listExports()`, `downloadExport(id)` → `Blob` par `send`, `deleteAccount(password)` → `DELETE /me { password }` -- routes du contrat.
- [x] `web/src/lib/exports.ts` (nouveau) -- `formatDeadline(iso, timeZone?)` (`Intl.DateTimeFormat('fr-FR', { dateStyle: 'long', timeStyle: 'short' })`), `exportStatusText(e)`, `inProgress(list)`, `exportErrorText(e)`, `deleteErrorText(e)` → `{ field: boolean, text } | null` -- textes de la matrice, testables hors DOM.
- [x] `web/src/lib/api.test.ts`, `web/src/lib/exports.test.ts` (nouveau), `web/src/lib/router.test.ts` -- couvrir chaque ligne de la matrice au niveau de l'appel ou du texte : corps du `202` lu, `downloadExport` rend le `Blob` et lève sur `410`, `deleteAccount` (méthode, corps, `403` sans appel à `/sessions/refresh`), dates en `timeZone: 'UTC'`, `/settings/exports` → `settings`.
- [x] `web/src/lib/router.ts` -- motif `/settings/exports` sous le nom `settings`.
- [x] `web/src/components/account-exports.ts` (nouveau) -- section « Mes données » ; relecture toutes les 5 s tant que `inProgress`, arrêtée à `disconnectedCallback` ; téléchargement par URL d'objet, voir Design Notes.
- [x] `web/src/components/delete-account.ts` (nouveau) -- section « Supprimer mon compte » : `p.sub` « La suppression est définitive. », `text-field` `type="password"` `name="delete-password"` `autocomplete="current-password"`, bouton `.btn.danger` ; `204` → `navigate('/login?deleted=1')`.
- [x] `web/src/components/settings-page.ts` -- importer les deux composants, les rendre avant « Retour » ; sur `/settings/exports`, `scrollIntoView()` de `account-exports` après le premier rendu.
- [x] `web/src/styles/shared.ts` -- `.btn.danger` : fond transparent, bordure et texte `--danger`, survol en aplat léger comme `.alert.err`.
- [x] `web/src/components/login-page.ts` -- `deleted` comme `expired` : `alert ok`, `role="status"`, effacé à l'envoi.

**Acceptance Criteria:**
- PENDANT QU'une demande, un téléchargement ou une suppression est en vol, le client doit désactiver son bouton et n'envoyer qu'une requête.
- QUAND « Mon compte » quitte l'écran, le client doit arrêter la relecture des exports.

## Implementation Notes

- Fichiers touchés : `web/src/lib/api.ts`, `web/src/lib/exports.ts` (nouveau), `web/src/lib/exports.test.ts` (nouveau), `web/src/lib/api.test.ts`, `web/src/lib/router.ts`, `web/src/lib/router.test.ts`, `web/src/components/account-exports.ts` (nouveau), `web/src/components/delete-account.ts` (nouveau), `web/src/components/settings-page.ts`, `web/src/components/login-page.ts`, `web/src/styles/shared.ts`. Import et appel de `uploadFile` intacts.
- Écart : `exportErrorText` traite aussi `429` avec le texte de la suppression.
- Audit de la matrice : chaque ligne a un test de `web/src/lib/` au niveau de l'appel, du texte ou de la route (`router.test.ts` tourne sous Node 24.22, `URLPattern` global). Sans test automatique, faute de harnais DOM : le refus du champ vide sans requête, la navigation après `204`, le message de `/login?deleted=1`, l'arrivée sur la section, la relecture toutes les 5 s. Les contrôles manuels les couvrent.
- `graphify` est absent du shell : `graphify update .` n'a pas tourné.
- La vérification manuelle avec la pile `compose` n'a pas été jouée.
- Aussi sans test automatique : l'absence de bouton sur une ligne `failed` ou `expired`, le bouton de demande désactivé pendant un export en cours, le verrou d'une requête en vol.

## Plan Change Log

## Review Triage Log

Passe 1 (lentille `quick`) : high 0, medium 0, low 4, false 3, maybe-false 0.

| Verdict | Route | Constat | Preuve |
|---|---|---|---|
| low | patch | `exportErrorText` et `deleteErrorText` relancent une erreur ni `ApiError` ni `NetworkError` : aucune alerte. | `res.blob()` coupé en plein téléchargement lève un `TypeError`. La matrice veut le texte générique. Corrigé : texte générique, test ajouté. |
| low | patch | `revokeObjectURL` juste après `a.click()` peut annuler le téléchargement. | FileSaver.js diffère la révocation pour la même raison. Corrigé : révocation après 1 s. |
| low | patch | `scrollIntoView()` dans `firstUpdated` tourne avant le rendu des `text-field` enfants : la section descend ensuite. | Lit rend les enfants en microtâche, après le `firstUpdated` du parent. Corrigé : `requestAnimationFrame`. Partie « navigation sans rechargement » : fausse, aucun lien du client ne vise `/settings/exports` ; seul l'e-mail y mène, par un chargement complet. |
| false | rejeté | Apostrophe typographique au lieu de l'apostrophe droite de la matrice. | Même texte ; le client écrit déjà `’` (`settings-page.ts`, « Ce pseudo n’est pas valable. »). |
| false | rejeté | `retryAfter ?? 60` invente un délai sans `Retry-After`. | `identity` pose toujours `Retry-After` sur `429` (`services/identity/src/limits.rs:38`) ; `settings-page.ts` a le même repli. |
| low | rejeté | Relecture toutes les 5 s sans borne si un export reste bloqué. | Une requête légère toutes les 5 s, et seulement tant que la page est ouverte. Une borne ajouterait un état et une branche. |
| false | rejeté | Les notes du plan affirment que chaque ligne de la matrice a un test. | Constat sur le plan, sans défaut dans le code. Les notes listent les contrôles manuels ; le complément est ajouté ci-dessous. |

## Design Notes

**Téléchargement par `fetch`.** Un simple lien vers `/download` afficherait le JSON brut d'un `401`, `409` ou `410`. `send()` suit le `302` (même origine), renouvelle la session si besoin et lève une `ApiError` lisible.

```ts
const url = URL.createObjectURL(await downloadExport(id));
const a = Object.assign(document.createElement('a'), { href: url, download: 'export.zip' });
a.click();
URL.revokeObjectURL(url);
```

Le ZIP tient en mémoire : quelques CSV d'un seul compte.

**Deux composants.** `settings-page.ts` compte déjà 223 lignes, et une autre branche le modifie. Chaque section gère son état et ses erreurs ; `settings-page` ne fait que les placer. Le `429` de la suppression s'affiche dans sa section : `<rate-limit>` remplacerait toute la page.

**Délai annoncé.** Le client affiche `deadline_at` rendu par `identity`, jamais un délai calculé de son côté.

## Verification

**Commands:**
- `cd web && npm test` -- expected: tous verts, dont `exports.test.ts` et les nouveaux tests de `api.test.ts` et `router.test.ts`.
- `cd web && npm run build` -- expected: `tsc --noEmit` puis `vite build` sans erreur.

**Manual checks (if no CLI):**
- Pile `compose`, client de ce worktree : la demande affiche le délai ; l'export prêt se télécharge et s'ouvre en ZIP de CSV ; le lien de l'e-mail dans Mailpit ouvre la section ; un mot de passe faux affiche son refus ; le bon ramène à `/login` avec « Ton compte est supprimé. », et la reconnexion échoue.
