---
id: 2
type: story
title: "Frontend : inscription, activation et connexion"
parent: epic-comptes-et-profils
covers: [E01-REQ-01, E01-REQ-03, E01-REQ-04, E01-REQ-05, E01-REQ-06, E01-REQ-07, E01-REQ-44, E01-REQ-08, E01-REQ-09, E01-REQ-10, E01-REQ-11, E01-REQ-13, E01-REQ-23]
okrs: []
invariants: []
context: [docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml, docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md, docs/adr/ADR-0003-jetons-et-session.md, docs/adr/ADR-0004-pile-technique.md, docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/ux-epic-inscription-et-connexion.md, docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/DESIGN.md, docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/EXPERIENCE.md]
after: [1]
refined: true
hitl: false
risk: medium
---

# Frontend : inscription, activation et connexion

## Description

Un visiteur s'inscrit, active son compte, se connecte et se déconnecte dans le client Lit servi par `web`, avec les messages d'erreur du contrat. La story consomme l'API de la story 1 et pose le client minimal sur lequel s'appuient les stories frontend suivantes.

## Requirements

- **E01-REQ-01 — Inscription :** QUAND un visiteur soumet un e-mail, un pseudo et un mot de passe, le client doit envoyer la demande de création de compte à `identity`.
- **E01-REQ-06 — Réponse identique :** QUAND `identity` répond `202` à l'inscription, le client doit afficher le même message, que l'e-mail ait un compte ou non.
- **E01-REQ-05 — Pseudo pris :** SI `identity` répond `username_taken`, ALORS le client doit afficher que le pseudo est pris, sur le champ du pseudo.
- **E01-REQ-07 — Caractères du pseudo :** SI le pseudo contient un caractère autre que `a-z`, `0-9`, `_` ou `.`, ALORS le client doit refuser l'envoi et afficher la règle.
- **E01-REQ-44 — Longueur du pseudo :** SI le pseudo compte moins de 3 ou plus de 15 caractères, ALORS le client doit refuser l'envoi et afficher la règle.
- **E01-REQ-08 — Longueur du mot de passe :** SI le mot de passe compte moins de 4 ou plus de 15 caractères, ALORS le client doit refuser l'envoi et afficher la règle.
- **E01-REQ-08 — Refus du serveur :** SI `identity` répond `invalid_username`, `invalid_password` ou `validation_failed`, ALORS le client doit afficher l'erreur sur le champ nommé.
- **E01-REQ-03 — Activation :** QUAND un visiteur ouvre `/verify-email` avec un jeton, le client doit envoyer ce jeton à `identity`.
- **E01-REQ-03 — Compte activé :** QUAND `identity` répond `204` à l'activation, le client doit afficher que le compte est actif et proposer la connexion.
- **E01-REQ-23 — Lien périmé :** SI `identity` répond `link_invalid`, ALORS le client doit afficher que le lien a expiré ou a déjà servi.
- **E01-REQ-09 — Connexion :** QUAND un visiteur soumet son e-mail ou son pseudo avec son mot de passe, le client doit demander une session à `identity`.
- **E01-REQ-09 — Accueil connecté :** QUAND `identity` répond `204` à la connexion, le client doit afficher la page d'accueil avec le pseudo de l'utilisateur.
- **E01-REQ-09 — Renouvellement :** QUAND `identity` répond `unauthenticated` à un appel, le client doit renouveler la session une fois puis rejouer l'appel.
- **E01-REQ-09 — Renouvellement refusé :** SI le renouvellement de la session échoue, ALORS le client doit afficher l'écran de connexion.
- **E01-REQ-10 — Identifiants faux :** SI `identity` répond `invalid_credentials`, ALORS le client doit afficher un seul message qui ne dit pas lequel des deux est faux.
- **E01-REQ-04 — Compte non vérifié :** SI `identity` répond `account_unverified`, ALORS le client doit proposer l'envoi d'un nouveau lien de vérification.
- **E01-REQ-04 — Nouveau lien :** QUAND le visiteur demande un nouveau lien, le client doit envoyer la demande à `identity` et afficher le même message que pour une adresse inconnue.
- **E01-REQ-11 — Limite de débit :** SI `identity` répond `rate_limited`, ALORS le client doit afficher le délai d'attente lu dans `Retry-After`.
- **E01-REQ-13 — Déconnexion :** QUAND un utilisateur connecté se déconnecte, le client doit demander la fermeture de sa session puis afficher l'écran de connexion.

