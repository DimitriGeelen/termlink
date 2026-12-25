# Reviewer evidence — T-1633 AC#1 (REFUSED: no verdict)

- dispatch: `judge-t-1633-r5-opencode-a071ae1d1910`
- worker kind: `opencode`
- seat: `opencode`
- result.jsonl sha256: `e315cff71cd5c57afe81de89f34563f7f9adb92665459d4e85572ab63ba78c3c`
- result.md sha256: `c6e1710c6fed1af2dc19110782f80872dbbbdfc678cdd9b75cf95175730cdc59`

## verdict/1 check: refused

not a valid verdict/1 vote for AC1:
- AC1: Evidence '\\"192.168.10.107 172.17.0.1\\"' is neither a "verbatim quote" nor `image: <file> region x,y,w,h` / `image: <file> selector <css>` (or `(no output)` with `Location: command: <cmd>` for a command that printed nothing)
- AC1: Evidence '\\"HUB_122=${HUB_122:-192.168.10.122:9100}\\"' is neither a "verbatim quote" nor `image: <file> region x,y,w,h` / `image: <file> selector <css>` (or `(no output)` with `Location: command: <cmd>` for a command that printed nothing)
- AC1: Evidence '\\"a `hub.capabilities` call to another host needs the operat' is neither a "verbatim quote" nor `image: <file> region x,y,w,h` / `image: <file> selector <css>` (or `(no output)` with `Location: command: <cmd>` for a command that printed nothing)
- AC1: Evidence '\\"ls: cannot access \'target\': No such file or directory\\"' is neither a "verbatim quote" nor `image: <file> region x,y,w,h` / `image: <file> selector <css>` (or `(no output)` with `Location: command: <cmd>` for a command that printed nothing)
- AC1: Evidence '\\"let _ = warn_if_volatile_default_runtime_dir();\\"' is neither a "verbatim quote" nor `image: <file> region x,y,w,h` / `image: <file> selector <css>` (or `(no output)` with `Location: command: <cmd>` for a command that printed nothing)
- AC1: Evidence '\\"Hub starting with TERMLINK_RUNTIME_DIR unset — falling thr' is neither a "verbatim quote" nor `image: <file> region x,y,w,h` / `image: <file> selector <css>` (or `(no output)` with `Location: command: <cmd>` for a command that printed nothing)
- AC1: Evidence '\\"For anything long-lived: set TERMLINK_RUNTIME_DIR=/var/lib' is neither a "verbatim quote" nor `image: <file> region x,y,w,h` / `image: <file> selector <css>` (or `(no output)` with `Location: command: <cmd>` for a command that printed nothing)
- AC1: Evidence '\\"async fn warns_when_root_and_tmp_and_env_unset() {\\"' is neither a "verbatim quote" nor `image: <file> region x,y,w,h` / `image: <file> selector <css>` (or `(no output)` with `Location: command: <cmd>` for a command that printed nothing)
- AC1: Evidence '\\"async fn silent_when_env_set() {\\"' is neither a "verbatim quote" nor `image: <file> region x,y,w,h` / `image: <file> selector <css>` (or `(no output)` with `Location: command: <cmd>` for a command that printed nothing)

## The worker's full output (result.md)

```
```
===VERDICT===
format: verdict/1
task: T-1633
reviewer: rung-5-panel:opencode
round: 1
vote: escalate
failed: [1]

