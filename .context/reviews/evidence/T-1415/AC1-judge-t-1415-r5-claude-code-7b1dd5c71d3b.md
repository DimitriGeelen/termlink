===VERDICT===
format: verdict/1
task: T-1415
reviewer: reviewer-judge-t-1415-r5-claude-code-7b1dd5c71d3b:claude-code
round: 1
vote: green
failed: []

## AC1 Production hubs run without the retired methods
Vote: green
Evidence: ".107 methods=49 retired=[] features={"legacy_primitives": false} hub_version=0.12.13+740.g529324fa3"
Location: command: python3 -I /tmp/cap_7b1d.py
Evidence: "RESULT 2026-12-24T20:36:14.114Z hub=192.168.10.121:9100 ok=True methods=49 retired=[] features={"legacy_primitives": false} hub_version=0.12.13+740.g529324fa3"
Location: command: python3 -I /tmp/stored_7b1d.py /root/.claude/projects/-opt-termlink/b32f4490-7f5f-4d4c-a021-933e238774a8.jsonl
Evidence: "RESULT 2026-12-24T20:36:15.894Z hub=192.168.10.122:9100 ok=True methods=49 retired=[] features={"legacy_primitives": false} hub_version=0.12.13+740.g529324fa3"
Location: command: python3 -I /tmp/stored_7b1d.py /root/.claude/projects/-opt-termlink/b32f4490-7f5f-4d4c-a021-933e238774a8.jsonl
Evidence: "workstation-107-public 192.168.10.107:9100 0.12.13+740.g529324fa3 total_legacy=0 audit_present=true window_seconds=604800"
Location: command: termlink fleet doctor --legacy-usage --json 2>/dev/null | jq -r '.hubs[] | "\(.hub) \(.address) \(.hub_version) total_legacy=\(.legacy_usage.total_legacy) audit_present=\(.legacy_usage.audit_present) window_seconds=\(.legacy_usage.window_seconds)"'
Evidence: "ring20-dashboard 192.168.10.121:9100 0.12.13+740.g529324fa3 total_legacy=0 audit_present=true window_seconds=604800"
Location: command: termlink fleet doctor --legacy-usage --json 2>/dev/null | jq -r '.hubs[] | "\(.hub) \(.address) \(.hub_version) total_legacy=\(.legacy_usage.total_legacy) audit_present=\(.legacy_usage.audit_present) window_seconds=\(.legacy_usage.window_seconds)"'
Evidence: "ring20-management 192.168.10.122:9100 0.12.13+740.g529324fa3 total_legacy=0 audit_present=true window_seconds=604800"
Location: command: termlink fleet doctor --legacy-usage --json 2>/dev/null | jq -r '.hubs[] | "\(.hub) \(.address) \(.hub_version) total_legacy=\(.legacy_usage.total_legacy) audit_present=\(.legacy_usage.audit_present) window_seconds=\(.legacy_usage.window_seconds)"'
Rule: restated criterion title: "hub.capabilities on each hub lists no event.broadcast or inbox.status/list/clear and reports legacy_primitives false, and hub.legacy_usage on each hub reports total_legacy 0 over the audit log it retains"
Conclusion: The capabilities replies of all three hubs list none of the four retired methods with legacy_primitives false, and each hub now reports total_legacy 0, so both clauses hold.

## Counter-search
Searched: both retained .107 audit files for the four retired methods, the .107 termlink-hub journal for 7 days, the legacy counter in rpc_audit.rs, the capabilities handler in router.rs, and every other hub in the fleet output
Found: 0 matching rows in either file and 0 journal lines; the counter reads only the current audit file, so it covers hours on .107 and not 7 days; node1-pool (192.168.10.122:19100, build 0.12.1084) reports no count and the fleet verdict field is UNCERTAIN because of it

## Change-my-mind
A hub.capabilities reply from .107, .121 or .122 listing one of the four retired methods or legacy_primitives true, or total_legacy above 0 on any of them.
===END===

Notes
- I queried .107 live over its local unix socket. I did NOT query .121 or .122 for capabilities: that route needs a one-use operator egress approval and the recorded ones are spent. Their lines come from the raw tool results stored in the producer's session file, with tool_use ids matching EG-65c1bb67 and EG-f4551ad9 in .context/working/mcp-egress-uses.jsonl. Both hubs report the same build in my live fleet doctor run.
- The earlier claude-code report (7897767bf5e5) cites session file e0f79552 for these results. That file is that reviewer's own session; the original results are in b32f4490.
- Scripts are in /tmp on this host and are not committed.
- Judged by the restated title, which supersedes the older literals in Steps and Expected.
- Coverage limit: on .107 the current audit file starts 2026-12-24T20:03Z and the rotated one 14:55Z. window_seconds=604800 is the query window, not the coverage. Log coverage on .121 and .122 was not seen.
- node1-pool is a second hub on .122 (port 19100, older build). I read ".122" as ring20-management on port 9100; node1-pool is unmeasured.
- The operator's own run log (runme-20261224T214259Z-1962506.log, lines 440-443) shows the same three zeros. My vote rests on my own run.
