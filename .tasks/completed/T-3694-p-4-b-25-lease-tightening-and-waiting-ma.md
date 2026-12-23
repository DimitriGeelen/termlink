---
id: T-3694
name: "P-4: B-25 lease tightening and waiting-mail signal K-34"
description: >
  arc-011 plan unit P-4 (docs/design/interactive-agent-communication-08-plan.md v0.3,
  approved G-0 2026-11-12): B-25: lease tightening (origin counting, `ignored: origin`,
  PostToolUse no longer renews, provisional SessionStart claim, fast takeover V-20)
  and the waiting-mail signal K-34 (V-21)

status: work-completed
workflow_type: build
owner: agent
horizon: null
tags: [arc:arc-011]
components: [crates/termlink-cli/src/cli.rs, crates/termlink-cli/src/commands/main_lease.rs, crates/termlink-cli/src/main.rs, crates/termlink-cli/tests/main_lease_integration.rs, crates/termlink-hub/src/channel.rs, crates/termlink-session/src/main_lease.rs, crates/termlink-sidecar/src/api.rs, crates/termlink-sidecar/src/daemon.rs, crates/termlink-sidecar/src/deliver.rs, crates/termlink-sidecar/src/hook.rs, crates/termlink-sidecar/src/lease.rs, crates/termlink-sidecar/src/lib.rs, crates/termlink-sidecar/src/mail_waiting.rs, crates/termlink-sidecar/src/meter.rs, crates/termlink-sidecar/tests/api_tests.rs, crates/termlink-sidecar/tests/b25_mail_waiting_wiring.rs, crates/termlink-sidecar/tests/e153_origin_check.rs, crates/termlink-sidecar/tests/meter_tests.rs, runme.sh, tests/b25-lease-fixtures.sh]
related_tasks: [T-3357, T-3686, T-3359, T-3654, T-3426]
plan_unit: P-4
arc_id: arc-011
depends_on: [T-3686]
origin: {kind: "operator", source: "T-3357", ref: "G-0"}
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
created: 2026-11-12T16:56:27Z
last_update: 2026-12-23T21:22:52Z
date_finished: 2026-12-23T21:22:52Z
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
  - ts: '2026-11-12T18:51:37Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      AS_DELIVERY_TRUTH: 0
      AS_FAILURE_SURFACED: 0
      AS_OPERATOR_SIMPLICITY: 3
      D1: 2
      D2: 0
      D3: 3
      D4: 0
      F-TRUST: 0
      F-SURFACE: 0
      F-CONV-RECALL: 0
    rationale: 'AS_DELIVERY_TRUTH=0 (L0: no signal); AS_FAILURE_SURFACED=0 (L0: no
      signal); AS_OPERATOR_SIMPLICITY=3 (L3:keyword=rollback); D1=2 (body:learning-ref);
      D2=0 (no-signal); D3=3 (body:component-discoverability); D4=0 (no-signal); F-TRUST=0
      (L0: no signal); F-SURFACE=0 (L0: no signal); F-CONV-RECALL=0 (L0: no signal)'
    rubric_sha: e4a00f38e801
    driver_set: product
cost_estimate_proposed:
  - ts: '2026-11-23T14:45:25Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 5
      tier: 2
      effort: 8
    rationale: blast_radius=5 (6-file-refs-derived-T-3189); tier=2 
      (workflow:build); effort=8 (lines=404,acs=6)
    rubric_sha: e4a00f38e801
  - ts: '2026-12-12T18:52:48Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 9
      tier: 2
      effort: 8
    rationale: blast_radius=9 (3-fabric-paths, 54-dependents-cross-cutting); 
      tier=2 (workflow:build); effort=8 (lines=461,acs=6)
    rubric_sha: e4a00f38e801
---

# T-3694: P-4: B-25 lease tightening and waiting-mail signal K-34

## Context

