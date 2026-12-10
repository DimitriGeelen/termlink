#!/usr/bin/env bash
# T-3327 — what needs attention at session start, by name.
#
# WHY THIS EXISTS
# ---------------
# Two blind spots, both measured:
#   1. The framework-pickup canary fired daily for 7 days (98 filings) and no session
#      noticed: a canary log is read only when someone runs /canaries (T-3324).
#   2. On 2026-10-02/03 AEF posted to our inbox about ten times over a day, and 055
#      sent a consult, and none of it reached this agent (T-3325/T-3330). Our notify
#      sidecar had receipted the mail as delivered, so `channel unread` read 0.
#
# Point 2 is why mail is NOT judged by `channel unread`. The unread watermark belongs
# to the sidecar's auto-confirm and to every co-resident agent sharing our identity.
# It says "something acked this", not "this agent saw it". This script keeps its OWN
# per-topic marker of what it last SHOWED, and lists peer messages after that.
# `--mark-seen` advances the marker; /resume calls it after printing the list.
#
# Read-only apart from --mark-seen (which writes only its own marker files).
# Exit 0 always: it reports, it never gates. A tooling failure prints a line saying
# what could not be checked. Silence means checked and clean, never "could not look".
#
# Also lists messages a termlink-sidecar holds for the operator (arc-011 OQ-2 ruling
# E, T-3418): a sender outside a sidecar's allow-list knocked, the sidecar holds the
# message and asks the operator, who decides with `termlink-sidecar admin allow|deny`.
# The sidecars asked are the admin sockets listed one per line in
# .context/working/sidecar-admin-sockets.list (or SESSION_ALERTS_SIDECAR_SOCKETS,
# colon-separated). None configured is said, not hidden.
#
# Usage: session-start-alerts.sh [--json] [--mark-seen] [--limit N]
# Seams (fixtures): SESSION_ALERTS_TL (termlink CLI), SESSION_ALERTS_CANARY_JSON
#   (file with canary-status --json output), SESSION_ALERTS_STATE_DIR (marker dir),
#   FW_SIDECAR_SELF_PROJECT (our project, default 010-termlink),
#   SESSION_ALERTS_SIDECAR_BIN (termlink-sidecar), SESSION_ALERTS_SIDECAR_SOCKETS,
#   SESSION_ALERTS_SIDECAR_LIST (the socket list file), SESSION_ALERTS_REMOTE (remote-inbox
#   helper command, T-3653; its own seams: REMOTE_INBOX_HUBS_TOML, REMOTE_INBOX_LOCAL_HOSTS),
#   SESSION_ALERTS_FOCUS (focus.sh command, T-3655; its own seams: FOCUS_ANCHOR, FOCUS_WORKING, FOCUS_TASKS_DIR),
#   PENDING_COMMIT_LIST (the commit-pending manifest, T-3914; same variable scripts/commit-pending.sh reads).
#
# T-3914: this script also names the PENDING UNATTENDED WRITES (files a cron job wrote and recorded with
# scripts/commit-pending.sh for the next session to commit, T-3269) and the command that commits them. The
# step used to live in .claude/commands/resume.md, which `fw upgrade` rewrites from the framework template
# at every re-vendor; the be.59 upgrade deleted it and nothing said so for 17 days. It lives HERE because
# every /resume copy runs this script and no upgrade touches it. Do not move it back into resume.md.
set -uo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
TL="${SESSION_ALERTS_TL:-termlink}"
SELF_PROJECT="${FW_SIDECAR_SELF_PROJECT:-010-termlink}"
STATE_DIR="${SESSION_ALERTS_STATE_DIR:-$ROOT/.context/working/session-alerts}"
json=0 mark=0 limit=20
while [ $# -gt 0 ]; do
    case "$1" in
        --json) json=1; shift ;;
        --mark-seen) mark=1; shift ;;
        --limit) limit="${2:-20}"; shift 2 ;;
        -h|--help) sed -n '2,26p' "$0"; exit 0 ;;
        *) echo "session-start-alerts: unknown arg $1" >&2; exit 2 ;;
    esac
done

