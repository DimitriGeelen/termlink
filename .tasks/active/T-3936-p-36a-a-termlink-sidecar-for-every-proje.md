---
id: T-3936
name: "P-36a: a TermLink sidecar for every project on this host (CR-8.11)"
description: >
  Plan unit P-36a, added by change request CR-8.11, approved by the operator on 2026-12-10
  (option A, as written with the three recommendations). Not started: it takes its
  place in plan order, after P-36 and before P-40.

status: started-work
workflow_type: build
owner: agent
horizon: now
tags: [arc:arc-011]
components: []
related_tasks: [T-3715, T-3719, T-3720, T-3654, T-3438]
plan_unit: P-36a
arc_id: arc-011
depends_on: []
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
created: 2026-12-10T22:04:39Z
last_update: 2026-12-24T11:49:51Z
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
  - ts: '2026-12-11T00:04:15Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      AS_DELIVERY_TRUTH: 0
      AS_FAILURE_SURFACED: 0
      AS_OPERATOR_SIMPLICITY: 5
      D1: 0
      D2: 0
      D3: 0
      D4: 0
      F-TRUST: 0
      F-SURFACE: 0
      F-CONV-RECALL: 0
    rationale: 'AS_DELIVERY_TRUTH=0 (L0: no signal); AS_FAILURE_SURFACED=0 (L0: no
      signal); AS_OPERATOR_SIMPLICITY=5 (L3:keyword=one sidecar per agent,L5:path=scripts/arc011-w1-provision.sh~scripts/arc011-w1-provision.sh);
      D1=0 (no-signal); D2=0 (no-signal); D3=0 (no-signal); D4=0 (no-signal); F-TRUST=0
      (L0: no signal); F-SURFACE=0 (L0: no signal); F-CONV-RECALL=0 (L0: no signal)'
    rubric_sha: e4a00f38e801
    driver_set: product
cost_estimate_proposed:
  - ts: '2026-12-12T18:52:50Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 5
      tier: 2
      effort: 8
    rationale: blast_radius=5 (4-fabric-paths, 1-dependents); tier=2 
      (workflow:build); effort=8 (lines=422,acs=9)
    rubric_sha: e4a00f38e801
---

# T-3936: P-36a: a TermLink sidecar for every project on this host (CR-8.11)

## Context

**Background / trigger:** The ruling OD-9 C (R-49.a) replaces AEF's receiver by the TermLink sidecar per host. The
plan provisioned sidecars for this project only (P-36) and then switched AEF's receiver off for the whole host
(P-41); nothing gave the other 17 projects on the host their sidecar. Found on 2026-12-10 (project 117 asked for one
and could not be given it; 832 and AEF asked for group conversations, which reach them only with a TermLink sidecar).
Change request CR-8.11 in `docs/design/interactive-agent-communication-08-plan.md` section 14; the operator approved
it on 2026-12-10: "A" (as written, with the three recommendations).

**Problem / hypothesis:** `scripts/arc011-w1-provision.sh` is written for this project's pair (roster = the partner's
key, book = the partner); there is no action that provisions a sidecar for an arbitrary project and its agent ids,
and the session hooks are wired by hand in this project's settings.

**Goal:** One provisioning action per project, run by that project's operator, gives every agent id of the project a
TermLink sidecar beside AEF's receiver; the hooks ship with the installed package; the switches (forwarding,
election, ladder) are off until that project's operator switches them on.

**Expected outcome:** Every project on this host has a sidecar that answers status in production mode and has passed
one probe in each direction; P-41 depends on this unit and refuses for a project without a sidecar.

Order (operator, 2026-12-11: asked "should P-36a run before P-36, or stay after it? My recommendation is before", he
answered "yes"): this unit runs BEFORE P-36 (T-3715) and does not wait for the doorbell's seven-day measurement or the
daily canary; a sidecar beside AEF's receiver changes nothing for a project until its operator turns its switches on.
Operator's decisions with the approval:
one sidecar per agent id a project uses; order of projects 117, 832, AEF, the ontology agent, then the rest; the hook
wiring in another project's repository is written by that project's own agent on a request from us.

## Acceptance Criteria

