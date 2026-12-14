---
title: 'Frontend : « vu », « en train d''écrire » et compte supprimé'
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
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/DESIGN.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/EXPERIENCE.md
  - docs/initiative-messagerie/tickets/epic-groupes-prives/tickets/story-frontend-groupe-et-discussion-plan.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E02-REQ-33, E02-REQ-35, E02-REQ-36, E02-REQ-37, E02-REQ-39

**Problem:** `core` livre positions de lecture et saisie dans les MP (story 2.3) et anonymise l'auteur d'un compte supprimé (story 2.4). Le client ne s'en sert que dans les groupes (story 3.7) : un MP n'affiche ni « vu », ni « en train d'écrire », ni « Utilisateur supprimé ».

**Approach:** Ouvrir aux MP la mécanique de groupe déjà dans `dm-view` : envoi de la position, `read_marker.updated`, trame `typing`, `typing.started`. Un MP affiche « Vu » sous le dernier message lu de l'utilisateur, « tom est en train d'écrire… », et « Utilisateur supprimé » au-dessus d'un message à `author_id` nul. Code simple ; à besoin égal, le plus court gagne (décision du 2026-12-14, story 2.7). Décision de l'utilisateur, 2026-12-14 : « Utilisateur supprimé » remplace « Compte supprimé » partout dans le client, par une constante partagée, groupes de 3.7 et panneau d'amis de 2.6 compris.

## Boundaries & Constraints

**Always:** `contract.yaml` de E02 fait foi : `PUT /read-marker`, `read_markers`, trames `read_marker.updated`, `typing.started`, `typing`, `limits` (`typing_min_interval_seconds: 3`, `typing_display_seconds: 5`). Arch-epic : « vu » sous le dernier message de A dont `seq ≤ last_read_seq` de B ; « Utilisateur supprimé » pour un `author_id` nul. Règles d'écran de 2.6 et 2.7 : tutoiement, `role="status"` pour une info, couleur jamais seule. Le serveur filtre amitié et accès ; le client affiche ce qu'il reçoit.

**Never:** changement de backend, de contrat, de `web/Caddyfile` ou de `web/src/lib/router.ts`. Membres, départ, exclusion de groupe (story 3.8, note posée sur son entrée). Compteurs de non-lus (E08). Avatars (story 1.6). Dépendance d'exécution autre que `lit`. Comportement de groupe de 3.7 changé (« Vu par N », noms, retrait), hors le libellé.

## I/O & Edge-Case Matrix

A et B amis, MP ouvert chez A ; « position de B » = maximum de ses `last_read_seq` reçus.

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E02-REQ-33 | Lecture | MP ouvert chez B, onglet visible, V > dernière valeur envoyée | `PUT …/read-marker` avec V | échec muet |
| E02-REQ-33 | « Vu » | `read_markers` du résumé, puis `read_marker.updated` de B | « Vu » sous le dernier message de A dont `seq ≤` position de B ; un seul par MP ; rien sans position | — |
| E02-REQ-33 | Recul | trame de B plus petite que sa position | « Vu » ne bouge pas (maximum gardé) | — |
| E02-REQ-35 | Saisie | B tape dans le champ du MP | trame `typing` au plus une fois par 3 s | socket fermée : rien |
| E02-REQ-35 | Indicateur | `typing.started` de B | « tom est en train d'écrire… » (`peerName`) sous la liste | — |
| E02-REQ-36 | Fin 5 s | aucune trame de B pendant 5 s | indicateur effacé | — |
| E02-REQ-37 | Fin par message | `message.created` de B | indicateur effacé | — |
| E02-REQ-39 | Compte supprimé | message de MP à `author_id` nul | « Utilisateur supprimé » au-dessus du message | — |
| E02-REQ-39 | Libellé unique | `peer.username`, `username` d'ami, auteur de groupe nuls | « Utilisateur supprimé » : liste et titre des MP, panneau d'amis, formulaire et messages de groupe | — |
| — | Groupe | groupe ouvert | comportement de 3.7 inchangé, hors le libellé | — |

</frozen-after-approval>

## Code Map

- `web/src/components/dm-view.ts` -- tout le travail d'écran. Garde `this.group &&` dans `onFrame` (`read_marker.updated`, `typing.started`, effacement au `message.created`) ; garde `if (!this.group) return` dans `typed()` ; `readDue(!!this.group, …)` dans `read` ; `willUpdate` lit `this.group.markers` ; `typingNames()` passe par `memberName` ; `.typing` rendu seulement si `group` ; `row()` : auteur et « Vu par N » seulement si `group`. Réutiliser `markers` (`Map`), `bump`, `typers`, `lastTypingSent`, `lastRead`, la remise à zéro de `willUpdate`.
- `web/src/lib/group.ts` -- `readDue(isGroup, visible, v, lastRead)`, `GroupInfo` (dans `dm-view.ts`) porte `markers`. `seenBy`, `bumpMarker`, `typingDue`, `activeTypers`, `typingText` : réutiliser tels quels.
- `web/src/components/home-page.ts` -- `groupInfo()` calcule `markers` depuis `this.convs` pour les seuls groupes ; `renderOpen()` passe `.group`. `this.convs` se recharge déjà aux trames de message.
- `web/src/lib/dm.ts` -- module des règles pures de MP ; y ajouter la règle « vu ».
- `web/src/lib/api.ts:203` -- `Conversation.read_markers?: ReadMarker[]`, `markRead(id, seq)` : existent.
- `web/src/lib/live.ts:21` -- `sendFrame(type, data)` : existe.
- `web/src/lib/group.test.ts:56`, `web/src/lib/dm.test.ts` -- harnais `node --test`.
- Libellé « Compte supprimé » à remplacer : `home-page.ts:174-175` (liste et titre du MP), `friends-panel.ts:154`, `group-form.ts:91`, `group.ts:9,11` (`memberName`), `group.test.ts:14-15`. `group.ts` importe déjà de `dm.ts`.
- Node 24 sur l'hôte ; `web/node_modules` absent du worktree : `npm ci` d'abord. `graphify` absent : graphe ni lu ni mis à jour.

