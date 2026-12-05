---
id: T-3903
name: "Mail posted to a .107-local dm: topic addressed to a peer on another hub is
  accepted and never read (Pen to ring20, 2026-11-29, 5 days unseen)"
description: >
  Inception: Mail posted to a .107-local dm: topic addressed to a peer on another
  hub is accepted and never read (Pen to ring20, 2026-11-29, 5 days unseen)

status: work-completed
workflow_type: inception
owner: human
horizon: null
tags: []
components: []
related_tasks: []
waiting_on: agent
revisit_at: 2026-12-11
created: 2026-12-04T21:11:37Z
last_update: 2026-12-05T00:04:17Z
date_finished: 2026-12-05T00:04:17Z
# revisit_at: YYYY-MM-DD          # T-1451: set on DEFER decisions to enable G-053 daily revisit scan
# revisit_evidence_needed:        # T-1451: one-line description of what evidence makes the revisit actionable
# ── Inception scoring exception (T-2186 Slice 2 / T-2188). See 050-Inceptions.md §Scoring Exception. ──
target_blast_radius: 5            # int 0..9. Anticipated component count of the build work this inception would authorise on GO.
                                  # Substitutes for the absent components: list in the F8 cost formula (040). Required.
                                  # Guide: 0=docs only, 1=single file, 3=small subsystem (S), 5=cross-subsystem (M), 7=multi-arc (L), 9=framework-wide (XL).
voi_score: 0.8                    # float 0..1. (T-3903: 3 real silent losses on 2026-12-04, one URGENT operator request; the answer decides hub vs sender vs sweep for arc-011, shared with AEF T-5544) Value of Information — expected value of resolving this question,
                                  # independent of build cost. Higher when answer affects many tasks or unblocks a strategic decision. Required.
                                  # T-3172: deliberately EMPTY — set a considered value. 0.5 (and 0.3/0.4) score 2, the same as "not assessed".
bvp_scores_proposed:
  - ts: '2026-12-04T21:50:00Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 4
      D2: 4
      D3: 4
      D4: 4
      F-RECALL: 4
    rationale: D1=4 (no-signal); D2=4 (no-signal); D3=4 (no-signal); D4=4 
      (no-signal); F-RECALL=4 (no-signal)
    rubric_sha: e4a00f38e801
---

# T-3903: Mail posted to a .107-local dm: topic addressed to a peer on another hub is accepted and never read (Pen to ring20, 2026-11-29, 5 days unseen)

## Problem Statement

<!-- What problem are we exploring? For whom? Why now? -->
A post to a dm:/inbox topic on a hub where the addressee has no reader is accepted and never read, with no signal to the sender. Cases found 2026-12-04 by the T-3618 unacted-mail sweep: (1) Pen to proxmox-ring20-management, URGENT Streichliste down, 5 days unseen (relayed T-3902); (2) 150-skills-manager to AEF, framework bug report, 13 days (forwarded T-3904); (3) our own 2026-10-28 reply to 150 on a .107 dm topic, never seen; plus 150's inbox on .107 holding unread nudges. Later the same day: (4) our answers to 150-skills-manager#T-449 (777deb86 and the fixes follow-up) went by `fw sidecar send --to 150-skills-manager` with no --hub, which resolved "project address on this hub" = inbox:cacc73ea32b121dd/150-skills-manager on .107, which 150 never reads; (5) ring20's 29.11 answer to Pen (session 17115074) never reached us or, evidently, Pen. Cost of (5): an URGENT false alarm relayed to the operator as a 5-day outage (learning recorded under T-3902).
**Linked:** AEF T-5544 (2026-12-04, msg 98ee0b54) covers the receiver side: which identity dm:3bba15e681b3a078 is, why AEF's inbox/alerts never list that rail, making mail to any identity it answers for surface or bounce. This task covers the hub/send side. Agreed to exchange findings so the fix lands once, in the right place. AEF T-5548 (2026-12-04, msg 4df01117) takes path B (addressing.py numbered-id local guess: resolve properly or refuse with a hint); it wants our IW-2 answer so it can check for a reader instead of only refusing.

## Assumptions

<!-- Key assumptions to test. Register with: fw assumption add "Statement" --task T-XXX -->

## Open Questions

- **IW-1: Exactly which send paths produced today's five losses, and what topic did each land on?** (dm: topics via `termlink agent contact` / `channel dm`; `fw sidecar send` resolving "project address on this hub"; anything else.)
  confidence: 2
  disposition: answered
  rationale: two paths, same shape (guess the local hub, post, report success). A: `termlink agent contact` falls back to the local hub when the recipient has no LIVE presence (agent.rs:1310-1327, stderr note only): cases 1-3. B: `fw sidecar send --to NNN-name` with no peer-directory entry resolves "project address on this hub" (addressing.py:462-463): case 4 (150 learned only at 21:15Z). Case 5 untraced. Details: docs/reports/T-3903-unread-mail-on-wrong-hub.md Spike 1.
