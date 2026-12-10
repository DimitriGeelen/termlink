---
id: T-3359
name: "Role 'main': readiness-gated fenced lease at the home hub (OD-18)"
description: >
  Implement the operator's OD-18 ruling for the 'main' role: a readiness-gated lease
  with a durable generation, quiet period and cooldown, operator pin, vacancy to the
  operator, visible holder and audited override.

status: work-completed
workflow_type: build
owner: agent
horizon: null
tags: [arc:arc-011]
arc_id: arc-011
components: [crates/termlink-session/src/main_lease.rs, crates/termlink-sidecar/src/api.rs, crates/termlink-sidecar/src/daemon.rs, crates/termlink-sidecar/src/election.rs, crates/termlink-sidecar/src/forward.rs, crates/termlink-sidecar/src/lease.rs, crates/termlink-sidecar/src/lib.rs, crates/termlink-sidecar/tests/t3359_election.rs, runme.sh, scripts/arc011-plan-status.py, scripts/session-start-alerts.sh, tests/runme-fixtures.sh]
related_tasks: [T-3344, T-3357, T-3654, T-3694, T-3730]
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
created: 2026-10-06T10:14:53Z
last_update: 2026-12-10T17:16:15Z
date_finished: 2026-12-10T17:16:15Z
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
  - ts: '2026-10-06T10:17:41Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius:
      tier: 2
      effort: 7
    rationale: blast_radius=? (no-components-UNMEASURED-not-zero); tier=2 
      (workflow:build); effort=7 (lines=118,acs=5)
    rubric_sha: e4a00f38e801
bvp_scores_proposed:
  - ts: '2026-10-06T10:17:56Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 4
      D2: 0
      D3: 0
      D4: 3
      F-RECALL: 2
      F-ORCH: 0
    rationale: D1=4 (body:structural-gate); D2=0 (no-signal); D3=0 (no-signal); 
      D4=3 (body:portability-abstraction); F-RECALL=2 (body:lightly-promoted); 
      F-ORCH=0 (no-signal)
    rubric_sha: e4a00f38e801
  - ts: '2026-10-18T22:32:52Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      AS_DELIVERY_TRUTH: 0
      AS_FAILURE_SURFACED: 0
      AS_OPERATOR_SIMPLICITY: 0
      D1: 4
      D2: 0
      D3: 0
      D4: 3
      F-RECALL: 2
      F-ORCH: 0
    rationale: 'AS_DELIVERY_TRUTH=0 (L0: no signal); AS_FAILURE_SURFACED=0 (L0: no
      signal); AS_OPERATOR_SIMPLICITY=0 (L0: no signal); D1=4 (body:structural-gate);
      D2=0 (no-signal); D3=0 (no-signal); D4=3 (body:portability-abstraction); F-RECALL=2
      (body:lightly-promoted); F-ORCH=0 (no-signal)'
    rubric_sha: e4a00f38e801
  - ts: '2026-12-10T16:00:38Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      AS_DELIVERY_TRUTH: 3
      AS_FAILURE_SURFACED: 3
      AS_OPERATOR_SIMPLICITY: 0
      D1: 0
      D2: 0
      D3: 0
      D4: 3
      F-TRUST: 0
      F-SURFACE: 0
      F-CONV-RECALL: 0
    rationale: 'AS_DELIVERY_TRUTH=3 (L3:path=crates/termlink-sidecar/src/*.rs~crates/termlink-sidecar/src/book.rs);
      AS_FAILURE_SURFACED=3 (L1:keyword=message loss,L3:keyword=needs-attention);
      AS_OPERATOR_SIMPLICITY=0 (L0: no signal); D1=0 (no-signal); D2=0 (no-signal);
      D3=0 (no-signal); D4=3 (body:portability-abstraction); F-TRUST=0 (L0: no signal);
      F-SURFACE=0 (L0: no signal); F-CONV-RECALL=0 (L0: no signal)'
    rubric_sha: e4a00f38e801
    driver_set: product
---

# T-3359: Role 'main': readiness-gated fenced lease at the home hub (OD-18)

## Context

**Background / trigger:** The operator ruled on 2026-10-06 (OD-18, requirement R-67.a) that a project has one main
agent and that, when it has none, the next ready agent becomes main by a fixed rule run in code at the home hub, with
no AI agent and no person on that path. On 2026-12-10 he found that this was never built: "The election doesn't need a
human prompt. That's silly. We also discussed how to do that." and chose option A: build the election now, then the
sender's ladder (T-3358). What is built is the interim lease of T-3654 plus the tightening of plan unit P-4
(architecture 6.13): a lapsed lease "stays LAPSED until a human prompt claims it". The plan (v0.4) recorded P-4 as
"proposes superseding T-3359", which is how the election dropped out of the build order.

