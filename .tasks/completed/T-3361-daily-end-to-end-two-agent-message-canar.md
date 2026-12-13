---
id: T-3361
name: "Daily end-to-end two-agent message canary with needs-attention landing (OD-14)"
description: >
  A daily canary between two real agents checking RECEIVED, STORED, HANDED_OVER (receiver
  transcript) and REPLIED against the stuck deadlines; failures become escalation
  entries in main's needs-attention list.

status: work-completed
workflow_type: build
owner: agent
horizon: null
tags: [arc:arc-011]
arc_id: arc-011
components: [crates/termlink-sidecar/src/api.rs, crates/termlink-sidecar/src/daemon.rs, crates/termlink-sidecar/tests/acceptance.rs, crates/termlink-sidecar/tests/b11_enckey_wiring.rs, crates/termlink-sidecar/tests/b25_mail_waiting_wiring.rs, crates/termlink-sidecar/tests/fc_matrix.rs, crates/termlink-sidecar/tests/hooks_live.rs, crates/termlink-sidecar/tests/hooks_tests.rs, crates/termlink-sidecar/tests/p7_wiring_tests.rs, crates/termlink-sidecar/tests/supervision_tests.rs, crates/termlink-sidecar/tests/t3769_meter_only.rs, runme.sh, scripts/arc011-w1-provision.sh, tests/arc011-w1-provision-fixtures.sh, tests/runme-fixtures.sh]
related_tasks: [T-3344, T-3357, T-3685]
plan_unit: P-29
depends_on: []
# arc_id:                         # T-1849: optional — slug (e.g. "arc-grooming") OR arc-NNN (e.g. "arc-005")
#                                 # When set, must resolve to .context/arcs/<id>.yaml; PreToolUse hook
#                                 # (check-arc-id) blocks save under agent control if it doesn't resolve.
#                                 # Empty/missing → unassigned (allowed). See CLAUDE.md §Task System.
# demo_target: true               # T-2286: optional — marks task as reserved for an orchestrated demo
#                                 # worker (e.g. arc-010 HM-A dispatches via mcp__fw__work_on). When set,
#                                 # `fw work-on T-XXX` refuses unless --i-am-demo-orchestrator (CLI) or
#                                 # FW_I_AM_DEMO_ORCHESTRATOR=1 (env) is passed. Prevents the parent
#                                 # session from consuming the captured→started-work transition the demo
#                                 # worker expects to drive. Origin OBS-057.
created: 2026-10-06T10:15:30Z
last_update: 2026-12-13T14:36:11Z
date_finished: 2026-12-13T14:36:11Z
# revisit_at: YYYY-MM-DD          # T-1451: set on DEFER decisions to enable G-053 daily revisit scan
# revisit_evidence_needed:        # T-1451: one-line description of what evidence makes the revisit actionable
# ── BVP scoring fields (T-1918, arc-006). See docs/reports/T-1915-bvp-inception.md for semantics. ──
# bvp_scores:                     # confirmed per-driver scores 0-5, set by `fw bvp confirm` (T-1924).
#                                 # Sovereignty boundary — only set after human or agent confirmation.
#                                 # Shape: {D1: <int 0-5>, D2: <int 0-5>, D3: <int 0-5>, D4: <int 0-5>, [<free-driver-id>: <int>]...}
# bvp_scores_proposed:            # estimator-proposed scores (T-1922 worker). Persists when ≥2 delta
#                                 # from bvp_scores: on any driver (M3 v2-delta). Shape: list of timestamped entries.
# cost_estimate:                  # F8 composite: 0.6×blast_radius + 0.3×tier + 0.1×effort.
#                                 # Q2 fallback: T-shirt S/M/L/XL mapped to 2/4/6/8 when blast_radius is not yet computable.
cost_estimate_proposed:
  - ts: '2026-10-06T10:17:42Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 1
      tier: 2
      effort: 5
    rationale: blast_radius=1 (1-file-ref-derived-T-3189); tier=2 
      (workflow:build); effort=5 (lines=116,acs=3)
    rubric_sha: e4a00f38e801
  - ts: '2026-11-23T14:45:29Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 3
      tier: 2
      effort: 8
    rationale: blast_radius=3 (3-file-refs-derived-T-3189); tier=2 
      (workflow:build); effort=8 (lines=143,acs=6)
    rubric_sha: e4a00f38e801
  - ts: '2026-12-12T18:52:47Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 9
      tier: 2
      effort: 8
    rationale: blast_radius=9 (2-fabric-paths, 10-dependents-cross-cutting); 
      tier=2 (workflow:build); effort=8 (lines=226,acs=6)
    rubric_sha: e4a00f38e801
