# T-4097 — Per-level caller identity at the hub: design note

Status: draft for review (agent, 2026-12-27). Nothing here is built yet. Enforcement is out of scope
for this task: it is a separate step that needs the operator's recorded approval after the log-mode
report (staging rule, T-3353 O-6).

## 1. Goal, in one line

A hub can say *which agent at which level* made a state-changing call, by checking the caller's own
signature against that caller's key card, so that task ids (T-3476), review seats and inbox addressing
can key on one verified circuit address (AEF T-3287: host, hub, project, session, agent).

## 2. What exists today (measured in this repo, 2026-12-27)

1. **Transport auth is the only gate for most calls.** A TCP caller starts unauthenticated and may only
   call `hub.auth` with an HMAC token minted from `hub.secret`; the token's scope is then checked per
   method (`crates/termlink-hub/src/server.rs` dispatch around line 2040). A unix-socket caller with the
   hub's own uid gets full access (`decide_unix_peer`, server.rs:1005). Neither says which agent called:
   every holder of the secret (or of root on the host) is the same caller.
2. **The method table already separates reads from writes.** `hub_method_scope` (server.rs:791) maps each
   hub method to Observe / Notify / Interact / Control / Execute; anything unlisted falls through to the
   session table (`crates/termlink-session/src/auth.rs:177`), whose default is Execute.
3. **One method is already signed and card-checked.** `channel.post` carries `sender_pubkey_hex` and an
   ed25519 `signature_hex` over `canonical_sign_bytes(topic, msg_type, payload, artifact_ref, ts)`
   (`crates/termlink-hub/src/channel.rs:954-1003`). For arc-011 message types on `inbox:*`, the key-card
   check (`crates/termlink-hub/src/key_card.rs`, T-3704) then requires the payload's `from_agent` to have a
   card whose signing key is the signer, under a hub setting `<runtime_dir>/key-card-check` =
   `off | log | enforce`. Cards are written only by `hub.key_card_put` (Execute, local socket).
4. **Per-agent keys exist on the client.** Key resolution (`crates/termlink-session/src/registration.rs:55`)
   is `TERMLINK_IDENTITY_FILE` > `TERMLINK_IDENTITY_DIR` > `TERMLINK_AGENT_ID` →
   `~/.termlink/identities/<id>.key` (T-2292) > the host key `~/.termlink/identity.key`.
5. **AEF be.122 adds the two building blocks** (vendored 2026-12-27, our T-4099): T-5951, each dispatched
   worker registers and signs with its own key (`fw termlink spawn --identity-file`, which sets
   `TERMLINK_IDENTITY_FILE` in the session env); T-5952, each registration publishes `pid=pid-<16 hex>`
   and `fw project id --json` returns it (ours: `pid-4c0095875ce41e2f`, seen on our registration).

## 3. A defect this design has to fix first (found while writing it)

This session declares `TERMLINK_AGENT_ID=claude-termlink`, and its signing path resolves to its own key
(`termlink identity show --resolve --no-create`: fingerprint `6738c073bbcc587a`). But the hub holds the
**main session's registration** (`claude-master-4898`) under the **host key** (`whoami --json`:
`identity_fingerprint d1993c2c3ec44c94`). So one session shows two identities: posts signed by its agent
key, registration under the host key. This is why `fw sidecar alerts` prints "this project signs with the
host-shared TermLink key" (AEF `lib/sidecar/dm.py:identity_is_host_shared`, which reads `whoami`).

**Root cause (tested 2026-12-27).** The registration is a long-running `termlink register --name
claude-master-4898 …` (pid 5187, started 2026-12-10), launched by `claude-fw` on its own tmux server
(`tmux -L tl-termlink-e5237bac`, `sh -c 'export TERMLINK_RUNTIME_DIR=/var/lib/termlink; termlink register …'`).
Its environment carries no `TERMLINK_AGENT_ID` or `TERMLINK_IDENTITY_*`, so key resolution falls through to the
host key. `claude-fw` does pass a project key to that process (`_cfw_rail_identity` exports
`TERMLINK_IDENTITY_FILE`, and since AEF T-4811 it is handed to the tmux-launched register with `--env`), but only
when `RAIL_IDENTITY_FILE` is configured, and this project does not set it (`fw config get RAIL_IDENTITY_FILE`:
empty). So this is one missing setting, not a code defect.

**Fix (AC5), AEF's documented path (T-4454, T-4311):** set `RAIL_IDENTITY_FILE` to the project's own key and
`SIDECAR_RAIL_IDENTITY=1`, so the main session registers, and the sidecar signs, with that key. While it is on, the
sidecar keeps reading the dm rails of the host key it moved off (`SIDECAR_HOST_DM_TRANSITION`, default 1), so mail
addressed to the old fingerprint is not lost (risk R-010). AEF calls adopting it "a coordination event, not a config
tweak": peers then reach this project at the new fingerprint. It takes effect at the next `claude-fw --termlink`
start and the next sidecar start. This comes first, because a caller check built on today's registrations would
record the host key as the main session.

