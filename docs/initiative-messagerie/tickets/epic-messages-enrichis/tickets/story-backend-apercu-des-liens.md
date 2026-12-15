---
id: 6
type: story
title: "Backend : aperçu des liens"
parent: epic-messages-enrichis
covers: [E06-REQ-01, E06-REQ-08, E06-REQ-55, E06-REQ-56, E06-REQ-57, E06-REQ-61, E06-REQ-62, E06-REQ-63, E06-REQ-64]
okrs: [OKR-1]
invariants: [INV-1, INV-2, INV-7]
context: [docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/contract.yaml, docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/arch-epic-messages-enrichis.md, docs/adr/ADR-0005-consommateur-sans-perte.md, docs/veille/messages-enrichis.md]
after: [4, 5]
refined: true
hitl: false
risk: high
---

# Backend : aperçu des liens

## Description

`core` retient les 3 premières URL `http` ou `https` d'un message, hors code, et publie `core.message.links_found` par l'outbox. `media` lit chaque page par `egress-guard`, extrait les balises OpenGraph, stocke l'image en fichier `link_preview` et publie `media.link_previews.ready`. `core` attache les aperçus si les URL n'ont pas changé, sinon libère les images. L'envoi ne fait aucun appel sortant. Migrations `0028_link_previews` (`core`) et `0007_link_previews` (`media`). Crate ajoutée : `scraper` 0.29.0.

## Requirements

