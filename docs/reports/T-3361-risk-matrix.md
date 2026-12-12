# Risk matrix — the daily two-agent canary on the test user (T-3361)

## Header

- **Change:** a daily cron job on .107 sends one message between two new
  production sidecars (`testdev-canary-a`, `testdev-canary-b`) on the real hub and starts real Claude Code sessions
  (headless, `claude -p`) under `testdev`'s stored login to receive and answer it (arc-011 plan unit P-29, B-19, E-78).
- **Baseline:** the state today: `testdev` exists with its own Claude login and a stored long-lived token (operator
  action 28, T-3685), used only in runs a person starts (the PH-1 acceptance, `scripts/arc011-ph1-demo.sh`). No
  sidecar and no cron job runs as `testdev`.
- **Task:** T-3361
- **Which trust boundaries move:** new unattended automation (the cron job and the sessions it starts); a new use of
  an existing credential (the stored token, now used daily with nobody watching); two new identities on the real hub.
  No new network path, no new listener, no new sandbox.

## The change as designed (what the scores below assume)

1. The cron line runs once a day as root, like every canary on this host, under `flock`; a second start while
   one runs exits at once. The script itself only sends, reads status and reads the receiver's transcript. The
   sessions it starts run as `testdev` (through `su - testdev -c`), never as root. (Corrected 2026-12-12 after the
   operator's ruling A on the estate: the first draft said the whole job runs as `testdev`. The sidecars run as
   root and hand their send and status sockets, not the admin socket, to `testdev`.)
2. It starts at most **two** sessions per run (the control and the probe), each with a hard time limit, a fixed
   prompt written in the script, `--setting-sources ""`, an empty working directory owned by `testdev`, and an
   allow-list of exactly two commands (`termlink sidecar reply …` and one harmless read).
3. The two sidecars have each other, and nobody else, in their address book and roster. No other agent's roster names
   them. Their switches (forwarding, election, ladder) are off.
4. The token stays where action 28 put it. It is not in the crontab, the script, the environment the script prints, or
   the log. The log is the script's own lines only (stdout of the sessions is not copied into it).
5. Every run has a negative control that must come back red, and the canary's log is watched for staleness (26 h).

## Scales

| Value | Likelihood | Impact |
|------:|------------|--------|
| 1 | rare | negligible |
| 2 | unlikely | minor |
| 3 | possible | moderate (one job or result wrong) |
| 4 | likely | major (token stolen or data leaked, contained) |
| 5 | almost certain | severe (node or network compromised, accounts lost) |

**Score** = likelihood × impact, 1-25. **Bands:** low 1-5, medium 6-12, high 15-25.

## Summary

| # | Risk | Domain | How to detect the door is open | How to detect it happening | Impact | Likelihood | Exists anyway (baseline)? | Introduced by the change? | Key mitigation |
|---|------|--------|--------------------------------|----------------------------|-------:|-----------:|---------------------------|---------------------------|----------------|
| 1 | A canary session does something other than answer the message | unattended automation | the session's allow-list or prompt in the script is wider than two commands | the session's transcript shows a tool call outside the allow-list; a file outside the canary directory changes | 3 | 2 | no | NEW | allow-list of two commands, fixed prompt, no settings sources, time limit, runs as `testdev` not root |
| 2 | The stored Claude token of `testdev` leaks or is spent without limit | credential | the token appears in the crontab, the script, a log, or a world-readable file | the env-leak canary fires; the subscription shows use outside the daily window | 4 | 2 | yes (the token is on disk since action 28; any `testdev` process can read it) | PARTLY NEW (daily unattended use; the storage is not new) | token never in crontab, script or log; one run a day under `flock`; at most two sessions, each time-limited |
| 3 | A green canary is believed although mail does not work | monitoring | the canary has no control, or its control is not checked | the control reads green; the log stops and nothing says so | 3 | 3 | no | NEW | a negative control every run that must be red (a control that is not red makes the run a tooling failure, never a pass); staleness alarm at 26 h; assertions read the receiver's transcript and the signed stage record, never the sender's answer |
| 4 | The canary identities are used to send mail to real agents | hub identity | a real agent's roster or address book names a canary agent | a canary key posts to an inbox other than the pair's | 2 | 2 | no | NEW | books and rosters of the pair name only each other; no roster elsewhere names them; a post to another inbox is held as a stranger's (existing rule) |

## Actor split (one table per risk)

Actors (fixed list): `own-agent-unintentional`, `human-unintentional`, `outsider-intentional`, `provider-host`, `intruder`.

### Risk 1 — a canary session does something other than answer the message

| # | Actor | How | L | I | Score | Mitigated L × I | Mitigated score |
|---|-------|-----|--:|--:|------:|-----------------|----------------:|
| 1.1 | own-agent-unintentional | the session misreads its prompt and runs other commands | 2 | 2 | 4 | 1 × 2 (allow-list of two commands) | 2 |
| 1.2 | human-unintentional | someone widens the allow-list while editing the script | 2 | 3 | 6 | 1 × 3 (a fixture pins the exact allow-list and prompt; a change fails the suite) | 3 |
| 1.3 | outsider-intentional | text in a message steers the session (prompt injection) | 1 | 3 | 3 | 1 × 2 (only the other canary sidecar is in the roster; the body is the script's own nonce) | 2 |
| 1.4 | provider-host | the model provider's session behaves differently after an update | 2 | 2 | 4 | 2 × 1 (allow-list bounds what it can do; a failed reply is a red canary, which is the wanted signal) | 2 |
| 1.5 | intruder | someone already inside `testdev` edits the script's copy | 1 | 3 | 3 | 1 × 3 (the script runs from the root-owned checkout, not from `testdev`'s home) | 3 |