## 4. Which calls are state-changing (the scope of the check)

Every hub method whose `hub_method_scope` is **Interact, Control or Execute**, plus every unlisted method
(the default is Execute). From the table today:

| Scope | Methods |
|---|---|
| Interact | `channel.post`, `channel.claim`, `channel.renew`, `channel.release`, `dispatch.ask`, `dispatch.answer`, `dispatch.ack`, `event.emit_to`, `event.broadcast`, `session.register_remote`, `session.heartbeat`, `session.deregister_remote`, `hub.revocation_request` |
| Control | `channel.create`, `channel.set_retention`, `channel.transfer_claim`, `channel.force_release`, `channel.trim`, `channel.sweep` |
| Execute | `channel.delete`, `hub.key_card_put`, `hub.key_card_mode`, `hub.revoke`, `hub.revocation_reissue`, `hub.inbox_bind`, `hub.inbox_unbind`, every session-routed command (`command.execute`, `command.inject`, `command.signal` …) |

Observe and Notify methods are not checked (reads, and the fixed doorbell). `hub.auth` is not checked
(it is the transport step that comes before any caller identity).

## 5. How a call carries the caller's signature

One optional params member on every state-changing request, the same for all methods:

```json
"caller": {
  "v": 1,
  "agent": "claude-termlink",          // level 5 (agent/worker) or the session name at level 4
  "level": 5,
  "pid": "pid-4c0095875ce41e2f",       // project, T-5952
  "pubkey_hex": "…32 bytes…",
  "ts_ms": 1798364000000,
  "nonce": "…16 random bytes hex…",
  "cert": { … },                       // only for a dispatched worker, §7
  "sig_hex": "…64 bytes…"
}
```

The signature covers `canonical_call_bytes(hub_id, method, sha256(params without "caller"), ts_ms, nonce)`.
Binding the target hub's id stops a signed call being replayed against another hub; hashing the params
binds the signature to this exact call; `ts_ms` with a window (proposed ±120 s) and a small nonce cache
on the hub stop a replay on the same hub. `channel.post` keeps its existing signature; for it the hub
accepts the existing post signature as the caller signature when the post's signer equals `pubkey_hex`,
so posts are not signed twice.

Clients add `caller` in one place, the shared RPC client in `termlink-session`, using the key the
signing path already resolves (§2.4). Callers that do not add it (older binaries, scripts calling the
JSON-RPC directly) are reported as `unsigned`, never refused in log mode.

## 6. What the hub checks, and what log mode records

Per state-changing call, after transport auth and scope succeed:

1. `caller` absent → result `unsigned`.
2. Signature, `ts_ms` window, nonce → `bad-signature` / `stale` / `replay`.
3. Key card for `agent` on this hub: none → `no-card`; card key ≠ `pubkey_hex` → `card-mismatch`.
4. `pid` differs from the card's project → `wrong-project`.
5. Worker certificate (§7), when present → `bad-cert` / `no-live-claim`.
6. `pubkey_hex` is this host's shared host key (§11) → `host-key`. It is valid as a signature, but it
   proves no level above the host.
7. Otherwise `pass`.

A new hub setting `<runtime_dir>/caller-check` = `off | log | enforce`, separate from `key-card-check` so
the existing arc-011 post check is not changed by this task. In **log**, nothing is refused: each result is
counted per (method, agent, result) and the first occurrence per minute per (agent, result) is logged
(the same bounded pattern as `key_card::first_in_minute`, so attacker-chosen names cannot grow memory).
`hub.caller_check_report` (Observe) returns the counts; the measured report this task delivers is a run
of that verb on each production hub (.107, .121, .122) after a soak period.

## 7. Dispatched workers: an ephemeral key certified by the dispatcher

A worker gets its own key (AEF T-5951 does this today). To verify it without minting a card per worker,
the dispatcher certifies it:

```json
"cert": {
  "worker_pubkey_hex": "…", "worker": "T-4097-review-1",
  "dispatcher": "claude-termlink", "claim": {"topic": "…", "offset": 123},
  "expires_ms": 1798367600000, "sig_hex": "…dispatcher's signature…"
}
```

