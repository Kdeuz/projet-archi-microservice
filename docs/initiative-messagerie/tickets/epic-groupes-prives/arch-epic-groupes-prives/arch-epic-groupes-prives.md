---
title: "Groupes privés — Arch-epic de E03"
template: arch-epic
label: "Epic Technical Design"
version: 1.1.0
category: delivery
status: final
created: "2026-12-11"
updated: "2026-12-14"
companions:
  - contract.yaml
sources:
  - docs/initiative-messagerie/tickets/epic-groupes-prives/epic-groupes-prives.md
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml
  - "code : services/core, services/media (commit 583aa4a)"
---

# Groupes privés — Arch-epic de E03

## Table of Contents

- [Context and inherited spine](#context-and-inherited-spine) : ticket, capacités, OKR, invariants, décisions héritées.
- [Codebase grounding](#codebase-grounding) : code de `core` et `media` couplé aux MP, à généraliser.
- [Story seam contracts](#story-seam-contracts) : routes `/groups` et `/spaces`, refus, trames, images ; détail dans `contract.yaml`.
- [Data schema and migrations](#data-schema-and-migrations) : `spaces`, `groups`, `members`, `audit_log`, état `removed`, ordre des migrations.
- [Component and state flows](#component-and-state-flows) : vie d'un membre, envoi, retrait, appartenance, présence, images, suppression du compte, tests de couture.
- [Invariants and decisions](#invariants-and-decisions) : décisions `AD-37` à `AD-45`, vérification contre OKR et invariants.
- [Stack](#stack) : aucun ajout.
- [Spine impact and deferred](#spine-impact-and-deferred) : AD-10 amendé, Contract index, PRD, ticket, choix laissés à `bmad-build`.
- [Open questions](#open-questions) : aucune.

## Context and inherited spine

Ticket : [epic Groupes privés](../epic-groupes-prives.md). Aucun `prd-epic`. Spine parent : [arch-spine de l'initiative](../../../arch-spine-messagerie/arch-spine-messagerie.md). Le ticket n'est pas encore affiné : aucune exigence `E03-REQ-xx` n'existe. Ce document cite les capacités, les invariants et le « Done when » du ticket.

- Capacités : messagerie de base dans un groupe (CAP-4) ; espaces, personnalisation (CAP-5).
- Exigence héritée : présence vue par les autres membres, invisible vu hors ligne (E01-REQ-33).
- OKR : latence de livraison (OKR-1), Passable ≤ 1 s et Bon ≤ 300 ms au p95 ; tenue en charge (OKR-2), Passable 50 connectés. Le test de fin d'epic échoue au-dessus de OKR-1 Passable à 50 connectés.
- Invariants : autorisation côté backend (INV-1), lecture réservée (INV-2), message confirmé, message persisté (INV-3), ordre unique (INV-4), suppression et retrait effectifs (INV-7), journal d'audit (INV-8).
- Décisions du spine qui lient E03 : AD-1 à AD-4, AD-6, AD-7, AD-11, AD-15, AD-17, AD-18 ; séquence par conversation (AD-5) ; fichiers par `media` (AD-10) ; copie des profils (AD-12) ; audit dans la transaction (AD-14). De E01 : flux par producteur (AD-19), jeton EdDSA (AD-20), présence par `gateway` (AD-26), avatar lisible (AD-27), export par Object Store (AD-28). De E02 : resynchronisation (AD-29), livraison directe (AD-30), signaux filtrés par `core` (AD-32), position de lecture monotone (AD-33), compte supprimé anonymisé (AD-34), sonde OKR-1 (AD-35), envoi idempotent (AD-36).
- Décision de l'initiative du 2026-12-08 : E03 construit le journal d'audit ; E05 l'étend ([initiative, Notes](../../../initiative-messagerie.md#notes)).
- E03 définit Espace et Membre ; E04 les reprend.

## Codebase grounding

E02 a livré `core`. Le code des MP suppose une conversation à deux participants.

| Élément existant | Fichier | Couplage aux MP |
|---|---|---|
| Accès à une conversation | `services/core/src/conversations.rs` (`Access::of`) | lit `dm_pairs` seul ; `Access.other` vaut un seul utilisateur |
| Verrou de paire | `services/core/src/pairs.rs`, `messages.rs` (`begin`) | `pg_advisory_xact_lock` sur la paire (AD-31) |
| Règle d'envoi | `messages.rs` (`require_friends`) | amitié acceptée exigée |
| Destinataires | `messages.rs` (`publish`) | `me` et `other` |
| Liste des conversations | `conversations.rs` (`list_conversations`) | `kind: "dm"` et `peer` en dur |
| « vu » et saisie | `services/core/src/signals.rs` | `Access.other`, amitié |
| Présence | `services/core/src/presence.rs` (`fan_out`) | amis acceptés seuls |
| Anonymisation | `services/core/src/deletion.rs` | `dm_pairs` |
| Conversations | `services/core/migrations/0006_conversations.sql` | `CHECK (kind IN ('dm'))` |
| Messages | `migrations/0007_messages.sql` | `CHECK (state IN ('sent','edited','deleted'))` ; contenu nul ssi `deleted` |
| Fichiers | `services/media/migrations/0002_files.sql` | `CHECK (purpose IN ('avatar','export'))` |
| Billet `upload` | `crates/common` (billet `media_ticket`, contrat E01) | `purpose: avatar` seul ; `core` n'a pas encore de clé de signature |
| Lecture par billet | `services/media/src/routes.rs` (`read_file`) | `no-store`, `Content-Disposition: attachment` |
| Test de charge | `load/messagerie.js`, `load/run.sh` | MP seuls |


Constats :

- Aucune table Espace, Membre ou Journal d'audit n'existe.
- `media` efface sur `identity.user.deleted` les fichiers dont `owner_id` vaut l'utilisateur. Une image d'espace porte donc l'identifiant de l'espace en `owner_id`, jamais celui de l'admin qui l'envoie.
- `media` consomme le flux `IDENTITY` seul. E03 lui ajoute `CORE`.

## Story seam contracts

Le contrat lisible par machine est [contract.yaml](contract.yaml). Il fixe routes, corps, codes d'erreur, trames, événements et bornes. Cette section résume ce que plusieurs stories ou epics partagent.

**API HTTP de `core`, ajouts** (préfixe `/api/core`). Une route `/spaces` vaut pour tout espace ; E04 la reprend pour les serveurs. Une route `/groups` vaut pour les groupes seuls.

| Route | Rôle | Règle |
|---|---|---|
| `POST /groups` | Crée un groupe avec 1 à 9 amis ; le créateur devient admin | AD-40, AD-45 |
| `PATCH /groups/{id}` | Règle `add_policy` | admin, AD-40 |
| `PUT /groups/{id}/admin` | Transfère le rôle d'admin | admin, AD-40, AD-42 |
| `GET /spaces`, `GET /spaces/{id}` | Espaces de l'appelant | INV-2 |
| `PATCH /spaces/{id}` | Nom, photo, fond | admin, AD-43 |
| `POST /spaces/{id}/image-upload-tickets` | Billet d'envoi de la photo ou du fond | admin, AD-43 |
| `GET /spaces/{id}/members` | Membres, pseudo, présence | E01-REQ-33, AD-44 |
| `POST /spaces/{id}/members` | Ajoute un ami | `add_policy`, AD-45 |
| `DELETE /spaces/{id}/members/{user_id}` | Exclut un membre | admin, AD-42 |
| `DELETE /spaces/{id}/members/me?successor_id=` | Quitte l'espace | AD-40 |
| `PUT /spaces/{id}/members/{user_id}/nickname` | Pseudo propre à l'espace | soi-même, ou l'admin |
| `POST /conversations/{id}/messages/{message_id}/removal` | Retrait d'un message par l'admin | AD-41, INV-7, INV-8 |

Les routes de message de E02 servent aussi le groupe. L'accès passe par l'appartenance, et aucune amitié n'est exigée (AD-38).

**Refus.** Un non-membre reçoit `404 not_found` sur toute route d'un espace ou de sa conversation, avant tout autre contrôle (INV-2). Un membre sans le droit reçoit `403 permission_denied`. Ajouter un non-ami répond `403 member_add_refused`, même réponse quand un blocage a mis fin à l'amitié (AD-31).

**Trames WebSocket ajoutées** (serveur vers client) : `space.updated`, `member.updated`, `member.left`, `space.removed`. Ces trames ne portent aucun `seq`. Le retrait d'un message réutilise `message.updated`, avec l'état `removed`.

**`media`.** Nouvelle route `GET /api/media/space-images/{file_id}`, lisible par tout porteur d'un jeton d'accès (AD-43). Nouveaux buts de fichier : `space_icon`, `space_background`. `core` signe leurs billets d'envoi avec sa propre clé.

**JetStream.** `core` publie `core.file.released` par l'outbox, sur le flux `CORE`. `media` ajoute un consommateur durable sur `CORE`.

**Part d'export de `core`** : `core.memberships`. Les messages de groupe d'un utilisateur entrent déjà dans `core.messages`.

## Data schema and migrations

Base `core`, migrations dans `services/core/migrations/`. Base `media`, une migration.

```mermaid
erDiagram
  SPACES ||--o| GROUPS : "est un groupe"
  SPACES ||--o{ MEMBERS : "compte"
  SPACES ||--o{ CONVERSATIONS : "contient"
  CONVERSATIONS ||--o{ MESSAGES : "contient"
  SPACES {
    uuid id PK
    text kind "group ; E04 server"
    text name "null : noms des membres"
    uuid icon_file_id "fichier media"
    uuid background_file_id "fichier media"
    timestamptz created_at
  }
  GROUPS {
    uuid space_id PK, FK
    uuid admin_id "membre"
    text add_policy "admin_only, all_members"
  }
  MEMBERS {
    uuid space_id PK, FK
    uuid user_id PK
    text nickname "null : pseudo du compte"
    timestamptz joined_at
  }
  CONVERSATIONS {
    uuid id PK
    text kind "dm, group ; E04 channel"
    uuid space_id FK "null pour un MP"
    bigint seq
  }
  MESSAGES {
    uuid id PK
    text state "sent, edited, deleted, removed"
    text content "null si deleted ou removed"
    timestamptz removed_at
  }
  AUDIT_LOG {
    uuid id PK
    uuid space_id "sans clé étrangère"
    text actor_kind "user ; E09 system"
    uuid actor_id "pseudonyme après suppression du compte"
    text action
    uuid target_user_id
    uuid target_message_id
    jsonb details
    timestamptz created_at
  }
```

- `spaces` : aucun état « supprimé ». Le départ du dernier membre supprime la ligne, et la cascade emporte `groups`, `members`, la conversation, ses messages et ses positions de lecture.
- `groups.admin_id` : un membre du groupe. `core` le garantit sous le verrou d'espace (AD-39) ; aucune clé étrangère composée.
- `members` : index sur `user_id`, pour `GET /spaces`, la présence et la suppression du compte.
- `groups`, `members` et `conversations.space_id` référencent `spaces` avec `ON DELETE CASCADE`.
- `conversations` : `kind IN ('dm', 'group')`. Contrainte : `(kind = 'dm') = (space_id IS NULL)`. Index unique partiel sur `space_id` `WHERE kind = 'group'` : une seule conversation par groupe.
- `messages` : `state` gagne `removed` et la colonne `removed_at` arrive. La contrainte de contenu devient `(state IN ('deleted', 'removed')) = (content IS NULL)`.
- `audit_log` : aucune clé étrangère, pour survivre à la suppression du groupe. Index sur `(space_id, created_at)`. Le rôle de `core` garde `UPDATE` pour la seule anonymisation (AD-14).
- `read_markers` : la clé étrangère vers `conversations` prend `ON DELETE CASCADE`.
- `media.files` : `purpose` gagne `space_icon` et `space_background`.

**Ordre des migrations.** `core` : `0010_spaces` (`spaces`, `groups`, `members`), `0011_conversations_space` (colonne, contraintes, index), `0012_messages_removed` (état, colonne, contrainte), `0013_audit_log`, `0014_read_markers_cascade`. `media` : `0006_space_images`. Aucune donnée à migrer : chaque ligne existante est un MP et garde un état valide. Retour arrière : une migration corrective en avant.

## Component and state flows

**Vie d'un membre.**

```mermaid
stateDiagram-v2
  [*] --> membre : POST /groups, ou POST /members par un ami
  membre --> admin : création, transfert, ou succession
  admin --> membre : PUT /groups/{id}/admin vers un autre membre
  membre --> [*] : quitte, exclu par l'admin, ou compte supprimé
  admin --> [*] : quitte ou compte supprimé, avec succession
```

Succession de l'admin qui part : le `successor_id` fourni, sinon le membre au `joined_at` le plus ancien, à égalité le plus petit `user_id`. Le dernier membre qui part supprime le groupe. Il publie `core.file.released` pour la photo et le fond.

**Envoi dans un groupe.**

```mermaid
sequenceDiagram
  participant A as Client de A
  participant CO as core
  participant N as nats
  participant G as gateway
  participant M as Clients des membres
  A->>CO: POST /conversations/{id}/messages, Idempotency-Key
  CO->>CO: transaction : spaces FOR SHARE, profile_copies FOR SHARE
  CO->>CO: membre ? sinon 404 (rollback, INV-2)
  CO->>CO: clé d'idempotence déjà vue ? alors 201 avec le message existant
  CO->>CO: UPDATE conversations SET seq = seq + 1 RETURNING
  CO->>CO: INSERT messages ; lit les membres ; commit
  CO-->>A: 201 message (INV-3)
  CO->>N: delivery.<user_id> par membre, auteur compris
  N->>G: livraison
  G->>M: trame message.created
```

- Les destinataires sont les membres lus dans la transaction du changement. Un membre exclu avant le commit ne reçoit rien. Un membre ajouté après le commit rattrape par l'historique.
- Un groupe n'a pas de verrou de paire. `core` cherche la clé d'idempotence sous le verrou d'espace, juste après le contrôle d'appartenance, avant toute autre règle. Le code de E02 fait déjà ce contrôle d'accès avant la clé (`Access::load`).
- Un groupe de 10 coûte 10 publications par message. Le test de fin d'epic le mesure.
- Édition et suppression par l'auteur suivent le même chemin. Un message `removed` refuse édition et suppression : `409 message_removed`.

**Retrait par l'admin.** Une transaction : verrou d'espace `FOR SHARE`, l'acteur est l'admin, le message n'est ni `deleted` ni `removed`, `seq` suivant, `UPDATE messages SET state = 'removed', content = NULL, removed_at = now(), last_change_seq = seq`, puis `INSERT audit_log` (`message.removed`). Après le commit, `message.updated` part vers chaque membre. Un message déjà `removed` rend `204` sans nouvelle ligne au journal.

**Changement d'appartenance.** Ajout, retrait, départ, transfert d'admin et réglages prennent le verrou d'espace en `FOR UPDATE`. Après le commit :

| Changement | Trame aux membres, personne visée comprise sauf au départ | Trame à la personne visée |
|---|---|---|
| Ajout | `member.updated` | `space.updated`, en plus |
| Pseudo | `member.updated` | (comprise) |
| Exclusion, départ | `member.left`, aux membres restants | `space.removed`, dernière livraison |
| Succession ou transfert | `space.updated` | (comprise) |
| Nom, photo, fond, `add_policy` | `space.updated` | — |

Aucun message système (« X a rejoint ») : choix du porteur du produit du 2026-12-11. Un membre exclu perd la lecture à son commit : toute requête suivante répond `404` (INV-2). Ses messages restent dans le groupe.

**Présence entre co-membres.** `presence::fan_out` livre `presence.updated` aux amis acceptés et aux co-membres, sans doublon. `GET /spaces/{id}/members` demande l'état courant par `rpc.gateway.presence.query`, délai 500 ms. Sans réponse, `presence` vaut `null`. Un membre invisible sort `offline`, car `gateway` publie l'état vu par les autres (E01-REQ-33). Sur `member.updated` ou `space.updated`, le client recharge la liste des membres pour lire leur présence.

**« Vu » et saisie.** `read_marker.updated` et `typing.started` partent vers chaque membre, sauf l'auteur pour la saisie. Le client affiche « vu par N » sous un message. Aucun contrôle d'amitié dans un groupe.

**Images d'espace.**

```mermaid
sequenceDiagram
  participant C as Client de l'admin
  participant CO as core
  participant ME as media
  C->>CO: POST /spaces/{id}/image-upload-tickets {slot}
  CO-->>C: billet upload signé par core, owner_id = space_id
  C->>ME: POST /files?ticket=...
  ME->>ME: vérifie clé de core, but permis, taille, octets magiques
  ME-->>C: 201 {file_id}
  C->>CO: PATCH /spaces/{id} {icon_file_id}
  CO->>CO: commit ; outbox core.file.released pour l'ancien fichier
  CO-->>C: 200 space
  CO-)ME: core.file.released (JetStream)
  ME->>ME: efface si but d'espace et owner_id égal
```

`core` ne lit pas la base de `media` et accepte le `file_id` fourni par l'admin. Un `file_id` inconnu, ou d'un autre but, donne une image `404` sur `/space-images`, et le client affiche l'image par défaut. Le `file_id` d'un autre espace s'affiche, sans risque : cette image est déjà lisible par tout utilisateur connecté. `media` vérifie `owner_id` avant d'effacer : un admin qui pose le `file_id` d'un autre fichier ne peut pas le faire effacer.

**Suppression d'un compte** (consommateur `identity.user.deleted`, ajouts à AD-34) :

1. verrouille en `FOR UPDATE` les espaces du compte, triés par `id`, puis `profile_copies` du compte ;
2. supprime ses lignes `members`, avec la succession d'admin et la suppression d'un groupe vide ;
3. remplace `actor_id` et `target_user_id` du compte dans `audit_log` par son pseudonyme (AD-42).

Les livraisons `member.left` et `space.updated` partent après le commit du consommateur.

**Tests de couture.** Tests d'intégration par `#[sqlx::test]` :

- envoi concurrent de 20 messages par 5 membres : `seq` de 1 à 20, sans trou ni doublon (INV-4) ;
- retrait d'un membre et envoi concurrents : soit le message existe et le membre l'a reçu, soit `404` ;
- ajout concurrent de deux membres au 9e membre : un `201`, un `409 space_full` ;
- départ concurrent des deux derniers membres : le groupe disparaît, aucune ligne orpheline ;
- départ de l'admin sans successeur : le plus ancien membre devient admin ;
- retrait par l'admin : contenu absent de `/messages` et `/changes` (INV-7), une ligne `message.removed` au journal (INV-8) ;
- retrait demandé par un non-admin : `403 permission_denied`, aucune ligne au journal ;
- lecture par un ancien membre : `404` (INV-2) ;
- ajout d'un non-ami, ou d'un ami devenu bloqué : `403 member_add_refused`, même corps ;
- `add_policy = admin_only` : un membre reçoit `403 permission_denied` ;
- présence : un co-membre non ami reçoit `presence.updated` ; un membre invisible sort `offline` ;
- `core.file.released` avec un `owner_id` faux : `media` n'efface rien ;
- édition ou suppression d'un message `removed` : `409 message_removed` ;
- départ de l'admin avec un `successor_id` non membre : `422 validation_failed` ;
- compte supprimé : ses messages restent anonymes, sa ligne `members` disparaît, son identifiant n'apparaît plus dans `audit_log`.

## Invariants and decisions

### AD-37 — Espace et Membre génériques

- **Binds:** E03, E04, E05, E06, E07, E08
- **Prevents:** deux modèles d'appartenance, un pour les groupes et un pour les serveurs ; un pseudo d'espace rangé hors de Membre.
- **Rule:** `core` range chaque groupe et chaque serveur dans `spaces`, avec `kind`. Les réglages propres au groupe vivent dans `groups`.
- **Rule:** `members` porte l'appartenance et le pseudo propre à l'espace. E05 y ajoute rôles, droits et sanctions.
- **Rule:** une conversation d'espace porte `space_id`. Un groupe a une seule conversation. Un MP n'a aucun `space_id`.
- **Why:** le PRD définit Espace et Membre une fois pour E03 et E04.

### AD-38 — Accès et destinataires par l'appartenance

- **Binds:** E03, E04, E05, E06, E08
- **Prevents:** un ancien membre qui lit encore le groupe ; un message livré à un non-membre ; une règle d'amitié appliquée dans un groupe.
- **Rule:** `core` donne l'accès à une conversation de groupe à chaque membre de son espace. Toute autre personne reçoit `404`, avant tout autre contrôle (INV-2).
- **Rule:** `core` lit les membres dans la transaction du changement et livre à chacun d'eux après le commit. L'auteur reçoit aussi la livraison.
- **Rule:** dans un groupe, `core` n'exige aucune amitié pour envoyer, éditer, lire ou écrire. Un blocage n'a aucun effet dans un groupe.
- **Rule:** un nouveau membre lit tout l'historique du groupe.
- **Why:** règles du porteur du produit du 2026-12-11. Applique AD-3 aux espaces.

### AD-39 — Verrou d'espace et ordre des verrous

- **Binds:** E03, E04, E05
- **Prevents:** un message livré à un membre exclu dans la même seconde ; un groupe qui dépasse 10 membres ; un interblocage entre envoi et suppression du compte.
- **Rule:** chaque changement d'appartenance ou de réglage prend `SELECT … FROM spaces WHERE id = $1 FOR UPDATE`. Chaque écriture de message dans un espace prend la même ligne en `FOR SHARE`.
- **Rule:** l'ordre des verrous est fixe : ligne `spaces`, verrou de paire (AD-31), `profile_copies`, puis ligne `conversations` par l'incrément de `seq`. C'est l'ordre du code de E02. Plusieurs espaces se verrouillent par `id` croissant. E04 insère la ligne `invites` après le verrou de paire (AD-48 de l'[arch-epic de E04](../../epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md)).
- **Rule:** le consommateur de suppression du compte verrouille les espaces du compte avant `profile_copies` du compte. Amende AD-34 : voir [Spine impact and deferred](#spine-impact-and-deferred).
- **Why:** un message commité avant un retrait atteint le membre ; un message qui suit lui est refusé. AD-34 garde sa règle sur `profile_copies`.

### AD-40 — Un admin par groupe

- **Binds:** E03, E05
- **Prevents:** un groupe sans admin ; deux admins ; un réglage du groupe accepté d'un simple membre.
- **Rule:** `groups.admin_id` désigne un seul membre. Le créateur devient admin.
- **Rule:** seul l'admin change le nom, la photo, le fond et `add_policy`, exclut un membre, retire un message et transfère son rôle.
- **Rule:** avec `add_policy = admin_only`, seul l'admin ajoute un membre. Avec `all_members`, tout membre ajoute un membre.
- **Rule:** chaque membre règle son propre pseudo. L'admin règle le pseudo de tout membre.
- **Rule:** quand l'admin part, `core` donne le rôle au successeur fourni, sinon au membre le plus ancien. Le départ du dernier membre supprime le groupe.
- **Rule:** amendée par AD-58 de l'[arch-epic de E05](../../epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md) le 2026-12-14 : un membre qui détient le droit exclut ou retire aussi ; l'admin accorde les droits en propre.
- **Why:** règles du porteur du produit du 2026-12-11. E05 remplace ces contrôles par des droits, sans changer `groups.admin_id`.

### AD-41 — Retrait d'un message par l'état `removed`

- **Binds:** E03, E05, E09
- **Prevents:** un contenu retiré encore lisible (INV-7) ; un retrait sans trace (INV-8) ; un auteur qui réécrit un message retiré.
- **Rule:** l'admin retire un message par `POST …/removal`. `core` passe le message en `removed` et met `content` à `null`, dans la transaction de la ligne d'audit.
- **Rule:** `core` incrémente `seq` pour le retrait et livre `message.updated` à chaque membre.
- **Rule:** un message `removed` refuse édition et suppression : `409 message_removed`.
- **Rule:** le retrait d'un message déjà supprimé par son auteur répond `409 message_deleted` (code de E02). Un message déjà `removed` répond `204`, sans nouvelle ligne au journal.
- **Why:** « retirer » vaut `removed` dans le vocabulaire du spine. E05 et E09 font aussi passer un message à `removed`, depuis `in_review`.

### AD-42 — Journal d'audit

- **Binds:** E03, E05, E09
- **Prevents:** trois schémas de journal ; un compte supprimé identifiable dans le journal ; une ligne perdue avec le groupe.
- **Rule:** `core` écrit `audit_log` dans la transaction de chaque action de modération (AD-14). En E03 : `message.removed`, `member.excluded`, `admin.transferred`.
- **Rule:** une ligne porte `space_id`, `actor_kind`, `actor_id`, `action`, `target_user_id`, `target_message_id` et `details`. `details` ne contient jamais le texte d'un message, ni un pseudo, un nom ou un identifiant d'utilisateur.
- **Rule:** seule une action d'un admin entre au journal en E03. Un départ, la succession qui le suit et les effets de la suppression d'un compte n'y entrent pas : ce ne sont pas des actions de modération.
- **Rule:** `audit_log` n'a aucune clé étrangère. La suppression d'un groupe garde ses lignes.
- **Rule:** à la suppression d'un compte, `core` tire un UUID aléatoire, son pseudonyme. `core` remplace par ce pseudonyme chaque `actor_id` et chaque `target_user_id` du compte (AD-11).
- **Rule:** E03 n'expose aucune lecture du journal. E05 ajoute la route et l'écran.
- **Why:** décision de l'initiative du 2026-12-08 : E03 construit le journal, E05 l'étend. E09 ajoute `actor_kind = system`.

### AD-43 — Images d'espace lisibles par tout utilisateur connecté

- **Binds:** E03, E04
- **Prevents:** une URL signée périmée dans une liste d'espaces ; une image d'espace effacée avec le compte de l'admin ; un fichier effacé par un `file_id` étranger.
- **Rule:** `core` signe les billets `upload` des buts `space_icon` et `space_background`, avec sa propre clé Ed25519. `owner_id` vaut l'identifiant de l'espace.
- **Rule:** `media` accepte de `core` ces deux buts seuls, et de `identity` le but `avatar` seul.
- **Rule:** `media` sert `GET /space-images/{file_id}` à tout porteur d'un jeton d'accès valide, sans billet, pour ces deux buts seuls.
- **Rule:** quand une image est remplacée, effacée, ou que le groupe disparaît, `core` publie `core.file.released` par l'outbox. `media` efface le fichier si son but est un but d'espace et si son `owner_id` est égal.
- **Why:** choix du porteur du produit du 2026-12-11, sur le modèle de l'avatar (AD-27). Coût accepté : un ancien membre qui garde le `file_id` voit encore l'image. Amende AD-10 : voir [Spine impact and deferred](#spine-impact-and-deferred).

### AD-44 — Présence livrée aux co-membres

- **Binds:** E03, E04
- **Prevents:** un membre qui ne voit pas la présence d'un co-membre non ami ; une présence gardée dans `core`.
- **Rule:** `core` livre `presence.updated` à l'union des amis acceptés et des co-membres de groupe, sans doublon.
- **Rule:** `GET /spaces/{id}/members` lit la présence par `rpc.gateway.presence.query`, comme `GET /friends` (AD-32).
- **Rule:** la présence s'étend aux co-membres d'un serveur : tranché par AD-50 de l'[arch-epic de E04](../../epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md) le 2026-12-14.
- **Why:** « Done when » du ticket et E01-REQ-33. Un serveur peut compter des milliers de membres : E04 en mesure le coût.

### AD-45 — Taille et composition du groupe

- **Binds:** E03
- **Prevents:** un groupe de plus de 10 membres ; un inconnu ajouté à un groupe.
- **Rule:** un groupe compte 10 membres au plus, admin compris. `core` compte les membres sous le verrou d'espace en `FOR UPDATE`.
- **Rule:** l'acteur ajoute seulement un ami accepté, à la création comme après. La création demande au moins un ami.
- **Why:** règles du porteur du produit du 2026-12-11.

**Vérification contre OKR et invariants.**

- OKR-1 : le chemin d'envoi garde une transaction courte et des publications NATS core, sans saut JetStream (AD-30). Un groupe de 10 ajoute 8 publications par message par rapport à un MP. La conception vise OKR-1 Bon (≤ 300 ms). Le test de fin d'epic échoue au-dessus de OKR-1 Passable (1 s).
- OKR-2 : 50 connectés répartis en 10 groupes de 5. Le test rapporte le p95 des groupes à côté de celui des MP.
- INV-1 : chaque route d'espace vérifie membre, puis admin ou `add_policy`. INV-2 : AD-38, `404` à un non-membre ; INV-2 porte sur les conversations, et une image d'espace n'en fait pas partie (AD-43). INV-3 : `201` après le commit seul. INV-4 : `seq` sous verrou (AD-5). INV-7 : `content` à `null` dans la transaction du retrait (AD-41). INV-8 : ligne d'audit dans la même transaction (AD-42).

## Stack

Aucune crate ni aucun outil ajouté. `core` reprend les dépendances du workspace et la signature EdDSA de `crates/common` (`ticket.rs`). k6 reste en version 2.4.0 ([veille k6](../../../../veille/k6-test-de-charge.md)).

## Spine impact and deferred

Appliqué au [spine](../../../arch-spine-messagerie/arch-spine-messagerie.md) le 2026-12-11 :

- **AD-10** : la règle « `core` (espaces, pièces jointes) émet des URL de lecture signées » ne vaut plus pour les images d'espace. Nouvelle règle : une image d'espace n'est pas privée ; `media` la sert à tout porteur d'un jeton d'accès valide (AD-43). Les pièces jointes (E07) gardent l'URL signée.
- **Contract index** : ajouter « Espace, Membre, images d'espace, journal d'audit », état « écrit », propriétaire E03, E04 et E05 l'étendent, chemin `tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml`. La ligne « API HTTP de `core` » cite aussi ce contrat.
- **Capability map** : AD-37, AD-38, AD-39, AD-41 et AD-42 lient plusieurs epics. Le spine les cite dans sa liste d'introduction.
- **AD-3** : AD-38 applique la règle des destinataires aux espaces. Aucun conflit.
- **INV-2** : une image d'espace n'est pas une conversation. AD-43 la sert à tout utilisateur connecté, choix du porteur du produit du 2026-12-11.

Hors du spine :

- **PRD, Shared nouns** : le Journal d'audit appartient à E03, puis E05 l'étend (décision de l'initiative du 2026-12-08). John met à jour la colonne.
- **Ticket de l'epic** : Sofia affine E03 avec les règles du 2026-12-11 : amis seuls, 10 membres, tout l'historique, départ, retrait d'un membre, succession, transfert, blocage sans effet, personnalisation par l'admin, pseudo par soi-même ou par l'admin, bornes, test en 10 groupes de 5.
- **Arch-epic de E02, AD-34** : le consommateur de suppression du compte verrouille d'abord les espaces du compte, puis `profile_copies` (AD-39). Ajouté à AD-34 le 2026-12-11.
- **Arch-epic de E02, AD-36** : dans un groupe, la clé d'idempotence se cherche sous le verrou d'espace, après le contrôle d'appartenance. Ajouté à AD-36 le 2026-12-11.
- **Arch-epic de E02** : AD-29, AD-30, AD-32 et AD-33 valent déjà pour E03 ; aucun changement.

**Laissé à `bmad-build`.** Structure des modules de `core` (généralisation de `Access`) ; nom des variables d'environnement de la clé de `core` hors `CORE_MEDIA_TICKET_PRIVATE_KEY` ; colonnes exactes de la part `core.memberships` ; forme de `details` par action ; écrans Lit ; seed des groupes du test de charge.

## Open questions

Aucune. Les règles produit sont tranchées le 2026-12-11.
