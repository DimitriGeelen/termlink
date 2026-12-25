# Reviewer evidence — T-1426 AC#1

- dispatch: `judge-t-1426-r5-opencode-60b287cdff62`
- worker kind: `opencode` (vendor `zai`, model `zai-coding-plan/glm-5.4`)
- seat: `opencode`
- reviewed revision: `e9016870413c5668c327dd65672b1dcc93023175`
- recorded by: the dispatch runtime on the worker's behalf (T-3582)
- result.jsonl sha256: `975979e897c1270aa541afb064891852119fe94de47c6d4b3721e47e8fd0f558`
- result.md sha256: `67a51e44e5038810b4a04dc1d8c47984366a75b64c74041a60afe8a831f6e512`

## The worker's verdict block

```
## AC1 Verify the warning is informative without being noisy
Vote: not-evaluated
Evidence: "ls: cannot access 'target': No such file or directory"
Location: command: ls -d target
Evidence: "super::print_deprecation_warning("remote push", "channel post");"
Location: crates/termlink-cli/src/commands/push.rs:62
Evidence: "super::print_deprecation_warning("file receive", "artifact get");"
Location: crates/termlink-cli/src/commands/file.rs:670
Evidence: "if std::env::var("TERMLINK_NO_DEPRECATION_WARN").ok().as_deref() == Some("1") {"
Location: crates/termlink-cli/src/commands/mod.rs:77
Evidence: "session: String,"
Location: crates/termlink-cli/src/cli.rs:2098
Evidence: "// can be recorded between them. `get_matches()` still exits on --help,"
Location: crates/termlink-cli/src/main.rs:70
Rule: criterion: "each of the seven legacy verbs (remote push, event broadcast, file send, file receive, inbox status, inbox list, inbox clear), run with arguments that fail fast after the warning in an empty TERMLINK_RUNTIME_DIR, prints exactly one [DEPRECATED] line naming a replacement verb that exists, and none with TERMLINK_NO_DEPRECATION_WARN=1"
Conclusion: This session is read-only, so the crate could not be built nor the binary run and no command output was observed; static reading is consistent with the criterion (one helper call first in each of the seven handlers, gated on the env var) but that is not the runtime evidence the criterion asks for.
Guidance:
  - Reason: plan mode is active (commands may only read or inspect), so step 1's `cargo build --release -p termlink`, copying the export to $TMPDIR and executing the binary were not permitted, and the export ships no prebuilt binary.
  - Needed: a seat with execution rights runs steps 1-4 in a $TMPDIR copy and quotes the real per-command output; the reading below is preparation for that run, not a verdict.
  - Static pre-read: the helper is the first statement of each handler (push.rs:62, events.rs:281, file.rs:187, file.rs:670, infrastructure.rs:1285, infrastructure.rs:1334, infrastructure.rs:1381), and nothing else in the CLI crate or its linked crates prints `[DEPRECATED]` outside `help` output.
  - Replacements named all exist as subcommands: channel post / info / subscribe (cli.rs:2439, 2868, 3072; `--cursor` at 3078-3079), artifact put / get (cli.rs:7168, 7214), event emit-to (main.rs:190).
  - Stale Steps: step 2 and step 4 use `remote push x --message x`, but `remote push` takes two required positionals (cli.rs:2095, 2098) and a usage error exits before dispatch (main.rs:70); even with a session, a hub with no `:` that is not a profile fails in resolve_hub_profile before cmd_push (config.rs:97-99, main.rs:813). Run literally, that command should print zero `[DEPRECATED]` lines, so step 3 fails for remote push and step 4's `0` is vacuous. Use `remote push <host:port> <session> --message x`, the form at .tasks/active/T-1426-deprecation-print-on-legacy-primitives-i.md:126-127.
  - Stale Steps: the step-2 loop omits `file receive`; the title says seven. Add `file receive bogus-target` (the session lookup fails first, before any directory is created: file.rs:674-682).
  - Stale Steps: the title's "none with TERMLINK_NO_DEPRECATION_WARN=1" covers all seven verbs; run the suppressed form for each, with the unsuppressed run as a positive control.
  - Recorded evidence under the criterion is out of date for this revision: it covers six verbs, quotes `file send` → `channel post --file` (file.rs:185-187 now prints `artifact put`), and its suppression row uses the vacuous `remote push x --message x` form.
```

## The worker's full output (result.md)

