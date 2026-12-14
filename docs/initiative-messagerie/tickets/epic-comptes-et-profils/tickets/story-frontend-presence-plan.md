---
title: 'Frontend : présence'
type: feature
ticket: '8'
created: '2026-12-14'
status: built
baseline_revision: 'b0968d26010d65a5f84717d96d2b601910b31585'
route: full
route_source: pinned
risk: medium
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/DESIGN.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/EXPERIENCE.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E01-REQ-28, E01-REQ-29, E01-REQ-30, E01-REQ-31, E01-REQ-32

**Problem:** `gateway` (story 1.7) calcule l'état effectif et l'envoie en `presence.self`, et `identity` expose `PUT /me/presence`. Mais le client n'affiche pas l'état de l'utilisateur et ne permet pas de le choisir. Un simple mouvement de souris n'envoie pas `activity`.

**Approach:** Dans le bloc « moi » de la colonne des conversations (`home-page.ts`), afficher l'état effectif reçu par `presence.self` (pastille et texte), et un `<select>` de l'état choisi qui appelle `PUT /api/identity/me/presence`. `live.ts` compte aussi le mouvement du pointeur comme activité. La reconnexion par code de fermeture existe déjà.

## Boundaries & Constraints

**Always:** `contract.yaml` de E01 fait foi : `presence_status` = `online | away | dnd | offline`, `activity` au plus une fois par 60 s, fermeture `4003` vers la connexion, autres codes en nouvel essai. Jetons de DESIGN.md ; texte toujours présent à côté de la couleur ; `role="status"` pour l'état, `role="alert"` pour une erreur (EXPERIENCE.md). Le client ne lit aucun jeton.

**Never:** Ne pas toucher `settings-page.ts` (story 1.6) ni `dm-view.ts` (story 2.8). Pas d'avatar image (1.6). Pas d'export ni de suppression (1.11). Pas d'effet de « ne pas déranger » sur les notifications (epic-notifications-et-recherche). Aucun changement de backend, de `Caddyfile`, ni de dépendance npm. Ne pas changer la recharge sur `presence.self` de `homeFrameEffect` et `frameEffect` (resynchronisation de E02). Pas de pastille de présence dans la liste des MP.

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E01-REQ-28 | Choix d'un état | `<select>` passe à `dnd` | `PUT /me/presence {status:"dnd"}` ; `204` : pastille et texte « Ne pas déranger » sans attendre la trame | Réseau coupé : `NETWORK_TEXT` en `role="alert"`, le `<select>` revient à l'état choisi précédent ; `401` : rien (gestionnaire de session perdue) ; autre : « Une erreur est survenue. Réessaie. » |
| E01-REQ-28 | Changement depuis un autre onglet | trame `presence.self {chosen:"away", effective:"away"}` | `<select>` et texte suivent la trame | Trame mal formée ou statut hors enum : ignorée |
| E01-REQ-29 | Inactivité | trame `{chosen:"online", effective:"away"}` | texte « Absent », pastille `--warn` ; `<select>` reste « En ligne » | — |
| E01-REQ-30 | Retour d'activité | `pointermove` après 60 s sans envoi | une trame `activity` part ; la trame `presence.self` suivante rétablit « En ligne » | Socket fermée : rien n'est envoyé |
| E01-REQ-31 | Invisible | `offline` choisi | texte « Hors ligne », pastille `--muted` | — |
| E01-REQ-32 | Session fermée ailleurs | WebSocket fermée en `4003` | navigation vers `/login?expired=1` (« Ta session a expiré. Reconnecte-toi. ») | `1013`, `4001`, `1006` : nouvel essai avec attente (existant) |

</frozen-after-approval>

## Code Map

