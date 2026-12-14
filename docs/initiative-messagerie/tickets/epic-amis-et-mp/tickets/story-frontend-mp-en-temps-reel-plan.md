---
title: 'Frontend : MP en temps réel'
type: feature
ticket: '7'
created: '2026-12-14'
status: built
baseline_revision: '7ab0b084b9e09150750ca2b359f9731c6b8d00c4'
route: full
route_source: pinned
risk: high
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/DESIGN.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/EXPERIENCE.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E02-REQ-18, E02-REQ-19, E02-REQ-20, E02-REQ-21, E02-REQ-22, E02-REQ-23, E02-REQ-24, E02-REQ-25, E02-REQ-26, E02-REQ-27, E02-REQ-28, E02-REQ-29, E02-REQ-30, E02-REQ-31, E02-REQ-43, OKR-1

**Problem:** L'API de MP de `core` (story 2) existe, mais le client Lit ne l'appelle pas. Deux amis ne peuvent pas s'écrire.

**Approach:** Un bouton « Message » sur chaque ami ouvre le MP. La colonne « Messages » de l'accueil liste les MP. Un composant `dm-view` remplace le panneau d'amis : historique, envoi, édition, suppression, trames en direct, rattrapage par `/changes`. Un module `probe.ts` mesure la latence de livraison. Décision de l'utilisateur, 2026-12-14 : code simple et facile à comprendre ; à besoin égal, la solution la plus courte gagne.

## Boundaries & Constraints

**Always:** `contract.yaml` de E02 fait foi : routes MP de `http.core`, `types.message`, `websocket`, `limits`, `client_rules`. Règles d'écran de la story 2.6 : DESIGN.md et EXPERIENCE.md de E01, tutoiement, `role="alert"` pour une erreur, `role="status"` pour une info, un seul bouton `accent` à l'écran, couleur jamais seule. Le serveur juge longueur, amitié et auteur ; le client affiche son refus.

**Never:** « vu », `PUT /read-marker`, `typing`, texte « Utilisateur supprimé » (story 2.8) ; groupes (story 3.7) ; avatars (story 1.6). Aucun changement de backend, de `contract.yaml`, de `web/Caddyfile` ni de `web/src/lib/router.ts`. Aucune dépendance d'exécution autre que `lit`.

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E02-REQ-18, E02-REQ-19 | Ouvrir un MP | bouton « Message » d'un ami | `POST /dms`, puis `dm-view` sur `conversation_id` | erreur : texte d'action de 2.6, listes rechargées |
| E02-REQ-31 | Liste des MP | accueil chargé | colonne « Messages » : un MP par ligne (`kind: dm` seul), pseudo de l'interlocuteur, aperçu du dernier message ; clic : ouvre le MP | aucun MP : « Aucune conversation. » |
| E02-REQ-29 | Historique | ouverture ; « Messages plus anciens » | dernière page (50), `seq` croissant ; page suivante par `before_seq` = plus petit `seq` chargé ; bouton masqué après une page de moins de 50 | échec : `role="alert"` et « Réessayer » |
| E02-REQ-21 | Envoi | texte non vide ; `Entrée` ou « Envoyer » | `POST …/messages` avec `Idempotency-Key` ; message affiché ; champ vidé | — |
| E02-REQ-24 | Envoi rejoué | `NetworkError` à l'envoi | texte gardé ; l'envoi suivant réutilise la même clé | « Connexion impossible. Vérifie ton réseau et réessaie. » |
| E02-REQ-22, E02-REQ-23 | Contenu refusé | espaces seuls ; 2 001 caractères | « Envoyer » désactivé si le texte n'a que des espaces ; texte gardé | `message_empty` : « Ton message est vide. » ; `message_too_long` : « Ton message dépasse 2 000 caractères. » |
| E02-REQ-20 | Ex-ami | amitié `removed` | MP toujours lisible, dans la liste et dans la vue | `403 dm_refused` : « Vous n'êtes plus amis : tu ne peux plus écrire ici. » |
| E02-REQ-25, E02-REQ-26, E02-REQ-27, E02-REQ-28 | Éditer, supprimer | ses propres messages non supprimés, seuls à porter les boutons | « Modifier » (`prompt`), « Supprimer » (`confirm`) ; édité : « (modifié) » ; supprimé : « Message supprimé » en italique | `not_author`, `message_deleted` : « Ce message ne peut plus être modifié. » |
| E02-REQ-21, E02-REQ-25, E02-REQ-26 | Trame | `message.created` ou `message.updated` du MP ouvert, `seq` S, dernier vu V | S ≤ V : ignorée ; S = V + 1 : appliquée, V = S ; S > V + 1 : rattrapage | — |
| E02-REQ-30 | Rattrapage | trou, `presence.self` (reconnexion), retour du focus, toutes les 60 s | `GET …/changes?after_seq=V` ; messages fusionnés ; V = `seq` rendu ; `reset: true` : dernière page rechargée | échec : silence, le déclencheur suivant réessaie |
| E02-REQ-43, OKR-1 | Sonde | `message.created` d'un autre auteur, tout MP | un sur dix : latence = heure locale corrigée − `created_at` ; lot de 50 au plus, une fois par minute au plus | échec ou `429` : lot abandonné en silence |
| — | Quota | `429` | « Trop de tentatives. Réessaie dans N s. » | — |

