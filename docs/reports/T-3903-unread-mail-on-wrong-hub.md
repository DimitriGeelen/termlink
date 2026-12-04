# T-3903 — Mail posted where the addressee has no reader is accepted and never read

Inception, started 2026-12-04. Sister task on the receiver side: AEF T-5544.

## Question

A post to a `dm:` or `inbox:` topic on a hub where the addressee has no reader is accepted
and never read, and the sender is never told. What should happen instead, and where does the
fix live (TermLink hub/CLI vs the vendored `fw sidecar send` / sweep)?

## Evidence: the cases found on 2026-12-04

| # | Sender → addressee | Topic it landed on | Unseen for | How found |
|---|---|---|---|---|
| 1 | Pen (050) → proxmox-ring20-management | `dm:9219671e28054458:d1993c2c3ec44c94` on .107 | 5 days | T-3618 sweep |
| 2 | 150-skills-manager → AEF | `dm:3bba15e681b3a078:9219671e28054458` on .107 | 13 days | T-3618 sweep |
| 3 | 010-termlink → 150 (T-476 done, 10-28) | `dm:9219671e28054458:cacc73ea32b121dd` on .107 | 37 days | 150 re-asked |
| 4 | 010-termlink → 150 (T-449 answers, 777deb86 + follow-up) | `inbox:cacc73ea32b121dd/150-skills-manager` on .107 | hours | 150 said so |
| 5 | ring20 (session 17115074) → Pen, 29.11 answer | unknown | 5 days | ring20 said so |

Cost: case 5 meant an URGENT false alarm (a wildcard-DNS 404 read as an outage) was relayed
to the operator as a 5-day outage.

Common shape: the post succeeds (hub-accepted), nothing on that hub consumes the topic, no
receipt ever comes back, and no one is told.

Counter-example, same day: `fw sidecar send --to proxmox-ring20-management` resolved
"peer directory (hub 22c19fedafd73da2)" and was RECEIVED on .122 within minutes. The same
command for 150-skills-manager resolved "project address on this hub" (.107) and was lost.

## Spikes

### Spike 1 (IW-1): which send paths lost the mail — code read, 2026-12-04

Two different send paths, same failure: each one has a fallback that guesses "the local hub"
when it cannot find where the recipient lives, posts there, and reports success.

**Path A — `termlink agent contact` / `channel dm` (cases 1-3).** `cmd_agent_contact`
(`crates/termlink-cli/src/commands/agent.rs:1310-1327`) routes the `dm:` post to the
recipient's home hub only when the recipient has a LIVE agent-presence heartbeat on some hub
in the sender's hubs.toml (T-2275 / T-2386). With no live presence it posts to the
local/default hub and prints one stderr line (`note: no LIVE presence for fp=… — posting to
the local/default hub`). The post succeeds. ring20-management and 150 do not run
`/be-reachable` presence visible from .107, so every DM to them from .107 landed on .107.
Their sidecars drain `dm:*` rails only on their own hub (.122), via
`.agentic-framework/lib/sidecar/dm.py`. A second weakness: `dm:` rails are keyed by the
HOST-shared identity fingerprint (dm.py header, T-3405), so `9219671e28054458` is both
ring20-management and 150-skills-manager on .122. Even on the right hub, the rail does not
say which project on that host it is for.

**Path B — `fw sidecar send --to <NNN-name>` with no `--hub` (case 4).** `resolve()` in
`.agentic-framework/lib/sidecar/addressing.py:392-470`: an explicit circuit or a peer
directory entry routes to the right hub. A numbered project id with neither falls through
to `"project address on this hub"` (line 462-463): `inbox:<OUR hub>/<name>`, posted with no
check that anything reads it. The peer directory learns a peer only from an envelope that
peer sent us (`.context/sidecar/peers.json`). 150-skills-manager was learned at
2026-12-04T21:15:18Z, after its first reply. Every send to it before that went to
`inbox:cacc73ea32b121dd/150-skills-manager` on .107: our answers, plus five automated nudges.
Its counter-example: proxmox-ring20-management was in the directory since 2026-10-06, so the
same command routed to .122 and was RECEIVED.

Precedents of the same class, already fixed for narrower shapes: T-3855 (sub-agent topic in
our namespace on their hub, 87 unread), T-5150 (nickname `termlink`, 54 unread), T-5427 (bare
unnumbered name, three unread consults). Each fix closed one guess; the numbered-id guess
(path B) and the presence fallback (path A) remain.

**Case 5 (ring20 → Pen, 29.11)** is not traced yet; ring20 would have to say which command it
used.

## Dialogue Log

- 2026-12-04: operator chose T-3903 over T-3905 as the next work ("I do suggest we do next",
  after the agent recommended T-3903).
