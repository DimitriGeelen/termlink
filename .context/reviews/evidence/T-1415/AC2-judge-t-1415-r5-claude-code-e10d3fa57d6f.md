===VERDICT===
format: verdict/1
task: T-1415
reviewer: reviewer-judge-t-1415-r5-claude-code-e10d3fa57d6f:claude-code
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
Searched: the same command with the window widened to its 90-day maximum, in case older rows fell outside the 7-day default; both .107 audit files directly; the other hubs in the fleet output
Found: total_legacy 0 on all three hubs at 90 days too; 0 legacy rows in both .107 files; the fleet verdict is UNCERTAIN only because node1-pool (.122 port 19100, build 0.12.1084) does not support the count, and the criterion does not name that hub

## Change-my-mind
A run of the same command showing total_legacy above 0, or audit_present false, for .107, .121 or .122.
===END===

Notes
- Judged by the restated title, which supersedes the "fw metrics api-usage --last-Nd 7" literal left in Steps.
- The count reads the current audit file only; the rotated file on .107 was checked directly (0 rows), those on .121 and .122 were not seen.
- On .107 the current file starts 2026-12-24T14:55Z, so this zero spans hours, not a 7-day bake. The restated title accepts that.
