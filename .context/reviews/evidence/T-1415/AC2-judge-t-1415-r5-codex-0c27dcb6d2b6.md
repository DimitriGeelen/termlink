# Reviewer evidence — T-1415 AC#2

- dispatch: `judge-t-1415-r5-codex-0c27dcb6d2b6`
- worker kind: `codex` (vendor `openai`, model `gpt-6-astra`)
- seat: `codex`
- reviewed revision: `6f6cbb9b942948bfa0ff7f8765895457dbc4b829`
- recorded by: the dispatch runtime on the worker's behalf (T-3582)
- result.jsonl sha256: `b607fd065958fc43be2bc33697300e2f6b6a22def6570e1296b6c823f57cbc8e`
- result.md sha256: `7ca31a7e4bcadc8425ceffc0a036a23f89ebefaa550e74b5038df4540c50ff88`

## The worker's verdict block

```
## AC2 Fleet legacy metric
Vote: escalate
Evidence: "            connect_remote_hub_with_token("
Location: crates/termlink-cli/src/commands/remote.rs:5302
Evidence: "                entry.secret_file.as_deref(),"
Location: crates/termlink-cli/src/commands/remote.rs:5304
Evidence: "ls: cannot access '.context/working/.t1415-legacy.json': No such file or directory"
Location: command: ls .context/working/.t1415-legacy.json
Rule: The restated criterion requires fleet doctor JSON showing total_legacy 0 for each production hub; credential-dependent observation must escalate.
Conclusion: The raw fleet output is absent and independently obtaining it uses configured credentials, requiring human handling under the review brief.
Guidance: Have an authorized operator run termlink fleet doctor --legacy-usage --json and supply its verbatim output covering .107, .121 and .122, with audit presence and total_legacy for each.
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
Evidence: "                entry.secret_file.as_deref(),"
Location: crates/termlink-cli/src/commands/remote.rs:5304
Evidence: "ls: cannot access '.context/working/.t1415-legacy.json': No such file or directory"
Location: command: ls .context/working/.t1415-legacy.json
Rule: The restated criterion requires observed capabilities and legacy usage on all three production hubs; the outcome-check instruction assigns credential-dependent access to the human.
Conclusion: Independent production observation requires the configured hub credentials, so this criterion needs human handling.
Guidance: Have an authorized operator obtain read-only hub.capabilities and hub.legacy_usage output from .107, .121 and .122, including complete methods, legacy_primitives false and total_legacy 0; no deployment or configuration change is needed.

## AC2 Fleet legacy metric
Vote: escalate
Evidence: "            connect_remote_hub_with_token("
Location: crates/termlink-cli/src/commands/remote.rs:5302
Evidence: "                entry.secret_file.as_deref(),"
Location: crates/termlink-cli/src/commands/remote.rs:5304
Evidence: "ls: cannot access '.context/working/.t1415-legacy.json': No such file or directory"
Location: command: ls .context/working/.t1415-legacy.json
Rule: The restated criterion requires fleet doctor JSON showing total_legacy 0 for each production hub; credential-dependent observation must escalate.
Conclusion: The raw fleet output is absent and independently obtaining it uses configured credentials, requiring human handling under the review brief.
Guidance: Have an authorized operator run termlink fleet doctor --legacy-usage --json and supply its verbatim output covering .107, .121 and .122, with audit presence and total_legacy for each.

## Counter-search
Searched: The task file's December 24 evidence, exported .context evidence, available tools, fleet doctor implementation and credential-field presence in local hub configuration.
Found: The task file reports clean results, but its referenced raw JSON is absent; all three production profiles configure secret_file, and fleet doctor passes those credentials into its connection function. No credential contents were read and no production connection was attempted.

## Change-my-mind
An authorized read-only observation showing all three hubs' complete capabilities and legacy-usage responses, plus verbatim fleet doctor JSON reporting total_legacy 0 for each, would allow evaluation of both criteria without this credential-access escalation.
===END===
```
