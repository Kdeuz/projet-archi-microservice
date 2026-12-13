# Veille : pile frontend Lit et bus d'événements

Date : 2026-12-08. Moteurs : SearXNG a répondu (duckduckgo, google cse, brave). crates.io bloque `web_url_read` (403) et lib.rs expire parfois ; versions de crates prises sur docs.rs et sur l'API deps.dev (qui relaie les dates de publication des registres). Dates npm prises sur deps.dev (`publishedAt`), versions sur `registry.npmjs.org`. Dates de serveurs prises sur l'API GitHub Releases (`/releases/latest`), lue par WebFetch (résumé, pas texte brut).

## Réponse courte (faits sourcés uniquement)

- Lit 3.3.3, Vite 8.4.2, TypeScript 7.0.2 sont les « latest » npm. TypeScript est passé en 7.x, avec des binaires natifs par plateforme en dépendances optionnelles.
- Routeur Lit officiel `@lit-labs/router` 0.1.4 : toujours « labs », pas de publication depuis 2025-02-14. Signaux `@lit-labs/signals` 0.3.0 : labs aussi. `@lit/context` 1.1.6 : paquet stable (1.x).
- Garanties : NATS core = au plus une fois ; NATS JetStream = au moins une fois ; RabbitMQ = au moins une fois avec acquittements manuels ; Redis pub/sub = au plus une fois ; Redis Streams = persistés, au plus une ou au moins une fois ; PostgreSQL LISTEN/NOTIFY = livré à la validation, charge utile < 8000 octets, file de 8 Go (voir la section 2.4 pour ce que la page ne dit pas).
- Redis 8 est tri-licencié (RSALv2, SSPLv1, AGPLv3). Valkey reste BSD-3-Clause.
- Aucune source lue ne donne une empreinte mémoire minimale officielle ; seul un commentaire d'issue GitHub (snippet) cite 11 Mo RSS pour NATS core.

## 1. Frontend

| Élément | Version | Date | Licence | Source |
|---|---|---|---|---|
| `lit` | 3.3.3 | 2026-05-14 | BSD-3-Clause | https://registry.npmjs.org/lit/latest ; date https://api.deps.dev/v3/systems/npm/packages/lit/versions/3.3.3 |
| `vite` | 8.4.2 | 2026-12-08 | MIT | https://registry.npmjs.org/vite/latest ; date https://api.deps.dev/v3/systems/npm/packages/vite/versions/8.4.2 |
| `typescript` | 7.0.2 | 2026-07-08 | Apache-2.0 | https://registry.npmjs.org/typescript/latest ; date https://api.deps.dev/v3/systems/npm/packages/typescript/versions/7.0.2 |
| `@lit-labs/router` | 0.1.4 | 2025-02-14 | BSD-3-Clause | https://registry.npmjs.org/@lit-labs/router (dist-tag latest 0.1.4) ; date https://api.deps.dev/v3/systems/npm/packages/%40lit-labs%2Frouter/versions/0.1.4 |
| `@lit/context` | 1.1.6 | 2025-07-11 | BSD-3-Clause | https://registry.npmjs.org/@lit/context/latest ; date https://api.deps.dev/v3/systems/npm/packages/%40lit%2Fcontext/versions/1.1.6 |
| `@lit-labs/signals` | 0.3.0 | 2026-05-14 | BSD-3-Clause | https://registry.npmjs.org/@lit-labs/signals/latest ; date https://api.deps.dev/v3/systems/npm/packages/%40lit-labs%2Fsignals/versions/0.3.0 |

