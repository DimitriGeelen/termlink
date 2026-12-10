#!/usr/bin/env bash
# T-1804 — deterministic doorbell+mail send verb (T-1800 build #1).
#
# Composes EXISTING termlink primitives (no protocol changes) into one atomic
# send so the SENDER always learns delivered-or-failed — closing the PL-011
# "ok:true means hub-accepted, NOT delivered" gap for conversational turns:
#
#   1. mail     : channel post <dm-topic> --msg-type turn  (the turn content)
#   2. doorbell : inject <peer-session> "/check-arc"        (wake the listener)
#   3. receipt  : poll the dm-topic (filtered by conversation_id) for a
#                 msg_type=receipt envelope (the receiver's ack)
#   4. re-ring  : if no receipt within the per-attempt timeout, ring again,
#                 up to --max-rings; then exit non-zero (NOT delivered).
#
# The turn is posted once up front; only the doorbell is repeated. An inject
# failure (e.g. listener session missing/renamed) is non-fatal — the mail is
# already posted and the receipt wait continues.
set -euo pipefail

TERMLINK="${TERMLINK_BIN:-termlink}"
# T-2396: directory of this script, so the receipt-wait can delegate to the
# extracted wake-confirm.sh (the single consumption-confirmation implementation).
SELF_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# T-2410: sender-side doorbell idle-gate. Source (a) the pure decision helper and
# (b) the T-2402 PTY-state probe primitive (BE_REACHABLE_PUSHWAKER_LIB=1 defines the
# helpers without running pushwaker main — only `set -u` + a TERMLINK assignment run
# at source time, both harmless here). Best-effort: if either lib is missing the
# gate silently disables and the ring falls back to the legacy blind inject.
_idle_gate_available=0
if [ -r "$SELF_DIR/lib-idle-gate.sh" ] && [ -r "$SELF_DIR/be-reachable-pushwaker.sh" ]; then
    # shellcheck disable=SC1091
    if . "$SELF_DIR/lib-idle-gate.sh" 2>/dev/null \
       && BE_REACHABLE_PUSHWAKER_LIB=1 . "$SELF_DIR/be-reachable-pushwaker.sh" 2>/dev/null; then
        _idle_gate_available=1
    fi
fi

die() { echo "agent-send: $*" >&2; exit 2; }

# T-3377 (port of AEF T-3286) — shared agent_id resolver (resolve_agent_id): the
# turn post stamps metadata.agent_id with the SENDER'S OWN instance identity so
# co-resident agents stop collapsing to one correspondent. Chain documented in the lib.
IDENTITY_LIB="${AGENT_IDENTITY_LIB:-$SELF_DIR/agent-identity.sh}"
[ -f "$IDENTITY_LIB" ] || die "agent-identity lib not found: $IDENTITY_LIB (set AGENT_IDENTITY_LIB to override)"
# shellcheck source=agent-identity.sh
. "$IDENTITY_LIB"

usage() {
    cat <<'EOF'
Usage: agent-send.sh --to-session <name> (--topic <dm-topic> | --peer-fp <fp>)
                     --message <text>
                     [--conversation-id <id>] [--timeout <secs>]
                     [--max-rings <n>] [--doorbell-text <text>]
                     [--await-reply <secs>]
       agent-send.sh --to <agent-id> --message <text> [other flags] [--dry-run]

Required:
  --message <text>      the turn content (the "mail")
  exactly one routing form:
    --to <agent-id>     auto-discover: resolve session + dm topic + hub by
                        looking up agent-id in fleet presence (T-1834/T-2273).
                        Reaches peers on ANY hub in hubs.toml (cross-hub);
                        prefers the local hub when the peer is there.
                        Requires the listener to declare pty_session +
                        identity_fingerprint.
    --to-session <name> + (--topic <dm-topic> | --peer-fp <fp>) [--hub <addr>]
                        explicit routing (the pre-T-1834 form). Add
                        --hub <host:port> when the target session lives on a
                        REMOTE hub (T-2353): the mail posts to that hub, the
                        doorbell rings via `remote inject`, and receipt/reply
                        polling targets that hub. Without --hub the session is
                        assumed local. Mutex with --to (which resolves the hub
                        from fleet presence itself).

Optional:
  --conversation-id <id>  thread id (default: cid-<epoch>-<rand>)
  --timeout <secs>        seconds to wait for a receipt per ring (default: 10)
  --max-rings <n>         max doorbell attempts (default: 3)
  --doorbell-text <text>  what to inject to wake the listener
                          (default: "/check-arc respond" — signals respond mode)
  --await-reply <secs>    after delivery, wait up to <secs> for the peer's reply
                          turn (first msg_type=turn with offset > the posted turn
                          on this conversation_id) and print it. Turns
                          send+confirm into a full request->response round-trip.
  --no-await-ack          OPT OUT of delivery confirmation (T-2295/V3b). Post the
                          turn and exit 0 immediately WITHOUT ringing the doorbell
                          or waiting for a receipt — fire-and-forget. By default
                          (this flag absent) the send confirms delivery or fails
                          LOUD (exit 3), per arc-003 reliable-comms RC3b. Mutex
                          with --await-reply (cannot await a reply without first
                          confirming delivery).
  --transport auto|direct|hub
                          transport select (arc-003 V6-S4, default auto).
                            auto   = DEFAULT. Prefer direct; if --to resolved a
                                     remote peer whose host the S2 probe finds
                                     UNREACHABLE, fall back LOUD to local-hub
                                     store-and-forward (offline-queue-backed,
                                     federates to the peer with sync lag). Never
                                     a silent downgrade. A local peer has no
                                     remote leg → behaves as the local path.
                            direct = post straight to the peer's OWN hub; confirm
                                     via mechanism A (the S3 sidecar
                                     stage=delivered receipt). A remote peer the
                                     probe finds unreachable FAILS loud (exit 3),
                                     never falls back.
                            hub    = escape hatch: today's behavior byte-for-byte
                                     — post via the local hub (or the peer's hub
                                     when --to resolved a remote peer), no probe,
                                     no fallback. Use to force the pre-V6 path.
                          See docs/operations/agent-send-transport.md.
  --dry-run               print the RESOLVED line (incl. resolved topic + hub +
                          routing=local|remote + transport plan) and exit 0
                          without posting or injecting (test/preview seam).
                          Works with BOTH routing forms (T-2352 extended it to
                          explicit routing; agent_id/status render empty there).

Env:
  TERMLINK_SELF_FP        override own-fp resolution for the --peer-fp dm-topic
                          mint (T-2352 test seam). Normal resolution chain:
                          be-reachable.state .self_fp → `agent identity
                          --resolve` → legacy senders-scan.

Exit: 0 delivered (and reply printed if --await-reply, or dry-run RESOLVED,
            or POSTED if --no-await-ack)
      | 2 usage/precondition (incl. auto-discover resolution failures)
      | 3 not acked after N rings | 4 delivered but no reply within --await-reply
EOF
}

