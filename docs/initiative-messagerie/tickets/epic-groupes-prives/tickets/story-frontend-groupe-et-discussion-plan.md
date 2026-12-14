---
title: 'Frontend : groupe et discussion'
type: feature
ticket: '7'
created: '2026-12-14'
status: built
baseline_revision: 'a0f17fd596dc0522d7a53316906f425cfa31a3c3'
route: full
route_source: pinned
risk: medium
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/DESIGN.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/EXPERIENCE.md
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/tickets/story-frontend-mp-en-temps-reel-plan.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E03-REQ-01, E03-REQ-12, E03-REQ-27, E03-REQ-31, E03-REQ-32, E03-REQ-33, E03-REQ-34

**Problem:** Les routes de groupe de `core` (stories 3.1 et 3.2) existent, mais le client Lit ne les appelle pas : personne ne crée ni n'ouvre un groupe.

**Approach:** Une liste « Groupes » dans l'accueil, un formulaire `group-form` pour créer un groupe, et `dm-view` réutilisé pour la discussion : une propriété `group` y ajoute noms d'auteurs, « Vu par N », « en train d'écrire » et retrait par l'admin. Décisions de l'utilisateur, 2026-12-14 : rendu le lendemain, périmètre minimal ; dépendance E02-8 ignorée ; pas d'`ux-epic` E03, écrans selon DESIGN.md et EXPERIENCE.md de E01 ; aucun commit par l'agent.

## Boundaries & Constraints

**Always:** les `contract.yaml` de E03 et de E02 font foi : routes, `types`, `websocket`, `limits`, `client_rules`. Règles d'écran de 2.6 et 2.7 : tutoiement, `role="alert"` pour une erreur, `role="status"` pour une info, un seul bouton `accent` à l'écran, couleur jamais seule. Le serveur juge amitié, taille et rôle ; le client affiche son refus.

**Never:** membres, pseudo, présence, départ, exclusion, nom, photo, fond, réglage d'ajout (story 3.8) ; « vu » et saisie dans un MP (story 2.8). Aucun changement de backend, de contrat, de `web/Caddyfile` ni de `web/src/lib/router.ts`. Aucune dépendance d'exécution autre que `lit`.

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E03-REQ-01 | Créer | « Nouveau groupe » ; 1 à 9 amis cochés ; nom facultatif | `POST /groups` (nom rogné vide → `null`) ; listes rechargées, puis le groupe s'ouvre | `member_add_refused` : « Une des personnes choisies n'est plus ton amie. » ; `validation_failed` : « Vérifie le nom (100 caractères au plus) et le nombre d'amis (1 à 9). » ; réseau, `429` : textes de 2.7 |
| E03-REQ-01 | Bornes | 0 ou 9 amis cochés | 0 : « Créer le groupe » désactivé ; 9 : cases non cochées désactivées | — |
| E03-REQ-12 | Liste | accueil ; trames `presence.self`, `space.*`, `member.*` | « Groupes » : une ligne par espace de `GET /spaces` ; titre = `name`, sinon noms des autres membres ; aperçu du dernier message | aucun : « Aucun groupe. » |
| E03-REQ-27 | Discussion | groupe ouvert | règles de 2.7 inchangées ; nom au-dessus de chaque message d'autrui : `nickname`, sinon `username` ; auteur `null` : « Compte supprimé » ; hors membres : « Ancien membre » | textes de 2.7 |
| E03-REQ-31 | Lecture | groupe ouvert, onglet visible, V > dernière valeur envoyée | `PUT …/read-marker` avec V | échec muet |
| E03-REQ-31 | Vu par N | `read_markers` du résumé, puis `read_marker.updated` ; maximum gardé par membre | sous chaque message : « Vu par N », N = membres autres que l'auteur avec `last_read_seq ≥ seq` ; rien si N = 0 | — |
| E03-REQ-32 | Saisie | frappe dans le champ du groupe | trame `typing` au plus une fois par 3 s | socket fermée : rien |
| E03-REQ-32 | Indicateur | `typing.started` d'un autre membre | « lea est en train d'écrire… » ; plusieurs : « lea, tom sont en train d'écrire… » ; effacé après 5 s ou au `message.created` de ce membre | — |
| E03-REQ-33, E03-REQ-34 | Retrait | admin ; message d'autrui ni supprimé ni retiré ; `confirm` | `POST …/removal` ; « Message retiré par l'admin » en italique, chez chacun par `message.updated` | `permission_denied` : « Seul l'admin du groupe peut faire ça. » ; `message_deleted` : texte de 2.7 |
| E03-REQ-33 | Message retiré | `state: removed` | aucun bouton ; aperçu « Message retiré » | `message_removed` : « Ce message a été retiré. » |
| — | Exclu | `space.removed` du groupe ouvert | retour à l'accueil ; groupe ôté de la liste | — |

