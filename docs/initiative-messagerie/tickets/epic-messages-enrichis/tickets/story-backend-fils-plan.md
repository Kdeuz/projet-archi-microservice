---
title: 'Backend : fils'
type: feature
ticket: '3'
created: '2026-12-15'
status: built
baseline_revision: 'a1a60ae419d452ba87b66cda710104f4f0e3a769'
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
  - docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md
  - docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E06-REQ-04, E06-REQ-05, E06-REQ-06, E06-REQ-09, E06-REQ-34, E06-REQ-35, E06-REQ-36, E06-REQ-37, E06-REQ-38, E06-REQ-39, E06-REQ-40, E06-REQ-41, E06-REQ-42 ; INV-1, INV-2, INV-4, INV-5

**Problem:** Un membre ne peut pas ouvrir de fil sur un message. `Access`, `recipients`, la saisie et `alerts.rs` lisent le salon par l'identifiant de la conversation : une conversation fille de salon n'a pas de ligne `channels`.

**Approach:** Migration `0026_threads`. Un fil est une conversation `kind = 'thread'` qui copie `space_id` de son parent. `Access::of` calcule la portée sur le parent et gagne `channel_id` ; tout lecteur du salon passe par lui. Module `threads.rs` : `POST …/thread` et `GET …/threads`. Le message gagne `thread`. L'effacement de la racine vide `thread_name`.

## Boundaries & Constraints

