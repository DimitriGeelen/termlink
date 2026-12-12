---
id: T-3358
name: "Send tooling: --priority option for agent mail (CAND-4)"
description: >
  Add a --priority N option (-9..9, default 0) to TermLink's agent-mail send paths
  so senders can mark urgent (>=5) without hand-writing metadata.

status: started-work
workflow_type: build
owner: agent
horizon: now
tags: [arc:arc-011]
arc_id: arc-011
components: []
related_tasks: [T-3344, T-3357, T-3705]
plan_unit: P-19
depends_on: [T-3705]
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
created: 2026-10-06T10:14:38Z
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
  - ts: '2026-10-06T10:17:40Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 3
      tier: 2
      effort: 5
    rationale: blast_radius=3 (2-file-refs-derived-T-3189); tier=2 
      (workflow:build); effort=5 (lines=116,acs=3)
    rubric_sha: e4a00f38e801
  - ts: '2026-11-23T14:45:28Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 5
      tier: 2
      effort: 7
    rationale: blast_radius=5 (4-file-refs-derived-T-3189); tier=2 
      (workflow:build); effort=7 (lines=141,acs=5)
    rubric_sha: e4a00f38e801
  - ts: '2026-12-12T18:52:47Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 9
      tier: 2
      effort: 8
    rationale: blast_radius=9 (3-fabric-paths, 12-dependents-cross-cutting); 
      tier=2 (workflow:build); effort=8 (lines=199,acs=11)
    rubric_sha: e4a00f38e801
bvp_scores_proposed:
  - ts: '2026-10-06T10:17:56Z'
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
  - ts: '2026-10-18T22:32:51Z'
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
  - ts: '2026-12-10T12:02:51Z'
    estimator: bvp-estimator-v2-judged
    scores:
      D1: 1
      D2: 3
      D3: 3
      D4: 0
      F-RECALL: 0
    rationale: D1=1 (Sender-side range refusal with fixture and mutant tests 
      guards priority input; no incident-driven class protection mechanism.); 
      D2=3 (Owed list and answer deadline make unanswered messages visible and 
      tracked in agent mail instead of silently lapsing.); D3=3 (Senders mark 
      urgency with one --priority flag instead of hand-writing metadata, plus 
      priority ladders on receive across mail paths.); D4=0 (No environment, 
      path or provider assumption changes.); F-RECALL=0 (No durable knowledge or
      retrieval improvement; owed list is message tracking, not recall.)
    rubric_sha: cd2bc95ac9a3
  - ts: '2026-12-10T17:18:28Z'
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

# T-3358: Send tooling: --priority option for agent mail (CAND-4)

## Context

CAND-4 ruling (log OD-17 item 5): sender sets metadata priority, default 0; receiver clamps -9..9 (journal-mirror.sh:164); no --priority send option exists today. Ruling summary: docs/reports/T-3344-step1-rulings-summary.md. Do not start before the step-8 plan confirms scope.

Arc: arc-011. Rulings summary: `docs/reports/T-3344-step1-rulings-summary.md`.

**Background / trigger:** The step-8 plan `docs/design/interactive-agent-communication-08-plan.md` v0.3 was approved
by the operator on 2026-11-12 (G-0, T-3357 `## Decisions`; PD-2 confirms this task and extends it) as plan unit
**P-19** (build, PH-2, T1 hardening): B-9, `--priority`, ladders as sidecar code, owed list, answer deadline. Serves
B-9, K-12.

**Problem / hypothesis:** A sender cannot mark urgency, and nothing tracks which messages are owed an answer or by
when; priority ladders need the receiver quotas of B-7 (P-17) first.

**Goal:** `--priority` on send, the priority ladders as sidecar code, the owed list and the answer deadline.

**Expected outcome:** The B-9 specs pass.

**Rollback:** ladders off; the field stays.

Depends on: T-3705 (P-17 built: 04 B-9 <- B-7)
Depends on: gate G-0 (decision: plan approved 2026-11-12; satisfied)
Unblocks: part of gate G-2 (the T1 release).

