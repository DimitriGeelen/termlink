---
id: T-3687
name: "arc-011 B-27: activity meter (S1 PTY input counters, S2 turn events and transcript
  growth, S3 sent/handed-over), conversation signal, status activity"
description: >
  Build item B-27 of the approved architecture (04 v0.3.1 section 22, 6.14; pseudo-code
  06 AL-1..AL-4). Operator 2026-11-11 ruled A: build now in parallel with steps 7/8.
  B-16 doorbell depends on it.

status: work-completed
workflow_type: build
owner: agent
horizon: null
tags: [arc:arc-011]
components: [crates/termlink-protocol/src/control.rs, crates/termlink-session/src/auth.rs, crates/termlink-session/src/data_server.rs, crates/termlink-session/src/handler.rs, crates/termlink-session/src/input_meter.rs, crates/termlink-session/src/lib.rs, crates/termlink-session/src/pty.rs, crates/termlink-session/src/server.rs, crates/termlink-sidecar/src/api.rs, crates/termlink-sidecar/src/daemon.rs, crates/termlink-sidecar/src/deliver.rs, crates/termlink-sidecar/src/lib.rs, crates/termlink-sidecar/src/meter.rs, crates/termlink-sidecar/tests/api_tests.rs, crates/termlink-sidecar/tests/deliver_tests.rs, crates/termlink-sidecar/tests/meter_session_rpc.rs, crates/termlink-sidecar/tests/meter_tests.rs]
related_tasks: [T-3357, T-3692, T-3693]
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
created: 2026-11-11T21:46:09Z
last_update: 2026-12-22T13:45:56Z
date_finished: 2026-12-22T13:45:56Z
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
  - ts: '2026-11-11T21:46:39Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 0
      D2: 0
      D3: 0
      D4: 0
      F-TRUST: 0
      F-SURFACE: 0
      F-CONV-RECALL: 0
    rationale: 'D1=0 (no-signal); D2=0 (no-signal); D3=0 (no-signal); D4=0 (no-signal);
      F-TRUST=0 (L0: no signal); F-SURFACE=0 (L0: no signal); F-CONV-RECALL=0 (L0:
      no signal)'
    rubric_sha: e4a00f38e801
    driver_set: product
cost_estimate_proposed:
  - ts: '2026-12-12T18:52:48Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 9
      tier: 2
      effort: 8
    rationale: blast_radius=9 (2-fabric-paths, 178-dependents-cross-cutting); 
      tier=2 (workflow:build); effort=8 (lines=373,acs=7)
    rubric_sha: e4a00f38e801
---

# T-3687: arc-011 B-27: activity meter (S1 PTY input counters, S2 turn events and transcript growth, S3 sent/handed-over), conversation signal, status activity

## Context

**Background / trigger:** Operator 2026-11-11 ruled A on building PH-2 now (T-3426 Decisions): B-27 first. The
approved architecture (docs/design/interactive-agent-communication-04-architecture.md v0.3.1, section 6.14 and build
table 22) and the step-6 pseudo-code (docs/design/interactive-agent-communication-06-pseudo-code.md AL-1..AL-4) specify it;
the evidence spec (05) has its tests.

**Problem / hypothesis:** The O-2 D+ doorbell (B-16) and its 300 s watchdog need a measured signal of "last activity"
and "conversation under way" per session (CR-O2a, CR-O2c). Today only the T-3387 activity veto and busy bit exist.

**Goal:** Build the activity meter (S1 per-source PTY input counters in the session, S2 turn events and transcript
growth, S3 sent and handed-over), the conversation signal, and the `activity` field in status, as specified.

**Expected outcome:** the sidecar can answer, per session, "when did anything last happen, from which source" and
"is a conversation under way", with fixtures and negative controls; nothing types or rings yet (that is B-16).

## Acceptance Criteria

