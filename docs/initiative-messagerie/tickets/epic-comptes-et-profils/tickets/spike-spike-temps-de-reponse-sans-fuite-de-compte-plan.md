---
title: 'Spike : temps de réponse sans fuite de compte'
type: chore
ticket: '14'
created: '2026-12-09'
status: done
baseline_revision: 'b0b1ce743b19d6f709b198e7f2519b41e782d5b8'
route: full
route_source: pinned
risk: low
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/arch-epic-comptes-et-profils.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/tickets/story-backend-mot-de-passe-et-e-mail-plan.md
  - docs/initiative-messagerie/tickets/epic-comptes-et-profils/arch-epic-comptes-et-profils/contract.yaml
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E01-REQ-04, E01-REQ-15

**Problem:** Sur la branche d'un compte, `POST /password-resets` et `POST /verification-emails` font trois écritures SQL de plus (`UPDATE email_tokens`, `INSERT email_tokens`, `INSERT outbound_emails`). Leur temps de réponse peut donc révéler qu'un e-mail a un compte (AD-24). AD-24 ne fixe aucun seuil.

**Approach:** Mesurer, sur la pile `compose` et par `web`, les latences de la branche « compte existant » et de la branche « compte absent » de chaque route, sous le quota réel de AD-25. Rendre p50, p95, nombre de requêtes, commande de mesure et verdict. Aucun code produit ne change.

**Decisions (porteur du produit, 2026-12-09):**
- Écart exploitable si, sur l'une des deux routes, la p50 de la branche « compte existant » et celle de la branche « compte absent » diffèrent d'au moins 1 ms.
- Script commité en `services/identity/tests/timing_leak.py`. Résultats et verdict dans ce plan.

## Boundaries & Constraints

**Always:**
- Mesure par `web` : `http://127.0.0.1:8080/api/identity`, comme un attaquant.
- Configuration de `compose.yaml` inchangée, dont la limite de 3 e-mails par heure par adresse (AD-25).
- Une adresse reçoit 3 demandes au plus. Toute réponse autre que `202` arrête la mesure.
- Requêtes séquentielles, sur une seule connexion gardée, dans un ordre mélangé entre routes et branches.
- Branche « compte existant » : compte `active` pour `/password-resets`, compte `unverified` pour `/verification-emails` (seuls statuts qui écrivent un lien).

**Never:**
- Aucun correctif dans `identity` : un écart exploitable part chez Winston, avant toute story de correctif.
- Pas de mesure de `POST /accounts` ni de `POST /sessions` : AD-24 y impose déjà un hachage sur chaque branche.
- Aucune dépendance nouvelle. Aucune mesure sur le serveur de démonstration.
- Ne pas toucher aux volumes du projet `compose` du développeur.

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E01-REQ-15 | Réinitialisation, compte existant | K adresses `active`, 3 demandes chacune | `202` ; 3K latences | autre statut : arrêt, code de sortie non nul |
| E01-REQ-15 | Réinitialisation, compte absent | K adresses sans compte, 3 demandes chacune | `202` ; 3K latences | idem |
| E01-REQ-04 | Nouveau lien, compte existant | K adresses `unverified`, 3 demandes chacune | `202` ; 3K latences | idem |
| E01-REQ-04 | Nouveau lien, compte absent | K adresses sans compte, 3 demandes chacune | `202` ; 3K latences | idem |
| AD-24 | Verdict | les 4 séries | p50, p95, n par série ; écart de p50 par route ; verdict | — |

</frozen-after-approval>

## Code Map