Notes :
- Lit : mainteneurs npm nombreux (Google LLC, dépôt https://github.com/lit/lit). Publication par GitHub Actions avec provenance SLSA vérifiée (page npm de `lit`).
- Vite 8.4.2 s'appuie sur `rolldown ~1.4.0` ; exige Node `^20.19.0 || >=22.12.0` (https://registry.npmjs.org/vite/latest). Publié le jour de la veille : version très fraîche.
- TypeScript 7.0.2 : paquet `type: module`, `engines.node >=16.20.0`, binaires `@typescript/typescript-<plateforme>` (https://registry.npmjs.org/typescript/latest). Compatibilité des outils tiers (décorateurs Lit, plugins Vite) avec TS 7 : non confirmé.
- Routeur : le paquet est dans l'espace « labs » (nom `@lit-labs/`), dernière version 0.1.x, donc pré-1.0. Le statut « labs = expérimental » vient du nom du paquet ; la page de doc Lit qui le dit n'a pas été lue. Autre routeur pour Lit : aucun comparé (non confirmé).
- État : `@lit/context` 1.1.6 implémente le « Context protocol » (description npm : « Helpers and controllers for using Context protocol »). `@lit-labs/signals` décrit « JavaScript Signals proposal integration for Lit », dépend de `signal-polyfill ^0.2.2` : il suit une proposition TC39 non standardisée (https://registry.npmjs.org/@lit-labs/signals/latest). Que la doc Lit recommande l'un ou l'autre pour la gestion d'état : non lu, non confirmé.

## 2. Bus d'événements

### 2.1 NATS (+ JetStream)
- Serveur : v2.15.3, 2026-11-11, stable (https://api.github.com/repos/nats-io/nats-server/releases/latest). Licence Apache-2.0 (https://raw.githubusercontent.com/nats-io/nats-server/main/LICENSE). Doc « 2.15 (latest) » (https://docs.nats.io/nats-concepts/jetstream).
- Crate `async-nats` 0.53.0, 2026-11-17, Apache-2.0 (https://docs.rs/crate/async-nats/latest ; https://api.deps.dev/v3/systems/cargo/packages/async-nats/versions/0.53.0). lib.rs : 73 publications dont 45 cassantes, 3,0 M de téléchargements par mois, dépôt officiel nats-io (https://lib.rs/crates/async-nats). Pré-1.0, API qui casse souvent.
- Garanties : « core NATS est au plus une fois » : pas de stockage, pas d'acquittement (https://docs.nats.io/learn/core-nats). JetStream : « au moins une fois », persistance de flux sur disque ou mémoire, redélivrance si pas d'ack à temps (https://docs.nats.io/nats-concepts/jetstream).
- Mémoire : un commentaire d'issue annonce « ~11 Mo RSS » pour un serveur core à 2 M msg/s (https://github.com/nats-io/nats.docs/issues/321, snippet de recherche, page non lue). Binaire « moins de 20 Mo » (page de doc d'installation, snippet). Empreinte JetStream : non confirmé.
- Runtime : `async-nats` est async (tokio d'après son nom et son usage ; dépendance exacte non lue).

### 2.2 RabbitMQ
- Serveur : v4.4.1, 2026-11-16, stable (https://api.github.com/repos/rabbitmq/rabbitmq-server/releases/latest). Séries documentées : 4.4, 4.3, 4.2, 4.1, 4.0, 3.13 (https://www.rabbitmq.com/docs/confirms). Licence : non lue, non confirmé.
- Crate `lapin` 4.13.0, 2026-11-21, MIT (https://docs.rs/crate/lapin/latest ; https://api.deps.dev/v3/systems/cargo/packages/lapin/versions/4.13.0). Dépôt amqp-rs (communautaire, pas RabbitMQ). Description : client AMQP 0-9-1 async (résultat de recherche https://crates.io/crates/lapin).
- Garanties : acquittements consommateur manuels (`basic.ack`, `basic.nack`, `basic.reject`) et confirmations d'éditeur (https://www.rabbitmq.com/docs/confirms). Mode automatique : « considéré comme non sûr », message perdu si la connexion tombe. « Au moins une fois » en mode manuel avec requeue : déduit de la doc (« automatic requeueing on connection loss »), la phrase exacte n'a pas été lue en entier.
- Persistance : files durables, quorum queues et streams existent (liens de la doc) ; réglages non lus.
- Mémoire minimale documentée : non confirmé (la page `https://www.rabbitmq.com/docs/memory` ne traite que des seuils).

### 2.3 Redis Streams / pub-sub, Valkey
- Redis : 8.12.2, 2026-12-08, stable (https://api.github.com/repos/redis/redis/releases/latest). Licence : à partir de Redis 8, tri-licence au choix RSALv2, SSPLv1 ou AGPLv3 ; Redis 7.2 et avant restent BSD-3 (https://raw.githubusercontent.com/redis/redis/unstable/LICENSE.txt).
- Valkey : 9.2.1, 2026-11-26, stable (https://api.github.com/repos/valkey-io/valkey/releases/latest). Licence BSD-3-Clause (https://raw.githubusercontent.com/valkey-io/valkey/unstable/COPYING). Streams présents (https://valkey.io/topics/streams-intro/).
- Crate `redis` 1.8.4, 2026-12-06, BSD-3-Clause (https://docs.rs/crate/redis/latest ; https://api.deps.dev/v3/systems/cargo/packages/redis/versions/1.8.4). Version 1.x stable, dépôt redis-rs. Compatibilité avec Valkey : non lue.
- Garanties : pub/sub « au plus une fois », message perdu si l'abonné tombe ; Streams persistés, « au plus une fois » et « au moins une fois » (https://redis.io/docs/latest/develop/pubsub/).
- Mémoire minimale documentée : non confirmé.

### 2.4 PostgreSQL LISTEN/NOTIFY (doc PostgreSQL 19, publiée le 2026-11-19)
Source : https://www.postgresql.org/docs/current/sql-notify.html.
- Charge utile : « en configuration par défaut, plus courte que 8000 octets » ; pour davantage, stocker en table et envoyer la clé.
- File : de 8 Go en installation standard ; pleine, les transactions qui font `NOTIFY` échouent à la validation. Un `LISTEN` suivi d'une longue transaction bloque le nettoyage.
- Transaction : les événements ne partent qu'à la validation ; annulés avec la transaction. Les doublons (même canal, même charge) dans une même transaction sont fusionnés. Ordre : par transaction, dans l'ordre des validations.
- Livraison : un abonné qui n'est pas connecté ne reçoit rien. La page ne parle pas de rejeu ni d'acquittement. Ce silence donne « au plus une fois » par inférence ; la page ne l'écrit pas.
- Limite : une transaction qui a émis un `NOTIFY` ne peut pas être préparée en validation à deux phases.
- Persistance : aucune, sauf par une table que l'application tient.

### Tableau comparatif bus

| Critère | NATS core | NATS JetStream | RabbitMQ | Redis pub/sub | Redis Streams | PG LISTEN/NOTIFY |
|---|---|---|---|---|---|---|
| Garantie | au plus une fois | au moins une fois | au moins une fois (ack manuel) | au plus une fois | au plus ou au moins une fois | livré à la validation, pas de rejeu |
| Persistance | non | oui (disque ou mémoire) | files durables (réglage non lu) | non | oui | non |
| Charge utile max | non lue | non lue | non lue | non lue | non lue | < 8000 octets |
| Serveur (version, date) | 2.15.3, 2026-11-11 | idem | 4.4.1, 2026-11-16 | 8.12.2, 2026-12-08 (Valkey 9.2.1, 2026-11-26) | idem | PostgreSQL 19, 2026-11-19 |
| Licence serveur | Apache-2.0 | Apache-2.0 | non lue | RSALv2/SSPLv1/AGPLv3 (Redis 8) ; BSD-3 (Valkey) | idem | non lue |
| Crate Rust | `async-nats` 0.53.0 | idem | `lapin` 4.13.0 | `redis` 1.8.4 | idem | non évalué (crate non lu) |
| Mémoire minimale documentée | ~11 Mo RSS (snippet d'issue) | non confirmé | non confirmé | non confirmé | non confirmé | sans objet (dans PostgreSQL) |

## 3. Patron « transactional outbox »

Source de référence : https://microservices.io/patterns/data/transactional-outbox.html (Chris Richardson).
- Problème : mettre à jour la base et envoyer un message de façon atomique, sans 2PC.
- Solution : écrire le message dans une table « outbox » dans la même transaction que l'entité ; un « message relay » séparé l'envoie au broker.
- Garanties : message envoyé si et seulement si la transaction est validée ; ordre conservé.
- Limite : le relais peut publier deux fois (crash entre publication et marquage) ; le consommateur doit être idempotent (suivi des identifiants déjà traités).
- Deux manières d'implémenter le relais : « transaction log tailing » ou « polling publisher » (pages liées, non lues).
- Aussi : le patron lie « saga » et « domain event ».
- Mise en œuvre de référence citée : Eventuate Tram (https://github.com/eventuate-tram/eventuate-tram-core). Crate Rust d'outbox : non cherchée.

## Écarts qui pèsent

1. `@lit-labs/router` est en 0.1.4 et sans publication depuis 2025-02-14 ; `@lit-labs/signals` en 0.3.0 : routage et signaux officiels sont pré-1.0, sous la bannière « labs ». La doc Lit qui conseille ces paquets n'a pas été lue.
2. TypeScript est en 7.0.2 (binaires natifs) ; compatibilité avec Lit, Vite 8 et les décorateurs : non confirmée. Vite 8.4.2 date du jour même.
3. Redis 8 n'est plus BSD : tri-licence RSALv2/SSPLv1/AGPLv3. Valkey (BSD-3-Clause) est l'alternative libre ; compatibilité du crate `redis` avec Valkey non lue.
4. `async-nats` est pré-1.0 (0.53.0, 45 versions cassantes sur 73) ; `lapin` est en 4.x, `redis` en 1.x. Écart de maturité d'API à peser.
5. Empreinte mémoire minimale : aucune source primaire lue pour aucun bus (seul un snippet d'issue pour NATS core). Mesure locale nécessaire.
6. Le silence de la doc NOTIFY sur le rejeu implique « au plus une fois » : à confirmer par test. Même avec un outbox, le relais livre au moins une fois ; l'idempotence des consommateurs vaut pour tous les bus.
7. Licence RabbitMQ et charge utile maximale des brokers : non lues.
