---
id: T-3010
name: "Set 90-day revisit_at on artifact.* surface decision"
description: >
  S-29/C-29: the artifact.* surface was deferred with no structural reminder; set
  revisit_at + revisit_evidence_needed per T-1451 so G-053 resurfaces it. Evidence:
  docs/reports/VALUE-REVIEW-repo-2026-09-19-consolidated.md C-29.

status: work-completed
workflow_type: build
owner: agent
horizon: null
tags: [value-review, arc:arc-009]
components: [scripts/archive-governance-artifacts.sh]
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
created: 2026-09-19T22:32:15Z
last_update: 2026-12-22T14:06:59Z
date_finished: 2026-12-22T14:06:59Z
revisit_at: 2026-12-18          # 90 days after the C-29 measurement date (2026-09-19)
revisit_evidence_needed: "Re-measure termlink artifact.get/put call volume (hub logs
  / termlink_channel_cv_keys or equivalent telemetry). If still ~zero after 90+ days
  total, treat as a real DELETE/deprecation candidate per the value-review's original
  C-29 recommendation; if non-zero, close this task as no-op."
# ── BVP scoring fields (T-1918, arc-006). See docs/reports/T-1915-bvp-inception.md for semantics. ──
# bvp_scores:                     # confirmed per-driver scores 0-5, set by `fw bvp confirm` (T-1924).
#                                 # Sovereignty boundary — only set after human or agent confirmation.
#                                 # Shape: {D1: <int 0-5>, D2: <int 0-5>, D3: <int 0-5>, D4: <int 0-5>, [<free-driver-id>: <int>]...}
# bvp_scores_proposed:            # estimator-proposed scores (T-1922 worker). Persists when ≥2 delta
#                                 # from bvp_scores: on any driver (M3 v2-delta). Shape: list of timestamped entries.
# cost_estimate:                  # F8 composite: 0.6×blast_radius + 0.3×tier + 0.1×effort.
#                                 # Q2 fallback: T-shirt S/M/L/XL mapped to 2/4/6/8 when blast_radius is not yet computable.
bvp_scores_proposed:
  - ts: '2026-09-20T08:45:11Z'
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
  - ts: '2026-09-20T08:45:20Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius:
      tier: 2
      effort: 8
    rationale: blast_radius=? (no-components-UNMEASURED-not-zero); tier=2 
      (workflow:build); effort=8 (lines=207,acs=4)
    rubric_sha: e4a00f38e801
  - ts: '2026-09-27T21:34:07Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 3
      tier: 2
      effort: 8
    rationale: blast_radius=3 (3-file-refs-derived-T-3189); tier=2 
      (workflow:build); effort=8 (lines=240,acs=5)
    rubric_sha: e4a00f38e801
---

# T-3010: Set 90-day revisit_at on artifact.* surface decision

## Context