</frozen-after-approval>

## Code Map

- `web/src/lib/api.ts` -- `raw` et `call` n'acceptent pas d'en-tête : ajouter `headers` optionnel pour `Idempotency-Key`. Réutiliser `CORE`, `ApiError`, `NetworkError` et le renouvellement de `call`.
- `web/src/lib/live.ts` -- `onFrame(listener)` ; `presence.self` marque une connexion prête. Ne pas modifier.
- `web/src/lib/friends.ts` -- `NETWORK_TEXT`, `requestErrorText` (texte du `429`). Réutiliser.
- `web/src/components/friends-panel.ts` -- `btn(key, label, fn)` et `act()` ; ligne d'ami dans `friendList.map`. Seul ajout : un bouton.
- `web/src/components/home-page.ts` -- `.side` : « Messages », puis « Aucune conversation. » ; `.feed` : titre et `<friends-panel>` ; `startLive` dans `connectedCallback`, arrêt dans `disconnectedCallback` et `out()`.
- `web/src/components/app-root.ts` -- `sync()` lit `me()` mais ne passe que `username` : passer aussi `id`.
- `web/src/styles/shared.ts` -- `.btn`, `.btn.ghost`, `.alert`, `.link`, `.spin`.
- `services/core/src/conversations.rs:251` -- `GET /conversations` rend aussi les groupes (`kind: group`, E03) : le client filtre `kind === 'dm'`. `peer.username` nul : afficher « Compte supprimé », comme `friends-panel`.
- `services/core/src/lib.rs:34` -- dates `YYYY-MM-DDTHH:MM:SS.mmmZ`, lues par `Date.parse`.
- `web/src/lib/api.test.ts` -- harnais `setFetch`, `json`, `problem` ; `node --test`.
- Fins de ligne LF (`.gitattributes`). Node 24 est installé sur l'hôte. `graphify` est absent : graphe ni lu ni mis à jour.

## Tasks & Acceptance

