---
title: 'Backend : suppression du compte'
type: feature
ticket: '10'
created: '2026-12-09'
status: done
baseline_revision: 'df583bc27b920a81c83a1745f659c389f608c7df'
route: full
route_source: pinned
risk: medium
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/tickets/story-backend-suppression-du-compte.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E01-REQ-39, E01-REQ-40, E01-REQ-41, E01-REQ-42, E01-REQ-43, INV-12

**Problem:** Un utilisateur ne peut pas supprimer son compte. `identity` n'a pas de route `DELETE /me`, et ni `media` ni `gateway` ne traitent `identity.user.deleted`.

**Approach:** `identity` vérifie le mot de passe, efface ou anonymise le compte dans une transaction avec ses deux événements, puis efface les parts d'export du seau et les cookies. `media` efface les fichiers du propriétaire après le commit ; `gateway` ferme ses WebSocket en `4003`.

## Boundaries & Constraints

**Always:**
- Les exigences EARS de [la story](story-backend-suppression-du-compte.md#requirements) font foi, une par une ; ce plan ne les reformule pas.
- INV-12 : le mot de passe se compare au hachage Argon2id stocké (`security::verify_password`).
- AD-19 : effets d'un événement dans la transaction de `processed_events` ; un rejeu n'a qu'un effet. AD-28 : seau `export-parts`.
- La ligne `users` reste, avec son `id`. Révocation par `identity.session.revoked`, libération par `identity.file.released` : inchangées.
- `media` n'efface que les lignes `files` dont `owner_id` égale l'`user_id` de l'événement.

**Never:**
- Anonymisation des messages dans `core` (OQ-8, E02). Écran de suppression : story 1.11.
- Purge des e-mails déjà envoyés (purge de 7 jours existante).
- Invalider le jeton d'accès pour les autres services (ADR-0003).
- Un appel HTTP entre services.

## I/O & Edge-Case Matrix

Les lignes de la [table Verification de la story](story-backend-suppression-du-compte.md#verification) font foi. Cas ajoutés par le plan :

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E01-REQ-40 | Sans jeton | `DELETE /me` sans cookie | `401 unauthenticated` | — |
| E01-REQ-40 | Deuxième suppression | `DELETE /me` avec le jeton d'un compte déjà supprimé | `401 unauthenticated` ; aucun événement | — |
| E01-REQ-39 | Corps invalide | `DELETE /me` sans `password` | `422 validation_failed` | — |
| E01-REQ-42 | Fichiers d'autrui | `identity.user.deleted` d'un compte, fichiers d'un autre | fichiers de l'autre intacts, en base et sur le volume | — |
| E01-REQ-41 | Présence oubliée | `identity.user.deleted`, puis fermeture des WebSocket | `Registry::user_count()` revient à 0 | — |

</frozen-after-approval>

## Code Map

- `crates/common/src/consumer.rs:41-75` -- `EventHandler`. `after_commit` ne reçoit que l'enveloppe : `media` ne connaît plus les `id` effacés après le commit. Ajouter `type Done: Send;` ; `handle` rend `Result<Self::Done, BoxError>` ; `after_commit(&self, envelope, done: Self::Done)` (défaut vide gardé) ; `process` passe la valeur.
- Implémenteurs à adapter : `services/identity/src/events.rs:38`, `services/media/src/events.rs:49`, `services/identity/tests/relay.rs:191` (`Counting`, `type Done = ()`).
- `crates/common/src/export.rs` -- ajouter `delete_parts(store, export_id, parts)` : efface `object_name(export_id, part)` pour chaque part, `tracing::warn!` par échec. Remplace la boucle de `identity/src/events.rs:73-78`.
- `services/identity/src/routes/me.rs` -- `delete_me` (nouveau). `routes/mod.rs:33` : `.delete(me::delete_me)` sur `/me`.
- `services/identity/src/routes/sessions.rs:20,74` -- `MAX_LOGIN_PASSWORD_BYTES` et `cleared_cookies` en `pub(super)`, réutilisés.
- `services/identity/src/limits.rs:52` -- `check_login(ip, identifier)` réutilisé, identifiant = `user_id` du jeton (décision de la story).
- `services/identity/src/exports.rs:107` -- `record_part` rend `Ok(false)` pour export absent comme pour part inconnue. Le distinguer (enum ou `Option<bool>`) pour la part orpheline. `write_own_parts:97-99` : même règle, objet effacé si l'export a disparu.
- `services/identity/src/events.rs:40-79` -- `type Done = Vec<String>` (objets du seau à effacer après le commit) : part orpheline ; ZIP stocké (parts de l'export). Avatar tardif et ZIP tardif déjà traités (l. 97-104, 144-151) : tests seuls.
- `services/media/src/events.rs:49-81` -- `type Done = Vec<Uuid>` (fichiers à effacer du volume) ; `identity.user.deleted` : `DELETE FROM files WHERE owner_id = $1 RETURNING id` ; `identity.file.released` rend `[file_id]`.
- `services/gateway/src/events.rs:25,86` -- `FILTERS` + `identity.user.deleted` ; `presence.rs:214` : `Registry::revoke_user(user_id)`, même effet que `revoke` (`revoked = true`, `Close(4003)`) sur toutes les connexions de l'entrée. `close` (l. 200) retire déjà l'entrée à la dernière connexion.
- Tests : `services/identity/tests/api.rs` (`Api` l. 88, `delete` l. 148 sans corps : ajouter une variante JSON ; `outbox_payloads` l. 1471 ; `handler()` l. 1865) ; `services/media/tests/api.rs` (`handler()` l. 169) ; `services/gateway/tests/ws.rs` (`publish_event` l. 196, `close_code` l. 270) ; tests unitaires de `presence.rs`.

À ne pas changer : migrations existantes (les colonnes et index partiels suffisent), `web/Caddyfile`, `common::outbox`.

## Tasks & Acceptance

**Execution:**
- [x] `crates/common/src/{consumer.rs,export.rs}`, `services/identity/src/events.rs`, `services/media/src/events.rs`, `services/identity/tests/relay.rs` -- type `Done` de `EventHandler`, `export::delete_parts` ; comportement actuel inchangé -- socle des effets après commit.
- [x] `services/identity/src/routes/{me.rs,mod.rs,sessions.rs}` -- `DELETE /me` -- tracer bullet de la suppression.
- [x] `services/identity/src/{exports.rs,events.rs}` -- part orpheline effacée du seau.
- [x] `services/media/src/events.rs` -- `identity.user.deleted`.
- [x] `services/gateway/src/{events.rs,presence.rs}` -- `identity.user.deleted`, `revoke_user`.
- [x] `services/identity/tests/api.rs`, `services/media/tests/api.rs`, `services/gateway/tests/ws.rs`, `services/gateway/src/presence.rs` -- un test par ligne `identity`, `media` ou `gateway` de la story et de la matrice ; seau réel du NATS de test.

**Acceptance Criteria:**
- WHEN les tests existants de `identity`, `media` et `gateway` tournent après la refonte de `EventHandler`, they shall rester verts sans changer d'assertion.
- WHEN un utilisateur suit le parcours Verify de la story par `curl` sur la pile `compose`, each step shall donner le code attendu.
- WHEN `cargo clippy --workspace --all-targets -- -D warnings` tourne, it shall ne rien signaler.

## Implementation Notes

## Plan Change Log

## Review Triage Log

Passe 1 (`quick`) : 1 medium, 4 low, 3 false.

| # | Constat | Verdict | Route | Preuve |
|---|---|---|---|---|
| 1 | Clé de limite `user_id` : ne partage pas le compteur de `POST /sessions` | false | rejeté | La story fixe la clé d'identifiant à l'`user_id` du jeton (Notes, 2026-12-09) ; même limiteur, mêmes quotas. |
| 2 | Deux boucles d'effacement du seau ; le plan voulait `export::delete_parts` | low | patch | `export::delete_objects` unique ; `delete_parts` et `after_commit` de `identity` l'appellent. |
| 3 | Effacement après commit perdu si crash entre commit et `after_commit` | medium | defer | Défaut de `common::consumer`, déjà présent pour `identity.file.released` ; noté dans `deferred-work.md`. |
| 4 | Filtre `media` sans `identity.user.deleted` ? | false | rejeté | `services/media/src/main.rs:50` le liste. |
| 5 | `export_parts` sans `ON DELETE CASCADE` ? | false | rejeté | `0006_exports.sql:18` porte `ON DELETE CASCADE` ; le test d'effacement passe. |
| 6 | Test `presence` : `user_count` vaut 1, pas 0 | low | rejeté | L'autre compte reste exprès ; 2 → 1 prouve que l'entrée du compte supprimé part. |
| 7 | Contrat de `DELETE /me` sans `401` ni `422` | low | rejeté | Aucune route `access_token` du contrat ne liste `401` ; `422 validation_failed` est générique. Documentation seule. |
| 8 | E-mail déjà réclamé par le travailleur peut partir après la suppression | low | rejeté | Fenêtre de quelques secondes ; la story ne demande pas d'interrompre un envoi. |

## Design Notes

- **`DELETE /me`, ordre.** `check_login(client_ip, user_id)` ; mot de passe de plus de `MAX_LOGIN_PASSWORD_BYTES` : `403` sans hachage ; lecture de `password_hash` du compte `active` (absent : `401`) ; `verify_password` faux : `403 password_incorrect`. Puis une transaction :
  1. `UPDATE users SET status = 'deleted', deleted_at = now(), email = NULL, username = NULL, password_hash = NULL, avatar_file_id = NULL WHERE id = $1 AND status = 'active'` ; aucune ligne : `401` (suppression concurrente déjà faite) ;
  2. `DELETE` de `sessions` (`RETURNING id`), `email_tokens`, `exports` (`RETURNING id, status` ; `export_parts` part en cascade), `outbound_emails WHERE sent_at IS NULL` ;
  3. outbox `identity.session.revoked` (si au moins une session) puis `identity.user.deleted`.
  Après le commit : `export::delete_parts` pour chaque export `requested`, `assembling` ou `failed` (ceux d'un export `ready` ou `expired` sont déjà effacés). Réponse `204` avec `cleared_cookies`.
- **Pourquoi `Done`.** Effacer un fichier du volume avant le commit laisserait une ligne sans fichier si le commit échoue ; après le commit, la ligne n'existe plus pour retrouver les `id`. La valeur rendue par `handle` les transporte. `identity` en profite : son `after_commit` ne relit plus l'enveloppe.
- **Part orpheline.** Un export ne disparaît qu'à la suppression du compte : export absent dans `record_part` veut dire export effacé. L'objet s'efface après le commit (`Done`), ou tout de suite dans `write_own_parts`, qui n'a pas de transaction ouverte. Part inconnue d'un export vivant : rien, comme avant.
- **`gateway`.** Pas d'oubli explicite : chaque connexion fermée passe par `close`, qui retire l'entrée à la dernière. Une connexion en attente de `session.check` est marquée `revoked`, donc jamais prête.

## Verification

**Commands:**
- `docker compose -f compose.test.yaml up -d --wait` -- expected: `postgres` et `nats` sains.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test --workspace` -- expected: vert, dont `-p identity`, `-p media`, `-p gateway`.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: aucun avertissement.

**Manual checks (if no CLI):**
- Pile `compose` : parcours Verify de la story (`curl`, WebSocket, `GET /api/media/avatars/{file_id}` en `404`).
