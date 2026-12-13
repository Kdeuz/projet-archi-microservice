---
title: "Comptes et profils — Arch-epic de E01"
template: arch-epic
label: "Epic Technical Design"
version: 1.2.0
category: delivery
status: final
created: "2026-12-08"
updated: "2026-12-09"
companions:
  - contract.yaml
sources:
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/epic-comptes-et-profils.md
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
  - docs/adr/ADR-0002-bus-nats-et-outbox.md
  - docs/adr/ADR-0003-jetons-et-session.md
  - docs/adr/ADR-0004-pile-technique.md
  - docs/adr/ADR-0005-consommateur-sans-perte.md
  - docs/adr/ADR-0006-sujets-nats-core-hors-des-flux.md
  - docs/veille/pile-backend-rust.md
  - docs/veille/pile-front-et-bus.md
  - docs/veille/proxy-crates-email.md
  - docs/veille/crates-comptes-et-profils.md
  - "réponses du porteur du produit (session du 2026-12-08)"
---

# Comptes et profils — Arch-epic de E01

## Table of Contents

- [Context and inherited spine](#context-and-inherited-spine) : ticket, exigences, décisions du spine qui lient E01.
- [Codebase grounding](#codebase-grounding) : aucun code ; E01 pose le socle.
- [Story seam contracts](#story-seam-contracts) : enveloppe, flux, jeton, billets, API, événements, WebSocket ; détail dans `contract.yaml`.
- [Data schema and migrations](#data-schema-and-migrations) : tables de `identity` et `media`, tables communes d'outbox.
- [Component and state flows](#component-and-state-flows) : inscription, session, avatar, export, suppression, présence, tests de couture.
- [Invariants and decisions](#invariants-and-decisions) : décisions `AD-19` à `AD-28`.
- [Stack](#stack) : crates backend, choix du client.
- [Spine impact and deferred](#spine-impact-and-deferred) : AD à reporter au spine, amendement d'AD-10, Contract index, choix laissés à `bmad-build`.
- [Open questions](#open-questions) : fournisseur d'e-mail, TS 7, Object Store.

## Context and inherited spine

Ticket : [epic Comptes et profils](../epic-comptes-et-profils.md). Aucun `prd-epic` : le porteur du produit a tranché les règles dans le ticket. Spine parent : [arch-spine de l'initiative](../../../arch-spine-messagerie/arch-spine-messagerie.md).

- Capacités : comptes et profils (CAP-1), signaux de présence (CAP-2).
- Exigences : `E01-REQ-01` à `E01-REQ-45`. `E01-REQ-33` se vérifie dans E02, E03 et E04.
- Invariant : mot de passe jamais en clair (INV-12).
- OKR : aucun porté. OKR-1 et OKR-2 bornent déjà la livraison temps réel posée ici.
- Décisions du spine qui lient E01 : propriété des données (AD-1), une base par service (AD-2), droits et destinataires dans `core` (AD-3), écriture HTTP et poussée WebSocket (AD-4), outbox et NATS (AD-6), jetons émis par `identity` (AD-7), fichiers stockés par `media` (AD-10), export et suppression répartis (AD-11), entrée unique `web` (AD-15), pile backend (AD-17), tests en local (AD-18).
- Contrats que le spine confie à E01 ([Contract index](../../../arch-spine-messagerie/arch-spine-messagerie.md#contract-index)) : enveloppe d'événement et flux JetStream ; jeton d'accès ; API HTTP de `identity` ; événements de Profil et RGPD ; envoi de fichier et URL signée ; signaux de présence.

## Codebase grounding

Aucun code n'existe. E01 est le premier epic construit. Il crée l'arborescence de départ du spine ([Structural seed and operations](../../../arch-spine-messagerie/arch-spine-messagerie.md#structural-seed-and-operations)) :

- le Cargo workspace et la crate `crates/common` : enveloppe d'événement, relais d'outbox, consommateur idempotent, vérification du jeton et des billets, erreurs `problem+json`, `tracing` ;
- les services `services/identity`, `services/gateway`, `services/media` ;
- le client Lit et la configuration Caddy dans `web/` ;
- `compose.yaml`, `compose.dev.yaml`, `compose.test.yaml`, `.env.example`.

La chaîne Rust n'est pas encore installée sur le PC local. `crates/egress-guard` attend E06.

## Story seam contracts

Le contrat lisible par machine est [contract.yaml](contract.yaml). Il fixe les routes, les corps, les codes d'erreur, les sujets, les charges utiles et les bornes. Une story backend et une story frontend se construisent chacune contre lui. Cette section résume ce que plusieurs stories ou epics partagent.

**Enveloppe d'événement.** Champs du spine : `id` (UUIDv7), `type` (égal au sujet), `version` (entier, 1 au départ), `occurred_at`, `producer`, `data`. Le relais publie avec l'en-tête `Nats-Msg-Id` égal à `id`.

**Flux JetStream.** Un flux par service producteur : `IDENTITY` sur `identity.>`, `MEDIA` sur `media.>`. E02 ajoute `CORE` sur `core.>`. Chaque flux : stockage fichier, rétention par limites, âge maximal 7 jours, fenêtre de dédoublonnage 2 minutes (défaut NATS). Chaque service à base ouvre un consommateur durable nommé d'après lui, avec accusé explicite et `ack_wait` 30 s. Il n'a pas de limite de livraisons et n'accuse jamais un échec : le délai de `Nak` double de 1 s à 60 s au plus ([ADR-0005](../../../../adr/ADR-0005-consommateur-sans-perte.md)). Aucun sujet NATS core ne tombe sous le sujet d'un flux ([ADR-0006](../../../../adr/ADR-0006-sujets-nats-core-hors-des-flux.md)).

**Jeton d'accès.** JWT EdDSA (Ed25519), en-tête `kid`. Revendications : `iss` = `identity`, `aud` = `messagerie`, `sub` = `user_id`, `sid` = `session_id`, `iat`, `exp` (`iat` + 900 s). Aucun pseudo dans le jeton : il change. La crate `common` vérifie le jeton avec les clés publiques de `IDENTITY_JWT_PUBLIC_KEYS` (liste `kid=clé`), pour permettre une rotation.

**Billet `media`.** JWT EdDSA signé par le service émetteur, `aud` = `media`, `jti` = identifiant du billet. Deux actions : `upload` (but, propriétaire, taille maximale, types admis) et `read` (`file_id`). `media` vérifie signature, audience et expiration. Pour un billet `upload`, `media` refuse aussi un `jti` déjà servi.

**API HTTP de `identity`** (préfixe `/api/identity`) :

| Route | Rôle | Exigences |
|---|---|---|
| `POST /accounts` | Inscription | E01-REQ-01, 02, 05 à 08, 44 |
| `POST /accounts/verify` | Activation par jeton de lien | E01-REQ-03, 23 |
| `POST /verification-emails` | Nouveau lien de vérification | E01-REQ-04, 12 |
| `POST /sessions` | Connexion par e-mail ou pseudo | E01-REQ-04, 09 à 11 |
| `POST /sessions/refresh` | Renouvellement des jetons | AD-7, AD-21 |
| `DELETE /sessions/current` | Déconnexion de cet appareil | E01-REQ-13 |
| `POST /password-resets` | Lien de réinitialisation | E01-REQ-14, 15 |
| `POST /me/password-changes` | Lien de changement de mot de passe | E01-REQ-16 |
| `POST /passwords` | Nouveau mot de passe par jeton de lien | E01-REQ-17, 18, 23 |
| `POST /me/email-changes` | Lien vers la nouvelle adresse | E01-REQ-19, 20 |
| `POST /email-changes/confirm` | Nouvel e-mail par jeton de lien ; avis à l'ancienne adresse | E01-REQ-21 à 23 |
| `GET /me`, `PATCH /me` | Profil ; changement de pseudo | E01-REQ-24 |
| `PUT /me/presence` | État choisi | E01-REQ-28 |
| `POST /me/avatar-upload-tickets` | Billet d'envoi d'avatar | E01-REQ-25 |
| `POST /me/exports`, `GET /me/exports`, `GET /me/exports/{id}/download` | Export | E01-REQ-34 à 38 |
| `DELETE /me` | Suppression du compte, mot de passe en corps | E01-REQ-39 à 43 |

`/me`, `/me/presence` et `/sessions/current` sont des ressources uniques : le singulier y est voulu.

**Réponses uniformes (AD-24).** `POST /accounts`, `POST /verification-emails` et `POST /password-resets` répondent `202` quand la forme est valide, que l'e-mail ait un compte ou non. Trois exceptions : `409 username_taken` (un pseudo est public), `422` pour une forme invalide, `429` quand la limite par adresse est atteinte. Cette limite compte chaque adresse soumise, qu'un compte existe ou non.

**API HTTP de `media`** (préfixe `/api/media`) : `POST /files?ticket=…` reçoit le corps brut du fichier. `GET /avatars/{file_id}` sert un fichier de but `avatar` à tout porteur d'un jeton d'accès valide ; tout autre but répond `404`. `GET /files/{file_id}?ticket=…` sert un fichier par billet `read`.

**Événements de domaine** (JetStream) :

| Sujet | Producteur | Consommateurs |
|---|---|---|
| `identity.profile.updated` | `identity` | `core` (E02, copie AD-12) |
| `identity.presence.chosen` | `identity` | `gateway` |
| `identity.session.revoked` | `identity` | `gateway` |
| `identity.user.deleted` | `identity` | `gateway`, `media`, puis `core` |
| `identity.file.released` | `identity` | `media` |
| `identity.export.requested` | `identity` | chaque service exporteur autre que `identity` |
| `identity.export.parts_ready` | `identity` | `media` |
| `<service>.export.part_ready` | chaque service exporteur autre que `identity` | `identity` |
| `media.file.stored` | `media` | `identity` (puis `core` en E03, E04, E07) |

**NATS core** : signal `gateway.presence.changed` ; requête `rpc.identity.session.check`, à laquelle `identity` répond ; livraisons `delivery.<user_id>`.

**WebSocket** (`/ws`). Trame JSON `{ "type", "data" }`. Serveur vers client en E01 : `presence.self`. Client vers serveur : `activity`. Codes de fermeture : `1013` session non vérifiable (le client réessaie), `4001` jeton expiré, `4003` session fermée ou compte supprimé. E02 ajoute les autres types d'événements.

## Data schema and migrations

Migrations dans `services/<service>/migrations/`, en avant seulement (spine). Entre deux services, un identifiant seulement, jamais une clé étrangère.

**Tables communes** à chaque service qui a une base (`identity`, `media`, puis `core`) :

- `outbox_events` : `id uuid pk`, `subject text`, `payload jsonb`, `created_at timestamptz`, `published_at timestamptz null`. Index partiel sur `created_at` où `published_at is null`. Le relais purge les lignes publiées depuis plus de 7 jours.
- `processed_events` : `event_id uuid pk`, `processed_at timestamptz`. Purge après 7 jours, l'âge maximal des flux.
- `pending_effects` : `event_id uuid pk`, `done jsonb`, `created_at timestamptz`. Le consommateur y note l'effet hors base d'un événement, dans la transaction de `processed_events`. Il supprime la ligne quand l'effet a réussi, et rejoue chaque minute les lignes de plus d'une minute ([ADR-0005](../../../../adr/ADR-0005-consommateur-sans-perte.md)).

**Base `identity`** :

```mermaid
erDiagram
  USERS ||--o{ SESSIONS : "ouvre"
  USERS ||--o{ EMAIL_TOKENS : "reçoit"
  USERS ||--o{ OUTBOUND_EMAILS : "reçoit"
  USERS ||--o{ EXPORTS : "demande"
  EXPORTS ||--o{ EXPORT_PARTS : "assemble"
  USERS {
    uuid id PK
    text email "null après suppression"
    text username "null après suppression"
    text password_hash "null après suppression"
    text status "unverified, active, deleted"
    text chosen_presence "online, away, dnd, offline"
    uuid avatar_file_id "null : avatar par défaut"
    timestamptz created_at
    timestamptz verified_at
    timestamptz deleted_at
  }
  SESSIONS {
    uuid id PK
    uuid user_id FK
    bytea refresh_hash UK
    bytea previous_hash
    timestamptz rotated_at
    timestamptz expires_at
    timestamptz created_at
  }
  EMAIL_TOKENS {
    uuid id PK
    uuid user_id FK
    uuid session_id "session qui demande un changement"
    text purpose "verify_email, reset_password, change_password, change_email"
    bytea token_hash UK
    text new_email
    timestamptz expires_at
    timestamptz used_at
  }
  OUTBOUND_EMAILS {
    uuid id PK
    uuid user_id FK "null pour une adresse sans compte"
    text to_address
    text template
    jsonb params
    int attempts
    timestamptz next_attempt_at
    timestamptz sent_at
  }
  EXPORTS {
    uuid id PK
    uuid user_id FK
    text status "requested, assembling, ready, failed, expired"
    timestamptz requested_at
    timestamptz deadline_at
    uuid file_id
    timestamptz ready_at "départ de la rétention de 7 jours"
    timestamptz retried_at "republication unique à mi-délai"
  }
  EXPORT_PARTS {
    uuid export_id PK, FK
    text part PK
    text object_name
  }
```

- Utilisateur et Profil vivent dans la seule table `users` : un seul service les détient, et leur cycle de vie est le même.
- Index uniques partiels : `lower(email)` et `username`, où la colonne n'est pas nulle. La suppression met ces colonnes à `null` et libère le pseudo et l'e-mail (E01-REQ-43).
- `username` est stocké tel quel : la forme admise est déjà en minuscules (E01-REQ-07).
- `export_parts` a pour clé primaire `(export_id, part)` : une part reçue deux fois ne compte qu'une fois.
- `exports.ready_at` reçoit l'heure du passage à `ready` : les 7 jours de rétention du ZIP partent de là. `exports.retried_at` note la republication de la demande à mi-délai : elle n'a lieu qu'une fois.
- Index unique partiel sur `exports.user_id` où `status` vaut `requested` ou `assembling` : au plus un export en cours par utilisateur.
- `identity` purge une ligne de `outbound_emails` 7 jours après son envoi.
- Gabarits d'e-mail : `verify_email`, `account_exists_notice`, `reset_password`, `change_password`, `change_email`, `email_changed_notice`, `export_ready`.

**Base `media`** :

- `files` : `id uuid pk`, `owner_id uuid`, `purpose text` (`avatar`, `export`), `content_type text`, `size_bytes bigint`, `ticket_id uuid null`, `export_id uuid null`, `created_at`. Le fichier vit sur le volume à `/data/files/<id>`.
- `used_tickets` : `jti uuid pk`, `expires_at timestamptz`. `media` y écrit le `jti` d'un billet `upload` dans la transaction qui crée la ligne `files` ; un `jti` déjà présent refuse l'envoi. La ligne survit à l'effacement du fichier par `identity.file.released` ou `identity.user.deleted`, jusqu'à `expires_at` : un billet ne sert donc qu'une fois (AD-10). La même transaction purge les lignes expirées.
- Index unique partiel sur `files.ticket_id` où il n'est pas nul. Il double `used_tickets` tant que le fichier existe, sans tenir seul l'usage unique. Un ZIP d'export n'a pas de billet.
- Index unique partiel sur `export_id` où `purpose = 'export'` : un export produit un seul ZIP.

**Ordre des migrations.** `identity` : tables communes, puis `users`, `sessions`, `email_tokens`, `outbound_emails`, `exports`, `export_parts`. `media` : tables communes, puis `files`, `used_tickets`. Aucune donnée à migrer : produit neuf. Retour arrière : une migration corrective en avant.

## Component and state flows

**États d'un Utilisateur.**

```mermaid
stateDiagram-v2
  [*] --> unverified : POST /accounts
  unverified --> active : lien de vérification valide
  unverified --> deleted : purge après 7 jours sans vérification
  active --> deleted : DELETE /me, mot de passe juste
  deleted --> [*]
```

Un compte `unverified` ne se connecte pas (E01-REQ-04). `identity` purge un compte jamais vérifié après 7 jours, avec ses jetons, pour libérer son pseudo et son e-mail.

**Inscription.**

```mermaid
sequenceDiagram
  participant C as Client
  participant I as identity
  participant M as SMTP
  C->>I: POST /accounts (email, username, password)
  I->>I: valide la forme ; hache le mot de passe dans tous les cas
  alt pseudo pris
    I-->>C: 409 username_taken
  else e-mail libre
    I->>I: users (unverified), email_tokens, outbound_emails, une transaction
    I-->>C: 202
  else e-mail déjà pris
    I->>I: outbound_emails (account_exists_notice)
    I-->>C: 202
  end
  I->>M: envoi par le travailleur d'e-mails, avec reprises
```

Le pseudo pris reçoit un refus explicite (E01-REQ-05) : il est public. L'e-mail pris ne se révèle pas (E01-REQ-06). `identity` hache le mot de passe sur chaque branche, pour un temps de réponse égal.

**Connexion.** `identity` cherche le compte par e-mail ou par pseudo, puis vérifie le mot de passe. Un identifiant inconnu fait vérifier un hachage factice. Un mot de passe faux répond `401 invalid_credentials`, que le compte existe ou non. Un mot de passe juste sur un compte `unverified` répond `403 account_unverified` avec `can_resend: true` ; le client propose alors `POST /verification-emails` (E01-REQ-04).

**Session et renouvellement.** Connexion : `identity` crée une ligne `sessions` et pose deux cookies. Renouvellement : `identity` remplace `refresh_hash`, garde l'ancien dans `previous_hash` et note `rotated_at`. Un jeton égal à `previous_hash`, présenté moins de 30 s après la rotation, déclenche une nouvelle rotation. Deux onglets qui renouvellent ensemble restent donc connectés. Au-delà de 30 s, `identity` refuse ce jeton, supprime la session et publie `identity.session.revoked` (vol présumé). Compromis accepté : avec trois onglets ou plus en course, un renouvellement peut tomber, et l'onglet perd sa session.

**Fermeture des sessions** (E01-REQ-18, E01-REQ-41). `identity` supprime les lignes `sessions` et publie `identity.session.revoked` avec leurs `session_id`, dans la même transaction.

- Une réinitialisation ferme toutes les sessions du compte.
- Un changement de mot de passe garde la session qui l'a demandé : `email_tokens.session_id`. Elle ferme les autres.
- `gateway` ferme en `4003` chaque WebSocket dont le jeton porte un `sid` révoqué.
- Un jeton d'accès déjà émis reste valable jusqu'à son expiration (15 minutes au plus) pour HTTP. C'est le coût accepté par [ADR-0003](../../../../adr/ADR-0003-jetons-et-session.md).

**Ouverture d'un WebSocket.** `gateway` vérifie le jeton et l'en-tête `Origin`. Puis `gateway` envoie `rpc.identity.session.check` avec le `sid`, délai 500 ms. `identity` répond `active` et l'état choisi. Une session inactive ferme le WebSocket en `4003`. Sans réponse, `gateway` ferme en `1013` et le client réessaie. Un redémarrage de `gateway` ne perd donc aucune révocation : chaque nouvelle connexion revérifie sa session.

**Changement d'e-mail** (E01-REQ-19 à 22). `identity` envoie le lien à la nouvelle adresse. À la confirmation, `identity` remplace l'e-mail et écrit `email_changed_notice` vers l'ancienne adresse, dans la même transaction. Une adresse prise entre la demande et la confirmation répond `409 email_taken`.

**Avatar.**

```mermaid
sequenceDiagram
  participant C as Client
  participant I as identity
  participant ME as media
  participant N as nats
  C->>I: POST /me/avatar-upload-tickets
  I-->>C: billet upload (avatar, owner, 2 Mo, jpeg/png, 5 min)
  C->>ME: POST /files?ticket=… (octets)
  ME->>ME: vérifie billet ; coupe au-delà de 2 Mo ; octets magiques par infer
  alt refusé
    ME-->>C: 413 file_too_large ou 415 unsupported_type
  else accepté
    ME->>ME: écrit le fichier, files, outbox_events
    ME-->>C: 201 file_id
    ME->>N: media.file.stored
    N->>I: media.file.stored
    I->>I: avatar_file_id, outbox_events (profile.updated, file.released de l'ancien)
    N->>ME: identity.file.released
    ME->>ME: efface l'ancien fichier
  end
```

Le client affiche `GET /api/media/avatars/{file_id}`. `media` répond avec `Cache-Control: private, max-age=86400, immutable` : un nouvel avatar a un nouvel `file_id`. Sans `avatar_file_id`, le client affiche l'avatar par défaut, un fichier statique de `web/` (E01-REQ-27). Si `media.file.stored` arrive pour un compte supprimé, `identity` publie `identity.file.released`.

**Export.**

```mermaid
sequenceDiagram
  participant C as Client
  participant I as identity
  participant S as service exporteur
  participant OS as NATS Object Store
  participant ME as media
  C->>I: POST /me/exports
  I->>I: exports (requested, deadline = +72 h), outbox_events
  I-->>C: 202 export_id, deadline_at
  I->>OS: put ses propres parts
  I->>S: identity.export.requested
  S->>OS: put <export_id>/<part>.csv
  S->>I: <service>.export.part_ready
  I->>I: export_parts ; contrôle de complétude
  I->>ME: identity.export.parts_ready
  ME->>OS: lit les parts
  ME->>ME: zip par spawn_blocking, files (export)
  ME->>I: media.file.stored (export)
  I->>I: exports ready ; e-mail export_ready ; efface les parts
  C->>I: GET /me/exports/{id}/download
  I-->>C: 302 vers /api/media/files/{file_id}?ticket=… (read, 15 min)
```

- Les parts prévues viennent de la configuration de `identity` (`EXPORT_PARTS`). E01 : `identity.account`, `identity.sessions`, `media.files`. E02 ajoute les parts de `core`.
- Chaque part est un fichier CSV. Un CSV ne passe pas dans un événement : un message NATS fait 1 Mo au plus par défaut. Les parts transitent donc par le seau Object Store `export-parts`, avec un âge maximal de 72 h.
- **Complétude, une seule fois.** `identity` note chaque part, la sienne comprise, par `INSERT … ON CONFLICT (export_id, part) DO NOTHING`. Dans la même transaction, `identity` passe l'export de `requested` à `assembling` par `UPDATE … WHERE status = 'requested'`, si toutes les parts sont là. Seule la transaction qui réussit cet `UPDATE` écrit `identity.export.parts_ready`.
- **Idempotence d'un exportateur.** Un service traite `identity.export.requested` par `(export_id, part)`, pas par `id` d'événement. Il réécrit le même objet et republie `part_ready`.
- **Idempotence de `media`.** L'index unique sur `export_id` empêche un second ZIP.
- **Téléchargement.** `identity` vérifie le titulaire avant de signer le billet `read` (E01-REQ-38). Export en cours : `409 export_not_ready`. Export `failed` ou `expired` : `410 export_unavailable`.
- **Échéances.** Un travailleur de `identity` tourne toutes les 15 minutes. À mi-délai, il republie `identity.export.requested` pour un export incomplet. À l'échéance, il passe l'export en `failed` et journalise une erreur. 7 jours après `ready`, il publie `identity.file.released` pour le ZIP et passe l'export en `expired`.

**Suppression du compte.** `identity` vérifie le mot de passe, avec la limite de débit des connexions. Un mot de passe faux répond `403 password_incorrect`, pas `401` : le client ne doit pas tenter un renouvellement. Dans une transaction, `identity` :

1. supprime sessions, jetons de lien, exports, parts notées et e-mails non envoyés ;
2. met `email`, `username` et `password_hash` à `null`, et `status` à `deleted` ;
3. écrit `identity.session.revoked` et `identity.user.deleted`.

Après le commit, `identity` efface les objets `export-parts` de ses exports et les cookies de la réponse. Consommateurs : `media` efface tous les fichiers de ce propriétaire ; `gateway` ferme ses WebSocket en `4003` ; `core` anonymise à partir de E02 (OQ-8, AD-11). La ligne `users` reste comme pierre tombale : elle garde l'`id`, qui ne se réutilise jamais. Les e-mails déjà envoyés partent à la purge de 7 jours.

**Présence.**

```mermaid
flowchart LR
  A{connexions ouvertes ?} -- non --> OFF[offline]
  A -- oui --> B{état choisi}
  B -- offline --> OFF
  B -- dnd --> DND[dnd]
  B -- away --> AW[away]
  B -- online --> D{inactif depuis 5 min ?}
  D -- oui --> AW
  D -- non --> ON[online]
```

- `gateway` tient en mémoire, par utilisateur : l'état choisi, les connexions ouvertes, l'instant de la dernière activité.
- `gateway` reçoit l'état choisi dans la réponse à `rpc.identity.session.check`. Ensuite, `identity.presence.chosen` le tient à jour. Tant que `gateway` ne connaît pas l'état choisi, il ne publie rien pour cet utilisateur : un état masqué ne fuit jamais (E01-REQ-31).
- Le client envoie `activity` au plus une fois par minute, après une saisie ou un mouvement de l'utilisateur.
- Quand l'état effectif change, `gateway` publie `gateway.presence.changed` sur NATS core et livre `presence.self` aux connexions de l'utilisateur. L'état publié est celui que les autres voient : un `offline` choisi apparaît `offline`.
- En E01, aucun service ne consomme `gateway.presence.changed` : aucun autre utilisateur ne reçoit la présence (E01-REQ-45). À partir de E02, `core` calcule les destinataires (AD-3).
- Coût : un signal par changement d'état effectif, pas par battement. `core` publie ensuite une livraison par destinataire lié ; le test de charge de E04 la mesure.
- Un redémarrage de `gateway` ferme toutes les connexions. Les clients se reconnectent et la présence se reconstruit.

**Tests de couture.** Tests d'intégration par `#[sqlx::test]` contre `compose.test.yaml` (AD-18) :

- jeton expiré, signé par une clé inconnue ou d'audience fausse : refus dans `identity`, `gateway` et `media` ;
- jeton de renouvellement réutilisé après 30 s : refus et session supprimée ;
- lien d'e-mail rejoué ou expiré : `410 link_invalid` ;
- inscription et réinitialisation sur un e-mail inconnu et connu : même réponse ;
- relais d'outbox arrêté en pleine publication : aucun événement perdu, aucun effet doublé ([ADR-0002](../../../../adr/ADR-0002-bus-nats-et-outbox.md)) ;
- deux `part_ready` simultanés : un seul `identity.export.parts_ready` ;
- `GET /avatars/{file_id}` sur un ZIP d'export : `404` ;
- WebSocket ouvert avec un `sid` révoqué : fermeture `4003` ;
- `rpc.identity.session.check` sans réponse : aucune présence publiée ;
- compte supprimé : pseudo et e-mail réutilisables, fichiers effacés dans `media`.

## Invariants and decisions

### AD-19 — Flux JetStream par producteur

- **Binds:** all
- **Prevents:** deux services qui publient dans le même flux ; un événement traité deux fois.
- **Rule:** chaque service producteur a un flux JetStream sur `<service>.>`, avec âge maximal de 7 jours.
- **Rule:** le relais publie chaque événement avec `Nats-Msg-Id` égal à son `id`.
- **Rule:** un consommateur à base écrit l'`id` dans `processed_events`, dans la transaction de son effet. `gateway`, sans base, ne consomme que des événements dont l'effet est idempotent.
- **Rule:** un consommateur durable n'accuse jamais un échec de traitement. Un effet hors base s'écrit dans `pending_effects`, puis se rejoue jusqu'à réussite ([ADR-0005](../../../../adr/ADR-0005-consommateur-sans-perte.md)).
- **Rule:** une requête NATS core prend le sujet `rpc.<service>.<nom>`, hors de tout flux ([ADR-0006](../../../../adr/ADR-0006-sujets-nats-core-hors-des-flux.md)).

### AD-20 — Jeton d'accès EdDSA

- **Binds:** all
- **Prevents:** un service qui lit un pseudo périmé dans le jeton ; une rotation de clé qui déconnecte tout le monde.
- **Rule:** `identity` signe le jeton d'accès en EdDSA (Ed25519) avec un `kid`. Revendications : `iss`, `aud`, `sub`, `sid`, `iat`, `exp`.
- **Rule:** la crate `common` vérifie le jeton contre chaque clé publique de `IDENTITY_JWT_PUBLIC_KEYS`, choisie par `kid`.
- **Rule:** les cookies s'appellent `access_token` (`Path=/`) et `refresh_token` (`Path=/api/identity/sessions`).
- **Why:** `jsonwebtoken` 12.0.0 supporte EdDSA et expose `kid` ([veille](../../../../veille/crates-comptes-et-profils.md)). Tranche la suite d'[ADR-0003](../../../../adr/ADR-0003-jetons-et-session.md).

### AD-21 — Renouvellement avec période de grâce

- **Binds:** E01
- **Prevents:** deux onglets qui se déconnectent en renouvelant ensemble ; un jeton volé réutilisé sans détection.
- **Rule:** `identity` accepte le jeton de renouvellement précédent pendant 30 s après une rotation, et fait alors une nouvelle rotation.
- **Rule:** au-delà de 30 s, `identity` refuse le jeton précédent, supprime la session et publie `identity.session.revoked`.

### AD-22 — Liens d'e-mail à usage unique

- **Binds:** E01
- **Prevents:** un lien rejoué (E01-REQ-23) ; un lien lisible dans la base.
- **Rule:** `identity` tire 32 octets aléatoires, envoie leur base64url et stocke leur SHA-256.
- **Rule:** `identity` consomme un lien par un seul `UPDATE … WHERE used_at IS NULL AND expires_at > now() RETURNING`.
- **Rule:** un nouveau lien d'un but invalide les liens non utilisés du même but et du même compte.
- **Rule:** durées : vérification 24 h, réinitialisation 15 min, changement de mot de passe ou d'e-mail 1 h.

### AD-23 — E-mails par file en base et SMTP

- **Binds:** E01, E08
- **Prevents:** un e-mail perdu après le commit ; un code lié à un fournisseur.
- **Rule:** `identity` écrit chaque e-mail dans `outbound_emails`, dans la transaction de l'action.
- **Rule:** un travailleur de `identity` envoie par SMTP avec `lettre`. Il fait 5 essais au plus, avec un délai croissant.
- **Rule:** en local, la cible SMTP est Mailpit. Sur le serveur, la cible vient de la configuration.

### AD-24 — Réponses sans fuite de compte

- **Binds:** E01
- **Prevents:** une énumération des e-mails inscrits, par la réponse ou par le temps de réponse.
- **Rule:** `POST /accounts`, `POST /verification-emails` et `POST /password-resets` répondent `202` pour une forme valide, sauf `409 username_taken` et `429`.
- **Rule:** `identity` calcule un hachage Argon2id sur chaque branche de l'inscription. `identity` vérifie un hachage factice quand l'identifiant de connexion n'existe pas.
- **Rule:** `identity` répond `403 account_unverified` seulement après un mot de passe juste.

### AD-25 — Limite de débit en mémoire

- **Binds:** E01
- **Prevents:** une attaque par force brute (E01-REQ-11) ; un quota d'e-mails épuisé (E01-REQ-12).
- **Rule:** `identity` limite avec `governor`, en mémoire : 5 connexions par 15 min par identifiant, 20 par 15 min par IP, 3 e-mails par heure par adresse soumise.
- **Rule:** `identity` lit l'IP dans `X-Forwarded-For`, posé par `web` seul. Un refus reçoit `429`, `code` `rate_limited`, et `Retry-After`.
- **Why:** `identity` tourne en une seule instance. Un redémarrage remet les compteurs à zéro : risque accepté.

### AD-26 — Présence effective calculée par `gateway`

- **Binds:** E01, E02, E03, E04
- **Prevents:** une présence calculée dans deux services ; un battement qui inonde le bus ; un état masqué qui fuit.
- **Rule:** `gateway` calcule l'état effectif selon le diagramme de [Component and state flows](#component-and-state-flows). Durée d'inactivité : 5 min.
- **Rule:** `gateway` publie `gateway.presence.changed` seulement quand l'état vu par les autres change.
- **Rule:** `identity` détient l'état choisi. `gateway` le reçoit par `rpc.identity.session.check`, puis par `identity.presence.chosen`. Sans état choisi connu, `gateway` ne publie rien.
- **Rule:** `gateway` vérifie la session par `rpc.identity.session.check` à chaque ouverture de WebSocket.

### AD-27 — Avatar lisible par tout utilisateur connecté

- **Binds:** E01, E02 à E10
- **Prevents:** une URL d'avatar périmée dans une copie de profil ; une clé de `identity` donnée à `core` ; un fichier privé servi comme avatar.
- **Rule:** `media` sert `GET /avatars/{file_id}` à tout porteur d'un jeton d'accès valide, sans billet, pour un fichier de but `avatar` seulement. Tout autre but répond `404`.
- **Rule:** `identity` signe un billet `upload` pour chaque envoi d'avatar. `media` vérifie le billet et le type réel par octets magiques.
- **Why:** un avatar n'est pas privé. Choix du porteur du produit le 2026-12-08. Amende AD-10 : voir [Spine impact and deferred](#spine-impact-and-deferred).

### AD-28 — Export par Object Store, ZIP par `media`

- **Binds:** all
- **Prevents:** un CSV dans un événement ; un appel HTTP entre services ; un fichier stocké hors de `media` ; deux ZIP pour un export.
- **Rule:** chaque service écrit ses parts CSV dans le seau Object Store `export-parts`, puis publie `<service>.export.part_ready`. Il traite une demande par `(export_id, part)`.
- **Rule:** `identity` publie `identity.export.parts_ready` une seule fois, dans la transaction qui passe l'export à `assembling`. `media` assemble le ZIP et le stocke.
- **Rule:** le délai annoncé vaut 72 h. Le ZIP reste téléchargeable 7 jours. Un billet `read` d'export vaut 15 min.
- **Why:** choix du porteur du produit le 2026-12-08 : ZIP et 72 h. Tranche le transport laissé ouvert par AD-11.

## Stack

Dépendances ajoutées par E01, lues par [veille comptes et profils](../../../../veille/crates-comptes-et-profils.md) le 2026-12-08.

**Backend.**

| Name | Version |
|---|---|
| `jsonwebtoken` (feature `rust_crypto`) | 12.0.0 |
| `lettre` (features `tokio1`, `tokio1-rustls`) | 0.11.25 |
| `infer` | 0.22.0 |
| `governor` | 0.10.4 |
| `csv` | 1.4.0 |
| `zip` (synchrone, appelé par `spawn_blocking`) | 9.9.0 |

- `jsonwebtoken` 12.0.0 demande un seul backend : `rust_crypto`, de la même famille qu'`argon2`.
- `tower_governor` 0.8.0 est écarté : un seul mainteneur, rien de publié depuis 2025-08. Un petit middleware appelle `governor`.
- `image` est écarté : `infer` suffit à lire le type réel.

**Client.** Aucune dépendance ajoutée.

- Routeur : un routeur maison sur `URLPattern` natif (Baseline 2025). `@lit-labs/router` reste en 0.1.4 ; `@vaadin/router` 2.0.1 est déprécié.
- Décorateurs Lit : `experimentalDecorators` et `useDefineForClassFields: false`. Vite 8 transpile par Oxc, qui gère ces décorateurs hérités.

## Spine impact and deferred

**Décisions reportées au spine le 2026-12-08.** AD-19, AD-20 et AD-28 lient tous les epics. Le spine les cite dans sa [Capability map](../../../arch-spine-messagerie/arch-spine-messagerie.md#capability-map). AD-27, qui lie E02 à E10, y figure aussi.

**Amendement d'AD-10, appliqué.** AD-10 voulait une URL signée pour l'avatar. AD-27 sert l'avatar à tout utilisateur connecté, sans billet, pour le but `avatar` seulement. AD-10 garde les URL signées pour les fichiers privés : espaces, pièces jointes, export. AD-10 fixe aussi la durée des URL signées à 15 min, et le refus par `media` d'un billet d'envoi déjà servi.

**AD-11.** AD-28 tranche son transport. Le texte d'AD-11 reste juste.

**Contract index du spine, appliqué.** Les lignes de E01 passent à « écrit », chemin `tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml`.

**Explicitly deferred decisions du spine.** Cet arch-epic tranche, et le spine retire : qui voit la présence et son coût (AD-26) ; le routeur du client ; la durée des URL signées. L'open question sur TS 7 reste ouverte (voir [Open questions](#open-questions)).

**Laissé à `bmad-build`.** Structure des modules Rust ; texte des gabarits d'e-mail ; écrans et composants Lit ; image de l'avatar par défaut ; colonnes exactes de chaque CSV d'export ; délais de reprise du travailleur d'e-mails ; valeurs de `.env.example`.

## Open questions

- Service d'e-mail du serveur : Brevo ou Mailjet, en SMTP. Porteur du produit, au premier envoi hors du PC local.
- TS 7 avec `experimentalDecorators` : une seule PR le confirme. La story de démarrage du client le vérifie ; en cas d'échec, elle fixe TypeScript 5.x. `bmad-build`, première story du client.
- Object Store de JetStream dans `async-nats` 0.53.0 : support lu de mémoire, non vérifié par veille. La story du relais d'outbox le vérifie ; en cas d'échec, Winston revoit AD-28.
