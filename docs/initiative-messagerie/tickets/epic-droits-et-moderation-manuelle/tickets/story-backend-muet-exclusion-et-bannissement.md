---
id: 4
type: story
title: "Backend : muet, exclusion et bannissement"
parent: epic-droits-et-moderation-manuelle
covers: [E05-REQ-21, E05-REQ-22, E05-REQ-25, E05-REQ-34, E05-REQ-35, E05-REQ-36, E05-REQ-37, E05-REQ-38, E05-REQ-39, E05-REQ-40, E05-REQ-41, E05-REQ-42, E05-REQ-43, E05-REQ-44, E05-REQ-45, E05-REQ-46, E05-REQ-47, E05-REQ-48, E05-REQ-49, E05-REQ-50, E05-REQ-66]
okrs: []
invariants: [INV-1, INV-2, INV-6, INV-8]
context: [docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/contract.yaml, docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md, docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md]
after: [3]
refined: true
hitl: false
risk: high
---

# Backend : muet, exclusion et bannissement

## Description

Un modérateur rend un membre muet pour une durée choisie, l'exclut ou le bannit, dans un serveur comme dans un groupe, sans atteindre un rang égal ou supérieur. Un muet lit sans écrire ; un exclu ou un banni ne reçoit plus rien ; un banni ne revient ni par lien ni par ajout, car la fonction d'entrée unique et l'ajout à un groupe lisent `bans` (INV-6).

## Requirements

