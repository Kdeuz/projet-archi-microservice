---
title: 'Backend : muet, exclusion et bannissement'
type: feature
ticket: '4'
created: '2026-12-15'
status: built
baseline_revision: '9b0b36ff8710fe1b36e6d48f5d7e8721848f9bdf'
route: full
route_source: pinned
risk: high
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/contract.yaml
  - docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md
  - docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E05-REQ-21, E05-REQ-22, E05-REQ-25, E05-REQ-34, E05-REQ-35, E05-REQ-36, E05-REQ-37, E05-REQ-38, E05-REQ-39, E05-REQ-40, E05-REQ-41, E05-REQ-42, E05-REQ-43, E05-REQ-44, E05-REQ-45, E05-REQ-46, E05-REQ-47, E05-REQ-48, E05-REQ-49, E05-REQ-50, E05-REQ-66 ; INV-1, INV-2, INV-6, INV-8

**Problem:** Un modérateur ne peut ni rendre muet, ni bannir, ni exclure d'un serveur. Un utilisateur écarté revient par un lien ou un ajout (AD-61).

**Approach:** Migration `0022_sanctions` (`members.muted_until`, table `bans`, quatre actions). Routes `PUT`/`DELETE …/mute`, `GET /spaces/{id}/bans`, `PUT`/`DELETE …/bans/{user_id}`, sous `permissions::require` et `Rank::acts_on`. L'exclusion de E03 s'ouvre aux serveurs. `begin` lit `muted_until` dans sa requête d'appartenance. `join_server`, `add_member` et `accept` refusent un banni.

## Boundaries & Constraints

**Always:** INV-1 (droit et hiérarchie décidés par `core`), INV-2 (non-membre appelant : `404` avant tout autre contrôle), INV-6 (`bans` lu par `join_server`, l'ajout à un groupe et `accept`), INV-8 (une ligne d'audit par sanction aboutie, dans sa transaction). AD-3, AD-48, AD-61, AD-65, AD-66. Écritures sous `spaces` `FOR UPDATE` ; envoi et édition sous `spaces` `FOR SHARE` (AD-39). Échéance comparée à `now()` de la base, sans travail de fond.

**Never:** changer l'ordre des verrous de E03 ou l'ordre `member.left` puis `space.removed` ; changer les plafonds de `join_server` ; un muet qui réagit (E06) ; lecture du journal, export et effacement des bannissements d'un compte supprimé (story 5.6) ; signalement et alertes (story 5.5) ; refuser à un muet la suppression de son message ou le retrait par `manage_messages`.

## I/O & Edge-Case Matrix

