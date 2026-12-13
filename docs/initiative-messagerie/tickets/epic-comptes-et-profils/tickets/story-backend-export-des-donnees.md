---
id: 9
type: story
title: "Backend : export des données"
parent: epic-comptes-et-profils
covers: [E01-REQ-34, E01-REQ-35, E01-REQ-36, E01-REQ-37, E01-REQ-38]
context: [docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml, docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md]
after: [7]
refined: true
hitl: false
risk: high
---

# Backend : export des données

## Description

Un utilisateur demande l'export de ses données, reçoit le délai annoncé, puis télécharge seul un ZIP de CSV de `identity` et `media` avant ce délai. La story crée le seau Object Store `export-parts`, les routes d'export de `identity`, la part `media.files` et l'assemblage du ZIP dans `media`, la route de lecture par billet `read`, et le travailleur d'échéances des exports.

## Requirements

Routes, codes, événements, parts et bornes : [contract.yaml](../arch-epic-comptes-et-profils/contract.yaml) (`http`, `media_ticket`, `events`, `jetstream.object_store`, `export_parts`, `limits`). Séquence : [arch-epic, Export](../arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md#component-and-state-flows).

Demande, dans `identity`

- **E01-REQ-34 — Demande d'export :** QUAND un utilisateur connecté soumet `POST /me/exports`, `identity` doit répondre `202` avec `export_id` et `deadline_at`.
- **E01-REQ-34 — Délai annoncé :** QUAND `identity` crée un export, `identity` doit fixer `deadline_at` à l'instant de la demande plus `export_deadline` (72 h).
- **E01-REQ-34 — Événement :** QUAND `identity` crée un export, `identity` doit écrire `identity.export.requested` dans `outbox_events`, dans la même transaction.
- **Export en cours :** SI l'utilisateur a déjà un export `requested` ou `assembling`, ALORS `identity` doit répondre `202` avec l'`export_id` et le `deadline_at` de cet export.
- **Liste :** QUAND un utilisateur connecté soumet `GET /me/exports`, `identity` doit rendre ses seuls exports, avec `status`, `requested_at` et `deadline_at`.

Parts, dans `identity` et `media`

- **E01-REQ-36 — Parts de `identity` :** QUAND `identity` crée un export, `identity` doit écrire les parts `identity.account` et `identity.sessions` dans le seau `export-parts`, après le commit.
- **E01-REQ-36 — Part de `media` :** QUAND `media` reçoit `identity.export.requested`, `media` doit écrire la part `media.files` dans le seau `export-parts`.
- **Part prête :** QUAND `media` a écrit sa part, `media` doit écrire `media.export.part_ready` dans `outbox_events`.
- **Idempotence d'un exportateur :** QUAND `media` reçoit deux fois `identity.export.requested` pour un même `export_id`, `media` doit réécrire le même objet et republier `part_ready`.
- **Nom d'objet :** chaque service doit nommer une part `<export_id>/<part>.csv`.
- **Contenu :** chaque part doit contenir les seules lignes du titulaire, sans `password_hash` ni hachage de jeton (contrat, `export_parts`).
- **Seau :** QUAND `identity` ou `media` démarre, le service doit créer le seau `export-parts` s'il manque, avec un âge maximal de 72 h.

Complétude, dans `identity`

- **Part notée :** QUAND `identity` reçoit une part, la sienne comprise, `identity` doit l'insérer dans `export_parts` sans doublon sur `(export_id, part)`.
- **Parts complètes :** QUAND toutes les parts de `EXPORT_PARTS` sont notées, `identity` doit passer l'export de `requested` à `assembling`, dans la transaction de la dernière part.
- **Une seule fois :** QUAND `identity` passe un export à `assembling`, `identity` doit écrire un seul `identity.export.parts_ready`, dans la même transaction.

Assemblage, dans `media`

- **ZIP :** QUAND `media` reçoit `identity.export.parts_ready`, `media` doit assembler les parts listées en un ZIP de but `export`, lié à `export_id`.
- **Un seul ZIP :** SI un ZIP existe déjà pour cet `export_id`, ALORS `media` ne doit pas en créer un second.
- **Fichier stocké :** QUAND `media` stocke le ZIP, `media` doit écrire `media.file.stored` avec `purpose` `export` et `export_id`.
- **Pas un avatar :** SI `GET /avatars/{file_id}` vise un fichier de but `export`, ALORS `media` doit répondre `404` (AD-27).

Export prêt, dans `identity`

- **E01-REQ-37 — Prêt :** QUAND `identity` reçoit `media.file.stored` de but `export`, `identity` doit passer l'export à `ready` avec son `file_id`.
- **E01-REQ-37 — E-mail :** QUAND un export passe `ready`, `identity` doit écrire l'e-mail `export_ready` dans `outbound_emails`, dans la même transaction.
- **Parts effacées :** QUAND un export passe `ready`, `identity` doit effacer ses objets du seau `export-parts`, après le commit.

Téléchargement

- **E01-REQ-37 — Téléchargement :** QUAND le titulaire d'un export `ready` soumet `GET /me/exports/{export_id}/download`, `identity` doit répondre `302` vers `/api/media/files/{file_id}?ticket=…`.
- **Billet `read` :** QUAND `identity` signe un billet de téléchargement, `identity` doit lui donner l'action `read`, le `file_id` du ZIP et 15 min de validité.
- **E01-REQ-38 — Export réservé :** SI un autre utilisateur que le titulaire demande `GET /me/exports/{export_id}/download`, ALORS `identity` doit répondre `403 forbidden`.
- **Export inconnu :** SI `export_id` n'existe pas, ALORS `identity` doit répondre `404 not_found`.
- **Pas prêt :** SI l'export est `requested` ou `assembling`, ALORS `identity` doit répondre `409 export_not_ready`.
- **Indisponible :** SI l'export est `failed` ou `expired`, ALORS `identity` doit répondre `410 export_unavailable`.
- **Lecture par billet :** QUAND `media` reçoit `GET /files/{file_id}` avec un billet `read` valide pour ce `file_id`, `media` doit servir le fichier avec `Content-Disposition: attachment`.
- **Billet refusé :** SI le billet `read` a une signature, une audience ou une expiration invalide, ou vise un autre `file_id`, ALORS `media` doit répondre `403 ticket_invalid`.

Échéances, dans `identity`

- **Travailleur :** `identity` doit lancer le travailleur d'échéances des exports toutes les 15 min.
- **E01-REQ-35 — Mi-délai :** QUAND un export `requested` passe la moitié de son délai, le travailleur doit réécrire les parts manquantes de `identity` et republier `identity.export.requested`.
- **E01-REQ-35 — Échéance :** QUAND un export non `ready` atteint `deadline_at`, le travailleur doit le passer à `failed` et journaliser une erreur.
- **Rétention :** QUAND un export est `ready` depuis `export_file_retention` (7 jours), le travailleur doit écrire `identity.file.released` pour le ZIP et passer l'export à `expired`.

## Invariants & Boundaries

- Binding invariants: aucun `INV-N` propre à cette story ; AD-19 (flux, dédoublonnage), AD-27 (avatar seul sans billet), AD-28 (export par Object Store, ZIP par `media`).
- Must not change: l'avatar et ses billets `upload` (story 5) ; `identity.file.released` efface déjà un fichier dans `media`, la story le réutilise pour le ZIP.
- Must not change: les consommateurs durables de `identity` et `media` filtrent déjà les sujets d'export ; la story remplace leur accusé sans effet par le traitement.
- Hors story : effacement des exports à la suppression du compte (story 10) ; parts de `core` (E02) ; écrans du client (story 11).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E01-REQ-34 | `POST /me/exports` | `202` ; `deadline_at` = demande + 72 h ; ligne `identity.export.requested` en outbox | `cargo test -p identity` |
| Export en cours | second `POST /me/exports` pendant `requested` | `202`, même `export_id`, même `deadline_at` ; aucune nouvelle ligne `exports` | `cargo test -p identity` |
| Liste | A et B ont chacun un export | `GET /me/exports` de A rend le seul export de A | `cargo test -p identity` |
| E01-REQ-36 | export demandé | objets `<export_id>/identity.account.csv`, `identity.sessions.csv`, `media.files.csv` dans `export-parts` ; aucun `password_hash` ni hachage de jeton | `cargo test -p identity`, `cargo test -p media` |
| Idempotence | `identity.export.requested` livré deux fois à `media` | un seul objet `media.files` ; deux `media.export.part_ready` | `cargo test -p media` |
| Une seule fois | deux `part_ready` simultanés sur la dernière part | un seul `identity.export.parts_ready` ; export `assembling` | `cargo test -p identity` |
| Un seul ZIP | `identity.export.parts_ready` livré deux fois | une seule ligne `files` de but `export` pour cet `export_id` | `cargo test -p media` |
| AD-27 | `GET /api/media/avatars/{file_id}` du ZIP | `404` | `cargo test -p media` |
| E01-REQ-37 | `media.file.stored` `export` | export `ready` avec `file_id` ; ligne `export_ready` dans `outbound_emails` ; parts effacées du seau | `cargo test -p identity` |
| E01-REQ-37 | titulaire, export `ready` | `302` vers `/api/media/files/{file_id}?ticket=…` ; billet `read` de 15 min | `cargo test -p identity` |
| E01-REQ-38 | utilisateur B sur l'export de A | `403 forbidden` | `cargo test -p identity` |
| États | export `requested` ; `failed` ; `id` inconnu | `409 export_not_ready` ; `410 export_unavailable` ; `404 not_found` | `cargo test -p identity` |
| Lecture | billet `read` valide ; billet d'un autre `file_id` ; billet expiré | `200` + `attachment` ; `403 ticket_invalid` ; `403 ticket_invalid` | `cargo test -p media` |
| E01-REQ-35 | export incomplet à mi-délai (horloge simulée) | parts de `identity` réécrites ; `identity.export.requested` republié | `cargo test -p identity` |
| E01-REQ-35 | export incomplet à `deadline_at` | export `failed` ; erreur journalisée ; aucun e-mail | `cargo test -p identity` |
| Rétention | export `ready` depuis 7 jours | `identity.file.released` du ZIP ; export `expired` ; téléchargement `410` | `cargo test -p identity` |

Verify: sur la pile `compose`, par `curl` : `POST /api/identity/me/exports` rend `deadline_at` ; l'e-mail `export_ready` arrive dans Mailpit ; le téléchargement suit le `302` et rend un ZIP aux trois CSV ; un second compte reçoit `403` ; `GET /api/media/avatars/{file_id}` du ZIP reçoit `404`. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-comptes-et-profils/epic-comptes-et-profils.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md (AD-19, AD-27, AD-28), sections Story seam contracts, Data schema and migrations, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml, sections errors, limits, media_ticket, http, jetstream, events, export_parts

## Notes

- Decision: 2026-12-09 — Object Store de JetStream dans `async-nats` 0.53.0 vérifié par la story 3 : test `object_store_keeps_export_parts_for_72_hours` (put puis get dans un seau de 72 h). AD-28 tient. L'Open question de l'arch-epic reste à fermer par Winston.
- Decision: 2026-12-09 — Une demande d'export pendant un export `requested` ou `assembling` rend cet export (`202`, même `export_id`). Aucun changement de contrat. Porteur du produit.
- Decision: 2026-12-09 — Un export `failed` n'envoie aucun e-mail ; l'état se lit dans `GET /me/exports`. Porteur du produit.
- Decision: 2026-12-09 — Le lien de l'e-mail `export_ready` pointe vers `{PUBLIC_BASE_URL}/settings/exports`, que la story 11 sert. Porteur du produit.
- Decision: 2026-12-09 — À mi-délai, le travailleur réécrit aussi les parts manquantes de `identity`, car `identity` ne consomme pas son propre `identity.export.requested`. Sans cela, une écriture ratée après le commit bloque l'export jusqu'à `failed`. Porteur du produit.
- Decision: 2026-12-09 — Une nouvelle demande après un export `ready`, `failed` ou `expired` crée un nouvel export. Porteur du produit.
- Risque haut : un export livre des données personnelles. Contrôle en plus des critères : relire que chaque requête de part filtre par l'`user_id` de l'export, et que `identity` compare le titulaire avant de signer le billet `read`.
- Travail différé lié : le consommateur durable accuse un événement après 10 échecs ([deferred-work](../../../deferred-work.md)). Une part perdue ainsi se rattrape par la republication à mi-délai.
