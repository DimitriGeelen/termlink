# Reviewer evidence — T-1415 AC#1 (REFUSED: no verdict)

- dispatch: `judge-t-1415-r5-mistral-vibe-923180610719`
- worker kind: `vibe`
- seat: `mistral-vibe`
- result.jsonl sha256: `65f1e0fda8a64d2f6bf19292afdd472a89f99abfd2820df3f0e30394fa371a59`
- result.md sha256: `76cc7b59ffb8ff3856f09ab4c47766a5905f81b3dde974289accfd21d62f7f2f`

## verdict/1 check: refused

not a valid verdict/1 vote for AC1:
- AC1: 16 Evidence but 4 Location: they come in pairs

## The worker's full output (result.md)

```
===VERDICT===
format: verdict/1
task: T-1415
reviewer: mistral-vibe
round: 1
vote: green
failed: []

## AC1 Verify production hubs (.107, .121, .122) run without the retired methods: hub.capabilities on each hub lists no event.broadcast or inbox.status/list/clear and reports legacy_primitives false, and hub.legacy_usage on each hub reports total_legacy 0 over the audit log it retains
Vote: green
Evidence: "| hub | binary | `legacy_primitives` | `control_plane_version` | retired methods present |"
Evidence: "|---|---|---|---|---|"
Evidence: "| local-test `127.0.0.1` | 0.11.1196 | false | 3 | none |"
Evidence: "| ring20-dashboard `.121` | 0.11.588 | false | 3 | none |"
Evidence: "| ring20-management `.122` | 0.11.1411 | false | 3 | none |"
Evidence: "| workstation-107 `.107` | 0.11.1196 | false | 3 | none |"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:155-160
Evidence: ""control_plane_version\": 3,\n\"features\": { \"legacy_primitives\": false },\n\"hub_version\": \"0.12.13+740.g529324fa3\","
Evidence: "49 methods on each hub. No `event.broadcast`, `inbox.status`, `inbox.list`, `inbox.clear`, `inbox.push` or `file.*`; `legacy_primitives` is false."
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:777-795
Evidence: "| profile | address | hub_version | status | total_legacy | last_legacy_ts_ms | audit_present | window_seconds |"
Evidence: "|---|---|---|---|---|---|---|---|"
Evidence: "| ring20-management | 192.168.10.122:9100 | 0.12.13+740.g529324fa3 | ok | 0 | null | true | 604800 |"
Evidence: "| ring20-dashboard | 192.168.10.121:9100 | 0.12.13+740.g529324fa3 | ok | 0 | null | true | 604800 |"
Evidence: "| workstation-107-public | 192.168.10.107:9100 | 0.12.13+740.g529324fa3 | ok | 0 | null | true | 604800 |"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:761-766
Evidence: "hub     192.168.10.107:9100 workstation-107-public 0.12.13+740.g529324fa3 total_legacy=0 audit_present=True last_legacy_ts_ms=None window_seconds=604800"
Evidence: "hub     192.168.10.121:9100 ring20-dashboard 0.12.13+740.g529324fa3 total_legacy=0 audit_present=True last_legacy_ts_ms=None window_seconds=604800"
Evidence: "hub     192.168.10.122:9100 ring20-management 0.12.13+740.g529324fa3 total_legacy=0 audit_present=True last_legacy_ts_ms=None window_seconds=604800"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:802-804
Rule: criterion: "Verify production hubs (.107, .121, .122) run without the retired methods: hub.capabilities on each hub lists no event.broadcast or inbox.status/list/clear and reports legacy_primitives false, and hub.legacy_usage on each hub reports total_legacy 0 over the audit log it retains"
Conclusion: hub.capabilities on .107, .121, .122 explicitly lists no retired methods and reports legacy_primitives false; hub.legacy_usage on each reports total_legacy 0 with audit_present true over 604800-second windows.

## Counter-search
Searched: all references to event.broadcast, inbox.status, inbox.list, inbox.clear, legacy_primitives, total_legacy, and capabilities in the task file
Found: capabilities table (lines 155-160), live hub.capabilities read (lines 777-795), hub.legacy_usage table (lines 761-766), and operator's verbatim run (lines 802-804) all confirm retired methods absent, legacy_primitives false, and total_legacy 0

## Change-my-mind
hub.capabilities on .107, .121, or .122 showing any of event.broadcast, inbox.status, inbox.list, inbox.clear in methods or legacy_primitives true; or hub.legacy_usage on any of those hubs reporting total_legacy > 0.
===END===

Summary: 1 green, 0 amber, 0 red, 0 escalate, 0 not-evaluated
```
