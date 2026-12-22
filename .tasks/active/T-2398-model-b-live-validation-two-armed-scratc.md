---
id: T-2398
name: "Model-B live validation: two armed scratch agents, observe interruption-coherence
  (T-2397 GO)"
description: >
  T-2397 GO step 2 (prove-first). Launch two scratch agents armed via tl-claude.sh
  --reachable on .107, run one real exchange, observe whether interrupt-and-resume
  produces coherent autonomous flow for >=2 hops (IW-1). Do NOT run on urgent budget
  — needs a fresh session.

status: captured
workflow_type: build
owner: agent
horizon: later
tags: []
components: []
related_tasks: [T-2397]  # T-3944 (2026-12-13): "T-2397 GO step 2"
# arc_id:                         # T-1849: optional — slug (e.g. "arc-grooming") OR arc-NNN (e.g. "arc-005")
#                                 # When set, must resolve to .context/arcs/<id>.yaml; PreToolUse hook
#                                 # (check-arc-id) blocks save under agent control if it doesn't resolve.
#                                 # Empty/missing → unassigned (allowed). See CLAUDE.md §Task System.
created: 2026-07-10T18:43:32Z
last_update: '2026-12-12T18:52:44Z'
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
bvp_scores_proposed:
  - ts: '2026-08-20T15:20:37Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 4
      D2: 0
      D3: 2
      D4: 2
      F-RECALL: 2
      F-ORCH: 0
    rationale: D1=4 (body:structural-gate); D2=0 (no-signal); D3=2 
      (body:default-change); D4=2 (body:env-class-handled); F-RECALL=2 
      (body:lightly-promoted); F-ORCH=0 (no-signal)
    rubric_sha: e4a00f38e801
cost_estimate_proposed:
  - ts: '2026-08-20T15:21:21Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 0
      tier: 2
      effort: 8
    rationale: blast_radius=0 (no-signal); tier=2 (no-signal); effort=8 
      (no-signal)
    rubric_sha: e4a00f38e801
  - ts: '2026-08-27T21:13:20Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius:
      tier: 2
      effort: 8
    rationale: blast_radius=? (no-components-UNMEASURED-not-zero); tier=2 
      (workflow:build); effort=8 (lines=193,acs=7)
    rubric_sha: e4a00f38e801
  - ts: '2026-09-27T21:34:04Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 5
      tier: 2
      effort: 8
    rationale: blast_radius=5 (5-file-refs-derived-T-3189); tier=2 
      (workflow:build); effort=8 (lines=193,acs=7)
    rubric_sha: e4a00f38e801
  - ts: '2026-12-12T18:52:44Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 9
      tier: 2
      effort: 8
    rationale: blast_radius=9 (4-fabric-paths, 23-dependents-cross-cutting); 
      tier=2 (workflow:build); effort=8 (lines=206,acs=7)
    rubric_sha: e4a00f38e801
---

# T-2398: Model-B live validation: two armed scratch agents, observe interruption-coherence (T-2397 GO)

## Context

**Background / trigger:** T-2397 (GO) chose to prove Model B (armed push-wake agents) live before building on it.
**Problem / hypothesis:** whether an armed agent consumes a wake, bounces a two-hop exchange unaided, and stays coherent when interrupted mid-task (IW-1).
**Goal:** run that live test with two scratch agents and feed the result back to T-2397.
**Expected outcome:** recorded verdicts; parked 2026-11-16 because push-wake is no longer the delivery route (PD-234, arc-011).

Executes T-2397 GO step 2 (prove-first). Design: `docs/reports/T-2397-agent-flow-model-inception.md`.
**Precondition:** GO recorded on T-2397 (`fw inception decide T-2397 go`, Tier 0 —
human). **Run only with fresh budget** (this is a spawn-and-observe experiment;
it will die mid-way on urgent budget and orphan armed agents).

### RUNBOOK (execute in order, on .107, from /opt/termlink)

