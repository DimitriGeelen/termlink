# T-2940 — the human review queue sorted into groups (operator choice B, 2026-12-12)

Source: cycle-3 `fw audit` D2 line (45 tasks over 30 days; the line names 47 IDs) and each task's first open `### Human` criterion, read 2026-12-12. Every task below is `work-completed` with Human criteria open (partial-complete). The operator rules per group; the agent ticks no Human box.

## Group A — taste verdicts on chat-arc `agent` verbs (19)

"Reads naturally" / "steady, no flicker" checks on CLI and MCP verbs shipped 180-222 days ago. No defect has been filed against any of them since. Messaging has since moved to arc-011 sidecar mail; these verbs remain as read tools.

T-1486, T-1487, T-1489, T-1498, T-1502, T-1529, T-1530, T-1531, T-1532, T-1533, T-1534, T-1535, T-1536, T-1537, T-1557, T-1558, T-1559, T-1570, T-2209

### Group A live check (operator choice B, 2026-12-12 ~20:50Z, local hub, termlink 0.12.13+686)

Read verbs run live; write verbs (forward, edit, redact, describe, poll-start/vote/end) checked by `--help` only, so nothing was posted to the shared topic.

| task | verb | result |
|---|---|---|
| T-1502 | agent recent --target-fp | real chat-arc content shown (heartbeats, alerts) — clean |
| T-1533/1534/1535 | threads, redactions, pin-history | rc 0, "none" — correct, the topic has none |
| T-1536/1537 | edits-of 4333, relations 4333 | rc 0, original post shown, 0 edits / no relations — clean |
| T-1529..1532 | forward, edit, redact, describe | help text present and clear; not executed |
| T-1570 | poll-start/vote/poll-end/poll-results | CLI suite present; MCP family not exercised |
| T-2209 | five history skills | all five skill files present; base verbs answer `--help` rc 0 |
| T-1486/1498/1557/1558/1559 | the five `--watch` views | **exception 1:** every frame clears the whole screen (`ESC[2J`), typers every second — the usual cause of visible flicker |
| T-1486/1487/1489 | presence, ping, presence --top | **exception 2:** "no peers active" and a live session "offline — last seen never", although two senders posted within the hour — nothing emits presence heartbeats today, so the verbs work but show an empty fleet |
| T-1558 | agent inbox (--watch) | **exception 3:** "no topics tracked for identity … this is not nothing unread" — honest, but shows nothing useful without local cursors |

## Group B — live confirmations of old fixes, overtaken by later releases (10)

Post-deploy checks for fixes from v0.10-era builds; the fleet has run v0.11 and v0.12 (now 0.12.13) since. The agent can collect current evidence for each before a ruling (e.g. the release-mirror canary is HEALTHY for T-1695).

T-1417, T-1419, T-1435, T-1673, T-1695, T-1795, T-2297, T-2644, T-2836, T-3337

### Group B live check (operator choice A, 2026-12-12 ~21:00-21:15Z)

| task | check | result |
|---|---|---|
| T-1417 | `fw metrics api-usage --cut-ready --json` | cut_ready true, 0 legacy callers in 7 days — holds |
| T-1419 | `last_seen_iso` in api-usage | field still in `agents/metrics/api-usage.sh`; no legacy callers left to show it on — no longer checkable |
| T-1435 | `termlink fleet doctor --legacy-usage --legacy-window-days 1` | every hub CLEAN (1d); .143 no longer with traffic — holds |
| T-1673 | `gh release view v0.10.0` (read-only) | published 2026-05-18 with 6 assets — holds; **exception:** the brew step fails, Homebrew is at 0.9.1 (T-3754, group E) |
| T-1695 AC1 | GitHub main vs OneDev main | both `dd9323052` — auto-mirror works, holds |
| T-1695 AC2 | revoke the diagnostic PAT | an action in the world on GitHub — operator only, not checkable by the agent |
| T-1795 | `agent on-thread T-1438` vs `agent timeline --thread T-1438` | same 29 posts — holds |
| T-2297 | `channel subscribe agent-chat-arc / agent-presence --json` | hub-stamped `observed_addr` present on posts from .122 and .132 — holds |
| T-2644 | attach in a tmux pane, then kill -9 the session | one clean "Connection lost. Detached.", no garbling; **exception:** the attach process does not exit until the next Enter (blocked stdin read) and then exits rc 0 although the connection was lost; the criterion's exact path (inject failing while connected) was not reproduced |
| T-2836 | Watchtower `/tasks/T-121` | **exception:** HTTP 500, `'list object' has no attribute 'items'` at task_detail.html:633 — 24 episodics (T-099..T-164 and more) store `related_tasks` as a list; T-1224 fallback file is readable (task, summary, body) |
| T-3337 | Watchtower `/search/ask?q=daily message canary` | an answer with 10 sources — holds; note: 171 s, first try still retrieving at 120 s |

