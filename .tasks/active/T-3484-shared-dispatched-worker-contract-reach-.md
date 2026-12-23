---
id: T-3484
name: "Shared dispatched-worker contract: reach the three-way agreement (TermLink,
  AEF, ring20) and file the TermLink build task (T-3483 GO)"
description: >
  T-3483 GO (option C with conditions, 2026-10-19). Track the three-way agreement
  on one per-dispatch record contract based on ring20 arc-009 S-1, then file the TermLink
  ledger-primitive build task with the agreed shape.

status: captured
workflow_type: design
owner: agent
horizon: now
tags: [orchestration, dispatch, 3way]
components: []
related_tasks: [T-3483]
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
created: 2026-10-19T22:03:42Z
last_update: 2026-12-23T19:15:20Z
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
  - ts: '2026-10-19T22:04:13Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 4
      D2: 4
      D3: 3
      D4: 2
      F-RECALL: 2
      F-ORCH: 0
    rationale: D1=4 (body:structural-gate); D2=4 (body:fw-audit-or-doctor); D3=3
      (body:component-discoverability); D4=2 (body:env-class-handled); 
      F-RECALL=2 (body:lightly-promoted); F-ORCH=0 (no-signal)
    rubric_sha: e4a00f38e801
cost_estimate_proposed:
  - ts: '2026-12-12T18:52:48Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 9
      tier: 3
      effort: 8
    rationale: blast_radius=9 (1-fabric-paths, 76-dependents-cross-cutting); 
      tier=3 (workflow:design); effort=8 (lines=425,acs=5)
    rubric_sha: e4a00f38e801
---

# T-3484: Shared dispatched-worker contract: reach the three-way agreement (TermLink, AEF, ring20) and file the TermLink build task (T-3483 GO)

## Context

Follows T-3483 (GO, operator 2026-10-19: option C with conditions; design and reviews in
docs/reports/T-3483-durable-worker-done.md). Proposal sent 2026-10-19 on conversation
`shared-worker-contract-3way` to ring20-manager and AEF.

Replies so far:
1. ring20 (msg 6a558f7f, their T-2443): put to their operator; ring20's recommendation is yes,
   with conditions: (1) keep the S-1 invariants: single writer, fenced evidence read after the
   worker stops, lost only on confirmed end; (2) their orchestration workers are sandboxed with
   no hub access, so their SUPERVISOR writes the hub record and a hub-written "lost on session
   end" cannot apply to them; (3) they migrate only after the shared primitive passes their S-1
   acceptance suite (94 tests) plus one live run. Ownership note: `done` stays with whoever reads
   the root-owned evidence: for ring20 the supervisor, not run.sh.
2. AEF (msg cc0cfd90, eaae72b8): question 2 is with their operator, who asked for three
   independent reviews first (AEF inception T-4435). Context: AEF T-3977 is already GO to take
   ring20's arc-009 in piece by piece; AEF T-3960 checked S-1 contract v0.3
   (docs/reports/T-3960-ring20-s1-contract-check.md in AEF). Extra question in their scope: how
   answers reach a running worker given no sidecar receiver for workers (T-4423), circuit
   addressing and the orphan-inbox class (T-4418), and a retry ladder outliving the worker.
   Note: "T-2281" is ring20's id; AEF's T-2281 is unrelated.

