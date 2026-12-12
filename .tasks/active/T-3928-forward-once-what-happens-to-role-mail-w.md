---
id: T-3928
name: "Forward-once: what happens to role mail when the main is unreachable (sidecar
  down, or session not reading)"
description: >
  From the CR-8.9 consultation (T-3669, 2026-12-09). Today: if the lease names X and
  X's sidecar is down, Y's forward waits on the hub; if X's sidecar is up and its
  session is not pulling, the mail is stored at X and nobody reads it. Neither loses
  or doubles mail; both delay it, and only the first is visible to the sender (delivered
  via Y, no hand-over). The three consulted projects agree on hold and show; they
  differ on the next step: 832-Workflow-designer and 1409-sprind hand it to the non-main
  session after a bound, marked as fallback; 999-AEF never hands over silently: escalate
  to the operator, the non-main takes the lease explicitly. One question for the operator:
  which of the two, and the bound. Inputs: sidecar liveness notes (T-3646, T-3832),
  waiting-mail signal K-34, the doorbell and watchdog (P-7).

status: captured
workflow_type: inception
owner: agent
horizon: next
tags: [arc-011, forward, arc:arc-011]
components: []
related_tasks: [T-3669, T-3654, T-3927]
arc_id: arc-011
origin: {kind: "agent"}
waiting_on: agent
revisit_at: 2026-12-16
created: 2026-12-09T22:31:20Z
last_update: '2026-12-12T18:52:50Z'
date_finished:
# revisit_at: YYYY-MM-DD          # T-1451: set on DEFER decisions to enable G-053 daily revisit scan
# revisit_evidence_needed:        # T-1451: one-line description of what evidence makes the revisit actionable
# ── Inception scoring exception (T-2186 Slice 2 / T-2188). See 050-Inceptions.md §Scoring Exception. ──
target_blast_radius: 3            # int 0..9. Anticipated component count of the build work this inception would authorise on GO.
                                  # Substitutes for the absent components: list in the F8 cost formula (040). Required.
                                  # Guide: 0=docs only, 1=single file, 3=small subsystem (S), 5=cross-subsystem (M), 7=multi-arc (L), 9=framework-wide (XL).
voi_score:                        # float 0..1. Value of Information — expected value of resolving this question,
                                  # independent of build cost. Higher when answer affects many tasks or unblocks a strategic decision. Required.
                                  # T-3172: deliberately EMPTY — set a considered value. 0.5 (and 0.3/0.4) score 2, the same as "not assessed".
bvp_scores_proposed:
  - ts: '2026-12-10T12:01:58Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 2
      D2: 2
      D3: 2
      D4: 2
      F-TRUST: 2
      F-SURFACE: 2
      F-CONV-RECALL: 2
    rationale: D1=2 (no-signal); D2=2 (no-signal); D3=2 (no-signal); D4=2 
      (no-signal); F-TRUST=2 (no-signal); F-SURFACE=2 (no-signal); 
      F-CONV-RECALL=2 (no-signal)
    rubric_sha: e4a00f38e801
    driver_set: product
  - ts: '2026-12-10T12:04:24Z'
    estimator: bvp-estimator-v2-judged
    scores:
      D1: 1
      D2: 2
      D3: 1
      D4: 0
      F-RECALL: 1
    rationale: D1=1 (Inception only; the resulting policy could guard 
      stranded-mail delay, but no gate or check is specified for the failure 
      class.); D2=2 (Authorises a build making silent mail delay at an unread 
      main visible and bounded; one subsystem, scored one step below the 
      build.); D3=1 (Senders would eventually learn their mail is waiting, an 
      incidental gain; the inception itself only yields an operator decision.); 
      D4=0 (No effect on environment, path, provider or machine assumptions.); 
      F-RECALL=1 (Records the consultation outcome and operator decision as a 
      findable artefact; no retrieval improvement.)
    rubric_sha: cd2bc95ac9a3
cost_estimate_proposed:
  - ts: '2026-12-12T18:52:50Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 3
      tier: 4
      effort: 6
    rationale: blast_radius=3 (target_blast_radius:inception-T-2189); tier=4 
      (workflow:inception); effort=6 (lines=115,acs=4)
    rubric_sha: e4a00f38e801
