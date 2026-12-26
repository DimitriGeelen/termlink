---
id: T-4074
name: "task-debt (doctor WARN): Task debt: 341 active tasks with last_update older
  than 7 days or unreadable"
description: >
  arc-008 cycle 2026-12-12, finding F-C1-138 (source fw doctor, severity WARN as reported).
  Verbatim: "Task debt: 341 active tasks with last_update older than 7 days or unreadable".
  Defect: the invariant checked by 'task-debt' does not hold for the implicated artifact.
  Implicated: -. Acceptance (falsifiable): (1) on the next cycle's full re-run of
  fw doctor, check 'task-debt' no longer reports this finding for -; (2) the cause
  is fixed at the source, or explicitly acknowledged with a cited reason where the
  check supports acknowledgement, so it cannot return silently. Verification is the
  re-run, not the fixer's word. Findings table: .context/audits/arc-008-2026-12-12-findings.json.

status: started-work
workflow_type: build
owner: agent
horizon: now
tags: [arc:arc-008, finding:task-debt]
components: []
related_tasks: []
origin: {kind: "agent", source: "arc-008-audit"}
# write_set:                      # T-3512: optional — globs (relative to PROJECT_ROOT)
#                                 # naming the files this task intends to write. Declared
#                                 # at CAPTURE, unlike components: which the framework
#                                 # resolves from git history at close. Feeds TWO things:
#                                 #   1. `fw write-set check T-A T-B` — without it the
#                                 #      comparison has nothing to compare and every real
#                                 #      pair exits 2 (undecidable). 0 of 3032 tasks
#                                 #      declared it, so that gate has never had an input.
#                                 #   2. BVP blast_radius before close — the 0.6-weighted
#                                 #      cost term, unavailable for 85% of rankable tasks
#                                 #      because components: only exists once the task is
#                                 #      finished (T-3471).
#                                 # Example: write_set: ["lib/bvp.sh", "tests/unit/t*_bvp*"]
#                                 # An EMPTY list is a real declaration ("writes nothing"),
#                                 # which is not the same as omitting the field. Omitted
#                                 # means unknown, and unknown must never score as cheap.
write_set: [".tasks/active/*.md"]  # agent-declared 2026-12-13 (7a): close, park or update ~123 stale active tasks
arc_id: arc-008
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
created: 2026-12-12T18:48:15Z
last_update: 2026-12-26T14:16:23Z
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
  - ts: '2026-12-12T18:52:18Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 0
      D2: 0
      D3: 0
      D4: 0
      F-RECALL: 0
    rationale: D1=0 (no-signal); D2=0 (no-signal); D3=0 (no-signal); D4=0 
      (no-signal); F-RECALL=0 (no-signal)
    rubric_sha: e4a00f38e801
  - ts: '2026-12-13T13:23:04Z'
    estimator: bvp-estimator-v2-judged
    scores:
      D1: 1
      D2: 2
      D3: 1
      D4: 0
      F-RECALL: 1
    rationale: D1=1 (Clears a doctor WARN instance; criterion (2) hints at 
      source fix but no class-level gate or test is specified.); D2=2 (Resolving
      stale active tasks makes whether work is in flight visible again; local to
      task-state hygiene, acceptance criteria are placeholders.); D3=1 (Fewer 
      stale tasks makes task lists less misleading for operators; incidental 
      surface change only.); D4=0 (No effect on environment, path or provider 
      assumptions.); F-RECALL=1 (Accurate task status helps later sessions know 
      what is live; no new retrievable artefact or retrieval improvement.)
    rubric_sha: cd2bc95ac9a3
  - ts: '2026-12-23T19:09:49Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 0
      D2: 0
      D3: 0
      D4: 0
      F-RECALL: 2
    rationale: D1=0 (no-signal); D2=0 (no-signal); D3=0 (no-signal); D4=0 
      (no-signal); F-RECALL=2 (body:lightly-promoted)
    rubric_sha: e4a00f38e801
