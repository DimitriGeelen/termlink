---
id: T-3961
name: "uncommitted-changes (audit WARN): Uncommitted changes present"
description: >
  arc-008 cycle 2026-12-12, finding F-C1-022 (source fw audit, severity WARN as reported).
  Verbatim: "Uncommitted changes present". Defect: the invariant checked by 'uncommitted-changes'
  does not hold for the implicated artifact. Implicated: -. Acceptance (falsifiable):
  (1) on the next cycle's full re-run of fw audit, check 'uncommitted-changes' no
  longer reports this finding for -; (2) the cause is fixed at the source, or explicitly
  acknowledged with a cited reason where the check supports acknowledgement, so it
  cannot return silently. Verification is the re-run, not the fixer's word. Findings
  table: .context/audits/arc-008-2026-12-12-findings.json.

status: work-completed
workflow_type: build
owner: agent
horizon: null
tags: [arc:arc-008, finding:uncommitted-changes]
components: [scripts/rail-post.sh]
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
write_set: [".context/**", ".gitignore"]  # agent-declared 2026-12-13 (7a): commit or gitignore the unattended writes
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
created: 2026-12-12T18:45:54Z
last_update: 2026-12-23T21:30:44Z
date_finished: 2026-12-23T21:30:44Z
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
  - ts: '2026-12-12T18:51:24Z'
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
  - ts: '2026-12-13T13:21:51Z'
    estimator: bvp-estimator-v2-judged
    scores:
      D1: 1
      D2: 2
      D3: 1
      D4: 1
      F-RECALL: 2
    rationale: D1=1 (Acceptance asks the cause not to return silently, but no 
      gate or test is specified; outcome is mainly a one-off cleanup of paths.);
      D2=2 (Unattended .context writes get committed or gitignored, so git 
      status stops being noisy and the audit WARN becomes meaningful again.); 
      D3=1 (A cleaner git status for operators and agents is an incidental 
      convenience, with no new workflow or default.); D4=1 (Committing state 
      that a re-clone would otherwise lose slightly reduces dependence on one 
      working tree; nothing structural changes.); F-RECALL=2 (Episodics and 
      metrics that would be lost on re-clone become durable when committed; this
      is preservation, not better retrieval.)
    rubric_sha: cd2bc95ac9a3
  - ts: '2026-12-13T16:11:30Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 0
      D2: 4
      D3: 0
      D4: 0
      F-RECALL: 2
    rationale: D1=0 (no-signal); D2=4 (body:fw-audit-or-doctor); D3=0 
      (no-signal); D4=0 (no-signal); F-RECALL=2 (body:lightly-promoted)
    rubric_sha: e4a00f38e801
cost_estimate_proposed:
  - ts: '2026-12-12T18:52:51Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius:
      tier: 2
      effort: 8
    rationale: blast_radius=? 
      (no-components-no-fabric-paths-no-derived-UNMEASURED-not-zero); tier=2 
      (workflow:build); effort=8 (lines=313,acs=4)
    rubric_sha: e4a00f38e801
  - ts: '2026-12-13T13:21:57Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 9
      tier: 2
      effort: 8
    rationale: blast_radius=9 (281109-write-set-paths-cross-cutting); tier=2 
      (workflow:build); effort=8 (lines=313,acs=4)
    rubric_sha: e4a00f38e801
---

# T-3961: uncommitted-changes (audit WARN): Uncommitted changes present

## Context

Individual merits (written 2026-12-13 for per-task estimation, operator ruling 7a): 137 real files are modified or untracked in the working tree (462 session-state files ignored), mostly unattended writes under `.context/` (daily audit yamls since 2026-09-30, episodics, metrics) that no writer commits. Still present in cycle 3. Uncommitted state is lost on a re-clone and makes every `git status` noisy; the fix is deciding per path whether it is committed (via commit-pending, T-3270) or gitignored.

**Background / trigger:** arc-008 audit finding F-C1-022 "Uncommitted changes present"; still present in cycle 3. Measured 2026-12-13 with the audit's own filter (`audit.sh` ~6213): 142 real dirty paths (632 in all).
**Problem / hypothesis:** three different causes, not one: (a) unattended writers produce durable records nobody commits (episodics, decisions.yaml, id ledger, handover discard manifests, consult outputs); (b) runtime files that should be ignored are not (incl. a private key under `.context/secrets/`, a 1 GB cargo dir `target-t3505/`, `.context/runme/` which CLAUDE.md says to keep ignored); (c) 531 files are tracked although `.gitignore` already ignores them (398 `.context/locks/*.lock`, 109 under `.context/working/`), so the ignore rule has no effect and they show as modified forever.
**Goal:** every one of the 142 paths gets a recorded disposition (commit / ignore / untrack / ask), the safe ones applied, the rest put to the operator.
**Expected outcome:** the real-dirty count from the audit's filter drops to the paths that are genuinely work in progress; the private key can no longer be committed by accident; the per-path table lives in `docs/reports/T-3961-uncommitted-triage.md`.

## Acceptance Criteria

### Agent
<!-- Criteria the agent can verify (code, tests, commands). P-010 gates on these. -->
- [x] `.context/secrets/` is ignored (`git check-ignore` confirms) and nothing under it is tracked
- [x] `docs/reports/T-3961-uncommitted-triage.md` gives every one of the 142 paths a disposition with its reason
- [x] The dispositions the operator approves are applied; durable records committed through the framework's commit path, untracking done with `git rm --cached` only (files stay on disk)
- [x] Verification is the next arc-008 cycle's audit re-run: the real-dirty count is reported and any remainder is named (cycle 4, `.context/audits/2026-12-23-2155.yaml`, 20:45Z: "3 real file(s) modified (535 session-state file(s) ignored)", down from 142 at filing. At the re-check 2026-12-23 ~22:30Z the audit's own filter gave the same three kinds: `.context/project/decisions.yaml` (auto-captured at the T-3694 close), `.context/handovers/S-2026-1223-2134.discard-manifest.yaml` (written by the PreCompact handover), and this task's own `last_update` stamp. The first two were committed in 6982bf22d, per ruling A)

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

