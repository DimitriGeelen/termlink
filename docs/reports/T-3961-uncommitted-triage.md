# T-3961 — Uncommitted changes: per-path triage

arc-008 finding F-C1-022, "Uncommitted changes present". Measured 2026-12-13 with the audit's own
session-state filter (`.agentic-framework/agents/audit/audit.sh` ~6213): **142 real dirty paths** (632 in all;
the rest are under the filter: `.context/audits/`, focus, session, budget status and so on).

Separately, **531 tracked files match a `.gitignore` rule** (`git ls-files -ci --exclude-standard`):
398 `.context/locks/*.lock`, 129 under `.context/working/`, 2 `.playwright-mcp`, `.claude/settings.local.json`.
An ignore rule has no effect on a tracked file, so these show as modified for ever.

Dispositions: **commit** (a durable record), **ignore** (runtime state; add a rule), **untrack**
(`git rm --cached`: the file stays on disk, git stops following it, as `.gitignore` already says),
**ask** (needs the operator).

## Done already

| Path | Disposition | Why |
|---|---|---|
| `.context/secrets/` (`review-dispatch.key`) | ignore — **applied** | a private key, untracked and unignored: one `git add -A` from being committed |

## Proposed — commit (durable records nobody commits)

| Paths | Count | Why |
|---|---|---|
| `.context/episodic/T-3886,3891,3892,3894,3895,3903,4079.yaml` | 7 | episodic memory of closed tasks, re-enriched after close |
| `.context/project/decisions.yaml` | 1 | +371 lines of captured decisions |
| `.context/project/message-canary.jsonl` | 1 | the T-3361 canary's run ledger |
| `.tasks/.id-highwater`, `.tasks/.id-ledger.jsonl` | 2 | task id allocation; losing them risks id collisions |
| `.context/upgrade-template-stamp.json`, `.context/project/enforcement-baseline.sha256` | 2 | written by `fw upgrade` / hook wiring; the next upgrade compares against them |
| `.context/handovers/*.discard-manifest.yaml` | 57 | handover companions; committed historically (3511babf3) |
| `.context/handovers/S-2026-1120-1032.md` | 1 | a handover never committed |
| `.context/runs/T-3211-R*` | 14 | dispatch logs, prompts and handbacks of a recorded run |
| `docs/reports/T-33*/T-3426* *.raw, *.rc` | 17 | external consult outputs the reports cite |
| `docs/reports/T-3655-focus-anchor-survey.md`, `docs/reports/T-3335-design-review/brief-local.md` | 2 | report files never added |
| `docs/reports/T-3477-container-isolation-workers.md` | 1 | +27 lines recording your park decision for T-3477 (DEFER, revisit 2026-11-04) |
| `.context/triage/answers.jsonl`, `.context/bus/results/T-3355/`, `T-3356/` | 3 | triage answers and two bus results |
| `.tasks/active/*.md` (last_update stamps) | 2 | task files touched by `fw task update` after the commit |

## Proposed — ignore (runtime state)

| Path | Why |
|---|---|
| `.context/runme/` | `fw runme` scripts and logs; CLAUDE.md: "Keep `.context/runme/` gitignored" |
| `target-t3505/` | a 1 GB cargo target dir from T-3505, same class as `/target/` |
| `.context/pickup/.id-allocation.lock` | a lock file |
| `.context/dispatch-results/` (310 files), `.context/costs/` | worker dispatch output and cost samples, regenerated |
| `invocation-audit.jsonl` (root) | a per-invocation log written at the project root |
| `.context/sidecar/{receipts,receipts-sent,awaiting-ack,direct-ack,refusals,adapter2-replies}.jsonl`, `orphan-acks.json`, `outbox/` | sidecar runtime ledgers; the directory's own `.gitignore` (AEF-managed, T-3725) lists the rest of the runtime state but not these, so this is also a report to AEF |

## Proposed — untrack (already ignored by `.gitignore`, still tracked)

| Paths | Count | Why |
|---|---|---|
| `.context/locks/*.lock` | 398 | `.gitignore` line 114 `.context/locks/` |
| `.context/working/*` tracked files | 129 | `.gitignore` line 160 `.context/working/*` (and lines 95-106 naming the counters one by one) |
| `.playwright-mcp/*` | 2 | ignored |

## Ask the operator

| Path | Question |
|---|---|
| `VERSION` | Modified to `0.12.256` (committed: `0.12.175`). Both are the pre-T-3774 `major.minor.N` form, and `fw release` is meant to be its only writer (T-3821). Something else is writing it. Restore the committed value, or leave it for the release task? |
| `.claude/settings.local.json` | Tracked and ignored at once. The local edit adds `TERMLINK_AGENT_ID` (runme action 8 writes it), two MCP permissions and `Bash(sed *)`. Untrack it (it is per-machine by name), or keep it tracked? |
| `CLAUDE.md.prevendor` (104K, 2026-11-02), `codex.md` (empty, 2026-10-03) | Leftovers of a re-vendor and an external review. Ignore, commit, or have you delete them? |
| `scripts/rail-post.sh` (2026-10-22) | Untracked; its header says agent-send.sh and three others source it, but no tracked script does. The rail moved into the framework (AEF T-2913). Commit as history, or ignore? |
| `.context/inbox.yaml` | The framework inbox file, untracked. Commit or ignore? |
