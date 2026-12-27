---
id: T-2815
renumbered_from: T-2690  # T-2823 cross-branch collision
name: "Audit cron-drift slug uses worktree basename — blocks push, mitigation installs
  stray cron"
description: >
  audit.sh derives the expected /etc/cron.d unit name from basename(PROJECT_ROOT).
  In a
  git worktree that basename is the ephemeral worktree name, so the check FAILs on
  a cron
  that must never exist, and the pre-push hook blocks every worktree session. The
  printed
  mitigation ("Run: fw cron install") installs a duplicate cron set keyed to the ephemeral
  worktree path — which has already happened on this host.
status: started-work
workflow_type: build
horizon: now
owner: human
created: 2026-08-20
last_update: 2026-12-27T14:33:23Z
tags: [governance, framework-defect, cross-repo, cron, worktree]
bvp_scores_proposed:
  - ts: '2026-08-20T15:20:37Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 2
      D2: 3
      D3: 0
      D4: 4
      F-RECALL: 1
      F-ORCH: 0
    rationale: D1=2 (body:concern-ref); D2=3 (body:component-silent-failure); 
      D3=0 (no-signal); D4=4 (body:cross-machine); F-RECALL=1 
      (body:episodic-only); F-ORCH=0 (no-signal)
    rubric_sha: e4a00f38e801
  - ts: '2026-08-27T21:12:54Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 2
      D2: 4
      D3: 0
      D4: 4
      F-RECALL: 1
      F-ORCH: 0
    rationale: D1=2 (body:concern-ref); D2=4 (body:fw-audit-or-doctor); D3=0 
      (no-signal); D4=4 (body:cross-machine); F-RECALL=1 (body:episodic-only); 
      F-ORCH=0 (no-signal)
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
      (workflow:build); effort=8 (lines=198,acs=6)
    rubric_sha: e4a00f38e801
  - ts: '2026-09-27T21:34:06Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 3
      tier: 2
      effort: 8
    rationale: blast_radius=3 (2-file-refs-derived-T-3189); tier=2 
      (workflow:build); effort=8 (lines=205,acs=6)
    rubric_sha: e4a00f38e801
---

# T-2815: Audit cron-drift slug uses worktree basename

## Context

**Background / trigger:** 2026-08-20, a push from a worktree was blocked: the audit's cron-drift check named the expected cron unit after the worktree's folder, and its suggested `fw cron install` writes a stray `/etc/cron.d/agentic-audit-<worktree>` file.
**Problem / hypothesis:** the audit is not worktree-aware, so its FAIL blocks pushes, and its mitigation creates host cron files that run from a worktree.
**Goal:** root cause to file and line, the fix filed upstream, and the stray file's fate decided.
**Expected outcome:** AEF holds the fix, and the operator has decided what happens to the stray cron file.

The framework documents git worktrees as the isolation mechanism for parallel agent
sessions (and this project's background-job guidance *mandates* `EnterWorktree` before
any edit). But the audit's cron-drift check is not worktree-aware, and the pre-push hook
treats its FAIL as blocking.

`.agentic-framework/agents/audit/audit.sh:1364`:

```bash
_cron_slug=$(basename "$PROJECT_ROOT" | tr '[:upper:]' '[:lower:]' | sed 's/[^a-z0-9_-]/-/g')
_cron_target="$_cron_target_dir/agentic-audit-${_cron_slug}"
```

`.agentic-framework/bin/fw:1772` (`fw doctor`) carries the **identical** derivation. There
is **zero** occurrence of the string `worktree` anywhere in `audit.sh`.

In `/opt/termlink` the slug is `termlink` and `/etc/cron.d/agentic-audit-termlink` exists,
so the check passes. In the worktree `/opt/termlink/.claude/worktrees/t2687-pickup-failopen`
the slug becomes `t2687-pickup-failopen` and the check FAILs on
`/etc/cron.d/agentic-audit-t2687-pickup-failopen` — a per-worktree audit cron that should
never exist. Worktrees are ephemeral; installing crons keyed to them is always wrong.

