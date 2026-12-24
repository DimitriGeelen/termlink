===VERDICT===
format: verdict/1
task: T-1415
reviewer: reviewer-judge-t-1415-r5-claude-code-de235caa56f5:claude-code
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
Conclusion: The named command reports total_legacy 0 with an audit log present for each of the three named hubs, which is what the restated title asks.

## Counter-search
Searched: the same command with --legacy-window-days 90, for rows older than the 7-day default; the current and rotated .107 audit files; the other hubs in the output; the summary code in rpc_audit.rs
Found: total_legacy 0 on all three hubs at 90 days too; 0 legacy rows in both .107 files; node1-pool (.122 port 19100) reports no count, which makes the fleet verdict UNCERTAIN; the code reads only the current audit file

## Change-my-mind
A run of the same command showing total_legacy above 0, or audit_present false, for .107, .121 or .122.
===END===

Notes
- Judged by the restated title, which supersedes the "fw metrics api-usage --last-Nd 7" literal in Steps.
- node1-pool is a second hub on .122, on the older build 0.12.1084. I read ".122" as the ring20-management hub on port 9100; whether node1-pool gets legacy calls is unmeasured.
- The zero covers what the current audit file holds, not a 7-day bake: on .107 that file starts 2026-12-24T14:55Z. The start of the .121 and .122 logs, and their rotated files, were not seen.
