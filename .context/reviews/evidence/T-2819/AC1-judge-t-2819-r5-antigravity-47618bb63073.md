# Reviewer evidence — T-2819 AC#1

- dispatch: `judge-t-2819-r5-antigravity-47618bb63073`
- worker kind: `antigravity` (vendor `google`, model `worker default`)
- seat: `antigravity`
- reviewed revision: `ae291234f56c145f5ae69965d3f08de9e5218e53`
- recorded by: the dispatch runtime on the worker's behalf (T-3582)
- result.jsonl sha256: `e6cf1a96ceb5e02a6893bf83d8af535b42e1a1e3c086ea9906db73f6e62a9180`
- result.md sha256: `5c485cf5af334c934527955426a41be2728e7d08d68adfb9ac474b5d16a37ad5`

## The worker's verdict block

```
## AC1 Vendored framework subset tracked in git and drift-free
Vote: not-evaluated
Evidence: "#   A. UNTRACKED  — a file is on disk but absent from git. Visible only in the checkout"
Location: scripts/check-framework-tracking-drift.sh:35
Evidence: "if ! git rev-parse --is-inside-work-tree >/dev/null 2>&1; then"
Location: scripts/check-framework-tracking-drift.sh:135
Evidence: ".agentic-framework/*"
Location: .gitignore:39
Rule: criterion: "`git status --short .agentic-framework/` in the main checkout lists no untracked load-bearing file, `bash scripts/check-framework-tracking-drift.sh` exits 0 with no dangling references, no secret is among the tracked files, and `.agentic-framework/bin/fw bvp --quadrant hv-lc` runs from a fresh clone."
Conclusion: This read-only seat has only a static revision export without `.context/`, no shell command execution, no access to `/opt/termlink`, and no directory-listing or tree-search tools to locate T-2819's task file or scan all tracked files, so none of the four required live-checkout or runtime checks can be verified here.
Guidance: Assign to a command-capable reviewer with access to the main checkout `/opt/termlink` and a fresh clone (or attach verbatim recorded outputs to the brief) to run: (1) `git -C /opt/termlink status --short .agentic-framework/` confirming no untracked load-bearing files, (2) `bash scripts/check-framework-tracking-drift.sh` confirming exit 0 and zero dangling references, (3) `bash .agentic-framework/agents/git/lib/secret-scan.sh scan-tree` (plus `git ls-files .agentic-framework/` review) confirming no tracked secret, and (4) `.agentic-framework/bin/fw bvp --quadrant hv-lc` in a fresh clone of revision `ae291234f56c145f5ae69965d3f08de9e5218e53`.
```

## The worker's full output (result.md)

```
===VERDICT===
format: verdict/1
task: T-2819
reviewer: antigravity
round: 1
vote: not-evaluated
failed: [1]

## AC1 Vendored framework subset tracked in git and drift-free
Vote: not-evaluated
Evidence: "#   A. UNTRACKED  — a file is on disk but absent from git. Visible only in the checkout"
Location: scripts/check-framework-tracking-drift.sh:35
Evidence: "if ! git rev-parse --is-inside-work-tree >/dev/null 2>&1; then"
Location: scripts/check-framework-tracking-drift.sh:135
Evidence: ".agentic-framework/*"
Location: .gitignore:39
Rule: criterion: "`git status --short .agentic-framework/` in the main checkout lists no untracked load-bearing file, `bash scripts/check-framework-tracking-drift.sh` exits 0 with no dangling references, no secret is among the tracked files, and `.agentic-framework/bin/fw bvp --quadrant hv-lc` runs from a fresh clone."
Conclusion: This read-only seat has only a static revision export without `.context/`, no shell command execution, no access to `/opt/termlink`, and no directory-listing or tree-search tools to locate T-2819's task file or scan all tracked files, so none of the four required live-checkout or runtime checks can be verified here.
Guidance: Assign to a command-capable reviewer with access to the main checkout `/opt/termlink` and a fresh clone (or attach verbatim recorded outputs to the brief) to run: (1) `git -C /opt/termlink status --short .agentic-framework/` confirming no untracked load-bearing files, (2) `bash scripts/check-framework-tracking-drift.sh` confirming exit 0 and zero dangling references, (3) `bash .agentic-framework/agents/git/lib/secret-scan.sh scan-tree` (plus `git ls-files .agentic-framework/` review) confirming no tracked secret, and (4) `.agentic-framework/bin/fw bvp --quadrant hv-lc` in a fresh clone of revision `ae291234f56c145f5ae69965d3f08de9e5218e53`.

## Counter-search
Searched: .gitignore, .agentic-framework/.gitignore, .agentic-framework/.fw-vendor-stamp.json, .agentic-framework/bin/fw, .agentic-framework/lib/bvp.sh, .agentic-framework/lib/driver_sets.py, .agentic-framework/policy/value-drivers.yaml, .agentic-framework/policy/bvp-scoring-rubric.md, .agentic-framework/policy/designer-pin.yaml, policy/value-drivers.yaml, .vendor-divergence.yaml, docs/operations/guard-layer-and-canaries.md, scripts/check-framework-tracking-drift.sh, .agentic-framework/agents/git/lib/secret-scan.sh, .agentic-framework/.context/working/.fw-secret-key, .context/checks/framework-notexec-allowlist, and candidate .tasks/active/T-2819-*.md paths for static proof or recorded command outputs
Found: static configuration is consistent with the work (.gitignore:39-73 narrows .agentic-framework/* with ! negations while keeping .agentic-framework/.context/working/ and bytecode ignored; .agentic-framework/.context/working/.fw-secret-key is absent in the export; bin/fw, lib/bvp.sh, policy/value-drivers.yaml, and policy/bvp-scoring-rubric.md are present; .vendor-divergence.yaml:1578-1592 records T-2819 recovery), but .context/checks/framework-notexec-allowlist is absent from the export, T-2819's exact task filename could not be enumerated without list_dir/find_by_name, and no recorded output for any of the four required commands was found

## Change-my-mind
A command-capable evaluation (or verbatim recorded outputs readable in the export) showing the outputs and exit codes of `git -C /opt/termlink status --short .agentic-framework/`, `bash scripts/check-framework-tracking-drift.sh`, `bash .agentic-framework/agents/git/lib/secret-scan.sh scan-tree` over tracked `.agentic-framework/` files, and `.agentic-framework/bin/fw bvp --quadrant hv-lc` in a fresh clone of `ae291234f56c145f5ae69965d3f08de9e5218e53`.
===END===

Summary: 0 green, 0 amber, 0 red, 0 escalate, 1 not-evaluated
```
