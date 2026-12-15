---
name: Racconnect — slides de l'oral
description: Recette visuelle des slides de l'oral du 2026-12-16. Lue par le skill frontend-slides avant la génération.
status: draft
updated: 2026-12-15
source: docs/initiative-messagerie/tickets/epic-comptes-et-profils/ux-epic-inscription-et-connexion/DESIGN.md (charte Racconnect, thème clair)
stage: { width: 1920px, height: 1080px, ratio: '16:9' }
colors:
  bg: '#f5f6f8'
  surface: '#ffffff'
  band: '#1a1b1e'
  border: '#d4d7dc'
  text: '#1a1b1e'
  muted: '#5c6370'
  accent: '#5b4be0'
  accent-soft: '#ecebfc'
  on-accent: '#ffffff'
  success: '#1b7f3b'
  warn: '#8a6100'
  danger: '#c62828'
typography:
  display: { fontFamily: 'Bricolage Grotesque', fontWeight: 700, lineHeight: 1.05 }
  body: { fontFamily: 'IBM Plex Sans', fontWeight: 400, lineHeight: 1.35 }
  mono: { fontFamily: 'JetBrains Mono', fontWeight: 500 }
  sizes: { hero: 120px, title: 76px, statement: 48px, lead: 40px, body: 34px, table: 26px, code: 28px, label: 22px }
spacing: { margin-x: 120px, margin-top: 96px, footer: 64px, gap: 32px }
rounded: { sm: 8px, md: 14px, lg: 24px }
---

# Racconnect — slides de l'oral

Ce fichier fixe le style des slides. Le contenu vient de [oral.md](../oral.md) : ce fichier ne le répète pas.

## Principes

- Charte de l'application, en thème clair : le jury voit les mêmes couleurs et le même logo dans les slides et dans la démo. Un fond clair reste lisible sur un vidéoprojecteur de salle.
- Une idée par slide, quelques puces, des schémas. La partie 3 (architecture) est plus dense : tableaux, schémas annotés.
- Les slides suivent les parties et les numéros de slide de `oral.md`. Le détail reste à l'oral.
- Un seul accent. Le violet `accent` marque la structure (numéro de partie, filet, élément mis en avant), jamais un paragraphe entier.

## Scène

- Scène fixe de 1920 × 1080, mise à l'échelle entière dans la fenêtre (règle du skill, `viewport-base.css`).
- Marges : 120 px à gauche et à droite, 96 px en haut. Pied de slide de 64 px.
- Aucun défilement, aucun débordement. Un contenu trop long se coupe en deux slides : on ne réduit jamais la police sous les tailles minimales.

## Couleurs

Base : jetons clairs de la charte (`tokens.css`, `:root[data-theme="light"]`). Deux ajouts propres aux slides :

- `band` : fond presque noir des slides de titre, de démo et de fin. Le logo y prend sa version `racconnect-sur-fond-sombre.png`.
- `accent-soft` : fond léger d'une cellule ou d'une carte mise en avant.

États (`success`, `warn`, `danger`) : verdicts des mesures et état codé ou conçu. Une couleur ne porte jamais seule un sens : un libellé l'accompagne toujours (« Bon », « Passable », « conçu »).

## Typographie

| Rôle | Police | Taille | Usage |
|---|---|---|---|
| hero | Bricolage Grotesque 700 | 120 px | nom du produit sur la slide de titre |
| title | Bricolage Grotesque 700 | 76 px | titre de chaque slide |
| statement | Bricolage Grotesque 600 | 48 px | message clé, sur la première slide d'une partie |
| lead | IBM Plex Sans 500 | 40 px | phrase d'accroche sous un titre |
| body | IBM Plex Sans 400 | 34 px | puces |
| table | IBM Plex Sans 400 | 26 px | cellules de tableau, légendes de schéma |
| code | JetBrains Mono 500 | 28 px | `AD-n`, `ADR-000n`, noms de service, sujets NATS |
| label | IBM Plex Sans 600, capitales, interlettrage 0.08em | 22 px | pied de slide, en-têtes de colonne |

