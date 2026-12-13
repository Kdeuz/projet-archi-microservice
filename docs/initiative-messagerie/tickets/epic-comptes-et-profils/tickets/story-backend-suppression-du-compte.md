---
id: 10
type: story
title: "Backend : suppression du compte"
parent: epic-comptes-et-profils
covers: [E01-REQ-39, E01-REQ-40, E01-REQ-41, E01-REQ-42, E01-REQ-43]
invariants: [INV-12]
context: [docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml, docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md]
after: [9]
refined: true
hitl: false
risk: medium
---

# Backend : suppression du compte

## Description

Un utilisateur supprime son compte avec son mot de passe. Ses sessions se ferment, `identity` et `media` effacent ou anonymisent ses données, et son pseudo et son e-mail redeviennent libres. La story ajoute la route `DELETE /me` de `identity`, et le traitement de `identity.user.deleted` dans `media` et `gateway`.

## Requirements

Route, codes, événements et bornes : [contract.yaml](../arch-epic-comptes-et-profils/contract.yaml) (`http`, `errors`, `events`, `jetstream`, `websocket`, `limits`). Séquence : [arch-epic, Suppression du compte](../arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md#component-and-state-flows).

Confirmation, dans `identity`

- **E01-REQ-39 — Mot de passe faux :** SI le mot de passe de `DELETE /me` est faux, ALORS `identity` doit répondre `403 password_incorrect`.
- **E01-REQ-39 — Compte intact :** SI le mot de passe de `DELETE /me` est faux, ALORS `identity` doit laisser le compte, ses sessions et ses données inchangés.
- **Limite :** SI un compte dépasse `login_per_identifier` ou une adresse IP dépasse `login_per_ip` sur `DELETE /me`, ALORS `identity` doit répondre `429 rate_limited`.
- **INV-12 — Vérification :** QUAND `identity` vérifie le mot de passe de `DELETE /me`, `identity` doit le comparer au hachage Argon2id stocké.

Suppression, dans `identity`

- **E01-REQ-40 — Suppression :** QUAND un utilisateur soumet `DELETE /me` avec son mot de passe juste, `identity` doit répondre `204`.
- **E01-REQ-40 — Pierre tombale :** QUAND `identity` supprime un compte, `identity` doit passer `status` à `deleted` et noter `deleted_at`.
- **E01-REQ-42 — Champs effacés :** QUAND `identity` supprime un compte, `identity` doit mettre `email`, `username`, `password_hash` et `avatar_file_id` à `null`.
- **E01-REQ-42 — Lignes effacées :** QUAND `identity` supprime un compte, `identity` doit effacer ses jetons de lien, ses exports, ses parts notées et ses e-mails non envoyés.
- **E01-REQ-41 — Sessions :** QUAND `identity` supprime un compte, `identity` doit effacer toutes ses sessions.
- **E01-REQ-41 — Révocation :** QUAND `identity` supprime un compte, `identity` doit écrire `identity.session.revoked` avec tous ses `session_ids`, dans la même transaction.
- **E01-REQ-42 — Événement :** QUAND `identity` supprime un compte, `identity` doit écrire `identity.user.deleted` dans `outbox_events`, dans la même transaction.
- **Cookies :** QUAND `identity` répond `204` à `DELETE /me`, `identity` doit effacer les cookies `access_token` et `refresh_token`.
- **Parts effacées :** QUAND `identity` a supprimé un compte, `identity` doit effacer du seau `export-parts` les objets de ses exports, après le commit.
- **E01-REQ-43 — Pseudo et e-mail libres :** QUAND un compte est supprimé, `identity` doit accepter une inscription avec son ancien pseudo et son ancien e-mail.
- **Jeton restant :** SI un jeton d'accès encore valide d'un compte supprimé appelle `/me`, ALORS `identity` doit répondre `401 unauthenticated`.

Effacement, dans `media`

- **E01-REQ-42 — Fichiers :** QUAND `media` reçoit `identity.user.deleted`, `media` doit effacer les lignes `files` de ce propriétaire, avatar et ZIP d'export compris.
- **E01-REQ-42 — Volume :** QUAND `media` a effacé les lignes `files` d'un propriétaire, `media` doit effacer leurs fichiers du volume, après le commit.
- **Rejeu :** QUAND `media` reçoit deux fois `identity.user.deleted` pour un même `user_id`, `media` doit accuser le second sans erreur.

Fermeture, dans `gateway`

- **E01-REQ-41 — WebSocket :** QUAND `gateway` reçoit `identity.user.deleted`, `gateway` doit fermer en `4003` chaque WebSocket de ce `user_id`.
- **Présence :** QUAND `gateway` ferme la dernière connexion d'un compte supprimé, `gateway` doit oublier son état en mémoire.

Courses avec un travail en cours

- **Avatar tardif :** SI `media.file.stored` arrive pour un compte supprimé, ALORS `identity` doit écrire `identity.file.released` pour ce fichier.
- **ZIP tardif :** SI `media.file.stored` de but `export` arrive pour un export effacé, ALORS `identity` doit écrire `identity.file.released` pour ce ZIP.
- **Part orpheline :** SI `identity` reçoit une part d'un export effacé, ALORS `identity` doit effacer son objet du seau `export-parts`.

## Invariants & Boundaries

- Binding invariants: `INV-12` (mot de passe) ; AD-19 (flux, dédoublonnage), AD-28 (seau `export-parts`).
- Must not change: la ligne `users` reste, avec son `id` : un `id` ne se réutilise jamais.
- Must not change: la révocation par `identity.session.revoked` (story 7) ; la libération d'un fichier par `identity.file.released` (stories 5 et 9).
- Must not change: un jeton d'accès déjà émis reste valable jusqu'à son expiration pour les autres services (ADR-0003).
- Hors story : anonymisation des messages dans `core` (OQ-8, E02) ; écran de suppression du client (story 11).
- Hors story : les e-mails déjà envoyés restent jusqu'à la purge de 7 jours (arch-epic).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E01-REQ-39 | `DELETE /me`, mot de passe faux | `403 password_incorrect` ; compte, sessions, avatar, exports inchangés | `cargo test -p identity` |
| Limite | 6 mots de passe faux en 15 min sur un compte | 6e : `429 rate_limited` | `cargo test -p identity` |
| E01-REQ-40 | `DELETE /me`, mot de passe juste | `204` ; cookies effacés ; `status = deleted`, `deleted_at` posé | `cargo test -p identity` |
| E01-REQ-42 | compte avec sessions, lien, export `ready`, e-mail en file | champs à `null` ; aucune ligne de jetons, exports, parts, e-mails non envoyés | `cargo test -p identity` |
| E01-REQ-41 | compte avec deux sessions | aucune session ; `identity.session.revoked` (deux `session_ids`) et `identity.user.deleted` en outbox | `cargo test -p identity` |
| Parts effacées | export `requested` avec parts dans le seau | objets de cet export absents du seau | `cargo test -p identity` |
| E01-REQ-43 | inscription avec l'ancien pseudo et l'ancien e-mail | `202` ; nouveau compte, autre `id` | `cargo test -p identity` |
| Jeton restant | `GET /me` avec le jeton d'accès d'avant la suppression | `401 unauthenticated` | `cargo test -p identity` |
| E01-REQ-42 | `identity.user.deleted` vers `media`, avatar et ZIP du compte | aucune ligne `files` du propriétaire ; fichiers absents du volume ; fichiers des autres intacts | `cargo test -p media` |
| Rejeu | `identity.user.deleted` livré deux fois | second accusé sans erreur | `cargo test -p media` |
| E01-REQ-41 | `identity.user.deleted`, deux WebSocket du compte ouverts | deux fermetures `4003` ; WebSocket d'un autre compte ouvert | `cargo test -p gateway` |
| Avatar tardif | `media.file.stored` `avatar` après suppression | `identity.file.released` de ce fichier en outbox | `cargo test -p identity` |
| ZIP tardif | `media.file.stored` `export` d'un export effacé | `identity.file.released` du ZIP en outbox | `cargo test -p identity` |
| Part orpheline | `media.export.part_ready` d'un export effacé | objet absent du seau ; aucune ligne `export_parts` | `cargo test -p identity` |

Verify: sur la pile `compose`, par `curl` : `DELETE /api/identity/me` avec un mot de passe faux rend `403` ; avec le bon, `204`. Un WebSocket ouvert avant ferme en `4003`. `GET /api/media/avatars/{file_id}` de l'ancien avatar rend `404`, et le lien du ZIP d'export aussi. Une nouvelle inscription reprend le même pseudo et le même e-mail. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-comptes-et-profils/epic-comptes-et-profils.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md (AD-19, AD-28), sections Story seam contracts, Data schema and migrations, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml, sections errors, limits, http, jetstream, events, websocket
- adr — docs/adr/ADR-0003-jetons-et-session.md

## Notes

- Decision: 2026-12-09 — `DELETE /me` partage la limite des connexions (arch-epic). La clé d'identifiant est l'`user_id` du jeton, la clé d'adresse est l'IP lue dans `X-Forwarded-For`. Porteur du produit.
- Decision: 2026-12-09 — `identity` efface une part orpheline du seau, au lieu d'attendre l'âge maximal de 72 h. La part `media.files` contient des données du compte supprimé. Porteur du produit.
- Decision: 2026-12-09 — `avatar_file_id` passe aussi à `null`. L'arch-epic ne nomme que `email`, `username` et `password_hash`. Porteur du produit.
- Decision: 2026-12-09 — Risque `medium`, celui de l'entrée, maintenu. Porteur du produit.
