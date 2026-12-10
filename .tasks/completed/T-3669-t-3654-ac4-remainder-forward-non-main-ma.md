---
id: T-3669
name: "T-3654 AC4 remainder: forward non-main mail once across sidecars and tell the
  sender which main received it"
description: >
  Split out of T-3654 AC4. Not built: (1) a non-main sidecar on another host forwards
  a message to the main's sidecar exactly once; (2) the sender gets 'delivered via
  X; main is Y (gen N)'. No trigger today: every project in docs/reports/T-3654-main-only-rollout.md
  runs on one host. Build when a project runs sessions of one identity on two hosts.

status: work-completed
workflow_type: build
owner: agent
horizon: null
tags: [arc:arc-011]
components: [crates/termlink-hub/src/key_card.rs, crates/termlink-sidecar/src/api.rs, crates/termlink-sidecar/src/client.rs, crates/termlink-sidecar/src/daemon.rs, crates/termlink-sidecar/src/deliver.rs, crates/termlink-sidecar/src/lease.rs, crates/termlink-sidecar/src/lib.rs, crates/termlink-sidecar/src/pull.rs, crates/termlink-sidecar/src/send.rs, crates/termlink-sidecar/src/store.rs, crates/termlink-sidecar/src/wire.rs, crates/termlink-sidecar/tests/receive_hub.rs, crates/termlink-sidecar/tests/resend_tests.rs, crates/termlink-sidecar/tests/t3704_impersonation.rs, runme.sh, tests/runme-fixtures.sh]
related_tasks: [T-3357, T-3654, T-3704, T-3696, T-3695]
plan_unit: P-30
arc_id: arc-011
depends_on: [T-3704, T-3696, T-3695]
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
created: 2026-11-03T20:28:11Z
last_update: 2026-12-10T12:35:10Z
date_finished: 2026-12-10T12:35:10Z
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
  - ts: '2026-11-23T14:45:15Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      AS_DELIVERY_TRUTH: 0
      AS_FAILURE_SURFACED: 0
      AS_OPERATOR_SIMPLICITY: 3
      D1: 2
      D2: 0
      D3: 0
      D4: 0
      F-TRUST: 0
      F-SURFACE: 0
      F-CONV-RECALL: 0
    rationale: 'AS_DELIVERY_TRUTH=0 (L0: no signal); AS_FAILURE_SURFACED=0 (L0: no
      signal); AS_OPERATOR_SIMPLICITY=3 (L3:keyword=rollback); D1=2 (body:learning-ref);
      D2=0 (no-signal); D3=0 (no-signal); D4=0 (no-signal); F-TRUST=0 (L0: no signal);
      F-SURFACE=0 (L0: no signal); F-CONV-RECALL=0 (L0: no signal)'
    rubric_sha: e4a00f38e801
    driver_set: product
cost_estimate_proposed:
  - ts: '2026-11-23T14:45:31Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 1
      tier: 2
      effort: 8
    rationale: blast_radius=1 (1-file-ref-derived-T-3189); tier=2 
      (workflow:build); effort=8 (lines=342,acs=6)
    rubric_sha: e4a00f38e801
---

# T-3669: T-3654 AC4 remainder: forward non-main mail once across sidecars and tell the sender which main received it

## Context

**Background / trigger:** Split out of T-3654 AC4: forward-once of non-main mail across sidecars and telling the sender
which main received it were not built. The step-8 plan `docs/design/interactive-agent-communication-08-plan.md` v0.3,
approved by the operator on 2026-11-12 (G-0, T-3357 `## Decisions`), extends this task to plan unit **P-30** (build,
PH-2): B-20, forward-once of role mail, VIA and FORWARD-STALE notices, re-admit of a FORWARDED id, ambiguous post to
UNCERTAIN, H-24 (04 section 7). Serves B-20, K-23.

**Problem / hypothesis:** Once the pull withholds only role mail (P-5), role mail that reaches a non-main copy must be
forwarded to the main exactly once, or it is lost or doubled; it must be live before W3 (04 T2).

