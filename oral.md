# Oral — base de travail

Oral du mercredi 16 décembre 2026. 45 minutes : 15 minutes de présentation, 30 minutes de questions. Périmètre livré : epics E01 à E05, plus les stories 6.1 à 6.3 de E06.

## Ce que le sujet évalue

Le sujet fixe ces critères. Chaque partie de l'oral doit en servir au moins un.

| Critère du sujet | Où on y répond |
|---|---|
| Cadrage : pour qui, quoi, tri entre codé et conçu | Parties 1 et 4 |
| Documents : ADR, RFC, spécifications, user stories, diagrammes, plan | Partie 2 |
| Notes individuelles, lues dans les commits | Partie 2 |
| Raisonner « comme si le produit réussissait » : disponibilité, montée en charge | Partie 3 |
| Le conçu non codé, assez précis pour une autre équipe | Partie 4 |
| MVP utilisable, code prêt pour la production | Partie 5 |
| Front (ICC) : composants, responsive, accessible, thème, temps réel, erreurs | Partie 5 et questions front |
| Questions : scalabilité, observabilité, disponibilité, authentification, choix de la base | Banque de questions |
| Chaque membre répond sur tout, y compris sur le travail des autres | Répartition des réponses |
| Une personne hors du groupe lance le projet avec la seule doc | `README.md` (démarrage en cinq commandes) |

## Fil des 15 minutes

| Temps | Partie | Slides | Qui parle |
|---|---|---|---|
| 0:00 – 1:30 | 1. Choix du projet | 1 à 2 | à fixer |
| 1:30 – 4:00 | 2. Organisation et méthode de travail | 3 à 6 | Antonin |
| 4:00 – 10:00 | 3. Pile et choix d'architecture | 7 à 13 | Antonin, Thomas |
| 10:00 – 12:00 | 4. Fait et reste à faire | 14 à 15 | à fixer |
| 12:00 – 15:00 | 5. Démo | vidéo | Angel, Imane |

La partie 3 prend le plus de temps : le sujet place l'enjeu dans l'architecture. La démo passe sur une vidéo enregistrée la veille, avec la pile locale prête en secours.

## 1. Choix du projet

**Message clé : une messagerie du genre de Discord, pour des communautés de taille modeste, avec une modération plus forte.**

Slide 1 — le produit :

- Nom : Racconnect.
- Pour qui : des communautés et des groupes d'amis.
- Trois lieux de discussion : MP, groupe privé, serveur à salons.
- Source : [PRD](docs/initiative-messagerie/prd-messagerie/).

Slide 2 — par rapport à Discord (source : PRD, « Problem and users » et « Scope and non-goals ») :

| En moins | En plus |
|---|---|
| Plus tard : vocal, vidéo, partage d'écran | Modération automatique dans les serveurs : un classifieur juge chaque message à l'envoi, alerte un modérateur ou supprime le message (E09, conçue) |
| Jamais : emojis personnalisés par serveur, mode lent | |
| Jamais : API publique pour bots. Les webhooks entrants restent la seule intégration. | |
| Jamais : abonnement payant, application mobile native, chiffrement de bout en bout | |

- Le PRD le dit : « les fonctions d'un Discord de base ». Le problème qui distingue le produit est la modération : un message offensif reste visible tant qu'un modérateur ne le voit pas. Le classifieur réduit ce délai (OKR-5).
- Franc jeu : la différence principale, le classifieur, est conçue mais pas codée. Raison : E09 dépend de E04 (porte de modération sur le chemin d'envoi) et de E05 (alertes, journal d'audit). On a construit les fondations dans l'ordre.
- Ne pas dire « Discord n'a pas de modération » : Discord a des rôles, un journal d'audit et AutoMod.

## 2. Organisation et méthode de travail

**Message clé : on assume l'usage de l'IA. Les décisions sont les nôtres, écrites avant le code. L'IA exécute des plans qu'on écrit et relit.**

Slide 3 — l'équipe :