### Severity: the mitigation is actively harmful, not merely unactionable

The FAIL prints `Run: fw cron install`. Following that advice installs a cron unit named
for the ephemeral worktree, whose every job `cd`s into a directory that will be deleted
when the worktree is cleaned up.

**This is not hypothetical — it already happened on this host.**
`/etc/cron.d/agentic-audit-agent-a1edeca4dc54e9ac7` contains 40+ jobs, several on a
`* * * * *` schedule, all pointing into a `.claude/worktrees/agent-a1edeca4dc54e9ac7`
directory of a *different* project (002-Claude-Partner-Network). Its framework-audit job
is failing every 30 minutes with `No such file or directory` on the `fw` binary path baked
into the generated crontab (four occurrences in the two hours before this task was filed:
00:30, 01:00, 01:30, 02:00 on 2026-08-20, tag `agentic-cron`).

That is the framework's own advice producing a permanently-failing scheduled job — a
Directive #2 (Reliability / no silent failures) violation caused by a Directive #2 check.

### Why the framework was blind (G-019)

The cron-drift check was built (T-1771) to catch "generated but not deployed". Its notion
of project identity is a *path basename*, which silently stops being the project identity
the moment the framework's own recommended isolation mechanism is used. Nothing tests the
check from a worktree, so the false positive has been latent since T-1771.

The correct identity source is the **main worktree** path
(`git rev-parse --path-format=absolute --git-common-dir` → strip `/.git`, or
`git worktree list --porcelain | head -1`), not `basename $PWD`.

## Scope note (cross-repo, G-062)

The defect lives in the AEF framework (`999-agentic-engineering-framework`), vendored here
under `.agentic-framework/`. Per G-062 the fix is filed to AEF via `framework:pickup`
rather than forked locally. **This task's deliverable is the filing plus the evidence**,
not a local patch — patching the vendored copy would fork it and the fix would be lost on
the next framework sync.

## Acceptance Criteria

### Agent
- [x] Root cause identified to file:line in both `audit.sh` and `bin/fw`
- [x] Confirmed zero worktree-awareness in `audit.sh`
- [x] Confirmed the harmful-mitigation claim with a live on-host example + syslog evidence
- [x] Filed to `framework:pickup` with reproduction, root cause, and suggested fix
- [x] Recorded the blocked-push consequence in the session handover

### Human
- [ ] [REVIEW] Decide whether to remove the stray `/etc/cron.d/agentic-audit-agent-a1edeca4dc54e9ac7`
      (40+ jobs pointing at another project's ephemeral worktree; the audit job has been
      failing every 30 min). It belongs to 002-Claude-Partner-Network, so removing it is a
      cross-project action this session must not take unilaterally.
      **Steps:**
      1. (Already answered — see the 2026-08-22 evidence below. The worktree
      EXISTS and most jobs in the file WORK, so do not `rm` the file.) 2. Decide with
      002-Claude-Partner-Network whether to repair line 51 — repoint
      `/root/.agentic-framework/bin/fw` at a real `fw` — or delete that single line.
      3. Confirm the repair: `journalctl -t agentic-cron --since "40 min ago" > /tmp/.ac; grep -c 'agentic-framework/bin/fw: No such file' /tmp/.ac` → expect 0.
      **Expected:** the half-hourly `bin/fw: No such file or directory` line stops appearing.
      **If not:** the path is still wrong; read line 51 of the cron file for its current value.

**2026-08-22 evidence — the premise of this AC was wrong, and acting on it would have caused
damage.** The AC assumed the worktree was gone and the file was "pure garbage" to be `rm`'d.
Measured from syslog, which answers it without crossing the project boundary (T-559 blocks
`ls` on that path):

- The failing line is **line 51 only**:
  `*/30 * * * * root cd "<worktree>" && PROJECT_ROOT="<worktree>" "/root/.agentic-framework/bin/fw" audit ... | logger -t agentic-cron`
