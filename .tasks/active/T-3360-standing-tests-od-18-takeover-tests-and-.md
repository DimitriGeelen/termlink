---
id: T-3360
name: "Standing tests: OD-18 takeover tests and CAND-3 real-failure controls"
description: >
  Turn the OD-18 standing tests and the three real failures of CAND-3 into standing,
  kill-checked negative controls that run continuously.

status: captured
workflow_type: build
owner: agent
horizon: now
tags: [arc:arc-011]
arc_id: arc-011
components: []
related_tasks: [T-3344, T-3357, T-3694, T-3709, T-3730]
plan_unit: P-32
depends_on: [T-3694, T-3709]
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
created: 2026-10-06T10:15:12Z
last_update: '2026-12-12T18:52:47Z'
date_finished:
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
      effort: 6
    rationale: blast_radius=? (no-components-UNMEASURED-not-zero); tier=2 
      (workflow:build); effort=6 (lines=117,acs=4)
    rubric_sha: e4a00f38e801
  - ts: '2026-11-23T14:45:29Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 3
      tier: 2
      effort: 7
    rationale: blast_radius=3 (3-file-refs-derived-T-3189); tier=2 
      (workflow:build); effort=7 (lines=145,acs=5)
    rubric_sha: e4a00f38e801
  - ts: '2026-12-12T18:52:47Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 7
      tier: 2
      effort: 8
    rationale: blast_radius=7 (1-fabric-paths, 8-dependents); tier=2 
      (workflow:build); effort=8 (lines=153,acs=5)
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
  - ts: '2026-10-18T22:32:53Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      AS_DELIVERY_TRUTH: 0
      AS_FAILURE_SURFACED: 5
      AS_OPERATOR_SIMPLICITY: 3
      D1: 4
      D2: 0
      D3: 0
      D4: 0
      F-RECALL: 2
      F-ORCH: 0
    rationale: 'AS_DELIVERY_TRUTH=0 (L0: no signal); AS_FAILURE_SURFACED=5 (L5:keyword=standing
      control); AS_OPERATOR_SIMPLICITY=3 (L3:keyword=GP-12); D1=4 (body:structural-gate);
      D2=0 (no-signal); D3=0 (no-signal); D4=0 (no-signal); F-RECALL=2 (body:lightly-promoted);
      F-ORCH=0 (no-signal)'
    rubric_sha: e4a00f38e801
  - ts: '2026-12-10T12:03:46Z'
    estimator: bvp-estimator-v2-judged
    scores:
      D1: 4
      D2: 3
      D3: 0
      D4: 0
      F-RECALL: 1
    rationale: D1=4 (Turns three real past incidents and takeover failures into 
      kill-checked standing controls running continuously in the guard layer.); 
      D2=3 (Makes takeover visibility and diagnosis-within-declared-time 
      verified, so silent regressions in the lease subsystem would turn red.); 
      D3=0 (No human- or agent-facing surface changes; tests only.); D4=0 (No 
      environment, path or provider assumption changes.); F-RECALL=1 (Encodes 
      known incident knowledge as executable controls, incidentally preserving 
      it; no retrieval improvement.)
    rubric_sha: cd2bc95ac9a3
  - ts: '2026-12-11T11:45:57Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      AS_DELIVERY_TRUTH: 0
      AS_FAILURE_SURFACED: 5
      AS_OPERATOR_SIMPLICITY: 3
      D1: 0
      D2: 0
      D3: 0
      D4: 0
      F-TRUST: 0
      F-SURFACE: 0
      F-CONV-RECALL: 0
    rationale: 'AS_DELIVERY_TRUTH=0 (L0: no signal); AS_FAILURE_SURFACED=5 (L5:keyword=standing
      control); AS_OPERATOR_SIMPLICITY=3 (L3:keyword=rollback,L3:keyword=GP-12); D1=0
      (no-signal); D2=0 (no-signal); D3=0 (no-signal); D4=0 (no-signal); F-TRUST=0
      (L0: no signal); F-SURFACE=0 (L0: no signal); F-CONV-RECALL=0 (L0: no signal)'
    rubric_sha: e4a00f38e801
    driver_set: product
