===VERDICT===
format: verdict/1
task: T-1633
reviewer: reviewer-judge-t-1633-r5-claude-code-9d9457daa707:claude-code
round: 1
vote: amber
failed: [1]

## AC1 Startup warning visible on .122 when the env is forgotten
Vote: amber
Evidence: "TERMLINK_RUNTIME_DIR=/var/lib/termlink"
Location: command: termlink remote exec ring20-management tl-lbcpm7xr 'tr "\0" "\n" </proc/$(systemctl show -p MainPID --value termlink-hub)/environ | grep ^TERMLINK_RUNTIME_DIR'
Evidence: "2026-05-15T20:10:25.444479Z  INFO termlink_hub::server: Hub listening on Unix path=/var/lib/termlink/hub.sock"
Location: command: termlink remote exec ring20-management tl-lbcpm7xr 'head -12 /var/log/termlink-hub.relaunch.log' | sed 's/\x1b\[[0-9;]*m//g'
Evidence: "0"
Location: command: termlink remote exec ring20-management tl-lbcpm7xr 'grep -a -c "TERMLINK_RUNTIME_DIR" /var/log/termlink-hub.relaunch.log'
Evidence: "-- No entries --"
Location: command: termlink remote exec ring20-management tl-lbcpm7xr 'journalctl -u termlink-hub --no-pager --grep "TERMLINK_RUNTIME_DIR unset"'
Rule: criterion: "the warning is visible in hub stderr/journal if the operator forgets to set the env"; Expected: "If env is set correctly, NO warning appears."
Conclusion: The .122 starts whose logs survive had the env path set and logged no warning, so the silent half is observed, but no .122 start with the env unset exists, so the visible-warning half has no observed outcome.
Guidance: Missing is a log line from a .122 hub start with TERMLINK_RUNTIME_DIR unset; none exists, and the "next .122 deploy (post-bake)" wording is out of date (that deploy was 2026-05-15, and .122 now runs under a systemd unit that sets the env).
  PROPOSED RESTATEMENT: [REVIEW] The hub binary deployed on .122 contains the volatile-runtime-dir startup warning, .122 hub starts with TERMLINK_RUNTIME_DIR set log no such warning, and the env-unset case is proven by the runtime_dir_warn unit tests rather than by a deliberate misconfiguration of the live hub.
  The evidence in this report meets that restatement.

## Counter-search
Searched: for a live warning line, the .122 journal, /var/log/termlink-hub.log and /var/log/termlink-hub.relaunch.log; for a reason the warning could not reach the log, the deployed binary, the call site and the tracing setup
Found: no warning line in any of the three; nothing suggesting the warning is broken (deployed binary contains the text, it is called first in run_with_tcp, tracing writes to stderr, 7 of 7 runtime_dir_warn tests pass)

## Change-my-mind
A .122 hub log line reading "Hub starting with TERMLINK_RUNTIME_DIR unset" from a start without the env would make this green; such a start with no line would make it red.
===END===

Notes
- Seat ran on .107; .122 (hostname ring20-manager) was read over the project's configured hub profile with read-only commands. No hub was started, stopped or reconfigured.
- Starts seen in the .122 file logs: 2026-05-15, 2026-07-04, 2026-09-01, all on /var/lib/termlink/hub.sock, none with the warning. WARN lines from termlink_hub::server do appear in relaunch.log, so that log would have carried it.
- Limit: the current service started 2026-12-13 15:15:53 UTC, but the .122 journal now begins 2026-12-23T22:07:52, so the startup lines of the current process have rotated out. The empty journal search says nothing about that start; its environment (env set) is what was observed.
- Deployed binary on .122: termlink 0.12.13+740.g529324fa3, contains the warning text (grep -a -c gives 1).
- Code: crates/termlink-hub/src/server.rs:61-87 (predicate and text, names /var/lib/termlink), :575 (call); stderr writer at crates/termlink-cli/src/main.rs:61-62.
- Unit tests run by this seat in the working tree: cargo test -p termlink-hub --lib runtime_dir_warn, 7 passed, 0 failed.
- Separate from this criterion: ticked Agent AC #7 still says the warning is silent when uid != 0; T-2734 deliberately reversed that.