**Execution:**
- [x] `web/src/lib/api.ts` -- `headers` optionnel dans `raw` et `call` ; types `Message` et `Conversation` (contrat `types`) ; `openDm(userId)`, `conversations()`, `messagesPage(id, beforeSeq?)`, `changes(id, afterSeq)`, `sendMessage(id, content, key)`, `editMessage(id, messageId, content)`, `deleteMessage(id, messageId)`, `serverClock()`, `sendLatencySamples(samples)` -- client MP de `core`.
- [x] `web/src/lib/dm.ts` -- fonctions pures : `seqAction(v, s)` → `'ignore' | 'apply' | 'resync'` ; `merge(list, incoming)` ; `dmConversations(list)` ; `previewText(message)` ; `messageErrorText(e)` -- règles testables.
- [x] `web/src/lib/probe.ts` -- `bestOffset(trials)`, `latencyMs(createdAt, now, offset)`, `startProbe(myId)` → arrêt : écart mesuré à chaque `presence.self` (trois `GET /clock`), un `message.created` d'autrui sur dix mis en file (50 au plus), file envoyée toutes les 60 s -- sonde OKR-1.
- [x] `web/src/components/dm-view.ts` -- propriétés `conversationId`, `peerName`, `myId` ; « Retour » émet `close-dm` ; historique, « Messages plus anciens », envoi, édition, suppression, trames, rattrapage ; défile en bas à l'ouverture et à chaque nouveau message ; « Envoyer » seul bouton `accent` -- écran du MP.
- [x] `web/src/components/friends-panel.ts` -- bouton « Message » par ami : `openDm`, puis événement `open-dm` (`bubbles`, `composed`, `detail: { conversationId, peerName }`) -- passage vers un MP.
- [x] `web/src/components/app-root.ts`, `web/src/components/home-page.ts` -- `userId` passé à `home-page` ; liste des MP dans `.side`, rechargée à l'ouverture, à `open-dm` et aux trames `presence.self`, `message.created`, `message.updated` ; `.feed` montre `dm-view` ou le panneau d'amis ; `startProbe` démarré et arrêté avec `startLive` -- branchement.
- [x] `web/src/lib/api.test.ts`, `web/src/lib/dm.test.ts`, `web/src/lib/probe.test.ts` -- URL, méthode, corps et en-tête de chaque nouvel appel ; chaque cas de `seqAction` et de `messageErrorText` ; `merge` (ajout, remplacement, état plus ancien ignoré, ordre) ; `bestOffset`, `latencyMs` -- tests.

**Acceptance Criteria:**
- WHEN A envoie un message dans leur MP, the client of B shall show it in the open MP without reload.
- WHEN A édite puis supprime ce message, the client of B shall show « (modifié) », then « Message supprimé ».
- WHEN the WebSocket of B comes back after two messages were sent, the client of B shall show both messages in `seq` order.
- WHILE a MP is open, the client shall call `/changes` at least once every 60 s.
- WHEN B a reçu au moins dix messages d'autrui et qu'une minute passe, `core` shall hold rows in `latency_samples` (OKR-1).

## Implementation Notes