**Background / trigger:** Plan unit **P-4** (build, PH-2) of the arc-011 step-8 build plan
`docs/design/interactive-agent-communication-08-plan.md` v0.3, approved by the operator 2026-11-12 (G-0, T-3357
`## Decisions`). Plan row: B-25, lease tightening (origin counting, `ignored: origin`, PostToolUse no longer renews,
provisional SessionStart claim, fast takeover V-20) and the waiting-mail signal K-34 (V-21). Serves B-25, K-22, K-34.
This task replaces T-3359 (proposed superseded by the plan, section 7.1; the main lease itself was built by T-3654).

**Problem / hypothesis:** The built main lease (T-3654) renews on any tool use and counts every prompt alike, so a
non-human origin can hold or take the lease, and mail waiting at a non-main copy is invisible. Ruling A (T-3426) builds
B-25 second, after the seam fix P-3 (same file `main_lease.rs`).

**Goal:** Lease tightening per B-25 and the K-34 waiting-mail signal.

**Expected outcome:** The B-25 specs pass; `termlink main status` shows `origin` and `last_human_at` on the W1 pair;
projects reporting origin `absent` behave as before until they report origin (NID). The parity fixtures for AEF's
adapter (request P-44) and the signal for AEF's Watchtower view (request P-45) exist after this unit.

**Rollback:** per project: hooks back to the built renew rule; lease records kept.

Depends on: T-3686 (P-3 serial: P-3 merged; same file main_lease.rs; the tightening is tested without seams obeyed in production)
Depends on: gate G-0 (decision: plan approved 2026-11-12; satisfied)
Unblocks: P-5 (T-3695), P-6 (T-3696), P-32 (T-3360), P-35 (T-3654), P-38 (T-3717); requests P-44, P-45.

## Acceptance Criteria

### Agent
- [x] The B-25 specs pass (origin counting, `ignored: origin`, PostToolUse no longer renews, provisional SessionStart claim, fast takeover V-20, waiting-mail signal K-34 / V-21)
- [x] Projects whose origin is `absent` behave as before until they report origin (NID)
- [x] The unit's fixture suite exits 0 with a PASS line per B-25 E-n and its mutant list is all killed (FP 3.1.b)
- [x] `termlink main status` shows `origin` and `last_human_at` on the W1 pair (2026-12-23, T-4074: `termlink main status` -> "origin: human | last_human_at: 1798053269747 (425s ago) | state: held"; the sidecar status lease of claude-termlink and claude-termlink-alt both carry origin=human, last_human_at=1798053269747)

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

# Plan P-4 check (08-plan section 4): the fixture suite prints a PASS line per in-scope E-n (DEFERRED lines name what
# this unit could not serve), and every mutant (FP 3.1.b) is KILLED on a clean export of HEAD.
bash tests/b25-lease-fixtures.sh > .context/working/.t3694-fix.out 2>&1 && grep -q "ALL IN-SCOPE PASS" .context/working/.t3694-fix.out
grep -q "^PASS E-24 " .context/working/.t3694-fix.out && grep -q "^PASS E-22 " .context/working/.t3694-fix.out && ! grep -q "^FAIL " .context/working/.t3694-fix.out
bash tests/b25-lease-fixtures.sh --mutants > .context/working/.t3694-mut.out 2>&1 && grep -q "ALL MUTANTS KILLED" .context/working/.t3694-mut.out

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

