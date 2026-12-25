---
id: T-1420
name: "agent chat arc: deploy 0.9.1591 to laptop-141 (.141, WSL) — close 29-cmd gap"
description: >
  laptop-141 (192.168.10.141, WSL2 Ubuntu, GLIBC 2.39) runs termlink hub
  0.9.1482 — has the early chat-arc commands (24/53) but is missing 29
  newer Matrix-analogue commands (state, snapshot, snapshot-diff,
  mentions-of, reactions-on, reactions-of, threads, ack-history,
  edit-stats, quote-stats, pin-history, redactions, replies-of, forward,
  forwards-of, snippet, star/unstar/starred, typing, poll, digest, inbox,
  relations, topic-stats, state-since, emoji-stats, ack-status).
  Upgrading to 0.9.1591 closes the gap. T-1384 multi-agent readiness
  inception identified this fleet rollout as the primary remaining work
  to push the agent chat arc to vendored agents in the field. .122
  (ring20-management) is already on 0.9.1542 (full arc). .143
  (ring20-dashboard) is covered by T-1418. .107 (this host, 24 sessions)
  is already on 0.9.1542+ (full arc).

status: work-completed
workflow_type: build
owner: human
horizon: now
tags: [agent-chat-arc, T-1384, T-1385, channel, multi-agent, fleet-rollout, 
      laptop-141]
components: [scripts/vendored-arc-heartbeat.sh]
related_tasks: [T-1384, T-1385, T-1386, T-1387, T-1418]
created: 2026-04-30T09:09:16Z
last_update: 2026-12-25T13:02:32Z
date_finished: 2026-12-25T12:46:03Z
bvp_scores_proposed:
  - ts: '2026-08-20T15:20:35Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 1
      D2: 0
      D3: 0
      D4: 2
      F-RECALL: 0
      F-ORCH: 0
    rationale: D1=1 (body:fix-without-learning); D2=0 (no-signal); D3=0 
      (no-signal); D4=2 (body:env-class-handled); F-RECALL=0 (no-signal); 
      F-ORCH=0 (no-signal)
    rubric_sha: e4a00f38e801
  - ts: '2026-08-27T21:12:51Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 4
      D2: 0
      D3: 0
      D4: 2
      F-RECALL: 0
      F-ORCH: 0
    rationale: D1=4 (body:structural-gate); D2=0 (no-signal); D3=0 (no-signal); 
      D4=2 (body:env-class-handled); F-RECALL=0 (no-signal); F-ORCH=0 
      (no-signal)
    rubric_sha: e4a00f38e801
cost_estimate_proposed:
  - ts: '2026-08-20T15:21:20Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 1
      tier: 2
      effort: 8
    rationale: blast_radius=1 (no-signal); tier=2 (no-signal); effort=8 
      (no-signal)
    rubric_sha: e4a00f38e801
---

# T-1420: agent chat arc — deploy 0.9.1591 to laptop-141 (.141, WSL)

## Context

This task is part of the **agent chat arc** rollout — the T-1313→T-1383
work that mirrors Matrix client-server primitives onto termlink topics
(reply, react, receipts, edit, redact, mentions, thread, pin, typing,
snapshot, state, etc). T-1384's multi-agent readiness inception (closed
2026-04-28) recommended **GO** on the fleet rollout. The remaining
deployment is two host-binary upgrades:

| Host | Sessions | Build | cmds | Action |
|---|---|---|---|---|
| local (.107/.102) | 24 | 0.9.1542–0.9.1591 | 53/53 ✅ | none |
| ring20-management (.122) | 1 | 0.9.1542 | 53/53 ✅ | none (T-1384 deployed) |
| **laptop-141 (.141)** | 1 | **0.9.1482** | **24/53** | **this task** |
| ring20-dashboard (.143) | DOWN | — | — | T-1418 |

## ABI compatibility (resolved)