</frozen-after-approval>

## Code Map

- `web/src/components/dm-view.ts` -- écran à étendre : trames dans `connectedCallback`, remise à zéro dans `willUpdate`, défilement dans `updated`, `catchUp`, `run`, `erase` (marquage local `last_change_seq + 1`), `row`. Garder `peerName` comme titre et l'événement `close-dm`.
- `web/src/lib/live.ts` -- `ws` est local à `startLive` : rien n'envoie de trame client hors `activity`.
- `web/src/lib/api.ts` -- `call`, `conv(id)`, `CORE`. `Message.state` sans `removed` ; `Conversation.peer` obligatoire, sans `space_id` ni `read_markers`.
- `web/src/lib/dm.ts` -- `previewText` rend « Message supprimé » pour un retiré ; `messageErrorText` ; `dmConversations` filtre déjà `kind === 'dm'`.
- `web/src/components/home-page.ts` -- `loadDms` et `loadSeq` ; `open: { conversationId, peerName }` ; `.side` liste les MP ; `.feed` montre `dm-view` ou `friends-panel`.
- `web/src/components/text-field.ts` -- champ avec libellé, aide, erreur, `field-input` : pour le nom du groupe.
- `web/src/lib/friends.ts` -- `NETWORK_TEXT`, `requestErrorText` (texte du `429`).
- `services/core/src/conversations.rs:320` -- résumé de groupe : `space_id`, `read_markers` de chaque membre (0 par défaut), pas de `peer`.
- `services/core/src/signals.rs:47` -- `read_marker.updated` livré à chaque membre, soi compris ; `typing.started` aux autres membres seuls.
- `services/core/src/spaces.rs:112` -- nom rogné vide : `422 validation_failed`.
- `web/src/lib/live.test.ts` -- harnais `FakeWS`, `withFakes`. `web/src/lib/api.test.ts` -- `setFetch`, `json`, `problem`.
- `graphify` absent : graphe ni lu ni mis à jour.

## Tasks & Acceptance