```
I'll start with read-only reconnaissance of the export: locate the termlink CLI crate, the deprecation helper, and every call site.
The helper lives in `crates/termlink-cli/src/commands/mod.rs`. Reading it and locating every call site and the seven verb definitions.
Seven call sites, one per verb. Now reading each in context to check placement, single invocation, and inner-path re-entry.
All seven call sites are the first statement of their handler. Next: how `cli.rs` dispatches these verbs (anything that runs or fails before the handler, or re-enters it), and whether the named replacements exist as real verbs.
Dispatch is in `main.rs`; `cmd_broadcast` has two call sites (194 and 227). Reading the dispatch sites and the clap definitions to see what precedes the handler.
Notable: `remote push` requires two positionals (`hub`, `session`) at cli.rs:2093-2098, but the criterion's step 2/4 literal is `remote push x --message x` (one positional). Checking whether anything pre-empts clap, what `resolve_hub_profile` does before the handler, and that each named replacement exists.
`main.rs:69` shows a custom two-step parse. Reading that flow, `resolve_hub_profile`, and the channel replacement verbs (`post`/`info`/`subscribe`, and whether `subscribe` has `--cursor`).
Two pre-handler gates exist for `remote push`: clap's `get_matches()` exits on usage errors, and `resolve_hub_profile` errors on a hub that is neither `host:port` nor a profile. Confirming the remaining verb definitions and the repo's own tests for this behaviour.
No prebuilt `target/` in the export, so the criterion's binary cannot be run without a build. Two last read-only checks: whether any other linked crate can emit a `[DEPRECATED]` line, and whether the hub socket path follows `TERMLINK_RUNTIME_DIR` (so an empty dir really means "fail fast").
One last gap: the CLI also links `termlink-doctor` and `termlink-sidecar`, which the earlier truncated search did not cover.
Plan mode is active in this session (read-only), so I could not build the crate or run the binary. I reviewed the source only; the criterion needs observed runtime output, so the vote is `not-evaluated`, with what the next seat should run.

===VERDICT===
format: verdict/1
task: T-1426
reviewer: opencode
round: 1
vote: not-evaluated
failed: [1]

## AC1 Verify the warning is informative without being noisy
Vote: not-evaluated
Evidence: "ls: cannot access 'target': No such file or directory"
Location: command: ls -d target
Evidence: "super::print_deprecation_warning("remote push", "channel post");"
Location: crates/termlink-cli/src/commands/push.rs:62
Evidence: "super::print_deprecation_warning("file receive", "artifact get");"
Location: crates/termlink-cli/src/commands/file.rs:670
Evidence: "if std::env::var("TERMLINK_NO_DEPRECATION_WARN").ok().as_deref() == Some("1") {"
Location: crates/termlink-cli/src/commands/mod.rs:77
Evidence: "session: String,"
Location: crates/termlink-cli/src/cli.rs:2098
Evidence: "// can be recorded between them. `get_matches()` still exits on --help,"
Location: crates/termlink-cli/src/main.rs:70
Rule: criterion: "each of the seven legacy verbs (remote push, event broadcast, file send, file receive, inbox status, inbox list, inbox clear), run with arguments that fail fast after the warning in an empty TERMLINK_RUNTIME_DIR, prints exactly one [DEPRECATED] line naming a replacement verb that exists, and none with TERMLINK_NO_DEPRECATION_WARN=1"
Conclusion: This session is read-only, so the crate could not be built nor the binary run and no command output was observed; static reading is consistent with the criterion (one helper call first in each of the seven handlers, gated on the env var) but that is not the runtime evidence the criterion asks for.
Guidance:
  - Reason: plan mode is active (commands may only read or inspect), so step 1's `cargo build --release -p termlink`, copying the export to $TMPDIR and executing the binary were not permitted, and the export ships no prebuilt binary.
  - Needed: a seat with execution rights runs steps 1-4 in a $TMPDIR copy and quotes the real per-command output; the reading below is preparation for that run, not a verdict.
  - Static pre-read: the helper is the first statement of each handler (push.rs:62, events.rs:281, file.rs:187, file.rs:670, infrastructure.rs:1285, infrastructure.rs:1334, infrastructure.rs:1381), and nothing else in the CLI crate or its linked crates prints `[DEPRECATED]` outside `help` output.
  - Replacements named all exist as subcommands: channel post / info / subscribe (cli.rs:2439, 2868, 3072; `--cursor` at 3078-3079), artifact put / get (cli.rs:7168, 7214), event emit-to (main.rs:190).
  - Stale Steps: step 2 and step 4 use `remote push x --message x`, but `remote push` takes two required positionals (cli.rs:2095, 2098) and a usage error exits before dispatch (main.rs:70); even with a session, a hub with no `:` that is not a profile fails in resolve_hub_profile before cmd_push (config.rs:97-99, main.rs:813). Run literally, that command should print zero `[DEPRECATED]` lines, so step 3 fails for remote push and step 4's `0` is vacuous. Use `remote push <host:port> <session> --message x`, the form at .tasks/active/T-1426-deprecation-print-on-legacy-primitives-i.md:126-127.
  - Stale Steps: the step-2 loop omits `file receive`; the title says seven. Add `file receive bogus-target` (the session lookup fails first, before any directory is created: file.rs:674-682).
  - Stale Steps: the title's "none with TERMLINK_NO_DEPRECATION_WARN=1" covers all seven verbs; run the suppressed form for each, with the unsuppressed run as a positive control.
  - Recorded evidence under the criterion is out of date for this revision: it covers six verbs, quotes `file send` → `channel post --file` (file.rs:185-187 now prints `artifact put`), and its suppression row uses the vacuous `remote push x --message x` form.

## Counter-search
Searched: every print_deprecation_warning call site and dispatcher arm in main.rs, all DEPRECATED strings in the termlink-cli, termlink-session, termlink-protocol, termlink-hub, termlink-doctor and termlink-sidecar sources, the clap definitions of the seven verbs and of each named replacement, and the repo's own tests (t3803_broadcast_hint.rs, cli_integration.rs:3717-3769)
Found: nothing in static reading that contradicts the criterion; each invocation passes exactly one dispatcher arm (cmd_broadcast has two, for `event broadcast` and the hidden top-level `broadcast` alias); the only pre-handler gates are clap usage errors and, for remote push, resolve_hub_profile; the repo tests cover one verb's hint text and set the env var without asserting on it; no runtime observation in either direction

## Change-my-mind
The built binary's output from an empty TERMLINK_RUNTIME_DIR: for each of the seven verbs, an invocation that reaches the handler printing exactly one `[DEPRECATED]` line naming an existing verb, and zero with TERMLINK_NO_DEPRECATION_WARN=1 — or any such invocation printing zero or two.
===END===
Summary: 0 green, 0 amber, 0 red, 0 escalate, 1 not-evaluated
```