- `services/identity/src/routes/passwords.rs:25` `request_reset` -- branche d'un compte `active` : `links::issue` puis `mail::enqueue`. Lecture seule.
- `services/identity/src/routes/accounts.rs:174` `resend_verification` -- même motif pour un compte `unverified`, par `issue_verification` (l. 31). Lecture seule.
- `services/identity/src/limits.rs:58` `check_email` -- clé = adresse en minuscules. Quota `RATE_EMAIL_PER_ADDRESS_COUNT` = 3 par 3600 s (`config.rs:159`), que `compose.yaml` ne transmet pas : défaut.
- `services/identity/migrations/0002_users.sql` -- `users (id, email, username, password_hash, status)` ; index unique sur `lower(email)` et sur `username`.
- `services/identity/src/validation.rs:30` -- adresse `local@domaine.tld`.
- `web/Caddyfile:8` -- `handle_path /api/identity/*`. `web` écoute sur `${WEB_PORT:-8080}`.
- `compose.yaml` -- requiert `POSTGRES_PASSWORD`, `IDENTITY_JWT_KID`, `IDENTITY_JWT_PRIVATE_KEY` (PKCS#8 DER en base64, `services/identity/src/security.rs:70`), `IDENTITY_JWT_PUBLIC_KEYS` (`kid=<base64 des 32 octets bruts>`, `crates/common/src/auth.rs:85`). Le dépôt n'a pas de `.env`. Base `identity`, utilisateur `${POSTGRES_USER:-messagerie}`.
- Hôte : `python3`, `openssl`, `docker compose`. Pas de `psql` ; `ab` arrondit à la milliseconde, écarté.

## Tasks & Acceptance

**Execution:**
- [x] `services/identity/tests/timing_leak.py` -- fixtures, mesure, quantiles, verdict au seuil de 1 ms (Design Notes).
- [x] fichier d'environnement jetable dans le scratchpad -- clés Ed25519 par `openssl`, mot de passe PostgreSQL aléatoire ; jamais commité.
- [x] pile `compose` isolée -- lancer, mesurer, arrêter avec `down -v` (Verification).
- [x] ce plan, `## Implementation Notes` -- tableau des 4 séries, commande exacte, verdict.

**Acceptance Criteria:**
- E01-REQ-15, E01-REQ-04: WHEN la mesure se termine, the plan shall donner p50, p95 et nombre de requêtes de chaque série, et la commande de mesure.
- WHEN la mesure se termine, the plan shall écrire un verdict par route : `exploitable` si l'écart de p50 atteint 1 ms, sinon `non exploitable`.
- IF une réponse n'est pas `202`, THEN the script shall s'arrêter avec un code de sortie non nul.

## Implementation Notes

Commande : `python3 -I services/identity/tests/timing_leak.py --project messagerie-spike --env-file <scratchpad>/spike.env --per-series 500` (pile `compose` isolée, `web` sur 127.0.0.1:8080, quota AD-25 par défaut, code de sortie 0). 6 000 requêtes, toutes en `202`.

Mesure de référence, script final (adresses de même longueur dans les deux branches) :

| Route | Branche | n | p50 (ms) | p95 (ms) |
|---|---|---|---|---|
| `/password-resets` | compte existant (`active`) | 1500 | 3.01 | 4.32 |
| `/password-resets` | compte absent | 1500 | 1.62 | 2.38 |
| `/verification-emails` | compte existant (`unverified`) | 1500 | 3.03 | 4.37 |
| `/verification-emails` | compte absent | 1500 | 1.57 | 2.39 |

Verdicts (seuil : écart de p50 >= 1 ms) :
- `/password-resets` : écart +1.39 ms, `exploitable`.
- `/verification-emails` : écart +1.46 ms, `exploitable`.

Deux exécutions antérieures, avant le correctif de la longueur des adresses (relecture, constat 1), pile reconstruite à chaque fois : écarts de p50 de +1.47 et +1.37 ms (`/password-resets`), +1.44 et +1.35 ms (`/verification-emails`). Mêmes verdicts : l'écart se reproduit sur trois exécutions, entre +1.35 et +1.47 ms.

Machine : PC local de développement (arch-spine, Environnements), sans gigue réseau. Ce que fait en plus la branche d'un compte : verrou `FOR UPDATE` sur la ligne trouvée, `security::random_token()`, trois écritures SQL (`links::issue`, `mail::enqueue`), puis le `COMMIT` d'une transaction d'écriture. La branche absente ne fait qu'une lecture. Hypothèse à vérifier pour Winston : le `COMMIT` d'écriture attend le vidage du WAL (`synchronous_commit`). Une écriture factice sans `COMMIT` équivalent ne comblerait donc pas l'écart.

Suite : aucun correctif dans `identity` ; l'écart part chez Winston avant toute story de correctif.

## Plan Change Log

## Review Triage Log

**Passe 1 (lentille `quick`)** : high 0, medium 1, low 4, false 2, maybe-false 0. Trois correctifs, quatre rejets.

| # | Constat | Verdict | Route | Preuve |
|---|---|---|---|---|
| 1 | `timing_leak.py` : les adresses absentes (`t<run>x<idx>-…`) ont deux caractères de plus que les existantes, contre la Design Notes « même forme ». | low | patch | Corps JSON et travail de `trim`, `lower`, validation inégaux entre branches. Correction directe : même longueur des deux côtés. |
| 2 | `timing_leak.py` : le commentaire « Garde » annonce une garde absente. | low | patch | Aucune vérification ne suit le commentaire ; la borne tient par la constante `REQUESTS_PER_ADDRESS = 3`. Corriger le commentaire. |
| 3 | `--per-series` non borné : `0` donne une erreur SQL trompeuse. | low | reject | Échec bruyant, code non nul, sur une entrée jamais employée ; le correctif ajoute une garde. |
| 4 | `POSTGRES_USER` ou `WEB_PORT` exportés dans le shell priment sur `--env-file`. | low | reject | Cas non montré ici ; il échoue bruyamment (« fixtures » ou connexion refusée), jamais en mesure fausse. |
| 5 | La chauffe ne prépare pas les requêtes de la branche d'un compte ni de `/verification-emails` : p95 gonflée. | low | reject | Préparation une fois par connexion du pool : quelques échantillons sur 1 500, contre 75 au-dessus de la p95. La p50, base du verdict, n'en dépend pas. Le correctif ajoute des fixtures de chauffe. |
| 6 | Implementation Notes : « Seule différence de code » omet le verrou `FOR UPDATE`, `random_token()` et le `COMMIT` d'écriture. | medium | patch | Vrai d'après `passwords.rs:34-66`, `accounts.rs:180-196`, `links.rs:42`. La forme d'un correctif en dépend. Note réécrite. |
| 7 | Code Map (`ab`) et Design Notes (`statistics.quantiles`) affirment un comportement sans source. | false | reject | Constat sur le plan sans défaut du code : `ab` n'est pas employé, et l'appel à `statistics.quantiles` fonctionne (deux exécutions vertes). |
| 8 | Pas de graine pour `random.shuffle` : la commande ne rejoue pas l'ordre. | false | reject | Le critère demande la commande, pas un rejeu identique. Le préfixe d'exécution change aussi. La deuxième exécution reproduit l'écart. |

## Design Notes

- **Arguments.** `--project` et `--env-file` (requis) préfixent chaque appel `docker compose -p <project> --env-file <file>`. `--base-url`, défaut `http://127.0.0.1:8080/api/identity`.
- **Fixtures par `psql`.** Un seul `INSERT` par `docker compose … exec -T postgres psql -U <POSTGRES_USER> -d identity -v ON_ERROR_STOP=1`, SQL sur l'entrée standard. Passer par `POST /accounts` brûlerait une des 3 demandes de l'adresse et coûterait un hachage Argon2id. `password_hash` factice : la mesure ne se connecte jamais.
- **Adresses.** Préfixe aléatoire par exécution : `t<run><e|x><série>-<r|v>-<i>@timing.test`, `e` pour un compte existant, `x` pour un compte absent ; pseudo `t<run><r|v><i>`, 15 caractères au plus, `[a-z0-9]`. Les deux branches ont des adresses de même longueur ; les absentes ne sont pas insérées.
- **Volume.** K = 500 adresses par série par défaut (`--per-series`) : 1 500 requêtes par série, 6 000 au total.
- **Chauffe.** 30 demandes sur des adresses absentes jetables, hors statistiques.
- **Chronomètre.** `time.perf_counter_ns()` autour de l'envoi et de la lecture complète de la réponse, `http.client.HTTPConnection` gardée ouverte.
- **Quantiles.** `statistics.quantiles(data, n=100, method="inclusive")`, indices 49 (p50) et 94 (p95), en millisecondes à deux décimales.
- **Sortie.** Une ligne par série : route, branche, n, p50, p95. Puis, par route, l'écart de p50 (existant − absent) et le verdict : `exploitable` si |écart| ≥ 1 ms, sinon `non exploitable`. Le verdict sort aussi en code 0 : seul un statut autre que `202` ou un échec des fixtures donne un code non nul.

## Verification

`<scratchpad>` : dossier temporaire hors dépôt, créé par `mktemp -d`. `WEB_PORT` reste 8080 : vérifier d'abord que le port est libre.

**Commands:**
- `docker compose -p messagerie-spike --env-file <scratchpad>/spike.env up -d --build --wait` -- expected: tous les services sains.
- `python3 -I services/identity/tests/timing_leak.py --project messagerie-spike --env-file <scratchpad>/spike.env --per-series 500` -- expected: code 0, tableau des 4 séries et verdict.
- `docker compose -p messagerie-spike --env-file <scratchpad>/spike.env down -v` -- expected: pile et volumes du spike supprimés.