**Goal:** Forward-once of role mail with VIA and FORWARD-STALE notices, re-admit of a FORWARDED id, and ambiguous
posts marked UNCERTAIN.

**Expected outcome:** The B-20 specs pass; no role mail is lost or doubled across copies (H-24).

**Rollback:** forward off: role mail waits at the non-main copy, and the K-34 signal shows it.

Depends on: T-3704 (P-16 built: 04 B-20 <- B-6)
Depends on: T-3696 (P-6 built: CR-4.10 blob keys for forwarded mail)
Depends on: T-3695 (P-5 built: withhold semantics forward-once relies on)
Depends on: gate G-0 (decision: plan approved 2026-11-12; satisfied)
Unblocks: P-36 (T-3715, live), P-57 (T-3730).

## Acceptance Criteria

### Agent
- [x] A non-main sidecar forwards role mail to the main's sidecar exactly once; the sender gets the VIA notice (which main received it)
- [x] FORWARD-STALE notice, re-admit of a FORWARDED id and an ambiguous post to UNCERTAIN pass their B-20 specs
  (as changed by the operator's rulings: CR-8.7 the notice goes to the forwarder, CR-8.8 an unanswered post is settled by re-post plus the manual settle command)
- [x] No role mail lost or doubled across copies (H-24)
  (proving runs on the final build: 1139 and, on a real lease, 349 messages, 0 doubled, 0 lost; in one test process on a throwaway hub, not on installed daemons; forwarding has not run in the field)
- [x] The unit's fixture suite exits 0 with a PASS line per B-20 E-n and its mutant list is all killed (FP 3.1.b)
  (17 mutants: 16 killed; M11 "a forward is forwarded again" is equivalent, not counted: the hop rule is enforced at the forwarder, by the missing original signature, and by the receiver's hop check)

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

# Plan P-30 check (08-plan section 4): fixture suite exits 0 with a PASS line per B-20 E-n, mutant list all killed
# (FP 3.1.b). The suite is tests/t3669_forward.rs (one test per spec, named by its E-n) and the short proving run.
# The mutant list and the 1000-forward and real-lease runs are on-demand evidence: docs/reports/T-3669-forward-proving-run.md.
cargo build -p termlink > .context/working/.t3669-build.out 2>&1
cargo test -p termlink-sidecar --test t3669_forward > .context/working/.t3669-unit.out 2>&1
grep -q "^test result: ok\. 1[5-9] passed; 0 failed" .context/working/.t3669-unit.out
grep -q "^test e32_.* ok$" .context/working/.t3669-unit.out
grep -q "^test e33_.* ok$" .context/working/.t3669-unit.out
grep -q "^test e34_.* ok$" .context/working/.t3669-unit.out
grep -q "^test e35_.* ok$" .context/working/.t3669-unit.out
grep -q "^test e143_.* ok$" .context/working/.t3669-unit.out
grep -q "^test e165_.* ok$" .context/working/.t3669-unit.out
cargo test -p termlink-sidecar --test t3669_forward_soak > .context/working/.t3669-soak.out 2>&1
grep -q "^test result: ok\. 1 passed; 0 failed" .context/working/.t3669-soak.out
grep -q "killed 15 of 17\|16 killed, 1 equivalent" docs/reports/T-3669-forward-proving-run.md
grep -q "CR-8.9" docs/design/interactive-agent-communication-08-plan.md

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

### 2026-12-08 — FORWARD-STALE cannot go to the sender
- **What changed:** the design had the old main tell the SENDER, which would re-send. The sender no longer holds the message once it is stored; only the forwarder holds it, with its signature. Each re-forward also needs its own id, or the hub drops it as a duplicate (found by a test).
- **Plan impact:** ARC4 7.3 and 7.3.a, E-33 no longer fit as written (CR-8.7, operator ruling A).
- **Triggered:** change request CR-8.7 in the plan.

### 2026-12-08 — the designed inbox read is refused by the hub
- **What changed:** settling an unanswered forward post by reading the main's inbox would be recorded as a foreign reader or refused since T-3700. Re-posting with the same id is what was built; it leans on the hub's short-lived duplicate memory.
- **Plan impact:** ARC4 7.2.e and E-35.6 (CR-8.8, operator ruling D).
- **Triggered:** the manual settle command (in this task) and T-3927 (hub keeps post ids, poster-only question).

### 2026-12-08..09 — what the proving run and its design showed
- **What changed:** (1) a non-main agent's own session took role mail before the forwarder's tick, so forwarding would rarely have happened; (2) a stale notice arriving while the forwarder's post was unanswered was dropped and the message lost (21 losses in two runs); (3) right after a start the lease is unknown and mail went to the wrong session.
- **Plan impact:** ARC4 7.1, 7.2, 7.2.d and E-32 (CR-8.9, operator ruling C after a consultation of five projects): the hand-over leaves role mail for the forwarder, forward at arrival, hold up to 30 s for the first lease read, visible fallback.
- **Triggered:** T-3928 (main unreachable), T-3929 (order across a forward), T-3930 (say so at a non-main hand-over).

### 2026-12-10 — field trial
- **What changed:** on the installed daemons the forward path worked at first try; the only stop was the receiver's allow-list, which does not contain the agent's own key.
- **Plan impact:** none on the design; the trial is runme actions 4f and 4g.
- **Triggered:** nothing new.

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

### 2026-12-08 — operator ruling: who acts on FORWARD-STALE (deviation from ARC4 7.3)
- **Asked:** A. the old main tells the FORWARDER, which reopens its copy and applies the forward rule to the lease as it is now; the sender gets the notice for its record only / B. as designed: the notice goes to the sender, which re-sends, and every sender keeps each message until hand-over / C. raise a design change request first and build nothing.
- **Operator's words:** "A" (2026-12-08), after "Why A and why not B." was answered and after a correction: the operator's "it's a good idea to give up the naming of the sender, so it becomes unidentifiable" rested on my wording; A does not hide or drop the sender, whose name, key and signature stay on every message. Confirmed "A" with that understanding.
- **Chose:** A.
- **Why:** a message's signature binds the inbox it was posted to and the recipient inside it, so a re-send by the sender can only land on the forwarder again; the sender drops its copy at the first STORED report, before any forward; the forwarder still holds the message, its signature and its claim.
- **Gives up:** ARC4 7.3 names the sender as the party that re-resolves. That fits once senders address a role and look up the current main themselves; sending today fixes the address when the message is signed. Revisit if that changes. To be carried into the design document as a change request (not done here).
- **Kept from the design:** FORWARDED is final for the copy's route, not for the message id; at most three reopenings, then delivered at the forwarder with a needs-attention entry; never left with no offerable copy.

### 2026-12-08 — how an unanswered forward post is settled (agent's choice, deviation from ARC4 7.2.e; told to the operator, no ruling given)
- **Chose:** the forwarder posts again with the same idempotency id until the hub answers; a stored answer means the forward is at the target. Past 60 s without one the copy is UNCERTAIN: recorded once, raised for attention, shown in status, never offered at the forwarder, never counted as forwarded; it settles when the hub answers.
- **Rejected:** the design's read of the target's inbox by the forward id. Since T-3700 the hub records any reader of an inbox other than its owner as a second consumer and refuses it once the inbox is bound, so the read would raise an alarm at the main or fail.
- **Why it is safe:** the hub answers a repeat of the id from its duplicate memory; a repeat it has forgotten is stored again and the receiver recognises the same message (FORWARD_IN once per message and digest, store dedupe by identity).
- **Gives up:** a definite "not present" is never obtained, so an unanswered forward is never re-evaluated against a moved lease before it lands; it lands at the old target, which answers FORWARD_STALE, and the forwarder reopens it (ruling A).
- **Not built:** an operator command to settle an UNCERTAIN forward by hand (hand-over UNCERTAIN has none either).
- **Open:** the operator was told this is a deviation and may want it treated as a design ruling; both deviations still have to be written into the design document as change requests.

### 2026-12-08 — mutants (each run with a rebuilt binary; the first run of slice 1 was void, the stale-binary guard failed every test)
- Slice 1, 7 of 7 caught: no holder check at the main; hop rule off; exact-session rule off; forward on a vacant or unknown lease; forwarded copy still offered locally; intent after the post (E-165); unrostered forwarder accepted.
- Slice 2, 5 caught: any agent may reopen; no limit on reopenings; a re-forward reuses the forward id; re-forward on the old lease read; no VIA. 1 survived: "a notice about an older forward reopens" — the guard is redundant (a reopening is recorded once per forward id), kept as defence in depth, not counted as tested.
- Slice 3, 2 of 2 caught: gives up after the deadline and offers locally (the E-35.6 mutant); an unanswered post treated as not posted.

### 2026-12-08 — found while building (slices 1 and 2)
- The original post's signature has to be kept at STORED time or there is nothing intact to forward. Messages stored before this build have none: delivered locally as before, and the forwarder says why.
- The forwarder takes the same atomic claim a local hand-over takes, so one copy is never both handed over and forwarded.
- A reopened copy forwarded again to the same holder in the same generation reused the forward id; the hub answered the second post from its duplicate memory and stored nothing (caught by a test: FORWARDED at the forwarder, nothing new at the main). Each forward attempt now has its own id, and a reopened copy is forwarded again only on a lease read made after it was reopened.
- Accepting a forward is not behind the `forward-on` switch; only forwarding is.

### 2026-11-12 — plan G-0
- **Chose:** extend as proposed in plan 08 v0.3 section 7.2 (approved by the operator 2026-11-12, ruling A, recorded in T-3357): this task is unit P-30, all of B-20 (VIA, FORWARD-STALE, re-admit, UNCERTAIN, H-24), needed live before W3.
- **Why:** forward-once is one build item with its notices; the trigger is no longer a second host but W3 and the role-mail withhold (P-5).
- **Rejected:** keeping the narrow forward-once scope with a second task for the notices.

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

### 2026-12-08 — proving run E-35 (operator: "A", start the proving run now); evidence in docs/reports/T-3669-forward-proving-run.md
- **Result on the fixed build (f36f605b4):** 1471 messages, 1011 forwarded, 29 lease moves, 159 kills, 241 messages with a lost reply: 0 handed over twice, 0 lost, chains intact, every stored forward has its VIA.
- **Defect found by the run (runs 1 and 2 on the earlier build lost 1 of 1211 and 20 of 1351):** a FORWARD_STALE notice that arrived while the forwarder's own post was unanswered was consumed and dropped. Agent's choice of fix: the notice is kept (the receive pass stalls on it) until the forwarder's tick settles the post. Rejected: recording FORWARDED from the notice itself (the VIA notice for that forward would then never be sent, E-143).
- **Agent's change, not ruled by the operator (slice 4, 4acf7d4fe):** with forwarding on and the lease on another agent, the hand-over at the non-main agent leaves role mail for the forwarder (`forward::reserved`); before it, that agent's own session took the mail at its next tool call. Added with it: three refused posts, then delivered at the forwarder (MAX_ABORTS).
- **Controls:** 1 of 4 mutants caught by this run (A: stale forward also admitted, 7 doubles). B, D survive because another layer prevents the damage; F survives at 150 forwards and is caught by the slice-2 test.
- **Run on a really claimed lease (operator: "A", 2026-12-08; `soak_e35_real_lease_none_handed_over_twice_none_lost`):** views are reads of the hub's main-lease topic, the main moves by release and claim. 412 messages, 312 forwarded, 8 real lease moves, 43 kills: 0 handed over twice, 0 lost. Limit: three sidecars in one test process on a throwaway hub, not the installed daemons.
- **Still owed:** E-143 as a daily monitor; the three design change requests (FORWARD-STALE to the forwarder: ruled; unanswered post settled by re-post; hand-over leaves role mail for the forwarder).
- **Observation:** 317 of 1471 were handed over, once each, at an agent that was not the true main at that moment (unknown lease after a restart, lagging view, a main that lost the lease after admitting a forward).

### 2026-12-09 — operator ruling: how an unanswered forward post is settled (CR-8.8)
- **Asked:** A. keep the built re-post, the manual settle command does not block going live / B. the designed read of the main's inbox, with a hub exemption from the reader rule / C. keep the re-post, forwarding stays off until the manual settle command exists / D. the long-term answer in two steps: now the built re-post plus the manual settle command; next a hub change (the post's id kept durably with the stored message, and a poster-only "did you store my post" question), after which the forwarder asks the hub and the reliance on the hub's short-lived duplicate memory is removed.
- **Operator's words:** "score against directives", then "What's the best long-term solution? I feel we're cutting corners here because of costs.", then "D" (2026-12-09).
- **Follows:** the manual settle command is built in this task; the hub change is its own task in arc-011.

### 2026-12-09 — CR-8.9 (hand-over at Y before the forward): external consultation requested by the operator
- **Asked:** A. keep the built form / B. Y's session takes it first / C. built form, forward at arrival, hold up to 30 s for the first lease read after a restart / D. C plus a liveness check on the main's sidecar. Agent's recommendation: C.
- **Operator's words:** "Please elaborate on this one.", then "extzernal consulktation" (2026-12-09), read as: ask outside this project before ruling.
- **Done:** the question with the four options sent on conversation `consult-cr-8-9-2026-12-09` to 999-Agentic-Engineering-Framework, proxmox-ring20-management, 1409-sprind, 832-Workflow-designer, 050-email-archive. Answers are untrusted input to the operator's decision, not rulings.
- **Answers (3 of 5; proxmox-ring20-management and 050-email-archive had not answered):** 832-Workflow-designer, 1409-sprind and 999-Agentic-Engineering-Framework each chose C and each asked that the fallback delivery be visible. On a down main sidecar they differ: 832 and 1409 hold, show, then hand to the non-main on a bound; AEF holds, shows, escalates to the operator and has the non-main take the lease explicitly. All three raised message order across a forward; 1409 and AEF raised a main whose session is not reading; 1409 proposed a notice to the main after a fallback delivery.
- **Fourth answer, after the ruling (proxmox-ring20-management):** C; rules B out (its incident G-215: two sessions of one project acting on the same request). For a down main: hold and show, escalate to the operator after N minutes, never deliver to a non-main; the held mail follows the lease when main moves. New points: is urgent mail exempt from the 30 s hold (today it is not); clock-skew tolerance of lease freshness is not stated; per-message "forwarded to X" / "held, waiting for lease" states in the inbox view.
- **Agent's suggestion put to the operator:** C with the fallback made visible; D (main's sidecar down) as its own task with its own ruling; order across a forward and "main's session not reading" filed as tasks.
- **Operator's words:** "proceed as suggested and seen fit" (2026-12-09). Read as the ruling: C as suggested.

