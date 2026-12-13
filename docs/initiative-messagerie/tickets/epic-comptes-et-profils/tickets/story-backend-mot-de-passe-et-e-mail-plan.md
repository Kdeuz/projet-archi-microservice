---
title: 'Backend : mot de passe et e-mail'
type: feature
ticket: '3'
created: '2026-12-09'
status: done
baseline_revision: '10a5175dd7110bf4ff407a2254629c80ead53b48'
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

**Traces:** E01-REQ-12, E01-REQ-14, E01-REQ-15, E01-REQ-16, E01-REQ-17, E01-REQ-18, E01-REQ-19, E01-REQ-20, E01-REQ-21, E01-REQ-22, E01-REQ-23, INV-12

**Problem:** Un utilisateur ne peut ni réinitialiser ni changer son mot de passe, ni changer son e-mail. Les lignes `outbox_events` écrites par la story 1 ne partent nulle part : aucun relais, aucun flux JetStream.

**Approach:** Ajouter à `identity` les cinq routes du [contrat](../arch-epic-comptes-et-profils/contract.yaml) (`/password-resets`, `/me/password-changes`, `/passwords`, `/me/email-changes`, `/email-changes/confirm`) sur un module de liens commun, avec quatre gabarits d'e-mail. Écrire dans `crates/common` le relais d'outbox vers JetStream (ADR-0002), démarré par `identity` avec le flux `IDENTITY`, et vérifier l'Object Store d'`async-nats` par un test.

## Boundaries & Constraints

**Always:**
- INV-12 : nouveau mot de passe haché en Argon2id par `security::hash_password`, jamais en clair en base, en journal ou en erreur.
- Liens (AD-22) : 32 octets, SHA-256 stocké, consommation par un seul `UPDATE … WHERE used_at IS NULL AND expires_at > now() RETURNING`. Un nouveau lien d'un but invalide les liens non servis du même but et du même compte. Durées : réinitialisation 15 min, changement de mot de passe ou d'e-mail 1 h, chacune en variable d'environnement avec la valeur du contrat par défaut.
- Fermeture des sessions : `DELETE` des lignes `sessions` et ligne `identity.session.revoked` `{ user_id, session_ids }` dans la même transaction que le nouveau mot de passe. Aucune ligne d'outbox si aucune session n'est fermée.
- Tout e-mail s'écrit dans `outbound_emails` dans la transaction de l'action (AD-23).
- `POST /password-resets` répond `202` pour toute forme valide, que l'e-mail ait un compte ou non (E01-REQ-15, AD-24), sauf `429`.
- Limite d'e-mails (E01-REQ-12) : `Limiters::check_email` sur l'adresse destinataire de chaque demande de lien.
- Relais (ADR-0002, AD-19) : enveloppe `{ id, type, version: 1, occurred_at, producer, data }`, en-tête `Nats-Msg-Id` = `id`, `published_at` posé seulement après l'accusé de JetStream. Réveil par `LISTEN/NOTIFY`, plus une relève périodique.
- Flux `IDENTITY` : sujets `identity.>`, stockage fichier, rétention par limites, âge maximal 7 jours, fenêtre de dédoublonnage 2 minutes.
- `async-nats` en version exacte 0.53.0 ([veille](../../../../veille/pile-front-et-bus.md), spine Stack).
- Codes et statuts exactement ceux de `contract.yaml`.

