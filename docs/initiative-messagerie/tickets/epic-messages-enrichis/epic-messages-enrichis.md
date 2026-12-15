---
type: epic
title: Messages enrichis
parent: initiative-messagerie
covers: [E06, CAP-8]
okrs: [OKR-1]
invariants: [INV-1, INV-2, INV-4, INV-5, INV-7]
sources:
  - docs/initiative-messagerie/initiative-messagerie.md
  - docs/initiative-messagerie/prd-messagerie/prd-messagerie.md
companions:
  - docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md
  - docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/arch-epic-messages-enrichis.md
  - docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/contract.yaml
after: []
refined: true
risk: medium
---

# Messages enrichis

## Description

Les membres enrichissent leurs échanges dans toutes les conversations ([Epic map, E06](../../prd-messagerie/prd-messagerie.md#e06-messages-enrichis)). L'epic ajoute réactions, épingles, réponses citées, mentions, fils, sondages, aperçu des liens et rendu Markdown. Il construit la crate `egress-guard` (AD-9, AD-75) pour l'aperçu des liens ; E08 la réutilise, et E07 aussi si OQ-7 retient une API de GIF. Il ajoute le droit `mention_everyone` aux droits de E05. Ses contrats sont dans l'[arch-epic](arch-epic-messages-enrichis/arch-epic-messages-enrichis.md) et son [contract.yaml](arch-epic-messages-enrichis/contract.yaml).

## Outcome

Les membres réagissent, épinglent, mentionnent, répondent en citant, ouvrent un fil, mettent en forme et votent, dans les MP, les groupes et les salons, sans qu'un aperçu de lien n'atteigne le réseau interne ni ne ralentisse l'envoi.

## OKRs

Bandes et mesure en production : [initiative, OKRs](../../initiative-messagerie.md#okrs).

| ID | Measure | Baseline | Passable | Good | Excellent | How Measured | Owning Stories |
| --- | --- | --- | --- | --- | --- | --- | --- |
| OKR-1 | Latence de livraison, p95 | aucune | ≤ 1 s | ≤ 300 ms | ≤ 100 ms | Test de charge k6 de E04 rejoué à 50 connectés, un message sur cinq avec mention, réponse et lien (AD-78) | 6, 7 |

## Invariants

Texte dans l'[initiative](../../initiative-messagerie.md#invariants).

- **INV-1 — Autorisation côté backend.**
- **INV-2 — Lecture réservée.**
- **INV-4 — Ordre unique.**
- **INV-5 — Blocage.**
- **INV-7 — Suppression et retrait effectifs.**

## Requirements

Règles tranchées par le porteur du produit le 2026-12-15 ([arch-epic, Context and inherited spine](arch-epic-messages-enrichis/arch-epic-messages-enrichis.md#context-and-inherited-spine)). Bornes et valeurs : [contract.yaml](arch-epic-messages-enrichis/contract.yaml) (`limits`, `egress_guard`). Dans ces lignes, « écriture enrichie » veut dire réagir, épingler, voter, clore un sondage ou ouvrir un fil, « état enrichi » les réactions, l'épingle, les votes, le fil et les aperçus d'un message, et « modérateur » un détenteur du droit de gérer les messages.

Message enrichi

- **E06-REQ-01 — État porté (INV-4) :** QUAND l'état enrichi d'un message change, le système doit livrer le message à jour à chaque lecteur.
- **E06-REQ-02 — Rattrapage :** QUAND un client rattrape une conversation, le système doit rendre chaque message dont l'état enrichi a changé depuis sa dernière séquence.
- **E06-REQ-03 — Propre au lecteur :** Le système doit marquer, pour chaque lecteur, ses propres réactions et ses propres votes.
- **E06-REQ-04 — Hors accès (INV-2) :** SI un membre sans accès à la conversation fait une écriture enrichie, ALORS le système doit répondre comme pour une conversation inexistante.
- **E06-REQ-05 — Muet :** SI un membre muet fait une écriture enrichie, ALORS le système doit refuser l'action et donner l'échéance du muet.
- **E06-REQ-06 — MP sans amitié (INV-5) :** SI un participant d'un MP sans amitié acceptée fait une écriture enrichie, ALORS le système doit refuser l'action.
- **E06-REQ-07 — Message effacé :** SI un membre fait une écriture enrichie ou une réponse sur un message supprimé ou retiré, ALORS le système doit refuser l'action.
- **E06-REQ-08 — Effacement (INV-7) :** QUAND un message est supprimé ou retiré, le système doit effacer ses réactions, son sondage, ses votes, ses mentions, ses aperçus et son épingle.
- **E06-REQ-09 — Fil gardé :** QUAND la racine d'un fil est supprimée ou retirée, le système doit garder le fil ouvert à l'écriture et effacer son nom.

Réactions

- **E06-REQ-10 — Réagir :** QUAND un membre réagit à un message par un emoji Unicode, le système doit ajouter sa réaction.
- **E06-REQ-11 — Retirer :** QUAND un membre retire sa réaction, le système doit la retirer du message.
- **E06-REQ-12 — Emoji invalide :** SI une réaction n'est pas un seul emoji Unicode, ALORS le système doit refuser la réaction.
- **E06-REQ-13 — Une par emoji :** Le système doit garder au plus une réaction par membre, par emoji et par message.
- **E06-REQ-14 — Plafond d'emoji :** SI une réaction porte un message au-delà de 20 emoji distincts, ALORS le système doit refuser la réaction.
- **E06-REQ-15 — Geste répété :** QUAND un membre pose une réaction déjà posée ou retire une réaction absente, le système doit répondre sans changer le message.

Épingles

- **E06-REQ-16 — Épingle d'espace :** QUAND un modérateur épingle ou désépingle un message de groupe ou de salon, le système doit appliquer le changement.
- **E06-REQ-17 — Épingle sans droit :** SI un membre sans le droit de gérer les messages épingle ou désépingle dans un groupe ou un salon, ALORS le système doit refuser l'action.
- **E06-REQ-18 — Épingle de MP :** QUAND un participant d'un MP épingle ou désépingle un message du MP, le système doit appliquer le changement.
- **E06-REQ-19 — Plafond d'épingles :** SI une épingle porte une conversation au-delà de 50 épingles, ALORS le système doit refuser l'épingle.
- **E06-REQ-20 — Liste des épingles :** QUAND un membre ouvre les épingles d'une conversation, le système doit rendre les messages épinglés, le plus récemment épinglé d'abord.

Réponses citées

- **E06-REQ-21 — Répondre :** QUAND un membre envoie un message en réponse à un message de la même conversation, le système doit lier la réponse au message cité.
- **E06-REQ-22 — Autre conversation :** SI une réponse vise un message d'une autre conversation, ALORS le système doit refuser l'envoi.
- **E06-REQ-23 — Citation effacée (INV-7) :** QUAND un message cité est supprimé ou retiré, le système doit montrer la citation sans son contenu.
- **E06-REQ-24 — Extrait :** Le système doit couper le contenu cité à 200 caractères.

Mentions

- **E06-REQ-25 — Mention d'un membre :** QUAND un message mentionne un utilisateur qui lit la conversation, le système doit retenir la mention.
- **E06-REQ-26 — Mention hors accès (INV-2) :** SI un message mentionne un utilisateur qui ne lit pas la conversation, ALORS le système doit garder le jeton comme texte sans retenir la mention.
- **E06-REQ-27 — Mention d'un rôle :** QUAND un détenteur du droit de mentionner tout le monde mentionne un rôle dans un salon, le système doit retenir la mention.
- **E06-REQ-28 — Mention de tous :** QUAND un détenteur du droit de mentionner tout le monde mentionne `@everyone` dans un groupe ou un salon, le système doit retenir la mention.
- **E06-REQ-29 — Mention sans droit :** SI un membre sans ce droit mentionne un rôle ou `@everyone`, ALORS le système doit envoyer le message sans retenir la mention.
- **E06-REQ-30 — Plafond de mentions :** SI un message retient plus de 20 cibles distinctes, ALORS le système doit refuser l'envoi.
- **E06-REQ-31 — Mention dans le code :** Le système doit ignorer un jeton de mention écrit dans un span ou un bloc de code.
- **E06-REQ-32 — Mentions éditées :** QUAND un auteur édite un message, le système doit recalculer ses mentions.
- **E06-REQ-33 — Neuvième droit :** Le système doit reconnaître le droit de mentionner tout le monde, absent des droits par défaut d'un nouveau serveur.

Fils

- **E06-REQ-34 — Ouvrir un fil :** QUAND un membre qui écrit dans une conversation ouvre un fil nommé sur un de ses messages, le système doit créer le fil.
- **E06-REQ-35 — Un fil par message :** QUAND un membre ouvre un fil sur un message qui en a déjà un, le système doit rendre le fil existant.
- **E06-REQ-36 — Pas de fil de fil :** SI un membre ouvre un fil sur un message d'un fil, ALORS le système doit refuser l'ouverture.
- **E06-REQ-37 — Accès hérité (INV-2) :** Le système doit réserver la lecture et l'écriture d'un fil aux membres qui lisent et écrivent dans sa conversation parente.
- **E06-REQ-38 — Perte d'accès :** QUAND un membre perd l'accès à la conversation parente, le système doit lui refuser ses fils et cesser leurs livraisons.
- **E06-REQ-39 — Conversation complète :** Le système doit offrir dans un fil l'historique, l'envoi, l'édition, la suppression, les réactions, la saisie et la position de lecture.
- **E06-REQ-40 — Liste des fils :** QUAND un membre ouvre les fils d'une conversation, le système doit rendre ces fils par page.
- **E06-REQ-41 — Fil de salon modéré :** QUAND un membre envoie un message dans le fil d'un salon, le système doit le soumettre à la porte de modération.
- **E06-REQ-42 — Cascade :** QUAND une conversation parente est supprimée, le système doit supprimer ses fils et leurs messages.

Sondages

- **E06-REQ-43 — Créer un sondage :** QUAND un membre envoie une question avec 2 à 10 options, un mode et une durée permise, le système doit créer le sondage.
- **E06-REQ-44 — Sondage invalide :** SI un sondage sort de ces bornes, ALORS le système doit refuser l'envoi.
- **E06-REQ-45 — Voter :** QUAND un membre vote, le système doit remplacer ses votes précédents dans ce sondage.
- **E06-REQ-46 — Choix unique :** SI un vote non vide d'un sondage à choix unique porte plus d'une option, ALORS le système doit refuser le vote.
- **E06-REQ-47 — Retrait du vote :** QUAND un membre vote par une liste vide, le système doit retirer ses votes.
- **E06-REQ-48 — Sondage clos :** SI un membre vote dans un sondage clos, ALORS le système doit refuser le vote.
- **E06-REQ-49 — Échéance :** QUAND l'échéance d'un sondage passe, le système doit le traiter comme clos sans action de personne.
- **E06-REQ-50 — Clôture :** QUAND l'auteur clôt son sondage avant l'échéance, le système doit clore le sondage.
- **E06-REQ-51 — Clôture d'autrui :** SI un membre autre que l'auteur clôt un sondage, ALORS le système doit refuser la clôture.
- **E06-REQ-52 — Votants anonymes :** Le système doit montrer le compte de chaque option sans l'identité des votants.
- **E06-REQ-53 — Sondage figé :** SI l'auteur édite un message à sondage, ALORS le système doit refuser l'édition.
- **E06-REQ-54 — Sondage modéré :** QUAND un membre envoie un sondage dans un salon, le système doit soumettre la question et les options à la porte de modération.

Aperçu des liens et garde de sortie

- **E06-REQ-55 — Aperçu :** QUAND un message contient une URL `http` ou `https` hors du code, le système doit joindre le titre, la description et l'image de la page.
- **E06-REQ-56 — Trois liens :** Le système doit produire un aperçu pour les 3 premières URL d'un message au plus.
- **E06-REQ-57 — Envoi non retardé (OKR-1) :** QUAND un membre envoie un message à lien, le système doit accepter l'envoi avant toute lecture du site.
- **E06-REQ-58 — Adresse non publique :** SI une URL ou une de ses redirections mène à une adresse privée, de boucle locale ou lien-local, ALORS le système doit refuser la requête.
- **E06-REQ-59 — Schéma et port :** SI une URL sort de `http` et `https`, des ports 80 et 443, ou porte des identifiants, ALORS le système doit refuser la requête.
- **E06-REQ-60 — Plafonds :** SI un site dépasse 5 s, 3 redirections ou 2 Mio d'image, ALORS le système doit abandonner l'aperçu. Le HTML est coupé à 512 Kio.
- **E06-REQ-61 — Échec discret :** SI l'aperçu d'une URL échoue, ALORS le système doit garder le message sans aperçu pour cette URL.
- **E06-REQ-62 — Liens édités :** QUAND un auteur change les URL d'un message, le système doit remplacer ses aperçus par ceux des nouvelles URL.
- **E06-REQ-63 — Aperçu périmé :** SI un aperçu arrive pour des URL que le message ne porte plus, ALORS le système doit l'écarter et libérer son image.
- **E06-REQ-64 — Image servie :** Le système doit servir l'image d'un aperçu par le service de fichiers, jamais depuis le site d'origine.

Rendu Markdown

- **E06-REQ-65 — Syntaxe :** Le client doit rendre gras, italique, barré, souligné, code en ligne, bloc de code, citation, liste, lien automatique et spoiler.
- **E06-REQ-66 — Liste blanche :** Le client doit rendre chaque élément par la liste blanche d'éléments Lit, sans HTML fourni par un utilisateur.
- **E06-REQ-67 — Lien sûr :** SI un lien a un schéma autre que `http` ou `https`, ALORS le client doit l'afficher comme texte.
- **E06-REQ-68 — Mention rendue :** Le client doit rendre une mention par le pseudo du membre, ou par « @inconnu » si le membre est inconnu.
- **E06-REQ-69 — Rendu partout :** Le client doit appliquer le même rendu aux MP, aux groupes, aux salons, aux fils et aux citations.

Compte supprimé, export et coût

- **E06-REQ-70 — Compte supprimé :** QUAND un compte est supprimé, le système doit effacer ses réactions et ses votes et retirer ses mentions retenues.
- **E06-REQ-71 — Export :** QUAND un utilisateur exporte ses données, le système doit y joindre ses réactions et ses votes.
- **E06-REQ-72 (OKR-1) — Coût mesuré :** QUAND les messages enrichis sont livrés, le test de charge de E04 à 50 connectés doit tenir 1 s au p95.

## Done when

- Un membre réagit, épingle, mentionne, répond en citant, ouvre un fil, met en forme en Markdown et crée un sondage, dans un MP, un groupe et un salon.
- Un membre sans accès à un salon privé n'en voit ni les fils, ni les réactions, ni les mentions, et un muet ne réagit, ne vote, n'épingle ni n'ouvre de fil (INV-2, AD-68).
- La suppression ou le retrait d'un message efface son état enrichi et le contenu de ses citations (INV-7).
- Le client rend le Markdown par une liste blanche d'éléments Lit, sans HTML fourni par un utilisateur (AD-77).
- L'aperçu d'un lien vers une adresse privée, de boucle locale ou lien-local échoue, redirections comprises (AD-9, AD-75).
- Le test de charge de E04 rejoué à 50 connectés, avec un message enrichi sur cinq, tient OKR-1 Passable (≤ 1 s au p95) et rapporte l'écart à 300 ms (AD-78).

## Boundaries

- Non-goal: notification de mention, compteur de non-lus d'un fil, recherche : epic-notifications-et-recherche.
- Non-goal: GIF et pièces jointes : epic-pieces-jointes.
- Non-goal: emoji propres à un serveur ; coloration syntaxique des blocs de code ; lien masqué `[texte](url)` ; titres, images et tableaux Markdown : choix du porteur du produit du 2026-12-15.
- Non-goal: cache des aperçus par URL entre messages (arch-epic, Open questions).
- Touch point: pages web externes — métadonnées lues pour l'aperçu des liens ; owner: epic-messages-enrichis
- Touch point: crate `egress-guard` — créée ici, réutilisée par epic-notifications-et-recherche et epic-pieces-jointes (AD-75) ; owner: epic-messages-enrichis
- Touch point: droits de E05 — `mention_everyone` ajouté aux huit droits (AD-72), par la migration `0025` de la story 2 ; owner: epic-droits-et-moderation-manuelle
- Touch point: `Access::of`, `recipients`, `alerts.rs` — lecture du salon par `channel_id` pour un fil (AD-73) ; owner: epic-droits-et-moderation-manuelle
- Touch point: `media` — fichier `link_preview`, consommateur `core.message.links_found` (AD-76) ; owner: epic-comptes-et-profils
- Touch point: `identity` — parts d'export `core.reactions` et `core.poll_votes` ; owner: epic-comptes-et-profils

## References

- parent — docs/initiative-messagerie/initiative-messagerie.md, sections Capabilities, OKRs, Invariants
- prd — docs/initiative-messagerie/prd-messagerie/prd-messagerie.md, section Epic map E06
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md, sections Capability map, Contract index, AD-8, AD-9, Consistency conventions
- architecture — docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/arch-epic-messages-enrichis.md (AD-67 à AD-78)
- architecture — docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/contract.yaml
- architecture — docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md (AD-58, AD-60, AD-61)
- research — docs/veille/messages-enrichis.md

## Notes

- Decision: 2026-12-15 — `prd-epic` sauté : le PRD (Epic map, E06), les règles du porteur du produit du 2026-12-15 et l'arch-epic final tranchent le comportement. Source de E06-REQ-01 à E06-REQ-72.
- Decision: 2026-12-15 — Fils en conversations filles dans les MP, groupes et salons ; mentions `@membre`, `@rôle`, `@everyone` ; emoji Unicode seuls ; sondages de 2 à 10 options, choix unique ou multiple, 1 h à 7 j, votants anonymes ; épingles par `manage_messages`, chacun dans un MP, 50 par conversation ; aperçu titre, description et image servie par `media`, 3 liens ; un muet ne réagit, ne vote, n'épingle ni n'ouvre de fil ; Markdown à la Discord. Porteur du produit.
- Decision: 2026-12-15 — OKR-1 lie E06 par le chemin d'envoi : la story 7 rejoue le test de charge de E04 à 50 connectés avec des messages enrichis (AD-78).
- Decision: 2026-12-15 — L'Unknown sur les plafonds de la garde de sortie est tranché par AD-75 : connexion 2 s, requête 5 s, 3 redirections, 512 Kio de HTML, 2 Mio d'image.
- Decision: 2026-12-15 — Découpage : voie backend 1 à 7, en chaîne, car chaque story touche l'envoi et `publish` de `core` ; la story 5 (crate `egress-guard`) touche seule sa crate et peut se construire en parallèle de 1 à 4. Voie frontend 8 à 10, en entrées fines détaillées au démarrage. Stories backend détaillées à l'inception.
- Decision: 2026-12-15 — Réactions et épingles d'abord (story 1) : elles posent l'écriture enrichie, le champ propre au lecteur et l'effacement, que les stories 2 à 6 étendent.
- Decision: 2026-12-15 — La voie backend attend la story 5.9, dernière story backend de E05 sur `core` (droits, muet, salons privés, alertes), et les derniers backends de E02 à E04 (2.5, 3.6, 4.6). La voie frontend attend 2.8, 3.8, 4.8 et 5.8. L'initiative ajoute E05 à l'`after` de E06.
- Decision: 2026-12-15 — Les `AD-n` de E06 vont de AD-67 à AD-78 ; l'arch-epic de E09, non fusionné, renumérote les siens au-dessus de AD-78 et ses migrations après `0028`.
- Open question: `ux-epic` de E06 (Sally, `bmad-agent-ux-designer`) absent. Sans lui, les stories 8 à 10 laissent les écrans au développeur. À trancher avant la story 8.
