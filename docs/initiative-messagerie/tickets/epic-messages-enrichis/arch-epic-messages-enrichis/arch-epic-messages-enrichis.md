---
title: "Messages enrichis — Arch-epic de E06"
template: arch-epic
label: "Epic Technical Design"
version: 1.1.0
category: delivery
status: final
created: "2026-12-15"
updated: "2026-12-15"
companions:
  - contract.yaml
sources:
  - docs/initiative-messagerie/tickets/epic-messages-enrichis/epic-messages-enrichis.md
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml
  - docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md
  - docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md
  - docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/contract.yaml
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml
  - "arch-epic de E09, branche origin/docs/arch-epic-moderation-automatique (commit 456bed4), section Data schema and migrations"
  - "code : services/core, services/media, crates/common, web (commit 619b70b)"
  - "réponses du porteur du produit (session du 2026-12-15)"
  - docs/veille/messages-enrichis.md
---

# Messages enrichis — Arch-epic de E06

## Table of Contents

- [Context and inherited spine](#context-and-inherited-spine) : ticket, capacité, invariants, décisions héritées, règles du porteur du produit.
- [Codebase grounding](#codebase-grounding) : chemin d'envoi, `Access::of`, `recipients`, `/changes`, `media`, client.
- [Story seam contracts](#story-seam-contracts) : message enrichi, routes, refus, événements de bus ; détail dans `contract.yaml`.
- [Data schema and migrations](#data-schema-and-migrations) : `message_reactions`, fils, sondages, mentions, aperçus, ordre des migrations.
- [Component and state flows](#component-and-state-flows) : écriture enrichie, fil, sondage, aperçu des liens, garde de sortie, rendu Markdown, tests de couture.
- [Invariants and decisions](#invariants-and-decisions) : décisions `AD-67` à `AD-78`, vérification contre OKR et invariants.
- [Stack](#stack) : `reqwest` et les crates de la garde, d'après la veille.
- [Spine impact and deferred](#spine-impact-and-deferred) : Contract index, droit `mention_everyone`, numérotation de E09, choix laissés à `bmad-build`.
- [Open questions](#open-questions) : questions restantes et leur propriétaire.

## Context and inherited spine

Ticket : [epic Messages enrichis](../epic-messages-enrichis.md). Aucun `prd-epic`. Spine parent : [arch-spine de l'initiative](../../../arch-spine-messagerie/arch-spine-messagerie.md). Le ticket n'est pas encore affiné : aucune exigence `E06-REQ-xx` n'existe. Ce document cite la capacité, les invariants et le « Done when » du ticket.

- Capacité : messages enrichis (CAP-8) : réactions, épingles, mentions, réponses citées, fils, Markdown, aperçu des liens, sondages, dans les MP, les groupes et les salons.
- OKR : aucun porté. OKR hérité par le chemin d'envoi : latence de livraison (OKR-1), Passable ≤ 1 s, Bon ≤ 300 ms au p95. E06 ajoute au chemin d'envoi la lecture des mentions, de la réponse citée et des liens.
- Invariants : autorisation côté backend (INV-1), lecture réservée (INV-2). E06 touche aussi : ordre unique (INV-4), blocage (INV-5), suppression et retrait effectifs (INV-7).
- Décisions du spine qui lient E06 : AD-1 à AD-4, AD-6, AD-7, AD-11, AD-15, AD-17, AD-18 ; séquence par conversation (AD-5) ; porte de modération (AD-8) ; garde de sortie (AD-9) ; fichiers stockés par `media` (AD-10) ; copie des profils (AD-12). Convention « Rendu du contenu utilisateur » : Markdown par liste blanche d'éléments Lit, sans `unsafeHTML`.
- De E01 : flux JetStream par producteur (AD-19), avatar lisible par tout utilisateur connecté (AD-27), export par Object Store (AD-28).
- De E02 : resynchronisation par `/changes` (AD-29), livraison directe après le commit (AD-30), MP réservé aux amis (AD-31), signaux filtrés par `core` (AD-32), compte supprimé anonymisé (AD-34), envoi idempotent (AD-36).
- De E03 : accès par l'appartenance (AD-38), verrou d'espace (AD-39), retrait par l'état `removed` (AD-41).
- De E04 : porte vide (AD-49), taille d'un serveur (AD-51) : 1 000 membres au plus.
- De E05 : droits effectifs (AD-58), salons privés par `Access::of` et `recipients` (AD-60), muet (AD-61 : « E06 décide si un muet réagit »), alertes (AD-63).

**Règles du porteur du produit du 2026-12-15.**

| Sujet | Règle |
|---|---|
| Fils | Un fil est une conversation fille, rattachée à un message racine. Dans les MP, les groupes et les salons. |
| Mentions | `@membre`, `@rôle` et `@everyone`. |
| Réactions | Emoji Unicode seuls. |
| Sondages | 2 à 10 options, choix unique ou multiple au choix de l'auteur, clôture à une durée de 1 h à 7 j. Chacun voit les comptes, personne ne voit qui a voté. La liste des durées (1 h, 4 h, 8 h, 1 j, 3 j, 7 j) est un choix de Winston dans cet intervalle, en configuration. |
| Épingles | Groupe et salon : détenteur de `manage_messages`. MP : chacun des deux. 50 épingles par conversation. |
| Aperçu des liens | Titre, description et image OpenGraph. `media` télécharge et sert l'image. 3 liens par message au plus. |
| Muet | Un muet ne réagit pas, ne vote pas, n'épingle pas et n'ouvre pas de fil. Il lit. |
| Markdown | Gras, italique, barré, souligné, code en ligne, bloc de code sans coloration, citation, liste, lien automatique, spoiler. Ni titre, ni image, ni tableau. |

Hors périmètre : notification de mention, compteur de non-lus d'un fil, recherche (E08) ; GIF et pièces jointes (E07) ; emoji propres à un serveur ; coloration syntaxique des blocs de code.

## Codebase grounding

Le message est l'unité de resynchronisation : chaque changement d'un message avance `conversations.seq` et réécrit `messages.last_change_seq`, et `/changes` relit les messages dont `last_change_seq` dépasse le `seq` connu du client.

| Élément existant | Fichier | État au commit `619b70b` |
|---|---|---|
| Envoi, édition, suppression, retrait | `services/core/src/messages.rs` (`send`, `edit`, `delete`, `remove_message`) | `begin` prend le verrou d'espace en `FOR SHARE`, refuse un muet (`Write::Author`), relit l'accès d'un salon ; `bump_seq` puis `UPDATE … last_change_seq` |
| Corps de l'envoi | `messages.rs` (`Content`) | `{ content }` seul ; `check_content` : 2 000 valeurs scalaires, ni vide ni `U+0000` |
| Message en JSON | `services/core/src/conversations.rs` (`message_columns`, `message_json`) | même JSON pour chaque destinataire ; contenu `null` si `deleted` ou `removed` |
| Livraison | `messages.rs` (`publish`, `deliver`) ; `services/core/src/delivery.rs` | une trame identique par destinataire ; salon : `ModerationGate::gate` avant |
| Accès | `conversations.rs` (`Access::of`, `Scope`) | `Dm`, `Group`, `Channel` ; salon relu par `reads_channel(conversation_id)` |
| Destinataires | `conversations.rs` (`recipients`) | salon : `SELECT private FROM channels WHERE conversation_id = $1` |
| Rattrapage | `messages.rs` (`history`, `changes`) | `REPEATABLE READ` ; `changes_reset_after` = 500 |
| Droits | `services/core/src/permissions.rs` (`require`, `effective`) | huit droits ; `CHECK` sur chaque `text[]` de droits |
| Alertes | `services/core/src/alerts.rs` | lecture d'une alerte par `reads_channel` sur `conversation_id` du message |
| Outbox, consommateurs | `crates/common` (`outbox`, `consumer`) | `core` publie `core.>` ; `media` consomme déjà `core.file.released` |
| Fichiers | `services/media/src/routes.rs`, `migrations/0006_space_images.sql` | `files.purpose` : `avatar`, `export`, `space_icon`, `space_background` ; type réel par `infer` |
| Garde de sortie | `crates/` | absente : seul `crates/common` existe ; `reqwest` n'est pas dans le workspace |
| Client | `web/src/components/dm-view.ts`, `web/src/lib/dm.ts` | contenu affiché en texte brut (`white-space: pre-wrap`) ; aucun Markdown |

Constats :

- Un état attaché au message (réaction, épingle, vote, aperçu, fil) passe par `seq` et `last_change_seq`. `/changes` le rattrape sans code de plus.
- `message_json` rend un JSON identique pour chaque destinataire. Une réaction ou un vote de l'appelant demande un champ propre à chaque destinataire.
- `reads_channel` et `recipients` lisent `channels` par l'identifiant de la conversation. Un fil de salon n'a pas de ligne `channels` : il lit le salon de son parent.
- `alerts.rs` lit aussi le salon par l'identifiant de la conversation du message. Un message de fil suit la même correction.

## Story seam contracts

Le contrat lisible par machine est [contract.yaml](contract.yaml). Il fixe le message enrichi, les routes, les corps, les codes d'erreur, les événements du bus et les plafonds. Cette section résume ce que plusieurs stories ou epics partagent.

**Message enrichi.** Le type `message` de E02 gagne sept champs. Chaque champ suit `seq` et `last_change_seq` (AD-67).

| Champ | Contenu | Propre au destinataire |
|---|---|---|
| `reactions` | `[{ emoji, count, me }]`, dans l'ordre de la première réaction | `me` |
| `pinned_at` | date ou `null` | non |
| `reply_to` | `{ id, author_id, state, content }` ou `null` ; `content` coupé à 200 valeurs scalaires, `null` si effacé | non |
| `mentions` | `{ user_ids, role_ids, everyone }`, cibles retenues par `core` | non |
| `thread` | `{ conversation_id, name }` ou `null` | non |
| `poll` | `{ options: [{ label, count }], multiple, closes_at, closed, my_votes }` ou `null` | `my_votes` |
| `link_previews` | `[{ url, title, description, site_name, image_file_id }]` | non |

**API HTTP de `core`, ajouts** (préfixe `/api/core`). Toute route commence par `Access::of`.

| Route | Rôle | Règle |
|---|---|---|
| `POST /conversations/{id}/messages` | Corps étendu : `reply_to_id`, `poll` | AD-71, AD-74 |
| `PUT`, `DELETE /conversations/{id}/messages/{message_id}/reactions/{emoji}` | Ajoute ; retire sa réaction | AD-69 |
| `PUT`, `DELETE /conversations/{id}/messages/{message_id}/pin` | Épingle ; désépingle | AD-70 |
| `GET /conversations/{id}/pins` | Messages épinglés, épingle la plus récente d'abord | AD-70 |
| `POST /conversations/{id}/messages/{message_id}/thread` | Ouvre le fil d'un message | AD-73 |
| `GET /conversations/{id}/threads` | Fils de la conversation | AD-73 |
| `PUT /conversations/{id}/messages/{message_id}/poll/votes` | Remplace ses votes ; liste vide : retrait | AD-74 |
| `POST /conversations/{id}/messages/{message_id}/poll/close` | L'auteur clôt le sondage | AD-74 |

Un fil est une conversation. Historique, `/changes`, envoi, édition, suppression, retrait, saisie, position de lecture, réactions, épingles et signalement d'un fil passent par les routes existantes, avec l'identifiant du fil.

**API HTTP de `media`, ajout** (préfixe `/api/media`) : `GET /link-previews/{file_id}` sert l'image d'un aperçu à tout porteur d'un jeton d'accès valide (AD-76).

**Refus.** Un non-membre, ou un membre sans accès au salon, reçoit `404 not_found` (INV-2). Une écriture enrichie d'un muet reçoit `403 member_muted`. Dans un MP sans amitié acceptée, `403 dm_refused`. Une écriture sur un message `deleted` ou `removed` reçoit `409 message_deleted` ou `409 message_removed`. Codes nouveaux : `reactions_full`, `pins_full`, `poll_closed`, `poll_not_editable` (409).

**Trames WebSocket.** Aucune trame nouvelle. `message.updated` porte chaque changement d'un message enrichi. Un message de fil part en `message.created` avec l'identifiant du fil. L'ouverture d'un fil part en `message.updated` du message racine.

**Bus.** `core` publie `core.message.links_found` ; `media` le consomme et publie `media.link_previews.ready` ; `core` le consomme (AD-76).

**Droit nouveau.** `mention_everyone` ouvre `@everyone` et `@rôle` (AD-72). Il s'ajoute aux huit droits de AD-58.

**Parts d'export de `core`.** Nouvelles parts `core.reactions` et `core.poll_votes`.

## Data schema and migrations

Base `core`, migrations dans `services/core/migrations/`. La dernière migration est `0023_moderation_alerts`. Base `media`, dernière migration `0006_space_images`.

```mermaid
erDiagram
  CONVERSATIONS ||--o{ CONVERSATIONS : "parent d'un fil"
  MESSAGES ||--o| CONVERSATIONS : "racine d'un fil"
  CONVERSATIONS ||--o{ MESSAGES : "contient"
  MESSAGES ||--o{ MESSAGE_REACTIONS : "reçoit"
  MESSAGES ||--o| MESSAGES : "répond à"
  MESSAGES ||--o| POLLS : "porte"
  POLLS ||--o{ POLL_OPTIONS : "propose"
  POLL_OPTIONS ||--o{ POLL_VOTES : "reçoit"
  MESSAGE_REACTIONS {
    uuid message_id PK
    uuid user_id PK
    text emoji PK
    timestamptz created_at
  }
  POLLS {
    uuid message_id PK
    boolean multiple
    timestamptz closes_at
    timestamptz closed_at
  }
  POLL_OPTIONS {
    uuid message_id PK
    int position PK "0 à 9"
    text label
  }
  POLL_VOTES {
    uuid message_id PK
    int position PK
    uuid user_id PK
    timestamptz created_at
  }
```

**Colonnes ajoutées à `messages`.**

- `pinned_at timestamptz`, `pinned_by uuid` sans clé étrangère. Index partiel `(conversation_id, pinned_at) WHERE pinned_at IS NOT NULL`.
- `reply_to_id uuid REFERENCES messages (id) ON DELETE SET NULL`. Une réponse vise un message de la même conversation.
- `mention_user_ids uuid[] NOT NULL DEFAULT '{}'`, `mention_role_ids uuid[] NOT NULL DEFAULT '{}'`, `mention_everyone boolean NOT NULL DEFAULT false`. Index GIN sur `mention_user_ids`, pour E08.
- `link_urls text[] NOT NULL DEFAULT '{}'` : URL retenues pour l'aperçu, 3 au plus, dans l'ordre du contenu.
- `link_previews jsonb NOT NULL DEFAULT '[]'`.

**Colonnes ajoutées à `conversations`.**

- `kind` accepte `thread`.
- `parent_id uuid REFERENCES conversations (id) ON DELETE CASCADE` : un salon, un groupe ou un MP supprimé emporte ses fils et leurs messages.
- `root_message_id uuid UNIQUE REFERENCES messages (id) ON DELETE CASCADE` : un message a au plus un fil.
- `thread_name text`, nul quand la racine est effacée ; `created_by uuid` sans clé étrangère.
- `CHECK ((kind = 'thread') = (parent_id IS NOT NULL))` et `CHECK ((kind = 'thread') = (root_message_id IS NOT NULL))`.
- Un fil copie `space_id` de son parent : la cascade de l'espace et `is_member` restent justes. `conversations_space_check` devient : `kind = 'dm'` impose `space_id` nul ; `kind IN ('group', 'channel')` impose `space_id` non nul ; un fil suit son parent.
- `conversations_space_idx` reste limité à `kind = 'group'`.

**Tables nouvelles.**

- `message_reactions` : clé `(message_id, user_id, emoji)` ; `message_id` référence `messages` avec `ON DELETE CASCADE` ; `user_id` sans clé étrangère. Index `(message_id, created_at)`.
- `polls` : clé `message_id`, référence `messages` avec `ON DELETE CASCADE` ; `closes_at` fixé à la création ; `closed_at timestamptz`, posé par la clôture de l'auteur.
- `poll_options` : clé `(message_id, position)`, référence `polls` avec `ON DELETE CASCADE`.
- `poll_votes` : clé `(message_id, position, user_id)`, référence `poll_options` avec `ON DELETE CASCADE`. Index `(message_id, user_id)`.

**Droit `mention_everyone`.** Chaque `CHECK` de droits (`servers.default_permissions`, `members.permissions`, `roles.permissions`) accepte la neuvième valeur. La valeur par défaut de `default_permissions` reste `{invite_members}`.

**Base `media`.** `files.purpose` accepte `link_preview`. Un fichier d'aperçu a pour `owner_id` l'identifiant du message.

**Ordre des migrations.**

| Migration | Service | Story | Contenu |
|---|---|---|---|
| `0024_reactions_and_pins` | `core` | 1 | `message_reactions` ; `messages.pinned_at`, `pinned_by` et leur index |
| `0025_replies_and_mentions` | `core` | 2 | `messages.reply_to_id`, `mention_*`, index GIN ; `mention_everyone` dans chaque `CHECK` de droits |
| `0026_threads` | `core` | 3 | `conversations.kind` étendu, `parent_id`, `root_message_id`, `thread_name`, `created_by`, contraintes |
| `0027_polls` | `core` | 4 | `polls`, `poll_options`, `poll_votes` |
| `0028_link_previews` | `core` | 6 | `messages.link_urls`, `messages.link_previews` |
| `0007_link_previews` | `media` | 6 | `files.purpose` accepte `link_preview` |

Chaque story ajoute la migration de son schéma, dans cet ordre. Aucune donnée à migrer : chaque ligne existante reste valide par les valeurs par défaut. Retour arrière : une migration corrective en avant. E06 n'ajoute aucune action au journal d'audit. E09 numérote ses migrations après celles de E06.

## Component and state flows

**Écriture enrichie** (AD-68). Réaction, épingle, vote, clôture d'un sondage et ouverture d'un fil suivent le même chemin.

```mermaid
sequenceDiagram
  participant A as Client de A
  participant CO as core
  participant N as nats
  A->>CO: PUT …/reactions/👍
  CO->>CO: Access::of (404 hors accès)
  CO->>CO: begin(Write::Author) : verrou d'espace ou de paire, 403 member_muted
  CO->>CO: MP : amitié acceptée, sinon 403 dm_refused
  CO->>CO: message FOR UPDATE ; deleted ou removed : 409
  CO->>CO: règle propre (plafond, droit, durée)
  CO->>CO: seq + 1, last_change_seq, écriture, recipients, commit
  CO-->>A: 200 message (champs propres à A)
  CO->>N: delivery.<user_id> : message.updated, champs propres à chaque destinataire
```

- Ordre des contrôles, pour toute écriture enrichie : accès (`404`), `begin` (`403 member_muted`), amitié d'un MP (`403 dm_refused`), droit ou auteur (`403`), état du message (`409 message_deleted`, `409 message_removed`), forme du corps (`422`), règle propre (`409` de plafond ou de clôture).
- `publish` lit une fois les réacteurs et les votants du message, puis calcule `reactions[].me` et `poll.my_votes` pour chaque destinataire. `history`, `/changes` et `GET /pins` les calculent pour l'appelant.
- Une écriture enrichie ne passe pas par `moderation_gate` : elle ne crée aucun texte. Un message de fil passe par la porte quand son parent est un salon.
- Ajouter une réaction déjà posée, ou retirer une réaction absente, rend `200` sans avancer `seq`. Épingler un message épinglé et désépingler un message libre suivent la même règle.

**Effacement d'un message** (AD-68, INV-7). La suppression par l'auteur (`delete`) et le retrait (`remove_message`) partagent une étape, dans leur transaction : `core` efface les réactions, le sondage et ses votes, les mentions, les aperçus et l'épingle du message. `core` écrit `core.file.released` pour chaque image d'aperçu. Le fil du message reste, avec ses messages, et `core` vide `thread_name`. Les réponses qui citent le message montrent son état, sans contenu.

**Fil** (AD-73).

```mermaid
sequenceDiagram
  participant A as Client de A
  participant CO as core
  A->>CO: POST /conversations/{salon}/messages/{m}/thread { name }
  CO->>CO: Access::of(salon), begin(Write::Author), m FOR UPDATE
  CO->>CO: m dans un fil : 422 ; m deleted ou removed : 409 ; m a déjà un fil : 200 avec ce fil
  CO->>CO: INSERT conversations (kind thread, parent_id, root_message_id, space_id du parent)
  CO->>CO: seq du salon + 1, last_change_seq de m, recipients du salon, commit
  CO-->>A: 201 thread
  CO->>CO: delivery : message.updated de m, avec thread
  A->>CO: POST /conversations/{fil}/messages
  CO->>CO: Access::of(fil) : accès du salon parent ; seq du fil
  CO->>CO: moderation_gate (parent salon), delivery aux lecteurs du salon
```

- `Access::of` lit la ligne du fil, puis calcule la portée sur le parent : un fil de MP prend la paire du MP, un fil de salon prend `Scope::Channel` et l'accès du salon. `Access` gagne `channel_id` : l'identifiant du salon pour un salon, `parent_id` pour un fil de salon, nul pour un MP, un groupe et leurs fils. `channel_id` décide la lecture d'un salon (AD-73).
- `begin`, `reads_channel`, `recipients`, la saisie et la lecture d'une alerte lisent le salon par `channel_id`, jamais par l'identifiant d'un fil.
- Un fil a son propre `seq`, son historique, sa position de lecture et sa saisie. `GET /conversations` ne liste pas les fils : le client les trouve par `thread` du message racine et par `GET /threads`.
- Un fil n'a pas de fil : la racine d'un fil est un message d'une conversation qui n'est pas un fil.

**Mentions** (AD-72). À l'envoi et à l'édition, `core` lit dans le contenu les jetons `<@user_id>`, `<@&role_id>` et `@everyone`, hors des spans et blocs de code. `core` retient :

- `<@user_id>` : un utilisateur qui lit la conversation (participant d'un MP, membre de l'espace, lecteur du salon).
- `<@&role_id>` : un rôle du serveur, dans un salon, si l'auteur détient `mention_everyone`.
- `@everyone` : dans un groupe ou un salon, si l'auteur détient `mention_everyone`.
- Une cible non retenue reste du texte : l'envoi réussit. Plus de 20 cibles distinctes (`user_ids` et `role_ids`) : `422 validation_failed`, champ `content`.

**Sondage** (AD-74).

```mermaid
stateDiagram-v2
  [*] --> ouvert : POST message avec poll
  ouvert --> ouvert : PUT …/poll/votes
  ouvert --> clos : now() ≥ closes_at
  ouvert --> clos : POST …/poll/close (auteur), closed_at = now()
  clos --> [*]
  ouvert --> efface : suppression ou retrait du message
  clos --> efface : suppression ou retrait du message
```

- `closed` vaut `closed_at IS NOT NULL OR now() >= closes_at`, lu à l'horloge de la base. Aucun travail de fond ne clôt un sondage, et aucune trame ne part à l'échéance : le client compare `closes_at` à son horloge.
- Un vote remplace les votes de l'appelant. Choix unique : une option exactement. Liste vide : retrait. Après la clôture : `409 poll_closed`.
- Le texte du sondage est le contenu du message : la porte de modération et la recherche de E08 le lisent sans code de plus. Un message à sondage ne s'édite pas : `409 poll_not_editable`.

**Aperçu des liens** (AD-75, AD-76).

```mermaid
sequenceDiagram
  participant CO as core
  participant N as nats (JetStream)
  participant ME as media
  participant G as egress-guard
  participant W as site externe
  CO->>CO: envoi ou édition qui change link_urls : outbox core.message.links_found (message_id, urls)
  N->>ME: core.message.links_found
  ME->>G: GET url (HTML, 512 Kio, 5 s)
  G->>G: résout le nom, refuse une adresse non publique, se connecte à l'adresse validée
  G->>W: requête ; redirection revalidée, 3 au plus
  W-->>G: HTML
  G-->>ME: corps coupé
  ME->>ME: og:title, og:description, og:site_name, og:image
  ME->>G: GET og:image (2 Mio, PNG, JPEG, GIF, WebP)
  ME->>ME: fichier link_preview, outbox media.link_previews.ready
  N->>CO: media.link_previews.ready
  CO->>CO: message FOR UPDATE ; urls égales à link_urls et message ni deleted ni removed, sinon core.file.released
  CO->>CO: link_previews, seq + 1, last_change_seq, commit ; message.updated
```

- L'envoi répond `201` avant tout appel sortant : l'aperçu arrive par `message.updated`.
- Un site injoignable, refusé par la garde, trop lent, trop gros ou sans balise utile ne donne aucun aperçu pour son URL. `media` accuse l'événement. Seule une erreur de `media` (base, disque) le rejoue (ADR-0005).
- `media` traite 4 événements à la fois au plus. Sans balise `og:title`, `media` prend `<title>`.
- `media` remet en événement un résultat déjà calculé si l'événement revient : il garde les fichiers par `(message_id, url)`.
- Une édition sans changement de `link_urls` garde les aperçus et ne publie rien : un résultat encore en vol s'applique, car ses URL restent égales. Une édition qui change `link_urls` vide `link_previews`, libère les images et publie une nouvelle demande. Un résultat dont les URL diffèrent de `link_urls` est ignoré et ses images sont libérées.
- Un message de salon en `pending` (E09) reçoit ses aperçus ; la livraison de `message.updated` suit la règle de la porte.

**Garde de sortie** (AD-75). La crate `crates/egress-guard` expose un client. Chaque requête suit ces étapes :

1. L'URL a le schéma `http` ou `https`, le port 80 ou 443, et aucune information d'utilisateur. Sinon : refus.
2. La garde résout le nom. Chaque adresse rendue doit être publique (liste de [contract.yaml](contract.yaml), `egress_guard.denied_ranges`). Une seule adresse non publique : refus.
3. La garde se connecte à l'adresse validée, sans nouvelle résolution, et garde le nom pour TLS et l'en-tête `Host`.
4. Les redirections sont suivies à la main, 3 au plus. Chaque cible repasse par les étapes 1 à 3.
5. La garde lit le corps en flux et coupe au plafond. Elle refuse un type de contenu hors de la liste de l'appel.

Aucune configuration n'ouvre une adresse non publique. Les tests du chemin de succès injectent un résolveur et un serveur de test par l'API de la crate, jamais par une variable d'environnement.

**Rendu Markdown** (AD-77). Le client découpe le contenu en jetons, puis rend chaque jeton par un gabarit Lit de la liste blanche : `strong`, `em`, `s`, `u`, `code`, `pre > code`, `blockquote`, `ul`, `ol`, `li`, `a`, `span.spoiler`, `span.mention`, `br`. Tout autre texte reste du texte. Un lien n'a que `http` ou `https`, `rel="noopener noreferrer nofollow ugc"` et `target="_blank"`. Aucun lien masqué (`[texte](url)`). Un jeton de mention se rend par le pseudo lu dans la liste des membres du client, sinon « @inconnu ». L'image d'un aperçu se charge par `/api/media/link-previews/{file_id}`, jamais par l'URL du site.

**Compte supprimé** (consommateur `identity.user.deleted`, ajouts à AD-34). `core` efface les réactions et les votes du compte, retire son identifiant de `mention_user_ids`, et met `pinned_by` et `created_by` à `null`. Ces effacements n'avancent pas `seq` : les comptes changent à la lecture suivante. Le jeton `<@user_id>` reste dans le contenu des messages d'autrui ; le client le rend « @inconnu ».

**Tests de couture.** Tests d'intégration par `#[sqlx::test]` :

- membre sans accès au salon privé : `404` sur réaction, épingle, vote, fil et `GET /threads` ; aucune `delivery` du fil d'un salon privé ;
- fil d'un salon privé : un membre qui perd le rôle perd le fil (`404`) ; le fil d'un MP suit l'amitié (`403 dm_refused` après un retrait d'ami) ;
- deux réactions concurrentes du même emoji par deux membres : `count` = 2, deux `seq` distincts ;
- 21e emoji distinct : `409 reactions_full` ; emoji invalide (`a`, deux emoji, texte) : `422` ;
- muet : réaction, vote, épingle et fil refusés par `403 member_muted` ;
- `message.updated` d'une réaction : `me` vrai pour le réacteur seul ;
- 51e épingle : `409 pins_full` ; membre sans `manage_messages` qui épingle dans un salon : `403` ; MP : chacun épingle ;
- réponse à un message d'une autre conversation : `422` ; réponse à un message supprimé ensuite : `reply_to.content` nul ;
- mention d'un membre sans accès au salon privé : non retenue ; `@everyone` sans `mention_everyone` : non retenu, envoi `201` ;
- vote après `closes_at` : `409 poll_closed` ; deux options en choix unique : `422` ;
- suppression d'un message : réactions, votes, épingle, mentions et aperçus effacés ; `core.file.released` pour chaque image ;
- `/changes` après une réaction perdue : le message revient avec la réaction ;
- garde : `http://127.0.0.1/`, `http://10.0.0.1/`, `http://169.254.169.254/`, `http://[::1]/`, `http://[::ffff:127.0.0.1]/`, un nom qui résout en `127.0.0.1`, une redirection vers `http://localhost/` et un port 8080 : refus ; corps au-delà du plafond : coupé ; délai dépassé : refus ;
- aperçu arrivé après une édition qui change l'URL : ignoré, fichier libéré ;
- aperçu arrivé après une édition qui garde les URL : appliqué ;
- 49 épingles atteintes, deux épingles concurrentes : une `200`, une `409 pins_full` ;
- clôture par l'auteur : `closed` vrai, vote suivant `409 poll_closed` ; clôture par un autre membre : `403 not_author` ;
- retrait de la racine d'un fil : `thread_name` nul dans `thread` et `GET /threads` ; envoi dans le fil : `201` ;
- muet qui pose un emoji invalide : `403 member_muted`, avant le `422`.

## Invariants and decisions

Numérotation : les `AD-n` de E06 commencent à `AD-67`. L'arch-epic de E05 s'arrête à `AD-66`. L'arch-epic de E09, non fusionné, doit renuméroter les siens au-dessus de `AD-78` (voir [Spine impact and deferred](#spine-impact-and-deferred)).

### AD-67 — État enrichi porté par le message

- **Binds:** E06, E07, E08, E09
- **Prevents:** un état enrichi perdu par un client qui a manqué une trame ; une trame par genre d'enrichissement ; une réaction d'un membre lue comme celle d'un autre.
- **Rule:** réaction, épingle, réponse citée, mentions, fil, sondage et aperçus sont des champs du type `message`.
- **Rule:** chaque changement d'un de ces champs avance `seq` de la conversation et réécrit `last_change_seq` du message, dans la transaction du changement (AD-5).
- **Rule:** `core` livre chaque changement par `message.updated`. `/changes` rattrape chaque changement.
- **Rule:** `reactions[].me` et `poll.my_votes` se calculent pour chaque destinataire, à la livraison et à la lecture.
- **Why:** le mécanisme de resynchronisation de E02 (AD-29) couvre alors E06 sans trame ni route de plus.

### AD-68 — Écritures enrichies : accès, muet, état du message

- **Binds:** E06, E07
- **Prevents:** une réaction ou un vote dans une conversation illisible (INV-2) ; un muet qui écrit par une réaction (AD-61) ; un état enrichi qui survit à un message effacé (INV-7).
- **Rule:** réaction, épingle, vote, clôture d'un sondage et ouverture d'un fil passent par `Access::of`, puis par `begin` avec `Write::Author`.
- **Rule:** dans un MP, ces écritures demandent une amitié acceptée, comme l'envoi (AD-31).
- **Rule:** une écriture enrichie sur un message `deleted` ou `removed` répond `409 message_deleted` ou `409 message_removed`.
- **Rule:** la suppression et le retrait d'un message effacent, dans leur transaction, ses réactions, son sondage, ses votes, ses mentions, ses aperçus et son épingle, et libèrent les images d'aperçu par `core.file.released`.
- **Rule:** le fil d'un message effacé reste, ses messages restent, et on y écrit encore. L'effacement vide `thread_name` : le client affiche « Fil ».
- **Why:** choix du porteur du produit du 2026-12-15 : un muet ne réagit ni ne vote. Répond à AD-61.

### AD-69 — Réactions

- **Binds:** E06
- **Prevents:** une réaction en texte libre ; une pile sans borne d'emoji distincts sur un message.
- **Rule:** une réaction est un seul emoji Unicode, validé par `core`. Tout autre texte répond `422 validation_failed`.
- **Rule:** un membre pose au plus une réaction par emoji et par message. Un message porte 20 emoji distincts au plus ; au-delà, `409 reactions_full`. Un emoji déjà présent s'ajoute toujours.
- **Rule:** `reactions` se trie par la date de la première réaction de chaque emoji.
- **Why:** choix du porteur du produit du 2026-12-15 : emoji Unicode seuls.

### AD-70 — Épingles

- **Binds:** E06
- **Prevents:** un membre ordinaire qui épingle dans un serveur ; une liste d'épingles sans borne.
- **Rule:** dans un groupe ou un salon, le détenteur de `manage_messages` épingle et désépingle. Dans un MP, chacun des deux participants épingle et désépingle.
- **Rule:** une conversation porte 50 épingles au plus ; au-delà, `409 pins_full`. `core` compte les épingles après `bump_seq`, qui verrouille la ligne de la conversation : deux épingles concurrentes ne dépassent pas le plafond.
- **Rule:** une épingle n'entre pas au journal d'audit : ce n'est pas une sanction.
- **Why:** choix du porteur du produit du 2026-12-15.

### AD-71 — Réponses citées

- **Binds:** E06, E08
- **Prevents:** une citation d'un message illisible ; une citation qui garde le texte d'un message effacé (INV-7).
- **Rule:** `reply_to_id` vise un message de la même conversation. Un autre message répond `422 validation_failed` ; un message `deleted` ou `removed`, `409`.
- **Rule:** `core` calcule `reply_to` à la lecture, par jointure : le contenu cité suit l'état courant du message cité, coupé à 200 valeurs scalaires.
- **Rule:** une édition ne change pas `reply_to_id`.

### AD-72 — Mentions et droit `mention_everyone`

- **Binds:** E05, E06, E08
- **Prevents:** une mention qui révèle un message à un membre sans accès (INV-2) ; un `@everyone` lancé par tout membre ; deux lectures des mentions entre E06 et E08.
- **Rule:** la syntaxe d'une mention est `<@user_id>`, `<@&role_id>` ou `@everyone`. Un jeton dans un span ou un bloc de code n'est pas une mention.
- **Rule:** `core` retient un utilisateur qui lit la conversation ; un rôle du serveur ; `@everyone` dans un groupe ou un salon. Un rôle et `@everyone` demandent le droit `mention_everyone`.
- **Rule:** `core` écrit les cibles retenues dans `mention_user_ids`, `mention_role_ids` et `mention_everyone`, à l'envoi et à l'édition. Une cible non retenue reste du texte, sans erreur.
- **Rule:** un message retient 20 cibles distinctes au plus ; au-delà, `422 validation_failed`.
- **Rule:** `mention_everyone` est le neuvième droit (AD-58). La valeur par défaut de `default_permissions` ne le contient pas ; le propriétaire peut l'y ajouter. Il s'accorde à un rôle, et en propre dans un serveur et dans un groupe.
- **Rule:** E08 lit les mentions dans ces colonnes, et calcule les destinataires d'un rôle et de `@everyone` au moment de la notification, par `recipients`.
- **Why:** choix du porteur du produit du 2026-12-15 : `@membre`, `@rôle`, `@everyone`. Le droit vient de Discord : `@everyone` sans borne notifie 1 000 membres (AD-51).

### AD-73 — Fils : conversations filles

- **Binds:** E05, E06, E07, E08, E09, E10
- **Prevents:** un fil lu sans accès à son parent (INV-2) ; un `seq` partagé entre un fil et son parent ; deux règles d'accès à un salon.
- **Rule:** un fil est une conversation `kind = 'thread'`, avec `parent_id` et `root_message_id`. Un message a au plus un fil. Un fil n'a pas de fil.
- **Rule:** l'accès à un fil est l'accès à son parent. `Access::of` calcule la portée du parent. `Access.channel_id` vaut l'identifiant du salon pour un salon, `parent_id` pour un fil de salon, nul ailleurs.
- **Rule:** `reads_channel`, `recipients`, `begin`, la saisie et la lecture d'une alerte lisent le salon par `channel_id`.
- **Rule:** un fil a son propre `seq`, son historique, sa position de lecture et sa saisie.
- **Rule:** tout membre qui écrit dans le parent ouvre un fil, avec un nom de 1 à 100 valeurs scalaires. Une seconde ouverture rend le fil existant (`200`).
- **Rule:** un message de fil de salon passe par `moderation_gate`. Le nom d'un fil n'y passe pas : il ne crée aucun message, et le retrait de la racine le vide (AD-68).
- **Rule:** la suppression du parent emporte ses fils et leurs messages, par cascade.
- **Why:** choix du porteur du produit du 2026-12-15. La conversation fille réutilise historique, `/changes`, « vu » et saisie de E02, et donne à E08 un compteur de non-lus par fil.

### AD-74 — Sondages

- **Binds:** E06, E08, E09
- **Prevents:** un vote après la clôture ; un travail de fond qui clôt les sondages ; un votant nommé à un autre membre.
- **Rule:** un sondage est un message avec `poll`. Le contenu du message est la question.
- **Rule:** un sondage a 2 à 10 options de 1 à 100 valeurs scalaires, `multiple` vrai ou faux, et une durée de la liste `poll.duration_hours` de [contract.yaml](contract.yaml) : 1 h, 4 h, 8 h, 1 j, 3 j ou 7 j, livrée en configuration. Toute autre valeur répond `422 validation_failed`.
- **Rule:** dans un salon, le texte que juge `moderation_gate` pour un sondage est la question suivie des libellés des options.
- **Rule:** un sondage est clos quand `closed_at` est posé ou quand `now()` dépasse `closes_at`, à l'horloge de la base, à chaque vote. Aucun travail de fond ne clôt un sondage.
- **Rule:** un vote remplace les votes de l'appelant. En choix unique, un vote porte une option exactement.
- **Rule:** l'auteur clôt son sondage avant l'échéance : `core` pose `closed_at`. Un autre membre reçoit `403 not_author`.
- **Rule:** `poll` porte le compte de chaque option et les votes de l'appelant, jamais l'identité d'un votant.
- **Rule:** un message à sondage ne s'édite pas : `409 poll_not_editable`.
- **Why:** choix du porteur du produit du 2026-12-15.

### AD-75 — Crate `egress-guard` et ses plafonds

- **Binds:** E06, E07, E08
- **Prevents:** une SSRF vers `postgres`, `nats`, un service interne ou une adresse de métadonnées (AD-9) ; une réponse qui bloque `media` ; deux gardes.
- **Rule:** `crates/egress-guard` est le seul client HTTP vers une URL fournie par un utilisateur. Elle applique AD-9 : résolution, refus d'une adresse non publique, connexion à l'adresse validée, revalidation de chaque redirection.
- **Rule:** la garde accepte `http` et `https` sur les ports 80 et 443, sans information d'utilisateur dans l'URL.
- **Rule:** plafonds par défaut, en variables d'environnement : connexion 2 s, requête complète 5 s, 3 redirections, 512 Kio de HTML, 2 Mio d'image.
- **Rule:** aucune configuration n'ouvre une adresse non publique. Les tests injectent résolveur et serveur par l'API de la crate.
- **Rule:** la garde n'envoie ni cookie ni en-tête d'autorisation, et un `User-Agent` fixe sans nom d'utilisateur.
- **Why:** AD-9 confie les plafonds à cet arch-epic. 5 s et 512 Kio couvrent l'en-tête d'une page courante et bornent un worker de `media`.

### AD-76 — Aperçu des liens par `media`

- **Binds:** E06, E07
- **Prevents:** un appel sortant sur le chemin d'envoi (OKR-1) ; un aperçu attaché à une version périmée du message ; une image externe chargée par le client, qui révèle son adresse au site.
- **Rule:** `core` écrit dans `link_urls` les 3 premières URL `http` ou `https` du contenu, hors code. Quand `link_urls` change à l'envoi ou à l'édition, `core` publie `core.message.links_found` dans la même transaction.
- **Rule:** seul `media` lit une page externe, par `egress-guard` (AD-9). `media` publie `media.link_previews.ready`.
- **Rule:** `core` attache les aperçus si les URL de l'événement sont égales à `link_urls` et si le message n'est ni `deleted` ni `removed`. Sinon, `core` libère les images par `core.file.released`.
- **Rule:** un échec d'un site ne rejoue pas l'événement. Seule une erreur interne de `media` le rejoue (ADR-0005).
- **Rule:** `media` stocke l'image d'un aperçu comme fichier `link_preview`. `GET /api/media/link-previews/{file_id}` la sert à tout porteur d'un jeton d'accès valide, sans URL signée, comme un avatar (AD-27).
- **Rule:** titre 200, description 500, nom de site 100 valeurs scalaires au plus, coupés par `media`.
- **Why:** choix du porteur du produit du 2026-12-15 : titre, description, image. Risque accepté : tout utilisateur connecté qui obtient un `image_file_id` lit l'image. L'image vient d'une page publique, et l'identifiant n'est livré qu'aux lecteurs du message ; il ne révèle ni la conversation ni le texte. Un contrôle par URL signée de `core` (AD-10) reste possible si une image d'aperçu devient sensible.

### AD-77 — Rendu Markdown par liste blanche

- **Binds:** E06, E07, E08, E10
- **Prevents:** un script injecté par un message ; un lien `javascript:` ; un lien masqué qui trompe sur sa cible.
- **Rule:** le serveur stocke le texte brut. Le client seul interprète le Markdown.
- **Rule:** le client rend chaque jeton par un gabarit Lit de la liste blanche de [Component and state flows](#component-and-state-flows). `unsafeHTML` et `innerHTML` sont interdits sur un contenu utilisateur.
- **Rule:** un lien n'a que `http` ou `https`. Le Markdown de E06 n'a ni lien masqué, ni image, ni HTML brut.
- **Rule:** le même module de rendu sert les MP, les groupes, les salons, les fils, les citations, et plus tard les messages de webhook (E10).
- **Why:** applique la convention « Rendu du contenu utilisateur » du spine. Choix du porteur du produit du 2026-12-15 pour la syntaxe.

### AD-78 — Coût de E06 sur le chemin d'envoi

- **Binds:** E06, E08
- **Prevents:** un enrichissement qui pousse OKR-1 au-delà de Bon.
- **Rule:** un message sans mention, sans réponse, sans lien et sans sondage n'ajoute aucune requête à l'envoi.
- **Rule:** une mention ajoute une requête de validation des cibles ; une réponse, une lecture par clé ; des liens, une ligne d'outbox. Aucun appel sortant sur le chemin d'envoi.
- **Rule:** la dernière story backend rejoue le test k6 de E04 à 50 connectés, avec un message sur cinq qui porte une mention, une réponse et un lien `https://example.invalid/`. Le test échoue au-dessus de OKR-1 Passable (1 s au p95) et rapporte l'écart à 300 ms.

**Vérification contre OKR et invariants.**

- OKR-1 : l'envoi d'un message simple ne change pas ; un message enrichi ajoute au plus trois lectures indexées et une ligne d'outbox ; l'aperçu suit l'envoi par le bus. Le test de E04 rejoué garde Passable (AD-78).
- INV-1 : chaque écriture enrichie passe par `Access::of` et `begin`, et l'épingle d'un espace par `permissions::require` (AD-68, AD-70). INV-2 : fil par l'accès du parent (AD-73) ; mention retenue pour un lecteur seul (AD-72) ; aperçu servi sans révéler la conversation (AD-76). INV-4 : chaque changement avance `seq` sous le verrou de la conversation (AD-67). INV-5 : écritures d'un MP liées à l'amitié (AD-68). INV-7 : effacement de l'état enrichi dans la transaction de la suppression ou du retrait (AD-68) ; citation à la lecture (AD-71).
- AD-9 : garde unique, plafonds fixés (AD-75). AD-8 : messages de fil de salon par la porte (AD-73).

## Stack

Versions lues par veille le 2026-12-15 ([veille messages enrichis](../../../../veille/messages-enrichis.md)). Chaque ajout entre au workspace dans la story qui l'utilise.

| Name | Version | Usage | Story |
|---|---|---|---|
| `reqwest` (feature `rustls`) | 0.13.5 | client de `egress-guard` : `dns_resolver` qui filtre les adresses, `redirect::Policy::none()`, `connect_timeout`, `timeout`, corps lu par `chunk()` | 5 |
| `scraper` | 0.29.0 | balises OpenGraph dans `media` ; `Html` n'est pas `Send` : appel dans `spawn_blocking` | 6 |
| `emojis` | 0.9.1 (Unicode 18.0) | validation d'une réaction : `emojis::get(s).is_some()` | 1 |
| `marked` (npm) | 18.4.2 | client : lexer seul, deux extensions inline (`\|\|` spoiler, `__` souligné) ; jamais son rendu HTML | 8 |

Classement des adresses : `std::net` seul. `IpAddr::is_global` reste instable : la garde applique la liste explicite de [contract.yaml](contract.yaml) (`egress_guard.denied_ranges`), après `to_canonical()` pour une adresse IPv4 mappée. Une URL à adresse IP littérale ne passe pas par le résolveur : la garde la valide elle-même avant la connexion. La lecture d'un HTML tronqué par `scraper` n'est pas confirmée par la veille : la story 6 la teste.

## Spine impact and deferred

À appliquer au [spine](../../../arch-spine-messagerie/arch-spine-messagerie.md) :

- **Contract index** : nouvelle ligne « Message enrichi, fils, sondages, aperçu des liens, garde de sortie », état « écrit », propriétaire E06, chemin `tickets/epic-messages-enrichis/arch-epic-messages-enrichis/contract.yaml`. La ligne « API HTTP de `core` » cite aussi ce contrat. La ligne « Événements de Message » gagne le contrat de E06.
- **Capability map** : AD-67, AD-72, AD-73, AD-75 et AD-77 lient plusieurs epics. Le spine les cite dans sa liste d'introduction.
- **Explicitly deferred decisions** : la ligne « plafonds de la garde de sortie (E06) » est tranchée par AD-75.
- **Glossaire** : fil : `thread` ; réaction : `reaction` ; sondage : `poll` ; aperçu de lien : `link_preview`.

Hors du spine :

- **Contrat de E05** : `permissions` gagne `mention_everyone` (AD-72). AD-58 prévoit cet ajout. AD-61 : « E06 décide si un muet réagit » est tranché par AD-68.
- **`alerts.rs` de E05** : la lecture d'une alerte lit le salon par `channel_id` de la conversation du message : le parent pour un fil (AD-73).
- **Contrat de E02** : `conversation_kind` gagne `thread` ; `message` gagne les champs de AD-67.
- **Arch-epic de E09 (branche non fusionnée)** : ses `AD-n` passent au-dessus de `AD-78`. Ses migrations prennent les numéros qui suivent ceux de E06. Sa porte juge, pour un sondage, la question suivie des libellés (AD-74).
- **Ticket de E07** : la crate `egress-guard` existe après la story 5 de E06 ; si OQ-7 retient une API de GIF, E07 l'ajoute à son `after`.
- **Ticket de E08** : les mentions vivent dans `mention_*` (AD-72) ; le non-lu d'un fil suit sa position de lecture (AD-73).

**Laissé à `bmad-build`.** Découpage des modules de `core` (`reactions`, `pins`, `threads`, `polls`, `mentions`, `previews`) ; requête qui lit réacteurs et votants ; forme interne de `Access` ; extraction des URL et des jetons de mention hors du code ; noms exacts des variables d'environnement ; colonnes des parts d'export ; écrans Lit et emplacement des contrôles.

## Open questions

- `ux-epic` de E06 (Sally, `bmad-agent-ux-designer`) absent. Sans lui, les stories frontend laissent les écrans au développeur. Porteur du produit, avant la première story frontend.
- Lien masqué `[texte](url)` : écarté (AD-77). Porteur du produit, s'il le demande.
- Mention de rôle dans un groupe : sans objet, un groupe n'a pas de rôle (AD-58).
- Nom d'un fil hors de `moderation_gate` (AD-73) : risque accepté en E06. Rouvert à l'inception de E09. Porteur du produit.
- Cache des aperçus par URL entre messages : aucun en E06 ; chaque message refait ses appels. Rouvert si `media` sature. Winston.
