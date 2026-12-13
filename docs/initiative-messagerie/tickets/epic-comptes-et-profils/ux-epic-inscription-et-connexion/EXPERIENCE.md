---
name: Racconnect — Comptes (inscription, activation, connexion, accueil)
status: draft
updated: 2026-12-12
sources:
  - ../epic-comptes-et-profils.md
  - ../tickets/story-frontend-inscription-activation-et-connexion.md
  - ../arch-epic-comptes-et-profils/contract.yaml
  - DESIGN.md
---

# Racconnect — Experience (story 2)

Périmètre : story 2. Hors périmètre : mot de passe oublié, profil, présence, export, suppression. Les jetons viennent de [DESIGN.md](DESIGN.md). La maquette fait foi pour la composition ; ce fichier gagne en cas de conflit : [mockups/comptes-ecrans.html](mockups/comptes-ecrans.html). Le panneau « Démo » de la maquette force chaque réponse d'`identity`.

## Foundation

Client Lit servi par `web`, routes `/register`, `/login`, `/verify-email`, `/` (accueil). Cookies httpOnly : le client ne lit jamais de jeton. Un visiteur sans session qui ouvre `/` va sur `/login`.

## Information Architecture

| Surface | Route | Atteint depuis | But | Couvre |
|---|---|---|---|---|
| Inscription | `/register` | Lien de `/login` | Créer un compte | E01-REQ-01, 05, 06, 07, 44, 08 |
| Lien envoyé | `/register` (état) | Envoi accepté | Annoncer l'e-mail | E01-REQ-06 |
| Activation | `/verify-email?token=` | Lien d'e-mail | Activer le compte | E01-REQ-03, 23 |
| Connexion | `/login` | Lien de `/register`, lien d'e-mail, fin de session | Ouvrir une session | E01-REQ-09, 10, 04, 11 |
| Accueil connecté | `/` | Connexion réussie | Montrer le pseudo et sortir | E01-REQ-09, 13 |