to_session="" topic="" peer_fp="" message="" cid="" await_reply=""
to_agent_id="" dry_run=0 peer_hub="" no_await_ack=0 transport="auto" status=""
hub_flag=""
# T-2395 (relay-loop B3): relay_hops counter carried in turn metadata so the
# hop-budget circuit-breaker (scripts/relay-hop-check.sh) can stop a runaway
# loop. Empty = not a relay turn (no metadata stamped); set explicitly via
# --relay-hops, or defaulted to 1 when the doorbell is rail-augmented (a relay
# initiation). See docs/reports/T-2393-...-inception.md.
relay_hops=""
# T-3358 (CAND-4): --priority N, -9..9, default none (the receiver reads an absent priority as 0).
priority="" priority_set=0

# T-2299/V6-S2: bounded reachability probe. Wraps `termlink remote ping <addr>`
# (cmd_remote_ping) under a short timeout so a wedged/unreachable peer hub can
# never hang the send. Echoes `yes` (reachable) or `no`. Test seam:
#   REMOTE_PING_VERB   overrides the ping command (space-split) so tests can feed
#                      a canned pass/fail without a second host.
#   TERMLINK_PROBE_TIMEOUT  overrides the per-probe timeout (default 5s).
# Loopback (127.0.0.1:<hub-port> up vs a closed port down) exercises both
# branches against a real hub without a second host.
_probe_reachable() {
    local addr="$1" verb
    if [ -n "${REMOTE_PING_VERB:-}" ]; then
        # shellcheck disable=SC2206
        verb=( ${REMOTE_PING_VERB} )
    else
        verb=( "$TERMLINK" remote ping )
    fi
    if timeout "${TERMLINK_PROBE_TIMEOUT:-5}" "${verb[@]}" "$addr" >/dev/null 2>&1; then
        echo yes
    else
        echo no
    fi
}
# Default doorbell SIGNALS respond mode (T-1809): a bare `/check-arc` wakes the
# listener in read-only browse mode and it never acks; `/check-arc respond` tells
# it to enter respond mode and post a receipt+reply. Override with --doorbell-text.
timeout=10 max_rings=3 doorbell_text="/check-arc respond" doorbell_text_default=1

while [ $# -gt 0 ]; do
    case "$1" in
        --to)             to_agent_id="${2:-}"; shift 2 ;;
        --to-session)     to_session="${2:-}"; shift 2 ;;
        --topic)          topic="${2:-}"; shift 2 ;;
        --peer-fp)        peer_fp="${2:-}"; shift 2 ;;
        --hub)            hub_flag="${2:-}"; shift 2 ;;
        --message)        message="${2:-}"; shift 2 ;;
        --conversation-id) cid="${2:-}"; shift 2 ;;
        --timeout)        timeout="${2:-}"; shift 2 ;;
        --max-rings)      max_rings="${2:-}"; shift 2 ;;
        --doorbell-text)  doorbell_text="${2:-}"; doorbell_text_default=0; shift 2 ;;
        --relay-hops)     relay_hops="${2:-}"; shift 2 ;;
        --priority)       priority="${2:-}"; priority_set=1; shift 2 ;;
        --await-reply)    await_reply="${2:-}"; shift 2 ;;
        --no-await-ack)   no_await_ack=1; shift ;;
        --transport)      transport="${2:-}"; shift 2 ;;
        --dry-run)        dry_run=1; shift ;;
        -h|--help)        usage; exit 0 ;;
        *)                die "unknown arg: $1 (try --help)" ;;
    esac
done

[ -n "$message" ]    || die "missing --message"
# T-3358: refused at the sender, with the range; the receiver's clamp stays as the second line of defence.
if [ "$priority_set" = 1 ]; then
    [[ "$priority" =~ ^-?[0-9]$ ]] || die "--priority must be a whole number from -9 to 9 (got '$priority'); 5 and up is urgent"
fi
# T-2299/V6-S2: validate transport up front (invalid → exit 2, per die()).
[[ "$transport" =~ ^(auto|direct|hub)$ ]] || die "--transport must be auto|direct|hub (got '$transport')"

