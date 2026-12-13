# Veille : pile backend Rust (Messagerie)

Date : 2026-12-08. Moteurs : une seule requête `searxng_web_search` tentée (arguments refusés, 0 résultat) ; la preuve vient de pages primaires lues par `web_url_read`. `crates.io` bloque `web_url_read` (403) : versions prises sur l'API crates.io via WebFetch (résumé, pas texte brut). lib.rs a expiré ou répondu « Please wait » pour plusieurs crates. Retours d'expérience : aucun lu.

## Réponse courte

- Rust stable : 1.100.1 (27 nov. 2026). Édition 2024 depuis 1.85.0 ; aucune page lue n'annonce une édition plus récente.
- tokio 1.54.1 (21 oct. 2026). axum 0.8.9 (14 avr. 2026) ; actix-web 4.21.0 (4 déc. 2026).
- sqlx 0.9.1, diesel 2.4.1 + diesel-async 0.10.1, sea-orm 2.0.4.
- PostgreSQL 19 sorti le 19 nov. 2026 ; 18 supporté jusqu'au 14 nov. 2030. Français : stemmer Snowball `french` natif.
- tonic 0.14.9, reqwest 0.13.5, argon2 0.6.0 (stable depuis le 27 août 2026), jsonwebtoken 12.0.0, pasetors 0.8.1.

## 1. Rust

