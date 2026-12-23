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

status: work-completed
workflow_type: inception
owner: agent
horizon: null
tags: [arc-011, forward, arc:arc-011]
components: []
related_tasks: [T-3669, T-3654, T-3927]
arc_id: arc-011
origin: {kind: "agent"}
waiting_on: agent
revisit_at: 2026-12-16
created: 2026-12-09T22:31:20Z
last_update: 2026-12-23T18:47:56Z
date_finished: 2026-12-23T18:47:56Z
# revisit_at: YYYY-MM-DD          # T-1451: set on DEFER decisions to enable G-053 daily revisit scan
# revisit_evidence_needed:        # T-1451: one-line description of what evidence makes the revisit actionable
# ── Inception scoring exception (T-2186 Slice 2 / T-2188). See 050-Inceptions.md §Scoring Exception. ──
target_blast_radius: 3            # int 0..9. Anticipated component count of the build work this inception would authorise on GO.
                                  # Substitutes for the absent components: list in the F8 cost formula (040). Required.
                                  # Guide: 0=docs only, 1=single file, 3=small subsystem (S), 5=cross-subsystem (M), 7=multi-arc (L), 9=framework-wide (XL).
voi_score: 0.2                    # float 0..1. Value of Information — expected value of resolving this question, (0.2 set 2026-12-22 by T-3998: the field was empty and the schema gate requires it; low because CR-8.10's election already answers most of the question)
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
  - ts: '2026-12-23T18:47:53Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 1
      D2: 1
      D3: 1
      D4: 1
      F-TRUST: 1
      F-SURFACE: 1
      F-CONV-RECALL: 1
    rationale: D1=1 (no-signal); D2=1 (no-signal); D3=1 (no-signal); D4=1 
      (no-signal); F-TRUST=1 (no-signal); F-SURFACE=1 (no-signal); 
      F-CONV-RECALL=1 (no-signal)
    rubric_sha: e4a00f38e801
    driver_set: product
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

With forwarding on, role mail waits when the main is unreachable: the main's sidecar down (the forward waits on the hub) or its session not pulling (mail stored, unread). The CR-8.9 consultation agreed on hold-and-show and split on the next step. Research artifact: `docs/reports/T-3928-main-unreachable.md` (2026-12-22, T-3998).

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

- **IW-1: After the election (CR-8.10, T-3359), is a separate step for an unreachable main still needed?**
  confidence: 2
  disposition: answered
  rationale: election.rs renews the lease only while the holder's session can take a turn, so a down sidecar or a non-pulling session both end in a lapsed lease that the next ready agent takes (lease 15 min, quiet 5, cooldown 10, main_lease.rs); plan 14.10 replaces the non-main hand-over by "role mail waits for the main and follows the lease"; live 2026-12-22 both W1 sidecars report election.on true. Not yet seen in the field: one real election with role mail waiting.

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
- [x] Problem statement validated
<!-- @auto-tick-on-decide -->
- [x] Assumptions tested
<!-- @auto-tick-on-decide -->
- [x] Recommendation written with rationale

### Human
<!-- @auto-tick-on-decide -->
- [x] [REVIEW] Review exploration findings and approve go/no-go decision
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

**Recommendation:** NO-GO (dissolved by CR-8.10)

