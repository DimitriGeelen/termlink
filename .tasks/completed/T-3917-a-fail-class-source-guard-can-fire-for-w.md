---
id: T-3917
name: "A FAIL-class source guard can fire for weeks unseen: run-guard-layer.sh runs
  only in GitHub CI (release tags, doc-lint), and the daily canary re-runs WARN-class
  checks only"
description: >
  Found by T-3912 (2026-12-05): scripts/check-pipefail-grep-q.sh (FAIL class, '# guard-layer:
  source') was firing on 9 sites added 2026-11-17..12-01 and no task, alert or canary
  showed it. scripts/run-guard-layer.sh 'does not schedule itself' (its header); the
  only callers are .github/workflows/release.yml (--gate release, on v* tags) and
  doc-lint.yml, whose results live on the GitHub mirror that no session reads; the
  daily release-publication canary runs 'run-guard-layer.sh --only-class warn --record-warn'
  (docs/operations/guard-layer-and-canaries.md:694), so FAIL-class static checks have
  no local, scheduled, surfaced run between releases (528 commits since v0.12.13).
  Same shape as T-3914 (a red fixture unseen for 17 days). Question to settle before
  building: extend an existing cron (the release canary, or the daily audit) to run
  the FAIL class and report FIRING through canary-status / session-start-alerts, within
  the guard cap (DP-3: no new cron without retiring one); cost is minutes per run,
  fixtures suites up to 25 min (runme) may need a tier.

status: work-completed
workflow_type: build
owner: agent
horizon: null
tags: []
components: [runme.sh, scripts/check-release-publication-freshness.sh, scripts/guard-fail-ledger.sh, tests/release-publication-canary-fixtures.sh, tests/runme-fixtures.sh]
related_tasks: []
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
created: 2026-12-05T22:12:12Z
last_update: 2026-12-06T21:29:27Z
date_finished: 2026-12-06T21:29:27Z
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
  - ts: '2026-12-06T12:56:29Z'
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
---

# T-3917: A FAIL-class source guard can fire for weeks unseen: run-guard-layer.sh runs only in GitHub CI (release tags, doc-lint), and the daily canary re-runs WARN-class checks only

## Context

**Background / trigger:** T-3912 (2026-12-05): `scripts/check-pipefail-grep-q.sh`, a FAIL-class member of the guard layer, had been firing on nine sites added 2026-11-17..12-01 and nothing showed it. Same week: T-3914, a commit-pending fixture red since the be.59 re-vendor (~17 days), found only by running fixtures by hand.
**Problem / hypothesis:** `scripts/run-guard-layer.sh` "does not schedule itself". Its only callers are GitHub workflows (release.yml on v* tags, doc-lint.yml); their results live on the GitHub mirror, which no session reads, and no release was tagged in the window (528 commits since v0.12.13). The host's daily release-publication canary runs `--only-class warn --record-warn` only. So a FAIL-class static check or fixture suite has no local, scheduled, surfaced run between releases.
**Goal:** a red FAIL-class guard member is named at the next session start (session-start-alerts / canary-status), from a local scheduled run, without adding a cron (guard cap DP-3: one in, one out).
**Expected outcome:** with a member deliberately red in a fixture, the scheduled path reports FIRING naming that member; with all green it reports healthy; a run that could not complete reports ERRORING, never clean.

## Acceptance Criteria

### Agent
<!-- Criteria the agent can verify (code, tests, commands). P-010 gates on these. -->
- [x] Measured first: what the FAIL class contains and what one run costs (per member, total), and which existing daily job can carry it; the choice and the numbers are recorded in Decisions before any script is changed
  - Evidence: Decisions "measurement" (226 members, 1797 s, 7 FAIL + 1 ERROR) precedes the first script commit (b13f7b040).
- [x] An existing scheduled job (no new cron; guard cap unchanged) runs the FAIL-class members locally at least daily and records each red member by name where session start reads it
  - Evidence: the release-publication canary's existing 07:41 UTC cron line carries `--fail-sweep`; installed by runme run 20261206T151703Z (rc 0), `/etc/cron.d/termlink-release-publication-canary:28`. No cron or check added. Ledger `.context/checks/guard-fail-first-red`.
- [x] Exit / status contract: all green = healthy; a red member = FIRING naming it; a run that timed out or could not enumerate = ERRORING, never clean. Fixture cases for the three, hermetic
  - Evidence: `tests/release-publication-canary-fixtures.sh` S0–S9 (41 pass) and `tests/guard-fail-ledger-fixtures.sh` (15 pass, one mutant killed). A member that timed out is verdict ERROR and counts as red by name; a sweep that could not produce or parse its jsonl exits 2.
- [x] Shown working on this host: the job's next (or a forced) run produces a result that `bash scripts/canary-status.sh` or `scripts/session-start-alerts.sh` displays; docs/operations/guard-layer-and-canaries.md updated
  - Evidence: two real sweeps on .107 (15:09Z first, 16:05–16:52Z second, 47 min, rc 1). `session-start-alerts.sh` then printed `FIRING release-publication-canary ↳ FAIL-class red 6: standing drain-sink-caps 0d, platform-lock 0d, unpaired-capture 0d, vacuous-verification 0d, workflo…`. runme-fixtures finished inside the layer (1725 s, then 1408 s; limit 1800 s). Doc section "(d) FAIL-class sweep" added.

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

# The real 47-minute sweep is not re-run here; its result is the evidence under the fourth criterion.
bash tests/guard-fail-ledger-fixtures.sh > .context/working/.t3917-ledger.out 2>&1 && grep -q ' 0 failed' .context/working/.t3917-ledger.out
bash tests/release-publication-canary-fixtures.sh > .context/working/.t3917-canary.out 2>&1 && ! grep -q '^  FAIL ' .context/working/.t3917-canary.out
grep -q -- '--quiet --fail-sweep' .context/cron/release-publication-canary.crontab
cmp -s .context/cron/release-publication-canary.crontab /etc/cron.d/termlink-release-publication-canary
grep -q 'guard-layer-timeout: 1800' tests/runme-fixtures.sh
grep -q 'FAIL-class sweep' docs/operations/guard-layer-and-canaries.md
test -s .context/checks/guard-fail-first-red

## RCA

**Symptom:** FAIL-class guard members were red for weeks (check-pipefail-grep-q on nine sites from 2026-11-17; a commit-pending fixture for ~17 days) and no alert, canary or task showed it. The first local run found 7 FAIL and 1 ERROR.
**Root cause:** `scripts/run-guard-layer.sh` has no scheduled local caller for the FAIL class. Its callers are GitHub workflows on the mirror (release.yml on v* tags, doc-lint.yml), and the host's daily canary ran `--only-class warn` only.
**Why structurally allowed:** the layer's results were assumed to be read in CI, but this project never reads the GitHub mirror and tags rarely (528 commits since v0.12.13). The WARN class had a first-red ledger and a daily run (T-3260); the FAIL class had neither. In addition `runme-fixtures.sh` could never finish inside the layer (T-3918: its declared limit was dropped by `--only-class`), so it reported ERROR wherever it ran.
**Prevention:** the daily release canary now runs the whole FAIL class (`--fail-sweep`), fires each red member by name, separates NEW from standing with a first-red ledger, and treats an unreadable sweep as tooling (exit 2). Fixtures S0–S9 and the ledger suite pin the contract; the crontab is in runme's install list so the cron-install-drift check covers it.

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

### 2026-12-06 — measurement (before any script change)
`bash scripts/run-guard-layer.sh --only-class fail --quiet --jsonl …` on .107, 12:57:30Z to 13:27:32Z:
- **Cost:** 226 FAIL-class members, 1797 s wall (30 min). fixture-suite 175 members / 1299 s; static-check 38 / 494 s; suite 13 / 2 s. Slowest: runme-fixtures (cut at 300 s), check-unpaired-capture 180 s, check-vacuous-verification 142 s, b25-lease 121 s, b11-enckey 80 s.
- **State today: rc 1, 218 PASS, 7 FAIL, 1 ERROR.** None was visible anywhere before this run.
  - FAIL check-drain-sink-caps.sh: 1 unbounded drain-sink site with no cap / allowlist ack
  - FAIL check-platform-lock.sh: 3 platform-locked sites with no acknowledgement
  - FAIL check-unpaired-capture.sh: 312 ACTIVE unpaired captures in task Verification blocks
  - FAIL check-vacuous-verification.sh
  - FAIL check-workflow-adoption.sh: designer project aef-inception-lifecycle not in .fabric/workflow-adoption.yaml
  - FAIL b11-enckey-fixtures.sh: e144_e48_register_check_runs_at_start missing or failed (E-48, E-144)
  - FAIL commit-pending-fixtures.sh: W1 resume.md not wired (already T-3914)
  - ERROR runme-fixtures.sh: timed out at the runner's 300 s per-member cap (GUARD_LAYER_TIMEOUT; release.yml sets 600). The suite needs ~25 min here, so it can never finish inside the layer, locally or in CI: the 510-case runme suite is effectively outside the guard layer.
- **Consequence for the design:** a daily run that just says "FIRING" would be red from day one and every day after, which is how a signal gets ignored. The report has to separate "turned red since the last run" from "standing red since <date>", as the WARN first-red ledger (.context/checks/guard-warn-first-red, T-3260) already does for the WARN class.

### 2026-12-06 — operator ruling: how the FAIL class is run and reported
- **Asked:** A. full FAIL class daily inside the existing release canary (no new cron, ~30 min background CPU a day), session start shows NEW reds by name and standing reds with their age, the runme suite gets a limit it can finish in / B. static checks daily, fixture suites weekly / C. schedule nothing until today's seven reds are worked off.
- **Operator's words:** "A"
- **Chose:** A.
- **Found while starting:** `runme-fixtures.sh` already declares `# guard-layer-timeout: 900` and was still cut at 300 s. Cause: `--only-class` filters m_name/m_kind/m_cmd/m_class/m_reason but not m_timeout (scripts/run-guard-layer.sh:350-363), so declared limits land on the wrong members after filtering. Own bug, own task (T-3918); it must be fixed first, since A runs `--only-class fail`.

### 2026-12-06 — result, and what stays open
- **Second sweep (16:05–16:52Z):** 6 red, all standing. `b11-enckey-fixtures.sh` failed in the measurement run and passed in both sweeps: possibly flaky, not on the ledger, watch for it turning up as NEW.
- **Margin:** runme-fixtures took 1725 s and 1408 s against its 1800 s limit. A loaded host can push it over; it would then show as ERROR by name, not as clean.
- **Display:** canary-status cuts the line at 120 characters, so the sixth name is cut off at session start. The log and the ledger hold the full list.
- **The reds themselves are not this task:** T-3919 (drain-sink-caps), T-3920 (platform-lock), T-3921 (unpaired-capture), T-3922 (vacuous-verification), T-3923 (workflow-adoption); commit-pending-fixtures is T-3914.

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

### 2026-12-05T22:12:12Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-3917-a-fail-class-source-guard-can-fire-for-w.md
- **Context:** Initial task creation

### 2026-12-06T12:56:28Z — status-update [task-update-agent]
- **Change:** status: captured → started-work
- **Change:** horizon: next → now (auto-sync)

### 2026-12-06T21:29:27Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed

## Reviewer Verdict (v1.5)

- **Scan ID:** R-fd98984d
- **Timestamp:** 2026-12-06T21:29:35Z
- **Catalogue:** v1.3-seed
- **Overall:** CONCERN
- **Scope:** static anti-pattern scan; PASS means no anti-pattern was found, not that the criteria hold
- **Needs Human:** no
- **Findings:** 1

**Per-AC findings:**

- **AC#4 (Agent)** — Shown working on this host: the job's next (or a forced) run produces a result that `bash scripts/canary-status.sh` or `scripts/session-start-alerts.sh` displays; docs/operations/guard-layer-and-canar
  - **AC-verify-mismatch** (narrow, heuristic) — `path=scripts/canary-status.sh in: Shown working on this host: the job's next (or a forced) run produces a result that `bash scripts/canary-status.sh` or `scripts/session-start-alerts.s`