**Never:**
- Consommateur durable, consommateur idempotent, flux `MEDIA` : story 1.5.
- Réponse à `identity.session.check`, fermeture des WebSocket : story 1.7.
- Seau `export-parts` créé au démarrage de `identity` : story 1.9. Ici, seul un test crée le seau.
- Écrans du client : story 1.4.
- Aucune version de crate écrite de mémoire.

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E01-REQ-14 | Lien de réinitialisation | `POST /password-resets`, e-mail d'un compte `active` | `202` ; `reset_password` dans la file ; lien valable 15 min | — |
| E01-REQ-15 | Réponse uniforme | e-mail inconnu ; e-mail connu | `202`, corps identiques ; aucun e-mail pour l'inconnu | — |
| E01-REQ-12 | Limite d'e-mails | 4 demandes de lien en 1 h pour une adresse | `202` ×3, puis `429` + `Retry-After` | — |
| E01-REQ-17, 18 | Réinitialisation | `POST /passwords`, jeton `reset_password`, mot de passe conforme | `204` ; connexion avec le nouveau mot de passe ; toutes les sessions supprimées ; ligne `identity.session.revoked` | — |
| E01-REQ-16 | Lien de changement | `POST /me/password-changes`, connecté | `202` ; `change_password` vers l'e-mail du compte ; le jeton garde `session_id` | sans jeton d'accès : `401` |
| E01-REQ-17, 18 | Changement de mot de passe | `POST /passwords`, jeton `change_password` | `204` ; la session demandeuse se renouvelle ; les autres reçoivent `401` au renouvellement | — |
| E01-REQ-17 | Mot de passe non conforme | 3 caractères, jeton valide | `422 invalid_password` ; le lien reste utilisable | — |
| E01-REQ-19 | Changement d'e-mail | `POST /me/email-changes`, adresse libre | `202` ; `change_email` vers la nouvelle adresse | — |
| E01-REQ-20 | Adresse prise | adresse d'un compte, à la demande ou à la confirmation | `409 email_taken` | — |
| E01-REQ-21, 22 | Confirmation | `POST /email-changes/confirm`, jeton valide | `204` ; `GET /me` montre la nouvelle adresse ; `email_changed_notice` vers l'ancienne | — |
| E01-REQ-23 | Lien périmé | jeton rejoué, expiré, inconnu, remplacé, ou d'un autre but | `410 link_invalid` | — |
| INV-12 | Hachage | après `POST /passwords` | `password_hash` commence par `$argon2id$` | — |
| ADR-0002 | Relais coupé | relais arrêté en pleine publication, puis relancé | chaque ligne publiée une fois dans le flux ; toutes marquées `published_at` | — |
| AD-28 | Object Store | seau `export-parts` (72 h), put puis get de `<export_id>/<part>.csv` | octets relus identiques | — |

</frozen-after-approval>

## Code Map

- `Cargo.toml` -- `[workspace.dependencies]` : ajouter `async-nats = "0.53.0"` (features à lire dans le registre : JetStream et Object Store). `tokio` pour `common` si le relais en a besoin.
- `crates/common/src/outbox.rs` (nouveau) -- `write(conn, subject, data)` déplacé depuis `services/identity/src/outbox.rs`, plus `NOTIFY outbox_events` dans la même transaction ; `ensure_stream(js, name, subjects)` ; `publish_pending(pool, js, producer)` ; `run_relay(pool, js, producer, poll, retention)` ; purge des lignes publiées depuis plus de 7 jours. `lib.rs` : retirer la phrase « attendent la story 3 » pour le relais et l'enveloppe.
- `services/identity/src/outbox.rs` -- supprimer ; appelants (`routes/accounts.rs:178`, `routes/sessions.rs:184`) passent à `common::outbox::write`.
- `services/identity/src/links.rs` (nouveau) -- `issue(conn, user_id, purpose, session_id, new_email, ttl) -> String` et `consume(conn, token, purposes) -> Option<Link>`. `routes/accounts.rs:31` `issue_verification` et `routes/accounts.rs:155` (`verify`) l'utilisent.
- `services/identity/src/routes/passwords.rs` (nouveau) -- `request_reset`, `request_change`, `set_password`.
- `services/identity/src/routes/emails.rs` (nouveau) -- `request_change`, `confirm_change`.
- `services/identity/src/routes/mod.rs` -- cinq routes ; `AuthUser` vient de `common`.
- `services/identity/src/mail.rs:56` `render` -- gabarits `reset_password` (`/reset-password?token=`), `change_password` (`/change-password?token=`), `change_email` (`/confirm-email?token=`), `email_changed_notice`. Garder `export_ready` inconnu (test `renders_the_two_templates`).
- `services/identity/src/config.rs` -- `nats_url` (requis), `reset_link_ttl`, `change_password_link_ttl`, `change_email_link_ttl`, `outbox_poll_interval`, `outbox_published_retention`.
- `services/identity/src/main.rs` -- connexion NATS, `ensure_stream("IDENTITY", ["identity.>"])`, tâche `run_relay` ; échec de connexion : arrêt sur erreur.
- `compose.yaml` -- `identity` : `NATS_URL: nats://nats:4222`, `depends_on` `nats` sain. `compose.test.yaml` expose déjà `nats` sur `4223`.
- `services/identity/tests/api.rs` -- réutiliser `Api`, `register`, `activate`, `login`, `active_session`, `count` ; `test_config` ne requiert pas NATS : `NATS_URL` factice.
- `services/identity/tests/relay.rs` (nouveau) -- `NATS_URL` lu dans l'environnement, défaut `nats://127.0.0.1:4223`.

