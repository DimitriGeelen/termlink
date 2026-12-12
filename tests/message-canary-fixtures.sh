#!/usr/bin/env bash
# T-3361 (arc-011 P-29, B-19; E-78, V-13) — fixtures of scripts/message-canary.sh.
# Hermetic: a fake `termlink` (a stage record per message and agent, in a temp dir), a fake "run as the
# session user" and a fake `claude`. No sidecar, no hub, no real session, no host state. Weighted to the
# firing and tooling cases; the last lines print one PASS/FAIL per spec the plan lists for P-29.
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT" || exit 2
C="$ROOT/scripts/message-canary.sh"
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
grep_all() { grep "$@" >/dev/null; }
PASS=0; FAIL=0; FAILED_NAMES=""
ok() { echo "  PASS  $1"; PASS=$((PASS + 1)); }
bad() { echo "  FAIL  $1"; [ -n "${2:-}" ] && printf '%s\n' "$2" | head -12 | sed 's/^/        /'; FAIL=$((FAIL + 1)); FAILED_NAMES="$FAILED_NAMES|$1"; }

mkdir -p "$T/bin" "$T/sock" "$T/work/session" "$T/projects/slug" "$T/ctx"
# ---- fake termlink --------------------------------------------------------------------------------------
cat > "$T/bin/termlink" <<EOF
#!/usr/bin/env bash
F="$T"
echo "\$*" >> "\$F/tl-calls"
case "\$1 \${2:-}" in
  "--version ") echo "termlink 0.0.0-fixture" ;;
  "sidecar hooks") echo '{"hooks":{"PostToolUse":[{"matcher":"*","hooks":[{"type":"command","command":"fixture"}]}]}}' ;;
  "sidecar status")
    a=\$(basename "\$TERMLINK_SIDECAR_STATUS_SOCKET" .status.sock)
    case " \${FAKE_DOWN:-} " in *" \$a "*) exit 1 ;; esac
    match=true; case " \${FAKE_NOMATCH:-} " in *" \$a "*) match=false ;; esac
    id=""; while [ \$# -gt 0 ]; do [ "\$1" = "--msg-id" ] && id="\$2"; shift; done
    rec=""
    if [ -n "\$id" ] && [ -f "\$F/stages.\$a.\$id" ]; then
      for s in \$(tr ',' ' ' < "\$F/stages.\$a.\$id"); do rec="\$rec\${rec:+,}{\"stage\":\"\$s\",\"at_ms\":1}"; done
      rec="{\"msg_id\":\"\$id\",\"record\":[\$rec,{\"stage\":\"NEVER\",\"absent\":true}]}"
    fi
    printf '{"mode":"production","hub":{"match":%s},"delivery":"on","messages":[%s]}\n' "\$match" "\$rec" ;;
  "sidecar send")
    to=""; body=""; while [ \$# -gt 0 ]; do [ "\$1" = "--to" ] && to="\$2"; [ "\$1" = "--body" ] && body="\$2"; shift; done
    [ "\${FAKE_SEND_REFUSED:-}" = 1 ] && { echo '{"error":"refused"}'; exit 1; }
    n=\$(( \$(cat "\$F/seq" 2>/dev/null || echo 0) + 1 )); echo "\$n" > "\$F/seq"
    id=\$(printf 'msg%029d' "\$n")
    from=\$(basename "\$TERMLINK_SIDECAR_SOCKET" .send.sock)
    printf '%s' "\$body" > "\$F/body.\$id"
    st="RECEIVED,STORED"
    case "\$body" in *PROBE*) [ "\${FAKE_PROBE_NOT_STORED:-}" = 1 ] && st="RECEIVED" ;; esac
    case "\$body" in *CONTROL*) [ "\${FAKE_CONTROL_NOT_STORED:-}" = 1 ] && st="RECEIVED" ;; esac
    echo "\$st" > "\$F/stages.\$to.\$id"; echo "SENT,\$st" > "\$F/stages.\$from.\$id"
    echo "log line before the answer"; printf '{"msg_id":"%s","stage":"SENT"}\n' "\$id" ;;
  *) echo "fake termlink: unexpected: \$*" >&2; exit 9 ;;
