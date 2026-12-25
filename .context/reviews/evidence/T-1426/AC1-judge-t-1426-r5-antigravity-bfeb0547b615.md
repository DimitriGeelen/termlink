# Reviewer evidence — T-1426 AC#1

- dispatch: `judge-t-1426-r5-antigravity-bfeb0547b615`
- worker kind: `antigravity` (vendor `google`, model `worker default`)
- seat: `antigravity`
- reviewed revision: `1fd511e65e82d8cf62cb48cbfd2484507174700f`
- recorded by: the dispatch runtime on the worker's behalf (T-3582)
- result.jsonl sha256: `bfce36b6caefb184abde10a1f762640a200a7d2eeb90f324371cc9b7b670cb66`
- result.md sha256: `6ee9dfab4f61ab0d020a78246e246ccf0254cdfa29681ae33ced3973959bf988`

## The worker's verdict block

```
## AC1 Legacy verbs emit one deprecation warning and honor suppression flag
Vote: not-evaluated
Evidence: "pub(crate) fn print_deprecation_warning(primitive: &str, replacement: &str) {"
Location: crates/termlink-cli/src/commands/mod.rs:76
Evidence: "// legacy primitive verb. Suppressed when TERMLINK_NO_DEPRECATION_WARN=1 so"
Location: crates/termlink-cli/src/commands/mod.rs:74
Evidence: "[DEPRECATED] termlink {primitive} — use 'termlink {replacement}' instead. See T-1166."
Location: crates/termlink-cli/src/commands/mod.rs:81
Evidence: "// under parallel tests) — covered end-to-end via the build-task ACs."
Location: crates/termlink-cli/src/commands/mod.rs:103
Rule: criterion: "each of the seven legacy verbs (remote push, event broadcast, file send, file receive, inbox status, inbox list, inbox clear), run with arguments that fail fast after the warning in an empty TERMLINK_RUNTIME_DIR, prints exactly one [DEPRECATED] line naming a replacement verb that exists, and none with TERMLINK_NO_DEPRECATION_WARN=1"
Conclusion: Source inspection shows the helper and all seven call sites in place, but this read-only seat cannot build the binary or execute the seven legacy commands and suppression check to verify their actual runtime output, and no recorded command output is present in the export.
Guidance: Run this criterion on a seat with shell execution (or supply recorded command output) using:
  1. `cargo build --release -p termlink`
  2. In an empty `TERMLINK_RUNTIME_DIR` (e.g. `d=$(mktemp -d)`), run each of the seven legacy verbs with fail-fast arguments that reach the command handler:
     - `TERMLINK_RUNTIME_DIR=$d target/release/termlink remote push 127.0.0.1:1 x 2>&1` (expects `channel post`)
     - `TERMLINK_RUNTIME_DIR=$d target/release/termlink event broadcast topic-x -p notjson 2>&1` and with `--targets s` (expects `channel post` / `event emit-to`)
     - `TERMLINK_RUNTIME_DIR=$d target/release/termlink file send target /tmp/nonexistent 2>&1` (expects `artifact put`)
     - `TERMLINK_RUNTIME_DIR=$d target/release/termlink file receive target 2>&1` (expects `artifact get`)
     - `TERMLINK_RUNTIME_DIR=$d target/release/termlink inbox status 2>&1` (expects `channel info`)
     - `TERMLINK_RUNTIME_DIR=$d target/release/termlink inbox list target 2>&1` (expects `channel subscribe`)
     - `TERMLINK_RUNTIME_DIR=$d target/release/termlink inbox clear target 2>&1` (expects `channel subscribe --cursor`)
  3. Re-run with `TERMLINK_NO_DEPRECATION_WARN=1` and verify zero `[DEPRECATED]` lines are printed.
```

## The worker's full output (result.md)