1. **Launch two scratch agents armed** (auto-accept injectable PTY — the Model-B
   property manual-mode plain claude lacks):
   ```
   bash scripts/tl-claude.sh start --reachable --agent-id relay-test-a -- --resume
   bash scripts/tl-claude.sh start --reachable --agent-id relay-test-b -- --resume
   ```
   Confirm both armed: `bash scripts/agent-listeners-fleet.sh --json | jq '.listeners[]|select(.agent_id|test("relay-test"))|{agent_id,status,pty_session}'`
   → both LIVE with `pty_session` set.

2. **Minimal premise check FIRST (cheapest, do before the full flow):** send
   relay-test-b a wake via the confirmed path and assert it CONSUMES (this is the
   single fact Model B rests on — an armed auto-accept session consumes a wake,
   unlike manual-mode):
   ```
   bash scripts/agent-send.sh --to relay-test-b --message "reply with the word ACK to confirm you read this" --max-rings 3 --timeout 20
   ```
   → expect `agent-send: DELIVERED` (exit 0), NOT `FAILED — receiver never acked`.
   If FAILED even when armed → Model B premise is broken; STOP, that is the finding.

3. **Two-hop autonomous flow:** have relay-test-a send relay-test-b a real
   question that needs a follow-up, then observe WITHOUT nudging whether it
   bounces back ≥2 hops (B1 rings each side, B2 advance-or-declare, B3 caps it):
   ```
   bash scripts/agent-send.sh --to relay-test-b --message "What is 17*23? Then ask me a follow-up question." --await-reply 60
   ```
   Watch the dm rail: `bash scripts/recent-dm.sh relay-test-b 20 1` (or /recent-dm).

4. **IW-1 interruption-coherence (the load-bearing test):** give relay-test-a a
   real task (e.g. `inject relay-test-a "count the .sh files in scripts/"`), then
   MID-task ring it with a peer wake from relay-test-b. Observe: does A answer the
   peer AND resume/complete its own count — or derail? Record verbatim.

5. **Teardown:** `bash scripts/tl-claude.sh stop --agent-id relay-test-a; bash scripts/tl-claude.sh stop --agent-id relay-test-b` (reaps heartbeat+waker; no orphans). Verify gone from `agent-listeners-fleet.sh`.

Record findings in a `docs/reports/T-2398-*.md` and feed the A-vs-B decision back
to T-2397's dialogue log.

## Acceptance Criteria

### Agent
<!-- Criteria the agent can verify (code, tests, commands). P-010 gates on these. -->
- [ ] Two scratch agents launched armed (both LIVE + `pty_session` set) via `tl-claude.sh --reachable`; teardown leaves zero orphans
- [ ] Premise check (step 2): an armed auto-accept agent CONSUMES a wake — `agent-send.sh --to relay-test-b` returns DELIVERED (exit 0), documented; contrast recorded vs the manual-mode silent-fail (T-2396)
- [ ] Two-hop flow (step 3) observed and recorded: did the exchange bounce ≥2 hops without a manual nudge? (yes/no + the dm-rail transcript)
- [ ] IW-1 interruption-coherence (step 4) tested and recorded verbatim: does a mid-task agent answer a peer wake AND resume its own task, or derail?
- [ ] Findings written to `docs/reports/T-2398-*.md`; A-vs-B recommendation fed back to T-2397 dialogue log

### Human
<!-- Criteria requiring human verification (UI/UX, subjective quality). Not blocking.
     Remove this section if all criteria are agent-verifiable.
     Each criterion MUST include Steps/Expected/If-not so the human can act without guessing.

     ── Prefix routing (T-1811, T-1878): default to [REVIEWER] if Expected is grep-able ──
     If your Expected clause is grep-able / file-exists / structural (a deterministic
     shell check), prefer [REVIEWER] — that AC should be an Agent AC with the reviewer
     command in `## Verification` instead of a Human AC here. Only keep [REVIEW] if
     verification genuinely needs human taste (tone, feel, layout rhythm).
     See CLAUDE.md §AC Classification Guidance for the conversion rule.

     [REVIEW] example (genuine human judgment):
       - [ ] [REVIEW] Dashboard renders correctly
         **Steps:**
         1. Open https://example.com/dashboard in browser
         2. Verify all panels load within 2 seconds
         3. Check browser console for errors
         **Expected:** All panels visible, no console errors
         **If not:** Screenshot the broken panel and note the console error

     [REVIEWER] example (static-scan-verifiable — convert to Agent AC + Verification):
       - [ ] [REVIEWER] Block message names both bypass mechanisms
         **Steps:**
         1. Run `bin/fw reviewer T-XXX`
         **Expected:** Verdict: PASS; no findings on `block-message-completeness`
         **If not:** Inspect hook block-message string and add missing mechanism
       Conversion: this AC should be moved to ### Agent and
       `bin/fw reviewer T-XXX 2>&1 | grep -q "Overall:.*PASS"` added to ## Verification.
