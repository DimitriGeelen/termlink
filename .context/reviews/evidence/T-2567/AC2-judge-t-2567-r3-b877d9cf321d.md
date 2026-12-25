===VERDICT===
format: verdict/1
task: T-2567
reviewer: reviewer-judge-t-2567-r3-b877d9cf321d
round: 1
vote: red
failed: [2]

## AC2 Consumer-contract audit
Vote: red
Evidence: "**Evidence:** Four `executor::execute` call sites exist —"
Location: .tasks/active/T-2567-design-should-exec-truncated-output-forc.md:251
Evidence: "Ok(stdout)"
Location: crates/termlink-cli/src/commands/push.rs:241
Evidence: "NOTE: `ok` here means"
Location: crates/termlink-mcp/src/tools.rs:3283
Rule: criterion: "enumerate every exec / termlink_run / batch_run caller and confirm each checks truncated alongside exit_code (or would be protected by the forced -1). List the unprotected callers."
Conclusion: The task lists only the four direct executor call sites and one text-mode surface, omitting the command.execute RPC consumers such as push.rs exec_rpc and MCP batch_exec, so neither the enumeration nor the unprotected list is complete.
Guidance: Add a caller table to the task. Missing in-tree consumers: CLI exec (session.rs:1473), remote exec (remote.rs:2197), push exec_rpc (push.rs:231), MCP termlink_exec (tools.rs:12894), termlink_batch_exec (tools.rs:16033), termlink_remote_exec (tools.rs:16813), and the shell callers listed in this report's notes. Mark termlink_batch_exec and termlink_remote_exec as not protected at the ok level by a forced -1. Correct the label of execution.rs:76, which is termlink run, not termlink exec, and the stale line numbers.

## Counter-search
Searched: the whole task file for any other caller list; crates for every command.execute and executor::execute use; tracked scripts for termlink exec, remote exec and run, and for any check of truncated
Found: no fuller audit; the only caller found that decides on truncated is scripts/session-selftest.sh:177-179, as the task says

## Change-my-mind
A caller list in the task that covers the six command.execute consumers and the shell callers, each marked protected or unprotected.
===END===

Notes: consumers found by this review (grep-based; not a proof of completeness)

| Consumer | Checks truncated? | Protected by forced -1? |
|---|---|---|
| CLI run, execution.rs:76 (text and --json) | no; --json forwards it | yes |
| CLI exec, session.rs:1473 (text and --json) | no; --json forwards it | yes |
| CLI remote exec, remote.rs:2197 (text and --json) | no; --json forwards it | yes |
| CLI push exec_rpc, push.rs:231 | no; field dropped | yes |
| session RPC handler, handler.rs:533 | forwards it | exit_code yes |
| MCP termlink_run, tools.rs:13358 | forwards it | yes |
| MCP termlink_batch_run, tools.rs:16337 | forwards it | yes |
| MCP termlink_exec, tools.rs:12894 | forwards it | yes |
| MCP termlink_batch_exec, tools.rs:16033 / 3668 | forwards it | NO at ok level: ok is true on any RPC success, and the rollup counts it as succeeded |
| MCP termlink_remote_exec, tools.rs:16813 / 16816 | forwards it inside result | NO at ok level: ok is hardcoded true |

Shell callers that do not check truncated:
- Read ok or the exit code, so a forced -1 would reach them: scripts/notify-rail-e2e.sh:173, scripts/hub-binary-swap.sh:106, scripts/fleet-deploy-binary.sh:106, agents/mesh/dispatch.sh:138 and :149, .agentic-framework/lib/consumer-recover.sh:129 and :152 (returns rc to its callers).
- Discard the exit code, so a forced -1 would NOT reach them: scripts/check-vendored-arc-rollout.sh:120 (pipe to head), scripts/field-heartbeat.sh:67, :85, :91, scripts/t1438-checkin.sh:39. Their expected output is tiny, so practical exposure is low.
- Seen in grep but not read in detail: scripts/fleet-token-remint.sh:163, runme.sh:2479, scripts/notify-rail-e2e.sh:517 and :642, tests/e2e/*.sh.

Out-of-repo consumers were not examined.