### Agent
- [x] AL-1..AL-4 implemented as specified in 06 (adapter report intake, PTY input counters per source, the S1/S2/S3 meter, the conversation signal), with the deviations from the pseudo-code listed in this task
  Evidence: AL-2 `crates/termlink-session/src/input_meter.rs`, `pty.rs` (`write_from`), `handler.rs` (`session.input_activity`; inject/notify tagged), `auth.rs` (notify scope); AL-1/AL-3/AL-4 `crates/termlink-sidecar/src/meter.rs`, wired in `api.rs`, `deliver.rs`, `daemon.rs`. Deviations D-1..D-8 in Decisions.
- [x] Status exposes `activity` per session (last activity per source, conversation signal) as in 04 6.14
  Evidence: `status` → `activity.sessions.<id>` = {s1_at, s2_at, s3_at, last, source, conversation, watchdog, ready, last_prompt, stamped_at, ...} plus `activity.counters` (OBS-1); test `api_tests::b27_send_socket_takes_adapter_reports_and_status_shows_activity`.
- [x] Hermetic tests for each signal with a negative control (removing the code turns the test red), per the evidence spec's B-27 specs (05)
  Evidence: E-15 `handler::tests::input_activity_counts_pty_input_per_source`, `server::tests::input_activity_needs_notify_scope`, `tests/meter_session_rpc.rs` (real PTY + socket, notify vs observe token), `meter_tests::e15_*`, `fcw12_*`; E-16 `e16_*` (incl. 10^5 fuzz), `fcw3/4/5/7/8`; E-17 `e17_*`, `deliver_tests::b27_handed_over_moves_s3_and_arrival_does_not`; E-18 `e18_*` (READY forced to every value); E-19 `e19_stale_status_reads_unknown`. Mutants: 2 session-side and 12 sidecar-side (`.context/working/t3687/mutants.py`), all killed.
- [x] No behaviour change for sessions and projects that do not report the new fields (NID): defaults keep today's behaviour
  Evidence: `api_tests::b27_without_a_meter_nothing_changes` (a line without op still gets "missing op", no `activity` field); existing ops' replies are unchanged (the meter only observes); `pty.write` keeps its signature (unclassified = client); all pre-existing sidecar and session tests pass.
- [x] `cargo test` for the touched crates passes; full workspace suite has no new failure
  Evidence: `cargo test -p termlink-sidecar -p termlink-session -p termlink-protocol` rc 0; `cargo test --workspace` rc 0 (58 result lines, 4324 passed, 0 failed), 2026-11-11.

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

TMPDIR=/var/tmp cargo test -p termlink-sidecar --test meter_tests --test meter_session_rpc > .context/working/t3687/v1.out 2>&1 && grep -q "test result: ok" .context/working/t3687/v1.out
TMPDIR=/var/tmp cargo test -p termlink-session --lib input_activity > .context/working/t3687/v2.out 2>&1 && grep -q "test result: ok. 3 passed" .context/working/t3687/v2.out
TMPDIR=/var/tmp cargo test -p termlink-sidecar --test api_tests --test deliver_tests b27 > .context/working/t3687/v3.out 2>&1 && grep -q "test result: ok" .context/working/t3687/v3.out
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

### 2026-11-11 — B-27 built
- **What changed:** the sidecar cannot tell which session a send came from, and nothing binds a harness session to a TermLink session. S3 and S1 both need these in the field.
- **Plan impact:** B-16 must bind sessions (for S1 and for notify), and B-29's send path must name its session (D-3, D-6). Until then status shows S1 unknown and `watchdog: unavailable`, which is the designed fail direction.
- **Triggered:** nothing new filed; listed in the hand-back for B-16.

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

