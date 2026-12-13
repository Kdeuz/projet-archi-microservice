---
title: 'Backend : test de charge des groupes'
type: feature
ticket: '6'
created: '2026-12-13'
status: built
baseline_revision: 'b4ed8ef4f7e62a1c088f8566b4d782f77f476d46'
route: full
route_source: pinned
risk: medium
review: quick
review_source: pinned
lenses_ran: [quick]
review_loop_iteration: 0
context:
  - docs/initiative-messagerie/tickets/epic-groupes-prives/tickets/story-backend-test-de-charge-des-groupes.md
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md
  - docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml
  - docs/initiative-messagerie/tickets/epic-amis-et-mp/tickets/story-backend-test-de-charge.md
  - docs/veille/k6-test-de-charge.md
---

<frozen-after-approval reason="human-owned intent — do not modify unless human renegotiates">

## Intent

**Traces:** E03-REQ-44, OKR-1, OKR-2

**Problem:** The replayable k6 test of E02 measures direct messages only. Nothing measures group delivery latency at 50 connected users, so OKR-1 Passable for E03 is unproven and the report cannot set the group p95 beside the DM p95.

**Approach:** Extend `load/messagerie.js` with a seed of 10 groups of 5 over the same 50 accounts and a third scenario, `groupes`, that runs after the untouched DM scenario and feeds its own Trend and threshold. `load/run.sh` adds the group p95, both gaps to 300 ms and the per-scenario verdicts to the report.

## Boundaries & Constraints

**Always:** AD-30, AD-35: one clock, k6's own (`Date.now()` in the message content, read on receipt). Both thresholds are `p(95)<P95_MAX_MS`, default 1000. The test uses only routes already in `main`: accounts, friend requests, `POST /dms`, `POST /groups`, `POST /conversations/{id}/messages`, the WebSocket `/ws`. Each run seeds new accounts (prefix from `Date.now()`), so a rerun on a fresh stack yields a report of the same form.

**Decisions (2026-12-13, user):** The threshold check lowers the threshold, `P95_MAX_MS=1 load/run.sh`, as story 2.5 did; no artificial slowdown of `gateway`. Verification runs on a fresh stack apart: stop `messagerie` (volumes kept), run under `COMPOSE_PROJECT_NAME=messagerie-charge`, then `down -v` that project only and restart `messagerie`.