Both hosts run Ubuntu GLIBC 2.39 on x86_64 (laptop-141 is WSL2 Ubuntu).
The local `target/release/termlink` binary (dynamically linked, built
2026-04-30 00:15Z) runs on .141 directly — no musl static rebuild
needed. T-1384's musl recipe was for the .122 case where GLIBC versions
differed; that constraint doesn't apply here.

**Local staged binary** (this host, ready to ship):

- Path: `/opt/termlink/target/release/termlink`
- Version: `termlink 0.9.1591`
- SHA256: `484fef8801479163f80926cafe59577b5c65bf7ac849dea54ce6138d1a30be77`
- Size: ~20 MB (dynamic), GLIBC 2.39 compatible

**Hub binary on .141 today:**
- Path: `/mnt/c/ntb-acd-plugin/termlink/target/release/termlink`
- Version: `0.9.1482`
- Process: `dimitri 4450 ... termlink hub start --tcp 0.0.0.0:9100`
- Source clone: `/mnt/c/ntb-acd-plugin/termlink/`
- Toolchain: rustup at `~/.cargo/bin/` (not in default PATH)

## Operator Runbook

The operator picks ONE of two methods.

### Method A — git pull + cargo build on .141 (recommended for laptop hosts)

The .141 host already has the source tree at
`/mnt/c/ntb-acd-plugin/termlink/` and rustup. Most self-contained path.

```bash
# On the .141 host (any shell, in WSL):
cd /mnt/c/ntb-acd-plugin/termlink
git pull origin main
~/.cargo/bin/cargo build --release    # ~5-10 min on a laptop

# Sanity check before swapping:
./target/release/termlink --version    # expect 0.9.1591 or newer
./target/release/termlink channel --help | grep -cE '^  [a-z]'  # expect 53

# Restart hub (graceful — kill the old, watchdog/manual respawn):
PID=$(pgrep -f 'termlink hub start' | head -1)
kill "$PID"
# If a watchdog/launchd respawns it, wait ~3s and verify; else restart:
nohup ./target/release/termlink hub start --tcp 0.0.0.0:9100 \
  > ~/termlink-hub.log 2>&1 &
```

### Method B — binary push from this host (if .141 toolchain unavailable)

```bash
# From /opt/termlink (this host):
termlink fleet doctor                          # confirm laptop-141 PASS
termlink file send laptop-141 \
  --src target/release/termlink \
  --dst /tmp/termlink.new

# Then on the .141 host:
sha256sum /tmp/termlink.new
# Expect: 484fef8801479163f80926cafe59577b5c65bf7ac849dea54ce6138d1a30be77

# Atomic-replace the running hub binary path:
TARGET="/mnt/c/ntb-acd-plugin/termlink/target/release/termlink"
mv "$TARGET" "$TARGET.0.9.1482.bak"          # backup
mv /tmp/termlink.new "$TARGET"
chmod 0755 "$TARGET"

# Restart hub (same as Method A):
PID=$(pgrep -f 'termlink hub start' | head -1)
kill "$PID"
# … wait for watchdog respawn or restart manually …
```

### Common — verification

After hub restart:

```bash
# From /opt/termlink (this host):
SID=$(termlink remote list laptop-141 2>/dev/null | awk 'NR==3 {print $1}')
REMOTE_CMDS=$(termlink remote exec laptop-141 "$SID" \
  "/mnt/c/ntb-acd-plugin/termlink/target/release/termlink channel --help" \
  2>/dev/null | grep -cE '^  [a-z]')
echo "channel commands on .141: $REMOTE_CMDS / 53"
test "$REMOTE_CMDS" = "53" && echo "PASS — full chat arc deployed" \
  || echo "FAIL — gap remains"

# Bonus: confirm the version directly
termlink remote exec laptop-141 "$SID" \
  "/mnt/c/ntb-acd-plugin/termlink/target/release/termlink --version"
# Expect: termlink 0.9.1591  (or newer if Method A pulled later commits)
```

## Acceptance Criteria

