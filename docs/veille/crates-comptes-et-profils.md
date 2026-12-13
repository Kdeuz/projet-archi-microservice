# Veille : crates et outils pour l'arch-epic E01 (comptes et profils)

Date : 2026-12-08. Moteurs : suspendus en partie (duckduckgo CAPTCHA, brave limité). crates.io (API) renvoie 403 au lecteur : les versions viennent de lib.rs (miroir de crates.io) et des `Cargo.toml` bruts GitHub.

## Tableau récapitulatif

| Élément | Version | Date | Licence | Source |
|---|---|---|---|---|
| jsonwebtoken | 12.0.0 (= pile) | 2026-11-13 | MIT | https://lib.rs/crates/jsonwebtoken ; https://raw.githubusercontent.com/Keats/jsonwebtoken/master/Cargo.toml |
| lettre | 0.11.25 | 2026-12-02 | MIT | https://lib.rs/crates/lettre ; https://raw.githubusercontent.com/lettre/lettre/master/Cargo.toml |
| infer | 0.22.0 | 2026-07-15 | MIT | https://lib.rs/crates/infer |
| image | 0.25.10 | 2026-03-10 | MIT OR Apache-2.0 | https://lib.rs/crates/image ; https://raw.githubusercontent.com/image-rs/image/main/Cargo.toml |
| tower_governor | 0.8.0 | 2025-08-14 | MIT OR Apache-2.0 | https://lib.rs/crates/tower_governor ; https://raw.githubusercontent.com/benwis/tower-governor/main/Cargo.toml |
| governor | 0.10.4 | 2025-12-16 | MIT | https://lib.rs/crates/governor |
| csv | 1.4.0 | 2025-10-17 | Unlicense OR MIT | https://lib.rs/crates/csv |
| zip | 9.9.0 | 2026-11-28 | MIT | https://lib.rs/crates/zip ; https://raw.githubusercontent.com/zip-rs/zip2/master/Cargo.toml |
| lit (npm) | 3.3.3 (= pile) | non lue | BSD-3-Clause (non relu pour lit) | https://registry.npmjs.org/lit/latest |
| typescript (npm) | 7.0.2 (= pile) ; 7.0 sortie le 2026-07-08 | | | https://registry.npmjs.org/typescript/latest ; https://devblogs.microsoft.com/typescript/announcing-typescript-7-0/ |
| vite (npm) | 8.4.2 (= pile) | non lue | | https://registry.npmjs.org/vite/latest |
| @lit-labs/router | 0.1.4, toujours `latest` | 2025-02-14 (champ `modified` du registre) | BSD-3-Clause | https://registry.npmjs.org/@lit-labs/router |
| @vaadin/router | 2.0.1, déprécié | 2025-11-14 (snippet npmjs, non relu sur la page) | Apache-2.0 | https://registry.npmjs.org/@vaadin/router ; https://raw.githubusercontent.com/vaadin/router/main/README.md |
| NATS server | 2.15 (docs « latest ») ; tags 2.15.4-RC.2 vus | | | https://docs.nats.io/reference/config/ ; https://api.github.com/repos/nats-io/nats-server/releases |

Écart avec la pile donnée : aucun sur jsonwebtoken, lit, typescript, vite. Les autres crates ne figuraient pas dans la pile.

## 1. jsonwebtoken 12.0.0

