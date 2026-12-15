---
title: 'Backend : réponses citées et mentions'
type: feature
ticket: '2'
created: '2026-12-15'
status: built
baseline_revision: 'fedbf76823d4c0d049b773b894e07e877cda39ce'
route: full
route_source: pinned
risk: medium
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/contract.yaml
  - docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/arch-epic-messages-enrichis.md
  - docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/contract.yaml
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E06-REQ-07, E06-REQ-08, E06-REQ-21, E06-REQ-22, E06-REQ-23, E06-REQ-24, E06-REQ-25, E06-REQ-26, E06-REQ-27, E06-REQ-28, E06-REQ-29, E06-REQ-30, E06-REQ-31, E06-REQ-32, E06-REQ-33 ; INV-1, INV-2, INV-7

**Problem:** Un membre ne peut ni répondre en citant un message, ni mentionner un membre, un rôle ou tout le monde. Le droit `mention_everyone` n'existe pas.

**Approach:** Migration `0025_replies_and_mentions`. `POST …/messages` accepte `reply_to_id` ; `reply_to` se calcule à la lecture par sous-requête. Un module `mentions.rs` lit les jetons hors du code, puis retient les cibles permises, à l'envoi et à l'édition. `mention_everyone` devient le neuvième droit. `erase_rich` vide les mentions.

## Boundaries & Constraints

**Always:** INV-1 (`mention_everyone` relu par `core` dans la transaction de l'envoi), INV-2 (mention d'utilisateur retenue pour un lecteur de la conversation seul ; cible non retenue : texte, sans erreur), INV-7 (`reply_to.content` nul quand le cité est `deleted` ou `removed` ; mentions vidées dans la transaction de la suppression ou du retrait). AD-78 : un message sans jeton ni `reply_to_id` n'ajoute aucune requête. L'édition garde `reply_to_id`. Défaut d'un nouveau serveur : `{invite_members}`.

**Never:** Corps de E02 inchangés hors `reply_to_id`. Aucune trame nouvelle. Hiérarchie et rang de E05 (ADR-0007) inchangés. Hors story : notification de mention (E08) ; fils (6.3) ; sondages (6.4) ; aperçus (6.6) ; retrait de l'id d'un compte supprimé de `mention_user_ids` (6.7) ; rendu client (6.8).

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E06-REQ-21, E06-REQ-24 | A répond à un message de B de 300 caractères | `reply_to_id` | `201` ; `reply_to` = `{ id, author_id, state, content }`, `content` de 200 valeurs scalaires (emoji compris) ; même `reply_to` dans l'historique et la trame | — |
| E06-REQ-22 | `reply_to_id` d'une autre conversation ; inconnu ; non UUID | `POST` | — | `422 validation_failed` |
| E06-REQ-07 | cité `deleted` ; cité `removed` | `POST` | — | `409 message_deleted` ; `409 message_removed` |
| E06-REQ-23, INV-7 | B supprime le message cité, puis un modérateur retire un autre cité | historique, `/changes` | `reply_to.state` = `deleted` / `removed`, `content` `null` | — |
| — | A édite sa réponse, corps avec un autre `reply_to_id` | `PATCH` | `reply_to.id` inchangé | — |
| E06-REQ-25, E06-REQ-26, INV-2 | salon privé : A mentionne B (lecteur), C (membre sans accès), un inconnu | `<@B> <@C> <@x>` | `201` ; `mentions.user_ids` = [B] | — |
| E06-REQ-25 | MP : A mentionne B, puis un tiers | `<@B> <@T>` | `user_ids` = [B] | — |
| E06-REQ-27, E06-REQ-28 | salon : B avec `mention_everyone` (par rôle) écrit `<@&modo>`, `<@&rôle d'un autre serveur>`, `@everyone` | `POST` | `role_ids` = [modo] ; `everyone` vrai | — |
| E06-REQ-28 | groupe : membre avec `mention_everyone` en propre écrit `@everyone` | `POST` | `everyone` vrai ; `role_ids` vide | — |
| E06-REQ-29 | C sans le droit écrit `@everyone` et `<@&modo>` | `POST` | `201` ; `everyone` faux ; `role_ids` vide | — |
| — | MP : `@everyone`, `<@&id>` | `POST` | `everyone` faux ; `role_ids` vide | — |
| E06-REQ-30 | 21 cibles retenues distinctes ; 20 ; 21 jetons dont 2 doublons | `POST`, `PATCH` | `422` ; `201` ; `201` | `422 validation_failed`, champ `content` |
| E06-REQ-31 | jetons dans `` `…` `` et dans ```` ```…``` ```` ; jeton après un span fermé | `POST` | aucune mention ; la mention hors span est retenue | — |
| E06-REQ-32 | édition qui retire `<@B>` ; édition qui ajoute `@everyone` | `PATCH` | `user_ids` vide ; `everyone` selon le droit | — |
| E06-REQ-33, INV-1 | nouveau serveur ; rôle avec `mention_everyone` ; droit en propre dans un groupe ; valeur inconnue | lecture de l'espace, `PATCH` rôle, `PUT` droits | `default_permissions` = `{invite_members}` ; `my_permissions` porte `mention_everyone` | inconnue : `422` |
| E06-REQ-08, INV-7 | suppression, puis retrait, d'un message qui mentionne | `DELETE`, `POST …/removal` | `user_ids`, `role_ids` vides, `everyone` faux ; colonnes vides en base | — |

