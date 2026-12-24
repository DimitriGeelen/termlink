===VERDICT===
format: verdict/1
task: T-1415
reviewer: reviewer-judge-t-1415-r5-claude-code-7897767bf5e5:claude-code
round: 1
vote: green
failed: []

## AC2 Bake metric is clean
Vote: green
Evidence: "workstation-107-public 192.168.10.107:9100 total_legacy=0 audit_present=true window_seconds=604800"
Location: command: termlink fleet doctor --legacy-usage --json | jq -r '.hubs[] | "\(.hub) \(.address) total_legacy=\(.legacy_usage.total_legacy) audit_present=\(.legacy_usage.audit_present) window_seconds=\(.legacy_usage.window_seconds)"'
Evidence: "ring20-dashboard 192.168.10.121:9100 total_legacy=0 audit_present=true window_seconds=604800"
Location: command: termlink fleet doctor --legacy-usage --json | jq -r '.hubs[] | "\(.hub) \(.address) total_legacy=\(.legacy_usage.total_legacy) audit_present=\(.legacy_usage.audit_present) window_seconds=\(.legacy_usage.window_seconds)"'
Evidence: "ring20-management 192.168.10.122:9100 total_legacy=0 audit_present=true window_seconds=604800"
Location: command: termlink fleet doctor --legacy-usage --json | jq -r '.hubs[] | "\(.hub) \(.address) total_legacy=\(.legacy_usage.total_legacy) audit_present=\(.legacy_usage.audit_present) window_seconds=\(.legacy_usage.window_seconds)"'
Rule: restated criterion title: "termlink fleet doctor --legacy-usage --json reports total_legacy 0 for each production hub (.107, .121, .122) over the audit log that hub retains"
Conclusion: The named command, run by this seat, reports total_legacy 0 with an audit log present for each of the three named hubs, as the title requires.

## Counter-search
Searched: fleet doctor with --legacy-window-days 365; both retained .107 audit files for the four retired methods; the .107 termlink-hub journal for the last 7 days; the capabilities handler in router.rs; every other hub in the output
Found: total_legacy 0 on the three hubs with the wider window (the hub capped it at 7776000 s); 0 rows in both .107 files; 0 journal lines; the handler hardcodes legacy_primitives false and lists no retired method; node1-pool (.122 port 19100, build 0.12.1084) reports no count and is unmeasured

## Change-my-mind
A run of the same command showing total_legacy above 0, or audit_present false, for .107, .121 or .122.
===END===

Notes
- Judged by the restated title, which supersedes the older literals in Steps and Expected.
- Coverage limit: hub.legacy_usage reads only the current audit file, not the rotated one (rpc_audit.rs, summarize_legacy_usage). On .107 the current file starts 2026-12-24T20:03Z and the rotated one 14:55Z, so this is hours, not a 7-day bake. The rotated files and log start on .121 and .122 were not seen.
- node1-pool is a second hub on .122 (port 19100). I read ".122" as ring20-management on port 9100. Its missing count is why the fleet verdict field says UNCERTAIN.
