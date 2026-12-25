# Reviewer evidence — T-2567 AC#2

- dispatch: `judge-t-2567-r3-c9dbc89a75a4`
- worker kind: `codex` (vendor `openai`, model `gpt-6-astra`)
- seat: `codex`
- reviewed revision: `45692684954e21b1adbdb6a602151a4c112b982a`
- recorded by: the dispatch runtime on the worker's behalf (T-3582)
- result.jsonl sha256: `3269f561bbf0bfc821860e629ea5a5534800c2dee2077a628affb201caba1941`
- result.md sha256: `edcae03e881b6c0c73debb4c91608b2d32e5155f2e84251d9272b1d894901efa`

## The worker's verdict block

```
## AC2 Consumer-contract audit
Vote: red
Evidence: "Evidence: Four `executor::execute` call sites exist —"
Location: .tasks/active/T-2567-design-should-exec-truncated-output-forc.md:251
Evidence: "exit_code: status.code().unwrap_or(-1),"
Location: crates/termlink-session/src/executor.rs:229
Evidence: "let exit_code = r.result[\"exit_code\"].as_i64().unwrap_or(-1);"
Location: crates/termlink-cli/src/commands/push.rs:233
Evidence: "if exit_code != 0 {"
Location: crates/termlink-cli/src/commands/push.rs:236
Evidence: "\"ok\": true,"
Location: crates/termlink-mcp/src/tools.rs:3668
Evidence: "let succeeded = results.iter().filter(|r| r[\"ok\"] == true).count();"
Location: crates/termlink-mcp/src/tools.rs:16071
Evidence: "set -u"
Location: scripts/field-heartbeat.sh:28
Evidence: "if echo \"$RESULT\" | grep -q \"Posted to agent-chat-arc\"; then"
Location: scripts/field-heartbeat.sh:97
Evidence: "out=$(\"$TL\" remote exec \"$profile\" \"$sessions\" 'crontab -l 2>/dev/null | grep -i heartbeat; ls /etc/cron.d/ 2>/dev/null | grep -i heartbeat' 2>/dev/null | head -2)"
Location: scripts/check-vendored-arc-rollout.sh:120
Evidence: "if echo \"$out\" | grep -q heartbeat; then"
Location: scripts/check-vendored-arc-rollout.sh:121
Rule: Enumerate every exec / termlink_run / batch_run caller, establish whether it checks truncation or would be protected by forced -1, and list unprotected callers.
Conclusion: The recorded audit enumerates executor entry points rather than all consumers and omits consumers that would remain unprotected even with forced -1.
Guidance: Complete a caller-by-caller inventory, distinguishing field forwarding from checking and current protection from hypothetical protection.
  Verified examples omitted from the audit include CLI session exec (crates/termlink-cli/src/commands/session.rs:1496-1520), remote exec (crates/termlink-cli/src/commands/remote.rs:2201-2225), push's exec_rpc (crates/termlink-cli/src/commands/push.rs:231-241), and notify-rail peer_read (scripts/notify-rail-e2e.sh:173-174). These check exit status or derived ok and would benefit from forced -1; they do not independently reject truncation.
  Explicitly list callers still unprotected by forced -1: scripts/field-heartbeat.sh:91-100 ignores command status and recognizes success from output text; scripts/check-vendored-arc-rollout.sh:120-124 recognizes heartbeat text without checking remote status; scripts/notify-rail-e2e.sh:642-659 ignores the background command's status and decides from a marker.
  Also classify the command.execute consumer in MCP batch_exec: tools.rs:16033-16038 feeds mcp_batch_exec_session_json, whose ok is always true on RPC success, and the rollup counts that field. Forced -1 would not change this transport-success rollup; document its meaning and avoid treating it as command/capture success.
  No wire-behavior decision or implementation change is required to complete this audit.
```

## The worker's full output (result.md)

