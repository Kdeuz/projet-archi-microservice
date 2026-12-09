- source_plan: `docs/initiative-messagerie/tickets/epic-comptes-et-profils/tickets/story-backend-mot-de-passe-et-e-mail-plan.md`
  summary: `POST /password-resets` et `POST /verification-emails` font des écritures en plus quand le compte existe, ce qui laisse un écart de temps de réponse (AD-24).
  evidence: Les deux routes n'écrivent `email_tokens` et `outbound_emails` que sur la branche d'un compte. AD-24 interdit l'énumération par le temps de réponse. Une mesure de la latence des deux branches tranchera l'ampleur de l'écart.
- source_plan: `docs/initiative-messagerie/tickets/epic-comptes-et-profils/tickets/story-backend-pseudo-et-avatar-plan.md`
  summary: Le consommateur durable accuse et abandonne un événement après 10 livraisons (environ 45 s de `Nak`), si bien qu'une panne de PostgreSQL plus longue perd `media.file.stored` ou `identity.file.released`.
  evidence: `crates/common/src/consumer.rs` suit `on_last_failure: log error, then ack` de `contract.yaml`, alors qu'ADR-0002 promet qu'aucun événement de domaine n'est perdu ; le contrat doit trancher (délai de `Nak` croissant, ou pas d'accusé sur erreur d'infrastructure).
- source_plan: `docs/initiative-messagerie/tickets/epic-comptes-et-profils/tickets/story-backend-pseudo-et-avatar-plan.md`
  summary: L'arch-epic E01 place l'usage unique du billet `upload` sur l'index `files.ticket_id`, alors que `identity.file.released` efface cette ligne ; le code ajoute la table `used_tickets`, que le document doit décrire.
  evidence: `arch-epic-comptes-et-profils.md:204` contre `services/media/migrations/0003_used_tickets.sql`.
- source_plan: `docs/initiative-messagerie/tickets/epic-comptes-et-profils/tickets/story-backend-presence-plan.md`
  summary: Le flux JetStream `IDENTITY` (`identity.>`) capte la requête NATS core `identity.session.check` ; à trancher par ADR ou RFC (sujet hors `identity.>`, ou sujets du flux restreints).
  evidence: Chaque ouverture de WebSocket stocke la requête 7 jours dans `IDENTITY` et reçoit un PubAck JetStream ; `gateway` filtre les réponses par leur forme (`services/gateway/src/ws.rs`, `check_session`) et « no responders » n'arrive jamais. Medium.
- source_plan: `docs/initiative-messagerie/tickets/epic-comptes-et-profils/tickets/story-backend-export-des-donnees-plan.md`
  summary: La table `exports` porte deux colonnes absentes de l'arch-epic E01 : `ready_at` (départ de la rétention de 7 jours) et `retried_at` (republication unique à mi-délai) ; Winston doit les reporter dans le schéma.
  evidence: `services/identity/migrations/0006_exports.sql` contre le schéma `exports` de `arch-epic-comptes-et-profils.md`.
- source_plan: `docs/initiative-messagerie/tickets/epic-comptes-et-profils/tickets/story-backend-suppression-du-compte-plan.md`
  summary: Un effet `after_commit` de `common::consumer` (effacement d'un fichier du volume dans `media`, d'un objet du seau dans `identity`) est perdu si le processus tombe entre le commit et `after_commit`, car l'événement est déjà noté dans `processed_events`.
  evidence: `crates/common/src/consumer.rs`, `process` : commit puis `after_commit`, sans reprise. Même défaut depuis `identity.file.released` (stories 5 et 9). Un objet du seau part au bout de 72 h ; un fichier du volume reste. Medium, non vérifié en panne réelle ; un balayage des fichiers sans ligne `files`, ou une table d'effacements en attente, le réglerait.
