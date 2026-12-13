# Veille : proxy inverse, crates Rust, tests, e-mail transactionnel

Date : 2026-12-08. Moteurs : SearXNG a répondu (google cse, brave par moments, duckduckgo en CAPTCHA). crates.io bloque `web_url_read` (403) : versions prises sur lib.rs et docs.rs. Les pages d'aide Brevo et Mailjet renvoient 403 ; leurs quotas viennent de pages de tarifs lues par WebFetch (résumé) ou de snippets de recherche.

## Réponse courte

- Proxy : Caddy 2.11.9 (Apache-2.0, HTTPS automatique par défaut, WebSocket sans réglage selon sa doc), nginx stable 1.30.8 (WebSocket documenté mais avec en-têtes à écrire ; ACME via module séparé), Traefik 3.8.1 (MIT, WebSocket « out of the box », ACME par résolveur).
- Crates : `uuid` 1.29.3 (feature `v7` présente), `tracing` 0.1.44, `tracing-subscriber` 0.3.23 (feature `json`), `serde` 1.0.229, `serde_json` 1.0.157.
- `#[sqlx::test]` existe en sqlx 0.9.1 et crée une base neuve par fonction de test.
- `testcontainers` 0.28.0 ; modules `postgres` et `nats` présents dans `testcontainers-modules` 0.15.0.
- E-mail : Brevo 300/jour, Mailjet 6 000/mois (200/jour), Resend 3 000/mois (100/jour), tous avec API HTTP et SMTP. SES n'a plus de palier gratuit pour les nouveaux comptes (source secondaire). Mailpit 1.34.1.

## 1. Proxy inverse du conteneur `web`

| Critère | Caddy | nginx | Traefik |
|---|---|---|---|
| Version stable | 2.11.9, 2026-11-05 | stable 1.30.8, 2026-11-23 ; mainline 1.31.10 (date non lue) | 3.8.1, 2026-12-07 |
| Licence | Apache-2.0 | BSD (clauses de redistribution, texte lu) | MIT |
| Image Docker officielle | oui, `library/caddy`, maj 2026-11-23 | oui, `library/nginx`, maj 2026-11-26 | oui, `library/traefik`, maj 2026-12-07 |
| WebSocket | « supporte les WebSocket », upgrade puis tunnel bidirectionnel ; aucune règle à ajouter | documenté (page « WebSocket proxying »), mode tunnel depuis 1.3.13 ; l'en-tête `Upgrade`, saut par saut, demande une config | « out of the box » (guide v3.4) |
| HTTPS automatique | oui, par défaut | module `ngx_http_acme_module` (ACMEv2), dépôt `nginx/nginx-acme`, paquet `nginx-module-acme` ; présence dans l'image Docker officielle : non confirmé | oui, par résolveur ACME à déclarer (guides Let's Encrypt) |
| Fichiers statiques | oui, natif | oui, natif | non : routeur seulement (non lu, à vérifier) |

Sources :
- Caddy : https://api.github.com/repos/caddyserver/caddy/releases/latest (v2.11.9, 2026-11-05T01:30:24Z) ; https://raw.githubusercontent.com/caddyserver/caddy/master/LICENSE (Apache) ; https://hub.docker.com/v2/repositories/library/caddy/ ; https://raw.githubusercontent.com/caddyserver/website/master/src/docs/markdown/automatic-https.md (« Caddy serves all sites over HTTPS by default ») ; WebSocket : extrait de https://caddyserver.com/docs/caddyfile/directives/reverse_proxy via le moteur (« The proxy also supports WebSocket connections »). Page non lue en entier.
- nginx : https://nginx.org/en/download.html (1.31.10 mainline, 1.30.8 stable) ; https://nginx.org/en/CHANGES-1.30 (1.30.8 le 23 nov. 2026, correctifs de sécurité dont CVE sur `ssl_early_data`) ; https://nginx.org/LICENSE ; https://nginx.org/en/docs/http/websocket.html ; https://nginx.org/en/docs/http/ngx_http_acme_module.html ; https://hub.docker.com/v2/repositories/library/nginx/.
- Traefik : https://api.github.com/repos/traefik/traefik/releases/latest (v3.8.1, 2026-12-07T07:47:04Z) ; https://raw.githubusercontent.com/traefik/traefik/master/LICENSE.md (MIT) ; https://doc.traefik.io/traefik/v3.4/user-guides/websocket/ ; https://hub.docker.com/v2/repositories/library/traefik/.

