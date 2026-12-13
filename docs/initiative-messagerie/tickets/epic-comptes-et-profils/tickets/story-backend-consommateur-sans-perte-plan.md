---
title: 'Backend : consommateur sans perte'
type: feature
ticket: '12'
created: '2026-12-09'
status: done
baseline_revision: 'e404ba8542ce206eb4b58877c75be90cd5c306bd'
route: full
route_source: pinned
risk: high
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/adr/ADR-0005-consommateur-sans-perte.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E01-REQ-42

**Problem:** Le consommateur durable accuse un message au dixième échec : une panne de PostgreSQL de plus de 45 s environ perd un événement. Un effet hors base (`after_commit`) se perd si le processus tombe entre le commit et l'effet : un fichier du volume `media` reste pour toujours après une suppression de compte (E01-REQ-42).

**Approach:** Appliquer ADR-0005, option A. Livraisons sans limite et `Nak` exponentiel plafonné à 60 s. L'effet hors base est noté dans `pending_effects` dans la transaction de `processed_events`, exécuté après le commit, puis rejoué chaque minute jusqu'à réussite.

## Boundaries & Constraints

**Always:**
- Un échec de traitement n'est jamais accusé. Seule une enveloppe illisible est accusée et écartée.
- Délai de `Nak` : 1 s à la première livraison, doublé à chaque livraison, 60 s au plus. `warn` à chaque échec ; `error` à partir de la dixième livraison.
- `pending_effects` (`event_id uuid pk`, `done jsonb`, `created_at timestamptz`) s'écrit dans la transaction qui insère `processed_events`.
- `after_commit` rend `Result<(), BoxError>` et reste idempotent : fichier ou objet déjà absent compte comme effacé.
- La ligne `pending_effects` ne disparaît qu'après un `after_commit` réussi.
- La valeur « sans limite » de `max_deliver` est citée avec sa source dans `docs/veille/`.
- Décision (porteur, 2026-12-09) : délais injectables. `run` reçoit un `Backoff { first, max }` ; `identity` et `media` passent la constante de production (1 s, 60 s). Le test « au-delà de 10 livraisons » passe des délais courts (20 ms, 100 ms). Le test de panne de base garde les délais de production et une coupure réelle de plus de 60 s.

**Never:**
- Pas de balayage du volume ni du seau (option B écartée).
- Pas d'effet hors base avant le commit (option D écartée).
- Ne pas toucher l'effacement du seau fait par `DELETE /me` hors du consommateur (ADR-0005, hors du choix).
- Ne pas toucher le consommateur éphémère de `gateway`, ni les sujets `rpc.*` (story 1.13).
- Ne pas arrêter le conteneur PostgreSQL partagé de `compose.test.yaml` dans un test : sa base est en tmpfs et sert aux autres tests en parallèle.

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E01-REQ-42 | Échec durable de `handle` | `handle` échoue à chaque livraison, au-delà de 10 | Message jamais accusé ; redélivré avec délai plafonné à 60 s | `error` journalisé dès la 10ᵉ livraison |
| E01-REQ-42 | Panne de base | PostgreSQL injoignable plus de 60 s pendant un traitement | L'événement s'applique au retour de la base, une seule fois | `warn` puis `error`, `Nak` |
| E01-REQ-42 | `after_commit` échoue | Effacement du fichier ou de l'objet en erreur | Événement accusé ; ligne `pending_effects` gardée ; rejoué jusqu'à réussite, puis ligne supprimée | `warn` à chaque échec |
| E01-REQ-42 | Arrêt entre commit et `after_commit` | Ligne `pending_effects` présente, fichier encore sur le volume | Le rejeu efface le fichier et supprime la ligne | Aucune |
| E01-REQ-42 | Effet déjà fait | Fichier ou objet déjà absent au rejeu | Compte comme réussi ; ligne supprimée | Aucune |
| E01-REQ-42 | Enveloppe illisible | JSON invalide | Accusé et écarté, comme avant | `error` journalisé |

</frozen-after-approval>

## Code Map