cost_estimate_proposed:
  - ts: '2026-12-12T18:52:54Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius:
      tier: 2
      effort: 8
    rationale: blast_radius=? 
      (no-components-no-fabric-paths-no-derived-UNMEASURED-not-zero); tier=2 
      (workflow:build); effort=8 (lines=313,acs=4)
    rubric_sha: e4a00f38e801
  - ts: '2026-12-13T13:23:05Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 9
      tier: 2
      effort: 8
    rationale: blast_radius=9 (518-write-set-paths-cross-cutting); tier=2 
      (workflow:build); effort=8 (lines=313,acs=4)
    rubric_sha: e4a00f38e801
---

# T-4074: task-debt (doctor WARN): Task debt: 341 active tasks with last_update older than 7 days or unreadable

## Context

Individual merits (written 2026-12-13 for per-task estimation, operator ruling 7a): task debt — active tasks with last_update older than 7 days. Cycle 1 reported 341; the cycle-3 doctor reports 123 (the 2026-12-12 cost sweep touched hundreds of task files, which resets last_update without any work happening, so the drop is partly an artefact). `fw task stale` lists them; a stale active task hides whether work is in flight.

**Background / trigger:** arc-008 finding F-C1-138, fw doctor "Task debt". Measured 2026-12-23: 507 of 514 active tasks untouched 7+ days.
**Problem / hypothesis:** the count mixes very different things (212 parked by design, 48 waiting on a Human tick, 80 claimed in flight but untouched, 164 backlog) and moves with file touches, not progress; touching last_update to lower it would hide the debt.
**Goal:** say what the number is made of, report the counting point upstream, and get the operator's ruling on the part that needs judgement (the 80 started-work tasks).
**Expected outcome:** breakdown in `docs/reports/T-4074-task-debt.md`; AEF holds the counting point; the 80 dealt with as the operator rules, each task on its own merits.

## Acceptance Criteria

### Agent
<!-- Criteria the agent can verify (code, tests, commands). P-010 gates on these. -->
- [x] `docs/reports/T-4074-task-debt.md` splits the 507 by status and horizon, from `fw task stale`
- [x] The counting point (parked and partial-complete tasks counted as debt) reported to AEF (msg 734e20bf); its id recorded here when it answers — **AEF T-5832** (msg 23de8768: count split by status/horizon, WARN only on untouched started-work)
- [ ] The 80 `started-work now` stale tasks handled per the operator's ruling, each on its own evidence; no `last_update` touched without a real change
- [x] Verification is the next arc-008 cycle's doctor re-run, read against the breakdown (cycle 4, 2026-12-23: doctor 463; `fw task stale` 461; `started-work now` 80 → 39 = 28 operator-owned + 11 agent-owned in flight or closed; other buckets unchanged; report section "Cycle-4 re-read")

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
       `bin/fw reviewer T-XXX > /tmp/.rev 2>&1 && grep -q "Overall:.*PASS" /tmp/.rev`
       added to ## Verification. NEVER `... 2>&1 | grep -q ...` — that is the shape the
       Pipefail/SIGPIPE section below forbids (T-3370: the 1.8.3 template prescribed it again).
-->

<!--
  Render-touching build tasks (web/templates, web/static, web/blueprints, web/shared.py,
  web/app.py …) add a section headed "Visual Verification" (level-2 heading) after
  Verification, with one checklist table — the check-visual-verification gate reads it
  at commit time (T-4213; T-4202 GO):

    | state | control | 1024 | 1440 | 1920 | note |
    |-------|---------|------|------|------|------|
    | toolbar | Load | ok | ok | ok | |

  Cells: ok / clipped / hidden / overlap / unreachable (non-ok needs a note). Each
  listed state needs screenshots at every UX_SHOT_WIDTHS width:
  fw ux shots <T-ID> <state>=<URL>. This comment is inert: the gate ignores it.
-->

## Verification