Notes :
- Le besoin « fichiers statiques + `/api/<service>/` + `/ws` » est couvert par Caddy et nginx dans un seul conteneur. Traefik ne sert pas de fichiers : il faudrait un second conteneur (non vérifié sur la doc).
- nginx : la configuration exacte du WebSocket et la sortie du module ACME dans la branche stable ne sont pas lues en détail.

## 2. Crates Rust

| Crate | Version | Date | Remarque |
|---|---|---|---|
| `uuid` | 1.29.3 | 2026-11-17 | feature `v7` listée (aussi `v4`, `v6`, `v8`) ; `std` par défaut ; `rng` via `getrandom` 0.4 |
| `tracing` | 0.1.44 | 2025-12-18 | aucune version plus récente listée ; MSRV 1.65 |
| `tracing-subscriber` | 0.3.23 | 2026-03-13 | feature `json` listée (avec `serde`, `serde_json`, `tracing-serde`) ; non activée par défaut |
| `serde` | 1.0.229 | 2026-07-18 | |
| `serde_json` | 1.0.157 | 2026-12-07 | publiée la veille |

Sources : https://lib.rs/crates/uuid ; https://docs.rs/crate/uuid/latest/features ; https://lib.rs/crates/tracing/versions ; https://lib.rs/crates/tracing-subscriber/versions ; https://docs.rs/crate/tracing-subscriber/latest/features ; https://lib.rs/crates/serde ; https://lib.rs/crates/serde_json.

Non confirmé : la version `uuid` à partir de laquelle `v7` est stable sans drapeau instable (la page lue ne le dit pas) ; l'usage exact de `Uuid::now_v7()` (recherche de section sans résultat).

## 3. `#[sqlx::test]` en sqlx 0.9

