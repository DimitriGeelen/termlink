# Reviewer evidence — T-1633 AC#1

- dispatch: `judge-t-1633-r5-opencode-fix-16e6f4424554`
- worker kind: `opencode` (vendor `zai`, model `zai-coding-plan/glm-5.4`)
- seat: `opencode`
- reviewed revision: `4ba0808ac03b646eb279b4007619766dc1bc2d58`
- recorded by: the dispatch runtime on the worker's behalf (T-3582)
- result.jsonl sha256: `33a54529ee9e920e433e27d451cafde000e05834aa85edf2fe42d9cbf8b9c12d`
- result.md sha256: `fa323d2b257cc5c9aa83ec8d78f3f8d98f975bd52f6ff7fe161579ae40e285e8`

## The worker's verdict block

```
## AC1 Hub on .122 carries the warning, env-set start is silent, env-unset proven by unit tests
Vote: escalate
Evidence: "let _ = warn_if_volatile_default_runtime_dir();"
Location: crates/termlink-hub/src/server.rs:575
Evidence: "Hub starting with TERMLINK_RUNTIME_DIR unset — falling through to a volatile default."
Location: crates/termlink-hub/src/server.rs:74
Evidence: "For anything long-lived: set TERMLINK_RUNTIME_DIR=/var/lib/termlink (dir must exist, 0700),"
Location: crates/termlink-hub/src/server.rs:78
Evidence: "async fn warns_when_root_and_tmp_and_env_unset() {"
Location: crates/termlink-hub/src/server.rs:4098-4112
Evidence: "async fn silent_when_env_set() {"
Location: crates/termlink-hub/src/server.rs:4207-4224
Evidence: "ls: cannot access 'target': No such file or directory"
Location: command: ls -d target
Evidence: "ls: cannot access '.context': No such file or directory"
Location: command: ls -d .context
Evidence: "nobody has read .122's journal for the warning line itself."
Location: .tasks/active/T-1633-termlinkruntimedir-default-regression--r.md:209
Evidence: "Reviewer amber: .122 env-set starts log no warning (observed); env-unset case has no live start, proven only by the 7 runtime_dir_warn tests."
Location: .tasks/active/T-4074-task-debt-doctor-warn-task-debt-341-acti.md:482
Evidence: "a `hub.capabilities` call to another host needs the operator's MCP egress approval (T-5394), which was not asked for."
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:772
Rule: criterion (Restated title, judged by its title per T-4930), three parts: (1) the hub binary deployed on .122 contains the volatile-runtime-dir startup warning; (2) .122 hub starts with TERMLINK_RUNTIME_DIR set log no such warning; (3) the env-unset case is proven by the runtime_dir_warn unit tests rather than by a deliberate misconfiguration of the live hub. Outcome check T-5482: green only with read-only command evidence that observes the outcome; a criterion that needs a login or a credential is not the reviewer's: escalate.
Conclusion: The repository side is in place at this revision (warning emitted once at startup, text naming both TERMLINK_RUNTIME_DIR and /var/lib/termlink, both named tests present), but parts 1 and 2 are outcomes on the live host .122 whose deployed binary and startup log can only be read by logging into .122, which this seat may not do and for which the export holds no evidence file, so the criterion needs the human.
Guidance: Needs the human: parts 1 and 2 can only be observed on .122 itself (its deployed binary and its hub startup log), which takes a login there, and a reviewer seat may not log in. Verified by this seat at revision 4ba0808a: the warning function and text are at crates/termlink-hub/src/server.rs:52-83, it returns without warning when TERMLINK_RUNTIME_DIR is set (lines 62-64), it is called once at startup before the pidfile (line 575), and the runtime_dir_warn module holds warns_when_root_and_tmp_and_env_unset (4098-4112) and silent_when_env_set (4207-4224). Not verified by this seat: that those tests pass (this run is read-only and the export has no target directory, so they were not executed), and anything about .122. Needed, all read-only, on .122: (a) the last hub-start lines from journalctl -u termlink-hub -n 50 (or tail -50 of the hub log), showing no line with TERMLINK_RUNTIME_DIR unset; (b) proof the deployed binary carries the warning, e.g. strings on the deployed termlink binary piped to grep -F 'Hub starting with TERMLINK_RUNTIME_DIR unset'; (c) TERMLINK_RUNTIME_DIR present in the environ of the running hub process under /proc. Also needed: a run of cargo test -p termlink-hub --lib runtime_dir_warn at this revision with its pass count. Attach these as an evidence file under .context/working/judge-evidence/ so a seat can judge them. If a seat is instead meant to observe .122 over termlink remote, that cross-host egress approval is yours to give.
```

## The worker's full output (result.md)

