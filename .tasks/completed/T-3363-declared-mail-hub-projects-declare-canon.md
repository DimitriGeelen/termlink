---
id: T-3363
name: "Declared mail hub: projects declare canonical hub id, clients verify hub_id
  and refuse on mismatch (CAND-8)"
description: >
  Separate 'which hub carries my mail' from TERMLINK_RUNTIME_DIR: a project declares
  its mail hub by canonical id plus address; clients verify via hub.version hub_id
  (T-3345) and refuse on mismatch.

status: work-completed
workflow_type: build
owner: agent
horizon: null
tags: [arc:arc-011]
arc_id: arc-011
components: [crates/termlink-sidecar/src/api.rs, crates/termlink-sidecar/src/daemon.rs, crates/termlink-sidecar/src/lib.rs, crates/termlink-sidecar/tests/acceptance.rs, crates/termlink-sidecar/tests/b11_enckey_wiring.rs, crates/termlink-sidecar/tests/b25_mail_waiting_wiring.rs, crates/termlink-sidecar/tests/fc_matrix.rs, crates/termlink-sidecar/tests/hooks_live.rs, crates/termlink-sidecar/tests/hooks_tests.rs, crates/termlink-sidecar/tests/p7_wiring_tests.rs, crates/termlink-sidecar/tests/supervision_tests.rs, crates/termlink-sidecar/tests/t3769_meter_only.rs]
related_tasks: [T-3344, T-3357, T-3366, T-3724]
plan_unit: P-11
depends_on: [T-3366]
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
created: 2026-10-06T10:16:06Z
last_update: 2026-12-12T11:57:51Z
date_finished: 2026-12-12T11:57:51Z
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
      blast_radius:
      tier: 2
      effort: 5
    rationale: blast_radius=? (no-components-UNMEASURED-not-zero); tier=2 
      (workflow:build); effort=5 (lines=116,acs=3)
    rubric_sha: e4a00f38e801
  - ts: '2026-11-23T14:45:30Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 3
      tier: 2
      effort: 7
    rationale: blast_radius=3 (2-file-refs-derived-T-3189); tier=2 
      (workflow:build); effort=7 (lines=145,acs=5)
    rubric_sha: e4a00f38e801
bvp_scores_proposed:
  - ts: '2026-10-06T10:17:58Z'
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
  - ts: '2026-10-18T22:32:56Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      AS_DELIVERY_TRUTH: 0
      AS_FAILURE_SURFACED: 0
      AS_OPERATOR_SIMPLICITY: 0
      D1: 4
      D2: 0
      D3: 0
      D4: 0
      F-RECALL: 2
      F-ORCH: 0
    rationale: 'AS_DELIVERY_TRUTH=0 (L0: no signal); AS_FAILURE_SURFACED=0 (L0: no
      signal); AS_OPERATOR_SIMPLICITY=0 (L0: no signal); D1=4 (body:structural-gate);
      D2=0 (no-signal); D3=0 (no-signal); D4=0 (no-signal); F-RECALL=2 (body:lightly-promoted);
      F-ORCH=0 (no-signal)'
    rubric_sha: e4a00f38e801
  - ts: '2026-12-10T12:03:27Z'
    estimator: bvp-estimator-v2-judged
    scores:
      D1: 3
      D2: 4
      D3: 2
      D4: 2
      F-RECALL: 0
    rationale: 'D1=3 (Converts the stray-hub split incident into a standing refusal
      check in the sidecar, with fixture suite and killed mutants guarding the class.);
      D2=4 (Removes silent mail misrouting: the sidecar verifies the declared hub
      id and fails loudly with a named reason, with no silent local fallback.); D3=2
      (Mismatch refusals carry a named reason and a re-home hint, so the operator
      can act without diagnosing the split by hand.); D4=2 (Decouples hub selection
      from TERMLINK_RUNTIME_DIR via a per-project declaration; the verification is
      limited to the sidecar in this unit.); F-RECALL=0 (No effect on durable or retrievable
      knowledge; the declaration is configuration, not memory.)'
    rubric_sha: cd2bc95ac9a3
  - ts: '2026-12-12T11:19:44Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      AS_DELIVERY_TRUTH: 0
      AS_FAILURE_SURFACED: 0
      AS_OPERATOR_SIMPLICITY: 3
      D1: 0
      D2: 0
      D3: 0
      D4: 0
      F-TRUST: 0
      F-SURFACE: 0
      F-CONV-RECALL: 0
    rationale: 'AS_DELIVERY_TRUTH=0 (L0: no signal); AS_FAILURE_SURFACED=0 (L0: no
      signal); AS_OPERATOR_SIMPLICITY=3 (L3:keyword=rollback); D1=0 (no-signal); D2=0
      (no-signal); D3=0 (no-signal); D4=0 (no-signal); F-TRUST=0 (L0: no signal);
      F-SURFACE=0 (L0: no signal); F-CONV-RECALL=0 (L0: no signal)'
    rubric_sha: e4a00f38e801
    driver_set: product
