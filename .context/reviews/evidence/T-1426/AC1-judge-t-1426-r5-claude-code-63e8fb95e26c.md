===VERDICT===
format: verdict/1
task: T-1426
reviewer: reviewer-judge-t-1426-r5-claude-code-63e8fb95e26c:claude-code
round: 1
vote: amber
failed: [1]

## AC1 Warning is informative without being noisy
Vote: amber
Evidence: "error: unexpected argument 'payload' found"
Location: command: target/release/termlink event broadcast topic-x payload
Evidence: "error: the following required arguments were not provided:"
Location: command: target/release/termlink remote push x --message x
Evidence: "[DEPRECATED] termlink event broadcast — use 'termlink event emit-to' instead. See T-1166."
Location: command: target/release/termlink event broadcast topic-x --payload notjson --targets nosuch
Evidence: "[DEPRECATED] termlink file receive — use 'termlink artifact get' instead. See T-1166."
Location: command: target/release/termlink file receive nosuch-target-zz --timeout 2
Evidence: "let replacement = if targets.is_empty() { "channel post" } else { "event emit-to" };"
Location: crates/termlink-cli/src/commands/events.rs:280
Rule: criterion: "each command emits exactly one [DEPRECATED] line citing the right replacement verb", "suppression flag works", "no double-warn on retried/inner paths"
Conclusion: Every legacy verb warns once with an existing replacement and is silenced by the flag when its arguments parse, but two of the six commands written in step 2, one of them also the step 4 check, are rejected before any warning, so the criterion as written is out of date.
Guidance:
  The feature is met at 85d0219d8 (fresh build): all seven legacy verbs emit exactly one [DEPRECATED] line naming a replacement verb that exists, and 0 lines with TERMLINK_NO_DEPRECATION_WARN=1. The wrong 'event emit_to' hint from the previous review is fixed (events.rs:280). No code change is needed. Only the criterion's literals are out of date: 'remote push x --message x' lacks <SESSION> and 'event broadcast topic-x payload' now needs --payload, so both are rejected by argument parsing before any warning; the step 4 check therefore prints 0 with or without the flag; step 2 lists six commands for seven verbs (file receive is missing); and 'inbox clear' as written acts on the live hub. Needed: the operator accepts or rejects this restatement.
  PROPOSED RESTATEMENT: [REVIEW] Verify the warning is informative without being noisy. Steps: 1. Build: `cargo build --release -p termlink`. 2. Trigger each legacy verb with args that fail fast after the warning, in an empty runtime dir so no live hub is touched, with and without suppression: `export TERMLINK_RUNTIME_DIR=$(mktemp -d); for cmd in "remote push 127.0.0.1:1 x --message x --secret $(printf '0%.0s' {1..64}) --timeout 2" 'event broadcast topic-x --payload notjson' 'event broadcast topic-x --payload notjson --targets nosuch' 'file send target /tmp/nonexistent' 'file receive nosuch-target --timeout 2' 'inbox status' 'inbox list ring20-management-agent' 'inbox clear ring20-management-agent'; do echo "--- $cmd ---"; target/release/termlink $cmd 2>&1 | grep DEPRECATED; echo "suppressed: $(TERMLINK_NO_DEPRECATION_WARN=1 target/release/termlink $cmd 2>&1 | grep -c DEPRECATED)"; done`. 3. Eyeball: each command emits exactly one `[DEPRECATED]` line citing a replacement verb that exists. 4. Suppression check: every `suppressed:` line prints `0`. Expected: seven distinct legacy verbs (event broadcast shown twice, untargeted and targeted) each emit one informative deprecation line; suppression works; no double-warn on retried/inner paths.
  The evidence in this review meets the restatement: 8 of 8 invocations printed one line, and 0 when suppressed.

## Counter-search
Searched: all call sites of print_deprecation_warning and all callers of the seven warned functions, the hidden top-level broadcast alias, stdout as well as stderr, --help of every cited replacement verb, and step 4 run without the flag
Found: seven call sites, each first in effect in its function, called only from the main.rs dispatch, so no double warning; every cited replacement exists; nothing on stdout; step 4 as written prints 0 even without the flag, so it proves nothing

## Change-my-mind
A termlink build in which the step 2 commands remote push x --message x and event broadcast topic-x payload, run as written, each print one [DEPRECATED] line.
===END===

# Notes

Build: cargo build --release -p termlink at 85d0219d8, exit 0, 9m 06s, version 0.12.13+939.g85d0219d8. No uncommitted changes under crates/.

All runs used an empty TERMLINK_RUNTIME_DIR: as written, inbox clear would act on the live hub, which a read-only reviewer must not do.
So successful-path output against a live hub was not observed; the warning fires before any hub access in the code.

| Command (reaching the helper) | Replacement cited | lines | lines suppressed |
|---|---|---|---|
| remote push 127.0.0.1:1 x --message x --secret (64 zeros) --timeout 2 | channel post | 1 | 0 |
| event broadcast topic-x --payload notjson | channel post | 1 | 0 |
| event broadcast topic-x --payload notjson --targets nosuch | event emit-to | 1 | 0 |
| broadcast topic-x --payload notjson (hidden alias) | channel post | 1 | 0 |
| file send target /tmp/nonexistent | artifact put | 1 | 0 |
| file receive nosuch-target-zz --timeout 2 | artifact get | 1 | 0 |
| inbox status | channel info | 1 | 0 |
| inbox list ring20-management-agent | channel subscribe | 1 | 0 |
| inbox clear ring20-management-agent | channel subscribe --cursor | 1 | 0 |

The previous review's one code defect (emit_to, a verb that does not exist) is fixed at this revision.
bin/fw named in the brief does not exist here; .agentic-framework/bin/fw was used.
