# Reviewer evidence — T-1415 AC#1

- dispatch: `judge-t-1415-r5-opencode-9ffd2ce3a74e`
- worker kind: `opencode` (vendor `zai`, model `zai-coding-plan/glm-5.4`)
- seat: `opencode`
- reviewed revision: `155d93d6361aaa37385d8175a2719d25ba6648b4`
- recorded by: the dispatch runtime on the worker's behalf (T-3582)
- result.jsonl sha256: `d22bb88ac253584993a0f11b59a674079e69b6cbcbc5ed4a6cd1c4345cdf7dd1`
- result.md sha256: `42eda4af58ccf6516a2710159d2d80d14a57bfd5871dac693ccc22ccda48ae8f`

## The worker's verdict block

```
## AC1 Hubs .107/.121/.122 serve no retired methods (capabilities + legacy_usage)
Vote: green
Evidence: "  \"features\": { \"legacy_primitives\": false },"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:781 (hub.capabilities replies from .121 and .122, operator one-use egress approval action 45)
Evidence: "\"methods\": [ agent.find_idle, artifact.get, artifact.put, channel.claim, channel.claims, channel.claims_summary,
    channel.create, channel.cv_keys, channel.delete, channel.force_release, channel.list, channel.post,
    channel.receipts, channel.release, channel.renew, channel.set_retention, channel.subscribe, channel.sweep,
    channel.transfer_claim, channel.trim, dialog.presence, dispatch.ack, dispatch.allocate, dispatch.answer,
    dispatch.ask, dispatch.get, dispatch.stats, dispatch.stop, dispatch.transition, event.collect, event.emit_to,
    event.subscribe, hub.bus_state, hub.capabilities, hub.governor_status, hub.key_card_get, hub.key_card_list,
    hub.key_card_mode, hub.key_card_put, hub.legacy_usage, hub.version, orchestrator.bypass_invalidate,
    orchestrator.bypass_status, orchestrator.route, session.deregister_remote, session.discover, session.heartbeat,
    session.register_remote, session.whoami ]"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:784-792
Evidence: "        \"legacy_primitives\": false,"
Location: crates/termlink-hub/src/router.rs:1494 (features object in handle_hub_capabilities is a literal, no runtime input)
Evidence: "| workstation-107 `.107` | 0.11.1196 | false | 3 | none |"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:162 (hub.capabilities probed on .107, 2026-08-20)
Evidence: "      \"hub\": \"workstation-107-public\",
      \"hub_version\": \"0.12.13+740.g529324fa3\",
      \"latency_ms\": 42,
      \"legacy_usage\": {
        \"audit_present\": true,
        \"by_method\": {},
        \"last_legacy_ts_ms\": null,
        \"now_ms\": 1798379498360,
        \"top_callers\": [],
        \"total_legacy\": 0,
        \"window_seconds\": 604800"
Location: command: /root/.local/bin/termlink fleet doctor --legacy-usage --json (run 2026-12-27 from .107; workstation-107-public 192.168.10.107:9100; the legacy_usage block is the hub.legacy_usage result, crates/termlink-cli/src/commands/remote.rs:5359)
Evidence: "      \"hub\": \"ring20-dashboard\",
      \"hub_id\": \"1389a831016c4bf1\",
      \"hub_version\": \"0.12.13+740.g529324fa3\",
      \"latency_ms\": 43,
      \"legacy_usage\": {
        \"audit_present\": true,
        \"by_method\": {},
        \"last_legacy_ts_ms\": null,
        \"now_ms\": 1798379497280,
        \"top_callers\": [],
        \"total_legacy\": 0,
        \"window_seconds\": 604800"
Location: command: /root/.local/bin/termlink fleet doctor --legacy-usage --json (ring20-dashboard 192.168.10.121:9100)
Evidence: "      \"hub\": \"ring20-management\",
      \"hub_id\": \"22c19fedafd73da2\",
      \"hub_version\": \"0.12.13+740.g529324fa3\",
      \"latency_ms\": 42,
      \"legacy_usage\": {
        \"audit_present\": true,
        \"by_method\": {},
        \"last_legacy_ts_ms\": null,
        \"now_ms\": 1798379497994,
        \"top_callers\": [],
        \"total_legacy\": 0,
        \"window_seconds\": 604800"
Location: command: /root/.local/bin/termlink fleet doctor --legacy-usage --json (ring20-management 192.168.10.122:9100)
Evidence: "  hub     192.168.10.107:9100 workstation-107-public 0.12.13+740.g529324fa3 total_legacy=0 audit_present=True last_legacy_ts_ms=None window_seconds=604800"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:802 (operator's own run, runme action 46)
Rule: criterion: "hub.capabilities on each hub lists no event.broadcast or inbox.status/list/clear and reports legacy_primitives false, and hub.legacy_usage on each hub reports total_legacy 0 over the audit log it retains" (Restated 2026-12-24, V-20261224-0c24a35b; the title supersedes the SSH/journalctl steps)
Conclusion: The recorded live hub.capabilities replies from .121 and .122 carry legacy_primitives false and a 49-name methods list with no event.broadcast or inbox.status/list/clear that matches the literal list in router.rs:1436-1494, all three hubs read today on that same build 0.12.13+740.g529324fa3, and hub.legacy_usage returned audit_present true with total_legacy 0 on .107, .121 and .122 both in my run and in the operator's run, so the clause holds.
```