```
===VERDICT===
format: verdict/1
task: T-1426
reviewer: rung-5-panel:antigravity
round: 1
vote: not-evaluated
failed: [1]

## AC1 Legacy verbs emit one deprecation warning and honor suppression flag
Vote: not-evaluated
Evidence: "pub(crate) fn print_deprecation_warning(primitive: &str, replacement: &str) {"
Location: crates/termlink-cli/src/commands/mod.rs:76
Evidence: "// legacy primitive verb. Suppressed when TERMLINK_NO_DEPRECATION_WARN=1 so"
Location: crates/termlink-cli/src/commands/mod.rs:74
Evidence: "[DEPRECATED] termlink {primitive} — use 'termlink {replacement}' instead. See T-1166."
Location: crates/termlink-cli/src/commands/mod.rs:81
Evidence: "// under parallel tests) — covered end-to-end via the build-task ACs."
Location: crates/termlink-cli/src/commands/mod.rs:103
Rule: criterion: "each of the seven legacy verbs (remote push, event broadcast, file send, file receive, inbox status, inbox list, inbox clear), run with arguments that fail fast after the warning in an empty TERMLINK_RUNTIME_DIR, prints exactly one [DEPRECATED] line naming a replacement verb that exists, and none with TERMLINK_NO_DEPRECATION_WARN=1"
Conclusion: Source inspection shows the helper and all seven call sites in place, but this read-only seat cannot build the binary or execute the seven legacy commands and suppression check to verify their actual runtime output, and no recorded command output is present in the export.
Guidance: Run this criterion on a seat with shell execution (or supply recorded command output) using:
  1. `cargo build --release -p termlink`
  2. In an empty `TERMLINK_RUNTIME_DIR` (e.g. `d=$(mktemp -d)`), run each of the seven legacy verbs with fail-fast arguments that reach the command handler:
     - `TERMLINK_RUNTIME_DIR=$d target/release/termlink remote push 127.0.0.1:1 x 2>&1` (expects `channel post`)
     - `TERMLINK_RUNTIME_DIR=$d target/release/termlink event broadcast topic-x -p notjson 2>&1` and with `--targets s` (expects `channel post` / `event emit-to`)
     - `TERMLINK_RUNTIME_DIR=$d target/release/termlink file send target /tmp/nonexistent 2>&1` (expects `artifact put`)
     - `TERMLINK_RUNTIME_DIR=$d target/release/termlink file receive target 2>&1` (expects `artifact get`)
     - `TERMLINK_RUNTIME_DIR=$d target/release/termlink inbox status 2>&1` (expects `channel info`)
     - `TERMLINK_RUNTIME_DIR=$d target/release/termlink inbox list target 2>&1` (expects `channel subscribe`)
     - `TERMLINK_RUNTIME_DIR=$d target/release/termlink inbox clear target 2>&1` (expects `channel subscribe --cursor`)
  3. Re-run with `TERMLINK_NO_DEPRECATION_WARN=1` and verify zero `[DEPRECATED]` lines are printed.

## Counter-search
Searched: crates/termlink-cli/src/main.rs, crates/termlink-cli/src/cli.rs, crates/termlink-cli/src/config.rs, crates/termlink-cli/src/commands/{mod,push,events,file,infrastructure,artifact,hub_link}.rs, crates/termlink-doctor/src/lib.rs, crates/termlink-session/src/inbox_channel.rs, and crates/termlink-cli/tests/cli_integration.rs for missing call sites, double-warnings, non-existent replacement verbs, or recorded end-to-end test output
Found: all seven handlers call print_deprecation_warning once at entry (push.rs:62 -> channel post; events.rs:280-281 -> channel post / event emit-to; file.rs:187 -> artifact put; file.rs:670 -> artifact get; infrastructure.rs:1286 -> channel info; infrastructure.rs:1381 -> channel subscribe; infrastructure.rs:1333 -> channel subscribe --cursor), every named replacement verb and --cursor flag exists in cli.rs and main.rs, no handler loops back over the warning, and no recorded binary execution output exists in the export

## Change-my-mind
Observed stdout/stderr from a compiled `termlink` binary built from revision 1fd511e65e82d8cf62cb48cbfd2484507174700f showing each of the seven legacy verbs emitting exactly one `[DEPRECATED]` line in an empty `TERMLINK_RUNTIME_DIR` and zero `[DEPRECATED]` lines when `TERMLINK_NO_DEPRECATION_WARN=1` is set.
===END===

Summary: 0 green, 0 amber, 0 red, 0 escalate, 1 not-evaluated
```
