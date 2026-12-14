

- source_plan: `docs/initiative-messagerie/tickets/epic-comptes-et-profils/tickets/story-frontend-inscription-activation-et-connexion-plan.md`
  summary: Add the generic client texts of the story 2 screens to the Microcopy of `ux-epic-inscription-et-connexion/EXPERIENCE.md`.
  evidence: The client shows « Une erreur est survenue. Réessaie. », « Saisis ton e-mail. », « Saisis ton identifiant et ton mot de passe. », « Les informations saisies ne sont pas valables. » and « Activation impossible », none of which the design lists; the plan says texts come from the Microcopy.

- source_plan: `docs/initiative-messagerie/tickets/epic-groupes-prives/tickets/story-backend-personnaliser-le-groupe-plan.md`
  summary: Guard `PATCH /spaces/{id}` against a `file_id` already attached to another space or to the other image field of the same space.
  evidence: `core` trusts the given `file_id`; if admin A sets the icon of space B, or the same id in icon and background, a later `core.file.released` from B (owner_id match) or from the other field erases the image A still shows. Accepted by the product owner on 2026-12-13; a guard needs a `core` table binding file_id to space and slot, a migration, a new error code and a contract amendment.

- source_plan: `docs/initiative-messagerie/tickets/epic-groupes-prives/tickets/story-frontend-membres-et-personnalisation-plan.md`
  summary: Make `Entrée` in a `text-field` submit its outer `<form>` (`web/src/components/text-field.ts`).
  evidence: The `<input>` lives in the shadow DOM of `text-field`, so it has no form owner and implicit submission does not reach the outer form. `Entrée` in the group name field (`group-form.ts`, `group-panel.ts`) does nothing; EXPERIENCE.md asks that `Entrée` submits. Same component in every form, so the issue predates story 3.8.

- source_plan: `docs/initiative-messagerie/tickets/epic-serveurs-et-salons/tickets/story-frontend-serveurs-salons-et-invitations-plan.md`
  summary: Let the client tell a channel `message.created` from a DM or group one, so it stops calling `GET /conversations` for channels of servers that are not open.
  evidence: `services/core/src/messages.rs` `publish` sends only `conversation_id`, `seq` and `message`; `homeFrameEffect` (`web/src/lib/group.ts`) reloads the conversation list on every `message.created`. Story 4.7 skips the reload for channels of the open server only; the rest needs a `space_id` or `kind` in the frame, a backend and contract change that story 4.7 excludes.

- source_plan: `docs/initiative-messagerie/tickets/epic-serveurs-et-salons/tickets/story-frontend-serveurs-salons-et-invitations-plan.md`
  summary: Add a DOM test harness to `web/` so component behavior (app-root invite flow, channel mode of `dm-view`, rail) gets automated tests.
  evidence: `web/` runs `node --test` on pure functions only; E04-REQ-11 and E04-REQ-24 of story 4.7, like the screens of earlier frontend stories, rest on manual checks. A harness means a new npm package, so a veille and an ADR first.
- source_plan: `docs/initiative-messagerie/tickets/epic-serveurs-et-salons/tickets/story-backend-membres-presence-et-proprietaire-plan.md`
  summary: Ajouter `422: validation_failed` (corps illisible) à la ligne `PUT /servers/{space_id}/owner` de `contract.yaml` (E04).
  evidence: `transfer_owner` passe par `parse_body`, qui rend `422` ; le contrat ne liste que `200`, `403` et `404` pour cette route, alors que d'autres routes listent leur `422`.
- source_plan: `docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/tickets/story-backend-roles-et-droits-dans-un-serveur-plan.md`
  summary: AD-59 fait monter le rang de chaque détenteur de rôle à chaque création de rôle, si bien qu'un gestionnaire des rôles de rang 1 dépasse, en créant un rôle, les membres à droits en propre (rang fixe 1).
  evidence: rang = position max des rôles, nouveau rôle en position 1 avec décalage des autres, droits en propre = rang 1 (arch-epic E05, AD-59) ; constaté à la relecture de la story 5.1. Winston doit trancher : rang relatif, rang des droits en propre, ou contrôle de hiérarchie à la création.