- Suppression : après `204`, `dm-view` marque le message supprimé localement (`last_change_seq` + 1) ; la trame `message.updated` le remplace.
- `dm-view` : la méthode `remove` est renommée `erase` (conflit avec `HTMLElement.remove`).
- `dm-view` : `loadLast()` appelle `catchUp()` une fois après un chargement réussi (`/changes` à l'ouverture) ; `catchUp` en `reset` appelle `loadLast(false)`, sans boucle.
- `probe.test.ts` : test de `startProbe` avec `FakeWS` et `setFetch`, minuteries simulées ; `startProbe` inchangé.
- Vérification : `npm test` (35 tests) et `npm run build` verts. `docker compose … up -d --build web` non joué : le `verificateur` ne démarre pas de conteneur, et `web` tournait déjà. Les lignes de la matrice qui vivent dans les composants (clé gardée, « Messages plus anciens », liste vide, bouton désactivé, `reset`) n'ont pas de test unitaire, faute de DOM sous `node --test` : elles relèvent des contrôles manuels.

## Plan Change Log

## Review Triage Log

Pass 1 (lens `quick`) : high 0, medium 0, low 5, false 1, maybe-false 0.

| Finding | Verdict | Route | Evidence / action |
|---|---|---|---|
| `dm-view.ts` `send` : après un `NetworkError`, un texte modifié repart avec l'ancienne clé ; si le premier envoi était commité, le serveur rend l'ancien message et le champ est vidé | low | patch | Réel : la clé ne dépend que de l'état `key`, et le contrat ne compare pas le contenu. Une saisie efface la clé : un texte changé est un nouveau message. |
| `dm-view.ts` `send` : le succès vide le champ, même ce qui a été tapé pendant la requête | low | patch | Réel : `this.text = ''` sans condition. Le champ ne se vide que s'il vaut encore le texte envoyé. |
| `dm-view.ts` `send` : un `5xx` efface la clé ; un renvoi peut doubler un message commité | low | patch | Réel, et contraire au plan (« effacée après un succès ou un autre refus ») : un `5xx` n'est pas un refus. La clé n'est effacée que sur un `4xx`. |
| `dm-view.ts` `onKey` : `Entrée` qui valide une composition IME envoie le message | low | patch | Réel : aucun test de `isComposing`. Ajouté à la condition. |
| `dm-view.ts` `catchUp` : une trame à trou reçue pendant le rechargement d'un `reset` est jetée jusqu'au déclencheur suivant | low | reject | Réel mais rare : le `reset` exige plus de 500 changements manqués, une trame `S = V + 1` reste appliquée pendant le chargement, et le rattrapage de 60 s couvre le reste. La correction ajoute un drapeau d'état. |
| `dm.ts` `messageErrorText` : un `429` sans `Retry-After` affiche « Réessaie dans 0 s. » | false | reject | Aucune route de MP ne rend `429` : le seul limiteur de `core` est `/latency-samples` (`services/core/src/probe.rs:47`), toujours avec `Retry-After`, et la sonde tait ses erreurs. |

## Design Notes

**Fusion insensible à l'ordre.** `merge` garde, par `id`, l'état au plus grand `last_change_seq`, puis trie par `seq`. V vaut `max(V, seq rendu)`. Réponses et trames peuvent donc arriver dans n'importe quel ordre : ni file ni verrou de rattrapage.

```ts
export function merge(list: Message[], incoming: Message[]): Message[] {
  const byId = new Map(list.map((m) => [m.id, m]));
  for (const m of incoming) {
    const old = byId.get(m.id);
    if (!old || m.last_change_seq >= old.last_change_seq) byId.set(m.id, m);
  }
  return [...byId.values()].sort((a, b) => a.seq - b.seq);
}
```

**Envoi.** La réponse `201` passe par `merge` mais ne touche pas V : la trame `message.created` du même message avance V. Sinon, un message de B encore en route serait sauté. Clé : `crypto.randomUUID()`, gardée après un `NetworkError`, effacée après un succès ou un autre refus. `Entrée` envoie, `Maj+Entrée` va à la ligne. Pas de `maxlength` : le refus de 2 001 caractères doit rester visible.

**Simplicité.** Édition par `prompt()`, suppression par `confirm()`, comme le retrait d'ami de 2.6. Le MP ouvert vit dans l'état de `home-page`, sans URL : un rechargement ramène à l'accueil. La liste des MP se recharge en entier ; un compteur de requêtes jette une réponse périmée. `friends-panel` garde sa propre recharge : pas de factorisation, il ne gagne qu'un bouton.

**Sonde.** Écart = heure serveur − milieu de l'aller-retour ; l'essai au plus court aller-retour gagne (AD-35). Aucun échantillon avant la première mesure.

## Verification

**Commands:**
- `cd web && npm test && npm run build` -- expected: tests verts, `tsc` et `vite build` sans erreur.
- `docker compose -f compose.yaml -f compose.dev.yaml up -d --build web` -- expected: `web` redémarre ; `curl -s http://localhost:8080/ | grep -c app-root` vaut au moins 1.

**Manual checks (if no CLI):**
- Deux navigateurs sur `http://localhost:8080`, A et B amis : A envoie, B voit en direct ; A édite puis supprime, B voit les deux changements.
- `docker compose stop gateway`, A envoie deux messages, `docker compose start gateway` : B voit les deux messages dans l'ordre après la reconnexion.
- Un message de 2 001 caractères affiche « Ton message dépasse 2 000 caractères. ».
- Après dix messages reçus et une minute : `docker compose exec postgres psql -U messagerie -d core -c 'SELECT count(*) FROM latency_samples'` rend plus de 0.
