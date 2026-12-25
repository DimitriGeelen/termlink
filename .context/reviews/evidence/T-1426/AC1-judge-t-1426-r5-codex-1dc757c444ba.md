# Reviewer evidence — T-1426 AC#1

- dispatch: `judge-t-1426-r5-codex-1dc757c444ba`
- worker kind: `codex` (vendor `openai`, model `gpt-6-astra`)
- seat: `codex`
- reviewed revision: `1fd511e65e82d8cf62cb48cbfd2484507174700f`
- recorded by: the dispatch runtime on the worker's behalf (T-3582)
- result.jsonl sha256: `154bda6eee857ec69f861ddc61e445ca3099d7cb3ba60a460e1b980f5829114b`
- result.md sha256: `6e5368f6cbe0550f893a4047743fb8b9b9f97dfb8d9a1a233211563e6e7d1e49`

## The worker's verdict block

```
## AC1 Seven legacy verbs emit one informative warning and support suppression
Vote: not-evaluated
Evidence: "Runtime checks not executed: release executable is not yet available."
Location: command: if test -x "$TMPDIR/run/target/release/termlink"; then python3 "$TMPDIR/check_deprecation.py"; else printf "Runtime checks not executed: release executable is not yet available.\n"; fi
Rule: Each of the seven legacy verbs must emit exactly one replacement-naming deprecation line in an empty runtime directory, and none with TERMLINK_NO_DEPRECATION_WARN=1.
Conclusion: The requested release build remained pending at the investigation cutoff, preventing verification of command output, suppression, and replacement availability.
Guidance: Complete cargo build --release -p termlink in a scratch copy, then execute all seven commands with fail-fast arguments in fresh empty runtime directories, repeat with suppression enabled, and verify named replacements through CLI help.
```

## The worker's full output (result.md)

```
===VERDICT===
format: verdict/1
task: T-1426
reviewer: codex
round: 1
vote: not-evaluated
failed: [1]

## AC1 Seven legacy verbs emit one informative warning and support suppression
Vote: not-evaluated
Evidence: "Runtime checks not executed: release executable is not yet available."
Location: command: if test -x "$TMPDIR/run/target/release/termlink"; then python3 "$TMPDIR/check_deprecation.py"; else printf "Runtime checks not executed: release executable is not yet available.\n"; fi
Rule: Each of the seven legacy verbs must emit exactly one replacement-naming deprecation line in an empty runtime directory, and none with TERMLINK_NO_DEPRECATION_WARN=1.
Conclusion: The requested release build remained pending at the investigation cutoff, preventing verification of command output, suppression, and replacement availability.
Guidance: Complete cargo build --release -p termlink in a scratch copy, then execute all seven commands with fail-fast arguments in fresh empty runtime directories, repeat with suppression enabled, and verify named replacements through CLI help.

## Counter-search
Searched: Warning helper, all seven warning call sites, command dispatch, inner paths, build output, and release executable availability.
Found: Source contains one warning call per legacy command entry point and the suppression guard; no compiler errors appeared, but the executable remained unavailable and runtime checks could not execute.

## Change-my-mind
A completed release build followed by captured runs demonstrating exactly one warning for each of the seven verbs, zero with suppression, and successful help output for every named replacement would permit a green verdict.
===END===
```
