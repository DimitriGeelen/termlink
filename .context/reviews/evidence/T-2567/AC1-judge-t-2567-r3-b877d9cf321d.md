===VERDICT===
format: verdict/1
task: T-2567
reviewer: reviewer-judge-t-2567-r3-b877d9cf321d
round: 1
vote: escalate
failed: [1]

## AC1 Decide whether truncated forces exit_code -1
Vote: escalate
Evidence: "exit_code: status.code().unwrap_or(-1),"
Location: crates/termlink-session/src/executor.rs:229
Evidence: "ok True exit_code 0 truncated True 16777216"
Location: command: termlink run --json sh -c '(sleep 0.3; head -c 30000000 /dev/zero) & exit 0'
Evidence: "demonstrated silent-data-loss path is a sovereignty call, not a code reading."
Location: .tasks/active/T-2567-design-should-exec-truncated-output-forc.md:283
Rule: criterion: "Decide: should execute_capped force exit_code = -1 (or a distinct sentinel) whenever truncated == true"; operator ruling: project-direction calls go to the human
Conclusion: No decision is recorded and the code still returns the child's real code, so what remains is a choice to change the published command.execute wire contract for consumers nobody has enumerated, which is the operator's call.
Guidance: Operator, please choose: force -1, distinct sentinel, or keep and document. My technical opinion supports forcing -1: I reproduced truncated:true with ok:true and exit_code:0, and text mode exits 0 with no truncation notice. Forcing -1 alone does not fix MCP termlink_batch_exec and termlink_remote_exec, which report ok:true whatever the exit code; include them in the build task. Record the choice under Decisions.

## Counter-search
Searched: the task's Decisions and Decision sections, git log for T-2567 and for executor.rs, .context/project/decisions.yaml, and .tasks for an existing ruling or build task
Found: no ruling and no build task; the Decisions sections hold only the template; the Recommendation says GO but expressly leaves the decision to the operator

## Change-my-mind
A recorded operator decision on this wire-behaviour question, in the task's Decisions section or in decisions.yaml.
===END===

Notes
- The command output quoted above is the --json envelope reduced by a small python filter to ok, exit_code, truncated and stdout length. Installed binary: termlink 0.12.13+740.g529324fa3; executor.rs and execution.rs are unchanged between that commit and the reviewed revision.
- Text mode, same command: 16777216 bytes on stdout, rc 0.
- The defect is wider than the "~64 KiB band" the task describes: when the shell exits 0 and a background child holds the pipe, truncation gives exit_code 0 however large the output is (30 MB here).
- Foreground producers slightly over the cap (16778000 and 16777217 bytes) gave -1 in all 18 runs, so I did not reproduce the foreground race itself.
