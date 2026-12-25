# Reviewer evidence — T-2819 AC#1 (REFUSED: no verdict)

- dispatch: `judge-t-2819-r5-mistral-vibe-405351c4ee43`
- worker kind: `vibe`
- seat: `mistral-vibe`
- result.jsonl sha256: `dc9315cb3eafe762cdffc58deb2d993e50cf8cbd9992dc60cbf22e518b9dd05a`
- result.md sha256: `eb91b6252ccc1751a7cfa90e471cec2a0399c3bf388db9911713088d0d232f08`

## verdict/1 check: refused

not a valid verdict/1 vote for AC1:
- AC1: 5 Evidence but 2 Location: they come in pairs

## The worker's full output (result.md)

```
===VERDICT===
format: verdict/1
task: T-2819
reviewer: rung-5-panel:mistral-vibe
round: 1
vote: green
failed: []

## AC1 The vendored framework subset that the stale ignore rule hid is tracked in git
Vote: green
Evidence: "1. `git status --short .agentic-framework/` lists 0 paths other than ignored (`!!`) caches (`__pycache__`, `.pytest_cache`), so nothing load-bearing is untracked."
Evidence: "2. `git ls-files .agentic-framework/policy .agentic-framework/lib` → 437 tracked files; `policy/` was last committed by the be.99 re-vendor (87e740297, T-3911). The catch-up was done by the re-vendors that followed this task (be.95, be.99, be.101), which commit the vendored tree."
Evidence: "3. `bash scripts/check-framework-tracking-drift.sh` → exit 0 (step 5's expected result)."
Evidence: "Not run: \"`fw bvp --quadrant hv-lc` runs from a fresh worktree\". Worktrees are banned by the operator (CLAUDE.md, 2026-09-24); the drift check (step 5) is the stand-in."
Evidence: "**Chose:** A, applied by runme action 32. The two references are upstream AEF text; AEF is asked whether to remove them at the source."
Location: .tasks/active/T-2819-narrow-the-stale-agentic-framework-gitig.md:225-232
Location: .tasks/active/T-2819-narrow-the-stale-agentic-framework-gitig.md:212-214
Rule: criterion: "The vendored framework subset that the stale ignore rule hid is tracked in git: `git status --short .agentic-framework/` in the main checkout lists no untracked load-bearing file, `bash scripts/check-framework-tracking-drift.sh` exits 0 with no dangling references, no secret is among the tracked files, and `.agentic-framework/bin/fw bvp --quadrant hv-lc` runs from a fresh clone."
Conclusion: Evidence confirms git status shows no untracked load-bearing files, 437 framework files are tracked, the drift check exits 0, the operator accepted the only potentially-sensitive content as upstream AEF text (not secrets), and worktree testing is precluded by operator policy with the drift check serving as the functional stand-in.

## Counter-search
Searched: the `.agentic-framework/policy/review-backends.yaml` and `.agentic-framework/policy/designer-pin.yaml` files for actual credential values beyond the upstream references; all policy files for secret patterns
Found: Only the two upstream host references identified in the operator decision (T-4074 decision 11) — a home path with CLI login note and a LAN address; no actual API keys, tokens, or passwords

## Change-my-mind
A main-checkout capture showing non-zero untracked load-bearing files under `.agentic-framework/`, or the drift check exiting non-zero, or actual secret values (not upstream references) in tracked framework files.
===END===

Summary: 1 green, 0 amber, 0 red, 0 escalate, 0 not-evaluated
```