```
===VERDICT===
format: verdict/1
task: T-1633
reviewer: opencode
round: 1
vote: escalate
failed: [1]

## AC1 Hub on .122 carries the warning, env-set start is silent, env-unset proven by unit tests
Vote: escalate
Evidence: "let _ = warn_if_volatile_default_runtime_dir();"
Location: crates/termlink-hub/src/server.rs:575
Evidence: "Hub starting with TERMLINK_RUNTIME_DIR unset — falling through to a volatile default."
Location: crates/termlink-hub/src/server.rs:74
Evidence: "For anything long-lived: set TERMLINK_RUNTIME_DIR=/var/lib/termlink (dir must exist, 0700),"
Location: crates/termlink-hub/src/server.rs:78
Evidence: "async fn warns_when_root_and_tmp_and_env_unset() {"
Location: crates/termlink-hub/src/server.rs:4098-4112
Evidence: "async fn silent_when_env_set() {"
Location: crates/termlink-hub/src/server.rs:4207-4224
Evidence: "ls: cannot access 'target': No such file or directory"
Location: command: ls -d target
Evidence: "ls: cannot access '.context': No such file or directory"
Location: command: ls -d .context
Evidence: "nobody has read .122's journal for the warning line itself."
Location: .tasks/active/T-1633-termlinkruntimedir-default-regression--r.md:209
Evidence: "Reviewer amber: .122 env-set starts log no warning (observed); env-unset case has no live start, proven only by the 7 runtime_dir_warn tests."
Location: .tasks/active/T-4074-task-debt-doctor-warn-task-debt-341-acti.md:482
Evidence: "a `hub.capabilities` call to another host needs the operator's MCP egress approval (T-5394), which was not asked for."
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:772
Rule: criterion (Restated title, judged by its title per T-4930), three parts: (1) the hub binary deployed on .122 contains the volatile-runtime-dir startup warning; (2) .122 hub starts with TERMLINK_RUNTIME_DIR set log no such warning; (3) the env-unset case is proven by the runtime_dir_warn unit tests rather than by a deliberate misconfiguration of the live hub. Outcome check T-5482: green only with read-only command evidence that observes the outcome; a criterion that needs a login or a credential is not the reviewer's: escalate.
Conclusion: The repository side is in place at this revision (warning emitted once at startup, text naming both TERMLINK_RUNTIME_DIR and /var/lib/termlink, both named tests present), but parts 1 and 2 are outcomes on the live host .122 whose deployed binary and startup log can only be read by logging into .122, which this seat may not do and for which the export holds no evidence file, so the criterion needs the human.
Guidance: Needs the human: parts 1 and 2 can only be observed on .122 itself (its deployed binary and its hub startup log), which takes a login there, and a reviewer seat may not log in. Verified by this seat at revision 4ba0808a: the warning function and text are at crates/termlink-hub/src/server.rs:52-83, it returns without warning when TERMLINK_RUNTIME_DIR is set (lines 62-64), it is called once at startup before the pidfile (line 575), and the runtime_dir_warn module holds warns_when_root_and_tmp_and_env_unset (4098-4112) and silent_when_env_set (4207-4224). Not verified by this seat: that those tests pass (this run is read-only and the export has no target directory, so they were not executed), and anything about .122. Needed, all read-only, on .122: (a) the last hub-start lines from journalctl -u termlink-hub -n 50 (or tail -50 of the hub log), showing no line with TERMLINK_RUNTIME_DIR unset; (b) proof the deployed binary carries the warning, e.g. strings on the deployed termlink binary piped to grep -F 'Hub starting with TERMLINK_RUNTIME_DIR unset'; (c) TERMLINK_RUNTIME_DIR present in the environ of the running hub process under /proc. Also needed: a run of cargo test -p termlink-hub --lib runtime_dir_warn at this revision with its pass count. Attach these as an evidence file under .context/working/judge-evidence/ so a seat can judge them. If a seat is instead meant to observe .122 over termlink remote, that cross-host egress approval is yours to give.

## Counter-search
Searched: the export for a way to judge .122 without a login: an evidence file under .context, a prebuilt target directory to run the unit tests, and a recorded .122 journal or binary excerpt in the T-1633 task file and under .tasks
Found: no such evidence in this export; the T-1633 task file says nobody has read .122's journal for the warning line; T-4074 line 482 records an earlier reviewer's observation that .122 env-set starts log no warning, but that is another seat's observation, its evidence file is not in this export, and this seat did not see it

## Change-my-mind
An evidence file in the export holding .122's last hub-start log lines with no TERMLINK_RUNTIME_DIR-unset warning, the output of strings on .122's deployed termlink binary matching the warning text, and a passing run of cargo test -p termlink-hub --lib runtime_dir_warn at 4ba0808a.
===END===
Summary: 0 green, 0 amber, 0 red, 1 escalate, 0 not-evaluated
```