- `web/src/lib/live.ts` -- `startLive` : `activity()` filtre déjà à 60 s (`ACTIVITY_MIN_MS`), écoute `pointerdown` et `keydown`. `onclose` : `closeAction` puis `navigate('/login')` ou `backoff`. Garder `closeAction`, `backoff`, `sendFrame`.
- `web/src/lib/live.test.ts` -- `FakeWS`, `withFakes` (faux `window` muet, `mock.timers` sur `setTimeout`). Node 24 : `mock.timers` accepte `Date`.
- `web/src/lib/api.ts` -- `call()`, `BASE`, type `Presence` (l. 152). `Me.chosen_presence` existe ; non utilisé.
- `web/src/lib/friends.ts` -- `presenceLabel`, `NETWORK_TEXT` : à réutiliser.
- `web/src/components/friends-panel.ts:15` -- carte `DOT` des couleurs de présence, à déplacer dans `lib/presence.ts`.
- `web/src/components/home-page.ts` -- `onFrame` (l. 70), bloc `.me` (l. 187-194), `this.error` sous `.me` (l. 195) à réutiliser pour l'erreur de choix.
- `web/src/components/group-panel.ts:32` -- style de `<select>` à imiter.
- `web/src/components/app-root.ts` -- `setSessionLostHandler` ; `/login?expired=1` affiche déjà le message (`login-page.ts:25`). Pas de changement.

## Tasks & Acceptance

**Execution:**
- [x] `web/src/lib/api.ts` -- ajouter `setPresence(status: Presence)` : `PUT BASE + '/me/presence'`, corps `{ status }` -- route du contrat.
- [x] `web/src/lib/presence.ts` (nouveau) -- `PRESENCES` (ordre : online, away, dnd, offline) ; `presenceColor(p: Presence | null)` (carte `DOT` reprise) ; `selfPresence(frame)` → `{ chosen, effective }` ou `null` si `type !== 'presence.self'` ou statut hors enum ; `presenceErrorText(e)` → `null` pour `ApiError` 401, `NETWORK_TEXT` pour `NetworkError`, sinon « Une erreur est survenue. Réessaie. » -- logique testable hors DOM.
- [x] `web/src/lib/presence.test.ts` (nouveau) -- couvrir `selfPresence` (trame valide, autre type, statut inconnu, `data` absent) et `presenceErrorText` (401, réseau, 500).
- [x] `web/src/components/friends-panel.ts` -- remplacer `DOT` par `presenceColor` importé ; rien d'autre -- une seule carte des couleurs.
- [x] `web/src/lib/live.ts` -- écouter aussi `pointermove` (`{ passive: true }`) et le retirer à l'arrêt ; `4003` navigue vers `/login?expired=1` -- mouvement = activité ; message de session expirée.
- [x] `web/src/lib/live.test.ts` -- le faux `window` enregistre ses écouteurs ; test : `pointermove` envoie une trame `activity`, un second dans les 60 s n'envoie rien, un troisième après 60 s envoie.
- [x] `web/src/components/home-page.ts` -- état `self: { chosen, effective } | null` lu par `selfPresence` dans `onFrame` (avant `homeFrameEffect`, qui reste) ; pastille sur l'avatar, texte de l'état effectif sous le pseudo, `<select>` de l'état choisi désactivé tant que `self` est `null` ou qu'un envoi est en vol ; voir Design Notes.

**Acceptance Criteria:**
- QUAND une trame `presence.self` arrive, le système doit afficher son `effective` en texte et en pastille, et son `chosen` dans le `<select>`.
- QUAND l'utilisateur choisit un état, le système doit envoyer un seul `PUT /me/presence` à la fois.
- QUAND l'utilisateur bouge le pointeur, tape ou clique, le système doit envoyer `activity` au plus une fois par 60 s.

## Design Notes

Couleurs consolidées dans `lib/presence.ts` : `friends-panel` et `home-page` les partagent. Les deux composants gardent leurs propres balises.