- Aucun texte sous 22 px : la dernière rangée de la salle doit le lire.
- Polices servies en local (`slides/fonts/*.woff2`), pas par Google Fonts : la salle n'a peut-être pas de réseau. Les trois polices sont sous licence OFL.
- Les identifiants (`AD-3`, `core`, `seq`) passent en `code`, sur fond `accent-soft`, arrondi `sm`.

## Gabarits de slide

Aucune slide de section : on gagne du temps. La première slide d'une partie porte en plus, au-dessus du titre, le numéro et le nom de la partie en `label` `accent`, et sous le titre le message clé de `oral.md` en `statement`, avec un filet `accent` de 8 px à gauche. La partie 2 n'affiche pas de message clé.

1. **Titre** : fond `band`. Logo centré (hauteur 160 px), sous-titre « Oral d'architecture microservices — ING3 », date, quatre prénoms.
2. **Contenu** : titre, accroche en `lead` facultative, 1 à 4 puces. Une puce tient sur deux lignes au plus.
3. **Tableau** : titre, tableau pleine largeur, 6 lignes au plus. En-têtes en `label`, lignes séparées par `border`, aucune grille verticale. La colonne clé passe en gras.
4. **Schéma** : titre, schéma SVG en ligne sur 70 % de la largeur, 2 à 3 annotations à droite.
5. **Mesures** : barres horizontales du p95 par scénario, avec deux repères verticaux, Bon 300 ms et Passable 1 s. Verdict écrit au bout de chaque barre.
6. **Deux colonnes** : comparaison (en moins / en plus, codé / conçu). Colonne de gauche pleine, colonne de droite en bordure tiretée quand elle décrit du conçu.
7. **Démo** : fond `band`, « Démo » en `hero`, liste courte du parcours.
8. **Fin** : fond `band`, logo, « Questions ».

## Plan des slides

Dix-neuf slides. Les numéros de `oral.md` restent valables, sauf en partie 3 où deux slides se coupent en deux.

| Partie | Slides de `oral.md` | Slides du deck |
|---|---|---|
| Titre | — | 1 |
| 1. Choix du projet | 1, 2 | 2, 3 |
| 2. Organisation et méthode | 4 à 6 (la slide 3, l'équipe, est retirée du deck) | 4 à 6 |
| 3. Pile et architecture | 7 ; 8 coupée en tableau des services puis schéma des services ; 9 ; 10 coupée en schéma de l'outbox puis règles de livraison ; 11 à 13 | 7 à 15 |
| 4. Fait et reste à faire | 14, 15 | 16, 17 |
| 5. Démo | vidéo | 18 |
| Fin | — | 19 |

## Schémas

- Dessinés en SVG dans la page, jamais en image : ils restent nets et prennent la police du thème.
- Service : rectangle arrondi `md`, fond `surface`, bordure 3 px. Codé : bordure pleine `text`. Conçu (`classifier`) : bordure tiretée `muted` et étiquette « conçu ».
- Bus NATS : bande horizontale `accent-soft`, bordure `accent`. PostgreSQL : cylindre.
- Flèches 3 px, `muted`. Libellé de flèche en `table`, sur fond `bg`.
- Le schéma des services reprend le `flowchart` de l'arch-spine (section « Design paradigm and boundaries ») sans rien ajouter ni retirer.

## Pied de slide

Sur toutes les slides sauf titre, démo et fin : à gauche le titre de la partie en `label` ; à droite le numéro de slide (« 7 / 19 ») ; logo à 32 px de haut en bas à droite.

## Mouvement

- Une seule entrée par slide : le contenu monte de 24 px en fondu, 300 ms, puces décalées de 80 ms.
- Aucune animation dans les tableaux et les mesures : on lit des chiffres.
- `prefers-reduced-motion` coupe toute animation.

## Livraison

- Un seul fichier `slides/index.html`, polices et logo à côté, chemins relatifs.
- Navigation au clavier (flèches, espace) pour un orateur qui tient la télécommande.
- Export PDF de secours par `scripts/export-pdf.sh` du skill. On ne déploie pas (`deploy.sh` publie tout le dossier parent).
- Le skill n'a pas de notes d'orateur : les notes restent dans `oral.md`.
- Vérification : capture de chaque slide à 1920 × 1080, aucun débordement ni chevauchement.
