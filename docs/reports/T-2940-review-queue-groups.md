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

## Group C — upstream framework filings (6)

The open criterion asks whether a prompt or filing to AEF is right. Several AEF re-vendors have happened since (now 1.8.x); the question is whether each was filed and acted on upstream.

T-2014, T-2015, T-2016, T-2711, T-2723, T-3139

## Group D — decisions that are genuinely still yours (9)

T-2210 (evidence batch for rubber-stamp ACs), T-2211 (arc-001 demo convincing?), T-2385 (warning wording), T-2402 (go/no-go on woken-but-silent), T-2409 (who does the ring20 host-side work), T-2709 (recency window semantics), T-2839 ("every configured hub" ruling), T-2861 (launch under claude-fw), T-3371 (termlink objectives in your words)

## Group E — actions in the world only you can take (3)

T-2972 (post three replies to the 055 cockpit — 85 days old, likely stale), T-3754 and T-3879 (Homebrew tap repo and token; the release-publication canary is FIRING today)

## Rulings

| group | ruling | date |
|---|---|---|
| A | Option A: approve the 12 clean tasks (T-1502, T-1529..T-1537, T-1570, T-2209) via their Watchtower review pages; the 7 exception tasks (T-1486, T-1487, T-1489, T-1498, T-1557, T-1558, T-1559) stay open behind bug tasks T-4080 (full-screen redraw) and T-4081 (presence not fed) | 2026-12-12 |
| B | pending | |
| C | pending | |
| D | pending | |
| E | pending | |