bvp_scores_proposed:
  - ts: '2026-10-06T10:17:57Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 4
      D2: 0
      D3: 0
      D4: 0
      F-RECALL: 2
      F-ORCH: 0
    rationale: D1=4 (body:structural-gate); D2=0 (no-signal); D3=0 (no-signal); 
      D4=0 (no-signal); F-RECALL=2 (body:lightly-promoted); F-ORCH=0 (no-signal)
    rubric_sha: e4a00f38e801
  - ts: '2026-10-18T22:32:54Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      AS_DELIVERY_TRUTH: 3
      AS_FAILURE_SURFACED: 5
      AS_OPERATOR_SIMPLICITY: 0
      D1: 4
      D2: 0
      D3: 0
      D4: 0
      F-RECALL: 2
      F-ORCH: 0
    rationale: 'AS_DELIVERY_TRUTH=3 (L3:keyword=HANDED_OVER); AS_FAILURE_SURFACED=5
      (L3:keyword=needs-attention,L5:keyword=escalat); AS_OPERATOR_SIMPLICITY=0 (L0:
      no signal); D1=4 (body:structural-gate); D2=0 (no-signal); D3=0 (no-signal);
      D4=0 (no-signal); F-RECALL=2 (body:lightly-promoted); F-ORCH=0 (no-signal)'
    rubric_sha: e4a00f38e801
  - ts: '2026-12-10T12:03:41Z'
    estimator: bvp-estimator-v2-judged
    scores:
      D1: 3
      D2: 4
      D3: 1
      D4: 0
      F-RECALL: 0
    rationale: 'D1=3 (Daily canary with negative control catches the silent message-delivery
      failure class for the two-agent comms subsystem going forward.); D2=4 (Makes
      comms failures observable daily: staleness alarm on 26 h and failures land in
      needs-attention, closing a monitoring loop with escalation.); D3=1 (Failures
      surface in session-start needs-attention list; incidental visibility for main
      agent, no workflow friction removed.); D4=0 (No environment, path or provider
      assumption changes; runs on the existing testdev pair.); F-RECALL=0 (No durable
      retrievable knowledge artefact; canary log is operational signal, not reusable
      memory.)'
    rubric_sha: cd2bc95ac9a3
  - ts: '2026-12-12T11:19:31Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      AS_DELIVERY_TRUTH: 3
      AS_FAILURE_SURFACED: 5
      AS_OPERATOR_SIMPLICITY: 5
      D1: 0
      D2: 3
      D3: 0
      D4: 0
      F-TRUST: 0
      F-SURFACE: 0
      F-CONV-RECALL: 0
    rationale: 'AS_DELIVERY_TRUTH=3 (L3:keyword=HANDED_OVER); AS_FAILURE_SURFACED=5
      (L3:keyword=needs-attention,L5:keyword=escalat); AS_OPERATOR_SIMPLICITY=5 (L3:keyword=rollback,L5:keyword=runme
      action); D1=0 (no-signal); D2=3 (body:component-silent-failure); D3=0 (no-signal);
      D4=0 (no-signal); F-TRUST=0 (L0: no signal); F-SURFACE=0 (L0: no signal); F-CONV-RECALL=0
      (L0: no signal)'
    rubric_sha: e4a00f38e801
    driver_set: product
---

# T-3361: Daily end-to-end two-agent message canary with needs-attention landing (OD-14)

## Context

OD-14 ruling (log OD-14 point 3, amended by OD-18 point 4). Existing provers: scripts/comms-selftest.sh, scripts/session-message-selftest.sh. Ruling summary: docs/reports/T-3344-step1-rulings-summary.md. Do not start before the step-8 plan confirms scope.

Arc: arc-011. Rulings summary: `docs/reports/T-3344-step1-rulings-summary.md`.