### 2026-11-12 — Items F-26 and F-27 done (P-1 T-3692, P-2 T-3693)
- **F-26 (CR-B27.4, D-4 revised):** built in T-3692, commit `0ad22deb4` (closed `c1fa536ff`). READY and `last_prompt` (with the turn stop) are persisted in the store file `state.meter.ready` and read back on the same boot; a restored READY record keeps its old epoch, so the gate still reads it absent (FCW-6). QR-2 is closed. The CR-6.23 restart rule stays, narrowed to sessions that never reported a prompt (the built hooks send none until B-29), so the field keeps failing toward a person.
- **F-27 (CR-B27.5):** built in T-3693, commit `aa8680f36` (closed `9c49e0a14`). READY, `last_prompt` and the turn stop are ordered on `(boot_id, mono_ns)`, falling back to the receive stamp and never `at_ms`; the built hooks send `boot_id` and `mono_ns` (as a decimal string) and retry without them for a sidecar started before P-2. Test `f27_ready_ordering_is_at_ms_and_a_backward_step_freezes_it` is replaced by `p2_backward_wall_step_does_not_freeze_ready`.
- This task stays open for its own criteria.

### 2026-11-12 — plan G-0
- **Chose:** reuse as proposed in plan 08 v0.3 section 7.2 (approved by the operator 2026-11-12, ruling A with PD-3, recorded in T-3357): this task stays open for its own criteria; F-26 persist `last_prompt` (plan unit P-1, T-3692, revises D-4) and F-27 READY order on `(boot_id, mono_ns)` (plan unit P-2, T-3693) were built as their own plan units, each citing this task. This task is not itself a plan unit. (2026-12-22, T-3960: T-3692 and T-3693 are both built and closed; nothing of this task's work is outstanding.)
- **Why:** the follow-ups are separate deliverables that B-16 (P-7) depends on.
- **Rejected:** folding the follow-ups into this task (it would stay open across ruling A's sequence).

### 2026-11-11 — Deviations from 06 AL-1..AL-4 (the brief asks each to be listed with its reason)
- **D-1 (AL-1 transport):** a report is one line with no `op` on the existing owner-only **send** socket (its peer-uid check is FCW-1); lines with `op` are unchanged. The reply is `{ok:true}`, `{ok:true,dropped}` or `{ok:false,ignored}` rather than always `{ok:true}`, so an adapter author can see a refusal. Why: an owner-only socket already exists, and a second one adds nothing.
- **D-2 (S2 from the built hooks):** the W1 hook calls (`ready` for session-start, stop and session-end; `pull` for post-tool-use) also move S2 (a), and `stop` counts as a turn stop. Why: until B-29 (the AEF adapter) ships, no `adapter/2` reports arrive in the field, so without this S2 would read unknown everywhere (no watchdog). They are valid reports of the reference adapter (17.9).
- **D-3 (S3 attribution):** `send` and `reply` take an optional `session`. Only a successful send that names a session the meter knows moves S3; any other is counted as `s3_unattributed`. Why: the send API had no session field, and guessing would attribute sends to the wrong session. The agent's send tool must pass it (B-29 / B-16).
- **D-4 (READY record):** kept in memory per sidecar epoch, not persisted. Why: the built R-44.e notice logic reads the legacy `ready-<session>` state, which is untouched. After a restart the record reads absent, which is exactly what FCW-6 requires.
- **D-5 (owed deadline):** the ledger applies the normal 1 h "not answered" deadline to every message; the urgent 5 min deadline is not applied. The store has no ACKNOWLEDGED_NO_ACTION or DEAD stage yet (the names are honoured once they appear), and no marker for automatic content exists yet (R-56.a), so nothing is excluded on that basis. Why: urgency needs the payload parse. The only effect is that `agent` can hold other conversations' rings a little longer; the watchdog is never affected.
- **D-6 (S1 binding):** S1 is read through `SessionRpc` (notify token, 2 s timeout). Nothing binds a harness session to a TermLink session yet, so in the field S1 reads `unknown` (no watchdog) until B-16 binds them; B-16 needs the same binding for `command.notify`.
- **D-7 (left to later items):** `evidence` and `complete` reports are recorded (and move S2) but not acted on (AL-9, B-16/B-20). `ring_log.on_submit` (AL-7) and `vendor_log` (AL-39) are not called. `note_typed()` exists so that B-16 can feed FCW-5.
- **D-8 (FCW-17):** "the last S2 event after the prompt" uses the last turn event (a report), not transcript growth.

### 2026-11-12 — Step 7 change requests CR-B27.1..CR-B27.6 (07-review 6.7; operator approved step 7, 2026-11-12)
- **CR-B27.1 / F-3:** S2 (a) moves only on turn events (`session_start`, `prompt_submit`, `tool_start`, `tool_end`, `turn_stop`, `session_end`) and on a `ready` that changes the state; a repeated `ready`, `evidence` and `complete` do not. The built hooks move S2 only for the four turn hooks (D-2 narrowed; D-7's "and move S2" no longer holds). `s2_event_at` now tracks turn events only (D-8 as written). Test `e16_f3_s2_moves_on_turn_events_and_ready_changes_only`.
- **CR-B27.2 / F-4:** `check_origin` step 3 runs for every `human` prompt of a PTY session, basis `inferred` included; with no counters, `inferred` stays as reported and `pty-input` still drops to `inferred`; `client_auto` stays ignored. Test `f4_counter_check_for_every_human_origin`.
- **CR-B27.3 / F-22:** the tick's S1 reads run one thread per session under one budget (`TICK_BUDGET_MS` = 2.5 s); a read past it reads unknown this tick, and a session whose read is still in flight is not read again (threads bounded by the session table). Test `f22_s1_reads_share_a_tick_deadline`.
- **CR-B27.4 / F-26:** chose CR-6.23's restart rule over persisting `last_prompt`: no prompt this epoch and S2 within 120 s reads `operator`. Why: no state file, no rx_mono carried across processes, and it fails toward a person as the design asks. Effect until B-29: the built hooks send no prompts, so a session with S2 in the last 120 s reads `operator` (the normal ring holds; the watchdog is unaffected). Test `f26_no_prompt_this_epoch_with_recent_s2_is_operator`.
- **CR-B27.5 / F-27 (OPEN):** READY ordering stays on `at_ms`. 04 v0.4 17.2.a (T-3689) now states `(boot_id, mono_ns)` with the receive stamp as the fallback, but 06 AL-1 (CR-6.24) is not revised and no adapter sends those fields; the build follows when both land. Test `f27_ready_ordering_is_at_ms_and_a_backward_step_freezes_it` documents the current rule, including the freeze.
- **CR-B27.6 / F-28:** the tick records a failed `lstat`; S2 is then known only on a report within `S2_FRESH_MS` (300 s, V-18), else `unknown` (`watchdog: unavailable: S2 unknown (transcript unreadable and no fresh report)`). Test `f28_unreadable_transcript_is_s2_unknown_without_a_fresh_report`.
- Each test has a negative control: 13 mutants in `.context/working/t3687/mutants-cr.py`, all killed.
- **Behind 06 v0.3 (T-3689, folded the same day, after this round started); OPEN follow-ups, not built here:** (1) 06 v0.3 AL-1 line 294 / 8.3 chose to *persist* `last_prompt` with `sess.ready` (QR-2 closed), where this round built CR-6.23's restart-rule alternative. Aligning means persisting `last_prompt` and READY, which also revises D-4. (2) 06 v0.3 AL-1 (CR-6.24) orders by `(boot_id, mono_ns)`, falling back to the receive stamp and never `at_ms`. The fallback applies even before adapters send the fields, so the built `at_ms` ordering (F-27 test) is now behind 06.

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

### 2026-11-11T21:46:09Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-3687-arc-011-b-27-activity-meter-s1-pty-input.md
- **Context:** Initial task creation

### 2026-11-11T21:46:38Z — status-update [task-update-agent]
- **Change:** status: captured → started-work

### 2026-12-22T13:45:56Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed

## Reviewer Verdict (v1.5)

- **Scan ID:** R-3d8c9877
- **Timestamp:** 2026-12-22T13:46:10Z
- **Catalogue:** v1.3-seed
- **Overall:** PASS
- **Scope:** static anti-pattern scan; PASS means no anti-pattern was found, not that the criteria hold
- **Needs Human:** no
- **Findings:** none