---

# T-3360: Standing tests: OD-18 takeover tests and CAND-3 real-failure controls

## Context

OD-18 point 3: lapse during an open obligation, and a stuck holder with a live sidecar, must both end in a visible takeover. CAND-3 (log OD-17 item 4): the 2026-10-03 unsurfaced mail, the stray second hub, the 32,205-refusal sidecar as standing controls; GP-12 adds them as fault injections with a diagnosis in a declared time. Ruling summary: docs/reports/T-3344-step1-rulings-summary.md. Do not start before the step-8 plan confirms scope.

Arc: arc-011. Rulings summary: `docs/reports/T-3344-step1-rulings-summary.md`.

**Background / trigger:** The step-8 plan `docs/design/interactive-agent-communication-08-plan.md` v0.3 was approved
by the operator on 2026-11-12 (G-0, T-3357 `## Decisions`). PD-2 splits this task in two: this task keeps the PH-2
part, plan unit **P-32** (test, PH-2): OD-18 takeover tests on the built lease and the three CAND-3 real-failure
controls, kill-checked continuously. Serves E-79, E-151, R-68. The R-68 standing tests of PH-4 (main eligibility from
signed profiles) moved to plan unit P-57, task T-3730.

**Problem / hypothesis:** The lease (T-3654, tightened by P-4) and the three real failures of CAND-3 have no standing
controls, so a regression in takeover or in their diagnosis would pass unseen. The injectors come from P-25.

**Goal:** Takeover tests on the built, tightened lease and the three CAND-3 real-failure controls, each kill-checked,
running in the guard layer within the cap (DP-3).

**Expected outcome:** Each control is red on its mutant and green on the system; `scripts/run-guard-layer.sh` lists
the controls green.

**Rollback:** controls removed (a gap the PH-2 exit report must name).

Depends on: T-3694 (P-4 built: tightened lease under test)
Depends on: T-3709 (P-25 built: injectors)
Depends on: gate G-0 (decision: plan approved 2026-11-12; satisfied)
Unblocks: P-40 (T-3719), P-57 (T-3730).

## Acceptance Criteria

### Agent
- [ ] Test 1 (lapse during open obligation) ends in a visible takeover
- [ ] Test 2 (stuck holder, live sidecar) ends in a visible takeover
- [ ] Each of the three real failures is injected and produces its specific diagnosis within the declared time
- [ ] Each control is kill-checked: disabling the detection turns the test red
- [ ] The controls run in the guard layer within the cap (DP-3): `scripts/run-guard-layer.sh` lists them green, and a mutant run turns each red

## Verification

bash tests/arc011-standing-controls-fixtures.sh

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

### 2026-11-12 — plan G-0
- **Chose:** split as proposed in plan 08 v0.3 section 7.1 (approved by the operator 2026-11-12, ruling A with PD-2, recorded in T-3357): this task keeps the PH-2 controls on the built lease and the CAND-3 real failures (unit P-32); the R-68 standing tests of PH-4 moved to the new task T-3730 (unit P-57).
- **Why:** the PH-2 controls can run now on the built lease; the R-68 tests need signed profiles (P-55), which only exist in PH-4.
- **Rejected:** one task across two phases (it could not close until PH-4).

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

### 2026-10-06T10:15:12Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-3360-standing-tests-od-18-takeover-tests-and-.md
- **Context:** Initial task creation

### 2026-12-11T11:45:55Z — status-update [task-update-agent]
- **Change:** status: captured → started-work
- **Change:** horizon: next → now (auto-sync)

### 2026-12-11T11:46:40Z — status-update [task-update-agent]
- **Change:** status: started-work → captured
- **Reason:** parked 2026-12-11: its plan dependency P-25 (T-3709, fault injectors) is not built; selected in error before the dependency was checked
