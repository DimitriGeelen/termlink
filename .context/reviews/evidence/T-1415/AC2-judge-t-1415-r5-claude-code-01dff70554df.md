===VERDICT===
format: verdict/1
task: T-1415
reviewer: rung-5-panel:claude-code
round: 1
vote: green
failed: []

## AC2 Bake metric is clean on the production hubs
Vote: green
Evidence: ""total_legacy": 0,"
Location: command: termlink fleet doctor --legacy-usage --json
Evidence: "hub     192.168.10.107:9100 workstation-107-public 0.12.13+740.g529324fa3 total_legacy=0 audit_present=True last_legacy_ts_ms=None window_seconds=604800"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:802
Evidence: "hub     192.168.10.121:9100 ring20-dashboard 0.12.13+740.g529324fa3 total_legacy=0 audit_present=True last_legacy_ts_ms=None window_seconds=604800"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:803
Evidence: "hub     192.168.10.122:9100 ring20-management 0.12.13+740.g529324fa3 total_legacy=0 audit_present=True last_legacy_ts_ms=None window_seconds=604800"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:804
Rule: criterion title (restated 2026-12-24): "termlink fleet doctor --legacy-usage --json reports total_legacy 0 for each production hub (.107, .121, .122) over the audit log that hub retains"
Conclusion: The named command reports total_legacy 0 with an audit log present for .107, .121 and .122, both in the operator's recorded run and in my own live run.

## Counter-search
Searched: every hub block and the legacy_summary of my live run, the operator's runme log, the retained .107 rpc-audit.jsonl and rpc-audit.jsonl.1 for the retired method names, and the method list the metric counts in crates/termlink-hub/src/rpc_audit.rs
Found: no legacy rows and no hub with legacy traffic; the fleet-wide summary verdict is UNCERTAIN, with node1-pool at 192.168.10.122:19100 listed as unsupported

## Change-my-mind
A termlink fleet doctor --legacy-usage --json run in which 192.168.10.107:9100, 192.168.10.121:9100 or 192.168.10.122:9100 shows total_legacy above 0 or audit_present false.
===END===

Notes
- Live run 2026-12-27, snapshot 1798379121376: the three production hubs each returned total_legacy 0, audit_present true, by_method empty, last_legacy_ts_ms null.
- The operator's run is confirmed in .context/working/runme-logs/runme-20261224T214259Z-1962506.log lines 440-442, finished rc=0 at line 452.
- window_seconds 604800 is the requested window, not the coverage. The .107 logs rotate and hold only hours; the restated title asks for the retained log only.
- node1-pool (192.168.10.122:19100, build 0.12.1084) is unmeasured. The task discloses it and does not count it as one of the named production hubs.