**Problem / hypothesis:** With nobody typing in any session of a project, no session becomes main. Role mail then
waits, or (after T-3669) is handed over at a non-main agent as a fallback, which is the very thing the one-main
protocol exists to prevent. The rule that only a human prompt renews or takes the lease was meant to stop a forgotten
session from keeping main through automated prompts; the design already answers that differently: the lease is gated
on readiness (the adapter reports READY, and a real hand-over or an idle readiness check succeeds), never on a
heartbeat.

**Goal:** When the main lease of a project is vacant or lapsed, the next ready, eligible agent takes it without a
human prompt, by the ruled order (operator pin, else healthy incumbent, else priority, reachability, stable id), and
keeps it only while it stays ready. A human prompt remains a way to move main to the session the operator is using;
the pin is unchanged.

**Expected outcome:** A project whose main has gone away gets a new main within the lapse and quiet period with no
person present; role mail waiting at any agent of the project then reaches that main; role mail is never handed over
at a non-main agent because "no main" has become a short, bounded state.

OD-18 ruling (log OD-18 point 3; review docs/reports/T-3344-od18-review/). Related: T-2455 (lease expiry on wall
clock), T-3654 (built interim lease: generation, pin, duplicate resolution, CLI and MCP), T-3694 (P-4 tightening),
T-3669 (forward-once), T-3928 (answered by this task and T-3358), T-3730 (P-57: priority and eligibility from signed
profiles). Ruling summary: docs/reports/T-3344-step1-rulings-summary.md.

Arc: arc-011.

## Acceptance Criteria

### Agent
- [x] A vacant or lapsed lease is taken without a human prompt by a ready, eligible agent of the project, after the quiet period and cooldown; the record names the reason `election` and the generation increases
  (real hub, `tests/t3359_election.rs`: the built holder stops renewing, three agents, nobody prompts; generation 2, acquire reason and origin `election`)
- [x] The election is code (sidecar and hub), no model turn; an agent whose adapter is not READY, or that is declared not eligible, never takes the lease this way
  (`election.rs` `is_ready`; unit test with BUSY, NOT_RUNNING, ended, dead harness; switch off = not eligible = `Step::Off`; real hub: two BUSY agents leave main vacant)
- [x] Among several ready candidates exactly one becomes main, by the ruled order (pin, healthy incumbent, priority, reachability, stable id); shown by a test with at least three candidates
  (`main_lease::elect` unit test over all five; sidecar unit test and real-hub test with three candidates: exactly one take, the lowest id)
- [x] An elected holder keeps main only while its readiness is renewed by evidence of a possible turn; a live sidecar with a dead or stuck session loses it at lapse and the next agent is elected
  (as built the evidence is: session READY, or BUSY with activity inside one lease length; a hand-over counts as activity through the meter. Real hub: the holder keeps main for two lease lengths, then its session ends, its sidecar stays, and the next agent is elected at generation 3)
- [x] A human prompt in another session still takes main from an elected holder that has had no human prompt for the quiet period (fast takeover unchanged); the pin still overrides
  (unit tests `t3359_a_human_prompt_elsewhere_...` and `..._obeys_the_pin`; an automated prompt is still ignored; an unreadable touch log still means Held)
- [x] Role mail waiting at an agent when the lease moves reaches the new main (delivered there if this agent was elected, forwarded if another was); with the election on, role mail is not handed over at a non-main agent on a vacant or unknown lease or after failed forwards: it waits, the forwarder retries with a back-off, and a needs-attention notice says so
  (three real-hub tests in `tests/t3669_forward.rs` named `t3359_*`. The T-3669 fallback is not deleted: it stays the behaviour of a sidecar whose election switch is off)
