===VERDICT===
format: verdict/1
task: T-1415
reviewer: reviewer-judge-t-1415-r5-claude-code-7897767bf5e5:claude-code
round: 1
vote: green
failed: []

## AC1 Production hubs run without the retired methods
Vote: green
Evidence: ".107 methods=49 retired=[] features={"legacy_primitives": false} hub_version=0.12.13+740.g529324fa3"
Location: command: python3 -I /tmp/t1415_r.py (hub.capabilities over /var/lib/termlink/hub.sock on .107, run by this seat)
Evidence: ""hub": "192.168.10.121:9100","
Location: command: python3 -I /tmp/t1415_r2.py /root/.claude/projects/-opt-termlink/e0f79552-d5bd-4b3c-963f-dde4942e5320.jsonl (stored tool result toolu_018CFYSb1Zbw2h88tL1os6xi, 2026-12-24T20:36:14Z)
Evidence: ""hub": "192.168.10.122:9100","
Location: command: python3 -I /tmp/t1415_r2.py /root/.claude/projects/-opt-termlink/e0f79552-d5bd-4b3c-963f-dde4942e5320.jsonl (stored tool result toolu_019U6CQgg5v438oNvS3ZkJZ2, 2026-12-24T20:36:15Z)
Evidence: "PARSED hub methods=49 retired=[] features={'legacy_primitives': False}"
Location: command: python3 -I /tmp/t1415_r2.py /root/.claude/projects/-opt-termlink/e0f79552-d5bd-4b3c-963f-dde4942e5320.jsonl (printed once for each of the two stored results)
Evidence: "workstation-107-public 192.168.10.107:9100 total_legacy=0 audit_present=true window_seconds=604800"
Location: command: termlink fleet doctor --legacy-usage --json | jq -r '.hubs[] | "\(.hub) \(.address) total_legacy=\(.legacy_usage.total_legacy) audit_present=\(.legacy_usage.audit_present) window_seconds=\(.legacy_usage.window_seconds)"'
Evidence: "ring20-dashboard 192.168.10.121:9100 total_legacy=0 audit_present=true window_seconds=604800"
Location: command: termlink fleet doctor --legacy-usage --json | jq -r '.hubs[] | "\(.hub) \(.address) total_legacy=\(.legacy_usage.total_legacy) audit_present=\(.legacy_usage.audit_present) window_seconds=\(.legacy_usage.window_seconds)"'
Evidence: "ring20-management 192.168.10.122:9100 total_legacy=0 audit_present=true window_seconds=604800"
Location: command: termlink fleet doctor --legacy-usage --json | jq -r '.hubs[] | "\(.hub) \(.address) total_legacy=\(.legacy_usage.total_legacy) audit_present=\(.legacy_usage.audit_present) window_seconds=\(.legacy_usage.window_seconds)"'
Rule: restated criterion title: "hub.capabilities on each hub lists no event.broadcast or inbox.status/list/clear and reports legacy_primitives false, and hub.legacy_usage on each hub reports total_legacy 0 over the audit log it retains"
Conclusion: The hub.capabilities replies from all three hubs list none of the retired methods with legacy_primitives false, and each hub reports total_legacy 0, so both clauses of the title hold.

## Counter-search
Searched: fleet doctor with --legacy-window-days 365; both retained .107 audit files for the four retired methods; the .107 termlink-hub journal for the last 7 days; the capabilities handler in router.rs; every other hub in the output
Found: total_legacy 0 on the three hubs with the wider window (the hub capped it at 7776000 s); 0 rows in both .107 files; 0 journal lines; the handler hardcodes legacy_primitives false and lists no retired method; node1-pool (.122 port 19100, build 0.12.1084) reports no count and is unmeasured

## Change-my-mind
A hub.capabilities reply from .107, .121 or .122 listing one of the four retired methods or legacy_primitives true, or total_legacy above 0 on any of them.
===END===

Notes
- .121 and .122 capabilities: this seat did NOT call those hubs. That route needs a one-use operator egress approval, and all four recorded approvals are spent. I read the stored raw tool results in the producer's session file instead of the task file's transcription. Their tool_use ids match the ids logged for EG-65c1bb67 and EG-f4551ad9 in .context/working/mcp-egress-uses.jsonl, and the task file's transcription matches them.
- /tmp/t1415_r.py sent hub.capabilities to the local socket and printed the line quoted, then stopped with a KeyError in a later, unrelated part (session file scan). /tmp/t1415_r2.py redid that part for the two ids only.
- Judged by the restated title, which supersedes the older literals in Steps and Expected.
- Coverage limit: hub.legacy_usage reads only the current audit file, not the rotated one (rpc_audit.rs, summarize_legacy_usage). On .107 the current file starts 2026-12-24T20:03Z and the rotated one 14:55Z, so this is hours, not a 7-day bake. The rotated files and log start on .121 and .122 were not seen.
- node1-pool is a second hub on .122 (port 19100). I read ".122" as ring20-management on port 9100. Its missing count is why the fleet verdict field says UNCERTAIN.