git check-ignore -q .context/secrets/
test -z "$(git ls-files .context/secrets/)"
test -s docs/reports/T-3961-uncommitted-triage.md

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

### 2026-12-23 — the backlog is gone; ordinary churn remains
- **What changed:** cycle 4 shows 3 real dirty paths, against 142 at filing. What remains is no longer a backlog. It is per-session churn: records the framework writes during a close or a handover (`decisions.yaml`, discard manifests, `last_update` stamps). Committing them belongs to the session that produced them, as in 6982bf22d.
- **Plan impact:** the warning will come back for a few paths after any session that closes tasks and does not commit those records. That is a commit-cadence matter, not this triage.
- **Triggered:** none.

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

### 2026-12-12T18:45:54Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-3961-uncommitted-changes-audit-warn-uncommitt.md
- **Context:** Initial task creation

### 2026-12-13T16:11:28Z — status-update [task-update-agent]
- **Change:** status: captured → started-work
- **Change:** horizon: later → now (auto-sync)

### 2026-12-13T16:40Z — groups applied on operator ruling A [agent]
- Ruling (operator, in session, 2026-12-13): "A" = apply the commit, ignore and untrack groups of the triage report.
- 0c42480c8: `.context/secrets/` ignored (private key). 816f6322b: triage report.
- Untrack: 529 files `git rm --cached` (all still on disk), committed naming the owning tasks as the foreign-delete guard asks (no bypass). Kept tracked: `.context/working/.gitignore` (written by fw upgrade; its update committed) and `.claude/settings.local.json` (an open question).
- Commit + ignore: 112 paths committed (cc50c1d0f); ignore rules for runme, target-t3505, dispatch-results, costs, sidecar ledgers, the invocation log, the pickup lock, each checked with `git check-ignore`.
- Result with the audit's own filter: 142 -> 7 real dirty paths: VERSION, .claude/settings.local.json, .termlink-task, .context/inbox.yaml, CLAUDE.md.prevendor, codex.md, scripts/rail-post.sh, all on the operator question list. Still to do: report the sidecar ledgers missing from AEF's `.context/sidecar/.gitignore`.

### 2026-12-13T17:05Z — the single files, one ruling each [agent]
- Q1 `VERSION` — ruling A: restored to the committed 0.12.175 (`git restore`); 0.12.256 was the stale stamp of the pre-T-3821 pre-push hook, last written 2026-11-20; builds use git describe.
- Q2 `.claude/settings.local.json` — ruling A: kept tracked (carries the T-3425 hook wiring); local edit committed without `Bash(sed *)` (bd2763050).
- Q3 `CLAUDE.md.prevendor` (byte-identical to CLAUDE.md at 6f6773935) and `codex.md` (empty) — ruling "yes"/A: deleted.
- Q4 `scripts/rail-post.sh` — ruling A: committed like its 12 sibling fw-upgrade script templates (identical to `lib/templates/scripts/rail-post.sh`).
- Q5 `.context/inbox.yaml` — ruling A: committed (40 pending observations) (2c3be08b7).
- Q6 `.termlink-task` — ruling A ("Â"): untracked and ignored; focus.sh rewrites it on every focus change (58aaac5a3, naming T-3192 for the foreign-delete guard).
- Result with the audit's own filter: **0 real dirty paths**. Remaining: criterion 4, the next cycle's re-run.
- AEF filed the sidecar-ledger question as **T-5811** (msg 99c6d237): its own code comment (lib/sidecar/lifecycle.py, T-4231) calls the *.jsonl ledgers tracked audit records while nothing commits them; it will decide one way and align the receiver-written .gitignore, its root .gitignore and the comment. Until then our ignore entries are confirmed as the right call; AEF leans to ignore (they record peer traffic and can carry receiver addresses; committed copies would reach public mirrors).

### 2026-12-23T21:30:44Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed

## Reviewer Verdict (v1.5)

- **Scan ID:** R-e95a9f73
- **Timestamp:** 2026-12-23T21:30:46Z
- **Catalogue:** v1.3-seed
- **Overall:** CONCERN
- **Scope:** static anti-pattern scan; PASS means no anti-pattern was found, not that the criteria hold
- **Needs Human:** no
- **Findings:** 2

**Per-AC findings:**

- **AC#4 (Agent)** — Verification is the next arc-008 cycle's audit re-run: the real-dirty count is reported and any remainder is named (cycle 4, `.context/audits/2026-12-23-2155.yaml`, 20:45Z: "3 real file(s) modified (5
  - **AC-verify-mismatch** (narrow, heuristic) — `path=context/audits/2026-12-23-2155.yaml in: Verification is the next arc-008 cycle's audit re-run: the real-dirty count is reported and any remainder is named (cycle 4, `.context/audits/2026-12-`

**Verification-level findings:**

  1. **write-set-underdeclared** (partial, heuristic) @ write_set: vs body cross-check
     - evidence: `path='web/app.py' not in write_set=['.context/**', '.gitignore']; context='web/app.py …) add a section headed "Visual Verification" (level-2 heading) after'`
