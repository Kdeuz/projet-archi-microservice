---
title: 'Backend : test de charge des serveurs'
type: feature
ticket: '6'
created: '2026-12-14'
status: built
baseline_revision: '9ef379d125b162d8183263a31a995874508b9ab0'
route: full
route_source: pinned
risk: medium
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-serveurs-et-salons/tickets/story-backend-test-de-charge-des-serveurs.md
  - docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md
  - docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml
  - docs/initiative-messagerie/tickets/epic-groupes-prives/tickets/story-backend-test-de-charge-des-groupes-plan.md
  - docs/veille/k6-test-de-charge.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E04-REQ-62, E04-REQ-63, OKR-1, OKR-2

**Problem:** The k6 test measures DMs and groups only. Nothing measures channel delivery at 50 then 500 connected users, so OKR-1 Passable for E04 is unproven, OKR-2 Bon is unmeasured and the AD-51 trigger for per-conversation delivery cannot fire.

**Approach:** Extend `load/messagerie.js` to seed 500 accounts and 10 servers of 50 (5 channels each, members join by invite link), and add two phases after the unchanged DM and group phases: `serveurs50` (server 0 only, thresholded) and `serveurs500` (all 10 servers, no latency threshold). `load/run.sh` reports per tier p95, gap to 300 ms, sends, refusals, connections read in `gateway` logs inside each tier's window, and the ADR trigger.

## Boundaries & Constraints

**Always:** AD-51 shape: tier 50 = 50 users in 1 server of 50; tier 500 = 500 users in 10 servers of 50; 5 channels per server; one message every 2 s per user for 60 s, in a channel of the user's server. AD-30, AD-35: one clock, k6's (`t=<Date.now()>` in the content). Tier 50 threshold `p(95)<P95_MAX_MS` (default 1000) fails k6. Tier 500 carries no threshold: it stays green whatever its p95 or refusals. Each run seeds new accounts (prefix from `Date.now()`). Only routes already on this branch.

**Never:** Change the `essai`, `charge` and `groupes` scenarios, their metrics or thresholds (stories 2.5, 3.6). Touch service code or `compose.yaml`. Measure a server over 50 members or a user in many servers (E08). Write the ADR (Winston). New k6 module or remote `jslib`.

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| Seed | Setup | fresh `compose` stack | 500 active accounts; 10 servers of 50 users (50s..50s+49), created by their first user, 5 channels each, 49 members joined by invite | unexpected status: `fail()`, setup aborts |
| E04-REQ-62 (OKR-1) | Tier 50 | 50 sockets, server 0, one send / 2 s / user for 60 s | each `message.created` in a channel of the user's server, not authored by the user, adds `now - t` to `latence_serveurs50`; threshold passes under 1 s | refused send counted in `envois_refuses_serveurs50`, threshold `count==0` |
| E04-REQ-62 | Threshold lowered | `P95_MAX_MS=1` | k6 exits non-zero; report `échoué`, tier 50 threshold `dépassé` | — |
| Tier 500 | Tier 500 | 500 sockets, 10 servers | latency in `latence_serveurs500`; p95 above 1 s keeps k6 green | refusals reported, not thresholded |
| E04-REQ-63 (OKR-1, OKR-2) | End of test | `summary.json`, `gateway` logs | report gives, per tier, p95, gap to 300 ms, sends, refusals, max `connections=` inside the tier window; plus DM and group p95 | no measure: `aucune mesure`, gap `non calculable`; no log line: says so |
| ADR trigger | End of test | tier 500 p95 > 300 ms | report line: trigger of the per-conversation delivery ADR reached | no tier 500 measure: `non calculable` |

</frozen-after-approval>

## Code Map