- sqlx 0.9.1 (2026-11-18) ; 0.9.0 le 2026-05-21 (https://lib.rs/crates/sqlx). Le dépôt est passé sous l'organisation `transact-rs`.
- La macro existe encore. Citation de https://docs.rs/sqlx/0.9.1/sqlx/attr.test.html : « For every annotated function, a new test database is created so tests can run against a live database but are isolated from each other. »
- Conditions : feature `macros` ; création de base automatique avec la feature `migrate` ; runtime `runtime-tokio` préféré si plusieurs sont actifs ; les arguments de `#[tokio::test]` ne sont pas reconnus.
- La page prévoit aussi migrations automatiques et fixtures. Détails des signatures acceptées : non lus.

## 4. `testcontainers`

- `testcontainers` 0.28.0, 2026-08-06 (précédente 0.27.3, 2026-04-15) : https://lib.rs/crates/testcontainers.
- `testcontainers-modules` 0.15.0, 2026-02-21 : https://lib.rs/crates/testcontainers-modules. Features `postgres` et `nats` listées : https://docs.rs/crate/testcontainers-modules/0.15.0/features. Aussi `rabbitmq`, `redis`, `kafka`, `docker-compose`.
- Écart : le dernier `testcontainers-modules` date de février 2026, avant `testcontainers` 0.28.0 d'août. Compatibilité entre les deux : non confirmée.
- Comparaison avec un `compose.test.yaml` : pas de source lue ; `testcontainers` demande un démon Docker accessible depuis les tests, un `compose` hors Rust non.

## 5. E-mail transactionnel (quelques centaines par mois)

| Service | Quota gratuit | Carte exigée | API HTTP / SMTP | Source |
|---|---|---|---|---|
| Brevo | 300 e-mails/jour, sans limite de durée ; pied « Sent with Brevo » non retirable (source secondaire) | non (« No credit card required », page Brevo) | API, relais SMTP, webhooks | https://www.brevo.com/features/email-api/ ; https://www.brevo.com/free-smtp-server/ (snippets) ; https://help.brevo.com/hc/en-us/articles/208580669 (snippet, 403) |
| Mailjet | 6 000/mois, 200/jour, 1 000 contacts | non (« no credit card required for the free plan at sign up ») | API, SMTP relay, webhooks | https://www.mailjet.com/pricing/ (WebFetch) ; https://documentation.mailjet.com/hc/en-us/articles/19154256993051 (snippet) |
| Resend | 3 000/mois, 100/jour, 3 domaines, rétention 30 jours | non lu sur la page officielle ; sources tierces disent « non » | API REST, relais SMTP, SDK | https://resend.com/pricing |
| Amazon SES | plus de palier gratuit pour les nouveaux comptes depuis le 2026-07-21 (snippet AWS et sources tierces ; corps du billet non lu) | non lu | API et SMTP (non relu) | https://aws.amazon.com/blogs/messaging-and-targeting/introducing-amazon-simple-email-service-ses-pricing-plans/ (titre et snippet) |
| SMTP2GO (autre) | 1 000/mois, sans limite de durée, sans carte (page du fournisseur lui-même) | non | API et SMTP | https://www.smtp2go.com/blog/best-transactional-email-services/ |

Remarques :
- Tous exigent de vérifier un domaine d'envoi (SPF/DKIM) pour une bonne délivrabilité : preuve directe lue seulement pour Resend (snippet). Non confirmé pour les autres.
- Plafonds par jour : un pic d'inscriptions au-delà de 100 (Resend) ou 200 (Mailjet) par jour serait bloqué.
- Dev local, Mailpit : v1.34.1, 2026-11-30 (https://api.github.com/repos/axllent/mailpit/releases/latest). Licence MIT (https://raw.githubusercontent.com/axllent/mailpit/develop/LICENSE). Serveur SMTP de capture, interface web, API REST ; image Docker `axllent/mailpit` (https://mailpit.axllent.org/docs/). Ports : non confirmé.

## Tableau récapitulatif

| Élément | Version | Date | Source |
|---|---|---|---|
| Caddy | 2.11.9 | 2026-11-05 | https://api.github.com/repos/caddyserver/caddy/releases/latest |
| nginx stable | 1.30.8 | 2026-11-23 | https://nginx.org/en/CHANGES-1.30 |
| nginx mainline | 1.31.10 | non lue | https://nginx.org/en/download.html |
| Traefik | 3.8.1 | 2026-12-07 | https://api.github.com/repos/traefik/traefik/releases/latest |
| `uuid` | 1.29.3 | 2026-11-17 | https://lib.rs/crates/uuid |
| `tracing` | 0.1.44 | 2025-12-18 | https://lib.rs/crates/tracing/versions |
| `tracing-subscriber` | 0.3.23 | 2026-03-13 | https://lib.rs/crates/tracing-subscriber/versions |
| `serde` | 1.0.229 | 2026-07-18 | https://lib.rs/crates/serde |
| `serde_json` | 1.0.157 | 2026-12-07 | https://lib.rs/crates/serde_json |
| `sqlx` | 0.9.1 | 2026-11-18 | https://lib.rs/crates/sqlx |
| `testcontainers` | 0.28.0 | 2026-08-06 | https://lib.rs/crates/testcontainers |
| `testcontainers-modules` | 0.15.0 | 2026-02-21 | https://lib.rs/crates/testcontainers-modules |
| Mailpit | 1.34.1 | 2026-11-30 | https://api.github.com/repos/axllent/mailpit/releases/latest |

## Écarts qui pèsent

1. Aucune version donnée par l'invite à comparer ; `sqlx` 0.9.1 est la version courante (0.9.0 sortie le 2026-05-21).
2. `testcontainers-modules` (février 2026) est plus ancien que `testcontainers` 0.28.0 (août 2026) : compatibilité non confirmée.
3. Amazon SES n'offre plus de palier gratuit aux nouveaux comptes : preuve par snippet de billet AWS et sources tierces, corps non lu.
4. Les quotas Brevo et Mailjet viennent de pages marketing ou de snippets (pages d'aide en 403) ; relire avant décision.
5. WebSocket Caddy : seule la doc via extrait moteur ; nginx demande une config explicite ; Traefik ne sert pas de fichiers statiques (non vérifié).
6. nginx : module ACME hors paquet de base ; présence dans l'image Docker officielle non confirmée.
