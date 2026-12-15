# Veille E06 « Messages enrichis »

Date de lecture de toutes les sources : 2026-12-15.

Moteurs : searxng injoignable pendant la session (« Network Error: This operation was aborted »). crates.io, npmjs, raw.githubusercontent.com ont expiré. La preuve vient de `api.github.com` (web_url_read) et de docs.rs, doc.rust-lang.org, bundlephobia (WebFetch, donc résumés, pas texte). Les retours d'expérience manquent.

Licences : lues via l'API de licence GitHub, qui ne rend qu'un identifiant. Un double licenciage MIT OR Apache-2.0 n'y apparaît pas.

## 1. reqwest

- Version : 0.13.5, publiée le 2026-09-08. Source : https://api.github.com/repos/seanmonstar/reqwest/releases?per_page=5 (première entrée, la plus récente). Pas de 0.13.x plus récente vue.
- Licence : GitHub détecte Apache-2.0 (https://api.github.com/repos/seanmonstar/reqwest/license). « MIT OR Apache-2.0 » : non confirmé.
- Maintenance : une release en septembre 2026, mainteneur seanmonstar. Rythme exact : non confirmé.
- Source API : https://docs.rs/reqwest/0.13.5/reqwest/struct.ClientBuilder.html

| Point | API | Preuve |
|---|---|---|
| (a) épingler l'IP | `resolve(&str, SocketAddr)`, `resolve_to_addrs(&str, &[SocketAddr])`, `dns_resolver(R: IntoResolve)` | Les `resolve*` valent par nom de domaine, fixés à la construction. La page ne dit rien de leur effet sur les redirections. |
| (b) pas de redirection | `redirect(redirect::Policy::none())` | Défaut : « up to a maximum of 10 ». |
| (c) délais | `connect_timeout(Duration)`, `timeout(Duration)` (total, jusqu'à la fin du corps), `read_timeout(Duration)` (par lecture) | `connect_timeout` exige un runtime tokio avec timer. Défaut : aucun délai. |
| (d) corps en flux | `Response::chunk()` (`Result<Option<Bytes>>`, sans feature), `bytes_stream()` (feature `stream`) | https://docs.rs/reqwest/0.13.5/reqwest/struct.Response.html. `content_length()` peut être inconnu : compter les octets soi-même. |
| (e) TLS rustls | feature `rustls` (active `__rustls-aws-lc-rs` et `rustls-platform-verifier`), `rustls-no-provider`, `ClientBuilder::tls_backend_rustls()` | https://docs.rs/crate/reqwest/0.13.5/features. `default` = `charset`, `default-tls`, `http2`, `system-proxy` ; `default-tls` active rustls. `use_rustls_tls` est déprécié. |

Schéma anti-SSRF qui découle de ces pages (conception, pas une page) :
- Un `dns_resolver` personnalisé résout puis filtre. Reqwest se connecte aux adresses qu'il rend : pas de seconde résolution, pas de fenêtre TOCTOU. `resolve_to_addrs` seul ne couvre pas les redirections vers un autre nom.
- Un `dns_resolver` n'est pas appelé pour une URL à IP littérale (`http://127.0.0.1/`) : comportement non confirmé par la page. Valider l'hôte littéral soi-même avant l'envoi.
- Redirections : `Policy::none()`, puis boucle manuelle (5 sauts max) qui revalide schéma, hôte littéral et port à chaque saut. Le résolveur filtre les noms de chaque saut.
- `redirect::Policy::custom` existe aussi ; non lu.
- `remote_addr()` sur la réponse permet un contrôle a posteriori (journal ou rejet).

Verdict : reqwest 0.13.5 convient. Features : `rustls`, `stream` (sinon `chunk()` suffit), sans `default-tls` superflu. `dns_resolver` personnalisé + `Policy::none()` + boucle manuelle + `connect_timeout` 3 s + `timeout` total 5 s + coupure à N octets par `chunk()`.

## 2. Classement d'une IP non publique

Source : https://doc.rust-lang.org/std/net/enum.IpAddr.html, .../struct.Ipv4Addr.html, .../struct.Ipv6Addr.html.

- `IpAddr::is_global`, `Ipv4Addr::is_global` : nightly seulement (feature `ip`, issue #27709). Inutilisable en stable.
- Stables : `is_private` (1.7), `is_loopback`, `is_link_local` (1.7), `is_unspecified`, `is_broadcast`, `is_documentation`, `is_multicast`, `Ipv6Addr::is_unique_local` et `is_unicast_link_local` (1.84), `to_ipv4_mapped` (1.63), `to_canonical` (1.75).
- Nightly seulement : `Ipv4Addr::is_shared` (100.64/10), `is_benchmarking`, `is_reserved`, `Ipv6Addr::is_unicast`.
- Crates : `ipnet` 2.12.3 (https://docs.rs/ipnet/latest/ipnet/, licence et date non lues). `ip_network` 0.4.1 (https://docs.rs/crate/ip_network/latest/ip_network/ ; la page ne confirme pas de `is_global`). `iprange` : non lu.

Plages à refuser (liste de conception, à coder en dur) :
- IPv4 : 0.0.0.0/8, 10/8, 100.64/10, 127/8, 169.254/16, 172.16/12, 192.0.0.0/24, 192.0.2/24, 192.88.99/24, 192.168/16, 198.18/15, 198.51.100/24, 203.0.113/24, 224/4 (multicast), 240/4 (réservé), 255.255.255.255.
- IPv6 : ::/128, ::1/128, fc00::/7, fe80::/10, ff00::/8, 2001:db8::/32, 64:ff9b::/96 (NAT64), 2002::/16 (6to4), ::ffff:0:0/96 (mappé IPv4).
- IPv4 mappé ou compatible : appeler `to_canonical()` d'abord, puis appliquer les règles IPv4. Sinon `::ffff:127.0.0.1` passe.
- Les plages non couvertes par une méthode std stable (100.64/10, 198.18/15, 240/4, 64:ff9b::/96, 2002::/16) se testent par masque à la main : une quinzaine de lignes.

Verdict : `std` seul, sans crate ; `ipnet` seulement si on veut une table de réseaux déclarative. Écart : `is_global` n'est pas stable, donc la liste explicite est obligatoire.

## 3. Extraction OpenGraph

| Crate | Version | Date | Poids / remarque | Source |
|---|---|---|---|---|
| `scraper` | 0.29.0 | 2026-10-21 | Licence ISC. Dépend de cssparser 0.38, ego-tree 0.11, html5ever 0.40, selectors 0.41, precomputed-hash. Sélecteurs CSS (`meta[property^="og:"]`). `Html` n'est pas `Send` par défaut (feature `atomic`). | https://api.github.com/repos/rust-scraper/scraper/releases/latest ; https://docs.rs/crate/scraper/0.29.0 |
| `html5ever` | 0.40.1 | 2026-09-14 | Dépend de log, markup5ever 0.40, memchr. Pas de sélecteurs, API à jetons/arbre à écrire. | https://docs.rs/crate/html5ever/latest |
| `lol_html` | 3.0.3 | non lue | Licence BSD-3-Clause. Réécriture en flux, « minimal buffering ». Dépendances non lues. | https://docs.rs/lol_html/latest/lol_html/ ; https://api.github.com/repos/cloudflare/lol-html/license |
| `tl` | 0.7.8 | non lue | « Fast HTML parser », ignore silencieusement les balises invalides. Licence non lue. | https://docs.rs/tl/latest/tl/ |

Fragment tronqué : aucune page lue ne le documente pour ces crates. Non confirmé. Le parseur HTML5 de html5ever est conçu pour tolérer l'entrée incomplète (connaissance de conception, pas de page). À vérifier par un test avec une page coupée à N octets dans `<head>`.

Verdict : `scraper` 0.29.0. Il ne lit que le `<head>` d'un fragment de quelques dizaines de Kio. `Html` n'est pas `Send` : parser dans `spawn_blocking`, ne rendre que des `String`. `lol_html` ne vaut le détour que pour une lecture en flux avec arrêt à `</head>`.

## 4. Un seul emoji

- `emojis` 0.9.1, tag du 2026-10-17 (https://api.github.com/repos/rossmacarthur/emojis/commits/7dcf97cdb6241a4f37569ab76a4f). Unicode 18.0 : « Uses Unicode v18.0 emoji specification » (https://docs.rs/emojis/latest/emojis/). Licence : « (MIT OR Apache-2.0) AND Unicode-3.0 » (https://github.com/rossmacarthur/emojis). Maintenance : mainteneur rossmacarthur, dernière version le 2026-10-17.
- `emojis::get(&str)` : « Lookup an emoji by Unicode value », en temps constant, rend un `Option` (les exemples font `.unwrap()` ; type non cité par la page). `emojis::get(s).is_some()` valide donc « exactement un emoji », séquences ZWJ et teintes comprises (exemple 🙌🏼 sur la page).
- À tester : la forme non qualifiée (sans U+FE0F, ex. « ❤ ») et la forme qualifiée. Non confirmé.
- `unic-emoji-char` 0.9.0, publiée le 2019-03-03 (https://docs.rs/crate/unic-emoji-char/latest) : propriétés par caractère, abandonnée, ne valide pas les séquences. À écarter.
- `unicode-segmentation` 1.14.0, 2026-12-08 (https://docs.rs/crate/unicode-segmentation/latest) : `graphemes(true).count() == 1` ne prouve pas que le cluster est un emoji (« a » ou « é » passent).

Verdict : `emojis` 0.9.1, `emojis::get(s).is_some()`. Ajouter une borne de longueur d'octets avant l'appel.

## 5. Parseur Markdown côté client

| Paquet | Version | Date | Taille min / gzip | Licence | Sortie |
|---|---|---|---|---|---|
| `marked` | 18.4.2 | 2026-12-15 | 59,5 kB / 17,9 kB | NOASSERTION côté GitHub (MIT en pratique : non confirmé) | `marked.lexer()` rend un arbre de jetons, sans HTML. |
| `markdown-it` | 15.1.0 | 2026-12-15 (commit « 15.1.0 released ») | 97,9 kB / 40,4 kB | MIT | Jetons à plat via `parse()` (non confirmé par la page lue). |
| `mdast-util-from-markdown` | 2.1.0 | 2026-10-03 | 55,8 kB / 15,4 kB | MIT | Arbre mdast. Il faut aussi `micromark` (4.0.3, 2026-09-26) ; la taille de ce paquet n'est pas lue. |
| maison | — | — | — | — | À écrire. |

Sources : https://api.github.com/repos/markedjs/marked/releases/latest, https://api.github.com/repos/markdown-it/markdown-it/commits/bafa1c281bc6c58700c7df5d06a0c7fdb0bb05e0, https://api.github.com/repos/syntax-tree/mdast-util-from-markdown/releases/latest, https://api.github.com/repos/micromark/micromark/releases/latest, https://bundlephobia.com/package/marked, .../markdown-it, .../mdast-util-from-markdown. Tailles : résumés bundlephobia, bibliothèque entière, pas l'arbre après tree-shaking.

Extension de syntaxe avec `marked` (https://marked.js.org/using_pro) :
- Une extension `level: 'inline'` avec `start()` et `tokenizer()` passe avant les tokenizers intégrés. Un tokenizer sur `/^\|\|([^|\n]+)\|\|/` (spoiler) et un autre sur `/^__([^_\n]+)__/` (souligné) tiennent chacun en dix lignes. Le souligné doit passer avant le gras `__x__` intégré, ce que l'ordre des extensions permet (non testé).
- Le tokenizer rend un jeton avec `tokens: this.lexer.inlineTokens(...)`, donc l'imbrication fonctionne. Le `renderer` n'est pas utilisé : on n'appelle que le lexer.
- Jetons à rejeter dans le rendu Lit (liste blanche de types) : `html`, `image`, `link` (rendre le texte brut ou `raw`, jamais de lien masqué), `def`. Le lien automatique vient du jeton `link` issu de l'autolien GFM ; à distinguer d'un lien masqué par comparaison `text === href`, à vérifier.
- Gras, italique, barré (`del`, GFM), code en ligne (`codespan`), bloc (`code`), citation (`blockquote`), liste (`list`) : jetons natifs. Non vérifié ligne par ligne.
- Coût de `markdown-it` : règle inline via `md.inline.ruler.before` (non confirmé par la page lue), plus lourd (40,4 kB gzip) ; `mdast` : extensions micromark à écrire, nettement plus lourd.
- Risque : `marked` ne désinfecte rien. La sécurité tient au rendu Lit par liste blanche, jamais à `unsafeHTML`.

Verdict : `marked` 18.4.2, lexer seul, deux extensions inline (`||`, `__`) et un rendu Lit à liste blanche. Le plus léger et le plus direct. Un parseur maison reste plausible vu la syntaxe réduite, au prix des cas limites d'imbrication.

## Écarts et inconnues

- searxng, crates.io, npmjs et raw.githubusercontent.com injoignables : dates de `lol_html`, `tl`, `ipnet`, `ip_network`, `micromark` (taille) non lues.
- Effet des overrides `resolve` et de `dns_resolver` sur les IP littérales et les redirections : non confirmé par les pages. À tester avant l'ADR.
- Troncature des fragments HTML : non confirmée pour tous les candidats.
- Licence exacte de `marked` : non confirmée (GitHub : NOASSERTION).