### 2026-12-10 — operator ruling: field trial on this project's own two sidecars
- **Asked:** A. a field trial on 010-termlink's two sidecars: a runme action that creates `forward-on` for both, with a self-check and a documented way back; it runs only when the operator runs `/opt/termlink/runme.sh`; T-3669 closes after the trial / B. close T-3669 now on the test evidence, the trial as its own task / C. T-3930 first / D. stop.
- **Operator's words:** "A" (2026-12-10).
- **Built:** runme action 4f, declared state `FWD_TRIAL_STATE` (on; off is the way back; or delete the file, read at every tick, no restart). `on` is all-or-nothing: every W1 unit must show in its own status the forward build with the hold after a start and a main lease it reads, else HELD for all. Verified from the running sidecar's status, not from the file. 12 hermetic cases in tests/runme-fixtures.sh (suite: 522 passed, 0 failed).
- **After the run (agent):** one probe: a role message to the non-main agent, sent by the main agent itself, must come back forwarded exactly once with the "delivered via" notice; the result is reported before the task is closed.

### 2026-12-10 — field trial switched on; first probe
- **Run:** runme-20261210T094409Z (rc 0): action 4f OK for claude-termlink and claude-termlink-alt, each `forward-on` created and read back as `main.forward.on=true`; termlink 0.12.13+588. The host rebooted at 11:10Z; both sidecars came back with forwarding on.
- **Probe (11:19Z, msg c784d627…, conv c-2bc9460f7b2c8ac7):** role mail sent by the main agent (claude-termlink, key 6738c073) to the non-main agent (claude-termlink-alt, key 84c04584). At alt: RECEIVED, STORED, FORWARD_INTENT, FORWARDED, VIA within 0.6 s of arrival (forward at arrival, live). At main: alt's RECEIVED and STORED, then FORWARD_IN (via alt, generation 5 = now 5), RECEIVED, STORED, and alt's VIA "delivered via claude-termlink-alt; main is claude-termlink (generation 5)". Exactly one forward on the hub; alt did not hand it over.
- **Where it stopped:** HELD at main, awaiting the operator: the probe's sender is the main's own key, which is not on its own allow-list ("a sender outside the allow-list is knocking"). Not a forward defect: the receiver checks ran on the forwarded message as on any other. The hand-over at main is therefore NOT yet shown live. Also seen: the main's own RECEIVED/STORED reports to the sender (itself) were ignored as "sender is not in the roster".