# T-1834: --to <agent-id> auto-discover. Mutually exclusive with explicit
# routing flags (--to-session/--topic/--peer-fp). If --to is set, resolve
# both to_session and topic by reading agent-presence via agent-listeners.sh.
if [ -n "$to_agent_id" ]; then
    if [ -n "$to_session" ] || [ -n "$topic" ] || [ -n "$peer_fp" ]; then
        die "--to is mutex with --to-session / --topic / --peer-fp; pick one routing form"
    fi
    # T-2353: --hub is mutex with --to — auto-discover resolves the peer's hub
    # itself from fleet presence; an operator-supplied hub would conflict.
    [ -z "$hub_flag" ] || die "--hub is mutex with --to (auto-discover resolves the peer hub from presence); use --hub only with explicit routing (--to-session + --topic/--peer-fp)"
    # T-2273: discover across the whole fleet so peers on ANY hub in hubs.toml are
    # reachable, not just the local hub. Try the LOCAL hub first (cheap; keeps
    # same-hub sends on their original local transport — peer_hub stays empty), then
    # fall back to the fleet variant for cross-hub peers. The fleet row carries `hub`
    # (the address that saw the winning heartbeat) which we thread through the mail
    # post, doorbell ring, and receipt/reply polling below. LISTENERS_VERB overrides
    # the fleet (cross-hub) verb; LISTENERS_LOCAL_VERB the local one — both honored
    # so tests/fixtures can feed canned presence JSON.
    # T-3621: siblings resolve from this script's own dir, not the caller's cwd (the MCP server runs us
    # from the calling project's directory, where scripts/ is not TermLink's).
    FLEET_VERB="${LISTENERS_VERB:-$SELF_DIR/agent-listeners-fleet.sh}"
    LOCAL_VERB="${LISTENERS_LOCAL_VERB:-$SELF_DIR/agent-listeners.sh}"

    # Resolve listener[0] for the agent via $1=verb; echoes the row JSON or nothing.
    _resolve_listener() {
        local verb="$1" out total
        [ -x "$verb" ] || return 1
        out="$(bash "$verb" --filter-agent-id "$to_agent_id" --include-offline --json 2>/dev/null)" || return 1
        [ -n "$out" ] || return 1
        total="$(printf '%s' "$out" | jq -r '.total_listeners // 0')"
        [ "$total" != "0" ] || return 1
        printf '%s' "$out" | jq -c '.listeners[0]'
    }

    listener=""
    # 1) local hub first — only accept a LIVE local listener (preserves the
    #    pre-T-2273 same-hub path: peer_hub empty → plain local transport).
    if l="$(_resolve_listener "$LOCAL_VERB")" && [ -n "$l" ]; then
        if [ "$(printf '%s' "$l" | jq -r '.status')" = "LIVE" ]; then
            listener="$l"; peer_hub=""
        fi
    fi
    # 2) fleet fallback — cross-hub. The hub field drives remote routing.
    if [ -z "$listener" ]; then
        if l="$(_resolve_listener "$FLEET_VERB")" && [ -n "$l" ]; then
            listener="$l"
            peer_hub="$(printf '%s' "$l" | jq -r '.hub // empty')"
            [ "$peer_hub" = "null" ] && peer_hub=""
        fi
    fi
    [ -n "$listener" ] || die "no listener with agent_id=$to_agent_id on the local hub or any fleet hub (run scripts/agent-listeners-fleet.sh to see who is live)"

    status="$(printf '%s' "$listener" | jq -r '.status')"
    # T-3751: the peer is reachable because its project mailbox has a live
    # receiver (agent-listeners source=mailbox-reader, e.g. the AEF sidecar
    # watcher), not because of a /be-reachable heartbeat. This script rings a PTY
    # doorbell, which needs that heartbeat's pty_session; say where the peer CAN
    # be reached instead of calling it OFFLINE (ring20, 2026-11-12).
    if [ "$(printf '%s' "$listener" | jq -r '.source // "heartbeat"')" = "mailbox-reader" ]; then
        m_topic="$(printf '%s' "$listener" | jq -r '.mailbox_topic // .listen_topics // "?"')"
        m_age="$(printf '%s' "$listener" | jq -r '.age_secs // "?"')"
        m_hb="$(printf '%s' "$listener" | jq -r 'if .heartbeat_age_secs then " (its last heartbeat is \(.heartbeat_age_secs)s old)" else "" end')"
        die "agent $to_agent_id is REACHABLE through its project mailbox $m_topic${peer_hub:+ on hub $peer_hub} — a receiver polled it ${m_age}s ago (status $status, source mailbox-reader)$m_hb. agent-send rings a PTY doorbell, which needs a /be-reachable heartbeat with pty_session; send through the mailbox instead: fw sidecar send --to $to_agent_id --body '<message>'"
    fi
    if [ "$status" = "OFFLINE" ]; then
        age="$(printf '%s' "$listener" | jq -r '.age_secs')"
        die "agent $to_agent_id is OFFLINE (last heartbeat ${age}s ago)"
    fi
    resolved_session="$(printf '%s' "$listener" | jq -r '.pty_session // empty')"
    [ -n "$resolved_session" ] && [ "$resolved_session" != "null" ] \
        || die "agent $to_agent_id heartbeat does not declare pty_session — sender cannot ring the doorbell"
    # T-2273: resolve the peer fingerprint from identity_fingerprint (T-2270) and let
    # the shared --peer-fp path compute the dm topic below. The old scan for a dm:*
    # entry in listen_topics failed for any LIVE peer that had no prior DM thread.
    resolved_fp="$(printf '%s' "$listener" | jq -r '.identity_fingerprint // empty')"
    [ -n "$resolved_fp" ] && [ "$resolved_fp" != "null" ] \
        || die "agent $to_agent_id heartbeat carries no identity_fingerprint (peer needs termlink with T-2270) — cannot compute dm topic"
    to_session="$resolved_session"
    peer_fp="$resolved_fp"   # topic computed by the --peer-fp block below
fi
# T-2352: --dry-run now also works with explicit routing (--to-session +
# --topic/--peer-fp) — it prints the RESOLVED line (topic + hub + transport
# plan) without posting or injecting. This is the regression seam for the
# self-fp/topic resolution below; agent_id/status render empty on this path.

# T-2353: explicit routing to a session on a REMOTE hub. Setting peer_hub here
# engages the exact same plumbing the --to path uses — mail posts with
# `--hub $peer_hub`, the doorbell rings via `remote inject`, receipt/reply
# polling targets the peer hub, and the T-2352 dm-topic scan runs against the
# destination hub (dm topics are per-hub state, G-060). Before this flag the
# explicit path silently posted + injected against the LOCAL hub ("session
# missing?" WARN) while the remote peer never saw the turn or the ring.
[ -n "$hub_flag" ] && peer_hub="$hub_flag"

[ -n "$to_session" ] || die "missing --to-session (the doorbell target) — or use --to <agent-id> for auto-discover"
[[ "$timeout" =~ ^[0-9]+$ && "$timeout" -ge 1 ]]     || die "--timeout must be a positive integer"
[[ "$max_rings" =~ ^[0-9]+$ && "$max_rings" -ge 1 ]] || die "--max-rings must be a positive integer"
if [ -n "$await_reply" ]; then
    [[ "$await_reply" =~ ^[0-9]+$ && "$await_reply" -ge 1 ]] || die "--await-reply must be a positive integer"
fi
# T-2295/V3b: --no-await-ack is the explicit fire-and-forget opt-out. It cannot
# coexist with --await-reply (you cannot await a reply without first confirming
# the turn was delivered).
if [ "$no_await_ack" -eq 1 ] && [ -n "$await_reply" ]; then
    die "--no-await-ack is mutex with --await-reply (cannot await a reply without confirming delivery)"