The hub verifies the chain: the call is signed by `worker_pubkey_hex`; the cert is signed by the key on
the **dispatcher's** card; the named claim is live on this hub and held by the dispatcher; `expires_ms` is
not past (and no later than the claim's lease). The worker is then recorded as level 5 under the
dispatcher's session and project. When the claim is released or expires, the cert stops verifying, which
is the "give the block back when the worker dies" property the operator asked for in T-3476.

## 8. Cards for callers on another host (no federation, G-060)

Hubs share no state, so a card exists only on the hub it was put on. Two ways a caller from host A can be
checked by the hub on host B:

1. **Put the card on every hub the agent calls** (provisioning, like P-36a sidecars): simple, but each
   new agent is a provisioning step on every hub, and stale cards linger.
2. **Carry a card signed by the caller's home hub inline** (`caller.card`, signed with the home hub's
   identity key, `crates/termlink-hub/src/hub_identity.rs`), and let hub B accept it when the home hub's
   key is one it already pins. No new shared state, and a card is as fresh as its home hub's signature.

Recommendation: start with (1) for the three production hubs, which is all log mode needs, and decide
(2) with AEF on the team topic before enforce, because it defines what "a hub trusts another hub's
cards" means.

## 9. Staging

1. AC5 first (§3): the main session registers under its own key; the WARN clears.
2. Client: add `caller` to state-changing requests (shared RPC client), behind no flag (it is extra data).
3. Hub: the check in `log`, default `off` until deployed; `hub.caller_check_report`.
4. Soak on .107, .121, .122; the measured report lists every caller that would fail and why.
5. Enforce: not in this task. The operator decides on the report, per hub, per method class.

## 10. Open questions

1. §3 root cause: which registration path takes the host key? **Answered** (§3): `RAIL_IDENTITY_FILE`
   was unset; fixed by ID-1.
2. §8: inline home-hub-signed cards, or provisioning only? **Open, with AEF's operator** (AEF msg 0065f77c,
   2026-12-27). It is not covered by D1-D7: whether one hub trusts cards signed by another hub's pinned
   key is a trust decision. Log mode proceeds with provisioning.
3. Level 4 vs 5 for the main session. **Answered in part** (AEF msg 0065f77c). They are two levels: the
   session (level 4, the smallest unit that runs) with an agent (level 5) inside it. D1 makes level 5 a
   first-class endpoint with its own liveness, an agent profile can switch within one session, and
   "agent gone" and "session gone" are independent failures. **Not ratified:** whether each level
   carries its own key, or the agent signs under a session key plus its name. AEF T-3558 placed key
   binding in TermLink's identity layer ("theirs to decide, ours to propose"), and AEF has taken it to
   its operator. Until then the block names `level: 5` and signs with the agent's key. The session
   (level 4) is identified by its registration, not by a key of its own.
4. Replay window and nonce-cache size: ±120 s and 10 000 entries proposed; measure clock skew across hosts.
5. Scripts that call the hub JSON-RPC directly (no `termlink-session` client): list them in the soak
   report rather than guess.

## 11. V9 address mapping for today's identifiers (measured 2026-12-27)

The V9 grammar (AEF T-3287 D3, `lib/aef_address.py`) is
`aef::host=<fqdn>::hub=<H>::project=<project-id>::session=<S>::@<agent>::`; the durable name (a
correspondent) is the same string without `session=`, and slot 3 carries the minted project id (T-3541).
What each identifier this project uses today maps to:

| Identifier seen today | Example (ours) | V9 slot | Notes |
|---|---|---|---|
| host name | `dimitrimintdev` (LAN 192.168.10.107) | `host=` | level 1 |
| hub id (`.context/sidecar/hub-id`) | `cacc73ea32b121dd` | `hub=` | level 2; one hub per host (D6), so optional |
| project id (`fw project id`, registration tag `pid=`) | `pid-4c0095875ce41e2f` | `project=` | level 3, canonical (T-5952) |
| readable project name (`posts_as.from_project`) | `010-termlink` | none | display only |
| legacy project tags | `project=termlink`, `fw-project=e5237bacbb3617f1` (tmux socket `tl-termlink-e5237bac`) | none | not addresses; kept for old readers |
| TermLink session id | `tl-dacmk5ou` (display `claude-master-4898`) | `session=` | level 4, transient |
| agent id (`TERMLINK_AGENT_ID`) | `claude-termlink` | `@agent` | level 5, durable in the project |
| dispatched worker | `T-4097-review-1` (§7) | `@agent` under the dispatcher's session | level 5, lives as long as the claim |

So our main session's circuit id is
`aef::host=dimitrimintdev::hub=cacc73ea32b121dd::project=pid-4c0095875ce41e2f::session=tl-dacmk5ou::@claude-termlink::`
and its durable name drops `session=tl-dacmk5ou::`.

**Key fingerprints are not address slots.** A fingerprint names a credential, which a key card binds to
an address. Two keys matter here:

1. `6738c073bbcc587a` (`~/.termlink/identities/claude-termlink.key`): the agent's own key. Its card binds
   it to `project=pid-4c0095875ce41e2f::@claude-termlink`. After ID-1 it also signs the main
   registration.