## AC1 Hub binary deployed on .122 contains the volatile-runtime-dir startup warning, .122 hub starts with TERMLINK_RUNTIME_DIR set log no such warning, env-unset case proven by the runtime_dir_warn unit tests
Vote: escalate
Evidence: \"192.168.10.107 172.17.0.1\"
Location: command: hostname -I
Evidence: \"HUB_122=${HUB_122:-192.168.10.122:9100}\"
Location: tests/e2e/cross-hub-dm-flow.sh:13
Evidence: \"a `hub.capabilities` call to another host needs the operator's MCP egress approval (T-5394), which was not asked for.\"
Location: .tasks/active/T-1415-migrate-eventbroadcast---targets-fanout-.md:772 (repo precedent that reaching .122 from a seat is operator-gated; not outcome evidence)
Evidence: \"ls: cannot access 'target': No such file or directory\"
Location: command: ls target
Evidence: \"let _ = warn_if_volatile_default_runtime_dir();\"
Location: crates/termlink-hub/src/server.rs:575
Evidence: \"Hub starting with TERMLINK_RUNTIME_DIR unset — falling through to a volatile default.\"
Location: crates/termlink-hub/src/server.rs:74
Evidence: \"For anything long-lived: set TERMLINK_RUNTIME_DIR=/var/lib/termlink (dir must exist, 0700),\"
Location: crates/termlink-hub/src/server.rs:78
Evidence: \"async fn warns_when_root_and_tmp_and_env_unset() {\"
Location: crates/termlink-hub/src/server.rs:4098
Evidence: \"async fn silent_when_env_set() {\"
Location: crates/termlink-hub/src/server.rs:4207
Rule: criterion: \"The hub binary deployed on .122 contains the volatile-runtime-dir startup warning, .122 hub starts with TERMLINK_RUNTIME_DIR set log no such warning, and the env-unset case is proven by the runtime_dir_warn unit tests rather than by a deliberate misconfiguration of the live hub.\"; brief: \"A criterion that turns out to need a login, a credential, a payment or an account at another service is not yours: escalate.\"
Conclusion: The first two conjuncts are observations of the live host 192.168.10.122 (its running binary and its hub log), which this seat, running on 192.168.10.107 with no route to .122 that is not an SSH login bound to a credential, may not make, and the third conjunct could not be executed here (read-only seat, no build artifacts in the export), so the criterion needs the human.
Guidance: Needs the human. Why: every route to .122 is an SSH login bound to a credential, which this seat did not attempt, and the unit-test conjunct was not executed because this seat is read-only (plan mode: copying the export and running cargo writes files), so the source-level facts above were read, not run, and none of them is an observation of .122. Read-only commands for the operator to run on .122 and paste verbatim: (1) p=$(systemctl show -p MainPID --value termlink-hub 2>/dev/null); [ x$p != x ] && [ x$p != x0 ] || p=$(pgrep -f 'termlink hub start' | head -1); readlink -f /proc/$p/exe (2) strings -n 8 /proc/$p/exe | grep -c 'TERMLINK_RUNTIME_DIR unset' expect 1 or more (3) tr '\0' '\n' < /proc/$p/environ | grep -E '^(TERMLINK_RUNTIME_DIR|RUST_LOG)=' expect TERMLINK_RUNTIME_DIR=/var/lib/termlink and no RUST_LOG at error or off, which would hide a fired warning (default filter is termlink=info, crates/termlink-cli/src/main.rs:65) (4) journalctl -u termlink-hub -b --no-pager | grep -c 'TERMLINK_RUNTIME_DIR unset' or, if .122 is not under systemd, tail -50 /var/log/termlink-hub.log | grep -c 'TERMLINK_RUNTIME_DIR unset' expect 0 (5) in a scratch copy of revision 4ba0808a: cargo test -p termlink-hub --lib runtime_dir_warn expect 7 passed, including warns_when_root_and_tmp_and_env_unset and silent_when_env_set. Alternative routing: a reviewer seat that is on .122 or holds an operator-approved one-use egress to it (repo precedent T-1415 / T-5394) could evaluate this instead of the human.

## Counter-search
Searched: for any way to observe .122 without a login (this host's own /usr/local/bin/termlink, /var/log/termlink-hub.log and /var/lib/termlink, the SSH host list in ~/.ssh/config, any .context evidence files in the export), and, in the source, for a reason a fired warning could be invisible on an env-set start (call site, tracing setup, RUST_LOG default).
Found: this host is 192.168.10.107, not .122, so nothing on it is evidence of .122; ~/.ssh/config lists only 192.168.10.201 and nas210; the export has no .context/ and no target/; at this revision the warning is emitted from run_with_tcp (server.rs:575) through a predicate that returns false whenever TERMLINK_RUNTIME_DIR is set (server.rs:62-64), WARN passes the default termlink=info filter (main.rs:61-67), and mod runtime_dir_warn (server.rs:4094-4260) holds 7 tests; an operator-set RUST_LOG at error or off on .122 would hide a warning that did fire, which is why Guidance step 3 asks for the hub's RUST_LOG.

## Change-my-mind
Verbatim output of read-only commands run on 192.168.10.122 showing (i) the running hub's executable contains the text TERMLINK_RUNTIME_DIR unset, (ii) the hub process environment carries TERMLINK_RUNTIME_DIR=/var/lib/termlink with no RUST_LOG that suppresses warn, (iii) the hub journal or log for the current boot has zero lines matching TERMLINK_RUNTIME_DIR unset, plus a cargo test -p termlink-hub --lib runtime_dir_warn run at 4ba0808a printing 7 passed; any of those showing the opposite would make this red rather than green.
===END===
```
Summary: 0 green, 0 amber, 0 red, 1 escalate, 0 not-evaluated
```
