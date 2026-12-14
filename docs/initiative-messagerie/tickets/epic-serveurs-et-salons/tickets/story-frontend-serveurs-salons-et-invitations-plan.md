---
title: 'Frontend : serveurs, salons et invitations'
type: feature
ticket: '7'
created: '2026-12-14'
status: built
baseline_revision: '8103125b27b3a71b104af2ccc61fe82de32b99a3'
route: full
route_source: pinned
risk: medium
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml
  - docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/DESIGN.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/EXPERIENCE.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E04-REQ-01, E04-REQ-04, E04-REQ-05, E04-REQ-11, E04-REQ-16, E04-REQ-21, E04-REQ-23, E04-REQ-24, E04-REQ-27

**Problem:** Les routes `/servers` et `/invites` de `core` (stories 4.1 et 4.2) existent, mais le client Lit ne les appelle pas : le rail « Serveurs » est vide, et un lien d'invitation n'ouvre rien.

**Approach:** Remplir le rail de `home-page.ts`, montrer les salons du serveur ouvert dans la colonne de gauche, ouvrir un salon dans `dm-view.ts` en mode salon, et ajouter un formulaire de création de serveur, un formulaire de lien et une route `/invite/<code>` qui fait rejoindre le serveur après connexion. Décision du porteur du produit (2026-12-14) : aucun `ux-epic` pour E04 ; les écrans suivent le `DESIGN.md` et l'`EXPERIENCE.md` de E01 (Open question de l'epic close). Périmètre minimal.

## Boundaries & Constraints

**Always:** INV-1 et INV-2 restent au backend : le client affiche le refus reçu, il ne cache rien qu'il croit interdit. Jetons de `DESIGN.md` ; un seul bouton primaire par écran ; erreur en texte avec `role="alert"`, info avec `role="status"` ; tutoiement. Aucun jeton lu : cookies httpOnly.

**Never:** Rien de la story 4.8 : catégories et salons créés, renommés, réordonnés ; trame `server.layout.updated` ; nom, photo, fond ; suppression du serveur ; transfert ; liste des membres ; pseudo ; départ. Ni liste ni révocation des liens (E04-REQ-28 à 30). Ni ajout direct d'un ami (E04-REQ-06). Ni « vu » dans un salon (AD-50). Aucun changement de backend. Aucun commit.

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E04-REQ-01 | Créer | « + » du rail ; nom rogné de 1 à 100 caractères | `POST /servers` ; le serveur entre au rail, s'ouvre, et son salon « général » s'ouvre | nom vide : bouton désactivé, aucune requête ; `validation_failed` : « Le nom doit faire 1 à 100 caractères. » ; `server_limit_reached` : « Tu es déjà dans 100 serveurs. » ; réseau : texte de 2.7 |
| E04-REQ-04 | Rail | accueil ; trames `space.*`, `member.*`, `presence.self` | un bouton par espace `kind = server` de `GET /spaces` : photo, sinon initiale du nom ; `aria-label` = nom ; serveur ouvert `aria-current="true"` ; bouton Accueil en tête, « + » en fin | aucun serveur : Accueil et « + » seuls |
| E04-REQ-05 | Salons | clic sur un serveur | `GET /servers/{id}/channels` et `GET /spaces/{id}/members` ; colonne : nom du serveur, « Inviter », salons hors catégorie, puis chaque catégorie (libellé) et ses salons, par `position` ; salon non lu (`seq > last_read_seq`) en gras ; le premier salon s'ouvre | échec : « Impossible de charger les salons. » et « Réessayer » ; aucun salon : « Aucun salon. » |
| E04-REQ-05 | Non-lus | `message.created` d'un salon du serveur ouvert ; `read_marker.updated` d'un salon | `seq` ou `last_read_seq` montent au maximum ; le gras suit | — |
| E04-REQ-11 | Discussion | salon ouvert | `dm-view` en mode salon : règles de 2.7 ; titre « # nom » ; nom d'auteur au-dessus des messages d'autrui (pseudo, sinon nom de compte) ; ni « Vu », ni « Vu par N », ni « Membres », ni « Retirer » | textes de 2.7 |
| E04-REQ-16 | Saisie | frappe dans un salon ; `typing.started` d'un membre | trame `typing` au plus une fois par 3 s ; « lea est en train d'écrire… » | — |
| E04-REQ-21 | Lien | « Inviter » ; durée (30 min, 1 h, 6 h, 12 h, 1 jour par défaut, 7 jours, Jamais) ; utilisations (Sans limite par défaut, 1, 5, 10, 25, 50, 100) | `POST /servers/{id}/invites` ; `<origine>/invite/<code>` dans un champ en lecture seule ; « Copier le lien » → « Lien copié. » | `validation_failed` : « Choix refusé. Réessaie. » ; `404` : « Ce serveur n'existe plus. » ; réseau |
| E04-REQ-23 | Aperçu | `/invite/<code>`, session ouverte | `GET /invites/{code}` ; carte : photo ou initiale, nom, « N membres », « Rejoindre le serveur » (« Ouvrir le serveur » si `is_member`) | chargement : spinner « Chargement… » |
| E04-REQ-24 | Entrée | « Rejoindre le serveur » | `POST /invites/{code}/accept` ; `201` ou `200` → `/` avec ce serveur ouvert | `space_full` : « Ce serveur est complet. » ; `server_limit_reached` : « Tu es déjà dans 100 serveurs. » ; réseau |
| E04-REQ-24 | Sans session | `/invite/<code>` sans session | code gardé en `localStorage`, `/login` ; à la première arrivée sur `/` connectée, même après inscription et activation dans un autre onglet, `/invite/<code>` s'ouvre, puis le code s'efface | jamais repris deux fois |
| E04-REQ-27 | Lien inactif | `410 invite_expired` à l'aperçu ou à l'entrée | un seul texte : « Ce lien a expiré ou n'est plus valide. » et « Retour à l'accueil » | — |
| E04-REQ-27 | Lien inconnu | `404`, ou code hors `^[A-Za-z0-9]{12}$` (sans appel) | « Ce lien d'invitation n'existe pas. » et « Retour à l'accueil » | — |
| E04-REQ-04 | Serveur retiré | `space.removed` du serveur ouvert | serveur fermé, salon fermé, rail rechargé | — |

