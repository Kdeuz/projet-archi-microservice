---
title: 'Backend : export des données'
type: feature
ticket: '9'
created: '2026-12-09'
status: done
baseline_revision: '1826c4eb3412c639df6e2cc26b69406dd6ed1aca'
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
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/tickets/story-backend-export-des-donnees.md
  - docs/veille/crates-comptes-et-profils.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E01-REQ-34, E01-REQ-35, E01-REQ-36, E01-REQ-37, E01-REQ-38

**Problem:** Un utilisateur ne peut pas exporter ses données. `identity` n'a ni table ni route d'export, `media` n'écrit aucune part et n'assemble aucun ZIP, et aucun billet `read` n'existe.

**Approach:** Le flux d'AD-28 de bout en bout : `identity` crée l'export, écrit ses parts CSV dans le seau `export-parts` et note la complétude ; `media` écrit `media.files`, assemble le ZIP et le sert par billet `read` ; un travailleur de `identity` tient la mi-délai, l'échéance et la rétention.

## Boundaries & Constraints

**Always:**
- Les exigences EARS de [la story](story-backend-export-des-donnees.md#requirements) font foi, une par une ; ce plan ne les reformule pas.
- Routes, codes, événements, parts et bornes : ceux de `contract.yaml`. Chaque borne en variable d'environnement, valeur du contrat par défaut.
- AD-19 : effets dans la transaction de `processed_events` (`common::consumer`). AD-27 : `GET /avatars` reste réservé au but `avatar`. AD-28 : parts par Object Store, un seul `parts_ready`, un seul ZIP.
- Risque haut : chaque requête de part filtre par l'`user_id` de l'export ; `identity` compare le titulaire avant de signer le billet `read` ; aucun `password_hash`, `refresh_hash` ni `previous_hash` dans un CSV.
- Versions : `zip` 9.9.0 (feature `deflate` seule) et `csv` 1.4.0, d'après [la veille](../../../../veille/crates-comptes-et-profils.md#5-csv-et-zip). `zip` tourne dans `spawn_blocking`.

**Never:**
- Effacement des exports à la suppression du compte, `identity.user.deleted` : story 1.10.
- Parts de `core` : E02. Écrans `/settings/exports` : story 1.11.
- Modifier l'avatar, le billet `upload` (hors refonte de `TicketClaims` ci-dessous) ou `common::consumer`.
- Un appel HTTP entre services ; un CSV dans un événement.

## I/O & Edge-Case Matrix

Les lignes de la [table Verification de la story](story-backend-export-des-donnees.md#verification) font foi. Cas ajoutés par le plan :

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E01-REQ-34 | Sans jeton | `POST /me/exports` sans cookie | `401 unauthenticated` | — |
| E01-REQ-34 | Après un export `ready` | nouveau `POST /me/exports` | `202`, nouvel `export_id` | — |
| E01-REQ-37 | ZIP d'un export non `assembling` | `media.file.stored` `export` pour un export `failed` ou inconnu | export inchangé ; `identity.file.released` du ZIP | — |
| E01-REQ-36 | Part hors `EXPORT_PARTS` ou export inconnu | `media.export.part_ready` | rien noté | accusé sans effet |
| E01-REQ-37 | Billet `upload` sur `GET /files` | billet `upload` valide | `403 ticket_invalid` | — |
| E01-REQ-35 | Mi-délai déjà passé une fois | deuxième passage du travailleur | aucune nouvelle republication | — |

</frozen-after-approval>

## Code Map

- `crates/common/src/ticket.rs` -- `TicketClaims` porte les champs `upload` en dur. Refondre : champs communs + `#[serde(flatten)] act: TicketAct`, enum `#[serde(tag = "act", rename_all = "lowercase")]` `Upload { purpose, owner_id, max_bytes, types }` / `Read { file_id }`. Ajouter `sign_read(kid, key, issuer, file_id, ttl)`. Adapter `media` `upload`/`store` (`routes.rs:245-379`) et `identity` `sign_upload_ticket` (`security.rs`).
- `crates/common/src/export.rs` (nouveau) -- `BUCKET = "export-parts"`, `object_name(export_id, part)`, `ensure_bucket(js) -> ObjectStore` (`get_object_store`, sinon `create_object_store` avec `max_age` 72 h ; motif du test `services/identity/tests/relay.rs:124`), `put_part(store, name, bytes)`, `csv(headers, rows) -> Vec<u8>` par le crate `csv`.
- `services/identity/migrations/0006_exports.sql` (nouveau) -- `exports` (colonnes de l'arch-epic + `ready_at`, `retried_at`), index unique partiel `(user_id) WHERE status IN ('requested','assembling')`, `export_parts` (PK `(export_id, part)`), FK `ON DELETE CASCADE`.
- `services/identity/src/config.rs:94-153` -- `EXPORT_DEADLINE_SECONDS` (259200), `EXPORT_FILE_RETENTION_SECONDS` (604800), `MEDIA_READ_TICKET_TTL_SECONDS` (900), `EXPORT_WORKER_INTERVAL_SECONDS` (900), `EXPORT_PARTS` (`identity.account,identity.sessions,media.files`).
- `services/identity/src/state.rs` -- `AppState::new(pool, config, store: ObjectStore)` ; champ `export_parts`.
- `services/identity/src/exports.rs` (nouveau) -- `write_own_parts(pool, store, export_id, user_id, parts)`, `record_part(tx, export_id, part, object_name, parts)`, `sweep_once(pool, store, config)`, `run_worker`.
- `services/identity/src/routes/exports.rs` (nouveau) + `routes/mod.rs:17-38` -- `POST`/`GET /me/exports`, `GET /me/exports/{export_id}/download`.
- `services/identity/src/events.rs:22-74` -- `Handler { store, parts }` ; `media.export.part_ready` -> `record_part` ; `file_stored` but `export` -> `ready` ; `after_commit` efface les parts.
- `services/identity/src/mail.rs:56-118` -- gabarit `export_ready`, lien `{public_base_url}/settings/exports` ; ajuster le test `renders_the_two_templates` (l. 263 attend `None`).
- `services/identity/src/main.rs:33-67` -- `ensure_bucket`, passer le seau à `AppState`, `Handler`, `exports::run_worker`.
- `services/media/migrations/0004_files_export_id.sql` (nouveau) -- index unique partiel `files (export_id) WHERE purpose = 'export'` (arch-epic l. 205, absent de `0002`).
- `services/media/src/events.rs` -- `Handler { files_dir, store }` ; `identity.export.requested`, `identity.export.parts_ready`.
- `services/media/src/routes.rs:229-236` -- route `GET /files/{file_id}` ; `read_avatar` (l. 382) inchangé.
- `services/media/src/main.rs:175-202` -- `ensure_bucket`, seau dans `Handler`.
- Tests : `services/identity/tests/api.rs` (`Api::with_config` l. 88 connecte `NATS_URL`, défaut `nats://127.0.0.1:4223` comme `relay.rs:20`) ; `services/media/tests/api.rs` (`Handler` l. 385, 417).

À ne pas changer : `common::consumer`, `common::outbox`, `web/Caddyfile`, migrations existantes.

## Tasks & Acceptance

**Execution:**
- [x] `Cargo.toml`, `crates/common/{Cargo.toml,src/lib.rs,src/export.rs,src/ticket.rs}` -- dépendances `zip` et `csv` au workspace ; module `export` ; refonte de `TicketClaims` et `sign_read`, tests unitaires (aller-retour `read`, `upload` gardé) -- socle commun aux deux services.
- [x] `services/media/src/{routes.rs,events.rs,main.rs}`, `migrations/0004_files_export_id.sql` -- adapter `upload` ; `GET /files/{file_id}` ; part `media.files` et ZIP.
- [x] `services/identity/migrations/0006_exports.sql`, `src/{config,state,exports,events,mail,main,lib}.rs`, `src/routes/{mod,exports}.rs`, `security.rs` -- demande, parts, complétude, prêt, e-mail, téléchargement, travailleur -- tracer bullet de `POST /me/exports` jusqu'au `302`.
- [x] `services/identity/tests/api.rs` -- une ligne `identity` de la story ou de la matrice par test ; seau réel du NATS de test ; « deux `part_ready` simultanés » par deux `consumer::process` lancés en parallèle (`tokio::join!`).
- [x] `services/media/tests/api.rs` -- lignes `media` de la story et de la matrice ; ZIP relu par `zip::ZipArchive` (trois entrées).
- [ ] `compose.yaml`, `.env.example` -- rien d'obligatoire (défauts du contrat) ; ajouter les variables d'export commentées à `.env.example` seulement si le fichier liste déjà les bornes.

**Acceptance Criteria:**
- WHEN `identity` ou `media` démarre sur la pile `compose`, the service shall créer le seau `export-parts` s'il manque, sans échouer s'il existe.
- WHEN un utilisateur suit le parcours Verify de la story par `curl`, each step shall donner le code, l'e-mail Mailpit ou le ZIP attendu.
- WHEN `cargo clippy --workspace --all-targets -- -D warnings` tourne, it shall ne rien signaler.

## Implementation Notes

## Plan Change Log

## Review Triage Log

| # | Constat | Verdict | Route | Preuve |
|---|---|---|---|---|
| 1 | `media` `parts_ready` : ZIP écrit avant le commit, orphelin si le commit échoue | low | rejeté | Échec de commit rare ; le rejeu trouve ou recrée la ligne ; corriger demande un nettoyage après commit (complexité ajoutée). Même motif que `upload`. |
| 2 | Révisions anciennes du seau après réécriture d'une part | maybe-false | rejeté | Un `put` du même nom remplace l'objet ; au pire, `max_age` 72 h borne la durée ; au plus low. |
| 3 | Test de complétude : deux `part_ready` de la même part, la course que `FOR UPDATE` protège n'est pas jouée | medium | patch | Test lu : deux enveloppes `media_part(id)`. Sans le verrou, deux parts distinctes compteraient 2/3 chacune et aucun `parts_ready` ne partirait. |
| 4 | `create` : export en cours devenu `ready` entre l'`INSERT` et le `SELECT` donne `500` | low | rejeté | Fenêtre de quelques millisecondes ; un nouvel essai réussit ; la correction ajoute une boucle. |
| 5 | E-mail `export_ready` : « 7 jours » en dur | low | rejeté | Défaut du contrat ; changer la rétention reste une opération rare ; dériver la durée ajoute un paramètre. |
| 6 | Doc de `ticket.rs` : `jti` à usage unique pour tout billet ; aucun `Cache-Control` sur le billet `read` | low | patch | Le contrat ne rend unique que `upload` ; doc corrigée ; `no-store` sur le `200` de `read_file` et le `302` de `download`. |
| 7 | Tests manquants : `401` compte non `active` ; audience et émetteur du billet `read` ; `ensure_bucket` | medium | patch (401 seul) | `401` exigé par les Design Notes, sans test. Audience et émetteur : `TicketVerifier` commun, déjà testé. `ensure_bucket` : `object_store_keeps_export_parts_for_72_hours` existe. |
| 8 | Parts d'un export `failed` gardées jusqu'à 72 h | low | rejeté | `max_age` 72 h du seau (AD-28) borne la durée ; la story ne demande rien de plus. |

## Design Notes

- **Création.** Une transaction : `INSERT … ON CONFLICT DO NOTHING RETURNING` sur l'index « en cours » ; conflit, ou export en cours trouvé : `202` avec cet export, sans outbox. Sinon outbox `identity.export.requested`, commit, puis `write_own_parts` attendu avant la réponse ; son échec se journalise sans changer le `202` (la mi-délai rattrape). Compte non `active` : `401`.
- **Complétude, une seule fois.** `record_part` ouvre par `SELECT status FROM exports WHERE id = $1 FOR UPDATE` : deux dernières parts concurrentes se sérialisent, la seconde voit la première. Puis `INSERT … ON CONFLICT DO NOTHING`, comptage des parts de `EXPORT_PARTS`, et `UPDATE … SET status = 'assembling' WHERE status = 'requested'` ; seule une ligne modifiée écrit `parts_ready` (liste `{part, object_name}`). Export absent ou part inconnue : rien.
- **Parts de `identity`.** `identity.account` : `id, email, username, status, chosen_presence, avatar_file_id, created_at, verified_at`. `identity.sessions` : `id, created_at, expires_at, rotated_at`. `media.files` : `id, purpose, content_type, size_bytes, created_at`. Dates en RFC 3339 UTC. Chaque requête porte `WHERE user_id = $1` (ou `owner_id`), lié à l'`user_id` de l'export.
- **ZIP dans `media`.** Ligne `files` de but `export` déjà là : `Ok(())`. Sinon lecture des objets, ZIP en `spawn_blocking` (entrées `<part>.csv`), fichier sur le volume, ligne `files` (`content_type` `application/zip`, `owner_id` = `user_id`, `export_id`), `media.file.stored`, même transaction. Erreur après écriture du fichier : le fichier est effacé ; le conflit d'index fait échouer puis rejouer le message, qui trouve la ligne.
- **Prêt.** `UPDATE exports SET status = 'ready', file_id, ready_at = now() WHERE id AND status = 'assembling' RETURNING user_id`, puis e-mail à l'adresse du compte `active`. Aucune ligne : `identity.file.released` du ZIP. `after_commit` efface `<export_id>/<part>.csv` de chaque part de `EXPORT_PARTS` ; objet absent : aucun échec.
- **Téléchargement.** Ordre : export absent `404`, autre titulaire `403`, `requested`/`assembling` `409`, `failed`/`expired` `410`, puis billet. `GET /files` : billet absent, invalide, `act` autre que `read` ou `file_id` différent : `403` ; fichier absent : `404` ; succès : `Content-Type` de la ligne et `Content-Disposition: attachment; filename="export.zip"`.
- **Travailleur.** Trois requêtes sur l'heure de la base (les tests reculent `requested_at`, `deadline_at`, `ready_at`). Mi-délai : `requested`, `retried_at IS NULL`, `now() >= requested_at + (deadline_at - requested_at) / 2` : parts manquantes de `identity` réécrites, outbox `identity.export.requested`, `retried_at = now()` ; une seule fois par export. Échéance : `requested`/`assembling` et `deadline_at <= now()` : `failed`, `tracing::error!`. Rétention : `ready` et `ready_at <= now() - rétention` : `identity.file.released`, `expired`.
- **Colonnes ajoutées.** `ready_at` (point de départ des 7 jours) et `retried_at` (mi-délai unique) complètent le schéma de l'arch-epic ; à noter dans `deferred-work.md` pour que Winston les reporte.

## Verification

**Commands:**
- `docker compose -f compose.test.yaml up -d --wait` -- expected: `postgres` et `nats` sains.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test --workspace` -- expected: vert, dont `cargo test -p identity` et `cargo test -p media`.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: aucun avertissement.

**Manual checks (if no CLI):**
- Pile `compose` : parcours Verify de la story (`curl`, Mailpit, `unzip -l` sur le ZIP).