---

# T-3363: Declared mail hub: projects declare canonical hub id, clients verify hub_id and refuse on mismatch (CAND-8)

## Context

CAND-8 ruling (log OD-17 item 7, 14e-14h). The 2026-10-04 stray hub split 32 sessions; T-3340 fixed the local case by better guessing. Declaration format from step 4. Ruling summary: docs/reports/T-3344-step1-rulings-summary.md. Do not start before the step-8 plan confirms scope.

Arc: arc-011. Rulings summary: `docs/reports/T-3344-step1-rulings-summary.md`.

**Background / trigger:** The step-8 plan `docs/design/interactive-agent-communication-08-plan.md` v0.3 was approved
by the operator on 2026-11-12 (G-0, T-3357 `## Decisions`). PD-2 splits this task in two: this task keeps the PH-2
part, plan unit **P-11** (build, PH-2): the mail-hub declaration reader and check (V-7, DR-7 A), the sidecar reads
`mail_hub` and refuses to run on a mismatch. Serves K-25. The PH-3 part (every client verifies the hub id, cross-hub
mail) is plan unit P-50, task T-3724.

**Problem / hypothesis:** A project's mail can land on a stray hub (2026-10-04: 32 sessions split); the sidecar does
not know which hub the project declared, so it cannot refuse the wrong one.

**Goal:** The sidecar reads the project's `mail_hub` declaration and refuses to run when the declaration or the
answering hub differs, with a named reason.

**Expected outcome:** The spec tagged "B-1; AEF owns the key" passes; a differing declaration or answering hub stops
the sidecar with a named reason. Activation needs AEF to accept the `mail_hub` key in `.framework.yaml` (request P-46).

**Rollback:** reader off by config; sidecar runs as before.

Depends on: T-3366 (P-10 built: the minted id exists)
Depends on: request P-46 to AEF, not sent yet (external, activation only: AEF ships the mail_hub key)
Depends on: gate G-0 (decision: plan approved 2026-11-12; satisfied)
Unblocks: P-50 (T-3724).

## Acceptance Criteria

### Agent
- [x] The sidecar reads the `mail_hub` declaration and verifies the answering hub's id before it runs — `mailhub.rs` (reader, start check), wired in `daemon::start`; tests `e38_matching_declaration_runs_and_status_shows_it`, `the_literal_output_of_the_framework_writer_is_read`
- [x] Mismatch is refused loudly with a re-home hint and a named reason; no silent local fallback — the start returns an error naming both values (`e38_differing_or_missing_declaration_refuses_the_start_naming_both`, `e38_another_hub_at_the_declared_address_gets_no_message_and_status_names_both_ids`); no status socket and nothing posted after a refusal
- [x] Restart or cert rotation keeps the id and passes; a new hub id is refused — `a_hub_restart_or_a_new_certificate_keeps_the_id_and_the_start_passes` (asserts a new certificate was made), and the two-hub case above
- [x] The spec tagged "B-1; AEF owns the key" passes — E-38: PASS line of `tests/mail-hub-declaration-fixtures.sh`; its control is the built mutant `fc-14-no-hub-id-check`
- [x] The unit's fixture suite exits 0 with a PASS line per listed E-n and its mutant list is all killed (FP 3.1.b) — 6 of 6 lines PASS (E-38, E-145, FCW-85, FCW-86, FCW-87, R-54); 30 mutants written: 28 killed at once, M18 mutated a redundant line (removed from the code), M25 killed after one sharper assertion (re-run 2026-12-12)

