---
id: T-2819
renumbered_from: T-2694  # T-2823 cross-branch collision
name: "Narrow the stale .agentic-framework gitignore rule so the vendored subset is
  trackable"
description: >
  .gitignore:21 blanket-ignores `.agentic-framework` under a label that predates vendoring.
  1565 files are already tracked so nothing looks broken, but every framework file
  added
  since is silently untrackable — `lib/bvp.sh` and all of `policy/` among them, which
  is why
  `fw bvp` fails in any clean clone. Replace the blanket rule with
  ignore-contents-plus-re-include-the-vendored-subset.
status: started-work
workflow_type: build
horizon: now
owner: human
created: 2026-08-20
last_update: 2026-12-25T08:42:34Z
tags: [governance, gitignore, vendoring, clean-clone, bvp]
bvp_scores_proposed:
  - ts: '2026-08-20T15:20:38Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 4
      D2: 0
      D3: 0
      D4: 0
      F-RECALL: 0
      F-ORCH: 4
    rationale: D1=4 (body:structural-gate); D2=0 (no-signal); D3=0 (no-signal); 
      D4=0 (no-signal); F-RECALL=0 (no-signal); F-ORCH=4 (body:rubric-routable)
    rubric_sha: e4a00f38e801
cost_estimate_proposed:
  - ts: '2026-08-20T15:21:22Z'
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
      (workflow:build); effort=8 (lines=165,acs=10)
    rubric_sha: e4a00f38e801
  - ts: '2026-09-27T21:34:06Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 5
      tier: 2
      effort: 8
    rationale: blast_radius=5 (5-file-refs-derived-T-3189); tier=2 
      (workflow:build); effort=8 (lines=172,acs=10)
    rubric_sha: e4a00f38e801
---

# T-2819: Narrow the stale `.agentic-framework` gitignore rule

## Context

**Background / trigger:** 2026-08-20, files in the vendored framework (for example `policy/`) could not be committed, because a stale `.gitignore` rule from the symlink era ignored the whole `.agentic-framework` tree.
**Problem / hypothesis:** load-bearing vendored files stayed untracked, so a clean clone or a fresh checkout lacked them.
**Goal:** a narrowed ignore rule that tracks the vendored subset and still ignores caches and the framework's own state, plus a one-time catch-up of what the old rule hid.
**Expected outcome:** every load-bearing vendored file is tracked, and the tracking-drift check reports no missing file.

`.gitignore:20-21`:

```
# Framework symlink (machine-specific)
.agentic-framework
```

The label is the bug. When it was written, `.agentic-framework` was a machine-specific
symlink and ignoring it was correct. The tree is now **vendored**, with 1565 files tracked
under it — including `bin/fw` itself.

Git ignore rules do not apply to already-tracked files, so everything committed before the
tree was vendored keeps working and nothing looks broken. But every framework file added
*after* the rule landed is silently untrackable: `git add -A` skips it and `git status`
never mentions it, because ignored files are not reported. The framework that RUNS and the
framework that is RECOVERABLE have been diverging invisibly.

### Confirmed casualties

`scripts/check-framework-tracking-drift.sh` axis B (T-2817) names them from the consumer
side — tracked code that sources a path which is not there:

```
DANGLING   $FRAMEWORK_ROOT/lib/bvp.sh
DANGLING   $FRAMEWORK_ROOT/lib/arc_membership.sh
```

Plus the whole of `policy/` (`value-drivers.yaml`, `bvp-scoring-rubric.md`) per T-2814.

Both are load-bearing, and **two `fw` subcommands are broken in this worktree** as a result:

```
$ fw bvp --quadrant hv-lc
.../.agentic-framework/bin/fw: line 3223: .../lib/bvp.sh: No such file or directory

$ fw arc list
.../.agentic-framework/lib/arc.sh: line 78: .../lib/arc_membership.sh: No such file or directory
```

Neither would run in a clean clone either. The §ACD sovereignty-gated BVP driver weights and
the scoring rubric exist only on one host's disk — one `rm -rf` from being unrecoverable. The
BVP estimator has been requested as routine tooling; it currently cannot be routine anywhere
but one machine. And `fw arc` being dead is what stopped this session investigating the
`arc-substrate-fitness` stale-arc WARN the audit raised — the gap is already costing
governance work, not just theoretical recoverability.

## Approach