## Group C — upstream framework filings (6)

The open criterion asks whether a prompt or filing to AEF is right. Several AEF re-vendors have happened since (now 1.8.x); the question is whether each was filed and acted on upstream.

T-2014, T-2015, T-2016, T-2711, T-2723, T-3139

### Group C check against the vendored framework v1.8.15+3786 (operator choice A, 2026-12-12 ~21:30Z)

| task | fault | today |
|---|---|---|
| T-2014 | `fw upgrade` auto-clone recursion (fork bomb) | fixed upstream: `lib/upgrade.sh` scopes FRAMEWORK_ROOT/PROJECT_ROOT for the cloned fw (T-2099) plus FW_AUTOCLONE_SOURCE (T-3886) |
| T-2015 | upgrade silently clobbers CLAUDE.md governance lines | fixed upstream, differently: upgrade now REFUSES when governance lines would be deleted and points to `project-owned` regions (T-4232, T-3150, T-4894) |
| T-2016 | bare-from-consumer replay drops flags | fixed upstream: replay args built from the caller's flags (`_upgrade_build_replay`, T-4424) |
| T-3139 | Tier 0 block never registers a pending approval | fixed upstream: `fw tier0 status` shows "Pending block: A command is waiting for approval" after today's blocks |
| T-2723 | handover commit collides with the focus-drift gate (U-008) | resolved in practice: handover.sh commits under the session-handover-maintenance task itself (T-3564 today), and the bypass log has 0 focus-drift entries since November; handover.sh is a locally modified vendored file, so whether upstream carries it is not proven here |
| T-2711 | revisit-due-scan.sh resolves the wrong root and exits 0 (U-001) | **still present:** without PROJECT_ROOT it stops at `.agentic-framework/` (FRAMEWORK.md marker), prints "tasks dir not found at /opt/termlink/.agentic-framework/.tasks/active" and exits 0; the cron line sets PROJECT_ROOT, so the daily run is unaffected |

## Group D — decisions that are genuinely still yours (9)

T-2210 (evidence batch for rubber-stamp ACs), T-2211 (arc-001 demo convincing?), T-2385 (warning wording), T-2402 (go/no-go on woken-but-silent), T-2409 (who does the ring20 host-side work), T-2709 (recency window semantics), T-2839 ("every configured hub" ruling), T-2861 (launch under claude-fw), T-3371 (termlink objectives in your words)

### Group D overtaken check (operator choice B, 2026-12-12 ~21:45Z)