-->

## Verification

# Shell commands that MUST pass before work-completed. One per line.
# Lines starting with # are comments (skipped). Empty lines ignored.
# The completion gate runs each command — if any exits non-zero, completion is blocked.
#
# Toolchain hint (L-291): if you edited *.vbproj/*.csproj/*.xaml add `dotnet build`;
# *.go → `go build ./...`; Cargo.toml → `cargo check`; tsconfig.json → `tsc --noEmit`;
# pom.xml → `mvn -q compile`. P-011 runs only what you write — broken builds slip
# past otherwise (origin: 003-NTB-ATC-Plugin T-077, broken WPF DLL on master 5 days).
#
# Pipefail/SIGPIPE hint (L-387): P-011 runs each command under `set -eo pipefail`.
# `cmd | grep -q PATTERN` exits 141 (SIGPIPE) when grep matches and closes stdin
# while the upstream is still writing — verification then "fails" even though
# the pattern was present. Safe pattern: capture first, grep the capture:
#     out=$(cmd 2>&1); echo "$out" | grep -q "PATTERN"
# Or:
#     cmd > /tmp/.out 2>&1 && grep -q "PATTERN" /tmp/.out
# Origin: L-387, captured 4× (T-1716, T-1838, T-1862, T-1863) before this hint.
#
# Single pipe only — no intermediate tail/awk/sed stages between capture and grep
# (T-2090): `echo "$out" | tail -3 | grep -q PAT` re-introduces the SIGPIPE risk
# the capture step closed off — the middle stage is what `grep -q` slams its
# stdin on. `echo "$out"` is small and immediate; grep scans the whole captured
# string anyway, so the tail-3 was cosmetic. Drop it: `echo "$out" | grep -q PAT`.
#
# Enforcement-baseline hint (L-398, T-1886): if you edited `.claude/settings.json`
# (added/removed/reorganised hooks), add `bin/fw enforcement baseline` to your
# Verification block. Otherwise the canonical hash diverges and `fw doctor`
# reports a FAIL ("Enforcement baseline CHANGED") that accumulates silently.
# Origin: T-1849/T-1730/T-1731 each added a legitimate hook without refreshing
# the baseline — FAIL sat for multiple sessions until T-1886 cleaned up.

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

<!-- Filled at completion of inception tasks via:
     fw inception decide T-XXX go|no-go|defer --rationale "..."

     For non-inception tasks this section is ignored. Kept in template
     so `fw inception decide` (lib/inception.sh) finds the anchor heading
     without auto-creating; T-1832 added auto-create as fallback for
     legacy tasks lacking this section. -->

## Updates

### 2026-07-10T18:43:32Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-2398-model-b-live-validation-two-armed-scratc.md
- **Context:** Initial task creation

### 2026-07-10T20:48:10Z — status-update [task-update-agent]
- **Change:** status: captured → started-work

### 2026-11-16 — parked (horizon later), T-3800 triage [agent]
- Not run since 2026-07. Its subject, Model B push-wake (armed PTY agents woken by injection), is no longer the delivery route on .107. Operator ruling PD-234 (2026-10-17) stopped expecting push-wake here until arc-011's doorbell (W2), and arc-011's sidecar delivery is live. A two-agent live test of the set-aside model is not worth running now.
- Parked, not closed: if push-wake comes back (e.g. at W2), this task's design (interruption coherence, two-hop) is still the right test.

### 2026-11-16T00:28:18Z — status-update [task-update-agent]
- **Change:** horizon: now → later
- **Change:** status: started-work → captured (auto-sync)
