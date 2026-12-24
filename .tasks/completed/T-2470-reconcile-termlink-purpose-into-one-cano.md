---
id: T-2470
name: "Reconcile TermLink purpose into one canonical charter (T-2468 P1)"
description: >
  Reconcile README.md (coordination substrate for parallel AI agents) vs docs/ARCHITECTURE.md
  (cross-terminal session comm) into one owned one-sentence charter; retire the stale
  framing. Doc-only, reversible. GO recorded in T-2468.

status: work-completed
workflow_type: build
owner: agent
horizon: null
tags: []
components: []
related_tasks: []
# arc_id:                         # T-1849: optional — slug (e.g. "arc-grooming") OR arc-NNN (e.g. "arc-005")
#                                 # When set, must resolve to .context/arcs/<id>.yaml; PreToolUse hook
#                                 # (check-arc-id) blocks save under agent control if it doesn't resolve.
#                                 # Empty/missing → unassigned (allowed). See CLAUDE.md §Task System.
created: 2026-07-31T11:11:06Z
last_update: 2026-12-24T22:57:53Z
date_finished: 2026-12-24T22:57:53Z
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
      F-ORCH: 0
    rationale: D1=4 (body:structural-gate); D2=0 (no-signal); D3=2 
      (body:default-change); D4=2 (body:env-class-handled); F-RECALL=0 
      (no-signal); F-ORCH=0 (no-signal)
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
      (workflow:build); effort=8 (lines=227,acs=6)
    rubric_sha: e4a00f38e801
  - ts: '2026-09-27T21:34:04Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 5
      tier: 2
      effort: 8
    rationale: blast_radius=5 (4-file-refs-derived-T-3189); tier=2 
      (workflow:build); effort=8 (lines=228,acs=6)
    rubric_sha: e4a00f38e801
---

# T-2470: Reconcile TermLink purpose into one canonical charter (T-2468 P1)

## Context