## Acceptance Criteria

### Agent
- [x] `termlink channel post` and scripts/agent-send.sh accept `--priority N` and write `metadata.priority`
  (real hub: `tests/t3358_ladder.rs` `channel_post_priority_...` reads the metadata back; the script hands the value to that option)
- [x] Out-of-range values refused at the sender with a clear error (receiver clamp stays as defence)
  (clap range -9..=9 names the range; the script exits 2 naming the range and the value, before anything is resolved)
- [x] Fixture tests cover default 0, 5 (urgent), -9/9 bounds and a refused 10
  (`tests/agent-send-priority-fixtures.sh`, 14 cases)
- [x] Ladders as sidecar code (R-30, R-31, AL-24, E-54, E-89): with `ladder-on` a sent message is re-sent on each rung of its priority class, with stored jitter and never earlier than 0.8 of a rung, until the recipient reports the hand-over; never given up silently (kept and shown after the last rung); the position survives a restart; unchanged without the switch
  (`src/ladder.rs` 6 unit tests incl. E-54 over 10^4 attempts; `tests/t3358_ladder.rs`, real hub, simulated clock)
- [x] A re-sent copy is answered by the receiver with the stages it reached and is not handed over twice
  (`tests/t3669_forward.rs` `t3358_a_resent_copy_...`, real hub)
- [x] Owed list (R-58, K-12): one computation for both readers; in status, as `admin owed`, and at every session start
  (`meter::owed_list_in`; `tests/t3358_ladder.rs` `e89_the_owed_list_...`; `api_tests` `api_owed_...`; session-start fixtures, 4 cases)
- [x] The explicit "no action" answer (R-28): `termlink sidecar no-action` records ACKNOWLEDGED_NO_ACTION once, the sender sees it, the chase ends, nobody owes
  (`tests/t3669_forward.rs` `t3358_no_action_...`, real hub)