- Stable courante : 1.100.1, publiée le 2026-11-27, correctif d'une régression de `Iterator` (https://api.github.com/repos/rust-lang/rust/releases/latest).
- 1.100.0 : 2026-11-12 (https://api.github.com/repos/rust-lang/rust/releases/tags/1.100.0).
- Édition 2024 : version de sortie 1.85.0 (https://doc.rust-lang.org/edition-guide/rust-2024/index.html). Que 2024 soit la plus récente : non confirmé par une page listant toutes les éditions.
- Maintenance : releases toutes les ~6 semaines (1.100.0 puis 1.100.1).

## 2. tokio

- 1.54.1, 2026-10-21 ; correctif d'un retrait malheureux dans le module `time` (https://api.github.com/repos/tokio-rs/tokio/releases/latest).
- 1.54.0 (2026-10-19) est retirée (yanked) ; 1.53.3 le 2026-10-13 (API crates.io, https://crates.io/api/v1/crates/tokio).
- Maintenance : 195 versions stables, propriétaires Carl Lerche, Alice Ryhl (https://lib.rs/crates/tokio).

## 3. Framework web : axum contre actix-web

| Critère | axum | actix-web |
|---|---|---|
| Version, date | 0.8.9, 2026-04-14 (https://crates.io/api/v1/crates/axum) | 4.21.0, 2026-12-04 (https://crates.io/api/v1/crates/actix-web) |
| Maintenance | Pas de release depuis 8 mois ; la branche `main` prépare 0.9 avec ruptures (https://raw.githubusercontent.com/tokio-rs/axum/main/axum/README.md). Équipe tokio-rs | Rythme élevé : 4.18.1 (23 oct.), 4.19.0 (9 nov.), 4.20.0 (17 nov.), 4.21.0 (4 déc.) |
| WebSocket | `oui`, module `axum::extract::ws` dans la crate (https://docs.rs/axum/latest/axum/extract/ws/index.html) | `partiel` : crate séparée `actix-ws` 0.4.1, « WebSockets for Actix Web, without actors » (https://docs.rs/actix-ws/latest/actix_ws/) ; date non confirmée |
| Middleware tower | `oui` : pas de système propre, utilise `tower::Service` (README axum, lien ci-dessus) | non confirmé (README actix-web non lisible) |
| Runtime | tokio (exemple `#[tokio::main]`, README) | non confirmé |

Remarque : tonic partage la pile hyper/tower avec axum (README axum : « partager des middlewares avec hyper ou tonic »).

## 4. Accès à PostgreSQL

| Critère | sqlx | diesel + diesel-async | sea-orm |
|---|---|---|---|
| Version, date | 0.9.1, 2026-11-18 (https://crates.io/api/v1/crates/sqlx) | diesel 2.4.1 (2026-12-04) ; diesel-async 0.10.1 (2026-12-04) (https://crates.io/api/v1/crates/diesel, https://lib.rs/crates/diesel-async) | 2.0.4, 2026-09-27 (https://crates.io/api/v1/crates/sea-orm) |
| Requêtes vérifiées à la compilation | `oui`, « compile-time checked queries without a DSL » (https://raw.githubusercontent.com/launchbadge/sqlx/main/README.md) | `partiel` : DSL typé contre un schéma `table!` ; ce n'est pas la vérification d'une requête SQL par la base (README diesel-async, https://raw.githubusercontent.com/diesel-rs/diesel_async/main/README.md) | non confirmé |
| Migrations intégrées | `oui`, module `sqlx::migrate` (feature `migrate`) (https://docs.rs/sqlx/latest/sqlx/migrate/index.html) | CLI diesel (`diesel_cli`) : non lu en détail ; non confirmé | `oui`, section « Migration » de la doc (https://www.sea-ql.org/SeaORM/docs/migration/setting-up-migration/) |
| Async | `oui`, tokio, async-std, actix (README sqlx) | `oui` via diesel-async, pools deadpool, bb8, mobc (README diesel-async) | non confirmé sur la page lue |
| LISTEN/NOTIFY | `oui`, « Asynchronous notifications using LISTEN and NOTIFY for PostgreSQL » (README sqlx) | non confirmé | non confirmé |

Maintenance : sqlx, dernier commit 2026-12-04 (https://api.github.com/repos/launchbadge/sqlx/commits?per_page=1) ; le dépôt est passé de `launchbadge` à `transact-rs` (URL de la référence de tag, https://api.github.com/repos/launchbadge/sqlx/git/ref/tags/v0.9.1). diesel : v2.4.1 (4 déc.), v2.4.0 (13 nov.), v2.3.14 (7 oct.) (https://api.github.com/repos/diesel-rs/diesel/releases?per_page=3). diesel-async est fusionné dans le dépôt diesel (README diesel-async) ; diesel exige Rust 1.86 (https://diesel.rs/guides/getting-started.html). sea-orm : 2.0.4 (27 sept.), 2.0.3 (13 sept.), 2.0.2 (12 août).

## 5. PostgreSQL

- Version majeure courante : 19, sortie le 19 nov. 2026, fin de support 19 nov. 2031 (https://www.postgresql.org/support/versioning/).
- 18 : mineure 18.7, supportée, fin 14 nov. 2030. 15 : 15.20, fin 11 nov. 2027. 14 : fin 12 nov. 2026, non supportée.
- Politique : 5 ans de support par version majeure (même page).
- Recherche plein texte en français : oui, natif. Le dictionnaire Snowball accepte `language = french` (https://www.postgresql.org/docs/current/textsearch-dictionaries.html). Le nom exact de la configuration prédéfinie `french` dans `pg_ts_config` : non confirmé sur une page lue.
- Piège de migration vers 19 : `dutch` y devient `dutch_porter` (même page), sans effet pour le français.

## 6. Appels synchrones inter-services

- `tonic` 0.14.9, 2026-10-29 ; 0.14.8 et 0.14.7 les 27 oct. (https://crates.io/api/v1/crates/tonic). Fondé sur hyper et tokio, codegen par `prost`, TLS rustls (https://raw.githubusercontent.com/hyperium/tonic/master/README.md).
- `reqwest` 0.13.5, 2026-09-08 ; 0.13.4 le 25 mai (https://crates.io/api/v1/crates/reqwest). Support async/tokio : non lu.

## 7. Hachage de mot de passe

- `argon2` (RustCrypto) 0.6.0, 2026-08-27, après 8 versions rc entre déc. 2025 et mars 2026 (https://crates.io/api/v1/crates/argon2).
- OWASP : utiliser Argon2id. Minimums équivalents : m=47104 Kio (46 Mio) t=1 p=1 ; m=19456 (19 Mio) t=2 p=1 ; m=12288 (12 Mio) t=3 p=1 ; m=9216 (9 Mio) t=4 p=1 ; m=7168 (7 Mio) t=5 p=1. Faire un benchmark sur la machine cible (https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html).

## 8. Jetons

- `jsonwebtoken` 12.0.0, 2026-11-13 ; 11.1.0 le 16 sept., 11.0.0 le 24 juil. (https://crates.io/api/v1/crates/jsonwebtoken). Deux ruptures majeures en 5 mois.
- `pasetors` 0.8.1, 2026-08-30 ; 0.8.0 le 23 juil. ; 0.7.8 le 23 fév. (https://crates.io/api/v1/crates/pasetors). Toujours en 0.x.

## Récapitulatif

| Élément | Version | Date | Source |
|---|---|---|---|
| Rust | 1.100.1 (édition 2024 depuis 1.85.0) | 2026-11-27 | https://api.github.com/repos/rust-lang/rust/releases/latest |
| tokio | 1.54.1 | 2026-10-21 | https://crates.io/api/v1/crates/tokio |
| axum | 0.8.9 | 2026-04-14 | https://crates.io/api/v1/crates/axum |
| actix-web | 4.21.0 | 2026-12-04 | https://crates.io/api/v1/crates/actix-web |
| sqlx | 0.9.1 | 2026-11-18 | https://crates.io/api/v1/crates/sqlx |
| diesel | 2.4.1 | 2026-12-04 | https://crates.io/api/v1/crates/diesel |
| diesel-async | 0.10.1 | 2026-12-04 | https://crates.io/api/v1/crates/diesel-async |
| sea-orm | 2.0.4 | 2026-09-27 | https://crates.io/api/v1/crates/sea-orm |
| PostgreSQL | 19 (18.7 en 18) | 2026-11-19 | https://www.postgresql.org/support/versioning/ |
| tonic | 0.14.9 | 2026-10-29 | https://crates.io/api/v1/crates/tonic |
| reqwest | 0.13.5 | 2026-09-08 | https://crates.io/api/v1/crates/reqwest |
| argon2 | 0.6.0 | 2026-08-27 | https://crates.io/api/v1/crates/argon2 |
| jsonwebtoken | 12.0.0 | 2026-11-13 | https://crates.io/api/v1/crates/jsonwebtoken |
| pasetors | 0.8.1 | 2026-08-30 | https://crates.io/api/v1/crates/pasetors |

## Écarts qui pèsent

- axum : 8 mois sans release, 0.9 à rupture annoncée sur `main`. Une dépendance à 0.8 impose une migration ensuite.
- actix-web : WebSocket dans une crate séparée (`actix-ws`), date de release non confirmée.
- diesel : LISTEN/NOTIFY non confirmé ; seul sqlx l'affiche dans sa doc.
- sea-orm : vérification à la compilation, LISTEN/NOTIFY et async non confirmés sur les pages lues.
- sqlx : le dépôt a changé de propriétaire GitHub (`transact-rs`) ; impact sur la maintenance non évalué.
- argon2 0.6.0 stable depuis 3 mois seulement ; jsonwebtoken 12 vient de sortir ; pasetors reste en 0.x.
- PostgreSQL 19 a 19 jours ; la 18 est la majeure plus rodée (mineure 18.7). Compatibilité sqlx/diesel avec la 19 : non confirmée.
- Licences des crates : non lues dans cette veille.
- Rust 2024 « la plus récente » : non confirmé par page.