**Execution:**
- [x] `web/src/lib/api.ts` -- types `ReadMarker`, `Space`, `Member` (contrat E03, `types`) ; `Message.state` reçoit `removed` ; `Conversation` : `peer` facultatif, `space_id?`, `read_markers` ; `createGroup(memberIds, name)`, `spaces()`, `spaceMembers(spaceId)`, `markRead(id, seq)`, `removeMessage(id, messageId)` -- client des groupes.
- [x] `web/src/lib/live.ts` -- `sendFrame(type, data)` : écrit sur la socket courante si elle est ouverte, sinon rien -- trame `typing`.
- [x] `web/src/lib/dm.ts` -- `previewText` : `removed` → « Message retiré » ; `messageErrorText` : `permission_denied`, `message_removed` -- textes communs.
- [x] `web/src/lib/group.ts` -- fonctions pures `memberName(members, authorId)`, `groupTitle(space, members, myId)`, `seenBy(markers, message)`, `typingText(names)`, `groupErrorText(e)` -- règles testables.
- [x] `web/src/components/group-form.ts` -- nom facultatif (`text-field`), une case par ami (`friends()`), bornes, « Créer le groupe » seul bouton `accent`, « Annuler » ; succès : événement `open-group` (`detail` : la `Space`) ; annulation : `close-dm` -- création.
- [x] `web/src/components/dm-view.ts` -- propriété `group: { space, members, markers } | null` ; noms d'auteurs, « Vu par N », lecture, saisie, indicateur, « Retirer » ; MP identique quand `group` vaut `null` -- discussion de groupe.
- [x] `web/src/components/home-page.ts` -- `loadGroups` ; liste « Groupes » et lien « Nouveau groupe » dans `.side` ; `open` reçoit `spaceId?` ; `group` de `dm-view` recalculé à chaque rendu ; fermeture sur `space.removed` -- branchement.
- [x] `web/src/lib/api.test.ts`, `web/src/lib/dm.test.ts`, `web/src/lib/group.test.ts`, `web/src/lib/live.test.ts` -- URL, méthode et corps de chaque nouvel appel ; chaque cas de `group.ts` et des nouveaux textes ; `sendFrame` écrit sur une socket ouverte et se tait sinon -- tests.

**Acceptance Criteria:**
- WHEN A crée un groupe avec B et C, the clients of B and C shall list it without reload.
- WHEN B envoie un message dans le groupe, the clients of A and C shall show it under B's name without reload.
- WHEN A et C ont ouvert le groupe après ce message, the client of B shall show « Vu par 2 » under it without reload.
- WHILE C tape dans le groupe, the clients of A and B shall show « c est en train d'écrire… », and shall clear it at most 5 s after C stops.
- WHEN l'admin retire un message de B, the client of every member shall show « Message retiré par l'admin » in its place.

## Implementation Notes

- Audit de la matrice : six règles quittent les composants pour des fonctions pures testées de `group.ts` : `pickState` (bornes), `readDue` (lecture), `typingDue` (3 s), `activeTypers` (5 s), `bumpMarker` (maximum des positions), `homeFrameEffect` (recharges et fermeture sur `space.removed`). Le branchement dans les composants reste un contrôle manuel, faute de DOM sous `node --test`.
- Node : l'hôte n'a qu'un Node Windows 22.16, sans `URLPattern` (`router.ts`) ni `.ts` sans drapeau. Tests et build se jouent dans `node:24-alpine`, l'image du `web/Dockerfile` : `docker run --rm -v "$PWD":/src -v /src/node_modules -w /src node:24-alpine sh -c "npm ci && npm test && npm run build"` depuis `web/`.
- Vérification : 48 tests verts, `tsc` et `vite build` sans erreur, `web` reconstruit par `compose`. Le contrôle manuel à trois navigateurs n'est pas joué.
- Aucun commit : l'utilisateur les fait lui-même.

## Plan Change Log

## Review Triage Log

Pass 1 (lens `quick`) : high 0, medium 1, low 4, false 3, maybe-false 0.

