# T-3333 — Hub steward agent: research artifact

Inception T-3333 (operator idea 2026-10-03, out of T-3330 IW-1): an always-on AEF agent per hub that owns
communication telemetry, surfaces urgent alarms, escalates accumulated stalls like audit warnings, and hosts the
learning from message traffic. Recorded recommendation: DEFER, with open points 3a (how urgent alarms surface),
3b (how stalls escalate), and who runs the observability and learning (T-3319). Written 2026-12-23 under T-3990
(audit finding C-001), against what has been built since.

## The four functions, and what does each today

| Steward function | What exists now (code, not an agent) | Gap |
|---|---|---|
| Own communication telemetry | Each sidecar's status with fresh/stale fields (T-3708), its stage chain per message, latency log, and since 2026-12-13 its own verdict history (T-3714 step 2, live on all six sidecars); daily telemetry roll-up on the fleet hubs posting to .107 (T-3615, partly built) | No single reader over all sidecars of a host: **T-3714 step 3** (designed, unbuilt). Audit logs keep ~11 h, so no long view: **T-4088** |
| Surface urgent alarms (3a) | The sidecar's needs-attention list (R-37) and mail surfacing into the session; `scripts/session-start-alerts.sh`; runme start/finish notices into the main session (T-3884); the remote-inbox relay's outage notices (seen live 2026-12-16..23 for greenfield); a FIRING canary files its own task (`canary-escalation-file.sh`, T-2985; e.g. T-4087 on 2026-12-23) | none for alarms as such |
| Escalate accumulated stalls (3b) | The guard layer's 14-day WARN clock and WARN escalation file; the unanswered-mail sweep (T-3618); the sender's retry ladder and dead-letter (T-3358, the audit's "2 consults dead-lettered"); the audit's own acknowledgement check (T-3670) | the daily digest R-36 (plan P-67, PH-6), the scheduled reading the operator would see in one place |
| Host the learning from traffic | T-3319 GO (2026-10-02): TermLink extracts and publishes an evidence digest on framework:pickup, AEF owns the conclusions; T-3324 coded 98 filings into 5 recurring classes | the digest as a standing job |

"Always-on" is already true for the code that does these: every sidecar is a systemd unit with `Restart=always`, the
hub is a systemd unit, and the per-project tmux servers are transient systemd units (T-3620).

## What the design rules since October say

- The operator's election ruling (CR-8.10, 2026-12-10): "The election doesn't need a human prompt." The arc-011
  design keeps an AI agent off the delivery path; decisions such as who is main are made by code.
- The operational-effectiveness principle (operator, T-3714): "the best OE testing is having telemetry of the process
  being executed." The steward's telemetry role is answered by the running process reporting on itself, read by one
  host-level reader, not by an agent watching it.

## Options

- **A. NO-GO on a separate steward agent.** Its four functions are carried by code that exists or is planned; the
  two real gaps are T-3714 step 3 (host reader) and the daily digest R-36, with T-4088 for a long view. No new agent.
- **B. DEFER until T-3714 step 3 and R-36 are built**, then ask again whether anything is left that needs judgement
  (an agent) rather than rules (code).
- **C. GO on an agent per hub now**, on top of the code. It adds a new always-on AI process per hub, with its own
  credentials and failure modes, to do what the reader and digest would do deterministically.

## Recommendation

**A (NO-GO on a separate agent),** with the gap carried by T-3714 step 3 and the R-36 digest. If the operator would
rather keep the idea alive until those exist, B is the honest alternative; C is not recommended.

## Sources

- T-3333 Recommendation (2026-10-03..18); T-3330 IW-1; T-3319 Decision (GO, 2026-10-02); T-3324
- `docs/reports/T-3714-operational-effectiveness.md` items 12-17 (steps 1-5); T-3714 step 2 deploy (2026-12-13)
- `docs/design/interactive-agent-communication-08-plan.md` 14.10 (CR-8.10)
- Live 2026-12-16..23: relay outage notices, runme notices, canary-filed T-4087