Serveur « Club » : A propriétaire ; B porteur d'un rôle de position 2 avec `mute_members`, `kick_members`, `ban_members` ; C sans rôle (rang 0) ; E jamais membre.

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E05-REQ-34 | Muet | B : `PUT …/C/mute` `{duration_seconds:300}` | `200` `member` avec `muted_until` ≈ now+300 s ; `member.updated` à chaque membre | — |
| E05-REQ-35 | Durée hors liste | `duration_seconds` 120, absent ou non entier | `422 validation_failed` | aucune écriture |
| E05-REQ-36 | Muet écrit | C muet : `POST` et `PATCH` d'un message | `403 member_muted`, corps avec `muted_until` | contrôle après l'appartenance, avant la clé d'idempotence |
| E05-REQ-37 | Muet lit | C muet : historique ; `DELETE` de son message | `200` ; `204` ; C reçoit `message.created` d'autrui | — |
| E05-REQ-38 | Saisie muette | C muet publie `gateway.typing.started` | aucune trame `typing.started` | écartée sans erreur |
| E05-REQ-39 | Échéance | `muted_until` mis au passé en base | C envoie : `201` | — |
| E05-REQ-40 | Levée | B : `DELETE …/C/mute` | `204` ; `muted_until` `null` ; `member.updated` à chaque membre ; ligne `member.unmuted` | C non muet : `204`, aucune ligne, aucune trame |
| E05-REQ-41 | Nouveau muet | B : 3600 puis 300 | échéance ≈ now+300 s | — |
| E05-REQ-42, E05-REQ-49 | Exclusion serveur | B : `DELETE /spaces/{id}/members/C`, C connecté | `204` ; restants : `member.left` ; C : `space.removed` dernière trame ; message suivant non livré à C | — |
| E05-REQ-42 | Exclusion groupe | membre avec `kick_members` exclut un membre de rang 0 | `204` (règle de la story 5.2 gardée) | — |
| E05-REQ-43 | Retour d'un exclu | C exclu accepte un lien actif | `201` | — |
| E05-REQ-44, E05-REQ-45 | Bannissement | B : `PUT …/bans/C` ; C accepte un lien ; A ajoute C | `204` ; `403 banned`, `uses` inchangé ; `403 banned` | — |
| E05-REQ-45 | Groupe | admin ajoute un banni du groupe | `403 banned` | aucune ligne `members` |
| E05-REQ-46 | Bannir un absent | B : `PUT …/bans/E` ; E accepte un lien | `204` ; `403 banned` | rang de E = 0 |
| Bannissement rejoué | Déjà banni | B : `PUT …/bans/C` deux fois | `204` ; une ligne `bans`, une ligne `member.banned` | — |
| Ordre des refus | Lien expiré | banni accepte un lien expiré | `403 banned` | ordre `200`, `403 banned`, `410`, `409` |
| E05-REQ-47, E05-REQ-48 | Liste, levée | B : `GET …/bans` ; `DELETE …/bans/C` ; C accepte | C listé avec `username` et `created_at` ; `204` ; `201` | levée d'un absent : `204`, aucune ligne d'audit |
| E05-REQ-21 | Rang égal | D, rôle de position 2, et B : B rend muet, exclut, bannit D | `403 permission_denied` ×3 | aucune écriture |
| E05-REQ-21, groupe | Groupe | rang 1 rend muet un autre rang 1 | `403 permission_denied` | — |
| E05-REQ-22 | Sommet | B vise A ; un membre vise l'admin d'un groupe | `403 permission_denied` | — |
| E05-REQ-25 | Soi-même | B : `PUT …/B/mute`, `PUT …/bans/B`, `DELETE …/members/B` | `422 cannot_target_self` | — |
| INV-1 | Sans droit | C : muet, exclusion, bannissement, liste | `403 permission_denied` | — |
| INV-2 | Non-membre | T appelle chaque route | `404 not_found` | avant tout autre contrôle |
| E05-REQ-50 | Messages gardés | C a écrit, puis est banni | messages de C présents, `state` inchangé | — |
| E05-REQ-66 | Journal | chaque sanction aboutie | une ligne `member.muted` (`details` = `{duration_seconds, muted_until}`), `member.unmuted`, `member.excluded`, `member.banned`, `member.unbanned` | aucune ligne sur un `4xx` |
| Muet concurrent | Muet pendant un envoi | B rend C muet en parallèle d'un envoi de C ; puis C envoie | le second envoi : `403 member_muted` ; jamais `500` | — |
| INV-6, concurrence | ×50 | B bannit C pendant que C accepte un lien | à la fin, C n'est jamais membre et banni à la fois | — |

</frozen-after-approval>

## Code Map