</frozen-after-approval>

## Code Map

- `services/core/migrations/0024_reactions_and_pins.sql`, `0020_roles.sql` -- modèle ; noms des `CHECK` de droits : `servers_default_permissions_check`, `members_permissions_check`, `roles_permissions_check` (nom généré).
- `services/core/src/permissions.rs:14` -- `ALL` : huit droits, utilisé par `parse`, `canonical` et le sommet. Neuvième valeur en fin de liste.
- `services/core/src/roles.rs:613-650` -- droits en propre d'un groupe : refuse `manage_roles`, `manage_webhooks` seuls ; `mention_everyone` passe.
- `services/core/src/conversations.rs:227-296` -- `message_columns`, `Message::from_row`, `view`. `Access`, `Scope`, `reads_channel_sql`.
- `services/core/src/messages.rs` -- `Content`, `check_content`, `send` (l.226), `edit` (l.300), `erase_rich` (l.377), `remove_message`.
- `services/core/src/config.rs:42,111` -- modèle `MESSAGE_MAX_REACTIONS`.
- `services/core/tests/support/mod.rs` -- `Core`, `club`, `trio`, `open_dm`, `say`, `frames`. Rôles, salon privé, droits : `tests/roles.rs`, `tests/private_channels.rs`, `tests/group_permissions.rs`.
- Tests qui listent les huit droits du sommet (`my_permissions`) : à étendre si un `assert_eq!` compare la liste complète.

## Tasks & Acceptance

**Execution:**
- [x] `services/core/migrations/0025_replies_and_mentions.sql` -- `messages.reply_to_id uuid REFERENCES messages (id) ON DELETE SET NULL` ; `mention_user_ids uuid[] NOT NULL DEFAULT '{}'`, `mention_role_ids uuid[] NOT NULL DEFAULT '{}'`, `mention_everyone boolean NOT NULL DEFAULT false` ; index GIN sur `mention_user_ids` ; les trois `CHECK` de droits supprimés puis recréés avec `mention_everyone` -- schéma de l'arch-epic.
- [x] `services/core/src/permissions.rs` -- `ALL: [&str; 9]`, `mention_everyone` en dernier ; commentaires « huit » corrigés -- E06-REQ-33.
- [x] `services/core/src/config.rs` -- `message_max_mentions` (`MESSAGE_MAX_MENTIONS`, 20) -- `limits`.
- [x] `services/core/src/mentions.rs` (nouveau, déclaré dans `lib.rs`) -- `parse(content) -> Tokens` et `retain(tx, access, tokens, max) -> Mentions` ; tests unitaires du lecteur de jetons -- voir Design Notes.
- [x] `services/core/src/conversations.rs` -- `message_columns` lit `reply_to` (sous-requête jsonb en texte) et les trois colonnes `mention_*` ; `from_row` rend `reply_to` et `mentions: { user_ids, role_ids, everyone }` ; `view` les garde tels quels -- E06-REQ-21, E06-REQ-23, E06-REQ-24.
- [x] `services/core/src/messages.rs` -- `send` lit `SendBody { content, reply_to_id: Option<Uuid> }`, valide la cible, retient les mentions, les écrit à l'`INSERT` ; `edit` recalcule les mentions dans sa transaction et ne touche pas `reply_to_id` ; `erase_rich` vide `mention_*` dans le même `UPDATE` que l'épingle -- E06-REQ-07, E06-REQ-08, E06-REQ-22, E06-REQ-32.
- [x] `services/core/tests/replies.rs`, `services/core/tests/mentions.rs` -- chaque ligne de la matrice ; mise à jour des tests existants que le neuvième droit casse.

