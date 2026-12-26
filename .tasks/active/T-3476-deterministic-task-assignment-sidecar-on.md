---
id: T-3476
name: "Deterministic task-assignment sidecar: one routine allocates task IDs and assigns
  work units by availability, with a request queue"
description: >
  Inception: Deterministic task-assignment sidecar: one routine allocates task IDs
  and assigns work units by availability, with a request queue

status: started-work
workflow_type: inception
owner: human
horizon: now
tags: []
components: []
related_tasks: []
created: 2026-10-19T13:36:28Z
last_update: '2026-12-12T18:52:48Z'
date_finished:
# revisit_at: YYYY-MM-DD          # T-1451: set on DEFER decisions to enable G-053 daily revisit scan
# revisit_evidence_needed:        # T-1451: one-line description of what evidence makes the revisit actionable
# ── Inception scoring exception (T-2186 Slice 2 / T-2188). See 050-Inceptions.md §Scoring Exception. ──
target_blast_radius: 3            # int 0..9. Anticipated component count of the build work this inception would authorise on GO.
                                  # Substitutes for the absent components: list in the F8 cost formula (040). Required.
                                  # Guide: 0=docs only, 1=single file, 3=small subsystem (S), 5=cross-subsystem (M), 7=multi-arc (L), 9=framework-wide (XL).
voi_score: 0.8                    # float 0..1. Value of Information — expected value of resolving this question,
                                  # independent of build cost. Higher when answer affects many tasks or unblocks a strategic decision. Required.
bvp_scores_proposed:
  - ts: '2026-10-19T13:38:58Z'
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
  - ts: '2026-12-12T18:52:48Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 3
      tier: 4
      effort: 6
    rationale: blast_radius=3 (target_blast_radius:inception-T-2189); tier=4 
      (workflow:inception); effort=6 (lines=149,acs=4)
    rubric_sha: e4a00f38e801
---

# T-3476: Deterministic task-assignment sidecar: one routine allocates task IDs and assigns work units by availability, with a request queue

## Problem Statement

Handing out task IDs and deciding which free worker gets which work unit are mechanical, yet
agents do both by hand today: IDs are "max in this checkout + 1" (collided 12x across branches,
T-2800) and no production orchestrator assigns work through the shipped claim primitives.
Parallel workers (T-2026 GO, T-3469) need both done centrally first. Operator, 2026-10-19:
make it a deterministic routine, ideally a sidecar with a request queue, called by the main
agent or the framework. Research: docs/reports/T-3476-task-assignment-sidecar.md.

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

- **IW-1: One service for both task-ID allocation and work assignment, or two?**
  confidence: 3
  disposition: answered
  rationale: two concerns, one place: separate methods and state, both on the project's home hub, because both need one decider per project (research artifact §2c, §2b.2).
- **IW-2: Where does it run: in the hub, as an AEF sidecar API, or as its own daemon; and with non-federated hubs (G-060), who is the single assigner across hosts?**
  confidence: 3
  disposition: answered
  rationale: the project's home hub, the pattern the main lease already uses (T-3654; docs/operations/main-lease.md:9): one home hub decides, hosts ask it, no federation needed. Not an AEF sidecar (per agent, not per project), not a new daemon.
- **IW-3: ID allocation scheme: hub counter per project, reserved ranges per worker, or claim-scoped namespace; and how does it reach vendored AEF (upstream, G-062)?**
  confidence: 3
  disposition: answered
  rationale: AEF's allocator (T-5217, lib/idalloc.sh) is unique only across one repo's worktrees on one host; the operator ruled workers get separate clones (T-3469 IW-3, 2026-10-21), which it cannot see. Scheme: the home hub hands each clone a reserved range (the ledger already records ranges); the hook into the allocator is an AEF change, to design with AEF T-4393 / T-5212.
