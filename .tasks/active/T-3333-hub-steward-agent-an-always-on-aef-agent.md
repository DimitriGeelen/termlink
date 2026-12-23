---
id: T-3333
name: "Hub steward agent: an always-on AEF agent per hub that owns communication telemetry,
  surfaces urgent alarms, escalates accumulated stalls (comms audit arc), and hosts
  the learning from message traffic"
description: >
  Inception: Hub steward agent: an always-on AEF agent per hub that owns communication
  telemetry, surfaces urgent alarms, escalates accumulated stalls (comms audit arc),
  and hosts the learning from message traffic

status: captured
workflow_type: inception
owner: human
horizon: later
tags: []
components: []
related_tasks: []
created: 2026-10-03T14:54:07Z
last_update: 2026-12-23T20:24:52Z
date_finished:
revisit_at: 2027-03-23            # T-1451: set on DEFER decisions (operator ruling B, 2026-12-23; 90 days)
revisit_evidence_needed: "T-3714 step 3 (host-level reader over all sidecars) and the daily digest R-36 are built and running; then ask whether anything left needs judgement (an agent) rather than rules (code)"
# ── Inception scoring exception (T-2186 Slice 2 / T-2188). See 050-Inceptions.md §Scoring Exception. ──
target_blast_radius: 3            # int 0..9. Anticipated component count of the build work this inception would authorise on GO.
                                  # Substitutes for the absent components: list in the F8 cost formula (040). Required.
                                  # Guide: 0=docs only, 1=single file, 3=small subsystem (S), 5=cross-subsystem (M), 7=multi-arc (L), 9=framework-wide (XL).
voi_score: 0.5                    # agent-set (deliberate, not the placeholder) under operator delegation 2026-10-18: a new always-on agent per hub; overlaps the sidecar needs-attention list (R-37) and the canaries, so its distinct value is the escalation/learning role. — float 0..1. Value of Information — expected value of resolving this question,
                                  # independent of build cost. Higher when answer affects many tasks or unblocks a strategic decision. Required.
cost_estimate_proposed:
  - ts: '2026-12-12T18:52:47Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 3
      tier: 4
      effort: 6
    rationale: blast_radius=3 (target_blast_radius:inception-T-2189); tier=4 
      (workflow:inception); effort=6 (lines=120,acs=4)
    rubric_sha: e4a00f38e801
---

# T-3333: Hub steward agent: an always-on AEF agent per hub that owns communication telemetry, surfaces urgent alarms, escalates accumulated stalls (comms audit arc), and hosts the learning from message traffic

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