- `services/core/migrations/0021_private_channels.sql` -- forme de la réécriture `audit_log_action_check` à recopier.
- `crates/common/src/error.rs` -- `ProblemCode` : ajouter `MemberMuted` (`member_muted`, 403) et `Banned` (`banned`, 403) dans `as_str`, `status`, titre. `Problem::with(key, value)` porte `muted_until`.
- `services/core/src/permissions.rs` -- `require`, `effective`, `Rank::acts_on` (sommet jamais atteint), `Rank::Level(0)` pour un non-membre. Ne pas changer.
- `services/core/src/members.rs` -- `member_json` l.53 (ajouter `muted_until` par `ts("m.muted_until")`, `null` si `null`) ; `add_member` l.155 ; `join_server` l.246 ; `exclude` l.427 (refuse tout serveur l.441 ; supprime la ligne, audit, `member.left` puis `space.removed`). Routes l.34.
- `services/core/src/invites.rs` -- `accept` l.293 : appartenance (`200`) l.324, puis `!active` (`410`) l.340, puis `join_server`.
- `services/core/src/messages.rs` -- `begin` l.79 (requête d'appartenance l.102), appelé par `send` l.208 (clé d'idempotence après `begin`), `edit` l.282, `delete` l.322, `remove` l.358.
- `services/core/src/signals.rs` -- `deliver_typing` l.144 : `Access::of` puis `recipients`.
- `services/core/src/spaces.rs` -- `lock_space` l.366 (`404` non-membre), `member_ids`, `parse_space_id`.
- `services/core/src/audit.rs` -- `record`, `record_details`.
- `services/core/src/lib.rs` -- `ts`, fusion des routes.
- `services/core/tests/support/mod.rs` -- `Core`, `club` (A, B, C, T ; B ami de A et C), `trio`, `frames`, `drain`, `none`, `count`, `say`. `tests/roles.rs` : `make_role`, `give` à recopier.
- `services/core/tests/owner.rs` l.254 `exclusion_is_closed_even_on_oneself` -- contredit E05-REQ-42 : à réécrire (A exclut C : `204` ; A s'exclut : `422 cannot_target_self`).

## Tasks & Acceptance

**Execution:**
- [x] `services/core/migrations/0022_sanctions.sql` -- `members.muted_until timestamptz` ; `bans (space_id → spaces ON DELETE CASCADE, user_id uuid sans clé étrangère, created_at timestamptz NOT NULL DEFAULT now(), PK (space_id, user_id))` ; `audit_log_action_check` = liste de `0021` + `member.muted`, `member.unmuted`, `member.banned`, `member.unbanned` -- schéma de AD-61.
- [x] `crates/common/src/error.rs` -- `MemberMuted`, `Banned` -- contrat `errors`.
- [x] `services/core/src/members.rs` -- `muted_until` dans `member_json` ; `refuse_banned(tx, space_id, user)` (`403 banned`) appelé par `join_server` en tête et par `add_member` juste après le contrôle `already_member` ; `evict(tx, space_id, target, deliveries)` extrait de `exclude` (suppression, `member.left` aux restants, `space.removed` à la cible en dernier) ; `exclude` ouvert aux serveurs.
- [x] `services/core/src/sanctions.rs` (nouveau, routé dans `lib.rs`) -- `PUT`/`DELETE /spaces/{space_id}/members/{user_id}/mute`, `GET /spaces/{space_id}/bans`, `PUT`/`DELETE /spaces/{space_id}/bans/{user_id}` -- E05-REQ-34 à 48, 66.
- [x] `services/core/src/invites.rs` -- `accept` : `refuse_banned` après le contrôle d'appartenance, avant `!active` -- ordre des refus.
- [x] `services/core/src/messages.rs` -- `begin(state, access, Write)` avec `Write::Author` (envoi, édition : refus du muet) ou `Write::Other` (suppression, retrait) ; la requête d'appartenance rend `muted_until` futur -- E05-REQ-36, 37, AD-66.
- [x] `services/core/src/signals.rs` -- `deliver_typing` écarte la saisie d'un membre dont `muted_until > now()` -- E05-REQ-38.
- [x] `services/core/tests/owner.rs` -- réécrire `exclusion_is_closed_even_on_oneself` selon E05-REQ-42 et E05-REQ-25.
- [x] `services/core/tests/sanctions.rs` -- un test par ligne de la matrice ; bannissement concurrent répété 50 fois.

**Acceptance Criteria:**
- E05-REQ-49: QUAND `core` a commité une exclusion ou un bannissement d'un membre, `core` doit livrer `member.left` aux restants et `space.removed` au membre retiré, puis aucune trame de cet espace à ce membre.
- INV-6: QUAND un bannissement et une acceptation de lien de la même cible se croisent, `core` ne doit jamais laisser une ligne `members` et une ligne `bans` pour ce couple.
- Les tests existants de `core` restent verts sans changer leurs assertions, hors `exclusion_is_closed_even_on_oneself` et l'ajout de `muted_until` à une valeur `member` littérale.

## Implementation Notes

- Écart de `codeur`, accepté : `tests/servers.rs` `exclusion_is_closed_on_a_server` devient `exclusion_is_open_on_a_server` (`204`). Il contredisait E05-REQ-42 comme `exclusion_is_closed_even_on_oneself`, que le plan listait seul.
- `begin` prend `Write::Other` aussi pour `set_read_marker` (`signals.rs`) : un muet garde sa position de lecture.
- `unban` applique `ban_members` sans hiérarchie, comme la ligne `DELETE /spaces/{space_id}/bans/{user_id}` de `contract.yaml` ; `ban` applique droit et hiérarchie.
- Les tests de `core` exigent `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres` (en-tête de `compose.test.yaml`).
- Vérification : `cargo fmt`, `cargo clippy -D warnings`, `cargo test --workspace` verts (425 tests, dont 20 dans `sanctions`). Scénario manuel `compose` + `curl`/`websocat` non joué.

## Plan Change Log

## Review Triage Log

Passe 1, lentille `quick` : high 0, medium 0, low 3, false 3, maybe-false 0.

| Constat | Verdict | Route | Preuve ou action |
|---|---|---|---|
| `unban` sans `Rank::acts_on` | false | rejet | `contract.yaml` donne `ban_members` seul à `DELETE …/bans/{user_id}` et « ban_members and hierarchy » à `PUT` ; un non-membre a le rang 0, la hiérarchie n'y protège personne. |
| `tests/servers.rs` modifié hors critère d'acceptation | low | patch | L'ancien test exigeait `403` contre E05-REQ-42 ; écart noté dans Implementation Notes. |
| Aucun test du muet sur un non-membre (`404`) | low | patch | Test ajouté par `codeur`. |
| Aucun test du retrait par `manage_messages` d'un muet (clause **Never**) | low | patch | Test ajouté par `codeur`. |
| Saisie : `none` sans barrière après `publish` | false | rejet | `drain` attend 400 ms (`support/mod.rs:94`), comme les tests de saisie de `signals.rs` ; le premier `publish` du test prouve le chemin dans cette fenêtre. |
| Course ban/accept : `kick` de remise à zéro ignoré | false | rejet | Le `kick` rend `404` quand l'acceptation a été refusée : ignorer ce code est voulu ; l'invariant est vérifié à chaque tour, avant la remise à zéro. |

## Design Notes

**Ordre d'une sanction** (mute, ban ; l'exclusion garde le sien) : `lock_space` (`404`) → cible = moi : `422 cannot_target_self` → `permissions::require` (`403`) → cible illisible : `404` → rang de la cible (`effective` ; non-membre : `404` pour mute, `Rank::Level(0)` pour ban) → `Rank::acts_on`, sinon `403` → corps (mute) → écriture, audit → commit → trames.

