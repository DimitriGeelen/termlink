---
id: T-3896
name: "Answer 150-skills-manager T-449: local-hub hubs.toml entry fails with network;
  chat_arc_broadcast hardcodes /opt/termlink/scripts; doctor mislabels ssh-tunnel
  profiles as local hub"
description: >
  Forwarded by AEF msg eeef9e6b (150 msg 24392705), termlink-mcp 0.12.13+332 on .122;
  acknowledged 2026-12-04 (20a21f48)

status: work-completed
workflow_type: inception
owner: agent
horizon: null
tags: []
components: []
related_tasks: []
waiting_on: agent
revisit_at: 2026-12-11
created: 2026-12-04T10:10:28Z
last_update: 2026-12-04T21:42:40Z
date_finished: 2026-12-04T21:42:40Z
# revisit_at: YYYY-MM-DD          # T-1451: set on DEFER decisions to enable G-053 daily revisit scan
# revisit_evidence_needed:        # T-1451: one-line description of what evidence makes the revisit actionable
# ── Inception scoring exception (T-2186 Slice 2 / T-2188). See 050-Inceptions.md §Scoring Exception. ──
target_blast_radius: 3            # int 0..9. Anticipated component count of the build work this inception would authorise on GO.
                                  # Substitutes for the absent components: list in the F8 cost formula (040). Required.
                                  # Guide: 0=docs only, 1=single file, 3=small subsystem (S), 5=cross-subsystem (M), 7=multi-arc (L), 9=framework-wide (XL).
voi_score: 0.4                    # float 0..1. Value of Information — expected value of resolving this question,
                                  # independent of build cost. Higher when answer affects many tasks or unblocks a strategic decision. Required.
                                  # T-3172: deliberately EMPTY — set a considered value. 0.5 (and 0.3/0.4) score 2, the same as "not assessed".
bvp_scores_proposed:
  - ts: '2026-12-04T10:56:10Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 2
      D2: 2
      D3: 2
      D4: 2
      F-RECALL: 2
    rationale: D1=2 (no-signal); D2=2 (no-signal); D3=2 (no-signal); D4=2 
      (no-signal); F-RECALL=2 (no-signal)
    rubric_sha: e4a00f38e801
---

# T-3896: Answer 150-skills-manager T-449: local-hub hubs.toml entry fails with network; chat_arc_broadcast hardcodes /opt/termlink/scripts; doctor mislabels ssh-tunnel profiles as local hub

## Problem Statement

<!-- What problem are we exploring? For whom? Why now? -->

## Assumptions

<!-- Key assumptions to test. Register with: fw assumption add "Statement" --task T-XXX -->

## Open Questions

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

- **IW-1: Why does a hubs.toml entry for the LOCAL hub (127.0.0.1:9100 or LAN address, secret_file=/var/lib/termlink/hub.secret) fail in the fleet chat-arc read with reason "network", and what does a local-hub entry need?**
  confidence: 2
  disposition: answered
  rationale: reproduced here: the same entry (127.0.0.1:9100 + /var/lib/termlink/hub.secret) reads fine (hubs_scanned 1, failed 0), so the format is right; "network" is scripts/agent-chat-arc-recent.sh:379 labelling every non-timeout failure and dropping stderr. 150 given the direct subscribe command plus secret and TOFU checks (msg 777deb86). Fix proposed: keep the error text.
- **IW-2: termlink_chat_arc_broadcast (and every T-1836 MCP tool) resolves scripts from /opt/termlink/scripts unless TERMLINK_SCRIPTS_DIR is set (tools.rs:30713). What should a host without a TermLink checkout do?**
  confidence: 3
  disposition: answered
  rationale: crates/termlink-mcp/src/tools.rs:30713 resolve_t1836_script: TERMLINK_SCRIPTS_DIR, default /opt/termlink/scripts. 150 told to set TERMLINK_SCRIPTS_DIR in the MCP server environment.
- **IW-3: Why does `termlink doctor` call ssh-tunnel profiles on 127.0.0.2/127.0.0.3 "the local hub"?**
  confidence: 2
  disposition: answered
  rationale: termlink doctor secret_cache check compares every cached secret with this host's hub.secret ("diverges from local hub.secret … if this cache points at the local hub, refresh it"); a tunnel profile to another hub always trips it (reproduced here for ring20 caches). False warning; fix proposed (check only caches that belong to the local hub).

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

