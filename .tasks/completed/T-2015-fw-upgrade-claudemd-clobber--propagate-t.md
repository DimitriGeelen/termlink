---
id: T-2015
name: "fw upgrade CLAUDE.md clobber — propagate template-merge hardening upstream
  (PL-124 / G-055)"
description: >
  fw upgrade step 1/10 (CLAUDE.md governance section refresh) replaces project-specific
  inline customizations with template content every run. Fired on /opt/termlink today
  losing 18 lines including the .agentic-framework/bin/fw path rule, /be-reachable
  opt-in, and the entire conversation-arc skill table. PL-124 documented this for
  >7 days; G-055 codifies the gap. Upstream fix needed: template-merge that preserves
  project-specific blocks, or operator-acceptable opt-out per CLAUDE.md section.

status: work-completed
workflow_type: build
owner: agent
horizon: null
tags: []
components: [scripts/check-cron-install-drift.sh, 
      scripts/check-framework-pickup-freshness.sh, 
      scripts/check-framework-tracking-drift.sh, 
      scripts/check-vendor-divergence.sh, scripts/check-verification-pipefail.sh,
  scripts/fw-upgrade-safe.sh, scripts/remediate-main-checkout.sh, 
      tests/cron-drift-firing-fixtures.sh, 
      tests/framework-dangling-ref-fixtures.sh, 
      tests/framework-tracking-drift-fixtures.sh, 
      tests/gitignore-framework-scope-fixtures.sh, 
      tests/gitignore-working-scope-fixtures.sh, 
      tests/pickup-canary-selffilter-fixtures.sh, 
      tests/pickup-failopen-fixtures.sh, 
      tests/remediate-main-checkout-fixtures.sh, 
      tests/verification-pipefail-check-fixtures.sh]
related_tasks: []
# arc_id:                         # T-1849: optional — slug (e.g. "arc-grooming") OR arc-NNN (e.g. "arc-005")
#                                 # When set, must resolve to .context/arcs/<id>.yaml; PreToolUse hook
#                                 # (check-arc-id) blocks save under agent control if it doesn't resolve.
#                                 # Empty/missing → unassigned (allowed). See CLAUDE.md §Task System.
created: 2026-06-06T11:14:02Z
last_update: 2026-12-26T19:38:31Z
date_finished: 2026-10-23T22:06:05Z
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
  - ts: '2026-08-20T15:20:36Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 4
      D2: 1
      D3: 0
      D4: 2
      F-RECALL: 2
      F-ORCH: 0
    rationale: D1=4 (body:structural-gate); D2=1 (body:log-or-error-line); D3=0 
      (no-signal); D4=2 (body:env-class-handled); F-RECALL=2 
      (body:lightly-promoted); F-ORCH=0 (no-signal)
    rubric_sha: e4a00f38e801
cost_estimate_proposed:
  - ts: '2026-08-20T15:21:21Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 0
      tier: 2
      effort: 7
    rationale: blast_radius=0 (no-signal); tier=2 (no-signal); effort=7 
      (no-signal)
    rubric_sha: e4a00f38e801
  - ts: '2026-08-20T22:14:46Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 0
      tier: 2
      effort: 8
    rationale: blast_radius=0 (no-signal); tier=2 (no-signal); effort=8 
      (no-signal)
    rubric_sha: e4a00f38e801
  - ts: '2026-08-27T21:13:20Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius:
      tier: 2
      effort: 8
    rationale: blast_radius=? (no-components-UNMEASURED-not-zero); tier=2 
      (workflow:build); effort=8 (lines=296,acs=4)
    rubric_sha: e4a00f38e801
  - ts: '2026-09-27T21:34:04Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 5
      tier: 2
      effort: 8
    rationale: blast_radius=5 (5-file-refs-derived-T-3189); tier=2 
      (workflow:build); effort=8 (lines=296,acs=4)
    rubric_sha: e4a00f38e801
  - ts: '2026-12-12T18:52:44Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 9
      tier: 2
      effort: 8
    rationale: blast_radius=9 (16-components-cross-cutting); tier=2 
      (workflow:build); effort=8 (lines=313,acs=4)
    rubric_sha: e4a00f38e801
date_finalised: 2026-12-26T19:38:31Z
---

# T-2015: fw upgrade CLAUDE.md clobber — propagate template-merge hardening upstream (PL-124 / G-055)

## Context