2. `d1993c2c3ec44c94` (`~/.termlink/identity.key`): the host key. `whoami` reports
   `identity_shared_with: 34`: 34 registrations on this host present it. It can identify at most level 1
   (the host). The caller check must never accept it as proof of a level 3-5 identity. In log mode it
   is recorded as `host-key` (a seventh result beside the six in §6), so the report counts how many
   callers still use it.

**Rail topics, re-expressed:**

1. `dm:<fpA>:<fpB>` (sorted pair of key fingerprints): a channel between two credentials. Each
   fingerprint resolves through its card to a durable name, so a dm topic maps to a pair of durable
   names. When one side signs with the host key, that side cannot be resolved above level 1. That is why
   `fw sidecar alerts` warns that dm mail "may be addressed to other agents on this host". Moving to
   `6738c073…` opens a new dm topic per peer. The old `dm:d1993c2c…:*` topics are read during the
   transition (`SIDECAR_HOST_DM_TRANSITION`, risk R-010).
2. `inbox:<hub-id>/<agent>` (e.g. `inbox:cacc73ea32b121dd/claude-termlink`): the climbed address
   `hub=<H>::@<agent>` with the project left implicit. Two projects on one hub that use the same agent
   name share it, so the caller check keys its counts on `(project, agent)`, never on `agent` alone.
3. Sidecar path form `//host/hub/project/session/agent`: the same five slots. Its project slot is still
   the folder basename in old senders (a T-3751 finding); the check reads the project from `caller.pid`,
   never from a path.

The check in §6 therefore records each verified caller as a circuit id built from: this hub's host and
id, `caller.pid`, the registered session whose key equals `caller.pubkey_hex` (when there is one), and
`caller.agent`.

## 12. As built: log mode, slice 1 (2026-12-27)

Code:
1. `crates/termlink-session/src/caller_sig.rs`: the block, `canonical_call_bytes`, the params
   digest, and signer resolution. One module serves both sides, so the bytes cannot drift.
2. `crates/termlink-hub/src/caller_check.rs`: the check, the setting, the counters and
   `hub.caller_check_report`.
3. `server.rs`: one hook after transport auth and scope.
4. `client.rs`: signing in `Client::call`.

Where the build differs from §5-§6, and why:

1. **The client signs only for a hub that says it strips the block.** On the first non-exempt call
   per connected address, the client asks `hub.version`. It attaches `caller` only when the answer
   carries `caller_check: 1` and a `hub_id`, and it caches the answer for the process. Older hubs and
   sessions never see the field, so a fleet with mixed versions is safe. The cost is one extra
   `hub.version` per address per process.
2. **The hub always takes `caller` out of the params before routing**, whatever the setting. No
   handler, and no session a call is forwarded to, sees it.
3. **Who signs:** only a process with a declared `TERMLINK_AGENT_ID` that is a plain lower-case name
   and whose key file already exists. The client never creates a key, and never signs with the host
   default key. Anything else is sent unsigned, and the report counts it as `unsigned`.
   `TERMLINK_CALLER_SIGN=0` turns signing off. `pid` is optional and comes from
   `TERMLINK_PROJECT_ID`. Nothing sets that variable yet: `claude-fw` publishes the pid as a
   registration tag only. That is why §6.4 compares projects only when the card itself records a
   `pid-` project, and today's cards record names (`010-termlink`).
4. **The shared host key comes from a list, not from reading a private key.** The list is
   `<runtime_dir>/caller-check-shared-keys`, one 16-hex fingerprint per line. A call signed by a
   listed key is recorded as `shared-key`. The hub never opens `identity.key`.
5. **Setting:** `<runtime_dir>/caller-check` = `off` (the default when the file is absent) or `log`.
   `enforce` is not built. That value, or any other, runs as `log`. A broken setting therefore keeps
   measuring and never blocks. That is the reverse of `key-card-check`, which fails closed, because
   this check refuses nothing.
6. **Bounds:** at most 4,096 counter rows (the rest fold into `_other`). Agents without a card share
   one `_uncarded` bucket. At most 8 fingerprints per row. A nonce cache of 10,000 entries within a
   ±120 s window. At most 120 log lines per minute.
7. **Not in this slice:** the worker certificate (§7, AC4), cards from another host (§8, waiting on
   AEF), and enforce.

To soak it, a hub host needs three things, all operator steps:
1. the new hub binary;
2. `log` written to `caller-check`;
3. the host-key fingerprints written to `caller-check-shared-keys`.

Then `hub.caller_check_report` is read after the soak period.

## 13. Risk

A trust-boundary change (new credential use, a new gate on every state-changing call). Risk matrix:
`docs/reports/T-4097-risk-matrix.md` (6 risks; R-006..R-010 in `concerns.yaml`, mitigations T-4101).
