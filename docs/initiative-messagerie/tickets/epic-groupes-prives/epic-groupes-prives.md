---
type: epic
title: Groupes privés
parent: initiative-messagerie
covers: [E03, CAP-4, CAP-5]
okrs: [OKR-1, OKR-2]
invariants: [INV-1, INV-2, INV-3, INV-4, INV-7, INV-8]
sources:
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
companions:
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml
after: []
refined: true
risk: medium
---

# Groupes privés

## Description

Des amis discutent à plusieurs dans un groupe privé que son admin règle ([Epic map, E03](../../prd-messagerie/prd-messagerie.md#e03-groupes-privés)). L'epic définit Espace et Membre, que E04 reprend (AD-37). Il ouvre aussi le journal d'audit, que E05 étend ([initiative, Notes](../../initiative-messagerie.md#notes)). Ses contrats sont dans l'[arch-epic](arch-epic-groupes-prives/arch-epic-groupes-prives.md) et son [contract.yaml](arch-epic-groupes-prives/contract.yaml).

## Outcome

Un admin crée un groupe privé, le personnalise, règle qui ajoute des membres et retire un message, et les membres y discutent en temps réel.

## OKRs

Bandes et mesure en production : [initiative, OKRs](../../initiative-messagerie.md#okrs).

| ID | Measure | Baseline | Passable | Good | Excellent | How Measured | Owning Stories |
| --- | --- | --- | --- | --- | --- | --- | --- |
| OKR-1 | Latence de livraison, p95 | aucune | ≤ 1 s | ≤ 300 ms | ≤ 100 ms | Test de charge k6 en fin d'epic, 10 groupes de 5 ; en production, échantillons du client (AD-35) | 1, 6 |
| OKR-2 | Connectés simultanés avec OKR-1 au niveau Bon | aucune | 50 | 500 | 5 000 | Test de charge k6, clients simulés ; journaux de connexions de `gateway` (AD-35) | 6 |

## Invariants

Texte dans l'[initiative](../../initiative-messagerie.md#invariants).

- **INV-1 — Autorisation côté backend.**
- **INV-2 — Lecture réservée.**
- **INV-3 — Message confirmé, message persisté.**
- **INV-4 — Ordre unique.**
- **INV-7 — Suppression et retrait effectifs.**
- **INV-8 — Journal d'audit.**

## Requirements

Règles tranchées par le porteur du produit le 2026-12-11 ([arch-epic, Invariants and decisions](arch-epic-groupes-prives/arch-epic-groupes-prives.md#invariants-and-decisions)). Bornes chiffrées : [contract.yaml](arch-epic-groupes-prives/contract.yaml) (`limits`). Dans ces lignes, « ami » veut dire amitié acceptée, et « admin » l'admin du groupe.

Création et composition

- **E03-REQ-01 — Création :** QUAND un utilisateur crée un groupe avec 1 à 9 de ses amis, le système doit créer ce groupe avec ces amis pour membres.
- **E03-REQ-02 — Créateur admin :** QUAND un utilisateur crée un groupe, le système doit faire de lui l'admin de ce groupe.
- **E03-REQ-03 — Groupe sans ami :** SI une création de groupe ne nomme aucun ami, ALORS le système doit refuser la création.
- **E03-REQ-04 — Amis seuls :** SI un acteur ajoute à un groupe un utilisateur qui n'est pas son ami, ALORS le système doit refuser l'ajout.
- **E03-REQ-05 — Blocage invisible :** SI un blocage a mis fin à l'amitié avec l'utilisateur ajouté, ALORS le système doit rendre le même refus qu'envers un non-ami.
- **E03-REQ-06 — Taille :** SI un ajout porte un groupe au-delà de 10 membres, admin compris, ALORS le système doit refuser l'ajout.
- **E03-REQ-07 — Déjà membre :** SI un acteur ajoute un membre du groupe, ALORS le système doit refuser l'ajout.
- **E03-REQ-08 — Ajout :** QUAND un membre autorisé ajoute un ami au groupe, le système doit faire de cet ami un membre.
- **E03-REQ-09 — Réglage d'ajout :** QUAND l'admin choisit « seul l'admin ajoute » ou « tout membre ajoute », le système doit appliquer ce réglage aux ajouts suivants.
- **E03-REQ-10 — Ajout réservé :** SI un membre autre que l'admin ajoute un membre pendant le réglage « seul l'admin ajoute », ALORS le système doit refuser l'ajout.
- **E03-REQ-11 — Historique complet :** QUAND un nouveau membre ouvre le groupe, le système doit lui montrer tout l'historique du groupe.
- **E03-REQ-12 — Liste des groupes :** QUAND un utilisateur ouvre sa liste de groupes, le système doit afficher chaque groupe dont il est membre.

Personnalisation

- **E03-REQ-13 — Nom :** QUAND l'admin change le nom du groupe, le système doit livrer ce nom à chaque membre.
- **E03-REQ-14 — Photo et fond :** QUAND l'admin pose ou retire la photo ou le fond du groupe, le système doit livrer ce changement à chaque membre.
- **E03-REQ-15 — Image libérée :** QUAND une photo ou un fond de groupe est remplacé, retiré ou perd son groupe, le système doit effacer l'ancien fichier.
- **E03-REQ-16 — Réglages réservés :** SI un membre autre que l'admin change le nom, la photo, le fond ou le réglage d'ajout, ALORS le système doit refuser le changement.
- **E03-REQ-17 — Pseudo :** QUAND un membre règle son pseudo de groupe, le système doit livrer ce pseudo à chaque membre du groupe.
- **E03-REQ-18 — Pseudo par l'admin :** QUAND l'admin règle le pseudo de groupe d'un membre, le système doit livrer ce pseudo à chaque membre du groupe.
- **E03-REQ-19 — Pseudo d'autrui :** SI un membre autre que l'admin règle le pseudo d'un autre membre, ALORS le système doit refuser le changement.

Départ, exclusion et admin

- **E03-REQ-20 — Départ :** QUAND un membre quitte le groupe, le système doit lui retirer l'accès au groupe.
- **E03-REQ-21 — Exclusion :** QUAND l'admin exclut un membre, le système doit retirer à ce membre l'accès au groupe.
- **E03-REQ-22 — Exclusion réservée :** SI un membre autre que l'admin exclut un membre, ALORS le système doit refuser l'exclusion.
- **E03-REQ-23 — Messages gardés :** QUAND un membre quitte le groupe ou en est exclu, le système doit garder ses messages dans le groupe.
- **E03-REQ-24 — Transfert :** QUAND l'admin transfère son rôle à un membre, le système doit faire de ce membre le seul admin.
- **E03-REQ-25 — Succession :** QUAND l'admin quitte le groupe, le système doit donner le rôle au successeur désigné, sinon au membre le plus ancien.
- **E03-REQ-26 — Dernier membre :** QUAND le dernier membre quitte le groupe, le système doit supprimer le groupe.

Messages dans un groupe

- **E03-REQ-27 — Envoi :** QUAND un membre envoie un message conforme dans un groupe, le système doit livrer ce message à chaque membre en temps réel.
- **E03-REQ-28 — Règles des MP :** Le système doit appliquer aux messages de groupe les règles de contenu, d'édition, de suppression, d'historique et de rattrapage des MP (E02-REQ-22 à E02-REQ-30).
- **E03-REQ-29 — Sans amitié :** PENDANT QU'un utilisateur est membre d'un groupe, le système doit lui permettre de lire et d'écrire sans amitié ni effet de blocage.
- **E03-REQ-30 — Groupe d'autrui :** SI un non-membre demande à lire, écrire ou régler un groupe, ALORS le système doit répondre comme pour un groupe inexistant.
- **E03-REQ-31 — « Vu par N » :** QUAND un membre lit un message du groupe, le système doit montrer à chaque membre le nombre de membres qui l'ont lu.
- **E03-REQ-32 — Saisie :** QUAND un membre tape dans le groupe, le système doit afficher « en train d'écrire » aux autres membres.

Retrait d'un message et journal d'audit

- **E03-REQ-33 — Retrait :** QUAND l'admin retire un message du groupe, le système doit effacer son contenu de chaque lecture ultérieure.
- **E03-REQ-34 — Retrait livré :** QUAND l'admin retire un message du groupe, le système doit livrer ce retrait à chaque membre.
- **E03-REQ-35 — Retrait réservé :** SI un membre autre que l'admin retire un message, ALORS le système doit refuser le retrait.
- **E03-REQ-36 — Message retiré figé :** SI l'auteur édite ou supprime un message retiré, ALORS le système doit refuser l'action.
- **E03-REQ-37 — Journal :** QUAND l'admin retire un message, exclut un membre ou transfère son rôle, le système doit inscrire cette action au journal d'audit.
- **E03-REQ-38 — Journal discret :** Le système doit tenir hors du journal d'audit le texte des messages, les noms et les pseudos.
- **E03-REQ-39 — Journal gardé :** QUAND un groupe est supprimé, le système doit garder ses lignes du journal d'audit.

Présence et membres

- **E03-REQ-40 — Liste des membres :** QUAND un membre ouvre la liste des membres du groupe, le système doit afficher chaque membre avec son pseudo et sa présence.

Exigences de E01 vérifiées ici, texte et ID repris de l'[epic E01](../epic-comptes-et-profils/epic-comptes-et-profils.md#requirements). E03 les vérifie pour les membres de groupe et pour les données de groupe dans `core`.

- **E01-REQ-31 — Invisible :** PENDANT QU'un utilisateur a choisi l'état hors ligne, le système doit l'afficher hors ligne à tous les autres utilisateurs.
- **E01-REQ-33 — Livraison de la présence :** QUAND l'état affiché d'un utilisateur change, le système doit livrer ce nouvel état à ses amis et aux membres de ses groupes et serveurs.
- **E01-REQ-45 — Présence cachée :** SI un utilisateur n'a avec un autre ni amitié, ni groupe, ni serveur commun, ALORS le système doit lui cacher la présence de cet autre.
- **E01-REQ-36 — Contenu de l'export :** Le système doit inclure dans l'export, en fichiers CSV, les données sur l'utilisateur que détient chaque service.
- **E01-REQ-42 — Données d'un compte supprimé :** QUAND un compte est supprimé, chaque service doit effacer ou anonymiser ses données sur ce compte, selon OQ-8.

Compte supprimé et export

- **E03-REQ-41 — Compte supprimé :** QUAND un compte est supprimé, le système doit le retirer de chaque groupe, avec la succession d'admin et la suppression d'un groupe vide.
- **E03-REQ-42 — Journal anonymisé :** QUAND un compte est supprimé, le système doit remplacer son identifiant dans le journal d'audit par un pseudonyme.
- **E03-REQ-43 — Export :** QUAND un utilisateur demande l'export de ses données, le système doit y inclure ses appartenances aux groupes.

Mesure

- **E03-REQ-44 (OKR-1, OKR-2) — Latence en charge :** PENDANT QUE 50 utilisateurs sont connectés en 10 groupes de 5, le système doit livrer 95 % des messages de groupe en 1 s au plus.

## Done when

- Un admin crée un groupe avec des amis et lui donne un nom, une photo et un fond. Chaque membre y porte un pseudo propre au groupe.
- Les membres d'un groupe voient la présence les uns des autres ; un membre invisible apparaît hors ligne (E01-REQ-33).
- L'admin choisit « seul l'admin ajoute des membres » ou « tout membre ajoute des membres », et le backend applique ce réglage (INV-1).
- Un membre exclu ou parti ne lit plus le groupe (INV-2). Le départ de l'admin passe son rôle à un autre membre.
- L'admin retire un message. Son contenu n'apparaît plus dans aucune lecture ultérieure (INV-7), et l'action entre au journal d'audit (INV-8, AD-14).
- Après la suppression d'un compte, il n'est plus membre d'aucun groupe et son identifiant n'apparaît plus dans le journal d'audit.
- Le test de charge en fin d'epic tient OKR-1 Passable (≤ 1 s au p95) avec 50 connectés en 10 groupes de 5 et rapporte OKR-2.

## Boundaries

- Non-goal: droits personnalisables par membre (inviter, mute temporaire, bannir) : epic-droits-et-moderation-manuelle.
- Non-goal: lecture du journal d'audit (route et écran) : epic-droits-et-moderation-manuelle (AD-42).
- Non-goal: messages système (« X a rejoint ») : choix du porteur du produit du 2026-12-11.
- Non-goal: classifieur dans les groupes privés (OQ-1).
- Touch point: `media` — buts `space_icon` et `space_background`, route `/space-images`, consommateur de `core.file.released`, changés par la story 4 de cet epic ; owner: epic-comptes-et-profils
- Touch point: `identity` — part d'export `core.memberships`, ajoutée par la story 5 de cet epic ; owner: epic-comptes-et-profils
- Touch point: client Lit — voie frontend de E02 (stories 6 à 8) ; owner: epic-amis-et-mp

## References

- parent — docs/initiative-messagerie/initiative-messagerie.md, sections Capabilities, Invariants, Notes
- prd — docs/initiative-messagerie/prd-messagerie/prd-messagerie.md, sections Epic map E03, Shared nouns and seams
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md, sections Capability map, AD-10, AD-14
- architecture — docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md (AD-37 à AD-45)
- architecture — docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml
- architecture — docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md (AD-29 à AD-36)
- research — docs/veille/k6-test-de-charge.md

## Notes

- Decision: 2026-12-11 — `prd-epic` sauté : le PRD (Epic map, E03), les règles produit du 2026-12-11 et l'arch-epic tranchent le comportement. Source de E03-REQ-01 à E03-REQ-44.
- Decision: 2026-12-11 — Découpage : voie backend 1 à 6, en chaîne, car chaque story touche le code de `core` ; voie frontend 7 et 8, en entrées fines. Porteur du produit.
- Decision: 2026-12-11 — Stories backend 1 à 6 détaillées à l'inception. Stories frontend 7 et 8 détaillées au démarrage. Porteur du produit.
- Decision: 2026-12-11 — Le journal d'audit naît en story 2 avec `message.removed` seul. La story 3 y ajoute `member.excluded` et `admin.transferred`.
- Decision: 2026-12-11 — La personnalisation (story 4) suit la gestion des membres (story 3) : la suppression d'un groupe vide libère ses images.
- Decision: 2026-12-11 — La voie frontend attend la voie frontend de E02 (story 8, dernière).
- Open question: `ux-epic` de E03 (Sally, `bmad-agent-ux-designer`) absent. Sans lui, les stories 7 et 8 laissent les écrans au développeur. À trancher avant la story 7.
- Parked: PRD, Shared nouns — le Journal d'audit appartient à E03, puis E05 l'étend (décision de l'initiative du 2026-12-08). John met le PRD à jour.