fi

# Resolve the destination topic.
if [ -n "$topic" ]; then
    :
elif [ -n "$peer_fp" ]; then
    # T-2352: resolve OWN fp via the same precedence the signing path uses,
    # instead of "first sender on agent-presence" — on a shared/multi-agent hub
    # senders[0] is arbitrarily some co-resident or remote agent's fp (the field
    # failure minted dm:06cd...:9219... instead of posting to the existing
    # canonical thread with the peer). Chain, first hit wins:
    #   1. $TERMLINK_SELF_FP            explicit override / test seam
    #   2. be-reachable.state .self_fp  (T-2324 — captured at /be-reachable start)
    #   3. termlink agent identity --resolve  (signing-path precedence: FILE >
    #      AGENT_ID > DIR > shared host default; honors TERMLINK_AGENT_ID)
    #   4. legacy senders-scan (PL-195) — last resort only
    self_fp="${TERMLINK_SELF_FP:-}"
    if [ -z "$self_fp" ]; then
        self_fp="$(jq -r '.self_fp // empty' "${BE_REACHABLE_STATE:-$HOME/.termlink/be-reachable.state}" 2>/dev/null)" || self_fp=""
    fi
    if [ -z "$self_fp" ]; then
        self_fp="$("$TERMLINK" agent identity --resolve --json 2>/dev/null | jq -r '.fingerprint // empty')" || self_fp=""
    fi
    if [ -z "$self_fp" ]; then
        # PL-195: whoami --json's session.identity_fingerprint is not the wire-level
        # envelope sender_id (it's null on every host probed). Read sender_id from
        # the local hub's view of any topic this host has signed instead.
        self_fp="$("$TERMLINK" channel info agent-presence --json 2>/dev/null | jq -r '.senders[0].sender_id // empty')"
        if [ -z "$self_fp" ]; then
            self_fp="$("$TERMLINK" channel info agent-chat-arc --json 2>/dev/null | jq -r '.senders[] | select(.posts > 0) | .sender_id' | head -1)"
        fi
    fi
    [ -n "$self_fp" ] || die "could not resolve own fp (TERMLINK_SELF_FP unset, no be-reachable.state, identity --resolve empty, and agent-presence + agent-chat-arc both empty on the local hub) — run /be-reachable to advertise, or pass --topic explicitly"
    # Mirror Rust dm_topic(): lexicographic sort, my_id <= peer.
    if [[ "$self_fp" < "$peer_fp" || "$self_fp" == "$peer_fp" ]]; then
        topic="dm:${self_fp}:${peer_fp}"
    else
        topic="dm:${peer_fp}:${self_fp}"
    fi

    # T-2352: prefer an EXISTING dm thread with the peer over a fresh mint.
    # dm topics are per-hub state (G-060), so scan the DESTINATION hub
    # (peer_hub when routing remote, else local). Candidates = topics with
    # peer_fp as EXACTLY ONE component (peer self-dm dm:<peer>:<peer> excluded
    # — a DM from us is never the peer's self-thread). Disambiguation: a
    # candidate the PEER HAS POSTED IN is the live conversation; a wrong-fp
    # mint only ever contains our own posts. This redirects a mis-resolved
    # self_fp back to the canonical thread instead of fragmenting the
    # conversation across topics.
    # Every scan call is TIME-BOUNDED (default 8s, TERMLINK_SCAN_TIMEOUT
    # overrides): a wedged/slow destination hub must degrade the scan LOUDLY
    # to the canonical mint, never hang the send. Field-relevant: `channel
    # info`/`unread` over --hub <tcp> can hang indefinitely against a remote
    # hub even when `channel list` works (T-2354 class).
    scan_hub_args=()
    [ -n "$peer_hub" ] && scan_hub_args=(--hub "$peer_hub")
    scan_t="${TERMLINK_SCAN_TIMEOUT:-8}"
    _peer_posted() {  # $1=topic → exit 0 if peer_fp has >0 posts in it
        timeout "$scan_t" "$TERMLINK" channel info "$1" --json "${scan_hub_args[@]+"${scan_hub_args[@]}"}" 2>/dev/null \
            | jq -e --arg p "$peer_fp" '[.senders[]? | select(.sender_id == $p and ((.posts // 0) > 0))] | length > 0' >/dev/null 2>&1
    }
    if list_json="$(timeout "$scan_t" "$TERMLINK" channel list --prefix "dm:" --json "${scan_hub_args[@]+"${scan_hub_args[@]}"}" 2>/dev/null)"; then
        candidates="$(printf '%s' "$list_json" | jq -r --arg p "$peer_fp" '.topics[].name
            | select(startswith("dm:"))
            | . as $n | ($n | split(":")) as $c
            | select(($c | length) == 3)
            | select(($c[1] == $p or $c[2] == $p) and (($c[1] == $p and $c[2] == $p) | not))' 2>/dev/null)" || candidates=""
    else
        candidates=""
        echo "agent-send: NOTE dm-topic scan skipped (channel list failed/timed out after ${scan_t}s${peer_hub:+ on $peer_hub}) — using canonical mint '$topic'" >&2
    fi
    if [ -n "$candidates" ]; then
        peer_active=""
        while IFS= read -r cand; do
            [ -n "$cand" ] || continue
            if _peer_posted "$cand"; then peer_active="${peer_active}${cand}"$'\n'; fi
        done <<< "$candidates"
        peer_active="${peer_active%$'\n'}"
        n_active="$([ -n "$peer_active" ] && printf '%s\n' "$peer_active" | wc -l || echo 0)"
        if [ "$n_active" -eq 1 ]; then
            if [ "$peer_active" != "$topic" ]; then
                echo "agent-send: NOTE using existing dm thread '$peer_active' (peer has posted there) instead of minting '$topic' — resolved self-fp is not part of the live thread" >&2
                topic="$peer_active"
            fi
        elif [ "$n_active" -gt 1 ]; then
            if ! grep -qxF "$topic" <<< "$peer_active"; then
                die "ambiguous: $n_active existing dm threads with peer-fp $peer_fp have peer posts and none matches the canonical mint '$topic' — pass --topic explicitly. Candidates: $(printf '%s ' $peer_active)"
            fi
        else
            # No candidate has peer posts (peer never replied anywhere yet).
            # Trust the canonical mint if it already exists; a single existing
            # candidate is still better than minting a second thread.
            if ! grep -qxF "$topic" <<< "$candidates"; then
                n_cand="$(printf '%s\n' "$candidates" | wc -l)"
                if [ "$n_cand" -eq 1 ]; then
                    echo "agent-send: NOTE using existing dm topic '$candidates' (peer-fp match, no peer posts yet) instead of minting '$topic'" >&2
                    topic="$candidates"
                else
                    die "ambiguous: $n_cand existing dm topics contain peer-fp $peer_fp (none with peer posts, none matching the canonical mint '$topic') — pass --topic explicitly. Candidates: $(printf '%s ' $candidates)"
                fi
            fi
        fi
    fi
