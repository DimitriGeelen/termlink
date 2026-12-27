===VERDICT===
format: verdict/1
task: T-1415
reviewer: rung-5-panel:claude-code
round: 1
vote: green
failed: []

## AC1 Production hubs run without the retired methods
Vote: green
Evidence: "49 methods on each hub. No `event.broadcast`, `inbox.status`, `inbox.list`, `inbox.clear`, `inbox.push` or `file.*`; `legacy_primitives` is false."
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:795
Evidence: ""features": { "legacy_primitives": false },"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:781
Evidence: ""features": {"legacy_primitives": false}, "hub_version": "0.12.13+740.g529324fa3""
Location: command: hub.capabilities JSON-RPC over /var/lib/termlink/hub.sock on .107 (python3 -I unix-socket client)
Evidence: "49 []"
Location: command: the same .107 reply, printing the method count and the list of methods equal to event.broadcast or starting with inbox.
Evidence: ""total_legacy": 0,"
Location: command: termlink fleet doctor --legacy-usage --json
Rule: criterion title (restated 2026-12-24): "hub.capabilities on each hub lists no event.broadcast or inbox.status/list/clear and reports legacy_primitives false, and hub.legacy_usage on each hub reports total_legacy 0 over the audit log it retains"
Conclusion: The recorded live replies for .121 and .122, my own live reply from .107 and my live legacy-usage run over all three hubs show the retired methods absent, legacy_primitives false and total_legacy 0.

## Counter-search
Searched: the full .107 capabilities reply, the recorded method list for .121 and .122 (task lines 781-792), the retained .107 audit logs, the .107 journal, the legacy method list in crates/termlink-hub/src/rpc_audit.rs, and every hub in the fleet doctor output
Found: no retired method and no legacy audit row or matching journal line on .107; a separate pool hub at 192.168.10.122:19100 runs 0.12.1084 and gives no legacy figure

## Change-my-mind
A hub.capabilities reply from .107:9100, .121:9100 or .122:9100 that lists event.broadcast or inbox.status/list/clear, or a non-zero total_legacy from one of them.
===END===

Notes
- Live fleet doctor run 2026-12-27, snapshot 1798379121376: 192.168.10.107:9100, 192.168.10.121:9100 and 192.168.10.122:9100 each returned total_legacy 0, audit_present true, last_legacy_ts_ms null, hub_version 0.12.13+740.g529324fa3.
- I did not repeat hub.capabilities on .121 and .122: those calls are egress-gated. I relied on the replies recorded on 2026-12-24; both hubs still report the same build today.
- The title supersedes the older 7-day clause in Expected. For step 3, the .107 journal has no matching line, but it is retained only from 2026-12-25 04:00. The journals of .121 and .122 were not read.
- 192.168.10.122:19100 (node1-pool) is a second hub on the .122 host. The task discloses it (line 772) and treats the criterion as naming .122:9100; I read it the same way. Its retired-method state is unmeasured.