</frozen-after-approval>

## Code Map

- `web/src/lib/api.ts` -- `call`, `CORE`, `sp()`, `spaceImageUrl` à réutiliser. `Space` (l. ~242) : `conversation_id: string | null`, ajouter `server?: { owner_id: string }`. `Member` : `is_owner?: boolean`.
- `web/src/lib/group.ts` -- `homeFrameEffect` (fermeture sur `space.removed`, recharge sur `space.*`/`member.*`), `memberName`, `typingText` : réutilisés tels quels.
- `web/src/lib/dm.ts`, `friends.ts` -- `messageErrorText`, `NETWORK_TEXT` : base des textes d'erreur.
- `web/src/lib/router.ts` -- `patterns`, `navigate(path, state)`. `router.test.ts` saute sans `URLPattern` (Node 24).
- `web/src/components/app-root.ts` -- `sync` : sonde `me()` pour `home`/`settings` ; `replaceState('/login')` si refus ; attribut `home`.
- `web/src/components/home-page.ts` -- rail l. ~221 (`<i></i><i></i>` factices) ; `loadGroups` filtre `kind === 'group'` ; `open` porte `spaceId` ; `renderOpen` passe `.group` à `dm-view` ; `creating` affiche `group-form`.
- `web/src/components/dm-view.ts` -- `group` sert aux noms d'auteur ; bouton « Membres » et `group-panel` (l. ~330) ; « Vu »/« Vu par » dans `row` ; « Retirer » déjà masqué sur un serveur (`group?.admin_id` absent).
- `web/src/components/group-form.ts`, `text-field.ts`, `auth-card.ts` -- modèles de formulaire et de carte.
- `web/Caddyfile` -- `try_files {path} /index.html` : `/invite/<code>` sert déjà le client. Ne pas toucher.
- `services/core/src/invites.rs`, `servers.rs`, `members.rs` (`list_members` accepte un serveur) -- lecture seule.

## Tasks & Acceptance