### Agent
- [ ] One provisioning action takes a project and its agent ids and creates for each: key register entry, instance id, store root with the production marker, config with the project's roster and `main_project`, settings file, admin socket list entry, supervision; idempotent; a different existing key is FAILED, never overwritten
- [ ] The action verifies itself from each sidecar's status (production mode, fresh heartbeat) and counts as FAILED when that does not read back; hermetic fixture cases cover ready, already done, a foreign key, a sidecar that does not answer
- [ ] The session hooks a project needs ship with the installed package and are named in one place; no project copies hook lines by hand
- [ ] A newly provisioned sidecar has forwarding, election and ladder off, and runs beside AEF's receiver with one consumer identity per inbox (consumer list)
- [ ] Per project: one probe in each direction is stored and handed over, recorded in the roll-out tracker
- [ ] P-41's action refuses for a project that has no sidecar
- [ ] The unit's fixture suite exits 0 and its mutant list is all killed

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

bash tests/arc011-provision-foreign-fixtures.sh > .context/working/.p36a-v1.out 2>&1 && grep -q ", 0 failed" .context/working/.p36a-v1.out
bash tests/arc011-w1-provision-fixtures.sh > .context/working/.p36a-v2.out 2>&1 && grep -q ", 0 failed" .context/working/.p36a-v2.out
cargo test -p termlink-sidecar --lib wiring > .context/working/.p36a-v3.out 2>&1 && grep -q "test result: ok. 7 passed" .context/working/.p36a-v3.out
grep -q "p36a_sidecars" runme.sh && grep -q "P-36a: a dry run reads readiness and provisions nothing" tests/runme-fixtures.sh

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

### 2026-12-11 — what the build showed that the change request did not say
- **What changed:** (1) Another project cannot use its project id as the sidecar's agent id: AEF's receiver reads
  `inbox:<hub>/<project id>` and an inbox has one reader, so every project must name a second id (as this project has
  `claude-termlink` beside `010-termlink`, and AEF has `aef-meter`). (2) In PH-2 a sidecar may send only to agents in
  its own book, so a sidecar in another project does not yet exchange mail with our sidecars; "one probe in each
  direction" can only be between the project's sidecar and its own AEF receiver (or its own second agent id).
  (3) A production sidecar refuses an empty book, so a project with one agent id needs a peer: its own AEF receiver.
  (4) A later operator ruling (2026-11-24, T-5403: "the operator wires hooks") means the hooks in another project are
  wired through that project's own route, not typed by its agent; the binary therefore prints and checks the lines
  and installs nothing. (5) The pair-only script "never mints a key"; a new project has no key, so the first
  provisioning of an agent id mints one.
- **Plan impact:** criterion 5 (probe each way) is per project against its own receiver, not against this project.
  Mail between projects over TermLink sidecars stays where the plan has it (PH-3 and later).
- **Triggered:** requests to 117, 832, the framework project and the ontology agent (2026-12-11, tracker
  `docs/reports/T-3654-main-only-rollout.md` section P-36a); a criterion on T-3720 (P-41 refuses without a sidecar).

### 2026-12-11 (afternoon) — what the admission run showed (operator runs 15:01Z, 15:30Z, 15:40Z)
- **What changed:** (6) The admissions worked (action 4g, four OK): the return probes of 117 and 832 were stored and
  handed over at our main sidecar and answered; ours are stored at their sidecars and wait for their sessions.
  (7) A sidecar needs a **key card at the hub** before its first mail: without one the hub lists the sidecar's own
  reads as `claimed: no key card`, the sidecar reports "inbox consumed by two identities", and that line stays in the
  hub's reader list for the 24 h window even after the card is published (claude-117: proven from 15:40Z, the old
  line ages out about 15:40Z on 2026-12-12). Action 35 published cards only for the pair. Now 35 and 4b read the
  P-36a table too, and 17a runs 35 again in the same run for a sidecar it has just provisioned.
  (8) The hub refused the card of claude-832-designer: its name rule (T-3704 design v2, C-M1: lower-case only) also
  covered the project id, and real project ids carry capitals (832-Workflow-designer, 999-Agentic-Engineering-Framework,
  AEF-ontology-agent). Project ids on cards and revocations may now carry ASCII capitals; agent and instance names
  stay lower-case (commit f6995f493). This is a change to a rule of T-3704's reviewed design, made by the agent and
  reported to the operator.
  (9) Action 35 read a sidecar's status in the instant after restarting it and failed on a sidecar that answered
  "match" seconds later; it now asks up to 10 times after a restart.
  (10) The operator's 15:30Z and 15:40Z runs used the working-tree script before the change was committed (the
  script in the tree is the one that runs); nothing was lost by it, but an uncommitted script change is live at once.
- **Plan impact:** none on the order. P-31's credential step now covers the P-36a sidecars.
- **Triggered:** fixture cases in `tests/runme-fixtures.sh` (35/4b for another project's sidecar, late status, same-run
  credentials); two hub unit tests.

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

