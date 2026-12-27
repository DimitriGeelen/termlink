# Reviewer evidence — T-1415 AC#1

- dispatch: `judge-t-1415-r5-codex-72470c87ba2c`
- worker kind: `codex` (vendor `openai`, model `gpt-6-astra`)
- seat: `codex`
- reviewed revision: `155d93d6361aaa37385d8175a2719d25ba6648b4`
- recorded by: the dispatch runtime on the worker's behalf (T-3582)
- result.jsonl sha256: `b2232c3b05e7ff4e897245894fdd6f24ce7b15adf3e06d7ea71f2ca4f84bb323`
- result.md sha256: `33ad1374fbd04d64840a64a42ac08c5e1ef13ed85b6fc9adf1fff0cb6fc649da`

## The worker's verdict block

```
## AC1 Production capabilities and legacy usage
Vote: not-evaluated
Evidence: "\"features\": { \"legacy_primitives\": false },"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:781
Evidence: "49 methods on each hub. No `event.broadcast`, `inbox.status`, `inbox.list`, `inbox.clear`, `inbox.push` or `file.*`; `legacy_primitives` is false. With the `fleet doctor --legacy-usage` table above (total_legacy 0 on both), restated AC 1 is measured on .121 and .122 live. .107 runs the same build (source at 529324fa3, router.rs:1494)."
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:795
Rule: The restated title requires capabilities observed on each production hub; green requires recorded read-only command output.
Conclusion: The recorded replies cover .121 and .122, but .107 has only an older summary table and a same-build inference, and this seat lacks a connected TermLink tool to obtain the missing capabilities output.
Guidance: Supply verbatim read-only hub.capabilities output identifying .107 and showing its complete methods list and legacy_primitives false; the recorded fleet-doctor output already covers its legacy usage.
```

## The worker's full output (result.md)

```
===VERDICT===
format: verdict/1
task: T-1415
reviewer: codex
round: 1
vote: not-evaluated
failed: [1]

## AC1 Production capabilities and legacy usage
Vote: not-evaluated
Evidence: "\"features\": { \"legacy_primitives\": false },"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:781
Evidence: "49 methods on each hub. No `event.broadcast`, `inbox.status`, `inbox.list`, `inbox.clear`, `inbox.push` or `file.*`; `legacy_primitives` is false. With the `fleet doctor --legacy-usage` table above (total_legacy 0 on both), restated AC 1 is measured on .121 and .122 live. .107 runs the same build (source at 529324fa3, router.rs:1494)."
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:795
Rule: The restated title requires capabilities observed on each production hub; green requires recorded read-only command output.
Conclusion: The recorded replies cover .121 and .122, but .107 has only an older summary table and a same-build inference, and this seat lacks a connected TermLink tool to obtain the missing capabilities output.
Guidance: Supply verbatim read-only hub.capabilities output identifying .107 and showing its complete methods list and legacy_primitives false; the recorded fleet-doctor output already covers its legacy usage.

## AC2 Clean fleet bake metric
Vote: green
Evidence: "  hub     192.168.10.107:9100 workstation-107-public 0.12.13+740.g529324fa3 total_legacy=0 audit_present=True last_legacy_ts_ms=None window_seconds=604800
    hub     192.168.10.121:9100 ring20-dashboard 0.12.13+740.g529324fa3 total_legacy=0 audit_present=True last_legacy_ts_ms=None window_seconds=604800
    hub     192.168.10.122:9100 ring20-management 0.12.13+740.g529324fa3 total_legacy=0 audit_present=True last_legacy_ts_ms=None window_seconds=604800"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:802-804
Evidence: "Action 46 ran `termlink fleet doctor --legacy-usage --json` in that run and printed, verbatim:"
Location: .tasks/active/T-1415-t-1166-post-cut-cleanup-delete-retired-p.md:798
Rule: The restated title requires total_legacy 0 on .107, .121 and .122 over retained audit data; a verbatim runme log recorded in the task qualifies as command evidence.
Conclusion: The recorded command output identifies all three production endpoints and reports zero legacy calls with audit data present.

## Counter-search
Searched: T-1415's historical and December evidence, T-1166's capabilities records, docs/reports/T-3800-reviews/bundle-2.md, runme.sh action 46, and the hub audit implementation.
Found: Earlier capabilities tables support .107 but do not supply its verbatim reply; action 46 parses the named command's JSON and checks each required endpoint for zero usage and audit presence; the older traffic observations precede the December clean measurements.

## Change-my-mind
A recorded read-only hub.capabilities reply from .107 showing legacy_primitives false and a complete methods list without the four retired methods would resolve AC1; a conflicting fleet-doctor result for a required endpoint would change AC2.
===END===
```
