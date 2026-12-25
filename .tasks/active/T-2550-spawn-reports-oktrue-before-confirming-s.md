---
id: T-2550
name: "spawn reports ok:true before confirming session registered (silent false-success
  on a core verb)"
description: >
  Reliability gap from T-2468 charter-verb-completeness review (control-terminal-sessions
  lens): termlink spawn default path (no --wait) returns {ok:true} the instant the
  launcher process starts (execution.rs:382-388); the actual 'termlink register' runs
  inside the spawned shell and can fail (hub down, bad runtime_dir, tmux missing)
  while spawn still reports ok:true. Only --wait polls find_session. Silent false-success
  / shipped-neq-live class the codebase guards against elsewhere.

status: work-completed
workflow_type: build
owner: human
horizon: now
tags: []
components: [crates/termlink-cli/src/commands/execution.rs, scripts/check-installed-binary-drift.sh]
related_tasks: []
# arc_id:                         # T-1849: optional — slug (e.g. "arc-grooming") OR arc-NNN (e.g. "arc-005")
#                                 # When set, must resolve to .context/arcs/<id>.yaml; PreToolUse hook
#                                 # (check-arc-id) blocks save under agent control if it doesn't resolve.
#                                 # Empty/missing → unassigned (allowed). See CLAUDE.md §Task System.
created: 2026-08-08T19:41:06Z
last_update: 2026-12-25T21:06:08Z
date_finished: 2026-12-25T21:04:26Z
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
  - ts: '2026-08-20T15:20:37Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 4
      D2: 0
      D3: 2
      D4: 2
      F-RECALL: 0
      F-ORCH: 1
    rationale: D1=4 (body:structural-gate); D2=0 (no-signal); D3=2 
      (body:default-change); D4=2 (body:env-class-handled); F-RECALL=0 
      (no-signal); F-ORCH=1 (body:hand-wired-dispatch)
    rubric_sha: e4a00f38e801
cost_estimate_proposed:
  - ts: '2026-08-20T15:21:21Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 0
      tier: 2
      effort: 8
    rationale: blast_radius=0 (no-signal); tier=2 (no-signal); effort=8 
      (no-signal)
    rubric_sha: e4a00f38e801
  - ts: '2026-08-27T21:13:21Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius:
      tier: 2
      effort: 8
    rationale: blast_radius=? (no-components-UNMEASURED-not-zero); tier=2 
      (workflow:build); effort=8 (lines=228,acs=8)
    rubric_sha: e4a00f38e801
  - ts: '2026-09-27T21:34:05Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 1
      tier: 2
      effort: 8
    rationale: blast_radius=1 (1-file-ref-derived-T-3189); tier=2 
      (workflow:build); effort=8 (lines=228,acs=8)
    rubric_sha: e4a00f38e801
  - ts: '2026-12-12T18:52:44Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 9
      tier: 2
      effort: 8
    rationale: blast_radius=9 (1-fabric-paths, 41-dependents-cross-cutting); 
      tier=2 (workflow:build); effort=8 (lines=228,acs=8)
    rubric_sha: e4a00f38e801
---

# T-2550: spawn reports ok:true before confirming session registered (silent false-success on a core verb)

## Context

`cmd_spawn` (crates/termlink-cli/src/commands/execution.rs:309-391) launches a
worker via terminal/tmux/background backend, then — in the DEFAULT path (no
`--wait`) — returns `{"ok": true}` (lines 382-388) as soon as the *launcher*
process starts. The actual `termlink register` that makes the session
controllable runs *inside* the spawned shell (`build_spawn_shell_cmd`); if it
fails (hub down, wrong `TERMLINK_RUNTIME_DIR`, tmux missing mid-run, wrong binary
path), spawn still reports `ok:true`. The caller believes a controllable session
exists when none does. Only `--wait` (lines 340-380) actually polls
`manager::find_session` to confirm registration. This is the silent
false-success / shipped≠live class the codebase explicitly guards against
elsewhere (T-2480 shipped==live gate, the fleet canaries). Found by the T-2468
charter-verb-completeness adversarial review.

