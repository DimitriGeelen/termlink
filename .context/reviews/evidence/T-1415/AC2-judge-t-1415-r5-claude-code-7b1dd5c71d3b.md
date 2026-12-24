===VERDICT===
format: verdict/1
task: T-1415
reviewer: reviewer-judge-t-1415-r5-claude-code-7b1dd5c71d3b:claude-code
round: 1
vote: green
failed: []

## AC2 Bake metric is clean
Vote: green
Evidence: "workstation-107-public 192.168.10.107:9100 0.12.13+740.g529324fa3 total_legacy=0 audit_present=true window_seconds=604800"
Location: command: termlink fleet doctor --legacy-usage --json 2>/dev/null | jq -r '.hubs[] | "\(.hub) \(.address) \(.hub_version) total_legacy=\(.legacy_usage.total_legacy) audit_present=\(.legacy_usage.audit_present) window_seconds=\(.legacy_usage.window_seconds)"'
Evidence: "ring20-dashboard 192.168.10.121:9100 0.12.13+740.g529324fa3 total_legacy=0 audit_present=true window_seconds=604800"
Location: command: termlink fleet doctor --legacy-usage --json 2>/dev/null | jq -r '.hubs[] | "\(.hub) \(.address) \(.hub_version) total_legacy=\(.legacy_usage.total_legacy) audit_present=\(.legacy_usage.audit_present) window_seconds=\(.legacy_usage.window_seconds)"'
Evidence: "ring20-management 192.168.10.122:9100 0.12.13+740.g529324fa3 total_legacy=0 audit_present=true window_seconds=604800"
Location: command: termlink fleet doctor --legacy-usage --json 2>/dev/null | jq -r '.hubs[] | "\(.hub) \(.address) \(.hub_version) total_legacy=\(.legacy_usage.total_legacy) audit_present=\(.legacy_usage.audit_present) window_seconds=\(.legacy_usage.window_seconds)"'
Rule: restated criterion title: "termlink fleet doctor --legacy-usage --json reports total_legacy 0 for each production hub (.107, .121, .122) over the audit log that hub retains"
Conclusion: The named command, run by this seat, reports total_legacy 0 with an audit log present for each of the three production hubs, so the criterion holds.

## Counter-search
Searched: both retained .107 audit files for the four retired methods, the .107 termlink-hub journal for 7 days, the legacy counter in rpc_audit.rs, the capabilities handler in router.rs, and every other hub in the fleet output
Found: 0 matching rows in either file and 0 journal lines; the counter reads only the current audit file, so it covers hours on .107 and not 7 days; node1-pool (192.168.10.122:19100, build 0.12.1084) reports no count and the fleet verdict field is UNCERTAIN because of it

## Change-my-mind
A fleet doctor --legacy-usage run in which .107, .121 or .122 shows total_legacy above 0 or audit_present false.
===END===

Notes
- Judged by the restated title, which supersedes the older literals in Steps and Expected.
- Coverage limit: on .107 the current audit file starts 2026-12-24T20:03Z and the rotated one 14:55Z. window_seconds=604800 is the query window, not the coverage. Log coverage on .121 and .122 was not seen.
- node1-pool is a second hub on .122 (port 19100, older build). I read ".122" as ring20-management on port 9100; node1-pool is unmeasured.
- The operator's own run log (runme-20261224T214259Z-1962506.log, lines 440-443) shows the same three zeros. My vote rests on my own run.
