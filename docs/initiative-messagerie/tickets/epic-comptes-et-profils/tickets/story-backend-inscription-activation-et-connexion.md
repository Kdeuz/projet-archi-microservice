---
id: 1
type: story
title: "Backend : inscription, activation et connexion"
parent: epic-comptes-et-profils
covers: [E01-REQ-01, E01-REQ-02, E01-REQ-03, E01-REQ-04, E01-REQ-05, E01-REQ-06, E01-REQ-07, E01-REQ-44, E01-REQ-08, E01-REQ-09, E01-REQ-10, E01-REQ-11, E01-REQ-12, E01-REQ-13, E01-REQ-23]
invariants: [INV-12]
context: [docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml, docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md, docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md]
after: []
refined: true
hitl: true
risk: high
---

# Backend : inscription, activation et connexion

## Description

Un visiteur s'inscrit, active son compte par le lien reçu dans Mailpit, se connecte par e-mail ou par pseudo, garde sa session par renouvellement et se déconnecte, par l'API de `identity` que la story 2 consomme. Elle pose le socle (workspace Cargo, crate `common`, pile `compose`, Caddy et toutes ses routes, file d'e-mails, limites de débit, table d'outbox, purge des comptes non vérifiés) ; une personne installe la chaîne Rust sur le PC local.

## Requirements

Routes, corps, codes d'erreur et bornes : [contract.yaml](../arch-epic-comptes-et-profils/contract.yaml). Flux et règles : [arch-epic](../arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md#component-and-state-flows).

Inscription et activation

- **E01-REQ-01 — Inscription :** QUAND un visiteur soumet `POST /accounts` conforme avec un e-mail libre, `identity` doit créer un compte `unverified` et répondre `202`.
- **E01-REQ-02 — Lien de vérification :** QUAND `identity` crée un compte, `identity` doit écrire un e-mail `verify_email` dans `outbound_emails`, dans la même transaction.
- **E01-REQ-02 — Envoi :** QUAND une ligne de `outbound_emails` attend son envoi, le travailleur d'e-mails de `identity` doit l'envoyer par SMTP, en 5 essais au plus (AD-23).
- **E01-REQ-03 — Activation :** QUAND un visiteur soumet à `POST /accounts/verify` un jeton de vérification non expiré et non servi, `identity` doit passer le compte à `active`.
- **E01-REQ-23 — Lien périmé :** SI un jeton de lien a expiré, a déjà servi ou est inconnu, ALORS `identity` doit répondre `410 link_invalid`.
- **E01-REQ-23 — Lien remplacé :** QUAND `identity` émet un nouveau lien d'un but, `identity` doit invalider les liens non servis du même but et du même compte (AD-22).
- **E01-REQ-05 — Pseudo pris :** SI le pseudo d'une inscription appartient à un autre compte, ALORS `identity` doit répondre `409 username_taken`.
- **E01-REQ-06 — E-mail pris :** SI l'e-mail d'une inscription appartient à un compte, ALORS `identity` doit répondre `202` et écrire un e-mail `account_exists_notice` vers ce compte.
- **E01-REQ-07 — Caractères du pseudo :** SI un pseudo contient un caractère hors de `a-z0-9_.`, ALORS `identity` doit répondre `422 invalid_username`.
- **E01-REQ-44 — Longueur du pseudo :** SI un pseudo compte moins de 3 ou plus de 15 caractères, ALORS `identity` doit répondre `422 invalid_username`.
- **E01-REQ-08 — Longueur du mot de passe :** SI un mot de passe compte moins de 4 ou plus de 15 valeurs scalaires Unicode, ALORS `identity` doit répondre `422 invalid_password`.
- **E01-REQ-04 — Nouveau lien :** QUAND un visiteur soumet `POST /verification-emails` avec une forme valide, `identity` doit répondre `202`, que l'e-mail ait un compte non vérifié ou non.
- **Purge :** QUAND un compte reste `unverified` 7 jours, `identity` doit supprimer ce compte et ses jetons de lien.

Session

- **E01-REQ-09 — Connexion :** QUAND un utilisateur `active` soumet son e-mail ou son pseudo et le bon mot de passe, `identity` doit ouvrir une session à deux cookies.
- **E01-REQ-09 — Jeton d'accès :** `identity` doit signer chaque jeton d'accès en EdDSA, avec `kid` et les revendications du contrat, valable 900 s (AD-20).
- **E01-REQ-10 — Identifiants faux :** SI l'identifiant est inconnu ou le mot de passe faux, ALORS `identity` doit répondre `401 invalid_credentials`, avec le même corps dans les deux cas.
- **E01-REQ-04 — Compte non vérifié :** SI le bon mot de passe est soumis pour un compte `unverified`, ALORS `identity` doit répondre `403 account_unverified` avec `can_resend: true`.
- **Renouvellement :** QUAND un client présente un `refresh_token` valide à `POST /sessions/refresh`, `identity` doit remplacer les deux cookies (AD-21).
- **Grâce :** QUAND un client présente le `refresh_token` précédent moins de 30 s après sa rotation, `identity` doit faire une nouvelle rotation (AD-21).
- **Vol présumé :** SI un client présente le `refresh_token` précédent plus de 30 s après sa rotation, ALORS `identity` doit supprimer la session et répondre `401 unauthenticated`.
- **E01-REQ-13 — Déconnexion :** QUAND un utilisateur appelle `DELETE /sessions/current`, `identity` doit supprimer cette session seule et effacer ses cookies.
- **Profil :** QUAND un utilisateur connecté appelle `GET /me`, `identity` doit rendre `id`, `email`, `username`, `avatar_file_id` et `chosen_presence`.
- **Jeton refusé :** SI un jeton d'accès est expiré, de clé inconnue ou d'audience fausse, ALORS la crate `common` doit répondre `401 unauthenticated`.