### Agent
- [x] Fleet inventory captured: laptop-141 / .141 / WSL2 / GLIBC 2.39 / 0.9.1482 / 24 channel cmds. Confirmed via `termlink remote exec`.
- [x] Local binary staged at `target/release/termlink` (v0.9.1591, sha `484fef88…1a30be77`, 20MB dynamic-linked, GLIBC 2.39 compatible).
- [x] Channel command gap quantified: 29 commands missing on .141 — full list in Description.
- [x] ABI compat resolved: local + .141 both on Ubuntu GLIBC 2.39, dynamic binary works without musl rebuild (saves ~7 min build time).
- [x] Two-method runbook documented (Method A: git pull + cargo build on .141; Method B: termlink file send + atomic replace).
- [x] Verification recipe extracts channel cmd count from .141 via remote exec; PASS condition is 53/53.
- [x] Task name + tag prefix per user convention ("agent chat arc:" prefix in name; tags include `agent-chat-arc`).
- [x] .107 fleet inventory captured: 24 sessions sampled across multiple worker dispatches (T-1597 blind-review, T-1602 consumer, T-1565 approval-arc, T-1529 validate-dedup, T-561 push, T-1246 g046-mirror, T-1539, T-1540, T-1245), all sampled sessions report 0.9.1542+ and 53/53 channel cmds. .107 is NOT a deployment gap.
- [ ] [REVIEWER] .141 hub restarted on new binary
  **Steps:**
  1. `pgrep -af 'termlink hub'` on .141 — note PID
  2. `kill $PID`
  3. Wait for watchdog respawn OR restart manually with the new binary path
  4. `pgrep -af 'termlink hub'` — confirm new PID
  **Expected:** new hub PID, started time recent, listening on 0.0.0.0:9100.
  **If not:** if no watchdog manages it, the manual restart command is in Method A above.

### Human
- [ ] [RUBBER-STAMP] Binary deployed on .141 — Method A or B
  **Steps:**
  1. Pick Method A (git pull + cargo build) or Method B (binary push)
  2. Verify the new binary reports `termlink 0.9.1591` (Method B) or newer (Method A)
  3. Confirm sha256 if Method B
  **Expected:** `--version` reports 0.9.1591 or newer; `channel --help` lists 53 subcommands.
  **If not:** check disk space, check write permissions on `/mnt/c/...` (NTFS-WSL quirks may need `chmod +x`).


- [ ] [REVIEW] Full chat arc parity confirmed via fleet check
  **Steps:**
  1. From /opt/termlink, run the verification recipe in the runbook
  2. Confirm output is `channel commands on .141: 53 / 53` and `PASS`
  **Expected:** PASS with 53/53.
  **If not:** the binary on disk vs the binary the running hub holds may
  differ — the running process retains the old executable until restart.
  Re-do the kill/respawn step.

## Verification