- `load/messagerie.js` -- `setup()` seeds 50 accounts, 25 DM pairs, 10 groups; returns `[{user_id, token, conversation_id, group_conversation_id}]`. Reuse `api`, `expect`, `verificationToken`, `openSocket` (ready on `presence.self`, calls `onFrame(message)` per `message.created`), `send(user, content)` (needs `{token, conversation_id}`), `stop`. `charge`/`groupes` map VU to `users[exec.scenario.iterationInTest]`.
- `load/run.sh` -- runs k6, reads `load/out/summary.json` with `jq`, greps `connections=N` in `gateway` logs, writes `docs/charge/<date>-<short>.md`, exits with k6's code (forced to 1 when connections < 50).
- `compose.load.yaml` -- `RATE_LOGIN_PER_IP_COUNT: "200"`: 500 logins exceed it.
- `services/core/src/servers.rs:38` -- `POST /servers {name}` → `201` `space` (`space_id`); `POST /servers/{id}/channels {name}` → `201` with `conversation_id`; `GET /servers/{id}/channels` → `{ layout, channels: [{conversation_id, ...}] }` (5 entries with « général »). Read only.
- `services/core/src/invites.rs:126` -- `POST /servers/{id}/invites {max_uses: 50, max_age_seconds: 3600}` → `201` with `code` (allowed values `MAX_USES`, `MAX_AGE_SECONDS`). `POST /invites/{code}/accept` → `201` (new member) or `200`. Read only.
- `services/core/src/conversations.rs` `message_json` -- frame has `conversation_id`, `author_id`, `content`; channel delivery reaches every member, author included. Read only.
- `services/gateway/src/lib.rs:55` -- logs `connections=N` every 10 s. Read only.

## Tasks & Acceptance

**Execution:**
- [x] `compose.load.yaml` -- `RATE_LOGIN_PER_IP_COUNT` to `"1000"`, comment says why -- 500 logins from one IP.
- [x] `load/messagerie.js` -- seed 450 more accounts and 10 servers; scenarios `serveurs50`, `serveurs500`; their metrics, tier-50 thresholds, window marks; new fields in `handleSummary`; header comment -- E04-REQ-62, E04-REQ-63.
- [x] `load/run.sh` -- per-tier connections from the tier window, report rows, ADR trigger line, verdict includes tier 50 -- E04-REQ-63, OKR-2.

**Acceptance Criteria:**
- WHEN the test ends, the k6 summary shall show per tier a send count near connected × 30 (rhythm check).
- WHEN the test ends, the report shall keep the DM and group p95 and their thresholds.
- WHEN tier 500 p95 is at or below 300 ms, the report shall say the ADR trigger is not reached.
- WHEN the verdict is computed, it shall be `réussi` only if DM, group and tier-50 thresholds hold, k6 exits 0 and tier-50 connections ≥ 50.

## Implementation Notes

- Files: `compose.load.yaml`, `load/messagerie.js`, `load/run.sh` (LF); report `docs/charge/2026-12-14-9ef379d.md`.
- Nominal run (`COMPOSE_PROJECT_NAME=messagerie-charge`): exit 0, `réussi`. DM p95 36 ms, groups 51 ms, tier 50 143 ms (71 050 measures, 1 450 sends), tier 500 953 ms (710 500 measures, 14 500 sends); 0 refusals; connections 50 and 500 inside each window. Sends = connected × 29, as in story 3.6: rhythm holds.
- ADR trigger reached: tier 500 p95 953 ms, above 300 ms. Per-conversation delivery ADR goes to Winston (story Boundaries).
- Threshold run (`P95_MAX_MS=1`): k6 exit 99, `échoué`, `Seuil serveurs (50)` `dépassé`; its report deleted as planned.
- `.env` copied from the main checkout (ignored). The `messagerie` stack was already crash-looping (`core`, `identity`, `media`) before the run; it was stopped, then restarted in that same state.

## Plan Change Log

## Review Triage Log

Pass 1 (lens `quick`): high 0, medium 0, low 4, false 3, maybe-false 0.

