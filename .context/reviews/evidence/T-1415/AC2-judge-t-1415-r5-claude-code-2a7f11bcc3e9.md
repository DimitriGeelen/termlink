===VERDICT===
format: verdict/1
task: T-1415
reviewer: rung-5-panel:claude-code
round: 1
vote: green
failed: []

## AC2 Bake metric is clean on each production hub
Vote: green
Evidence: "workstation-107-public 192.168.10.107:9100 0.12.13+740.g529324fa3 total_legacy=0 audit_present=true window_seconds=604800"
Location: command: termlink fleet doctor --legacy-usage --json
Evidence: "ring20-dashboard 192.168.10.121:9100 0.12.13+740.g529324fa3 total_legacy=0 audit_present=true window_seconds=604800"
Location: command: termlink fleet doctor --legacy-usage --json
Evidence: "ring20-management 192.168.10.122:9100 0.12.13+740.g529324fa3 total_legacy=0 audit_present=true window_seconds=604800"
Location: command: termlink fleet doctor --legacy-usage --json
Rule: restated criterion title: "termlink fleet doctor --legacy-usage --json reports total_legacy 0 for each production hub (.107, .121, .122) over the audit log that hub retains"
Conclusion: The named command, run live by this seat, reports total_legacy 0 with an audit log present for .107, .121 and .122, which is what the title requires.

## Counter-search
Searched: the same command with a 90-day window, in case a hub retains more than 7 days; the by_method and top_callers fields; both .107 audit files including the rotated .jsonl.1; the fleet verdict and every other hub in the output
Found: total_legacy 0 on all three at 90 days too; by_method and top_callers empty; 0 rows for the four retired methods in either .107 file; the fleet verdict is UNCERTAIN only because node1-pool (192.168.10.122:19100, build 0.12.1084) returns no figure

## Change-my-mind
A run of the same command showing total_legacy above 0 or audit_present false for 192.168.10.107, .121 or .122 on port 9100.
===END===

Notes
- Degraded: single-vendor panel. This run cannot satisfy a multi-vendor requirement; the verdict is recorded and reported and the criterion stays open.
- The evidence lines are the JSON fields condensed with jq (hub, address, hub_version, total_legacy, audit_present, window_seconds).
- The result agrees with the operator's own run of 2026-12-24T21:43Z recorded in the task.
- The retained log can be much shorter than the 7-day window: on .107 the current file begins about five hours before this check. The title asks for the retained log, so this does not change the vote. Retention on .121 and .122 was not measured.
- node1-pool on .122 port 19100 is not covered by this green. The task discloses it and treats .122:9100 as the production hub.
- The Steps name an older command (fw metrics api-usage); the restated title supersedes it.
