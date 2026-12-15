---
title: 'Backend : réactions et épingles'
type: feature
ticket: '1'
created: '2026-12-15'
status: built
baseline_revision: 'd0c52677d0ac754db9cfae94d16f26cba5473308'
route: full
route_source: pinned
risk: high
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/contract.yaml
  - docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/arch-epic-messages-enrichis.md
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml
  - docs/veille/messages-enrichis.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E06-REQ-01, E06-REQ-02, E06-REQ-03, E06-REQ-04, E06-REQ-05, E06-REQ-06, E06-REQ-07, E06-REQ-08, E06-REQ-10, E06-REQ-11, E06-REQ-12, E06-REQ-13, E06-REQ-14, E06-REQ-15, E06-REQ-16, E06-REQ-17, E06-REQ-18, E06-REQ-19, E06-REQ-20 ; INV-1, INV-2, INV-4, INV-5, INV-7

**Problem:** Un membre ne peut ni réagir à un message ni l'épingler. Le message JSON de `core` est identique pour chaque destinataire : il ne sait pas porter un champ propre au lecteur (`reactions[].me`).

**Approach:** Migration `0024_reactions_and_pins`. Chemin commun des écritures enrichies (AD-68) dans un module `rich.rs` : accès, muet, amitié, droit, état du message, forme, plafond. Routes de réactions et d'épingles. Message lu en forme brute, puis rendu pour un lecteur. Étape d'effacement partagée par `delete` et `remove_message`.

## Boundaries & Constraints