```
===VERDICT===
format: verdict/1
task: T-2567
reviewer: rung-3-termlink-single-reviewer
round: 1
vote: red
failed: [2]

## AC2 Consumer-contract audit
Vote: red
Evidence: "**Evidence:** Four `executor::execute` call sites exist —"
Location: .tasks/active/T-2567-design-should-exec-truncated-output-forc.md:251
Evidence: "exit_code: status.code().unwrap_or(-1),"
Location: crates/termlink-session/src/executor.rs:229
Evidence: "let exit_code = r.result[\"exit_code\"].as_i64().unwrap_or(-1);"
Location: crates/termlink-cli/src/commands/push.rs:233
Evidence: "if exit_code != 0 {"
Location: crates/termlink-cli/src/commands/push.rs:236
Evidence: "\"ok\": true,"
Location: crates/termlink-mcp/src/tools.rs:3668
Evidence: "let succeeded = results.iter().filter(|r| r[\"ok\"] == true).count();"
Location: crates/termlink-mcp/src/tools.rs:16071
Evidence: "set -u"
Location: scripts/field-heartbeat.sh:28
Evidence: "if echo \"$RESULT\" | grep -q \"Posted to agent-chat-arc\"; then"
Location: scripts/field-heartbeat.sh:97
Evidence: "out=$(\"$TL\" remote exec \"$profile\" \"$sessions\" 'crontab -l 2>/dev/null | grep -i heartbeat; ls /etc/cron.d/ 2>/dev/null | grep -i heartbeat' 2>/dev/null | head -2)"
Location: scripts/check-vendored-arc-rollout.sh:120
Evidence: "if echo \"$out\" | grep -q heartbeat; then"
Location: scripts/check-vendored-arc-rollout.sh:121
Rule: Enumerate every exec / termlink_run / batch_run caller, establish whether it checks truncation or would be protected by forced -1, and list unprotected callers.
Conclusion: The recorded audit enumerates executor entry points rather than all consumers and omits consumers that would remain unprotected even with forced -1.
Guidance: Complete a caller-by-caller inventory, distinguishing field forwarding from checking and current protection from hypothetical protection.
  Verified examples omitted from the audit include CLI session exec (crates/termlink-cli/src/commands/session.rs:1496-1520), remote exec (crates/termlink-cli/src/commands/remote.rs:2201-2225), push's exec_rpc (crates/termlink-cli/src/commands/push.rs:231-241), and notify-rail peer_read (scripts/notify-rail-e2e.sh:173-174). These check exit status or derived ok and would benefit from forced -1; they do not independently reject truncation.
  Explicitly list callers still unprotected by forced -1: scripts/field-heartbeat.sh:91-100 ignores command status and recognizes success from output text; scripts/check-vendored-arc-rollout.sh:120-124 recognizes heartbeat text without checking remote status; scripts/notify-rail-e2e.sh:642-659 ignores the background command's status and decides from a marker.
  Also classify the command.execute consumer in MCP batch_exec: tools.rs:16033-16038 feeds mcp_batch_exec_session_json, whose ok is always true on RPC success, and the rollup counts that field. Forced -1 would not change this transport-success rollup; document its meaning and avoid treating it as command/capture success.
  No wire-behavior decision or implementation change is required to complete this audit.

## Counter-search
Searched: Executor implementation; CLI execution, session, remote, push and shared envelope code; MCP run, exec, batch_run and batch_exec paths; hidden shell/Python/JavaScript/TypeScript files for literal and variable-based exec invocations; session-selftest and notify-rail consumers.
Found: scripts/session-selftest.sh:178 explicitly requires both exit_code 0 and truncated != true. MCP run and batch_run forward truncated and derive ok from exit_code, so forced -1 would protect their success classification. Those positive cases do not cover the omitted consumers above. Review was static and read-only; no project code or live commands were executed.

## Change-my-mind
A complete consumer inventory that includes the identified wrappers and scripts, traces each success decision, and explicitly lists consumers whose output-text, marker, or transport-success checks remain unaffected by forced -1.
===END===
```
