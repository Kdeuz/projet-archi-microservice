---
title: 'Backend : inscription, activation et connexion'
type: feature
ticket: '1'
created: '2026-12-08'
status: done
baseline_revision: 'da292ce6cf6755bd3c8ca259ef418269509ed787'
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
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/tickets/story-backend-inscription-activation-et-connexion.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E01-REQ-01, E01-REQ-02, E01-REQ-03, E01-REQ-04, E01-REQ-05, E01-REQ-06, E01-REQ-07, E01-REQ-44, E01-REQ-08, E01-REQ-09, E01-REQ-10, E01-REQ-11, E01-REQ-12, E01-REQ-13, E01-REQ-23, INV-12

**Problem:** Aucun code n'existe. Un visiteur ne peut ni s'inscrire, ni activer son compte, ni se connecter, et les epics suivants n'ont aucun socle (workspace, crate `common`, pile `compose`, entrée `web`).

**Approach:** Poser le socle du spine (workspace Cargo, `crates/common`, `services/identity`, `web/Caddyfile`, fichiers `compose`) et construire dans `identity` l'API d'inscription, d'activation et de session du [contrat](../arch-epic-comptes-et-profils/contract.yaml), avec file d'e-mails SMTP, limites de débit en mémoire, lignes d'outbox et purge des comptes non vérifiés. Les exigences EARS de la [story](story-backend-inscription-activation-et-connexion.md#requirements) font foi, clause par clause.

## Boundaries & Constraints

**Always:**
- INV-12 : `password_hash` en Argon2id (`$argon2id$`), jamais de mot de passe en clair en base, en journal ou en erreur. Hachage sur chaque branche de `POST /accounts` ; hachage factice vérifié à la connexion d'un identifiant inconnu (AD-24).
- Erreurs en `application/problem+json` avec `code` du contrat. Codes et statuts exactement ceux de `contract.yaml`.
- Liens : 32 octets aléatoires, base64url envoyé, SHA-256 stocké, consommation par un seul `UPDATE … WHERE used_at IS NULL AND expires_at > now() RETURNING` (AD-22). Vérification : 24 h.
- Jeton d'accès EdDSA, `kid`, revendications et cookies d'AD-20 ; vérification dans `common` par `IDENTITY_JWT_PUBLIC_KEYS`.
- Renouvellement avec `previous_hash` et grâce 30 s (AD-21).
- Tout e-mail et toute ligne `outbox_events` s'écrivent dans la transaction de l'action (AD-23, AD-6).
- Toute borne chiffrée du contrat (`limits`) vient d'une variable d'environnement avec la valeur du contrat par défaut.
- Migrations en avant seulement, dans `services/identity/migrations/`.
- Décision (2026-12-08) : une crate sans veille (`rand`, `sha2`, `base64`, `axum-extra`, crate de dates…) s'ajoute par `cargo add` ; la version vient du registre crates.io et `Cargo.lock` la garde comme source.
- Décision (2026-12-08) : la story reste en un seul morceau, plan au-delà de 1 600 tokens accepté. Chaîne Rust installée sur le PC local.

