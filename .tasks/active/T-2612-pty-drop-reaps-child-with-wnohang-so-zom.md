---
id: T-2612
name: "PTY Drop reaps child with WNOHANG so zombie is never collected"
description: >
  Drop for PtySession sends SIGKILL then waitpid with WNOHANG, which returns before
  the kernel reaps the just-killed child, leaking a zombie per dropped session.

status: captured
workflow_type: build
owner: agent
horizon: now
tags: []
components: []
related_tasks: []
# arc_id:                         # T-1849: optional — slug (e.g. "arc-grooming") OR arc-NNN (e.g. "arc-005")
#                                 # When set, must resolve to .context/arcs/<id>.yaml; PreToolUse hook
#                                 # (check-arc-id) blocks save under agent control if it doesn't resolve.
#                                 # Empty/missing → unassigned (allowed). See CLAUDE.md §Task System.
created: 2026-08-11T16:52:30Z
last_update: '2026-12-12T18:52:45Z'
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
  - ts: '2026-09-08T21:30:29Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 4
      D2: 0
      D3: 2
      D4: 2
      F-RECALL: 0
      F-ORCH: 0
    rationale: D1=4 (body:structural-gate); D2=0 (no-signal); D3=2 
      (body:default-change); D4=2 (body:env-class-handled); F-RECALL=0 
      (no-signal); F-ORCH=0 (no-signal)
    rubric_sha: e4a00f38e801
  - ts: '2026-11-02T00:11:32Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 3
      D2: 0
      D3: 0
      D4: 0
      F-RECALL: 0
    rationale: D1=3 (body:test-or-audit-check); D2=0 (no-signal); D3=0 
      (no-signal); D4=0 (no-signal); F-RECALL=0 (no-signal)
    rubric_sha: e4a00f38e801
cost_estimate_proposed:
  - ts: '2026-09-08T21:30:39Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius:
      tier: 2
      effort: 8
    rationale: blast_radius=? (no-components-UNMEASURED-not-zero); tier=2 
      (workflow:build); effort=8 (lines=164,acs=6)
    rubric_sha: e4a00f38e801
  - ts: '2026-09-27T21:34:05Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 1
      tier: 2
      effort: 8
    rationale: blast_radius=1 (1-file-ref-derived-T-3189); tier=2 
      (workflow:build); effort=8 (lines=164,acs=6)
    rubric_sha: e4a00f38e801
  - ts: '2026-12-12T18:52:45Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 9
      tier: 2
      effort: 8
    rationale: blast_radius=9 (1-fabric-paths, 180-dependents-cross-cutting); 
      tier=2 (workflow:build); effort=8 (lines=176,acs=6)
    rubric_sha: e4a00f38e801
---

# T-2612: PTY Drop reaps child with WNOHANG so zombie is never collected

## Context

**Background / trigger:** Code-reading finding: `Drop for PtySession` reaped the child with a single `WNOHANG` waitpid right after SIGKILL (original analysis below).
**Problem / hypothesis:** WNOHANG returns before the kernel has turned the killed child into a zombie, so nothing is reaped and every dropped PTY session leaks a zombie until the host exits.
**Goal:** Drop reliably reaps its child without ever hanging.
**Expected outcome:** No zombie after Drop, proven by a real-PTY test, with a bounded reap and pid-safety reasoning recorded.

Original analysis — `Drop for PtySession` (crates/termlink-session/src/pty.rs ~456-466) does:
```
libc::kill(pid, libc::SIGKILL);
let mut status = 0;
libc::waitpid(pid, &mut status, libc::WNOHANG);
```
The comment says "Reap to avoid zombie processes," but `WNOHANG` returns
immediately — right after `SIGKILL` the kernel has almost never delivered the
signal and transitioned the child to a zombie yet, so `waitpid` returns 0 and
reaps nothing. Every dropped PTY session (normal churn on the charter verb-4
"control terminal sessions" path) leaks a zombie until the host process exits.
DELICATE: a naive blocking `waitpid(pid, .., 0)` fixes the common case but must
consider (a) the child being a process-group leader with its own children —
SIGKILL to the leader does not kill the group; consider `kill(-pgid, SIGKILL)`;
(b) pid-recycle safety (only reap a pid we own); (c) Drop runs synchronously, so
a bounded/non-hanging reap is required.

## Acceptance Criteria

### Agent
- [x] `Drop for PtySession` reliably reaps the child (no lingering zombie) after SIGKILL — verified by a test that spawns a real PTY, drops it, and asserts the pid is reaped (waitpid returns ECHILD / the pid is gone) (evidence: `pty::tests::drop_leaves_no_zombie_for_a_spawned_session` (T-2581) passes 2026-11-02; Drop calls `reap_child_bounded`, commit 11ce67e6c T-2737)
- [x] The reap cannot hang Drop indefinitely (bounded wait or guaranteed-terminated precondition documented) (evidence: `REAP_BUDGET` = 100ms in crates/termlink-session/src/pty.rs, TimedOut path logs a warn; `bounded_reap_times_out_against_a_live_child` passes)
- [ ] Process-group and pid-recycle safety considered and documented in the Decisions section
- [x] `cargo test -p termlink-session` passes (evidence: 2026-11-02 T-3648 run — 589 lib tests + 5 other suites, 0 failed)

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

**Symptom:** Each dropped PTY session leaks a zombie child process; over a
long-lived hub with normal session churn the process table fills with `<defunct>`
entries.

**Root cause:** `waitpid(pid, .., WNOHANG)` immediately after `kill(SIGKILL)`
races the kernel — the child is not yet a zombie when `waitpid` polls, so it
returns 0 and collects nothing.

**Why structurally allowed:** The reap has a comment asserting it prevents zombies
(so it reads as intentional/correct), and no test asserts the child is actually
reaped after Drop — a false-confidence comment masked a no-op.

**Prevention:** A Drop-reaps-child regression test (spawn → drop → assert pid gone)
plus a bounded blocking reap. Consider generalizing to a small "reap this owned pid,
bounded" helper reused by other fork sites.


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

### 2026-08-11T16:52:30Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-2612-pty-drop-reaps-child-with-wnohang-so-zom.md
- **Context:** Initial task creation

### 2026-11-02T00:11:31Z — status-update [task-update-agent]
- **Change:** status: captured → started-work
- **Change:** horizon: next → now (auto-sync)

### 2026-11-02T00:13:03Z — status-update [task-update-agent]
- **Change:** status: started-work → captured
