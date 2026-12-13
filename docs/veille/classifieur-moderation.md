# Veille : classifieur de modération de texte par message

Date : 2026-12-07. Moteurs : SearXNG a répondu (duckduckgo, google cse, brave). Crates.io et Medium bloquent `web_url_read` (403) ; versions prises sur lib.rs et, pour `ort`, sur l'API crates.io via WebFetch.

## Réponse courte (faits sourcés uniquement)

- Aucune source lue ne donne la latence par message ni le débit sur 2 vCPU pour un modèle de toxicité. Ces chiffres sont « source manquante » ; il faut les mesurer.
- Seul chiffre de taille certain : le DistilBERT multilingue de toxicité pèse 541 Mo en fp32 et 135,6 Mo en int8 ONNX (https://huggingface.co/api/models/gravitee-io/distilbert-multilingual-toxicity-classifier?blobs=true).
- Un billet de blog 2026 annonce « ~9 ms par requête sur CPU » pour un DistilBERT ONNX de 256 Mo (anglais, machine inconnue) : indicatif, non vérifié (snippet de recherche seulement, page non lue).

## Candidats

### 0. Règles / liste de mots maison
- Licence : sans objet. Effort : faible. Pas de modèle, pas de RAM notable.
- Qualité sur le français : aucune source mesurée. Limite connue des modèles eux-mêmes : les mots grossiers déclenchent le « toxique » quelle que soit l'intention (https://huggingface.co/unitary/multilingual-toxic-xlm-roberta/raw/main/README.md), ce qui vaut a fortiori pour une liste.

### 1. Modèle linéaire (TF-IDF / n-grammes + régression logistique ou SVM)
- Aucune source primaire lue pour latence, RAM ou F1 sur du français. Non confirmé.
- Effort : entraînement local rapide, mais il faut un jeu étiqueté (voir Jeux de données).
- Intégration Rust : pas de crate évaluée ici ; export de coefficients à réimplémenter, ou ONNX via `ort`/`tract`.

### 2. fastText (classification supervisée)
- Licence MIT (en-tête du module Python, https://fasttext.cc/docs/en/supervised-tutorial.html).
- Vitesse : l'article annonce « un milliard de mots entraînés en moins de 10 min sur CPU multicœur, 500 000 phrases classées parmi 312 000 classes en moins d'une minute » (https://arxiv.org/abs/1607.01759). Cas à 312 K classes ; le binaire est plus léger, mais aucun chiffre lu.
- Entraînement : fichier `__label__x texte`, une commande `fasttext supervised` (https://fasttext.cc/docs/en/supervised-tutorial.html). Le tutoriel montre qu'un modèle par défaut est médiocre sans prétraitement ni réglage (P@1 0,124 puis 0,563 après réglages, sur un autre jeu).
- Projet amont : dernier push du dépôt 2024-03-22 (https://api.github.com/repos/facebookresearch/fastText) ; statut « archivé » non lu.
- Rust : crate `fasttext` 0.8.1 (5 nov. 2026), « pure Rust », mainteneur messense (https://lib.rs/crates/fasttext). Aussi `fasttext-pure-rs` 0.1.0, inférence seule (https://lib.rs/search?q=fasttext). Compatibilité des fichiers `.bin` entraînés par l'outil officiel : non confirmée.
- Taille disque, RAM, F1 français : non confirmé.

### 3. Petit transformeur multilingue servi en ONNX
- Base la plus proche trouvée : `distilbert-base-multilingual-cased` (135 M de paramètres d'après le tableau de https://huggingface.co/Horizon-Labs/multilingual-toxicity-small/raw/main/README.md).
- DistilCamemBERT, MiniLM multilingue : non évalués, aucune page lue.
- Fichiers ONNX du modèle gravitee-io : fp32 541 Mo, int8 135,6 Mo (lien API ci-dessus).
- GPU : non requis d'après les fiches (ONNX CPU ; Horizon-Labs fournit des ONNX « pour CPU et navigateur »).
- Latence/RAM : « Fast DistilBERT on CPUs » (https://arxiv.org/abs/2211.07715) traite du débit CPU, mais le chiffre exact n'a pas été lu. Source manquante.
- Effort : fine-tuning sur GPU recommandé ; non chiffré par les sources.

### 4. Modèles de toxicité pré-entraînés couvrant le français (cartes brutes lues)

| Modèle | Base | Licence | F1 / AUC français (source = carte) | Taille |
|---|---|---|---|---|
| gravitee-io/distilbert-multilingual-toxicity-classifier | DistilBERT multilingue | OpenRAIL++ | F1 val. 0,9446 ; int8 0,9351 (test 85/15 sur TextDetox, donc en domaine) | 135 M ; ONNX int8 135,6 Mo |
| textdetox/xlmr-large-toxicity-classifier-v2 | XLM-R large | OpenRAIL++ | F1 fr 0,9235 | 560 M (tableau Horizon-Labs) |
| Horizon-Labs/multilingual-toxicity-small | mmBERT-small | Apache-2.0 | AUC fr 0,984 (jeu TextDetox, entraîné sur Civil Comments traduit) ; F1@0,5 moyen 15 langues 0,547 | 141 M ; ONNX int8 268 Mo |
| Horizon-Labs/multilingual-toxicity-base | mmBERT-base | Apache-2.0 | AUC moyenne 0,854 sur 15 langues | 308 M |
| unitary/multilingual-toxic-xlm-roberta | XLM-R base | Apache-2.0 | AUC fr 0,981 (tableau Horizon-Labs) ; AUC 0,92 sur la validation Jigsaw multilingue | 278 M |
| citizenlab/distilbert-base-multilingual-cased-toxicity | DistilBERT multilingue | non précisée | F1 micro 0,945, macro 0,849 (toutes langues, Jigsaw) | 135 M |

Sources : cartes brutes `raw/main/README.md` de chaque modèle (adresses ci-dessus et https://huggingface.co/citizenlab/distilbert-base-multilingual-cased-toxicity/raw/main/README.md, https://huggingface.co/textdetox/xlmr-large-toxicity-classifier-v2/raw/main/README.md, https://huggingface.co/gravitee-io/distilbert-multilingual-toxicity-classifier/raw/main/README.md).

Réserves :
- Les F1 gravitee et textdetox sont mesurés sur des données de la même source que l'entraînement : optimistes. Sur Civil Comments (anglais), ces modèles tombent à 0,81-0,90 d'AUC contre 0,97-0,99 pour Horizon-Labs (carte Horizon-Labs).
- Les chiffres de la carte Horizon-Labs sont produits par l'éditeur lui-même, et sa carte signale un audit de recouvrement train/test de 0,5 %.
- Le français des messages type Discord (argot, SMS, verlan) n'est mesuré par aucune carte : non confirmé.
- Licence OpenRAIL++ : restrictions d'usage ; le texte n'a pas été lu en détail.

### 5. API externes (comparaison coût et latence seulement)
- Perspective API : arrêt annoncé, service actif jusqu'au 31 décembre 2026, aucune aide à la migration (https://theaicemetery.com/perspective-api/, qui cite la FAQ officielle https://www.perspectiveapi.com/faq/ ; FAQ officielle non lue directement). Inutilisable pour un nouveau projet. Écart majeur.
- OpenAI Moderation (`omni-moderation-latest`) : gratuit, « plus précis en langues non anglaises » (https://openai.com/index/upgrading-the-moderation-api-with-our-new-multimodal-moderation-model/). Latence réseau, quotas, qualité en français chiffrée : non confirmés. Dépendance à un service externe obligatoire ; données transmises à un tiers.
- Stream Moderation (payant) existe en alternative ; prix non lus.

## Intégration Rust (versions)

| Crate | Version | Date | Source |
|---|---|---|---|
| `ort` (ONNX Runtime, wrapper pyke) | 2.0.0-rc.15 (aucune stable ; 1.x yanked) | 2026-10-19 | https://lib.rs/crates/ort ; API crates.io via WebFetch |
| `candle-core` | 0.11.1 | 2026-10-31 | https://lib.rs/crates/candle-core |
| `tract-onnx` | 0.23.11 | 2026-11-27 | https://lib.rs/crates/tract-onnx |
| `fasttext` (pure Rust) | 0.8.1 | 2026-11-05 | https://lib.rs/crates/fasttext |
| `fasttext-pure-rs` | 0.1.0 | non lue | https://lib.rs/search?q=fasttext |

Notes : `ort` est le seul sans version stable ; il lie ONNX Runtime 1.31 (lib.rs). Support des modèles DistilBERT/XLM-R par `tract` et `candle` : non vérifié. Tokenisation Rust (crate `tokenizers`) : non vérifiée.

## Jeux de données

| Jeu | Langues | Taille | Licence | Lien |
|---|---|---|---|---|
| textdetox/multilingual_toxicity_dataset | 15 dont fr, en | 5 000 par langue (fr 5 000, en 5 000), binaire équilibré | OpenRAIL++ | https://huggingface.co/datasets/textdetox/multilingual_toxicity_dataset/raw/main/README.md |
| Horizon-Labs/civil-comments-multilingual | 33 dont fr | 390 862 traductions automatiques, 7 étiquettes Detoxify | CC0-1.0 | https://huggingface.co/datasets/Horizon-Labs/civil-comments-multilingual/raw/main/README.md |
| Civil Comments (source anglaise) | en | non lue | CC0 d'après la carte ci-dessus | https://huggingface.co/datasets/google/civil_comments |
| Jigsaw Toxic / Multilingual (TFDS) | en, validation multilingue dont fr | non lue | non lue | https://www.tensorflow.org/datasets/catalog/wikipedia_toxicity_subtypes |
| French Hate Speech Superset (manueltonneau) | fr | 18 071 messages, haine oui/non | accès sur demande (dépôt « gated ») ; licence non lue | https://huggingface.co/datasets/manueltonneau/french-hate-speech-superset |

Notes :
- La source française de textdetox est vide dans sa carte (« French: [] ») : provenance non documentée.
- Le superset français regroupe MLMA, CAA, FTR et un corpus sexisme (annonce de recherche : https://huggingface.co/datasets/Poulpidot/FrenchHateSpeechSuperset). Données de tweets : le style diffère d'un chat.
- MLMA (multilingue, dont français) : https://ceur-ws.org/Vol-3199/paper3.pdf (taille et licence non lues).
- Étiquette « bannissable » : aucun jeu lu ne la porte ; toxique/haineux n'est pas équivalent. Écart majeur.

## Ordres de grandeur (VM 2 vCPU, 2 à 4 Go)

- Débit par candidat : source manquante pour tous. Aucune page lue ne publie de mesure sur 2 vCPU.
- RAM : seule base documentée, la taille des fichiers ONNX (135,6 Mo int8 pour DistilBERT ; 268 Mo int8 pour mmBERT-small). La RAM résidente en exécution n'est pas mesurée par les sources.
- Compatible avec 2 à 4 Go sur le papier pour les petits modèles ; XLM-R large (560 M) non évalué.

## Tableau récapitulatif

| Critère | Règles | Linéaire | fastText | DistilBERT ONNX | Modèles HF prêts | API externe |
|---|---|---|---|---|---|---|
| Latence CPU/message | non lue | non lue | non lue (article : très rapide) | non lue (blog ~9 ms, non vérifié) | idem | réseau, non lue |
| RAM | négligeable (non lue) | non lue | non lue | non lue ; fichier 135,6 Mo | 135 M-560 M de paramètres | 0 |
| Disque | nul | non lue | non lue | 135,6 Mo int8 | 135,6 à 268 Mo int8 | 0 |
| GPU | non | non | non | non à l'inférence | non à l'inférence | sans objet |
| Qualité fr publiée | non | non | non | F1 0,9446 (en domaine) | F1 0,92 à 0,94 ; AUC 0,98 | non lue |
| Effort d'entraînement | aucun | faible | faible | moyen (fine-tuning) | aucun | aucun |
| Licence | maison | libre | MIT | OpenRAIL++ (modèle) | OpenRAIL++, Apache-2.0 | conditions éditeur |
| Rust | natif | à écrire | `fasttext` 0.8.1 | `ort` rc.15, `tract` | idem | client HTTP |

## Écarts qui pèsent

1. Latence et débit : aucune mesure sourcée ; benchmark local indispensable avant toute décision.
2. Perspective API s'arrête le 31 décembre 2026.
3. `ort` n'a pas de version stable (2.0.0-rc.15).
4. Les F1 français annoncés sont en domaine, sur des données non conversationnelles ; la cible « bannissable » n'a pas de jeu étiqueté.