**Muet.** `UPDATE members SET muted_until = now() + make_interval(secs => $3) … RETURNING` ; audit `record_details("member.muted", {duration_seconds, muted_until})`, `muted_until` au format de `ts`. Levée : `UPDATE … SET muted_until = NULL WHERE … AND muted_until IS NOT NULL` ; zéro ligne : `204` sans audit ni trame. Une échéance passée compte comme non muet partout : la levée d'un muet échu écrit quand même (la colonne n'est pas `null`) ; acceptable, simple.

**`begin`.** Une requête : `SELECT CASE WHEN muted_until > now() THEN <ts> END FROM members WHERE space_id = $1 AND user_id = $2` ; aucune ligne : `404` ; valeur et `Write::Author` : `Problem::new(MemberMuted).with("muted_until", …)`. MP : aucun muet.

**Bannissement.** Déjà banni : `204` sans écriture ni trame. Sinon `INSERT bans`, puis `evict` si membre, audit `member.banned`. Levée : `DELETE FROM bans` ; audit `member.unbanned` seulement si une ligne part. La liste joint `profile_copies` (`username` `null` si absent), triée par `created_at, user_id`.

**`refuse_banned`.** Dans `join_server` aussi, pour qu'aucune entrée future n'y échappe ; `accept` l'appelle en plus, avant `410`, d'où un second contrôle sans effet.

## Verification

**Commands:**
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test -p core --test sanctions` -- expected: vert.
- `DATABASE_URL=postgres://messagerie:messagerie-test@127.0.0.1:5433/postgres cargo test --workspace` -- expected: vert.
- `cargo clippy --workspace --all-targets -- -D warnings` -- expected: aucun avertissement.
- `cargo fmt --all -- --check` -- expected: rien à reformater.