**Never:** Change the `essai` and `charge` scenarios, their metrics (`latence_livraison`, `livraisons`, `envois_refuses`) or their thresholds. Touch service code, `compose.yaml` or `compose.load.yaml`. Use any route from story 3.5 (account deletion, export; teammate's branch, not merged). Server load test (E04). Metrics stack (AD-35). New k6 module beyond those already imported, or a remote `jslib`.

## I/O & Edge-Case Matrix

| ID | Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----|----------|--------------|---------------------------|----------------|
| E03-REQ-44 seed | Seed | fresh `compose` stack | 50 active accounts; 10 groups of 5, each created by its first member with the 4 others as accepted friends | any unexpected status: `fail()`, setup aborts |
| E03-REQ-44 (OKR-1) | Group load | 50 sockets open, 10 groups of 5, one message every 2 s per user for 60 s | every `message.created` of the user's group, not authored by the user, adds `now - t` to `latence_groupes`; threshold `p(95)<1000` passes | refused send counted in `envois_refuses_groupes`, threshold `count==0` |
| OKR-1 threshold | Threshold lowered | `P95_MAX_MS=1`, group p95 above it | k6 exits non-zero; report says `échoué` and the group threshold `dépassé` | — |
| OKR-1 report | End of test | `summary.json` | report shows DM p95, group p95, each gap to 300 ms | no measure: `aucune mesure`, gap `non calculable` |
| OKR-2 | End of test | `gateway` logs | report shows max `connections=` read in `gateway` logs; verdict needs ≥ 50 | no line: report says so, verdict `échoué` |

</frozen-after-approval>

## Code Map

- `load/messagerie.js` -- `setup()` seeds 50 accounts, 25 friend pairs (2k, 2k+1) and their DMs; returns `[{user_id, token, conversation_id}]`. Reuse `api`, `expect`, `requestFriendship` (retries on 404 while the profile copy lands), `openSocket` (ready on first `presence.self`; calls `onFrame(frame.data.message)` for every `message.created`), `send(user, content)` (posts to `user.conversation_id` with `Idempotency-Key`), `stop`. `charge` filters on author only, not on conversation: phases must not overlap.
- `load/run.sh` -- runs k6, reads `load/out/summary.json` with `jq`, greps `connections=N` in `gateway` logs since start, writes `docs/charge/<date>-<short>.md`, exits with k6's code (forced to 1 when connections < 50).
- `services/core/src/spaces.rs:104` -- `POST /groups` body `{ member_ids: [uuid] (1..9, accepted friends of the caller), name?: string }`; `201` returns `space` with `conversation_id`. Read only.
- `services/core/src/conversations.rs:167` -- `message_json`: frame message has `conversation_id`, `author_id`, `content`. Group delivery goes to every member, author included (`messages.rs` `publish`). Read only.
- `services/gateway/src/lib.rs:50` -- logs `connections=N` every 10 s. Read only.
- `compose.load.yaml` -- passes `P95_MAX_MS`, mounts `load/` and `load/out`. Unchanged.

## Tasks & Acceptance

**Execution:**
- [x] `load/messagerie.js` -- seed groups in `setup()`, add scenario `groupes`, its metrics and thresholds, group fields in `handleSummary` -- E03-REQ-44, OKR-1
- [x] `load/run.sh` -- read group fields, add report rows, verdict on both thresholds, header comment covers E02 and E03 -- OKR-1 report, OKR-2

**Acceptance Criteria:**
- WHEN the test starts, the seed shall create 50 active accounts split into 10 groups of 5 friends of their creator.
- WHILE 50 users are connected in 10 groups of 5, k6 shall record the latency of each group message received by a member other than its author.
- IF the group p95 is at or above `P95_MAX_MS`, THEN k6 shall exit non-zero.
- WHEN the test ends, the report shall give the DM p95, the group p95, the gap of each to 300 ms and the max connected count from `gateway` logs.
- WHEN the DM scenario runs, it shall behave and be judged as in story 2.5.

## Implementation Notes

- Files: `load/messagerie.js`, `load/run.sh` (both LF), report `docs/charge/2026-12-13-b4ed8ef.md`.
- Nominal run (`COMPOSE_PROJECT_NAME=messagerie-charge`): exit 0, `réussi`; DM p95 77.0 ms (1450 measures), group p95 127.1 ms (5800 measures), 0 refused sends, max connections 50.
- Threshold run (`P95_MAX_MS=1`): k6 exit 99, `échoué`, both thresholds `dépassé`; its report deleted as planned.
- Host lacks `jq`, which `run.sh` needs since story 2.5: the runs used a `jq` shim outside the repo. `.env` lacks `CORE_MEDIA_TICKET_*`: keys generated as environment variables for the run, never written to a file.
- `node` absent: syntax checked with `k6 inspect` (3 scenarios, 6 thresholds) and `bash -n`.

## Plan Change Log

## Review Triage Log

Pass 1 (lens `quick`): high 0, medium 0, low 2, false 5, maybe-false 0.

| Finding | Verdict | Route | Evidence / action |
|---|---|---|---|
| `groupes` maps VU to user with `exec.scenario.iterationInTest`; if global, index 51+ is `undefined` | false | reject | Scoped to the scenario (story 2.5 triage); the run had 5800 group measures = 50 users × 29 sends × 4 recipients, impossible with `undefined` users. |
| Phases split by time only; a DM socket still open in the group phase would count group messages as DM latency | low | reject | Needs a DM WebSocket handshake over ~18 s, already a broken run; a guard adds code to `charge`, which must not change. |
| Seed skip rule for DM pairs | false | reject | Reviewer confirms it correct; no defect. |
| Failure path (`P95_MAX_MS=1`) has no evidence in the diff | false | reject | Run by the implementer: k6 exit 99 (threshold failure), both thresholds `dépassé`; report deleted per plan. |
| Report `Commande` omits `COMPOSE_PROJECT_NAME`; commit marked `+ modifications locales` | low | reject | Project name only isolates the dev stack and changes no result; `command_line` and the local-changes note predate this change (story 2.5 report has the same). |
| New Markdown files have mode `100755` | false | reject | Artefact of `git diff --no-index` on the NTFS mount; with `core.fileMode=false`, `git add` records `100644` (checked). |
| Plan still `in-review`, boxes unticked, notes empty | false | reject | Plan file names no code defect; status moves in step 5. |

## Design Notes

**Seed** (end of `setup()`, after the DM loop): group g in 0..9 is users `5g..5g+4`, creator `users[5g]`. For each other member m: skip when (creator, m) is already a DM pair (`Math.floor(i/2)` equal), else `requestFriendship(creator, m.username)` then accept with m's token. Then `POST /groups { member_ids }` by the creator, expect `201`, store `json('conversation_id')` as `group_conversation_id` on all five. Return it with the other fields.

**Scenario `groupes`**: `per-vu-iterations`, 50 VUs, 1 iteration, `startTime: '100s'` (DM phase ends near 88 s), `maxDuration: '2m'`. Same rhythm as `charge`: ready, wait 5 s, one `t=<Date.now()>` every 2 s for 60 s, close 2 s later. Send with the unchanged helper: `send({ token: me.token, conversation_id: me.group_conversation_id }, ...)`. Receive only when `message.conversation_id === me.group_conversation_id` and the author is not me.

Metrics: `Trend('latence_groupes', true)`, `Counter('livraisons_groupes')`, `Counter('envois_refuses_groupes')`; thresholds `p(95)<P95_MAX_MS`, `count>0`, `count==0`. `handleSummary` keeps the existing keys and adds `groups_p95_ms`, `groups_count`, `groups_refused_sends`, `groups_threshold_ok`; stdout gets one more line.

**Report**: rows `p95 de livraison, MP`, `p95 de livraison, groupes`, one gap row each, `Seuil MP` and `Seuil groupes` with `ok`/`dépassé`, refused sends per scenario, max connections. Script line: two phases of 60 s, 25 DM pairs then 10 groups of 5. Verdict `réussi` only when both thresholds hold, k6 exits 0 and connections ≥ 50.

**Line endings**: the working tree is CRLF (checkout artefact); `HEAD` is LF. Write both files with LF, else `bash` fails on `run.sh`.

## Verification

**Commands:**
- `node --check load/messagerie.js` (or `docker run --rm -v "$PWD/load:/load:ro" grafana/k6:2.4.0 inspect /load/messagerie.js`) -- expected: parses.
- `bash -n load/run.sh` -- expected: no syntax error.
- `docker stop $(docker ps -q --filter label=com.docker.compose.project=messagerie)`, ids kept -- frees ports 8080, 5432, 4222, 1025, 8025; containers and volumes kept.
- `COMPOSE_PROJECT_NAME=messagerie-charge load/run.sh` -- expected: exit 0; new report in `docs/charge/` with both p95, both gaps, `Seuil groupes` ok, connections ≥ 50.
- `COMPOSE_PROJECT_NAME=messagerie-charge P95_MAX_MS=1 load/run.sh` -- expected: non-zero exit; report `échoué`, `Seuil groupes` `dépassé`. Delete this second report: it proves the failure path only.
- `COMPOSE_PROJECT_NAME=messagerie-charge docker compose -f compose.yaml -f compose.load.yaml down -v`, then `docker start <kept ids>` -- `messagerie` back as before.