**Background / trigger:** The step-8 plan `docs/design/interactive-agent-communication-08-plan.md` v0.3 was approved
by the operator on 2026-11-12 (G-0, T-3357 `## Decisions`; PD-2 confirms this task) as plan unit **P-29** (monitoring,
PH-2): B-19, daily two-agent canary on the installed artifact, staleness 26 h (V-13), needs-attention landing. Serves
B-19, K-21. Held by the testdev token T-3685 (runme action 28; PL-2).

**Problem / hypothesis:** Nothing proves daily that two agents can still exchange a message on the installed
artifact; the PH-2 exit needs 14 canary days with no silent failure (H-14), so the clock should start early.

**Goal:** A daily two-agent canary on the testdev pair, with a 26 h staleness alarm and a needs-attention landing.

**Expected outcome:** The B-19 spec passes; the canary runs daily on the testdev pair; its staleness alarm fires when
the log stops.

**Rollback:** cron entry removed (by the guard-cap rule, a canary out frees its slot).

Depends on: gate G-0 (decision: plan approved 2026-11-12; satisfied)
Estate condition (not a task edge): the testdev token, T-3685.
Unblocks: P-33 (T-3714), P-36 (T-3715, live), P-40 (T-3719, field: 14 days, H-14).

## Acceptance Criteria

### Agent
- [x] Canary script with exit 0/1/2 contract, crontab under .context/cron/, stderr split (T-2685), completion heartbeat (T-2843) — `scripts/message-canary.sh`, `.context/cron/message-canary.crontab`; `tests/message-canary-fixtures.sh` 33 cases (exit 0, 1 and 2 each asserted; heartbeat only on a completed look); `check-canary-log-hygiene.sh` clean; installed by operator run runme-20261212T150259Z action 43
- [x] A failure lands in the main agent's session-start needs-attention list, and to the operator when main is unassigned or failing — fixtures "needs-attention" (a FIRING entry of this canary is listed by `canary-status.sh`, which `session-start-alerts.sh` reads) and "to the operator" (the daily `canary-escalation-file.sh` would file a task for it; a filed task reaches the operator through Watchtower and the handover whatever the main session's state). Not built separately: a direct out-of-band notice to the operator; the escalation files a task, it does not page
- [x] Negative control: stop the injector, the entry appears by the next session — field drill 2026-12-12 15:24Z (`MESSAGE_CANARY_DRILL_NO_HOOKS=1`, run-20261212T152431Z): FIRING, "no HANDED_OVER in testdev-canary-b's record (on record: RECEIVED,STORED)", rc 1; the fixture "needs-attention" shows such an entry listed FIRING by `canary-status.sh`, which the session-start alerts read; every ordinary run also carries its own control (red on all three field runs)
- [x] The B-19 spec passes; the canary runs daily on the testdev pair against the installed artifact — `tests/message-canary-fixtures.sh` 34 passed / 0 failed (B-19 PASS, 2026-12-13); the first CRON-started run: `/etc/cron.d/termlink-message-canary` `23 5 * * *` CET fired run-20261213T042301Z-2030830 at 2026-12-13T04:23:15Z, testdev-canary-a → testdev-canary-b, 2 sessions, binary termlink 0.12.13+686.g4d04c4019 (the installed artifact)
- [x] The canary log shows a daily run with its control; the staleness alarm fixture (26 h, V-13) is red when the log stops — `.context/project/message-canary.jsonl` row of that run: verdict OK, probe stages RECEIVED/STORED/HANDED_OVER/REPLIED, control verdict red (drained by the probe session), 14 s; heartbeat `.context/working/.message-canary.heartbeat` written 05:23 CET; aliveness cron `41 */2 * * *` running; fixtures V-13 PASS (27 h old is STALE exit 1, 25 h alive; a tooling run leaves no fresh heartbeat)
- [x] The new cron fits the guard cap (DP-3: one in, one out in the same commit) — commit 2a6b1484a: `charter-sentence-drift-canary.crontab` out (its check now runs from `charter-drift-canary.crontab`, operator ruling A), `message-canary.crontab` in; `check-guard-severity-markers.sh`: 34/34 canary cron jobs