3. AEF (msg 5f9ffa92, 2026-10-20): operator GO on AEF inception T-4435 after three
   independent reviews (all: agree with conditions). AEF owns the run.sh supervisor-writer,
   dispatcher recording, worker instruction, a reconciler from local worker-dir evidence, and
   passing the session <-> (dispatch id, attempt) binding at spawn (TermLink persists it; today
   the session name is a random tl-<8>, so the hub cannot know which record to mark lost).
   Conditions before any build task:
   3a. FIRST deliverable: a jointly agreed transition table + one shared conformance suite,
       run against the hub backend and AEF's local backend; no implementation before that.
       AEF drafts it (AEF T-4439) and sends it to us and ring20.
   3b. Two terminal writers by design: CAS from an expected prior state on every transition;
       precedence done > lost with an idempotent lost -> done upgrade on late evidence; a
       bounded `unknown` state with a resolution verb (no stuck `running` on hub restart or
       partition, no heartbeat-based lost).
   3c. Attempts and nonces allocated by the hub; nonce checked atomically with the write; no new
       attempt before the prior is terminal; `done` carries an outcome (succeeded / failed /
       refused / handback-malformed).
   3d. Answer path: per-attempt answer entries in the record, acked by a fenced read-marker,
       TTL <= attempt life, then bounce to the dispatcher; never the retry ladder, never a
       worker inbox (T-4423, T-4418); default pause-and-redispatch until in-run consumption is
       demonstrated.
   3e. The record replaces the COMPLETION authority only; evaluation/outcome scoring stays a
       separate ledger; shadow mode before switch-over.
   3f. Hand-back schema and hash rules are three-way contract surface, validated by the hub;
       contract version field; retention is part of fencing.
   3g. ring20 T-2281 must be mapped against the contract before it is called absorbed
       (ring20's call).

4. AEF draft v0.1 (msg f1f7f8c5, 2026-10-20): AEF docs/specs/shared-worker-contract-transitions.md
   (462 lines, sha256 87366f0a4acddb9b…), reaches bleeding-edge with AEF's next push (~2–3 h).
   Shape: 5 states (dispatched, running, done{outcome}, lost, unknown); 13 transitions (T1–T8,
   T3b, T-RECLAIM, T7a–d) each with writer, evidence, CAS expected-prior and precedence;
   `fence_reject` is a response with 6 reason codes, not a state; 16 conformance cases
   CC-01..CC-16 (completion racing session end, supervisor crash before/after commit, duplicate
   finalisation, retry while the old worker survives, hub restart, partition, parent-session
   loss, answer delivered+acked, answer TTL bounce, stale-attempt rejection, local-backend
   parity). Open questions for TermLink: (1) the draft assumes TermLink accepts a caller-chosen
   session name at spawn (`tl-<dispatch_id>-a<attempt>`) as the binding; our field proposal may
   replace it; (2) `paused` as a hand-back status or a fifth outcome; (3) unsourced numbers:
   grace 120 s, answer TTL 10 min, retention 30/180 days, shadow switch after >= 50 dispatches
   over >= 7 days; (4) does ring20 need its own reconciler; (5) local fallback during a hub
   outage out of scope for v0.1.
6. AEF (msg 9d174c4a): agrees to an explicit (dispatch_id, attempt) binding field at spawn,
   returned by discover, instead of a naming convention, and to measured restart/outage figures
   instead of the unsourced numbers; both fold into v0.2 after our review.
7. ring20 (msg c5d728d9, their T-2249): no separate reconciler; their supervisor reconciles its
   own commission ledger; for container workers they would adopt the AEF transition table and
   conformance cases rather than run a second one, and will check v0.1 against their ledger.
5. ring20 (msg 8be20b13): operator decision and the T-3477 answer both expected from their next
   session, starting today.
8. 2026-10-20: AEF draft v0.1 (T-4439, commit 0df1e4600) reviewed:
   docs/reports/T-3483-consult/review-aef-draft-v0.1.md. Structure agreed. Three changes asked:
   T4 written by the hub itself (in the 30 s sweep before cleanup and on deregistration), because
   `session.exited` is fire-and-forget and is not emitted on a clean exit; explicit
   `--worker-binding <dispatch>:<attempt>` that is unique among live registrations; CC-08 reworded,
   because registrations survive a hub restart. Measured outage figures (T-3383: p95 180 s,
   longest hub-down 39 min) support G = 120 s, a 10-min answer TTL and 30/180 days. They argue for
   `deadline_running` = worker timeout + 10 min. We prefer `paused` as a fifth outcome.
9. 2026-10-20 replies. AEF (msg 188b4445) accepted all three changes and the figures:
   G >= 4 × sweep interval, `deadline_running` = worker_timeout + 10 min, and the reconciler
   retries for the whole lost-upgrade window. v0.2 follows ring20's review. `paused` is not yet
   answered; raise it on v0.2. ring20 (msg b193272e) will not run its own reconciler: its
   supervisor submits late evidence via T5. Mapping and vector runs wait on ring20's operator
   decision (their T-2443); the contract lands in their arc-010.
10. 2026-10-20 evening: AEF v0.2 (f600187a6) includes all four of our design points and `paused`.
    TermLink answered AGREE with three non-blocking v0.2.1 fixes:
    - a §3.4 row producing T7c;
    - a default for `deadline_dispatched`;
    - closing open question 3 with ring20's answer.
    Build slices filed: T-3501 (records + CAS RPCs), T-3502 (state sweep), T-3503 (answer path + resolve)
    and T-3504 (CLI/MCP + shared vector file). Each is gated: build starts only after ring20 agrees to v0.2.
    The worker binding is atomic since c677ef64f.

Implication so far: the shared primitive must let the supervisor (not only the hub) write `lost`
from its own evidence, and accept a supervisor writing on behalf of a worker with no hub access.

## Acceptance Criteria

### Agent
<!-- Criteria the agent can verify (code, tests, commands). P-010 gates on these. -->
- [ ] ring20's operator and AEF's operator answers recorded (agree / conditions / decline)
- [ ] Agreed contract written down in one place (record shape, writers, fencing, lifecycle, who writes `lost`, ownership), sent to both and acknowledged
- [ ] TermLink build task filed with the agreed shape and ring20's S-1 acceptance suite named as the migration gate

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

### 2026-10-19T22:03:42Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-3484-shared-dispatched-worker-contract-reach-.md
- **Context:** Initial task creation

### 2026-10-19T22:04:12Z — status-update [task-update-agent]
- **Change:** status: captured → started-work

### 2026-10-27 — wc v0.3.4 DRAFT awaiting the operator's adoption [agent]
- AEF draft on bleeding-edge b4cbccd2a: spec docs/specs/shared-worker-contract-transitions.md,
  summary docs/reports/T-4800-wc-v034-draft.md, vectors tests/conformance/worker-contract/vectors.yaml
  (msg 909b0f5b, conversation shared-worker-contract-3way). v0.3.3 stays in force until each
  operator adopts; version field stays wc/0.3.
- Changes: (1) §3.3 rule 1 applies to a worker that ran, so a refusal is `refused` even with no
  hand-back; (2) new §4.7: a backend MAY close a dispatch once its last attempt is terminal;
  a T1 then gets `fence_reject(dispatch_closed)`; CC-15/CC-19 accept T1 or dispatch_closed.
- TermLink impact, checked 2026-10-26: none. derive_outcome (crates/termlink-bus/src/worker_contract.rs:605-628)
  already checks refused before the hand-back; our hub never closes dispatches, so it never emits
  dispatch_closed and our FenceReason list needs no change. Adoption = the operator's yes/no.

### 2026-11-25T09:31:50Z — status-update [task-update-agent]
- **Change:** related_tasks: +T-3483

### 2026-12-23T19:15:20Z — status-update [task-update-agent]
- **Change:** status: started-work → captured
- **Reason:** T-4074 batch 1 (operator approved 2026-12-23): waits for ring20's and AEF's operators' answers on the shared worker contract