## Verification

bash tests/mail-hub-declaration-fixtures.sh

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

### 2026-12-12 — what the build showed
- **What changed:** (1) Half of AL-19 was already built in PH-1: every pass of the sender and the receiver asks
  `hub.version` on the connection the sidecar really uses and holds on another id (status `hub {id, declared,
  match}`, attention `hub-id-mismatch`). This unit adds what was missing: the reader of the project's file, the
  comparison with the config copy and with the pinned id, the answering-hub check at START (the PH-1 build started
  and then moved nothing; AL-19 says no start), and status `mail_hub`.
  (2) The dependency on AEF (P-46) is activation only, as the task says: the build and its tests need no re-vendor.
  My hand-back of 2026-12-11 said the unit waits on the re-vendor; that was wrong.
- **Differences from 06a AL-19 as written (for the operator; D-n):**
  - **D-1 (where the answering hub is asked):** AL-19 step 2 reads "hub.version at d1.address". The sidecar asks on
    the connection it posts and pulls on (config `hub`). When that is TCP, the dialled host:port must equal the
    declared address or the start is refused. When it is the hub host's own socket (every sidecar today), the
    declared address is not dialled: the id answered on the connection in use is what binds (AL-19 2.3.f (2)). A
    second connection to the declared address would check a path the sidecar does not send mail over.
  - **D-2 (switch):** the check runs when the sidecar config names `project_file`; without it the sidecar runs as
    before and status says `mail_hub.check: off`. AL-19 has no switch; the task's rollback ("reader off by config")
    and the standing rule that nothing working is switched off ask for one.
  - **D-3 (reader):** no YAML library in the sidecar. The reader accepts the key in two written forms (a block with
    two indented keys, or one line with braces), bare or quoted values, and refuses anything else, including the key
    twice, an unknown sub-key, a tab indent, an escape. A bracketed IPv6 address must be quoted. The literal form
    AEF's `fw config set-mail-hub` writes (a three-line block, values double-quoted) was reported by AEF from a
    run of its writer (msg dd9f7d6f, 2026-12-12) and is a fixture of the reader.
- **Plan impact:** none on the order. Activation is a later operator step and is NOT built here: the provisioning
  script writing `project_file` and `mail_hub` into each sidecar config, an action in the operator's script, and the
  key in each project's `.framework.yaml` (written with AEF's verb, which needs the re-vendor to be.115 or later).
- **Triggered:** nothing new filed; the activation step belongs to this unit's switch-on and to the re-vendor question.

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
- **Chose:** split as proposed in plan 08 v0.3 section 7.1 (approved by the operator 2026-11-12, ruling A with PD-2, recorded in T-3357): this task keeps the PH-2 reader and refusal by the sidecar (unit P-11); every client verifying the hub id and cross-hub mail moved to the new task T-3724 (unit P-50, PH-3).
- **Why:** the sidecar check is useful in PH-2 on one hub; verification by every client needs the PH-3 roster (P-48).
- **Rejected:** one task across two phases (it could not close until PH-3).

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

### 2026-10-06T10:16:06Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-3363-declared-mail-hub-projects-declare-canon.md
- **Context:** Initial task creation

### 2026-12-12T11:19:42Z — status-update [task-update-agent]
- **Change:** status: captured → started-work
- **Change:** horizon: next → now (auto-sync)

### 2026-12-12T11:57:51Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed

## Reviewer Verdict (v1.5)

- **Scan ID:** R-a88f2da7
- **Timestamp:** 2026-12-12T11:59:10Z
- **Catalogue:** v1.3-seed
- **Overall:** PASS
- **Scope:** static anti-pattern scan; PASS means no anti-pattern was found, not that the criteria hold
- **Needs Human:** no
- **Findings:** none
