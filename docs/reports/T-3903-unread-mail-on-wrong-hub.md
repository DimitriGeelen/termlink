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

### Spike 2 (IW-2): can a sender learn at send time that nothing reads the topic — 2026-12-04/05

Measured on the .107 hub.

**Hub activity counters cannot tell.** `channel.list` carries `activity` per topic, but a
fetch is any fetch (sweeps, scans, peeks; AEF T-5149 says the same):

| Topic | fetches_total | Was it read by its addressee? |
|---|---|---|
| `dm:9219671e28054458:d1993c2c3ec44c94` | 848,106 | no (5 days unanswered) |
| `dm:3bba15e681b3a078:9219671e28054458` | 165,230 | no (13 days) |
| `inbox:cacc73ea32b121dd/150-skills-manager` | 10 | no (`unread_since_ms` set, the only honest signal here) |
| `inbox:cacc73ea32b121dd/010-termlink` | 319,176 | yes |

`readers` is null on all of them.

**The hub's consumer list CAN tell, where the reader proves itself.** `inbox.consumers`
(T-3700, `termlink hub inbox consumers <topic> --json`) lists who read an inbox in a window,
`proven` (signed read proof, key card checked) or `claimed`:

| Inbox | Consumer record |
|---|---|
| `inbox:…/claude-termlink` (Rust W1 sidecar) | agent `claude-termlink`, `strength: proven`, key_fp, instance, last_ms |
| `inbox:…/010-termlink` (Python fw sidecar) | `(unnamed)`, `claimed`, "no reader named" |
| `inbox:…/999-Agentic-Engineering-Framework` | `(unnamed)`, `claimed` |
| `inbox:…/150-skills-manager` (nobody's) | `(unnamed)`, `claimed` — my own peek |

So today the answer is "yes for inboxes read by a proving reader, no for the rest": a project
inbox read by the Python sidecar looks exactly like one that only a sweep or a curious peer
peeked at. The Python sidecar passes no reader name or proof on its hub read
(`.agentic-framework/lib/sidecar/watcher.py:320-324` passes a `reader` callable, not an
identity). `inbox.consumers` covers `inbox:*` only; `dm:*` rails have no equivalent.

**After the send, receipts already tell.** `fw sidecar receipts` shows RECEIVED / HANDED_OVER
per message, and those were correct every time today. The sender-side ladder
(`.agentic-framework/lib/sidecar/retry.py`) reposts, then nudges, then escalates, but the
nudge goes to the same project inbox as the original (retry.py:300-318): five nudges to 150
sat on the same unread .107 inbox as the message they pointed at.

### IW-3: what a send with no reader should do

Three layers, cheapest first; each closes a different hole.

1. **Never guess the local hub.** Both fallbacks become a refusal that names the fix
   (`--hub <home hub>` or the explicit circuit). This alone would have stopped all five of
   today's cases at the sender's prompt. Path A is ours; path B is AEF T-5548.
2. **Check for a proven reader before reporting success.** For `inbox:*`, ask
   `inbox.consumers`: a proven consumer inside the window means "a reader exists"; only
   unnamed/claimed readers, or none, means the send says so ("accepted, no proven reader in
   24h") instead of "delivered". Needs readers to name and prove themselves (the Python
   sidecar does not yet).
3. **Report undelivered by deadline, on a different route.** No RECEIVED receipt within the
   ladder's deadline is surfaced to the SENDER's session as undelivered (it already is, in
   `fw sidecar receipts`, but nobody is told), and the nudge must not reuse the route that is
   not being read.

Redirecting silently to another hub is not proposed: a send that goes somewhere other than
where the sender said is another guess.

### IW-4: who builds what

| Piece | Owner |
|---|---|
| `termlink agent contact` / `channel dm`: no LIVE presence → refuse with a hint, not the local hub (agent.rs:1310-1327) | TermLink (this repo) |
| `dm:` rails keyed by the host-shared fingerprint (one rail for every project on a host): document as not a mail route between projects; point to the sidecar route | TermLink |
| `resolve()` numbered-id local guess (addressing.py:462-463) | AEF T-5548 (filed) |
| Python sidecar names/proves itself on hub reads, so `inbox.consumers` means something for project inboxes | AEF (propose) |
| Send-time reader check using `inbox.consumers` | AEF, in `fw sidecar send` (hub side exists) |
| Nudge on a different route; undelivered surfaced to the sender | AEF (retry.py) |
| Receiver side: rails an identity answers for are listed or bounce | AEF T-5544 (filed) |

TermLink's share is small and bounded: one refusal in the CLI plus tests, and a doc note.

## Dialogue Log

- 2026-12-04: operator chose T-3903 over T-3905 as the next work ("I do suggest we do next",
  after the agent recommended T-3903).