| Finding | Verdict | Route | Evidence / action |
|---|---|---|---|
| `group-form.ts` `submit` : `sending` repasse à `false` dès `open-group`, pendant que `home-page.openGroup` attend `loadAll()` ; un second clic crée un deuxième groupe | medium | patch | Réel : le formulaire reste affiché, bouton actif, pendant trois requêtes au moins. `sending` ne revient à `false` qu'après un échec. |
| `group.ts` `memberName` : un membre présent sans `username` ni `nickname` s'affiche « Ancien membre » | low | patch | Réel : `display(m) \|\| 'Ancien membre'`. Rendu « Compte supprimé » ; cas ajouté au test. |
| `group.ts` `groupTitle` : `username` avant `nickname`, à l'inverse de `memberName` | low | patch | Réel : une même personne porte deux noms entre la liste et les messages. `display(m)` partout ; le test attend « Tommy ». |
| `home-page.ts` `groupInfo` : si `spaces()` échoue juste après la création, le groupe s'ouvre sans `group` (titre vide, ni noms ni « Vu par ») | low | reject | Réel mais rare : il faut un échec réseau entre `201` et la recharge, et la trame `space.updated` relance `loadAll`. La correction ajoute des branches. |
| `dm-view.ts` `seenBy` : la `Map` des positions garde un membre parti tant que le groupe reste ouvert | low | reject | Réel : `bumpMarker` n'ôte rien. Départ et exclusion n'existent pas encore dans l'écran (story 3.8) ; la correction ajoute un paramètre. Note posée sur l'entrée 8. |
| `dm-view.ts` `row` : « Vu par N » s'affiche sous un message retiré | false | reject | La matrice ne l'exclut pas ; le compte reste exact. |
| `home-page.ts` `loadGroups` : un `spaceMembers` par groupe à chaque recharge | false | reject | Choix des Design Notes ; les déclencheurs (`presence.self`, `space.*`, `member.*`) sont rares, `presence.updated` n'en est pas. |
| Plan, Design Notes « Listes » : « avec `GET /spaces` » au lieu de `/spaces/{space_id}/members` ; `group.test.ts` sans cas `seenBy` à auteur `null` | false | reject | Aucun défaut de code : le code appelle la route du contrat, et `seenBy` compte bien chaque lecteur quand l'auteur est `null`. |

## Design Notes

**`dm-view` étendu, pas copié.** La logique de 2.7 (V, `merge`, `catchUp`, clé d'envoi) est le code le plus délicat du client ; une copie la doublerait. Nom du composant, `peerName` et `close-dm` restent : les renommer toucherait 2.7 pour rien.

**État du groupe.** `home-page` recalcule `group` à chaque rendu depuis sa liste de groupes et le résumé de la conversation. `dm-view` fusionne `group.markers` et les trames `read_marker.updated` dans une `Map<user_id, last_read_seq>` qui garde le maximum, vidée au changement de `conversationId`. Admin : `space.group.admin_id === myId`.

```ts
export const seenBy = (markers: Map<string, number>, m: Message) =>
  [...markers].filter(([u, s]) => u !== m.author_id && s >= m.seq).length;
```

**Lecture.** `markRead` part de `updated()` et du `focus` : groupe ouvert, `document.visibilityState === 'visible'`, V supérieur à la dernière valeur envoyée. V suffit : le serveur borne au `seq` courant.

**Saisie.** `Map<user_id, échéance>` ; chaque `typing.started` arme un `setTimeout` de 5 s qui appelle `requestUpdate` ; le rendu écarte les échéances passées.

**Listes.** Les membres de chaque groupe se chargent avec `GET /spaces` : un `name` nul exige leurs noms, et `dm-view` en a besoin. Un échec de `spaceMembers` laisse une liste vide. Les groupes se rechargent sur `presence.self`, `space.*` et `member.*` : d'abord les groupes, puis les conversations (`client_rules`). Les conversations gardent leur recharge sur les trames de message. Après `open-group`, `home-page` recharge, puis ouvre le groupe.

## Verification

**Commands:**
- `cd web && npm test && npm run build` -- expected: tests verts, `tsc` et `vite build` sans erreur.
- `docker compose -f compose.yaml -f compose.dev.yaml up -d --build web` -- expected: `web` redémarre ; `curl -s http://localhost:8080/ | grep -c app-root` vaut au moins 1.

**Manual checks (if no CLI):**
- Trois navigateurs sur `http://localhost:8080`, B et C amis de A, B et C non amis : A crée le groupe ; B et C le voient ; B écrit, A et C voient son nom ; « Vu par 2 » chez B ; C tape, A et B voient l'indicateur ; A retire le message de B, chacun voit « Message retiré par l'admin ».