esac
EOF
# ---- fake "run as the session user": one argument, the command line ---------------------------------------
cat > "$T/bin/runas" <<EOF
#!/usr/bin/env bash
printf '%s\n' "\$1" >> "$T/runas-calls"
PATH="$T/bin:\$PATH" exec bash -c "\$1"
EOF
# ---- fake claude: hands stored mail over only when its settings carry hooks -------------------------------
cat > "$T/bin/claude" <<EOF
#!/usr/bin/env bash
F="$T"
n=\$(( \$(cat "\$F/claude-count" 2>/dev/null || echo 0) + 1 )); echo "\$n" > "\$F/claude-count"
printf '%s\x1f' "\$@" > "\$F/claude-call.\$n"
settings=""; sid=""
while [ \$# -gt 0 ]; do [ "\$1" = "--settings" ] && settings="\$2"; [ "\$1" = "--session-id" ] && sid="\$2"; shift; done
echo "session text with a secret \$(printf 'sk-%s-oat01-%s' ant FIXTURESECRETFIXTURESECRET)"
[ -n "\${FAKE_LAST_LINE:-}" ] && { echo "\$FAKE_LAST_LINE"; exit 1; }
tr="\$F/projects/slug/\$sid.jsonl"
echo '{"type":"assistant","message":{"content":"working"}}' > "\$tr"
hooks=0; grep -q '"hooks"' "\$settings" 2>/dev/null && hooks=1
[ "\${FAKE_CONTROL_LEAK:-}" = 1 ] && hooks=1
recv=\$(basename "\$TERMLINK_SIDECAR_SOCKET" .send.sock)
if [ "\$hooks" = 0 ]; then
  # a session without hooks that still shows a hand-over, in ONE of the two places the canary reads
  for f in "\$F"/stages."\$recv".*; do
    [ -f "\$f" ] || continue
    [ "\${FAKE_CONTROL_STAGE_ONLY:-}" = 1 ] && sed -i 's/\$/,HANDED_OVER/' "\$f"
    [ "\${FAKE_CONTROL_TRANSCRIPT_ONLY:-}" = 1 ] && printf '{"type":"attachment","attachment":{"type":"hook_additional_context","content":"ARC011-PEER-MAIL %s"}}\n' "\$(cat "\$F/body.\${f##*.}")" >> "\$tr"
  done
fi
if [ "\$hooks" = 1 ] && [ "\${FAKE_NO_HANDOVER:-}" != 1 ]; then
  for f in "\$F"/stages."\$recv".*; do
    [ -f "\$f" ] || continue
    id="\${f##*.}"; body="\$(cat "\$F/body.\$id")"
    case "\$body" in *CONTROL*) [ "\${FAKE_CONTROL_LEFT:-}" = 1 ] && [ "\${FAKE_CONTROL_LEAK:-}" != 1 ] && continue ;; esac
    grep -q HANDED_OVER "\$f" || sed -i 's/\$/,HANDED_OVER/' "\$f"
    if [ "\${FAKE_ECHO_ONLY:-}" = 1 ]; then
      printf '{"type":"attachment","attachment":{"type":"hook_success","stdout":"%s"}}\n' "\$body" >> "\$tr"
      printf '{"type":"assistant","message":{"content":"%s"}}\n' "\$body" >> "\$tr"
    else
      printf '{"type":"attachment","attachment":{"type":"hook_additional_context","content":"ARC011-PEER-MAIL %s"}}\n' "\$body" >> "\$tr"
    fi
    for s in "\$F"/stages.*."\$id"; do
      case "\$s" in *".\$recv."*) continue ;; esac
      add="HANDED_OVER"; [ "\${FAKE_NO_REPLY:-}" = 1 ] || add="HANDED_OVER,REPLIED"
      grep -q HANDED_OVER "\$s" || sed -i "s/\$/,\$add/" "\$s"
    done
  done