Do **not** simply delete the rule. The vendored tree is a *subset* — the framework's own
`.context/`, `tests/`, `tools/` and `.git/` are deliberately not vendored here, and
un-ignoring everything would surface them as untracked noise and invite committing them.

Do **not** use `!` negations under the existing `.agentic-framework` rule either: git
cannot re-include a path whose parent directory is excluded, so those negations would
silently do nothing — the same class of quiet no-op this task exists to remove.

Correct form: exclude the directory's *contents* (`/*`, which leaves the directory itself
un-excluded so negations bind), then re-include exactly the vendored subset, then re-exclude
generated artefacts inside it.

The re-included set is derived from what is *already tracked* —

```
$ git ls-files .agentic-framework | sed 's|^\.agentic-framework/||' | cut -d/ -f1 | sort | uniq -c
   1197 docs      147 web       105 agents    103 lib       5 bin
      3 .tasks      1 VERSION     1 metrics.sh  1 .gitignore  1 .fw-not-a-project  1 FRAMEWORK.md
```

— plus `policy/`, which should have been tracked and is the live casualty.

## Scope boundary

This task changes the **rule**. It does not add the missing files: they live in the main
checkout, and T-559 project-boundary enforcement correctly stops a worktree session from
reaching them. Narrowing the rule is the structural half — it makes the files *visible to
`git status` and addable by a plain `git add`*, which is the actual defect. The one-time
catch-up `git add` is a main-checkout step, recorded as a Human AC below so the operator
reviews the list before committing rather than trusting a blind sweep from here.

## Acceptance Criteria

### Agent
- [x] The blanket `.agentic-framework` rule is replaced with a contents-plus-re-include form
- [x] Every currently-tracked top-level entry is re-included (no tracked path becomes ignored)
- [x] `policy/` is re-included (the live casualty)
- [x] The framework's own `.context/`, `tests/`, `tools/`, `.git/` remain ignored
- [x] `__pycache__/`, `*.pyc`, `*.pyo` remain ignored inside the re-included subtrees
- [x] Fixture proves a path under `lib/` is addable by a plain `git add` after the change
      and was NOT before it — the load-bearing property
- [x] Fixture proves the ignored-by-design paths are still ignored
- [x] Fixture is host-independent (scratch repo, no real framework)
- [x] No tracked file's status changes in this checkout (`git status` stays clean)

### Human
- [ ] [REVIEW] The vendored framework subset that the stale ignore rule hid is tracked in git: `git status --short .agentic-framework/` in the main checkout lists no untracked load-bearing file, `bash scripts/check-framework-tracking-drift.sh` exits 0 with no dangling references, no secret is among the tracked files, and `.agentic-framework/bin/fw bvp --quadrant hv-lc` runs from a fresh clone.
      **Restated:** 2026-12-25, accepting V-20261224-d07c3255; was: [REVIEW] Run the one-time catch-up in the main checkout and review before committing.
      **Steps:**
      1. `cd /opt/termlink && git status --short .agentic-framework/ | head -50`
      2. Read that list — confirm nothing machine-local, host-specific or secret-bearing
      appears (host paths, tokens, per-machine config, `*.local.*`).
      3. `cd /opt/termlink && git add .agentic-framework/lib .agentic-framework/policy .agentic-framework/bin .agentic-framework/agents`
      4. `cd /opt/termlink && git commit -m "T-2819: track the vendored framework subset that the stale ignore rule hid"`
      5. `cd /opt/termlink && bash scripts/check-framework-tracking-drift.sh` → expect exit 0.
      **Expected:** step 5 reports no load-bearing drift and no dangling references, and
      `fw bvp --quadrant hv-lc` runs from a fresh worktree.
      **If not:** the check names what is still missing; re-run step 3 for that path.

## Verification

bash tests/gitignore-framework-scope-fixtures.sh
# NOT `... | wc -l | grep -qx 0` — that is the L-387 shape T-2818 detects, and the T-2818
# auditor caught it here while this very task was being written (active findings went
# 150 -> 151). Left as a note because it is the most convincing demonstration available
# that the check is load-bearing: it flagged its own author, one commit after shipping.
test -z "$(git status --porcelain .agentic-framework/)"

## Recommendation

**Recommendation:** GO

**Rationale:** all nine Agent ACs are ticked and the load-bearing one is proven in both
directions — the fixture shows a path under `lib/` is addable by a plain `git add` after
the change and was NOT before it. What remains is a one-time catch-up `git add` in the
main checkout, which is an operator action because only you can confirm that nothing
machine-local, host-specific or secret-bearing is in that list. That is a judgement about
this host's contents, not an evidence gap.

