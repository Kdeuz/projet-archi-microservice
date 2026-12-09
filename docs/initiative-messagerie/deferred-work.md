- source_plan: `docs/initiative-messagerie/tickets/epic-amis-et-mp/tickets/story-backend-amis-et-blocage-plan.md`
  summary: `rpc.gateway.presence.query` keeps the first reply, so with more than one `gateway` replica a replica that does not hold the user answers `offline` and can win over the real status.
  evidence: medium, unverified for now; `compose.yaml` runs one `gateway`, so it does not happen today. It becomes real when `gateway` scales out; settle it by collecting replies until the timeout and merging them, or by routing the query to the replica that holds the user.
