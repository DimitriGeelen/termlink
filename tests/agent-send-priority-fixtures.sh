#!/usr/bin/env bash
# tests/agent-send-priority-fixtures.sh (T-3358, CAND-4) — `--priority N` at the sender.
#
# scripts/agent-send.sh takes `--priority N` (-9..9; 5 and up is urgent), refuses anything else
# before it resolves or posts anything, and hands the value to `termlink channel post
# --priority`, which writes `metadata.priority`. The receiver's clamp stays as the second line
# of defence; this file pins the first.
#
# Hermetic: --dry-run only, no hub, no binary, nothing posted. (That `termlink channel post
# --priority` writes the metadata and refuses 10 is tested against a real hub in
# crates/termlink-sidecar/tests/t3358_ladder.rs.)

set -u
SELF_DIR="$(cd "$(dirname "$0")" && pwd)"
AS="$SELF_DIR/../scripts/agent-send.sh"
OUT="$(mktemp -t agent-send-priority-XXXXXX)"
# Every call here is a dry run, but agent-send.sh's give-up path appends to the real
# woken-but-silent canary log unless this is set (scripts/check-canary-log-isolation.sh).
export TERMLINK_WOKEN_SILENT_LOG="$OUT.woken-silent-canary.log"
trap 'rm -f "$OUT" "$OUT.woken-silent-canary.log"' EXIT
fails=0
passes=0
pass() { echo "  PASS: $1"; passes=$((passes+1)); }
fail() { echo "  FAIL: $1"; [ -s "$OUT" ] && sed 's/^/        /' "$OUT" | head -5; fails=$((fails+1)); }
grep_all() { grep "$@" >/dev/null; }
send() { bash "$AS" --topic dm:a:b --to-session s1 --peer-fp abc --message hi --dry-run "$@" > "$OUT" 2>&1; }

echo "T-3358: agent-send --priority"

# accepted: the bounds, urgent, the default written out, and none at all
for p in -9 0 5 9; do
    if send --priority "$p" && grep_all -x "PRIORITY: $p (metadata.priority on the turn post)" "$OUT" && grep_all '^RESOLVED: ' "$OUT"; then
        pass "priority $p accepted and shown in the dry run"
    else fail "priority $p"; fi
done
if send && ! grep_all '^PRIORITY' "$OUT" && grep_all '^RESOLVED: ' "$OUT"; then pass "no --priority: nothing is added (the receiver reads an absent priority as 0)"
else fail "no priority"; fi

# refused at the sender, exit 2, naming the range and the value, before anything is resolved
for p in 10 -10 99 1.5 high "" "5 5" "+5"; do
    send --priority "$p"; rc=$?
    if [ "$rc" = 2 ] && grep_all -F -- "--priority must be a whole number from -9 to 9 (got '$p')" "$OUT" && ! grep_all '^RESOLVED: ' "$OUT"; then
        pass "priority '$p' refused with the range, exit 2, nothing resolved"
    else fail "priority '$p' should be refused (rc=$rc)"; fi
done

# the value reaches the post: the one `channel post` of the turn carries the same args array the flag was added to
if grep_all -F '[ -n "$priority" ] && relay_meta_args+=(--priority "$priority")' "$AS" \
   && awk '/channel post "\$topic" --msg-type turn/{f=1} f&&/relay_meta_args\[@\]/{ok=1} f&&/\|\| die "channel post failed/{exit} END{exit ok?0:1}' "$AS"; then
    pass "the turn post is given --priority through its metadata args"
else : > "$OUT"; fail "the turn post does not carry the priority args"; fi

rm -f "$OUT"
echo "----------------------------------------"
echo "T-3358 priority fixtures: $passes passed, $fails failed"
[ "$fails" -eq 0 ]
