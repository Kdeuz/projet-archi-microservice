- source_plan: `docs/initiative-messagerie/tickets/epic-comptes-et-profils/tickets/story-backend-mot-de-passe-et-e-mail-plan.md`
  summary: `POST /password-resets` et `POST /verification-emails` font des écritures en plus quand le compte existe, ce qui laisse un écart de temps de réponse (AD-24).
  evidence: Les deux routes n'écrivent `email_tokens` et `outbound_emails` que sur la branche d'un compte. AD-24 interdit l'énumération par le temps de réponse. Une mesure de la latence des deux branches tranchera l'ampleur de l'écart.