**Always:** INV-1 (droit `manage_messages` relu par `core` dans la transaction), INV-2 (`Access::load` d'abord ; hors accès : `404`), INV-4 (`bump_seq` dans la transaction du changement ; aucun `seq` sans changement réel), INV-5 (MP : amitié acceptée), INV-7 (réactions et épingle effacées dans la transaction de la suppression ou du retrait). Ordre des contrôles : accès 404, muet 403, amitié 403, droit 403, état du message 409, forme 422, plafond 409. `reactions` ne révèle jamais l'identité des réacteurs : `{ emoji, count, me }` seuls. Aucune ligne d'audit pour une épingle.

**Never:** Aucune trame WebSocket nouvelle. Les champs JSON de E02 ne changent pas. Les écritures enrichies ne passent pas par `moderation_gate`. Hors story : réponses et mentions (6.2), fils (6.3), sondages (6.4), aperçus (6.6), compte supprimé et export (6.7), écrans (6.9). Aucun champ `reply_to`, `mentions`, `thread`, `poll`, `link_previews` dans cette story.

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E06-REQ-10, E06-REQ-03 | A réagit 👍 dans un salon | `PUT …/reactions/%F0%9F%91%8D` | `200`, message de A ; `message.updated` : `me` vrai pour A, faux pour B, `count` 1 | — |
| E06-REQ-13, INV-4 | A et B réagissent 👍 en même temps | deux `PUT` concurrents | `count` 2 ; deux `seq` distincts | — |
| E06-REQ-12 | emoji invalide | `a`, deux emoji, texte, chaîne de 4 Kio | — | `422 validation_failed` |
| E06-REQ-12 | formes d'emoji | `❤` sans U+FE0F ; ZWJ 👩‍💻 | réponse fixée par le test, identique à chaque appel | — |
| E06-REQ-14 | 21e emoji distinct ; emoji présent sur message plein | `PUT` | `409 reactions_full` ; `200` | — |
| E06-REQ-15 | même réaction deux fois ; retrait absent | `PUT`, `DELETE` | `200`, `seq` inchangé | — |
| E06-REQ-11 | B retire 👍 posé par A et B | `DELETE` de B | `count` 1, réaction de A gardée | — |
| E06-REQ-05 | C muet pose `a` | `PUT` | — | `403 member_muted` avec `muted_until`, avant le `422` |
| E06-REQ-04, INV-2 | membre sans accès au salon privé | réaction, épingle, `GET /pins` | — | `404 not_found` |
| E06-REQ-06, INV-5 | MP après retrait d'ami | réaction, épingle | — | `403 dm_refused` |
| E06-REQ-07 | message `removed` ; message `deleted` | réaction, épingle | — | `409 message_removed` ; `409 message_deleted` |
| E06-REQ-16, E06-REQ-17, INV-1 | B sans droit épingle ; A modérateur épingle | `PUT …/pin` | `403 permission_denied` ; `200`, `pinned_at` posé | — |
| E06-REQ-18 | chaque participant d'un MP épingle, désépingle | `PUT`, `DELETE …/pin` | `200` | — |
| E06-REQ-19 | 49 épingles, deux épingles concurrentes | deux `PUT` | une `200`, une `409 pins_full` | — |
| E06-REQ-20 | `GET /pins` | trois épingles | `pinned_at` le plus récent d'abord | — |
| E06-REQ-02 | `/changes` après une réaction manquée | `after_seq` ancien | le message revient avec `reactions` | — |
| E06-REQ-08, INV-7 | suppression, puis retrait, d'un message réagi et épinglé | `DELETE`, `POST …/removal` | `reactions` vide, `pinned_at` nul, aucune ligne restante | — |

</frozen-after-approval>

## Code Map

- `services/core/src/messages.rs` -- `begin(Write::Author)` (verrou, muet), `require_friends` (privée, à rendre `pub(crate)`), `bump_seq`, `lock_message`, `fetch_message`, `publish`, `deliver`, `delete`, `remove_message`, `history`, `changes`, `snapshot`. Réutiliser tel quel ; ne pas changer l'ordre de `send`, `edit`.
- `services/core/src/conversations.rs` -- `Access::load`, `Scope`, `recipients`, `message_columns`, `message_json` (aussi utilisé par `list_conversations`, dernier message).
- `services/core/src/alerts.rs:226,308,549` -- appelle `remove_message`, `fetch_message`, `publish` : suivre le nouveau type de message.
- `services/core/src/permissions.rs` -- `require(tx, space_id, user, "manage_messages")` rend `403 permission_denied`.
- `services/core/src/moderation.rs` -- `gate(&Value)` : lui passer le message rendu pour l'auteur.
- `services/core/src/config.rs` -- modèle des variables (`number("…", défaut)`).
- `crates/common/src/error.rs` -- `ProblemCode` : `as_str`, `status`.
- `services/core/tests/support/mod.rs` -- `Core`, `club`, `trio`, `open_dm`, `say`, `frames`. Mute et rôles : modèle dans `tests/sanctions.rs`, `tests/private_channels.rs`.
- `Cargo.toml` (workspace) -- `emojis = "0.9.1"` (veille `docs/veille/messages-enrichis.md`, § 4 ; vérifié par `cargo info emojis@0.9.1`).

## Tasks & Acceptance

**Execution:**
- [x] `services/core/migrations/0024_reactions_and_pins.sql` -- `message_reactions (message_id uuid REFERENCES messages ON DELETE CASCADE, user_id uuid NOT NULL, emoji text NOT NULL, created_at timestamptz NOT NULL DEFAULT now(), PRIMARY KEY (message_id, user_id, emoji))`, index `(message_id, created_at)` ; `messages.pinned_at timestamptz`, `pinned_by uuid` sans clé étrangère, index partiel `(conversation_id, pinned_at) WHERE pinned_at IS NOT NULL` -- schéma de l'arch-epic.
- [x] `Cargo.toml`, `services/core/Cargo.toml` -- ajouter `emojis` 0.9.1 -- validation d'une réaction.
- [x] `crates/common/src/error.rs` -- `ReactionsFull` (`reactions_full`), `PinsFull` (`pins_full`), tous deux `409` -- codes du contrat.
- [x] `services/core/src/config.rs` -- `message_max_reactions` (`MESSAGE_MAX_REACTIONS`, 20), `conversation_max_pins` (`CONVERSATION_MAX_PINS`, 50) -- `limits` du contrat.
- [x] `services/core/src/conversations.rs` -- type `Message` (forme brute, non sérialisable) ; `message_columns` lit `pinned_at` et `reactions` ; `Message::view(viewer)` rend le JSON du contrat ; `list_conversations` rend pour l'appelant -- voir Design Notes.
- [x] `services/core/src/messages.rs` -- `fetch_message` rend `Message` ; `publish` et `deliver` rendent une vue par destinataire ; chaque réponse HTTP rend la vue de l'appelant ; `history`, `changes` aussi ; `erase_rich(tx, message_id)` appelée par `delete` et `remove_message` après la mise à jour de l'état -- E06-REQ-01, E06-REQ-03, E06-REQ-08.
- [x] `services/core/src/alerts.rs` -- suivre le type `Message` ; `alert_json` rend la vue du lecteur de l'alerte.
- [x] `services/core/src/rich.rs` (nouveau, déclaré dans `lib.rs`, routes fusionnées dans `router`) -- `PUT`, `DELETE …/reactions/{emoji}` ; `PUT`, `DELETE …/pin` ; `GET /conversations/{id}/pins` -- voir Design Notes.
- [x] `services/core/tests/reactions.rs`, `services/core/tests/pins.rs` -- chaque ligne de la matrice, plus la note du ticket : 20 clients réagissent pendant qu'un modérateur retire le message ; aucune réaction ne survit, aucun `seq` en double (boucle de 50 tours dans le test).

**Acceptance Criteria:**
- Message JSON : QUAND `core` rend un message par l'historique, `/changes`, l'envoi, l'édition, `GET /pins`, la liste des conversations ou la livraison, `core` doit porter `reactions` et `pinned_at`.
- Tri : `core` doit trier `reactions` par la date de la première réaction de chaque emoji.
- Épingle hors journal : QUAND `core` épingle un message, `core` doit n'écrire aucune ligne au journal d'audit.
- Épingles concurrentes : `core` doit compter les épingles après `bump_seq`, sous le verrou de la conversation.
- `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` et `cargo fmt --check` passent.

## Implementation Notes

- `message_json` supprimé ; `Message::from_row` puis `view(viewer)` partout. `alert_json` prend un lecteur ; `alert_frames` rend une alerte par modérateur.
- `❤` et `❤️` tombent sur la même forme canonique `❤️` ; la séquence ZWJ 👩‍💻 est acceptée (tests de `tests/reactions.rs`).
- Horodatages de réaction et d'épingle par `clock_timestamp()` (relecture, passe 1).
- Vérification : `cargo test --workspace` 475 verts, `clippy -D warnings` et `fmt --check` verts. Scénario manuel `compose` avec `curl` et `websocat` non joué.

## Plan Change Log

## Review Triage Log

Passe 1 (lentille `quick`) : high 0, medium 0, low 2, false 5, maybe-false 0 ; un constat rejeté hors code.

| Constat | Verdict | Route | Preuve ou action |
|---|---|---|---|
| `publish` : ligne de `json!` au-delà de 100 colonnes | false | rejet | `cargo fmt --all --check` vert. |
| `DELETE …/reactions` rend `422`, absent du contrat | false | rejet | E06-REQ-12 et l'ordre des contrôles (forme 422) valent pour toute écriture de réaction ; aucun défaut de code. |
| `DELETE …/pin` sur message effacé rend `409`, absent du contrat | false | rejet | AD-68 : toute écriture enrichie sur un message effacé rend `409` ; choix écrit en Design Notes. |
| `DELETE …/pin` libre par un membre sans droit rend `403` | false | rejet | Ordre figé : droit 403 avant état ; « libre : 200 » vaut après les contrôles. |
| `created_at` et `pinned_at` par `now()`, pris avant l'attente du verrou | low | patch | `clock_timestamp()` dans l'`INSERT` de réaction et l'`UPDATE` d'épingle. |
| `Message::from_row` remplace un JSON illisible par `[]` | false | rejet | La colonne vient de `jsonb_agg(...)::text` du même `SELECT` : toujours lisible. |
| Aucun test de `PUT …/pin` sans droit dans un groupe | low | patch | Test ajouté dans `tests/pins.rs`. |
| Cases du plan non cochées | — | rejet | Constat sur le plan, sans défaut de code ; cases cochées en fin de build. |

## Design Notes

**Message brut, vue par lecteur.** `message_columns` ajoute `pinned_at` (par `ts`) et une colonne `reactions` jsonb : `[{ emoji, count, users: [uuid] }]`, triée par `min(created_at)` puis `emoji`. `Message` garde ce JSON brut, sans `Serialize`, pour qu'aucun chemin ne l'envoie tel quel. `Message::view(viewer)` remplace `users` par `me = users ∋ viewer`. Le type empêche la fuite des réacteurs.

```rust
pub(crate) struct Message(Value);
impl Message {
    pub fn from_row(row: &PgRow) -> Self { … }
    pub fn view(&self, viewer: Uuid) -> Value { … } // reactions: [{emoji, count, me}]
}
```

`publish(state, access, users, kind, seq, &Message)` pousse `message.view(user)` à chaque `user`. `deliver` passe `message.view(access.me)` à la porte.

**Chemin enrichi (`rich.rs`).** Une fonction ouvre l'écriture et rend `(tx, message_id)` :

1. `Access::load` (404) ;
2. `begin(Write::Author)` (403 `member_muted`) ;
3. `require_friends` (403 `dm_refused`) ;
4. épingle de groupe ou de salon : `permissions::require(…, "manage_messages")` ; MP : aucun droit ;
5. `lock_message` (`FOR UPDATE`) ; `deleted` : 409 `message_deleted` ; `removed` : 409 `message_removed` — pour les quatre écritures (AD-68), `DELETE …/pin` compris ;
6. forme : emoji ; 7. plafond.

Le droit passe par un paramètre de la fonction (`Option<&str>` du droit exigé hors MP).

**Emoji.** axum décode le pourcentage. Plus de 64 octets : `422` sans appel à `emojis`. Sinon `emojis::get(s)` ; `None` : `422 validation_failed`, champ `emoji`. On stocke `e.as_str()`, la forme canonique de la crate : `❤` et `❤️` tombent sur la même ligne quand la crate les relie. Le test fixe le résultat.

**Réaction `PUT`.** Ligne déjà là : `200` avec la vue, sans `seq`. Emoji absent du message et 20 emoji distincts déjà : `409 reactions_full`. Sinon `bump_seq`, `INSERT`, `UPDATE messages SET last_change_seq`. Le verrou `FOR UPDATE` du message sérialise les réactions concurrentes. `DELETE` : `DELETE … RETURNING` ; aucune ligne : `200` sans `seq`.

**Épingle.** `PUT` déjà épinglé ou `DELETE` libre : `200` sans `seq`. `PUT` : `bump_seq` (verrou de la conversation), puis `count(*) … pinned_at IS NOT NULL` ; au plafond : `409 pins_full` (la transaction se défait). Sinon `pinned_at = now()`, `pinned_by = me`, `last_change_seq`.

**`GET /pins`.** `Access::load`, puis lecture `REPEATABLE READ` (`snapshot`), `ORDER BY pinned_at DESC, id DESC`, vue de l'appelant : `{ "messages": [...] }`.

**Effacement.** `erase_rich(tx, id)` : `DELETE FROM message_reactions WHERE message_id = $1` ; `UPDATE messages SET pinned_at = NULL, pinned_by = NULL`. Les stories 2, 4 et 6 l'étendent. `fetch_message` vient après : la trame porte l'état effacé.

**Livraison.** `message.updated` par `publish`, sans porte : une écriture enrichie ne crée aucun texte.

## Verification

**Commands:**
- `docker compose -f compose.test.yaml up -d --wait` -- base et NATS de test ; chaque `cargo test` suivant porte `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres`.
- `cargo test -p core --test reactions --test pins` -- expected: vert.
- `cargo test --workspace` -- expected: vert.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: aucun avertissement.
- `cargo fmt --all --check` -- expected: aucun écart.

**Manual checks (if no CLI):**
- Pile `compose` avec `curl` et `websocat` : le scénario « Verify » de la story.
