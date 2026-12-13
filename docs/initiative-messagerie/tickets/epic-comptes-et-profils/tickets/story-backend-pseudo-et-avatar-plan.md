---
title: 'Backend : pseudo et avatar'
type: feature
ticket: '5'
created: '2026-12-09'
status: done
baseline_revision: 'd4e4f97708d48fe33ce119fe45b778e9039b1217'
route: full
route_source: pinned
risk: high
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md
  - docs/adr/ADR-0002-bus-nats-et-outbox.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E01-REQ-05, E01-REQ-07, E01-REQ-44, E01-REQ-24, E01-REQ-25, E01-REQ-26, E01-REQ-27

**Problem:** Un utilisateur ne peut changer ni son pseudo ni son avatar. Le service `media` n'existe pas, et aucun service ne consomme d'événement du bus.

**Approach:** Ajouter `PATCH /me` et `POST /me/avatar-upload-tickets` à `identity`. Créer le service `media` (`POST /files`, `GET /avatars/{file_id}`, flux `MEDIA`, relais d'outbox). Écrire dans `crates/common` la vérification des billets et le consommateur durable et idempotent, puis brancher `identity` sur `media.file.stored` et `media` sur `identity.file.released`.

## Boundaries & Constraints

**Always:**
- Codes, statuts, champs et bornes exactement ceux de `contract.yaml` (`limits.avatar_max_bytes` 2 097 152, `avatar_types` JPEG et PNG, `media_ticket_ttl.upload` 5 min), chaque borne en variable d'environnement avec la valeur du contrat par défaut.
- Billet `upload` (AD-27, AD-10) : JWT EdDSA avec `kid`, `aud` = `media`, `jti`. `media` vérifie signature, audience et expiration sans marge, et refuse un `jti` déjà servi (`403 ticket_invalid`).
- Type réel lu par octets magiques (`infer`), jamais par l'extension ni par `Content-Type`. `media` coupe la lecture au-delà de `max_bytes` du billet.
- `GET /avatars/{file_id}` : jeton d'accès valide requis ; un fichier d'un autre but que `avatar` répond `404`. `Cache-Control: private, max-age=86400, immutable`.
- Consommateur (AD-19, `jetstream.durable_consumers`) : durable nommé d'après le service, accusé explicite, `ack_wait` 30 s, `max_deliver` 10 ; `event_id` écrit dans `processed_events` dans la transaction de l'effet ; au dixième échec, erreur journalisée puis accusé.
- Flux `MEDIA` : sujets `media.>`, stockage fichier, rétention par limites, 7 jours, dédoublonnage 2 min.
- Une base par service (AD-2) : base `media` dans la même instance PostgreSQL, sans clé étrangère vers `identity`.
- Aucune version de crate écrite de mémoire : `infer` 0.22.0 ([veille](../../../../veille/crates-comptes-et-profils.md)).

**Never:**
- `GET /files/{file_id}` et billet `read`, export, `media.export.part_ready` traité : story 1.9.
- `identity.user.deleted` traité, effacement des fichiers d'un compte : story 1.10.
- Image de l'avatar par défaut et écrans : story 1.6 (E01-REQ-27 côté serveur = `avatar_file_id` à `null`).
- `identity.session.check`, présence, `gateway` : story 1.7.
- Redimensionnement ou décodage d'image (`image` écarté par l'arch-epic).

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E01-REQ-24 | Changement de pseudo | `PATCH /me` `{ username: "neo.2" }`, connecté | `200`, corps de `GET /me` avec le nouveau pseudo ; ligne `identity.profile.updated` | — |
| E01-REQ-05 | Pseudo pris | pseudo d'un autre compte | `409 username_taken` ; pseudo inchangé | — |
| E01-REQ-07, 44 | Pseudo non conforme | `Neo`, `ab`, 16 caractères | `422 invalid_username` | — |
| E01-REQ-25 | Billet d'envoi | `POST /me/avatar-upload-tickets`, connecté | `201 { ticket, upload_url, expires_at }` ; billet valable 5 min | sans jeton : `401` |
| E01-REQ-25 | Avatar accepté | `POST /api/media/files?ticket=…`, PNG de 10 Ko | `201 { file_id }` ; puis `GET /me` porte ce `file_id` ; l'ancien fichier disparaît | — |
| E01-REQ-26 | Faux type | PDF renommé `.png` | `415 unsupported_type` ; rien d'écrit | — |
| E01-REQ-26 | Trop gros | 3 Mo | `413 file_too_large` ; rien d'écrit | — |
| AD-10 | Billet réutilisé | second envoi avec le même billet | `403 ticket_invalid` | — |
| AD-10 | Billet faux | expiré, `kid` inconnu, `aud` autre que `media` | `403 ticket_invalid` | — |
| AD-27 | Lecture d'avatar | `GET /avatars/{id}` avec jeton valide ; sans jeton ; jeton expiré, de clé inconnue ou d'audience fausse | `200` + octets + `Cache-Control` ; sinon `401` | id inconnu : `404` |
| AD-19 | Événement rejoué | même `media.file.stored` livré deux fois | un seul effet, une seule ligne `processed_events` | — |
| E01-REQ-25 | Compte non actif | `media.file.stored` pour un compte absent ou non `active` | `identity.file.released` du nouveau fichier | — |