Value-review C-29 (docs/reports/VALUE-REVIEW-repo-2026-09-19-consolidated.md line 58):
`artifact.get`/`put` is fully wired (hub + CLI + MCP) but measured at zero calls in
34.2 days. The review's own recommendation was INVESTIGATE, not DELETE — "extend
window to 90+ days before any verdict; no code action" — because a short sample is
not enough evidence to remove a built capability (Directive #2: no premature,
unverified action). T-3010 was filed (S-29h in the review's task table) specifically
to be the structural carrier of that 90-day reminder, since without one the finding
would sit unread in a report until someone happened to re-read it. There is no other
existing task or concerns.yaml entry recording this deferral.

The deliverable is the frontmatter fields above (`revisit_at`, `revisit_evidence_needed`)
plus this note — not a code change. `agents/context/revisit-due-scan.sh` (T-1452/G-053)
scans every file under `.tasks/active/` for a ripe `revisit_at`, independent of
`workflow_type`, so this works as a build-type task exactly as it would on an
inception. **This task intentionally stays open (not `work-completed`)** — closing
it would move the file to `.tasks/completed/`, which the daily scan does not read,
silently defeating the reminder it exists to carry. It is expected to sit dormant
in `active/` until 2026-12-18, at which point the daily G-053 scan will surface it
(`.context/working/.revisits-due.txt`) for whoever is on session then to re-measure
call volume and decide.

**Background / trigger:** value-review finding C-29 (2026-09-19): `artifact.get`/`put` fully wired but zero calls in 34.2 days; the review asked for a 90-day look before any verdict.
**Problem / hypothesis:** the artifact surface might be dead weight, or might be used too rarely to show in a short sample.
**Goal:** carry the 90-day reminder, then decide from evidence whether to keep or remove the surface.
**Expected outcome:** a recorded keep-or-remove decision. Outcome 2026-12-22: keep (operator ruling A); `artifact.put` is the large-file path of `file send`; usage counters filed as T-4088.

## Acceptance Criteria

### Agent
<!-- Criteria the agent can verify (code, tests, commands). P-010 gates on these. -->
- [x] `revisit_at` set to a valid ISO date ≥90 days after the 2026-09-19 C-29 measurement
- [x] `revisit_evidence_needed` states exactly what re-check resolves the deferral
- [x] Task recorded as intentionally-open (not completed) so `.tasks/active/`-only
      scan (`revisit-due-scan.sh`) can still find it on the revisit date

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

grep -q "^revisit_at: 2026-12-18" .tasks/active/T-3010-set-90-day-revisitat-on-artifact-surface.md
grep -q "^revisit_evidence_needed:" .tasks/active/T-3010-set-90-day-revisitat-on-artifact-surface.md
python3 -c "import yaml,re; body=open('.tasks/active/T-3010-set-90-day-revisitat-on-artifact-surface.md').read(); fm=body.split('---')[1]; d=yaml.safe_load(fm); assert d['revisit_at'].isoformat() == '2026-12-18', d['revisit_at']"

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

### 2026-12-22 — the revisit could not be answered by a call count
- **What changed:** at filing the plan was to re-measure `artifact.*` call volume after 90 days. At the revisit the hub's audit logs held only ~11 h (they rotate at ~32-100 MB), so the count asked for does not exist; and the code shows `artifact.put` is the >64 KB path of `file send`, so the surface is a dependency, not an idle feature.
- **Plan impact:** the "zero calls -> delete" rule does not apply to a dependency of a live verb; decided on the code dependency instead (operator ruling A).
- **Triggered:** T-4088 (usage counters that survive log rotation).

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

### 2026-12-22 — revisit outcome: keep the artifact surface (operator ruling A)
- **Measured (T-3960, 2026-12-22):** the hub's `rpc-audit.jsonl` and `invocation-audit.jsonl` rotate within ~11 h; in that window 0 `artifact.*` calls and 0 `file send` runs, so no 90-day count exists. In code, `artifact.put` is the path for every `file send` payload over 64 KB (`crates/termlink-session/src/artifact.rs`, used by CLI `file send`, `remote`, MCP `termlink_file_send`).
- **Chose:** A — close with no change; the surface is part of file transfer, not a deletion candidate whatever its call count.
- **Operator, verbatim:** "A" (after asking "what is 3010 ?" and the explanation).
- **Also:** usage counters that survive rotation filed as T-4088, so the next usage question can be answered from the running process.
- **Rejected:** B (another 90 days: the code dependency already answers it), C (deletion would break large file sends), D (close without the counters: the measurement gap would remain).

### 2026-09-25 — Where the revisit reminder lives, and whether to close this task
- **Chose:** Set `revisit_at`/`revisit_evidence_needed` directly on T-3010's own
  frontmatter and leave the task open in `.tasks/active/` (status `started-work`,
  not `work-completed`).
- **Why:** `revisit-due-scan.sh` only scans `.tasks/active/*.md`; closing the task
  would move it to `completed/` and silently defeat the reminder. T-3010 is already
  the task the value-review filed specifically to carry this deferral (S-29h/C-29),
  so there is no separate "real" decision task to attach the fields to instead.
- **Rejected:** Registering a new `concerns.yaml` entry with its own revisit
  mechanism — rejected because no such mechanism exists for `concerns.yaml` entries
  today (only tasks are scanned), and inventing one would be new-tooling scope well
  beyond a 90-day-reminder task.

## Decision

<!-- Filled at completion of inception tasks via:
     fw inception decide T-XXX go|no-go|defer --rationale "..."

     For non-inception tasks this section is ignored. Kept in template
     so `fw inception decide` (lib/inception.sh) finds the anchor heading
     without auto-creating; T-1832 added auto-create as fallback for
     legacy tasks lacking this section. -->

## Updates

### 2026-09-19T22:32:15Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-3010-set-90-day-revisitat-on-artifact-surface.md
- **Context:** Initial task creation

### 2026-09-19T22:35:37Z — status-update [task-update-agent]
- **Change:** tags: +arc:arc-009

### 2026-09-25T05:51:51Z — status-update [task-update-agent]
- **Change:** status: captured → started-work
- **Change:** horizon: later → now (auto-sync)

### 2026-12-22T14:06:59Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed

## Reviewer Verdict (v1.5)

- **Scan ID:** R-98408c5c
- **Timestamp:** 2026-12-22T14:07:02Z
- **Catalogue:** v1.3-seed
- **Overall:** PASS
- **Scope:** static anti-pattern scan; PASS means no anti-pattern was found, not that the criteria hold
- **Needs Human:** no
- **Findings:** none