**Acceptance Criteria:**
- QUAND `core` rend un message par l'historique, `/changes`, l'envoi, l'édition, `GET /pins`, la liste des conversations ou la livraison, `core` doit porter `reply_to` et `mentions`.
- QUAND un message ne porte ni `<@`, ni `@everyone`, ni `reply_to_id`, `core` doit envoyer sans requête de plus qu'avant la story.
- QUAND un message porte des jetons, `core` doit valider les cibles en trois requêtes au plus.
- `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` et `cargo fmt --all --check` passent.

## Implementation Notes

- `reply_to_id` non UUID : `parse_body` rend `422 validation_failed` sur `body`, comme tout corps illisible ; cible absente ou d'une autre conversation : champ `reply_to_id`.
- `@everyone` exige une frontière : fin de texte, ou caractère suivant ni alphanumérique ni `_` (relecture, passe 1).
- Index partiel `messages_reply_to_idx` sur `reply_to_id` : la cascade d'un salon ou d'un serveur supprimé ne parcourt plus `messages` par ligne effacée (relecture, passe 1).
- Vérification : `cargo test --workspace` 495 verts, `clippy -D warnings` et `fmt --check` verts. Non joué : scénario manuel `compose` avec `curl`.

## Plan Change Log

## Review Triage Log

Passe 1 (lentille `quick`) : high 0, medium 1, low 5, false 2, maybe-false 0 ; un constat rejeté hors code.

| Constat | Verdict | Route | Preuve ou action |
|---|---|---|---|
| `@everyone` reconnu par simple préfixe (`@everyonex`) | low | patch | Frontière de mot ajoutée, test unitaire négatif. |
| `reply_to_id` non UUID : champ `body`, pas `reply_to_id` | low | rejet | Même règle que tout corps illisible (`parse_body`) ; la matrice ne fixe que `422 validation_failed`. Isoler le champ ajoute un chemin de désérialisation. |
| FK `reply_to_id ON DELETE SET NULL` sans index | medium | patch | La suppression d'un salon ou d'un serveur efface ses messages en cascade : un parcours de `messages` par ligne. Index partiel ajouté dans `0025`. |
| Aucun test de `reply_to` sur `GET /pins` | low | patch | Assertion ajoutée dans `tests/replies.rs`. |
| Aucun test ne compte les requêtes (AD-78) | false | rejet | `retain` rend sans requête quand `Tokens` est vide ; trois requêtes au plus sinon (lecture de `mentions.rs`). |
| Appel mort et commentaire sans assertion dans `the_new_right_lives_in_roles_and_defaults` | low | patch | Appel supprimé ; commentaire traité. |
| `fetch_one` sur `servers` ne lit qu'un serveur | false | rejet | `sqlx::test` crée une base par test : un seul serveur. |
| Champ `status` jamais asserté dans `replies.rs` | low | patch | Assertion de `reply_to.state` ou champ retiré. |
| Cases du plan non cochées | — | rejet | Constat sur le plan, sans défaut de code ; cases cochées. |