**Recommendation:** DEFER (operator ruling B, 2026-12-23; the agent's analysis recommended NO-GO, see below)

**Rationale:**

Operator idea 2026-10-03, out of T-3330 IW-1. Open: how urgent alarms surface (3a), how/where accumulated stalls escalate like audit warnings (3b), and who runs the observability database and learning (T-3319). Precedents on this host: framework-agent-systemd already runs always-on under systemd; audit-warning escalation exists (T-3260/T-3267 WARN ledger and filer). Needs external consultation (models and AEF) before a recommendation.

Updated 2026-12-23 (T-3990, research artifact below): since October the four steward functions have been built as code, not as an agent. Telemetry: each sidecar reports on itself, including its verdict history (T-3714 step 2, live). Alarms (3a): needs-attention, session-start alerts, runme and relay notices into the main session, canaries that file their own task. Stalls (3b): the 14-day WARN clock and escalation file, the unanswered-mail sweep, the sender's ladder and dead-letter. Learning: T-3319 GO, an evidence digest with AEF owning conclusions. The design since then keeps AI agents off such paths (CR-8.10) and asks for telemetry of the running process (T-3714). The real gaps are code: one host-level reader over all sidecars (T-3714 step 3), the daily digest R-36, and logs that keep more than ~11 h (T-4088). The external consultation the filing asked for was not run; this rests on what is built. If the operator would rather keep the idea until those three exist, DEFER (option B of the artifact) is the alternative.

**Evidence:**
- Research artifact: `docs/reports/T-3333-hub-steward.md` (function-by-function table, options A-C)
- `docs/reports/T-3714-operational-effectiveness.md` items 12-17 (step 3 host reader, step 5 R-36 digest)
- T-3319 Decision GO (2026-10-02); plan 14.10 (CR-8.10, no AI agent on the path)
- Live 2026-12-16..23: remote-inbox relay outage notices, runme start/finish notices, canary-filed task T-4087

<!-- Add evidence bullets as exploration progresses (file paths,
     commit hashes, test results). The filing-time recommendation
     can be revised before fw inception decide. -->

## Decisions

### 2026-12-23 — keep the idea until the host reader and digest exist (operator ruling)
- **Asked:** A NO-GO on a separate agent (agent's recommendation) / B DEFER until T-3714 step 3 and R-36 exist, then ask again / C GO on an agent per hub now / D run the external consultation first.
- **Operator, verbatim:** "b".
- **Chose:** B, DEFER; `revisit_at: 2027-03-23`, `revisit_evidence_needed` names the two builds. The decision is recorded by the operator on Watchtower (Tier 0).
- **Why (agent's reading):** the steward's functions exist as code today, but the two pieces that would show whether anything needs an agent (the host reader, the digest) are not built yet.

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

**Rationale**: Operator idea 2026-10-03, out of T-3330 IW-1. Open: how urgent alarms surface (3a), how/where accumulated stalls escalate like audit warnings (3b), and who runs the observability database and learning (T-3319). Precedents on this host: framework-agent-systemd already runs always-on under systemd; audit-warning escalation exists (T-3260/T-3267 WARN ledger and filer). Needs external consultation (models and AEF) before a recommendation.

Updated 2026-12-23 (T-3990, research artifact below): since October the four steward functions have been built as code, not as an agent. Telemetry: each sidecar reports on itself, including its verdict history (T-3714 step 2, live). Alarms (3a): needs-attention, session-start alerts, runme and relay notices into the main session, canaries that file their own task. Stalls (3b): the 14-day WARN clock and escalation file, the unanswered-mail sweep, the sender's ladder and dead-letter. Learning: T-3319 GO, an evidence digest with AEF owning conclusions. The design since then keeps AI agents off such paths (CR-8.10) and asks for telemetry of the running process (T-3714). The real gaps are code: one host-level reader over all sidecars (T-3714 step 3), the daily digest R-36, and logs that keep more than ~11 h (T-4088). The external consultation the filing asked for was not run; this rests on what is built. If the operator would rather keep the idea until those three exist, DEFER (option B of the artifact) is the alternative.

**Date**: 2026-12-23T20:24:52Z

## Updates

<!-- Auto-populated by git mining at task completion.
     Manual entries optional during execution. -->

### 2026-12-23T20:24:52Z — inception-decision [inception-workflow]
- **Action:** Recorded inception decision
- **Decision:** DEFER
- **Rationale:** Operator idea 2026-10-03, out of T-3330 IW-1. Open: how urgent alarms surface (3a), how/where accumulated stalls escalate like audit warnings (3b), and who runs the observability database and learning (T-3319). Precedents on this host: framework-agent-systemd already runs always-on under systemd; audit-warning escalation exists (T-3260/T-3267 WARN ledger and filer). Needs external consultation (models and AEF) before a recommendation.

Updated 2026-12-23 (T-3990, research artifact below): since October the four steward functions have been built as code, not as an agent. Telemetry: each sidecar reports on itself, including its verdict history (T-3714 step 2, live). Alarms (3a): needs-attention, session-start alerts, runme and relay notices into the main session, canaries that file their own task. Stalls (3b): the 14-day WARN clock and escalation file, the unanswered-mail sweep, the sender's ladder and dead-letter. Learning: T-3319 GO, an evidence digest with AEF owning conclusions. The design since then keeps AI agents off such paths (CR-8.10) and asks for telemetry of the running process (T-3714). The real gaps are code: one host-level reader over all sidecars (T-3714 step 3), the daily digest R-36, and logs that keep more than ~11 h (T-4088). The external consultation the filing asked for was not run; this rests on what is built. If the operator would rather keep the idea until those three exist, DEFER (option B of the artifact) is the alternative.

### 2026-12-23T20:24:52Z — status-update [task-update-agent]
- **Change:** horizon: now → later
- **Reason:** Inception decision: DEFER — parking task