- `crates/common/src/consumer.rs` -- tout le mécanisme. `MAX_DELIVER` (l. 22), `EventHandler` (l. 41-59 : `Done: Send`, `after_commit(&self, &Envelope, Done) -> ()` par défaut vide), `process` (l. 63-82 : insère `processed_events`, `handle`, commit, `after_commit`), `run` (l. 97-139 : boucle sur `messages.next()`, purge toutes les 10 min), `open` (l. 141-163 : `get_or_create_consumer`, n'applique pas une nouvelle config à un durable existant), `handle_message` (l. 165-199 : branche d'abandon `delivered >= MAX_DELIVER`, `Nak` linéaire).
- `crates/common/src/outbox.rs` -- `BoxError` à réutiliser. Ne pas changer.
- `crates/common/src/export.rs` -- `delete_objects` journalise ses erreurs et ne rend rien ; à faire rendre `Result` (objet absent = succès). `delete_parts` l'appelle aussi : garder son comportement.
- `services/identity/src/events.rs:83` -- `after_commit` appelle `export::delete_objects` ; rendre son erreur.
- `services/media/src/events.rs:93` -- `after_commit` efface `files_dir/<id>`, `NotFound` ignoré ; rendre la première autre erreur au lieu de la journaliser.
- `services/{identity,media}/src/main.rs` -- appels de `consumer::run` (identity l. 56, media l. 45).
- `services/identity/migrations/` (prochaine : `0007`), `services/media/migrations/` (prochaine : `0005`) -- `0001_common_tables.sql` identique dans les deux ; ajouter `pending_effects` par une nouvelle migration en avant.
- `services/identity/tests/relay.rs:189-290` -- `Counting` (`type Done = ()`) et le test du consommateur réel contre NATS ; l. 273 asserte `max_deliver == 10` : à changer.
- `services/media/tests/api.rs` -- tests `consumer::process` avec `#[sqlx::test(migrator = "MIGRATOR")]` (l. 397-440, 712-770) : modèle du test d'arrêt simulé.
- `async-nats` 0.53.0 : `Stream::create_consumer` crée ou met à jour un durable (doc de `stream.rs`, l. 722) ; `pull::Config::max_deliver: i64` n'est pas sérialisé à 0.
- `compose.test.yaml` -- PostgreSQL (port 5433) et NATS (4223) de test, base en tmpfs.

## Tasks & Acceptance

**Execution:**
- [x] `services/identity/migrations/0007_pending_effects.sql`, `services/media/migrations/0005_pending_effects.sql` -- table `pending_effects` du schéma d'ADR-0005 -- table commune.
- [x] `crates/common/src/consumer.rs` -- (1) `max_deliver: -1`, sans limite ([veille](../../../../veille/max-deliver-sans-limite.md)) ; `open` par `create_consumer` pour mettre à jour un durable existant ; (2) `pub struct Backoff { first, max }` et `pub const BACKOFF` (1 s, 60 s), paramètre de `run` ; `Backoff::nak_delay(delivered) -> Duration` pure, branche d'abandon supprimée, `warn`/`error` selon la livraison ; (3) `Done: Serialize + DeserializeOwned + Send`, `after_commit(&self, done) -> Result<(), BoxError>` sans enveloppe, défaut `Ok(())` ; (4) `process` écrit `pending_effects` dans la transaction, puis après commit appelle `after_commit` et supprime la ligne si `Ok` ; un échec d'`after_commit` est journalisé et `process` rend `Ok(true)` ; (5) `replay_pending(pool, handler)` rejoue les lignes de plus d'une minute ; `run` l'appelle chaque minute par `tokio::select!` entre `messages.next()` et un `interval` ; (6) doc du module à jour -- ADR-0005.
- [x] `crates/common/src/export.rs` -- `delete_objects` rend `Result<(), BoxError>`, objet absent = succès -- effet rejouable.
- [x] `services/identity/src/events.rs`, `services/media/src/events.rs` -- `after_commit` rend son erreur -- rejeu.
- [x] `services/identity/src/main.rs`, `services/media/src/main.rs` -- passer `consumer::BACKOFF` à `run`.
- [x] `crates/common/src/consumer.rs` (`#[cfg(test)]`) -- `BACKOFF.nak_delay` : 1, 2, 4 … 32, puis 60 s pour 7 à 1000 livraisons ; pas de dépassement d'entier.
- [x] `services/identity/tests/relay.rs` -- (a) config du durable : `max_deliver` sans limite, durable existant à 10 mis à jour ; (b) `handle` qui échoue, `Backoff` 20 ms / 100 ms, au moins 12 livraisons : jamais accusé (`num_ack_pending` ou `num_pending` ≥ 1, aucune ligne `processed_events`) ; (c) panne de base : pool du consommateur passé par un relais TCP du test vers PostgreSQL, `BACKOFF` de production, relais coupé 65 s puis rouvert, l'effet s'applique une fois -- E01-REQ-42.
- [x] `services/identity/tests/relay.rs` ou `services/identity/tests/api.rs` -- `after_commit` qui échoue deux fois : ligne gardée, `replay_pending` la rejoue, ligne supprimée.
- [x] `services/media/tests/api.rs` -- arrêt simulé : `identity.user.deleted` traité avec un `after_commit` qui échoue (ou ligne `pending_effects` et fichier posés à la main), `created_at` reculé de 2 min, `replay_pending` efface le fichier et la ligne.

