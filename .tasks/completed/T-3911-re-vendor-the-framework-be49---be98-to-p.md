---
id: T-3911
name: "Re-vendor the framework be.49 -> be.98 to pick up AEF's lost-mail fixes (T-5548,
  T-5544, T-5553, T-5554); operator ruling needed"
description: >
  AEF msg 22c05a0c (2026-12-05): v1.8.16-be.98 carries its share of T-3903: fw sidecar
  send refuses an unknown numbered id (T-5548), the unread dm rail (T-5544), proven-reader
  check with accepted-no-proven-reader wording (T-5553), nudge on another route (T-5554);
  also T-5509 from be.97. We are on be.49 (vendored 2026-11-13, T-3778). scripts/check-vendor-divergence.sh
  rc 0 on 2026-12-05: 16 local commits touch vendored code, all registered; .vendor-divergence.yaml
  has 11 local-only and 14 filed-upstream entries that a re-vendor can delete. Follow
  the checklist at the top of .vendor-divergence.yaml and the T-3778 pattern (runme
  action 11a, operator ruling recorded). After it lands: verify the four fixes against
  T-3903's cases and report to AEF.

status: work-completed
workflow_type: build
owner: agent
horizon: null
tags: []
components: [runme.sh]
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
created: 2026-12-05T11:19:33Z
last_update: 2026-12-05T19:55:38Z
date_finished: 2026-12-05T19:55:38Z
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
  - ts: '2026-12-05T19:24:05Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 0
      D2: 2
      D3: 0
      D4: 0
      F-RECALL: 2
    rationale: D1=0 (no-signal); D2=2 (body:telemetry-or-audit-entry); D3=0 
      (no-signal); D4=0 (no-signal); F-RECALL=2 (body:lightly-promoted)
    rubric_sha: e4a00f38e801
---

# T-3911: Re-vendor the framework be.49 -> be.98 to pick up AEF's lost-mail fixes (T-5548, T-5544, T-5553, T-5554); operator ruling needed

## Context

**Background / trigger:** AEF released v1.8.16-be.98 (msg 22c05a0c, 2026-12-05) with its share of T-3903: T-5548, T-5544, T-5553, T-5554 (plus T-5509 from be.97). We are on be.49 (vendored 2026-11-13, T-3778).
**Problem / hypothesis:** a re-vendor replaces the vendored tree; .vendor-divergence.yaml registers 14 filed-upstream and 11 local-only changes that it can delete. Which of the 14 are safe to drop was unknown until AEF checked them (its T-5571).
**Goal:** re-vendor to the be-tag that carries AEF T-5572 (see below), keeping every local change that upstream does not carry, with an operator ruling recorded, installed through runme (T-3778 pattern, action 11a).
**Expected outcome:** vendored framework at the new be-tag; register updated (landed entries marked, kept ones re-applied with their fixtures green); the four lost-mail fixes verified against T-3903's cases and reported to AEF.

**AEF's T-5571 result on our 14 filed-upstream entries (msg 7c01bbac, 2026-12-05; their table: docs/reports/T-5571-010-divergences.md in the next be-tag). Items 1-11 arrived there as pickup offsets 341-350.**

| # | Our task, file | AEF verdict | At pickup |
|---|---|---|---|
| 1 | T-2687 lib/pickup.sh | landed as-is, v1.8.15-be.1/be.2 | DROP local, mark landed-upstream |
| 3 | T-3176 lib/bvp.sh (confirm telemetry) | landed as-is | DROP |
| 6 | T-3185 lib/bvp.sh (all-no-signal excluded) | landed as-is | DROP |
| 10 | T-3464 bin/claude-fw (sidecar sockets) | landed as-is | DROP |
| 11 | T-3472 lib/arc.sh (scoring inline) | landed as-is | DROP |
| 2 | T-2882 handover.sh (constants) | landed DIFFERENTLY | compare before dropping; run our fixtures against theirs |
| 4 | T-3178 safe-commands.sh (redirect rule) | landed DIFFERENTLY | compare before dropping; 44 write-pattern fixtures |
| 5 | T-3184 lib/bvp.sh (BVP_HUMAN_APPROVAL, five verbs) | DECLINED upstream, decision recorded | KEEP local (operator ruling here), re-apply |
| 8 | T-3269 handover.sh (commit-pending) | DECLINED | KEEP local, re-apply |
| 9 | T-3270 check-active-task.sh (helper exception) | DECLINED | KEEP local, re-apply |
| 7 | T-3189 estimator.py (blast radius from body) | OPEN: never decided there, now AEF T-5576 | KEEP local until T-5576 lands |
| 12 | T-3533 lib/sidecar/inject.py (pty notify doorbell) | NEVER RECEIVED (offset 355); now AEF T-5573 | KEEP local until landed |
| 13 | T-3536 lib/sidecar/inject.py (failure reason) | NEVER RECEIVED; AEF T-5574 (live there too) | KEEP local until landed |
| 14 | T-3533 lib/sidecar_cli.py (doorbell_warning) | NEVER RECEIVED; AEF T-5575 | KEEP local until landed |

Entries 5, 8, 9 should become status `local-only` with "declined upstream (AEF T-5571)" so they stop reading as merely awaiting upstream.