# Shell commands that MUST pass before work-completed. One per line.
# Lines starting with # are comments (skipped). Empty lines ignored.
# The completion gate runs each command — if any exits non-zero, completion is blocked.
# Build/refactor/decommission tasks with NO command here are refused. If nothing can be
# run, add the line `# verification: none — <why nothing can be run>`; it is serviced
# (queued for review: add a check / other evidence / accept). See docs/reports/T-4024-servicing-loop.md.
#
# Toolchain hint (L-291): if you edited *.vbproj/*.csproj/*.xaml add `dotnet build`;
# *.go → `go build ./...`; Cargo.toml → `cargo check`; tsconfig.json → `tsc --noEmit`;
# pom.xml → `mvn -q compile`. P-011 runs only what you write — broken builds slip
# past otherwise (origin: 003-NTB-ATC-Plugin T-077, broken WPF DLL on master 5 days).
#
# ── Mutable-corpus anchor (T-3326) ────────────────────────────────────────────
# Do NOT anchor a verification line (or a unit test it runs) to MUTABLE corpus
# state — an exact live count, or a grep of live `fw audit`/`fw doctor` output
# for a specific corpus entity (a named arc, a task count, a census number).
# The corpus moves under the check, and the line rots: it goes red (or vanishes
# its pattern) for reasons unrelated to the code under test, blocking closes.
# Pin the INVARIANT (categories sum, count > 0, property holds) or run the code
# against a COMMITTED FIXTURE — never the live count or a live-audit line.
# Origin: T-2969 line grepping live audit for one arc's status; T-2871's census
# test pinning exact live counts (56→74 files) — both blocked closes (OBS-377).
#
# ── Pipefail/SIGPIPE: grepping a command's output (L-387, T-2090, T-2743, T-2738) ──
#
# THE DEFAULT — redirect to a file, then grep the file:
#     cmd > /tmp/.out 2>&1 && grep -q "PATTERN" /tmp/.out
#     curl -sf "$(bin/fw watchtower url)/page" -o /tmp/.out && grep -q "PAT" /tmp/.out
# Correct at any output size, and `&&` keeps the PRODUCING command's exit code in
# the verdict. Reach for this first; the alternative below is the special case.
#
# NEVER `cmd | grep -q PAT` (L-387) — why: P-011 runs each line with PIPEFAIL LIVE
# (errexit is not — see below). When grep matches it exits and closes stdin while cmd is still
# writing, cmd takes SIGPIPE, the pipeline exits 141 — verification "fails" with
# the pattern present. Captured 4× (T-1716, T-1838, T-1862, T-1863).
#
# THE EXCEPTION — capture first, grep the capture:
#     out=$(cmd 2>&1); echo "$out" | grep -q "PATTERN"
# Valid ONLY while "$out" fits the 65536-byte pipe buffer, and it is on you to
# know that it does. Above that the form inverts and becomes the very failure
# L-387 describes: echo blocks on the full pipe, grep -q exits, echo takes
# SIGPIPE, rc=141 (T-2743 — measured on a 146,366-byte Watchtower page, 3/3 runs,
# deterministic not racy; rendered routes run 50-200KB, so anything that curls a
# page is over the line). It also discards cmd's exit code, so a 404 yields an
# empty capture that grep merely fails to match rather than a failed line.
# If you do use it: single pipe only, no intermediate tail/awk/sed stage between
# capture and grep (T-2090) — the middle stage is what `grep -q` slams its stdin
# on, and grep scans the whole captured string anyway, so the `tail -3` was
# cosmetic. `echo "$out" | grep -q PAT`, nothing between.
#
# ── Asserting an ABSENCE: prove the search could have succeeded (T-3144) ──
# (Restored after the AEF 1.8.3 re-vendor dropped it, T-3370.)
#
# `! grep -q "PATTERN" file` exits 0 when the pattern is absent. It ALSO exits 0
# when the file was renamed, deleted, or is empty — so the leg cannot distinguish
# "the bad thing is not there" from "I could not look", and the gate reports green
# over a check that never ran. Pair every absence assertion with something that
# fails if the search could not happen:
#
#     test -f path/to/file && ! grep -q "PATTERN" path/to/file    # existence first
#     grep -q "KNOWN_MARKER" f && ! grep -q "PATTERN" f           # positive companion
#     cmd > /tmp/.out 2>&1 && ! grep -q "PATTERN" /tmp/.out       # &&-joined producer
#
# Count-equals-zero is the same defect wearing a different hat, and it is the one
# that bites hardest over a COMMAND's output rather than a file:
#
#     [ "$(cargo clippy --workspace 2>&1 | grep -c "^error")" = "0" ]   # WRONG
#
# If cargo is missing, or dies before emitting diagnostics, there are no `^error`
# lines, the count is 0, and the leg passes — a build gate that goes green
# precisely when the build could not run. Keep the producer's exit code in the verdict:
#
#     cargo clippy --workspace > /tmp/.out 2>&1 && ! grep -q "^error" /tmp/.out
#
# TEST RUNNERS need a guard either way (T-2738). `set -e` is suppressed inside the
# `if` condition the gate runs each line in, so in `cmd1; cmd2` only cmd2 is the
# verdict — and the pass marker you grep for survives a partial failure: a suite
# printing "3 failed, 9 passed" satisfies `grep -q "9 passed"`, and generalising
# to `grep -qE "[0-9]+ passed"` matches the same output. Keep the exit code:
#     python3 -m pytest <file> -q > /tmp/.out 2>&1 && grep -q passed /tmp/.out
# or add the guard the exit code used to supply:
#     out=$(python3 -m pytest <file> -q 2>&1); echo "$out" | grep -q passed && ! echo "$out" | grep -q failed
#     out=$(bats <file> 2>&1); echo "$out" | grep -q '^ok 1 ' && ! echo "$out" | grep -q '^not ok'
# The close gate refuses the unguarded form. Bypass: FW_ALLOW_UNJUDGED_TEST_RUN=1.
#
# ── A SKIPPED BATS TEST REPORTS `ok` (T-3217) ─────────────────────────────────
#
# `! grep -q "^not ok"` does NOT mean the suite ran. Bats emits a skip as
#     ok 6 <name> # skip <reason>
# which is not a `not ok`, so the gate passes and the report says ok while the
# thing the test covers was measured NOWHERE. Origin: T-3213 guarded a test with
# `[ "$(id -u)" -eq 0 ] && skip` — the suite runs as root here and in CI, so it
# skipped on every run that mattered, for as long as it existed.
#
# Add a skip clause to any bats verification line. `# skip` is the marker bats
# writes; counting it is the whole check:
#     timeout 300 bats <file> > /tmp/.out 2>&1 && ! grep -q "^not ok" /tmp/.out
#     test "$(grep -c '# skip' /tmp/.out)" -eq 0
# Two lines, because they answer different questions — "did anything fail" and
# "did everything run". If some skips are legitimate on your host (an optional
# dependency is genuinely absent), assert the COUNT you expect rather than zero,
# and say in the task why that number is right.
#
# Corpus-wide, the same check runs from `bin/fw test lint`
# (tools/bats-silent-skip-lint.py): static mode flags guards that are fixed for
# a deployment rather than probing an optional dependency, and `--tap FILE`
# reports the skips a real run actually fired.
#
# REHEARSING A LINE BY HAND DOES NOT REHEARSE THE GATE (T-2743). Your interactive
# shell has no pipefail. A line has returned 0 by hand and 141 under P-011, from
# the same directory, the same second. To rehearse for real:
#     bash -c 'set -o pipefail; <your verification line>'
#
# NOTE THE MISSING `-e` — it is not a typo (T-3203). This file used to prescribe
# `set -eo pipefail` here, which is NOT the gate: it adds errexit the gate does
# not have, so it FAILS lines the gate PASSES. Measured, 10 lines, 3 diverged:
#     line                            gate    set -eo (old)   set -o (this)
#     false; true                     PASS    FAIL  wrong     PASS  ok
#     cd /nonexistent; echo ok        PASS    FAIL  wrong     PASS  ok
#     grep -q MISS file; true         PASS    FAIL  wrong     PASS  ok
# The divergence is one-directional and that is the trap: the old rehearsal only
# ever fails lines the gate accepts, so it produces false REDS, and an author
# who "fixes" a line to satisfy it is fixing something that was never broken —
# while the line that actually is broken (`cmd1; cmd2` where cmd1 fails) passes
# both. Re-derive rather than trust this table — it is pinned, not asserted:
#     bats tests/unit/t3203_p011_gate_semantics.bats
#
# ── `cmd1; cmd2` IS JUDGED ONLY ON cmd2 (T-3203) ──────────────────────────────
#
# The gate runs each line as the CONDITION of an `if` (update-task.sh:1215), and
# POSIX suppresses errexit for a compound command in an `if` condition — through
# the subshell. So pipefail applies and `set -e` does not, and in a sequence only
# the LAST command's status reaches the verdict. `cd /nonexistent; echo ok` passes.
# 2,644 of 10,997 verification lines in this corpus contain `;` (re-derive with
# the query in docs/reports/T-3203-p011-gate-semantics.md).
#
# SAFE SHAPES — both verified biting, each against a passing control:
#   A. one command whose own status is the verdict (prefer this):
#        out=$(cmd 2>&1); echo "$out" | grep -q PAT && ! echo "$out" | grep -q BAD
#      the leading assignments are setup; the trailing `&&` chain is the verdict.
#   B. an explicit sub-shell, whose errexit the outer `if` cannot reach into:
#        bash -c 'set -eo pipefail; cmd1; cmd2'
#      use when you genuinely need every command in the sequence to count.
#
# The rule of thumb: put the assertion LAST, and make sure it is an assertion.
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

