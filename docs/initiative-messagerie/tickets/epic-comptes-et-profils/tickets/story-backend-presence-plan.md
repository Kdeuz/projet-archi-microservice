---
title: 'Backend : présence'
type: feature
ticket: '7'
created: '2026-12-09'
status: done
baseline_revision: '1845ec4dd23c1ccfd37fb921f57eb8b18b078a90'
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
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/tickets/story-backend-presence.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E01-REQ-13, E01-REQ-18, E01-REQ-28, E01-REQ-29, E01-REQ-30, E01-REQ-31, E01-REQ-32, E01-REQ-45

**Problem:** Un utilisateur ne peut ni choisir son état ni voir son état effectif. Le service `gateway` n'existe pas, `identity` ne répond pas à `identity.session.check`, et la déconnexion ne publie aucune révocation : une session fermée garderait ses WebSocket.

**Approach:** Ajouter à `identity` `PUT /me/presence`, le répondeur `identity.session.check` et `identity.session.revoked` à la déconnexion. Créer `gateway` : WebSocket `/ws`, calcul en mémoire de l'état effectif (AD-26), `presence.self` aux seules connexions de l'utilisateur, `gateway.presence.changed` sur NATS core, consommateur JetStream éphémère pour l'état choisi et les révocations.

## Boundaries & Constraints

