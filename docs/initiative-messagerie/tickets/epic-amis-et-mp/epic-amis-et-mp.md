---
type: epic
title: Amis et MP
parent: initiative-messagerie
covers: [E02, CAP-2, CAP-3, CAP-4]
okrs: [OKR-1, OKR-2]
invariants: [INV-1, INV-2, INV-3, INV-4, INV-5, INV-7]
sources:
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
companions:
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml
after: []
refined: true
risk: high
---

# Amis et MP

## Description

Deux utilisateurs deviennent amis et discutent en MP, en temps réel ([Epic map, E02](../../prd-messagerie/prd-messagerie.md#e02-amis-et-mp)). L'epic pose le cœur des messages que E03 à E10 réutilisent : conversation, `seq` par conversation (AD-5), chemin d'envoi, position de lecture, copie des profils dans `core` (AD-12), événements WebSocket vers le client. Ses contrats sont dans l'[arch-epic](arch-epic-amis-et-mp/arch-epic-amis-et-mp.md) et son [contract.yaml](arch-epic-amis-et-mp/contract.yaml).

## Outcome

Deux amis échangent en MP en temps réel, avec « vu » et « en train d'écrire », et un blocage coupe le contact.

## OKRs

Bandes et mesure en production : [initiative, OKRs](../../initiative-messagerie.md#okrs).

| ID | Measure | Baseline | Passable | Good | Excellent | How Measured | Owning Stories |
| --- | --- | --- | --- | --- | --- | --- | --- |
| OKR-1 | Latence de livraison, p95 | aucune | ≤ 1 s | ≤ 300 ms | ≤ 100 ms | Test de charge k6 en fin d'epic, une seule horloge ; en production, échantillons du client (AD-35) | 2, 5, 7 |
| OKR-2 | Connectés simultanés avec OKR-1 au niveau Bon | aucune | 50 | 500 | 5 000 | Test de charge k6, clients simulés ; `gateway` journalise ses connexions toutes les 10 s (AD-35) | 5 |

## Invariants

Texte dans l'[initiative](../../initiative-messagerie.md#invariants).

- **INV-1 — Autorisation côté backend.**
- **INV-2 — Lecture réservée.**
- **INV-3 — Message confirmé, message persisté.**
- **INV-4 — Ordre unique.**
- **INV-5 — Blocage.**
- **INV-7 — Suppression et retrait effectifs.**

## Requirements

Règles tranchées par le porteur du produit le 2026-12-09 ([arch-epic, Context](arch-epic-amis-et-mp/arch-epic-amis-et-mp.md#context-and-inherited-spine)). Bornes chiffrées : [contract.yaml](arch-epic-amis-et-mp/contract.yaml) (`limits`). Dans ces lignes, « ami » veut dire amitié acceptée.

Amitié

- **E02-REQ-01 — Demande d'ami :** QUAND un utilisateur demande en ami le titulaire d'un pseudo, le système doit créer une demande en attente vers cet utilisateur.
- **E02-REQ-02 — Acceptation :** QUAND le destinataire accepte une demande en attente, le système doit rendre les deux utilisateurs amis.
- **E02-REQ-03 — Refus :** QUAND le destinataire refuse une demande en attente, le système doit clore cette demande sans amitié.
- **E02-REQ-04 — Annulation :** QUAND l'auteur annule sa demande en attente, le système doit clore cette demande.
- **E02-REQ-05 — Demande croisée :** QUAND un utilisateur demande en ami un utilisateur qui lui a déjà envoyé une demande en attente, le système doit rendre les deux utilisateurs amis.
- **E02-REQ-06 — Soi-même :** SI un utilisateur se vise lui-même par une demande d'ami, un blocage ou un MP, ALORS le système doit refuser l'action.
- **E02-REQ-07 — Déjà amis :** SI un utilisateur demande en ami un de ses amis, ALORS le système doit refuser la demande.
- **E02-REQ-08 — Demande en double :** SI un utilisateur a déjà une demande en attente vers le même destinataire, ALORS le système doit refuser la nouvelle demande.
- **E02-REQ-09 — Liste des amis :** QUAND un utilisateur ouvre sa liste d'amis, le système doit afficher ses amis, ses demandes reçues et ses demandes envoyées.
- **E02-REQ-10 — Retrait d'ami :** QUAND un utilisateur retire un ami, le système doit mettre fin à leur amitié.

Blocage

- **E02-REQ-11 — Blocage et amitié :** QUAND A bloque B, le système doit mettre fin à l'amitié entre A et B.
- **E02-REQ-12 — Blocage et demande :** QUAND A bloque B, le système doit annuler la demande en attente de A vers B.
- **E02-REQ-13 — Demande cachée :** PENDANT QUE A bloque B, le système doit cacher à A chaque demande d'ami de B.
- **E02-REQ-14 — Blocage invisible :** PENDANT QUE A bloque B, le système doit montrer à B les mêmes réponses qu'après un retrait d'ami ou une demande sans réponse.
- **E02-REQ-15 — Demande de l'auteur du blocage :** SI A demande en ami un utilisateur qu'il bloque, ALORS le système doit refuser la demande.
- **E02-REQ-16 — Levée du blocage :** QUAND A lève son blocage de B, le système doit de nouveau accepter les demandes d'ami entre A et B.
- **E02-REQ-17 — Liste des blocages :** QUAND un utilisateur ouvre sa liste de blocages, le système doit afficher les utilisateurs qu'il bloque.

MP

- **E02-REQ-18 — Ouverture d'un MP :** QUAND un utilisateur ouvre un MP avec un ami, le système doit rendre le MP unique de cette paire.
- **E02-REQ-19 — MP réservé aux amis :** SI les deux participants d'un MP ne sont pas amis, ALORS le système doit refuser l'ouverture, l'envoi, l'édition et la saisie dans ce MP.
- **E02-REQ-20 — MP gardé :** PENDANT QUE deux anciens amis ont un MP, le système doit garder ce MP lisible par ses deux participants.
- **E02-REQ-21 — Envoi :** QUAND un participant envoie un message conforme dans un MP, le système doit livrer ce message à l'autre participant en temps réel.
- **E02-REQ-22 — Message vide :** SI un message est vide ou ne contient que des espaces, ALORS le système doit refuser ce message.
- **E02-REQ-23 — Message trop long :** SI un message dépasse 2 000 caractères, ALORS le système doit refuser ce message.
- **E02-REQ-24 — Envoi rejoué :** SI un client renvoie un message avec une clé d'idempotence déjà reçue, ALORS le système doit rendre le message existant sans le doubler.
- **E02-REQ-25 — Édition :** QUAND l'auteur édite son message, le système doit remplacer son contenu et livrer le changement aux participants.
- **E02-REQ-26 — Suppression :** QUAND l'auteur supprime son message, le système doit effacer son contenu et livrer le changement aux participants.
- **E02-REQ-27 — Auteur seul :** SI un autre utilisateur que l'auteur édite ou supprime un message, ALORS le système doit refuser l'action.
- **E02-REQ-28 — Message supprimé :** SI un utilisateur édite un message supprimé, ALORS le système doit refuser l'édition.
- **E02-REQ-29 — Historique :** QUAND un participant ouvre un MP, le système doit afficher son historique dans l'ordre de la conversation, page par page.
- **E02-REQ-30 — Rattrapage :** QUAND un client donne le dernier changement vu d'un MP, le système doit lui rendre l'état courant de chaque message changé depuis.
- **E02-REQ-31 — Liste des conversations :** QUAND un utilisateur ouvre sa liste de conversations, le système doit afficher chaque MP avec son interlocuteur et son dernier message.
- **E02-REQ-32 — MP d'autrui :** SI un utilisateur hors d'un MP demande à le lire ou à y écrire, ALORS le système doit répondre comme pour un MP inexistant.

Signaux

- **E02-REQ-33 — « Vu » :** QUAND B lit un message de A dans leur MP, le système doit afficher « vu » à A sous ce message.
- **E02-REQ-34 — « Vu » sans recul :** SI un client envoie une position de lecture antérieure à la position enregistrée, ALORS le système doit garder la position enregistrée.
- **E02-REQ-35 — Saisie :** QUAND un ami tape dans leur MP, le système doit afficher « en train d'écrire » à l'autre participant.
- **E02-REQ-36 — Fin de saisie :** QUAND 5 s passent sans signal de saisie de cet ami, le système doit retirer l'indicateur.
- **E02-REQ-37 — Fin par message :** QUAND un message de l'ami qui tape arrive, le système doit retirer l'indicateur.

Exigences de E01 vérifiées ici, texte et ID repris de l'[epic E01](../epic-comptes-et-profils/epic-comptes-et-profils.md#requirements) ([décision du 2026-12-08](../epic-comptes-et-profils/epic-comptes-et-profils.md#notes)). E02 les vérifie pour les amis et pour les données de `core`.

- **E01-REQ-31 — Invisible :** PENDANT QU'un utilisateur a choisi l'état hors ligne, le système doit l'afficher hors ligne à tous les autres utilisateurs.
- **E01-REQ-33 — Livraison de la présence :** QUAND l'état affiché d'un utilisateur change, le système doit livrer ce nouvel état à ses amis et aux membres de ses groupes et serveurs.
- **E01-REQ-45 — Présence cachée :** SI un utilisateur n'a avec un autre ni amitié, ni groupe, ni serveur commun, ALORS le système doit lui cacher la présence de cet autre.
- **E01-REQ-36 — Contenu de l'export :** Le système doit inclure dans l'export, en fichiers CSV, les données sur l'utilisateur que détient chaque service.
- **E01-REQ-42 — Données d'un compte supprimé :** QUAND un compte est supprimé, chaque service doit effacer ou anonymiser ses données sur ce compte, selon OQ-8.

Compte supprimé (OQ-8, E01-REQ-42)

- **E02-REQ-38 — Messages gardés :** QUAND un compte est supprimé, le système doit garder ses messages lisibles par l'autre participant du MP.
- **E02-REQ-39 — Auteur anonyme :** QUAND un compte est supprimé, le système doit afficher « Utilisateur supprimé » comme auteur de ses messages.
- **E02-REQ-40 — Relations effacées :** QUAND un compte est supprimé, le système doit effacer ses amitiés, ses demandes, ses blocages et ses positions de lecture.
- **E02-REQ-41 — Export :** QUAND un utilisateur demande l'export de ses données, le système doit y inclure ses amitiés, ses blocages et ses messages écrits.

Mesure

- **E02-REQ-42 (OKR-1, OKR-2) — Latence en charge :** PENDANT QUE 50 utilisateurs sont connectés, le système doit livrer 95 % des MP au destinataire connecté en 1 s au plus.
- **E02-REQ-43 (OKR-1) — Sonde :** QUAND un client reçoit un message, le système doit enregistrer la latence de livraison d'un message reçu sur dix.

## Done when

- A envoie une demande d'ami et B l'accepte. Ils échangent, éditent et suppriment des messages en MP, en temps réel.
- Un ami retire l'autre : le MP reste lisible, et l'envoi est refusé.
- Un MP affiche « vu » et « en train d'écrire ».
- Deux amis voient la présence l'un de l'autre ; un ami invisible apparaît hors ligne (E01-REQ-33).
- Quand A bloque B, le backend refuse chaque MP dans les deux sens, et aucune demande d'ami de B n'atteint A (INV-5). B reçoit les mêmes réponses qu'après un retrait d'ami.
- Un message supprimé n'apparaît plus dans aucune lecture ultérieure (INV-7).
- Après la suppression d'un compte, ses messages restent lisibles et leur auteur n'est plus identifiable (OQ-8, E01-REQ-42).
- Le test de charge k6 à 50 utilisateurs connectés tient OKR-1 Passable (≤ 1 s au p95), rapporte l'écart à OKR-1 Bon et le nombre de connectés (OKR-2).

## Boundaries

- Non-goal: « vu » dans les salons. Il ne vaut que dans les MP et les groupes privés.
- Non-goal: groupes privés (epic-groupes-prives), salons (epic-serveurs-et-salons), réactions et mentions (epic-messages-enrichis), pièces jointes (epic-pieces-jointes).
- Non-goal: Prometheus, OpenTelemetry ou autre pile de métriques (AD-35).
- Non-goal: événement de Message sur JetStream ; le premier consommateur hors de `core` l'ajoute (AD-30).
- Touch point: `gateway` — abonnement à `delivery.<user_id>`, répondeur `rpc.gateway.presence.query`, trame client `typing` ; owner: epic-amis-et-mp
- Touch point: `identity` — parts d'export `core.*` attendues, consommateur de `core.export.part_ready`, changés par la story 4 de cet epic ; owner: epic-comptes-et-profils
- Touch point: client Lit — créé par la voie frontend de E01 (stories 2, 4, 6, 8, 11) ; owner: epic-comptes-et-profils

## References

- parent — docs/initiative-messagerie/initiative-messagerie.md, sections Capabilities, OKRs, Invariants
- prd — docs/initiative-messagerie/prd-messagerie/prd-messagerie.md, sections Epic map E02, Shared nouns and seams
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md, sections Capability map, Contract index, AD-5, AD-12, AD-16
- architecture — docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md (AD-29 à AD-36)
- architecture — docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/contract.yaml
- adr — docs/adr/ADR-0002-bus-nats-et-outbox.md
- adr — docs/adr/ADR-0005-consommateur-sans-perte.md
- adr — docs/adr/ADR-0006-sujets-nats-core-hors-des-flux.md
- research — docs/veille/k6-test-de-charge.md

## Notes

- Decision: 2026-12-09 — `prd-epic` sauté : le PRD (Epic map, E02), les règles produit du 2026-12-09 et l'arch-epic tranchent le comportement. Source de E02-REQ-01 à E02-REQ-43.
- Decision: 2026-12-09 — INV-5 se lit ainsi : une demande d'ami de B vers A n'est jamais visible ni acceptable par A. B reçoit `201`, pour ne pas voir le blocage (AD-31). Porteur du produit.
- Decision: 2026-12-09 — Découpage en 8 stories, chacune backend ou frontend, jamais les deux, comme E01. Voie backend 1 à 5, voie frontend 6 à 8 ; chaque voie est une chaîne, car ses stories touchent le même code.
- Decision: 2026-12-09 — Stories backend 1 à 5 détaillées à l'inception. Stories frontend 6 à 8 détaillées au démarrage. Porteur du produit.
- Decision: 2026-12-09 — La voie frontend attend la voie frontend de E01 (story 11, dernière), qui crée le client Lit.
- Open question: `ux-epic` de E02 (Sally, `bmad-agent-ux-designer`) laissé ouvert par le porteur du produit. Sans lui, les stories 6 à 8 laissent les écrans au développeur. À trancher avant la story 6.
- Parked: PRD, Shared nouns — l'Amitié gagne l'état `removed` (retrait d'ami). John met le PRD à jour.