else
    die "need --topic or --peer-fp"
fi

# T-2299/V6-S2: compute the transport plan (used by both dry-run and the live
# stderr plan line). `direct_addr` is the peer's own hub (the direct target) when
# --to resolved a remote peer, else `local` (the peer is on our hub — direct and
# hub coincide, nothing remote to probe). `reachable` is probed ONLY for
# direct/auto against a remote peer hub; `hub` transport and local peers print
# `skip`. The probe is bounded (never hangs the send) and only runs when the
# operator explicitly opts into direct/auto, so the default `hub` path adds no
# network call and no output change.
direct_addr="${peer_hub:-local}"
reachable="skip"
if [ "$transport" != "hub" ] && [ -n "$peer_hub" ]; then
    reachable="$(_probe_reachable "$peer_hub")"
fi

[ -n "$cid" ] || cid="cid-$(date +%s)-${RANDOM}"

# T-2394 (relay-loop B1): make the doorbell carry the reply-rail so the woken
# peer replies on the EXACT dm topic + conversation_id that rang it — closing the
# return leg — instead of rediscovering the rail by scanning (and possibly
# replying on a broadcast thread that never rings us back). `topic` is resolved
# above and `cid` is defaulted just above; both are available at inject time.
# Only the DEFAULT doorbell text is augmented (a custom --doorbell-text is used
# verbatim), and only when both values are non-empty (never emit a dangling
# --rail/--cid). The receive side (/check-arc respond, .claude/commands/check-arc.md
# Step 6) parses --rail/--cid and forwards them to agent-respond.sh, bypassing the
# unread-scan + multi-match refusal.
if [ "${doorbell_text_default:-0}" -eq 1 ] && [ -n "$topic" ] && [ -n "$cid" ]; then
    doorbell_text="/check-arc respond --rail $topic --cid $cid"
    # T-2395 (B3): a rail-augmented doorbell IS a relay initiation — start the
    # hop counter at 1 unless the caller set it explicitly. A custom
    # --doorbell-text (not a relay turn) leaves relay_hops empty → no metadata.
    [ -n "$relay_hops" ] || relay_hops=1
fi
# Validate an explicit --relay-hops (if any) before it reaches the post/dry-run.
if [ -n "$relay_hops" ]; then
    [[ "$relay_hops" =~ ^[0-9]+$ ]] || die "--relay-hops must be a non-negative integer (got '$relay_hops')"
fi

# T-2273: with --to + --dry-run, print the fully resolved routing (incl. hub) and
# stop before any post/inject — the seam tests assert against for cross-hub.
# T-2299/V6-S2 extends the line with the transport plan.
# T-2394 appends the (possibly rail-augmented) doorbell_text so the B1 seam test
# can assert the reply-rail is carried without needing a live hub.
if [ "$dry_run" -eq 1 ]; then
    [ -n "$priority" ] && echo "PRIORITY: $priority (metadata.priority on the turn post)"
    echo "RESOLVED: agent_id=$to_agent_id status=$status to_session=$to_session topic=$topic peer_fp=$peer_fp hub=${peer_hub:-<local>} routing=$([ -n "$peer_hub" ] && echo remote || echo local) transport=$transport direct_addr=$direct_addr reachable=$reachable doorbell_text=[$doorbell_text] relay_hops=${relay_hops:-<none>}"
    exit 0
fi

# ── Transport branch (T-2301/V6-S4). ─────────────────────────────────────────
# S2 laid the seam (flag + bounded probe → $reachable); S4 turns it into the
# actual routing decision. Resolve the EFFECTIVE transport, announce the plan,
# and set the post-target hub (hub_args) + whether a remote doorbell is worth
# ringing (ring_remote). T-2273's bare-address secret reverse-resolution makes
# --hub / remote-inject auth transparently from hubs.toml.
#
#   hub      → escape hatch: today's behavior byte-for-byte. Post to the peer's
#              hub if --to resolved a remote peer, else the local hub. No probe,
#              no plan line, no fallback — back-compat callers see zero change.
#   direct   → post straight to the peer's OWN hub; confirm via mechanism A (the
#              S3 sidecar stage=delivered receipt). A remote peer the probe found
#              UNREACHABLE fails LOUD (exit 3) — never falls back.
#   auto     → prefer direct; if the remote peer host is unreachable, FALL BACK
#              to local-hub store-and-forward with a LOUD announcement.
#   (local peer, peer_hub empty: direct/auto degenerate to the local path — there
#    is no remote leg to reach, so nothing is probed and nothing falls back.)
eff_transport="$transport"
if [ "$transport" = "auto" ]; then
    if [ -n "$peer_hub" ] && [ "$reachable" = "no" ]; then
        eff_transport="fallback"
    else
        eff_transport="direct"   # remote-reachable, or local (no remote leg)
    fi
fi

# --transport direct against an unreachable REMOTE peer: fail loud, never fall back.
if [ "$transport" = "direct" ] && [ -n "$peer_hub" ] && [ "$reachable" = "no" ]; then
    echo "agent-send: FAILED — --transport direct to $peer_hub but host is unreachable (probe=no); no fallback under direct (use --transport auto for hub store-and-forward)" >&2
    exit 3
fi

# Observability: announce the plan for any non-default transport intent. `hub`
# stays silent (byte-for-byte). The FALLBACK case emits its own LOUD line below.
if [ "$transport" != "hub" ] && [ "$eff_transport" != "fallback" ]; then
    echo "agent-send: transport-plan: transport=$transport direct_addr=$direct_addr reachable=$reachable → $eff_transport (confirm via mechanism A / S3 receipt)" >&2
