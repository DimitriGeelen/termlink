===VERDICT===
format: verdict/1
task: T-1415
reviewer: rung-5-panel:claude-code
round: 1
vote: green
failed: []

## AC1 Production hubs run without the retired methods
Vote: green
Evidence: ""features":{"legacy_primitives":false},"hub_version":"0.12.13+740.g529324fa3""
Location: command: python3 -I -c (JSON-RPC hub.capabilities over the local unix socket /var/lib/termlink/hub.sock on .107)
Evidence: ""event.collect","event.emit_to","event.subscribe","hub.bus_state","hub.capabilities""
Location: command: python3 -I -c (JSON-RPC hub.capabilities over the local unix socket /var/lib/termlink/hub.sock on .107)
Evidence: ""features": { "legacy_primitives": false },"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:781
Evidence: "event.subscribe, hub.bus_state, hub.capabilities, hub.governor_status, hub.key_card_get, hub.key_card_list,"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:789
Evidence: "workstation-107-public 192.168.10.107:9100 0.12.13+740.g529324fa3 total_legacy=0 audit_present=true window_seconds=7776000"
Location: command: termlink fleet doctor --legacy-usage --legacy-window-days 90 --json
Evidence: "ring20-dashboard 192.168.10.121:9100 0.12.13+740.g529324fa3 total_legacy=0 audit_present=true window_seconds=7776000"
Location: command: termlink fleet doctor --legacy-usage --legacy-window-days 90 --json
Evidence: "ring20-management 192.168.10.122:9100 0.12.13+740.g529324fa3 total_legacy=0 audit_present=true window_seconds=7776000"
Location: command: termlink fleet doctor --legacy-usage --legacy-window-days 90 --json
Rule: restated criterion title: "hub.capabilities on each hub lists no event.broadcast or inbox.status/list/clear and reports legacy_primitives false, and hub.legacy_usage on each hub reports total_legacy 0 over the audit log it retains"
Conclusion: The live capabilities reply from .107 and the recorded replies from .121 and .122 list the same 49 methods with none of the retired ones and legacy_primitives false, and hub.legacy_usage read live today reports total_legacy 0 on all three, so every clause of the title holds.

## Counter-search
Searched: the full method lists (live for .107, task lines 777-795 for .121 and .122); router.rs at the running build 529324fa3; both .107 audit files including the rotated .jsonl.1, which hub.legacy_usage does not read; the .107 termlink-hub journal for 7 days; other hubs on the same hosts
Found: no retired method in any list; legacy_primitives is hardcoded false at router.rs:1494 of that build; 0 audit rows and 0 journal lines naming the four methods on .107; a second hub on .122, node1-pool on port 19100, runs old build 0.12.1084 and returns no legacy_usage figure

## Change-my-mind
A hub.capabilities reply from 192.168.10.107, .121 or .122 on port 9100 that lists one of the four retired methods or reports legacy_primitives true, or a non-zero total_legacy from one of them.
===END===

Notes
- Degraded: single-vendor panel. This run cannot satisfy a multi-vendor requirement; the verdict is recorded and reported and the criterion stays open.
- Read live by this seat: hub.capabilities on .107, and hub.legacy_usage on all three hubs. Not read live by this seat: hub.capabilities on .121 and .122. For those I judged the replies recorded in the task on 2026-12-24T20:36Z. They agree with my .107 reply (same 49 methods), and .121 and .122 still report that same build today.
- The fleet doctor lines are the JSON fields condensed with jq (hub, address, hub_version, total_legacy, audit_present, window_seconds).
- The 90-day window is only a filter: it covers whatever log each hub retains, not 90 days of history. The code reads only the current audit file, not the rotated one.
- node1-pool (192.168.10.122:19100) is not covered by this green. The task discloses it and treats .122:9100 as the production hub. I judged on that reading.
- The Steps still carry the older 7-day SSH and journal procedure. The title was restated on 2026-12-24 and supersedes it. The journal was checked on .107 only.