Observed live on 2026-06-06 at root@.107 in /opt/termlink during a `fw upgrade --force-downgrade` run (steps 1-4 of 10 completed before separate refusal at 4c). Step 1 ("CLAUDE.md governance sections") wrote a fresh template-derived CLAUDE.md, backed up the prior content to `CLAUDE.md.bak`, and printed a warning:

```
17 line(s) in CLAUDE.md.bak are absent from the new CLAUDE.md.
These may be project-specific inline customizations the template merge cannot preserve.
```

The framework warning is correct but the behavior is silently destructive. Restoring required `cp CLAUDE.md.bak CLAUDE.md`; otherwise 18 lines of TermLink-specific operating guidance would have been lost permanently after the next session's audit prune. PL-124 was registered against T-1447 documenting this exact pattern. G-055 codifies it as a structural gap.

This task is the TermLink-side tracker. The fix lands upstream in `agentic-engineering-framework`. Sibling to T-2014 (which propagated the fork-bomb fix upstream and now lives as T-2099).

## Acceptance Criteria

### Agent
- [x] RCA captured in `## RCA` block below
- [x] Framework-agent prompt artifact written to `docs/reports/T-2015-fw-upgrade-claudemd-clobber-framework-prompt.md` for operator copy-paste
- [x] After upstream fix lands in vendored `.agentic-framework/lib/upgrade.sh`, re-run `fw upgrade` and confirm CLAUDE.md is left intact (or only the framework-template block within it is updated, leaving project-specific blocks unchanged) — 2026-10-24: landed upstream as T-3150 (declared `<!-- project-owned -->` regions, upgrade.sh:1095-1185) + T-4232 (governance lines at risk are reported before the rewrite). Three re-vendors on 2026-10-23 (be.7->be.10 27d2a34b4, be.10->be.11 f440d0692, be.11->be.14 034701160) each left CLAUDE.md byte-unchanged (`git diff --stat <c>~1 <c> -- CLAUDE.md` empty) and the project part above `## Core Principle` identical in rehearsal and real run

### Human
> **2026-08-20 — overtaken; filed directly instead.** The artifact existed so an operator
> could relay it. That did not happen in 76 days, so it was posted to `framework:pickup`
> (**offset 29**) with the exposure measured rather than described: CLAUDE.md is 2493 lines,
> `## Core Principle` sits at 1650, so **844 lines are in the half `fw upgrade` replaces**,
> including the whole Quick Reference table. The filing also flags an ordering constraint the
> artifact could not know: the tertiary `--accept-clobber` fix would be a NEW flag, and the
> replay allowlist filed at offset 28 drops any flag it does not name — so that fix must not
> land first, or the operator's acknowledgement is silently discarded.
> A pre-re-vendor checklist is now at the top of `.vendor-divergence.yaml`.
>
- [x] [REVIEW] Framework-agent prompt at `docs/reports/T-2015-fw-upgrade-claudemd-clobber-framework-prompt.md` is operator-ready
  **Steps:**
  1. Open the file
  2. Read top-to-bottom as if you knew nothing about PL-124 or G-055
  3. Verify it contains: symptom, repro, file:line root cause, recommended fix shape (selective merge vs sentinel-section markers vs opt-out)
  **Expected:** Self-contained prompt — no follow-up clarifying questions needed from framework-agent
  **If not:** Note what's missing and revise the artifact, not the upstream fix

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

test -f docs/reports/T-2015-fw-upgrade-claudemd-clobber-framework-prompt.md
grep -q 'PL-124\|G-055' docs/reports/T-2015-fw-upgrade-claudemd-clobber-framework-prompt.md
grep -q 'Root cause' .tasks/active/T-2015-fw-upgrade-claudemd-clobber--propagate-t.md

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

**Symptom:** Every `fw upgrade` run (step 1/10 — "CLAUDE.md governance sections") writes a fresh template-derived CLAUDE.md, replacing what was previously committed. The framework backs up the prior content to `CLAUDE.md.bak` and prints a warning listing N lost lines, but takes no further action. If the operator/agent does not manually restore those lines, they vanish from version control after the next commit prune. Today's run lost 18 lines including the `.agentic-framework/bin/fw` vendored-path rule, the `/be-reachable` opt-in, and the entire conversation-arc skill table (`/agent-handoff`, `/reply`, `/check-arc`, `/check-outbox`, `/recent-dm`, `/peers`, `/recent-chat`, `/broadcast-chat`, `/pulse`, `/conversations` — 10 rows of operator-facing entry points).

