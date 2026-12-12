# T-3371 — objectives.yaml checked against what happened since 2026-11-01 (operator choice B, 2026-12-12)

The file was last rewritten on 2026-11-01 (T-3642) from the purpose the operator adopted under T-3612 (draft v0.9). It is not the October draft. Each line below is a proposed change; nothing in `.context/project/objectives.yaml` is changed until the operator rules.

## Still accurate (no change proposed)

1. Headline — "every message reaches the recipient it is meant for … or it is loudly stuck" matches what arc-011 built.
2. P-3, P-4, P-5, P-7, DP-1, DP-2, DP-4, DP-5, out_of_scope — no fact in them has changed. (P-5's "not yet" items T-3615, T-3423, T-2422 are all still open.)

## Stale facts (proposed corrections)

| id | where | says today | fact now | proposed |
|---|---|---|---|---|
| M1 | P-1 measure | "Not yet: the sender-visible stage chain on every rail (arc-011 PH-2..PH-4)" | the sidecar writes a signed stage chain per message (RECEIVED, STORED, CLAIMED, HANDED_OVER, REPLIED) with receipts back to the sender; the daily two-agent message canary (T-3361) runs a real session end to end with a red control | move to "Today: the stage chain on the sidecar route; the daily message canary"; keep "Not yet: on every rail" |
| M2 | P-2 measure | "Next: who holds main, is it alive (T-3619)" | T-3619 completed | move to "Today" |
| M3 | P-2 measure | "Not yet: … the readiness-gated fenced main lease (T-3359)" | T-3359 completed; role mail is handed only to the session holding the lease | move to "Today" |
| M4 | P-2 measure | (absent) | T-3363 completed: each project declares its mail hub; sidecars refuse a different hub at start | add to "Today" |
| M5 | P-6 measure | "Today: the release-publication canary is empty" | it is FIRING (three WARN guards red over 14 days, doc-lint workflow last green 44 days ago); releases themselves publish (v0.12.13 has its 6 files); Homebrew is stuck at 0.9.1 (T-3754, waits for the operator's tap repo and token) | "Today: tagged releases publish their binaries. Not yet: brew install and upgrade (T-3754); the release-publication canary is red on guard debt" |
| M6 | DP-3 measure | "kept by hand until the cap check is built" | T-3644 completed: `.context/checks/guard-cap-baseline`, one in one out enforced at commit | "enforced by the guard-cap baseline (T-3644)" |

## New, from today's discussion (operator's words)

| id | proposed |
|---|---|
| M7 | The operator, 2026-12-12: "the best OE testing is having telemetry of the process being executed. No simulated test … The most reliable data is data from the process running." Proposed as P-1's measure principle: P-1 is proven by telemetry from the running process (stage events, per-tick verdict history, hand-over evidence references, T-3714), with the canary as the control that must go red — not by simulated tests alone. Alternative: a new DP-6 for the development project. |
