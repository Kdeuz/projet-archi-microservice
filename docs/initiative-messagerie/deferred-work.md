- source_plan: `docs/initiative-messagerie/tickets/epic-comptes-et-profils/tickets/story-backend-mot-de-passe-et-e-mail-plan.md`
  summary: `POST /password-resets` et `POST /verification-emails` font des écritures en plus quand le compte existe, ce qui laisse un écart de temps de réponse (AD-24).
  evidence: Les deux routes n'écrivent `email_tokens` et `outbound_emails` que sur la branche d'un compte. AD-24 interdit l'énumération par le temps de réponse. Une mesure de la latence des deux branches tranchera l'ampleur de l'écart.
- source_plan: `docs/initiative-messagerie/tickets/epic-comptes-et-profils/tickets/story-backend-pseudo-et-avatar-plan.md`
  summary: Le consommateur durable accuse et abandonne un événement après 10 livraisons (environ 45 s de `Nak`), si bien qu'une panne de PostgreSQL plus longue perd `media.file.stored` ou `identity.file.released`.
  evidence: `crates/common/src/consumer.rs` suit `on_last_failure: log error, then ack` de `contract.yaml`, alors qu'ADR-0002 promet qu'aucun événement de domaine n'est perdu ; le contrat doit trancher (délai de `Nak` croissant, ou pas d'accusé sur erreur d'infrastructure).
- source_plan: `docs/initiative-messagerie/tickets/epic-comptes-et-profils/tickets/story-backend-pseudo-et-avatar-plan.md`
  summary: L'arch-epic E01 place l'usage unique du billet `upload` sur l'index `files.ticket_id`, alors que `identity.file.released` efface cette ligne ; le code ajoute la table `used_tickets`, que le document doit décrire.
  evidence: `arch-epic-comptes-et-profils.md:204` contre `services/media/migrations/0003_used_tickets.sql`.
