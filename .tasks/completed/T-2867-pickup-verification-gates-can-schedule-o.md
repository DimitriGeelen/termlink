---
id: T-2867
name: "Pickup: Verification gates can schedule operator-facing harnesses: proposal
  for (from termlink)"
description: >
  Auto-created from pickup envelope. Source: termlink. Type: feature-proposal.

status: work-completed
workflow_type: inception
owner: agent
horizon: null
tags: [pickup, feature-proposal]
components: []
related_tasks: []
created: 2026-08-31T13:21:02Z
last_update: 2026-12-13T15:41:04Z
date_finished: 2026-12-13T15:41:04Z
# revisit_at: YYYY-MM-DD          # T-1451: set on DEFER decisions to enable G-053 daily revisit scan
# revisit_evidence_needed:        # T-1451: one-line description of what evidence makes the revisit actionable
# ── Inception scoring exception (T-2186 Slice 2 / T-2188). See 050-Inceptions.md §Scoring Exception. ──
target_blast_radius: 3            # int 0..9. Anticipated component count of the build work this inception would authorise on GO.
                                  # Substitutes for the absent components: list in the F8 cost formula (040). Required.
                                  # Guide: 0=docs only, 1=single file, 3=small subsystem (S), 5=cross-subsystem (M), 7=multi-arc (L), 9=framework-wide (XL).
voi_score: 0.5                    # float 0..1. Value of Information — expected value of resolving this question,
                                  # independent of build cost. Higher when answer affects many tasks or unblocks a strategic decision. Required.
bvp_scores_proposed:
  - ts: '2026-09-08T21:30:31Z'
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
  - ts: '2026-12-13T15:41:01Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 2
      D2: 2
      D3: 2
      D4: 2
      F-RECALL: 2
    rationale: D1=2 (no-signal); D2=2 (no-signal); D3=2 (no-signal); D4=2 
      (no-signal); F-RECALL=2 (no-signal)
    rubric_sha: e4a00f38e801
cost_estimate_proposed:
  - ts: '2026-09-08T21:30:40Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 3
      tier: 4
      effort: 6
    rationale: blast_radius=3 (target_blast_radius:inception-T-2189); tier=4 
      (workflow:inception); effort=6 (lines=118,acs=4)
    rubric_sha: e4a00f38e801
---

# T-2867: Pickup: Verification gates can schedule operator-facing harnesses: proposal for (from termlink)

## Problem Statement

Source envelope: `.context/pickup/processed/P-054-feature-proposal.yaml` (2026-08-31T13:20:06Z). An opencode agent in 0506-Voxtype-extention found that a P-011 verification command (a regression harness) hijacked the operator's live desktop: it switched the session-wide default microphone, drove the production daemon, injected keystrokes on the real display and replaced the clipboard. It fixed this in its own project (an isolated harness with a `--check-isolation` self-audit that runs first) and proposed three framework changes:
1. P-011 verification lines gain an operator-safety class: a harness ships a self-audit the gate runs first.
2. `fw doctor` / audit flag verification blocks that call scripts touching session-global state without such an audit.
3. A handbook rule that such harnesses are a different safety class from unit-test runners.

The envelope is addressed "To: aef / framework-agent-systemd". It landed in TermLink's pickup inbox only because it travelled `opencode -> sudo termlink exec framework-agent-systemd -> fw pickup send`. Its twin T-2868 (same envelope, 59 s later, the T-2870 cron race) was never committed, so T-2867 is the only record. Filled in 2026-12-13 under T-4001 (audit finding C-006).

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

- **IW-1: Is this TermLink's to build, or does it belong to the project it was addressed to?**
  confidence: 3
  disposition: answered
  rationale: P-054 payload names "To: aef / framework-agent-systemd" and all three proposals change AEF-owned code or text (P-011 gate in update-task.sh, fw doctor/audit, the handbook); TermLink only received it in transit. Vendored-code edits here would be erased by the next re-vendor (G-062).
