- source_plan: `docs/initiative-messagerie/tickets/epic-amis-et-mp/tickets/story-backend-amis-et-blocage-plan.md`
  summary: `rpc.gateway.presence.query` keeps the first reply, so with more than one `gateway` replica a replica that does not hold the user answers `offline` and can win over the real status.
  evidence: medium, unverified for now; `compose.yaml` runs one `gateway`, so it does not happen today. It becomes real when `gateway` scales out; settle it by collecting replies until the timeout and merging them, or by routing the query to the replica that holds the user.
- source_plan: `docs/initiative-messagerie/tickets/epic-amis-et-mp/tickets/story-backend-compte-supprime-et-export-dans-core-plan.md`
  summary: Align the "Écriture tardive" line of story 2.4 (Requirements and Verification table) with the decision of 2026-12-11, which answers `404 not_found` on the old DM and `403 dm_refused` on `POST /dms`.
  evidence: The story still expects `403 dm_refused` for a late send by a deleted account, while the plan's frozen decision and the tests use `404 not_found` (INV-2 checks participation first). `bmad-build` never writes a ticket file.
