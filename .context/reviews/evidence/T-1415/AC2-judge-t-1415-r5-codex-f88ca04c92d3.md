# Reviewer evidence — T-1415 AC#2

- dispatch: `judge-t-1415-r5-codex-f88ca04c92d3`
- worker kind: `codex` (vendor `openai`, model `gpt-6-astra`)
- seat: `codex`
- reviewed revision: `a4ec0d18da76cc7ce645126a0b7383cb0a9ad19b`
- recorded by: the dispatch runtime on the worker's behalf (T-3582)
- result.jsonl sha256: `ab879f1c55b2a6e34f55b44bfed428b26c7f87b728205244d2926a84fcda11e8`
- result.md sha256: `5cf50876970d385b0821f531a77cb8c343724176c86c68273f11d94b866a4bbe`

## The worker's verdict block

```
## AC2 Fleet legacy metric
Vote: escalate
Evidence: "connect_remote_hub_with_token("
Location: crates/termlink-cli/src/commands/remote.rs:5302
Evidence: "Either --secret-file or --secret is required (or a token_file in the hub's profile)"
Location: crates/termlink-cli/src/commands/remote.rs:819
Evidence: "hub.legacy_usage"
Location: crates/termlink-cli/src/commands/remote.rs:5359
Rule: Judge the restated title; the outcome check requires escalation when observation needs a login or credential.
Conclusion: Fleet doctor queries legacy usage through credentialed hub connections, so this criterion needs the human and no clean production metric was verified.
Guidance: Have an authorized human run termlink fleet doctor --legacy-usage --json and provide output covering .107, .121, and .122, verifying total_legacy 0 and that the measurement covers each hub's retained audit log.
```

## The worker's full output (result.md)

```
===VERDICT===
format: verdict/1
task: T-1415
reviewer: codex
round: 1
vote: escalate
failed: [1, 2]

## AC1 Production capabilities and retained legacy usage
Vote: escalate
Evidence: "/// TCP connections start unauthenticated (only `hub.auth` allowed)."
Location: crates/termlink-hub/src/server.rs:1021
Evidence: "Either --secret-file or --secret is required (or a token_file in the hub's profile)"
Location: crates/termlink-cli/src/commands/remote.rs:819
Rule: Judge the restated title; the outcome check requires escalation when observation needs a login or credential.
Conclusion: Observing production capabilities and legacy usage requires authenticated access, so this criterion needs the human and its production outcome remains unverified.
Guidance: Have an authorized human obtain read-only hub.capabilities and hub.legacy_usage output from .107, .121, and .122, showing retired methods absent, legacy_primitives false, and total_legacy 0 over each retained audit log.

## AC2 Fleet legacy metric
Vote: escalate
Evidence: "connect_remote_hub_with_token("
Location: crates/termlink-cli/src/commands/remote.rs:5302
Evidence: "Either --secret-file or --secret is required (or a token_file in the hub's profile)"
Location: crates/termlink-cli/src/commands/remote.rs:819
Evidence: "hub.legacy_usage"
Location: crates/termlink-cli/src/commands/remote.rs:5359
Rule: Judge the restated title; the outcome check requires escalation when observation needs a login or credential.
Conclusion: Fleet doctor queries legacy usage through credentialed hub connections, so this criterion needs the human and no clean production metric was verified.
Guidance: Have an authorized human run termlink fleet doctor --legacy-usage --json and provide output covering .107, .121, and .122, verifying total_legacy 0 and that the measurement covers each hub's retained audit log.

## Counter-search
Searched: Exported evidence directory, available connected tools, installed CLI location, and the fleet doctor's connection and legacy-usage implementation.
Found: The export has no .context directory, no relevant connected remote-command tool was available, and the installed CLI's default configuration directory was absent; source inspection confirms the production query path requires authentication.

## Change-my-mind
An authorized read-only observation of all three production hubs showing the required capabilities and retained-log totals, together with the requested fleet doctor JSON, would permit judging the production outcomes.
===END===
```