- [x] With no eligible ready agent the lease shows `unassigned` in `termlink main status` and a needs-attention notice is raised
  (`vacancy_note` in the status answer's note, unit test; `main-unassigned` raised once per vacancy after 3 minutes, unit test)
- [x] The difference to architecture 6.13 ("stays LAPSED until a human prompt claims it") is recorded as a change request in the plan, with the operator's words
  (plan v0.6, CR-8.10)
- [x] `/opt/termlink/runme.sh` has an idempotent, self-verifying action for the switch (4h, declared state, default off) with hermetic fixture cases, and the whole fixture suite passes
  (13 cases for 4h; `tests/runme-fixtures.sh`: 541 passed, 0 failed. The operator's own run of 2026-12-10T16:47Z, rc=0, installed build 0.12.13+609 and ran 4h declared off: skip for both sidecars; the live status then showed `main.election` with `on: false`)
- [x] Mutants: every seeded fault in the rule is caught (8 against the unit tests, 8 against the real-hub tests with a rebuild each; 16 of 16 killed; list in the Updates entry of 2026-12-10)

## Verification

cargo test -p termlink-session main_lease > .context/working/.t3359-session.out 2>&1
cargo test -p termlink-sidecar --test t3359_election > .context/working/.t3359-election.out 2>&1
cargo test -p termlink-sidecar --lib election > .context/working/.t3359-unit.out 2>&1
grep -q "4h. Election of the main" runme.sh
grep -q "CR-8.10" docs/design/interactive-agent-communication-08-plan.md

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

### 2026-12-10 — the election was ruled, then dropped by two later entries; built now
- **What changed:** The task was filed for OD-18 on 2026-10-06. On 2026-10-28 it was parked to PH-4 ("takeover stays
  manual") and on 2026-11-12 the plan marked it superseded by P-4, whose text made a lapsed lease wait for a human
  prompt. Nobody carried forward that "with no main, a new one is elected" was thereby gone; T-3669 then patched the
  hole with a hand-over at a non-main agent. The operator caught it on 2026-12-10.
- **Plan impact:** architecture 6.13.4 and 10.2.2 (b), plan units P-4, P-32, P-57 and CR-8.9 (c) change (plan
  CR-8.10). T-3928 ("main unreachable") is answered by this task plus T-3358 and needs no ruling of its own.
- **Triggered:** the focus anchor was re-set to "build the ruled design as designed"; `scripts/arc011-plan-status.py`
  shows every unit's state; next unit T-3358 (sender's ladder).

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

### 2026-12-10 — build the election now (operator ruling A), and how it is built
- **Operator ruling:** A, "Yeah, do A": build the hub-side election now (this task), then the sender's ladder
  (T-3358, plan unit P-19). His words on why: "if the one main agent is not available then we have an election
  process to select a new main agent"; "The election doesn't need a human prompt. That's silly. We also discussed how
  to do that." This overrides the two entries below (2026-10-28 C "the lease stays in PH-4, takeover stays manual" and
  2026-11-12 "superseded, no work planned under it"), which is how the election left the build order. Recorded in
  the plan as CR-8.10 and in the focus anchor.
- **Chose (agent, within A): candidates announce on `main-election:<project>` and every sidecar computes the winner
  from that hub log.** Why: the ruled order (pin, healthy incumbent, priority, reachability, stable id) needs every
  candidate to know the others; the hub log is the one place all of them read, the hub claim stays the mutual
  exclusion, and no hub protocol change is needed. Rejected: a rank computed inside the hub (a hub release and a new
  RPC before anything works); staggered delays by id (first-come, not the ruled order).
- **Chose: the holder's sidecar renews the lease on evidence of a possible turn** (session READY, or BUSY with
  activity inside one lease length). Why: this is the readiness gate of R-67.a; without it an elected, idle main
  would lapse every 15 minutes and be re-elected, with a gap each time. R-67.c is kept: a live sidecar with an ended,
  dead or stuck session renews nothing (tested). Rejected: keeping "only a human prompt renews" (it is what left
  projects without a main).
- **Chose: "role mail waits for the main" applies when forwarding AND the election are on.** Why: one switch per
  mechanism, and a sidecar without the election keeps the T-3669 behaviour, so nothing changes for anyone until the
  operator's runme action switches it on. Rejected: changing the fail direction for everyone with the binary.
- **Chose: until signed profiles exist (P-57), the switch `election-on` set by the operator's runme action is the
  declaration that an agent is eligible, and every priority is 0.** Rejected: waiting for P-57 (PH-4).
- **Left as built:** an accepted forward is still handed over at the agent that accepted it as main (R-67.a
  "accepted ones stay"); mail stored before forwarding existed (no kept signature) is delivered where it is.