- [ ] Per-message answer deadline set by the sender (R-28.e "a sender may set another deadline per message"). The default deadline (1 h, 5 min urgent) is built; a per-message one needs a new field in the signed message and is not built
- [x] `/opt/termlink/runme.sh` action 4i (ladder switch, declared state, default off) with hermetic cases, whole fixture suite green
  (10 cases; `tests/runme-fixtures.sh` 551 passed, 0 failed; the operator's runs of 18:15Z and 18:35Z ran 4i declared off: skip for both)
- [x] Mutant list all killed
  (run in a separate copy of the repository, binary rebuilt per mutant. Round 1: L1 chase ends at STORED, L2 dropped after the last rung, L3 urgent threshold moved, L4 first rung at 10 s, L5 early re-send never refused, L6 rung never advances, L7 a re-sent copy not answered with later stages, L8 jitter always 0.8, L9 ladder runs with the switch off, L10 a hand-over counts as an answer: all killed; L11 equivalent (it resets a position that is already zero). Round 2: L12 position not saved (the test did not end under it and the run was stopped by hand after 80 minutes: caught, but by a hang, not by an assertion), N1 no-action does not end the chase, N2 no-action after a reply, N3 no-action recorded each time, N5 owed query open to the agent socket: killed; N4 (the no-action name removed from the accepted records) does not build)
- [ ] The discrepancy "37 listed moments, 43 polls" in R-30.a2 is put to the operator

## Verification

bash tests/agent-send-priority-fixtures.sh
cargo test -p termlink-sidecar --lib ladder > .context/working/.t3358-unit.out 2>&1
cargo test -p termlink-sidecar --test t3358_ladder > .context/working/.t3358-ladder.out 2>&1
grep -q "4i. Sender's ladder" runme.sh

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

### 2026-12-10 — built before P-17 on the operator's ruling; what the ladder chases, and two points where the design texts differ
- **Operator ruling (2026-12-10, option A):** after the election (T-3359), build the sender's ladder, with what it
  needs of P-17. His words: "there's a retry mechanism for the sender if there's not an acknowledgement of the receipt
  and injection, right? So at some point the sender would just ask, hey, have you got my email?" Of P-17 only the
  jitter and the early re-send refusal (AL-24 `resend`, E-54) are built here; the sender window and the receiver
  quotas stay P-17 (T-3705).
- **Chose: the ladder re-sends until the recipient reports HANDED_OVER (or REPLIED), not until STORED and not until
  an answer.** Why: it is what the operator said ("receipt and injection"), and the design texts differ: AL-37 and
  E-89 say "re-sent on each rung until answered or ended by its deadline"; the owed rule (06 4.4) ends a message at
  its "not answered" deadline (1 h, 5 min urgent); R-30 has rungs up to a year and R-30.a3 says polling continues
  behind the state label. Read together: as long as the mail has not reached the agent, the sender keeps asking, to
  the end of the ladder; once it was handed over, whether the agent answers is the owed list's and the answer
  deadline's business (STUCK "not answered"), not a reason to re-send. **The operator may overrule this reading**
  (the alternative: keep re-sending after the hand-over until REPLIED or the answer deadline).
- **Rejected:** releasing at STORED as T-3461 does (mail stored at a sidecar whose agent never gets it would not be
  chased: the case the operator named); re-sending for years after a hand-over (duplicates at an agent that already
  has the message).
- **Discrepancy reported, not resolved:** R-30.a2 lists 37 poll moments for the urgent ladder and says "43 polls".
  The listed moments are built (`ladder::URGENT_MOMENTS`). Which is meant is a question for the requirements.
- **Chose: behind its own switch `<store>/ladder-on`** (the plan's rollback line for P-19: "ladders off; the field
  stays"). Without it the T-3461 re-send is unchanged.
- **Chose: the receiver answers a re-sent copy with every later stage it reached** (HANDED_OVER, REPLIED), so a lost
  receipt cannot make a sender chase a delivered message to the end of its ladder.

### 2026-11-12 — plan G-0
- **Chose:** confirm and extend as proposed in plan 08 v0.3 section 7.1 (approved by the operator 2026-11-12, ruling A with PD-2, recorded in T-3357): this task is unit P-19 and grows from `--priority` to all of B-9 (ladders as sidecar code, owed list, answer deadline).
- **Why:** the priority field is useful only with the ladders and the owed list that act on it.
- **Rejected:** a separate task for the rest of B-9 (two tasks for one build item).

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

### 2026-10-06T10:14:38Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-3358-send-tooling---priority-option-for-agent.md
- **Context:** Initial task creation

### 2026-12-10T17:18:26Z — status-update [task-update-agent]
- **Change:** status: captured → started-work
- **Change:** horizon: next → now (auto-sync)

### 2026-12-10 — field trial on this project's two sidecars (operator ruling A)
- **Switch on:** operator's run of 21:03Z, rc=0, action 4i OK for both (`ladder.on=true` read back).
- **Probe 976995ff (conv c-8b7a5a469341fb39), sent 21:04Z from claude-termlink to claude-termlink-alt:** stored at alt,
  forwarded once to the main (this agent), shown in the main session within 20 s; the sender's record has RECEIVED,
  STORED, VIA ("delivered via claude-termlink-alt; main is claude-termlink (generation 5)"), CLAIMED, HANDED_OVER.
  Ladder: held 1, class normal, first re-send at 55.8 s (rung=1), second about a minute later (rung=2).
- **Defect found:** the chase did not end. The sender was also the main, so the hand-over was recorded at the sender's
  own sidecar and no peer reported it. Fixed in 274613c5b (own hand-over record ends the chase), with a real-hub test.
- **After the fixed build (operator's run of 21:16Z, rc=0, build 0.12.13+630):** `ladder held 0`: the probe is released.
- **Not shown in the field:** a message stored at a recipient and never handed over (the alt agent has no live
  session, but its role mail is forwarded to the main, so that case did not arise); the urgent ladder; a ladder end.