`<select>` : lier chaque option par `.selected=${live(p === chosen)}` (`lit/directives/live.js`). Un `.value` sur le `<select>` s'applique avant le rendu des options, et un `?selected` ne suit plus après un choix de l'utilisateur. `live` remet aussi la valeur après un échec, au rendu déclenché par `this.error`.

Bloc `.me` : une seule ligne, comme avant. Le `<select>` vit dans `.pick`, juste après `.me` : la ligne de `.me` (environ 192 px) n'a pas la place d'une deuxième rangée en `flex-wrap`.

```html
<div class="me">
  <div class="av">L<span class="sdot" aria-hidden="true" style="background:var(--warn)"></span></div>
  <div class="who"><div class="name">lea.k</div><div class="eff" role="status">Absent</div></div>
  <a …>Mon compte</a> <button …>Déconnexion</button>
</div>
<label class="pick">Mon état <select aria-label="Choisir mon état">…</select></label>
```

Après `204`, `self = { chosen: s, effective: s }` : le clic sur le `<select>` vient d'envoyer `activity`. La trame suivante confirme.

## Verification

**Commands:**
- `cd web && npm test` -- expected: tous les tests verts, dont `presence.test.ts` et le test `pointermove` de `live.test.ts`.
- `cd web && npm run build` -- expected: `tsc --noEmit` puis `vite build` sans erreur.

**Manual checks (if no CLI):**
- Pile `compose` avec `IDLE_AFTER_SECONDS=30` : choisir « Ne pas déranger » l'affiche ; 30 s sans saisie affichent « Absent » ; un mouvement rétablit « En ligne » ; un changement de mot de passe depuis un autre navigateur renvoie à `/login` avec le message.

## Implementation Notes

- Fichiers touchés : `web/src/lib/api.ts`, `web/src/lib/presence.ts` (nouveau), `web/src/lib/presence.test.ts` (nouveau), `web/src/lib/live.ts`, `web/src/lib/live.test.ts`, `web/src/lib/api.test.ts`, `web/src/components/friends-panel.ts`, `web/src/components/home-page.ts`. `settings-page.ts` et `dm-view.ts` restent intacts.
- L'audit de la matrice a ajouté quatre tests : `setPresence` (URL, méthode, corps), `presenceColor`, `pointermove` avec la socket fermée, et la fermeture `4003` vers `/login?expired=1` sans nouvel essai.
- `live.test.ts` active `mock.timers` sur `Date` (`now: 1_000_000`), pour que le premier `activity` passe le filtre de 60 s.
- `graphify` est absent du shell : `graphify update .` n'a pas tourné.
- La vérification manuelle avec la pile `compose` n'a pas été jouée.

## Plan Change Log

## Review Triage Log

Passe 1 (lentille `quick`, plus une lecture du diff par la session principale) : high 0, medium 0, low 2, false 1, maybe-false 0.

| Verdict | Route | Constat | Preuve |
|---|---|---|---|
| false | rejeté | `choose()` écrase par `{chosen: s, effective: s}` une trame `away` arrivée pendant le `PUT`. | Choisir passe par `pointerdown` ou `keydown`, qui envoie `activity`, ou bien un `activity` est parti moins de 60 s plus tôt. `gateway` ne passe `away` qu'après 300 s sans `activity` (`presence.rs:86`) : aucune trame `away` ne peut arriver pendant le `PUT`. |
| low | rejeté | `choose()`, le verrou et le retour du `<select>` n'ont aucun test. | C'est un manque de test, pas un défaut observé. Le client n'a pas d'outil de test DOM, et le plan interdit toute dépendance npm. Extraire la transition ajouterait de la structure : le coût dépasse le risque. La vérification manuelle couvre le cas. |
| low | patch | `flex-wrap` sur `.me` fait passer « Déconnexion » à la ligne (environ 192 px de place, environ 208 px demandés). | Corrigé : `.me` revient sur une seule ligne, et `.pick` est placé après `.me`. Design Notes alignées sur la correction. |