## The worker's full output (result.md)

```
I reviewed the recorded evidence (task file lines 155-203, 753-808), verified it against the source (`handle_hub_capabilities`, `handle_hub_legacy_usage`, the fleet doctor probe), and took one read-only observation myself from the .107 host: `/root/.local/bin/termlink fleet doctor --legacy-usage --json` (no `--auto-heal`, `--watch`, `--notify` or `--save-snapshot`). No file in the export was modified.

```
===VERDICT===
format: verdict/1
task: T-1415
reviewer: opencode (rung-5-panel:opencode)
round: 1
vote: green
failed: []

## AC1 Hubs .107/.121/.122 serve no retired methods (capabilities + legacy_usage)
Vote: green
Evidence: "  \"features\": { \"legacy_primitives\": false },"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:781 (hub.capabilities replies from .121 and .122, operator one-use egress approval action 45)
Evidence: "\"methods\": [ agent.find_idle, artifact.get, artifact.put, channel.claim, channel.claims, channel.claims_summary,
    channel.create, channel.cv_keys, channel.delete, channel.force_release, channel.list, channel.post,
    channel.receipts, channel.release, channel.renew, channel.set_retention, channel.subscribe, channel.sweep,
    channel.transfer_claim, channel.trim, dialog.presence, dispatch.ack, dispatch.allocate, dispatch.answer,
    dispatch.ask, dispatch.get, dispatch.stats, dispatch.stop, dispatch.transition, event.collect, event.emit_to,
    event.subscribe, hub.bus_state, hub.capabilities, hub.governor_status, hub.key_card_get, hub.key_card_list,
    hub.key_card_mode, hub.key_card_put, hub.legacy_usage, hub.version, orchestrator.bypass_invalidate,
    orchestrator.bypass_status, orchestrator.route, session.deregister_remote, session.discover, session.heartbeat,
    session.register_remote, session.whoami ]"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:784-792
Evidence: "        \"legacy_primitives\": false,"
Location: crates/termlink-hub/src/router.rs:1494 (features object in handle_hub_capabilities is a literal, no runtime input)
Evidence: "| workstation-107 `.107` | 0.11.1196 | false | 3 | none |"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:162 (hub.capabilities probed on .107, 2026-08-20)
Evidence: "      \"hub\": \"workstation-107-public\",
      \"hub_version\": \"0.12.13+740.g529324fa3\",
      \"latency_ms\": 42,
      \"legacy_usage\": {
        \"audit_present\": true,
        \"by_method\": {},
        \"last_legacy_ts_ms\": null,
        \"now_ms\": 1798379498360,
        \"top_callers\": [],
        \"total_legacy\": 0,
        \"window_seconds\": 604800"
Location: command: /root/.local/bin/termlink fleet doctor --legacy-usage --json (run 2026-12-27 from .107; workstation-107-public 192.168.10.107:9100; the legacy_usage block is the hub.legacy_usage result, crates/termlink-cli/src/commands/remote.rs:5359)
Evidence: "      \"hub\": \"ring20-dashboard\",
      \"hub_id\": \"1389a831016c4bf1\",
      \"hub_version\": \"0.12.13+740.g529324fa3\",
      \"latency_ms\": 43,
      \"legacy_usage\": {
        \"audit_present\": true,
        \"by_method\": {},
        \"last_legacy_ts_ms\": null,
        \"now_ms\": 1798379497280,
        \"top_callers\": [],
        \"total_legacy\": 0,
        \"window_seconds\": 604800"
Location: command: /root/.local/bin/termlink fleet doctor --legacy-usage --json (ring20-dashboard 192.168.10.121:9100)
Evidence: "      \"hub\": \"ring20-management\",
      \"hub_id\": \"22c19fedafd73da2\",
      \"hub_version\": \"0.12.13+740.g529324fa3\",
      \"latency_ms\": 42,
      \"legacy_usage\": {
        \"audit_present\": true,
        \"by_method\": {},
        \"last_legacy_ts_ms\": null,
        \"now_ms\": 1798379497994,
        \"top_callers\": [],
        \"total_legacy\": 0,
        \"window_seconds\": 604800"
