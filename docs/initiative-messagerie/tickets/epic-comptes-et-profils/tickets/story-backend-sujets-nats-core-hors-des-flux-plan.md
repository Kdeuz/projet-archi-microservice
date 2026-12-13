---
title: 'Backend : sujets NATS core hors des flux'
type: refactor
ticket: '13'
created: '2026-12-09'
status: done
baseline_revision: '324b032b1fe7ea16401f45ab0eb70c0175876181'
route: full
route_source: pinned
risk: low
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/adr/ADR-0006-sujets-nats-core-hors-des-flux.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E01-REQ-18, E01-REQ-41

**Problem:** La requête NATS core `identity.session.check` tombe sous le flux `IDENTITY` (`identity.>`). Chaque ouverture de WebSocket stocke donc un message 7 jours, JetStream répond un PubAck, et « no responders » n'arrive jamais : sans `identity`, `gateway` attend les 500 ms complètes avant de fermer en `1013`.

**Approach:** Appliquer ADR-0006 : le sujet devient `rpc.identity.session.check` dans `identity` et `gateway`. `gateway` passe par la requête du client NATS, avec un délai de 500 ms, et traite « no responders » comme une absence de réponse.

## Boundaries & Constraints

**Always:** Aucun sujet NATS core ne tombe sous le sujet d'un flux JetStream (ADR-0006). Toute erreur de la vérification (délai, aucun répondeur, erreur NATS, réponse illisible) ferme en `1013` sans publier de présence. Une session inactive ferme en `4003`.

**Never:** Pas de configuration pour le sujet : c'est une valeur du contrat. Ne pas toucher aux flux (`identity.>`, `media.>`), à `gateway.presence.changed` ni à `delivery.<user_id>`. Ne pas purger les anciens messages `identity.session.check` du flux : l'âge maximal de 7 jours les efface. Ne pas modifier `verify_open` ni la logique `4001`/`4003`. Ne pas modifier les tickets ni les plans des stories passées. Mesure des temps de réponse : spike 1.14.

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E01-REQ-18 | Session vivante | `identity` répond `active: true` | `presence.self`, présence publiée ; aucun message ajouté au flux `IDENTITY` | No error expected |
| E01-REQ-41 | Session révoquée ou compte supprimé | `identity` répond `active: false` | fermeture `4003`, aucune présence | — |
| E01-REQ-18 | `identity` absent | aucun abonné à `rpc.identity.session.check` | fermeture `1013` avant 500 ms, aucune présence | « no responders » = absence de réponse |
| E01-REQ-18 | Répondeur muet | un abonné ne répond pas | fermeture `1013` après 500 ms, aucune présence | délai de la requête |

</frozen-after-approval>

## Code Map

- `services/identity/src/session_check.rs` -- `SUBJECT` (l. 13), doc du module (l. 1), deux messages `tracing` qui citent l'ancien sujet. `check` et le répondeur ne changent pas.
- `services/gateway/src/ws.rs` -- `CHECK_SUBJECT` (l. 31), `CHECK_TIMEOUT` (l. 32, garder), `check_session` (l. 84-108 : boucle sur une inbox, à remplacer), doc du module (l. 1 et 3). `futures_util::StreamExt` (l. 20) ne sert qu'à `check_session` : l'enlever s'il devient inutile.
- `services/gateway/src/events.rs:2` -- doc qui cite l'ancien sujet.
- `services/gateway/tests/ws.rs` -- l. 1-297 : aides partagées (`token`, `Harness`, `Watch`, `frame`, `expect_self`, `expect_silence`, `close_code`, `status_of`, `activity`). Le répondeur simulé (l. 103-125) s'abonne à l'ancien sujet. Tests `inactive_session_at_open_closes_4003_without_presence` (l. 348) et `unanswered_check_closes_1013_after_500ms_without_presence` (l. 359) à garder tels quels.
- `async-nats` 0.53.0 (source locale `~/.cargo/registry/src/*/async-nats-0.53.0`) : `Client::send_request` (`client.rs:659`) ; `Request::timeout(Option<Duration>)` (`client.rs:1167`) ; statut `NO_RESPONDERS` rendu en `RequestErrorKind::NoResponders` (`client.rs:703`) ; `Stream::get_last_raw_message_by_subject` (`jetstream/stream.rs:620`), erreur `LastRawMessageErrorKind::NoMessageFound` (l. 2388, `PartialEq`).
- `compose.test.yaml` -- NATS de test (port 4223) et PostgreSQL (5433). Aucun service `identity` n'y tourne.

## Tasks & Acceptance

**Execution:**
- [x] `services/identity/src/session_check.rs` -- `SUBJECT` vaut `rpc.identity.session.check` ; doc et messages `tracing` citent ce sujet -- ADR-0006.
- [x] `services/gateway/src/ws.rs` -- `CHECK_SUBJECT` vaut `rpc.identity.session.check` ; `check_session` suit l'exemple des Design Notes ; doc du module et de `check_session` à jour (plus de PubAck) -- ADR-0006.
- [x] `services/gateway/src/events.rs` -- doc l. 2 cite le nouveau sujet.
- [x] `services/gateway/tests/support/mod.rs` (nouveau) -- y déplacer les aides des l. 1-297 de `tests/ws.rs`, avec `#![allow(dead_code)]`. Découper `Harness::start` : `Harness::without_identity(idle)` monte tout sauf le répondeur ; `Harness::start(idle)` l'appelle puis abonne le répondeur à la constante de test `CHECK_SUBJECT = "rpc.identity.session.check"`.
- [x] `services/gateway/tests/ws.rs` -- `mod support;` et ses imports ; ajouter un test : session active, ouverture, `expect_self`, puis `get_last_raw_message_by_subject(CHECK_SUBJECT)` sur le flux `IDENTITY` rend `NoMessageFound`.
- [x] `services/gateway/tests/no_responders.rs` (nouveau) -- un seul test : `Harness::without_identity(300)`, ouverture, fermeture `1013` en moins de `500 ms`, `expect_none` sur la présence.