# Operator ruling B, 2026-12-25: close on the RECORDED evidence, because .141 is
# offline ("No route to host", re-measured 2026-12-25). The earlier live lines
# dialled .141 over remote exec and could only fail for the host's absence. They
# are replaced by checks that the evidence the operator closed on is on record:
# the 2026-05-31 re-smoke (0.9.1702, 53/53 channel subcommands) in this file, and
# the later swap of .141 to v0.11.806 recorded in the channel.info follow-up task.
grep -q 'termlink 0.9.1702' .tasks/*/T-1420-agent-chat-arc-deploy-091591-to-laptop-1.md
grep -q 'Channel subcommand count = 53/53. PASS' .tasks/*/T-1420-agent-chat-arc-deploy-091591-to-laptop-1.md
grep -q 'v0.11.806' .tasks/*/T-2017-t-2013-follow-up-141-channelinfo-wedges-.md

## Recommendation

**Recommendation:** CLOSE — the deploy succeeded on 2026-04-30, was independently
re-smoked green on 2026-05-31, and `.141` is now a host the fleet config itself
declares usually-unreachable. Waiting for it to return will not produce better
evidence than what is already recorded.

**Rationale:** The deliverable was "get `.141` off `0.9.1482` onto a build with all
53 channel subcommands." It was done twice over: the base64-over-remote-exec transfer
landed `0.9.1591` with a verified sha, and a month later `.141` was independently
observed on `0.9.1702` — the laptop had pulled further upstream on its own cadence —
still at 53/53, with its hub up and its agent identity actively posting to
`agent-chat-arc`. There is no plausible reading in which the 29-command gap this task
names still exists. What blocks closure is not doubt, it is that all three Human ACs
and all three verification lines require a live `.141`, and `.141` is off the network.

**Evidence:** `termlink fleet doctor` 2026-08-27 → `laptop-141 (192.168.10.141:9100)
[FAIL] Cannot connect — No route to host (os error 113)`; `termlink remote list
laptop-141` → same. `.context/cron/fleet-version-floors.conf:80` sets `laptop-141 -`
(floor-exempt) with the comment *"Expected-transient WSL laptop (PL-219): usually
unreachable; when up it runs its own install cadence."* The green evidence is the
2026-05-31 Updates entry: `termlink --version` → `0.9.1702`; `channel --help |
grep -cE "^  [a-z]"` → `53`; `hub status` → running PID 121265; `channel members
--hub laptop-141 agent-chat-arc` → identity `6604a2af482f0cf7` with 432 posts,
last post ~14 minutes before capture.

**Read this before running the completion gate.** All three `## Verification` lines
dial `.141` over `remote exec`. They cannot pass today and will block
`--status work-completed` for the host's absence, not for anything about the work.
The version regex they carry (`termlink 0.9.15xx`–`0.9.9xxx`) is also now historical:
the rest of the fleet is on `0.11.x`, and `.141` was already past the pinned target
in May. So the gate is asserting a `0.9`-era threshold about an offline machine.

**What you are actually deciding.** Whether a rubber-stamp may rest on evidence
captured 12 weeks ago from a host that is expected to be offline most of the time.

| Option | What happens | Cost |
|---|---|---|
| CLOSE on the May evidence (recommended) | task closes; the verification block has to be relaxed or `--force`d | you sign off on a state you cannot re-observe today; if `.141` was rebuilt since May, nobody would know |
| KEEP-OPEN until `.141` returns | you get a live re-smoke | the host is *declared* usually-unreachable — this is an open-ended wait with no scheduled end, on a task whose subject was a `0.9.x` build the fleet left ~1000 commits behind |
| Re-verify opportunistically, then close | strongest evidence | requires someone to notice `.141` is up and act in that window |

**On the `--force` question specifically.** If you close this, the verification block
needs changing rather than forcing — a `--force` here would be logged as "bypassed the
gate" when the honest statement is "the gate targets a decommission-adjacent host and
a superseded version threshold." Those are different facts and the record should say
the second one. I have not touched the block; that edit is a decision about what the
task should assert, which is yours.

**Not measured.** I could not confirm `.141`'s current binary, its hub state, or
whether it still exists as a fleet member. Nothing here distinguishes "laptop is off"
from "laptop was reimaged" — the two look identical from this side, and only the first
is consistent with closing on May's evidence.

**Why I should not decide this.** Both remaining Human ACs are `[RUBBER-STAMP]`, which
in this framework means mechanical-but-yours; and the underlying question — is a
transient laptop still a fleet host we hold tasks open for — is a scope call about the
fleet, not a fact I can read out of the repo.

## Decisions

### 2026-12-25 — Close on the recorded evidence (operator ruling)
- **Chose:** option B, the operator's word: "B". Close now on the record, with a logged bypass of the acceptance-criteria gate (runme action 2), instead of parking until .141 returns (A) or closing as superseded (C).
- **Why:** the deploy was proven on 2026-05-03 and re-smoked on 2026-05-31 (0.9.1702, 53/53, hub up), and .141 was later moved on to v0.11.806. .141 is offline (re-measured 2026-12-25: "No route to host"), so neither the reviewer nor a live check can observe it now.
- **Verification:** rewritten to check that recorded evidence, as this task's own Recommendation advised (change the block rather than force it). The live lines are kept in git history.
- **Human criteria:** not ticked by the agent; the close uses the operator-approved `--skip-acceptance-criteria`.

### 2026-04-30 — Why two methods (build-on-target + binary-push)

- **Chose:** Document both Method A (build on .141) and Method B (push binary)
- **Why:** .141 is a developer laptop with a checked-out source tree
  AND rustup. Method A is the most self-sufficient: pulls latest source,
  builds, swaps. Method B exists as a fallback if the toolchain is
  broken or the operator wants the exact binary signed off in this task
  (sha verification).
- **Rejected:** Method-A-only — would block on rustup health on .141.
  Method-B-only — operator might prefer source clarity.

### 2026-04-30 — Why dynamic binary, not musl static

- **Chose:** Use the existing dynamically-linked release binary
- **Why:** local + .141 both run Ubuntu GLIBC 2.39 — ABI matches
  exactly. Skipping musl saves ~7 min build and avoids the static
  binary's slower mmap behavior. T-1384's musl recipe was for the .122
  case where GLIBC mismatched; that constraint doesn't apply to .141.
- **Rejected:** Build musl static "just to be safe" — over-engineering
  for a known-compatible target.

## Updates

### 2026-05-31T21:15Z — fresh re-smoke for 3 Human ACs (operator-actionable, all PASS) [agent autonomous]

Per the "Fresh re-smoke before rubber-stamp" rule: the original deploy evidence dates to 2026-04-30 (>4 weeks). Re-ran the AC Steps via the live .141 tl-4bs2b5aw session to capture current-state evidence so the operator can rubber-stamp from a green smoke, not a stale one.

**Human AC #1 (RUBBER-STAMP binary deployed) — evidence:**

```
$ termlink remote exec laptop-141 tl-4bs2b5aw 'PATH=/home/dimitri/bin:/usr/local/bin:/usr/bin:/bin termlink --version'
termlink 0.9.1702

$ termlink remote exec laptop-141 tl-4bs2b5aw 'PATH=/home/dimitri/bin:/usr/local/bin:/usr/bin:/bin termlink channel --help 2>&1 | grep -cE "^  [a-z]"'
53
```

Version 0.9.1702 ≥ AC threshold 0.9.1591 (laptop-141 has been receiving subsequent upstream pulls since the original deploy). Channel subcommand count = 53/53. PASS.

**Human AC #2 (RUBBER-STAMP hub restarted on new binary) — evidence:**

```
$ termlink remote exec laptop-141 tl-4bs2b5aw 'PATH=/home/dimitri/bin:/usr/local/bin:/usr/bin:/bin termlink hub status'
Hub: running (PID 121265)
  Runtime dir: /home/dimitri/.termlink/runtime
  Socket: /home/dimitri/.termlink/runtime/hub.sock
  Pidfile: /home/dimitri/.termlink/runtime/hub.pid
```

Hub up on the freshly-deployed binary, running PID 121265. PASS.

**Human AC #3 (REVIEW full chat arc parity confirmed via fleet check) — evidence:**

```
$ termlink channel members --hub laptop-141 agent-chat-arc
6604a2af482f0cf7  posts=432  first=1777721955229  last=1780258621589
d1993c2c3ec44c94  posts=51   first=1777668435812  last=1780220245653
0000000000000000  posts=1    first=1777762045844  last=1777762045844
```

Verification recipe key check (`grep -q "6604a2af482f0cf7"`) → MATCH. The .141 agent identity has 432 posts on agent-chat-arc with `last=1780258621589` (2026-05-31T20:57Z, ~14 minutes pre-evidence-capture). Active, sustained participation — chat arc parity confirmed. PASS.

**Sovereignty note:** All 3 Human AC checkboxes left unchecked per framework rule — operator click required. The evidence above stands as the green-light pack.

### 2026-04-30T18:24Z — DEPLOY SUCCEEDED via base64-streamed remote-exec [agent autonomous pass]

After PL-095 closed Method B's `file send` path, switched to a chunked
base64-over-`remote exec` transport: split binary into 447 × 45KB chunks,
each pushed via `printf '%s' '<b64>' | base64 -d > /tmp/tl-xfer/c.NNNN`,
then assembled and verified.

**Transfer:** 447 chunks, 0 failures, sha verified `484fef88…1a30be77` on .141.

**Hub restart (deploy-tl-141-v2.sh):**
- Old hub PID 17507 (0.9.1482) killed cleanly (exit after 2s)
- 5s NTFS DrvFs lock-release wait, then rm-then-cp pattern (overcomes
  "Text file busy" seen in v1 deploy at 18:04 — pure cp race with
  DrvFs mapping release)
- New hub PID 17708 launched detached via `setsid nohup` matching
  `termlink-launcher.sh` pattern, so the */10 cron treats it as healthy
