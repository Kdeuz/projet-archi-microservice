# Veille : skill Claude Code frontend-slides (zarazhangrui)

Date de lecture : 2026-12-15. Moteurs : recherche générale OK (duckduckgo, google cse) ; pages brutes GitHub (raw, API). Reddit rend une page vide (non lu).

## 1. Ce que fait le skill

- Sortie : un seul fichier HTML, CSS/JS en ligne, sans npm. Scène fixe 1920×1080 mise à l'échelle (bandes noires, pas de reflow). https://raw.githubusercontent.com/zarazhangrui/frontend-slides/main/README.md ; https://raw.githubusercontent.com/zarazhangrui/frontend-slides/main/SKILL.md
- Workflow : 0 détecter le mode (nouveau, conversion PPTX, amélioration) ; 1 questions groupées (but, longueur, contenu, densité) ; 2 trois aperçus de style (1 preset sûr, 1 gabarit « bold », 1 libre) dans `.frontend-slides/slide-previews/` ; 3 génération ; 4 conversion PPTX ; 5 livraison ; 6 partage (Vercel ou PDF). Source : SKILL.md.
- Styles : 12 presets (Bold Signal, Electric Studio, Creative Voltage, Dark Botanical, Notebook Tabs, Pastel Geometry, Split Pastel, Vintage Editorial, Neon Cyber, Terminal Green, Swiss Modern, Paper & Ink) + 34 gabarits optionnels. Source : README.md.
- Options : flèches, Espace, PageUp/Down, tactile, molette ; édition en ligne (touche E, Ctrl+S) ; `prefers-reduced-motion`. Sources : SKILL.md ; https://raw.githubusercontent.com/zarazhangrui/frontend-slides/main/html-template.md
- Export PDF : `bash scripts/export-pdf.sh deck.html [out.pdf] [--compact]`, Playwright, captures PNG 1920×1080 (statique, ~20 Mo pour 18 slides ; `--compact` 1280×720). Source : SKILL.md.
- Notes de présentateur : aucune fonction native sur main. Le SKILL.md ne cite que des notes PPTX converties en commentaires HTML. La PR #107 (mode présentateur à deux fenêtres) est une proposition ; fusion non confirmée. https://api.github.com/repos/zarazhangrui/frontend-slides/issues/107
- Installation : `/plugin marketplace add https://github.com/zarazhangrui/frontend-slides` puis `/plugin install frontend-slides@frontend-slides`, appel `/frontend-slides:frontend-slides`. URL HTTPS conseillée (la forme courte peut passer en SSH). Manuel : `git clone https://github.com/zarazhangrui/frontend-slides.git ~/.claude/skills/frontend-slides`, appel `/frontend-slides`. Source : README.md.

## 2. Retours et pièges

- Densité : le skill demande « parlé » ou « lu ». Mode parlé : une idée par slide, 1 à 3 puces, plus de slides plutôt que du texte réduit. Source : SKILL.md.
- Débordement : règle « pas de scroll, pas de débordement » ; à vérifier en capture, `scrollHeight` ne suffit pas (panneaux qui se recouvrent). Source : SKILL.md.
- Défauts constatés par un contributeur : 24 slides pour un contenu de 9, slides vides à 20-30 %, barres de navigation sur le pied de page, décalage de centrage de la scène. Proposition d'audit automatique `audit-deck.py` (PR #109, ouverte au moment de la lecture). https://api.github.com/repos/zarazhangrui/frontend-slides/issues/109
- PDF : l'impression navigateur du HTML était cassée (pas de `@page`, animations `.reveal` à opacité 0, fonds supprimés, page blanche après chaque slide). Correctif proposé PR #105, fusion non confirmée. https://api.github.com/repos/zarazhangrui/frontend-slides/issues/105
- PDF : chemin de sortie relatif => PDF perdu en silence (issue #106). https://github.com/zarazhangrui/frontend-slides/issues/106 (liste lue via l'API ; corps non lu).
- Sécurité : `deploy.sh` peut publier tout le dossier parent, et le serveur d'`export-pdf.sh` est joignable depuis le LAN (issue #115, ouverte, 2026-10-12). Pour un oral : ne pas déployer, exporter sans `deploy.sh`. https://api.github.com/repos/zarazhangrui/frontend-slides/issues/115
- Polices : Fontshare / Google Fonts par lien, jamais en police système. Projection en salle sans réseau : polices non chargées (déduction, aucune page ne le dit). Source : html-template.md.
- Viewport 16:9 : la scène reste 16:9, bandes noires si le projecteur est en 4:3 ou 16:10. Source : SKILL.md.
- Forks et comparatifs : html-slides (même flux + composants « architecture flow diagrams », notes, minuteur, double écran). https://htmlslides.com/blog/html-slides-vs-frontend-slides/ . Retours Reddit/X/HN : non lus (page Reddit vide, aucun résultat exploitable).

## 3. Fichier de design en entrée

- Aucun design.md ou brief de style n'est attendu de l'utilisateur. Le skill pose ses questions puis génère les aperçus. Source : SKILL.md.
- `design.md` existe seulement dans le pack de gabarits (un par gabarit, lu après le choix). Source : README.md.
- Conseillé : nommer d'emblée un preset ou un gabarit (« honoré comme une des trois options »), donner le contenu prêt et les images (dossier évalué image par image). Source : SKILL.md.
- Pour un oral : choisir « Low density / speaker-led », contenu fourni, préset sobre type Swiss Modern ou Notebook Tabs (suggestion, non tranchée), PDF de secours.

Écart ou inconnue : version/date de release non lue (pas de release GitHub consultée) ; état des PR #105, #107, #109 à vérifier avant de compter dessus.