**Owner human:** this is a contract-semantics change to what `ok:true` MEANS for
a core verb — the fix direction (change default to confirm / add a disclosing
field / document only) is a Reliability-vs-Usability product call.

**Recommended fix (non-breaking, agent's suggestion):** keep the fast default
return but stop the bare lie — in the default JSON envelope, replace the
unqualified `"ok": true` with an honest shape that distinguishes "launcher
started" from "session registered", e.g. add `"registered": false` +
`"note": "launcher started; session not yet confirmed registered — use --wait to confirm"`.
Optionally: a cheap best-effort single `find_session` probe (one shot, ~250ms,
no loop) so the common fast path can report `registered:true` when it already is,
without imposing the full `--wait` latency. This preserves the fire-and-forget
default while making the envelope truthful.

## Acceptance Criteria

### Agent
- [x] Default (non-`--wait`) spawn JSON envelope no longer reports bare `ok:true` without a registration-status distinction (either `registered` field or an honest note)
- [x] `--wait` path behavior unchanged (still polls `find_session`, still fails loud on timeout)
- [x] A unit/integration test asserts the default envelope discloses unconfirmed-registration status
- [x] `cargo test -p termlink` green
- [x] The chosen approach matches the human's decision on the Human AC below  <!-- 2026-12-25: the operator chose (b) (ruling A, recorded in Decisions); (b) is what is built -->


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
       `bin/fw reviewer T-XXX 2>&1 | grep -q "Overall:.*PASS"` added to ## Verification.
-->

- [ ] [REVIEW] Decide the fix direction for spawn's default success semantics
  **Steps:**
  1. Read the Context + "Recommended fix" block above.
  2. Choose one: (a) make default confirm registration (slower, always-honest);
     (b) keep fast default + add disclosing `registered`/`note` field (agent's
     recommendation — non-breaking); (c) documentation-only (fastest, weakest).
  3. Record the choice in `## Decisions` (or reply to the agent) so the build can
     proceed on the chosen approach.
  **Expected:** A direction is chosen; the agent builds (b) unless told otherwise.
  **If not:** Ask the agent to prototype option (b) so you can see the envelope diff.
  **Reviewer escalation (V-20261225-1f9f26be, reviewer-judge-t-2550-r1-442edce0418b:reviewer, rung rung-1-same-vendor-independent):** Operator decision needed: choose (a), (b) or (c) and record it in ## Decisions; no recorded choice was found. Reviewer recommends (b): already built in the CLI, additive, spawn tests pass. If (b), also say whether it covers MCP termlink_spawn, which still returns ok:true with no registered field when wait=false or the wait times out.

## Verification

# 2026-12-25: the section held only template comments, which the build-task gate (T-4024) refuses.
cargo test -p termlink --bin termlink default_spawn_does_not_claim_registration > .context/working/.v-t-2550.out 2>&1 && grep -qE "test result: ok\. [1-9][0-9]* passed; 0 failed" .context/working/.v-t-2550.out

# Shell commands that MUST pass before work-completed. One per line.
# Lines starting with # are comments (skipped). Empty lines ignored.
# The completion gate runs each command — if any exits non-zero, completion is blocked.
#
# Toolchain hint (L-291): if you edited *.vbproj/*.csproj/*.xaml add `dotnet build`;
# *.go → `go build ./...`; Cargo.toml → `cargo check`; tsconfig.json → `tsc --noEmit`;
# pom.xml → `mvn -q compile`. P-011 runs only what you write — broken builds slip
# past otherwise (origin: 003-NTB-ATC-Plugin T-077, broken WPF DLL on master 5 days).
#
# Pipefail/SIGPIPE hint (L-387): P-011 runs each command under `set -eo pipefail`.
# `cmd | grep -q PATTERN` exits 141 (SIGPIPE) when grep matches and closes stdin
# while the upstream is still writing — verification then "fails" even though
# the pattern was present. Safe pattern: capture first, grep the capture:
#     out=$(cmd 2>&1); echo "$out" | grep -q "PATTERN"
# Or:
#     cmd > /tmp/.out 2>&1 && grep -q "PATTERN" /tmp/.out
# Origin: L-387, captured 4× (T-1716, T-1838, T-1862, T-1863) before this hint.
#
# Single pipe only — no intermediate tail/awk/sed stages between capture and grep
# (T-2090): `echo "$out" | tail -3 | grep -q PAT` re-introduces the SIGPIPE risk
# the capture step closed off — the middle stage is what `grep -q` slams its
# stdin on. `echo "$out"` is small and immediate; grep scans the whole captured
# string anyway, so the tail-3 was cosmetic. Drop it: `echo "$out" | grep -q PAT`.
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

**Symptom:** `termlink spawn <name> --json` returns `{"ok": true}` even when the
spawned session never registers (hub down / bad runtime_dir / tmux missing), so
downstream `exec`/`inject`/`interact` against that name fail with "session not
found" despite spawn's success report.

**Root cause:** the default path equates "launcher process started" with "session
registered". The registration happens asynchronously inside the spawned shell;
the default path never confirms it (only `--wait` does).

**Why structurally allowed:** `--wait` was added as the opt-in confirmation path,
implicitly making the default fire-and-forget. No test asserts the default
envelope's honesty, and the shipped==live discipline (T-2480) is applied to
fleet capabilities, not to this local core-verb success report.

**Prevention:** a test that asserts the default envelope discloses
unconfirmed-registration status (fails if someone re-introduces a bare `ok:true`);
+ the honest envelope shape makes the false-success impossible to emit silently.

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

**Recommendation:** GO on option (b) — keep the fast default, add a disclosing field.

**Rationale:** (b) is already built and green, and it is the only one of the three that is
both non-breaking and honest. (a) makes every spawn pay a confirmation round-trip to fix a
disclosure problem; (c) leaves the wire format asserting a registration nobody checked and
merely writes that down elsewhere. The one Agent AC still unticked is deliberately blocked
on your choice, so this is a decision gap, not an evidence gap.

**Evidence:**
- The default (non-`--wait`) envelope no longer reports a bare `ok:true`. It emits
  `"registered":"unconfirmed"` plus a note; `--wait` emits `"registered":"confirmed"` and
  `"ready":true`.
- `ready:false` is deliberately NOT emitted on the unchecked path. That path does not know
  the session is unready — only that nobody looked — and emitting a confident-looking
  false would replace one unearned claim with another.
- The `--wait` path is behaviourally unchanged: still polls `find_session`, still fails
  loud on timeout.
- A test asserts the default envelope discloses unconfirmed registration, and
  `cargo test -p termlink` is green.
- Strictly additive: 13 existing call sites parse `.delivered.offset` and two grep the
  human-readable line; neither is touched.

## Decisions

### 2026-12-25 — Fix direction: option (b), fast default plus a disclosing field (operator ruling)
- **Chose:** option A of the brief, the operator's word: "A" = direction (b): keep the fast default and disclose in the envelope whether registration was confirmed (`registered` / note); `--wait` still confirms. Not taken: (a) confirm registration by default (every spawn pays a round-trip); (c) documentation only (the envelope keeps asserting an unchecked registration).
- **Why:** (b) is honest and non-breaking, and it is already built with a test asserting the disclosure. The reviewer escalated this criterion to the operator (rung 1, verdict escalate, 2026-12-25) because the choice was reserved to him; this is that choice.
- **Close:** through runme action 2 with the sovereignty bypass; the Human box stays the operator's (partial-complete).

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

### 2026-08-08T19:41:06Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-2550-spawn-reports-oktrue-before-confirming-s.md
- **Context:** Initial task creation

### 2026-08-08T19:43:03Z — status-update [task-update-agent]
- **Change:** status: captured → started-work

### 2026-12-25T21:04:26Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed
- **Reason:** operator A 2026-12-25 (T-4074 decision 23): direction (b), fast default plus a disclosing registered field, already built and tested

## Reviewer Verdict (v1.5)

- **Scan ID:** R-a9820409
- **Timestamp:** 2026-12-25T21:05:04Z
- **Catalogue:** v1.3-seed
- **Overall:** PASS
- **Scope:** static anti-pattern scan; PASS means no anti-pattern was found, not that the criteria hold
- **Needs Human:** no
- **Findings:** none