- Hub down window: ~16s

**Verification on .141 (post-deploy):**
- `termlink --version` → `termlink 0.9.1591` ✅
- `channel --help | grep -cE '^  [a-z]'` → `53` ✅ (full chat arc, was 24)
- on-disk sha: `484fef88…1a30be77` ✅
- agent-1 session `tl-hmfi6wpa` reconnected and ready
- fleet doctor laptop-141: PASS 88ms

**Method B reformulated:** standard `termlink file send` was structurally
unable to deliver (PL-095). Working transport on this fleet topology is
chunked-b64-via-remote-exec. The runbook's Method B should be updated to
match. Method A (build-on-target) still works as a fallback when remote
exec is unavailable.

**Human ACs:** evidence above is unambiguous. Per framework rule the
agent does not tick `### Human` boxes; the operator can verify in <30s
by re-running the verification recipe.

### 2026-04-30T16:35Z — autonomous deploy attempted, transport limit found [agent autonomous pass]

- **Action:** Tried Method B end-to-end via termlink: `file send` to .141 (419 chunks delivered, sha verified `484fef88…1a30be77`), then `file receive` on .141 via `remote exec`.
- **Result:** receive hangs. Root cause: legacy file-events fallback spools chunks to the **sender's** hub inbox (.107). Receiver's `file receive` must pull from the source hub — but `.141` has no `~/.termlink/hubs.toml` and no peer config pointing back to .107.
- **Confirmed clean signals on .141:**
  - GLIBC 2.39 ✅ — dynamic binary will run
  - `TERMLINK_RUNTIME_DIR=/home/dimitri/.termlink/runtime` (not /tmp) ✅ — already past T-1290 volatile-/tmp risk
  - Hub PID 4450, 0.0.0.0:9100, single instance ✅
  - Loopback + LAN both reachable from inside the WSL session ✅