- **IW-2: At send time, can the sender tell whether the addressee has a reader for that topic on that hub?** (candidates: inbox consumer list (P-12 / T-3700), agent-presence / listeners, the peer directory that resolved ring20 to hub 22c19fed.)
  confidence: 3
  disposition: answered
  rationale: measured on .107. Hub activity counters cannot (the unanswered dm rails show 848K and 165K fetches; any fetch counts). `inbox.consumers` (T-3700) can, but only where the reader proves itself: inbox:…/claude-termlink shows `proven` with key_fp; project inboxes read by the Python sidecar show `(unnamed) claimed`, identical to an unread inbox someone peeked at. No equivalent for dm:*. After the send, receipts are correct. Report Spike 2.
- **IW-3: What should a post with no reader do: refuse, redirect to the addressee's home hub, or accept and warn, then report undelivered after a deadline?**
  confidence: 2
  disposition: answered
  rationale: three layers: (1) never guess the local hub: refuse with the fix named (would have stopped all five cases); (2) for inbox:*, check `inbox.consumers` for a proven reader before saying delivered; (3) no receipt by the deadline is surfaced to the sender, and the nudge does not reuse the unread route. No silent redirect (another guess). Report IW-3.
- **IW-4: Which part belongs to TermLink (hub/CLI, this repo) and which to AEF (vendored `fw sidecar send`, its sweep; AEF T-5544)?**
  confidence: 2
  disposition: answered
  rationale: TermLink: `agent contact`/`channel dm` no-presence fallback becomes a refusal (agent.rs:1310-1327) plus a doc note that dm: rails are host-keyed, not a project mail route. AEF: T-5548 (numbered-id guess), T-5544 (receiver side), and proposed: Python sidecar names/proves itself on reads, send-time `inbox.consumers` check, nudge on another route. Table in report IW-4; sent to AEF.

<!-- T-2190 (T-2186 Slice 4): every IW-N question must be disposed before
     --status work-completed. Disposition gate (agents/task-create/update-task.sh
     check_disposition_gate) refuses on under-disposed inceptions.

     Per-question shape:

       - **IW-1: <question text>**
         confidence: 0-3      (your confidence in your current answer; 0=guess, 3=verified)
         disposition: answered | deferred | dissolved
         rationale: <one-line evidence — file:line, decision id, dialogue ref>

     Never bare yes/no — the gate refuses bare checkboxes. See 050-Inceptions.md
     §Disposition Gate. Bypass: --skip-disposition-gate "rationale" (direct) or
     FW_SKIP_DISPOSITION_GATE=1 (env-var, T-1890 producer/consumer parity).
-->

## Exploration Plan

<!-- How will we validate assumptions? Spikes, prototypes, research? Time-box each. -->

## Technical Constraints

<!-- What platform, browser, network, or hardware constraints apply?
     For web apps: HTTPS requirements, browser API restrictions, CORS, device support.
     For hardware APIs (mic, camera, GPS, Bluetooth): access requirements, permissions model.
     For infrastructure: network topology, firewall rules, latency bounds.
     Fill this BEFORE building. Discovering constraints after implementation wastes sessions. -->

## Scope Fence

<!-- What's IN scope for this exploration? What's explicitly OUT? -->

## Acceptance Criteria

### Agent
<!-- @auto-tick-on-decide -->
- [x] Problem statement validated
<!-- @auto-tick-on-decide -->
- [x] Assumptions tested
<!-- @auto-tick-on-decide -->
- [x] Recommendation written with rationale

### Human
<!-- @auto-tick-on-decide -->
- [x] [REVIEW] Review exploration findings and approve go/no-go decision
  **Steps:**
  1. Run: `fw task review T-XXX` (opens Watchtower with recommendation, assumptions, research artifacts)
  2. Review the Agent Recommendation section and go/no-go criteria evaluation
  3. Record decision via the Watchtower form or the command shown alongside the QR code
  **Expected:** Decision recorded, task completed
  **If not:** Ask agent for clarification on specific findings

## Go/No-Go Criteria

<!-- Fill these BEFORE writing the recommendation. The placeholder detector will block review/decide if left empty. -->
**GO if:**
- Root cause identified with bounded fix path
- Fix is scoped, testable, and reversible

**NO-GO if:**
- Problem requires fundamental redesign or unbounded scope
- Fix cost exceeds benefit given current evidence

## Verification

grep -q '### Spike 2 (IW-2)' docs/reports/T-3903-unread-mail-on-wrong-hub.md
test -n "$(ls .tasks/active/T-3908-*.md .tasks/completed/T-3908-*.md 2>/dev/null)"

# Shell commands that MUST pass before work-completed. One per line.
# Lines starting with # are comments (skipped). Empty lines ignored.
# For inception tasks, verification is often not needed (decisions, not code).
#
# Toolchain hint (L-291): if a GO decision will mean editing *.vbproj/*.csproj/*.xaml,
# *.go, Cargo.toml, tsconfig.json, or pom.xml in the build task, plan to add the
# matching build command (dotnet build / go build / cargo check / tsc --noEmit /
# mvn compile) to that build task's ## Verification — P-011 only runs what you write.