**Always:**
- Les exigences EARS de [la story](story-backend-presence.md#requirements) font foi, une par une ; ce plan ne les reformule pas.
- Sujets, trames, codes de fermeture, délai 500 ms et bornes : ceux de `contract.yaml`. `idle_after_seconds` (300) en variable d'environnement, valeur du contrat par défaut.
- AD-19 : `gateway` sans base ; consommateur éphémère, livraison `new`, sur le flux `IDENTITY`, filtres `identity.presence.chosen` et `identity.session.revoked` ; effets idempotents.
- AD-20 : jeton vérifié par `common` (signature par `kid`, `iss`, `aud`). Seul `exp` dépassé distingue `4001` de `401`.
- AD-26 : état effectif selon le diagramme de l'arch-epic ; un `gateway.presence.changed` seulement quand l'état vu par les autres change ; rien publié tant que l'état choisi est inconnu.
- E01-REQ-45 : une trame `presence.self` ne part qu'aux WebSocket dont le jeton porte le `sub` de cet utilisateur.
- Risque haut : rien publié entre l'acceptation du WebSocket et la réponse positive de `identity.session.check`.
- `PUT /me/presence` et la déconnexion écrivent leur événement dans la transaction de leur effet (ADR-0002).

**Never:**
- `identity.user.deleted` dans `gateway` : story 1.10.
- Destinataires de `gateway.presence.changed`, `delivery.<user_id>` : E02 (`core`).
- Écrans, reconnexion et envoi de `activity` par le client : story 1.8.
- Modifier `web/Caddyfile` ou les révocations des stories 1.1 et 1.3.
- Une base ou un état durable dans `gateway`.

## I/O & Edge-Case Matrix

Les lignes de la [table Verification de la story](story-backend-presence.md#verification) font foi. Cas ajoutés par le plan :

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| session.check | Session expirée ou compte non `active` | `expires_at` passé ; `status` `unverified` | `active: false` | — |
| E01-REQ-28 | Sans jeton | `PUT /me/presence` sans cookie | `401 unauthenticated` | — |
| Origine | `Origin` absent | ouverture de `/ws` sans en-tête | `403`, pas d'upgrade | — |
| E01-REQ-18 | Révocation pendant la vérification | `identity.session.revoked` du `sid` avant la réponse | fermeture `4003` ; aucune présence publiée | — |
| E01-REQ-13 | Déconnexion d'une session déjà supprimée | `DELETE /sessions/current` | `204` ; aucune ligne `identity.session.revoked` | — |

</frozen-after-approval>

## Code Map

- `crates/common/src/auth.rs:47-67` -- `TokenVerifier::verify`. Ajouter `verify_ignoring_expiry(token) -> Result<Claims, Problem>` : mêmes contrôles, `validate_exp = false`. `gateway` compare `exp` à l'heure. `cookie_value` (l. 120) lit le cookie.
- `crates/common/src/service.rs` -- `healthcheck`, `shutdown` : réutiliser tels quels.
- `crates/common/src/outbox.rs:47` -- `ensure_stream` : les tests de `gateway` créent `IDENTITY` par lui.
- `crates/common/src/consumer.rs` -- motif de reprise (flux absent : réessai toutes les 5 s). Pas réutilisable tel quel : durable et PostgreSQL.
- `services/identity/src/routes/me.rs` -- ajouter `put_presence` ; `ApiJson` rejette un état hors enum en `422 validation_failed`.
- `services/identity/src/routes/mod.rs:31` -- route `/me` : ajouter `/me/presence` (`put`).
- `services/identity/src/routes/sessions.rs:216-225` -- `logout` : transaction, `DELETE … RETURNING id`, puis `outbox::write` de `identity.session.revoked` comme l. 184-190.
- `services/identity/src/session_check.rs` (nouveau) -- `check(pool, session_id) -> Value` et `run_responder(client, pool)`.
- `services/identity/src/main.rs:30-31` -- garder le client NATS (`nats.clone()`) avant `jetstream::new` ; lancer `run_responder`.
- `services/identity/migrations/0002_users.sql:7` -- `chosen_presence` existe déjà, défaut `online` : aucune migration.
- `services/identity/tests/api.rs` -- réutiliser `Api`, `active_session`, `count` ; ajouter une aide `put_json_cookie`.
- `services/gateway/` (nouveau) -- `Cargo.toml`, `Dockerfile` (copie de `services/media/Dockerfile`, sans `/data`), `src/{lib,main,config,state,presence,ws,events}.rs`, `tests/ws.rs`.
- `Cargo.toml` -- axum feature `ws` dans `gateway` ; client de test `tokio-tungstenite` par `cargo add --dev`, à la version déjà résolue par axum dans `Cargo.lock`.
- `compose.yaml:1-2,100-131` -- service `gateway` sur le modèle de `media` : `NATS_URL`, `IDENTITY_JWT_PUBLIC_KEYS`, `WEB_ORIGIN: ${PUBLIC_BASE_URL:-http://localhost:8080}`, `IDLE_AFTER_SECONDS`, dépend de `nats` ; retirer le commentaire « arrive avec la story 7 ».

À ne pas changer : `web/Caddyfile` (route `/ws` posée), `consumer.rs`, `outbox.rs`, migrations existantes.

## Tasks & Acceptance

**Execution:**
- [x] `crates/common/src/auth.rs` -- `verify_ignoring_expiry` + test unitaire (jeton expiré accepté, `kid` inconnu et `aud` fausse refusés) -- `4001` distinct de `401`.
- [x] `services/identity/src/{routes/me.rs,routes/mod.rs,routes/sessions.rs,session_check.rs,lib.rs,main.rs}` -- `PUT /me/presence`, répondeur, révocation à la déconnexion.
- [x] `services/identity/tests/api.rs` -- lignes `identity` de la story et de la matrice ; `session_check::check` appelé en direct.
- [x] `services/gateway/src/presence.rs` -- registre en mémoire et calcul de l'état effectif, horloge passée en paramètre ; tests unitaires : 300 s sans activité, retour d'activité, deux `activity` sans publication, `offline` choisi, dernière connexion fermée, état choisi inconnu.
- [x] `services/gateway/src/{config,state,ws,events,lib,main}.rs`, `Cargo.toml`, `Dockerfile` -- `/health`, `/ws`, consommateur éphémère, balayage d'inactivité -- tracer bullet de l'ouverture.
- [x] `services/gateway/tests/ws.rs` -- une ligne `gateway` de la story ou de la matrice par test, contre le NATS de `compose.test.yaml` ; `IDLE_AFTER_SECONDS` à 1 pour E01-REQ-29.
- [x] `compose.yaml` -- service `gateway`.

**Acceptance Criteria:**
- WHEN la pile `compose` démarre, `gateway` shall répondre `200` à `GET /health` et créer son consommateur éphémère sur `IDENTITY`.
- WHEN un client suit le parcours Verify de la story par `websocat` et `curl`, each step shall donner la trame ou le code de fermeture attendu.
- WHILE `IDENTITY` n'existe pas encore, `gateway` shall réessayer son consommateur sans s'arrêter.

## Implementation Notes

## Plan Change Log

## Review Triage Log

| # | Lens | Location | Finding | Verdict | Route | Evidence |
|---|------|----------|---------|---------|-------|----------|
| 1 | quick | `services/gateway/src/events.rs` `consume` | Une erreur du flux de messages est journalisée puis ignorée ; le consommateur n'est jamais recréé. | medium | patch | async-nats 0.53.0 `pull.rs` : `MissingHeartbeat` et `Pull` rendent `Some(Err)` sans `terminate()`. Après une coupure NATS, le consommateur éphémère disparaît et les révocations ne s'appliquent plus. |
| 2 | quick | `services/gateway/src/ws.rs` `connection` | Une révocation reçue entre `try_recv` et `mark_ready` laisse publier `online` avant la fermeture `4003`. | medium | patch | `revoke` pousse `Close` dans le canal, invisible à `mark_ready` sous le verrou. La fenêtre est courte mais publie la présence d'une session révoquée. |
| 3 | quick | `services/gateway/src/presence.rs` `mark_ready` | `get_or_insert` garde un état choisi en cache au lieu de celui de `identity.session.check`. | medium | patch | Le plan dit « l'état choisi de la réponse s'applique ». Un `identity.presence.chosen` perdu reste faux tant qu'une connexion vit. |
| 4 | quick | `services/gateway/src/presence.rs` `published` | `published` démarre à `offline` : un état choisi `offline` n'est jamais publié. | medium | patch | Le plan fixe `published: Option<Status>`. Après un redémarrage de `gateway`, un utilisateur invisible reste vu `online` par les autres (E01-REQ-31). |
| 5 | quick | `contract.yaml` `IDENTITY`, `ws.rs` `check_session` | Le flux `IDENTITY` (`identity.>`) capte la requête core `identity.session.check`. | medium | defer | Chaque ouverture stocke un message 7 j et reçoit un PubAck ; « no responders » n'arrive jamais. La correction change le contrat : ADR ou RFC. |
| 6 | quick | `services/identity/src/session_check.rs` `run_responder` | Échec de `queue_subscribe` : la tâche s'arrête sans signal. | low | reject | Échec très rare (client NATS déjà connecté) ; la correction restructure le démarrage. |
| 7 | quick | `services/gateway/tests/ws.rs` révocation pendant la vérification | La révocation peut précéder `register_pending` : test instable. | low | patch | `connect` rend la main au `101`, `on_upgrade` inscrit ensuite. Une attente courte avant la publication suffit. |
| 8 | quick | `services/gateway/Cargo.toml` | `tokio-tungstenite` hors `[workspace.dependencies]`, version sans source. | false | reject | Le plan demande `cargo add --dev` ; `Cargo.lock` ne porte qu'une version, 0.29.0, celle d'axum. |
| 9 | quick | `services/gateway/src/ws.rs` `connection` | `exp <= now` ferme en `4001` un jeton que `verify` accepte encore. | low | patch | `jsonwebtoken` refuse seulement `exp < now` (leeway 0). Correction directe : `<`. |
| 10 | quick | `services/gateway/src/lib.rs` `run_publisher` | `occurred_at` posé à l'envoi, pas au calcul. | low | reject | Canal non borné vidé aussitôt ; écart négligeable, la correction ajoute un champ. |
| 11 | quick | `services/gateway/tests/ws.rs` | Aucun test de reprise quand `IDENTITY` manque. | low | reject | Le NATS de test est partagé et `IDENTITY` y existe déjà ; le cas se vérifie à la main sur la pile `compose`. |

## Design Notes

- **Ordre de l'ouverture.** Avant l'upgrade : `Origin` égale `WEB_ORIGIN`, sinon `403` (absent compris : un navigateur l'envoie toujours) ; cookie `access_token` vérifié par `verify_ignoring_expiry`, sinon `401`. Après l'upgrade : `exp` passé, fermeture `4001`. Sinon la connexion s'inscrit **en attente** (son `sid` est connu des révocations), puis `client.request("identity.session.check", {session_id})` sous `tokio::time::timeout(500 ms)`. Délai ou erreur NATS (dont « pas de répondeur ») : `1013`. `active: false`, ou révocation reçue pendant l'attente : `4003`. Succès : la connexion devient **prête**, reçoit `presence.self`, et l'état choisi de la réponse s'applique. `max_message_size` du WebSocket : 4 Kio.
- **Registre** (`presence.rs`). `tokio::sync::Mutex<HashMap<user_id, UserEntry>>`. `UserEntry` : `chosen: Option<Status>`, connexions `conn_id -> (sid, ready, mpsc::UnboundedSender<Outbound>)`, `last_activity: Instant`, `last_self: Option<(chosen, effective)>`, `published: Option<Status>`. Après chaque événement, `recompute(now)` : effectif par le diagramme (aucune connexion prête = `offline`) ; `(chosen, effective)` changé : `presence.self` aux connexions prêtes ; effectif différent de `published` et `chosen` connu : publication. Les envois se font sous le verrou, pour garder l'ordre. La fermeture de la dernière connexion publie `offline` si `published` diffère, puis retire l'entrée.
- **Inactivité.** Une tâche balaie le registre chaque seconde et appelle `recompute(Instant::now())`. `last_activity` vaut l'instant de création de l'entrée, puis de chaque trame `activity` d'une connexion prête. Trame inconnue ou mal formée : ignorée.
- **Consommateur** (`events.rs`). Pull consumer éphémère, `DeliverPolicy::New`, `AckPolicy::None`, `filter_subjects` des deux sujets. Flux absent ou flux de messages coupé : recréation après 5 s. `identity.presence.chosen` : met à jour `chosen` si l'utilisateur a une entrée, sinon rien. `identity.session.revoked` : `Outbound::Close(4003)` à chaque connexion, prête ou en attente, dont le `sid` figure dans `session_ids`. `events::open(js)` rend le flux de messages : les tests l'attendent avant de publier.
- **Répondeur `identity`.** `queue_subscribe("identity.session.check", "identity")`, une tâche par message. `active` = session présente, `expires_at > now()`, compte `active`. Réponse `{active: true, chosen_presence}`, sinon `{active: false, chosen_presence: "offline"}` (forme du contrat ; `gateway` ignore l'état quand `active` est faux). Requête mal formée : `active: false`. Erreur de base : aucune réponse, donc `1013`.
- **Tests de `gateway`.** Serveur réel sur `127.0.0.1:0`, NATS de `compose.test.yaml`. Les tests tournent en parallèle sur un seul NATS : chaque test répond à `identity.session.check` pour ses seuls `sid` et filtre `gateway.presence.changed` par son `user_id`. Le cas `1013` utilise un `sid` qu'aucun répondeur ne connaît.
- **Code répété.** `Dockerfile`, `main` et `config` copient le motif de `media` : un service, un dossier autonome (AD-2), comme décidé à la story 1.5.

## Verification

**Commands:**
- `docker compose -f compose.test.yaml up -d --wait` -- expected: `postgres` et `nats` sains.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test --workspace` -- expected: vert, dont `cargo test -p identity` et `cargo test -p gateway`.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: aucun avertissement.

**Manual checks (if no CLI):**
- Pile `compose` : parcours Verify de la story ; `websocat` passe `-H 'Origin: http://localhost:8080'` et le cookie `access_token`.