**Root cause:** The template-merge logic for CLAUDE.md's governance section in `lib/upgrade.sh` step 1 is whole-section replacement, not block-aware merge. The framework template has no concept of "project-extends-here" boundaries within the governance section, and the consumer's CLAUDE.md has no opt-out mechanism per section. Result: the only way to retain project-specific governance is to NEVER let `fw upgrade` run that step, which conflicts with the framework's goal of getting consumers onto the latest governance rules.

**Why structurally allowed:** PL-124 was registered against T-1447. PL-022 (T-1069) documented the broader "fw upgrade clobbers local patches" pattern. The framework warned about the gap (step 1 prints the lost-line count) but did not block — printing a warning is not prevention, just observation. G-055 codifies the gap. No test exercises "fw upgrade preserves project-specific CLAUDE.md sections". The structural state has persisted for 7+ days across multiple consumers (T-1447 hit it ≥2 times within a week, then today's incident on /opt/termlink — the third documented occurrence in the same lineage).

**Prevention:**
1. **Primary** — sentinel markers in CLAUDE.md template. Wrap the framework-managed governance text with HTML comment markers like `<!-- fw-upgrade:governance-start -->` and `<!-- fw-upgrade:governance-end -->`. Step 1 of `fw upgrade` only rewrites content BETWEEN the markers. Project-specific lines added inside the marker block are still lost — but lines OUTSIDE the markers (the common case for TermLink) are preserved automatically.
2. **Secondary** — per-section opt-out via `.framework.yaml`. Operator declares `governance_section_managed: false` (default true) to skip step 1 entirely. Operator who knows their CLAUDE.md is hand-curated turns the auto-refresh off.
3. **Tertiary** — block on lost lines unless `--accept-clobber` is passed. The warning becomes a refusal. Operator runs `fw upgrade --accept-clobber` to acknowledge.
4. **Test** — `tests/e2e/upgrade-test.sh` adds a regression: seed a CLAUDE.md with `# PROJECT_MARKER` line outside the framework's governance section, run `fw upgrade`, assert the marker still exists.

Refer to T-1447 (PL-124 origin) and T-1069 (PL-022) for prior diagnoses. T-2014 / T-2099 lineage is the analog for the fork-bomb path.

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

**Recommendation:** DEFER — park this tracker against the next re-vendor of
`.agentic-framework/`, and decide separately whether the prose-checklist mitigation is
strong enough to rely on.

**Rationale:** The upstream fix is the only thing that closes the remaining Agent AC, and
no part of it has landed. What TermLink controls is done: diagnosed, exposure measured,
filed upstream with an ordering constraint the original artifact could not have known.
What it does *not* control is when — or whether — the template merge becomes
block-aware. Holding this at `horizon: now` presents it as work that can advance, and it
cannot; closing it discards the post-re-vendor re-check with nothing standing in its
place.

**Evidence:** Re-checked in this tree today. `.agentic-framework/lib/upgrade.sh` still
does whole-section replacement — the boundary is the bare sed address `/^## Core
Principle$/` at `:1268`, `:1272` and `:1315`, with the lost-line warning at `:1346` and no
action taken after it. Zero occurrences of any `fw-upgrade:governance` sentinel marker
(prevention option 1) and zero occurrences of `accept-clobber` (option 3), so neither
proposed fix is present. **The exposure has grown since it was measured:** CLAUDE.md is
now 3107 lines with `## Core Principle` at line 2285, so **823 lines sit in the half
`fw upgrade` replaces** — the 2026-08-20 filing said 844 of 2493, meaning the figure moves
with every edit and is not a stable number to quote. Filed at `framework:pickup` offset
29; a pre-re-vendor checklist is at the top of `.vendor-divergence.yaml`.

**What you are actually deciding.** Two things.

*First, dispose of the Human AC.* "[REVIEW] Framework-agent prompt is operator-ready" was
overtaken on 2026-08-20 — the artifact sat unread for 76 days and was superseded by the
direct filing at offset 29. Tick it or retire it; nothing depends on the answer.

*Second, the task's disposition.* Three realistic options:

| Option | Behaviour | Cost |
|---|---|---|
| DEFER (recommended) | stays open, stops presenting as now-actionable, re-checked at the next re-vendor | needs `revisit_at` / `revisit_evidence_needed` set, or the deferral has no structural reminder (T-1451 / G-053) |
| CLOSE | tracker retired; the defect lives on at offset 29 and in the `.vendor-divergence.yaml` checklist | accepts the checklist as the whole mitigation — see the asymmetry below |
| KEEP-OPEN as-is | unchanged | re-surfaces as actionable and the next pickup re-derives "still blocked" |

**The asymmetry worth your attention, and the reason this is not simply T-2016 again.**
Its sibling has an *executable* local guard — `scripts/fw-upgrade-safe.sh` warns before
the run. This task's mitigation is a **prose checklist a human must read at the right
moment**. This repo has documented that exact shape failing three times: the framework
prompt here, unread for 76 days; T-1166's bake checkpoint, 71 days; the "framework bug to
file" note in commit `444a7e9b3`, never filed. So the honest reading is that T-2015 is
*less* protected than T-2016, not equally protected — which is an argument for DEFER over
CLOSE, and possibly an argument for a stronger local guard.

**Not measured, and it matters.** Whether upstream is consuming `framework:pickup` at all
— no receipt or reply for offset 29 was checked here. Also unmeasured: whether the
ordering constraint filed with it (the offset-28 replay-allowlist fix must land *before*
any `--accept-clobber` flag, or the acknowledgement is silently discarded) has been
acknowledged upstream.

**Why I should not decide this alone.** This is vendored code (G-062) — a local patch to
`lib/upgrade.sh` is erased by the next re-vendor, so the durable route really is upstream,
and how long to wait on another project's roadmap is your call. The second question, how
much local engineering to spend defending 823 lines of governance text against a
maintenance command, is a cost/benefit judgement about this repo's attention, not a
correctness question I can settle from the code.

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

### 2026-06-06T15:12Z — pickup envelope delivered to framework:pickup [agent autonomous, focus=T-2015]

Operator nudge: "why not send a pickup note?" — taken. Posted structured `pickup-bug-report` envelope to `framework:pickup` topic on local hub.

**Delivery:**
- Topic: `framework:pickup`
- msg_type: `pickup-bug-report`
- pickup_id: `termlink-G-055-T-2015-2026-06-06`
- Offset: **34**
- ts: `1780752479898` (2026-06-06T15:12Z)
- Payload: full RCA + 4 prevention options + ref to `docs/reports/T-2015-fw-upgrade-claudemd-clobber-framework-prompt.md`

**Queue health flag (G-019 escalation candidate):** `channel.info framework:pickup` returns `count: 36, receipts: []` — 36 envelopes accumulated since topic creation, ZERO receipts. The most recent prior pickup (G-082) sat ~31 days unread. Pickups are reaching the durable channel correctly, but no active consumer is acking. The "framework-agent reads framework:pickup" assumption embedded in T-1899 Q2/A7 may need re-confirmation. **NOT my job to fix on this turn** — but flag for operator decision: either spin up a pickup-observer at /opt/999-AEF, or the receipts:[] gap becomes a separate concern (sibling to G-061 framework-blindness-to-bus-bridges).

Sibling T-2016 pickup posted at offset 35 in the same dispatch window.

### 2026-06-06T15:08Z — fresh occurrence #4 during operator-triggered `fw upgrade` [agent autonomous, focus=T-2015]

Operator typed `fw upgrade` on `/opt/termlink` (root@.107). Pre-upgrade state captured (md5 = `916e6d22ad94775b0f306e90c9f6fd90`, 72414 bytes, 1186 lines). Step 1/10 fired the clobber.

**Damage list (16 line-deletions, 1 modification, net -4036 bytes, same line count):**

| Lost | What it was |
|---|---|
| `.agentic-framework/bin/fw` vendored-path rule (modified down to template's generic "Use `bin/fw` not `fw`") | Per-project memory pin from feedback_fw_path_consumer |
| DEFER `revisit_at` protocol (T-1451 / G-053) | Entire inception-defer revisit-mechanism rule |
| 11 slash-command table rows | `/agent-handoff`, `/reply`, `/check-arc`, `/check-outbox`, `/recent-dm`, `/be-reachable`, `/peers`, `/recent-chat`, `/broadcast-chat`, `/pulse`, `/conversations` |
| `/be-reachable` session-start opt-in step | Step 7 of Session Start Protocol |
| `/be-reachable` session-end stop step | Step 8 of Session End Protocol |

**Restored via** `cp /tmp/claudemd-pre-upgrade.bak CLAUDE.md` (post-restore md5 verified = pre-upgrade md5). The framework's `CLAUDE.md.bak` would also have worked — the framework backup behavior is correct, but the warning is non-blocking.

**T-2014 status by comparison:** auto-clone fork-bomb fix CONFIRMED LANDED — `fw upgrade` cleanly executed `Bare-from-consumer detected — auto-cloning upstream` → handoff → no infinite loop. Closing the T-2014 lineage is possible (T-2099 upstream fix verified live).

**T-2015 still active:** the template-merge clobber is still in upstream `lib/upgrade.sh` step 1. Framework-agent prompt at `docs/reports/T-2015-fw-upgrade-claudemd-clobber-framework-prompt.md` is ready for operator paste.

**Step 4c shim refusal:** `REFUSED  /root/.local/bin/fw resolves into a framework repo (/root/.agentic-framework/bin/..)` — this is a SAFETY guard, not a bug. Global shim correctly points to `/root/.agentic-framework/bin/fw` (the framework repo's own bin/fw). Refusal prevented self-overwrite. No action needed.

### 2026-06-06T11:14:02Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-2015-fw-upgrade-claudemd-clobber--propagate-t.md
- **Context:** Initial task creation

### 2026-08-20 — filed upstream (offset 29); the exposure is 844 lines and a re-vendor is on the table [agent]

Reached from T-2016, which is the same defect class in the same vendored file, filed the same
day. Both had a ticked AC reading "framework-agent prompt artifact written to `docs/reports/…`
for operator copy-paste". Neither was ever pasted. The reports sat in that directory for 76 days
while the code stayed byte-identical.

**Measured rather than recalled, because a re-vendor is being proposed on another branch
(T-2705).** `fw upgrade` step 1/10:

```bash
current_governance=$(sed -n '/^## Core Principle$/,$ p' "$project_claude")
printf '%s\n%s\n' "$project_header" "$governance" > "$project_claude"
```

Everything from `## Core Principle` to EOF is replaced with the template; everything above
survives. The boundary is a single sed address and **nothing in CLAUDE.md marks it**. This file
is 2493 lines and that heading is at 1650 — so **844 lines are in the destroyed half**, including
the entire Quick Reference table and its 29 project-specific operator entry points.

The framework does diff against the `.bak` and print a lost-line count. Then it proceeds. Its own
comment says the check exists because the regression went silent before — but a count printed
inside a 10-step run, with the `.bak` pruned at the next commit, is observation rather than
prevention. Third occurrence in this lineage.

**An ordering constraint the original artifact could not have known**, because the sibling defect
was diagnosed independently: the RCA's tertiary fix is `--accept-clobber`, a NEW flag. The replay
allowlist filed at offset 28 drops every flag it does not explicitly name. Land the tertiary fix
first and the operator's explicit acknowledgement vanishes through the bare-from-consumer handoff
— an acknowledgement given and discarded. Flagged in the filing: if both are taken, the replay
fix goes first.

**Mitigated locally without touching vendored code.** A pre-re-vendor checklist now sits at the
top of `.vendor-divergence.yaml` (`cp CLAUDE.md CLAUDE.md.prevendor` before, `diff` after), and
CLAUDE.md records the hazard next to the divergence register. The remaining Agent AC stays
unticked — it waits on an upstream fix, and filing is not fixing.

## Reviewer Verdict (v1.5)

- **Scan ID:** R-586e83ad
- **Timestamp:** 2026-10-23T22:06:08Z
- **Catalogue:** v1.3-seed
- **Overall:** CONCERN
- **Needs Human:** no
- **Findings:** 1

**Per-AC findings:**

- **AC#3 (Agent)** — After upstream fix lands in vendored `.agentic-framework/lib/upgrade.sh`, re-run `fw upgrade` and confirm CLAUDE.md is left intact (or only the framework-template block within it is updated, leaving p
  - **AC-verify-mismatch** (narrow, heuristic) — `path=agentic-framework/lib/upgrade.sh in: After upstream fix lands in vendored `.agentic-framework/lib/upgrade.sh`, re-run `fw upgrade` and confirm CLAUDE.md is left intact (or only the framew`

### 2026-10-23T22:06:05Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed
