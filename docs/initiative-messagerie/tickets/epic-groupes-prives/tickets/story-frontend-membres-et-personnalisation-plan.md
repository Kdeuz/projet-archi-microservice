---
title: 'Frontend : membres et personnalisation'
type: feature
ticket: '8'
created: '2026-12-14'
status: built
baseline_revision: '5d2c9762a2c5ce69b38d32e46342b03247640353'
route: full
route_source: pinned
risk: low
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/DESIGN.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/EXPERIENCE.md
  - docs/initiative-messagerie/tickets/epic-groupes-prives/tickets/story-frontend-groupe-et-discussion-plan.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E03-REQ-08, E03-REQ-09, E03-REQ-13, E03-REQ-14, E03-REQ-17, E03-REQ-18, E03-REQ-20, E03-REQ-21, E03-REQ-24, E03-REQ-25, E03-REQ-40

**Problem:** Les routes de membres et de personnalisation de `core` et `media` (stories 3.3 et 3.4) existent, mais l'écran de groupe de 3.7 ne les appelle pas : personne ne voit les membres, ne règle un pseudo, ne quitte, n'exclut, ni ne personnalise un groupe.

**Approach:** Un bouton « Membres » dans l'en-tête de `dm-view` (groupe seul) bascule vers un nouveau `group-panel` : liste des membres avec pseudo et présence, actions de membre et d'admin, réglages du groupe. La photo s'affiche dans l'en-tête, le fond derrière la liste des messages. Décisions de l'utilisateur, 2026-12-14 : rendu le soir même, périmètre minimal ; pas d'étape d'affinage ; écrans selon DESIGN.md et EXPERIENCE.md de E01 ; aucun commit par l'agent.

## Boundaries & Constraints

**Always:** `contract.yaml` de E03 fait foi : routes, `types`, `limits`, `websocket`, `client_rules`. Règles d'écran de 3.7 : tutoiement, `role="alert"` pour une erreur, `role="status"` pour une info, un seul bouton `accent` à l'écran, couleur jamais seule. Le serveur juge droits, amitié et taille ; le client masque les actions interdites et affiche le refus.