- syslog carries `/root/.agentic-framework/bin/fw: No such file or directory` under the
  `agentic-cron` tag every 30 minutes — 10:30, 11:00, 11:30, 12:00. So the **right-hand side
  of the `&&` ran**, which means the **`cd` succeeded**, which means the **worktree still
  exists**. The real defect is the missing `fw` binary at `/root/.agentic-framework`, not a
  dead worktree.
- The file's other ~36 jobs emit nothing under `agentic-cron`. Since `cd` demonstrably
  succeeds, and a missing script would itself log "No such file", their silence means they
  run and produce no output — i.e. they are **working**.

**So `rm`-ing the file would break ~36 live jobs belonging to another project.** One line is
broken; the rest are load-bearing.

**Also: step 3 as originally written could not fail.** It grepped `-t agentic-cron` for
"No such file" and expected 0 — but these jobs are shaped `cd "X" && cmd 2>&1 | logger`, so
whenever `cd` fails the `&&` short-circuits and `logger` never runs. The check therefore
returns 0 both when the cron is healthy and when it is entirely dead, and cannot distinguish
them. Rewritten above to grep the specific binary-missing string, which is the signal that
actually separates the two states. (Same shape as the `-gt`/`-ge` defect in T-2826: a check
that reports success in both the working and the broken state.)
  **Reviewer escalation (V-20261224-763cc0c6, reviewer-judge-t-2815-r5-claude-code-d6e7a49db2e1:claude-code, rung rung-5-panel:claude-code):** Needs the operator: this is a cross-project direction call on live automation. (1) Tell the operator that 002 DOES have a main schedule, /etc/cron.d/agentic-audit-002-claude-partner-network (47 jobs); 34 of the stray file's 35 jobs are the same jobs, so they run twice, including n8n_approval_watcher.py every minute. (2) Ask again: leave the file, or ask 002 to retire it. (3) Correct the Found line in the 2026-12-25 decision and send 002 a corrected notice, since message 14a9a406 says "It is your only file in /etc/cron.d" and does not mention the failing line 51 or the duplicate runs. (4) If the ruling stays A, the operator should also restate the Expected clause, because the error still appears every 30 minutes and TermLink will not repair it.
  **Reviewer escalation (V-20261224-5fa36a70, reviewer-judge-t-2815-r5-antigravity-fc759b352e66:antigravity, rung rung-5-panel:antigravity):** Coordinate with 002-Claude-Partner-Network and record the operator decision on whether to repoint line 51 of `/etc/cron.d/agentic-audit-agent-a1edeca4dc54e9ac7` to a real `fw` binary or delete line 51 only (do not `rm` the whole file while its ~36 other jobs remain live, unless that worktree has since been retired). Apply the decided edit to `/etc/cron.d/agentic-audit-agent-a1edeca4dc54e9ac7` as root (e.g. via `/opt/termlink/runme.sh`), inspect line 51 (or confirm file removal if the worktree is retired), and run Step 3 (`journalctl -t agentic-cron --since "40 min ago" > /tmp/.ac; grep -c 'agentic-framework/bin/fw: No such file' /tmp/.ac`, expecting `0`), which this read-only seat could not execute. Note also that the criterion title still asks to "Decide whether to remove the stray `/etc/cron.d/agentic-audit-agent-a1edeca4dc54e9ac7`" although Step 1 and the 2026-08-22 evidence already superseded removing the whole file in favour of repairing or deleting line 51 alone.
  **Reviewer escalation (V-20261227-2320dd4d, reviewer-judge-t-2815-r5-claude-code-655391c80d15:claude-code, rung rung-5-panel:claude-code):** risk class sovereignty: Sovereignty: this is a project-direction call on another project's live automation. (1) Tell the operator that 002 has a main schedule, /etc/cron.d/agentic-audit-002-claude-partner-network (47 jobs), and that 34 of the 35 jobs in the stray file are the same jobs, so they start twice; the 35th is the failing audit on line 51. (2) Ask again: keep A (leave the file), or ask 002 to retire it. (3) Correct the Found line of the 2026-12-25 decision and send 002 a corrected notice; message 14a9a406 is still unanswered. (4) If A stands, restate the criterion without the Expected clause, because the error still appears every 30 minutes and TermLink will not repair it.