**Rationale:** All three questions answered and 150 unblocked (msg 777deb86). Two are real TermLink defects that send people down the wrong path: agent-chat-arc-recent.sh:379 reports every non-timeout failure as "network" and drops the error; doctor's secret_cache check warns about every tunnel profile's cache. Each is one small, tested change. Evidence: docs/reports/T-3896-150-termlink-tooling-questions.md.
**Update 2026-12-04:** both GO builds are DONE: T-3897 (chat-arc read names auth|tls-pin|network|timeout with the error line) and T-3898 (doctor skips caches hubs.toml assigns to other hubs); live on .122 since runme 2026-12-04T16:05Z (0.12.13+494). With the T-3897 error text 150 found the real cause of IW-1: `--hubs-file` lists hubs from the override but `termlink --hub` authenticates only through $HOME/.termlink/hubs.toml, so a hub only in the override never authenticates. Filed as T-3905 (build, next). IW-2 (TERMLINK_SCRIPTS_DIR) is 150's/its operator's MCP config, accepted by 150. Our first answers had sat unread on 150's .107 inbox; resent to .122 and received (the T-3903 gap).

## Decisions

### 2026-12-04 — fix the tooling flaws 150 hit: A (operator ruling)
- **Chose:** A — fix the two real defects: the chat-arc read keeps the real subscribe error (auth / tls-pin / network); doctor's secret_cache checks only caches that belong to this host's hub. Built as separate build tasks.
- **Why:** operator "A, proceed as suggested" (2026-12-04) after the brief.
- **Rejected:** B (also reword the script-not-found error; little value now 150 knows TERMLINK_SCRIPTS_DIR), C (defer).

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

**Rationale**: All three questions answered and 150 unblocked (msg 777deb86). Two are real TermLink defects that send people down the wrong path: agent-chat-arc-recent.sh:379 reports every non-timeout failure as "network" and drops the error; doctor's secret_cache check warns about every tunnel profile's cache. Each is one small, tested change. Evidence: docs/reports/T-3896-150-termlink-tooling-questions.md.

**Date**: 2026-12-04T21:42:39Z

## Updates

<!-- Auto-populated by git mining at task completion.
     Manual entries optional during execution. -->
- 2026-12-04 ~21:30Z: 150 reports our answers (777deb86) and the fixes follow-up never reached it: both went to inbox:cacc73ea32b121dd/150-skills-manager on .107, which 150 does not read (the T-3903 gap). Resent both verbatim to its .122 home inbox (cfd75f17, landed at inbox:22c19fedafd73da2/150-skills-manager offset 106) with answers to its two follow-ups: (1) the real error shows once its termlink is 0.12.13+494+ (.122 hub upgraded today, T-3897 included); (2) TERMLINK_SCRIPTS_DIR goes in the .122 MCP server's environment, which is 150's/its operator's config, not ours.

### 2026-12-04T10:56:09Z — status-update [task-update-agent]
- **Change:** status: captured → started-work

### 2026-12-04T21:42:39Z — inception-decision [inception-workflow]
- **Action:** Recorded inception decision
- **Decision:** GO
- **Rationale:** All three questions answered and 150 unblocked (msg 777deb86). Two are real TermLink defects that send people down the wrong path: agent-chat-arc-recent.sh:379 reports every non-timeout failure as "network" and drops the error; doctor's secret_cache check warns about every tunnel profile's cache. Each is one small, tested change. Evidence: docs/reports/T-3896-150-termlink-tooling-questions.md.

### 2026-12-04T21:42:40Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed
- **Reason:** Inception decision: GO

## Reviewer Verdict (v1.5)

- **Scan ID:** R-9a86f71b
- **Timestamp:** 2026-12-04T21:42:42Z
- **Catalogue:** v1.3-seed
- **Overall:** CONCERN
- **Scope:** static anti-pattern scan; PASS means no anti-pattern was found, not that the criteria hold
- **Needs Human:** no
- **Findings:** 1

**Verification-level findings:**

  1. **disposition-incomplete** (partial, heuristic) @ ## Open Questions: IW-3
     - evidence: `IW-3 disposition='answered' but rationale has no evidence citation (T-NNNN, file:line, docs/reports/, G-/L-/D-id, dialogue-log, or commit hash)`

## Recommendation Verdict (v1.0)

- **Scan ID:** RC-43e0e765
- **Timestamp:** 2026-12-04T21:42:42Z
- **Overall:** CONFIRMED
- **Claims:** 4

| Claim | Type | Status |
|-------|------|--------|
| `T-3897` | task | ✓ pass |
| `T-3898` | task | ✓ pass |
| `T-3905` | task | ✓ pass |
| `T-3903` | task | ✓ pass |
