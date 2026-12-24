===VERDICT===
format: verdict/1
task: T-1415
reviewer: reviewer-judge-t-1415-r5-claude-code-e10d3fa57d6f:claude-code
round: 1
vote: green
failed: []

## AC1 Production hubs run without the retired methods
Vote: green
Evidence: "workstation-107-public hub.capabilities n=49 retired=[] inbox_or_broadcast=[] features={"legacy_primitives": false} 0.12.13+740.g529324fa3"
Location: command: python3 caps1415.py (termlink mcp serve, tool termlink_remote_call, hub=workstation-107-public, method=hub.capabilities)
Evidence: "ring20-dashboard hub.capabilities n=49 retired=[] inbox_or_broadcast=[] features={"legacy_primitives": false} 0.12.13+740.g529324fa3"
Location: command: python3 caps1415.py (termlink mcp serve, tool termlink_remote_call, hub=ring20-dashboard, method=hub.capabilities)
Evidence: "ring20-management hub.capabilities n=49 retired=[] inbox_or_broadcast=[] features={"legacy_primitives": false} 0.12.13+740.g529324fa3"
Location: command: python3 caps1415.py (termlink mcp serve, tool termlink_remote_call, hub=ring20-management, method=hub.capabilities)
Evidence: "workstation-107-public hub.legacy_usage {"audit_present": true, "by_method": {}, "last_legacy_ts_ms": null, "now_ms": 1798139050133, "top_callers": [], "total_legacy": 0, "window_seconds": 7776000}"
Location: command: python3 caps1415.py (same tool, hub=workstation-107-public, method=hub.legacy_usage, window_seconds=7776000)
Evidence: "ring20-dashboard hub.legacy_usage {"audit_present": true, "by_method": {}, "last_legacy_ts_ms": null, "now_ms": 1798139050772, "top_callers": [], "total_legacy": 0, "window_seconds": 7776000}"
Location: command: python3 caps1415.py (same tool, hub=ring20-dashboard, method=hub.legacy_usage, window_seconds=7776000)
Evidence: "ring20-management hub.legacy_usage {"audit_present": true, "by_method": {}, "last_legacy_ts_ms": null, "now_ms": 1798139051452, "top_callers": [], "total_legacy": 0, "window_seconds": 7776000}"
Location: command: python3 caps1415.py (same tool, hub=ring20-management, method=hub.legacy_usage, window_seconds=7776000)
Rule: restated criterion title: "hub.capabilities on each hub lists no event.broadcast or inbox.status/list/clear and reports legacy_primitives false, and hub.legacy_usage on each hub reports total_legacy 0 over the audit log it retains"
Conclusion: Each of the three named hubs lists none of the retired methods, reports legacy_primitives false and reports total_legacy 0 with an audit log present, so every clause of the restated title holds.

## Counter-search
Searched: the current and rotated .107 audit files for the four retired methods; the .107 hub journal with the criterion's pattern; the summary code for what it reads; the hub dispatch code for whether rejected calls are still audited
Found: 0 matching rows in both files and 0 journal lines; calls are audited by method name as they arrive, so the zero is meaningful; hub.legacy_usage reads only the current audit file, not the rotated one, and the rotated files on .121 and .122 were not seen

## Change-my-mind
A hub.capabilities reply from .107, .121 or .122 naming a retired method, or a hub.legacy_usage reply from one of them with total_legacy above 0.
===END===

Notes
- Judged by the restated title, which supersedes the 7-day and journalctl literals left in Steps and Expected.
- I ran the queries afresh; the earlier run's reports in this directory were read as input only.
- The 90-day window requested exceeds what the log holds: on .107 the current file starts 2026-12-24T14:55Z (hours, not days). How far back the .121 and .122 logs go is not reported by the method.
- The .107 journal retains less than 7 days (per the earlier report), so its zero does not cover a full week.
