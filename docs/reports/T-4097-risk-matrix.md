# Risk matrix — per-level caller identity on state-changing hub calls (T-4097)

## Header

- **Change:** hub calls that change state carry the caller's own signature (agent level 5, session level 4) and the hub
  checks it against the caller's key card, in `log` mode first; dispatched workers get dispatcher-certified ephemeral
  keys; the main session registers under its own key instead of the host-shared key. Design:
  `docs/reports/T-4097-circuit-identity-design.md`.
- **Baseline:** today — transport auth only (`hub.secret` HMAC token + scope; same-uid unix socket = full access);
  only arc-011 `channel.post` to `inbox:*` is card-checked (T-3704); the main session registers under the host key.
- **Task:** T-4097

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
| 1 | Enforce switched on too early refuses a legitimate caller (claims, posts, registrations stop) | availability | `<runtime_dir>/caller-check` reads `enforce` while the log report still lists failing real callers | refusal counts in `hub.caller_check_report`; callers' errors | 4 | 2 | no | NEW (the check itself) | default `off`; `log` first; enforce only on the operator's recorded approval after the soak report, per hub |
| 2 | A per-agent private key is copied and used to sign as that agent | credential | key files under `~/.termlink/identities/` readable by any root process | a call signed by a known key from an unexpected host or session (log rows) | 4 | 2 | yes (the keys exist and sign posts today) | PARTLY NEW (the hub starts to trust them for every write) | keys 0600; per-worker ephemeral keys (short-lived); revocation (`hub.revoke`); key per session, never the host key |
| 3 | A worker certificate keeps working after the worker's claim ends | authorisation | `cert.expires_ms` later than the claim lease | a `pass` for a worker whose claim is released or expired | 3 | 2 | no | NEW | hub checks the named claim is live and held by the dispatcher; expiry capped at the lease; fixture test |
| 4 | A captured signed call is replayed (same hub, or another hub) | integrity | no `ts_ms` window or nonce cache; hub id not in the signed bytes | duplicate nonce or stale timestamp counts in the report | 3 | 2 | no | NEW (new signed envelope) | hub id + params hash + ts + nonce signed; ±120 s window; bounded nonce cache |
| 5 | Moving the main session off the host key changes its dm rail fingerprint, so mail on the old rails is missed | messaging | the main session's registration key differs from the key peers address | `fw sidecar alerts` shows unread mail on a rail keyed by the old fingerprint | 3 | 3 | no | NEW (AC5) | read the legacy host rail during the transition (AEF `legacy_host_fingerprint`, T-4311); tell peers the new fingerprint; message canary after the switch |
| 6 | Log mode writes caller names and key fingerprints into hub logs | privacy | per-call log lines with agent and fingerprint | log size and content | 1 | 3 | yes (posts already log sender ids) | PARTLY NEW | first-in-minute per (agent, result) only; counts, not payloads; no params logged |

## Actor split (one table per risk)

Actors (fixed list): `own-agent-unintentional`, `human-unintentional`, `outsider-intentional`, `provider-host`, `intruder`.

### Risk 1 — Enforce switched on too early

| # | Actor | How | L | I | Score | Mitigated L × I | Mitigated score |
|---|-------|-----|--:|--:|------:|-----------------|----------------:|
| 1.1 | own-agent-unintentional | an agent sets `caller-check enforce` (Execute RPC) before the soak report, e.g. while testing | 2 | 4 | 8 | 1 × 4 | 4 |
| 1.2 | human-unintentional | the operator approves enforce on a report that missed a rarely-run caller (a monthly cron) | 2 | 3 | 6 | 1 × 3 | 3 |
| 1.3 | outsider-intentional | needs Execute scope on the hub to flip the mode; out of reach without the hub secret | 1 | 4 | 4 | 1 × 4 | 4 |
| 1.4 | provider-host | none (local file on our hosts) | 1 | 1 | 1 | 1 × 1 | 1 |
| 1.5 | intruder | an intruder with root flips it to cause an outage; root can stop the hub anyway | 1 | 4 | 4 | 1 × 4 | 4 |

### Risk 2 — Per-agent key copied and used

| # | Actor | How | L | I | Score | Mitigated L × I | Mitigated score | Introduced |
|---|-------|-----|--:|--:|------:|-----------------|----------------:|------------|
| 2.1 | own-agent-unintentional | an agent reads another agent's key file (all run as root) and signs with it, e.g. a script picking the wrong `TERMLINK_IDENTITY_FILE`; new: the hub now trusts that signature for every write | 2 | 3 | 6 | 1 × 3 | 3 | yes |
| 2.2 | human-unintentional | a key file is copied into a backup or another host | 1 | 3 | 3 | 1 × 3 | 3 | no |
| 2.3 | outsider-intentional | needs a foothold on the host first | 1 | 4 | 4 | 1 × 4 | 4 | no |
| 2.4 | provider-host | the VM/container host can read the disk | 1 | 4 | 4 | 1 × 4 | 4 | no |
| 2.5 | intruder | root on the host reads every key and signs as anyone; exists today (root also reads `hub.secret` and has the same-uid socket) | 2 | 4 | 8 | 2 × 3 | 6 | no |

