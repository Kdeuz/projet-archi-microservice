---
id: 2
type: story
title: "Backend : MP en temps réel"
parent: epic-amis-et-mp
covers: [E02-REQ-06, E02-REQ-18, E02-REQ-19, E02-REQ-20, E02-REQ-21, E02-REQ-22, E02-REQ-23, E02-REQ-24, E02-REQ-25, E02-REQ-26, E02-REQ-27, E02-REQ-28, E02-REQ-29, E02-REQ-30, E02-REQ-31, E02-REQ-32, E02-REQ-43]
okrs: [OKR-1]
invariants: [INV-1, INV-2, INV-3, INV-4, INV-5, INV-7]
context: [docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml, docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md]
after: [1]
refined: true
hitl: false
risk: high
---

# Backend : MP en temps réel

## Description

Deux amis ouvrent leur MP, envoient, éditent et suppriment des messages livrés en temps réel dans un ordre unique, et un client rattrape tout changement manqué par `/changes`. La story pose aussi les routes de la sonde OKR-1 que la story 7 appelle.

## Requirements

Routes, corps, codes d'erreur et bornes : [contract.yaml](../arch-epic-amis-et-mp/contract.yaml) (`http.core`, `types`, `errors`, `limits`, `websocket`). Chemin d'envoi et resynchronisation : [arch-epic, Component and state flows](../arch-epic-amis-et-mp/arch-epic-amis-et-mp.md#component-and-state-flows).

Ouverture et accès

- **E02-REQ-18 — Ouverture :** QUAND un utilisateur soumet `POST /dms` avec un ami, `core` doit créer leur MP et répondre `201` avec son `conversation_id`.
- **E02-REQ-18 — MP existant :** QUAND la paire a déjà un MP, `core` doit répondre `200` avec le même `conversation_id`.
- **E02-REQ-06 — MP avec soi :** SI un utilisateur soumet `POST /dms` avec son propre `user_id`, ALORS `core` doit répondre `422 cannot_target_self`.
- **E02-REQ-19 — Ouverture refusée :** SI les deux utilisateurs ne sont pas amis, ALORS `core` doit répondre `403 dm_refused` à `POST /dms`.
- **E02-REQ-32 — MP d'autrui :** SI un non-participant appelle une route d'une conversation, ALORS `core` doit répondre `404 not_found` avant tout autre contrôle.

Envoi

- **E02-REQ-21 — Envoi :** QUAND un participant ami soumet un message conforme, `core` doit attribuer le `seq` suivant de la conversation, persister le message, puis répondre `201`.
- **E02-REQ-21 — Livraison :** QUAND `core` a commité un message, `core` doit livrer `message.created` aux deux participants par `delivery.<user_id>`.
- **E02-REQ-19 — Envoi refusé :** SI les participants d'un MP ne sont plus amis, ALORS `core` doit répondre `403 dm_refused` à l'envoi.
- **E02-REQ-22 — Message vide :** SI le contenu est vide ou ne contient que des espaces, ALORS `core` doit répondre `422 message_empty`.
- **E02-REQ-23 — Message trop long :** SI le contenu dépasse 2 000 valeurs scalaires Unicode, ALORS `core` doit répondre `422 message_too_long`.
- **Clé absente :** SI l'en-tête `Idempotency-Key` manque ou n'est pas un UUID, ALORS `core` doit répondre `400 idempotency_key_required`.
- **E02-REQ-24 — Envoi rejoué :** SI l'auteur a déjà utilisé cette `Idempotency-Key` dans la conversation, ALORS `core` doit répondre `201` avec le message existant, sans nouveau `seq` ni livraison.

Édition et suppression

- **E02-REQ-25 — Édition :** QUAND l'auteur soumet `PATCH` sur son message, `core` doit remplacer le contenu, attribuer un nouveau `seq` de changement et livrer `message.updated`.
- **E02-REQ-25 — Édition refusée :** SI les participants ne sont plus amis, ALORS `core` doit répondre `403 dm_refused` à l'édition.
- **E02-REQ-26 — Suppression :** QUAND l'auteur appelle `DELETE` sur son message, `core` doit mettre son contenu à `null`, dans la transaction de la suppression.
- **E02-REQ-26 — Seq de suppression :** QUAND l'auteur supprime son message, `core` doit attribuer un `seq` de changement, dans la transaction de la suppression.
- **E02-REQ-26 — Changement livré :** QUAND `core` a commité une suppression, `core` doit livrer `message.updated` aux deux participants.
- **E02-REQ-26 — Suppression sans amitié :** PENDANT QUE les participants ne sont plus amis, `core` doit accepter la suppression d'un message par son auteur.
- **E02-REQ-26 — Suppression rejouée :** QUAND l'auteur supprime un message déjà supprimé, `core` doit répondre `204` sans nouveau `seq`.
- **E02-REQ-27 — Auteur seul :** SI un autre participant que l'auteur édite ou supprime un message, ALORS `core` doit répondre `403 not_author`.
- **E02-REQ-28 — Message supprimé :** SI l'auteur édite un message supprimé, ALORS `core` doit répondre `409 message_deleted`.

Lecture

- **E02-REQ-20 — MP gardé :** PENDANT QUE les participants ne sont plus amis, `core` doit rendre l'historique et les changements du MP à ses deux participants.
- **E02-REQ-29 — Historique :** QUAND un participant appelle `GET /messages`, `core` doit rendre au plus `limit` messages par `seq` décroissant, avant `before_seq` s'il est donné.
- **E02-REQ-29 — Page :** SI `limit` dépasse 100, ALORS `core` doit répondre `422 validation_failed`.
- **E02-REQ-30 — Rattrapage :** QUAND un participant appelle `/changes?after_seq=N`, `core` doit rendre l'état courant de chaque message dont `last_change_seq` dépasse N, et le `seq` courant (AD-29).
- **E02-REQ-30 — Instantané :** `core` doit lire le `seq` courant et les messages de `/changes` dans une seule transaction `REPEATABLE READ`.
- **E02-REQ-30 — Reset :** SI plus de 500 messages ont changé depuis N, ALORS `core` doit rendre `reset: true` sans messages.
- **INV-7 — Pierre tombale :** `core` doit rendre un message supprimé avec `content: null` dans `/messages`, `/changes` et `/conversations`.
- **E02-REQ-31 — Liste des conversations :** QUAND un utilisateur appelle `GET /conversations`, `core` doit rendre chacun de ses MP avec son `seq`, son interlocuteur et son dernier message.

Sonde OKR-1 (AD-35)

- **Horloge :** QUAND un utilisateur appelle `GET /clock`, `core` doit rendre son heure courante à la milliseconde.
- **E02-REQ-43 (OKR-1) — Échantillon :** QUAND un participant non auteur soumet un échantillon de latence entre 0 et 60 000 ms, `core` doit l'enregistrer.
- **E02-REQ-43 (OKR-1) — Échantillon ignoré :** SI un échantillon vient d'un non-participant ou de l'auteur, ou sort de 0 à 60 000 ms, ALORS `core` doit l'ignorer.
- **E02-REQ-43 (OKR-1) — Réponse :** QUAND `core` reçoit un lot valide, `core` doit répondre `204`, échantillons ignorés compris.
- **E02-REQ-43 (OKR-1) — Lot trop gros :** SI un lot dépasse 50 échantillons, ALORS `core` doit répondre `422 validation_failed`.
- **E02-REQ-43 (OKR-1) — Lots trop fréquents :** SI un utilisateur envoie un deuxième lot en moins de 60 s, ALORS `core` doit répondre `429 rate_limited`.
- **Purge des échantillons :** `core` doit purger chaque heure les échantillons de plus de 30 jours.

## Invariants & Boundaries

- Binding invariants: `INV-1` (autorisation côté backend), `INV-2` (lecture réservée), `INV-3` (message confirmé, message persisté), `INV-4` (ordre unique), `INV-5` (blocage), `INV-7` (suppression effective) ; AD-29, AD-30, AD-31, AD-35, AD-36.
- Must not change: les routes d'amitié et de blocage de la story 1 ; le verrou de paire de la story 1, que l'envoi reprend.
- Hors story : « vu » et saisie (story 3) ; anonymisation et export (story 4) ; aucun événement de Message sur JetStream (AD-30).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E02-REQ-18 | `POST /dms` deux fois avec un ami | `201` puis `200`, même `conversation_id` | `cargo test -p core` |
| E02-REQ-06, 19 | `POST /dms` avec soi ; avec un non-ami | `422 cannot_target_self` ; `403 dm_refused` | `cargo test -p core` |
| E02-REQ-32 | un tiers lit, envoie, édite | `404 not_found` à chaque appel | `cargo test -p core` |
| E02-REQ-21, INV-3 | A envoie | `201` ; message en base ; `message.created` aux deux | `cargo test -p core` |
| INV-4 | 20 envois concurrents | `seq` 1 à 20, sans trou ni doublon | `cargo test -p core` |
| E02-REQ-22, 23 | `"   "` ; 2 001 caractères | `422 message_empty` ; `422 message_too_long` | `cargo test -p core` |
| Clé | sans `Idempotency-Key` | `400 idempotency_key_required` | `cargo test -p core` |
| E02-REQ-24 | même clé deux fois | un seul message ; une seule livraison | `cargo test -p core` |
| E02-REQ-25 | A édite | `200` ; `last_change_seq` augmenté ; `message.updated` | `cargo test -p core` |
| E02-REQ-26, INV-7 | A supprime | `204` ; `content: null` dans `/messages`, `/changes`, `/conversations` | `cargo test -p core` |
| E02-REQ-27, 28 | B édite le message de A ; A édite un message supprimé | `403 not_author` ; `409 message_deleted` | `cargo test -p core` |
| E02-REQ-19, 20, INV-5 | A bloque B, puis A et B lisent, envoient, suppriment | lecture `200` ; envoi `403 dm_refused` ; suppression par l'auteur `204` | `cargo test -p core` |
| AD-31 | blocage et envoi concurrents | message commité avant le blocage, ou `403 dm_refused` | `cargo test -p core` |
| E02-REQ-29 | 120 messages, `limit=50`, puis `before_seq` | pages de 50, ordre décroissant, sans recouvrement | `cargo test -p core` |
| E02-REQ-30 | envoi concurrent d'un `/changes` | le message revient au `/changes` suivant | `cargo test -p core` |
| E02-REQ-30 | `delivery.<user_id>` perdue | `/changes` rend le message manquant | `cargo test -p core` |
| E02-REQ-30 | 501 messages changés | `reset: true`, aucun message | `cargo test -p core` |
| E02-REQ-43 | échantillon de B ; de A, auteur ; de 70 000 ms | une ligne, celle de B | `cargo test -p core` |
| E02-REQ-43 | 51 échantillons ; deux lots en 60 s | `422 validation_failed` ; `429 rate_limited` | `cargo test -p core` |

Verify: sur la pile `compose`, avec `curl` et deux `websocat` : A ouvre le MP avec B et envoie un message, B reçoit `message.created` ; A édite puis supprime, B reçoit deux `message.updated` ; A retire B, le MP reste lisible et l'envoi répond `403 dm_refused`. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-amis-et-mp/epic-amis-et-mp.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md (AD-29, AD-30, AD-31, AD-35, AD-36), sections Data schema and migrations, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml, sections http.core, types, errors, limits, websocket

## Notes

- Risque haut : un `seq` en double ou un contenu supprimé encore lisible casse INV-4 ou INV-7 pour tous les epics suivants. Contrôle en plus des critères : relire que chaque route de lecture filtre `content` à `null` sur l'état `deleted`, et que `seq` ne s'incrémente que sous le verrou de paire.