---

# T-3928: Forward-once: what happens to role mail when the main is unreachable (sidecar down, or session not reading)

## Problem Statement

<!-- What problem are we exploring? For whom? Why now? -->

## Assumptions

<!-- Key assumptions to test. Register with: fw assumption add "Statement" --task T-XXX -->

## Open Questions

<!-- T-2190 (T-2186 Slice 4): every IW-N question must be disposed before
     --status work-completed. Disposition gate (agents/task-create/update-task.sh
     check_disposition_gate) refuses on under-disposed inceptions.

     Per-question shape:

       - **IW-1: <question text>**
         confidence: 0-3      (your confidence in your current answer; 0=guess, 3=verified)
         disposition: answered | deferred | dissolved
         rationale: <one-line evidence — file:line, decision id, dialogue ref>

     Never bare yes/no — the gate refuses bare checkboxes. See 050-Inceptions.md
     §Disposition Gate. Bypass: --skip-disposition-gate "rationale" (direct) or
     FW_SKIP_DISPOSITION_GATE=1 (env-var, T-1890 producer/consumer parity).
-->

## Exploration Plan

<!-- How will we validate assumptions? Spikes, prototypes, research? Time-box each. -->

## Technical Constraints

<!-- What platform, browser, network, or hardware constraints apply?
     For web apps: HTTPS requirements, browser API restrictions, CORS, device support.
     For hardware APIs (mic, camera, GPS, Bluetooth): access requirements, permissions model.
     For infrastructure: network topology, firewall rules, latency bounds.
     Fill this BEFORE building. Discovering constraints after implementation wastes sessions. -->

## Scope Fence

<!-- What's IN scope for this exploration? What's explicitly OUT? -->

## Acceptance Criteria

### Agent
<!-- @auto-tick-on-decide -->
- [ ] Problem statement validated
<!-- @auto-tick-on-decide -->
- [ ] Assumptions tested
<!-- @auto-tick-on-decide -->
- [ ] Recommendation written with rationale

### Human
<!-- @auto-tick-on-decide -->
- [ ] [REVIEW] Review exploration findings and approve go/no-go decision
  **Steps:**
  1. Run: `fw task review T-XXX` (opens Watchtower with recommendation, assumptions, research artifacts)
  2. Review the Agent Recommendation section and go/no-go criteria evaluation
  3. Record decision via the Watchtower form or the command shown alongside the QR code
  **Expected:** Decision recorded, task completed
  **If not:** Ask agent for clarification on specific findings

## Go/No-Go Criteria

<!-- Fill these BEFORE writing the recommendation. The placeholder detector will block review/decide if left empty. -->
**GO if:**
- Root cause identified with bounded fix path
- Fix is scoped, testable, and reversible

**NO-GO if:**
- Problem requires fundamental redesign or unbounded scope
- Fix cost exceeds benefit given current evidence

## Verification

# Shell commands that MUST pass before work-completed. One per line.
# Lines starting with # are comments (skipped). Empty lines ignored.
# For inception tasks, verification is often not needed (decisions, not code).
#
# Toolchain hint (L-291): if a GO decision will mean editing *.vbproj/*.csproj/*.xaml,
# *.go, Cargo.toml, tsconfig.json, or pom.xml in the build task, plan to add the
# matching build command (dotnet build / go build / cargo check / tsc --noEmit /
# mvn compile) to that build task's ## Verification — P-011 only runs what you write.

## Recommendation

**Recommendation:** EXPLORING

**Rationale:** Three independent answers agree on hold-and-show and split on hand-over-on-a-bound versus explicit lease take; not explored here yet

## Decisions

<!-- Record decisions ONLY when choosing between alternatives.
     Skip for tasks with no meaningful choices.
     Format:
     ### [date] — [topic]
     - **Chose:** [what was decided]
     - **Why:** [rationale]
     - **Rejected:** [alternatives and why not]
-->

## Decision

<!-- Filled at completion via: fw inception decide T-XXX go|no-go --rationale "..." -->

## Updates

<!-- Auto-populated by git mining at task completion.
     Manual entries optional during execution. -->

### 2026-12-10T12:01:57Z — status-update [task-update-agent]
- **Change:** tags: +arc:arc-011