- EdDSA : oui. La liste des algorithmes du README comprend `EdDSA` (https://lib.rs/crates/jsonwebtoken). Pas de ligne séparée Ed25519 : EdDSA désigne ici Ed25519, non confirmé en toutes lettres par le README.
- Backend : deux features exclusives, `aws_lc_rs` et `rust_crypto`. Le README dit « at most one of which must be enabled » ; sans aucune, il faut fournir son propre `CryptoProvider`. Aucune feature par défaut hors `use_pem` (https://raw.githubusercontent.com/Keats/jsonwebtoken/master/Cargo.toml).
  - `rust_crypto` tire `ed25519-dalek` 3, `hmac`, `p256`, `p384`, `rsa` 0.10, `sha2` 0.11.
  - `aws_lc_rs` tire `aws-lc-rs` >= 1.15.0 (build natif C).
  - MSRV 1.88.0, édition 2024 : compatible Rust 1.100.1.
- `kid` : oui. `Header.kid: Option<String>` ; `decode_header(&token)` lit l'en-tête sans vérifier la signature, pour choisir la clé par `kid` (README). Le crate gère aussi les JWK et les empreintes (thumbprint SHA-256).
- Signal d'entretien : `Cargo.toml` porte `maintenance = passively-maintained`. Mais 4 versions en 6 mois (10.4.0 mai, 11.0.0 juillet, 11.1.0 septembre, 12.0.0 novembre 2026). Les majeures sont fréquentes : épingler la majeure.

## 2. Envoi SMTP : lettre

- 0.11.25, 2026-12-02, MIT. Rythme : 0.11.22 (mai), .23 (août), .24 (nov.), .25 (déc.). `maintenance = actively-developed`. MSRV 1.85.
- Async tokio : oui, feature `tokio1` (dépend de `tokio` >= 1.18.2). Compatible tokio 1.54.1.
- TLS : features `tokio1-rustls` (rustls 0.23, fournisseur `aws-lc-rs` ou `ring`, ce dernier marqué déprécié), `tokio1-native-tls`, `tokio1-boring-tls`. Défaut du crate : `native-tls`, `smtp-transport`, `pool`, `builder`.
- STARTTLS : le `Cargo.toml` déclare l'exemple `smtp_starttls`. Détail d'API (`starttls_relay`) non lu.
- À faire : désactiver les features par défaut et choisir `tokio1` + `tokio1-rustls` + `aws-lc-rs` (ou `ring`) pour éviter OpenSSL. Non testé.
- Alternatives : non cherchées en profondeur. Non confirmé. Le README de lettre ne présente aucun concurrent.

## 3. Octets magiques : infer ; image

- infer 0.22.0, 2026-07-15, MIT, `no_std`. Détecte par signature, sans décoder. Releases : 0.19.0 en 2025-02, puis 0.22.0 : activité réelle mais irrégulière. Source : https://lib.rs/crates/infer.
- image 0.25.10, 2026-03-10, MIT OR Apache-2.0. Décode et valide JPEG et PNG ; plus lourd (codecs). Le `Cargo.toml` de `main` annonce 0.25.9 avec `publish = false` et travaille sur 1.0.0 : une 1.0 est en préparation, non datée.
- Lecture : `infer` suffit pour filtrer le type réel ; `image` seul si on veut aussi rejeter un fichier corrompu ou redimensionner. Choix laissé à l'ADR.

## 4. Limite de débit

- tower_governor 0.8.0, 2025-08-14, MIT OR Apache-2.0. Dépend de `governor` 0.10.0, `tower` 0.5.1, `axum` 0.8 (feature `axum`, défaut, optionnelle), `tonic` 0.14.1, `http` 1. Compatible axum 0.8 : oui, par le `Cargo.toml`.
- Rythme : 17 versions, 0.7.0 en mars 2025, 0.8.0 en août 2025, rien depuis (4 mois). Mainteneur unique visible (Ben Wishovich). Risque d'entretien à noter.
- governor 0.10.4, 2025-12-16, MIT, GCRA, `no_std`. Utilisable seul si l'on écrit son propre `Layer` (clés par IP ou par compte).
- Par défaut : clé par IP de pair, en-têtes de proxy, globale ou clé personnalisée. Derrière un répartiteur, il faut choisir l'extracteur d'IP (en-têtes `Forwarded`) : point à fixer en arch-epic.

## 5. CSV et ZIP

- csv 1.4.0, 2025-10-17, Unlicense OR MIT. Serde, synchrone. Stable (1.3.1 en nov. 2024).
- zip 9.9.0, 2026-11-28, MIT, dépôt zip-rs/zip2. MSRV 1.89, édition 2024. Synchrone : le README et le `Cargo.toml` ne mentionnent aucune API async. À appeler dans `tokio::task::spawn_blocking`. Majeures rapides (8.6.0 en avril, 9.0.0-pre2 en mai, 9.2.0 en octobre, 9.9.0 en novembre 2026).
- Le README cite aussi le chiffrement AES et ZipCrypto, des méthodes `Deflate64`, `LZMA`, `PPMd`. Pour de l'export seul : features minimales (`deflate`).
- Écriture ZIP en flux sans `Seek` : non vérifié.

## 6. TypeScript 7 avec Lit 3, Vite 8

- Décorateurs sous TS 7 : l'émission de `experimentalDecorators` et `emitDecoratorMetadata` a été fusionnée dans typescript-go le 2025-12-12 (PR 2343, https://api.github.com/repos/microsoft/typescript-go/pulls/2343, via WebFetch donc résumé). Le billet TS 7.0 (https://devblogs.microsoft.com/typescript/announcing-typescript-7-0/) ne liste pas `experimentalDecorators` parmi les options retirées ; la liste des options devenues erreurs ne le contient pas. Des billets tiers (juillet 2026, Nest.js) disent que les décorateurs compilent sous tsgo ; non primaires.
- Décorateurs standard TC39 : TS les prend en charge depuis 5.0. Non vérifié pour TS 7 sur page primaire.
- Lit (https://lit.dev/docs/components/decorators/) : recommande `experimentalDecorators: true` et `useDefineForClassFields: false`. Les décorateurs Lit fonctionnent en mode standard avec le mot-clé `accessor`. `emitDecoratorMetadata` déconseillé.
- Défauts TS 7 qui touchent le projet : `strict` true, `types` = `[]` (lister les types explicitement), `rootDir` = `./`, `target` = version ES stable précédant `esnext`, `module` = `esnext`. `target` ES2022 ou plus active `useDefineForClassFields` par défaut : le mettre à `false` explicitement avec les décorateurs expérimentaux. Pas de `moduleResolution: node` (utiliser `bundler`).
- Vite 8 : la transpilation TS ne passe pas par `tsc`. Elle passe par Oxc, qui remplace esbuild (https://vite.dev/guide/migration : « Oxc is now used for JavaScript transformation instead of esbuild »). `tsc` ne sert qu'au contrôle de types (`tsc --noEmit`, ici `tsgo`).
- Piège central : le même guide dit que le transformateur Oxc ne sait pas abaisser les décorateurs natifs (standard) : « does not support lowering native decorators ». Avec les décorateurs standard, il faut Babel (`@rolldown/plugin-babel` + `@babel/plugin-proposal-decorators`) ou SWC. Oxc gère les décorateurs hérités (`decorator.legacy`, https://oxc.rs/docs/guide/usage/transformer/typescript.html). Donc le chemin sans plugin : `experimentalDecorators: true`. Option Vite précise pour l'activer depuis le tsconfig : non lue.
- Issue connue Lit + TS 7 : non trouvée. Une recherche ne remonte rien. Non confirmé.

## 7. URLPattern

- Baseline 2025, « Newly available », depuis septembre 2025 selon MDN (https://developer.mozilla.org/en-US/docs/Web/API/URLPattern, snippet de recherche ; texte de la page non rendu).
- Versions (mdn/browser-compat-data, https://raw.githubusercontent.com/mdn/browser-compat-data/main/api/URLPattern.json) : Chrome 95, Edge (miroir de Chrome), Firefox 142, Safari 26, Node 24.0.0, Deno 1.15, Bun 1.3.4. Firefox avant 149 : pas de lookahead ni lookbehind.
- Dates de sortie de ces versions : non lues. Non confirmé.
- Statut au 2026-12-08 : le statut « Widely available » (30 mois) n'est pas atteint.

## 8. Routeur Lit

- @lit-labs/router : `latest` reste 0.1.4 ; `modified` du registre = 2025-02-14T17:25:01Z. Aucune publication depuis. Reste en « labs ». Licence BSD-3-Clause (https://registry.npmjs.org/@lit-labs/router).
- @vaadin/router : 2.0.1, déprécié. README : « Vaadin Router is deprecated. This library is no longer actively maintained » ; il recommande `@lit-labs/router` et l'usage direct de `URLPattern` (https://raw.githubusercontent.com/vaadin/router/main/README.md). Apache-2.0. À écarter.
- Autres routeurs maintenus : non évalués. Non confirmé.
- Option « coder maison » : crédible vu `URLPattern` (Baseline) et l'avis du README Vaadin.

## 9. NATS JetStream 2.15

- Déduplication : en-tête `Nats-Msg-Id` ; fenêtre par défaut « Duplicate Window: 2m0s » (https://docs.nats.io/nats-concepts/jetstream/streams, section « The defaults »). Réglable par flux (`duplicate_window`).
- Taille maximale par défaut d'un message : `max_payload` = 1 MB (tableau 2.15, https://docs.nats.io/reference/config/). Peut monter à 64 MB ; au-delà de 8 MB déconseillé ; doit rester <= `max_pending` (64 MB par défaut). Taille de message d'un flux (`max_msg_size`) : illimitée par défaut (même page « The defaults »). La limite effective est donc `max_payload`.
- Version du serveur : la doc affiche « 2.15 (latest) ». Dernier tag vu : v2.15.4-RC.2 (https://api.github.com/repos/nats-io/nats-server/releases). Dernière version stable 2.15.x et sa date : non lues.

## Non confirmé

- Dates de publication de lit 3.3.3 et vite 8.4.2.
- EdDSA = Ed25519 en toutes lettres dans la doc de jsonwebtoken ; liste d'algorithmes lue dans le README seul.
- Alternatives à lettre.
- Appel STARTTLS exact de lettre ; test de la combinaison `tokio1-rustls` + `aws-lc-rs`.
- Support de `experimentalDecorators` par TS 7 sur une page primaire Microsoft : seule la PR 2343 (fusion 2025-12-12) l'atteste ; le billet 7.0 ne le contredit pas.
- Décorateurs standard sous TS 7.
- Issue ouverte Lit + TS 7 : aucune trouvée.
- Dates de sortie de Firefox 142 et Safari 26.
- Date de @vaadin/router 2.0.1 sur une page primaire (snippet npmjs : 2025-11-14).
- Dernière version stable de nats-server 2.15.x et sa date.
- Écriture ZIP en flux, usage async du crate `zip`.
- Données crates.io brutes (API 403) : dates de lib.rs, qui reflète les publications.