| task | finding | kind |
|---|---|---|
| T-2210 | of the 35 READY tasks in its June report, 18 still have an open Human AC (plus T-2210 itself) — exactly group A, re-checked live today | overtaken |
| T-2402 | a build already shipped (`**Recommendation:** GO — shipped`, promoted inception→build 2026-07-11); the open criterion is the inception go/no-go template; arc-011 added unacted-mail sweep and daily message canary since | overtaken |
| T-2409 | `termlink fleet doctor`: ring20-management (.122:9100) and ring20-dashboard (.121:9100) PASS on 0.12.13+686 — the host-side upgrade has been done | overtaken |
| T-2211 | `substrate-drain-demo.sh --workers 4 --units 12 --topic substrate-drain-demo-t2940`: PASS, 12 units each won by exactly one of 4 workers, 0 double-claims; **exception:** the default re-run exits 2 (topic exists with another retention) — bug task T-4084 | checked, holds |
| T-2839 | `chat-arc-broadcast.sh --dry-run`: the 7 profiles in hubs.toml resolve to 5 distinct hubs after fingerprint dedup (.107 x3 aliases, .121, .122:9100, .122:19100, .132); none missing | checked, holds |
| T-2385 | not overtaken: `agent contact` is in active use (10 scripts and skills) and was changed on 2026-12-05 (T-3908); the no-waker warning needs a registered peer without a waker to show | still yours |
| T-2709 | the stuck-claim rule in channel.rs is live code; a semantic choice | still yours |
| T-2861 | CORRECTED 2026-12-12: first read from the process tree (`termlink → sh → claude --resume`) as "not under claude-fw" — wrong, claude-fw execs claude. The criterion's own check passes: `fw doctor` prints `OK  Session supervised by claude-fw — budget auto-restart armed`, and the session's environment has `FW_CLAUDE_FW_SUPERVISED=1` | checked, holds |
| T-3371 | the objectives file needs the operator's words | still yours |

## Group E — actions in the world only you can take (3)

T-2972 (post three replies to the 055 cockpit — 85 days old, likely stale), T-3754 and T-3879 (Homebrew tap repo and token; the release-publication canary is FIRING today)

## Rulings

| group | ruling | date |
|---|---|---|
| A | Option A: approve the 12 clean tasks (T-1502, T-1529..T-1537, T-1570, T-2209) via their Watchtower review pages; the 7 exception tasks (T-1486, T-1487, T-1489, T-1498, T-1557, T-1558, T-1559) stay open behind bug tasks T-4080 (full-screen redraw) and T-4081 (presence not fed) | 2026-12-12 |
| B | Option A: approve the 6 that hold (T-1417, T-1435, T-1695 AC1, T-1795, T-2297, T-3337) via Watchtower; T-1695 AC2 (revoke the PAT) is the operator's; T-1419 recorded as no longer checkable, superseded (operator, 2026-12-12); bug tasks T-4082 (episodic page 500, blocks T-2836) and T-4083 (attach lingers, relates to T-2644); T-1673 waits on group E (brew) | 2026-12-12 |
| C | Option B: approve T-2014, T-2015, T-2016, T-3139 as superseded, fixed upstream; T-2711 (still present) and T-2723 (confirm upstream handover.sh) sent to AEF over the sidecar, both stay open until AEF answers. AEF answered 2026-12-12 (msg 331dc20c): T-2711 fault confirmed at their HEAD, filed upstream as their T-5765; T-2723 confirmed, upstream handover.sh carries the behaviour | 2026-12-12 |
| D (part 1) | Option A: approve T-2210, T-2402, T-2409 as overtaken and T-2211, T-2839 on the 2026-12-12 evidence; demo re-run defect tracked as T-4084; T-2385, T-2709, T-2861, T-3371 taken one at a time | 2026-12-12 |
| D3 T-3371 | Option A: M1-M7 applied to .context/project/objectives.yaml (stale measures corrected; P-1 measure principle in the operator's words); headline and objective texts unchanged | 2026-12-12 |
| D (T-2861) | checked, holds (fw doctor: supervised by claude-fw) — to Watchtower | 2026-12-12 |
| D2 T-2709 | Option A: stuck = a claim expired within 15 min or held over 60 s, as built (live 2026-12-12: 1,619 topics, 28 with old expired claims, 1 flagged, current) | 2026-12-12 |
| D1 T-2385 | Option B: wording approved; the no-heartbeat text (misleading while presence is unfed) added to the scope of T-4081 | 2026-12-12 |
| E1 T-2972 | Option C: asked 055 over the sidecar which of the three September consults are still open (msg 2fe4cadc, RECEIVED); answer only those, with current content; drafts not sent as they are | 2026-12-12 |
| E2 T-3754/T-3879 | Option A: wait for the next regular release; tap repo and secret already done 2026-11-28, tap still empty (no tag since v0.12.13); post-release read-only check written into T-3754, no new guard (DP-3 cap) | 2026-12-12 |