- Backend : surtout Antonin et Thomas. Angel et Imane y ont fait quelques commits.
- Front : Angel et Imane seulement.
- Commits mesurés (`.mailmap` appliqué) : total, Antonin 38, Thomas 25, Angel 16, Imane 8. Services et crates, Antonin 17, Thomas 16, Angel 2, Imane 2. Front (`web/`), Angel 12, Imane 6. Antonin et Thomas n'y ont touché que le Caddyfile, les fins de ligne et `package.json`.

Slide 4 — la documentation (`docs/`, contrat dans [docs/README.md](docs/README.md)) :

| Niveau | Document | Rôle |
|---|---|---|
| Produit | brief, PRD | pour qui, quoi, OKR |
| Système | arch-spine, ADR | services, invariants (`INV-n`), décisions transverses (`AD-n`) |
| Epic | epic, arch-epic, `contract.yaml` | thème fonctionnel, conception de l'epic, routes et événements |
| Story | story, plan | une fonction livrable, exigences EARS, vérification |
| Plan d'ensemble | `tickets.toml` | epics, stories et leurs dépendances |
| Preuves | `docs/veille/`, `docs/charge/` | sources des choix, mesures de charge |

Slide 5 — epics, arch-epics et stories :

- Un epic regroupe un thème : comptes, amis et MP, groupes, serveurs, droits, messages enrichis, etc. Dix epics au PRD.
- Avant de coder un epic, on écrit son arch-epic : on décide l'architecture de l'epic. Il contient les décisions locales `AD-n`, le schéma de base, les migrations, les flux, et un `contract.yaml` (routes, codes d'erreur, événements). Exemple : AD-25, dans l'arch-epic de E01, fixe la limitation de débit de `identity`.
- Les ADR ne sont pas ici : ils tranchent les décisions transverses, présentées en partie 3.
- Une story livre une fonction. Elle déclare ses dépendances (`after`), les exigences EARS qu'elle couvre (`covers`), ses invariants et sa vérification. Les exigences EARS vivent dans l'epic. Exemple, `E06-REQ-04` : « SI un membre sans accès à la conversation fait une écriture enrichie, ALORS le système doit répondre comme pour une conversation inexistante. » 56 stories et 1 spike découpés ; 47 tickets faits.

Slide 6 — le cycle d'une story :

1. Veille sourcée en amont : chaque crate et chaque version vient d'un rapport `docs/veille/`, jamais de la mémoire du modèle.
2. Une branche par story.
3. Plan : écrit par la session principale, à partir de la story, de l'arch-epic et du contrat.
4. Code : agent `codeur`.
5. Relecture : agent `relecteur`, plusieurs angles.
6. Vérification : agent `verificateur`, tests, lint, build.
7. Mise à jour de la documentation et du graphe du dépôt, puis pull request et fusion. 43 pull requests fusionnées.

À dire franchement : il n'y a pas de CI, par choix de l'équipe. Les tests tournent en local avant la pull request.

Formulation à éviter : « on n'est pas experts en Rust, donc l'IA a tout codé ». Formulation à garder : « on a mis notre effort sur les décisions et la vérification ; l'IA a exécuté des plans qu'on a écrits et relus ».

Risque à préparer : le jury lit les commits. Les lignes `Co-Authored-By: Claude` (62 commits) et les branches `claude/…` sont visibles. Fusions par compte GitHub : Thomasgin 24, Kdeuz (Angel) 11 et 5 sous son nom, Imane 7, Glorby1 (Antonin) 4. Chacun doit pouvoir montrer une story qu'il a portée et expliquer son code.

## 3. Pile et choix d'architecture

**Message clé : quatre services codés (plus `classifier`, conçu) derrière `web`, découpés par propriété des données, un bus d'événements fiable, un seul service qui décide les droits. Et une limite de charge mesurée.**

Source : [arch-spine](docs/initiative-messagerie/arch-spine-messagerie/arch-spine-messagerie.md), [ADR](docs/adr/).

En ouverture de la partie, une phrase sur les ADR : l'arch-spine fixe les services et les invariants de tout le système. Un ADR trace une décision qui touche plusieurs epics, ou un changement important d'architecture, avec les options rejetées. Sept ADR. Quatre viennent de la conception initiale (ADR-0001 à ADR-0004). Trois sont nés pendant la construction, de défauts constatés dans le code : ADR-0005 et ADR-0006 pendant E01, appliqués par les stories 1.12 et 1.13 ; ADR-0007 d'un défaut trouvé à la relecture de la story 5.1, corrigé par la story 5.9. La méthode rattrape une erreur de conception par une décision écrite, pas par un correctif discret. Les slides suivantes citent leur ADR.

### Slide 7 — la pile et pourquoi

| Brique | Choix | Pourquoi |
|---|---|---|
| Backend | Rust, `axum` sur `tokio` (ADR-0004) | Rust : choix personnel de l'équipe, fixé avant l'architecture. Discord est en cours de réécriture en Rust ; on a voulu faire pareil. `axum` : WebSocket intégré, pile `tower`. |
| Accès base | `sqlx` | SQL écrit à la main, sans ORM ; migrations embarquées ; `LISTEN/NOTIFY` disponible ; `#[sqlx::test]` donne une base neuve par test. Les macros vérifiées à la compilation ne sont pas utilisées : le build ne demande aucune base. Écart à assumer : ADR-0004 et AD-17 citent cette vérification comme raison du choix. |
| Base | PostgreSQL 18 | Droits, membres et rôles sont relationnels. Transactions nécessaires pour `seq` et l'outbox. Plein texte natif pour E08. |
| Bus | NATS JetStream (ADR-0002) | Conteneur léger, persistance, requête-réponse avec délai. |
| Front | Lit, Web Components | Le sujet impose un framework vu en cours : Lit, React, Vue ou Angular. Lit est la préférence d'Angel et Imane. |
| Entrée | Caddy (AD-15) | Une seule origine : ni CORS, ni cookie inter-sites. |
| Outils | Docker Compose, Mailpit, k6 | Pile complète lancée par une commande ; e-mails visibles ; tests de charge rejouables. |

Honnêteté : Rust était fixé avant l'architecture, avec peu d'expérience dans l'équipe. Les tests d'intégration (`#[sqlx::test]`, une base neuve par test) compensent une partie du manque.

### Slide 8 — pourquoi ces microservices (ADR-0001)

| Service | Rôle | État |
|---|---|---|
| `web` | Caddy. Sert le client Lit. Seul point d'entrée HTTP et WebSocket. | codé |
| `identity` | Comptes, connexion, jetons, e-mails, orchestration RGPD | codé |
| `core` | Amis, espaces, membres, rôles, droits, messages, audit. Seul service qui décide un droit (AD-3). | codé |
| `gateway` | Connexions WebSocket, présence, livraison temps réel. Aucune base. | codé |
| `media` | Stockage des fichiers, URL signées | codé |
| `classifier` | Score d'un texte, sans état | conçu (E09) |

- Cinq options étudiées : monolithe modulaire, six services, un binaire à plusieurs rôles, un service par epic, et « B ajusté », retenue.
- Règle de découpe : la propriété des données. Chaque service possède ses tables.
- On a refusé de séparer `spaces`, `messaging` et `moderation` : le calcul des droits aurait traversé trois services à chaque message. `core` est gros par choix : il garde le couplage le plus fort dans un seul service.
- Chaque service a une raison de vivre seul : `gateway` tient des connexions longues, `media` tient des fichiers, `identity` tient les secrets, `classifier` isole l'inférence, avec sa propre limite de CPU dans `compose.yaml`.

Diagramme : le `flowchart` de la section « Design paradigm and boundaries » de l'arch-spine.

### Slide 9 — données (AD-1, AD-2, AD-12)

- Une base PostgreSQL par service. Aujourd'hui, les trois services se connectent avec le même compte PostgreSQL : la séparation tient par la règle AD-2 et la relecture, pas par des droits en base. Un rôle par service, sans droit sur les autres bases, est la suite prévue.
- Aucune lecture croisée. `core` garde une copie en lecture des profils, alimentée par événements.
- Une seule instance PostgreSQL pour toutes les bases. Choix de coût : budget 0 €, tout tourne sur un PC. AD-2 rend la séparation physique possible sans changer le code.

### Slide 10 — événements (ADR-0002, ADR-0005, ADR-0006)

- L'événement s'écrit dans la table outbox, dans la transaction du changement. Aucun événement perdu entre commit et publication.
- Un relais publie vers JetStream. Il se réveille par `LISTEN/NOTIFY`, avec une relève toutes les 5 secondes en secours (`OUTBOX_POLL_INTERVAL_SECONDS`). Écart à assumer : AD-6 écrit chaque seconde.
- Le relais lit les lignes par `FOR UPDATE SKIP LOCKED` (`crates/common/src/outbox.rs`) : deux instances d'un service ne publient jamais la même ligne. Les relais ne bloquent donc pas la réplication des services.
- Livraison au moins une fois : chaque consommateur ignore un `id` déjà traité.
- Un consommateur n'accuse jamais un échec. Un effet hors base se note en base et se rejoue (ADR-0005).
- Les requêtes NATS core restent hors des flux JetStream (ADR-0006).
- Les livraisons vers `gateway` ne passent pas par l'outbox : `core` les publie par NATS core juste après le commit (AD-30). Une livraison perdue se rattrape par `seq`.

### Slide 11 — temps réel et cohérence (AD-3, AD-4, AD-5)

- Écriture par HTTP, poussée par WebSocket. Le service répond après le commit seulement. Bénéfice : codes HTTP, reprises, clé d'idempotence.
- `seq` par conversation, par `UPDATE … RETURNING` : ordre unique, sans trou. Un client qui voit un trou ou se reconnecte recharge par HTTP. La livraison temps réel peut perdre un événement sans fausser l'affichage.
- `core` calcule les destinataires à chaque livraison. Un membre banni garde sa connexion WebSocket, mais ne reçoit plus aucune livraison de l'espace dès le message suivant. Coût : une livraison par destinataire.

### Slide 12 — sécurité (ADR-0003, AD-7, ADR-0007)

- JWT d'accès EdDSA de 15 minutes, vérifié localement par chaque service avec la clé publique d'`identity`. Seule exception : à l'ouverture d'un WebSocket, `gateway` interroge `identity` (`rpc.identity.session.check`).
- Jeton de renouvellement opaque, haché en base, remplacé à chaque usage, donc révocable.
- Cookies `HttpOnly`, `Secure`, `SameSite=Strict`. `gateway` vérifie l'en-tête `Origin`.
- Mots de passe en Argon2id aux paramètres minimaux OWASP.
- Rang plancher des droits en propre (ADR-0007) : un membre sans rôle mais avec un droit en propre a le rang fixe 1, sous tous les rôles. Créer ou supprimer un rôle ne change plus qui peut sanctionner qui.

### Slide 13 — montée en charge : mesures

Test k6 rejouable : `load/run.sh`, un message toutes les 2 s par utilisateur. Cibles du PRD : OKR-1, p95 envoi vers affichage, Passable ≤ 1 s, Bon ≤ 300 ms. OKR-2, connectés simultanés pendant que OKR-1 reste au niveau Bon, Passable 50, Bon 500.

Dernier rapport ([2026-12-14-9ef379d](docs/charge/2026-12-14-9ef379d.md)) :

| Scénario | Connectés | p95 | Verdict |
|---|---|---|---|
| 25 paires de MP | 50 | 36 ms | Bon |
| 10 groupes de 5 | 50 | 51 ms | Bon |
| 1 serveur de 50 | 50 | 143 ms | Bon |
| 10 serveurs de 50 | 500 | 953 ms | OKR-1 Passable, pas Bon ; donc OKR-2 Bon non atteint |

Lecture : à 500 connectés en serveurs, chaque message produit 50 livraisons, une par destinataire autorisé (AD-3). Le déclencheur prévu par l'arch-spine est atteint : passer à une livraison par conversation. La suite est en partie 4. Le rapport porte « 9ef379d + modifications locales » : le dire si on le demande.

## 4. Fait et reste à faire

**Message clé : on connaît nos trous, et chacun a une suite documentée.**

### Slide 14 — codé et conçu

| Codé (MVP) | Conçu, non codé |
|---|---|
| E01 Comptes et profils : inscription, activation par e-mail, connexion, avatar, présence, export et suppression RGPD | Fin de E06 : sondages, `egress-guard`, aperçu des liens, compte supprimé et charge (6.4 à 6.7), écrans 6.8 à 6.10. Arch-epic, contrat et stories écrits. |
| E02 Amis, blocage, MP temps réel, « vu », « en train d'écrire » | E07 Pièces jointes |
| E03 Groupes privés | E08 Notifications et recherche |
| E04 Serveurs, salons, catégories, liens d'invitation. Écran 4.7 fait, 4.8 à faire | E09 Modération automatique (classifieur) |
| E05 Rôles, droits, salons privés, muet, exclusion, bannissement, signalement, journal d'audit. Backend seul : écrans 5.7 et 5.8 à faire | E10 Webhooks entrants |
| E06 : réactions, épingles, réponses citées, mentions, fils (stories 6.1 à 6.3). Backend seul | |

- Justification du tri : un MVP de messagerie demande comptes, conversations temps réel et modération manuelle. Sans modération, un serveur public n'est pas un produit utilisable.
- E07 à E10 ont leur epic : besoin et exigences EARS. Leur arch-epic et leurs stories restent à écrire.
- Classifieur (E09) : rôle, repli et critère d'entrée en service sont fixés dans l'arch-spine. Le `classifier` rend un score, `core` décide. En cas de panne ou de délai dépassé, le message part (INV-9) et une alerte s'ouvre (INV-10). La porte de modération existe déjà, vide, sur le chemin d'envoi (AD-8, AD-49).
- Pièces jointes : le socle existe déjà (AD-10). Billet d'envoi signé, utilisé pour avatars et images d'espace ; URL de lecture signée, utilisée pour l'export RGPD. E07 étend ce contrat.

### Slide 15 — limites connues et suite

| Limite | Suite |
|---|---|
| p95 à 953 ms à 500 connectés en serveurs | Livraison par conversation : `core` publie une fois par conversation, `gateway` filtre, `core` publie une révocation à chaque sanction pour garder AD-3. ADR à écrire. |
| `gateway` s'abonne à `delivery.*` : chaque réplique reçoit tout | Abonnement par utilisateur connecté, ou groupe de file par réplique |
| Présence avec plusieurs `gateway` : la première réponse gagne, même fausse | Fusionner les réponses jusqu'au délai (noté dans `docs/initiative-messagerie/deferred-work.md`) |
| Limitation de débit en mémoire, par instance (AD-25) : connexion et e-mails dans `identity`, échantillons de latence dans `core`. Répliquer `identity` multiplie les quotas. | Compteurs partagés : en base, ou limitation à l'entrée dans `web` |
| Aucune limite sur l'envoi de messages : un compte peut inonder un salon | Quota par utilisateur et par conversation dans `core` |
| Une seule instance PostgreSQL, NATS et Caddy | Réplique et sauvegarde PostgreSQL ; NATS en grappe de trois nœuds |
| Observabilité : journaux texte seulement (JSON prévu par la convention, non codé) ; `traceparent` prévu, absent du code ; aucune métrique | OpenTelemetry et Prometheus, par ADR |
| Aucun hébergement cloud, aucune CI | ADR d'hébergement (OQ-6) ; CI qui joue les tests de chaque pull request |
| Aucun test automatisé des composants front ; seuls les modules de `web/src/lib/` ont des tests unitaires (`node --test`) | Outil de test DOM, après veille et ADR |

## 5. Démo

Scénario à fixer avec Angel et Imane. Proposition, trois minutes :

1. Inscription, e-mail d'activation dans Mailpit, connexion.
2. Deux navigateurs : demande d'ami, MP en temps réel, « en train d'écrire », « vu ».
3. Présence : choix du statut, vu par l'ami sans rechargement.
4. Groupe privé : création, membres, photo et fond.
5. Serveur : création, salons, lien d'invitation ouvert dans l'autre navigateur, message en salon.
6. Bascule thème clair et sombre ; vue mobile avec le tiroir.
7. URL inexistante : page 404.

Les droits, sanctions, réactions, mentions et fils n'ont pas d'écran : ne pas les montrer, les citer en partie 4.

Critères front à montrer en passant : composants Lit, responsive, accessible, thème, mise à jour sans rechargement, page 404 et erreur d'API gérées.

## Banque de questions

Réponses courtes. Chaque membre les lit toutes.

**Scalabilité**

- *Où casse le système ?* À la livraison en serveur : une publication par destinataire. Mesuré à 953 ms au p95 pour 500 connectés.
- *Pourquoi pas de cache Redis ?* Aucun besoin mesuré. La présence vit en mémoire dans `gateway`. Un Redis ajouterait un service sans gain prouvé.
- *Peut-on lancer deux `core` ?* Côté outbox, oui : `FOR UPDATE SKIP LOCKED`, chaque ligne part une fois. Restent les limiteurs en mémoire. Pour `gateway`, deux répliques marchent, mais chacune reçoit toutes les livraisons (`delivery.*`) et la présence lit la première réponse.
- *Comment passer à 100 000 utilisateurs ?* Livraison par conversation, `gateway` répliquée avec abonnements ciblés, services sans état répliqués, PostgreSQL répliqué puis séparé par service, NATS en grappe.

**Disponibilité**

- *Si NATS tombe ?* Les écritures HTTP continuent : l'outbox garde les événements, le relais les publie au retour. Le temps réel s'arrête ; au retour, le client se resynchronise par `seq`.
- *Si `core` tombe pendant un traitement ?* L'événement n'est pas accusé ; JetStream le relivre. Le consommateur ignore un `id` déjà traité.
- *Si `gateway` redémarre ?* Le client se reconnecte et recharge les changements manquants par HTTP (AD-5).
- *Point unique de défaillance ?* Oui : PostgreSQL, NATS et Caddy, en une instance chacun. Le dire.

**Cohérence**

- *Cohérence forte ou éventuelle ?* Forte dans un service (transaction). Éventuelle entre services, par événements (copie des profils dans `core`).
- *Pourquoi l'outbox plutôt que publier après le commit ?* Un arrêt entre commit et publication perd l'événement.
- *Pourquoi pas de saga ou de 2PC ?* Aucune transaction métier ne traverse deux services : c'est l'effet du découpage par propriété des données.

**Authentification**

- *Pourquoi un JWT et pas une session en base ?* Chaque service vérifie sans appel réseau, sauf `gateway` à l'ouverture du WebSocket. Le jeton dure 15 minutes ; la révocation passe par le jeton de renouvellement.
- *Pourquoi Rust ?* Choix personnel. Discord est en cours de réécriture en Rust ; on a voulu faire pareil. On n'est pas experts : les tests d'intégration compensent.
- *Un banni garde son JWT 15 minutes ?* Il garde le jeton, pas l'accès : `core` vérifie les droits à chaque requête et à chaque livraison.
- *Limitation de débit ?* Dans `identity` (`services/identity/src/limits.rs`, AD-25) : 5 connexions par 15 min par identifiant, 20 par 15 min par IP, 3 e-mails par heure par adresse. Refus en `429` avec `Retry-After`. Dans `core`, seuls les échantillons de latence sont limités (`services/core/src/probe.rs`). L'envoi de messages n'est pas limité : le dire, c'est une limite connue.
- *Vos compteurs survivent-ils à un redémarrage ou à deux instances ?* Non. Compteurs en mémoire, risque accepté par AD-25 tant que `identity` tourne en une instance.

**Base de données**

- *Pourquoi PostgreSQL et pas une base NoSQL pour les messages ?* Les droits, les membres et les rôles sont relationnels. Transactions nécessaires pour `seq` et l'outbox. La recherche plein texte native couvre E08 (AD-13).
- *Pourquoi une instance pour toutes les bases ?* Coût : budget 0 €, tout tourne sur un PC. AD-2 interdit toute lecture croisée, donc la séparation physique reste possible sans changer le code.

**Observabilité**

- *Comment savez-vous que ça marche en production ?* `GET /health` et `healthcheck` par service backend (`web` n'en a pas). Journaux texte, jamais de texte de message, de jeton ou d'e-mail ; le JSON est prévu, pas codé. Échantillons de latence envoyés par le client (AD-35). Pas de métriques ni de traces distribuées : c'est le premier manque à combler.

**Architecture**

- *`core` n'est-il pas un monolithe déguisé ?* Il regroupe ce qui partage le calcul des droits. Le séparer imposerait un appel réseau à chaque message. ADR-0001 trace ce compromis.
- *Pourquoi NATS et pas Kafka ou RabbitMQ ?* Un conteneur léger, la persistance JetStream et le modèle requête-réponse avec délai, utile pour le classifieur. Voir ADR-0002.
- *Pourquoi des microservices pour quatre étudiants ?* C'est l'objet du cours. Le découpage est notre choix : on a limité le nombre de services au strict nécessaire. Pas de CI/CD et classifieur séparé : nos choix aussi, écrits dans ADR-0001 et l'arch-spine.

**Méthode**

- *Qui a écrit le code ?* L'IA a écrit une grande part du code, sur des plans qu'on a écrits. Chaque story passe par relecture et tests avant fusion.
- *Comment savez-vous que le code de l'IA est juste ?* Exigences EARS par story, tests d'intégration sur base réelle, relecture, tests de charge.
- *Pourquoi pas de CI ?* Choix de l'équipe : tests joués en local avant chaque pull request. Une CI est la suite naturelle.

**Front (ICC)**

- *Pourquoi Lit ?* Le sujet laisse le choix entre Lit, React, Vue et Angular. Lit est une préférence personnelle d'Angel et Imane. Bonus : des Web Components standards, sans dépendance lourde.
- *Comment le client reste-t-il à jour ?* WebSocket ; trou dans `seq` ou reconnexion, alors rechargement par HTTP.
- *Contenu utilisateur et XSS ?* Lit échappe tout texte interpolé ; aucun `unsafeHTML` ni `innerHTML` dans `web/src`. Le Markdown n'est pas encore rendu (story 6.8) ; la règle prévue le convertit en éléments Lit par liste blanche (AD-77).
- *Comment marche le thème ?* Deux palettes de variables CSS dans `web/src/styles/tokens.css` : sombre par défaut, claire sous `:root[data-theme="light"]` et sous `@media (prefers-color-scheme: light)`. Les variables CSS héritent à travers le shadow DOM : chaque composant Lit suit le thème sans code. Aucune couleur en dur dans les composants.
- *Qui choisit le thème ?* L'utilisateur : Système, Clair ou Sombre dans « Mon compte », bascule rapide Clair/Sombre dans la barre latérale. `web/src/lib/theme.ts` pose `data-theme` sur `<html>` et garde le choix dans `localStorage` ; en navigation privée, le choix vaut pour la session. En mode Système, l'appli suit l'OS sans rechargement (`matchMedia`, événement `theme-change`).
- *Pas de flash du mauvais thème au chargement ?* `main.ts` applique le thème avant de charger `app-root`.
- *Pourquoi le thème n'est-il pas enregistré côté serveur ?* Préférence d'affichage propre à l'appareil, sans valeur métier : aucun appel d'API.
- *Et le logo ?* Deux variantes. Le composant `<brand-logo>` choisit celle du thème actif ; il remplace deux `<img>` copiés dans `auth-card` et `home-page`.
- *Sur mobile ?* Sous 700 px, la liste des serveurs et la barre latérale passent dans un tiroir (`home-page.ts`). Bouton « Menu » avec `aria-expanded` et `aria-controls`. Fermeture par « Fermer », Échap, clic sur le voile, ou tout bouton ou lien du menu. Au-dessus de 700 px, la grille à trois colonnes ne change pas.

## Répartition des réponses

À remplir ensemble. Chaque thème a un titulaire et un suppléant.

| Thème | Titulaire | Suppléant |
|---|---|---|
| Découpage, ADR-0001 | | |
| Outbox, NATS, ADR-0002, ADR-0005, ADR-0006 | | |
| Jetons, sécurité, ADR-0003 | | |
| Montée en charge, tests k6 | | |
| Droits, modération, ADR-0007 | | |
| Front : composants, thème, erreurs | | |
| Méthode, IA, BMAD | | |

## À faire avant l'oral

- Enregistrer la vidéo de démo.
- Chaque membre relit l'arch-spine et les sept ADR.
- Remplir la répartition des réponses et les orateurs des parties 1 et 4.