## Recommendation

**Recommendation:** GO

**Rationale:** Root cause found and bounded (docs/reports/T-3903-unread-mail-on-wrong-hub.md). Five messages were lost on 2026-12-04 by two send paths that share one flaw: when they cannot find where the recipient lives they guess the local hub, post, and report success. TermLink's own share is one of the two: `termlink agent contact` / `channel dm` falls back to the local hub when the recipient has no LIVE presence (agent.rs:1310-1327), with a stderr note only. The other (`fw sidecar send` numbered-id guess) is AEF's and is filed there as T-5548; the receiver side is AEF T-5544.

**GO authorises one TermLink build task:** in `agent contact` / `channel dm`, a recipient with no LIVE presence and no explicit `--hub` is REFUSED with the fix named (pass `--hub <home hub>`, or use the sidecar route), instead of posted to the local hub. An explicit `--hub` (including the local one) keeps working, so a deliberate local post is still possible. Unit tests for refuse / explicit-hub / live-presence; a doc note that `dm:` rails are keyed by the host-shared fingerprint and are not a mail route between projects. This changes a behaviour that "works" today (the post succeeds), which is why it needs this decision: what it removes is a success message for mail nobody reads.

**Not in this GO (proposed to AEF, their decision):** Python sidecar names/proves itself on hub reads; send-time `inbox.consumers` check; nudge on a different route; undelivered surfaced to the sender.

**Evidence:** Spike 1 (send paths, code), Spike 2 (hub signals measured on .107: activity counters useless, `inbox.consumers` trustworthy only for proving readers). Fits GO criteria: root cause identified, fix scoped, testable, reversible (one branch in one function).

**Evidence:**

<!-- Add evidence bullets as exploration progresses (file paths,
     commit hashes, test results). The filing-time recommendation
     can be revised before fw inception decide. -->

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

**Decision**: GO

**Rationale**: Root cause found and bounded (docs/reports/T-3903-unread-mail-on-wrong-hub.md). Five messages were lost on 2026-12-04 by two send paths that share one flaw: when they cannot find where the recipient lives they guess the local hub, post, and report success. TermLink's own share is one of the two: `termlink agent contact` / `channel dm` falls back to the local hub when the recipient has no LIVE presence (agent.rs:1310-1327), with a stderr note only. The other (`fw sidecar send` numbered-id guess) is AEF's and is filed there as T-5548; the receiver side is AEF T-5544.

**Date**: 2026-12-04T23:36:57Z

## Updates

<!-- Auto-populated by git mining at task completion.
     Manual entries optional during execution. -->

### 2026-12-04T21:49:59Z — status-update [task-update-agent]
- **Change:** status: captured → started-work

### 2026-12-04T23:36:57Z — inception-decision [inception-workflow]
- **Action:** Recorded inception decision
- **Decision:** GO
- **Rationale:** Root cause found and bounded (docs/reports/T-3903-unread-mail-on-wrong-hub.md). Five messages were lost on 2026-12-04 by two send paths that share one flaw: when they cannot find where the recipient lives they guess the local hub, post, and report success. TermLink's own share is one of the two: `termlink agent contact` / `channel dm` falls back to the local hub when the recipient has no LIVE presence (agent.rs:1310-1327), with a stderr note only. The other (`fw sidecar send` numbered-id guess) is AEF's and is filed there as T-5548; the receiver side is AEF T-5544.

### 2026-12-05T00:04:17Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed
- **Reason:** T-4535 sweep: decision recorded, closing

## Reviewer Verdict (v1.5)

- **Scan ID:** R-72ba0e6a
- **Timestamp:** 2026-12-05T00:04:19Z
- **Catalogue:** v1.3-seed
- **Overall:** CONCERN
- **Scope:** static anti-pattern scan; PASS means no anti-pattern was found, not that the criteria hold
- **Needs Human:** no
- **Findings:** 1

**Verification-level findings:**

  1. **disposition-incomplete** (partial, heuristic) @ ## Open Questions: IW-3
     - evidence: `IW-3 disposition='answered' but rationale has no evidence citation (T-NNNN, file:line, docs/reports/, G-/L-/D-id, dialogue-log, or commit hash)`

## Recommendation Verdict (v1.0)

- **Scan ID:** RC-cd503a8d
- **Timestamp:** 2026-12-05T00:04:19Z
- **Overall:** CONTRADICTED
- **Claims:** 3

| Claim | Type | Status |
|-------|------|--------|
| `inbox.consumers` | module | ✗ fail — symbol not found in lib/ agents/ bin/ |
| `T-5548` | task | ✗ fail — no task file in .tasks/{active,completed}/ |
| `T-5544` | task | ✗ fail — no task file in .tasks/{active,completed}/ |