**Evidence:**
- The blanket `.agentic-framework` ignore is replaced by a contents-plus-re-include form;
  every currently-tracked top-level entry is re-included, so no tracked path became
  ignored, and `git status` stays clean in this checkout.
- `policy/` — the live casualty that motivated the task — is re-included; the framework's
  own `.context/`, `tests/`, `tools/`, `.git/` and the `__pycache__`/`*.pyc` patterns
  inside re-included subtrees remain ignored.
- The fixture is host-independent (scratch repo, no real framework), so it proves the
  rule rather than this machine's state.
- Correction worth your attention: the fixture suite initially FAILED after this change,
  asserting `.agentic-framework/tools/ollama-tool-loop.py` must be ignored. That
  assertion encoded a premise this task's own corpus work disproved — the file is exec'd
  by agents/termlink/termlink.sh:853 preferring the vendored copy, so ignoring it would
  ship a dangling exec target. The fixture was inverted with reasoning inline (978686900)
  and the suite is 27/0. It failed loudly in the direction of undoing a correct fix,
  which is the one shape of stale test that argues against itself.

## Decisions

### 2026-12-25 — accept the reviewer's restatement of the catch-up criterion (operator)
- **Asked (T-4074, decision 11 of 28):** A accept restatement V-20261224-d07c3255 and the two upstream host references as they are (`policy/review-backends.yaml:125` home path and login, `policy/designer-pin.yaml:30` LAN address); B accept, but stop tracking those two files (own task first); C leave open. Agent recommended A.
- **Operator, verbatim:** "A"
- **Chose:** A, applied by runme action 32. The two references are upstream AEF text; AEF is asked whether to remove them at the source (the LAN address is AEF T-5896; the home path is already gone upstream in be.121).
- **Review after the restatement (2026-12-25):** run-t-2819-960906f4a3 claude-code green, codex and antigravity not-evaluated; reassigned run run-t-2819-5f649e730a mistral-vibe green; opencode rate-limited with no ledger row. The close gate counted run 1 alone (1 evaluating vendor) and refused. Filed by AEF as T-5899 (cross-run vendor count, exclusion of a seat that voted, no row for a rate-limited seat). Operator, 2026-12-25 (verbatim): "b" — leave open until AEF's reviewer fixes (T-5883, T-5894, T-5899) reach us, then re-run the reviewer.

**Re-include the tracked subset, not everything.** Deleting the rule outright would surface
the framework's own `.context/`, `tests/` and `tools/` — not vendored here — as untracked
noise, and noise is what gets committed by accident. Enumerating the subset keeps the
signal.

**Enumerated from `git ls-files`, not from a guess.** The re-include list is exactly what is
already tracked plus `policy/`. That makes the change provably status-preserving for this
checkout: no tracked path can become ignored, so nothing can silently drop out of git.

**Rule here, files in main.** Splitting the fix is not a compromise, it is the correct
boundary: T-559 exists so a worktree session cannot reach into the parent checkout, and the
`git add` deserves a human reading the list first — which is precisely the review I could
not perform from here.

### 2026-08-22T10:16:52Z — status-update [task-update-agent]
- **Change:** owner: claude-code → human

## Updates

- 2026-12-25 (T-4074, decision 11 check) — evidence for the Human criterion "Run the one-time catch-up in the main checkout":
  1. `git status --short .agentic-framework/` lists 0 paths other than ignored (`!!`) caches (`__pycache__`, `.pytest_cache`), so nothing load-bearing is untracked.
  2. `git ls-files .agentic-framework/policy .agentic-framework/lib` → 437 tracked files; `policy/` was last committed by the be.99 re-vendor (87e740297, T-3911). The catch-up was done by the re-vendors that followed this task (be.95, be.99, be.101), which commit the vendored tree.
  3. `bash scripts/check-framework-tracking-drift.sh` → exit 0 (step 5's expected result).
  4. Not run: "`fw bvp --quadrant hv-lc` runs from a fresh worktree". Worktrees are banned by the operator (CLAUDE.md, 2026-09-24); the drift check (step 5) is the stand-in.

### 2026-09-25T00:09:54Z — audit-remediation [T-3104]
- **Action:** Added the missing ## Updates section flagged by fw audit's task-compliance check (arc-008 T-3104)
- **Context:** This file had dated status-update entries embedded under other headings but no Updates heading of its own