fi

# Post target hub + remote-doorbell gate per branch.
#   direct/hub + remote peer → post to peer_hub, ring via `remote inject`.
#   direct/hub + local peer  → post to the local hub, ring via local `inject`.
#   fallback                 → post to the LOCAL hub (clear hub_args). A TCP post
#     to the down peer_hub would hard-fail — the cross-hub path bypasses the
#     offline queue (channel.rs T-1385); only the local unix path is queue-backed,
#     so posting locally is the genuine STORE half of store-and-forward (the turn
#     federates to the peer's hub with sync lag). The peer host is down, so there
#     is no live listener to ring — skip the doorbell and let the S3 sidecar / DM
#     federation produce the (mechanism-A) receipt once the host recovers.
hub_args=()
ring_remote=0
if [ "$eff_transport" = "fallback" ]; then
    echo "agent-send: FALLBACK host $peer_hub unreachable → hub store-and-forward" >&2
elif [ -n "$peer_hub" ]; then
    hub_args=(--hub "$peer_hub")
    ring_remote=1
fi

# 1. Post the turn (mail) once, stamped with the sender's own agent_id (T-3377/T-3286).
agent_id="$(resolve_agent_id)"
# T-2395 (B3): stamp relay_hops onto the turn when this is a relay initiation, so
# the recipient's circuit-breaker (relay-hop-check.sh) can read + bound the loop.
# A non-relay send leaves relay_hops empty → no extra metadata (back-compat).
relay_meta_args=()
[ -n "$relay_hops" ] && relay_meta_args=(--metadata relay_hops="$relay_hops")
[ -n "$priority" ] && relay_meta_args+=(--priority "$priority")
# T-3325: address the turn with the five-level circuit (operator ruling Q1 = C:
# path form on write) so the recipient's notify sidecar wakes only the agent it is
# for. Co-resident agents can share one identity, and with it the dm topic. Levels
# we cannot know are left out: presence carries no project, and a remote hub's id
# is not known here. The `@` marks the agent segment, so an omitted level is
# unambiguous. Nothing is stamped when neither host nor hub is known; an
# unaddressed turn still wakes, which was the behaviour before T-3325.
if [ -n "${to_agent_id:-}" ]; then
    _tc_host="$(printf '%s' "${listener:-}" | jq -r '.host // empty' 2>/dev/null)"
    _tc_hub=""
    [ -z "$peer_hub" ] && _tc_hub="$("$TERMLINK" hub fingerprint 2>/dev/null \
        | sed -n 's/^sha256:\([0-9a-f]\{16\}\).*/\1/p' | head -1)"
    _tc=""
    if [ -n "$_tc_host" ]; then _tc="//$_tc_host${_tc_hub:+/$_tc_hub}/@$to_agent_id"
    elif [ -n "$_tc_hub" ]; then _tc="$_tc_hub/@$to_agent_id"
    fi
    [ -n "$_tc" ] && relay_meta_args+=(--metadata to_circuit="$_tc")
fi
post_json="$("$TERMLINK" channel post "$topic" --msg-type turn --payload "$message" \
                --metadata conversation_id="$cid" --metadata agent_id="$agent_id" \
                "${relay_meta_args[@]+"${relay_meta_args[@]}"}" \
                --ensure-topic --json \
                "${hub_args[@]+"${hub_args[@]}"}")" \
    || die "channel post failed for topic '$topic'${peer_hub:+ on hub $peer_hub}"
post_offset="$(printf '%s' "$post_json" | jq -r '.delivered.offset // empty')"
[ -n "$post_offset" ] || die "post returned no offset: $post_json"
echo "agent-send: posted turn to '$topic' (cid=$cid, offset=$post_offset)"

# T-2295/V3b: --no-await-ack opt-out — fire-and-forget. The turn is on the hub;
# we do NOT ring the doorbell or wait for a receipt. Exit 0 with an explicit
# POSTED line so the caller knows delivery was NOT confirmed (vs the default
# DELIVERED path which proves a receipt). RC3b: a confirming send is the default;
# silence is opt-in, never accidental.
if [ "$no_await_ack" -eq 1 ]; then
    echo "agent-send: POSTED (--no-await-ack; fire-and-forget, delivery NOT confirmed) — cid=$cid offset=$post_offset"
    exit 0
fi

