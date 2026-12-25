===VERDICT===
format: verdict/1
task: T-1633
reviewer: reviewer-judge-t-1633-r5-claude-code-dfbb1a57efae:claude-code
round: 1
vote: green
failed: []

## AC1 Warning in the .122 binary, silent with env set, env-unset case unit-tested
Vote: green
Evidence: "1"
Location: command: termlink remote exec ring20-management tl-lbcpm7xr 'grep -a -c "Hub starting with TERMLINK_RUNTIME_DIR unset" /proc/$(systemctl show -p MainPID --value termlink-hub)/exe'
Evidence: "TERMLINK_RUNTIME_DIR=/var/lib/termlink"
Location: command: termlink remote exec ring20-management tl-lbcpm7xr 'tr "\0" "\n" </proc/$(systemctl show -p MainPID --value termlink-hub)/environ | grep ^TERMLINK_RUNTIME_DIR'
Evidence: "2026-09-01T10:53:15.242946Z  INFO termlink_hub::server: Hub listening on Unix path=/var/lib/termlink/hub.sock"
Location: command: termlink remote exec ring20-management tl-lbcpm7xr 'grep -a -h "Hub listening on Unix" /var/log/termlink-hub*.log' | sed 's/\x1b\[[0-9;]*m//g'
Evidence: "/var/log/termlink-hub.log:0"
Location: command: termlink remote exec ring20-management tl-lbcpm7xr 'grep -a -c "TERMLINK_RUNTIME_DIR unset" /var/log/termlink-hub*.log'
Evidence: "/var/log/termlink-hub.relaunch.log:0"
Location: command: termlink remote exec ring20-management tl-lbcpm7xr 'grep -a -c "TERMLINK_RUNTIME_DIR unset" /var/log/termlink-hub*.log'
Evidence: "test server::tests::runtime_dir_warn::warns_when_root_and_tmp_and_env_unset ... ok"
Location: command: cargo test -p termlink-hub --lib runtime_dir_warn
Evidence: "test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 679 filtered out; finished in 0.00s"
Location: command: cargo test -p termlink-hub --lib runtime_dir_warn
Rule: criterion title as restated 2026-12-25: "The hub binary deployed on .122 contains the volatile-runtime-dir startup warning, .122 hub starts with TERMLINK_RUNTIME_DIR set log no such warning, and the env-unset case is proven by the runtime_dir_warn unit tests"
Conclusion: The executable the live .122 hub is running contains the warning text, the three .122 starts preserved in its file logs came up on /var/lib/termlink with no warning, and the env-unset unit test passes, so all three clauses hold.

## Counter-search
Searched: the .122 hub file logs and journal for any warning line; whether those logs would carry a WARN; the lines before each "Hub listening" entry; the call site and the unit-test assertions; whether the current process's own startup lines survive
Found: no warning line; WARN lines from termlink_hub::server do appear in both file logs, so silence is meaningful; the check runs first in run_with_tcp (server.rs:575); the test asserts it fires with the env removed. One gap: the startup lines of the current process (started 2026-12-13) are gone, because the journal now begins 2026-12-23

## Change-my-mind
A .122 hub start with TERMLINK_RUNTIME_DIR set whose log contains "Hub starting with TERMLINK_RUNTIME_DIR unset", or a count of 0 for that text in the running .122 executable.
===END===

Notes
- Observed from .107 through the project's configured hub profile, read-only commands only. Remote host confirmed: hostname ring20-manager, address 192.168.10.122. Nothing was started, stopped or reconfigured.
- Starts preserved in the file logs: 2026-05-15T20:10:25Z, 2026-07-04T11:31:41Z, 2026-09-01T10:53:15Z.
- Limits: (1) the current process's startup log is not observable (journal rotated); only its environment, set to /var/lib/termlink, is. The code returns before the warning whenever the variable is set (server.rs:61-64). (2) The env of the three older starts is inferred from their /var/lib/termlink socket path: discovery.rs has no built-in /var/lib/termlink default. (3) I did not independently verify which binary versions made those older starts; the task log says the 2026-05-15 one already contained the warning.
- The unit test exercises the predicate function (its return value); the emitted line itself has not been seen live on .122, which the restated criterion explicitly accepts.
- Judged by the restated title; the older Steps/Expected text is superseded.
- bin/fw from the brief does not exist in this repo; .agentic-framework/bin/fw was used.
- Outside this criterion: ticked Agent AC #7 still says the warning is silent when uid != 0; T-2734 deliberately reversed that.