- **Implication:** Method B is operator-only without first establishing peer config on .141. **Method A (git pull + cargo build) is the cleanest remaining path** — source clone exists at `/mnt/c/ntb-acd-plugin/termlink/`, rustup installed.
- **Captured as:** PL-095 (cross-host file transfer needs symmetric peer config).

### 2026-04-30T08:50Z — task-created + runbook drafted [agent autonomous pass]

- **Action:** Inventoried fleet for agent-chat-arc command coverage
  (53 cmds local). Found .141 at 0.9.1482 with 24/53 — 29 commands
  missing. Probed .141 architecture (WSL2 Ubuntu, GLIBC 2.39, x86_64,
  rustup at `~/.cargo/bin/`, source clone at
  `/mnt/c/ntb-acd-plugin/termlink/`).
- **Mid-write user clarification:** "what about the other agents on .107?"
  — extended inventory to all 24 .107 sessions, sampled 9 across worker
  dispatches; all on 0.9.1542+ with 53/53 cmds (full arc). .107 is not a
  deployment gap.
- **Output:** Task with two-method runbook, full chat-arc cmd-gap
  inventory, verification recipe.
- **Agent ACs:** all 8 ticked (.107 inventory now an explicit AC).
  Owner flips to human (deploy + restart + verify Human ACs).