À ne pas changer : `limits.rs`, `security.rs`, la logique de `sessions.rs` hors import, les migrations existantes.

## Tasks & Acceptance

**Execution:**
- [x] `Cargo.toml`, `crates/common/` -- `async-nats` 0.53.0 par `cargo add` ; module `outbox` (écriture, flux, relais, purge) -- tracer bullet du bus.
- [x] `services/identity/src/outbox.rs`, `routes/accounts.rs`, `routes/sessions.rs` -- passer à `common::outbox::write` ; supprimer le module local.
- [x] `services/identity/src/config.rs`, `main.rs`, `compose.yaml` -- `NATS_URL`, durées de liens, flux `IDENTITY` et relais au démarrage.
- [x] `services/identity/src/links.rs`, `routes/accounts.rs` -- module de liens ; vérification et nouveau lien de vérification le réutilisent sans changer leur comportement.
- [x] `services/identity/src/routes/passwords.rs`, `mail.rs` -- réinitialisation, changement, nouveau mot de passe avec fermeture des sessions ; gabarits.
- [x] `services/identity/src/routes/emails.rs`, `mail.rs` -- demande et confirmation du changement d'e-mail ; gabarits.
- [x] `services/identity/tests/api.rs` -- un test par ligne E01-REQ et INV-12 de la matrice.
- [x] `services/identity/tests/relay.rs` -- relais coupé puis relancé ; put et get dans le seau `export-parts`.

**Acceptance Criteria:**
- WHEN la pile `compose` démarre, `identity` shall créer le flux `IDENTITY` et publier une ligne `identity.profile.updated` dans les 2 s qui suivent une activation.
- WHEN un visiteur suit par `curl` la réinitialisation, le changement de mot de passe et le changement d'e-mail avec les liens lus dans Mailpit, each step shall répondre le statut du contrat.
- WHEN l'ancienne session renouvelle après une réinitialisation, `identity` shall répondre `401 unauthenticated`.

## Implementation Notes

## Plan Change Log

## Review Triage Log