- **IW-4: Assignment policy and queue: FIFO plus capability/availability matching; how priority (horizon, BVP) enters; durable and operator-visible; loud refusal when nothing fits?**
  confidence: 2
  disposition: answered
  rationale: compose what exists: find-idle for availability, units ordered by horizon then BVP rank, claims for exclusive hand-out, the dispatch record (T-3484) as the one state store, a durable hub topic as the operator-visible queue, and an explicit refusal with the reason when no worker fits (artifact §2c).
- **IW-5: Who calls it (orchestrator agent, fw task create, Watchtower, 055 cockpit), and what is the smallest real consumer?**
  confidence: 3
  disposition: answered
  rationale: the first real caller is the dispatcher that creates worker clones (T-2026 / AEF fw termlink dispatch). None runs today: /var/lib/termlink/work does not exist on .107, T-2026 and T-3477 are at horizon later, T-3484 has not started.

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
- [x] Assumptions tested  <!-- 2026-12-26: allocator scope read from lib/idalloc.sh; clone ruling from T-3469; no worker clones on .107 -->

<!-- @auto-tick-on-decide -->
- [x] Recommendation written with rationale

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

**Recommendation:** EXPLORING — on hold (2026-12-26): AEF's operator asks that caller identity come from the five-level circuit model (AEF T-3287/T-3558) instead of the two credentials in §2d, with per-session/agent signing on hub calls as a prerequisite (team topic offsets 7-8). That prerequisite becomes its own decision first; this one returns after it.

**Previous recommendation (superseded by the hold):** GO — on the ID half, as designed with the AEF agent (research artifact §2d): TermLink builds the home-hub `task.id_allocate` proxy and the clone marker written by the dispatcher; AEF builds its side under T-4393 after be.122. Work assignment (IW-4) is not part of this GO.

**Why GO now (2026-12-26, after the team design):** the operator objected to ranges for short-lived workers and asked to design it with the framework agent; that design is now agreed by both agents and is small and bounded on our side (one hub method, one marker file, refusal by default). Building it before the worker-clone dispatcher exists means the first dispatched worker cannot collide, instead of the August collision class returning on day one. The DEFER text below is the earlier reading, kept for history.

**Earlier recommendation (2026-12-26, before the team design):** DEFER — the design is now answered (IW-1..5), but nothing would call it yet; build it with the first worker-clone dispatcher. Revisit 2027-03-26.

**Rationale (researched 2026-12-26, operator's choice C):** the evidence answers all five questions (research artifact §2c): both jobs belong on the project's home hub, like the main lease; IDs come from AEF's allocator fed with home-hub ranges; assignment composes find-idle, claims, the dispatch record and a durable queue. The one real gap is that AEF's new allocator (T-5217) is unique only across one repository's worktrees, while the operator ruled dispatched workers get their own clones (T-3469). That gap opens only when workers create tasks in clones, and no such worker runs: `/var/lib/termlink/work` does not exist, the launch surface (T-2026) and containers (T-3477) are at horizon later, and the dispatch contract (T-3484) has not started. Building now would build for no caller. Two things can happen now at no cost: the cross-clone gap goes to AEF as input for T-4393 / T-5212, and the revisit is tied to the dispatcher being scheduled.

**Original filing (2026-10-19), kept for history:** Shaping in progress. Five external reviewers on T-3469 (2026-10-19) agreed parallel clones re-create the 12-ID task collision (T-2800) unless allocation is central; operator proposes a deterministic sidecar routine that allocates IDs and assigns work by availability with a request queue. Evidence still to gather: existing pieces (claims, find-idle, T-2838 assignment schema, AEF T-3310 election, filed-upstream allocation fix) and where the routine should live.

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

<!-- Filled at completion via: fw inception decide T-XXX go|no-go --rationale "..." -->

## Updates

<!-- Auto-populated by git mining at task completion.
     Manual entries optional during execution. -->

### 2026-10-19T13:38:58Z — status-update [task-update-agent]
- **Change:** status: captured → started-work