### 2026-12-12T18:48:15Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-4074-task-debt-doctor-warn-task-debt-341-acti.md
- **Context:** Initial task creation

### 2026-12-23T19:09:46Z — status-update [task-update-agent]
- **Change:** status: captured → started-work
- **Change:** horizon: later → now (auto-sync)

### 2026-12-23 — the 80 stale started-work tasks, batches 1-2 (operator ruling B, then "yes" per batch) [agent]
- Evidence per task: `/tmp/claude-0/s/471204076710/scratchpad/stale_evidence.py` (owner, type, open Agent/Human criteria, last commit) and `task_brief.py` (open criteria, last dated note). 28 of the 80 are operator-owned (not touched); 51 agent-owned + 1 claude-code.
- Batch 1 (c22787083): 18 set back to captured with their reason (8 wait for the operator, 10 not in flight); kept T-3358, T-3488. T-3488 re-measured: 0 slow writes in the 5.7 h the audit logs hold (3f786fcbe).
- Batch 2 (bcd2e5d45): 16 set back to captured (4 wait for the operator, 5 for others, 7 not in flight). Live checks on the 4 kept:
  - T-3670: the three warnings it was opened for are acknowledged; it now fires on 5 newer unexamined warnings (fabric orphan + drift + malformed edges, 2 dead-lettered consults, 44 orphan inboxes). Stays open.
  - T-3694: its open criterion met and ticked (origin/last_human_at on both W1 sidecars). Stays open: step 5 waits for the operator's go (runme action 39).
  - T-3713: criteria 1-3 met and ticked (register matches, hub.id unchanged, hub match true); 5 remain (key-card enforce after 7 days, T-3823 follow-ups, revocation roll-out, a runme rc=0). Stays open.
  - T-3757: its 7-day use-log condition cannot be measured: the logs rotate within hours (T-4088). Stays open.