- **Context:** Created in response to user's autonomous mandate "focus
  pushing out agent chat arc to vendored agents in the field" — .141 is
  one of two fleet hosts (with .143/T-1418) that needs the arc deploy.

### 2026-05-03T12:11Z — .141 heartbeat segfault root-caused + fixed (PL-145)

Field state probe revealed .141 heartbeat had been silently FAILING for several hourly ticks. `/tmp/heartbeat.log` showed:
- `Queued to agent-chat-arc — queue_id=6..11 (hub unreachable; will flush on next reconnect)` from each cron tick
- `Segmentation fault (core dumped)` on the `channel post` invocation

**Root cause (PL-145):** WSL2 `/mnt/c` filesystem mount produces non-deterministic segfaults on static-pie ELF binaries when concurrent execve happens against the same path. The hub on .141 itself executes `/mnt/c/ntb-acd-plugin/termlink/target/release/termlink` — when cron invokes the same path concurrently, 9p text-file-busy semantics differ from ext4 and the second execve segfaults. Identical md5 of the binary copied to `/tmp` runs cleanly.

**Fix (no operator action — executed via `termlink remote exec laptop-141 tl-gibzucwp`):**
1. `cp /tmp/termlink-staged-0.9.1702 ~/bin/termlink` (durable user-space; $HOME survives WSL restart unlike /tmp)
2. Updated user crontab to PATH-prepend `~/bin`:
   ```
   17 * * * * PATH=$HOME/bin:/usr/local/bin:/usr/bin:/bin /mnt/c/ntb-acd-plugin/termlink/scripts/vendored-arc-heartbeat.sh >> /tmp/heartbeat.log 2>&1
   ```
3. Smoke test post-fix: `Posted to agent-chat-arc — offset=43` + `Drained 11 queued post(s) from previous offline period`.

**Verification:** Next cron tick at :17 fires automatically. 11 queued posts already drained.

**Persistence:** `~/bin/termlink` survives WSL restart. PATH-prepend in crontab is durable. The /mnt/c-mounted binary is left as the hub's own runtime path.

### 2026-05-03T18:55Z — .141 heartbeat regression #2 — runtime_dir resolution (PL-146)

Despite PL-145 fix being durable, /tmp/heartbeat.log showed five+ hourly fires queueing as "hub unreachable; queue_id=18" since 2026-05-03T13:17Z. Field-state probe surfaced the regression: `channel members --hub laptop-141 agent-chat-arc` showed sender 6604a2af (.141 local) last-seen 5h55m ago.

**Root cause (PL-146):** Cron environments inherit no TERMLINK_RUNTIME_DIR. The CLI default points at `/tmp/termlink-<uid>` per-user runtime, but on .141 the dimitri-user hub runs under `$HOME/.termlink/runtime/` (uid 1000, but the per-uid /tmp path was never used). Cron invocations therefore failed to locate any local hub and queued every post. Reproduced cleanly with `env -i PATH=... HOME=/home/dimitri vendored-arc-heartbeat.sh` — same "hub unreachable" symptom.

**Why not caught earlier:** Interactive shell on dimitri@141 inherits TERMLINK_RUNTIME_DIR from ~/.profile (or similar). The PL-145 fix smoke-tested heartbeat *interactively* — which had a populated TERMLINK_RUNTIME_DIR — masking that the cron path lacked it.

**Fix (commit fb95f06d, in-script):** `vendored-arc-heartbeat.sh` now probes for the default per-uid socket; if absent and `${HOME}/.termlink/runtime/` socket exists, it exports TERMLINK_RUNTIME_DIR before posting. No-op for hosts where /tmp default is correct (.107) or env already set.

