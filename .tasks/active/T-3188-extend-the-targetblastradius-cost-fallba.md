---
id: T-3188
name: "Extend the target_blast_radius cost fallback to all workflow types"
description: >
  OPERATOR DECISION 2026-09-27, selecting the S2 steelman after a strawman/steelman
  comparison scored against the four Constitutional Directives (S2 100/120 vs S1 81/120,
  the margin entirely on D2 Reliability). THE DEFECT, and the estimator says it itself.
  BVP cost is 0.6*blast_radius + 0.3*tier + 0.1*effort, and blast_radius derives from
  the task's components: list. But components: is AUTO-RESOLVED FROM GIT AT THE work-completed
  TRANSITION - observed live when T-3176 closed ('Components: 1 resolved from git
  history'). So a task becomes costable only AFTER it is done, which is exactly too
  late to decide whether to do it. Measured: 210 of 247 tasks have no cost, therefore
  no quadrant, therefore quadrant-driven selection cannot reach them. The whole quadrant
  system is computed over SIX tasks. A fallback already exists at estimator.py:2515
  - it reads target_blast_radius, a field whose name declares it an ANTICIPATION ('Anticipated
  component count') on a documented non-linear ladder (0 docs, 1 single file, 3 small
  subsystem, 5 cross-subsystem, 7 multi-arc, 9 framework-wide). It is gated on 'if
  wf == inception'. The docstring immediately above it says, verbatim: 'T-3068 note:
  T-2189 identified this exact shape one population earlier and repaired inceptions
  only - the same sentence was true of the whole non-inception corpus, and nothing
  re-asked.' Someone found this, saw the generalisation, and it was never put to the
  operator. WHY S2 BEAT S1 (add a --components verb): on D2 Reliability. target_blast_radius
  is HONEST ABOUT BEING A PREDICTION - its name carries its own epistemic status -
  whereas writing a guess into components: puts it in a field that claims to be fact,
  which is indistinguishable from a measurement. That is the same distinction T-3105
  (NOT EVALUATED vs vacuous PASS), T-3185 (no-signal exclusion) and the field_source:
  human two-state provenance all turn on. Both STRAWMEN scored ~34/120 and failed
  on the same directive, which is the useful signal: any solution that puts an UNMARKED
  guess into the cost axis is worse than the gap it fills, because 85-percent-visibly-uncosted
  is a better state than 85-percent-invisibly-guessed. SCOPE FENCE: extend the fallback,
  do not populate the field. An absent target_blast_radius must keep resolving to
  UNMEASURED, so the corpus does not silently acquire 210 numbers nobody thought about.
  OWNERSHIP: filed owner human deliberately, against the T-3186 standing instruction,
  because this changes the cost axis the agent is SELECTED BY - an agent signing off
  its own ranking inputs is the one case where appearance matters as much as fact.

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
# demo_target: true               # T-2286: optional — marks task as reserved for an orchestrated demo
#                                 # worker (e.g. arc-010 HM-A dispatches via mcp__fw__work_on). When set,
#                                 # `fw work-on T-XXX` refuses unless --i-am-demo-orchestrator (CLI) or
#                                 # FW_I_AM_DEMO_ORCHESTRATOR=1 (env) is passed. Prevents the parent
#                                 # session from consuming the captured→started-work transition the demo
#                                 # worker expects to drive. Origin OBS-057.
created: 2026-09-27T19:56:46Z
last_update: 2026-12-23T19:15:16Z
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
  - ts: '2026-09-27T19:57:13Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 4
      D2: 0
      D3: 3
      D4: 2
      F-RECALL: 0
      F-ORCH: 0
    rationale: D1=4 (body:structural-gate); D2=0 (no-signal); D3=3 
      (body:component-discoverability); D4=2 (body:env-class-handled); 
      F-RECALL=0 (no-signal); F-ORCH=0 (no-signal)
    rubric_sha: e4a00f38e801
cost_estimate_proposed:
  - ts: '2026-09-27T21:34:09Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 3
      tier: 2
      effort: 8
    rationale: blast_radius=3 (2-file-refs-derived-T-3189); tier=2 
      (workflow:build); effort=8 (lines=270,acs=10)
    rubric_sha: e4a00f38e801
  - ts: '2026-12-12T18:52:47Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 5
      tier: 2
      effort: 8
    rationale: blast_radius=5 (2-fabric-paths, 3-dependents); tier=2 
      (workflow:build); effort=8 (lines=284,acs=10)
    rubric_sha: e4a00f38e801
---

# T-3188: Extend the target_blast_radius cost fallback to all workflow types

## Context

**Background / trigger:** The BVP cost estimator only used `target_blast_radius` as a fallback for inception tasks, so most tasks were uncosted (211 of 248).
**Problem / hypothesis:** Extending the fallback to every workflow type should let more tasks get a cost without inventing numbers.
**Goal:** Apply the fallback to all workflow types. `components:` still wins, and an absent field stays UNMEASURED. Register it as a vendor divergence and file it upstream.
**Expected outcome:** The code path works for all types (pinned by fixtures). Measured: the costable count did not rise, because only the inception template carries the field. That goal was met later by T-3189's evidence-derived blast radius.

<!-- One sentence for small tasks. Link to design docs for substantial ones. -->

## Acceptance Criteria

### Agent
<!-- Criteria the agent can verify (code, tests, commands). P-010 gates on these. -->
- [x] Divergence registered in `.vendor-divergence.yaml` BEFORE the code change.
- [x] The `target_blast_radius` fallback applies to EVERY `workflow_type`, not only
      `inception`. `components:` still WINS when present — it is measured, the field is
      only a prediction, and a prediction must never override a measurement.
- [x] An ABSENT `target_blast_radius` still resolves to `UNMEASURED`, not to a default.
      The scope fence is "extend the fallback, do not populate the field": the corpus must
      not silently acquire 210 numbers nobody thought about (T-3185's lesson on the cost
      axis — 85% visibly uncosted beats 85% invisibly guessed).
- [x] A malformed value still falls through to the components count rather than erroring
      or defaulting, preserving the existing inception behaviour exactly.
- [x] The evidence string distinguishes the two paths, so a reader can tell a predicted
      blast radius from a measured one without opening the task.
- [ ] **THIS CRITERION FAILED, and is left unticked deliberately.** Measured before and
      after: **211 of 248 uncosted, BOTH times.** Quadrant thresholds still computed over
      6 tasks. The extension is correct and **inert**, because only the *inception*
      template ships `target_blast_radius`: measured across `.tasks/active/`, inception
      carries it on **32 of 36** tasks and build on **1 of 279** (refactor/test/design/
      decommission: 0 of 12). So the path is unblocked and nothing travels it. The code
      does what was decided; my expectation that the costable population would rise was
      wrong, and the scope fence — extend the fallback, do not populate the field — is
      exactly what makes it so. Who populates it, and how, is a separate decision and is
      raised as a Sovereign question rather than settled here.
- [x] Fixtures pin: fallback fires for `build`; `components:` still wins; absent stays
      UNMEASURED; malformed falls through; inception behaviour unchanged. Failing against
      the pre-change code recovered from git, with a control leg.
- [x] Filed upstream at `framework:pickup`, read-back verified (T-2876), `filed_at`
      updated with the real offset.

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
       Pipefail/SIGPIPE section below forbids, and this line used to prescribe it.
-->

## Verification

bash tests/bvp-target-blast-radius-fixtures.sh
bash scripts/check-vendor-divergence.sh
# 19 assertions. Case 2 is the one that earned its keep: it caught an ordering bug in the
# first draft, where moving the fallback above the components count made a predicted 9
# override a measured single component. Invisible on inceptions (their components list is
# empty by definition, which is why T-2189 never had to think about order) and wrong for
# every other workflow type. Case 6 recovers the pre-change estimator BEHAVIOURALLY —
# runs each historical version and requires build=UNMEASURED AND inception=honoured, so a
# copy that merely failed to load cannot masquerade as the defect.

# Shell commands that MUST pass before work-completed. One per line.
# Lines starting with # are comments (skipped). Empty lines ignored.
# The completion gate runs each command — if any exits non-zero, completion is blocked.
#
# Toolchain hint (L-291): if you edited *.vbproj/*.csproj/*.xaml add `dotnet build`;
# *.go → `go build ./...`; Cargo.toml → `cargo check`; tsconfig.json → `tsc --noEmit`;
# pom.xml → `mvn -q compile`. P-011 runs only what you write — broken builds slip
# past otherwise (origin: 003-NTB-ATC-Plugin T-077, broken WPF DLL on master 5 days).
#
# ── Pipefail/SIGPIPE: grepping a command's output (L-387, T-2090, T-2743, T-2738) ──
#
# THE DEFAULT — redirect to a file, then grep the file:
#     cmd > /tmp/.out 2>&1 && grep -q "PATTERN" /tmp/.out
#     curl -sf "$(bin/fw watchtower url)/page" -o /tmp/.out && grep -q "PAT" /tmp/.out
# Correct at any output size, and `&&` keeps the PRODUCING command's exit code in
# the verdict. Reach for this first; the alternative below is the special case.
#
# NEVER `cmd | grep -q PAT` (L-387) — why: P-011 runs each line under `set -eo
# pipefail`. When grep matches it exits and closes stdin while cmd is still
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
# precisely when the build could not run. Measured in this corpus, not invented.
# Keep the producer's exit code in the verdict:
#
#     cargo clippy --workspace > /tmp/.out 2>&1 && ! grep -q "^error" /tmp/.out
#
# T-3144 censused 2853 task files: 71 absence assertions, 41 already correct, 30
# not. The convention mostly works — this note is here so the next one is written
# right, because a vacuous leg is invisible until the day the path moves.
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
# REHEARSING A LINE BY HAND DOES NOT REHEARSE THE GATE (T-2743). Your interactive
# shell has no `set -eo pipefail`. A line has returned 0 by hand and 141 under
# P-011, from the same directory, the same second. To rehearse for real:
#     bash -c 'set -eo pipefail; <your verification line>'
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

### 2026-09-27T19:56:46Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-3188-extend-the-targetblastradius-cost-fallba.md
- **Context:** Initial task creation

### 2026-09-27T19:57:12Z — status-update [task-update-agent]
- **Change:** status: captured → started-work

### 2026-10-26T15:21:43Z — status-update [task-update-agent]
- **Change:** owner: human → agent
- **Reason:** T-3592 stage 1, operator ruling A 2026-10-26: no open Human criterion

### 2026-11-02 — T-3648 close-2: NOT closed
- Verification passes today (fixtures 19/0; vendor divergence all registered).
- The one open criterion records a FAILURE (costable count unchanged, 211/248), and it was routed to operator review in 453e75e44. The triage says the goal was met by T-3189 (quadrant 6 → 111). But T-3189 is itself still `started-work`, and no operator ruling accepting the failed criterion is recorded here. Ticking it would assert the opposite of what it says.
- Closes when T-3189 closes (cite its measurement) or the operator accepts the criterion as superseded.

### 2026-12-23T19:15:16Z — status-update [task-update-agent]
- **Change:** status: started-work → captured
- **Reason:** T-4074 batch 1 (operator approved 2026-12-23): waits for the operator's [REVIEW] on T-3189's ranking; closes with T-3189 or when accepted as superseded
