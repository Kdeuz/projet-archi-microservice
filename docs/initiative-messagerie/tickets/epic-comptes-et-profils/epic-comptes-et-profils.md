---
type: epic
title: Comptes et profils
parent: initiative-messagerie
covers: [E01, CAP-1, CAP-2]
okrs: []
invariants: [INV-12]
sources:
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
companions:
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml
after: []
refined: true
risk: medium
---

# Comptes et profils

## Description

Un visiteur crée un compte, se connecte, règle son profil et sa présence ([Epic map, E01](../../prd-messagerie/prd-messagerie.md#e01-comptes-et-profils)). L'epic pose aussi le socle des epics suivants : pile `compose`, services `web`, `identity`, `gateway` et `media`, outbox vers NATS (AD-6), jeton d'accès (AD-7), envoi de fichier avec URL signée (AD-10). Ses contrats sont listés dans le [Contract index](../../arch-spine-messagerie/arch-spine-messagerie.md#contract-index).

## Outcome

Un visiteur devient un utilisateur connecté, avec profil et présence, et garde la maîtrise de ses données par l'export et la suppression du compte.

## OKRs

Aucun OKR porté par cet epic.

## Invariants

Texte dans l'[initiative](../../initiative-messagerie.md#invariants).

- **INV-12 — Mot de passe.**

## Requirements

Règles tranchées par le porteur du produit le 2026-12-08 (voir Notes). Les bornes chiffrées non tranchées vivent en configuration (voir Notes, Assumption).

- **E01-REQ-01 — Inscription :** QUAND un visiteur soumet un e-mail, un pseudo et un mot de passe conformes, le système doit créer un compte non vérifié.
- **E01-REQ-02 — Lien de vérification :** QUAND le système crée un compte, il doit envoyer un lien de vérification à l'e-mail de ce compte.
- **E01-REQ-03 — Activation :** QUAND un visiteur ouvre un lien de vérification non expiré, le système doit activer le compte.
- **E01-REQ-04 — Compte non vérifié :** SI le titulaire d'un compte non vérifié tente de se connecter, ALORS le système doit refuser la connexion et proposer un nouveau lien de vérification.
- **E01-REQ-05 — Pseudo pris :** SI le pseudo demandé appartient déjà à un autre compte, ALORS le système doit refuser l'inscription ou le changement de pseudo.
- **E01-REQ-06 — E-mail pris :** SI l'e-mail d'une inscription appartient déjà à un compte, ALORS le système doit répondre comme pour une inscription réussie et prévenir ce compte.
- **E01-REQ-07 — Caractères du pseudo :** SI un pseudo contient un caractère autre que `a-z`, `0-9`, `_` ou `.`, ALORS le système doit refuser ce pseudo.
- **E01-REQ-44 — Longueur du pseudo :** SI un pseudo compte moins de 3 ou plus de 15 caractères, ALORS le système doit refuser ce pseudo.
- **E01-REQ-08 — Longueur du mot de passe :** SI un mot de passe compte moins de 4 ou plus de 15 caractères, ALORS le système doit refuser ce mot de passe.
- **E01-REQ-09 — Connexion :** QUAND un utilisateur soumet son e-mail ou son pseudo avec le bon mot de passe, le système doit ouvrir une session.
- **E01-REQ-10 — Identifiants faux :** SI l'identifiant ou le mot de passe soumis est faux, ALORS le système doit refuser la connexion sans dire lequel des deux est faux.
- **E01-REQ-11 — Limite des connexions :** SI un identifiant ou une adresse IP dépasse la limite de débit des connexions, ALORS le système doit refuser ses tentatives pendant la fenêtre.
- **E01-REQ-12 — Limite des e-mails :** SI une adresse e-mail dépasse la limite de débit des envois, ALORS le système doit refuser ses nouvelles demandes d'e-mail pendant la fenêtre.
- **E01-REQ-13 — Déconnexion :** QUAND un utilisateur se déconnecte, le système doit fermer sa session sur cet appareil.
- **E01-REQ-14 — Lien de réinitialisation :** QUAND un visiteur demande à réinitialiser un mot de passe, le système doit envoyer à l'e-mail du compte un lien valable 15 minutes.
- **E01-REQ-15 — Réponse uniforme :** QUAND un visiteur demande une réinitialisation, le système doit afficher la même réponse, que l'e-mail appartienne à un compte ou non.
- **E01-REQ-16 — Lien de changement de mot de passe :** QUAND un utilisateur connecté demande à changer son mot de passe, le système doit envoyer un lien de changement à son e-mail.
- **E01-REQ-17 — Nouveau mot de passe :** QUAND un utilisateur soumet un mot de passe conforme par un lien de réinitialisation ou de changement, le système doit remplacer son mot de passe.
- **E01-REQ-18 — Sessions fermées :** QUAND un utilisateur réinitialise ou change son mot de passe, le système doit fermer ses sessions ouvertes sur les autres appareils.
- **E01-REQ-19 — Changement d'e-mail :** QUAND un utilisateur connecté demande à changer son e-mail, le système doit envoyer un lien de confirmation à la nouvelle adresse.
- **E01-REQ-20 — Adresse prise :** SI la nouvelle adresse appartient déjà à un autre compte, ALORS le système doit refuser le changement d'e-mail.
- **E01-REQ-21 — Nouvel e-mail :** QUAND un utilisateur ouvre un lien de confirmation non expiré, le système doit remplacer l'e-mail du compte par la nouvelle adresse.
- **E01-REQ-22 — Avis à l'ancienne adresse :** QUAND le système remplace l'e-mail d'un compte, il doit envoyer un avis de changement à l'ancienne adresse.
- **E01-REQ-23 — Lien périmé :** SI un lien reçu par e-mail a expiré ou a déjà servi, ALORS le système doit refuser l'action de ce lien.
- **E01-REQ-24 — Changement de pseudo :** QUAND un utilisateur soumet un nouveau pseudo libre et conforme, le système doit remplacer son pseudo global.
- **E01-REQ-25 — Avatar :** QUAND un utilisateur envoie une image JPEG ou PNG sous la taille maximale, le système doit en faire son avatar.
- **E01-REQ-26 — Avatar refusé :** SI le contenu d'un fichier d'avatar n'est pas une image JPEG ou PNG, ou dépasse la taille maximale, ALORS le système doit refuser ce fichier.
- **E01-REQ-27 — Avatar par défaut :** PENDANT QU'un utilisateur n'a aucun avatar, le système doit afficher l'avatar par défaut.
- **E01-REQ-28 — États choisis :** QUAND un utilisateur choisit l'état en ligne, absent, ne pas déranger ou hors ligne, le système doit appliquer cet état.
- **E01-REQ-29 — Absent :** QUAND un utilisateur en ligne reste inactif pendant la durée d'inactivité, le système doit afficher son état absent.
- **E01-REQ-30 — Retour d'activité :** QUAND un utilisateur absent par inactivité redevient actif, le système doit rétablir l'état qu'il a choisi.
- **E01-REQ-31 — Invisible :** PENDANT QU'un utilisateur a choisi l'état hors ligne, le système doit l'afficher hors ligne à tous les autres utilisateurs.
- **E01-REQ-32 — Sans connexion :** QUAND un utilisateur ferme sa dernière connexion, le système doit afficher son état hors ligne.
- **E01-REQ-33 — Livraison de la présence :** QUAND l'état affiché d'un utilisateur change, le système doit livrer ce nouvel état à ses amis et aux membres de ses groupes et serveurs.
- **E01-REQ-45 — Présence cachée :** SI un utilisateur n'a avec un autre ni amitié, ni groupe, ni serveur commun, ALORS le système doit lui cacher la présence de cet autre.
- **E01-REQ-34 — Demande d'export :** QUAND un utilisateur demande l'export de ses données, le système doit lui annoncer le délai de préparation.
- **E01-REQ-35 — Délai tenu :** Le système doit rendre chaque export prêt avant la fin du délai annoncé.
- **E01-REQ-36 — Contenu de l'export :** Le système doit inclure dans l'export, en fichiers CSV, les données sur l'utilisateur que détient chaque service.
- **E01-REQ-37 — Téléchargement :** QUAND un export est prêt, le système doit le proposer au téléchargement à son titulaire.
- **E01-REQ-38 — Export réservé :** SI un autre utilisateur que le titulaire demande un fichier d'export, ALORS le système doit refuser le téléchargement.
- **E01-REQ-39 — Confirmation de suppression :** SI le mot de passe saisi pour confirmer la suppression du compte est faux, ALORS le système doit refuser la suppression.
- **E01-REQ-40 — Suppression :** QUAND un utilisateur confirme la suppression de son compte avec son mot de passe, le système doit supprimer ce compte.
- **E01-REQ-41 — Sessions d'un compte supprimé :** QUAND un compte est supprimé, le système doit fermer toutes ses sessions.
- **E01-REQ-42 — Données d'un compte supprimé :** QUAND un compte est supprimé, chaque service doit effacer ou anonymiser ses données sur ce compte, selon OQ-8.
- **E01-REQ-43 — Pseudo et e-mail libérés :** QUAND un compte est supprimé, le système doit rendre son pseudo et son e-mail disponibles pour un nouveau compte.

## Done when

- Un visiteur crée un compte, l'active par le lien reçu, se connecte par e-mail puis par pseudo, et réinitialise son mot de passe. En local, chaque e-mail arrive dans Mailpit.
- Un utilisateur change son pseudo, son avatar, son e-mail et son mot de passe. Chaque changement d'e-mail ou de mot de passe passe par un lien reçu par e-mail.
- Un utilisateur choisit son état et voit son état effectif : en ligne, absent, ne pas déranger, hors ligne. Il passe absent après la durée d'inactivité. Un utilisateur sans lien avec lui ne reçoit pas sa présence.
- Une tentative de connexion au-delà de la limite de débit reçoit un refus.
- Un utilisateur exporte ses données en CSV avant le délai annoncé, puis supprime son compte. Ses données dans `identity` et `media` sont effacées ou anonymisées, et son pseudo redevient libre.
- `identity` stocke chaque mot de passe haché en Argon2id (INV-12, AD-7).

## Boundaries

- Non-goal: amis, blocage, « vu » et « en train d'écrire » : epic-amis-et-mp.
- Non-goal: anonymisation des messages d'un compte supprimé (OQ-8) : epic-amis-et-mp, premier epic qui crée des messages.
- Non-goal: effet de « ne pas déranger » sur les notifications : epic-notifications-et-recherche.
- Touch point: service d'e-mail — vérification, mot de passe oublié, changement d'e-mail et de mot de passe ; Mailpit en local ; owner: epic-comptes-et-profils
- Touch point: stockage des fichiers — avatar ; owner: epic-comptes-et-profils

## References

- parent — docs/initiative-messagerie/initiative-messagerie.md, sections Capabilities, Invariants, Notes
- prd — docs/initiative-messagerie/prd-messagerie/prd-messagerie.md, section Epic map, E01
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md, sections Capability map, Contract index, Explicitly deferred decisions
- adr — docs/adr/ADR-0002-bus-nats-et-outbox.md
- adr — docs/adr/ADR-0003-jetons-et-session.md
- adr — docs/adr/ADR-0004-pile-technique.md
- adr — docs/adr/ADR-0005-consommateur-sans-perte.md
- adr — docs/adr/ADR-0006-sujets-nats-core-hors-des-flux.md

## Notes

- Decision: 2026-12-08 — `prd-epic` sauté : le porteur du produit tranche les règles de E01 dans le chat de Sofia. Ses réponses sont la source de E01-REQ-01 à E01-REQ-45.
- Decision: 2026-12-08 — La règle OQ-8 sur les messages se vérifie dans E02, premier epic qui crée des messages. E01 vérifie l'effacement dans `identity` et `media`.
- Source conflict: le PRD (Epic map, E01) veut qu'en E01 un utilisateur voie la présence d'un autre. La règle de visibilité (E01-REQ-33) passe par l'amitié, le groupe ou le serveur, qui naissent en E02, E03 et E04. Et `core`, qui calcule les destinataires (AD-3), naît en E02.
- Decision: 2026-12-08 — E01-REQ-33 se vérifie dans E02 (amis), E03 (groupes) et E04 (serveurs). E01 vérifie l'état effectif et la présence cachée (E01-REQ-45). Résout le conflit de source ci-dessus.
- Decision: 2026-12-08 — Mot de passe de 4 à 15 caractères, sans règle de composition (E01-REQ-08). Le porteur du produit maintient ce choix après l'avertissement de Sofia : NIST SP 800-63B demande 8 caractères au moins et l'acceptation de 64.
- Parked: E01-REQ-33 — vérifiée dans E02, E03 et E04, quand chaque lien existe.
- Assumption: un compte non vérifié ne se connecte pas (E01-REQ-04). Lecture de la réponse « pas de vérification à la connexion, mais à la création du compte ».
- Assumption: l'inscription et le mot de passe oublié répondent pareil, que l'e-mail ait un compte ou non, pour ne pas révéler les comptes (E01-REQ-06, E01-REQ-15).
- Assumption: le lien de changement d'e-mail part vers la nouvelle adresse ; l'ancienne reçoit un avis (E01-REQ-19, E01-REQ-22).
- Assumption: un changement de mot de passe ferme aussi les autres sessions, comme une réinitialisation (E01-REQ-18).
- Assumption: la limite de débit vaut aussi pour les envois d'e-mail, pour garder le quota gratuit du service d'e-mail (E01-REQ-12).
- Assumption: la suppression du compte libère aussi son e-mail (E01-REQ-43).
- Assumption: l'`arch-epic` de E01 fixe en configuration la taille maximale de l'avatar, la durée d'inactivité, la durée des liens de vérification et de changement, les bornes de débit et le délai annoncé de l'export.
- Unknown: l'`arch-epic` de cet epic tranche le coût de livraison de la présence, le routeur du client Lit, la durée des URL signées et la compatibilité de TypeScript 7 avec Lit 3 et Vite 8 (arch-spine, Explicitly deferred decisions, Open questions).
- Decision: 2026-12-08 — Découpage en 11 stories, chacune backend ou frontend, jamais les deux. Une story frontend attend la story backend dont elle consomme le contrat. Règle du porteur du produit ; elle remplace ici la règle « pas de story horizontale » de Sofia.
- Decision: 2026-12-08 — Deux voies, chacune en chaîne, car ses stories touchent le même code : backend 1, 3, 5, 7, 9, 10 ; frontend 2, 4, 6, 8, 11. Chaque story frontend attend aussi la précédente de sa voie.
- Decision: 2026-12-08 — La story 1 configure toutes les routes Caddy de `web`, pour que les stories 2, 5 et 7 ne touchent pas le même fichier.
- Decision: 2026-12-08 — Seule la story 1 est détaillée à l'inception. Les autres restent des entrées à détailler au démarrage.
- Open question: `ux-epic` de E01 (Sally, `bmad-agent-ux-designer`) en suspens, ni accepté ni refusé. Sans lui, les stories frontend 2, 4, 6, 8 et 11 laissent les écrans au développeur. Porteur du produit, avant le démarrage de la story 2.
- Decision: 2026-12-09 — Travail différé repris après la story 10, dans la voie backend : story 12 (consommateur sans perte, ADR-0005), story 13 (sujets NATS core hors des flux, ADR-0006), spike 14 (temps de réponse, AD-24). Le spike mesure d'abord, car AD-24 ne fixe aucun seuil ; un écart exploitable part chez Winston avant toute story de correctif. `deferred-work.md` vidé des quatre entrées reprises.
