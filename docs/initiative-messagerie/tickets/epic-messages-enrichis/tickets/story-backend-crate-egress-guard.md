---
id: 5
type: story
title: "Backend : crate egress-guard"
parent: epic-messages-enrichis
covers: [E06-REQ-58, E06-REQ-59, E06-REQ-60]
invariants: [INV-1]
context: [docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/contract.yaml, docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/arch-epic-messages-enrichis.md, docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md, docs/veille/messages-enrichis.md]
after: ["5.9"]
refined: true
hitl: false
risk: high
---

# Backend : crate egress-guard

## Description

La crate `crates/egress-guard` devient le seul client HTTP vers une URL fournie par un utilisateur (AD-9, AD-75). Elle vérifie l'URL, résout le nom, refuse toute adresse non publique, se connecte à l'adresse validée, suit et revalide chaque redirection à la main, et coupe le corps à son plafond. Aucun service ne l'appelle encore : `media` la branche en story 6. Crate ajoutée : `reqwest` 0.13.5 (feature `rustls`). La story touche seule sa crate et le workspace : elle peut se construire en parallèle des stories 1 à 4.

## Requirements

Plafonds, plages refusées et erreurs : [contract.yaml](../arch-epic-messages-enrichis/contract.yaml) (`egress_guard`). Étapes : [arch-epic, Component and state flows](../arch-epic-messages-enrichis/arch-epic-messages-enrichis.md#component-and-state-flows), AD-75 ; choix de crates : [arch-epic, Stack](../arch-epic-messages-enrichis/arch-epic-messages-enrichis.md#stack).

URL

- **E06-REQ-59 — Schéma et port :** SI l'URL n'a pas le schéma `http` ou `https`, ALORS la garde doit rendre `scheme_refused`.
- **Port :** SI l'URL vise un port autre que 80 ou 443, ALORS la garde doit rendre `port_refused`.
- **Identifiants :** SI l'URL porte une information d'utilisateur, ALORS la garde doit rendre `userinfo_refused`.

Adresses

- **E06-REQ-58 — Adresse non publique :** SI une adresse résolue tombe dans `denied_ranges`, ALORS la garde doit rendre `address_refused` sans connexion.
- **Une seule suffit :** SI le nom résout en plusieurs adresses dont une refusée, ALORS la garde doit refuser la requête.
- **IPv4 portée :** La garde doit classer une adresse IPv6 mappée, NAT64 ou 6to4 par l'adresse IPv4 qu'elle porte.
- **IP littérale :** QUAND l'URL porte une adresse IP, la garde doit la valider avant toute connexion.
- **Connexion validée :** La garde doit se connecter à l'adresse validée sans nouvelle résolution, avec le nom pour TLS et `Host`.
- **Redirections :** QUAND le site redirige, la garde doit repasser la cible par les contrôles d'URL et d'adresse.

Plafonds

- **E06-REQ-60 — Plafonds :** SI la requête dépasse 3 redirections, ALORS la garde doit rendre `too_many_redirects`.
- **Délai :** SI la connexion dépasse 2 s ou la requête 5 s, ALORS la garde doit rendre `timeout`.
- **Taille :** QUAND le corps dépasse le plafond de l'appel, la garde doit cesser la lecture et rendre le corps coupé ou `too_large`, selon l'appel.
- **Type :** SI le type de contenu sort de la liste de l'appel, ALORS la garde doit rendre `content_type_refused`.
- **Configuration :** La garde doit lire ses plafonds en variables d'environnement, avec les valeurs du contrat par défaut.
- **Aucune ouverture :** La garde doit refuser toute configuration qui ouvre une adresse non publique.

Requête

- **En-têtes :** La garde doit envoyer un `User-Agent` fixe, sans cookie ni en-tête d'autorisation.
- **Tests :** La crate doit offrir par son API l'injection d'un résolveur et d'un serveur de test.

## Invariants & Boundaries

- Binding invariants: `INV-1` (aucune autorisation transmise au site) ; AD-9, AD-75.
- Must not change: crates existantes ; aucun service n'appelle encore la garde.
- Hors story : lecture OpenGraph et appel par `media` (story 6) ; API de GIF (E07) ; Web Push (E08).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E06-REQ-58 | `http://127.0.0.1/`, `http://10.0.0.1/`, `http://169.254.169.254/`, `http://[::1]/`, `http://[::ffff:127.0.0.1]/`, `http://[64:ff9b::7f00:1]/`, `http://[2002:7f00:1::]/`, `http://192.88.99.1/` | `address_refused` | `cargo test -p egress-guard` |
| Résolution | nom qui résout en `127.0.0.1` ; en une adresse publique et une privée | `address_refused` | `cargo test -p egress-guard` |
| Redirections | redirection vers `http://localhost/` ; 4 redirections | `address_refused` ; `too_many_redirects` | `cargo test -p egress-guard` |
| E06-REQ-59 | `ftp://site/` ; port 8080 ; `http://u:p@site/` | `scheme_refused` ; `port_refused` ; `userinfo_refused` | `cargo test -p egress-guard` |
| E06-REQ-60 | page de 600 Kio ; serveur lent | corps coupé à 512 Kio ; `timeout` | `cargo test -p egress-guard` |
| Type | image demandée, `text/html` servi | `content_type_refused` | `cargo test -p egress-guard` |
| Succès | serveur de test injecté, page de 10 Kio | corps lu, aucun cookie ni `Authorization` reçu | `cargo test -p egress-guard` |

Verify: `cargo test -p egress-guard` est vert sur tous les cas du tableau ; `cargo clippy --workspace` est vert ; `cargo tree -p egress-guard` montre `reqwest` 0.13.5 avec `rustls`.

## References

- parent — docs/initiative-messagerie/tickets/epic-messages-enrichis/epic-messages-enrichis.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/arch-epic-messages-enrichis.md (AD-75), sections Component and state flows, Stack
- architecture — docs/initiative-messagerie/tickets/epic-messages-enrichis/arch-epic-messages-enrichis/contract.yaml, section egress_guard
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md (AD-9)
- research — docs/veille/messages-enrichis.md, crate `reqwest`

## Notes

- Vérification au-delà des critères (risque élevé) : un résolveur injecté rend une adresse publique au premier appel et `127.0.0.1` au second ; la garde ne résout qu'une fois et se connecte à l'adresse publique.
- `IpAddr::is_global` reste instable : la garde applique la liste explicite du contrat (arch-epic, Stack).