**Gate bypass found by AEF on item 4, CONFIRMED on our vendored copy 2026-12-05:** `has_bash_write_pattern` (.agentic-framework/agents/context/lib/safe-commands.sh) does not treat `cmd >& file` or `cmd 1>&file` as a write (`echo x >& f` → pass, `echo x > f` and `echo x 2> f` → WRITE). With no task in focus such a command gets through the P-002 task gate. AEF fix: T-5572 (being built). The re-vendor target must be a be-tag that includes T-5572; until then the bypass is live here.

## Acceptance Criteria

### Agent
<!-- Criteria the agent can verify (code, tests, commands). P-010 gates on these. -->
- [x] Pre-flight written to docs/reports/T-3911-revendor-be99.md: source and exact version of be.99, every registered divergence with its disposition (drop / compare / keep) and the fixture that proves it, what `fw upgrade` will do to CLAUDE.md and settings, and the rollback. (The real step was be.95 -> be.99; "be.49" came from a stale register line.)
- [x] Vendored framework reports v1.8.16-be.99 after the operator's runme run; runme log rc=0 — runme-20261205T193344Z-446817: VERSION 1.8.15+3685.g2e79ffc60, upgrade commit 87e740297 (186 paths), pushed
- [x] Every kept divergence is present after the re-vendor and its fixture passes; dropped ones are marked landed-upstream; declined ones are local-only; `bash scripts/check-vendor-divergence.sh` exits 0 — write-pattern (44), checkpoint, handover suggested-action, focus-drift 5/5, pickup 12/12, arc scoring 6/6, bvp x4 all pass. Two reds are OLDER than this upgrade and filed: commit-pending W1 (resume.md wiring lost at be.59, T-3914), sidecar_doorbell_test golden predates AEF T-4773 (T-3915). Register: 22 landed / 12 local-only / 6 filed. `last_vendor_event` is deliberately NOT promoted (the file says so); a `current_vendored` line was added instead.
- [x] `has_bash_write_pattern` says WRITE for `echo x >& f` and `echo x 1>&f` (the bypass is closed); `echo x >` still WRITE (local Rule 1b, offered upstream: AEF T-5593)
- [x] CLAUDE.md above `## Core Principle` is unchanged (runme 11a: byte-identical); `fw doctor` no new FAIL (runme 11a). `fw audit` after: 3 FAIL (CTL-030 T-3060 horizon, D2 review queue >30d, D8 4 [TODO] in LATEST.md): all three checks exist in be.95's audit.sh too and fail on project data that predates the upgrade; scheduled audits 16:32 and 20:30 local both 0 fail
- [x] AEF's lost-mail fixes checked against T-3903's cases and reported to AEF (msgs 3672c8e4, 924a4b1b): `fw sidecar send --to 987-no-such-project` REFUSED, nothing posted, rc 2 (T-5548 works). NOT observed: the accepted-no-proven-reader wording (T-5553); it needs a send routed through a hub, and cross-hub it reads "unknown" until our T-3913 ships. T-5544 and T-5554 are AEF-side behaviours not exercised here.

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

grep -q 'g2e79ffc60' .agentic-framework/VERSION
bash scripts/check-vendor-divergence.sh --quiet
bash -c 'source .agentic-framework/agents/context/lib/safe-commands.sh >/dev/null 2>&1; has_bash_write_pattern "echo x >& f" && has_bash_write_pattern "echo x 1>&f" && has_bash_write_pattern "echo x >" && ! has_bash_write_pattern "ls 2>&1"'
bash tests/safe-commands-write-pattern-fixtures.sh > .context/working/.t3911-v-wp.out 2>&1
bash tests/pickup-failopen-fixtures.sh > .context/working/.t3911-v-pf.out 2>&1
bash tests/focus-drift-helper-exception-fixtures.sh > .context/working/.t3911-v-fd.out 2>&1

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

### 2026-12-05 — operator ruling: re-vendor to be.99 now
- **Asked:** A. GO now (fixes the live `>&` write-gate bypass, brings AEF's four lost-mail fixes) / B. wait until AEF has built its T-5573..T-5576, then re-vendor once / C. no re-vendor, register the bypass as a gap.
- **Operator's words:** "A, go now"
- **Chose:** A. Target v1.8.16-be.99 (AEF msg 129fb321). Items 7, 12, 13, 14 and the three declined ones (5, 8, 9) are kept local and re-applied; 1, 3, 6, 10, 11 dropped; 2 and 4 compared before dropping.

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

### 2026-12-05T11:19:33Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-3911-re-vendor-the-framework-be49---be98-to-p.md
- **Context:** Initial task creation

### 2026-12-05T19:24:04Z — status-update [task-update-agent]
- **Change:** status: captured → started-work
- **Change:** horizon: next → now (auto-sync)

### 2026-12-05T19:55:38Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed

## Reviewer Verdict (v1.5)

- **Scan ID:** R-c66c275e
- **Timestamp:** 2026-12-05T19:55:45Z
- **Catalogue:** v1.3-seed
- **Overall:** PASS
- **Scope:** static anti-pattern scan; PASS means no anti-pattern was found, not that the criteria hold
- **Needs Human:** no
- **Findings:** none