**Acceptance Criteria:**
- E01-REQ-18: WHEN `gateway` vérifie la session d'un WebSocket, `gateway` shall envoyer la requête sur `rpc.identity.session.check`.
- E01-REQ-18: WHEN un WebSocket s'ouvre, the system shall ajouter aucun message au flux `IDENTITY`.
- E01-REQ-41: IF `identity` répond `active: false`, THEN `gateway` shall fermer le WebSocket en `4003`.
- WHEN on cherche `identity.session.check` sans le préfixe `rpc.` dans `services/`, the search shall ne rien trouver.

## Implementation Notes

- Le serveur NATS 2.15 rend `NoMessageFound` pour un sujet hors du flux : le test du flux `IDENTITY` l'asserte tel quel.
- `cargo fmt` n'a changé aucun fichier hors du plan.
- Vérification : `gateway` (12 tests unitaires, `no_responders` 1, `ws` 18) et `identity` (3 tests unitaires, `api` 69, `relay` 10) sont verts. `clippy -D warnings`, `fmt --check` et la recherche de l'ancien sujet ne signalent rien.

## Plan Change Log

## Review Triage Log

**Passe 1 (lentille `quick`)** : high 0, medium 0, low 0, false 2, maybe-false 0. Aucun correctif.

| # | Constat | Verdict | Route | Preuve |
|---|---|---|---|---|
| 1 | `open_adds_no_message_to_the_identity_stream` ne peut pas échouer : il interroge le sujet littéral `rpc.…`, que le flux `identity.>` ne capte jamais. | false | reject | Toute régression de `gateway` vers un sujet sous `identity.>` fait échouer ce test, à `expect_self`, et les 17 autres tests de `ws.rs`, car le répondeur littéral ne répond plus. Le test n'atteint l'assertion du flux que si le sujet de `gateway` égale le littéral. Il vérifie alors le sujet réellement envoyé. Il échoue aussi si le sujet du contrat ou les sujets du flux changent ensemble. |
| 2 | `no_responders` instable si un lanceur parallèle (`cargo nextest`) exécute les binaires en même temps. | false | reject | Le dépôt n'a ni `.config/nextest.toml` ni mention de nextest. La vérification du plan et des stories passées utilise `cargo test`, qui lance les binaires l'un après l'autre. Aucun autre binaire de test n'abonne de répondeur (`run_responder` n'est lancé que par `main.rs`). |

## Design Notes

- **`check_session`.** Le client NATS gère l'inbox, le délai et « no responders ». La première réponse est celle d'`identity`, puisqu'aucun flux ne capte plus le sujet.

```rust
async fn check_session(state: &AppState, sid: Uuid) -> Result<CheckReply, ()> {
    let request = Request::new()
        .payload(json!({ "session_id": sid }).to_string().into())
        .timeout(Some(CHECK_TIMEOUT));
    let reply = state.nats.send_request(CHECK_SUBJECT, request).await.map_err(|_| ())?;
    serde_json::from_slice(&reply.payload).map_err(|_| ())
}
```

- **Binaire de test à part pour « no responders ».** Dans `tests/ws.rs`, chaque test monte son répondeur, en parallèle, sur un seul NATS : un abonné existe toujours. `cargo test` lance les binaires de test l'un après l'autre. Pendant `no_responders`, personne n'est donc abonné.
- **Aides partagées.** `tests/support/mod.rs` évite de copier le harnais. Chaque binaire n'en utilise qu'une partie, d'où `#![allow(dead_code)]`.
- **Sujet littéral dans les tests.** Le répondeur simulé s'abonne à la chaîne du contrat, pas à `gateway::ws::CHECK_SUBJECT`. Un écart entre `gateway` et le contrat fait donc échouer les tests.
- **Constante par service.** `identity` et `gateway` gardent chacun leur constante. Le contrat fait foi ; `common` ne porte pas de sujet.
- **Déploiement.** `identity` et `gateway` partent ensemble. Une version mélangée ferme en `1013` et le client réessaie.
- **Erreur du flux.** Si le serveur rend une autre erreur que `NoMessageFound` pour un sujet hors du flux, noter le genre observé dans Implementation Notes et l'asserter.

## Verification

**Commands:**
- `docker compose -f compose.test.yaml up -d --wait` -- expected: PostgreSQL et NATS de test prêts.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test -p gateway -p identity` -- expected: vert, dont le test du flux `IDENTITY` et `no_responders`.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: aucun avertissement.
- `grep -rn 'identity\.session\.check' services/ | grep -v 'rpc\.identity\.session\.check'` -- expected: aucune ligne.
