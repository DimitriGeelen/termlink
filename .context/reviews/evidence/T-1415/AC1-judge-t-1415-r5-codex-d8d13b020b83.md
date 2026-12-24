# Reviewer evidence — T-1415 AC#1

- dispatch: `judge-t-1415-r5-codex-d8d13b020b83`
- worker kind: `codex` (vendor `openai`, model `gpt-6-astra`)
- seat: `codex`
- reviewed revision: `3796e883b6505ebbc57b6e74430240520ea159fc`
- recorded by: the dispatch runtime on the worker's behalf (T-3582)
- result.jsonl sha256: `f523247519b3744576c89d04e0186f3c3ae03e28139242215cf1cc8351229e8f`
- result.md sha256: `6971750c920af74543c305f420216b8a1413d77d9ef055ceb898cd45ff41d9bb`

## The worker's verdict block

```
## AC1 Production capabilities and retained legacy usage
Vote: escalate
Evidence: "Authentication required. Call 'hub.auth' with a valid token first."
Location: crates/termlink-hub/src/server.rs:2063
Evidence: "rg: .context: IO error for operation on .context: No such file or directory (os error 2)"
Location: command: rg --files --hidden .context
Rule: Judge the restated title; production outcomes require read-only observation, and a criterion requiring login or credentials must escalate.
Conclusion: No live production outcome was observed, and the available remote observation path requires authentication, triggering the explicit escalation rule.
Guidance: A human with authorized access must obtain read-only hub.capabilities and hub.legacy_usage outputs from .107, .121, and .122, showing the retired methods absent, legacy_primitives false, and total_legacy 0 over each retained audit log.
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
Evidence: "Authentication required. Call 'hub.auth' with a valid token first."
Location: crates/termlink-hub/src/server.rs:2063
Evidence: "rg: .context: IO error for operation on .context: No such file or directory (os error 2)"
Location: command: rg --files --hidden .context
Rule: Judge the restated title; production outcomes require read-only observation, and a criterion requiring login or credentials must escalate.
Conclusion: No live production outcome was observed, and the available remote observation path requires authentication, triggering the explicit escalation rule.
Guidance: A human with authorized access must obtain read-only hub.capabilities and hub.legacy_usage outputs from .107, .121, and .122, showing the retired methods absent, legacy_primitives false, and total_legacy 0 over each retained audit log.

## AC2 Fleet legacy usage metric
Vote: escalate
Evidence: "connect_remote_hub_with_token("
Location: crates/termlink-cli/src/commands/remote.rs:5302
Evidence: "entry.token_file.as_deref(),"
Location: crates/termlink-cli/src/commands/remote.rs:5306
Evidence: "Authentication required. Call 'hub.auth' with a valid token first."
Location: crates/termlink-hub/src/server.rs:2063
Rule: The restated criterion requires production fleet doctor JSON; a criterion requiring credentials must escalate.
Conclusion: Fleet doctor uses authenticated hub connections, so obtaining the required live metric falls under the brief's human-access escalation rule.
Guidance: A human with authorized access must run termlink fleet doctor --legacy-usage --json read-only and supply output identifying .107, .121, and .122 with total_legacy 0 over their retained audit logs.

## Counter-search
Searched: Exported evidence availability, relevant connected tools, fleet doctor connection implementation, hub authentication enforcement, and repository references to T-1415.
Found: No .context evidence directory or relevant connected tools were available; repository references exist but cannot establish current production outcomes, and the remote query path requires authentication.

## Change-my-mind
Authorized read-only command outputs observing both required RPC results on all three production hubs and fleet doctor JSON reporting total_legacy 0 for each would permit evaluation of the production outcomes.
===END===
```