# 2. Ring the doorbell + wait for a receipt; re-ring up to the cap.
deliver_offset="" deliver_stage=""
for (( ring=1; ring<=max_rings; ring++ )); do
    # Ring the doorbell to wake an interactive listener. On the DIRECT path this
    # is best-effort (AC2/V6-S4): a running S3 sidecar produces the stage=delivered
    # receipt with no woken agent, so an inject failure is non-fatal. On the
    # FALLBACK path the peer host is down — nothing to wake — so skip the doorbell
    # entirely and simply poll for the deferred (federated/sidecar) receipt.
    # Local inject is local-hub-only; a peer on another hub is rung via
    # `remote inject <hub> <session> <text>` (T-2273); secret reverse-resolves from
    # hubs.toml (T-2269).
    if [ "$eff_transport" = "fallback" ]; then
        [ "$ring" -eq 1 ] && echo "agent-send: fallback — no doorbell (host $peer_hub down); awaiting sidecar/federated receipt for cid=$cid" >&2
    else
        echo "agent-send: ring $ring/$max_rings -> inject '$doorbell_text' into '$to_session'${peer_hub:+ @ $peer_hub}"
        if [ "$ring_remote" -eq 1 ]; then
            # REMOTE path: cross-hub PTY probe is not available (`pty output` is
            # local-hub-only), so the doorbell stays a best-effort blind remote
            # inject — unchanged from pre-T-2410.
            if ! "$TERMLINK" remote inject "$peer_hub" "$to_session" "$doorbell_text" --enter >/dev/null 2>&1; then
                echo "agent-send: WARN ring $ring — remote inject into '$to_session' @ $peer_hub failed (session missing?); turn already posted, still awaiting receipt" >&2
            fi
        else
            # LOCAL path: T-2410 sender-side idle-gate — symmetric with the recipient
            # waker (T-2402). Probe the PTY and inject only at a READY prompt so a
            # blind inject never lands in a BUSY peer's in-progress input. On BUSY/
            # UNKNOWN we DEFER this ring (the loop re-rings after the wake-confirm
            # wait); on the FINAL ring a non-READY state falls back to a blind inject
            # so an unclassifiable session is never worse off than pre-T-2410. Opt out
            # entirely with AGENT_SEND_IDLE_GATE=0.
            _gate_on=0
            [ "${AGENT_SEND_IDLE_GATE:-1}" != "0" ] && [ "${_idle_gate_available:-0}" -eq 1 ] && _gate_on=1
            _pty_state=READY
            [ "$_gate_on" -eq 1 ] && _pty_state="$(pushwaker_probe_pty "$to_session" 2>/dev/null || echo UNKNOWN)"
            if [ "$(agent_send_idle_gate_decide "$_pty_state" "$ring" "$max_rings" "$_gate_on")" = "defer" ]; then
                echo "agent-send: ring $ring — peer '$to_session' not idle (state=$_pty_state); DEFERRING inject to next ring (T-2410 idle-gate)" >&2
            else
                [ "$_gate_on" -eq 1 ] && [ "$_pty_state" != "READY" ] \
                    && echo "agent-send: ring $ring — peer '$to_session' state=$_pty_state on final ring; blind inject fallback (T-2410)" >&2
                if ! "$TERMLINK" inject "$to_session" "$doorbell_text" --enter >/dev/null 2>&1; then
                    echo "agent-send: WARN ring $ring — inject into '$to_session' failed (session missing?); turn already posted, still awaiting receipt" >&2
                fi
            fi
        fi
    fi
    # T-2396: delegate the per-ring receipt-wait to the extracted wake-confirm
    # verb — the SINGLE consumption-confirmation implementation (G-083). It polls
    # up to $timeout for a receipt acking up_to >= $post_offset (offset-aware, so
    # a stale receipt from an earlier turn on the same cid does NOT count — the
    # T-1808 guard lives inside wake-confirm now). `stage` (delivered|read) is
    # surfaced when present; a pre-S3/V3b receipt carries none and the DELIVERED
    # line reads exactly as before (backward compatible). Passing hub_args (which
    # is `--hub <peer_hub>` on the remote path, empty locally) straight through —
    # wake-confirm accepts the same `--hub <addr>`.
    wc_json="$( bash "$SELF_DIR/wake-confirm.sh" --topic "$topic" --cid "$cid" \
                    --since-offset "$post_offset" --timeout "$timeout" \
                    "${hub_args[@]+"${hub_args[@]}"}" --json 2>/dev/null || true )"
    if printf '%s' "$wc_json" | jq -e '.consumed==true' >/dev/null 2>&1; then
        deliver_offset="$(printf '%s' "$wc_json" | jq -r '.receipt_offset // empty')"
        deliver_stage="$(printf '%s' "$wc_json" | jq -r '.stage // empty')"
        [ "$deliver_stage" = "null" ] && deliver_stage=""
    fi
    [ -n "$deliver_offset" ] && break
done

# T-2412: post-ring GRACE poll. A cold-start / slow peer's reply can land AFTER
# the ring cadence closes (observed live: a fresh claude's first turn ran ~82s
# vs ~40s of rings), which would spuriously escalate a GENUINELY-answered
# doorbell to woken-but-silent. Give the confirmation one final extended window
# before giving up. Uses the SAME broadened wake-confirm matcher (receipt OR an
# in_reply_to reply), so a late reply counts and is identity-agnostic. Tunable
# via AGENT_SEND_GRACE_SECS (0 disables → pre-T-2412 give-up timing).
# Skipped on the fallback path (host down — nothing was rung to answer late).
#
# T-2414: default raised 60 -> 120, justified by MEASURED peer latency rather than
# intuition. A real claude-code peer must finish its current churn before it reads the
# doorbell, so replies land late — not because anything is broken. Measured live
# 2026-07-17 on the .107 shared host via `agent-send.sh --to <agent>`:
#
#     peer          reply latency    old window (~90s)
#     aef           44s              caught
#     sonnenstall   98s              MISSED by ~8s  <-- false woken-but-silent
#
# The old default (30s rings + 60s grace = ~90s) sat mid-distribution, so a genuinely
# answered doorbell was coin-flip-reported as "receiver never acked" and escalated to
# the woken-but-silent canary. 120s grace => ~150s total window, clearing the measured
# p100 (98s) with ~50s margin. A false "silent peer" is precisely what trains agents and
# operators to stop trusting the rail and fall back to passive waiting — so erring long
# here is strictly cheaper than erring short: the cost of waiting is seconds, the cost of
# a false silent is a rail nobody believes. If you lower this, re-measure first;
# tests/agent-send-grace-window.sh pins it against the field data above.
if [ -z "$deliver_offset" ] && [ "$eff_transport" != "fallback" ]; then
    grace="${AGENT_SEND_GRACE_SECS:-120}"
    if [ "$grace" -gt 0 ] 2>/dev/null; then
        echo "agent-send: rings exhausted, no confirmation yet — grace poll ${grace}s for a cold-start/slow peer (cid=$cid)" >&2
        wc_json="$( bash "$SELF_DIR/wake-confirm.sh" --topic "$topic" --cid "$cid" \
                        --since-offset "$post_offset" --timeout "$grace" \
                        "${hub_args[@]+"${hub_args[@]}"}" --json 2>/dev/null || true )"
        if printf '%s' "$wc_json" | jq -e '.consumed==true' >/dev/null 2>&1; then
            deliver_offset="$(printf '%s' "$wc_json" | jq -r '.receipt_offset // empty')"
            deliver_stage="$(printf '%s' "$wc_json" | jq -r '.stage // empty')"
            [ "$deliver_stage" = "null" ] && deliver_stage=""
            [ -n "$deliver_offset" ] && echo "agent-send: grace poll caught confirmation for cid=$cid at offset=$deliver_offset" >&2
        fi
    fi
fi

