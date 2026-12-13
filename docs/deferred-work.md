

- source_plan: `docs/initiative-messagerie/tickets/epic-comptes-et-profils/tickets/story-frontend-inscription-activation-et-connexion-plan.md`
  summary: Add the generic client texts of the story 2 screens to the Microcopy of `ux-epic-inscription-et-connexion/EXPERIENCE.md`.
  evidence: The client shows « Une erreur est survenue. Réessaie. », « Saisis ton e-mail. », « Saisis ton identifiant et ton mot de passe. », « Les informations saisies ne sont pas valables. » and « Activation impossible », none of which the design lists; the plan says texts come from the Microcopy.

- source_plan: `docs/initiative-messagerie/tickets/epic-groupes-prives/tickets/story-backend-personnaliser-le-groupe-plan.md`
  summary: Guard `PATCH /spaces/{id}` against a `file_id` already attached to another space or to the other image field of the same space.
  evidence: `core` trusts the given `file_id`; if admin A sets the icon of space B, or the same id in icon and background, a later `core.file.released` from B (owner_id match) or from the other field erases the image A still shows. Accepted by the product owner on 2026-12-13; a guard needs a `core` table binding file_id to space and slot, a migration, a new error code and a contract amendment.