**Execution:**
- [x] `web/src/lib/api.ts` -- types `Category`, `Channel`, `ServerLayout`, `ChannelRead` (`conversation_id`, `seq`, `last_read_seq`), `Invite`, `InvitePreview` du contrat ; `createServer(name)`, `serverChannels(id)`, `createInvite(id, maxAgeSeconds, maxUses)`, `invitePreview(code)`, `acceptInvite(code)` -- appels du contrat.
- [x] `web/src/lib/server.ts` (nouveau) -- fonctions pures des Design Notes -- testables sans DOM.
- [x] `web/src/lib/server.test.ts` (nouveau) -- chaque fonction de `server.ts`, dont les cas limites de la matrice -- preuve hors navigateur.
- [x] `web/src/lib/router.ts`, `router.test.ts` -- route `invite`, motif `/invite/:code` -- route du lien.
- [x] `web/src/components/app-root.ts` -- route `invite` et code en attente (Design Notes) ; passe `history.state?.server` à `home-page` (`.openServerId`).
- [x] `web/src/components/invite-page.ts` (nouveau) -- carte d'aperçu et d'entrée (matrice E04-REQ-23, 24, 27).
- [x] `web/src/components/server-form.ts` (nouveau) -- nom, « Créer le serveur », « Annuler » ; émet `open-server` (`Space`) ; `sending` reste vrai après succès (leçon de 3.7).
- [x] `web/src/components/invite-form.ts` (nouveau) -- deux `<select>`, « Créer le lien », champ du lien, « Copier le lien » ; propriété `spaceId`.
- [x] `web/src/components/dm-view.ts` -- propriété booléenne `channel` : masque « Membres », « Vu », « Vu par N ».
- [x] `web/src/components/home-page.ts` -- rail, colonne du serveur, formulaires, trames (Design Notes).

**Acceptance Criteria:**
- E04-REQ-11: WHEN A et B, membres d'un serveur, ont le même salon ouvert et A envoie un message, the system shall l'afficher chez B sans recharger la page.
- E04-REQ-24: WHEN un compte sans session ouvre un lien, s'inscrit, active son compte et se connecte, the system shall lui montrer l'aperçu de ce lien puis le faire entrer d'un clic.
- WHEN `npm test`, `npm run typecheck` et `npm run build` tournent dans `web/`, the system shall les finir sans erreur.

## Implementation Notes

- `codeur` a écrit tout le plan. `npm test` (91 verts, dont 11 dans `server.test.ts` et `router.test.ts` avec la route `invite`), `npm run typecheck` et `npm run build` sont verts.
- Écart : dans `home-page`, l'espace ouvert vit dans un champ `selected`, à part de `server` (layout, lectures, membres). `server` est vide pendant le chargement et après un échec, alors que le nom et le bouton « Inviter » restent affichés.
- Ajouts dans `server.ts` : `inviteErrorText` (textes du formulaire de lien), `PENDING_KEY`, `INVITE_AGE_DEFAULT`, `INVITE_USES_DEFAULT`.
- Audit de la matrice : les fonctions pures couvrent les lignes E04-REQ-01 (textes), 04 (`initial`, `frameSpaceId`), 05 (`channelGroups`, `applyChannelFrame`), 21 (listes, `inviteUrl`, `inviteErrorText`), 24 (textes, code en attente), 27 (`inviteCode`, `invite_expired`). E04-REQ-16 garde les tests de `group.test.ts`. `web/` n'a aucun banc de test DOM : le rendu des composants (rail, mode salon de `dm-view`, carte d'aperçu, serveur retiré) n'a que les vérifications manuelles. Ajouter un banc DOM demande un paquet npm, donc une veille et un ADR : hors de cette story.
- `graphify` n'est pas installé : `graphify update .` n'a pas tourné.

## Plan Change Log

## Review Triage Log

Passe 1 (lentille `quick`) : high 0, medium 1, low 4, false 2.