**Never:** aucune modification de `web/src/components/settings-page.ts` (story 1.6, coéquipier en parallèle), de `web/src/lib/router.ts`, de `web/Caddyfile`, du backend ou d'un contrat. Pas de journal d'audit à l'écran (epic-droits-et-moderation-manuelle). Pas d'icône de groupe dans la colonne latérale. Aucune dépendance d'exécution autre que `lit`.

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E03-REQ-40 | Liste | « Membres » ; `presence.updated` | une ligne par membre : pseudo, sinon nom de compte ; nom de compte en gris si pseudo ; « admin » ; libellé de présence (`presenceLabel`) mis à jour sans recharge | `presence` nul : « Présence inconnue » |
| E03-REQ-08 | Ajout | admin, ou `add_policy` `all_members` ; un ami hors membres choisi | `POST …/members` ; liste rechargée | `member_add_refused`, `already_member`, `space_full`, `permission_denied` : texte propre ; 10 membres : formulaire masqué, « Le groupe est complet (10 membres). » |
| E03-REQ-09 | Réglage d'ajout | admin ; « Seul l'admin ajoute » / « Tout membre ajoute » | `PATCH /groups/{id}` `add_policy` | `permission_denied` |
| E03-REQ-13 | Nom | admin ; champ nom, « Enregistrer » | `PATCH /spaces/{id}` `name` ; rogné vide → `null` (titre = noms des membres) | `validation_failed` : « 100 caractères au plus. » |
| E03-REQ-14 | Photo, fond | admin ; fichier choisi, ou « Retirer » | contrôle local (JPEG ou PNG ; 2 Mo photo, 5 Mo fond) ; billet → `POST` des octets à `upload_url` → `PATCH /spaces/{id}` `icon_file_id` ou `background_file_id` ; « Retirer » : `null`. Photo dans l'en-tête, fond derrière les messages, `GET /api/media/space-images/{file_id}` | contrôle local : aucune requête ; `413`, `415`, `ticket_invalid` : texte propre |
| E03-REQ-17 | Mon pseudo | tout membre, sur sa ligne | `prompt` ; `PUT …/members/{me}/nickname` ; rogné vide → `null` | `validation_failed` : « 32 caractères au plus. » |
| E03-REQ-18 | Pseudo d'autrui | admin, sur la ligne d'un membre | même appel pour ce membre | `permission_denied` |
| E03-REQ-21 | Exclure | admin, ligne d'un autre membre, `confirm` | `DELETE …/members/{user_id}` | `404` : « Ce membre n'est plus dans le groupe. » |
| E03-REQ-24 | Transfert | admin, « Nommer admin », `confirm` | `PUT /groups/{id}/admin` ; actions d'admin masquées ensuite | `permission_denied` |
| E03-REQ-20, E03-REQ-25 | Quitter | « Quitter le groupe », `confirm` ; admin avec d'autres membres : choix du successeur, défaut « le plus ancien membre » | `DELETE …/members/me[?successor_id=]` ; retour à l'accueil, groupe ôté de la liste | réseau : texte de 3.7 |
| — | « Vu par N » | membre parti ou exclu | ne compte que les membres actuels (note de 3.7 sur l'entrée 8) | — |

</frozen-after-approval>

## Code Map

- `web/src/lib/api.ts` -- `raw` sérialise tout corps en JSON : à étendre pour un `Blob` envoyé tel quel. `call`, `CORE`, types `Space`, `Member`, `Presence`. Appels de groupe en fin de fichier (`createGroup` … `removeMessage`).
- `web/src/lib/group.ts` -- `display`, `memberName`, `groupTitle`, `seenBy` (sans filtre de membres), `groupErrorText` (textes de création), `homeFrameEffect` (recharge `all` sur `space.*`, `member.*`, `presence.self` ; rien sur `presence.updated`).
- `web/src/lib/friends.ts` -- `presenceLabel`, `NETWORK_TEXT`. `web/src/lib/dm.ts` -- `messageErrorText` (`permission_denied`, `429`).
- `web/src/components/dm-view.ts` -- `GroupInfo { space, members, markers }` ; en-tête `Retour` + `h2` ; `row` appelle `seenBy(this.markers, m)` ; `willUpdate` remet l'état à zéro au changement de `conversationId`. Garder intacts `catchUp`, `merge`, clé d'envoi, trames.
- `web/src/components/home-page.ts` -- `onFrame` → `homeFrameEffect` ; `loadAll` (groupes puis conversations) ; `groupInfo()` ; `renderOpen()` écoute `close-dm`.
- `web/src/components/group-form.ts` -- modèle de formulaire (`text-field`, `sending`, `alert err`). `web/src/components/text-field.ts` -- champ réutilisable (`field-input`).
- `web/src/lib/api.test.ts` (`setFetch`, `json`, `problem`), `web/src/lib/group.test.ts` (`mem`, `space`) -- harnais à suivre.
- Backend, lecture seule : `services/core/src/members.rs:35` (routes membres), `services/core/src/spaces.rs:28` (`/groups`, `/spaces`, billets), `services/core/src/settings.rs:50` (PATCH sans champ → `422`). `presence.updated` : `{ user_id, status }`. `media` `POST /files` : octets bruts, type lu aux octets magiques, réponse `{ file_id }`.
- `graphify` absent : graphe ni lu ni mis à jour.

## Tasks & Acceptance

**Execution:**
- [x] `web/src/lib/api.ts` -- `raw` envoie un `Blob` sans JSON ; `setAddPolicy`, `transferAdmin`, `updateSpace(spaceId, patch)`, `imageTicket(spaceId, slot)`, `uploadImage(url, blob)` (sans renouvellement), `addMember`, `excludeMember`, `leaveSpace(spaceId, successorId?)`, `setNickname(spaceId, userId, nickname)`, `spaceImageUrl(fileId)` -- client du contrat.
- [x] `web/src/lib/group.ts` -- `seenBy` reçoit un `Set` facultatif d'ids de membres ; `panelErrorText(e)` ; `imageCheck(file, slot)` ; `cleanText(raw)` (rogné, vide → `null`) ; `applyPresence(groups, userId, status)` ; `canAdd(space, myId)` ; `addCandidates(friends, members)` -- règles testables.
- [x] `web/src/components/group-panel.ts` -- nouveau : propriétés `group`, `myId` ; liste, actions, réglages et départ de la matrice ; amis chargés à l'ouverture ; succès : événement `group-changed` (`detail.left` vrai après un départ) ; « Ajouter » seul bouton `accent` -- écran des membres.
- [x] `web/src/components/dm-view.ts` -- bouton « Membres » / « Discussion » dans l'en-tête si groupe ; `group-panel` à la place de la liste et du formulaire ; photo dans l'en-tête ; fond sur `.list` ; `seenBy` filtré sur `group.members` ; panneau refermé au changement de conversation -- branchement.
- [x] `web/src/components/home-page.ts` -- `presence.updated` → `applyPresence` ; `@group-changed` sur `dm-view` : `left` → `open = null`, puis `loadAll()` -- état partagé.
- [x] `web/src/lib/api.test.ts`, `web/src/lib/group.test.ts` -- URL, méthode et corps de chaque nouvel appel (corps `Blob` intact) ; chaque cas des nouvelles fonctions pures, dont `seenBy` avec un membre parti -- tests.

**Acceptance Criteria:**
- WHEN l'admin renomme le groupe, the client of every member shall show the new title without reload.
- WHEN l'admin pose une photo puis un fond, the client of every member shall show both without reload.
- WHEN B règle son pseudo, the clients of A and C shall show it in the member list and above B's messages without reload.
- WHEN l'admin exclut C, the client of C shall leave the group and drop it from the list.
- WHEN l'admin quitte le groupe sans choisir de successeur, the oldest remaining member shall see the admin actions.
- WHILE `add_policy` vaut `admin_only`, the client of a non-admin member shall hide the add form.

## Implementation Notes

- Audit de la matrice : deux écarts corrigés avant relecture. `validation_failed` affichait un texte générique ; `panelErrorText(e, invalid?)` rend maintenant « 32 caractères au plus. » pour le pseudo et « 100 caractères au plus. » pour le nom, et `nickname()` refuse localement plus de 32 caractères. Au retour du panneau, `.list` ne défilait pas : `lastId` est remis à `''` au clic.
- Lignes de matrice couvertes par les tests d'appels (`api.test.ts`) et de fonctions pures (`group.test.ts`). Le rendu de `group-panel` reste un contrôle manuel, faute de DOM sous `node --test` (même règle qu'en 3.7).
- Vérification : 61 tests verts, `tsc` et `vite build` sans erreur, dans `node:24-alpine`. Le contrôle manuel à trois navigateurs n'est pas joué.
- Aucun commit : l'utilisateur les fait lui-même.