Routes, codes, durées : [contract.yaml](../arch-epic-droits-et-moderation-manuelle/contract.yaml) (`errors`, `limits.mute_duration_seconds`, `http.core` `…/mute`, `…/bans…`, `changed_by_e05`). Migration `0022_sanctions` : [arch-epic, Data schema and migrations](../arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md#data-schema-and-migrations). Flux : [arch-epic, Component and state flows](../arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md#component-and-state-flows), AD-61.

Muet

- **E05-REQ-34 — Rendre muet :** QUAND un détenteur de `mute_members` soumet `PUT /spaces/{id}/members/{user_id}/mute` avec une durée permise, `core` doit poser `muted_until = now() + durée` et répondre `200`.
- **E05-REQ-35 — Durée hors liste :** SI `duration_seconds` n'est pas 300, 3600, 21600, 86400 ou 604800, ALORS `core` doit répondre `422 validation_failed`.
- **E05-REQ-41 — Nouveau muet :** QUAND un membre déjà muet est rendu muet de nouveau, `core` doit remplacer l'échéance en cours.
- **E05-REQ-36 — Muet n'écrit pas :** SI un membre dont `muted_until` est futur crée ou édite un message, ALORS `core` doit répondre `403 member_muted` avec `muted_until`.
- **Ordre du contrôle :** QUAND `core` traite un envoi, `core` doit lire `muted_until` après l'appartenance et avant la clé d'idempotence, dans la requête d'appartenance existante (AD-66).
- **E05-REQ-37 — Muet lit :** PENDANT QU'un membre est muet, `core` doit lui livrer les messages et accepter la suppression de ses propres messages.
- **E05-REQ-38 — Saisie muette :** PENDANT QU'un membre est muet, `core` doit écarter sa saisie sans la livrer ni répondre d'erreur.
- **E05-REQ-39 — Échéance :** QUAND `muted_until` est passé à l'horloge de la base, `core` doit accepter l'écriture du membre sans travail de fond.
- **E05-REQ-40 — Levée du muet :** QUAND un détenteur de `mute_members` soumet `DELETE …/mute`, `core` doit mettre `muted_until` à `null` et répondre `204`.
- **Levée rejouée :** QUAND le membre n'est pas muet, `core` doit répondre `204` sans ligne au journal.
- **Membre étendu :** QUAND `core` rend un membre, `core` doit y joindre `muted_until` (AD-65).
- **Muet livré :** QUAND `core` a commité un muet ou sa levée, `core` doit livrer `member.updated` avec `muted_until` à chaque membre.

Exclusion

- **E05-REQ-42 — Exclusion :** QUAND un détenteur de `kick_members` exclut un membre d'un serveur ou d'un groupe, `core` doit le retirer par le chemin de E03 et répondre `204`.
- **E05-REQ-43 — Retour d'un exclu :** QUAND un exclu non banni accepte un lien actif ou est ajouté, `core` doit l'inscrire comme membre.

Bannissement

- **E05-REQ-44 — Bannissement :** QUAND un détenteur de `ban_members` soumet `PUT /spaces/{id}/bans/{user_id}`, `core` doit insérer le bannissement, retirer la cible si elle est membre et répondre `204`.
- **E05-REQ-46 — Bannir un absent :** QUAND la cible n'est pas membre, `core` doit insérer le bannissement avec un rang de cible 0.
- **Bannissement rejoué :** QUAND la cible est déjà bannie, `core` doit répondre `204` sans écriture.
- **E05-REQ-45 — Entrée d'un banni (INV-6) :** SI un banni accepte un lien, est ajouté à un serveur ou est ajouté à un groupe, ALORS `core` doit répondre `403 banned` sans compter d'utilisation.
- **Ordre des refus :** QUAND une acceptation cumule plusieurs cas, `core` doit répondre dans l'ordre : `200` membre, `403 banned`, `410` inactif, `409` taille ou plafond.
- **E05-REQ-47 — Levée du bannissement :** QUAND un détenteur de `ban_members` soumet `DELETE /spaces/{id}/bans/{user_id}`, `core` doit effacer le bannissement et répondre `204`, même s'il n'existe pas.
- **E05-REQ-48 — Liste des bannis :** QUAND un détenteur de `ban_members` appelle `GET /spaces/{id}/bans`, `core` doit rendre chaque banni avec son pseudo lu dans `profile_copies`.

Hiérarchie et livraison

- **E05-REQ-21 — Rang supérieur :** SI un acteur hors sommet rend muet, exclut ou bannit un membre de rang égal ou supérieur, ALORS `core` doit répondre `403 permission_denied`.
- **E05-REQ-22 — Sommet intouchable :** SI une sanction vise le propriétaire ou l'admin, ALORS `core` doit répondre `403 permission_denied`.
- **E05-REQ-25 — Soi-même :** SI un acteur se rend muet ou se bannit, ALORS `core` doit répondre `422 cannot_target_self`.
- **E05-REQ-49 — Fin de livraison :** QUAND `core` a commité une exclusion ou un bannissement, `core` doit livrer `member.left` aux restants, puis `space.removed` au membre comme dernière trame de l'espace (AD-3).
- **Rôles retirés :** QUAND `core` retire un membre exclu ou banni, `core` doit effacer ses rôles et droits en propre par la cascade de `members`.
- **E05-REQ-50 — Messages gardés :** QUAND `core` sanctionne un membre, `core` doit garder ses messages dans l'espace, sans changement d'état.

Journal

- **E05-REQ-66 — Action journalisée (INV-8) :** QUAND une sanction ou sa levée aboutit, `core` doit écrire `member.muted`, `member.unmuted`, `member.excluded`, `member.banned` ou `member.unbanned` dans la transaction.
- **Détails du muet :** QUAND `core` écrit `member.muted`, `details` doit porter `duration_seconds` et `muted_until`.

## Invariants & Boundaries

- Binding invariants: `INV-1` (autorisation côté backend), `INV-2` (`404` avant tout contrôle pour un non-membre), `INV-6` (bannissement : lu par `join_server` et par l'ajout à un groupe), `INV-8` (journal) ; AD-3, AD-48, AD-61.
- Must not change: fonction d'entrée unique de E04 (AD-48) ; `member.left` puis `space.removed` de E03 ; ordre des verrous de E03.
- Hors story : un muet qui réagit (E06) ; lecture des sanctions au journal (story 6) ; effacement des bannissements d'un compte supprimé (story 6).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E05-REQ-34, E05-REQ-36 | B rend C muet 300 s ; C envoie, édite | `200` ; `403 member_muted` avec `muted_until` deux fois | `cargo test -p core` |
| E05-REQ-35 | durée 120 | `422 validation_failed` | `cargo test -p core` |
| E05-REQ-37, E05-REQ-38 | C, muet, lit et supprime son message ; tape | messages livrés ; `204` ; aucune saisie livrée | `cargo test -p core` |
| E05-REQ-39 | `muted_until` passé | C envoie, `201` | `cargo test -p core` |
| E05-REQ-40, E05-REQ-41 | B lève ; B rend muet 1 h puis 5 min | `204` ; échéance à 5 min | `cargo test -p core` |
| E05-REQ-42, E05-REQ-49 | B exclut C, connecté, dans un serveur | `204` ; `space.removed` dernière trame ; message suivant non livré à C | `cargo test -p core` |
| E05-REQ-43 | C, exclu, accepte un lien | `201` | `cargo test -p core` |
| E05-REQ-44, E05-REQ-45 | B bannit C ; C accepte un lien valide ; un ami ajoute C | `204` ; `403 banned`, `uses` inchangé ; `403 banned` | `cargo test -p core` |
| E05-REQ-45 | banni ajouté à un groupe | `403 banned` | `cargo test -p core` |
| E05-REQ-46 | B bannit E, jamais membre ; E accepte un lien | `204` ; `403 banned` | `cargo test -p core` |
| Ordre des refus | banni accepte un lien expiré | `403 banned` | `cargo test -p core` |
| E05-REQ-47, E05-REQ-48 | liste ; levée ; C accepte | C listé ; `204` ; `201` | `cargo test -p core` |
| E05-REQ-21, E05-REQ-22 | B, rang 2, sanctionne un membre de rang 2 ; sanctionne A | `403` deux fois | `cargo test -p core` |
| E05-REQ-21, groupe | membre de rang 1 rend muet un autre membre de rang 1 | `403 permission_denied` | `cargo test -p core` |
| Muet concurrent | muet commité pendant un envoi de C | l'envoi qui suit le commit répond `403 member_muted` | `cargo test -p core` |
| E05-REQ-25 | B se rend muet | `422 cannot_target_self` | `cargo test -p core` |
| E05-REQ-50 | après bannissement de C | messages de C présents, état inchangé | `cargo test -p core` |
| E05-REQ-66 | chaque sanction | une ligne par action ; `details` du muet | `cargo test -p core` |

Verify: sur la pile `compose`, avec `curl` et `websocat` : B, modérateur de rang 2, rend C muet 5 min ; C envoie et reçoit `403 member_muted` ; B lève le muet, C envoie et reçoit `201` ; B bannit C, connecté, et `space.removed` est sa dernière trame ; C accepte un lien valide et reçoit `403 banned` ; B bannit A, propriétaire, et reçoit `403`. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/epic-droits-et-moderation-manuelle.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md (AD-59, AD-61, AD-64), sections Data schema and migrations, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md (AD-48)
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md (AD-3)

## Notes

- Vérification au-delà des critères (risque élevé) : un bannissement concurrent d'une acceptation de lien par la même cible ne laisse jamais un banni membre, test répété 50 fois.