| Constat | Verdict | Route | Preuve ou action |
|---|---|---|---|
| `home-page.ts` : un `message.created` de salon lance `GET /conversations`, qui ne liste aucun salon | medium | patch + defer | Vérifié : `homeFrameEffect` rend `convs` pour tout `message.created`, et la trame de `core` (`messages.rs` `publish`) ne porte ni `kind` ni `space_id`. Correctif : pas de recharge pour un salon du serveur ouvert. Le reste (salons des autres serveurs) demande un changement de backend, exclu par l'intent : reporté dans `docs/deferred-work.md`. |
| `home-page.ts` : une recharge du serveur par trame annule le premier chargement (premier salon non ouvert, erreur effacée) | low | patch | Vérifié : `loadServer(sel, false)` incrémente `serverSeq` ; le premier appel sort avant `openFirst()`, et `serverError` est remis à vide. Correctif : recharge seulement si `server` est chargé. |
| `home-page.ts` : `selected` garde l'ancien `Space` après `space.updated` | low | patch | Vérifié : `loadGroups` remplace `servers`, pas `selected`. Correctif d'une ligne : `selected` repris dans la nouvelle liste. |
| `app-root.ts` / `home-page.ts` : `history.state.server` rouvre le serveur après Accueil, puis un rechargement ou un retour | low | patch | Vérifié : rien n'efface l'état de l'entrée d'historique. Correctif : `replaceState` une fois `openServerId` consommé. |
| `invite-page.ts` : code perdu si la session expire sur la page d'invitation | low | reject | Réel mais rare : la sonde `me()` vient de réussir. Le correctif ajoute une branche. |
| `router.test.ts` : l'assertion `invite` ne tourne jamais | false | reject | Node v24.24.0 a `URLPattern` ; `verificateur` compte 91 tests passés, 0 sauté. L'absence de test DOM pour `app-root`, E04-REQ-11 et E04-REQ-24 est antérieure à la story : reportée dans `docs/deferred-work.md`. |
| Nouveaux fichiers en mode `100755` | false | reject | `core.fileMode=false` : `git add` enregistre un nouveau fichier en `100644` (vérifié dans un dépôt de test). |

## Design Notes

- **`server.ts`** : `INVITE_AGES` (`{ value: number | null, label }`, défaut `86400`) et `INVITE_USES` (défaut `null`) ; `inviteUrl(origin, code)` ; `inviteCode(pathname)` → code si `/invite/` suivi de 12 `[A-Za-z0-9]`, sinon `null` ; `channelGroups(layout)` → `[{ category: Category | null, channels }]`, hors catégorie d'abord (groupe omis s'il est vide), puis catégories par `position`, salons par `position` ; `applyChannelFrame(reads, frame)` → nouveau tableau, `seq` ou `last_read_seq` au maximum, même tableau si rien ne change ; `frameSpaceId(data)` → `space_id ?? space.space_id ?? member.space_id` ; `initial(name)` → première lettre en capitale, `?` si vide ; `serverErrorText(e)` → textes de la matrice, sinon `messageErrorText` ; `savePendingInvite(store, code)`, `takePendingInvite(store)` sur la clé `racconnect.invite` (lu puis effacé), `store` injecté pour les tests.
- **`app-root`** : route `invite` sondée comme `home`. Refus → `savePendingInvite(localStorage, code)`, `replaceState('/login')`. Sur `home` connecté : `takePendingInvite` non nul → `replaceState('/invite/<code>')`, route `invite`. `localStorage` plutôt que `sessionStorage` : l'activation s'ouvre dans un autre onglet.
- **`invite-page`** : code invalide → texte 404 sans appel. Entrée réussie → `navigate('/', { server: space.space_id })`.
- **`home-page`** : un seul `spaces()` alimente `groups` (inchangé) et `servers` (sans membres). État `server: { space, layout, reads, members } | null`, chargé à l'ouverture avec garde de séquence. Ouvrir un salon : `open = { conversationId, peerName: '# ' + nom, spaceId, channel: true }` ; `renderOpen` passe `.group=${{ space, members }}`, `?channel`, `.markers=${[]}`. Trames, avant `homeFrameEffect` : `space.removed` du serveur ouvert → `server = null` ; `space.updated`/`member.updated` du serveur ouvert (`frameSpaceId`) → recharge layout et membres sans changer de salon ; `message.created`, `read_marker.updated` → `applyChannelFrame`. `openServerId` : ouvert après le premier `loadAll`. Rail : boutons 48 px, `border-radius: 16px` ; Accueil `✉` sur `accent`, `aria-label="Messages privés"` ; serveur ouvert : `box-shadow: 0 0 0 2px var(--accent)`. Un seul panneau de contenu à la fois : `creating`, `creatingServer`, `inviting`, `open`.
- **Répétition** : `server-form` copie la forme de `group-form` ; pas de composant commun pour deux formulaires.

## Verification

**Commands:**
- `cd web && npm test` -- expected: tous verts, dont `server.test.ts`.
- `cd web && npm run typecheck` -- expected: aucune erreur.
- `cd web && npm run build` -- expected: build Vite réussi.

**Manual checks (if no CLI):**
- Pile `compose` : A crée « Projet », écrit dans « # général » ; A crée un lien 1 utilisation ; B, déconnecté, l'ouvre, se connecte, rejoint ; A et B discutent et voient « en train d'écrire » ; C ouvre le même lien et lit « Ce lien a expiré ou n'est plus valide. »