fi
echo "\${FAKE_LAST_LINE_AFTER:-done}"
EOF
chmod +x "$T/bin/termlink" "$T/bin/runas" "$T/bin/claude"

run() {  # [VAR=val ...] -- [canary args]; sets OUT, RC; fresh state each time
    rm -f "$T"/stages.* "$T"/body.* "$T/seq" "$T/tl-calls" "$T/runas-calls" "$T"/claude-call.* "$T/claude-count" "$T/record.jsonl" "$T/hb" "$T/projects/slug/"*.jsonl
    local envs=()
    while [ $# -gt 0 ] && [ "$1" != "--" ]; do envs+=("$1"); shift; done
    [ "${1:-}" = "--" ] && shift
    OUT="$(env "${envs[@]}" MESSAGE_CANARY_TL="$T/bin/termlink" MESSAGE_CANARY_RUNAS="$T/bin/runas" MESSAGE_CANARY_CLAUDE="claude" \
        MESSAGE_CANARY_SOCK_DIR="$T/sock" MESSAGE_CANARY_WORK="$T/work" MESSAGE_CANARY_PROJECTS="$T/projects" \
        MESSAGE_CANARY_RECORD="$T/record.jsonl" MESSAGE_CANARY_HEARTBEAT="$T/hb" MESSAGE_CANARY_LOCK="$T/lock" \
        MESSAGE_CANARY_STORE_WAIT_S=1 MESSAGE_CANARY_STAGE_WAIT_S=1 MESSAGE_CANARY_SESSION_LIMIT_S=20 MESSAGE_CANARY_NONCE=n0nce \
        bash "$C" "$@" 2>&1)"; RC=$?
}
row() { python3 -c 'import json,sys; r=json.loads(open(sys.argv[1]).read().strip().splitlines()[-1]); print(eval(sys.argv[2]))' "$T/record.jsonl" "$1" 2>/dev/null; }
sessions() { cat "$T/claude-count" 2>/dev/null || echo 0; }

echo "message-canary fixtures (T-3361)"

# 1. healthy run
run -- --quiet
if [ "$RC" = 0 ] && [ -z "$OUT" ] && [ "$(row 'r["verdict"]')" = OK ] && [ "$(row '",".join(r["probe"]["stages"])')" = "RECEIVED,STORED,HANDED_OVER,REPLIED" ] \
   && [ "$(row 'r["control"]["verdict"]')" = red ] && [ "$(row 'r["control"]["drained_by_probe_session"]')" = yes ] && [ -s "$T/hb" ] && [ "$(sessions)" = 2 ]; then
    ok "healthy: exit 0, quiet prints nothing, the row has the four stages and a red control, heartbeat written, two sessions"
else bad "healthy" "rc=$RC out=$OUT row=$(cat "$T/record.jsonl" 2>/dev/null)"; fi
run --
if [ "$RC" = 0 ] && echo "$OUT" | grep_all '^message-canary: OK — .*RECEIVED,STORED,HANDED_OVER,REPLIED; control red as required; 2 session'; then ok "healthy, not quiet: one OK line naming the stages and the control"; else bad "healthy line" "$OUT"; fi
run -- --json
if [ "$RC" = 0 ] && [ "$(echo "$OUT" | python3 -c 'import json,sys; v=json.load(sys.stdin); print(v["verdict"], len(v["stages"]), v["control"])')" = "OK 4 red" ]; then ok "--json: verdict, stages, control"; else bad "--json" "$OUT"; fi

# 2. the control comes first, in a session without hooks; the probe session has them
run -- --quiet
first="$(cat "$T/claude-call.1")"; second="$(cat "$T/claude-call.2")"
if echo "$first" | grep_all 'settings-no-hooks.json' && echo "$second" | grep_all 'settings-hooks.json' \
   && [ "$(sed -n 1p "$T/tl-calls" | grep -c 'sidecar status')" = 1 ] && grep_all 'CANARY-CONTROL n0nce' "$T/tl-calls" \
   && [ "$(grep -n 'CANARY-CONTROL' "$T/tl-calls" | cut -d: -f1)" -lt "$(grep -n 'CANARY-PROBE' "$T/tl-calls" | cut -d: -f1)" ]; then
    ok "order: control message and a session without hooks first, then the probe and a session with the hooks"
else bad "order" "$first / $second"; fi

# 3. R-003: the allow-list and the prompt are pinned
tools_ok=1
for n in 1 2; do
    line="$(cat "$T/claude-call.$n")"
    after="${line#*--allowedTools$'\x1f'}"
    [ "$after" = $'Bash(true)\x1fBash(termlink sidecar reply:*)\x1f' ] || tools_ok=0
    echo "$line" | grep_all -- $'--setting-sources\x1f\x1f--settings' || tools_ok=0
done
if [ "$tools_ok" = 1 ]; then ok "R-003: each session gets exactly two allowed commands, last on the line, and no settings sources"; else bad "allow-list" "$(cat -v "$T/claude-call.1" | tail -c 300)"; fi
psha="$(sed -n "/^PROMPT='/,/^3\. Then answer/p" "$C" | sha256sum | cut -c1-16)"
if [ "$psha" = "$(cat "$ROOT/tests/message-canary-prompt.sha256" 2>/dev/null)" ]; then ok "R-003: the session prompt is the pinned text (tests/message-canary-prompt.sha256)"; else bad "prompt pin" "now $psha; a change of the prompt is a reviewed change: update tests/message-canary-prompt.sha256 with it"; fi
if grep_all -F 'CANARY-REPLY <the second word of the message>' "$T/runas-calls" && grep_all 'timeout 20 claude' "$T/runas-calls" && grep_all "cd '$T/work/session'" "$T/runas-calls"; then
    ok "each session runs under timeout, in the session directory, with the fixed prompt"
else bad "session line" "$(cut -c1-300 "$T/runas-calls")"; fi

# 4. R-004: nothing a session prints, and no token-shaped string, reaches the output or the record
run --
all="$OUT$(cat "$T/record.jsonl")"
run FAKE_NO_HANDOVER=1 --
all="$all$OUT$(cat "$T/record.jsonl")"
if ! echo "$all" | grep_all -E 'sk-ant-|FIXTURESECRET|session text'; then ok "R-004: no session output and no token-shaped string in the output or the record (healthy and firing)"; else bad "leak" "$all"; fi
run "FAKE_LAST_LINE=error near token $(printf 'sk-%s-oat01-%s' ant LASTLINESECRETLASTLINESECRET)" --
all="$OUT$(cat "$T/record.jsonl")"
run FAKE_NO_HANDOVER=1 "FAKE_LAST_LINE_AFTER=$(printf 'sk-%s-oat01-%s' ant LASTLINESECRETLASTLINESECRET)" --
all="$all$OUT$(cat "$T/record.jsonl")"
if ! echo "$all" | grep_all -E 'sk-ant-|LASTLINESECRET'; then ok "R-004: a session whose LAST line carries a token-shaped string leaves none in the output or the record"; else bad "leak last line" "$all"; fi
if ! grep_all -E 'OAUTH_TOKEN|sk-ant-|oauth-token' "$C"; then ok "R-004: the script names no token and no token file"; else bad "token in script"; fi

# 5. tooling: cannot look
run FAKE_DOWN=testdev-canary-b -- --quiet
if [ "$RC" = 2 ] && echo "$OUT" | grep_all 'TOOLING — could not look: sidecar testdev-canary-b does not answer status' && [ ! -e "$T/hb" ] && [ "$(sessions)" = 0 ] && [ "$(row 'r["verdict"]')" = TOOLING ]; then
    ok "a sidecar that does not answer: exit 2, no session started, no heartbeat, row says TOOLING"
else bad "sidecar down" "rc=$RC $OUT"; fi
run FAKE_NOMATCH=testdev-canary-a -- --quiet
if [ "$RC" = 2 ] && echo "$OUT" | grep_all 'sidecar testdev-canary-a is not ready' && [ "$(sessions)" = 0 ]; then ok "a sidecar whose hub does not match: exit 2, nothing sent"; else bad "not ready" "rc=$RC $OUT"; fi
run "FAKE_LAST_LINE=You've hit your weekly limit · resets Monday" -- --quiet
if [ "$RC" = 2 ] && echo "$OUT" | grep_all 'over its usage limit' && [ ! -e "$T/hb" ] && [ "$(sessions)" = 1 ]; then ok "usage limit: exit 2 (not FIRING), one session, no heartbeat"; else bad "limit" "rc=$RC $OUT"; fi
run "FAKE_LAST_LINE=API Error: 401 OAuth token has expired" -- --quiet
if [ "$RC" = 2 ] && echo "$OUT" | grep_all 'login was refused'; then ok "refused login: exit 2"; else bad "login" "rc=$RC $OUT"; fi
rm -rf "$T/work/session"; run -- --quiet; mkdir -p "$T/work/session"
if [ "$RC" = 2 ] && echo "$OUT" | grep_all 'session directory .* is missing'; then ok "no session directory: exit 2"; else bad "no session dir" "rc=$RC $OUT"; fi
( exec 8>"$T/lock"; flock 8; run -- --quiet; echo "$RC|$OUT" > "$T/locked.out" )
if grep_all '^2|' "$T/locked.out" && grep_all 'another run holds' "$T/locked.out"; then ok "a second run while one holds the lock: exit 2, nothing done"; else bad "lock" "$(cat "$T/locked.out")"; fi
run -- --bogus
if [ "$RC" = 2 ]; then ok "an unknown argument: exit 2"; else bad "bad arg" "rc=$RC"; fi

# 6. E-78.5 / R-005: a control that is not red is a tooling failure, never a pass
run FAKE_CONTROL_LEAK=1 -- --quiet
if [ "$RC" = 2 ] && echo "$OUT" | grep_all 'negative control was handed over in a session without hooks' && ! grep_all 'CANARY-PROBE' "$T/tl-calls" \
   && [ "$(row 'r["control"]["verdict"]')" = "NOT RED" ] && [ ! -e "$T/hb" ]; then
    ok "control handed over without hooks: exit 2, the probe is never sent, no heartbeat"
else bad "control leak" "rc=$RC $OUT"; fi

run FAKE_CONTROL_STAGE_ONLY=1 -- --quiet
if [ "$RC" = 2 ] && echo "$OUT" | grep_all 'negative control was handed over' && ! grep_all 'CANARY-PROBE' "$T/tl-calls"; then ok "control: HANDED_OVER on the receiver's record alone (nothing in the transcript) is already not red: exit 2"; else bad "control stage only" "rc=$RC $OUT"; fi
run FAKE_CONTROL_TRANSCRIPT_ONLY=1 -- --quiet
if [ "$RC" = 2 ] && echo "$OUT" | grep_all 'negative control was handed over' && ! grep_all 'CANARY-PROBE' "$T/tl-calls"; then ok "control: the message in the transcript alone (no stage on record) is already not red: exit 2"; else bad "control transcript only" "rc=$RC $OUT"; fi
run FAKE_CONTROL_NOT_STORED=1 -- --quiet
if [ "$RC" = 1 ] && echo "$OUT" | grep_all 'control message .* was not STORED at testdev-canary-b' && [ "$(sessions)" = 0 ]; then ok "control not stored: exit 1 before any session starts (a control that never arrived proves nothing)"; else bad "control not stored" "rc=$RC $OUT"; fi

# 7. firing: each stage that can be missing
run FAKE_PROBE_NOT_STORED=1 -- --quiet
if [ "$RC" = 1 ] && echo "$OUT" | grep_all 'FIRING — the probe .* was not STORED at testdev-canary-b' && [ -s "$T/hb" ] && [ "$(sessions)" = 1 ]; then ok "probe not stored: exit 1, heartbeat written (the look completed), no probe session"; else bad "not stored" "rc=$RC $OUT"; fi
run FAKE_NO_HANDOVER=1 -- --quiet
if [ "$RC" = 1 ] && echo "$OUT" | grep_all "has no HANDED_OVER in testdev-canary-b's record (on record: RECEIVED,STORED)" && echo "$OUT" | grep_all 'SCOPE:'; then ok "stored and never handed over: exit 1, names the stage and what is on record, SCOPE line"; else bad "no hand-over" "rc=$RC $OUT"; fi
run FAKE_ECHO_ONLY=1 -- --quiet
if [ "$RC" = 1 ] && echo "$OUT" | grep_all "HANDED_OVER on record but the receiver's transcript"; then ok "handed over on record but only a hook echo and an assistant turn in the transcript: exit 1"; else bad "echo only" "rc=$RC $OUT"; fi
run FAKE_NO_REPLY=1 -- --quiet
if [ "$RC" = 1 ] && echo "$OUT" | grep_all "sender's record of probe .* has no REPLIED" && [ "$(row '",".join(r["probe"]["stages"])')" = "RECEIVED,STORED,HANDED_OVER" ]; then ok "delivered and never answered: exit 1, the row shows three stages"; else bad "no reply" "rc=$RC $OUT"; fi
run FAKE_CONTROL_LEFT=1 -- --quiet
if [ "$RC" = 1 ] && echo "$OUT" | grep_all 'control message .* was not handed over by the session with hooks'; then ok "a stored message left behind by the session with hooks: exit 1"; else bad "control left" "rc=$RC $OUT"; fi
run FAKE_SEND_REFUSED=1 -- --quiet
if [ "$RC" = 1 ] && echo "$OUT" | grep_all 'did not take the control message' && [ "$(sessions)" = 0 ]; then ok "the sender's sidecar refuses the send: exit 1"; else bad "send refused" "rc=$RC $OUT"; fi

# 7b. the drill: with the injector stopped (the probe session has no hooks either) the canary must fire
run MESSAGE_CANARY_DRILL_NO_HOOKS=1 -- --quiet
if [ "$RC" = 1 ] && echo "$OUT" | grep_all "has no HANDED_OVER in testdev-canary-b's record" && grep_all 'settings-no-hooks.json' "$T/claude-call.2"; then
    ok "drill: with the hooks removed from the probe session too, the canary FIRES (it is not vacuous)"
else bad "drill" "rc=$RC $OUT"; fi
if ! grep_all 'DRILL' "$ROOT/.context/cron/message-canary.crontab"; then ok "the crontab never sets the drill switch"; else bad "drill in crontab"; fi

# 8. never more than two sessions, whatever happens
max=0
for v in "" FAKE_NO_HANDOVER=1 FAKE_NO_REPLY=1 FAKE_CONTROL_LEAK=1 FAKE_ECHO_ONLY=1 FAKE_CONTROL_LEFT=1; do
    if [ -n "$v" ]; then run "$v" -- --quiet; else run -- --quiet; fi
    n="$(sessions)"; [ "$n" -gt "$max" ] && max="$n"
done
if [ "$max" = 2 ]; then ok "at most two sessions per run in every case"; else bad "session count" "max=$max"; fi

# 9. V-13: the staleness alarm at 26 h, through the canary meta-check
run -- --quiet
alive() { HEARTBEAT_FILE="$T/hb" CANARY_NAME="message canary" CANARY_PROBE_CMD="" CANARY_CRON_PATH=/etc/cron.d/termlink-message-canary bash scripts/check-canary-aliveness.sh --quiet --max-age-hours 26 > "$T/alive.out" 2>&1; }
alive; a1=$?
touch -d '27 hours ago' "$T/hb"; alive; a2=$?
touch -d '25 hours ago' "$T/hb"; alive; a3=$?
if [ "$a1" = 0 ] && [ "$a2" = 1 ] && [ "$a3" = 0 ]; then ok "V-13: fresh heartbeat alive; 27 h old is STALE (exit 1); 25 h old is alive"; else bad "staleness" "$a1 $a2 $a3 $(cat "$T/alive.out")"; fi
run FAKE_DOWN=testdev-canary-a -- --quiet
touch -d '27 hours ago' "$T/hb.keep" 2>/dev/null
if [ ! -e "$T/hb" ]; then ok "a tooling run leaves no fresh heartbeat, so the staleness alarm covers 'could not look' too"; else bad "tooling heartbeat"; fi

# 10. landing: a FIRING entry in the canary's log is listed by the status reader the session-start alerts use
mkdir -p "$T/ctx/working" "$T/ctx/cron"
run FAKE_NO_HANDOVER=1 -- --quiet
printf '%s\n' "$OUT" > "$T/ctx/working/.message-canary.log"; date -u +%FT%TZ -d '1 hour ago' > "$T/ctx/working/.message-canary.heartbeat"; touch -d '1 hour ago' "$T/ctx/working/.message-canary.heartbeat"
cp .context/cron/message-canary.crontab "$T/ctx/cron/" 2>/dev/null
CANARY_STATUS_CRON_DIR="$T/ctx/cron" bash scripts/canary-status.sh --working-dir "$T/ctx/working" > "$T/status.out" 2>&1
if grep_all -E 'FIRING +.*message-canary' "$T/status.out"; then ok "needs-attention: the canary's FIRING entry is listed by canary-status (read by session-start alerts)"; else bad "landing" "$(cat "$T/status.out" | head -8)"; fi

# 11. to the operator: the escalation step files a task for a FIRING message canary (dry run, scratch dirs)
mkdir -p "$T/esc/active" "$T/esc/completed"
CANARY_STATUS_CRON_DIR="$T/ctx/cron" CANARY_ESC_STATUS_CMD="bash scripts/canary-status.sh --working-dir $T/ctx/working --json" \
    bash scripts/canary-escalation-file.sh --tasks-dir "$T/esc" --dry-run > "$T/esc.out" 2>&1
if grep_all -E 'FIRING.*message-canary' "$T/esc.out"; then ok "to the operator: the canary escalation would file a task for the FIRING message canary"; else bad "escalation" "$(head -6 "$T/esc.out")"; fi

echo "---"
spec() {  # <id> <what> <case name fragment> ...
    local id="$1" what="$2" f bad_=""; shift 2
    for f in "$@"; do case "$FAILED_NAMES|" in *"|$f"*) bad_="$bad_ [$f]" ;; esac; done
    if [ -z "$bad_" ]; then echo "PASS  $id  $what"; else echo "FAIL  $id  $what — failed:$bad_"; fi
}
spec E-78 "a run shows the four stages on the receiver's and the sender's record and in the receiver's transcript, with a control that must be red; each missing stage fires" \
    healthy order "control leak" "control stage only" "control transcript only" "control not stored" "not stored" "no hand-over" "echo only" "no reply" "control left" drill
spec V-13 "no completed run for 26 h is stale through the canary meta-check; a run that could not look does not count as completed" staleness "tooling heartbeat" "sidecar down"
spec B-19 "exit 0/1/2 contract, quiet on healthy, a row per run, landing in needs-attention; at most two sessions; no session output or token in the log" \
    healthy "healthy line" "--json" limit login lock leak "leak last line" "session count" landing "allow-list" "prompt pin" escalation
echo "message-canary fixtures: $PASS passed, $FAIL failed"
[ "$FAIL" = 0 ]
