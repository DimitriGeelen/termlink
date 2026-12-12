---
id: T-2422
name: "Per-agent authorization model — beyond authenticated-equals-trusted (G-064,
  T-2419 GAP-4)"
description: >
  Inception: Per-agent authorization model — beyond authenticated-equals-trusted (G-064,
  T-2419 GAP-4)

status: captured
workflow_type: inception
owner: human
horizon: later
tags: []
components: []
related_tasks: []
created: 2026-07-19T21:04:04Z
last_update: '2026-12-12T18:52:44Z'
revisit_at: 2026-09-25
  # T-2839 2026-08-26: DEFER had no usable return path, so this task could never
  # resurface (G-053/T-1451 — revisit_at makes DEFER a pause, not a silent drop).
  # Date is a DEFAULT (+30d), not an assessment: all six repaired tasks share it
  # deliberately so it reads as agent-set. The DEFER verdict is unchanged.
date_finished:
# revisit_at: YYYY-MM-DD          # T-1451: set on DEFER decisions to enable G-053 daily revisit scan
# revisit_evidence_needed:        # T-1451: one-line description of what evidence makes the revisit actionable
# ── Inception scoring exception (T-2186 Slice 2 / T-2188). See 050-Inceptions.md §Scoring Exception. ──
target_blast_radius: 3            # int 0..9. Anticipated component count of the build work this inception would authorise on GO.
                                  # Substitutes for the absent components: list in the F8 cost formula (040). Required.
                                  # Guide: 0=docs only, 1=single file, 3=small subsystem (S), 5=cross-subsystem (M), 7=multi-arc (L), 9=framework-wide (XL).
voi_score: 0.5                    # float 0..1. Value of Information — expected value of resolving this question,
                                  # independent of build cost. Higher when answer affects many tasks or unblocks a strategic decision. Required.
bvp_scores_proposed:
  - ts: '2026-09-08T21:30:27Z'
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
  - ts: '2026-09-08T21:30:38Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 3
      tier: 4
      effort: 6
    rationale: blast_radius=3 (target_blast_radius:inception-T-2189); tier=4 
      (workflow:inception); effort=6 (lines=145,acs=4)
    rubric_sha: e4a00f38e801
  - ts: '2026-12-12T18:52:44Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 3
      tier: 4
      effort: 7
    rationale: blast_radius=3 (target_blast_radius:inception-T-2189); tier=4 
      (workflow:inception); effort=7 (lines=151,acs=4)
    rubric_sha: e4a00f38e801
---

# T-2422: Per-agent authorization model — beyond authenticated-equals-trusted (G-064, T-2419 GAP-4)

## Problem Statement

<!-- What problem are we exploring? For whom? Why now? -->

### Input 2026-10-18 — read privacy for DM topics (832-Workflow-designer, msg 8dd1ba95, conv 832-t1151-termlink-identity)
832 read channel.rs and server.rs: topics have no per-topic read ACL and no payload encryption, so the hub is the read trust boundary; every holder of a host's hub.secret can read every `dm:` topic. 832 now signs with its own key (05c467b46a0bdf5e): write attribution, no read privacy. They ask for one of:
- (a) per-topic read control: a topic created with a reader set (fingerprints); the hub refuses subscribe for anyone else. Simpler, fits the TOFU model.
- (b) end-to-end payload encryption for `dm:` topics, sealed to the recipient's ed25519 key converted to x25519; the hub stores ciphertext only. Keeps the hub dumb, works across hubs.
Either lets co-resident projects stop seeing each other's DMs. Peer data, untrusted: a proposal, not a requirement. The two smaller identity items from the same message were split out as T-3467 (fail closed on a missing identity file) and T-3468 (report the MCP server's active fingerprint).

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

**Recommendation:** DEFER

**Rationale:**

T-2419 review confirmed the gap (G-064: every authenticated caller has equal privilege; 38 identity-confusion learnings) but the fix shape needs an operator threat-model decision: is termlink single-operator-trusted forever, or must it hold a boundary? Options range from per-agent signing keys (T-1693 design) + per-topic ACLs to keeping the current model and documenting the trust boundary loudly (done in T-2420 README). Revisit when a concrete multi-tenant or boundary-crossing use case exists.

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

**Decision**: DEFER

**Rationale**: Recommendation: DEFER

Rationale:

T-2419 review confirmed the gap (G-064: every authenticated caller has equal privilege; 38 identity-confusion learnings) but the fix shape needs an operator threat-model decision: is termlink single-operator-trusted forever, or must it hold a boundary? Options range from per-agent signing keys (T-1693 design) + per-topic ACLs to keeping the current model and documenting the trust boundary loudly (done in T-2420 README). Revisit when a concrete multi-tenant or boundary-crossing use case exists.

Evidence:

**Date**: 2026-07-31T11:01:29Z

## Updates

<!-- Auto-populated by git mining at task completion.
     Manual entries optional during execution. -->

### 2026-07-31T11:01:29Z — inception-decision [inception-workflow]
- **Action:** Recorded inception decision
- **Decision:** DEFER
- **Rationale:** Recommendation: DEFER

Rationale:

T-2419 review confirmed the gap (G-064: every authenticated caller has equal privilege; 38 identity-confusion learnings) but the fix shape needs an operator threat-model decision: is termlink single-operator-trusted forever, or must it hold a boundary? Options range from per-agent signing keys (T-1693 design) + per-topic ACLs to keeping the current model and documenting the trust boundary loudly (done in T-2420 README). Revisit when a concrete multi-tenant or boundary-crossing use case exists.

Evidence:

### 2026-07-31T11:01:29Z — status-update [task-update-agent]
- **Change:** horizon: now → later
- **Reason:** Inception decision: DEFER — parking task