## Verification

# The defective derivation is present in both places (this is the bug, so it must match)
grep -q 'basename "$PROJECT_ROOT"' .agentic-framework/agents/audit/audit.sh
grep -q 'basename "$PROJECT_ROOT"' .agentic-framework/bin/fw
# audit.sh has no worktree awareness at all
test "$(grep -c worktree .agentic-framework/agents/audit/audit.sh)" = "0"

## Decisions

### 2026-12-27 — R2: fix it properly, long term (operator)
- **Found (corrects the 2026-12-25 Found line):** 002 DOES have a main schedule, `/etc/cron.d/agentic-audit-002-claude-partner-network` (47 jobs). After normalising the worktree path, 34 of the stray file's 35 jobs are identical to main-schedule jobs, and they call 002's production scripts by absolute path (`/opt/002-Claude-Partner-Network/bin/...`), so each runs twice: every minute (n8n approval watcher, onboarding ticker, two pollers), every 5 and 15 min (webhook emitter, Pen pollers, `dkim_watcher.sh`, Discourse dashboard publisher), daily (`send_cohort_report_daily.py`, `audit_orphan_classifier_events.py --apply`, ~20 audits). The 35th is a framework audit every 30 min from the worktree folder, which fails. Cause still live upstream: `cron_install_target` (be.122 `lib/cron-registry.sh:79`) names the file from `basename` of the project root, so an install from a worktree still creates a second file; T-4822 only rebased the job lines.
- **Operator, verbatim:** "we're doing something double which we don't and there's a good way to do it, so we work on doing it the right way, right? A long-term proper fix." then, on the three-part plan, "yes, go ahead".
- **Chose:** (1) file with AEF: name the deployed crontab after the main checkout (`cron_project_root`), never a worktree; (2) file with AEF: cron-orphans/doctor flags a deployed crontab rooted in a linked worktree of a live project; (3) ask 002's agent to remove its stray file; if no answer by 2026-12-29, a runme action removes it (backup to /root/, cron reload, verify 002's main file still holds all 34 jobs) and 002 is told.
- **Supersedes:** the 2026-12-25 ruling A (leave it to 002) for the removal path.
- **Filed (AEF msg 88b14f0b):** T-5987 (priority now): the crontab file name comes from the main checkout; T-5988: `fw doctor` flags a crontab rooted in a linked worktree of a live project, or duplicating another project's jobs.
- **Fallback date:** 2026-12-29 (kept here: `revisit_at` is refused on build tasks, T-5227).