**Always:** INV-1 (accès relu sous le verrou de `begin`, par `channel_id`), INV-2 (fil lu par l'accès du parent : `404` partout pour un non-lecteur, aucune `delivery`), INV-4 (`seq` propre au fil ; l'ouverture avance le `seq` du parent seul), INV-5 (fil de MP lié à l'amitié de la paire du parent). Ordre des contrôles de l'ouverture : accès `404`, muet `403`, amitié `403`, message absent `404`, racine dans un fil `422`, état `409`, nom `422`, fil existant `200`. Nom : `trim`, 1 à 100 valeurs scalaires, sans caractère de contrôle. Aucune trame nouvelle.

**Never:** Comportement de `Access::of`, `recipients`, `alerts.rs` changé pour un MP, un groupe ou un salon. Nom du fil dans `moderation_gate`. Hors story : compteur de non-lus (E08) ; `created_by` à `null` sur compte supprimé (6.7) ; sondages (6.4) ; aperçus (6.6) ; écrans (6.10) ; échantillons de latence (`probe.rs`) dans un fil.

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E06-REQ-34 | A ouvre « suite » sur un message de salon | `POST …/thread` | `201` thread ; parent `seq` + 1 ; `message.updated` de la racine avec `thread` à chaque lecteur | — |
| E06-REQ-34 | ouverture dans un groupe, puis dans un MP | `POST` | `201` | — |
| E06-REQ-35 | A ouvre de nouveau, autre nom | `POST` | `200` ; même `conversation_id` ; aucun `seq` avancé | — |
| E06-REQ-36 | ouverture sur un message du fil | `POST` | — | `422 validation_failed` |
| — | nom vide, blanc, 101 valeurs, contrôle | `POST` | — | `422 validation_failed`, champ `name` |
| E06-REQ-05 | C muet ouvre | `POST` | — | `403 member_muted` |
| E06-REQ-06, INV-5 | MP sans amitié : ouverture ; envoi dans le fil après retrait d'ami | `POST` | — | `403 dm_refused` |
| — | racine `deleted` ; `removed` | `POST` | — | `409 message_deleted` ; `409 message_removed` |
| E06-REQ-37, E06-REQ-04, INV-2 | C sans rôle du salon privé : chaque route sur le fil, `POST …/thread`, `GET /threads` | toutes routes | aucune `delivery` du fil à C, saisie comprise | `404` partout |
| E06-REQ-38 | A retire le rôle de B | B lit, écrit dans le fil | plus de `delivery` à B | `404` |
| E06-REQ-39, INV-4 | envoi, édition, réaction, épingle, position de lecture, saisie, `/changes` dans le fil | routes existantes | `seq` du fil avancé, `seq` du salon inchangé ; trames avec `conversation_id` du fil | — |
| — | `GET /conversations` | MP et groupe avec fils | aucun fil listé | — |
| E06-REQ-40 | trois fils ; `?limit=1` puis `?before=` | `GET /threads` | pages d'un fil, plus récent d'abord | `limit` hors 1..100, `before` illisible : `422` |
| E06-REQ-41 | envoi dans un fil de salon ; dans un fil de groupe | `POST …/messages` | porte appelée une fois ; groupe : non appelée | — |
| E06-REQ-09 | suppression puis retrait d'une racine ; envoi dans le fil | `DELETE`, `POST …/removal` | `thread.name` `null` dans le message et `GET /threads` ; ligne de racine gardée ; envoi `201` | — |
| E06-REQ-42 | suppression du salon parent | `DELETE /servers/{id}/channels/{c}` | fil et ses messages supprimés | — |
| — | C signale un message du fil ; B modérateur sans le rôle lit l'alerte ; A lit | `POST …/reports`, `GET` alerte | A : `200` ; liste de B sans l'alerte | B : `404` |

</frozen-after-approval>

## Code Map

- `services/core/migrations/0011_conversations_space.sql`, `0017_channels.sql` -- noms des contraintes : `conversations_kind_check`, `conversations_space_check`.
- `services/core/src/conversations.rs:44-121` -- `Access`, `Scope`, `Access::of`. `:170` `recipients` (salon par `access.conversation_id`). `:230` `message_columns`, `:260` `Message::from_row`. `:374` `list_conversations` : filtre déjà `kind = 'group'` et `dm_pairs` ; les fils n'y entrent pas, garder ce filtre.
- `services/core/src/messages.rs:95` `begin` (relit `reads_channel(access.conversation_id)`), `:213` `deliver` (porte si `Scope::Channel`), `:194` `publish`, `:318` `lock_message`, `:425` `erase_rich`, `:445` `remove_message`.
- `services/core/src/mentions.rs:158-170` -- salon joint par `access.conversation_id`.
- `services/core/src/alerts.rs:332` `reads_conversation`, `:477` liste (`LEFT JOIN channels ON a.conversation_id`), `:555` `Access { … }` construit à la main, `:574` `scope_of`.
- `services/core/src/signals.rs` -- marqueur de lecture et saisie : passent par `Access::of` et `recipients`, rien à changer.
- `services/core/src/rich.rs` -- modèle d'écriture enrichie : `open_write`, `touch`, `unchanged`, `snapshot`.
- `services/core/src/config.rs:46-48,115-117` -- modèle `HISTORY_PAGE_*`.
- `services/core/src/moderation.rs` -- `ModerationGate::calls()` ; `Verdict` n'a que `Deliver` : le refus n'est pas testable avant E09.
- `services/core/tests/support/mod.rs` -- `Core`, `club`, `trio`, `open_dm`, `say`, `frames`, `count`, `core.moderation`. Salon privé : `tests/private_channels.rs:26-75` (`role`, `give`, `setup`) et le test de couture `:191`.

## Tasks & Acceptance

**Execution:**
- [x] `services/core/migrations/0026_threads.sql` -- `kind` accepte `thread` ; `parent_id`, `root_message_id UNIQUE`, `thread_name`, `created_by` ; deux `CHECK` d'équivalence ; `conversations_space_check` recréé ; index `(parent_id, id) WHERE parent_id IS NOT NULL` -- schéma de l'arch-epic.
- [x] `services/core/src/config.rs` -- `threads_page_default` (`THREADS_PAGE_DEFAULT`, 50), `threads_page_max` (`THREADS_PAGE_MAX`, 100) -- `limits.threads_page`.
- [x] `services/core/src/conversations.rs` -- `Access` gagne `channel_id: Option<Uuid>` et `parent_id: Option<Uuid>` ; `Access::of` calcule sur le parent ; `recipients` lit le salon par `channel_id` ; `channel_of(conn, conversation_id)` ; `message_columns`/`from_row` portent `thread` -- AD-73.
- [x] `services/core/src/messages.rs` -- `begin` relit `reads_channel(channel_id)` ; `erase_rich` vide `thread_name` -- E06-REQ-09.
- [x] `services/core/src/mentions.rs` -- salon joint par `channel_id`.
- [x] `services/core/src/alerts.rs` -- `reads_conversation`, liste et `scope_of` passent par le salon du parent -- alerte d'un fil.
- [x] `services/core/src/threads.rs` (nouveau, déclaré et routé dans `lib.rs`) -- `open_thread`, `list_threads`, `thread_json` -- E06-REQ-34 à 36, E06-REQ-40.
- [x] `services/core/tests/threads.rs` -- chaque ligne de la matrice, dont le test de couture de AD-73 (toute route existante avec l'identifiant d'un fil de salon privé et C sans le rôle : `404`).

**Acceptance Criteria:**
- QUAND `core` rend un message par l'historique, `/changes`, l'envoi, l'édition, `GET /pins` ou la livraison, `core` doit porter `thread` (`null` sans fil).
- QUAND un membre agit dans un MP, un groupe ou un salon sans fil, `core` doit répondre comme avant la story : les tests existants passent sans changement d'assertion.
- `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` et `cargo fmt --all --check` passent.

## Implementation Notes

- `Access` gagne `channel_id` et `parent_id` ; `recipients`, `begin` et `mentions::retain` exigent `channel_id` sur `Scope::Channel` (absent : `404`, cas impossible par construction).
- `alerts.rs` : `scope_of` rend `(Scope, channel_id, parent_id)` pour l'`Access` construit à la main (relecture, passe 1).
- `Verdict` n'a que `Deliver` : le test E06-REQ-41 vérifie l'appel de la porte (`ModerationGate::calls`), pas un refus. Le refus devient testable en E09.
- Vérification : `cargo test --workspace` 508 verts avant et après les correctifs de relecture, dont 13 dans `tests/threads.rs` ; `clippy -D warnings` et `fmt --check` verts. Non joué : scénario manuel `compose` avec `curl` et `websocat`.

## Plan Change Log

## Review Triage Log

Passe 1 (lentille `quick`, `relecteur` en opus) : high 0, medium 0, low 4, false 0, maybe-false 0.

| Constat | Verdict | Route | Preuve ou action |
|---|---|---|---|
| `alerts.rs` `decision` : `Access` à la main avec `parent_id: None` pour un fil | low | patch | Aucun lecteur aujourd'hui, mais le champ ment à sa doc ; `scope_of` lit et rend `parent_id`. |
| `thread` non asserté dans `PATCH`, `GET /pins`, `/changes` | low | patch | Assertions de la clé `thread` (`null`) ajoutées. |
| Trames d'édition, réaction et épingle du fil vidées sans contrôle de `conversation_id` | low | patch | Les trois `message.updated` portent l'identifiant du fil. |
| Trame `message.updated` de la racine effacée non vérifiée (`thread.name` nul) | low | patch | `frames` ouvert avant la suppression et le retrait ; `thread == { conversation_id, name: null }` asserté. |

## Design Notes

**Migration.**

```sql
ALTER TABLE conversations DROP CONSTRAINT conversations_space_check;
ALTER TABLE conversations ADD CONSTRAINT conversations_space_check
    CHECK (kind = 'thread' OR (kind = 'dm') = (space_id IS NULL));
ALTER TABLE conversations ADD CONSTRAINT conversations_thread_parent_check
    CHECK ((kind = 'thread') = (parent_id IS NOT NULL));
```

**`Access::of`.** Une requête :

```sql
SELECT c.kind, c.space_id, c.parent_id, p.kind AS parent_kind, d.user_low, d.user_high
FROM conversations c LEFT JOIN conversations p ON p.id = c.parent_id
LEFT JOIN dm_pairs d ON d.conversation_id = COALESCE(c.parent_id, c.id) WHERE c.id = $1
```

`base = parent_kind` pour un fil, sinon `kind`. `channel_id = Some(COALESCE(parent_id, id))` quand `base = 'channel'`, sinon `None`. Puis la même logique qu'aujourd'hui, avec `reads_channel(channel_id)`. Un fil de MP prend la paire du parent : `begin` verrouille la même paire, `require_friends` lit la même amitié. Un fil de groupe ou de salon a `space_id` : `begin` prend le verrou d'espace et le muet. `deliver` passe déjà la porte sur `Scope::Channel` : un fil de salon y passe, un fil de groupe non.

**`channel_of`.** `SELECT ch.conversation_id FROM conversations c JOIN channels ch ON ch.conversation_id = COALESCE(c.parent_id, c.id) WHERE c.id = $1`. `alerts.rs` : `reads_conversation` l'emploie ; la liste joint `conversations ac ON ac.id = a.conversation_id` puis `channels ch ON ch.conversation_id = COALESCE(ac.parent_id, ac.id)` ; `scope_of` lit le `kind` du parent et rend `(Scope, channel_id)` pour l'`Access` construit à la main.

**`thread` du message.** Dans `message_columns` : `(SELECT jsonb_build_object('conversation_id', t.id, 'name', t.thread_name)::text FROM conversations t WHERE t.root_message_id = {a}.id) AS thread`, lu comme `reply_to`. L'index unique de `root_message_id` sert la sous-requête.

**Ouverture.** `Access::load`, `begin(Write::Author)`, `require_friends`, `lock_message` (`FOR UPDATE` sérialise deux ouvertures), puis `access.parent_id.is_some()` : `422`. État `409`. Nom `422`. Fil existant (`WHERE root_message_id = $1`) : `200`, commit sans écriture. Sinon `bump_seq(parent)`, `INSERT conversations (id = now_v7, kind 'thread', space_id = access.space_id(), parent_id, root_message_id, thread_name, created_by)`, `UPDATE messages SET last_change_seq`, `fetch_message`, `recipients`, commit, `publish` (`message.updated`, sans porte : aucun texte). Réponse `201` avec `thread_json`.

**`thread_json`.** `{ conversation_id, parent_id, root_message_id, name, created_by, created_at, seq }`, `created_at` par `ts`. Une fonction sert l'ouverture et la liste.

**Liste.** `Access::load(parent)`, puis `WHERE parent_id = $1 AND ($2::uuid IS NULL OR id < $2) ORDER BY id DESC LIMIT $3`. L'identifiant UUIDv7 suit l'ordre de création. Sur un fil, la liste est vide.

**Effacement.** `erase_rich` ajoute `UPDATE conversations SET thread_name = NULL WHERE root_message_id = $1`. Le `seq` du fil ne bouge pas : le `message.updated` de la racine porte déjà `thread.name` nul.

## Verification

**Commands:**
- Disque juste (≈ 22 Go libres) : un seul dossier `target`, celui de ce worktree ; aucun `CARGO_TARGET_DIR` ailleurs.
- `docker compose -f compose.test.yaml up -d --wait` -- base et NATS de test ; chaque `cargo test` porte `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres`.
- `cargo test -p core --test threads` -- expected: vert.
- `cargo test -p core --test private_channels --test alerts --test mentions` -- expected: vert, sans changement.
- `cargo test --workspace` -- expected: vert.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: aucun avertissement.
- `cargo fmt --all --check` -- expected: aucun écart.

**Manual checks (if no CLI):**
- Pile `compose` avec `curl` et `websocat` : le scénario « Verify » de la story.