### 2026-11-28 10:50Z — step-4 entry condition MET: a task-notification is reported automated/harness-mark
- **What changed:** be.73 (AEF T-5437) still missed: our sample showed the hook's prompt_id equal to the record's promptId while the record was not yet on disk, i.e. Claude Code writes a task-notification record after the hook. AEF withdrew its diagnosis and shipped T-5439 in be.74: origin decided from the `<task-notification>` envelope in the hook payload. Vendored by T-3880 (operator run runme-20261128T104257Z-3715540, 11a OK, commit ff9b94e3c).
- **Evidence:** `termlink sidecar status --json` (claude-termlink) after that run: this session's `last_prompt` origin "automated", basis "harness-mark" — the task-notification that reported the run's end. Counters: origin_inconsistent 0.
- **Plan impact:** step 5 (the operator's origin-reporting go, runme action 39) can now be brought to the operator.
- **Triggered:** decision brief for the go.

### 2026-11-27 21:30Z — AEF T-5379 vendored (be.70), and its first field sample still misses
- **What changed:** T-3876 vendored AEF v1.8.16-be.70 (operator run runme-20261127T211732Z, 11a OK, commit ac58e4a38). be.70 carries T-5379: the origin check matches the transcript record by prompt_id and re-reads for up to 0.4 s, logging each lookup to `.context/sidecar/receiver/origin-lookup.log`.
- **First sample (this session's transcript):** a task-notification turn at 2026-11-27T21:21:45.599Z (promptId f9972525…, origin.kind task-notification, turnOrigin task_notification, promptSource system). Its lookup: `mark=none by=none prompt_id=yes reads=9 waited_ms=420`, i.e. the hook had a prompt_id but no record matched it within the window, so `classify_origin` (interactive session) returned human/inferred, the same misclassification as before.
- **Plan impact:** step 5 (the operator's origin-reporting go, runme action 39) stays on hold. The step-4 entry condition is NOT met yet: "a task-notification arrives automated/harness-mark".
- **Triggered:** reported to AEF with the record and the log line (2026-11-27 ~21:30Z), asking for the hook's prompt_id and the newest promptId seen to be logged, to tell an id mismatch from a late write.

### 2026-11-23 21:41Z — a harness-generated prompt was counted human and re-took main (finding)
- **What changed:** the main lease had lapsed while the session was idle (action 39 at 21:40:56Z: "no main holder").
  At 21:41:00.367Z Claude Code delivered a background-task `<task-notification>` prompt; the transcript marks it
  generated (`origin.kind: task-notification`, `promptSource: system`). The sidecar received `prompt_submit` at
  21:41:00.710Z with `origin: human, basis: inferred`; `origin_overridden` stayed 0; the hub renewed main for this
  session (`last_human_at_ms` 1795470060796). Two checks let it through:
  1. AEF `classify_origin` (`adapter2.py:204`): `transcript_mark` found no generated record, so `interactive` gave
     `human/inferred`. Hypothesis (unproven): the hook runs before the record is in the file, which the docstring
     itself allows ("None when no record ... the hook may run before it is written").
  2. TermLink `check_origin` (`meter.rs:1417`): it downgrades only when there is NO `client` byte since the previous
     submit. `session.input_activity` on this PTY shows 1234 `client` writes and only 38 `client_auto`; mouse/scroll
     input while the operator reads counts as `client`, so an operator who is present lets any generated prompt pass.
- **Plan impact:** the earlier correction's "`origin_overridden: 0`, none failed the check" is weak evidence. The
  switch carries no lockout risk from this (it errs towards human), but it would not stop generated prompts holding
  main while the operator is at the terminal; it would still stop doorbell lines and non-interactive sessions.
- **Triggered:** reported to AEF (finding 1); finding 2 needs its own task if the operator wants the counter test
  tightened.

### 2026-11-23 — `basis: inferred` is the expected end state, not a missing binding (correction)
- **What changed:** I had told the operator the check after the session restart was "S1 bound and `last_prompt`
  basis `pty-input`". That second half cannot happen: AEF's adapter reports a human prompt only as
  `inferred` (`.agentic-framework/lib/sidecar/adapter2.py:21`, `:214`, per 17.5.d), and `check_origin`
  (`crates/termlink-sidecar/src/meter.rs:1417`) only downgrades; a human prompt confirmed by `client` bytes keeps the
  reported basis. Measured 2026-11-23 on this session (10c2f139): `s1: known`, `last_prompt.origin: human`,
  `basis: inferred`, sidecar counter `origin_overridden: 0` over the session's prompts (none failed the counter check).
- **Plan impact:** action 39's readiness test (S1 bound, checked human prompt, fresh) is the right test; it does
  not read basis. The go for step 5 needs no further evidence from this side.
- **Triggered:** the step-5 go goes to the operator as its own decision.

### 2026-11-13 — 04 17.5.d measured by AEF (T-5054): harness marks downgrade only, never prove human
- **What changed:** AEF measured 3,670 prompt records (Claude Code 2.1.267): the transcript marks generated prompts
  (origin.kind task-notification | peer | human; promptSource typed | suggestion_accepted | queued | system; turnOrigin
  human | task_notification | scheduled; scheduledTaskId). PTY-injected text is recorded human/typed.
- **Plan impact:** confirms the design: a harness mark may only downgrade a prompt to automated; human is decided by
  the receiver's PTY check (E-153, origin_checked). Open (AEF slice 1): whether the UserPromptSubmit hook input carries
  the marks or only the transcript.
- **Triggered:** nothing new; recorded for 04 17.5.d (source: AEF msg 0bdd8c35, conversation termlink-arc011-p44-adapter2).
- **Correction (AEF msg c6305296):** promptSource `queued` is NOT a generated prompt: every queued record carried
  origin.kind human (text the operator typed while the agent was busy), so it stays unmarked and the PTY check decides.
  Until the hook-input keys are known (field trial), AEF's adapter reads the current prompt's own transcript record
  (last 256 KiB, matched on the prompt text) and falls back to inferred/unknown.

### 2026-11-12 — B-25 built in main_lease.rs; K-34 definition built, its wiring blocked
- **What changed:** The hub has no receive stamp of its own (`channel.post` stores the client's `ts`), so CR-6.21's
  `hub_rx_ms` needs a hub change, and `crates/termlink-hub` is barred to this dispatch (T-3701). The fast-takeover age
  therefore uses the record time, with the v0.2 30 s cross-host margin (FCW-56 v0.2) when holder and taker are on
  different hosts. The waiting-mail signal (AL-13) needs the sidecar's per-tick loop in `daemon.rs` and the store's
  role-mail view; `daemon.rs` is barred (T-3693), so the definition, the episode state and the OOB step are built and
  tested as `termlink-sidecar::mail_waiting`, and the tick is not wired yet. E-153's receiver-side origin check needs
  the meter's input counters (`meter.rs`/`hook.rs`, barred).
- **Plan impact:** P-4 cannot close in this dispatch: E-28's landing places (status `main.mail_waiting`, the
  needs-attention entry, the non-main line) and E-153 wait on the barred files; `hub_rx_ms` waits on a hub unit.
  The session-start line needs no script change: `scripts/session-start-alerts.sh` section 1d prints every sidecar
  needs-attention entry, and the signal raises kind `main-mail-waiting`.
- **Triggered:** follow-ups named in the hand-back (wire `mail_waiting` into the daemon tick; hub receive stamp).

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

### 2026-11-28 — Step 5: switch 010-termlink to origin reporting (operator ruling: "A")
- **Chose:** A — go now. runme action 39 switches claude-code to origin reporting for 010-termlink once its lockout guard reads the main holder ready (S1 bound, a checked human prompt within 24 h), reads it back, and switches back off by itself (REVERTED, counted FAILED) if no human-counted prompt arrives within 6 h.
- **Operator's words:** "A" (2026-11-28), after a plain-language brief and a follow-up "Can you give me a little bit more context, background and what the options are?" answered with the main lease, the 23 November re-take, origin checking, the guard and the 6-hour revert.
- **Why:** be.74 (AEF T-5439) made task-notifications report automated/harness-mark (TermLink meter, 2026-11-28 10:50Z), the step-4 entry condition; the guard makes a wrong call a few hours of waiting mail, while staying in built mode keeps the known re-take bug.
- **Rejected:** B (wait 2-3 days for more samples: the guard already gives that safety), C (stay in built mode).
- **Scope:** 010-termlink only. Other projects come back to the operator separately.
- **Readiness at ruling time:** holder = this session (claude-termlink, 10c2f139-…); the ruling prompt itself recorded origin human, s1 known.

### 2026-11-23 — work this task although the estimator scores it low-value (operator ruling: "B")
- **Chose:** B: under the autonomous mandate, the focus anchor outranks the estimator score for the arc-011 one-main
  critical path (T-3694, then T-3654, T-3669), plus the T-3853 scope fix. The operator said "A", then interrupted and
  said "B".
- **Why:** the estimator (heuristic, proposed only) scores this task 33 / lv-hc; the mandate's Q1/Q2 gate would
  exclude the work the operator's focus anchor names.
- **Rejected:** A (without T-3853), C (scores binding, run stops), D (T-3433 to its dependency wall). No score changed.

### 2026-11-21 — how the W1 pair reports prompt origin (operator ruling: "A")
- **Chose:** A of the revised brief, i.e. route C in order:
  1. TermLink makes S1 (the PTY input counters) bind for the interactive session. Checked 2026-11-21: unbound, "no harness_pid reported".
  2. TermLink adds a lockout guard to the origin-reporting switch action. It refuses unless a checked-`human` claim has been seen, and it reverts automatically.
  3. TermLink sends AEF a scoped request: one `prompt_submit` report into the W1 socket from `sidecar-inbox`, adapter/2's guard and BUSY stay off, with the test list from the reviews.
  4. Observe before any switch: human prompts read `human`, zero `unknown`.
  5. The switch comes back to the operator as its own approval.
- **Why:** all three external reviews (`docs/reports/T-3694-reviews/`: claude-code, codex, opencode, all independent) chose C. The S1 check shows that no route can return `human` until binding is fixed, and that fix is TermLink's own and is needed by every route.
- **Rejected:**
  1. B, the gated W1 prompt hook (permanent two claims per prompt).
  2. C, moving the W1 pair onto AEF's hook stack (switches off working W1 behaviour).
  3. D, parking the criterion.
  4. The first brief's automatic fallback to A after a week (codex and opencode: no technical justification). If AEF cannot take C, the agent brings a new brief.
- **Left open:** the switch itself (operator approval, its own runme action).
- **Progress 2026-11-21:**
  1. Step 1 built as T-3848 (W1 session-start reports `harness_pid`; deploys with the next runme, then binds at the session's next start).
  2. Step 3 sent to AEF (msg 6745a655, conversation `termlink-t3694-w1-origin`, received direct). The request is scoped: prompt_submit only when W1 hooks are present, adapter/2 stays off, failures give origin `unknown`, behind a flag that defaults off, with the five tests.
  3. Step 2 (switch lockout guard) not built yet. It is needed only before a switch, which waits for AEF's change and the observation period.

### 2026-11-12 — origin reporting is decided per harness at the hub, by an operator record only
- **Chose:** a `main-config:<project>` topic (forever retention, owner and reason named) holding `OriginReporting`
  records written only by `termlink main origin-reporting --harness H [--off]` (the operator act, to be run from a
  runme action at rollout P-35). Claims from a harness not switched on are decided exactly as built and tagged
  `origin: absent|<given>` (NID); a switched harness gets the AL-11 table.
- **Why:** CR-6.6: never switched by a claim, never reverted by retention; unreadable switch = unknown (FCW-201).
- **Rejected:** switching on the first claim that carries an origin (the v0.1 rule; mutant M4 pins that it is gone).

### 2026-11-12 — vacancy with an operator pin naming another session
- **Chose:** for a reporting harness a human prompt does not take a VACANT lease pinned to another session (AL-11
  guard `pinned in {none, me}`); the built path keeps its behaviour (takes after quiet and cooldown).
- **Why:** the table states the guard; the built path is unchanged for NID.
- **Rejected:** applying the built behaviour to reporting harnesses too.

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

### 2026-11-12T16:56:27Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-3694-p-4-b-25-lease-tightening-and-waiting-ma.md
- **Context:** Initial task creation

### 2026-11-12T18:51:34Z — status-update [task-update-agent]
- **Change:** status: captured → started-work
- **Change:** horizon: next → now (auto-sync)

### 2026-12-23T21:22:52Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed

## Reviewer Verdict (v1.5)

- **Scan ID:** R-b142c4cd
- **Timestamp:** 2026-12-23T21:28:05Z
- **Catalogue:** v1.3-seed
- **Overall:** PASS
- **Scope:** static anti-pattern scan; PASS means no anti-pattern was found, not that the criteria hold
- **Needs Human:** no
- **Findings:** none
