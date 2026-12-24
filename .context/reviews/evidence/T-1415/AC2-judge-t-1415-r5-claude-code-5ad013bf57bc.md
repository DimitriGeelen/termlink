===VERDICT===
format: verdict/1
task: T-1415
reviewer: reviewer-judge-t-1415-r5-claude-code-5ad013bf57bc:claude-code
round: 1
vote: amber
failed: [2]

## AC2 Bake metric is clean
Vote: amber
Evidence: "legacy_attributable=0 total=1125169"
Location: command: .agentic-framework/bin/fw metrics api-usage --last-Nd 7 --json | jq -r '"legacy_attributable=\(.legacy_attributable) total=\(.windows[0].total)"'
Evidence: "ring20-dashboard 0.12.13+740.g529324fa3 total_legacy=0"
Location: command: termlink fleet doctor --legacy-usage --legacy-window-days 7 --json | jq -r '.hubs[] | "\(.hub) \(.hub_version) total_legacy=\(.legacy_usage.total_legacy)"'
Evidence: "ring20-management 0.12.13+740.g529324fa3 total_legacy=0"
Location: command: termlink fleet doctor --legacy-usage --legacy-window-days 7 --json | jq -r '.hubs[] | "\(.hub) \(.hub_version) total_legacy=\(.legacy_usage.total_legacy)"'
Evidence: "2026-12-24T09:49:05Z"
Location: command: head -1 /var/lib/termlink/rpc-audit.jsonl | jq -r '.ts/1000|todate'
Evidence: "pub const DEFAULT_AUDIT_MAX_BYTES: u64 = 100 * 1024 * 1024;"
Location: crates/termlink-hub/src/rpc_audit.rs:27
Rule: criterion: "Run fw metrics api-usage --last-Nd 7 --json on each production hub" and "All hubs report 0 attributable legacy calls"
Conclusion: Every production hub reports 0 legacy calls, but the .107 figure covers only about 5 hours of log instead of 7 days, and on .121 and .122 the count came from hub.legacy_usage instead of the named command.
Guidance: Missing: a figure that really spans 7 days on each hub, and the named command on .121 and .122. The 7-day literal is out of date: the audit log rotates at 100 MB and the metric reads only the current file, so --last-Nd 7 on .107 sees hours.
  PROPOSED RESTATEMENT: [REVIEW] Confirm bake metric is clean: termlink fleet doctor --legacy-usage --json reports total_legacy 0 for each production hub (.107, .121, .122) over the audit log that hub retains
  The evidence in this report meets that restatement.

## Counter-search
Searched: both .107 audit files (current and rotated) for event.broadcast, inbox.status/list/clear/push and file.send; hub.legacy_usage on every configured hub; the metric source for which files it reads; daily cut-readiness snapshots that could prove a longer window
Found: 0 legacy rows in either file (together about 10 hours); 0 on all hubs that answer the method; the metric reads rpc-audit.jsonl only; no snapshot directory exists; node1-pool (.122:19100, build 0.12.1084) does not support the count and is not named by the criterion

## Change-my-mind
legacy_attributable 0 on .107, .121 and .122 from audit data whose first row is at least 7 days old.
===END===

Notes
- The retention of the audit logs on .121 and .122 was not observed; hub.legacy_usage does not report its first row's age.
- The fleet doctor's own fleet verdict is UNCERTAIN, only because node1-pool does not support the count.
