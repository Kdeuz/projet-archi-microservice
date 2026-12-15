---
title: "Droits et modération manuelle — Arch-epic de E05"
template: arch-epic
label: "Epic Technical Design"
version: 1.1.0
category: delivery
status: final
created: "2026-12-14"
updated: "2026-12-15"
companions:
  - contract.yaml
sources:
  - docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/epic-droits-et-moderation-manuelle.md
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml
  - docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md
  - docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml
  - "arch-epic de E09, branche origin/docs/arch-epic-moderation-automatique (commit 456bed4), section Story seam contracts"
  - "code : services/core, crates/common (commit 48c904d)"
  - "réponses du porteur du produit (session du 2026-12-14)"
  - docs/adr/ADR-0007-rang-plancher-des-droits-en-propre.md
---

# Droits et modération manuelle — Arch-epic de E05

## Table of Contents

- [Context and inherited spine](#context-and-inherited-spine) : ticket, capacités, OKR, invariants, décisions héritées, attentes de E09.
- [Codebase grounding](#codebase-grounding) : contrôles d'admin et de propriétaire, fonction d'entrée, retrait, audit, porte.
- [Story seam contracts](#story-seam-contracts) : droits, rôles, salons privés, sanctions, signalement, alertes, journal ; détail dans `contract.yaml`.
- [Data schema and migrations](#data-schema-and-migrations) : `roles`, `member_roles`, `channel_roles`, `bans`, `moderation_alerts`, `alert_reports`, ordre des migrations.
- [Component and state flows](#component-and-state-flows) : calcul des droits, hiérarchie, salon privé, sanctions, vie d'une alerte, tests de couture.
- [Invariants and decisions](#invariants-and-decisions) : décisions `AD-58` à `AD-66`, vérification contre OKR et invariants.
- [Stack](#stack) : aucun ajout.
- [Spine impact and deferred](#spine-impact-and-deferred) : Contract index, Capability map, amendements de E03 et E04, collision des `AD-n` de E09, choix laissés à `bmad-build`.
- [Open questions](#open-questions) : questions restantes et leur propriétaire.

## Context and inherited spine

Ticket : [epic Droits et modération manuelle](../epic-droits-et-moderation-manuelle.md). Aucun `prd-epic`. Spine parent : [arch-spine de l'initiative](../../../arch-spine-messagerie/arch-spine-messagerie.md). Le ticket n'est pas encore affiné : aucune exigence `E05-REQ-xx` n'existe. Ce document cite les capacités, les invariants et le « Done when » du ticket.

- Capacités : rôles et droits (CAP-6) ; modération manuelle : sanctions, signalement, journal d'audit (CAP-7).
- OKR : alertes confirmées (OKR-4), Passable ≥ 60 %, Bon ≥ 80 % ; délai d'exposition (OKR-5), Passable ≤ 10 s, Bon ≤ 1 s au p95. Les deux se lisent au journal d'audit après la mise en service de E09. E05 fournit les données ; E09 produit les alertes du classifieur et les masquages.
- OKR hérités par le chemin d'envoi : latence de livraison (OKR-1), Passable ≤ 1 s, Bon ≤ 300 ms au p95. E05 ajoute deux contrôles à l'envoi et un filtre aux destinataires d'un salon privé.
- Invariants : autorisation côté backend (INV-1), lecture réservée (INV-2), bannissement (INV-6), suppression et retrait effectifs (INV-7), journal d'audit (INV-8).
- Décisions du spine qui lient E05 : AD-1 à AD-4, AD-6, AD-7, AD-11, AD-15, AD-17, AD-18 ; `core` seul décide un droit (AD-3) ; séquence par conversation (AD-5) ; porte de modération (AD-8) ; copie des profils (AD-12) ; audit dans la transaction (AD-14).
- De E02 : resynchronisation (AD-29), livraison directe (AD-30), signaux filtrés par `core` (AD-32), compte supprimé anonymisé (AD-34).
- De E03 : Espace et Membre génériques (AD-37), accès par l'appartenance (AD-38), verrou d'espace (AD-39), un admin par groupe (AD-40), retrait par l'état `removed` (AD-41), journal d'audit (AD-42).
- De E04 : propriétaire du serveur (AD-46), salons et catégories (AD-47), liens d'invitation (AD-48), porte vide (AD-49), signaux dans un serveur (AD-50), taille d'un serveur (AD-51).
- Règles du porteur du produit du 2026-12-14 : rôles dans les serveurs, droits en propre dans les groupes ; salons privés réservés à des rôles ; hiérarchie par position de rôle ; un signalement ouvre une alerte et ne masque rien ; muet de 5 min à 7 j, qui coupe l'écriture seule.
- Hors périmètre : alertes ouvertes par le classifieur, états `pending` et `in_review`, réglage des classes refusées (E09) ; usage du droit de gérer les webhooks (E10).

**Attentes de E09 envers E05.** L'arch-epic de E09 vit sur la branche `docs/arch-epic-moderation-automatique`, non fusionnée. Sa section « Story seam contracts » demande à E05 : une fonction qui ouvre une alerte dans la transaction de l'appelant ; une fonction qui rattache un score tardif à une alerte `no_verdict` ; une lecture de l'alerte réservée au droit de modération ; deux décisions, confirmer et rejeter ; la `reason` de l'alerte au journal. E05 fournit les cinq (AD-63).

## Codebase grounding

`core` décide aujourd'hui chaque action privilégiée par deux identités fixes : l'admin du groupe et le propriétaire du serveur.

| Élément existant | Fichier | État au commit `48c904d` |
|---|---|---|
| Contrôle d'admin | `services/core/src/spaces.rs` (`require_admin`) | lit `groups.admin_id` ; sert réglages, images, `add_policy`, exclusion, retrait, pseudo |
| Contrôle de propriétaire | `spaces.rs` (`require_owner`, `require_manager`) | lit `servers.owner_id` ; sert réglages, organisation, transfert, suppression, pseudo d'autrui |
| Ajout d'un membre | `services/core/src/members.rs` (`add_member`) | serveur : tout membre ; groupe : `add_policy` |
| Fonction d'entrée d'un serveur | `members.rs` (`join_server`) | plafonds seuls ; E05 y ajoute le refus d'un banni (AD-48) |
| Exclusion | `members.rs` (`exclude`) | groupe : admin ; serveur : `403 permission_denied` ; `member.left` puis `space.removed` ; audit `member.excluded` |
| Liens d'invitation | `services/core/src/invites.rs` (`create_invite`, `accept`) | création : tout membre ; acceptation par `join_server` |
| Accès à une conversation | `services/core/src/conversations.rs` (`Access::of`, `Scope::Channel`) | salon : appartenance au serveur seule |
| Destinataires | `conversations.rs` (`recipients`) | tous les membres de l'espace |
| Retrait d'un message | `services/core/src/messages.rs` (`remove`) | groupe : admin ; salon : `403` ; contenu `null`, `seq` avancé, audit dans la transaction |
| Porte de modération | `services/core/src/moderation.rs` (`ModerationGate::gate`) | rend `Deliver`, appelée par `deliver` pour `Scope::Channel` |
| Saisie | `services/core/src/signals.rs` (`deliver_typing`) | destinataires par `Access::of` |
| Organisation d'un serveur | `services/core/src/servers.rs` (`layout_json`, `list_channels`) | même organisation pour chaque membre |
| Journal d'audit | `services/core/src/audit.rs` (`record`, `pseudonymize`) | `actor_kind = 'user'`, `details = {}` ; aucune lecture |
| Schéma | `services/core/migrations/0013_audit_log.sql` à `0019_audit_log_owner.sql` | `audit_log` en ajout seul par déclencheur ; quatre actions |
| Codes d'erreur | `crates/common/src/error.rs` (`ProblemCode`) | `PermissionDenied`, `MessageRemoved`, `MessageDeleted` déjà là |

Constats :

- Aucune table Rôle, Droit, Bannissement ou Alerte n'existe.
- `Access::of` et `recipients` sont les deux seuls points qui décident l'accès et les destinataires d'un salon. Un salon privé se branche sur ces deux fonctions.
- La suppression d'un espace emporte `members` en cascade. Un rattachement de rôle qui référence `members` suit donc la même cascade.
- Le relais de livraison prend déjà `space.removed` comme dernière trame d'un membre exclu (AD-3).

## Story seam contracts

Le contrat lisible par machine est [contract.yaml](contract.yaml). Il fixe droits, routes, corps, codes d'erreur, trames et l'interface interne offerte à E09. Cette section résume ce que plusieurs stories ou epics partagent.

**Droits** (`permission`). Huit droits élémentaires. Le PRD en nomme six ; E05 ajoute `kick_members` et `view_audit_log`, que le ticket exige.

| Droit | Action ouverte | Serveur | Groupe |
|---|---|---|---|
| `invite_members` | créer un lien d'invitation ; ajouter un ami | oui | oui |
| `mute_members` | rendre muet, lever le muet | oui | oui |
| `kick_members` | exclure | oui | oui |
| `ban_members` | bannir, lever un bannissement, lister les bannis | oui | oui |
| `manage_messages` | retirer un message ; lire et traiter les alertes | oui | oui |
| `view_audit_log` | lire le journal d'audit | oui | oui |
| `manage_roles` | créer, régler, supprimer et attribuer les rôles ; accorder un droit en propre | oui | non : l'admin seul accorde |
| `manage_webhooks` | gérer les webhooks (E10) | oui | non |

Le propriétaire d'un serveur et l'admin d'un groupe détiennent chaque droit de leur espace. Les actions de AD-46 et AD-40 restent les leurs : réglages, organisation, salons privés, transfert, suppression, ordre des rôles.

**API HTTP de `core`, ajouts** (préfixe `/api/core`).

| Route | Rôle | Règle |
|---|---|---|
| `GET`, `POST /servers/{id}/roles` | Liste ; crée un rôle | `manage_roles`, AD-59 |
| `PATCH`, `DELETE /servers/{id}/roles/{role_id}` | Règle nom et droits ; supprime | `manage_roles` et hiérarchie, AD-59 |
| `PUT /servers/{id}/roles/order` | Ordre complet des rôles | propriétaire, AD-59 |
| `PATCH /servers/{id}/default-permissions` | Droits de chaque membre | propriétaire, AD-58 |
| `PUT /spaces/{id}/members/{user_id}/roles` | Rôles d'un membre | `manage_roles` et hiérarchie, AD-59 |
| `PUT /spaces/{id}/members/{user_id}/permissions` | Droits en propre d'un membre | serveur : `manage_roles` ; groupe : admin ; AD-58 |
| `PUT /servers/{id}/channels/{conversation_id}/access` | Rend un salon privé à des rôles, ou public | propriétaire, AD-60 |
| `PUT`, `DELETE /spaces/{id}/members/{user_id}/mute` | Rend muet ; lève le muet | `mute_members` et hiérarchie, AD-61 |
| `DELETE /spaces/{id}/members/{user_id}` | Exclut (route de E03, ouverte par un droit) | `kick_members` et hiérarchie, AD-61 |
| `GET /spaces/{id}/bans`, `PUT`, `DELETE /spaces/{id}/bans/{user_id}` | Liste ; bannit ; lève | `ban_members` et hiérarchie, AD-61 |
| `POST /conversations/{id}/messages/{message_id}/reports` | Signale un message | tout membre qui lit le message, AD-62 |
| `GET /spaces/{id}/alerts`, `GET /spaces/{id}/alerts/{alert_id}` | Alertes et contenu du message | `manage_messages` et accès au salon, AD-63 |
| `POST /spaces/{id}/alerts/{alert_id}/confirm`, `…/reject` | Décision du modérateur | `manage_messages` et accès au salon, AD-63 |
| `GET /spaces/{id}/audit-log` | Journal d'audit, page par page | `view_audit_log`, AD-64 |

`POST …/removal` (E03) s'ouvre au droit `manage_messages`, dans un groupe comme dans un salon.

**Refus.** Un non-membre reçoit `404 not_found` avant tout autre contrôle (INV-2). Un membre sans le droit, ou sous la hiérarchie de sa cible, reçoit `403 permission_denied`. Un membre muet qui écrit reçoit `403 member_muted`, avec `muted_until`. Un banni qui entre reçoit `403 banned`. Un salon privé hors d'accès répond `404`, comme un salon inexistant.

**Trames WebSocket.** `server.roles.updated` porte la liste complète des rôles. `alert.updated` porte une alerte, vers les modérateurs qui la lisent. `server.layout.updated` devient propre à chaque membre : il ne contient que les salons que ce membre lit. `space.updated` porte les droits effectifs de l'appelant. `member.updated` porte `role_ids` et `muted_until`.

**Interface interne offerte à E09** (module `alerts` de `core`, AD-63) : `open`, `attach_late_score`, `confirm`, `reject`. Les signatures et la règle de chaque fonction sont dans `contract.yaml` (`internal`).

**Parts d'export de `core`.** `core.memberships` gagne les rôles et `muted_until`. Nouvelle part `core.reports` : signalements faits par l'utilisateur.

## Data schema and migrations

Base `core`, migrations dans `services/core/migrations/`. La dernière migration est `0019_audit_log_owner`.

```mermaid
erDiagram
  SPACES ||--o{ ROLES : "définit (serveur)"
  SERVERS ||--|| SPACES : "default_permissions"
  MEMBERS ||--o{ MEMBER_ROLES : "porte"
  ROLES ||--o{ MEMBER_ROLES : "attribué"
  CHANNELS ||--o{ CHANNEL_ROLES : "réservé à"
  ROLES ||--o{ CHANNEL_ROLES : "ouvre"
  SPACES ||--o{ BANS : "refuse"
  SPACES ||--o{ MODERATION_ALERTS : "ouvre"
  MODERATION_ALERTS ||--o{ ALERT_REPORTS : "regroupe"
  ROLES {
    uuid id PK
    uuid space_id FK
    text name
    int position "1 à n, unique par serveur"
    text_array permissions
  }
  MEMBER_ROLES {
    uuid space_id PK
    uuid user_id PK
    uuid role_id PK
  }
  CHANNEL_ROLES {
    uuid conversation_id PK
    uuid role_id PK
  }
  BANS {
    uuid space_id PK
    uuid user_id PK
    timestamptz created_at
  }
  MODERATION_ALERTS {
    uuid id PK
    uuid space_id FK
    uuid conversation_id
    uuid message_id
    text source "report, classifier"
    text reason "report, score, no_verdict"
    text status "open, confirmed, rejected"
    timestamptz opened_at
    timestamptz decided_at
    uuid decided_by "sans clé étrangère ; null : compte supprimé"
    text_array classes "E09"
    real max_score "E09"
    text model_version "E09"
  }
  ALERT_REPORTS {
    uuid alert_id PK
    uuid reporter_id PK
    timestamptz created_at
  }
```

- `servers.default_permissions text[] NOT NULL DEFAULT '{invite_members}'` : droits de chaque membre du serveur. La valeur par défaut garde la règle de E04 : tout membre crée un lien et ajoute un ami.
- `members.permissions text[] NOT NULL DEFAULT '{}'` : droits en propre.
- `members.muted_until timestamptz` : `null` ou passé, le membre écrit. Aucun travail de fond n'efface la valeur.
- `channels.private boolean NOT NULL DEFAULT false`.
- `roles.space_id` référence `spaces` avec `ON DELETE CASCADE`. `UNIQUE (space_id, position)`, `DEFERRABLE INITIALLY DEFERRED` pour la réécriture de l'ordre.
- `member_roles (space_id, user_id)` référence `members` avec `ON DELETE CASCADE` ; `role_id` référence `roles` avec `ON DELETE CASCADE`. Un départ, une exclusion ou un bannissement retire donc les rôles.
- `channel_roles.conversation_id` référence `channels` et `role_id` référence `roles`, tous deux avec `ON DELETE CASCADE`. Un salon privé sans rôle n'est lu que par le propriétaire.
- `bans.space_id` référence `spaces` avec `ON DELETE CASCADE`. `bans.user_id` n'a aucune clé étrangère : la copie de profil est hors de cette table.
- `moderation_alerts.space_id` référence `spaces` avec `ON DELETE CASCADE`. `message_id` référence `messages` avec `ON DELETE CASCADE` : un salon supprimé emporte ses alertes. Index unique partiel `(message_id) WHERE status = 'open'` : une seule alerte ouverte par message. Index `(space_id, status, opened_at)`.
- Colonnes réservées à E09, créées par E05 pour que la table ne change plus : `classes text[] NOT NULL DEFAULT '{}'`, `max_score real`, `model_version text`.
- `alert_reports.alert_id` référence `moderation_alerts` avec `ON DELETE CASCADE`.
- `CHECK` sur chaque `text[]` de droits : chaque valeur appartient à la liste des huit droits. `CHECK` sur `source`, `reason`, `status` ; `reason = 'report'` ssi `source = 'report'`.
- `audit_log.action` gagne les actions de E05 (AD-64), migration par migration.

**Ordre des migrations.**

| Migration | Contenu |
|---|---|
| `0020_roles` | `servers.default_permissions`, `members.permissions`, tables `roles` et `member_roles` ; actions `role.*`, `roles.reordered`, `member.roles_changed`, `member.permissions_changed`, `server.permissions_changed` |
| `0021_private_channels` | `channels.private`, table `channel_roles` ; action `channel.access_changed` |
| `0022_sanctions` | `members.muted_until`, table `bans` ; actions `member.muted`, `member.unmuted`, `member.banned`, `member.unbanned` |
| `0023_moderation_alerts` | tables `moderation_alerts` et `alert_reports`, leurs index ; actions `alert.confirmed`, `alert.rejected` |

Chaque story ajoute la migration de son schéma, dans cet ordre. Chaque migration réécrit `audit_log_action_check` (`DROP` puis `ADD`) avec les actions que sa story écrit : une action n'entre pas au journal avant sa migration. Aucune donnée à migrer : chaque ligne existante reste valide, et la valeur par défaut de `default_permissions` reprend la règle de E04. Retour arrière : une migration corrective en avant. E09 ajoute ses migrations après `0023`.

## Component and state flows

**Calcul des droits.** Une fonction de `core`, `permissions::effective(conn, space_id, user)`, rend les droits, le rang et le statut de sommet d'un membre. Chaque route privilégiée l'appelle sous le verrou d'espace qu'elle tient déjà (AD-39).

```mermaid
flowchart TD
  A[membre de l'espace ?] -- non --> N[404 not_found]
  A -- oui --> K{genre}
  K -- serveur --> O{propriétaire ?}
  O -- oui --> T[tous les droits, rang sommet]
  O -- non --> S[default_permissions ∪ droits des rôles ∪ droits en propre ; rang = max des positions de ses rôles, plus 1 ; sans rôle, 1 avec un droit en propre, 0 sinon]
  K -- groupe --> G{admin ?}
  G -- oui --> T
  G -- non --> H[droits en propre, plus invite_members si add_policy = all_members ; rang 1 avec un droit en propre, 0 sinon]
```

**Hiérarchie** (AD-59). Un acteur agit sur un membre cible si l'acteur est au sommet, ou si son rang dépasse strictement celui de la cible. La cible au sommet n'est jamais atteinte. La règle vaut pour le muet, l'exclusion, le bannissement, les rôles et les droits en propre de la cible. Le rang d'un rôle vaut sa position plus 1. Un acteur règle, attribue ou supprime un rôle de rang strictement inférieur au sien. Un acteur n'accorde que des droits qu'il détient.

**Salon privé** (AD-60).

```mermaid
sequenceDiagram
  participant A as Client de A
  participant CO as core
  participant N as nats
  A->>CO: POST /conversations/{id}/messages (salon privé)
  CO->>CO: Access::of : membre du serveur, puis lecture du salon, sinon 404
  CO->>CO: spaces FOR SHARE ; muted_until passé, sinon 403 member_muted
  CO->>CO: seq + 1, INSERT, recipients filtrés par channel_roles, commit
  CO-->>A: 201 message
  CO->>CO: moderation_gate
  CO->>N: delivery.<user_id> par membre qui lit le salon
```

- `Access::of` refuse un salon privé hors d'accès par `404`. Historique, `/changes`, saisie, position de lecture et signalement passent par `Access::of` : ils suivent la même règle sans code de plus.
- `recipients` filtre un salon privé par une jointure sur `member_roles` et `channel_roles`, plus le propriétaire. Un salon public garde la requête de E04.
- Un changement de rôle, d'attribution, d'accès d'un salon ou de `default_permissions` peut changer les salons d'un membre. Après le commit, `core` livre à chaque membre `server.layout.updated` avec son organisation filtrée, et `space.updated` avec ses droits effectifs.
- Un membre qui perd l'accès d'un salon reçoit la nouvelle organisation sans ce salon. Le client efface le salon et ses messages (règle client de E04). Un message commité avant le changement peut encore l'atteindre : AD-39 vaut pour la livraison qui suit.

**Sanctions** (AD-61).

```mermaid
stateDiagram-v2
  [*] --> membre
  membre --> muet : PUT …/mute (5 min à 7 j)
  muet --> membre : échéance, ou DELETE …/mute
  membre --> [*] : exclusion, départ
  muet --> [*] : exclusion, départ
  membre --> banni : PUT …/bans/{user_id}
  muet --> banni : PUT …/bans/{user_id}
  banni --> [*] : DELETE …/bans/{user_id}, le compte n'est plus membre
```

- Muet : une transaction. `spaces` en `FOR UPDATE`, droit et hiérarchie, `muted_until = now() + durée`, audit `member.muted`. Après le commit, `member.updated` part vers chaque membre. Un nouveau muet remplace l'échéance en cours.
- Envoi et édition lisent `muted_until` dans la transaction qui tient `spaces` en `FOR SHARE`, que le muet prend en `FOR UPDATE` : un muet commité avant l'envoi le refuse. Le contrôle suit l'appartenance et précède la clé d'idempotence. La saisie d'un muet est écartée sans réponse.
- Exclusion : le chemin de E03 (`exclude`), ouvert par `kick_members` et la hiérarchie, dans un serveur comme dans un groupe.
- Bannissement : une transaction. `spaces` en `FOR UPDATE`, droit et hiérarchie, `INSERT bans`, retrait du membre par le chemin d'exclusion s'il est membre, audit `member.banned`. Après le commit : `member.left` aux restants, puis `space.removed` au banni comme dernière trame (AD-3).
- Un banni qui n'est plus membre ne se cible que par son `user_id`. `PUT …/bans/{user_id}` accepte un ancien membre ou un utilisateur inconnu de l'espace et répond `204` : la ligne suffit à refuser son entrée. `404` ne vaut que pour un appelant non membre.
- La fonction d'entrée d'un serveur (`join_server`) et l'ajout d'un membre à un groupe lisent `bans` sous le verrou d'espace, après le contrôle d'appartenance et avant les plafonds. L'acceptation d'un lien suit l'ordre : appartenance (`200`), bannissement (`403 banned`), validité du lien (`410`), plafonds (`409`).

**Vie d'une alerte** (AD-62, AD-63).

```mermaid
stateDiagram-v2
  [*] --> open : signalement d'un membre (E05), ou classifieur (E09)
  open --> open : autre signalement, reporter ajouté
  open --> confirmed : un modérateur confirme
  open --> rejected : un modérateur rejette
  confirmed --> [*]
  rejected --> [*]
```

- Signalement : une transaction. Accès au message par `Access::of`, puis `spaces` en `FOR SHARE`. Un message `deleted` ou `removed` répond `409`. `core` cherche l'alerte ouverte du message en `FOR UPDATE`, sinon l'insère, puis ajoute la ligne `alert_reports`. Un second signalement du même membre rend `200`, sans écriture. Après le commit, `alert.updated` part vers chaque modérateur qui lit le salon.
- Deux signalements concurrents d'un message sans alerte : l'index unique partiel en rejette un ; `core` reprend la transaction une fois et rattache le reporter à l'alerte créée.
- Confirmer : une transaction. `spaces` en `FOR UPDATE`, alerte en `FOR UPDATE`, `409 alert_closed` si elle n'est plus ouverte. Si le message est `sent`, `edited` ou `in_review` (E09), `core` le retire par la fonction de AD-41 et écrit `message.removed`. `core` passe l'alerte en `confirmed` et écrit `alert.confirmed`. Après le commit : `message.updated` aux destinataires du salon, `alert.updated` aux modérateurs.
- Rejeter : même transaction, sans retrait. En E05 le message ne change pas. E09 y remet un message `in_review` dans son état d'avant. `core` écrit `alert.rejected`.
- Un message supprimé par son auteur garde son alerte ouverte. Confirmer ferme l'alerte sans toucher le message.
- Un signalement ne masque rien : le message reste visible jusqu'à la décision.

**Lecture du journal d'audit** (AD-64). `GET /spaces/{id}/audit-log?before=<id>&limit=<n>` rend les lignes de l'espace, de la plus récente à la plus ancienne, triées par `(created_at, id)` ; `before` désigne une ligne dont `core` lit le couple, et l'index `(space_id, created_at)` de `0013` sert le tri ; 50 par défaut et 100 au plus. `core` joint `profile_copies` pour rendre le pseudo de l'acteur et de la cible au moment de la lecture ; il ne stocke aucun nom.

**Suppression d'un compte** (consommateur `identity.user.deleted`, ajouts à AD-34 et AD-39). Rôles et droits en propre du compte partent avec ses lignes `members`. `core` efface ses lignes `bans` et `alert_reports`, et met `moderation_alerts.decided_by` à `null`. L'ordre des verrous reste celui de E03.

**Tests de couture.** Tests d'intégration par `#[sqlx::test]` :

- membre sans `manage_roles` qui crée un rôle : `403 permission_denied` ;
- serveur : modérateur de rang 2 qui exclut, rend muet ou bannit un membre de rang 2 ou plus : `403` ; un membre de rang 1 : `204` ; membre sans rôle avec `kick_members` en propre qui exclut un membre de rang 0 : `204` ;
- groupe : membre de rang 1 qui exclut un autre membre de rang 1 : `403` ;
- modérateur qui décide l'alerte de son propre message : `422 cannot_target_self` ; alerte d'un groupe lue par un détenteur de `manage_messages` ;
- modérateur qui accorde un droit qu'il ne détient pas : `403` ;
- propriétaire et admin de groupe ciblés par toute sanction : `403` ;
- `PUT /roles/order` incomplet : `409 roles_outdated`, aucune position changée ;
- membre sans rôle du salon privé : `404` sur l'historique, `/changes`, l'envoi et le signalement ; aucune `delivery` de ce salon ; organisation reçue sans ce salon ;
- retrait d'un rôle qui ouvrait un salon : le membre reçoit `server.layout.updated` sans ce salon ;
- muet qui envoie ou édite : `403 member_muted` ; après l'échéance : `201` ; muet qui supprime son message : `204` ;
- banni qui accepte un lien valide : `403 banned`, `uses` inchangé ; banni ajouté par un ami : `403 banned` ;
- bannissement d'un membre connecté : `space.removed` est sa dernière trame ; le message suivant du salon ne lui est pas livré (AD-3) ;
- deux signalements concurrents d'un message : une seule alerte ouverte, deux reporters ;
- confirmation d'une alerte : message `removed`, contenu `null`, lignes `message.removed` et `alert.confirmed` dans la même transaction ;
- double confirmation concurrente : un `204`, un `409 alert_closed` ;
- membre sans `manage_messages` qui lit une alerte : `403` ; modérateur sans accès au salon privé : `404` ;
- `GET /audit-log` sans `view_audit_log` : `403` ; avec : lignes ordonnées, aucun texte de message ;
- suppression du compte d'un modérateur : `decided_by` à `null`, aucun identifiant du compte dans `audit_log`, `bans` ou `alert_reports`.

## Invariants and decisions

Numérotation : les `AD-n` de E05 commencent à `AD-58`. L'arch-epic de E04 s'arrête à `AD-51`. L'arch-epic de E09, non fusionné, réserve `AD-46` à `AD-57` et entre en collision avec E04 (voir [Spine impact and deferred](#spine-impact-and-deferred)).

### AD-58 — Droits élémentaires et droits effectifs

- **Binds:** E05, E06, E08, E09, E10
- **Prevents:** un droit vérifié par un identifiant de rôle codé en dur ; deux listes de droits ; une action privilégiée ouverte par l'identité de l'admin seule.
- **Rule:** `core` connaît huit droits : `invite_members`, `mute_members`, `kick_members`, `ban_members`, `manage_messages`, `view_audit_log`, `manage_roles`, `manage_webhooks`.
- **Rule:** dans un serveur, les droits effectifs d'un membre sont l'union de `servers.default_permissions`, des droits de ses rôles et de ses droits en propre.
- **Rule:** dans un groupe, les droits effectifs d'un membre sont ses droits en propre, plus `invite_members` si `add_policy = all_members`.
- **Rule:** le propriétaire d'un serveur et l'admin d'un groupe détiennent chaque droit.
- **Rule:** `manage_roles` et `manage_webhooks` ne s'accordent pas dans un groupe. Seul l'admin accorde un droit en propre dans un groupe.
- **Rule:** chaque route privilégiée appelle `permissions::effective` sous le verrou d'espace de son action.
- **Rule:** un epic qui ajoute un droit l'ajoute à la liste et au `CHECK` par migration.
- **Why:** choix du porteur du produit du 2026-12-14 : rôles dans les serveurs, droits en propre dans les groupes. Amende AD-40 et AD-46.

### AD-59 — Rôles et hiérarchie par position

- **Binds:** E05, E10
- **Prevents:** un modérateur qui sanctionne son supérieur ; un membre qui s'accorde un droit qu'on ne lui a pas donné ; deux ordres des rôles.
- **Rule:** un rôle appartient à un serveur. Sa position va de 1 à n, unique dans le serveur ; un nouveau rôle prend la position 1 et décale les autres.
- **Rule:** le rang d'un rôle vaut sa position plus 1. Le rang d'un membre de serveur est le plus haut rang de ses rôles. Sans rôle, il vaut 1 avec un droit en propre, 0 sinon. Les droits en propre restent ainsi sous tous les rôles, et une création ou une suppression de rôle ne change aucune comparaison entre membres ([ADR-0007](../../../../adr/ADR-0007-rang-plancher-des-droits-en-propre.md)). Le propriétaire est au sommet.
- **Rule:** les droits de `default_permissions` ne donnent aucun rang : un droit de sanction accordé à tous n'agit que pour un membre de rang 1 ou plus.
- **Rule:** le rang d'un membre de groupe vaut 1 s'il a un droit en propre, 0 sinon. L'admin est au sommet.
- **Rule:** un acteur agit sur un membre si l'acteur est au sommet, ou si son rang dépasse strictement celui du membre.
- **Rule:** un acteur règle, attribue ou supprime un rôle de rang strictement inférieur au sien.
- **Rule:** un acteur n'accorde, à un rôle ou à un membre, que des droits qu'il détient.
- **Rule:** seul le propriétaire réécrit l'ordre des rôles. Une liste qui ne contient pas exactement les rôles courants répond `409 roles_outdated`.
- **Rule:** un serveur compte 50 rôles au plus ; au-delà, `409 roles_full`.
- **Why:** choix du porteur du produit du 2026-12-14. Le rang de groupe vient de ce choix : un groupe n'a aucun rôle. Le plancher des droits en propre vient de [ADR-0007](../../../../adr/ADR-0007-rang-plancher-des-droits-en-propre.md), choix du 2026-12-15.

### AD-60 — Salons privés réservés à des rôles

- **Binds:** E05, E06, E07, E08, E10
- **Prevents:** un message de salon privé livré, cherché ou notifié à un membre sans accès (INV-2) ; deux règles d'accès à un salon.
- **Rule:** un salon public est lu et écrit par chaque membre du serveur. Un salon privé est lu et écrit par le propriétaire et par chaque membre qui porte un rôle de `channel_roles`.
- **Rule:** un salon privé n'a qu'un niveau d'accès : lire et écrire.
- **Rule:** `Access::of` décide l'accès d'un salon. `recipients` filtre les destinataires par la même règle. Aucun autre code ne décide l'accès d'un salon.
- **Rule:** un membre sans accès reçoit `404` sur toute route du salon, comme pour un salon inexistant.
- **Rule:** `core` livre `server.layout.updated` à chaque membre, avec les seuls salons qu'il lit.
- **Rule:** seul le propriétaire rend un salon privé ou public et choisit ses rôles.
- **Rule:** un modérateur ne lit l'alerte d'un message que s'il lit le salon de ce message.
- **Rule:** E06 (réactions, fils), E07 (pièces jointes), E08 (recherche, notifications) et E10 (webhooks) passent par `Access::of` et `recipients`.
- **Why:** choix du porteur du produit du 2026-12-14. AD-47 annonçait les droits par salon en E05.

### AD-61 — Sanctions : muet, exclusion, bannissement

- **Binds:** E03, E04, E05, E06
- **Prevents:** un banni qui revient (INV-6) ; un membre exclu qui reçoit encore une livraison (AD-3) ; un muet qui écrit ; une échéance qui exige un travail de fond.
- **Rule:** un modérateur rend un membre muet pour 5 min, 1 h, 6 h, 1 j ou 7 j. Toute autre durée répond `422 validation_failed`.
- **Rule:** un membre muet lit ; il ne crée et n'édite aucun message : `403 member_muted`. `core` écarte sa saisie.
- **Rule:** `core` compare `muted_until` à l'horloge de la base à chaque écriture. Aucun travail de fond n'efface l'échéance.
- **Rule:** l'exclusion retire le membre ; il peut revenir par un lien ou un ajout.
- **Rule:** le bannissement retire le membre s'il l'est, puis refuse chaque entrée : `403 banned`.
- **Rule:** la fonction d'entrée d'un serveur et l'ajout à un groupe lisent `bans` après l'appartenance et avant les plafonds.
- **Rule:** après une exclusion ou un bannissement, `core` livre `member.left` aux restants et `space.removed` au membre, puis aucune autre livraison de l'espace.
- **Rule:** les messages d'un membre sanctionné restent dans l'espace.
- **Rule:** E06 décide si un muet réagit à un message.
- **Why:** choix du porteur du produit du 2026-12-14 pour les durées et l'effet du muet. Applique AD-3 et INV-6.

### AD-62 — Signalement d'un message

- **Binds:** E05, E09
- **Prevents:** un membre qui masque un message par un signalement ; une pile d'alertes pour un seul message ; un signalement d'un message illisible.
- **Rule:** tout membre qui lit un message d'un groupe ou d'un salon le signale. Un MP ne se signale pas.
- **Rule:** un membre ne signale pas son propre message : `422 cannot_target_self`. Un message `deleted` ou `removed` répond `409`.
- **Rule:** un message a au plus une alerte ouverte. Un signalement rattache son auteur à l'alerte ouverte, sinon `core` en ouvre une.
- **Rule:** un signalement ne change pas l'état du message.
- **Rule:** un signalement n'entre pas au journal d'audit : ce n'est pas une action de modération. `alert_reports` en garde la trace.
- **Rule:** le journal et la lecture des alertes ne montrent jamais l'identité d'un reporter à un modérateur ; ils montrent leur nombre.
- **Why:** choix du porteur du produit du 2026-12-14 : alerte seule, aucun masquage.

### AD-63 — Alertes de modération et interface pour E09

- **Binds:** E05, E09
- **Prevents:** deux tables d'alertes ; un contenu `in_review` lu par un membre sans droit (INV-2) ; une décision sans trace (INV-8) ; une décision prise deux fois.
- **Rule:** `core` range chaque alerte dans `moderation_alerts`, avec `source` (`report`, `classifier`) et `reason` (`report`, `score`, `no_verdict`).
- **Rule:** le module `alerts` de `core` expose `open`, `attach_late_score`, `confirm` et `reject`. Chaque fonction travaille dans la transaction de l'appelant.
- **Rule:** seul un détenteur de `manage_messages` qui lit le salon lit une alerte et le contenu de son message. Dans un groupe, chaque détenteur de `manage_messages`, admin compris, lit les alertes du groupe.
- **Rule:** un modérateur ne décide pas l'alerte de son propre message : `422 cannot_target_self`.
- **Rule:** confirmer retire un message `sent`, `edited` ou `in_review` par la fonction de AD-41. Le message d'un autre état ne change pas.
- **Rule:** rejeter ne change pas un message `sent` ou `edited`. E09 remet un message `in_review` dans son état d'avant.
- **Rule:** une décision sur une alerte fermée répond `409 alert_closed`.
- **Rule:** `core` écrit `alert.confirmed` ou `alert.rejected` dans la transaction de la décision, avec `alert_id`, `source`, `reason` et `opened_at` dans `details`.
- **Rule:** `core` livre `alert.updated` aux détenteurs de `manage_messages` qui lisent le salon, après chaque ouverture, signalement et décision.
- **Why:** attentes de l'arch-epic de E09. OKR-4 ne compte que `reason = score` (AD-56 de E09).

### AD-64 — Journal d'audit étendu et lisible

- **Binds:** E05, E09
- **Prevents:** une action de modération sans trace (INV-8) ; un journal lu sans droit ; un nom stocké dans le journal.
- **Rule:** `core` ajoute au journal : `member.muted`, `member.unmuted`, `member.banned`, `member.unbanned`, `member.roles_changed`, `member.permissions_changed`, `role.created`, `role.updated`, `role.deleted`, `roles.reordered`, `channel.access_changed`, `server.permissions_changed`, `alert.confirmed`, `alert.rejected`.
- **Rule:** `member.excluded` et `message.removed` couvrent aussi les serveurs et les décisions par droit.
- **Rule:** `details` porte des identifiants de rôle, des noms de droit, une durée, `alert_id`, `source`, `reason` et `opened_at`. `details` ne porte jamais de texte de message, de nom ni d'identifiant d'utilisateur (AD-42).
- **Rule:** `GET /spaces/{id}/audit-log` rend les lignes aux détenteurs de `view_audit_log`, page par page, avec le pseudo courant lu dans `profile_copies`.
- **Rule:** la lecture du journal d'un groupe vaut pour l'admin et les détenteurs de `view_audit_log`.
- **Why:** AD-42 confiait la lecture à E05. OKR-4 et OKR-5 se calculent sur ces lignes.

### AD-65 — Droits effectifs livrés au client

- **Binds:** E05
- **Prevents:** un client qui affiche une action que `core` refuse ; un client qui garde un droit retiré.
- **Rule:** `space` porte `my_permissions` et `my_rank` de l'appelant.
- **Rule:** après un changement de rôle, d'attribution, de droit en propre ou de `default_permissions`, `core` livre `space.updated` à chaque membre dont les droits ou le rang changent.
- **Rule:** `member` porte `role_ids`, `permissions` et `muted_until`.
- **Rule:** le client cache une action sans droit ; `core` décide toujours (INV-1).

### AD-66 — Coût des droits sur le chemin d'envoi

- **Binds:** E05, E08
- **Prevents:** un contrôle de droit qui pousse OKR-1 au-delà de Bon.
- **Rule:** l'envoi lit `muted_until` dans la requête d'appartenance qui existe déjà, sous le verrou `spaces` en `FOR SHARE` qu'il prend déjà (AD-39). L'envoi dans un salon privé ajoute une jointure sur `member_roles` et `channel_roles`.
- **Rule:** un salon public garde la requête de destinataires de E04.
- **Rule:** la story des salons privés rejoue le test de charge de E04 à 50 connectés. Le test échoue au-dessus de OKR-1 Passable (1 s au p95) et rapporte l'écart à 300 ms.
- **Why:** le test de E04 sert de garde-fou ; E05 n'ajoute aucun palier.

**Vérification contre OKR et invariants.**

- OKR-1 : l'envoi ajoute une colonne lue et, en salon privé, une jointure indexée. Le test de E04 rejoué à 50 connectés garde la borne Passable (AD-66).
- OKR-4 : `alert.confirmed` et `alert.rejected` portent `source` et `reason` ; le calcul ne compte que `reason = score` (AD-63, AD-56 de E09).
- OKR-5 : E09 écrit `message.masked` ; E05 garde `opened_at` et `decided_at`, et la date d'envoi reste dans `messages`. E05 n'ajoute aucun délai au masquage.
- INV-1 : chaque route privilégiée appelle `permissions::effective` sous le verrou d'espace (AD-58). INV-2 : salon privé par `Access::of` et `recipients` (AD-60) ; alerte lue par `manage_messages` et accès au salon (AD-63). INV-6 : `bans` lu par la fonction d'entrée et l'ajout à un groupe (AD-61). INV-7 : confirmer passe par la fonction de retrait de AD-41. INV-8 : chaque action de AD-64 s'écrit dans la transaction de l'action (AD-14).

## Stack

Aucune crate ni aucun outil ajouté. E05 utilise `sqlx`, `axum` et `serde_json`, déjà déclarés dans le workspace ([arch-spine, Stack](../../../arch-spine-messagerie/arch-spine-messagerie.md#stack)).

## Spine impact and deferred

À appliquer au [spine](../../../arch-spine-messagerie/arch-spine-messagerie.md) :

- **Contract index** : nouvelle ligne « Rôles, droits, salons privés, sanctions, alertes, lecture du journal », état « écrit », propriétaire E05, E09 et E10 l'étendent, chemin `tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/contract.yaml`. Les lignes « API HTTP de `core` » et « Espace, Membre, images d'espace, journal d'audit » citent aussi ce contrat.
- **Capability map** : AD-58, AD-60, AD-61, AD-63 et AD-64 lient plusieurs epics. Le spine les cite dans sa liste d'introduction.

Hors du spine :

- **Arch-epic de E03, AD-40** : « seul l'admin … exclut un membre, retire un message » devient « l'admin, ou un détenteur du droit » (AD-58).
- **Arch-epic de E04, AD-46** : la règle « en E04, personne n'exclut ni ne retire » est remplacée par AD-58 et AD-61 ; « tout membre crée un lien » devient `default_permissions` (AD-58). AD-47 : droits par salon tranchés par AD-60.
- **Contrats de E03 et E04** : `audit_action` et les réponses `403` de l'exclusion et du retrait citent ce contrat.
- **Arch-epic de E09 (branche non fusionnée)** : ses `AD-46` à `AD-51` entrent en collision avec ceux de E04 sur `main`. Winston renumérote les `AD-n` de E09 au-dessus de `AD-66` avant la fusion. Ses attentes envers E05 sont couvertes par AD-63 ; `alert.opened` reste son action, `actor_kind = system`.
- **Ticket de l'epic** : Sofia affine E05. Le « Done when » dit « un rôle … dans un serveur et dans un groupe privé » : il devient « un rôle dans un serveur ; un droit en propre dans un serveur et dans un groupe privé » (AD-58).

**Laissé à `bmad-build`.** Découpage des modules de `core` (`permissions`, `roles`, `sanctions`, `alerts`) ; forme interne du type des droits ; algorithme de décalage des positions ; requête de l'organisation filtrée ; noms des variables d'environnement des plafonds ; colonnes exactes des parts d'export ; écrans Lit.

## Open questions

- `ux-epic` de E05 (Sally, `bmad-agent-ux-designer`) absent. Sans lui, les stories frontend laissent les écrans au développeur. Porteur du produit, avant la première story frontend.
- Lecture seule dans un salon privé (un rôle lit sans écrire) : écartée de E05 (AD-60). Porteur du produit, s'il la demande.
- Limite de débit des signalements par membre : aucune en E05. Rouverte si un serveur reçoit plus de 100 alertes ouvertes. Porteur du produit.