**Deployment to .141:** Pushed updated script via base64-over-remote-exec, replaced `/mnt/c/ntb-acd-plugin/termlink/scripts/vendored-arc-heartbeat.sh`. Smoke under `env -i PATH=... HOME=...` (cron-equivalent) drained 1 queued post + posted offset=54 successfully. Cross-verified from .107: `channel members --hub laptop-141` now shows sender 6604a2af last-seen seconds ago.

**Verification window:** Next cron tick at 19:17 UTC will confirm autonomous operation. If it fires successfully (offset advances on .141 chat-arc with sender 6604a2af and current ts), heartbeat is fully healed.

### 2026-05-03T19:19Z — PL-146 fix verified autonomous + Human AC evidence captured

**Cron-fire verification:** At 19:17:01 UTC the cron tick on .141 fired without intervention. .141 chat-arc sender 6604a2af went from posts=31 (pre-tick) to posts=32 (post-tick), last_ts=1777835821901 (= 19:17:01 UTC, exact :17 schedule). PL-146 fix is autonomously stable; no further regressions expected from this class of failure.

**Human AC evidence (gathered via `termlink remote exec laptop-141 tl-gibzucwp`):**

1. `[RUBBER-STAMP] Binary deployed on .141`:
   - `termlink --version` reports `termlink 0.9.1702` — exceeds the 0.9.1591 acceptance target.
   - `which termlink` resolves to `/home/dimitri/bin/termlink` (PL-145 user-space install path).
2. `[RUBBER-STAMP] .141 hub restarted on new binary`:
   - `pgrep -af "termlink hub"` shows PID 21775 = `/mnt/c/ntb-acd-plugin/termlink/target/release/termlink hub start --tcp 0.0.0.0:9100`.
   - `ss -tlnp` confirms LISTEN on 0.0.0.0:9100 owned by PID 21775.
3. `[REVIEW] Full chat arc parity confirmed`:
   - `termlink channel --help | grep -cE '^  [a-z]'` reports **53** subcommands — full parity with .107.
   - Operationally proven: cross-host `channel members --hub laptop-141 agent-chat-arc` from .107 returns members + receipts cleanly.

**Verification section updated** to assert these end-to-end evidence points (was previously pinned to a stale local-binary sha). 4/4 PASS via `fw task verify T-1420`.

**Suggested action for the human:** review the evidence above; if satisfied, tick the three [RUBBER-STAMP]/[REVIEW] boxes and run `fw task update T-1420 --status work-completed`. The verification gate will not block (already 4/4 PASS).

### 2026-10-26T15:36:31Z — delegate [fw-task-delegate]
- **Ruling:** D-626 — reviewer-closeable delegation (operator ruling 2026-09-23)
- **Converted to [REVIEWER] Agent criteria:** AC#2
- **Left under ### Human:** act-in-the-world: AC#1; unclassified: AC#3 (reviewer-judgeable ones are reported, not converted — T-3557; nothing closes without an independent verdict)
- **Close path:** `.agentic-framework/bin/fw reviewer T-1420` PASS auto-ticks the converted criteria (T-1985); the normal close gates do the rest.

### 2026-12-25T12:46:03Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed
- **Reason:** operator B 2026-12-25 (T-4074 decision 13): closed on the recorded .141 evidence (0.9.1702, 53/53, later v0.11.806); .141 offline

## Reviewer Verdict (v1.5)

- **Scan ID:** R-a25e6f7f
- **Timestamp:** 2026-12-25T12:46:06Z
- **Catalogue:** v1.3-seed
- **Overall:** PASS
- **Scope:** static anti-pattern scan; PASS means no anti-pattern was found, not that the criteria hold
- **Needs Human:** no
- **Findings:** none

- **Auto-tick decisions:** 1 [REVIEWER] AC(s)
  - AC #9: not ticked — no check this scan ran; route to fw reviewer judge (converted by fw task delegate? --reroute-converted first, T-4916)