## Design Notes

**Jetons (`mentions::parse`).** Un passage sur `content`. Une suite de n accents graves ouvre un code fermé par la prochaine suite de même longueur ; sans fermeture, la suite reste du texte (règle CommonMark ; ```` ``` ```` couvre le bloc). Hors code : `<@` + UUID + `>` (utilisateur), `<@&` + UUID + `>` (rôle), `@everyone`. UUID illisible : texte. Doublons ôtés, ordre de première apparition.

```rust
pub struct Tokens { pub users: Vec<Uuid>, pub roles: Vec<Uuid>, pub everyone: bool }
pub struct Mentions { pub user_ids: Vec<Uuid>, pub role_ids: Vec<Uuid>, pub everyone: bool }
impl Tokens { pub fn is_empty(&self) -> bool { … } }
```

**Rétention (`mentions::retain`).** `Tokens` vide : rend `Mentions` vide sans requête (AD-78).

- Utilisateurs. MP : intersection avec `{me, other}`, sans requête. Groupe : `members` de l'espace, `user_id = ANY($2)`. Salon : même requête avec `reads_channel_sql("ch", "m.user_id")`.
- Rôles et `@everyone` : MP, rien. Sinon, s'il y a des jetons de rôle ou `@everyone`, `permissions::effective(tx, space_id, me).has("mention_everyone")`. Sans le droit : rien. Rôles : salon seul, `SELECT id FROM roles WHERE space_id = $1 AND id = ANY($2)`. `@everyone` : groupe ou salon.
- Ordre retenu : celui des jetons. `user_ids.len() + role_ids.len() > max` : `422 validation_failed`, champ `content`.

**Envoi.** Ordre : clé d'idempotence (inchangé), `check_content`, `require_friends`, puis `reply_to_id` : `SELECT state FROM messages WHERE id = $1 AND conversation_id = $2` ; absent : `422` champ `reply_to_id` ; `deleted`/`removed` : `409`. Puis `retain`, puis `bump_seq` et l'`INSERT` qui porte `reply_to_id` et `mention_*`. Pas de verrou sur le cité : `reply_to` se lit à l'état courant (AD-71).

**Édition.** `Content` garde ses seuls champs : un `reply_to_id` du corps est ignoré. `retain` après `check_content`, puis `UPDATE … mention_user_ids = $…, mention_role_ids = $…, mention_everyone = $…`.

**`reply_to` à la lecture.** Dans `message_columns` :

```sql
(SELECT jsonb_build_object('id', q.id, 'author_id', q.author_id, 'state', q.state,
        'content', CASE WHEN q.state IN ('deleted','removed') THEN NULL ELSE left(q.content, 200) END)::text
 FROM messages q WHERE q.id = {a}.reply_to_id) AS reply_to
```

`left` compte les caractères, donc les valeurs scalaires en UTF-8. 200 est une constante `REPLY_EXCERPT_CHARS` de `conversations.rs`, pas une variable d'environnement : `message_columns` n'a pas la configuration, et la passer à ses six appelants et à `remove_message` coûte plus que la borne fixe du contrat. `reply_to` reste `null` sans cible, ou si la ligne citée n'existe plus.

**Effacement.** `UPDATE messages SET pinned_at = NULL, pinned_by = NULL, mention_user_ids = '{}', mention_role_ids = '{}', mention_everyone = false WHERE id = $1`. `reply_to_id` reste : la réponse d'un message effacé garde son lien.

## Verification

**Commands:**
- `docker compose -f compose.test.yaml up -d --wait` -- base et NATS de test ; chaque `cargo test` suivant porte `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres`.
- `cargo test -p core --lib mentions` -- expected: vert.
- `cargo test -p core --test replies --test mentions` -- expected: vert.
- `cargo test --workspace` -- expected: vert.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: aucun avertissement.
- `cargo fmt --all --check` -- expected: aucun écart.

**Manual checks (if no CLI):**
- Pile `compose` avec `curl` : le scénario « Verify » de la story.
