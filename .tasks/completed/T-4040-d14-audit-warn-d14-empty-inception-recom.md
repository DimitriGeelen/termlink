---
id: T-4040
name: "D14 (audit WARN): D14: Empty inception Recommendation — 17_empty: T-2862 T-2864
  T-2867 T-2898 T-2907 (+12 more"
description: >
  arc-008 cycle 2026-12-12, finding F-C1-104 (source fw audit, severity WARN as reported).
  Verbatim: "D14: Empty inception Recommendation — 17_empty: T-2862 T-2864 T-2867
  T-2898 T-2907 (+12 more)". Defect: the invariant checked by 'D14' does not hold
  for the implicated artifact. Implicated: T-2862. Acceptance (falsifiable): (1) on
  the next cycle's full re-run of fw audit, check 'D14' no longer reports this finding
  for T-2862; (2) the cause is fixed at the source, or explicitly acknowledged with
  a cited reason where the check supports acknowledgement, so it cannot return silently.
  Verification is the re-run, not the fixer's word. Same check, earlier bundled record:
  T-3112. Findings table: .context/audits/arc-008-2026-12-12-findings.json.

status: work-completed
workflow_type: build
owner: agent
horizon: null
tags: [arc:arc-008, finding:D14]
components: []
related_tasks: [T-3112]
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
write_set: [".tasks/active/*.md"]  # agent-declared 2026-12-13 (7a): a recommendation in each of 17 inceptions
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
created: 2026-12-12T18:47:32Z
last_update: 2026-12-23T21:10:04Z
date_finished: 2026-12-23T21:10:04Z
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
  - ts: '2026-12-12T18:52:04Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 0
      D2: 4
      D3: 0
      D4: 0
      F-RECALL: 0
    rationale: D1=0 (no-signal); D2=4 (body:fw-audit-or-doctor); D3=0 
      (no-signal); D4=0 (no-signal); F-RECALL=0 (no-signal)
    rubric_sha: e4a00f38e801
  - ts: '2026-12-13T13:22:47Z'
    estimator: bvp-estimator-v2-judged
    scores:
      D1: 1
      D2: 1
      D3: 2
      D4: 0
      F-RECALL: 2
    rationale: D1=1 (Fixes one audit finding instance; acknowledgement path 
      prevents silent return but adds no new class-level check or gate.); D2=1 
      (Clears a standing WARN so audit output is cleaner; no silent-failure mode
      removed, check already exists.); D3=2 (Operator gets real recommendations 
      on inception cards to decide from instead of blank HTML-comment 
      placeholders.); D4=0 (No effect on environment, path or provider 
      assumptions.); F-RECALL=2 (Written recommendations with rationale persist 
      on inception tasks, local reusable knowledge for future decisions.)
    rubric_sha: cd2bc95ac9a3
  - ts: '2026-12-13T18:33:52Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 0
      D2: 4
      D3: 0
      D4: 0
      F-RECALL: 0
    rationale: D1=0 (no-signal); D2=4 (body:fw-audit-or-doctor); D3=0 
      (no-signal); D4=0 (no-signal); F-RECALL=0 (no-signal)
    rubric_sha: e4a00f38e801
cost_estimate_proposed:
  - ts: '2026-12-12T18:52:53Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius:
      tier: 2
      effort: 8
    rationale: blast_radius=? 
      (no-components-no-fabric-paths-no-derived-UNMEASURED-not-zero); tier=2 
      (workflow:build); effort=8 (lines=313,acs=4)
    rubric_sha: e4a00f38e801
  - ts: '2026-12-13T13:22:48Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 9
      tier: 2
      effort: 8
    rationale: blast_radius=9 (518-write-set-paths-cross-cutting); tier=2 
      (workflow:build); effort=8 (lines=313,acs=4)
    rubric_sha: e4a00f38e801
---

# T-4040: D14 (audit WARN): D14: Empty inception Recommendation — 17_empty: T-2862 T-2864 T-2867 T-2898 T-2907 (+12 more

## Context

Individual merits (written 2026-12-13 for per-task estimation, operator ruling 7a): 17 inceptions await a decision with only an HTML-comment Recommendation (T-2862, T-2864, T-2867, T-2898, T-2907 and 12 more); this is the summary of the 17 C-006 findings, each with its own task. Still present in cycle 3. Each needs a real recommendation with rationale before it can be decided; the operator cannot decide from a blank card.

**Background / trigger:** arc-008 audit finding F-C1-104, D14 "Empty inception Recommendation — 17_empty"; the 17 are also individual C-006 findings (T-3999..T-4015). T-2867 was done under T-4001 (NO-GO, forwarded, AEF T-5802), leaving 16.
**Problem / hypothesis:** traced 2026-12-13: all 16 were minted by our own pickup processor from envelopes P-051..P-072 (2026-08-31..09-09) that the opencode agent in 0506-Voxtype-extention posted to `framework:pickup` through this host, most marked "To: aef". This is the echo defect T-2949 recorded and filed upstream as P-075 (a project's own filings minted as local tasks; minting not idempotent, hence three duplicate pairs T-2931/T-2932, T-2936/T-2937, T-2944/T-2945). None asks TermLink to build anything; each is blank because nobody owned it here.
**Goal:** each of the 16 gets a real recommendation from its own envelope, the duplicates are named as such, and whatever AEF does not already hold reaches it.
**Expected outcome:** D14 and the 16 C-006 findings clear on the next audit re-run after the operator decides; the operator can decide each from its own page.

## Acceptance Criteria

### Agent
<!-- Criteria the agent can verify (code, tests, commands). P-010 gates on these. -->
- [x] Each of the 16 inceptions carries a Recommendation written from its own envelope (envelope id, sender, addressee, what it asks, why it is or is not TermLink work); duplicates name their twin
- [x] AEF is asked which of the 13 filings it already holds; the ones it lacks are forwarded on the operator's ruling; its answer is recorded here
- [x] Decisions stay the operator's (no `fw inception decide` by the agent) (2026-12-23: all 16 still in `.tasks/active/`; their git log since 2026-12-12 holds only the recommendation commit 6d6fdb61d and the research-record commit, no decision)
- [x] Verification is the next arc-008 cycle's audit re-run: D14 and the C-006 findings for these inceptions are gone (cycle 4, 2026-12-23 20:45Z: no D14 "Empty inception Recommendation"; D14b names none of the 16; "[PASS] C-006: All active inceptions have a real Recommendation block — examined 48". The re-run showed a side effect, 16 new C-001 warnings, fixed in this task: see Evolution)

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

for t in 2862 2864 2898 2907 2908 2909 2920 2925 2930 2931 2932 2934 2936 2937 2944 2945; do test -s docs/reports/T-$t-pickup-research.md && grep -q "docs/reports/T-$t-pickup-research.md" .tasks/*/T-$t-*.md || exit 1; done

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

### 2026-12-23 — clearing D14 created 16 C-001 warnings
- **What changed:** the cycle-4 re-run cleared D14 and C-006, but C-001 rose from 13 to 26. A substantive Recommendation turns an inception into a C-001 candidate, and the evidence written under `## Recommendation` does not count as research (`lib/research_preserved.py` excludes that section on purpose).
- **Plan impact:** each of the 16 got a research record, `docs/reports/T-XXXX-pickup-research.md`, with its envelope re-read and linked from the task's Updates (commit fcdf8eee1). The research-section re-run shows C-001 at 12, all pre-existing. One new finding came out of it: the BVP estimator that P-070 asks about is AEF code, recorded in T-2934's report.
- **Triggered:** none; noted as a handover gotcha so the next recommendation batch writes the artifact at the same time.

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

### 2026-12-12T18:47:32Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-4040-d14-audit-warn-d14-empty-inception-recom.md
- **Context:** Initial task creation

### 2026-12-13T18:33:49Z — status-update [task-update-agent]
- **Change:** status: captured → started-work
- **Change:** horizon: later → now (auto-sync)

### 2026-12-13T19:10Z — recommendations written; AEF answered [agent]
- Commit 6d6fdb61d: all 16 inceptions carry a Recommendation from their own envelope (13 NO-GO as TermLink work, 3 NO-GO as duplicates: T-2932, T-2937, T-2945). Watchtower pages checked (200, NO-GO shown, not EXPLORING).
- Asked AEF (msg af0a467a). AEF answered (msg 8fc8baea): **all 13 MISSING** as filings, none has a task there. Partial overlaps to confirm against full text: P-072 vs AEF T-5268 (unattended verify-queue / CTL-013 skip unsafe lines, from 0506's P25) and T-5802/T-5807; P-064 vs AEF T-3772 (OpenCode harness parity). AEF asks for the full text of all 13 on our operator's ruling; it will file the framework-relevant ones (likely P-058, P-064, P-067, P-070, P-072) and answer the rest as project-internal or obsolete.
- Open: the operator's ruling on how to decide the 16, and on forwarding the 13.

### 2026-12-13T19:25Z — operator rulings; 13 filings forwarded [agent]
- How to decide (operator, in session): "A" — the operator records each of the 16 on its Watchtower page. A background watch reports when all 16 are in completed/.
- Forwarding (operator, in session): "A" — full text of all 13 forwarded to AEF, one message per envelope, on thread consult-999 in reply to 8fc8baea; each RECEIVED: P-051 15567ec9, P-052 c10a2277, P-058 2bf7d8a9, P-060 21027e19, P-061 f3088915, P-062 2a3f384f, P-064 c15430a2, P-067 a00faf99, P-068 6e17f2a0, P-069 9461c1f9, P-070 77e21cf5, P-071 e1b5201b, P-072 c27c2fed. Full detail checked against the envelopes (nothing truncated).
- Next: record AEF's per-id answers here.
- AEF per-id answers (msgs fd0f3a41, 5c005569, e4211dfa): P-051 project-internal (lesson already AEF practice: T-3282, T-1633); P-052 project-internal (0506 T-023, 226eb33); P-058 host administration, the operator's call, no AEF task; P-060 **AEF T-5812** (re-check three Sept upgrade defects); P-061 host decision for the operator, no AEF task. P-060's second learning (chat-arc per-hub) is already homed here as G-060 / T-1791 / T-1792; told AEF (c9b0c1a3). Remaining 8: P-062, P-064, P-067, P-068, P-069, P-070, P-071, P-072.
- AEF (msgs 908e2bfb, 41329297): P-062 account/credential matter for the operator, no AEF task; P-064 **AEF T-5813** (fw mcp wire-fragment still prints only .mcp.json; not covered by T-3772); P-067 lock learning project-internal, shared /tmp verification paths **AEF T-5814**; P-068 recorded as an AEF learning, no task. Remaining 4: P-069, P-070, P-071, P-072.
- AEF (msg c4f14861): P-069 run record noted, its points answered under P-070. P-070 per proposal: (1) per-uid /tmp fixed after Sept (web/search.py per-process index prefix; lib/ask.py T-3783), template part = T-5814; (2) verification caching **inception AEF T-5815**; (3) required-services preflight in doctor **inception AEF T-5816**; (4) parked status exists as horizon later -> captured (T-1068), no new status; (5) BVP estimation for consumers **inception AEF T-5817**. Remaining 2: P-071, P-072.
- AEF (msg a1281de1): P-071 run record noted; its `cmd | grep -q` lint already exists (reviewer detector l387-sigpipe-risk), the pgrep self-match anti-pattern added to AEF T-5814. P-072 is the class AEF's operator decided today as **T-5802 GO**, built as **AEF T-5807** (operator-idle marker; the close gate asks first, unattended runs skip) and **AEF T-5808** (session-global patterns skipped unattended, audit WARN, handbook); 0506's verify-queue --dry-run idea and pattern list added to T-5808. **All 13 answered.** Criterion 2 met.

### 2026-12-23T21:10:04Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed

## Reviewer Verdict (v1.5)

- **Scan ID:** R-89e95ab1
- **Timestamp:** 2026-12-23T21:10:06Z
- **Catalogue:** v1.3-seed
- **Overall:** CONCERN
- **Scope:** static anti-pattern scan; PASS means no anti-pattern was found, not that the criteria hold
- **Needs Human:** no
- **Findings:** 2

**Verification-level findings:**

  1. **write-set-underdeclared** (partial, heuristic) @ write_set: vs body cross-check
     - evidence: `path='web/app.py' not in write_set=['.tasks/active/*.md']; context='web/app.py …) add a section headed "Visual Verification" (level-2 heading) after'`
  2. **write-set-underdeclared** (partial, heuristic) @ write_set: vs body cross-check
     - evidence: `path='docs/reports/T-XXXX-pickup-research.md' not in write_set=['.tasks/active/*.md']; context='- **Plan impact:** each of the 16 got a research record, `docs/reports/T-XXXX-pickup-research.md`, with its envelope re-'`