Limites de débit

- **E01-REQ-11 — Par identifiant :** SI un identifiant dépasse 5 tentatives de connexion en 15 min, ALORS `identity` doit répondre `429 rate_limited` avec `Retry-After`.
- **E01-REQ-11 — Par IP :** SI une IP dépasse 20 tentatives de connexion en 15 min, ALORS `identity` doit répondre `429 rate_limited`.
- **E01-REQ-11 — En-tête fiable :** `web` doit remplacer l'en-tête `X-Forwarded-For` de chaque requête par l'IP du client.
- **E01-REQ-12 — E-mails :** SI une adresse soumise dépasse 3 demandes d'e-mail par heure, ALORS `identity` doit répondre `429 rate_limited`, que l'adresse ait un compte ou non.

Socle

- **Entrée unique :** `web` doit router `/api/identity`, `/api/media` et `/ws` vers leur service, et servir le client à la racine.
- **Santé :** `identity` doit répondre `200` à `GET /health`.
- **Outbox :** QUAND `identity` active un compte, `identity` doit écrire `identity.profile.updated` dans `outbox_events`, dans la même transaction.
- **Erreurs :** `identity` doit rendre chaque erreur en `application/problem+json` avec le champ `code` du contrat.

## Invariants & Boundaries

- Binding invariants: `INV-12` (mot de passe haché en Argon2id, jamais en clair, AD-24 compris : hachage sur chaque branche de l'inscription, hachage factice à la connexion d'un identifiant inconnu).
- Must not change: le relais d'outbox et JetStream appartiennent à la story 3 ; cette story écrit les lignes, elle ne les publie pas.
- Must not change: les routes `/api/media` et `/ws` ont leur service dans les stories 5 et 7 ; cette story pose seulement leur routage dans Caddy.

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E01-REQ-01, 02 | `POST /accounts` conforme, e-mail libre | `202` ; e-mail `verify_email` dans Mailpit | `curl` + Mailpit |
| E01-REQ-03 | jeton du lien | `204` ; compte `active` ; ligne `identity.profile.updated` en outbox | `curl` + `psql` |
| E01-REQ-23 | même jeton rejoué ; jeton expiré | `410 link_invalid` | `cargo test -p identity` |
| E01-REQ-05 | pseudo déjà pris | `409 username_taken` | `curl` |
| E01-REQ-06 | e-mail déjà pris | `202` ; `account_exists_notice` dans Mailpit | `curl` + Mailpit |
| E01-REQ-07, 44 | pseudos `Ab-c`, `ab`, 16 caractères | `422 invalid_username` | `curl` |
| E01-REQ-08 | mots de passe de 3 et 16 caractères | `422 invalid_password` | `curl` |
| E01-REQ-09 | connexion par e-mail, puis par pseudo | `204` ; deux cookies ; `GET /me` `200` | `curl` |
| E01-REQ-10 | identifiant inconnu ; mot de passe faux | `401 invalid_credentials`, corps identiques | `cargo test -p identity` |
| E01-REQ-04 | bon mot de passe, compte `unverified` | `403 account_unverified`, `can_resend: true` | `curl` |
| E01-REQ-04, 12 | `POST /verification-emails`, 4 fois en une heure | `202` trois fois, puis `429` | `curl` |
| E01-REQ-11 | 6 connexions fausses en 15 min, même identifiant | 6e : `429` avec `Retry-After` | `curl` |
| E01-REQ-11 | 21 connexions d'une même IP, identifiants variés | 21e : `429` | `cargo test -p identity` |
| E01-REQ-13 | `DELETE /sessions/current` | `204` ; `GET /me` suivant `401` | `curl` |
| AD-21 | ancien `refresh_token` à 10 s ; à 31 s | `204` ; puis `401`, session supprimée | `cargo test -p identity` |
| AD-20 | jeton expiré, clé inconnue, `aud` faux | `401 unauthenticated` | `cargo test -p common` |
| AD-24 | inscription et nouveau lien, e-mail connu et inconnu | réponses identiques | `cargo test -p identity` |
| Purge | compte `unverified` âgé de 7 jours | compte et jetons supprimés ; pseudo réutilisable | `cargo test -p identity` |
| INV-12 | après inscription | `password_hash` commence par `$argon2id$` ; aucun mot de passe en clair | `psql` |

Verify: sur la pile `compose`, un visiteur s'inscrit par `curl`, ouvre le lien reçu dans Mailpit, se connecte par pseudo, lit `GET /me`, renouvelle sa session et se déconnecte ; `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-comptes-et-profils/epic-comptes-et-profils.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md (AD-20, AD-21, AD-22, AD-23, AD-24, AD-25), sections Data schema and migrations, Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml
- architecture — docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md#structural-seed-and-operations
- adr — docs/adr/ADR-0003-jetons-et-session.md
- adr — docs/adr/ADR-0004-pile-technique.md

## Notes

- Personne requise : installer la chaîne Rust sur le PC local avant le premier `cargo build` (arch-epic, Codebase grounding).
- Risque haut : cette story pose le socle de tous les epics et la sécurité des comptes. Contrôle en plus des critères : relire que les temps de réponse de `POST /accounts` sont proches pour un e-mail connu et inconnu (AD-24).