Le renouvellement de session (E01-REQ-09) n'a pas d'écran propre : voir [Session expirée](#state-patterns).

## Key Flows

**Léa s'inscrit et se connecte.**

1. Léa ouvre `/register`, saisit e-mail, pseudo `lea.k`, mot de passe.
2. Le client valide pseudo et mot de passe avant tout envoi (E01-REQ-07, 44, 08). Une erreur bloque l'envoi.
3. `202` : écran « Vérifie ta boîte mail », même texte que l'e-mail ait un compte ou non (E01-REQ-06).
4. Léa clique le lien. `/verify-email` envoie le jeton ; `204` : « Compte activé », bouton vers `/login` (E01-REQ-03).
5. Léa se connecte avec son pseudo ; `204` : accueil avec « Bienvenue, lea.k » (E01-REQ-09).
6. Elle clique « Déconnexion » ; retour sur `/login` (E01-REQ-13).

Branches d'échec :

- `username_taken` : erreur sous le champ pseudo, les autres champs restent remplis (E01-REQ-05).
- Lien rouvert ou périmé : `link_invalid` → « Lien expiré ou déjà utilisé » avec accès à `/login` (E01-REQ-23).
- Compte non activé : `account_unverified` → avertissement avec « Recevoir un nouveau lien » (E01-REQ-04). Le renvoi affiche le même texte pour toute adresse.
- `rate_limited` : message avec le délai de `Retry-After` en décompte ; le formulaire revient à la fin (E01-REQ-11).

## Voice and Tone

Tutoiement, phrases courtes, aucune formule creuse. Voir [Microcopy](#microcopy).

## Component Patterns

| Composant | Règle de comportement |
|---|---|
| Carte d'authentification | Une seule par écran. Logo en tête (`alt="Racconnect"`, voir [DESIGN.md#logo](DESIGN.md#logo)). Le premier champ reçoit le focus à l'ouverture. |
| Champ | Libellé toujours visible. Erreur sous le champ, liée par `aria-describedby`, `aria-invalid="true"`. L'erreur disparaît à la prochaine saisie. |
| Mot de passe | Bouton « Afficher/Masquer ». Longueur comptée en caractères Unicode. |
| Bouton primaire | Pendant l'envoi : désactivé, spinner et verbe au gérondif. Un seul envoi à la fois. |
| Message d'état | `role="alert"` pour une erreur, `role="status"` pour une info. Placé en tête de carte. |
| Décompte d'attente | Remplace le formulaire. Décompte en secondes depuis `Retry-After`. À zéro, le formulaire revient avec les valeurs saisies. |

## State Patterns

| Surface | État | Traitement | Contrat |
|---|---|---|---|
| Inscription | Vide | Champs vides, aide sous le pseudo (3–15, `a-z 0-9 _ .`) et le mot de passe (4–15). | — |
| Inscription | Règle violée | Erreur sous le champ, aucune requête partie. | E01-REQ-07, 44, 08 |
| Inscription | Envoi | Bouton désactivé « Création… ». | — |
| Inscription | `username_taken` | « Ce pseudo est déjà pris. » sous le pseudo. | E01-REQ-05 |
| Inscription | `invalid_username`, `invalid_password`, `validation_failed` | Erreur sous le champ nommé dans `errors[].field`. | E01-REQ-08 |
| Inscription | `202` | Écran « Vérifie ta boîte mail ». | E01-REQ-06 |
| Activation | Chargement | Spinner et « Activation en cours… » à l'ouverture. | E01-REQ-03 |
| Activation | `204` | « Compte activé », bouton « Se connecter ». | E01-REQ-03 |
| Activation | `link_invalid` | « Lien expiré ou déjà utilisé », bouton vers `/login`. | E01-REQ-23 |
| Activation | Jeton absent de l'URL | Même écran que `link_invalid`, sans appel. | E01-REQ-23 |
| Connexion | `invalid_credentials` | Un seul message : « Identifiant ou mot de passe incorrect. » Ne dit pas lequel. | E01-REQ-10 |
| Connexion | `account_unverified` | Avertissement avec bouton texte « Recevoir un nouveau lien ». | E01-REQ-04 |
| Connexion | Nouveau lien envoyé | « Si ce compte existe et n'est pas activé, un nouveau lien vient d'être envoyé. » | E01-REQ-04 |
| Connexion | `rate_limited` | Décompte lu dans `Retry-After`. | E01-REQ-11 |
| Connexion | Réseau coupé | « Connexion impossible. Vérifie ton réseau et réessaie. » Champs conservés. | — |
| Session expirée | `unauthenticated` | Un renouvellement, appel rejoué, écran inchangé. | E01-REQ-09 |
| Session expirée | Renouvellement refusé | Redirection `/login` avec « Ta session a expiré. Reconnecte-toi. » | E01-REQ-09 |
| Accueil | Déconnexion | Lien « … » pendant l'appel, puis `/login`. | E01-REQ-13 |
| Accueil | Aucune conversation | « Tes conversations apparaîtront ici. » | — |

Storyboard connexion : K0 formulaire → K1 bouton désactivé avec spinner → K2 accueil, ou K2′ message d'erreur avec champs conservés et focus sur le message.

## Microcopy

| Do | Don't |
|---|---|
| « Identifiant ou mot de passe incorrect. » | « Ce pseudo n'existe pas. » (fuite de compte, E01-REQ-10) |
| « Si cette adresse peut créer un compte, un lien vient d'y être envoyé. » | « Cet e-mail est déjà utilisé. » (E01-REQ-06) |
| « Trop de tentatives. Réessaie dans 45 s. » | « Erreur 429. » |
| « Ce pseudo est déjà pris. » | « Conflit. » |
| « Lien expiré ou déjà utilisé. » | « Jeton invalide. » |

Accessibilité : le focus suit l'ordre visuel ; `Entrée` envoie ; le focus va sur le premier champ en erreur après un refus ; chaque message d'état se lit par lecteur d'écran (`role`). Les normes WCAG formelles sont hors périmètre (opt-in), mais l'anneau de focus et le contraste du texte sont tenus.

## Responsive

Carte pleine largeur sous 700 px. Accueil : la colonne des serveurs et celle des conversations se replient (leur navigation relève des epics suivants).