### Risk 2 — the stored token leaks or is spent without limit

| # | Actor | How | L | I | Score | Mitigated L × I | Mitigated score |
|---|-------|-----|--:|--:|------:|-----------------|----------------:|
| 2.1 | own-agent-unintentional | the script prints its environment or a session's output into the log | 2 | 4 | 8 | 1 × 4 (the log holds the script's own lines only; a fixture greps the log of a run for the token's shape) | 4 |
| 2.2 | human-unintentional | the cron line is copied with the token inline | 1 | 4 | 4 | 1 × 4 | 4 |
| 2.3 | outsider-intentional | none: no new listener or path | 1 | 4 | 4 | 1 × 4 | 4 |
| 2.4 | provider-host | none new | 1 | 2 | 2 | 1 × 2 | 2 |
| 2.5 | intruder | a process inside `testdev` reads the token (possible today) | 2 | 4 | 8 | 2 × 4 (exists anyway; not changed by this job) | 8 |
| 2.6 | own-agent-unintentional | a defect starts sessions in a loop (spend) | 2 | 2 | 4 | 1 × 2 (`flock`, two sessions per run, time limits, daily cron) | 2 |

Row 2.5 exists in the baseline and is not introduced by this change: the token has been readable by any `testdev`
process since action 28. It is listed so the picture is complete.

### Risk 3 — a green canary is believed although mail does not work

| # | Actor | How | L | I | Score | Mitigated L × I | Mitigated score |
|---|-------|-----|--:|--:|------:|-----------------|----------------:|
| 3.1 | own-agent-unintentional | the assertion reads the sender's "sent" answer, or a stage the receiver did not reach | 3 | 3 | 9 | 1 × 3 (receiver's transcript and signed record; daily control must be red; mutants on the script) | 3 |
| 3.2 | human-unintentional | the cron stops (uninstall, reboot without re-install) and nobody notices | 3 | 3 | 9 | 1 × 3 (staleness alarm at 26 h through the canary meta-check; lands in needs-attention) | 3 |
| 3.3 | outsider-intentional | handles canary messages honestly and drops others (threat model 13.3.b) | 2 | 3 | 6 | 2 × 3 (not mitigated by a canary; stated in its SCOPE line) | 6 |
| 3.4 | provider-host | none | 1 | 2 | 2 | 1 × 2 | 2 |
| 3.5 | intruder | edits the canary log to look fresh | 1 | 3 | 3 | 1 × 3 | 3 |

Row 3.3 is the known limit of any canary, recorded in the threat model (13.3.b) as an accepted residual. The hazard
(an outsider dropping mail selectively) exists whether or not a canary runs; the belief in a green canary is new
with this change, so the row counts as INTRODUCED (reviewer finding, 2026-12-12). The canary's scope line says it.

### Risk 4 — the canary identities are used to send mail to real agents

| # | Actor | How | L | I | Score | Mitigated L × I | Mitigated score |
|---|-------|-----|--:|--:|------:|-----------------|----------------:|
| 4.1 | own-agent-unintentional | a later change adds a canary agent to a real address book | 2 | 2 | 4 | 1 × 2 (the provisioning refuses a book for the pair that names anyone else) | 2 |
| 4.2 | human-unintentional | the operator admits a canary key at a real sidecar | 1 | 2 | 2 | 1 × 2 | 2 |
| 4.3 | outsider-intentional | none: keys are local files | 1 | 2 | 2 | 1 × 2 | 2 |
| 4.4 | provider-host | none | 1 | 1 | 1 | 1 × 1 | 1 |
| 4.5 | intruder | a process inside `testdev` signs as a canary agent | 2 | 2 | 4 | 2 × 2 (reaches only the other canary agent) | 4 |

## Rule

Risks with an actor at 6 or more before mitigation: 1 (row 1.2), 2 (rows 2.1, 2.5), 3 (rows 3.1, 3.2, 3.3).
Each has an entry in `.context/project/concerns.yaml` (`type: risk`) with this task as the mitigation task, because
the mitigations are part of what this task builds.

**For the operator (risk acceptance only):** after mitigation, two rows stay at 6 or more.

- Row 3.3 (score 6): INTRODUCED. The canary is what one might wrongly trust against selective loss; it is the
  accepted residual of any canary (threat model 13.3.b), not made worse in kind. It needs the operator's acceptance
  as an introduced residual.
- Row 2.5 (score 8): exists in the baseline (the token has been readable by any `testdev` process since action
  28), not introduced.

One INTRODUCED row (3.3, score 6) stays at 6 or more after mitigation; no risk is at 15 or more.

**Accepted by the operator, 2026-12-12 ("A", recorded in T-3361 Decisions):** row 3.3 as an introduced residual,
with the canary's scope line as its stated limit.

## Review

Independent review 2026-12-12 (`fw reviewer judge T-3938`, dispatch judge-t-3938-r3-27ef471dcca2, verdict
V-20261212-212f64ed): **amber**. All scores checked and none off by a band; no missing risk in the three named areas.
One finding: row 3.3 was called "not introduced" although its risk is marked NEW; applied above (row 3.3 is now
INTRODUCED and listed for the operator's acceptance). Evidence:
`.context/reviews/evidence/T-3938/AC1-judge-t-3938-r3-27ef471dcca2.md`.

The matrix assumes sessions that run as `testdev`. If the estate the operator chooses runs the sessions as root,
risk 1 is re-scored before anything is installed.