### 2026-11-12 — plan G-0
- **Chose:** mark superseded as proposed in plan 08 v0.3 section 7.1 (approved by the operator 2026-11-12, ruling A with PD-2, recorded in T-3357). The lease was built by T-3654 (generation, quiet, cooldown, pin, vacancy, visible holder, audited takeover); what remains is B-25 (plan unit P-4, task T-3694) and the PH-4 eligibility from signed profiles (plan unit P-57, task T-3730). This task is not a plan unit and no work is planned under it; horizon stays `later`.
- **Why:** building it would duplicate T-3654 and the two units above.
- **Closing is the operator's:** this task is NOT closed here. The operator closes it (or reopens the question) in his own words.
- **Rejected:** closing it as part of the mapping (closing is not delegated).

### 2026-10-28 — build "main" now? C: visibility now, the lease stays in PH-4 (operator ruling)
- **Chose:** C. Keep the ruled phasing (step 3 OP-10 A: PH-2 pinned main, built in crates/termlink-sidecar/src/book.rs
  and live for the W1 pair; PH-4 lease). Pull the visible half into PH-2 as a separate small build task: who the
  pinned main is and whether it is alive (status + MCP), a needs-attention alarm when it is unreachable or not
  draining, an audited re-pin through runme. Takeover stays manual (the operator) until PH-4. This task is unchanged.
- **Why:** the losses on record (T-3608 classes 1-2, a 055 report receipted "delivered" on dm:3bba…:d1993c… 2026-10-20
  and never acted on, INC-a) happened on AEF's sidecar inboxes and the DM topics, not on the new rail where "main"
  lives; a lease would not have saved them. The operator's real pain is message loss; that goes to a loss sweep
  across every rail (filed separately). Building the lease now would override OP-4 A (signed eligibility) and the
  "no knob before its lock" floor rule, with durations, readiness signal and hub generation not yet designed.
- **Rejected:** A full lease now (overrides, undesigned parts, no effect on the rails that lose mail); B nothing extra
  (a dead main stays invisible); D reopen the phasing; E lease scoped to the book (sound, but after C, if wanted).
- **Left open:** E stays available after C if the operator wants the lease before PH-4.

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

### 2026-10-06T10:14:53Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-3359-role-main-readiness-gated-fenced-lease-a.md
- **Context:** Initial task creation

### 2026-12-10T16:00:37Z — status-update [task-update-agent]
- **Change:** status: captured → started-work
- **Change:** horizon: later → now (auto-sync)

### 2026-12-10 — built; checks run and their results
- **Suites on the final sources:** termlink-session, termlink-sidecar, termlink-hub and the CLI's
  `main_lease_integration` each exit 0 (run after the forward change; the status note was added after that run and
  re-checked with the session lease tests 39 of 39, `t3359_election` 2 of 2, `main_lease_integration` 10 of 10).
- **Mutants against the unit tests (all killed):** M1 stable id order reversed; M2 holder renewed although ended or
  dead; M3 claim without settling; M4 election take not recorded as `election`; M5 human prompt cannot take from an
  elected holder; M6 busy session stands as candidate; M7 claims whoever the rule names; M8 election runs with the
  switch off.
- **Mutants against the real-hub tests, binary rebuilt per mutant (all killed):** M1, M2, M6 as above; M9 holder
  never renewed; M10 vacant lease hands role mail over at this agent; M11 three failed forwards hand over locally
  although waiting; M12 no back-off after failed forwards; M13 waiting applies with the election off.
- **Not shown:** the election has not run in the field. The switch is off by default; the installed sidecars
  predate this build. No two-host run was made (the cross-host clock margin is the built lease's, unchanged).

### 2026-12-10T17:16:15Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed

## Reviewer Verdict (v1.5)

- **Scan ID:** R-f3ada31c
- **Timestamp:** 2026-12-10T17:17:11Z
- **Catalogue:** v1.3-seed
- **Overall:** CONCERN
- **Scope:** static anti-pattern scan; PASS means no anti-pattern was found, not that the criteria hold
- **Needs Human:** no
- **Findings:** 1

**Per-AC findings:**

- **AC#9 (Agent)** — `/opt/termlink/runme.sh` has an idempotent, self-verifying action for the switch (4h, declared state, default off) with hermetic fixture cases, and the whole fixture suite passes
  - **AC-verify-mismatch** (narrow, heuristic) — `path=opt/termlink/runme.sh in: `/opt/termlink/runme.sh` has an idempotent, self-verifying action for the switch (4h, declared state, default off) with hermetic fixture cases, and th`