# ---- 0. the operator-set focus anchor (T-3655, adopted from 1409 T-1954) --------------
# Printed FIRST: the goal and its check question, then a mismatch line when the current task
# focus is outside the anchor. A missing/unreadable anchor is NOT CHECKED, never silent.
FOCUS_CMD="${SESSION_ALERTS_FOCUS:-bash $HERE/focus.sh}"
focus_line="$($FOCUS_CMD show --line 2>&1)"; focus_show_rc=$?
focus_check="$($FOCUS_CMD check 2>&1)"; focus_rc=$?
if [ "$focus_show_rc" -ne 0 ]; then
    focus_line="FOCUS NOT CHECKED: $(printf '%s' "$focus_line" | sed 's/^FOCUS NOT CHECKED: //' | head -1)"
    focus_check=""; focus_rc=2
fi
if [ "$focus_rc" -eq 0 ]; then focus_check=""; else focus_check="$(printf '%s' "$focus_check" | head -1)"; fi
# The build status of the ruled arc-011 design, right under the focus line (operator, 2026-12-10: "You keep
# forgetting it"). Not run under the focus seams (SESSION_ALERTS_FOCUS, FOCUS_ANCHOR: fixtures), unless SESSION_ALERTS_PLAN names a command.
PLAN_CMD="${SESSION_ALERTS_PLAN:-}"
[ -z "$PLAN_CMD" ] && [ -z "${SESSION_ALERTS_FOCUS:-}${FOCUS_ANCHOR:-}" ] && [ -f "$HERE/arc011-plan-status.py" ] && PLAN_CMD="python3 $HERE/arc011-plan-status.py --line"
if [ -n "$PLAN_CMD" ]; then
    plan_line="$($PLAN_CMD 2>/dev/null | head -1)"
    [ -n "$plan_line" ] || plan_line="ARC-011 PLAN NOT CHECKED: the plan status script printed nothing"
    focus_line="$focus_line
$plan_line"
fi

# ---- 1. canaries --------------------------------------------------------------
if [ -n "${SESSION_ALERTS_CANARY_JSON:-}" ]; then
    canary_json="$(cat "$SESSION_ALERTS_CANARY_JSON" 2>/dev/null)"
else
    canary_json="$(cd "$ROOT" && bash "$HERE/canary-status.sh" --json 2>/dev/null)"