**Acceptance Criteria:**
- E01-REQ-42: WHEN un durable `identity` ou `media` existe déjà avec `max_deliver` 10, the system shall le passer sans limite au démarrage du consommateur.
- E01-REQ-42: WHILE une ligne `pending_effects` a plus d'une minute, the system shall rejouer son `after_commit` chaque minute jusqu'à réussite.
- E01-REQ-42: WHEN un `after_commit` réussit, the system shall supprimer sa ligne `pending_effects`.

## Implementation Notes

## Plan Change Log

## Review Triage Log

**Passe 1 (lentille `quick`)** : high 0, medium 3, low 4, false 0, maybe-false 0. Retenus : 5 patch. Rejetés : 2.

| # | Constat | Verdict | Route | Preuve |
|---|---|---|---|---|
| 1 | `delete_objects` s'arrête à la première erreur ; `delete_parts` (appelé par `DELETE /me`, `routes/me.rs:234`, et `exports.rs:102`) n'essaie plus les parts suivantes | medium | patch | Avant : une erreur journalisée par objet, boucle complète. Viole le « Never » sur `DELETE /me`. Correctif : essayer chaque nom, rendre la première erreur. |
| 2 | Rejeu et purge arrêtés tant que le flux ou NATS est indisponible (`tick` lu seulement dans le `select!` interne) | medium | patch | Les trois `sleep(RETRY_STREAM)` de `run` ne lisent pas `tick`. Contredit le critère « WHILE une ligne a plus d'une minute… chaque minute ». L'effacement du volume `media` ne dépend pas de NATS. |
| 3 | Le test de panne coupe la base avant tout traitement, pas « pendant un traitement » (matrice, ADR-0005 § Confirmation) | medium | patch | `relay.set(false)` avant le `spawn` de `run` : aucune transaction ouverte au moment de la coupure. |
| 4 | `replay_pending` : un `delete_pending` en échec (`?`) arrête la passe | low | patch | Correctif direct : journaliser et continuer, comme `process`. |
| 5 | Le rejeu dans la tâche du consommateur peut dépasser `ACK_WAIT` et faire relivrer des messages | low | reject | Il faut beaucoup de lignes dont l'effet expire en délai. Les doublons sont absorbés par `processed_events` ; seul le compteur `delivered` monte. Rare, et le correctif ajoute une borne. |
| 6 | Dès la 10ᵉ livraison, `error` remplace `warn` au lieu de s'y ajouter | low | reject | Les deux lectures d'ADR-0005 journalisent l'échec à chaque livraison. Écrire les deux niveaux doublerait seulement la ligne de journal. |
| 7 | Veille : `skip_serializing_if` affirmé « non revérifié » | low | patch | Source locale lue au planning : `async-nats-0.53.0/src/jetstream/consumer/pull.rs:2629`. Le code envoie `-1` ; il suffit de citer la ligne. |

## Design Notes

- **`after_commit` sans enveloppe.** Le rejeu n'a que `event_id` et `done` (schéma d'ADR-0005). Les deux implémentations ignorent déjà l'enveloppe. Signature : `after_commit(&self, done: Self::Done)`.
- **Une ligne par événement traité.** `process` écrit `pending_effects` même quand `done` est vide, puis la supprime aussitôt. Coût négligeable ; aucun cas particulier par type.
- **Rejeu dans la boucle.** `tokio::select!` évite un second `spawn`, un `Arc` et un `'static` sur `H`. La purge de `processed_events` peut passer sur le même tic.
- **Panne de base sans arrêter le conteneur.** Un relais TCP dans le test (`TcpListener` vers `127.0.0.1:5433`) ; le pool du consommateur se connecte au relais (`PgConnectOptions` du pool de `sqlx::test`, port changé). Couper = fermer les connexions et refuser les nouvelles.
- **`done` illisible au rejeu.** `error` journalisé, ligne gardée : l'effet empoisonné reste visible (ADR-0005, driver 4).

```rust
impl Backoff {
    pub fn nak_delay(&self, delivered: i64) -> Duration {
        let exp = (delivered.max(1) - 1).min(31) as u32;   // first · 2^(n-1)
        self.first.saturating_mul(1 << exp).min(self.max)
    }
}
```

## Verification

**Commands:**
- `docker compose -f compose.test.yaml up -d --wait` -- expected: PostgreSQL et NATS de test prêts.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test -p common -p identity -p media` -- expected: vert.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: aucun avertissement.