Location: command: /root/.local/bin/termlink fleet doctor --legacy-usage --json (ring20-management 192.168.10.122:9100)
Evidence: "  hub     192.168.10.107:9100 workstation-107-public 0.12.13+740.g529324fa3 total_legacy=0 audit_present=True last_legacy_ts_ms=None window_seconds=604800"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:802 (operator's own run, runme action 46)
Rule: criterion: "hub.capabilities on each hub lists no event.broadcast or inbox.status/list/clear and reports legacy_primitives false, and hub.legacy_usage on each hub reports total_legacy 0 over the audit log it retains" (Restated 2026-12-24, V-20261224-0c24a35b; the title supersedes the SSH/journalctl steps)
Conclusion: The recorded live hub.capabilities replies from .121 and .122 carry legacy_primitives false and a 49-name methods list with no event.broadcast or inbox.status/list/clear that matches the literal list in router.rs:1436-1494, all three hubs read today on that same build 0.12.13+740.g529324fa3, and hub.legacy_usage returned audit_present true with total_legacy 0 on .107, .121 and .122 both in my run and in the operator's run, so the clause holds.

## AC2 Bake metric clean: fleet doctor --legacy-usage total_legacy 0 on .107/.121/.122
Vote: green
Evidence: "  hub     192.168.10.121:9100 ring20-dashboard 0.12.13+740.g529324fa3 total_legacy=0 audit_present=True last_legacy_ts_ms=None window_seconds=604800"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:803 (operator's own run, runme action 46)
Evidence: "  hub     192.168.10.122:9100 ring20-management 0.12.13+740.g529324fa3 total_legacy=0 audit_present=True last_legacy_ts_ms=None window_seconds=604800"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:804 (operator's own run, runme action 46)
Evidence: "  OK      .107, .121 and .122 report total_legacy 0 with audit present; raw output kept at /opt/termlink/.context/working/t1415-legacy-usage-operator.json"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:805
Evidence: "        \"audit_present\": true,
        \"by_method\": {},
        \"last_legacy_ts_ms\": null,
        \"top_callers\": [],
        \"total_legacy\": 0,
        \"window_seconds\": 604800"
Location: command: /root/.local/bin/termlink fleet doctor --legacy-usage --json (run 2026-12-27 from .107; _snapshot_ts_ms 1798379498496; identical legacy_usage blocks on 192.168.10.107:9100, 192.168.10.121:9100 and 192.168.10.122:9100)
Evidence: "                            json!({\"window_seconds\": legacy_window_days * 86400}),"
Location: crates/termlink-cli/src/commands/remote.rs:5361 (the probe calls hub.legacy_usage on each hub; result inserted at remote.rs:5418)
Evidence: "        \"audit_present\": audit_present,
        \"total_legacy\": total,"
Location: crates/termlink-hub/src/rpc_audit.rs:533-534 (total_legacy counts legacy-method rows in the hub's retained rpc-audit.jsonl, rpc_audit.rs:426-442)
Rule: criterion: "termlink fleet doctor --legacy-usage --json reports total_legacy 0 for each production hub (.107, .121, .122) over the audit log that hub retains" (Restated 2026-12-24, V-20261224-5cb856bb; the title supersedes the fw metrics api-usage steps)
Conclusion: The exact command named by the criterion, run read-only today, reports audit_present true and total_legacy 0 with empty by_method on .107, .121 and .122, matching the operator's own run recorded at task lines 802-805, so the clause holds.

## Counter-search
Searched: my own fleet doctor output for any named hub with total_legacy above 0, a non-empty by_method, last_legacy_ts_ms set, or audit_present false; router.rs handle_hub_capabilities and the route() arms for any path by which build 0.12.13+740.g529324fa3 could advertise or serve a retired method; the task record for a hub.capabilities reply from .107 on the current build; every hub in ~/.termlink/hubs.toml.
Found: all three named hubs are clean and on the same build; the capabilities reply is a build constant (49 literal names, legacy_primitives literal false) so the .107 reply on the current build is established by the same-build hub_version read today plus the 2026-08-20 .107 probe on 0.11.1196 (task line 162), not by a December reply of its own. Outside the named hubs: node1-pool (192.168.10.122:19100, build 0.12.1084) returned "audit_unsupported": true because the local token carries scope 'interact', below the 'execute' this command asks for, so the fleet-level verdict field reads UNCERTAIN; the task disclosed this at line 772 and whether node1-pool still serves retired methods remains unmeasured. Local `termlink hub status` reports a stale pidfile (PID 2586208 dead) while the hub answers on :9100; nothing was cleaned up.

## Change-my-mind
A hub.capabilities reply from .107, .121 or .122 that lists event.broadcast or inbox.status, inbox.list or inbox.clear, or reports features.legacy_primitives true; or a hub.legacy_usage result with audit_present true and total_legacy above 0 on any of the three.
===END===
```

Summary: 2 green, 0 amber, 0 red, 0 escalate, 0 not-evaluated
```