fi
canaries="$(printf '%s' "$canary_json" | jq -c '[.canaries[]?
    | select(.status=="FIRING" or .status=="ERRORING" or .status=="STALE")
    | {name, status, latest: ((.latest_entry // "") | tostring | gsub("\\s+";" ") | .[0:160])}]' 2>/dev/null)"
canary_err=""
[ -n "$canaries" ] || { canaries="[]"; canary_err="could not read canary status (canary-status.sh --json gave nothing parseable)"; }

# ---- 1b. TOFU pin events (T-3384, RR-18 interim) -------------------------------
pins="$(bash "$HERE/check-pin-events.sh" --json 2>/dev/null | jq -c '.events // []' 2>/dev/null)"
pin_err=""
[ -n "$pins" ] || { pins="[]"; pin_err="could not read TOFU pin events (check-pin-events.sh --json gave nothing parseable)"; }

# ---- 1c. messages held for the operator by a sidecar (arc-011 OQ-2 ruling E) ------
SIDECAR_BIN="${SESSION_ALERTS_SIDECAR_BIN:-}"
# T-3438: prefer the INSTALLED `termlink sidecar` (what runme keeps current); a
# stale local build in target/ answered nothing and read as "could not ask".
sc_usage="$(command -v termlink >/dev/null 2>&1 && termlink sidecar 2>&1)"   # usage exits 2: captured, never piped (pipefail)
if [ -z "$SIDECAR_BIN" ] && grep -q 'admin held' <<< "$sc_usage"; then
    SIDECAR_BIN="__installed__"
fi
if [ -z "$SIDECAR_BIN" ]; then
    for b in "$ROOT/target/release/termlink-sidecar" "$ROOT/target/debug/termlink-sidecar"; do
        [ -x "$b" ] && { SIDECAR_BIN="$b"; break; }
    done
fi
sidecar_cli() { if [ "$SIDECAR_BIN" = "__installed__" ]; then termlink sidecar "$@"; else "$SIDECAR_BIN" "$@"; fi; }
held_list="${SESSION_ALERTS_SIDECAR_LIST:-$ROOT/.context/working/sidecar-admin-sockets.list}"
held_socks="${SESSION_ALERTS_SIDECAR_SOCKETS:-}"
if [ -z "$held_socks" ] && [ -r "$held_list" ]; then
    held_socks="$(grep -v '^[[:space:]]*#' "$held_list" | grep -v '^[[:space:]]*$' | paste -sd: -)"
fi
held="[]" held_err="" held_note=""
if [ -z "$held_socks" ]; then
    held_note="no sidecar configured ($held_list)"
elif [ -z "$SIDECAR_BIN" ]; then
    held_err="could not ask the sidecars: termlink-sidecar binary not found"
else
    IFS=: read -ra held_arr <<< "$held_socks"
    for sock in "${held_arr[@]}"; do
        out="$(sidecar_cli admin held --socket "$sock" 2>/dev/null)"
        if ! printf '%s' "$out" | jq -e '.ok == true' >/dev/null 2>&1; then
            held_err="${held_err:+$held_err; }could not ask the sidecar at $sock"
            held_bad="${held_bad:-}:$sock:"
            continue
        fi
        rows="$(printf '%s' "$out" | jq -c --arg s "$sock" '[.held[]? | . + {socket: $s}]')"
        held="$(jq -cn --argjson a "$held" --argjson b "$rows" '$a + $b')"
    done
fi

# ---- 1d. each sidecar's needs-attention list (arc-011 PH-2 row P5, R-37) --------
# Every entry a sidecar raised since this script last showed it. Kinds starting
# with `urgent-` are the one immediate alarm R-37 allows and are listed in full;
# everything else accumulates and is shown as counts per kind.
att="[]" att_err="" att_marks=""
if [ -n "$held_socks" ] && [ -n "$SIDECAR_BIN" ]; then
    IFS=: read -ra att_arr <<< "$held_socks"
    for sock in "${att_arr[@]}"; do
        # Already reported unreachable by 1c: one failure, said once.
        case "${held_bad:-}" in *":$sock:"*) continue ;; esac
        akey="att_$(printf '%s' "$sock" | tr -c 'A-Za-z0-9' '_')"
        aseen="$(cat "$STATE_DIR/$akey.seen" 2>/dev/null | tr -dc '0-9')"; aseen="${aseen:-0}"
        out="$(sidecar_cli admin attention --since "$aseen" --socket "$sock" 2>/dev/null)"
        if ! printf '%s' "$out" | jq -e '.ok == true' >/dev/null 2>&1; then
            att_err="${att_err:+$att_err; }could not ask the sidecar at $sock"
            continue
        fi
        rows="$(printf '%s' "$out" | jq -c --arg s "$sock" '[.entries[]? | . + {socket: $s}]')"
        att="$(jq -cn --argjson a "$att" --argjson b "$rows" '$a + $b')"
        att_marks="$att_marks$akey $(printf '%s' "$out" | jq -r '.total')"$'\n'
    done
fi

# ---- 1e. what this agent owes an answer to (arc-011 P-19, R-58, T-3358) ----------
# Each sidecar's owed list: messages handed over to its agent and not yet answered
# (a reply, or an explicit "no action"). Shown at every session start; a sidecar
# older than the owed list is named, never read as "nothing owed".
owed="[]" owed_err="" owed_old=""
if [ -n "$held_socks" ] && [ -n "$SIDECAR_BIN" ]; then
    IFS=: read -ra owed_arr <<< "$held_socks"
    for sock in "${owed_arr[@]}"; do
        case "${held_bad:-}" in *":$sock:"*) continue ;; esac
        out="$(sidecar_cli admin owed --socket "$sock" 2>/dev/null)"
        if ! printf '%s' "$out" | jq -e '.ok == true and (.this_agent_owes | type == "array")' >/dev/null 2>&1; then
            owed_old="${owed_old:+$owed_old, }$sock"
            continue
        fi
        rows="$(printf '%s' "$out" | jq -c --arg s "$sock" '[.this_agent_owes[]? | . + {socket: $s}]')"
        owed="$(jq -cn --argjson a "$owed" --argjson b "$rows" '$a + $b')"
    done
fi
[ -n "$owed_old" ] && owed_err="not answered by the sidecar at $owed_old (older than the owed list, or unreachable)"

# ---- 2. peer mail since this script last showed it ------------------------------
mail="[]" mail_err=""
# T-3640: peers also address this project as "termlink" (our sessions carry project=termlink), and nothing read that
# inbox: 35 posts from 832, 055 and dimitri-mint-dev sat unread for weeks. Read every alias as well as the real id.
SELF_ALIASES="${FW_SIDECAR_SELF_ALIASES-termlink}"
topics="$("$TL" channel list --prefix "inbox:" --json 2>/dev/null \
    | jq -r --arg self "$SELF_PROJECT" --arg aliases "$SELF_ALIASES" '
        ([$self] + ($aliases | split(" ") | map(select(length > 0)))) as $names
        | (.topics // .)[]?.name // empty
        | . as $n | select(any($names[]; . as $x | $n | endswith("/" + $x)))' 2>/dev/null)" || topics=""
if [ -z "$topics" ]; then
    mail_err="no inbox topic for $SELF_PROJECT found (hub down, or no mail ever sent)"
fi
mkdir -p "$STATE_DIR" 2>/dev/null || true
mark_lines=""
for t in $topics; do
    key="$(printf '%s' "$t" | tr -c 'A-Za-z0-9' '_')"
    seen="$(cat "$STATE_DIR/$key.seen" 2>/dev/null | tr -dc '0-9')"; seen="${seen:--1}"
    rows="$("$TL" channel subscribe "$t" --cursor $((seen + 1)) --limit 500 --json 2>/dev/null \
        | jq -c --arg t "$t" --arg self "$SELF_PROJECT" --argjson now "$(date +%s%3N)" '
            select(type=="object" and .msg_type != "receipt" and .msg_type != "reaction"
                   and .msg_type != "redaction" and .msg_type != "edit" and .msg_type != "topic_metadata")
            | (.metadata // {}) as $m
            | select(($m.from_project // "") != $self)
            | {topic:$t, offset, ts:(.ts // 0), from:($m.from_project // $m.from_agent // .sender_id // "?"),
               conversation_id:($m.conversation_id // ""), age_min:((($now - (.ts // $now)) / 60000) | floor),
               preview:((.payload_b64 // "") | @base64d | gsub("\\s+";" ") | .[0:120])}' 2>/dev/null)"
    if [ -n "$rows" ]; then
        mail="$(printf '%s\n%s\n' "$mail" "$rows" | jq -cs '(.[0]) + (.[1:]) | sort_by(-.ts)')"
    fi
    last="$("$TL" channel subscribe "$t" --cursor $((seen + 1)) --limit 500 --json 2>/dev/null \
        | jq -s '[.[] | select(type=="object") | .offset] | max // empty' 2>/dev/null)"
    [ -n "$last" ] && mark_lines="$mark_lines$key $last"$'\n'
done

# ---- 2b. peer mail on OUR inboxes on REMOTE hubs (T-3653) -------------------------
# A peer replying from its own hub writes to our inbox ON ITS HUB (ring20 lesson 5.11);
# section 2 reads only the local hub, so four ring20 follow-ups sat 5 days on .122.
# Every hub in ~/.termlink/hubs.toml that is not ours is read (bounded, in parallel), with
# its own seen-marker per hub and topic. A hub that cannot be read is NOT CHECKED.
REMOTE_CMD="${SESSION_ALERTS_REMOTE:-python3 $HERE/lib/remote-inbox-mail.py}"
remote_out="$($REMOTE_CMD --mode unseen --state-dir "$STATE_DIR" --tl "$TL" --self "$SELF_PROJECT" --aliases "$SELF_ALIASES" 2>/dev/null)"
remote_rc=$?
remote_mail="$(printf '%s' "$remote_out" | jq -c '.mail // empty' 2>/dev/null)"
remote_hubs="$(printf '%s' "$remote_out" | jq -c '[.hubs[]? | {hub, profiles, status, error}]' 2>/dev/null)"
remote_err=""
if [ -z "$remote_mail" ] || [ -z "$remote_hubs" ]; then
    remote_mail="[]"; remote_hubs="[]"
    remote_err="could not read remote-hub inboxes (remote-inbox-mail.py exited $remote_rc, no JSON)"
else
    remote_err="$(printf '%s' "$remote_out" | jq -r '[(.error // "" | select(. != "")),
        (.hubs[]? | select(.status != "ok") | "NOT CHECKED \(.hub) (\(.profiles | join(","))): \(.error)")] | join("; ")')"
    mark_lines="$mark_lines$(printf '%s' "$remote_out" | jq -r '.marks[]? | "\(.key) \(.offset)"')"$'\n'
fi

# ---- 3. mail delivered but never acted on, every rail (T-3618) --------------------
# Not "since last shown": a message stays listed until it is answered or recorded as
# handled in .context/project/unacted-mail-handled.txt. Exit 2 = a rail could not be read.
UNACTED_CMD="${SESSION_ALERTS_UNACTED:-bash $HERE/check-unacted-mail.sh}"
unacted_out="$($UNACTED_CMD 2>/dev/null)"; unacted_rc=$?
unacted="$(printf '%s\n' "$unacted_out" | grep '^UNACTED' | jq -Rsc 'split("\n") | map(select(length > 0))')"
unacted_err="$(printf '%s\n' "$unacted_out" | sed -n 's/^NOT CHECKED //p' | paste -sd';' -)"
case "$unacted_rc" in
    0|1|2) : ;;
    *) unacted_err="${unacted_err:+$unacted_err; }check-unacted-mail.sh exited $unacted_rc" ;;
esac

if [ "$mark" -eq 1 ]; then
    printf '%s%s' "$mark_lines" "$att_marks" | while read -r k off; do
        [ -n "$k" ] && printf '%s\n' "$off" > "$STATE_DIR/$k.seen"
    done
fi

# ---- pending unattended writes (T-3914, T-3269) -------------------------------
pending_file="${PENDING_COMMIT_LIST:-$ROOT/.context/working/pending-commit.list}"
pending="[]"; pending_err=""
if [ -e "$pending_file" ]; then
    if [ -f "$pending_file" ] && [ -r "$pending_file" ]; then
        pending="$(jq -Rsc '[split("\n")[] | select(length > 0) | split("\t") | select(length >= 2)
                              | {path: .[0], task: .[1], reason: (.[2] // ""), recorded: (.[3] // "")}]' "$pending_file" 2>/dev/null)"
        [ -n "$pending" ] || { pending="[]"; pending_err="could not parse the pending-commit manifest $pending_file"; }
    else
        pending_err="the pending-commit manifest $pending_file exists but cannot be read"
    fi
fi

# ---- output -------------------------------------------------------------------
if [ "$json" -eq 1 ]; then
    jq -cn --argjson c "$canaries" --argjson m "$mail" --argjson p "$pins" --argjson h "$held" --arg hn "$held_note" \
        --argjson at "$att" --arg ce "$canary_err" --arg me "$mail_err" --arg pe "$pin_err" --arg he "$held_err" --arg ae "$att_err" \
        --argjson un "$unacted" --arg ue "$unacted_err" \
        --argjson pw "$pending" --arg pwe "$pending_err" \
        --argjson rm "$remote_mail" --argjson rh "$remote_hubs" --arg re "$remote_err" \
        --arg fl "$focus_line" --arg fc "$focus_check" --argjson frc "$focus_rc" \
        '{focus:{line:$fl, check:$fc, rc:$frc}, canaries:$c, mail:$m, remote_mail:$rm, remote_hubs:$rh, pin_events:$p, held:$h, held_note:$hn, attention:$at, unacted:$un, pending_writes:$pw, errors:([$ce,$me,$re,$pe,$he,$ae,$ue,$pwe] | map(select(. != "")))}'
    exit 0
fi
echo "$focus_line"
[ -n "$focus_check" ] && echo "$focus_check"
npw="$(printf '%s' "$pending" | jq 'length')"
echo "Unattended writes waiting to be committed: $npw"
printf '%s' "$pending" | jq -r '.[] | "  \(.path)  [\(.task)] \(.reason)" + (if .recorded != "" then " (recorded \(.recorded))" else "" end)'
[ "$npw" -gt 0 ] && echo "      commit these FIRST: bash scripts/commit-pending.sh commit   (exactly these paths, one commit per task; report each committed / DROPPED / REFUSED line)"
[ -n "$pending_err" ] && echo "  CHECK FAILED: $pending_err"
nc="$(printf '%s' "$canaries" | jq 'length')"; nm="$(printf '%s' "$mail" | jq 'length')"
echo "Canaries needing attention: $nc"
printf '%s' "$canaries" | jq -r '.[] | "  \(.status)  \(.name)\n      ↳ \(.latest)"'
[ -n "$canary_err" ] && echo "  CHECK FAILED: $canary_err"
np="$(printf '%s' "$pins" | jq 'length')"
echo "TOFU pin events not acknowledged: $np"
printf '%s' "$pins" | jq -r '.[] | "  \(.ts)  \(.verb)  \(.address)  by \(.agent_id // .argv0 // "?")"'
[ "$np" -gt 0 ] && echo "      review, then: bash scripts/check-pin-events.sh --ack"
[ -n "$pin_err" ] && echo "  CHECK FAILED: $pin_err"
nh="$(printf '%s' "$held" | jq 'length')"
if [ -n "$held_note" ]; then
    echo "Messages held for your decision: not checked, $held_note"
else
    echo "Messages held for your decision: $nh"
fi
printf '%s' "$held" | jq -r '.[] | "  key \(.key) claims to be \(.claims_agent // "?") (instance \(.claims_instance // "?"))  \(.conv)/\(.msg_id)\n      decide: \(.decide) --socket \(.socket)"'
[ -n "$held_err" ] && echo "  CHECK FAILED: $held_err"
na="$(printf '%s' "$att" | jq 'length')"; nu="$(printf '%s' "$att" | jq '[.[] | select(.urgent)] | length')"
if [ -n "$held_note" ]; then
    echo "Sidecar needs-attention: not checked, $held_note"
else
    echo "Sidecar needs-attention (new): $na ($nu urgent)"
fi
printf '%s' "$att" | jq -r '.[] | select(.urgent) | "  ALARM  \(.kind)  \(.detail)  [\(.socket)]"'
printf '%s' "$att" | jq -r '[.[] | select(.urgent | not)] | group_by(.kind)[] | "  \(length) x \(.[0].kind)  latest: \(.[-1].detail)"'
[ -n "$att_err" ] && echo "  CHECK FAILED: $att_err"
if [ -z "$held_socks" ]; then
    echo "Answers this agent owes: not checked, $held_note"
else
    echo "Answers this agent owes: $(printf '%s' "$owed" | jq 'length')"
    printf '%s' "$owed" | jq -r --argjson l "$limit" '.[:$l][] | "  \(.conv)/\(.msg_id)  handed over \((.age_s // 0) / 60 | floor) min ago  (\(.socket | split("/") | last))"'
    [ "$(printf '%s' "$owed" | jq 'length')" -gt 0 ] && echo "      answer each (reply, or say no action is needed); unanswered past 1 h the sender sees it as stuck"
    [ -n "$owed_err" ] && echo "  CHECK FAILED: $owed_err"
fi
echo "Peer mail not yet shown to this agent: $nm"
printf '%s' "$mail" | jq -r --argjson l "$limit" '.[:$l][] | "  @\(.offset) \(.topic | split("/") | last)  from \(.from)  \(.age_min) min ago  cid=\(.conversation_id)\n      \(.preview)"'
[ "$nm" -gt "$limit" ] && echo "  … and $((nm - limit)) more"
[ -n "$mail_err" ] && echo "  CHECK FAILED: $mail_err"
nrm="$(printf '%s' "$remote_mail" | jq 'length')"
echo "Peer mail on our inboxes on other hubs, not yet shown: $nrm ($(printf '%s' "$remote_hubs" | jq 'length') remote hubs)"
printf '%s' "$remote_mail" | jq -r --argjson l "$limit" '.[:$l][] | "  @\(.offset) \(.topic) on \(.hub)  from \(.from)  \(.age_min) min ago  cid=\(.conversation_id)\n      \(.preview)"'
[ "$nrm" -gt "$limit" ] && echo "  … and $((nrm - limit)) more"
[ -n "$remote_err" ] && printf '%s\n' "$remote_err" | tr ';' '\n' | sed 's/^ *//; s/^/  /'
nun="$(printf '%s' "$unacted" | jq 'length')"
echo "Mail delivered but never acted on (any rail, any project on this hub): $nun"
printf '%s' "$unacted" | jq -r '.[] | "  " + (sub("^UNACTED +"; "") | .[0:200])'
[ "$nun" -gt 0 ] && echo "      deal with each, then record it in .context/project/unacted-mail-handled.txt (T-3618)"
[ -n "$unacted_err" ] && echo "  CHECK FAILED: $unacted_err"
exit 0
