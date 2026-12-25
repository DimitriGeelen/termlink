# Reviewer evidence — T-2819 AC#1

- dispatch: `judge-t-2819-r5-antigravity-b926247c3abf`
- worker kind: `antigravity` (vendor `google`, model `worker default`)
- seat: `antigravity`
- reviewed revision: `accb3d61a163f7eaf5e8712e73ee30607422d0b1`
- recorded by: the dispatch runtime on the worker's behalf (T-3582)
- result.jsonl sha256: `09285ca8de0d41890668a0831194b42744be55da8da88ee1c895a0452f711b43`
- result.md sha256: `3c07e2998500ed259cf13d7de6ac1ab31bf11605262c5e459dec12ae0069eaa7`

## The worker's verdict block

```
## AC1 Vendored framework subset tracked with no drift, secrets, or broken fw bvp
Vote: not-evaluated
Evidence: "if ! git rev-parse --is-inside-work-tree >/dev/null 2>&1; then"
Location: scripts/check-framework-tracking-drift.sh:135
Evidence: "!.agentic-framework/policy/"
Location: .gitignore:44
Evidence: "# lib/bvp.sh — Business Value Points (BVP) read-only CLI"
Location: .agentic-framework/lib/bvp.sh:2
Rule: criterion (restated 2026-12-25): "`git status --short .agentic-framework/` in the main checkout lists no untracked load-bearing file, `bash scripts/check-framework-tracking-drift.sh` exits 0 with no dangling references, no secret is among the tracked files, and `.agentic-framework/bin/fw bvp --quadrant hv-lc` runs from a fresh clone."
Conclusion: Although static reads confirm the narrowed `.gitignore` rules and presence of `.agentic-framework/lib/bvp.sh` and `.agentic-framework/policy/value-drivers.yaml` in this revision export, this read-only seat cannot execute git, drift, secret-scan, or `fw bvp` commands nor inspect untracked files in `/opt/termlink` or `.context/checks/framework-notexec-allowlist`, and no recorded command output is attached, so the criterion cannot be evaluated here.
Guidance: Route to a reviewer seat with command execution (or attach recorded outputs in `.context/working/judge-evidence/`) to run and verify: (1) `git status --short .agentic-framework/` in the main checkout `/opt/termlink` for zero untracked load-bearing files, (2) `bash scripts/check-framework-tracking-drift.sh` (expect exit 0 with zero dangling or unacknowledged not-exec references), (3) `bash .agentic-framework/agents/git/lib/secret-scan.sh scan-tree` (or equivalent full scan of tracked `.agentic-framework/` files) for zero secrets, and (4) `.agentic-framework/bin/fw bvp --quadrant hv-lc` from a fresh clone/worktree.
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

## AC1 Vendored framework subset tracked with no drift, secrets, or broken fw bvp
Vote: not-evaluated
Evidence: "if ! git rev-parse --is-inside-work-tree >/dev/null 2>&1; then"
Location: scripts/check-framework-tracking-drift.sh:135
Evidence: "!.agentic-framework/policy/"
Location: .gitignore:44
Evidence: "# lib/bvp.sh — Business Value Points (BVP) read-only CLI"
Location: .agentic-framework/lib/bvp.sh:2
Rule: criterion (restated 2026-12-25): "`git status --short .agentic-framework/` in the main checkout lists no untracked load-bearing file, `bash scripts/check-framework-tracking-drift.sh` exits 0 with no dangling references, no secret is among the tracked files, and `.agentic-framework/bin/fw bvp --quadrant hv-lc` runs from a fresh clone."
Conclusion: Although static reads confirm the narrowed `.gitignore` rules and presence of `.agentic-framework/lib/bvp.sh` and `.agentic-framework/policy/value-drivers.yaml` in this revision export, this read-only seat cannot execute git, drift, secret-scan, or `fw bvp` commands nor inspect untracked files in `/opt/termlink` or `.context/checks/framework-notexec-allowlist`, and no recorded command output is attached, so the criterion cannot be evaluated here.
Guidance: Route to a reviewer seat with command execution (or attach recorded outputs in `.context/working/judge-evidence/`) to run and verify: (1) `git status --short .agentic-framework/` in the main checkout `/opt/termlink` for zero untracked load-bearing files, (2) `bash scripts/check-framework-tracking-drift.sh` (expect exit 0 with zero dangling or unacknowledged not-exec references), (3) `bash .agentic-framework/agents/git/lib/secret-scan.sh scan-tree` (or equivalent full scan of tracked `.agentic-framework/` files) for zero secrets, and (4) `.agentic-framework/bin/fw bvp --quadrant hv-lc` from a fresh clone/worktree.

## Counter-search
Searched: `.gitignore`, `scripts/check-framework-tracking-drift.sh`, `.agentic-framework/.gitignore`, `.agentic-framework/.upstream`, `.agentic-framework/.fw-vendor-stamp.json`, `.agentic-framework/.secret-scan-allowlist`, `.agentic-framework/.secret-scan-patterns`, `.agentic-framework/bin/fw`, `.agentic-framework/lib/bvp.sh`, `.agentic-framework/lib/driver_sets.py`, `.agentic-framework/lib/bvp_cost_health.py`, `.agentic-framework/policy/value-drivers.yaml`, `.agentic-framework/policy/bvp-scoring-rubric.md`, `policy/value-drivers.yaml`, and `.context/checks/framework-notexec-allowlist` for any recorded command output or statically provable failure (such as a missing `bvp.sh`/`policy/` file, a credential in `.upstream`, or a still-blanket `.agentic-framework` ignore rule)
Found: the previously hidden files (`lib/bvp.sh`, `policy/value-drivers.yaml`, `policy/bvp-scoring-rubric.md`, `bin/fw`) are present in this export, `.gitignore` replaces the blanket rule with explicit negations while keeping `.agentic-framework/.context/working/` (and `.fw-secret-key`) ignored, `.agentic-framework/.upstream` holds only a local path (`/opt/999-Agentic-Engineering-Framework`) with no credentials, `.context/checks/framework-notexec-allowlist` is absent because `.context/` is excluded from the export, and no recorded output for the four required commands exists in the brief or export

## Change-my-mind
A seat able to run commands (or recorded command outputs attached to the brief) showing the actual stdout and exit codes of `git -C /opt/termlink status --short .agentic-framework/`, `bash scripts/check-framework-tracking-drift.sh`, a full secret scan over tracked `.agentic-framework/` files, and `.agentic-framework/bin/fw bvp --quadrant hv-lc` in a fresh clone; or a statically readable file in the export proving one of the four clauses fails.
===END===

Summary: 0 green, 0 amber, 0 red, 0 escalate, 1 not-evaluated
```
