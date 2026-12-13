---
name: Racconnect
description: Thème sombre sobre pour une messagerie. Jetons de base posés par l'epic Comptes et profils, à adopter par les epics suivants.
status: draft
updated: 2026-12-12
colors:
  bg: '#1a1b1e'
  surface: '#25272b'
  field: '#1a1b1e'
  border: '#3a3d43'
  text: '#f2f3f5'
  muted: '#aab0b8'
  accent: '#6d5ef0'
  accent-hover: '#7d70f3'
  link: '#a79ff7'
  danger: '#ff7b7b'
  success: '#4ade80'
  warn: '#f5c451'
typography:
  display: { fontFamily: 'system-ui, -apple-system, Segoe UI, sans-serif', fontSize: 24px, fontWeight: 700, lineHeight: 1.25 }
  body: { fontFamily: 'system-ui, -apple-system, Segoe UI, sans-serif', fontSize: 16px, fontWeight: 400, lineHeight: 1.5 }
  caption: { fontSize: 13px, fontWeight: 400, lineHeight: 1.4 }
  label: { fontSize: 12px, fontWeight: 700, letterSpacing: 0.04em }
rounded: { sm: 6px, md: 8px, lg: 14px, full: 9999px }
spacing: { '1': 4px, '2': 8px, '3': 12px, '4': 16px, '5': 24px, '6': 32px }
components:
  card: { backgroundColor: '{colors.surface}', rounded: '{rounded.lg}', padding: '{spacing.6}', width: 420px }
  input: { backgroundColor: '{colors.field}', textColor: '{colors.text}', rounded: '{rounded.md}', height: 44px, borderColor: '{colors.border}' }
  input-error: { borderColor: '{colors.danger}' }
  button-primary: { backgroundColor: '{colors.accent}', textColor: '#ffffff', rounded: '{rounded.md}', height: 44px }
  button-primary-hover: { backgroundColor: '{colors.accent-hover}' }
  button-ghost: { backgroundColor: transparent, borderColor: '{colors.border}', rounded: '{rounded.md}', height: 44px }
  alert-error: { textColor: '{colors.danger}', rounded: '{rounded.md}' }
  alert-warn: { textColor: '{colors.warn}', rounded: '{rounded.md}' }
  alert-success: { textColor: '{colors.success}', rounded: '{rounded.md}' }
---

# Racconnect — Design

Aucun `DESIGN.md` parent n'existe. Ce fichier pose les jetons de base de l'initiative. L'epic E01 le porte ; les epics suivants l'héritent et ne le copient pas.

## Brand & Style

Sombre, dense et calme. Une seule couleur d'accent. Aucune illustration lourde : l'interface s'efface devant les conversations.

## Logo

Marque : Racconnect (raton laveur dans une enveloppe). Deux versions monochromes, fond transparent, rognées à 1200 px de large dans `web/public/brand/` :

| Fichier | Couleur du tracé | Se pose sur |
|---|---|---|
| `racconnect-sur-fond-sombre.png` | blanc | `{colors.bg}`, `{colors.surface}` (thème actuel) |
| `racconnect-sur-fond-clair.png` | presque noir | fond clair (thème clair différé, e-mails, documents) |

Règles : hauteur 44 px en tête de carte d'authentification, 28 px en tête de la colonne des conversations ; centré sur la carte ; marge basse `{spacing.5}`. Jamais de filtre, d'étirement ni de fond plein derrière. Les originaux 4000 × 4000 `lightlogo.png` et `darklogo.png` restent dans le même dossier comme sources ; le client ne les charge pas.

## Colors

- `{colors.bg}` : fond de page. `{colors.surface}` : cartes et panneaux.
- `{colors.accent}` : action principale et marque. Un seul bouton `accent` par écran.
- `{colors.danger}`, `{colors.warn}`, `{colors.success}` : texte et bordure des messages d'état, jamais en aplat plein. Une couleur n'est jamais le seul signal : chaque message porte aussi un texte.
- Contraste vérifié à l'œil sur `{colors.surface}` ; `{colors.muted}` ne sert qu'au texte secondaire.

## Typography

Pile système. `{typography.display}` pour le titre d'écran, `{typography.body}` pour le texte, `{typography.caption}` pour aides et erreurs, `{typography.label}` en capitales pour les libellés de champ. Le champ de saisie reste à 16 px : iOS ne zoome pas.

## Layout & Spacing

Écran d'authentification : une carte `{components.card}` centrée, largeur maximale 420 px, marge 24 px. En dessous de 700 px, la carte prend toute la largeur, remplissage `{spacing.5}`. Accueil connecté : trois colonnes 72 px (serveurs), 240 px (conversations), reste (contenu) ; sous 700 px, une seule colonne.

## Elevation & Depth

Une ombre unique sous la carte (`0 8px 32px` à 40 % de noir). Le reste se distingue par le ton de fond.

## Shapes

`{rounded.md}` pour champs et boutons, `{rounded.lg}` pour les cartes, `{rounded.full}` pour les avatars.

## Components

Voir les jetons `components` ci-dessus. Comportements dans [EXPERIENCE.md](EXPERIENCE.md#component-patterns).

## Do's and Don'ts

- Do : un seul bouton primaire par écran ; erreur sous le champ concerné.
- Do : focus visible, anneau blanc de 2 px.
- Don't : couleur seule pour signaler une erreur.
- Don't : copier la marque ou les couleurs d'un autre produit de messagerie.