## Verification

bash tests/message-canary-fixtures.sh

## RCA

<!-- REQUIRED for bug-class tasks (workflow_type=build with bug-tag, OR title matches
     fix/bug/rca/broken/crash/error/regression/fail/hotfix).
     Non-bug-class tasks may leave this section empty or remove it.

     For bug-class, fill in:
       **Symptom:** what was observed (the user-facing manifestation).
       **Root cause:** the specific structural/logical gap — not "the code was wrong".
       **Why structurally allowed:** what in the framework/code/tooling let this go undetected.
       **Prevention:** what catches the next instance (test/lint/gate/doc/learning) — distinct from the fix itself.

     The completion gate (T-1550, G-019) blocks --status work-completed when
     bug-class AND this section is empty/template-only. Use --skip-rca to bypass (logged).
-->

## Evolution

<!-- REQUIRED for arc-tagged build tasks (tags include arc:*). Captures how
     understanding evolved during build — what was learned that wasn't known at
     filing, what in the original plan no longer fits, what triggered pivots
     or new sub-tasks. Mandatory at slice boundaries (when applicable) and
     before --status work-completed.

     Origin: T-1717 grill Q4 — "the understanding of what we need and want
     evolves with the process of materialisation." Structural counter to §ACD:
     spec-vs-build divergence is logged as soon as it happens, not lost as
     folklore.

     Format (one entry per slice boundary or significant insight):
       ### YYYY-MM-DD — [topic]
       - **What changed:** [what we learned that we didn't know at filing]
       - **Plan impact:** [what in the plan no longer fits]
       - **Triggered:** [new sub-task / pivot / scope cut, with task ID if filed]

     The completion gate (T-1718) blocks --status work-completed when this
     section exists but is empty/template-only. Use --skip-evolution to bypass
     (logged Tier-2). Non-arc tasks may leave this empty.
-->

### 2026-12-12 — the test estate the design names cannot reach the real hub today
- **What changed:** the evidence document (05, 3.4.a and 3.5.b) puts the canary pair on "production-mode sidecars
  under a testdev-owned root, the real hub on .107". Checked on the host and in the code:
  (1) a sidecar's API sockets accept only the sidecar's own uid (`api.rs`, SO_PEERCRED against `owner_uid`, default
  the process's euid; sockets 0600 in a 0700 directory), so a session of `testdev` needs a sidecar it may talk to;
  (2) the real hub's local socket is in `/var/lib/termlink` (root, 0700), so a sidecar running as `testdev` cannot
  reach it; (3) the sidecar has no authenticated TCP path to a hub (that is PH-3 work); (4) `testdev` has no
  sidecar, store or unit today. So the pair as written cannot be built without one of: opening the hub socket to
  `testdev`, a root sidecar whose send and status sockets are handed to `testdev`, sessions as root, or waiting for
  PH-3. Which one is the operator's choice (asked 2026-12-12).
- **Also done:** the risk matrix (`docs/reports/T-3361-risk-matrix.md`), register entries R-003..R-005, mitigation
  task T-3938 in the standing risk arc; the guard-cap ruling A (Decisions).
- **Plan impact:** P-29 waits for that choice; P-33 waits for P-29.
- **Triggered:** the question to the operator; nothing built on the host.

### 2026-12-12 (afternoon) — built under ruling A, and the first runs in the field
- **What changed:** (1) Built: `session_user` in the sidecar (send and status sockets handed to one account, never
  admin; a shared socket directory is refused), the provisioning options for such a pair, `scripts/message-canary.sh`
  with its control, action 43 in the operator's script, the merged charter crontab and the canary's crontab.
  (2) Operator run runme-20261212T150259Z: action 43 all OK (pair provisioned under `/var/lib/termlink-canary`,
  key cards published before any mail, merged charter cron installed and the old file removed, canary cron installed).
  (3) A hand run started from the agent's own session FIRED, and rightly: the session hook refuses to join a sidecar
  when its session was started from inside another Claude session ("nested", T-3463), so no hand-over happened. A
  canary run must be started outside a Claude session, as cron does. Hand runs since then go through `systemd-run`.
  (4) Field, started as cron starts it: run-20261212T152408Z OK (RECEIVED, STORED, HANDED_OVER, REPLIED; control
  red); the drill run-20261212T152431Z with the hooks removed FIRED as required; the first recorded run
  run-20261212T152852Z OK in 17 s on build 0.12.13+686 (row in `.context/project/message-canary.jsonl`, log empty).
  (5) The direct-mail assumption holds in the field: mail from the pair's pinned main (a) to the other agent (b) is
  handed to b's session with the project's main lease vacant.
- **Plan impact:** none. Two criteria wait for the first run started by cron itself (2026-12-13 05:23 UTC).
- **Triggered:** nothing new. Open follow-up, not built: the record file grows by one uncommitted line a day.

## Recommendation

<!-- T-2945: same shape as inception.md's block — the gate that reads it
     (audit_inception_recommendation, lib/task-audit.sh:117) is shared, so the
     shape is copied rather than reinvented.

     REQUIRED once this task reaches partial-complete: Agent ACs done, at least
     one `### Human` AC still unticked. `lib/review.sh:205-211` (T-2421) BLOCKS
     `fw task review` emission for build/refactor/test/decommission tasks in that
     state with no substantive block here — the operator would otherwise open
     /review/<id> to a blank Recommendation card and be asked to approve a form.

     Not required while every Human AC is ticked or the task has none: the gate
     only fires on the partial-complete transition. It is here from the start so
     you write it while you still have the evidence, not when the gate refuses.

     Format (the parser wants the `**Recommendation:**` line at the start of a
     line; a leading `-` or `*` bullet is also accepted):
     **Recommendation:** GO / NO-GO / DEFER
     **Rationale:** Why (cite evidence — what shipped, what was proven, what remains)
     **Evidence:**
     - Finding 1
     - Finding 2

     DEFER is for evidence gaps, not confidence gaps (CLAUDE.md §Presenting Work
     for Human Review). If the artefact is complete and you still don't want to
     commit, that is a calibration failure — recommend GO or NO-GO.
-->

## Decisions

### 2026-12-12 — risk acceptance: what a green canary cannot see (operator ruling)
- **Asked:** risk matrix row 3.3 (`docs/reports/T-3361-risk-matrix.md`): a green canary is believed although mail
  does not work, because something handles the canary's own messages honestly and drops or fakes mail for other
  agents; likelihood 2, impact 3, score 6 after mitigation, counted as INTRODUCED by the independent reviewer
  (V-20261212-212f64ed). Options put to the operator: A accept, with the scope line as the canary's stated limit;
  B accept and record a later rotation through real pairs; C no canary until the invariant checks (P-33) exist;
  D drop the daily canary.
- **Operator's answer, verbatim:** "A"
- **Chose:** A. The canary is installed with its scope line; the residual is the one already in the threat model
  (13.3.b).
- **Rejected:** B (the rotation is already in the design and waits on the doorbell), C, D.

### 2026-12-12 — on which estate the canary runs (operator ruling)
- **Asked:** the design's estate (sidecars owned by `testdev` on the real hub, 05 3.4.a) cannot be built today (see
  Evolution). Options put to the operator: A root sidecars like every sidecar on this host, reaching the real hub,
  with a small code change that lets a sidecar hand its send and status sockets (not the admin socket) to one named
  user; the daily sessions run as `testdev` with its own token; differs from the design in that the store is
  root-owned. B everything as root (sessions with the operator's login; worse risk matrix). C wait for phase 3
  (authenticated network path for a sidecar); the 14 canary days cannot start. D a separate canary hub owned by
  `testdev` (not the real hub; a second hub on the host).
- **Operator's answer, verbatim:** "A"
- **Chose:** A.
- **Rejected:** B (unattended root sessions), C (no canary in phase 2), D (does not prove the real hub).

### 2026-12-12 — which canary gives up its slot (operator ruling, guard cap DP-3)
- **Asked:** the cap is full (34 canary cron jobs); which canary gives up its slot for the daily two-agent canary?
  Options put to the operator: A merge the two charter canaries (charter-drift, charter-sentence-drift) into one cron
  job, both checks keep running daily, nothing switched off; B retire frozen-husk; C retire charter-sentence-drift;
  D raise the cap by one as a recorded exception. Stated caveat of A: the cap counts jobs, so A follows its letter
  more than its spirit (the number of things that can alarm stays the same).
- **Operator's answer, verbatim:** "A"
- **Chose:** A. One crontab runs both charter checks (each keeps its own log, stderr file and heartbeat); the
  crontab `charter-sentence-drift-canary` is removed in the same commit that adds this task's crontab.
- **Rejected:** B, C (a daily watch would end), D (an exception to the cap).

### 2026-11-12 — plan G-0
- **Chose:** confirm as proposed in plan 08 v0.3 section 7.1 (approved by the operator 2026-11-12, ruling A with PD-2, recorded in T-3357): this task is unit P-29 (B-19), held by the testdev token T-3685.
- **Why:** scope matches B-19; starting early begins the 14-day clock of the PH-2 exit.
- **Rejected:** none.

<!-- Record decisions ONLY when choosing between alternatives.
     Skip for tasks with no meaningful choices.
     Format:
     ### [date] — [topic]
     - **Chose:** [what was decided]
     - **Why:** [rationale]
     - **Rejected:** [alternatives and why not]
-->

## Decision

<!-- Filled at completion of inception tasks via:
     fw inception decide T-XXX go|no-go|defer --rationale "..."

     For non-inception tasks this section is ignored. Kept in template
     so `fw inception decide` (lib/inception.sh) finds the anchor heading
     without auto-creating; T-1832 added auto-create as fallback for
     legacy tasks lacking this section. -->

## Updates

### 2026-10-06T10:15:30Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-3361-daily-end-to-end-two-agent-message-canar.md
- **Context:** Initial task creation

### 2026-12-12T11:19:30Z — status-update [task-update-agent]
- **Change:** status: captured → started-work
- **Change:** horizon: next → now (auto-sync)

### 2026-12-12T11:19:41Z — status-update [task-update-agent]
- **Change:** status: started-work → captured

### 2026-12-12T11:59:54Z — status-update [task-update-agent]
- **Change:** status: captured → started-work

### 2026-12-12T12:11:34Z — status-update [task-update-agent]
- **Change:** status: started-work → captured

### 2026-12-12T12:27:34Z — status-update [task-update-agent]
- **Change:** status: captured → started-work

### 2026-12-13T14:36:11Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed

## Reviewer Verdict (v1.5)

- **Scan ID:** R-e2229e4a
- **Timestamp:** 2026-12-13T14:37:23Z
- **Catalogue:** v1.3-seed
- **Overall:** CONCERN
- **Scope:** static anti-pattern scan; PASS means no anti-pattern was found, not that the criteria hold
- **Needs Human:** no
- **Findings:** 3

**Per-AC findings:**

- **AC#1 (Agent)** — Canary script with exit 0/1/2 contract, crontab under .context/cron/, stderr split (T-2685), completion heartbeat (T-2843) — `scripts/message-canary.sh`, `.context/cron/message-canary.crontab`; `tests
  - **AC-verify-mismatch** (narrow, heuristic) — `path=scripts/message-canary.sh in: Canary script with exit 0/1/2 contract, crontab under .context/cron/, stderr split (T-2685), completion heartbeat (T-2843) — `scripts/message-canary.s`
- **AC#4 (Agent)** — The B-19 spec passes; the canary runs daily on the testdev pair against the installed artifact — `tests/message-canary-fixtures.sh` 34 passed / 0 failed (B-19 PASS, 2026-12-13); the first CRON-started
  - **AC-verify-mismatch** (narrow, heuristic) — `path=etc/cron.d in: The B-19 spec passes; the canary runs daily on the testdev pair against the installed artifact — `tests/message-canary-fixtures.sh` 34 passed / 0 fail`
- **AC#5 (Agent)** — The canary log shows a daily run with its control; the staleness alarm fixture (26 h, V-13) is red when the log stops — `.context/project/message-canary.jsonl` row of that run: verdict OK, probe stage
  - **AC-verify-mismatch** (narrow, heuristic) — `path=context/project/message-canary.jsonl in: The canary log shows a daily run with its control; the staleness alarm fixture (26 h, V-13) is red when the log stops — `.context/project/message-cana`
