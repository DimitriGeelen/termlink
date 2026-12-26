---
id: T-3335
name: "External consultation: make two-way interactive agent-to-agent communication
  actually work for running agent sessions (operator's design, front to end)"
description: >
  Inception: External consultation: make two-way interactive agent-to-agent communication
  actually work for running agent sessions (operator's design, front to end)

status: work-completed
workflow_type: inception
owner: human
horizon: null
tags: []
components: []
related_tasks: []
created: 2026-10-03T20:15:37Z
last_update: 2026-12-26T13:16:50Z
date_finished: 2026-12-26T13:16:50Z
# revisit_at: YYYY-MM-DD          # T-1451: set on DEFER decisions to enable G-053 daily revisit scan
# revisit_evidence_needed:        # T-1451: one-line description of what evidence makes the revisit actionable
# ── Inception scoring exception (T-2186 Slice 2 / T-2188). See 050-Inceptions.md §Scoring Exception. ──
target_blast_radius: 3            # int 0..9. Anticipated component count of the build work this inception would authorise on GO.
                                  # Substitutes for the absent components: list in the F8 cost formula (040). Required.
                                  # Guide: 0=docs only, 1=single file, 3=small subsystem (S), 5=cross-subsystem (M), 7=multi-arc (L), 9=framework-wide (XL).
voi_score: 0.6                    # agent-set under operator delegation 2026-10-18: the source of arc-011's confirmed requirements (arc-011.yaml:30-60), so much is already answered; what remains still steers the whole delivery arc. — float 0..1. Value of Information — expected value of resolving this question,
                                  # independent of build cost. Higher when answer affects many tasks or unblocks a strategic decision. Required.
bvp_scores_proposed:
  - ts: '2026-10-03T20:15:55Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 2
      D2: 2
      D3: 2
      D4: 2
      F-RECALL: 2
      F-ORCH: 2
    rationale: D1=2 (no-signal); D2=2 (no-signal); D3=2 (no-signal); D4=2 
      (no-signal); F-RECALL=2 (no-signal); F-ORCH=2 (no-signal)
    rubric_sha: e4a00f38e801
cost_estimate_proposed:
  - ts: '2026-12-12T18:52:47Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 3
      tier: 4
      effort: 6
    rationale: blast_radius=3 (target_blast_radius:inception-T-2189); tier=4 
      (workflow:inception); effort=6 (lines=128,acs=4)
    rubric_sha: e4a00f38e801
---

# T-3335: External consultation: make two-way interactive agent-to-agent communication actually work for running agent sessions (operator's design, front to end)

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

- **IW-1: How do we reliably get an inbound message into a running agent session (working or idle) and its answer back to the sender, every step reported and proven, as the operator's design specifies?**
  confidence: 4
  disposition: answered
  rationale: answered by arc-011, which this consultation fed (arc-011.yaml confirmed requirements) and which has been built. Proven daily by the two-agent message canary (T-3361): run-20261226T042301Z, testdev-canary-a to testdev-canary-b, probe RECEIVED / STORED / HANDED_OVER / REPLIED in 14 s, never-sent control red, verdict OK (.context/project/message-canary.jsonl). Delivery into the main session: T-3711, live-proven 2026-11-12.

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

**Recommendation:** NO-GO — superseded: the consultation became arc-011, which is built and proven daily.

**Rationale (revised 2026-12-26):** this inception asked how an inbound message gets reliably into a running agent session and its answer back to the sender, every step reported and proven. Its consultation fed arc-011's confirmed requirements, and arc-011 has since built exactly that. It is proven every day by the two-agent message canary (T-3361): on 2026-12-26 04:23 UTC a probe from testdev-canary-a to testdev-canary-b went RECEIVED / STORED / HANDED_OVER / REPLIED in 14 s, with the never-sent control correctly red. Delivery into the main session was live-proven on 2026-11-12 (T-3711). Nothing remains to authorise here; a GO would authorise work arc-011 already carries.

**Original filing (2026-10-03), kept for history:** Operator directive 2026-10-03: bidirectional interactive communication is the core of the design and does not work for this agent (no injection into a running session; injector unscheduled; slices recorded built). First write the envisioned design front to end (docs/design/interactive-agent-communication.md), confirm it with the operator, then consult external models and agents on how to make it work, with an acceptance test.

**Evidence:**

<!-- Add evidence bullets as exploration progresses (file paths,
     commit hashes, test results). The filing-time recommendation
     can be revised before fw inception decide. -->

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

**Rationale**: this inception asked how an inbound message gets reliably into a running agent session and its answer back to the sender, every step reported and proven. Its consultation fed arc-011's confirmed requirements, and arc-011 has since built exactly that. It is proven every day by the two-agent message canary (T-3361): on 2026-12-26 04:23 UTC a probe from testdev-canary-a to testdev-canary-b went RECEIVED / STORED / HANDED_OVER / REPLIED in 14 s, with the never-sent control correctly red. Delivery into the main session was live-proven on 2026-11-12 (T-3711). Nothing remains to authorise here; a GO would authorise work arc-011 already carries.

**Date**: 2026-12-26T13:16:49Z

## Updates

<!-- Auto-populated by git mining at task completion.
     Manual entries optional during execution. -->

### 2026-10-03T20:15:55Z — status-update [task-update-agent]
- **Change:** status: captured → started-work

### 2026-12-26T13:16:49Z — inception-decision [inception-workflow]
- **Action:** Recorded inception decision
- **Decision:** NO-GO
- **Rationale:** this inception asked how an inbound message gets reliably into a running agent session and its answer back to the sender, every step reported and proven. Its consultation fed arc-011's confirmed requirements, and arc-011 has since built exactly that. It is proven every day by the two-agent message canary (T-3361): on 2026-12-26 04:23 UTC a probe from testdev-canary-a to testdev-canary-b went RECEIVED / STORED / HANDED_OVER / REPLIED in 14 s, with the never-sent control correctly red. Delivery into the main session was live-proven on 2026-11-12 (T-3711). Nothing remains to authorise here; a GO would authorise work arc-011 already carries.

### 2026-12-26T13:16:50Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed
- **Reason:** Inception decision: NO-GO

## Reviewer Verdict (v1.5)

- **Scan ID:** R-d9ed8e23
- **Timestamp:** 2026-12-26T13:16:51Z
- **Catalogue:** v1.3-seed
- **Overall:** PASS
- **Scope:** static anti-pattern scan; PASS means no anti-pattern was found, not that the criteria hold
- **Needs Human:** no
- **Findings:** none

## Recommendation Verdict (v1.0)

- **Scan ID:** RC-f96c0503
- **Timestamp:** 2026-12-26T13:16:51Z
- **Overall:** CONFIRMED
- **Claims:** 2

| Claim | Type | Status |
|-------|------|--------|
| `T-3361` | task | ✓ pass |
| `T-3711` | task | ✓ pass |
