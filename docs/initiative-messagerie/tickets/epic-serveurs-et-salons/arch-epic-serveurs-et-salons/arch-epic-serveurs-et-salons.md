---
title: "Serveurs et salons — Arch-epic de E04"
template: arch-epic
label: "Epic Technical Design"
version: 1.1.0
category: delivery
status: final
created: "2026-12-14"
updated: "2026-12-14"
companions:
  - contract.yaml
sources:
  - docs/initiative-messagerie/tickets/epic-serveurs-et-salons/epic-serveurs-et-salons.md
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md
  - docs/charge/2026-12-13-b4ed8ef-2.md
  - "code : services/core, services/gateway, load/ (commit 7ab0b08)"
---

# Serveurs et salons — Arch-epic de E04

## Table of Contents

- [Context and inherited spine](#context-and-inherited-spine) : ticket, capacités, OKR, invariants, décisions héritées.
- [Codebase grounding](#codebase-grounding) : code de `core` couplé aux groupes, à généraliser.
- [Story seam contracts](#story-seam-contracts) : routes `/servers` et `/invites`, refus, trames, couture `moderation_gate` ; détail dans `contract.yaml`.
- [Data schema and migrations](#data-schema-and-migrations) : `servers`, `categories`, `channels`, `invites`, ordre des migrations.
- [Component and state flows](#component-and-state-flows) : vie d'un membre, création, vie d'un lien, entrée par lien, envoi, organisation, suppression, signaux, tests de couture.
- [Invariants and decisions](#invariants-and-decisions) : décisions `AD-46` à `AD-51`, vérification contre OKR et invariants.
- [Stack](#stack) : aucun ajout.
- [Spine impact and deferred](#spine-impact-and-deferred) : Contract index, Capability map, décisions reportées, choix laissés à `bmad-build`.
- [Open questions](#open-questions) : aucune.

## Context and inherited spine

Ticket : [epic Serveurs et salons](../epic-serveurs-et-salons.md). Aucun `prd-epic`. Spine parent : [arch-spine de l'initiative](../../../arch-spine-messagerie/arch-spine-messagerie.md). Le ticket n'est pas encore affiné : aucune exigence `E04-REQ-xx` n'existe. Ce document cite les capacités, les invariants et le « Done when » du ticket.

- Capacités : messagerie de base dans un salon (CAP-4) ; serveurs, salons, catégories, invitations, personnalisation (CAP-5).
- Exigence héritée : présence vue par les autres membres, invisible vu hors ligne (E01-REQ-33).
- OKR : latence de livraison (OKR-1), Passable ≤ 1 s et Bon ≤ 300 ms au p95 ; tenue en charge (OKR-2), Passable 50 et Bon 500 connectés. Le test de fin d'epic échoue au-dessus de OKR-1 Passable à 50 connectés, et mesure OKR-1 à 500 connectés.
- Invariants : autorisation côté backend (INV-1), lecture réservée (INV-2), message confirmé, message persisté (INV-3), ordre unique (INV-4), bannissement (INV-6).
- Décisions du spine qui lient E04 : AD-1 à AD-4, AD-6, AD-7, AD-11, AD-15, AD-17, AD-18 ; séquence par conversation (AD-5) ; porte de modération (AD-8) ; fichiers par `media` (AD-10) ; copie des profils (AD-12).
- De E01 : flux par producteur (AD-19), jeton EdDSA (AD-20), présence par `gateway` (AD-26), avatar lisible (AD-27), export par Object Store (AD-28).
- De E02 : resynchronisation (AD-29), livraison directe (AD-30), signaux filtrés par `core` (AD-32), position de lecture monotone (AD-33), compte supprimé anonymisé (AD-34), sonde OKR-1 (AD-35), envoi idempotent (AD-36).
- De E03 : Espace et Membre génériques (AD-37), accès par l'appartenance (AD-38), verrou d'espace (AD-39), retrait par l'état `removed` (AD-41), journal d'audit (AD-42), images d'espace (AD-43), présence aux co-membres (AD-44).
- Décision de l'initiative du 2026-12-08 : E04 attend E03, propriétaire d'Espace et de Membre ([initiative, Notes](../../../initiative-messagerie.md#notes)).
- Hors périmètre : rôles, droits, exclusion et bannissement (E05) ; classifieur branché sur `moderation_gate` (E09).

## Codebase grounding

E03 a généralisé `core` aux espaces, mais chaque espace y est un groupe : une seule conversation, un admin dans `groups`.

| Élément existant | Fichier | Couplage aux groupes |
|---|---|---|
| Lecture d'un espace | `services/core/src/spaces.rs` (`space_json`) | `JOIN groups` interne ; `conversation_id` unique |
| Contrôle d'admin | `spaces.rs` (`require_admin`) | lit `groups.admin_id` ; sert réglages, images, retrait, pseudo, exclusion |
| Membres | `services/core/src/members.rs` (`member_json`, `add_member`, `remove_member`) | `JOIN groups` ; `add_policy`, amitié et `group_max_members` à l'ajout ; succession au plus ancien |
| Accès à une conversation | `services/core/src/conversations.rs` (`Access::of`, `Scope::Group`) | `space_id` non nul vaut groupe ; accès par `members` |
| Destinataires | `conversations.rs` (`recipients`) | tous les membres de l'espace |
| Liste des conversations | `conversations.rs` (`list_conversations`) | conversations de groupe avec la position de lecture de chaque membre |
| Envoi, édition, suppression | `services/core/src/messages.rs` (`begin`, `send`, `edit`, `delete`) | `spaces` en `FOR SHARE`, appartenance ; publication juste après le commit, sans étape entre les deux |
| Retrait | `messages.rs` (`remove`) | `require_admin` du groupe |
| « Vu » et saisie | `services/core/src/signals.rs` | position de lecture et saisie livrées à tous les membres |
| Présence | `services/core/src/presence.rs` (`fan_out`) | amis et co-membres de `kind = 'group'` seuls |
| Réglages et images | `services/core/src/settings.rs` | `require_admin` ; billet `space_icon`, `space_background`, `owner_id` = espace |
| Suppression du compte | `services/core/src/deletion.rs` | `remove_member` par espace, verrous par `id` croissant (AD-39) |
| Export | `services/core/src/exports.rs` | `LEFT JOIN groups` pour `is_admin` |
| Schéma | `services/core/migrations/0010_spaces.sql`, `0011_conversations_space.sql` | `spaces.kind IN ('group')` ; `conversations.kind IN ('dm','group')` ; index unique `space_id` `WHERE kind = 'group'` |
| Livraison | `services/gateway/src/lib.rs` | abonnement `delivery.*` ; compte des connexions au journal toutes les 10 s |
| Test de charge | `load/messagerie.js`, `load/run.sh` | `USERS = 50` en dur ; scénarios MP et groupes |

Constats :

- Aucune table Salon, Catégorie ou Lien d'invitation n'existe.
- `media` sert déjà les images d'un serveur : le billet porte l'identifiant de l'espace en `owner_id`, quel que soit son `kind` (AD-43).
- Le chemin d'envoi publie les livraisons juste après le commit. `moderation_gate` n'existe pas encore.
- Dernier test de charge ([rapport du 2026-12-13](../../../../charge/2026-12-13-b4ed8ef-2.md)) : p95 de 118 ms en MP et de 139 ms en groupe, à 50 connectés.

## Story seam contracts

Le contrat lisible par machine est [contract.yaml](contract.yaml). Il fixe routes, corps, codes d'erreur, trames, bornes et la couture `moderation_gate`. Cette section résume ce que plusieurs stories ou epics partagent.

**API HTTP de `core`, ajouts** (préfixe `/api/core`). Une route `/servers` vaut pour les serveurs seuls. Les routes `/spaces` de E03 servent aussi les serveurs.

| Route | Rôle | Règle |
|---|---|---|
| `POST /servers` | Crée un serveur et son salon « général » ; le créateur devient propriétaire | AD-46, AD-47 |
| `DELETE /servers/{id}` | Supprime le serveur | propriétaire, AD-46 |
| `PUT /servers/{id}/owner` | Transfère le rôle de propriétaire | propriétaire, AD-46 |
| `GET /servers/{id}/channels` | Catégories, salons, `seq` et position de lecture de l'appelant | INV-2 |
| `POST`, `PATCH`, `DELETE /servers/{id}/categories…` | Crée, renomme, supprime une catégorie | propriétaire, AD-47 |
| `POST`, `PATCH`, `DELETE /servers/{id}/channels…` | Crée, renomme, supprime un salon | propriétaire, AD-47 |
| `PUT /servers/{id}/layout` | Ordre complet des catégories et des salons | propriétaire, AD-47 |
| `POST /servers/{id}/invites` | Crée un lien d'invitation | tout membre, AD-48 |
| `GET /servers/{id}/invites` | Liens actifs : tous pour le propriétaire, les siens pour un membre | AD-48 |
| `DELETE /servers/{id}/invites/{code}` | Révoque un lien | propriétaire ou créateur, AD-48 |
| `GET /invites/{code}` | Aperçu du serveur avant de rejoindre | tout utilisateur connecté qui tient le code, AD-48 |
| `POST /invites/{code}/accept` | Rejoint le serveur | AD-48 |

Les routes de message de E02 servent aussi les salons. L'accès passe par l'appartenance au serveur ; aucune amitié n'est exigée et un blocage n'a aucun effet (AD-38).

**Routes de E03 sur un serveur.** Le propriétaire règle nom, photo et fond par `PATCH /spaces/{id}` et les billets d'image. Tout membre ajoute un ami accepté par `POST /spaces/{id}/members`. Le propriétaire qui part reçoit `409 owner_cannot_leave`. L'exclusion et le retrait d'un message répondent `403 permission_denied` à tous : E05 les ouvre par des droits.

**Refus.** Un non-membre reçoit `404 not_found` sur toute route d'un serveur, d'un salon ou d'une catégorie, avant tout autre contrôle (INV-2). Un lien inconnu répond `404`. Un lien expiré, révoqué ou épuisé répond `410 invite_expired`, toujours le même corps.

**Trames WebSocket.** Une seule trame nouvelle : `server.layout.updated`, qui porte l'organisation complète du serveur après tout changement de catégorie ou de salon. Les trames de E03 (`space.updated`, `member.updated`, `member.left`, `space.removed`) servent aussi les serveurs. Les trames de message de E02 servent les salons, avec leur `seq`.

**Couture `moderation_gate`.** `core` l'appelle après le commit d'une création ou d'une édition de message de salon, avant toute livraison. En E04, elle rend toujours « livrer ». E09 y branche le `classifier` (AD-49).

**Parts d'export de `core`.** `core.memberships` couvre aussi les serveurs. Nouvelle part `core.invites` : liens créés par l'utilisateur.

## Data schema and migrations

Base `core`, migrations dans `services/core/migrations/`. Aucune migration dans `media` : les buts `space_icon` et `space_background` servent déjà les serveurs.

```mermaid
erDiagram
  SPACES ||--o| SERVERS : "est un serveur"
  SPACES ||--o{ MEMBERS : "compte"
  SPACES ||--o{ CATEGORIES : "range"
  SPACES ||--o{ CONVERSATIONS : "contient"
  CONVERSATIONS ||--o| CHANNELS : "est un salon"
  CATEGORIES |o--o{ CHANNELS : "regroupe"
  SPACES ||--o{ INVITES : "émet"
  SERVERS {
    uuid space_id PK, FK
    uuid owner_id "membre"
  }
  CATEGORIES {
    uuid id PK
    uuid space_id FK
    text name
    int position
  }
  CHANNELS {
    uuid conversation_id PK, FK
    uuid category_id FK "null : hors catégorie"
    text name
    int position "dans sa catégorie"
  }
  INVITES {
    text code PK
    uuid space_id FK
    uuid creator_id "null : compte supprimé"
    timestamptz created_at
    timestamptz expires_at "null : sans limite"
    int max_uses "null : sans limite"
    int uses
    timestamptz revoked_at
  }
```

- `spaces.kind` gagne `server`. `servers.owner_id` désigne un membre ; `core` le garantit sous le verrou d'espace (AD-39), sans clé étrangère composée.
- `conversations.kind` gagne `channel`. La contrainte `(kind = 'dm') = (space_id IS NULL)` couvre déjà les salons. L'index unique partiel sur `space_id` reste limité à `kind = 'group'` : un serveur porte plusieurs salons.
- `channels.conversation_id` référence `conversations` avec `ON DELETE CASCADE`. `channels.category_id` référence `categories` avec `ON DELETE SET NULL`. `core` vérifie qu'une catégorie appartient au serveur du salon.
- `categories`, `servers` et `invites` référencent `spaces` avec `ON DELETE CASCADE`. La suppression d'un serveur emporte donc membres, salons, messages, positions de lecture, échantillons de latence, catégories et liens.
- Index : `categories (space_id, position)`, `invites (space_id)`, `invites (creator_id)`.
- `invites.uses` : `CHECK (uses >= 0)`. Aucune purge des liens inactifs en E04 (choix du 2026-12-14).
- `audit_log.action` gagne `owner.transferred`.

**Ordre des migrations.** La dernière migration de `core` est `0015_audit_log_actions`.

| Migration | Contenu |
|---|---|
| `0016_servers` | `DROP` puis `ADD` de `spaces_kind_check` : `kind IN ('group', 'server')` ; table `servers` |
| `0017_channels` | `DROP` puis `ADD` de `conversations_kind_check` : `kind IN ('dm', 'group', 'channel')` ; tables `categories` et `channels` |
| `0018_invites` | table `invites` et ses index |
| `0019_audit_log_owner` | `DROP` puis `ADD` de `audit_log_action_check`, avec `owner.transferred` |

Aucune donnée à migrer : chaque ligne existante reste valide sous les nouvelles contraintes. Retour arrière : une migration corrective en avant. `latency_samples` et `read_markers` suivent déjà la cascade depuis `messages` et `conversations` (`0008`, `0014`).

## Component and state flows

**Vie d'un membre de serveur.**

```mermaid
stateDiagram-v2
  [*] --> membre : lien accepté, ou ajout par un membre ami
  [*] --> proprietaire : POST /servers
  membre --> proprietaire : transfert, ou succession à la suppression du compte du propriétaire
  proprietaire --> membre : PUT /servers/{id}/owner vers un autre membre
  membre --> [*] : départ, ou compte supprimé
  proprietaire --> [*] : suppression du serveur, ou compte supprimé avec succession
```

Le propriétaire ne quitte pas le serveur : il transfère son rôle ou supprime le serveur. À la suppression de son compte, le rôle passe au membre au `joined_at` le plus ancien, à égalité le plus petit `user_id`. Si le propriétaire est le seul membre, la suppression de son compte supprime le serveur et libère ses images, comme le départ du dernier membre d'un groupe.

**Création et transfert.**

- `POST /servers` : une transaction. `core` verrouille `profile_copies` du créateur en `FOR UPDATE`, compte ses serveurs (`server_max_per_user`), puis insère `spaces`, `servers`, `members`, la conversation et la ligne `channels` du salon « général ». Après le commit, `space.updated` part vers le créateur.
- `PUT /servers/{id}/owner` : une transaction. `core` prend `spaces` en `FOR UPDATE`, vérifie le propriétaire, puis l'appartenance de la cible. Il écrit `servers.owner_id` et la ligne `owner.transferred` du journal d'audit (AD-14). Après le commit, `space.updated` part vers chaque membre. Un transfert vers soi-même rend `200`, sans écriture, comme en E03.

**Vie d'un lien d'invitation.**

```mermaid
stateDiagram-v2
  [*] --> actif : POST /servers/{id}/invites
  actif --> actif : acceptation, uses + 1
  actif --> epuise : uses = max_uses
  actif --> expire : expires_at dépassé
  actif --> revoque : DELETE par le propriétaire ou le créateur
  epuise --> [*]
  expire --> [*]
  revoque --> [*]
```

`core` ne stocke aucun état : il le calcule à partir de `revoked_at`, `expires_at`, `uses` et `max_uses`. Les trois états finaux répondent `410 invite_expired`.

**Entrée par un lien d'invitation.**

```mermaid
sequenceDiagram
  participant C as Client
  participant CO as core
  participant N as nats
  C->>CO: GET /invites/{code}
  CO-->>C: 200 aperçu (nom, photo, nombre de membres, is_member)
  C->>CO: POST /invites/{code}/accept
  CO->>CO: lit le space_id du lien sans verrou, inconnu : 404
  CO->>CO: spaces FOR UPDATE, puis invites FOR UPDATE
  CO->>CO: profile_copies de l'acteur FOR UPDATE
  CO->>CO: déjà membre : 200, aucune utilisation comptée, commit
  CO->>CO: lien expiré, révoqué ou épuisé : 410, rollback
  CO->>CO: plafonds server_max_members et server_max_per_user : 409, rollback
  CO->>CO: INSERT members, uses + 1, lit les membres, commit
  CO-->>C: 201 space
  CO->>N: member.updated à chaque membre, space.updated au nouveau membre
```

- L'entrée par lien et l'ajout direct passent par une seule fonction d'entrée. E05 y ajoute le refus d'un banni (INV-6).
- L'acceptation ne prend aucun verrou de paire. L'ajout direct en prend un, pour l'amitié (AD-31).
- `core` compte les serveurs de l'utilisateur qui entre sous sa ligne `profile_copies` en `FOR UPDATE`. Deux entrées concurrentes dans deux serveurs ne dépassent donc pas `server_max_per_user`.
- Un visiteur sans compte s'inscrit et se connecte d'abord. Le client garde le code, puis appelle `accept`.
- Deux entrées concurrentes sur un lien à une utilisation : le verrou de la ligne `invites` les sérialise. La seconde reçoit `410`.
- Un créateur qui quitte le serveur garde ses liens actifs. Seul le propriétaire peut alors les révoquer.

**Envoi dans un salon.** Le chemin de E03 reste. Dans une transaction, `core` prend `spaces` en `FOR SHARE` et la copie de l'acteur, puis vérifie l'appartenance et cherche la clé d'idempotence. Il incrémente le `seq` du salon par `UPDATE conversations SET seq = seq + 1 … RETURNING seq` : le verrou de cette ligne sérialise les envois d'un salon (AD-5). Il insère le message et lit les membres. Après le commit, `core` appelle `moderation_gate`, puis publie une `delivery.<user_id>` par membre, auteur compris.

```mermaid
sequenceDiagram
  participant A as Client de A
  participant CO as core
  participant MG as moderation_gate
  participant N as nats
  A->>CO: POST /conversations/{id}/messages
  CO->>CO: spaces FOR SHARE, membre sinon 404, salon encore là sinon 404
  CO->>CO: UPDATE conversations SET seq = seq + 1 RETURNING seq
  CO->>CO: INSERT messages, lit les membres, commit
  CO-->>A: 201 message (INV-3)
  CO->>MG: message commité
  MG-->>CO: livrer (E04)
  CO->>N: delivery.<user_id> par membre
```

- Un salon peut disparaître entre la lecture de l'accès et le verrou d'espace. `core` revérifie le salon sous ce verrou et répond `404`, jamais `500`.
- Un serveur de 50 membres coûte 50 publications par message. Le test de fin d'epic le mesure.

**Organisation du serveur.** Chaque changement de catégorie ou de salon prend `spaces` en `FOR UPDATE`, vérifie le propriétaire, écrit, relit l'organisation et les membres, puis commite. `server.layout.updated` part ensuite vers chaque membre. `PUT /layout` réécrit toutes les positions ; une liste qui ne contient pas exactement les catégories et salons courants répond `409 layout_outdated`. Supprimer une catégorie place ses salons à la fin de la liste hors catégorie, dans leur ordre.

**Suppression du serveur.** Une transaction : `spaces` en `FOR UPDATE`, contrôle du propriétaire, lecture des membres, `core.file.released` dans l'outbox pour la photo et le fond, puis `DELETE FROM spaces`. La cascade fait le reste. Après le commit, `space.removed` part vers chaque ancien membre. La suppression d'un serveur n'entre pas au journal d'audit : ce n'est pas une action de modération (AD-42).

**Signaux.**

| Signal | Destinataires dans un serveur | Règle |
|---|---|---|
| `presence.updated` | amis acceptés et co-membres de chaque espace, sans doublon | AD-50 |
| `typing.started` | chaque membre du serveur, sauf l'auteur | AD-50, AD-32 |
| `read_marker.updated` | les seules connexions de l'appelant | AD-50 |

`GET /spaces/{id}/members` d'un serveur rend jusqu'à 1 000 membres, sans pagination, avec leur présence lue par `rpc.gateway.presence.query`.

**Suppression d'un compte** (consommateur `identity.user.deleted`, ajouts à AD-34 et AD-39) : les verrous gardent l'ordre de E03. Le compte quitte chaque serveur par la règle de départ ; s'il est propriétaire, le membre le plus ancien lui succède. `invites.creator_id` du compte passe à `null` : ses liens restent valides.

**Tests de couture.** Tests d'intégration par `#[sqlx::test]` :

- deux acceptations concurrentes d'un lien à une utilisation : un `201`, un `410` ;
- acceptation d'un lien expiré, révoqué ou épuisé : `410 invite_expired`, même corps ;
- acceptation par un membre, lien expiré compris : `200`, `uses` inchangé ;
- acceptation par un 1 001e membre : `409 space_full` ;
- entrées concurrentes d'un utilisateur à 99 serveurs dans deux serveurs : un `201`, un `409 server_limit_reached` ;
- création d'un lien avec une durée ou un nombre d'utilisations hors liste : `422 validation_failed` ;
- révocation par un membre qui n'a pas créé le lien : `403 permission_denied` ;
- création du 101e salon ou de la 51e catégorie : `409 layout_full` ;
- `PUT /servers/{id}/owner` par un membre : `403 permission_denied` ; vers un non-membre : `404` ; une ligne `owner.transferred` au journal après un transfert ;
- suppression du compte du propriétaire seul : serveur supprimé, `core.file.released` pour la photo et le fond ;
- suppression du serveur : membres, salons, messages, catégories et liens disparus ; `space.removed` à chaque ancien membre ;
- envoi concurrent de 20 messages par 5 membres dans un salon : `seq` de 1 à 20, sans trou ni doublon (INV-4) ;
- suppression d'un salon et envoi concurrents : soit le message existait avant la suppression, soit `404` ;
- lecture d'un salon par un non-membre : `404` (INV-2) ;
- départ du propriétaire : `409 owner_cannot_leave` ; suppression de son compte : le plus ancien membre devient propriétaire ;
- `PUT /layout` incomplet : `409 layout_outdated`, aucune position changée ;
- suppression d'une catégorie : ses salons passent hors catégorie, positions sans trou ;
- exclusion et retrait d'un message dans un serveur : `403 permission_denied` ;
- présence : un co-membre de serveur non ami reçoit `presence.updated` ; un membre invisible sort `offline` ;
- position de lecture dans un salon : aucune trame vers un autre membre ;
- `moderation_gate` : appelée une fois par création et par édition de message de salon, jamais pour un MP ou un groupe.

## Invariants and decisions

### AD-46 — Un propriétaire par serveur

- **Binds:** E04, E05
- **Prevents:** un serveur sans propriétaire ; un serveur abandonné par le départ de son propriétaire ; un réglage du serveur accepté d'un simple membre.
- **Rule:** `servers.owner_id` désigne un seul membre. Le créateur devient propriétaire.
- **Rule:** seul le propriétaire change le nom, la photo et le fond, gère catégories et salons, transfère son rôle et supprime le serveur.
- **Rule:** le propriétaire révoque n'importe quel lien. Un membre révoque seulement les liens qu'il a créés.
- **Rule:** chaque membre règle son propre pseudo. Le propriétaire règle le pseudo de tout membre.
- **Rule:** le propriétaire ne quitte pas le serveur : `core` répond `409 owner_cannot_leave`.
- **Rule:** à la suppression du compte du propriétaire, `core` donne le rôle au membre au `joined_at` le plus ancien, à égalité le plus petit `user_id`. Sans autre membre, `core` supprime le serveur.
- **Rule:** en E04, personne n'exclut un membre ni ne retire un message dans un serveur : `403 permission_denied`. Remplacée en E05 par les droits `kick_members` et `manage_messages` (AD-58, AD-61 de l'[arch-epic de E05](../../epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md)).
- **Rule:** `core` inscrit `owner.transferred` au journal d'audit (AD-42).
- **Why:** choix du porteur du produit du 2026-12-14. E05 ajoute rôles et droits sans changer `servers.owner_id`.

### AD-47 — Salons et catégories

- **Binds:** E04, E05, E06, E08, E10
- **Prevents:** deux modèles de conversation ; un salon rattaché à la catégorie d'un autre serveur ; un ordre d'affichage différent entre membres.
- **Rule:** un salon est une conversation `kind = channel` avec un `space_id`, plus une ligne `channels` : nom, catégorie, position.
- **Rule:** une catégorie appartient à un serveur. Un salon est dans une catégorie de son serveur, ou hors catégorie.
- **Rule:** `core` crée le salon « général », hors catégorie, avec le serveur.
- **Rule:** supprimer une catégorie place ses salons hors catégorie. Supprimer un salon efface ses messages et ses positions de lecture.
- **Rule:** le propriétaire peut supprimer le dernier salon, « général » compris. Le serveur reste, sans salon, jusqu'à la création d'un autre.
- **Rule:** un serveur compte 100 salons et 50 catégories au plus ; au-delà, `409 layout_full`.
- **Rule:** en E04, chaque membre lit et écrit dans chaque salon de son serveur. E05 ajoute les droits par salon. Tranché par AD-60 de l'[arch-epic de E05](../../epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md) : salons privés réservés à des rôles.
- **Rule:** l'envoi revérifie le salon sous le verrou d'espace.
- **Why:** choix du porteur du produit du 2026-12-14. Le PRD définit Salon comme une Conversation d'un serveur, rangée dans une catégorie.

### AD-48 — Liens d'invitation

- **Binds:** E04, E05
- **Prevents:** un lien deviné ; un lien utilisé au-delà de sa limite ; un banni qui revient par un lien (INV-6) ; une entrée qui contourne le plafond de membres.
- **Rule:** `core` tire un code de 12 caractères alphanumériques avec `rand`, comme les jetons de `identity` (`services/identity/src/security.rs`).
- **Rule:** tout membre crée un lien. Durée au choix : 30 min, 1 h, 6 h, 12 h, 1 j, 7 j ou sans limite ; 1 j par défaut. Utilisations au choix : sans limite, 1, 5, 10, 25, 50 ou 100 ; sans limite par défaut.
- **Rule:** le propriétaire révoque tout lien. Le créateur révoque le sien.
- **Rule:** tout utilisateur connecté qui tient le code lit l'aperçu du serveur : nom, photo, nombre de membres.
- **Rule:** `core` accepte un lien sous le verrou d'espace en `FOR UPDATE`, puis sous le verrou de la ligne `invites`. L'ordre des verrous devient : `spaces`, verrou de paire (ajout direct seulement), `invites`, `profile_copies`, `conversations`.
- **Rule:** un membre qui accepte un lien reçoit `200`, sans utilisation comptée, même si le lien est expiré, révoqué ou épuisé. `core` vérifie l'appartenance avant la validité du lien.
- **Rule:** pour un non-membre, un lien expiré, révoqué ou épuisé répond `410 invite_expired`.
- **Rule:** les liens d'un créateur qui quitte le serveur restent valides. Seul le propriétaire peut alors les révoquer.
- **Rule:** l'entrée par lien et l'ajout direct passent par une seule fonction d'entrée. E05 y ajoute le refus d'un banni.
- **Rule:** à la suppression d'un compte, `core` passe `invites.creator_id` à `null`.
- **Why:** choix du porteur du produit du 2026-12-14. 12 caractères donnent environ 71 bits : aucune énumération possible.

### AD-49 — Porte de modération : couture vide

- **Binds:** E04, E05, E09, E10
- **Prevents:** un `classifier` branché ailleurs qu'entre commit et livraison ; un état de message créé sans code qui le produit.
- **Rule:** après le commit d'une création ou d'une édition de message de salon, `core` appelle `moderation_gate` avant toute livraison. Un message de webhook (E10) suit le même chemin (AD-16).
- **Rule:** un MP et un message de groupe ne passent pas par la porte (OQ-1).
- **Rule:** en E04, la porte rend toujours « livrer », sans requête NATS ni délai.
- **Rule:** E04 n'ajoute ni `pending` ni `in_review` au schéma. `contract.yaml` les décrit ; E09 les ajoute avec le code qui les produit.
- **Why:** AD-8 confie la porte vide à E04. Le mode du classifieur (OQ-2) reste ouvert : la couture ne ferme aucune de ses options.

### AD-50 — Signaux dans un serveur

- **Binds:** E04, E08
- **Prevents:** un membre qui ne voit pas la présence d'un co-membre ; un « vu » montré dans un salon ; une position de lecture perdue pour les non-lus de E08.
- **Rule:** `core` livre `presence.updated` à l'union des amis acceptés et des co-membres de chaque espace, groupe ou serveur, sans doublon. Amende AD-44.
- **Rule:** `core` livre `typing.started` d'un salon à chaque membre du serveur, sauf l'auteur.
- **Rule:** `core` garde la position de lecture d'un salon. `core` livre `read_marker.updated` aux seules connexions de l'appelant.
- **Rule:** `GET /conversations` ne liste aucun salon. `GET /servers/{id}/channels` rend le `seq` de chaque salon et la position de lecture de l'appelant.
- **Why:** choix du porteur du produit du 2026-12-14. Le PRD exclut « vu » des salons. E01-REQ-33 vaut pour un serveur.

### AD-51 — Taille d'un serveur et test de charge

- **Binds:** E04, E08
- **Prevents:** une diffusion sans borne ; un test de charge qui ne dit rien du chemin des salons.
- **Rule:** un serveur compte 1 000 membres au plus (`409 space_full`).
- **Rule:** un utilisateur appartient à 100 serveurs au plus (`409 server_limit_reached`). Un changement de présence part donc vers 99 900 co-membres au plus. Cette borne n'est pas mesurée.
- **Rule:** le test de fin d'epic joue 50 connectés en 1 serveur de 50, puis 500 connectés en 10 serveurs de 50. Chaque serveur a 5 salons. Chaque utilisateur envoie un message toutes les 2 s, dans les salons de son serveur.
- **Rule:** le test échoue au-dessus de OKR-1 Passable (1 s au p95) à 50 connectés. À 50 et à 500 connectés, il rapporte le p95, l'écart à 300 ms et le nombre de connexions (OKR-2).
- **Why:** choix du porteur du produit du 2026-12-14 : un serveur de 500 au rythme de 2 s pèse trop pour le PC local. Risque accepté : aucun test ne mesure un serveur de plus de 50 membres, ni la diffusion de présence d'un utilisateur à beaucoup de serveurs.

**Vérification contre OKR et invariants.**

- OKR-1 : le chemin d'envoi d'un salon est celui d'un groupe, plus une porte sans entrée ni sortie. À 50 connectés : 25 messages/s, soit 1 250 publications/s, dix fois le test de E03. À 500 connectés : 250 messages/s, soit 12 500 publications/s. La conception vise OKR-1 Bon ; le test échoue au-dessus de Passable à 50.
- OKR-2 : le test rapporte l'écart à 300 ms à 50 et à 500 connectés, et le nombre de connexions lu au journal de `gateway`. OKR-2 Passable tient si le p95 à 50 reste sous 300 ms ; OKR-2 Bon, si le p95 à 500 y reste. Un p95 au-dessus de 300 ms à 500 déclenche l'ADR sur la livraison par conversation (spine, Explicitly deferred decisions).
- INV-1 : chaque route de serveur vérifie membre, puis propriétaire, ou créateur pour la révocation d'un lien. INV-2 : `404` à un non-membre sur toute route de serveur, de salon ou de catégorie ; l'aperçu d'un lien ne montre aucune conversation. INV-3 : `201` après le commit seul ; la porte vient après. INV-4 : `seq` par salon sous verrou (AD-5). INV-6 : la fonction d'entrée unique reçoit le refus d'un banni en E05 (AD-48).

## Stack

Aucune crate ni aucun outil ajouté. Le code d'invitation utilise `rand` 0.10.4, déjà déclaré dans le `Cargo.toml` du workspace et utilisé par `identity` ; `core` l'ajoute par `rand.workspace = true`. k6 reste en version 2.4.0 ([veille k6](../../../../veille/k6-test-de-charge.md)).

## Spine impact and deferred

Appliqué au [spine](../../../arch-spine-messagerie/arch-spine-messagerie.md) le 2026-12-14 :

- **Contract index** : la ligne « Porte de modération : états `pending` et `in_review` » passe à « écrit (couture vide ; états réservés à E09) », chemin `tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml`. Nouvelle ligne « Serveurs, salons, catégories, liens d'invitation », état « écrit », propriétaire E04, E05 l'étend, même chemin. Les lignes « API HTTP de `core` » et « Espace, Membre, images d'espace, journal d'audit » citent aussi ce contrat.
- **Capability map** : AD-46 à AD-51 lient plusieurs epics. Le spine les cite dans sa liste d'introduction.
- **Explicitly deferred decisions** : la ligne « Livraison par conversation » garde son déclencheur, et précise que le test de E04 joue des serveurs de 50 membres (AD-51). Nouvelle ligne : « Diffusion vers un serveur de plus de 50 membres, et présence d'un utilisateur à beaucoup de serveurs ». Propriétaire : E08. Déclencheur : le test de charge de E08, ou un p95 de production au-dessus de 300 ms.
- **AD-8** : AD-49 construit la porte vide sans les états `pending` et `in_review`. Aucun conflit.

Hors du spine, appliqué le 2026-12-14 :

- **Arch-epic de E03, AD-44** : la règle « E04 décide si la présence s'étend aux co-membres d'un serveur » est tranchée par AD-50 : oui.
- **Arch-epic de E03, AD-39** : l'ordre des verrous gagne `invites`, après le verrou de paire (AD-48).
- **Contrat de E03** : le commentaire de `message_state` devient « E09 adds pending, in_review » (AD-49).

À faire :
- **Ticket de l'epic** : Sofia affine E04 avec les règles du 2026-12-14 : propriétaire unique, invitations, salons et catégories, signaux, plafonds, forme du test de charge, aucun retrait ni exclusion avant E05.

**Laissé à `bmad-build`.** Généralisation de `Scope` et de `require_admin` ; découpage des modules de `core` ; algorithme de réécriture des positions ; génération du code d'invitation ; colonnes exactes des parts d'export ; écrans Lit ; seed des comptes et des serveurs du test de charge ; noms des variables d'environnement des plafonds.

## Open questions

Aucune. Le porteur du produit a tranché les règles le 2026-12-14, dont 100 serveurs par utilisateur, 5 salons par serveur dans le test de charge et aucune purge des liens inactifs en E04. La purge se rouvre si la table `invites` dépasse 100 000 lignes.