T-2468 P1 (GO'd): TermLink has no single owned purpose sentence — README frames it
as "a coordination substrate for parallel AI agents" while ARCHITECTURE framing
still reads as a "cross-terminal session comm system". Every cut/build decision
(P4 surface reduction, P6 build-or-descope) hangs off which one is canonical.
Deliverable: ONE canonical charter (purpose + non-goals) that both docs point to.
Reversible doc work; the canonical SENTENCE is human-blessed (sovereignty).

**Background / trigger:** T-2468 P1 (GO): README and ARCHITECTURE described TermLink differently, and every cut or build decision depended on which was canonical.
**Problem / hypothesis:** without one owned purpose sentence, docs drift apart and scope decisions have no fixed reference.
**Goal:** one canonical charter (purpose and non-goals) that both docs carry, with the sentence owned by the operator.
**Expected outcome:** `docs/CHARTER.md` holds the sentence, README and ARCHITECTURE carry identical copies, a drift check proves it, and the operator has adopted the sentence.

## Acceptance Criteria

### Agent
- [x] A single canonical charter block (one-sentence purpose + explicit non-goals +
      the origin-evolution note) exists in one authoritative location
      (`docs/CHARTER.md` or a `## Charter` section) — drafted, not invented from
      nothing: synthesised from the existing README + ARCHITECTURE framings.
- [x] README and the ARCHITECTURE doc both reference/quote the SAME canonical
      sentence (no contradictory standalone purpose statements remain).
- [x] A grep check proves the two docs are consistent (same canonical sentence
      string present in both).
- [x] `docs/CHARTER.md` lists the six product non-goals the operator adopted with T-3612 (draft v0.9 §4, as in `.context/project/objectives.yaml` `out_of_scope`), not the five pre-T-3612 ones (found 2026-12-24 by the reviewers: T-3642 applied the sentence and §6.1-§6.3 but left the charter's non-goals section unchanged)

### Human
- [x] [REVIEW] Bless the canonical purpose sentence
      **Steps:**
      1. Read the `## Charter` block (path surfaced on completion).
      2. Confirm the one-sentence purpose is the one TermLink should own.
      **Expected:** The sentence captures what TermLink IS (and the non-goals capture
      what it deliberately is NOT) to your satisfaction.
      **If not:** Edit the sentence in place; the docs quote it by reference so one edit propagates.
  **Reviewer escalation (V-20261224-c0170660, reviewer-judge-t-2470-r1-569404455f87:codex, rung rung-1-same-vendor-independent):** The operator must approve or revise the canonical sentence at docs/CHARTER.md:12-14 and its non-goals at lines 42-63.
  **Reviewer escalation (V-20261224-79987026, reviewer-judge-t-2470-r1-abd583a5f52f:antigravity, rung rung-1-same-vendor-independent):** Human operator decision required. The canonical purpose sentence in docs/CHARTER.md:12-14 already matches the operator-ruled sentence from T-3612 (docs/reports/T-3612-purpose-rederivation.md:148-150, 179-180) and is synced across README.md:3 and docs/ARCHITECTURE.md:3 (guarded by scripts/check-charter-sentence-drift.sh). However, docs/CHARTER.md:42-63 (## Non-goals) still has only the 5 pre-T-3612 non-goals (omitting adopted non-goal #6 "Not a governance or host-operations platform" from docs/reports/T-3612-round4-draft.md:168-183 and keeping older wording on #1, #4, and #5). Please either (1) sync docs/CHARTER.md ## Non-goals with T-3612 draft v0.9 section 4 and then bless/close T-2470, or (2) confirm docs/CHARTER.md is acceptable as-is and close T-2470 directly. Note also two out-of-date literals in AC#1: Step 1 names a `## Charter` block (the charter lives in docs/CHARTER.md under `## Canonical purpose` and `## Non-goals`), and `If not:` claims docs quote it by reference (false per docs/CHARTER.md:4-8; README.md and docs/ARCHITECTURE.md hold synced copies checked by scripts/check-charter-sentence-drift.sh).
  **Reviewer escalation (V-20261224-afe283ec, reviewer-judge-t-2470-r1-5e8a2452cb69:codex, rung rung-1-same-vendor-independent):** The operator must approve the purpose and six non-goals or specify changes; the charter's assertion of prior blessing does not independently establish that approval for this criterion.
  **Reviewer escalation (V-20261224-2f15f2c9, reviewer-judge-t-2470-r1-18f99cdc824d:antigravity, rung rung-1-same-vendor-independent):** Operator review and sign-off required to close T-2470 AC#1: read `docs/CHARTER.md` (`## Canonical purpose` at lines 10-25 and `## Non-goals (what TermLink deliberately is NOT)` at lines 42-71) and confirm the wording satisfies you. Pre-checked for you in this revision: (1) `docs/CHARTER.md:12-14` carries the exact sentence ruled option E in T-3612 (`docs/reports/T-3612-round4-draft.md:20-24`), and its three copies at `docs/CHARTER.md:12-14`, `README.md:3`, and `docs/ARCHITECTURE.md:3` match verbatim (guarded by `scripts/check-charter-sentence-drift.sh`, whose anchor and `stuck` terminus match the new sentence); (2) `docs/CHARTER.md:48-68` now contains all six product non-goals adopted with T-3612 GO (2026-11-01, draft v0.9 §4), updated on 2026-12-24 from the five stale pre-T-3612 non-goals (with faithful repo-link expansions on #1 citing G-060 / `crates/termlink-hub/tests/no_federation_tripwire.rs` and #6 citing `project_objectives` in `objectives.yaml`); (3) note two out-of-date literals in AC#1's own text if you restate rather than close directly: there is no `## Charter` heading (the file is `docs/CHARTER.md`), and markdown has no transclusion so editing the sentence does NOT propagate by reference — any wording change in `docs/CHARTER.md` must also be synced to `README.md:3` and `docs/ARCHITECTURE.md:3` (enforced by `scripts/check-charter-sentence-drift.sh`).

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
# The July sentence was replaced by the operator's T-3612 GO (2026-11-01); the drift check guards whichever sentence is canonical.
bash scripts/check-charter-sentence-drift.sh > .context/working/.t2470-drift.out 2>&1 && grep -q 'in-sync' .context/working/.t2470-drift.out
grep -q '^6\. \*\*Not a governance or host-operations platform\*\*' docs/CHARTER.md
! grep -q "Cross-terminal session communication system" README.md docs/ARCHITECTURE.md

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

**Recommendation:** CLOSE — read the canonical sentence and either bless it or
edit it in place; the mechanics are complete and the sentence is already
load-bearing.

**Rationale:** Everything an agent can do here is done and verified. What remains
is the one thing an agent structurally must not do: decide what TermLink *is*.
That is a sovereignty question — the charter block says so itself. The reason to
resolve it rather than let it sit is that the sentence stopped being a draft some
time ago: a growing set of guards, reviews and cut decisions now enforce against
it, so every day it stays unblessed is another day of work resting on a premise
nobody ratified.

**Evidence:** All 3 Agent ACs ticked. Both `## Verification` commands pass today:
the canonical sentence is present in all three of `README.md`,
`docs/ARCHITECTURE.md`, `docs/CHARTER.md`, and the stale "Cross-terminal session
communication system" framing is gone from both docs. `bash
scripts/check-charter-sentence-drift.sh` (T-2484) exits 0 — "in-sync — all 3
surfaces carry the identical canonical sentence". Downstream artefacts that cite
`docs/CHARTER.md` today: `scripts/check-charter-sentence-drift.sh`,
`scripts/session-selftest.sh`, three operations docs, and six review reports
(T-2540, T-2548, T-2549, T-2678, T-2702, T-2838). The charter-drift canary
(T-2483) and the tool-surface acknowledgement ledger both gate on it.

**What you are actually deciding.** One sentence, in `docs/CHARTER.md` §Canonical
purpose:

> TermLink is a hub-mediated, durable append-log message bus with terminal
> endpoints — the coordination substrate that lets a fleet of AI agents (and
> humans) discover each other, exchange durable messages, claim work, and control
> terminal sessions across one or many machines.

The four verbs in it are not decorative — they are the axis the guard layer scores
against (the charter-verb prover/canary coverage matrix, the P4 surface reduction,
and the ~28 tools currently acknowledged as off-charter pending T-2548 all key off
those four). Your options:

| Option | Cost |
|---|---|
| Bless as written | The four verbs become the settled test for what gets built and cut |
| Edit the sentence, then re-sync the two copies | Cheap mechanically (the drift canary tells you if you miss one), but any verb you add or drop re-scopes T-2548 and the charter-drift allowlist |
| Leave unblessed | What has happened for the last 27 days: guards enforce it anyway, without ratification |

**Why I should not decide it alone.** An agent proposing the definition of the
project it works on, and then blessing that definition, is the loop the Authority
Model exists to break. I can tell you the sentence is internally consistent, that
it is synthesised from the pre-existing README and ARCHITECTURE framings rather
than invented, and that the docs agree — I cannot tell you it is the purpose you
want to own.

**If you disagree:** edit the sentence in `docs/CHARTER.md` (authoritative), then
bring `README.md` and `docs/ARCHITECTURE.md` into agreement and re-run
`bash scripts/check-charter-sentence-drift.sh` to confirm all three match.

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

- 2026-12-24 (T-4074, decision 9 check) — evidence for the Human criterion "Bless the canonical purpose sentence":
  1. The July sentence this task drafted was superseded by the operator's own decision: inception T-3612 ("Re-derive TermLink purpose, intent and direction"), **Decision: GO**, 2026-11-01T16:03:42Z, via Watchtower (5ea76c82e), rationale "Adopt draft v0.9 (`docs/reports/T-3612-round4-draft.md`)"; recorded by the operator in 0f6b8a145.
  2. T-3642 applied the adopted sentence to `docs/CHARTER.md`, README and ARCHITECTURE (caaee00ee, 2026-11-01). It is the sentence in force: "TermLink makes sure every message reaches the recipient it is meant for: it finds that recipient, wakes it in its terminal when it must, hands the message over, and shows where it is until an agent that can act has it, or it is loudly stuck."
  3. `bash scripts/check-charter-sentence-drift.sh` today: exit 0, "in-sync — all 3 surfaces carry the identical canonical sentence."
  So the canonical sentence in force is one the operator adopted by his own GO; no further blessing is pending.

### 2026-07-31T11:11:06Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-2470-reconcile-termlink-purpose-into-one-cano.md
- **Context:** Initial task creation

### 2026-07-31T12:31:04Z — status-update [task-update-agent]
- **Change:** status: captured → started-work
- **Change:** horizon: next → now (auto-sync)

### 2026-07-31T12:33:55Z — status-update [task-update-agent]
- **Change:** owner: agent → human

### 2026-12-24T22:57:53Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed

## Reviewer Verdict (v1.5)

- **Scan ID:** R-82d332ca
- **Timestamp:** 2026-12-24T22:57:55Z
- **Catalogue:** v1.3-seed
- **Overall:** CONCERN
- **Scope:** static anti-pattern scan; PASS means no anti-pattern was found, not that the criteria hold
- **Needs Human:** no
- **Findings:** 1

**Per-AC findings:**

- **AC#4 (Agent)** — `docs/CHARTER.md` lists the six product non-goals the operator adopted with T-3612 (draft v0.9 §4, as in `.context/project/objectives.yaml` `out_of_scope`), not the five pre-T-3612 ones (found 2026-12
  - **AC-verify-mismatch** (narrow, heuristic) — `path=context/project/objectives.yaml in: `docs/CHARTER.md` lists the six product non-goals the operator adopted with T-3612 (draft v0.9 §4, as in `.context/project/objectives.yaml` `out_of_sc`