### Risk 3 — Worker certificate outlives its claim

| # | Actor | How | L | I | Score | Mitigated L × I | Mitigated score |
|---|-------|-----|--:|--:|------:|-----------------|----------------:|
| 3.1 | own-agent-unintentional | a dispatcher issues a long expiry; a crashed worker's process keeps calling | 2 | 3 | 6 | 1 × 3 | 3 |
| 3.2 | human-unintentional | none (no human issues certificates) | 1 | 1 | 1 | 1 × 1 | 1 |
| 3.3 | outsider-intentional | steals a worker's ephemeral key and certificate within the lease | 1 | 3 | 3 | 1 × 2 | 2 |
| 3.4 | provider-host | none | 1 | 1 | 1 | 1 × 1 | 1 |
| 3.5 | intruder | root reads a live worker key; bounded by the lease | 1 | 3 | 3 | 1 × 2 | 2 |

### Risk 4 — Signed call replayed

| # | Actor | How | L | I | Score | Mitigated L × I | Mitigated score |
|---|-------|-----|--:|--:|------:|-----------------|----------------:|
| 4.1 | own-agent-unintentional | a retry loop resends the same signed request | 2 | 2 | 4 | 1 × 2 | 2 |
| 4.2 | human-unintentional | none | 1 | 1 | 1 | 1 × 1 | 1 |
| 4.3 | outsider-intentional | captures a call (TLS terminates at the hub, so needs a foothold) and replays it | 1 | 3 | 3 | 1 × 2 | 2 |
| 4.4 | provider-host | none beyond 4.3 | 1 | 1 | 1 | 1 × 1 | 1 |
| 4.5 | intruder | replays a captured call against another hub | 2 | 3 | 6 | 1 × 3 | 3 |

### Risk 5 — Main-session key switch loses dm mail

| # | Actor | How | L | I | Score | Mitigated L × I | Mitigated score |
|---|-------|-----|--:|--:|------:|-----------------|----------------:|
| 5.1 | own-agent-unintentional | the switch lands without reading the legacy host rail; peers keep sending to the old fingerprint | 3 | 3 | 9 | 1 × 3 | 3 |
| 5.2 | human-unintentional | a peer project's operator pins the old fingerprint | 2 | 2 | 4 | 1 × 2 | 2 |
| 5.3 | outsider-intentional | none | 1 | 1 | 1 | 1 × 1 | 1 |
| 5.4 | provider-host | none | 1 | 1 | 1 | 1 × 1 | 1 |
| 5.5 | intruder | none beyond risk 2 | 1 | 1 | 1 | 1 × 1 | 1 |

### Risk 6 — Caller metadata in hub logs

| # | Actor | How | L | I | Score | Mitigated L × I | Mitigated score |
|---|-------|-----|--:|--:|------:|-----------------|----------------:|
| 6.1 | own-agent-unintentional | verbose logging of every call | 3 | 1 | 3 | 1 × 1 | 1 |
| 6.2 | human-unintentional | logs shared in a report | 2 | 1 | 2 | 1 × 1 | 1 |
| 6.3 | outsider-intentional | reads logs only with host access | 1 | 1 | 1 | 1 × 1 | 1 |
| 6.4 | provider-host | can read logs on disk | 1 | 1 | 1 | 1 × 1 | 1 |
| 6.5 | intruder | learns which agents exist | 1 | 2 | 2 | 1 × 2 | 2 |

## Result

- Risks with an actor at 6 or more (unmitigated): 1, 2, 3, 4, 5. Each gets a `type: risk` entry in
  `.context/project/concerns.yaml` and a mitigation task in arc `risk`.
- After mitigation, only 2.5 (intruder with root reads every key) stays at 6, and it is marked `Introduced: no`:
  root on the host already defeats the baseline (it reads `hub.secret` and has the same-uid socket). Risk 2 is PARTLY
  NEW only through 2.1 (the hub begins to trust agent keys for every write), which mitigates to 3. So no introduced
  risk needs operator acceptance at log mode; the reviewer checks this split. Enforce gets its own assessment.
- Nothing here is switched on by T-4097 beyond `log`; enforce is its own step with its own approval.
