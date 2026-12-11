---
id: T-3362
name: "Sender-assigned per-conversation sequence numbers with cumulative up_to (CAND-18)"
description: >
  Senders number each conversation's messages (durable, never reused); receipts carry
  a cumulative up_to; receivers flag gaps, duplicates and reused numbers; the hub
  record maps sender numbers to hub offsets.

status: work-completed
workflow_type: build
owner: agent
horizon: null
tags: [arc:arc-011]
arc_id: arc-011
components: [crates/termlink-sidecar/src/api.rs, crates/termlink-sidecar/src/deliver.rs, crates/termlink-sidecar/src/frame.rs, crates/termlink-sidecar/src/lib.rs, crates/termlink-sidecar/src/pull.rs, crates/termlink-sidecar/src/send.rs, crates/termlink-sidecar/src/seqwin.rs, crates/termlink-sidecar/src/wire.rs, crates/termlink-sidecar/tests/api_tests.rs, crates/termlink-sidecar/tests/deliver_tests.rs, crates/termlink-sidecar/tests/send_hub.rs, crates/termlink-sidecar/tests/t3362_seq_window.rs, tests/conversation-seq-fixtures.sh]
related_tasks: [T-3344, T-3357, T-3706]
plan_unit: P-18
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
created: 2026-10-06T10:15:50Z
last_update: 2026-12-11T11:43:30Z
date_finished: 2026-12-11T11:43:30Z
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
  - ts: '2026-11-23T14:45:29Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 3
      tier: 2
      effort: 7
    rationale: blast_radius=3 (2-file-refs-derived-T-3189); tier=2 
      (workflow:build); effort=7 (lines=139,acs=5)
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
  - ts: '2026-10-18T22:32:55Z'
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
  - ts: '2026-12-10T12:02:55Z'
    estimator: bvp-estimator-v2-judged
    scores:
      D1: 3
      D2: 4
      D3: 0
      D4: 0
      F-RECALL: 0
    rationale: D1=3 (Gap, duplicate and reused-number classes become detectable 
      in agent messaging, pinned by B-8 fixture specs and a killed-mutant 
      suite.); D2=4 (Silent message loss, duplication and reordering per 
      conversation become observable via sender numbers, cumulative up_to 
      receipts and hub offset mapping.); D3=0 (No human- or agent-facing 
      friction, default or error message changes described.); D4=0 (No 
      environment, provider or path assumption changes; persistence across 
      restart is durability, not portability.); F-RECALL=0 (No effect on durable
      retrievable knowledge; hub offset mapping is transport bookkeeping, not 
      recall.)
    rubric_sha: cd2bc95ac9a3
  - ts: '2026-12-11T10:37:07Z'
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

# T-3362: Sender-assigned per-conversation sequence numbers with cumulative up_to (CAND-18)

## Context

CAND-18 ruling (log OD-17 item 13). Order per conversation only; non-conversation mail by hub arrival. Gap-wait bound from step 4. Ruling summary: docs/reports/T-3344-step1-rulings-summary.md. Do not start before the step-8 plan confirms scope.

Arc: arc-011. Rulings summary: `docs/reports/T-3344-step1-rulings-summary.md`.

**Background / trigger:** The step-8 plan `docs/design/interactive-agent-communication-08-plan.md` v0.3 was approved
by the operator on 2026-11-12 (G-0, T-3357 `## Decisions`; PD-2 confirms this task) as plan unit **P-18** (build, PH-2,
T1 hardening): B-8, sequence window, `up_to`, gap wait (DR-12 A). Serves B-8, K-10.

**Problem / hypothesis:** Without a sender-assigned number per conversation a receiver cannot tell a gap, a duplicate
or a reused number from normal traffic; reconciliation (P-20) needs the window first.

**Goal:** The sequence window, `up_to` receipts and the gap wait per DR-12 A.

**Expected outcome:** The B-8 specs pass.

**Rollback:** window off; numbers still written.

Depends on: gate G-0 (decision: plan approved 2026-11-12; satisfied)
Unblocks: P-20 (T-3706); part of gate G-2.

## Acceptance Criteria