- Remaining: the operator's 28; the 8 arc-008 tasks of this session (in flight, waiting for the re-run); T-2872 is claude-code-owned and was paused in batch 1.
- The operator's 28, one decision at a time (started 2026-12-23, operator "start on T-4074"):
  1. T-2486: DEFER (Watchtower, bfd95e113); revisit 2027-03-23, operator "A" (b05fbe0a0).
  2. T-2725: DEFER (Watchtower); research artifact added so it could commit (b0c7a94bf); revisit 2027-03-23, operator "A" (79abd7fbe).
  3. T-1137: the operator asked why he should tick; the criteria were reviewer-judged, so the independent reviewer judged them. Operator "A" accepted its restatements (runme 32, twice); both criteria green; closed on the ledger's ticks.
  4. T-1799: operator "b" (PAT revocation accepted on the 2026-05-18 rotation note, not re-checked) and "A" (delete the 690 refs/replace refs: runme action 44, run 20261224T114201Z, 0 left); operator ticked the criterion on Watchtower; closed.
  5. T-2875: operator "a" (NO-GO, superseded by arc-011; note added); NO-GO on Watchtower (b293ef40f); the close, blocked by the agent's own note wording, finished by runme 3b (run 20261224T142803Z); closed.
  6. T-2984: operator "A" (NO-GO: no consumer; the pickup canary quiet since 2026-11-19); NO-GO on Watchtower (3265317b1); closed.
  7. T-1415: operator "A" (accept both restatements; runme 32), "B" (live hub.capabilities via one-use egress, runme 45, round 2 after the agent's wrong-scope round 1), "B" (bake metric in his own run, runme 46, OK). The codex reviewer seat escalated every round, so the operator ruled "A": leave open until AEF fixes the reviewer; no tick asked. Lesson for the remaining tasks: stop after the second identical escalation and say why, instead of adding rounds.
  8. T-1430: agent-self criterion, checked: regressed (agent-chat-arc description evicted by retention); root cause filed as T-4092; stays open until it is fixed. No operator decision.
  9. T-2470: the sentence in force was the operator's own T-3612 GO; the reviewers found the charter's non-goals still pre-T-3612, so the agent applied the adopted six (d823992a7). Two rounds escalated; the operator confirmed the charter (sovereignty over purpose) and ticked; closed (4dd86728c).
  10. T-2815: operator "A" (the stray /etc/cron.d file is project 002's, left in place; 002 notified, delivery not proven) and "b" (stays open until AEF T-5894, the reviewer's markdown quote matching, lands).
  11. T-2819: the catch-up was done by later re-vendors; operator "A" (accept the restatement; runme 32, run 20261225T003424Z). Rung-5 panel: two greens in separate runs not combined (AEF T-5899); operator "b": stays open until the reviewer fixes reach us.
  12. T-3169: offset 168 settled by the operator's 2026-09-27 ruling; 180/181 are 832's reports to AEF; research artifact written; NO-GO on Watchtower (086e8ac46); closed.
  13. T-1420: .141 offline (no route to host, 2026-12-25), so the reviewer and the live check cannot observe it; a 2026-10-27 operator ruling deferred .141 work for the same reason. Operator "B": close on the recorded evidence (0.9.1702 and 53/53 on 2026-05-31; later v0.11.806). Verification rewritten to check that record; close via runme action 2. Runs: 11:24 sovereignty gate (operator "yes" to --skip-sovereignty), 12:43 self-deferral false positive (T-2017 now names T-1420), 12:46 work-completed, partial-complete: 2 Human ACs remain the operator's (/review/T-1420).
  14. T-1885: reviewer red twice; the agent's run of its --dry-run executed Steps and overwrote the agent-chat-arc description (restored). Operator "A": retire; script, two modules and fabric cards deleted; close via runme action 2.
  15. T-2837: all three actions done since August (corpus tracked, no ID collision, P-043 acted on by T-2840). Reviewer amber: criterion wording stale. Operator "A": accept restatement V-20261225-5f5bcf71 via runme action 32, then re-judge.
  15a. T-2837 re-judged green and closed (be4c477ef). Pre-push audit FAILed it as an unprovenanced Human tick: the framework wrote the **Reviewer verdict:** note below '#' template lines where the tick detector stops reading (parser mismatch, reported to AEF). Push held with 3 local commits.
  16. Operator "A": record the tick as his via runme action 47 (`human_ac_ticks.py ack T-2837 --ac 1`), knowing the record says he ticked it. Not taken: B allow a closed-record edit and rewrite the local commits; C hold until AEF fixes it.
  17. T-3654: a live rollout, 10 projects LIVE; 7 vacant on re-measure (no session running). Operator "A": close via runme action 2; the 7 move to T-4093 (agent, horizon later).
  18. T-1429: Phase 1 and most of Phase 2 shipped; three leftovers. Operator "proceed as suggested" (= A): close via runme action 2 (--skip-sovereignty); leftovers to T-4094 (agent, horizon later). Verification count pin relaxed (contact_tests 1 -> 23).
  19. T-1426: reviewer amber (feature met; two example commands out of date). Operator "proceed as suggested" (= accept): restatement V-20261225-2e89cf0f via runme action 32, then re-judge.
  20. T-1432: the T-1166 cut it informed is done; the command served the operator's 2026-12-24 run. Operator "A": close via runme action 2 (--skip-sovereignty); stale 2026-11-15 restatement left unused. Verification fixed (count pin; stderr note broke the JSON parse).
  21. T-1426 re-judge (restated, 397 chars): rung-5 panel claude-code green, codex/opencode/antigravity not-evaluated (sandboxed, cannot build or run). Rung 5 needs 2 evaluating seats of distinct vendors, so runtime-evidence criteria cannot close there. Measured: 5 of 7 not-evaluated votes in our evidence are "cannot run" (T-1426 x3, T-2819 x2). Operator "A": propose recorded, runtime-fingerprinted command transcripts in judge-evidence to AEF (msg c016a767); no local workaround. T-1426 waits for it, with T-1415/T-2815/T-2819.
  22. T-1633: operator "external review" = run the reviewer first (the agent had skipped it). Reviewer amber: .122 env-set starts log no warning (observed); env-unset case has no live start, proven only by the 7 runtime_dir_warn tests. Operator "A": accept restatement V-20261225-d92f3e74 via runme 32, then re-judge.
  23. T-2550: reviewer escalated (the fix direction was reserved to the operator). Operator "A" = direction (b), already built; agent AC ticked to match; close via runme action 2 (--skip-sovereignty).
  24. T-1633 re-judge: claude-code green on live .122; codex not-evaluated, opencode escalate (cannot reach the host; AEF T-5921 gap). Operator, after a steelman/strawman, "do as suggested" = A: close via runme action 2 (--skip-sovereignty) on the green seat's evidence.
  25. T-2567: reviewer escalated the wire-contract choice; consumer audit voted red, not checkable. Operator "A" (after a full explanation): force exit_code -1 whenever truncated; build task T-4095 carries the caller audit, the change and the test; close via runme action 2 (--skip-sovereignty).
  26. T-2870: locked replacement in the audit crontab since 2026-10-23 (proven); the April unlocked duplicate still FIRING. Operator "A": remove it via new runme action 48 (backup, guard on the replacement, lock check verified); then the reviewer judges the outcome.
  26a. T-2870 closed 2026-12-26: runme 48 removed the duplicate, reviewer green ticked the criterion, verification 5/5.
  27. T-3330: IW-2..4 disposed with evidence (arc-011 built the receive side); operator NO-GO on Watchtower (7ec0cf834), closed.
  28. T-3335: IW-1 answered by arc-011 (daily canary OK 2026-12-26, all four stages, control red); recommendation NO-GO (superseded); on Watchtower for the operator.
  28a. T-3335: operator NO-GO on Watchtower (163f3f256), closed.
  29. T-3385: GO recommendation but IW-1..4 unresearched since 2026-10-10; plan put it in P-64 Track K (T-3737, later). Operator "A": DEFER, revisit 2027-03-26 (when P-64 is scheduled); IWs marked deferred; on Watchtower for the decision.
  29a. T-3385: operator DEFER on Watchtower (580acfd79): captured, horizon later, revisit 2027-03-26.
  30. T-3476: operator "C" = continue the research. Done 2026-12-26 (artifact §2c): IW-1..5 answered; key finding: AEF's new allocator (T-5217) is unique only across one repo's worktrees, but workers get their own clones (T-3469 ruling), so the collision class returns once workers create tasks in clones; no such worker runs yet. Recommendation DEFER until the worker-clone dispatcher is scheduled, revisit 2027-03-26; on Watchtower for the operator.
  31. T-3476 follow-up: team design with AEF agreed, then put on hold by AEF's operator ruling (identity from the circuit model); new priority task T-4097 (per-level caller identity) filed on the operator's confirmation; T-3476 recommendation EXPLORING until T-4097 (a)-(b) exist.
  32. T-2940: reviewer red; 31 tasks the operator ruled "approve" on 2026-12-12 were never ticked; A/B/C put to the operator (pending).
  Remaining (1), in list order: T-2940 (pending the operator's A/B/C). Method for each: run `fw task delegate` and the reviewer first; bring the operator only a decision that is his (go/no-go, scope, an act in the world, sovereignty), never a tick on a reviewer's behalf; stop after a second identical escalation.