## Plan Change Log

## Review Triage Log

Pass 1 (lens `quick`) : high 0, medium 1, low 3, false 4, maybe-false 0 ; 1 reporté (antérieur).

| Finding | Verdict | Route | Evidence / action |
|---|---|---|---|
| `dm-view.ts` `read()` : panneau ouvert, un `message.created` est marqué lu alors que la liste n'est pas affichée | medium | patch | Réel : `updated()` et `focus` appellent `read()` sans regarder `panel`. Retour immédiat si `this.panel`. |
| `group-panel.ts` `leave()` : `422 validation_failed` (successeur parti) montre le texte de longueur | low | patch | Réel, contrat ligne `DELETE …/members/me`. Texte `invalid` propre passé à `act`. |
| `group-panel.ts` `connectedCallback` : échec de `friends()` avalé, « Aucun ami à ajouter. » affiché | low | patch | Réel. Erreur posée par `panelErrorText`, sauf 401. |
| `group-panel.ts` `saveName()` : refus local laisse « Nom enregistré. » | low | patch | Réel. `info` vidé dans la branche. |
| `group.ts` `panelErrorText` : tout 404 devient « Ce membre n'est plus dans le groupe. » | low | reject | Réel mais rare : un 404 hors exclusion veut dire que l'acteur n'est plus membre, et `space.removed` ferme la vue. La correction ajoute un paramètre par action. |
| `group-panel.ts` `act` + `uploadImage` sans renouvellement : un 401 de `media` reste muet | false | reject | `media` ne rend jamais 401 à l'envoi : tout défaut de billet donne `403 ticket_invalid` (`crates/common/src/ticket.rs:184`) ; Caddy ne filtre pas `/api/media`. |
| `group.test.ts` `imageCheck` : bornes exactes non testées | false | reject | Aucun défaut : le code compare par `>` aux maxima du contrat. |
| `home-page.ts` : retour anticipé sur `presence.updated` non testé | false | reject | Aucun défaut : `homeFrameEffect('presence.updated')` rend déjà `reload: null`. |
| `group-panel.ts` : `Entrée` dans le champ nom n'envoie pas le formulaire | low | defer | Réel mais antérieur : l'`<input>` de `text-field` est dans son shadow DOM, sans formulaire propriétaire, dans chaque formulaire. Inscrit dans `docs/deferred-work.md`. |

## Design Notes

**Panneau dans `dm-view`, pas dans `home-page`.** Monter un autre composant à la place de `dm-view` le démonterait et perdrait messages et V. `dm-view` garde son état et rend `group-panel` à la place de `.list`, de l'indicateur et du formulaire ; l'en-tête reste.

**Mise à jour par recharge.** Les trames `space.updated`, `member.updated` et `member.left` relancent déjà `loadAll` dans `home-page`, qui recalcule `group`. Le panneau n'a pas d'état de membres propre ; il émet `group-changed` après chaque succès pour ne pas dépendre de la socket. Seule `presence.updated` se fusionne sans recharge :

```ts
export const applyPresence = (groups: G[], userId: string, status: Presence | null): G[] =>
  groups.map((g) => ({ ...g, members: g.members.map((m) => (m.user_id === userId ? { ...m, presence: status } : m)) }));
```

**Saisie courte.** Pseudo par `prompt` et action risquée par `confirm`, comme l'édition et le retrait de 3.7. Nom du groupe par `text-field`.

**Image.** Trois appels en chaîne dans le panneau : `imageTicket` → `uploadImage(ticket.upload_url, file)` → `updateSpace`. `uploadImage` passe `retry = false` : le billet authentifie, pas le cookie.

## Verification

**Commands:**
- `cd web && docker run --rm -v "$PWD":/src -v /src/node_modules -w /src node:24-alpine sh -c "npm ci && npm test && npm run build"` -- expected: tests verts, `tsc` et `vite build` sans erreur (l'hôte n'a qu'un Node 22 Windows, voir le plan de 3.7).

**Manual checks (if no CLI):**
- Trois navigateurs sur `http://localhost:8080`, A admin d'un groupe avec B et C : chaque ligne de la matrice, et les critères d'acceptation ci-dessus.