### Agent
- [x] Sender number persisted and survives a sender restart without reuse — test `the_sender_numbers_from_one_per_conversation_durably_and_never_reuses_a_number` (restart continues at 4; an older number record plus the receiver's receipts continues at 5; a record that is not a number sends nothing)
- [x] Receipts carry `up_to`; receiver flags gap, duplicate, reused-number cases — E-88 test (`n=3 off=1 up_to=1` with 1 and 3 stored); gap: SEQ_HELD, one resend request, needs-attention `seq-gap`; a re-sent copy is one stored message; a reused number is REFUSED `equivocation` with needs-attention and a signed notice
- [x] Hub record maps (conversation, sender number) to hub offset — the signed STORED receipt on the hub carries `n=<number> off=<offset on the receiver's inbox topic>` (Decisions D-7; E-88 test asserts both offsets)
- [x] The B-8 specs pass (sequence window, `up_to`, gap wait per DR-12 A) — `bash tests/conversation-seq-fixtures.sh` 2026-12-11: PASS for E-86, E-87, E-88, E-128 and R-59
- [x] The unit's fixture suite exits 0 with a PASS line per B-8 E-n and its mutant list is all killed (FP 3.1.b) — suite rc 0, 5 of 5 lines; mutants (separate clone, 2026-12-11): 38 applied, 37 killed, including the three controls the specs name (`fc-10-no-digest-comparison`, no release bound, `up_to` as highest stored). One is equivalent and cannot be killed: S15 (`hold_if_beyond_gap` returning early at `seq <= floor + 1`): the floor is computed with the message itself already stored, so `seq == floor + 1` cannot occur. Three first-round survivors (hold with the switch off, release without `skip`, the note on the frame) showed missing tests; the tests were added and the mutants are killed

## Verification

bash tests/conversation-seq-fixtures.sh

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

### 2026-12-11 — what the build showed
- **What changed:** (1) The wire message already carried a number (`seq`), counted from 0 by SENT lines; the unit
  makes it durable and 1-based and gives the receiver the window. One old test pinned the 0-based value. (2) A stage
  record can only be about a message the sender sent, so "ask for the gap" is a notice about the held message.
  (3) After a 10-tick release the pseudo-code leaves the later messages undefined (see Decisions D-3). (4) A message
  released behind the same given-up gap as an earlier one must carry the mark too; the first build marked only the
  first (caught by the E-87 test).
- **Plan impact:** none on other units. P-20 (reconciliation) can read the stored numbers the same way.
- **Triggered:** switching the window on in the field is not part of this unit's criteria and needs the operator's
  word and a runme action with fixtures (question recorded in the handover).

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

### 2026-12-11 — how AL-36 is built (agent choices inside the ruled design; D-3 and D-4 differ from the pseudo-code and are flagged to the operator)
- **Chose:**
  D-1 No separate window state. The stored numbers are read from the stored records, and the hold, the request and
  the release are lines on the conversation chain (`SEQ_HELD`, `RESEND_REQUESTED`, `SEQ_RELEASED`). 06a CR-6.16 wants
  the window and STORED "committed together or not at all"; one source of truth gives that without a second lock.
  D-2 The number space is the agent name when the roster binds it to a key (a key rotation keeps the space, E-86),
  else the key fingerprint (a sender the roster does not name is only its key).
  D-3 **Differs from AL-36.** After a gap is given up at 10 ticks, the "floor" moves past it (`skip=A-B` on the
  release line) so later messages are not held again, while `up_to` on receipts stays the highest contiguous STORED
  number. The window bound (256) is measured from the floor, not from `up_to`: measured from `up_to` every message
  more than 256 after a given-up gap would be refused for ever. AL-36 does not say what happens after a release.
  D-4 **Differs from AL-36.** `held_since` is the time of the `SEQ_HELD` line (the store's clock, durable), not
  `mono()`: a monotonic reading does not survive a sidecar restart, and a held message must not wait 10 ticks again
  after each restart.
  D-5 The resend request is a signed notice about the first held message (a stage record needs a message id of the
  sender's), with `gap=A-B`, once per gap. The sender re-posts the held copies with those numbers and says so when
  it holds none.
  D-6 The sender writes its last number to the store before the message is queued: a crash in between burns a number
  and can never reuse one. A conversation begun before this counted its SENT lines from 0 and continues after them.
  D-7 The hub record's mapping (R-59.a) is the signed STORED receipt on the hub: `n=<number> off=<offset of the
  message on the receiver's inbox topic> up_to=<n>`.
  D-8 The receiver side is behind the switch `<store>/seq-window-on`, off by default (the task's rollback: "window
  off; numbers still written").
- **Why:** each keeps the invariants of AL-36 (never handed over before the gap fills or the bound passes; first copy
  kept on equivocation) with the store that exists.
- **Rejected:** a window file beside the store (two things to keep in step, the failure CR-6.16 names); the number
  space by key only (fails E-86's rotation clause); holding again after a given-up gap (every later message would
  wait 5 minutes).

### 2026-11-12 — plan G-0
- **Chose:** confirm as proposed in plan 08 v0.3 section 7.1 (approved by the operator 2026-11-12, ruling A with PD-2, recorded in T-3357): this task is unit P-18 (B-8), scope unchanged, with the B-8 specs added to its criteria.
- **Why:** the step-1 scope matches B-8.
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

### 2026-10-06T10:15:50Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-3362-sender-assigned-per-conversation-sequenc.md
- **Context:** Initial task creation

### 2026-12-11T10:37:06Z — status-update [task-update-agent]
- **Change:** status: captured → started-work
- **Change:** horizon: next → now (auto-sync)

### 2026-12-11T11:43:30Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed

## Reviewer Verdict (v1.5)

- **Scan ID:** R-b36d7e32
- **Timestamp:** 2026-12-11T11:44:34Z
- **Catalogue:** v1.3-seed
- **Overall:** PASS
- **Scope:** static anti-pattern scan; PASS means no anti-pattern was found, not that the criteria hold
- **Needs Human:** no
- **Findings:** none