- **IW-2: Does TermLink need its own local rule meanwhile?**
  confidence: 2
  disposition: answered
  rationale: TermLink already carries the same class of rule for its own risky runs: canary hand runs only via systemd-run, never from a Claude session; tests never drive the real hub `supervisor::run` loop (CLAUDE.md rule 5, T-3293); per-project tmux servers instead of the shared default (T-3806). No TermLink verification block is known to touch a desktop session; this host runs no operator desktop.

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
- The proposal asks for a change TermLink owns (its crates, scripts or project rules), with a bounded fix path

**NO-GO if:**
- The proposal asks for changes to code or text another project owns; then it is forwarded to that project, not built here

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

<!-- REQUIRED before fw inception decide. Write your recommendation here (T-974).
     Watchtower reads this section — if it's empty, the human sees nothing.
     Format:
     **Recommendation:** GO / NO-GO / DEFER
     **Rationale:** Why (cite evidence from exploration)
     **Evidence:**
     - Finding 1
     - Finding 2
-->

**Recommendation:** NO-GO (as TermLink work); forward to AEF

**Rationale:** The proposal was addressed to AEF and all three asks change AEF-owned parts: the P-011 verification gate, fw doctor/audit, the handbook (IW-1). TermLink received it only because the message travelled through `termlink exec`. Building it here would mean editing vendored code that the next re-vendor erases (G-062). TermLink already has its own rules of this class (IW-2), so nothing local is missing meanwhile. The right outcome is that AEF holds the proposal and decides it.

**Evidence:**
- `.context/pickup/processed/P-054-feature-proposal.yaml`: "To: aef / framework-agent-systemd"; transit "opencode -> sudo termlink exec framework-agent-systemd -> fw pickup send"
- T-2870: T-2867 and T-2868 are the race duplicates of this one envelope (13:21:02 / 13:22:01); T-2868 was never committed
- 2026-12-13: asked AEF over the sidecar whether it already holds the proposal (client_msg_id 1a9d9645); answer and AEF task id to be recorded here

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

**Rationale**: The proposal was addressed to AEF and all three asks change AEF-owned parts: the P-011 verification gate, fw doctor/audit, the handbook (IW-1). TermLink received it only because the message travelled through `termlink exec`. Building it here would mean editing vendored code that the next re-vendor erases (G-062). TermLink already has its own rules of this class (IW-2), so nothing local is missing meanwhile. The right outcome is that AEF holds the proposal and decides it.

**Date**: 2026-12-13T15:40:58Z

## Updates

<!-- Auto-populated by git mining at task completion.
     Manual entries optional during execution. -->

### 2026-12-13T15:40:58Z — inception-decision [inception-workflow]
- **Action:** Recorded inception decision
- **Decision:** NO-GO
- **Rationale:** The proposal was addressed to AEF and all three asks change AEF-owned parts: the P-011 verification gate, fw doctor/audit, the handbook (IW-1). TermLink received it only because the message travelled through `termlink exec`. Building it here would mean editing vendored code that the next re-vendor erases (G-062). TermLink already has its own rules of this class (IW-2), so nothing local is missing meanwhile. The right outcome is that AEF holds the proposal and decides it.

### 2026-12-13T15:40:59Z — status-update [task-update-agent]
- **Change:** status: captured → started-work
- **Change:** horizon: next → now (auto-sync)
- **Reason:** Inception decision in progress

### 2026-12-13T15:41:04Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed
- **Reason:** Inception decision: NO-GO

## Reviewer Verdict (v1.5)

- **Scan ID:** R-8b6f9c16
- **Timestamp:** 2026-12-13T15:41:06Z
- **Catalogue:** v1.3-seed
- **Overall:** PASS
- **Scope:** static anti-pattern scan; PASS means no anti-pattern was found, not that the criteria hold
- **Needs Human:** no
- **Findings:** none

## Recommendation Verdict (v1.0)

- **Scan ID:** RC-40c556b3
- **Timestamp:** 2026-12-13T15:41:06Z
- **Overall:** CONTRADICTED
- **Claims:** 4

| Claim | Type | Status |
|-------|------|--------|
| `.context/pickup/processed/P-054-feature-proposal.yaml` | file | ✓ pass |
| `T-974` | task | ✓ pass |
| `T-2870` | task | ✓ pass |
| `T-2868` | task | ✗ fail — no task file in .tasks/{active,completed}/ |