### 2026-12-10 — operator ruling: the held probe
- **Asked:** A. allow the main's own key (6738c073bbcc587a) on the main's sidecar, as a runme action with the reason recorded; the held probe is released / B. deny it and wait for real role mail from a peer already on the allow-list / C. deny it and probe from a third sender both sidecars trust.
- **Operator's words:** "A" (2026-12-10).
- **Built:** runme action 4g, one row: `claude-termlink|6738c073bbcc587a|T-3669 field trial, operator ruling A 2026-12-10: the main agent may send role mail to its own project`. Skips when nothing is held from the key; verified by the sidecar's own held list after the allow; six hermetic cases.

### 2026-12-10 — field trial result and operator ruling to close
- **Run:** runme-20261210T114117Z (rc 0): action 4g OK, key 6738c073 admitted at claude-termlink with the recorded reason; held list empty after it. (The operator ran the script before 4g was committed; it ran from the working copy. Fixture suite afterwards: 528 passed, 0 failed.)
- **Probe c784d627… final record:** at claude-termlink-alt RECEIVED, STORED, FORWARD_INTENT, FORWARDED, VIA, no hand-over; at claude-termlink FORWARD_IN (generation 5 = now 5), RECEIVED, STORED, HELD, ADMITTED, CLAIMED, HANDED_OVER (attempt 1, nonce fdef3bef…); the frame with that nonce reached the main session at 11:42Z. One hand-over, at the main. Not shown in the field: a lease move, a crash, a lost reply (test runs only).
- **Asked:** A. close T-3669 now, forwarding stays on for this project's pair, T-3927..T-3930 carry what is left / B. keep it open for a week of real mail / C. forwarding off until T-3930 is built.
- **Operator's words:** "a" (2026-12-10).

## Updates

### 2026-11-03T20:28:11Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-3669-t-3654-ac4-remainder-forward-non-main-ma.md
- **Context:** Initial task creation

### 2026-12-07T20:19:08Z — status-update [task-update-agent]
- **Change:** status: captured → started-work
- **Change:** horizon: next → now (auto-sync)

### 2026-12-10T12:35:10Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed

## Reviewer Verdict (v1.5)

- **Scan ID:** R-9bbf47ff
- **Timestamp:** 2026-12-10T12:36:50Z
- **Catalogue:** v1.3-seed
- **Overall:** PASS
- **Scope:** static anti-pattern scan; PASS means no anti-pattern was found, not that the criteria hold
- **Needs Human:** no
- **Findings:** none