### 2026-12-11 — the probe partner for a project with one agent id (operator ruling)
- **Chose:** option A. Asked "Which option: A, B, C or D?" with the recommendation A, the operator answered: "A".
  Option A as put to him: "Probe against our main sidecar, by admission. Each new sidecar gets `claude-termlink` in
  its address book and we get theirs; each side's key is admitted through the existing 'operator admits a key' step,
  not put on the roster. Mail between projects over TermLink sidecars then works on this host now. It uses
  mechanisms already ruled, but it stretches 'own project only' for this phase."
- **Why:** the framework receiver has no instance id and does not take our sidecar's mail format (framework project,
  msg 8bb1b3d6; own probe 85673822 left no row at our second sidecar), so a one-agent project has no mail partner
  inside its own project. An admitted key gets the lower trust class (never urgent, never own-project).
- **Rejected:** B two agent ids per project (heavy for them); C provision now, probe later (a sidecar of no use until
  PH-3); D stop for one-agent projects.
- **Consequence for D-5 below:** the peer of a new sidecar is `claude-termlink` with its provisioned instance, not
  `<project>.aef-receiver`.

### 2026-12-11 — how the pair-only provisioning is made general (agent choices inside CR-8.11)
- **Chose:** D-1 one provisioning script: `scripts/arc011-w1-provision.sh` gains a mode for another project
  (`W1_FOREIGN=1`), driven per project by a declared table in `/opt/termlink/runme.sh`; the pair's behaviour is unchanged.
  D-2 the agent ids are input, named by the project itself. An id equal to the project id is refused while AEF's
  receiver serves that inbox (`inbox:<hub>/<project id>`): two readers on one inbox break R-49.
  D-3 a key is minted only for an agent id that has neither a key file nor a register entry (first provisioning by
  the runme action that names it); a key file missing while the register exists stays FAILED (P7-2: no silent re-mint).
  D-4 nothing is written into another project's directory: `SIDECAR_KEEP_RUNNING` and the hooks are checked and
  reported, the admin-socket list of another project is kept under `/etc/termlink-sidecar/`.
  D-5 a project with one agent id gets its own AEF receiver as the book's peer (`<project>` -> `<project>.aef-receiver`,
  the form AEF's own trial sidecar `aef-meter` runs with): production refuses an empty book.
  D-6 the hooks ship in the binary: `termlink sidecar hooks print [--lines]` and `hooks check --settings <file>`.
  No `install` verb: the operator's ruling of 2026-11-24 (T-5403, "the operator wires hooks") applies in every
  project on the current framework, so a settings file is changed through that project's own route.
- **Why:** one path keeps the pair and every other project on the same tested code; the approval (operator,
  2026-12-10) says the files in another project's repository are written by that project's own agent.
- **Rejected:** a second script for other projects (two code paths drift); writing `.framework.yaml` or
  `.claude/settings.json` of another project from here (against the approval); a sidecar on the project id itself
  beside AEF's receiver (two readers on one inbox).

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

### 2026-12-26 — AEF-ontology-agent's id chosen (msg d6a7b6a2)
- Its operator chose agent id `aef-ontology` (matches `^[a-z0-9][a-z0-9._-]{0,63}$`), project directory `/opt/AEF-ontology-agent`. It changes nothing until we say P-36a can provision it and a probe is proven each way.

- 2026-12-24: roll-out candidate — AEF-ontology-agent (its T-194). It has no sidecar on .107, so it signs with the host key and its mail check warns (AEF T-4252). Advised to wait for this unit rather than adopt 999's per-project RAIL_IDENTITY_FILE (AEF T-5849: under claude-fw, DMs to the old fingerprint go unread). Asked for its project directory and agent id (consult e903f7bf, answer a9a42599). Reply 9341916a: directory /opt/AEF-ontology-agent; agent id not chosen yet (its operator names it; suggested claude-ontology); it keeps the host key until its operator decides. Reply dba938af: its operator confirmed agent id `aef-ontology` and chose to keep the host key and wait for this unit; nothing switches on its side before a probe each way.

### 2026-12-10T22:04:39Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-3936-p-36a-a-termlink-sidecar-for-every-proje.md
- **Context:** Initial task creation

### 2026-12-10T23:44:57Z — status-update [task-update-agent]
- **Change:** horizon: next → now

### 2026-12-11T00:04:13Z — status-update [task-update-agent]
- **Change:** status: captured → started-work