**Never:**
- Relais d'outbox, publication NATS, JetStream : story 3. Ici, les lignes s'écrivent, rien ne publie. `identity.session.revoked` du vol présumé s'écrit en outbox seulement.
- Services `gateway`, `media` et client Lit : stories 2, 5, 7. Seules leurs routes Caddy existent ici.
- Réinitialisation, changement de mot de passe ou d'e-mail, profil modifiable, présence, avatar, export, suppression : stories 1.3 et suivantes.
- Aucune version de crate ou d'image écrite de mémoire.

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E01-REQ-01, 02 | Inscription | `POST /accounts` conforme, e-mail libre | `202` ; compte `unverified` ; `verify_email` dans Mailpit | — |
| E01-REQ-03 | Activation | jeton du lien | `204` ; compte `active` ; ligne `identity.profile.updated` en outbox | — |
| E01-REQ-23 | Lien rejoué, expiré, inconnu ou remplacé | jeton servi, expiré, inconnu, ou antérieur à un nouveau lien | `410 link_invalid` | — |
| E01-REQ-05 | Pseudo pris | pseudo d'un autre compte | `409 username_taken` | — |
| E01-REQ-06 | E-mail pris | e-mail d'un compte | `202` ; `account_exists_notice` dans Mailpit | — |
| E01-REQ-07, 44 | Pseudo invalide | `Ab-c`, `ab`, 16 caractères | `422 invalid_username` | — |
| E01-REQ-08 | Mot de passe invalide | 3 et 16 valeurs scalaires | `422 invalid_password` | — |
| E01-REQ-09 | Connexion | e-mail puis pseudo, bon mot de passe | `204` ; cookies `access_token` et `refresh_token` ; `GET /me` `200` | — |
| E01-REQ-10 | Identifiants faux | identifiant inconnu ; mot de passe faux | `401 invalid_credentials`, corps identiques | — |
| E01-REQ-04 | Non vérifié | bon mot de passe, compte `unverified` | `403 account_unverified`, `can_resend: true` | mauvais mot de passe : `401` |
| E01-REQ-04, 12 | Nouveau lien | `POST /verification-emails` ×4 en 1 h | `202` ×3, puis `429` + `Retry-After` | — |
| E01-REQ-11 | Limite par identifiant | 6 connexions fausses en 15 min | 6e : `429` + `Retry-After` | — |
| E01-REQ-11 | Limite par IP | 21 connexions d'une IP | 21e : `429` | — |
| E01-REQ-13 | Déconnexion | `DELETE /sessions/current` | `204` ; cookies effacés ; `GET /me` suivant `401` | — |
| AD-21 | Grâce et vol | ancien `refresh_token` à 10 s ; à 31 s | `204` ; puis `401 unauthenticated`, session supprimée | — |
| AD-20 | Jeton refusé | expiré, `kid` inconnu, `aud` faux | `401 unauthenticated` | — |
| AD-24 | Sans fuite | inscription et nouveau lien, e-mail connu et inconnu | réponses identiques | — |
| Purge | Compte jamais vérifié | `unverified` âgé de 7 jours | compte et jetons supprimés ; pseudo réutilisable | — |
| INV-12 | Hachage | après inscription | `password_hash` commence par `$argon2id$` | — |

</frozen-after-approval>

## Code Map

