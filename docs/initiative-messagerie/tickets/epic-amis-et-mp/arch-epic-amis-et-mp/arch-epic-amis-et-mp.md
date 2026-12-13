---
title: "Amis et MP — Arch-epic de E02"
template: arch-epic
label: "Epic Technical Design"
version: 1.1.0
category: delivery
status: final
created: "2026-12-09"
updated: "2026-12-09"
companions:
  - contract.yaml
sources:
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/epic-amis-et-mp.md
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml
  - docs/adr/ADR-0002-bus-nats-et-outbox.md
  - docs/veille/k6-test-de-charge.md
  - "code : crates/common, services/gateway, services/identity, web/Caddyfile, postgres/init (commit 494705f)"
  - "réponses du porteur du produit (session du 2026-12-09)"
---

# Amis et MP — Arch-epic de E02

## Table of Contents

- [Context and inherited spine](#context-and-inherited-spine) : ticket, exigences, OKR, décisions héritées, règles produit du 2026-12-09.
- [Codebase grounding](#codebase-grounding) : modules de E01 que `core` réutilise ; extensions de `gateway`, `identity`, `web`, `postgres`.
- [Story seam contracts](#story-seam-contracts) : API de `core`, refus sans fuite, trames WebSocket, sujets NATS ; détail dans `contract.yaml`.
- [Data schema and migrations](#data-schema-and-migrations) : base `core`, index, ordre des migrations.
- [Component and state flows](#component-and-state-flows) : amitié, envoi, trou de `seq`, saisie, présence, « vu », suppression du compte, tests de couture.
- [Invariants and decisions](#invariants-and-decisions) : décisions `AD-29` à `AD-36`, vérification contre OKR et invariants.
- [Stack](#stack) : aucune crate ajoutée ; k6 2.4.0.
- [Spine impact and deferred](#spine-impact-and-deferred) : Contract index, décisions reportées, PRD, ticket, choix laissés à `bmad-build`.
- [Open questions](#open-questions) : aucune.

## Context and inherited spine

Ticket : [epic Amis et MP](../epic-amis-et-mp.md). Aucun `prd-epic`. Spine parent : [arch-spine de l'initiative](../../../arch-spine-messagerie/arch-spine-messagerie.md).

- Capacités : signaux de présence, « vu », « en train d'écrire » (CAP-2) ; amis et blocage (CAP-3) ; messagerie de base (CAP-4).
- Exigence héritée : livraison de la présence aux amis (E01-REQ-33), vérifiée ici pour les amis. Données d'un compte supprimé (E01-REQ-42), selon OQ-8.
- OKR : latence de livraison (OKR-1), Passable ≤ 1 s et Bon ≤ 300 ms au p95 ; tenue en charge (OKR-2), Passable 50 connectés. Le test de fin d'epic échoue si le p95 dépasse 1 s à 50 connectés (OKR-1 Passable). Il rapporte aussi l'écart à OKR-1 Bon et le nombre de connectés (OKR-2).
- Invariants : autorisation côté backend (INV-1), lecture réservée (INV-2), message confirmé, message persisté (INV-3), ordre unique (INV-4), blocage (INV-5), suppression effective (INV-7).
- Décisions du spine qui lient E02 : AD-1 à AD-4, AD-6, AD-7, AD-11, AD-15, AD-17, AD-18 ; séquence par conversation (AD-5) ; copie des profils (AD-12) ; auteur d'un message (AD-16). De l'[arch-epic de E01](../../epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md) : flux par producteur (AD-19), jeton EdDSA (AD-20), présence effective par `gateway` (AD-26), avatar lisible par tout connecté (AD-27), export par Object Store (AD-28).
- Contrats que le spine confie à E02 ([Contract index](../../../arch-spine-messagerie/arch-spine-messagerie.md#contract-index)) : événements WebSocket vers le client ; Message, `seq` et resynchronisation ; API HTTP de `core` ; signal de saisie.
- Inconnues du spine que cet arch-epic tranche : forme de la resynchronisation (AD-29), route de la sonde OKR-1 et métriques (AD-35).

Règles produit tranchées par le porteur du produit le 2026-12-09 :

- Un MP s'ouvre et reçoit des messages seulement entre deux amis. Après un retrait d'ami ou un blocage, le MP reste lisible par ses deux participants.
- Le blocage coupe le contact dans les deux sens. Il met fin à l'amitié. Vu par l'utilisateur bloqué, un blocage ressemble à un retrait d'ami ou à une demande sans réponse.
- Un ami peut retirer un autre ami.
- Un message fait 2 000 caractères au plus.
- Le test de charge utilise k6.

## Codebase grounding

E01 a livré le socle. E02 crée le service `core` et étend `gateway`, `identity`, `web` et `postgres`.

| Élément existant | Fichier | Usage par E02 |
|---|---|---|
| Outbox et relais `LISTEN/NOTIFY` | `crates/common/src/outbox.rs` (`write`, `ensure_stream`, `run_relay`) | `core` écrit ses événements ; flux `CORE` sur `core.>` |
| Consommateur durable sans perte | `crates/common/src/consumer.rs` (`EventHandler`, `run`, `replay_pending`) | consommateur `core` sur `IDENTITY` |
| Vérification du jeton, extracteur | `crates/common/src/auth.rs` (`TokenVerifier`, `AuthUser`) | chaque route de `core` |
| Erreurs `problem+json` | `crates/common/src/error.rs` (`ProblemCode`, `Problem`) | E02 ajoute ses codes à `ProblemCode` |
| Extracteur JSON `422` | `crates/common/src/json.rs` (`ApiJson`) | corps des routes de `core` |
| Parts d'export CSV | `crates/common/src/export.rs` (`put_part`, `csv`) | parts `core.*` |
| Tables communes | `services/identity/migrations/0001_common_tables.sql`, `0007_pending_effects.sql` | copiées dans `services/core/migrations/` |
| Registre de connexions | `services/gateway/src/presence.rs` (`Registry`, `Outbound::Frame`) | livraison d'une trame aux connexions prêtes d'un utilisateur |
| WebSocket `/ws` | `services/gateway/src/ws.rs` (`serve`, `ClientFrame`) | nouvelle trame client `typing` |
| Publication de présence | `services/gateway/src/lib.rs` (`run_publisher`, `gateway.presence.changed`) | `core` s'y abonne |
| Parts d'export attendues | `services/identity/src/config.rs` (`EXPORT_PARTS`) | ajout des parts `core.*` |
| Routes de Caddy | `web/Caddyfile` (`handle_path /api/identity/*`) | ajout de `/api/core/*` |
| Une base par service | `postgres/init/10-media.sql` | ajout de `20-core.sql` |

Constats :

- `gateway` ne s'abonne encore à aucune `delivery.<user_id>`. E02 ajoute cet abonnement.
- `gateway` publie déjà l'état vu par les autres. Un ami invisible sort donc `offline` sans travail de plus.
- Le client Lit n'existe pas encore : `web/public/index.html` seul. Les stories frontend de E01 (1.2, 1.4, 1.6, 1.8, 1.11) le créent avant les stories frontend de E02.

## Story seam contracts

Le contrat lisible par machine est [contract.yaml](contract.yaml). Il fixe routes, corps, codes d'erreur, sujets, trames et bornes. Cette section résume ce que plusieurs stories ou epics partagent.

**API HTTP de `core`** (préfixe `/api/core`, jeton d'accès sur chaque route sauf `/health`) :

| Route | Rôle | Règle |
|---|---|---|
| `GET /friends` | Amis, avec pseudo, avatar et présence | CAP-3, E01-REQ-33 |
| `DELETE /friends/{user_id}` | Retrait d'un ami | règle produit du 2026-12-09 |
| `GET /friend-requests` | Demandes reçues et envoyées | CAP-3 |
| `POST /friend-requests` | Demande par pseudo ; une demande croisée vaut acceptation | INV-5 |
| `POST /friend-requests/{id}/accept`, `POST /friend-requests/{id}/refuse` | Réponse du destinataire | CAP-3 |
| `DELETE /friend-requests/{id}` | Annulation par l'auteur | CAP-3 |
| `GET /blocks`, `PUT /blocks/{user_id}`, `DELETE /blocks/{user_id}` | Blocage, levée | INV-5 |
| `POST /dms` | Ouvre ou retrouve le MP avec un ami | règle produit |
| `GET /conversations` | Conversations, `seq` courant, dernier message, positions de lecture | INV-2 |
| `GET /conversations/{id}/messages?before_seq=&limit=` | Historique, du plus récent au plus ancien | INV-2, INV-4, INV-7 |
| `GET /conversations/{id}/changes?after_seq=` | Resynchronisation (AD-29) | AD-5 |
| `POST /conversations/{id}/messages` | Envoi, en-tête `Idempotency-Key` | INV-3, INV-5 |
| `PATCH /conversations/{id}/messages/{message_id}` | Édition par l'auteur | INV-1 |
| `DELETE /conversations/{id}/messages/{message_id}` | Suppression par l'auteur | INV-7 |
| `PUT /conversations/{id}/read-marker` | Position de lecture, « vu ». Ressource unique par utilisateur et conversation : le singulier est voulu, comme `/me` | CAP-2 |
| `GET /clock`, `POST /latency-samples` | Sonde OKR-1 (AD-35) | OKR-1 |

**Blocage invisible pour le bloqué (AD-31).** A bloque B. Pour B, le blocage produit les mêmes réponses et les mêmes trames qu'un retrait d'ami, ou qu'une demande sans réponse :

- l'amitié passe en `removed`, et B reçoit `friendship.updated` `removed`, comme après un retrait ;
- une demande de B vers A reste `requested` pour B ; A ne la voit pas et ne peut pas l'accepter ;
- une nouvelle demande de B vers A répond `201` et reste `requested` pour B ;
- un MP de B vers A répond `403 dm_refused`, comme après un retrait.

Seul A, l'auteur du blocage, reçoit `403 friend_request_refused` quand il demande B en ami.

**Trames WebSocket ajoutées** (serveur vers client) : `message.created`, `message.updated` (édition et suppression), `read_marker.updated`, `typing.started`, `presence.updated`, `friendship.updated`, `block.updated`. Chaque trame d'une conversation porte le `seq` de la conversation après le changement, sauf `read_marker.updated` et `typing.started`. Client vers serveur : `typing`, en plus d'`activity`.

**Sujets NATS core ajoutés** (hors flux, [ADR-0006](../../../../adr/ADR-0006-sujets-nats-core-hors-des-flux.md)) : `gateway.typing.started` ; `rpc.gateway.presence.query`, auquel `gateway` répond ; `delivery.<user_id>`, publié par `core`.

**JetStream.** Flux `CORE` sur `core.>`. Seul événement en E02 : `core.export.part_ready`. Aucun événement de Message sur JetStream en E02 : aucun service hors de `core` ne le consomme. Le premier consommateur externe l'ajoute (AD-30). Consommateur durable `core` sur `IDENTITY` : `identity.profile.updated`, `identity.user.deleted`, `identity.export.requested`. `identity` ajoute `core.export.part_ready` à son consommateur.

**Parts d'export de `core`** : `core.friendships`, `core.blocks`, `core.messages` (messages écrits par l'utilisateur).

## Data schema and migrations

Base `core`, migrations dans `services/core/migrations/`. Entre deux services, un identifiant seulement.

```mermaid
erDiagram
  CONVERSATIONS ||--o| DM_PAIRS : "est un MP"
  CONVERSATIONS ||--o{ MESSAGES : "contient"
  CONVERSATIONS ||--o{ READ_MARKERS : "suivie par"
  MESSAGES ||--o{ LATENCY_SAMPLES : "mesuré par"
  CONVERSATIONS {
    uuid id PK
    text kind "dm ; E03 group ; E04 channel"
    bigint seq "compteur AD-5"
    timestamptz created_at
  }
  DM_PAIRS {
    uuid conversation_id PK, FK
    uuid user_low "null après suppression du compte"
    uuid user_high "null après suppression du compte"
  }
  MESSAGES {
    uuid id PK
    uuid conversation_id FK
    bigint seq "seq de création, ordre INV-4"
    bigint last_change_seq "seq du dernier changement"
    uuid author_id "null : compte supprimé ; E10 ajoute webhook_id"
    text state "sent, edited, deleted ; E04 et E05 ajoutent les autres"
    text content "null si deleted"
    uuid idempotency_key
    timestamptz created_at "réception par core, sonde OKR-1"
    timestamptz edited_at
    timestamptz deleted_at
  }
  READ_MARKERS {
    uuid conversation_id PK, FK
    uuid user_id PK
    bigint last_read_seq
    timestamptz updated_at
  }
  FRIENDSHIPS {
    uuid id PK
    uuid user_low
    uuid user_high
    uuid requester_id
    text status "requested, accepted, refused, cancelled, removed"
    timestamptz created_at
    timestamptz updated_at
  }
  BLOCKS {
    uuid blocker_id PK
    uuid blocked_id PK
    timestamptz created_at
  }
  PROFILE_COPIES {
    uuid user_id PK
    text username "null après suppression"
    uuid avatar_file_id
    timestamptz source_occurred_at
    timestamptz deleted_at
  }
  LATENCY_SAMPLES {
    uuid message_id FK
    uuid recipient_id
    int latency_ms
    timestamptz recorded_at
  }
```

- Une paire d'utilisateurs se range toujours en `(user_low, user_high)`, avec `user_low < user_high`.
- `friendships` : une ligne par paire, unique sur `(user_low, user_high)`. Une nouvelle demande réécrit la ligne d'une amitié `refused`, `cancelled` ou `removed`.
- `dm_pairs` : unique sur `(user_low, user_high)`. Un seul MP par paire. Le MP reste lisible après un retrait d'ami ou un blocage. `core` refuse alors envoi, édition et saisie. L'auteur peut toujours supprimer ses messages (INV-7).
- `messages` : unique sur `(conversation_id, seq)` ; index sur `(conversation_id, last_change_seq)` pour la resynchronisation ; index unique sur `(conversation_id, author_id, idempotency_key)` ; index sur `author_id` pour l'anonymisation.
- `profile_copies` : `core` applique un `identity.profile.updated` seulement si son `occurred_at` dépasse `source_occurred_at`, et jamais après `deleted_at`. Une redélivrance hors ordre ne revient donc pas en arrière.
- `friendships.id` : une nouvelle demande pose un nouvel `id`. Un `accept` périmé vise donc un `id` inconnu et reçoit `404`.
- `latency_samples` : `recipient_id` vaut l'utilisateur qui envoie l'échantillon. Purge après 30 jours.
- Purges : un travailleur de `core` tourne chaque heure. Il purge `latency_samples` après 30 jours et `outbox_events` publiés et `processed_events` après 7 jours, comme `identity`.
- Tables communes : `outbox_events`, `processed_events`, `pending_effects`, copiées de `identity`.

**Ordre des migrations.** Tables communes, puis `profile_copies`, `friendships`, `blocks`, `conversations`, `dm_pairs`, `messages`, `read_markers`, `latency_samples`. Aucune donnée à migrer. Retour arrière : une migration corrective en avant.

**Extensions prévues.** E03 et E04 ajoutent un `kind` et leurs tables d'accès, sans toucher `messages`. E04 et E05 ajoutent des valeurs à `state`. E10 ajoute `webhook_id` et une contrainte : `author_id` ou `webhook_id`, au plus un.

## Component and state flows

**Amitié.**

```mermaid
stateDiagram-v2
  [*] --> requested : POST /friend-requests
  requested --> accepted : destinataire accepte, ou demande croisée
  requested --> refused : destinataire refuse
  requested --> cancelled : auteur annule, ou blocage par l'auteur
  accepted --> removed : DELETE /friends/{user_id}, ou blocage
  refused --> requested : nouvelle demande
  cancelled --> requested : nouvelle demande
  removed --> requested : nouvelle demande
```

Chaque transition s'écrit par `UPDATE … WHERE status = <état attendu>`, sous le verrou de la paire (AD-31). Chaque changement livre `friendship.updated` aux deux utilisateurs, sauf la trame qui révélerait un blocage. Quand A bloque B, une demande de A vers B passe en `cancelled` : B voit A annuler, ce que A peut faire sans blocage. Une demande de B vers A ne change pas pour B ; A ne la voit plus.

**Envoi d'un message.**

```mermaid
sequenceDiagram
  participant A as Client de A
  participant CO as core
  participant N as nats
  participant G as gateway
  participant B as Client de B
  A->>CO: POST /conversations/{id}/messages, Idempotency-Key
  CO->>CO: transaction : verrou de la paire, profile_copies FOR SHARE
  CO->>CO: clé d'idempotence déjà vue ? alors 201 avec le message existant
  CO->>CO: vérifie participant, amitié acceptée, compte non supprimé
  alt refusé
    CO-->>A: 403 dm_refused (rollback)
  else accepté
    CO->>CO: UPDATE conversations SET seq = seq + 1 RETURNING
    CO->>CO: INSERT messages, commit
    CO-->>A: 201 message (INV-3)
    CO->>N: delivery.<A>, delivery.<B> : message.created
    N->>G: livraison
    G->>B: trame message.created
    G->>A: trame message.created (autres onglets)
  end
```

- Le verrou de la paire sérialise envoi, édition, suppression, demande, acceptation, retrait d'ami et blocage. Un blocage commité avant l'envoi refuse l'envoi. Un envoi commité avant le blocage passe (AD-31).
- Le verrou `FOR SHARE` sur `profile_copies` de l'auteur sérialise l'envoi avec l'anonymisation (AD-34).
- Une clé d'idempotence déjà vue dans cette conversation rend `201` avec le message existant, sans nouveau `seq` ni nouvelle livraison. Le contenu du rejeu n'est pas comparé (AD-36).
- Une publication NATS en échec après le commit est journalisée en `warn`. La réponse reste `201`. Le destinataire rattrape le message par `/changes`.
- Édition et suppression suivent le même chemin et livrent `message.updated`. La suppression met `content` à `null` dans la même transaction (INV-7).

**Trou de `seq` et resynchronisation.** Le client garde, par conversation ouverte, le dernier `seq` vu, noté V. Le client appelle aussi `/changes` à l'ouverture d'une conversation, au retour du focus sur l'onglet, et toutes les 60 s pour la conversation ouverte. Ces appels rattrapent une dernière livraison perdue, qu'aucun trou ne signale.

```mermaid
flowchart TD
  E[trame avec seq S] --> C{S comparé au dernier seq vu V}
  C -- S ≤ V --> I[doublon : ignorée]
  C -- S = V + 1 --> A[appliquée ; V = S]
  C -- S > V + 1 --> R[GET /changes?after_seq=V]
  W[reconnexion du WebSocket] --> L[GET /conversations]
  L --> R
  R --> X{reset ?}
  X -- non --> P[applique l'état courant de chaque message ; V = seq rendu]
  X -- oui --> H[recharge la dernière page d'historique ; V = seq rendu]
```

`/changes` lit le `seq` courant S et les messages dans une seule transaction `REPEATABLE READ`. Il rend chaque message dont `after_seq < last_change_seq ≤ S`, et S. Un commit concurrent ne fait donc sauter aucun message. Plus de 500 messages changés : `reset: true`.

**Saisie en cours.** Le client envoie `typing` au plus une fois par 3 s. `gateway` borne aussi à une trame par 3 s par connexion, puis publie `gateway.typing.started`. `core` vérifie participant et amitié acceptée, puis livre `typing.started` à l'autre participant. Le client efface l'indicateur après 5 s, ou à l'arrivée d'un message de cet auteur.

**Présence entre amis.**

- `core` s'abonne à `gateway.presence.changed`. Il livre `presence.updated` à chaque ami accepté (E01-REQ-33, E01-REQ-45). Un blocage met fin à l'amitié, donc à la livraison.
- `GET /friends` demande l'état courant à `gateway` par `rpc.gateway.presence.query`, délai 500 ms. Sans réponse, la liste part avec `presence: null` et le client affiche « inconnu ».
- À une acceptation, `core` interroge `gateway` et livre à chacun la présence de l'autre. À un retrait ou un blocage, `friendship.updated` suffit : le client efface la présence.
- Un redémarrage de `core` perd les changements publiés pendant l'arrêt. Le client corrige au prochain `GET /friends`, à chaque reconnexion. Le porteur du produit accepte ce risque.

**« Vu ».** `PUT /read-marker` pose `last_read_seq = GREATEST(ancien, nouveau)`, borné au `seq` courant, et répond `204`. Avec une amitié acceptée, `core` livre `read_marker.updated` aux deux participants. Sans amitié acceptée, `core` écrit la position et la livre aux seules connexions de son auteur. `GET /conversations` rend alors la seule position du demandeur. Le client affiche « vu » sous le dernier message de A dont `seq ≤ last_read_seq` de B. Ce changement ne touche pas `seq`.

**Suppression d'un compte** (consommateur `identity.user.deleted`, une transaction) :

1. supprime `friendships`, `blocks` et `read_markers` de l'utilisateur ;
2. met `author_id` à `null` sur ses messages ; le contenu reste (OQ-8) ;
3. met sa colonne de `dm_pairs` à `null` ; l'autre participant garde la lecture ;
4. vide `username` et `avatar_file_id` de `profile_copies` et pose `deleted_at`.

Le consommateur prend `profile_copies` de l'utilisateur en `FOR UPDATE` avant l'étape 1. Une écriture de cet utilisateur commitée avant reste donc couverte par l'anonymisation. Une écriture qui suit trouve `deleted_at` et reçoit `403 dm_refused` ou `404`. Avant l'arrivée de l'événement, le jeton d'accès reste valable 15 min au plus ([ADR-0003](../../../../adr/ADR-0003-jetons-et-session.md)) : ces écritures passent, puis le consommateur les anonymise.

Le client affiche « Utilisateur supprimé » pour un `author_id` nul. Aucune livraison n'annonce la suppression : l'autre participant la voit au prochain chargement.

**Tests de couture.** Tests d'intégration par `#[sqlx::test]` contre `compose.test.yaml` :

- envoi concurrent de 20 messages dans un MP : `seq` de 1 à 20, sans trou ni doublon (INV-4) ;
- blocage et envoi concurrents : soit le message existe avant le blocage, soit `403 dm_refused` ;
- blocage et acceptation concurrents : l'amitié finit `removed`, jamais `accepted` ;
- demandes croisées concurrentes : une seule amitié `accepted` ;
- même `Idempotency-Key` envoyée deux fois : un seul message ;
- message supprimé : pierre tombale sans contenu dans `/messages` et `/changes` (INV-7) ;
- envoi concurrent d'un message pendant `/changes` : le message revient au `/changes` suivant ;
- dernière `delivery.<user_id>` perdue : le `/changes` du retour de focus la rend ;
- lecture d'un MP par un tiers : `404` (INV-2) ;
- B bloqué par A : réponses et trames reçues par B identiques à celles d'un retrait d'ami ; aucune présence ni « vu » livrés à B ;
- `delivery.<user_id>` perdue : `/changes` rend le message manquant ;
- `identity.profile.updated` rejoué hors ordre : la copie garde la version la plus récente ;
- compte supprimé : messages lisibles, `author_id` nul, aucune ligne d'amitié restante ; un envoi concurrent de la suppression finit anonymisé ;
- ami invisible : `GET /friends` et `presence.updated` le montrent `offline`.

## Invariants and decisions

### AD-29 — Changement numéroté, resynchronisation par état courant

- **Binds:** E02, E03, E04, E05, E06, E08
- **Prevents:** un client figé après une livraison perdue ; une table journal qui garde le contenu d'un message supprimé.
- **Rule:** `core` incrémente `seq` pour chaque création, édition et suppression d'un message. `messages.seq` garde le `seq` de création. `messages.last_change_seq` reçoit le `seq` du changement.
- **Rule:** `GET /conversations/{id}/changes?after_seq=N` rend l'état courant de chaque message dont `last_change_seq > N`, et le `seq` courant. Un message supprimé revient sans contenu.
- **Rule:** `core` lit le `seq` courant et les messages dans une transaction `REPEATABLE READ`.
- **Rule:** au-delà de 500 messages changés, la réponse rend `reset: true`, sans messages. Le client recharge alors la dernière page.
- **Rule:** le client appelle `/changes` à chaque trou, reconnexion, ouverture de conversation et retour du focus, et toutes les 60 s pour la conversation ouverte.
- **Rule:** « vu », saisie et présence ne touchent pas `seq`.
- **Why:** l'état courant suffit au client, et INV-7 interdit de garder l'ancien contenu. Tranche la forme laissée ouverte par AD-5.

### AD-30 — Livraison directe après le commit

- **Binds:** E02, E03, E04, E05, E06
- **Prevents:** deux sauts JetStream dans le budget de OKR-1 ; un événement de domaine sans consommateur.
- **Rule:** après le commit, la requête HTTP qui fait le changement publie une `delivery.<user_id>` par destinataire, sur NATS core. Une publication en échec se journalise et ne change pas la réponse. Une livraison perdue se rattrape par `/changes` (AD-29).
- **Rule:** les destinataires d'un MP sont ses deux participants, auteur compris, pour ses autres onglets.
- **Rule:** `core` publie un événement de Message sur JetStream seulement quand un service hors de `core` le consomme. Le premier consommateur externe ajoute cet événement.
- **Why:** AD-6 place déjà les livraisons sur NATS core, sans persistance. Une livraison n'est pas un événement de domaine : l'outbox ne la porte pas. AD-30 précise AD-6 sans le contredire. Le trou de `seq` et les appels de AD-29 couvrent la perte. E04 insère `moderation_gate` entre commit et livraison (AD-8), sans changer ce chemin.

### AD-31 — Règles de contact sous le verrou de la paire

- **Binds:** E02
- **Prevents:** un MP livré après un blocage ; une amitié acceptée après un blocage ; un blocage révélé à l'utilisateur bloqué.
- **Rule:** `core` ouvre un MP et y accepte un envoi, une édition ou une saisie seulement entre amis acceptés. Le MP reste lisible après un retrait ou un blocage. L'auteur peut toujours supprimer ses messages.
- **Rule:** un blocage vaut dans les deux sens. Il passe l'amitié en `removed`. Il passe une demande de l'auteur du blocage en `cancelled`.
- **Rule:** chaque écriture qui touche une paire d'utilisateurs prend d'abord `pg_advisory_xact_lock` sur la paire `(user_low, user_high)`. Cela vaut pour demande, acceptation, refus, annulation, retrait, blocage, levée, ouverture de MP et changement de message.
- **Rule:** pour l'utilisateur bloqué, chaque réponse et chaque trame égale celle d'un retrait d'ami ou d'une demande sans réponse. Une demande du bloqué répond `201` et reste `requested`, invisible pour l'auteur du blocage.
- **Rule:** un MP refusé répond `403 dm_refused`. Seul l'auteur d'un blocage reçoit `403 friend_request_refused`.
- **Why:** règles du porteur du produit du 2026-12-09. Le blocage symétrique couvre INV-5.

### AD-32 — Signaux éphémères filtrés par `core`

- **Binds:** E02, E03, E04
- **Prevents:** un droit vérifié dans `gateway` ; une présence gardée dans `core`.
- **Rule:** `gateway` publie `gateway.typing.started` sans vérifier la conversation. `core` vérifie l'accès, puis livre `typing.started`.
- **Rule:** `core` ne garde aucune présence. Pour un état courant, `core` envoie `rpc.gateway.presence.query`, délai 500 ms. Sans réponse, `presence` vaut `null`.
- **Rule:** `gateway` limite `typing` à une trame par 3 s par connexion et ignore une trame en trop.
- **Why:** AD-3 garde les droits dans `core` ; AD-26 garde la présence dans `gateway`.

### AD-33 — Position de lecture monotone

- **Binds:** E02, E03, E08
- **Prevents:** un « vu » qui recule ; un compteur de non-lus faux en E08.
- **Rule:** `core` écrit `last_read_seq = GREATEST(ancien, nouveau)`, borné au `seq` courant de la conversation.
- **Rule:** « vu » vaut dans les MP et les groupes privés, jamais dans les salons.

### AD-34 — Messages d'un compte supprimé anonymisés

- **Binds:** E02 à E10
- **Prevents:** un auteur identifiable après suppression ; un MP illisible pour le survivant.
- **Rule:** sur `identity.user.deleted`, `core` met `author_id` à `null` sur les messages du compte et garde leur contenu.
- **Rule:** `core` supprime amitiés, blocages et positions de lecture du compte, et met sa colonne de `dm_pairs` à `null`.
- **Rule:** le consommateur prend `profile_copies` du compte en `FOR UPDATE`, puis pose `deleted_at`. Chaque écriture de `core` prend `profile_copies` de l'acteur en `FOR SHARE` et refuse un acteur dont `deleted_at` est posé. Une ligne absente se crée vide par `INSERT … ON CONFLICT DO NOTHING`.
- **Rule:** depuis E03, le consommateur verrouille d'abord les espaces du compte, puis `profile_copies` du compte (AD-39 de l'[arch-epic de E03](../../epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md)).
- **Rule:** chaque epic qui ajoute une table liée à un utilisateur l'ajoute à ce consommateur, avec la même règle : contenu gardé, auteur nul.
- **Why:** OQ-8 tranché dans le ticket : messages lisibles, auteur non identifiable. Applique AD-11 aux messages.

### AD-35 — Sonde OKR-1 par échantillon du client, aucune pile de métriques

- **Binds:** E02, E03, E04, E08
- **Prevents:** une latence faussée par l'horloge du client ; une pile de métriques sans besoin.
- **Rule:** `messages.created_at` horodate la réception par `core`. Le client estime l'écart de son horloge par `GET /api/core/clock` à chaque connexion : trois essais, l'aller-retour le plus court gagne.
- **Rule:** le client envoie, pour un message reçu sur dix, la latence corrigée par `POST /api/core/latency-samples`, par lots de 50 au plus, une fois par minute au plus.
- **Rule:** `core` garde un échantillon seulement si l'appelant participe à la conversation du message et n'en est pas l'auteur, et si la latence tient entre 0 et 60 000 ms. `core` ignore en silence un autre échantillon.
- **Rule:** le test de charge mesure lui-même le p95, avec une seule horloge. `gateway` journalise son nombre de connexions toutes les 10 s (OKR-2).
- **Rule:** aucun Prometheus ni OpenTelemetry en E02. Une pile de métriques entre par ADR quand un test de charge exige une mesure que journaux et échantillons ne donnent pas.
- **Why:** tranche la route de la sonde et les métriques laissées ouvertes par le spine.

### AD-36 — Envoi idempotent

- **Binds:** E02 à E10
- **Prevents:** un message doublé par une reprise du client.
- **Rule:** `POST /conversations/{id}/messages` exige l'en-tête `Idempotency-Key`, un UUID. Un index unique sur `(conversation_id, author_id, idempotency_key)` refuse le doublon.
- **Rule:** `core` cherche la clé sous le verrou de la paire, avant toute autre vérification. Une clé déjà vue rend `201` avec le message existant, sans nouveau `seq` ni nouvelle livraison. Le contenu du rejeu n'est pas comparé.
- **Rule:** dans un groupe, sans verrou de paire, `core` cherche la clé sous le verrou d'espace, juste après le contrôle d'appartenance (AD-39 de l'[arch-epic de E03](../../epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md)).
- **Rule:** E10 étend la clé aux messages de webhook, dont `author_id` est nul.

**Vérification contre OKR et invariants.**

- OKR-1 : le chemin d'envoi compte une transaction courte et une publication NATS core, sans saut JetStream (AD-30). La conception vise OKR-1 Bon (≤ 300 ms). Le test de fin d'epic échoue au-dessus de OKR-1 Passable (1 s) et rapporte l'écart à Bon.
- OKR-2 : la livraison par destinataire coûte deux publications par message de MP. E04 mesure le coût en salon.
- INV-3 : `201` après le commit seul. INV-4 : `seq` sous verrou (AD-5). INV-5 : AD-31. INV-7 : `content` à `null` dans la transaction de suppression ; `/messages` et `/changes` ne le rendent plus. INV-1, INV-2 : chaque route vérifie le participant et répond `404` à un tiers, avant tout autre contrôle.

## Stack

Aucune crate Rust ajoutée : `core` reprend les dépendances du workspace.

Outil du test de charge, lu par [veille k6](../../../../veille/k6-test-de-charge.md) le 2026-12-09 :

| Name | Version |
|---|---|
| k6, image `grafana/k6` | 2.4.0 |

- Module WebSocket : `k6/websockets`. `k6/experimental/websockets` est déprécié.
- Cookies du jeton : `Params.jar` ou en-tête `Cookie`. En-tête `Origin` : `Params.headers`, d'après le code de k6 et non d'après sa documentation.
- Latence : métrique `Trend` de `k6/metrics`, avec un seuil sur `p(95)`.
- La story du test de charge commence par un essai d'une seule connexion contre `gateway`, avant les 50 clients.

## Spine impact and deferred

Appliqué au [spine](../../../arch-spine-messagerie/arch-spine-messagerie.md) le 2026-12-09 :

- **Contract index** : lignes « Événements WebSocket vers le client », « Événements de Message, `seq`, resynchronisation », « API HTTP de `core` » et « Signaux de présence et de saisie » passent à « écrit », chemin `tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml`.
- **Explicitly deferred decisions** : retirer « Forme de la resynchronisation ; route de la sonde OKR-1 » (AD-29, AD-35) et « Métriques au-delà des journaux » (AD-35).
- **Capability map** : AD-29, AD-30, AD-34 et AD-36 lient plusieurs epics. Le spine les cite dans sa liste d'introduction, à côté de AD-19, AD-20 et AD-28.
- **AD-3** : le blocage symétrique (AD-31) étend la règle « `core` refuse un MP et une demande d'ami d'un utilisateur bloqué ». Aucun conflit.

Hors du spine :

- **PRD, Shared nouns** : l'Amitié gagne l'état `removed` (retrait d'ami). John met à jour.
- **Ticket de l'epic** : Sofia ajoute le retrait d'ami, le blocage symétrique et le MP réservé aux amis.

**Laissé à `bmad-build`.** Structure des modules de `core` ; texte des écrans Lit ; colonnes exactes des CSV d'export ; seed des comptes du test de charge ; valeurs de `.env.example` ; durée de rétention des `pending_effects`.

## Open questions

Aucune. Les règles produit sont tranchées (2026-12-09), et la version de k6 est lue par veille.