| Finding | Verdict | Route | Evidence / action |
|---|---|---|---|
| Tokens from `setup()` may expire (`iat + 900`) before tier 500 | false | reject | Nominal run: 0 refusals at tier 500 and 500 connections in the window; the tokens held. |
| `serverPhase` passes no `onError`: a socket error kills the VU silently | low | reject | Sends count (14 500 = 500 × 29) reveals a lost VU; a counter adds code for a case the run never met. |
| `send(...).then` has no rejection handler | false | reject | k6 `asyncRequest` resolves with `status` 0 on network errors; `!== 201` counts it as refused. |
| `serveurs500` `maxDuration: '3m'` may cut VUs during a slow ramp | low | reject | Run shows 29 sends per VU at tier 500: no VU cut. |
| Stdout prints `p95=null ms` without measures | low | reject | Same form as the existing DM and group lines; `run.sh` writes `aucune mesure`. |
| `date -d` and `%3N` are GNU-only | low | reject | Project runs on Linux; `run.sh` already needs a GNU userland. |
| No run evidence in the diff | false | reject | Runs done: report `docs/charge/2026-12-14-9ef379d.md`, threshold run exit 99. |

## Design Notes

**Seed** (end of `setup()`, after groups): accounts loop to `TOTAL_USERS = 500` (the existing 50 stay users 0..49, same DM and group seed). For server s in 0..9: creator `users[50s]` posts `/servers {name: 'charge-' + s}`, creates channels `salon-1`..`salon-4`, reads `GET /channels` for the 5 ids, creates one invite (`max_uses: 50`, `max_age_seconds: 3600`); each other member accepts, retrying on `404` like `requestFriendship` (profile copy lag), expecting `200/201`. Store `server_channels` (5 ids) on all 50. Setup returns it with the other fields. `setupTimeout` to `'900s'`.

**Scenarios** (same rhythm as `groupes`, one shared helper `serverPhase(me, metrics)` for both tiers is fine; leave `charge`/`groupes` code untouched):
- `serveurs50`: 50 VUs, `startTime: '180s'`, `maxDuration: '2m'`, user `users[iterationInTest]` (server 0).
- `serveurs500`: 500 VUs, `startTime: '270s'`, `maxDuration: '3m'`, user `users[iterationInTest]`.
- Send k-th message to `server_channels[(index + k) % 5]`. Receive when `server_channels.includes(message.conversation_id)` and author ≠ me.
- Metrics per tier N: `Trend latence_serveursN` (time), `Counter livraisons_serveursN`, `Counter envois_serveursN`, `Counter envois_refuses_serveursN`. Thresholds for 50 only: `p(95)<P95_MAX_MS`, `count>0`, `count==0`.
- Window marks: `Trend fenetre_serveursN` (not time) gets `Date.now()` when a socket is ready and when it closes; `handleSummary` exports its `min`/`max` as epoch ms.

**`handleSummary`**: keep existing keys; add `servers50_*` and `servers500_*`: `p95_ms`, `count`, `sends`, `refused_sends`, `window_start_ms`, `window_end_ms`; `servers50_threshold_ok`. Stdout gets two more lines.

**`run.sh`**: read `gateway` logs with `--timestamps`, keep `connections=` lines; per tier take the max whose timestamp (to epoch ms via `date -u -d`) lies in its window; empty window → no line. Keep the overall max as now. Report rows: tier 50 and tier 500 p95, gap, sends, refusals, connections; `Seuil serveurs (50)`; `Déclencheur de l'ADR (livraison par conversation)` : `atteint` when tier 500 p95 > 300, `non atteint`, or `non calculable`. Script line: four phases. Header comment: E02, E03, E04. `conn_ok` uses tier-50 connections.

**Line endings**: write LF.

## Verification

**Commands:**
- `node --check load/messagerie.js` -- parses (ES module syntax: or `docker run --rm -v "$PWD/load:/load:ro" grafana/k6:2.4.0 inspect /load/messagerie.js`: 5 scenarios).
- `bash -n load/run.sh` -- no syntax error.
- Stop the `messagerie` project containers (ids kept); `.env` copied from the main checkout (ignored).
- `COMPOSE_PROJECT_NAME=messagerie-charge load/run.sh` -- exit 0; new report in `docs/charge/` with both tiers, gaps, connections, ADR line; tier 50 threshold ok.
- `COMPOSE_PROJECT_NAME=messagerie-charge P95_MAX_MS=1 load/run.sh` -- non-zero exit, report `échoué`, tier 50 `dépassé`; delete that report.
- `COMPOSE_PROJECT_NAME=messagerie-charge docker compose -f compose.yaml -f compose.load.yaml down -v`, then restart the kept `messagerie` containers.
