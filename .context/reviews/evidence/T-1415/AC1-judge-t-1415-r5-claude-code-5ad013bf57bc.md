===VERDICT===
format: verdict/1
task: T-1415
reviewer: reviewer-judge-t-1415-r5-claude-code-5ad013bf57bc:claude-code
round: 1
vote: amber
failed: [1]

## AC1 Production hubs flag-off for at least 7 days
Vote: amber
Evidence: "workstation-107-public methods 49 retired_present [] inbox/broadcast [] features False version 0.12.13+740.g529324fa3"
Location: command: MCP termlink_remote_call hub=workstation-107-public method=hub.capabilities scope=execute (summarised by the script in the notes)
Evidence: "ring20-dashboard methods 49 retired_present [] inbox/broadcast [] features False version 0.12.13+740.g529324fa3"
Location: command: MCP termlink_remote_call hub=ring20-dashboard method=hub.capabilities scope=execute (summarised by the script in the notes)
Evidence: "ring20-management methods 49 retired_present [] inbox/broadcast [] features False version 0.12.13+740.g529324fa3"
Location: command: MCP termlink_remote_call hub=ring20-management method=hub.capabilities scope=execute (summarised by the script in the notes)
Evidence: "2586208 Sun Dec 13 16:10:01 2026 /root/.cargo/bin/termlink hub start --tcp 0.0.0.0:9100 --json"
Location: command: ps -o pid,lstart,cmd -p 2586208
Evidence: "Dec 20 02:15:02"
Location: command: journalctl -u termlink-hub --no-pager --since "7 days ago" | head -1 | cut -c1-15
Rule: criterion: "All production hubs report retired methods absent from capabilities; no rejection log lines in 7-day window"
Conclusion: The retired methods are absent on .107, .121 and .122, but the 7-day journal clause is not shown, because the .107 journal starts on 20 December and the .121 and .122 journals were not read.
Guidance: Missing: the 7-day journal check on all three hubs. Two literals are out of date: "termlink hub status" prints no capabilities or methods list (hub.capabilities does), and the .107 journal retains about 4.5 days, so a 7-day grep cannot be answered there.
  PROPOSED RESTATEMENT: [REVIEW] Verify production hubs (.107, .121, .122) run without the retired methods: hub.capabilities on each hub lists no event.broadcast or inbox.status/list/clear and reports legacy_primitives false, and hub.legacy_usage on each hub reports total_legacy 0 over the audit log it retains
  The evidence in this report and in the AC2 report meets that restatement; it drops the 7-day duration, which was shown directly only for .107 (same process since 13 December).

## Counter-search
Searched: the .107 hub journal for 20 to 24 December in per-day slices with the criterion's own pattern; both .107 rpc-audit files; hub.capabilities on .107, .121, .122 and .132; the router source at build 529324fa3 for surviving handlers; SSH to .121 and .122
Found: 0 matching journal lines in about 552,000; 0 legacy rows in the audit files; no retired method on any of the four hubs; no surviving handler; no usable shell on .121 or .122, so their journals and hub start times are unseen

## Change-my-mind
The criterion's journalctl command returning nothing on .107, .121 and .122 with each journal's first entry at least 7 days old.
===END===

Notes
- The journal check is meaningful: server.rs calls warn_if_legacy for each dispatched request, so a legacy call would log a line holding the method name.
- Slices: Dec 20 107489 lines, Dec 21 118267, Dec 22 119575, Dec 23 121122, Dec 24 86143 (partial day); literal-match 0 in each.
- The commits the task cites (f7b8d057, 01931f1f) do not resolve in this repository. The matching commits are ea0ea4146 (handlers deleted) and b2df28667 (flag scrubbed); both are ancestors of the running build 529324fa3 (committed 2026-12-13).
- SSH to .121: permission denied. SSH to .122: a non-shell reply, not used. Reading the remote journals through termlink remote exec was not attempted.
- The capabilities script starts "termlink mcp serve", calls termlink_remote_call with hub.capabilities per hub, and prints the method count, any retired names, any inbox/broadcast names, features.legacy_primitives and hub_version.