## Invariants & Boundaries

- Binding invariants: aucun propre à la story ; `INV-12` (mot de passe haché) reste du ressort d'`identity`.
- Must not change: les routes et codes d'erreur de `identity` (contract.yaml, `http.identity`, `errors`) ; les routes de `web/Caddyfile` ; les gabarits d'e-mail de `services/identity/src/mail.rs`.

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E01-REQ-01, E01-REQ-06 | Formulaire d'inscription valide | Message « lien envoyé » ; un e-mail arrive dans Mailpit | Navigateur, Mailpit |
| E01-REQ-05 | Pseudo déjà pris | Message « pseudo pris » sur le champ pseudo | Navigateur |
| E01-REQ-07, E01-REQ-44, E01-REQ-08 | Pseudo `A!`, pseudo de 2 caractères, mot de passe de 3 caractères | Envoi refusé, règle affichée, aucune requête partie | Test du composant, navigateur |
| E01-REQ-03, E01-REQ-23 | Lien Mailpit, puis le même lien rouvert | Compte actif, puis message de lien déjà utilisé | Navigateur, Mailpit |
| E01-REQ-09, E01-REQ-10 | Bon mot de passe, puis faux | Page d'accueil avec pseudo, puis message unique d'identifiants faux | Navigateur |
| E01-REQ-09 | Jeton d'accès expiré, appel d'API | Un renouvellement, appel rejoué, écran inchangé | Test du client d'API |
| E01-REQ-04 | Connexion d'un compte non activé | Proposition d'un nouveau lien, puis nouvel e-mail dans Mailpit | Navigateur, Mailpit |
| E01-REQ-11 | 6 connexions fausses de suite | Message d'attente avec la durée de `Retry-After` | Navigateur |
| E01-REQ-13 | Clic sur déconnexion | Écran de connexion ; un appel authentifié répond `401` | Navigateur |

Verify: Dans le navigateur : inscription, clic sur le lien reçu dans Mailpit, connexion par pseudo, page d'accueil connectée, déconnexion ; un pseudo pris, un mot de passe de 3 caractères et un compte non vérifié affichent chacun leur message.

## References

- parent — docs/initiative-messagerie/tickets/epic-comptes-et-profils/epic-comptes-et-profils.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md (AD-20, AD-21, AD-24, Stack)
- architecture — docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml, sections `errors`, `limits`, `http.identity`
- adr — docs/adr/ADR-0003-jetons-et-session.md
- adr — docs/adr/ADR-0004-pile-technique.md
- design — docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/DESIGN.md, docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/EXPERIENCE.md (routes, états, microcopy), maquette docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/mockups/comptes-ecrans.html

## Notes

- Decision: 2026-12-12 — Le design des écrans passe par Sally (`bmad-agent-ux-designer`) avant le build, limité aux écrans de cette story : inscription, activation, connexion, accueil connecté. Le build lit son résultat dans `context:`.
- Decision: 2026-12-12 — Le design de Sally est lié dans `context:` et References. Le bouton « Afficher/Masquer » du mot de passe reste (porteur du produit) ; il vit dans EXPERIENCE.md, sans exigence propre.
- Assumption: le client sert `/register`, `/login` et `/verify-email`. Les gabarits d'e-mail de la story 1 pointent déjà vers `/verify-email?token=…` et `/login`.
- Decision: 2026-12-12 — L'image de `web` devient un Dockerfile multi-étapes : Node construit le client, Caddy le sert. Le cours demande un Dockerfile par service.
- Decision: 2026-12-12 — TypeScript 5.x, sans essai de TypeScript 7 (délai du rendu). La version exacte se lit sur npm avant de l'écrire.
- Decision: 2026-12-12 — Le produit s'appelle Racconnect (titre de l'onglet et en-tête du client). `web/public/index.html` est remplacé par le client ; le design reste `status: draft` dans `DESIGN.md`.
