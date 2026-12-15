---
type: epic
title: Serveurs et salons
parent: initiative-messagerie
covers: [E04, CAP-4, CAP-5]
okrs: [OKR-1, OKR-2]
invariants: [INV-1, INV-2, INV-3, INV-4, INV-6, INV-8]
sources:
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
companions:
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
  - docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md
  - docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml
after: []
refined: true
risk: high
---

# Serveurs et salons

## Description

Une communauté a son serveur, ses salons, ses catégories, et invite par lien ([Epic map, E04](../../prd-messagerie/prd-messagerie.md#e04-serveurs-et-salons)). L'epic reprend Espace et Membre de E03. Le chemin d'envoi de `core` reçoit l'étape `moderation_gate`, vide ; E09 y branche le classifieur (AD-8). Ses contrats sont dans l'[arch-epic](arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md) et son [contract.yaml](arch-epic-serveurs-et-salons/contract.yaml).

## Outcome

Un admin crée un serveur et ses salons, et un membre rejoint par lien d'invitation puis discute dans un salon en temps réel.

## OKRs

Bandes et mesure en production : [initiative, OKRs](../../initiative-messagerie.md#okrs).

| ID | Measure | Baseline | Passable | Good | Excellent | How Measured | Owning Stories |
| --- | --- | --- | --- | --- | --- | --- | --- |
| OKR-1 | Latence de livraison, p95 | aucune | ≤ 1 s | ≤ 300 ms | ≤ 100 ms | Test de charge k6 en fin d'epic : 50 connectés en 1 serveur de 50, puis 500 connectés en 10 serveurs de 50 (AD-51) ; en production, échantillons du client (AD-35) | 1, 6 |
| OKR-2 | Connectés simultanés avec OKR-1 au niveau Bon | aucune | 50 | 500 | 5 000 | Test de charge k6, clients simulés ; journaux de connexions de `gateway` (AD-35) | 6 |

## Invariants

Texte dans l'[initiative](../../initiative-messagerie.md#invariants).

- **INV-1 — Autorisation côté backend.**
- **INV-2 — Lecture réservée.**
- **INV-3 — Message confirmé, message persisté.**
- **INV-4 — Ordre unique.**
- **INV-6 — Bannissement.**
- **INV-8 — Journal d'audit.**

## Requirements

Règles tranchées par le porteur du produit le 2026-12-14 ([arch-epic, Invariants and decisions](arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md#invariants-and-decisions)). Bornes chiffrées et valeurs proposées : [contract.yaml](arch-epic-serveurs-et-salons/contract.yaml) (`limits`). Dans ces lignes, « ami » veut dire amitié acceptée, et « propriétaire » le propriétaire du serveur (AD-46).

Serveur

- **E04-REQ-01 — Création :** QUAND un utilisateur crée un serveur avec un nom, le système doit créer ce serveur avec un salon « général » hors catégorie.
- **E04-REQ-02 — Créateur propriétaire :** QUAND un utilisateur crée un serveur, le système doit faire de lui le seul propriétaire de ce serveur.
- **E04-REQ-03 — Plafond de serveurs :** SI une création, une entrée ou un ajout porte un utilisateur au-delà de 100 serveurs, ALORS le système doit refuser l'action.
- **E04-REQ-04 — Liste des serveurs :** QUAND un utilisateur ouvre sa liste d'espaces, le système doit afficher chaque serveur dont il est membre.
- **E04-REQ-05 — Liste des salons :** QUAND un membre ouvre le serveur, le système doit rendre catégories et salons dans l'ordre du propriétaire, avec sa position de lecture par salon.

Ajout et arrivée

- **E04-REQ-06 — Ajout d'un ami :** QUAND un membre ajoute un ami au serveur, le système doit faire de cet ami un membre.
- **E04-REQ-07 — Amis seuls :** SI un membre ajoute au serveur un utilisateur qui n'est pas son ami, ALORS le système doit refuser l'ajout.
- **E04-REQ-08 — Taille :** SI une entrée ou un ajout porte le serveur au-delà de 1 000 membres, ALORS le système doit refuser l'action.
- **E04-REQ-09 — Arrivée livrée :** QUAND un utilisateur entre dans un serveur, le système doit livrer son arrivée à chaque membre.
- **E04-REQ-10 — Historique complet :** QUAND un nouveau membre ouvre un salon, le système doit lui montrer tout l'historique de ce salon.

Messages dans un salon

- **E04-REQ-11 — Envoi :** QUAND un membre envoie un message conforme dans un salon, le système doit livrer ce message à chaque membre du serveur en temps réel.
- **E04-REQ-12 — Règles des MP :** Le système doit appliquer aux messages de salon les règles de contenu, d'édition, de suppression, d'historique et de rattrapage des MP (E02-REQ-22 à E02-REQ-30).
- **E04-REQ-13 — Sans amitié :** PENDANT QU'un utilisateur est membre d'un serveur, le système doit lui permettre de lire et d'écrire dans chaque salon sans amitié ni effet de blocage.
- **E04-REQ-14 — Serveur d'autrui :** SI un non-membre accède à un serveur, un salon ou une catégorie, ALORS le système doit répondre comme pour un serveur inexistant.
- **E04-REQ-15 — Retrait fermé :** SI un utilisateur retire le message d'un autre membre dans un salon, ALORS le système doit refuser le retrait.
- **E04-REQ-16 — Saisie :** QUAND un membre tape dans un salon, le système doit afficher « en train d'écrire » aux autres membres du serveur.
- **E04-REQ-17 — Lecture privée :** QUAND un membre lit un salon, le système doit garder sa position de lecture sans la montrer aux autres membres.

Porte de modération

- **E04-REQ-18 — Porte de modération :** QUAND un message de salon est créé ou édité, le système doit le soumettre à la porte de modération avant toute livraison.
- **E04-REQ-19 — Porte vide :** PENDANT QU'aucun classifieur n'est branché, la porte de modération doit laisser livrer chaque message sans délai ajouté.
- **E04-REQ-20 — MP et groupes hors porte :** Le système doit livrer les MP et les messages de groupe sans passer par la porte de modération.

Liens d'invitation

- **E04-REQ-21 — Création d'un lien :** QUAND un membre crée un lien d'invitation, le système doit lui rendre un code avec la durée et le nombre d'utilisations choisis.
- **E04-REQ-22 — Choix proposés :** SI une durée ou un nombre d'utilisations sort des valeurs proposées, ALORS le système doit refuser la création du lien.
- **E04-REQ-23 — Aperçu :** QUAND un utilisateur connecté ouvre un lien actif, le système doit lui montrer le nom, la photo et le nombre de membres du serveur.
- **E04-REQ-24 — Entrée par lien :** QUAND un non-membre accepte un lien actif, le système doit faire de lui un membre du serveur.
- **E04-REQ-25 — Utilisation comptée :** QUAND un non-membre entre par un lien, le système doit compter une utilisation de ce lien.
- **E04-REQ-26 — Membre qui accepte :** QUAND un membre accepte un lien de son serveur, même expiré, révoqué ou épuisé, le système doit lui rendre le serveur sans compter d'utilisation.
- **E04-REQ-27 — Lien inactif :** SI un non-membre ouvre ou accepte un lien expiré, révoqué ou épuisé, ALORS le système doit rendre le même refus pour les trois cas.
- **E04-REQ-28 — Révocation :** QUAND le propriétaire ou le créateur révoque un lien, le système doit refuser toute entrée ultérieure d'un non-membre par ce lien.
- **E04-REQ-29 — Révocation réservée :** SI un membre révoque un lien qu'il n'a pas créé sans être propriétaire, ALORS le système doit refuser la révocation.
- **E04-REQ-30 — Liens visibles :** QUAND un membre liste les liens actifs, le système doit montrer tous les liens au propriétaire et ses seuls liens à un autre membre.

Organisation du serveur

- **E04-REQ-31 — Catégories :** QUAND le propriétaire crée, renomme ou supprime une catégorie, le système doit livrer la nouvelle organisation à chaque membre.
- **E04-REQ-32 — Salons :** QUAND le propriétaire crée, renomme ou supprime un salon, le système doit livrer la nouvelle organisation à chaque membre.
- **E04-REQ-33 — Ordre :** QUAND le propriétaire réordonne catégories et salons, le système doit livrer ce même ordre à chaque membre.
- **E04-REQ-34 — Ordre périmé :** SI un réordonnancement ne liste pas exactement les catégories et les salons actuels, ALORS le système doit le refuser sans rien changer.
- **E04-REQ-35 — Catégorie supprimée :** QUAND le propriétaire supprime une catégorie, le système doit placer ses salons hors catégorie.
- **E04-REQ-36 — Salon supprimé :** QUAND le propriétaire supprime un salon, le système doit effacer ses messages et ses positions de lecture.
- **E04-REQ-37 — Plafonds d'organisation :** SI une création porte le serveur au-delà de 100 salons ou de 50 catégories, ALORS le système doit refuser la création.

Personnalisation et suppression du serveur

- **E04-REQ-38 — Nom :** QUAND le propriétaire change le nom du serveur, le système doit livrer ce nom à chaque membre.
- **E04-REQ-39 — Photo et fond :** QUAND le propriétaire pose ou retire la photo ou le fond du serveur, le système doit livrer ce changement à chaque membre.
- **E04-REQ-40 — Image libérée :** QUAND une photo ou un fond de serveur est remplacé, retiré ou perd son serveur, le système doit effacer l'ancien fichier.
- **E04-REQ-41 — Actions réservées :** SI un membre autre que le propriétaire règle, organise ou supprime le serveur, ou en transfère la propriété, ALORS le système doit refuser l'action.
- **E04-REQ-42 — Suppression du serveur :** QUAND le propriétaire supprime le serveur, le système doit effacer ses salons, ses catégories, ses messages, ses membres et ses liens d'invitation.
- **E04-REQ-43 — Suppression livrée :** QUAND le propriétaire supprime le serveur, le système doit livrer la fin d'accès à chaque ancien membre.
- **E04-REQ-44 — Suppression hors journal :** QUAND le propriétaire supprime le serveur, le système doit laisser le journal d'audit inchangé.

Membres et propriétaire

- **E04-REQ-45 — Liste des membres :** QUAND un membre ouvre la liste des membres, le système doit afficher chaque membre avec son pseudo, son rôle de propriétaire et sa présence.
- **E04-REQ-46 — Pseudo :** QUAND un membre règle son pseudo de serveur, le système doit livrer ce pseudo à chaque membre.
- **E04-REQ-47 — Pseudo par le propriétaire :** QUAND le propriétaire règle le pseudo de serveur d'un membre, le système doit livrer ce pseudo à chaque membre.
- **E04-REQ-48 — Pseudo d'autrui :** SI un membre autre que le propriétaire règle le pseudo d'un autre membre, ALORS le système doit refuser le changement.
- **E04-REQ-49 — Départ :** QUAND un membre autre que le propriétaire quitte le serveur, le système doit lui retirer l'accès au serveur.
- **E04-REQ-50 — Propriétaire retenu :** SI le propriétaire quitte le serveur, ALORS le système doit refuser le départ.
- **E04-REQ-51 — Messages gardés :** QUAND un membre quitte le serveur, le système doit garder ses messages dans les salons.
- **E04-REQ-52 — Liens gardés :** QUAND le créateur d'un lien quitte le serveur, le système doit garder ce lien valide.
- **E04-REQ-53 — Exclusion fermée :** SI un utilisateur exclut un membre d'un serveur, ALORS le système doit refuser l'exclusion. Remplacée par E05 : l'exclusion d'un serveur est ouverte au droit `kick_members` et à la hiérarchie des rangs (contrat E05, `DELETE /spaces/{id}/members/{user_id}`).
- **E04-REQ-54 — Transfert :** QUAND le propriétaire transfère son rôle à un membre, le système doit faire de ce membre le seul propriétaire.
- **E04-REQ-55 — Journal du transfert :** QUAND le propriétaire transfère son rôle, le système doit inscrire ce transfert au journal d'audit.

Exigences de E01 vérifiées ici, texte et ID repris de l'[epic E01](../epic-comptes-et-profils/epic-comptes-et-profils.md#requirements). E04 les vérifie pour les membres de serveur et pour les données de serveur dans `core`.

- **E01-REQ-31 — Invisible :** PENDANT QU'un utilisateur a choisi l'état hors ligne, le système doit l'afficher hors ligne à tous les autres utilisateurs.
- **E01-REQ-33 — Livraison de la présence :** QUAND l'état affiché d'un utilisateur change, le système doit livrer ce nouvel état à ses amis et aux membres de ses groupes et serveurs.
- **E01-REQ-45 — Présence cachée :** SI un utilisateur n'a avec un autre ni amitié, ni groupe, ni serveur commun, ALORS le système doit lui cacher la présence de cet autre.
- **E01-REQ-36 — Contenu de l'export :** Le système doit inclure dans l'export, en fichiers CSV, les données sur l'utilisateur que détient chaque service.
- **E01-REQ-42 — Données d'un compte supprimé :** QUAND un compte est supprimé, chaque service doit effacer ou anonymiser ses données sur ce compte, selon OQ-8.

Compte supprimé et export

- **E04-REQ-56 — Compte supprimé :** QUAND un compte est supprimé, le système doit le retirer de chaque serveur.
- **E04-REQ-57 — Succession :** QUAND le compte du propriétaire est supprimé, le système doit donner le rôle au membre entré le plus tôt.
- **E04-REQ-58 — Serveur vide :** QUAND le compte du seul membre d'un serveur est supprimé, le système doit supprimer ce serveur.
- **E04-REQ-59 — Liens d'un compte supprimé :** QUAND un compte est supprimé, le système doit garder valides les liens d'invitation qu'il a créés.
- **E04-REQ-60 — Export des appartenances :** QUAND un utilisateur demande l'export de ses données, le système doit y inclure ses appartenances aux serveurs.
- **E04-REQ-61 — Export des liens :** QUAND un utilisateur demande l'export de ses données, le système doit y inclure les liens d'invitation qu'il a créés.

Mesure

- **E04-REQ-62 (OKR-1) — Latence en charge :** PENDANT QUE 50 membres d'un serveur sont connectés, le système doit livrer 95 % des messages de salon en 1 s au plus.
- **E04-REQ-63 (OKR-1, OKR-2) — Rapport de charge :** QUAND le test de charge finit, son rapport doit donner, à 50 et 500 connectés, le p95, l'écart à 300 ms et les connexions.

## Done when

- Un propriétaire crée un serveur, des catégories et des salons. Il personnalise le serveur : nom, photo, fond. Chaque membre porte un pseudo propre au serveur.
- Un membre rejoint le serveur par un lien d'invitation, qui porte une expiration et un nombre d'utilisations, puis discute dans un salon.
- Les membres d'un serveur voient la présence les uns des autres ; un membre invisible apparaît hors ligne (E01-REQ-31, E01-REQ-33).
- Chaque message de salon traverse l'étape `moderation_gate`, vide (AD-8, AD-49).
- Le propriétaire transfère son rôle, et le transfert entre au journal d'audit (INV-8). Personne n'exclut un membre ni ne retire un message avant E05.
- Après la suppression d'un compte, il n'est plus membre d'aucun serveur ; un serveur dont il était le seul membre n'existe plus.
- Le test de charge à 50 utilisateurs connectés tient OKR-1 Passable (≤ 1 s au p95) et rapporte OKR-2.
- Le même test mesure OKR-1 à 500 connectés. S'il manque OKR-1 Bon, la livraison par conversation se décide par ADR (arch-spine, Explicitly deferred decisions).

## Boundaries

- Non-goal: rôles, droits, exclusion, bannissement et retrait d'un message par un modérateur : epic-droits-et-moderation-manuelle.
- Non-goal: classifieur branché sur `moderation_gate`, états `pending` et `in_review` : epic-moderation-automatique (AD-49).
- Non-goal: « vu » dans un salon : le PRD l'exclut (AD-50).
- Non-goal: purge des liens d'invitation inactifs : choix du porteur du produit du 2026-12-14, rouvert au-delà de 100 000 liens.
- Non-goal: diffusion vers un serveur de plus de 50 membres mesurée en charge : epic-notifications-et-recherche (arch-spine, Explicitly deferred decisions).
- Touch point: `media` — buts `space_icon` et `space_background` et consommateur de `core.file.released`, repris sans changement (AD-43) ; owner: epic-comptes-et-profils
- Touch point: `identity` — part d'export `core.invites`, ajoutée par la story 5 de cet epic ; owner: epic-comptes-et-profils
- Touch point: client Lit — repris après la voie frontend de E03 (stories 7 et 8) ; owner: epic-comptes-et-profils

## References

- parent — docs/initiative-messagerie/initiative-messagerie.md, sections Capabilities, Invariants, Notes
- prd — docs/initiative-messagerie/prd-messagerie/prd-messagerie.md, sections Epic map E04, Shared nouns and seams
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md, sections Capability map, Contract index, AD-3, AD-8
- architecture — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md (AD-46 à AD-51)
- architecture — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml
- architecture — docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md (AD-37 à AD-44)
- adr — docs/adr/ADR-0001-decoupage-en-services.md
- research — docs/veille/k6-test-de-charge.md

## Notes

- Decision: 2026-12-14 — `prd-epic` sauté : le PRD (Epic map, E04), les règles du porteur du produit du 2026-12-14 et l'arch-epic final tranchent le comportement. Source de E04-REQ-01 à E04-REQ-63.
- Decision: 2026-12-14 — INV-8 lie E04 : le transfert du rôle de propriétaire entre au journal d'audit (AD-46). La suppression d'un serveur n'y entre pas (AD-42).
- Decision: 2026-12-14 — Découpage : voie backend 1 à 6, en chaîne, car chaque story touche le code de `core` ; voie frontend 7 et 8, en entrées fines. Porteur du produit.
- Decision: 2026-12-14 — Stories backend 1 à 6 détaillées à l'inception. Stories frontend 7 et 8 détaillées au démarrage, avec une description minimale. Porteur du produit.
- Decision: 2026-12-14 — La story 1 ouvre l'ajout direct d'un ami : un salon se vérifie à plusieurs membres avant les liens d'invitation. La story 2 fait passer l'acceptation d'un lien par la même fonction d'entrée (AD-48).
- Decision: 2026-12-14 — Les stories 3 et 4 généralisent toutes deux le contrôle d'admin de E03 au propriétaire : elles s'enchaînent. La story 5 réutilise la suppression du serveur et la libération de ses images (story 3), puis la succession et le départ (story 4).
- Decision: 2026-12-14 — Le test de charge (story 6) attend la story 4, qui étend la présence aux co-membres d'un serveur : le test charge cette diffusion. Il n'attend pas la story 5, qui ne touche pas le chemin de livraison.
- Decision: 2026-12-14 — La voie backend attend la story 3.5, dernière story de E03 sur le code de `core`. La voie frontend attend la voie frontend de E03 (story 3.8).
- Decision: 2026-12-14 — INV-6 lie E04 par la fonction d'entrée unique (AD-48) : la story 2 prouve que le lien et l'ajout direct rendent les mêmes refus.
- Parked: INV-6 — refus d'un banni à l'entrée : E05 l'ajoute à la fonction d'entrée unique (AD-48).
- Decision: 2026-12-14 — Suggestions de relecture écartées : codes HTTP hors des lignes de l'epic (ils vivent dans les stories et le contrat) ; E04-REQ-12 garde la forme de E03-REQ-28 ; l'arch-epic et son contrat restent à Winston.
- Open question: `ux-epic` de E04 (Sally, `bmad-agent-ux-designer`) absent. Sans lui, les stories 7 et 8 laissent les écrans au développeur. À trancher avant la story 7.