### 2026-12-25 — the stray cron file is not TermLink's to remove (operator)
- **Found:** `/etc/cron.d/agentic-audit-agent-a1edeca4dc54e9ac7` (2026-08-04, 10.7 KB) still exists. Its jobs run from `/opt/002-Claude-Partner-Network/.claude/worktrees/agent-a1edeca4dc54e9ac7` (for example `dkim_watcher.sh` every 15 minutes), and 002 has no other file in `/etc/cron.d/`, so it may be that project's only schedule. Its directory is outside this project's boundary, so whether the worktree exists or which jobs fail was not checked.
- **Asked (T-4074, decision 10 of 28):** A not ours, leave it to project 002 and tell it; B remove it through runme (could switch off a working job of 002's); C leave open.
- **Operator, verbatim:** "A"
- **Chose:** A. The file is left in place; project 002 is told it is stray. TermLink's part (diagnosis, upstream report) is done.
- **Review (2026-12-25):** every reviewer seat refused its own quote of this entry (it quoted without the markdown bold) and escalated; filed by AEF as T-5894. Closing needs the operator's tick, or a re-review once T-5894 lands. Operator, 2026-12-25 (verbatim): "b" — leave open until AEF T-5894 lands, then re-run the reviewer. 2026-12-25: AEF reports T-5894 fixed on bleeding-edge; it reaches us with be.122, so re-run the reviewer after the re-vendor to be.122 or later.

**Filed upstream rather than patched locally.** The vendored `.agentic-framework/` tree is
a copy of another repo. A local patch would (a) fork the vendored copy, (b) be silently
reverted on the next framework sync, and (c) leave every other consumer project on this
host still blocked. G-062 routes cross-repo defects through `framework:pickup`.

**Did not bypass the gate to push.** `git push --no-verify` is a Tier 0 action requiring
human approval; the Autonomous Mode Boundaries rule explicitly withholds gate-bypass from
a broad "proceed as you see fit" directive. The branch stays unpushed, and the blocked push
is itself the clearest evidence of the defect's severity.

### 2026-08-22T10:20:17Z — status-update [task-update-agent]
- **Change:** owner: claude-code → human

## 2026-08-25 — duplicate-execution evidence (agent, T-2838 arc)

Found while triaging the `/approvals` queue by consequence. The open Human AC asks whether to
remove the "stray" entry. It is **not stray, and it is worse than stray** — it is a strict
duplicate that is double-executing live automation belonging to another project.

## Recommendation

**Recommendation:** remove `/etc/cron.d/agentic-audit-agent-a1edeca4dc54e9ac7`, after
confirming with the 002-Claude-Partner-Network owner. Evidence below. This is a host mutation
on another project's automation, so it is an operator action, not an agent one — no agent
touched it.

### Measured, not inferred

| file | job lines | distinct programs | `cd` target |
|---|---|---|---|
| `agentic-audit-002-claude-partner-network` (A) | 47 | 48 | `/opt/002-Claude-Partner-Network` |
| `agentic-audit-agent-a1edeca4dc54e9ac7` (B) | 35 | 36 | `.../.claude/worktrees/agent-a1edeca4dc54e9ac7` |

`comm -13 A B` — programs present only in B — is **empty**. B is a strict subset of A.

Both files invoke the **same absolute binaries** (`/opt/002-Claude-Partner-Network/bin/...`);
only the `cd` prefix differs. So these are not two variants running against two trees — they
are the same program, twice per tick.

### Blast radius

36 programs run twice. Four of them run twice **every minute**:

- `cohort_chat_arc_poll.sh`
- `cohort_onboarding_ticker.py`
- `cohort_pen_inbound_poll.sh`
- `n8n_approval_watcher.py` — fires approval `resume_url`s

and `send_cohort_report_daily.py` runs twice daily, sending a report to a named human.

An approval webhook and an outbound human-facing email are both in the duplicated set. This is
not merely wasted CPU.

### One deliberate exception

B's `fw audit` line carries `PROJECT_ROOT=".../worktrees/agent-a1edeca4dc54e9ac7"`, so that
single entry genuinely audits the worktree rather than the project root and is arguably
intentional. If the worktree audit is wanted, it should be re-registered under a project-scoped
slug rather than kept as a whole second crontab.

### Why this is T-2815 and not a new task

The filename slug is derived from the **worktree basename** (`agent-a1edeca4dc54e9ac7`) instead
of the project, which is exactly the drift this task was opened for. The duplicate exists
because a worktree-rooted install did not recognise it was the same project as the existing
project-rooted install. Same root cause as the T-2690 worktree-basename class.

### Ground truth for the state above

```
ls /etc/cron.d/agentic-audit-002-claude-partner-network /etc/cron.d/agentic-audit-agent-a1edeca4dc54e9ac7
test -d /opt/002-Claude-Partner-Network/.claude/worktrees/agent-a1edeca4dc54e9ac7   # exists: YES
test -d /opt/002-Claude-Partner-Network                                             # exists: YES
```

Both the worktree and the parent repo exist, so B is live and firing — not an orphan left by a
deleted worktree.

## Updates

### 2026-09-25T00:09:54Z — audit-remediation [T-3104]
- **Action:** Added the missing ## Updates section flagged by fw audit's task-compliance check (arc-008 T-3104)
- **Context:** This file had dated status-update entries embedded under other headings but no Updates heading of its own