</frozen-after-approval>

## Code Map

- `Cargo.toml` -- workspace : `infer = "0.22.0"` par `cargo add`. `members` couvre déjà `services/*`.
- `crates/common/src/auth.rs:38-60` -- `TokenVerifier::from_env_value` : extraire le parsing `kid=clé` en fonction partagée avec les billets.
- `crates/common/src/ticket.rs` (nouveau) -- `TicketClaims` (`iss`, `aud`, `jti`, `iat`, `exp`, `act`, `purpose`, `owner_id`, `max_bytes`, `types`), `sign_upload(...)`, `TicketVerifier::from_env_value` / `verify(token) -> Result<TicketClaims, Problem>` (`403 ticket_invalid`).
- `crates/common/src/consumer.rs` (nouveau) -- `Envelope` (contrat `event_envelope`), trait `EventHandler` (`handle(&self, tx: &mut PgConnection, &Envelope) -> Result<(), BoxError>`), `process(pool, handler, envelope) -> Result<bool, …>` (idempotence par `processed_events`), `run(js, stream, durable, filters, pool, handler)` : réessaie toutes les 5 s tant que le flux manque, `Nak(delivered × 1 s)` sur échec, purge de `processed_events` après 7 jours.
- `crates/common/src/service.rs` (nouveau) -- `healthcheck()` et `shutdown()` déplacés de `services/identity/src/main.rs:58-88`, partagés par `media`.
- `crates/common/src/lib.rs:4` -- retirer « Le consommateur idempotent attend la story 1.5 ».
- `crates/common/src/outbox.rs` -- réutiliser tel quel : `write`, `ensure_stream`, `run_relay`.
- `services/identity/src/routes/me.rs` -- `patch_me` ; extraire la lecture du profil de `get_me` pour la partager. `validation::username` ; `accounts::constraint_of` (`users_username_key`) pour le `409`.
- `services/identity/src/routes/avatar.rs` (nouveau) -- `create_upload_ticket` : billet signé par la clé de `AppState.signer` (`security.rs:63`, à étendre d'une méthode de signature de billet), `upload_url` = `/api/media/files?ticket=…`.
- `services/identity/src/events.rs` (nouveau) -- `EventHandler` de `identity` : `media.file.stored` de but `avatar` ; autres sujets accusés sans effet.
- `services/identity/src/config.rs` -- `avatar_max_bytes`, `media_upload_ticket_ttl`.
- `services/identity/src/main.rs` -- utiliser `common::service` ; tâche `common::consumer::run` (flux `MEDIA`, durable `identity`, filtres du contrat).
- `services/media/` (nouveau) -- `Cargo.toml`, `Dockerfile` (copie de celui de `identity`), `migrations/0001_common_tables.sql` (copie de `identity`), `0002_files.sql`, `src/{lib,main,config,state,routes,events}.rs`. `routes` : `/health`, `POST /files`, `GET /avatars/{file_id}`, repli `404` en `problem+json`.
- `compose.yaml` -- service `media` (volume `media-files:/data/files`, `DATABASE_URL` vers la base `media`, `NATS_URL`, `IDENTITY_JWT_PUBLIC_KEYS`, `MEDIA_TICKET_PUBLIC_KEYS`) ; `postgres` monte `./postgres/init` sur `/docker-entrypoint-initdb.d`.
- `postgres/init/10-media.sql` (nouveau) -- `CREATE DATABASE media`.
- `services/identity/tests/api.rs` -- réutiliser `Api`, `active_session`, `post_json_cookie`, `count`. Ajouter une aide `patch_json_cookie`.
- `services/identity/tests/relay.rs` -- motif de flux propre au test (préfixe aléatoire) pour le test du consommateur.

À ne pas changer : `outbox.rs` (hors import), `limits.rs`, `links.rs`, les migrations existantes de `identity`, `web/Caddyfile` (route `/api/media/*` déjà posée).

## Tasks & Acceptance

**Execution:**
- [x] `Cargo.toml`, `crates/common/src/{auth,ticket,service,lib}.rs` -- `infer` ; billets (signature, vérification) ; parsing des clés partagé ; `healthcheck` et `shutdown` déplacés -- socle de `media`.
- [x] `crates/common/src/consumer.rs` -- consommateur durable et idempotent -- AD-19.
- [x] `services/media/` , `postgres/init/10-media.sql`, `compose.yaml` -- service `media` : config, migrations, `POST /files`, `GET /avatars/{file_id}`, flux `MEDIA`, relais, consommateur `identity.file.released` -- tracer bullet de l'envoi.
- [x] `services/identity/src/{routes/me.rs,routes/avatar.rs,routes/mod.rs,security.rs,config.rs}` -- `PATCH /me`, `POST /me/avatar-upload-tickets`.
- [x] `services/identity/src/{events.rs,main.rs,lib.rs}` -- consommateur de `media.file.stored`.
- [x] `services/media/tests/api.rs` -- une ligne de matrice par test : envoi accepté, `415`, `413`, billet réutilisé, billet expiré, `kid` inconnu, `aud` fausse ; lecture d'avatar avec jeton valide, sans jeton, jeton faux, but `export` (ligne insérée à la main) en `404` ; `identity.file.released` efface ligne et fichier.
- [x] `services/identity/tests/api.rs` -- `PATCH /me` (succès + ligne d'outbox, `409`, `422`) ; billet (`201`, champs du contrat, `401` sans jeton) ; effet de `media.file.stored` (nouvel `avatar_file_id`, `profile.updated`, `file.released` de l'ancien ; compte non actif ; but `export` ignoré) appelé par `consumer::process`.
- [x] `services/identity/tests/relay.rs` -- même événement livré deux fois par NATS à `consumer::run` : un effet, une ligne `processed_events`.

**Acceptance Criteria:**
- WHEN la pile `compose` démarre, `media` shall créer le flux `MEDIA`, et `identity` et `media` shall ouvrir leurs consommateurs durables `identity` et `media`.
- WHEN un utilisateur suit par `curl` le parcours du ticket (pseudo changé, pseudo pris, billet, PNG, `GET /me`, PDF renommé, 3 Mo, billet réutilisé), each step shall répondre le statut du contrat, et `GET /me` shall porter le nouvel `avatar_file_id` dans les 2 s.
- WHEN un nouvel avatar remplace l'ancien, `media` shall effacer l'ancien fichier du volume et sa ligne `files`.

## Implementation Notes

- Le trait `EventHandler` porte une méthode `after_commit` (défaut vide). `media` s'en sert pour effacer le fichier du volume après le commit.
- L'usage unique d'un billet `upload` repose sur la table `used_tickets` de `media`, pas seulement sur l'index `files_ticket_id_key` : `identity.file.released` efface la ligne `files`, et le billet redeviendrait valable.

## Plan Change Log

## Review Triage Log

| # | Constat | Verdict | Route | Preuve |
|---|---|---|---|---|
| 1 | `after_commit` non rejoué : fichier orphelin si arrêt entre commit et effacement | low | rejeté | Fenêtre de quelques ms, sur arrêt brutal seulement ; la correction ajoute une tâche de balayage. |
| 2 | Billet rejoué après `identity.file.released` : `201` à nouveau | medium | patch | `events.rs` efface la ligne `files` qui porte la garde ; reproduit par le scénario du relecteur. Table `used_tickets`. |
| 3 | Trame de corps en erreur répond `422` | low | rejeté | Le client a coupé la connexion et ne lit pas la réponse. |
| 4 | Fichier écrit avant le commit : orphelin si arrêt entre les deux | low | rejeté | Même fenêtre que 1 ; la correction ajoute un balayage. |
| 5 | Durable `media` filtre des sujets non traités ; `processed_events` les marque | false | rejeté | Aucun service ne publie `identity.user.deleted` ni les sujets d'export (grep) ; filtres imposés par `contract.yaml:146`. |
| 6 | Abandon après 10 livraisons (~45 s) : événement perdu sur panne longue de PostgreSQL | medium | defer | Conforme à `on_last_failure` du contrat, en tension avec ADR-0002 ; décision de contrat. |
| 7 | Test de double livraison réussit sans prouver la seconde livraison | low | patch | Assertions après 500 ms sans attendre l'accusé du second message ; correction directe du test. |
| 8 | Configuration du durable non testée | low | patch | Assertion ajoutée au test 7 sans code nouveau. |
| 9 | Rejeu de l'effacement non testé | low | rejeté | Suit le constat 1, rejeté. |
| 10 | Rejeu du billet après effacement non testé | medium | patch | Regroupé avec 2 : même cause. |
| 11 | `rust:1.100-slim-trixie` sans source | false | rejeté | Tag copié de `services/identity/Dockerfile:2`, déjà en place avant ce changement. |
| 12 | `futures-util` 0.3.34 sans source | false | rejeté | Version déjà résolue dans `Cargo.lock` au commit de base. |
| 13 | `iss` `core` accepté avec la clé d'`identity` | false | rejeté | Une seule paire de clés aujourd'hui ; `core` aura sa clé en E03 (AD-10). |
| 14 | `media` sans variable de borne | false | rejeté | Les bornes viennent du billet signé (Design Notes) ; `identity` porte les variables. |

## Design Notes

- **Clé des billets.** `identity` signe ses billets avec sa paire `IDENTITY_JWT_*` ; `MEDIA_TICKET_PUBLIC_KEYS` de `media` reçoit la même clé publique. L'audience sépare les deux usages : un billet (`aud` = `media`) n'est pas un jeton d'accès (`aud` = `messagerie`), et inversement. Une seconde paire n'ajouterait que de la configuration ; `core` ajoutera sa propre clé en E03 (AD-10).
- **`POST /files`.** Ordre : vérifier le billet (`act` = `upload`) ; refuser tôt un `ticket_id` déjà en base ; lire le corps par morceaux, `413` dès `max_bytes` dépassé ; `infer::get` sur les octets, `415` si le type n'est pas dans `types` ; écrire `/data/files/<id>` ; transaction `files` + `media.file.stored` ; un conflit sur l'index `ticket_id` répond `403` et efface le fichier écrit. Le corps se lit hors de `DefaultBodyLimit` d'axum, par `http_body_util::Limited` ou une boucle sur les trames.
- **`media.file.stored` dans `identity`.** But `avatar` seulement. `UPDATE users SET avatar_file_id = $file WHERE id = $owner AND status = 'active' RETURNING` l'ancien id (lu par `SELECT … FOR UPDATE` dans la même transaction). Succès : `identity.profile.updated` et, si un ancien existe, `identity.file.released { file_id: ancien }`. Aucun compte actif : `identity.file.released { file_id: nouveau }`.
- **`identity.file.released` dans `media`.** `DELETE FROM files WHERE id = $1 RETURNING id` dans la transaction ; effacement du fichier sur le volume après le commit ; fichier déjà absent : aucun échec.
- **Consommateur.** `process` : `INSERT INTO processed_events (event_id) VALUES ($1) ON CONFLICT DO NOTHING` ; zéro ligne : déjà traité, accusé sans effet. Sinon `handler.handle(&mut tx, &envelope)`, commit, accusé. Un sujet non traité par le service : accusé sans effet (les sujets d'export et de suppression arrivent avec les stories 1.9 et 1.10, qui n'en publient aucun avant). Pull consumer `get_or_create_consumer`, `filter_subjects` du contrat.
- **Base `media`.** Le script d'initialisation ne tourne que sur un volume vide. Pour un volume existant : `docker compose exec postgres createdb -U messagerie media`. Les tests `#[sqlx::test]` créent leur propre base.
- **Code répété.** `Dockerfile` et migration des tables communes copiés : un service, un dossier autonome (AD-2). `healthcheck` et `shutdown` passent dans `common` : même code dans deux binaires.

## Verification

**Commands:**
- `docker compose -f compose.test.yaml up -d --wait` -- expected: `postgres` et `nats` sains.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test --workspace` -- expected: vert, dont `cargo test -p media`.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: aucun avertissement.

**Manual checks (if no CLI):**
- Pile `compose` : parcours `curl` du ticket ; `ls` du volume `media-files` après le second avatar : seul le nouveau fichier reste ; `nats consumer ls MEDIA` montre `identity`, `nats consumer ls IDENTITY` montre `media`.
