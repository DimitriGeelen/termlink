===VERDICT===
format: verdict/1
task: T-1426
reviewer: reviewer-judge-t-1426-r5-claude-code-71dda1847092:claude-code
round: 1
vote: green
failed: []

## AC1 Warning is informative without being noisy
Vote: green
Evidence: "[DEPRECATED] termlink remote push — use 'termlink channel post' instead. See T-1166."
Location: command: target/release/termlink remote push 127.0.0.1:1 x --message x --secret <64 zeros> --timeout 2
Evidence: "[DEPRECATED] termlink event broadcast — use 'termlink channel post' instead. See T-1166."
Location: command: target/release/termlink event broadcast topic-x
Evidence: "[DEPRECATED] termlink file send — use 'termlink artifact put' instead. See T-1166."
Location: command: target/release/termlink file send target /tmp/nonexistent
Evidence: "[DEPRECATED] termlink file receive — use 'termlink artifact get' instead. See T-1166."
Location: command: target/release/termlink file receive target --output-dir /tmp/nonexistent-out --timeout 2
Evidence: "[DEPRECATED] termlink inbox status — use 'termlink channel info' instead. See T-1166."
Location: command: target/release/termlink inbox status
Evidence: "[DEPRECATED] termlink inbox list — use 'termlink channel subscribe' instead. See T-1166."
Location: command: target/release/termlink inbox list ring20-management-agent
Evidence: "[DEPRECATED] termlink inbox clear — use 'termlink channel subscribe --cursor' instead. See T-1166."
Location: command: target/release/termlink inbox clear ring20-management-agent
Evidence: "if std::env::var("TERMLINK_NO_DEPRECATION_WARN").ok().as_deref() == Some("1") {"
Location: crates/termlink-cli/src/commands/mod.rs:77
Rule: restated criterion title: each of the seven legacy verbs "prints exactly one [DEPRECATED] line naming a replacement verb that exists, and none with TERMLINK_NO_DEPRECATION_WARN=1"
Conclusion: All seven verbs, run in an empty TERMLINK_RUNTIME_DIR, each printed exactly one line naming a replacement whose --help exits 0, and zero lines with the suppression variable set, which is what the restated title requires.

## Counter-search
Searched: the literal Steps 2 and 4 commands, the --targets variant of event broadcast, stdout as well as stderr, every call site of the helper and every caller of the seven warned functions, and --help of each cited replacement
Found: two old Step 2 literals (remote push x --message x, event broadcast topic-x payload) are refused by argument parsing and print no line, but the restated title supersedes them; each warned function is called only from main.rs, so no double warning; no cited replacement is missing

## Change-my-mind
Any of the seven verbs, run past argument parsing and hub-profile lookup in an empty TERMLINK_RUNTIME_DIR, printing zero or two [DEPRECATED] lines, or a cited replacement being refused as an unrecognized subcommand.
===END===

# Notes

- Binary: existing target/release/termlink, 0.12.13+942.g6f6c63071. I did not rebuild it. git diff 6f6c63071..HEAD over crates/, Cargo.toml and Cargo.lock is empty, and there are no uncommitted changes there.
- Every run used a fresh empty TERMLINK_RUNTIME_DIR and a temporary HOME. No live hub was contacted; behaviour against a running hub was not observed.
- Counts (normal / suppressed): 1 / 0 for all seven verbs, and also for event broadcast --targets nosuch (cites event emit-to).
- remote push with an unknown hub profile name (x y) fails before the warning, so it needs a host:port target. It then prints the line and "Failed to connect to hub".
- The Steps under the criterion still hold the old literals; Step 4 as written prints 0 even without the flag. Judged by the restated title, as the brief says.
