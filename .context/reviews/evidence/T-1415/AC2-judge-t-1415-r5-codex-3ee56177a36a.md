# Reviewer evidence — T-1415 AC#2

- dispatch: `judge-t-1415-r5-codex-3ee56177a36a`
- worker kind: `codex` (vendor `openai`, model `gpt-6-astra`)
- seat: `codex`
- reviewed revision: `f8e49d110e8aa64083ac3bfa6ebbd3d83c92938f`
- recorded by: the dispatch runtime on the worker's behalf (T-3582)
- result.jsonl sha256: `e86dc0381c7420b8101135839d24ebc7f4b34c6034492807b0ade3511a2e84a1`
- result.md sha256: `2ca0a7c0125f67026d5b20390dd62a9a1cfb5d7e76f7a4312d618f958a86fde3`

## The worker's verdict block

```
## AC2 Fleet doctor reports zero legacy usage on every production hub
Vote: escalate
Evidence: "connect_remote_hub_with_token("
Location: crates/termlink-cli/src/commands/remote.rs:5302
Evidence: "/// Connect via TOFU TLS and present `token` in `hub.auth`."
Location: crates/termlink-cli/src/commands/remote.rs:848
Evidence: "        anyhow::bail!(\"Either --secret-file or --secret is required (or a token_file in the hub's profile)\");"
Location: crates/termlink-cli/src/commands/remote.rs:819
Rule: The outcome check requires escalation when observation needs a login or credential.
Conclusion: Fleet doctor's production probe requires a secret or authentication token, so executing the required observation crosses the brief's human credential boundary.
Guidance: Have an authorized human run termlink fleet doctor --legacy-usage --json and provide verbatim output covering .107, .121, and .122 with total_legacy 0 and the audit coverage reported by each hub.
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

## AC1 Production hubs omit retired methods and report zero legacy usage
Vote: escalate
Evidence: "/// TCP connections start unauthenticated (only `hub.auth` allowed)."
Location: crates/termlink-hub/src/server.rs:1021
Evidence: "/// Unix connections from the same UID get full access."
Location: crates/termlink-hub/src/server.rs:1022
Rule: The outcome check requires escalation when observation needs a login or credential.
Conclusion: Remote observation requires hub authentication or SSH login to access the local socket, so this criterion requires the human credential boundary.
Guidance: Have an authorized human obtain read-only hub.capabilities and hub.legacy_usage output from .107, .121, and .122, showing retired methods absent, legacy_primitives false, and total_legacy 0 over retained audit logs; production outcomes were not observed in this review.

## AC2 Fleet doctor reports zero legacy usage on every production hub
Vote: escalate
Evidence: "connect_remote_hub_with_token("
Location: crates/termlink-cli/src/commands/remote.rs:5302
Evidence: "/// Connect via TOFU TLS and present `token` in `hub.auth`."
Location: crates/termlink-cli/src/commands/remote.rs:848
Evidence: "        anyhow::bail!(\"Either --secret-file or --secret is required (or a token_file in the hub's profile)\");"
Location: crates/termlink-cli/src/commands/remote.rs:819
Rule: The outcome check requires escalation when observation needs a login or credential.
Conclusion: Fleet doctor's production probe requires a secret or authentication token, so executing the required observation crosses the brief's human credential boundary.
Guidance: Have an authorized human run termlink fleet doctor --legacy-usage --json and provide verbatim output covering .107, .121, and .122 with total_legacy 0 and the audit coverage reported by each hub.

## Counter-search
Searched: Exported evidence paths, hub transport access rules, and fleet doctor's connection and legacy-usage probe implementation.
Found: The export has no .context directory; remote TCP access requires authentication, while credential-free Unix access is local to the hub and same UID; no live production output was observed.

## Change-my-mind
An authorized read-only observation showing all three production hubs' capabilities and retained legacy-usage totals, together with the required fleet doctor JSON output, would permit judging the outcomes.
===END===
```
