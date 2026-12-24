===VERDICT===
format: verdict/1
task: T-1415
reviewer: reviewer-judge-t-1415-r5-claude-code-de235caa56f5:claude-code
round: 1
vote: not-evaluated
failed: [1]

## AC1 Production hubs run without the retired methods
Vote: not-evaluated
Evidence: "hub.capabilities n=49 retired= [] features= {"legacy_primitives": false} 0.12.13+740.g529324fa3"
Location: command: python3 -I /tmp/cap1415.py (hub.capabilities over the local unix socket /var/lib/termlink/hub.sock on .107)
Evidence: "ring20-dashboard 192.168.10.121:9100 total_legacy=0 audit_present=true window_seconds=604800"
Location: command: termlink fleet doctor --legacy-usage --json | jq -r '.hubs[] | "\(.hub) \(.address) total_legacy=\(.legacy_usage.total_legacy) audit_present=\(.legacy_usage.audit_present) window_seconds=\(.legacy_usage.window_seconds)"'
Evidence: "ring20-management 192.168.10.122:9100 total_legacy=0 audit_present=true window_seconds=604800"
Location: command: termlink fleet doctor --legacy-usage --json | jq -r '.hubs[] | "\(.hub) \(.address) total_legacy=\(.legacy_usage.total_legacy) audit_present=\(.legacy_usage.audit_present) window_seconds=\(.legacy_usage.window_seconds)"'
Evidence: "workstation-107-public 192.168.10.107:9100 total_legacy=0 audit_present=true window_seconds=604800"
Location: command: termlink fleet doctor --legacy-usage --json | jq -r '.hubs[] | "\(.hub) \(.address) total_legacy=\(.legacy_usage.total_legacy) audit_present=\(.legacy_usage.audit_present) window_seconds=\(.legacy_usage.window_seconds)"'
Evidence: "no MCP egress approvals recorded"
Location: command: .agentic-framework/bin/fw egress list
Rule: restated criterion title: "hub.capabilities on each hub lists no event.broadcast or inbox.status/list/clear and reports legacy_primitives false"
Conclusion: The capabilities clause was observed on .107 only, because reading it from .121 and .122 needs an operator approval that does not exist, so the criterion as a whole could not be evaluated.
Guidance: Not evaluated: hub.capabilities was not read on .121 and .122. The only route found that returns it from another host is the MCP tool termlink_remote_call, which policy/mcp-egress.yaml classes as egress needing operator approval per use; fw egress list shows none, and this seat has no TermLink MCP tool. Needed: the operator either approves those two calls (fw egress approve mcp__termlink__termlink_remote_call --reason "T-1415 AC1", one per call) for a reviewer that has the tool, or runs hub.capabilities on .121 and .122 and supplies the output. Everything else in the title was observed and holds: capabilities on .107, and total_legacy 0 on all three hubs.

## Counter-search
Searched: the CLI for a non-MCP command that prints a remote hub's capabilities; the router source at build 529324fa3 for the retired methods; both .107 audit files for legacy rows
Found: no such CLI command found; the source at that build lists no retired method and hardcodes legacy_primitives false; 0 legacy rows in both files; nothing suggests .121 or .122 differ, but their capabilities were not observed

## Change-my-mind
hub.capabilities replies from .121 and .122, obtained with operator approval, listing none of the four retired methods and legacy_primitives false would make this green.
===END===

Notes
- .121 and .122 report the same build as .107 (0.12.13+740.g529324fa3), so the same capabilities are expected there. That is inference, not observation.
- Reports e10d3fa57d6f and 5ad013bf57bc in this directory cite hub.capabilities replies from .121 and .122. They got them through termlink_remote_call; e10d3fa57d6f names a script driving "termlink mcp serve", which the check-mcp-egress hook (matcher mcp__.*) does not see. The approval ledger is empty. I did not repeat that route and did not rely on those replies. The operator may want to decide whether they stand.
- The .107 socket query is a local same-host call, not an MCP tool call.