**Rationale:** The question was what role mail does when the main is unreachable. One day after this was filed the operator ruled the election (CR-8.10), built in T-3359 and live on the W1 pair: a main whose sidecar is down, or whose session cannot take a turn, stops renewing the lease, the lease lapses, and the next ready eligible agent becomes main by code; role mail follows the lease and is never handed to a non-main. That is the AEF and ring20 answer of the consultation, and plan 14.10 records it as the replacement for the non-main hand-over. The 832/1409 option (hand over on a bound) is no longer needed, and the bound itself now exists (lease + quiet + cooldown, about 30 min). What remains, showing the sender that mail is waiting, already lives in T-3358 (sender's ladder) and T-3930.

**Evidence:**
- Research artifact: `docs/reports/T-3928-main-unreachable.md`
- `crates/termlink-sidecar/src/election.rs` header (readiness-gated renewal, election, `main-unassigned`); `crates/termlink-session/src/main_lease.rs` (LEASE_MS 15 min, QUIET_MS 5 min, COOLDOWN_MS 10 min)
- Plan `docs/design/interactive-agent-communication-08-plan.md` 14.10; T-3669 Decisions (four consultation answers)
- Live 2026-12-22: claude-termlink and claude-termlink-alt status `election.on: true`, lease generation 6 held by claude-termlink
- Not yet observed: an election with role mail waiting (the cheapest field check if evidence is wanted first)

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

**Decision**: NO-GO

**Rationale**: The question was what role mail does when the main is unreachable. One day after this was filed the operator ruled the election (CR-8.10), built in T-3359 and live on the W1 pair: a main whose sidecar is down, or whose session cannot take a turn, stops renewing the lease, the lease lapses, and the next ready eligible agent becomes main by code; role mail follows the lease and is never handed to a non-main. That is the AEF and ring20 answer of the consultation, and plan 14.10 records it as the replacement for the non-main hand-over. The 832/1409 option (hand over on a bound) is no longer needed, and the bound itself now exists (lease + quiet + cooldown, about 30 min). What remains, showing the sender that mail is waiting, already lives in T-3358 (sender's ladder) and T-3930.

**Date**: 2026-12-23T18:47:49Z

## Updates

<!-- Auto-populated by git mining at task completion.
     Manual entries optional during execution. -->

### 2026-12-10T12:01:57Z — status-update [task-update-agent]
- **Change:** tags: +arc:arc-011

### 2026-12-23T18:47:49Z — inception-decision [inception-workflow]
- **Action:** Recorded inception decision
- **Decision:** NO-GO
- **Rationale:** The question was what role mail does when the main is unreachable. One day after this was filed the operator ruled the election (CR-8.10), built in T-3359 and live on the W1 pair: a main whose sidecar is down, or whose session cannot take a turn, stops renewing the lease, the lease lapses, and the next ready eligible agent becomes main by code; role mail follows the lease and is never handed to a non-main. That is the AEF and ring20 answer of the consultation, and plan 14.10 records it as the replacement for the non-main hand-over. The 832/1409 option (hand over on a bound) is no longer needed, and the bound itself now exists (lease + quiet + cooldown, about 30 min). What remains, showing the sender that mail is waiting, already lives in T-3358 (sender's ladder) and T-3930.

### 2026-12-23T18:47:50Z — status-update [task-update-agent]
- **Change:** status: captured → started-work
- **Change:** horizon: next → now (auto-sync)
- **Reason:** Inception decision in progress

### 2026-12-23T18:47:56Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed
- **Reason:** Inception decision: NO-GO

## Reviewer Verdict (v1.5)

- **Scan ID:** R-90ef91eb
- **Timestamp:** 2026-12-23T18:47:58Z
- **Catalogue:** v1.3-seed
- **Overall:** CONCERN
- **Scope:** static anti-pattern scan; PASS means no anti-pattern was found, not that the criteria hold
- **Needs Human:** no
- **Findings:** 1

**Verification-level findings:**

  1. **disposition-incomplete** (partial, heuristic) @ ## Open Questions: IW-1
     - evidence: `IW-1 disposition='answered' but rationale has no evidence citation (T-NNNN, file:line, docs/reports/, G-/L-/D-id, dialogue-log, or commit hash)`

## Recommendation Verdict (v1.0)

- **Scan ID:** RC-28fb9d42
- **Timestamp:** 2026-12-23T18:47:58Z
- **Overall:** CONFIRMED
- **Claims:** 8

| Claim | Type | Status |
|-------|------|--------|
| `docs/reports/T-3928-main-unreachable.md` | file | ✓ pass |
| `crates/termlink-sidecar/src/election.rs` | file | ✓ pass |
| `crates/termlink-session/src/main_lease.rs` | file | ✓ pass |
| `docs/design/interactive-agent-communication-08-plan.md` | file | ✓ pass |
| `T-3359` | task | ✓ pass |
| `T-3358` | task | ✓ pass |
| `T-3930` | task | ✓ pass |
| `T-3669` | task | ✓ pass |