Dépôt sans code : tout est créé. Arborescence imposée par le [spine](../../../arch-spine-messagerie/arch-spine-messagerie.md#structural-seed-and-operations).

- `Cargo.toml` -- workspace (`crates/*`, `services/*`), dépendances partagées en `[workspace.dependencies]`, un seul `target/`.
- `crates/common/` -- erreur `problem+json` (type + `IntoResponse`), vérification du jeton d'accès (extracteur axum lisant le cookie `access_token`), init `tracing`. Le relais d'outbox, l'enveloppe NATS et le consommateur idempotent attendent la story 3.
- `services/identity/` -- binaire axum : config par env, routes `/health`, `/accounts`, `/accounts/verify`, `/verification-emails`, `/sessions`, `/sessions/refresh`, `/sessions/current`, `/me` ; travailleur d'e-mails ; travailleur de purge ; limiteurs `governor`.
- `services/identity/migrations/` -- tables communes `outbox_events`, `processed_events`, puis `users`, `sessions`, `email_tokens`, `outbound_emails` (schéma de l'[arch-epic](../arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md#data-schema-and-migrations)). `exports` et `export_parts` attendent la story de l'export.
- `web/Caddyfile` -- `/api/identity/*`, `/api/media/*`, `/ws` vers leur service ; client statique à la racine ; `X-Forwarded-For` remplacé par l'IP du client.
- `web/public/index.html` -- page minimale, remplacée par la story 2.
- `compose.yaml`, `compose.dev.yaml`, `compose.test.yaml`, `.env.example` -- `web`, `postgres`, `nats`, `mailpit`, `identity` ; dev publie les ports de `postgres`, `nats`, `mailpit` ; test sur `tmpfs`.
- `services/identity/Dockerfile` -- build multi-étapes.

Versions sourcées : [ADR-0004](../../../../adr/ADR-0004-pile-technique.md) (axum 0.8.9, sqlx 0.9.1, PostgreSQL 18.7, Caddy 2.11.9), [arch-epic Stack](../arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md#stack) (`jsonwebtoken` 12.0.0 `rust_crypto`, `lettre` 0.11.25, `governor` 0.10.4), [veille pile backend](../../../../veille/pile-backend-rust.md) (tokio 1.54.1, argon2 0.6.0), [veille proxy, crates, e-mail](../../../../veille/proxy-crates-email.md) (uuid 1.29.3 `v7`, tracing 0.1.44, tracing-subscriber 0.3.23, serde 1.0.229, serde_json 1.0.157, Mailpit 1.34.1), [veille comptes](../../../../veille/crates-comptes-et-profils.md) (NATS 2.15).

## Tasks & Acceptance

**Execution:**
- [x] `Cargo.toml`, `crates/common/`, `services/identity/Cargo.toml` -- workspace et squelette ; `GET /health` `200` -- tracer bullet.
- [x] `compose*.yaml`, `.env.example`, `web/Caddyfile`, `web/public/index.html`, `services/identity/Dockerfile` -- pile qui démarre et joint `identity` par `web`.
- [x] `services/identity/migrations/` -- schéma ci-dessus, index uniques partiels `lower(email)` et `username`.
- [x] `crates/common/` -- `problem+json` ; vérification EdDSA par `kid`, `aud`, `exp` ; tests `cargo test -p common` (expiré, `kid` inconnu, `aud` faux).
- [x] `services/identity/` -- inscription, validation, hachage sur chaque branche, jetons de lien, `outbound_emails`, `POST /verification-emails`, activation avec outbox.
- [x] `services/identity/` -- travailleur d'e-mails SMTP (`lettre`), 5 essais, délai croissant ; gabarits `verify_email` et `account_exists_notice`.
- [x] `services/identity/` -- connexion, hachage factice, `403 account_unverified`, sessions, cookies, `refresh` avec grâce, `DELETE /sessions/current`, `GET /me`.
- [x] `services/identity/` -- limiteurs `governor` (identifiant, IP, adresse e-mail) avec `Retry-After`.
- [x] `services/identity/` -- purge horaire des comptes `unverified` de plus de 7 jours.
- [x] `services/identity/tests/` -- tests `#[sqlx::test]` des lignes « `cargo test` » de la matrice.

**Acceptance Criteria:**
- WHEN la pile `compose` tourne, `web` shall servir `/api/identity/health` en `200` et la page à la racine.
- WHEN un visiteur suit le parcours de bout en bout par `curl` (inscription, lien Mailpit, connexion par pseudo, `GET /me`, renouvellement, déconnexion), each step shall répondre le statut du contrat.
- WHEN `POST /accounts` reçoit un e-mail connu puis inconnu, the response times shall rester du même ordre (contrôle manuel AD-24).

## Implementation Notes

## Plan Change Log

## Review Triage Log

Passe 1 (lentille `quick`). Verdicts : high 1, medium 2, low 8, false 1, maybe-false 0. Correctifs : 8. Rejets : 5.

| # | Constat | Verdict | Route | Preuve ou action |
|---|---|---|---|---|
| 1 | `routes/accounts.rs:104` : pseudo pris + e-mail du même compte répond `202`, ce qui révèle l'e-mail du titulaire d'un pseudo public (AD-24, E01-REQ-06). Le test `username_taken_is_409…` ne couvre pas le cas (#13). | high | patch | La condition `&& by_email… != Some(owner)` est lue au code. Correctif : `409` dès que `by_username` existe, plus un test du cas. |
| 2 | `limits.rs:24` : un quota GCRA `with_period(window / count)` rend un jeton toutes les `window/count`, soit environ 9 connexions en 15 min et 4 e-mails en 1 h. | medium | patch | Le comportement de `Quota::with_period` est confirmé. Correctif : `with_period(window)` avec `allow_burst(count)`, donc jamais plus de `count` par fenêtre, plus un test qui fait avancer le temps. |
| 3 | `mail.rs:122` : envois SMTP dans une transaction de lot, donc un échec de base en fin de lot renvoie des e-mails déjà partis. | low | rejet | Il faut une panne de base pendant un lot. Le correctif est une restructuration, pas une correction directe. |
| 4 | `mail.rs:159` : un e-mail abandonné après 5 essais garde le jeton en clair dans `params` (AD-22). | medium | patch | La branche d'abandon ne vide pas `params`. Correctif : `params = '{}'` à l'abandon. |
| 5 | `security.rs:13` : `Argon2::default()`, alors que le spine (AD-7, ligne 228) exige m = 19456, t = 2, p = 1. | low | patch | Les défauts d'`argon2` 0.6.0 ne sont sourcés nulle part. Correctif : paramètres explicites, et un test qui lit `m=19456,t=2,p=1` dans la chaîne PHC. |
| 6 | `routes/accounts.rs:138` : une course sur `users_email_key` répond `202` sans `account_exists_notice`. | low | rejet | Il faut deux inscriptions simultanées sur le même e-mail. Le correctif ajoute une transaction et une branche. |
| 7 | `limits.rs:49` : l'e-mail et le pseudo d'un compte forment deux seaux distincts. | low | rejet | E01-REQ-11 et le contrat limitent par identifiant soumis. La limite par IP borne déjà l'attaque. Le correctif ajoute une résolution de compte avant la limite. |
| 8 | `state.rs` et `security.rs` : une clé JWT malformée ou une paire incohérente démarre quand même, puis chaque connexion échoue. | low | patch | Ce cas arrive en installation : `.env.example` laisse les clés vides. Correctif : signer puis vérifier un jeton test au démarrage, et refuser de démarrer en cas d'échec. |
| 9 | `compose.test.yaml` : `nats` absent, alors qu'AD-18 veut `postgres` et `nats` sur `tmpfs`. | low | patch | Correctif : ajouter `nats` (`-js`) sur `tmpfs`. |
| 10 | `Cargo.toml` : aucun `[workspace.dependencies]`, contrairement au Code Map, et les versions sont répétées entre crates. | low | patch | Les stories 3, 5 et 7 ajouteront des crates et les versions divergeront. Correctif : versions partagées en `[workspace.dependencies]`. |
| 11 | `compose.dev.yaml:3` : `cargo run` lie le port 8080, que `web` occupe déjà sur l'hôte. | low | patch | `${WEB_PORT:-8080}:80` et `BIND_ADDR` valent tous deux 8080 par défaut. Correctif : documenter le port 8081 pour `cargo run`. |
| 12 | `error.rs:144` : `Problem::internal` porte `ProblemCode::Forbidden`. | low | rejet | Le corps du 500 n'a pas de `code` (`internal: true`), et aucun appelant ne teste `code()` sur un 500. Le correctif change le type. |
| 13 | `tests/api.rs:267` : le commentaire dit `409`, mais l'assertion attend `202`, et un cas manque. | high | patch | Même cause que le constat 1, corrigé avec lui. |
| 14 | Absence de test chronométré pour AD-24. | false | rejet | Le plan prévoit un contrôle manuel. `codeur` a mesuré entre 23 et 47 ms pour les deux branches. |

## Design Notes

- Une seule instance de `identity` : limiteurs `governor` en mémoire (AD-25). Clé « identifiant » normalisée en minuscules. L'IP vient de `X-Forwarded-For`, que seul `web` pose.
- Corps uniforme `401 invalid_credentials` : même `problem+json` octet pour octet, construit par une seule fonction.
- Vol présumé : supprimer la session et écrire `identity.session.revoked` en outbox dans la même transaction.
- Activation : `UPDATE users SET status='active'` + ligne `identity.profile.updated` dans la transaction qui consomme le jeton.
- Un nouveau lien de vérification marque `used_at` sur les liens non servis du même but et du même compte (AD-22).
- Travailleurs (e-mails, purge) : tâches `tokio` dans le processus, sélection `FOR UPDATE SKIP LOCKED`.

## Verification

**Commands:**
- `cargo test --workspace` -- expected: vert, dont `-p common` et `-p identity`.
- `cargo clippy --workspace -- -D warnings` -- expected: aucun avertissement.
- `docker compose -f compose.yaml -f compose.dev.yaml up -d` -- expected: services sains.

**Manual checks (if no CLI):**
- Parcours `curl` de la story ; e-mails visibles dans Mailpit ; `psql` : `password_hash` commence par `$argon2id$`, ligne `identity.profile.updated` après activation.