| # | Lens | Location | Finding | Verdict | Evidence | Route |
|---|------|----------|---------|---------|----------|-------|
| 1 | quick | `routes/passwords.rs` `set_password`, `routes/emails.rs` `confirm_change` | Les liens non servis d'autres buts survivent à un nouveau mot de passe ou à une nouvelle adresse. | high | Une session volée demande `change_email` vers une adresse de l'attaquant ; la réinitialisation par la victime ne l'invalide pas ; la confirmation ne demande aucune session. Inversement, un `reset_password` vers l'ancienne adresse reste valable après le changement d'e-mail. | patch |
| 2 | quick | `routes/passwords.rs` `request_reset` | Écart de temps de réponse entre compte `active` et compte absent (AD-24). | medium | Trois écritures en plus sur la branche d'un compte. Même motif dans `resend_verification` (story 1) : décision transverse, pas un correctif local. | defer |
| 3 | quick | `crates/common/src/outbox.rs` `publish_pending` | Une ligne au sujet hors flux bloque le relais. | low | Tous les sujets écrits sont sous `identity.>` ; le cas n'est pas atteignable aujourd'hui ; le correctif ajoute une gestion de lignes empoisonnées. | reject |
| 4 | quick + main | `crates/common/src/outbox.rs` `run_relay` | `recv()` en erreur rend la main tout de suite : boucle sans pause pendant une panne PostgreSQL. | low | `PgListener::recv` renvoie `Err` quand la reconnexion échoue ; seule l'attente d'acquisition du pool freine la boucle. Correction directe. | patch |
| 5 | quick | `crates/common/src/outbox.rs` `ensure_stream` | Un flux `IDENTITY` existant n'est pas comparé à la configuration attendue. | low | Le flux est créé par ce code avec la bonne configuration ; aucun autre créateur. Le correctif ajoute une comparaison. | reject |
| 6 | quick + main | `services/identity/tests/relay.rs` `object_store_keeps_export_parts_for_72_hours` | Ligne morte `tokio::io::sink().shutdown()` ; `max_age` non relu. | low | La ligne ne sert qu'à justifier un import. Relire `max_age` : assertion de test en plus, rejetée. | patch (ligne morte) |
| 7 | quick | `services/identity/tests/api.rs` | E01-REQ-12 testée sur `/password-resets` seul. | low | `check_email` est appelé dans `/me/password-changes` et `/me/email-changes` sans test du `429`. Un test direct suffit. | patch |
| 8 | quick | `routes/passwords.rs` `set_password` | Lien de changement dont la session a disparu : toutes les sessions se ferment. | false | Comportement sûr et conforme à E01-REQ-18 ; aucune issue néfaste. | reject |
| 9 | quick | critère « `identity.profile.updated` dans les 2 s » | Pas de test bout en bout activation puis publication. | false | Critère vérifié à la main sur la pile `compose` ; `relay.rs` couvre le réveil par `NOTIFY`. Pas de défaut de code. | reject |

## Design Notes

- **Liens.** Un seul module remplace le code répété de `accounts.rs`. `consume` reçoit la liste des buts admis : `POST /passwords` accepte `reset_password` et `change_password`, et un jeton d'un autre but répond `410`.
- **Ordre de `POST /passwords`.** Valider le mot de passe, puis hacher, puis ouvrir la transaction et consommer le lien. Un mot de passe non conforme ne brûle donc pas le lien.
- **Sessions fermées.** `DELETE FROM sessions WHERE user_id = $1 AND ($2::uuid IS NULL OR id <> $2) RETURNING id`, avec `$2` = `session_id` du lien pour un changement, `NULL` pour une réinitialisation.
- **Comptes visés.** Réinitialisation et changement : comptes `active` seulement. Un compte `unverified` ne reçoit aucun lien de réinitialisation, avec la même réponse `202`.
- **Adresse prise.** Demande : `409 email_taken` si un compte, le demandeur compris, a déjà cette adresse (`lower(email)`). Confirmation : l'index `users_email_key` tranche ; sa violation annule la transaction et répond `409 email_taken`.
- **Avis à l'ancienne adresse.** `email_changed_notice` ne cite pas la nouvelle adresse.
- **Relais.** Par lot : transaction, `SELECT … WHERE published_at IS NULL ORDER BY created_at, id LIMIT 100 FOR UPDATE SKIP LOCKED`, publication et attente de chaque accusé, `UPDATE … SET published_at = now() WHERE id = ANY($1)`, commit. Un arrêt en plein lot annule la transaction ; la republication garde le même `Nats-Msg-Id`, que JetStream écarte dans sa fenêtre de 2 minutes. `occurred_at` se formate en SQL (`to_char(created_at AT TIME ZONE 'UTC', …)`), sans crate de dates.
- **Test du relais.** Isolé des autres tests : flux et sujets propres au test (préfixe aléatoire). Simuler l'arrêt : publier une partie des lignes avec leur `Nats-Msg-Id` sans poser `published_at`, puis lancer `publish_pending`. Ensuite le flux compte exactement autant de messages que de lignes, et aucune ligne ne reste sans `published_at`.

## Verification

**Commands:**
- `docker compose -f compose.test.yaml up -d --wait` -- expected: `postgres` et `nats` sains.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test --workspace` -- expected: vert, dont `tests/relay.rs`.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: aucun avertissement.

**Manual checks (if no CLI):**
- Pile `compose` : parcours `curl` des trois flux ; e-mails dans Mailpit (`http://127.0.0.1:8025`) ; `nats stream info IDENTITY` ou `psql` : aucune ligne `outbox_events` sans `published_at`.
