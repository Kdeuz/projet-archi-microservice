---
title: 'Frontend : pseudo et avatar'
type: feature
ticket: '6'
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
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/DESIGN.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/EXPERIENCE.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E01-REQ-05, E01-REQ-24, E01-REQ-25, E01-REQ-26, E01-REQ-27

**Problem:** L'API de la story 1.5 permet de changer de pseudo (`PATCH /me`) et d'envoyer un avatar (billet d'`identity`, puis `POST /api/media/files`). Mais le client n'a aucun écran pour ça. Il n'affiche aucune image d'avatar : l'accueil montre une initiale, et les stories 2.6 et 2.7 ont renvoyé l'affichage des avatars à cette story.

**Approach:** Ajouter une section « Profil » en tête de la page `/settings` (story 1.4), avec le pseudo et l'avatar. Un composant `<user-avatar>` affiche `/api/media/avatars/{file_id}`, ou l'avatar par défaut, un fichier statique de `web/` (arch-epic, flux Avatar). Il remplace l'initiale de l'accueil et s'ajoute aux lignes d'amis et de MP.

## Boundaries & Constraints

**Always:** `contract.yaml` fait foi pour les routes, les codes et `limits.avatar_max_bytes` (2 097 152) et `avatar_types` (JPEG, PNG). Le serveur juge le type réel par les octets ; le client affiche son refus. Le ton et les rôles d'alerte suivent EXPERIENCE.md, comme la story 1.4. Avatars ronds (`{rounded.full}` de DESIGN.md), avec `alt` vide, car le pseudo est écrit à côté.

**Never:** présence (story 1.8) ; export et suppression (1.11) ; groupes (stories 3.7 et 3.8, en cours chez une collègue) : aucun avatar dans les écrans de groupe. Pas de recadrage ni de redimensionnement d'image. Aucune modification du backend, de `contract.yaml`, de `web/Caddyfile` ni du routeur. Aucune dépendance npm ajoutée.

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E01-REQ-27 | Pas d'avatar | `avatar_file_id: null` (soi, un ami, l'interlocuteur d'un MP) | Avatar par défaut : barre `.me` de l'accueil, « Mon compte », lignes d'amis, lignes de MP | Image d'avatar en erreur (`404`, `401`) : avatar par défaut |
| E01-REQ-25 | Avatar accepté | JPEG ou PNG de 2 Mio au plus | `POST /me/avatar-upload-tickets` (`201`), puis envoi du fichier brut à `upload_url` (`201 { file_id }`) ; « Mon compte » montre aussitôt le nouvel avatar ; « Avatar changé. » | `403 ticket_invalid` : « Une erreur est survenue. Réessaie. » ; le prochain essai demande un nouveau billet |
| E01-REQ-26 | Trop lourd | Fichier de plus de 2 097 152 octets | « L'image dépasse 2 Mo. », aucune requête | `413 file_too_large` du serveur : même texte |
| E01-REQ-26 | Mauvais type | PDF renommé `.png` | `415 unsupported_type` : « Seules les images JPEG et PNG sont acceptées. » | — |
| E01-REQ-24 | Changement de pseudo | Pseudo conforme ; `PATCH /me` → `200` | « Pseudo changé. » ; le champ et l'accueil montrent le nouveau pseudo | Pseudo hors règle : erreur sous le champ, aucune requête ; `422 invalid_username` : même erreur |
| E01-REQ-05 | Pseudo pris | `409 username_taken` | « Ce pseudo est déjà pris. » sous le champ, saisie gardée | — |
| E01-REQ-24, E01-REQ-25 | Session perdue | Renouvellement refusé | `/login`, comme la story 1.4 | — |

</frozen-after-approval>

## Code Map

- `web/src/lib/api.ts` -- `raw` sérialise en JSON : ajouter `uploadFile(url, file: Blob)` qui envoie le corps brut par `doFetch` (`credentials: 'same-origin'`, sans `Content-Type` JSON), `NetworkError` sur exception, `toError` sur refus, et rend `{ file_id }`. Ajouter `changeUsername(username)` → `PATCH /me` (avec renouvellement, rend `Me`), `avatarTicket()` → `POST /me/avatar-upload-tickets` (avec renouvellement), `avatarUrl(fileId)` → `/api/media/avatars/<id encodé>` ou `/avatar-defaut.svg`. Placer ces ajouts dans le bloc `identity`, après les appels de la 1.4.
- `web/src/lib/validation.ts` -- ajouter `AVATAR_MAX_BYTES = 2097152` et `avatarSizeError(size)`. `usernameError` existe : à réutiliser.
- `web/public/avatar-defaut.svg` (nouveau) -- avatar par défaut : silhouette sur fond `--surface`, couleurs de DESIGN.md.
- `web/src/components/user-avatar.ts` (nouveau) -- `fileId: string | null`, `size` (px) ; `<img>` rond sur `avatarUrl(fileId)` ; `@error` : bascule sur l'avatar par défaut.
- `web/src/components/settings-page.ts` -- section « Profil » au-dessus de l'e-mail : `<user-avatar>` 72 px, `<input type="file" accept="image/png,image/jpeg">` derrière un bouton « Changer d'avatar », champ pseudo et bouton « Enregistrer le pseudo ». Propriétés `username`, `avatarFileId` en plus d'`email`. Reprendre `fail()` et `focusMessage()` existants, mais `fail()` doit savoir quel champ porte l'erreur : `409 username_taken` et `422 invalid_username` vont au champ pseudo, `email_taken` et l'autre `422` au champ e-mail. Ses deux `querySelector<TextField>('text-field')` visent aujourd'hui le premier champ, qui deviendrait le pseudo : cibler `text-field[name=...]`.
- `web/src/components/app-root.ts:50-57` -- la sonde `me()` garde aussi `avatar_file_id` : `@state() avatarFileId`. Dans `render()` (l. 85-88), passer `username` et `avatarFileId` à `settings-page`, et `avatarFileId` à `home-page`.
- `web/src/components/home-page.ts` -- propriété `avatarFileId`. Barre `.me` (l. 182-184) : `<user-avatar>` à la place de l'initiale `.av`. Ligne de MP (l. 174-175) : `<user-avatar .fileId=${c.peer?.avatar_file_id ?? null}>` devant le pseudo ; `peer` est optionnel (compte supprimé). Les lignes de groupe (l. 179-180) ne changent pas. Retirer la règle CSS `.av` (l. 27) devenue inutile.
- `web/src/components/friends-panel.ts:198-199` -- ligne d'ami : `<user-avatar .fileId=${f.avatar_file_id}>` devant `.who`.
- `web/src/lib/api.test.ts`, `web/src/lib/validation.test.ts` -- harnais `setFetch`, `problem`, `json` ; `node --test`.

## Tasks & Acceptance

**Execution:**
- [x] `web/src/lib/api.ts`, `web/src/lib/api.test.ts` -- `changeUsername`, `avatarTicket`, `uploadFile`, `avatarUrl` ; tests : chemin, méthode et corps de `PATCH /me`, renouvellement sur `401` pour les deux appels `/me*`, `uploadFile` envoie le `Blob` tel quel sans `Content-Type` JSON, ne renouvelle pas sur `401`, lit `413` et `415` ; `avatarUrl` avec et sans identifiant.
- [x] `web/src/lib/validation.ts`, `web/src/lib/validation.test.ts` -- `AVATAR_MAX_BYTES`, `avatarSizeError` ; tests à 2 097 152 et 2 097 153 octets.
- [x] `web/public/avatar-defaut.svg`, `web/src/components/user-avatar.ts` -- image par défaut et composant.
- [x] `web/src/components/settings-page.ts`, `web/src/components/app-root.ts` -- section « Profil » ; données de la sonde transmises.
- [x] `web/src/components/home-page.ts`, `web/src/components/friends-panel.ts` -- avatars dans la barre `.me`, les lignes de MP et les lignes d'amis.

**Acceptance Criteria:**
- E01-REQ-25: WHEN « Mon compte » reçoit `201` de l'envoi, le client shall afficher le nouvel avatar sans recharger la page.
- E01-REQ-27: WHEN l'image d'un avatar ne se charge pas, le client shall afficher l'avatar par défaut à sa place.
- E01-REQ-24: WHEN l'utilisateur revient à l'accueil après un changement de pseudo, l'accueil shall afficher le nouveau pseudo.
- E01-REQ-26: IF le fichier choisi dépasse 2 097 152 octets, THEN le client shall afficher « L'image dépasse 2 Mo. » sans envoyer de requête.
- E01-REQ-26: IF l'envoi reçoit `415 unsupported_type`, THEN le client shall afficher « Seules les images JPEG et PNG sont acceptées. ».
- E01-REQ-05: IF `PATCH /me` reçoit `409 username_taken`, THEN le client shall afficher « Ce pseudo est déjà pris. » sous le champ pseudo et garder la saisie.

## Implementation Notes

- Audit de la matrice : chaque ligne a un test de `web/src/lib/` (`api.test.ts`, `validation.test.ts`) au niveau de l'appel ou de la règle. Le texte affiché par `settings-page` et la bascule `@error` de `<user-avatar>` n'ont pas de test automatique : `web/` n'a pas de harnais DOM, et le plan interdit toute dépendance npm. Les contrôles manuels les couvrent.
- Correctif après lecture du diff : `fail()` ne donne le focus à l'alerte d'avatar que pour une erreur d'avatar.

## Plan Change Log

## Review Triage Log

| Lens | Location | Claim | Verdict | Route | Evidence |
|---|---|---|---|---|---|
| quick | `web/src/components/user-avatar.ts` | `failed` ne revient pas à faux après une erreur passagère | low | rejected | La matrice (E01-REQ-27) veut l'avatar par défaut sur erreur d'image. `media` écrit le fichier et son enregistrement avant le `201` (`services/media/src/routes.rs:95-121`) : pas de `404` juste après l'envoi. Seule une coupure réseau y mène, et la vue suivante recrée le composant. Un nouvel essai ajouterait de la logique. |
| quick | `web/src/components/settings-page.ts` `fail()` | Le texte de `422 invalid_username` diffère de `usernameError` | low | rejected | Le client et le serveur appliquent les mêmes bornes de `contract.yaml` ; un `422` suppose qu'elles divergent. L'erreur s'affiche bien sous le champ. `usernameError` rendrait `null` ici : il faudrait une branche de plus pour un cas inatteignable. |
| quick | `web/src/components/settings-page.ts` `fail()` | `avatarSizeError(Infinity)!` détourne la validation | false | rejected | Aucun défaut : le texte du `413` vient de la même source que le contrôle local, comme le veut la matrice. |
| quick | `web/src/components/settings-page.ts` `willUpdate` | Une nouvelle sonde `me()` écrase la saisie du pseudo | false | rejected | `sync` ne tourne qu'à la navigation (`navigate` émet `popstate`, `web/src/lib/router.ts:31-33`), qui remplace `settings-page`. Lit ne signale `username` changé que si la valeur diffère ; elle ne change pas pendant la saisie. |
| quick | `web/src/lib/api.test.ts` « uploadFile : Blob brut » | L'assertion sur `Content-Type` ne peut pas échouer | false | rejected | Elle échoue si `uploadFile` ajoute un en-tête `Content-Type`, la régression que le plan vise (« sans `Content-Type` JSON »). Le type du `Blob` posé par le navigateur est voulu. |
| quick | `web/src/components/settings-page.ts` `pickAvatar` | Un nouveau billet à chaque essai | false | rejected | Le relecteur le confirme conforme ; aucun défaut. |

## Design Notes

- **Avatar asynchrone.** `media` rend le `file_id` tout de suite, mais `identity` ne l'enregistre qu'à réception de `media.file.stored`, en moins de 2 s (story 1.5). « Mon compte » affiche donc le `file_id` rendu par l'envoi, sans attendre `GET /me`. L'accueil relit `GET /me` à chaque retour sur `/`. Un retour en moins de 2 s peut montrer l'ancien avatar jusqu'au retour suivant, et c'est accepté.
- **Un billet par essai.** Le billet dure 5 min et ne sert qu'une fois : chaque choix de fichier demande un nouveau billet, puis envoie. Rien n'est gardé entre deux essais.
- **Contrôle de taille côté client.** Il évite d'envoyer 3 Mo pour rien. Le serveur reste juge : son `413` affiche le même texte. Pas de contrôle de type côté client au-delà de l'attribut `accept` : seul le serveur lit les octets.
- **`<user-avatar>` partagé.** Un seul composant pour quatre endroits, sinon l'URL et la bascule sur l'avatar par défaut seraient copiées quatre fois.
- **Fusion avec la 3.8.** La 3.7 est fusionnée (PR #12) et fait partie de la base. La 3.8, chez une collègue, touchera sans doute `home-page.ts`. Les modifications de `home-page.ts` et `friends-panel.ts` se limitent aux lignes citées dans la Code Map.

## Verification

**Commands:**
- `cd web && npm ci && npm run typecheck && npm test` -- expected: types corrects, tests verts.
- `cd web && npm run build` -- expected: build sans erreur ; `web/dist/avatar-defaut.svg` présent.

**Manual checks (if no CLI):**
- Pile `compose` (port 8080) reconstruite avec ce client, ou `npm run dev` (port 5173) : nouvel utilisateur, avatar par défaut dans l'accueil et « Mon compte » ; un PNG le remplace aussitôt, puis l'accueil le montre ; un fichier de 3 Mo et un PDF renommé `.png` affichent leur refus ; un pseudo pris affiche « Ce pseudo est déjà pris. » ; un ami sans avatar a l'avatar par défaut dans la liste d'amis et dans la liste des MP.