## Tasks & Acceptance

**Execution:**
- [x] `web/src/lib/dm.ts` -- `DELETED_USER = 'Utilisateur supprimé'` ; `seenId(messages, markers, myId)` : id du dernier message de `myId` dont `seq ≤` plus grande position d'un autre utilisateur, sinon `null` -- libellé unique, règle « vu » testable.
- [x] `web/src/lib/group.ts`, `web/src/components/friends-panel.ts`, `web/src/components/group-form.ts` -- `DELETED_USER` à la place de « Compte supprimé » -- un terme par concept.
- [x] `web/src/lib/group.ts` -- `readDue(visible, v, lastRead)` sans `isGroup` -- lecture commune.
- [x] `web/src/components/dm-view.ts` -- propriété `markers: ReadMarker[]` (ôtée de `GroupInfo`), fusionnée dans `this.markers` à chaque changement ; gardes `group` levées pour lecture, positions, saisie, indicateur ; nom du tapeur = `peerName` en MP ; « Vu » sous `seenId` en MP ; ligne d'auteur « Utilisateur supprimé » en MP pour `author_id` nul -- écran.
- [x] `web/src/components/home-page.ts` -- `.markers` = `read_markers` de la conversation ouverte, MP ou groupe ; `groupInfo()` sans `markers` ; `DELETED_USER` pour `peer.username` nul -- branchement.
- [x] `web/src/lib/dm.test.ts`, `web/src/lib/group.test.ts` -- `seenId` (aucune position, position avant le premier message, message d'autrui ignoré, dernier retenu, ma propre position ignorée) ; `readDue` nouvelle signature ; `memberName` attend « Utilisateur supprimé » -- tests.

**Acceptance Criteria:**
- WHEN B lit le MP, the client of A shall show « Vu » under A's last message read by B without reload.
- WHILE B tape dans le MP, the client of A shall show « tom est en train d'écrire… », and shall clear it at most 5 s after B stops or when B's message arrives.
- WHEN A supprime son compte, the client of B shall show « Utilisateur supprimé » above A's messages after reload.
- WHEN a group is open, the client shall show « Vu par N », author names and the typing indicator as in story 3.7.

## Implementation Notes

- `authorLabel` (`web/src/lib/group.ts`) porte la règle de la ligne d'auteur (groupe, MP à `author_id` nul) : testée en `node --test`. L'effacement de l'indicateur au `message.created` (`typers.delete`) reste dans `dm-view.ts` : contrôle manuel, faute de DOM sous `node --test`.

## Plan Change Log

## Review Triage Log

Pass 1 (lens `quick`) : high 0, medium 0, low 0, false 2, maybe-false 0.

| Finding | Verdict | Route | Evidence / action |
|---|---|---|---|
| `dm-view.ts` `read` : dans un MP d'ex-ami ou de compte supprimé, le serveur refuse `PUT /read-marker`, et `read()` le renvoie à chaque rendu | false | reject | Le serveur ne refuse pas : `contract.yaml:69-70` rend `204` sans amitié, et `services/core/src/signals.rs:87-95` traite un pair supprimé (`access.pair()` à `None`) sans erreur. Seul un échec réseau ou `5xx` relance au rendu suivant : c'est le comportement des groupes de 3.7, et la matrice demande un échec muet. |
| « Compte supprimé » peut rester hors des lieux listés par le plan | false | reject | `grep -rn "Compte supprimé" web/src` ne rend rien. |

## Design Notes

**Étendre, pas copier.** Comme 3.7 : `dm-view` reste l'écran unique. Les signaux deviennent communs ; seuls trois rendus diffèrent selon `group` : nom du tapeur, ligne d'auteur, « Vu » contre « Vu par N ». Les positions sortent de `GroupInfo` vers une propriété `markers` : une seule source pour les deux sortes de conversation.

```ts
export function seenId(messages: Message[], markers: Map<string, number>, myId: string): string | null {
  const peer = Math.max(-1, ...[...markers].filter(([u]) => u !== myId).map(([, s]) => s));
  return messages.findLast((m) => m.author_id === myId && m.seq <= peer)?.id ?? null;
}
```

**« Vu » littéral.** Dernier message de A, quel que soit son état : un message supprimé peut porter « Vu ». Un ex-ami garde sa dernière position connue : le serveur n'en livre plus, le client ne l'efface pas.

**Saisie en MP.** La trame part même vers un ex-ami ou un compte supprimé : `core` la jette (AD-32). Pas de garde côté client.

## Verification

**Commands:**
- `cd web && npm ci && npm test && npm run build` -- expected: tests verts, `tsc` et `vite build` sans erreur.
- `docker compose -f compose.yaml -f compose.dev.yaml up -d --build web` -- expected: `web` redémarre ; `curl -s http://localhost:8080/ | grep -c app-root` vaut au moins 1.

**Manual checks (if no CLI):**
- Deux navigateurs, A et B amis : scénario `verify` de la story (« vu », saisie effacée après 5 s ou au message, « Utilisateur supprimé » au rechargement).
- Un groupe à trois : « Vu par N », noms et indicateur comme avant.