Événements, consommateurs, fichiers et route : [contract.yaml](../arch-epic-messages-enrichis/contract.yaml) (`events`, `jetstream`, `media_files`, `http.media`, `types.link_preview`, `limits.link_previews`). Flux : [arch-epic, Component and state flows](../arch-epic-messages-enrichis/arch-epic-messages-enrichis.md#component-and-state-flows), AD-75, AD-76.

`core`, envoi et édition

- **E06-REQ-56 — Trois liens :** QUAND un message est envoyé ou édité, `core` doit écrire dans `link_urls` les 3 premières URL `http` ou `https` hors code.
- **Demande :** QUAND `link_urls` change, `core` doit écrire `core.message.links_found` dans l'outbox de la même transaction.
- **E06-REQ-57 — Envoi non retardé (OKR-1) :** QUAND un membre envoie un message à lien, `core` doit répondre `201` sans appel sortant et avec `link_previews` vide.
- **E06-REQ-62 — Liens édités :** QUAND une édition change `link_urls`, `core` doit vider `link_previews` et libérer leurs images par `core.file.released`.
- **Liens gardés :** QUAND une édition garde `link_urls`, `core` doit garder les aperçus et ne rien publier.

`media`

- **E06-REQ-55 — Aperçu :** QUAND `media` reçoit `core.message.links_found`, `media` doit lire chaque URL par `egress-guard` et extraire `og:title`, `og:description`, `og:site_name` et `og:image`.
- **Titre de secours :** SI la page n'a pas `og:title`, ALORS `media` doit prendre `<title>`.
- **Bornes :** `media` doit couper titre à 200, description à 500 et nom de site à 100 valeurs scalaires.
- **Image :** QUAND `og:image` est servie en PNG, JPEG, GIF ou WebP sous 2 Mio, `media` doit la stocker en fichier `link_preview` avec `owner_id` = `message_id`.
- **E06-REQ-61 — Échec discret :** SI un site échoue, est refusé par la garde ou n'a aucune balise utile, ALORS `media` doit omettre son URL et accuser l'événement.
- **Rejeu :** SI `media` subit une erreur interne, ALORS `media` doit laisser l'événement au rejeu (ADR-0005).
- **Résultat rejoué :** QUAND un événement revient, `media` doit republier le résultat déjà calculé par `(message_id, url)`.
- **Parallélisme :** `media` doit traiter 4 événements à la fois au plus.
- **Résultat :** QUAND `media` a traité un événement, `media` doit écrire `media.link_previews.ready` avec les `urls` reçues dans son outbox.

`core`, application

- **Application (E06-REQ-01) :** QUAND un résultat porte `urls` égales à `link_urls` d'un message non effacé, `core` doit écrire `link_previews`, avancer `seq` et livrer `message.updated`.
- **E06-REQ-63 — Aperçu périmé :** SI `urls` diffère de `link_urls`, ou si le message est effacé, ALORS `core` doit écarter le résultat et libérer ses images.
- **E06-REQ-08 — Effacement (INV-7) :** QUAND un message est supprimé ou retiré, `core` doit vider `link_urls` et `link_previews` et libérer leurs images dans la transaction.

Image servie

- **E06-REQ-64 — Image servie :** QUAND un porteur d'un jeton d'accès valide appelle `GET /api/media/link-previews/{file_id}`, `media` doit rendre l'image avec son type stocké.
- **Fichier inconnu :** SI `file_id` n'est pas un fichier `link_preview`, ALORS `media` doit répondre `404 not_found`.

## Invariants & Boundaries

- Binding invariants: `INV-1` (aucune autorisation transmise au site), `INV-2` (image servie sans révéler conversation ni texte), `INV-7` (images libérées à l'effacement) ; AD-9, AD-27, AD-75, AD-76, ADR-0005.
- Must not change: consommateur `core.file.released` de `media` ; envoi d'un message sans lien (aucune requête de plus, AD-78).
- Hors story : livraison d'un aperçu de message `pending` (porte de E09) ; cache des aperçus par URL entre messages (arch-epic, Open questions) ; écrans (story 10).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E06-REQ-56, E06-REQ-57 | message avec 4 URL, dont une dans un bloc de code | `201` sans aperçu ; `link_urls` = les 3 premières hors code ; un événement à l'outbox | `cargo test -p core` |
| E06-REQ-55 | serveur de test injecté avec balises OpenGraph et image PNG | `media.link_previews.ready` avec titre, description, `image_file_id` | `cargo test -p media` |
| Titre de secours | page sans `og:title` | titre = `<title>` | `cargo test -p media` |
| HTML tronqué | page de 600 Kio, balises au début | aperçu lu par `scraper` sur le corps coupé | `cargo test -p media` |
| E06-REQ-61 | `http://127.0.0.1:5432/` ; site muet | aucune entrée pour l'URL ; événement accusé, aucun rejeu | `cargo test -p media` |
| E06-REQ-57, sans attente | site de test qui compte ses requêtes ; `media` arrêté | `201` ; zéro requête reçue par le site avant le `201` | `cargo test -p core` |
| Application | résultat avec `urls` = `link_urls` | `link_previews` posé ; `message.updated` ; `seq` avancé | `cargo test -p core` |
| E06-REQ-62, E06-REQ-63 | édition qui change l'URL avant le résultat | résultat écarté ; `core.file.released` pour son image | `cargo test -p core` |
| Liens gardés | édition qui garde l'URL avant le résultat | résultat appliqué | `cargo test -p core` |
| E06-REQ-08 | suppression d'un message à aperçus | `core.file.released` par image ; `link_previews` vide | `cargo test -p core` |
| E06-REQ-64 | `GET /link-previews/{file_id}` avec et sans jeton | `200` image ; `401` | `cargo test -p media` |

Verify: sur la pile `compose`, avec un site de test au réseau : A envoie un message à lien, reçoit `201` sans aperçu, puis `message.updated` avec `link_previews` ; `GET /api/media/link-previews/{file_id}` rend l'image ; A envoie `http://127.0.0.1:5432/`, aucun aperçu ni rejeu ; A édite l'URL, l'ancien aperçu disparaît et son fichier est libéré ; A supprime le message, `core.file.released` part pour chaque image. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-messages-enrichis/epic-messages-enrichis.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/arch-epic-messages-enrichis.md (AD-75, AD-76), sections Data schema and migrations, Component and state flows, Stack
- architecture — docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/contract.yaml, sections events, jetstream, media_files, http.media
- adr — docs/adr/ADR-0005-consommateur-sans-perte.md
- architecture — docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md (AD-27)
- research — docs/veille/messages-enrichis.md, crate `scraper`

## Notes

- Vérification au-delà des critères (risque élevé) : un message de salon privé à lien ; un membre sans accès n'obtient ni l'`image_file_id` par une trame ni par `/changes`.
- `scraper::Html` n'est pas `Send` : l'analyse se fait dans `spawn_blocking` (arch-epic, Stack).