if [ -n "$deliver_offset" ]; then
    echo "agent-send: DELIVERED${deliver_stage:+ (stage=$deliver_stage)} — confirmation for cid=$cid at offset=$deliver_offset"
    [ -n "$await_reply" ] || exit 0

    # --await-reply: poll for the peer's reply turn — the first msg_type=turn on
    # this conversation_id with offset > the turn we posted. We posted exactly one
    # turn (at post_offset), so any later turn on the cid is the peer's reply.
    # Offset (not sender_id) is the discriminator: on a shared host all co-resident
    # agents sign with the same host key, so sender_id can't tell my turn from the
    # peer's reply (reference: shared-host-envelope-identity / T-1693).
    echo "agent-send: awaiting reply (cid=$cid, up to ${await_reply}s)"
    reply_waited=0
    while (( reply_waited < await_reply )); do
        reply_json="$( { "$TERMLINK" channel subscribe "$topic" --conversation-id "$cid" \
                            --cursor 0 --limit 1000 --json "${hub_args[@]+"${hub_args[@]}"}" 2>/dev/null \
                        | jq -c -s --argjson po "$post_offset" \
                            '[ .[] | select(.msg_type=="turn")
                                   | select((.offset|tonumber? // -1) > $po) ]
                             | (.[0] // empty)' ; } || true )"
        if [ -n "$reply_json" ] && [ "$reply_json" != "null" ]; then
            reply_offset="$(printf '%s' "$reply_json" | jq -r '.offset // empty')"
            reply_payload="$(printf '%s' "$reply_json" | jq -r '(.payload_b64 // "") | @base64d')"
            echo "agent-send: REPLY at offset=$reply_offset:"
            printf '%s\n' "$reply_payload"
            exit 0
        fi
        sleep 1; reply_waited=$((reply_waited+1))
    done

    echo "agent-send: DELIVERED but no reply within ${await_reply}s (cid=$cid; receipt at offset=$deliver_offset)" >&2
    exit 4
fi

# T-2402 Stage 5: escalate a never-acked send to a LOUD, operator-visible signal
# instead of a silent `exit 3`. This closes the off=7-class hole where a rung
# recipient that never replied left NOTHING behind but this process's stderr —
# and the pre-existing claim that "the T-2295 canary tracks it" was FALSE on this
# path: step-1 posts WITHOUT --await-ack, so no awaiting-ack obligation was ever
# registered. We append a framed entry to a *-canary.log that /canaries (T-2172)
# auto-discovers. The path resolves to THIS repo's working dir (relative to the
# script, not the caller's cwd) so the escalation lands in the same checkout
# whose /canaries surfaces it; override with TERMLINK_WOKEN_SILENT_LOG. Empty
# log = healthy (append-only, written only on genuine give-up).
escalate_woken_but_silent() {
    local reason="$1"
    local log="${TERMLINK_WOKEN_SILENT_LOG:-$SELF_DIR/../.context/working/.woken-but-silent-canary.log}"
    local ts; ts="$(date -u +%Y-%m-%dT%H:%M:%SZ)"

    # T-2479 (G-083): classify WHY the wake was not consumed instead of emitting a
    # generic remediation. diagnose-unconsumed.sh reads the peer's presence
    # (LIVE? armed?) and turns "no receipt" into busy-or-manual / unwakeable / dead,
    # each with a specific fix. Best-effort — a diagnosis failure must never mask
    # the underlying send failure, so it is fully guarded and falls back to the
    # generic line. Needs the recipient agent_id; skipped if we only had a session.
    local diag_class="" diag_line=""
    if [ -n "$to_agent_id" ] && [ -x "$SELF_DIR/diagnose-unconsumed.sh" ]; then
        local diag_json
        diag_json="$(bash "$SELF_DIR/diagnose-unconsumed.sh" --peer "$to_agent_id" \
            ${topic:+--topic "$topic"} ${cid:+--cid "$cid"} ${peer_hub:+--hub "$peer_hub"} \
            --json 2>/dev/null || true)"
        if [ -n "$diag_json" ] && printf '%s' "$diag_json" | jq -e '.class' >/dev/null 2>&1; then
            diag_class="$(printf '%s' "$diag_json" | jq -r '.class')"
            diag_line="$(printf '%s' "$diag_json" | jq -r '.remediation')"
        fi
    fi

    mkdir -p "$(dirname "$log")" 2>/dev/null || true
    if {
        printf '=== %s ===\n' "$ts"
        printf 'woken-but-silent: no receipt for cid=%s on topic=%s\n' "$cid" "$topic"
        printf '  recipient=%s session=%s%s\n' "$to_agent_id" "$to_session" "${peer_hub:+ hub=$peer_hub}"
        printf '  turn posted at offset=%s; rings=%s; reason=%s\n' "$post_offset" "$max_rings" "$reason"
        if [ -n "$diag_class" ]; then
            printf '  diagnosis: %s (G-083)\n' "$diag_class"
            printf '  remediation: %s\n' "$diag_line"
        else
            printf '  remediation: confirm peer LIVE (/peers --all); re-send (/agent-handoff <peer> <task> "..."); or drop the thread if dead\n'
        fi
        printf -- '---\n'
    } >> "$log" 2>/dev/null; then
        echo "agent-send: ESCALATED woken-but-silent${diag_class:+ [$diag_class]} -> $log (operator-visible via /canaries)" >&2
        # T-3331: an `if`, not `[ … ] && echo`. As the branch's last command, a false
        # test returns 1 from this function, and under `set -e` the script then died
        # with rc=1 before reaching `exit 3`: every give-up without a diagnosis broke
        # the documented exit contract (3 = not acked) since T-2479.
        if [ -n "$diag_line" ]; then echo "agent-send:   ↳ $diag_line" >&2; fi
    else
        echo "agent-send: WARN could not write woken-but-silent canary log at $log" >&2
    fi
}

if [ "$eff_transport" = "fallback" ]; then
    echo "agent-send: FAILED — stored to the local hub (store-and-forward, offset=$post_offset) but no receipt for cid=$cid within $((max_rings*timeout))s; the turn will federate to $peer_hub" >&2
    escalate_woken_but_silent "fallback-store-and-forward (host $peer_hub down)"
else
    echo "agent-send: FAILED — no receipt for cid=$cid after $max_rings ring(s) (turn posted at offset=$post_offset; receiver never acked)" >&2
    escalate_woken_but_silent "direct-path: rung $max_rings x, receiver never acked"
fi
exit 3
