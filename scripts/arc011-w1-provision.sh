#!/usr/bin/env bash
# T-3438 — arc-011 PH-2 wave W1: provision and start the W1 pair's sidecars
# (operator rulings P7-1 pair, P7-2 key register, P7-3 keep running, P7-4
# provisioned instance ids; OQ-f D+). Called by /opt/termlink/runme.sh.
#
#   --check   read-only readiness: key files present, register consistent, hub
#             reachable with an id, the installed termlink has the sidecar verbs.
#             Exit 0 ready, 1 not ready (each reason printed), 2 tooling.
#   --apply   idempotent provisioning, then start, then verify:
#               1. key register  /etc/termlink-sidecar/keys/<agent>.pub (0644)
#                  — written if absent; a DIFFERENT existing key is FAILED
#                  (a key changes only through a runme action naming it)
#               2. instance id   /etc/termlink-sidecar/instances/<agent>
#                  — minted once as <agent>.<stamp>, never rewritten
#               3. store root    /var/lib/termlink-sidecar/<agent>/ (0700) with
#                  the production marker .termlink-sidecar-root (0644)
#               4. config        /etc/termlink-sidecar/<agent>.json (roster = the
#                  partner's key; book = partner -> its instance; main pinned)
#               5. settings      /etc/termlink-sidecar/<project>--<agent>.env (last line TERMLINK_MAIN_PROJECT, T-3654)
#               6. admin list    <project>/.context/working/sidecar-admin-sockets.list
#               7. setting       SIDECAR_KEEP_RUNNING: on in <project>/.framework.yaml
#               8. start         sidecar-supervise.sh start <project>--<agent>
#               9. verify        each sidecar answers status in production mode
#                  with a fresh heartbeat and the expected supervisor
#             Prints OK / skip / FAILED per step. Exit 0 all good, 1 any FAILED.
#
# Another project on this host (T-3936, arc-011 P-36a, CR-8.11): W1_FOREIGN=1 with W1_PROJECT,
#   W1_PROJECT_DIR and W1_PAIR (the agent ids that project named; one or more). Differences:
#     - an agent id equal to the project id is refused: AEF's receiver reads that inbox (R-49, one reader)
#     - a key is minted for an agent id that has NEITHER a key file NOR a register entry (first
#       provisioning); a key file missing while the register exists stays NOT READY (P7-2)
#     - nothing is written into the project's directory: SIDECAR_KEEP_RUNNING and the four session
#       hooks must already be there (written by that project's own agent); else NOT READY
#     - the admin-socket list is /etc/termlink-sidecar/<project>.admin-sockets.list
#     - every agent id gets this project's main sidecar agent (W1_PARTNER, default claude-termlink) as a
#       book peer, with the partner's provisioned instance id (operator ruling A, 2026-12-11: the probe
#       partner; its key is ADMITTED by the operator, never put on the roster)
#     - the inbox must show one reader ("one (proven)") within W1_CONSUMERS_WAIT seconds
#     - the switches (forward-on, election-on, ladder-on) are never created here
#   --has-sidecar   exit 0 when every agent id of W1_PAIR answers status in production mode, 1 when
#                   one does not (named), 2 tooling. Read-only. P-41's action calls it and refuses on 1.
#
# Seams (fixtures): W1_PROJECT, W1_PROJECT_DIR, W1_PAIR, W1_MAIN, W1_STAMP,
#   W1_IDENT_DIR, W1_ETC, W1_VARLIB, W1_HUB_RT, W1_BIN, W1_HOME, W1_SUPERVISE,
#   W1_SUPERVISE_ENV (extra env for the supervise call), W1_ADMIN_LIST,
#   W1_WAIT_SECS, W1_EXPECT_SUPERVISOR, W1_FOREIGN, W1_BOOK_EXTRA ("name=instance ..."),
#   W1_CONSUMERS_WAIT, W1_MINT, W1_API_RT, W1_SESSION_USER, W1_CLAUDE_PROJECTS, W1_SESSION_WORK.
#
# A pair whose sessions run under another account (T-3361, the daily canary pair; operator ruling A,
#   2026-12-12): W1_SESSION_USER=<account> writes `session_user` and `claude_projects` into each config, so the
#   sidecar (root) hands its send and status sockets, never the admin socket, to that account. It needs
#   W1_API_RT, a socket directory of this pair's own (never the hub's runtime dir, which other sidecars share).
#   W1_SESSION_WORK=<dir> gets a `session/` directory owned by the account. W1_MINT=1 mints a key for an agent id
#   that has neither a key file nor a register entry (as the other-project mode does).
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PROJECT="${W1_PROJECT:-010-termlink}"
PDIR="${W1_PROJECT_DIR:-$ROOT}"
PAIR="${W1_PAIR:-claude-termlink claude-termlink-alt}"
# The pin for a FIRST provisioning. Once a config exists its book.main is kept (T-3651): a re-pin
# made by runme action 4c must not be reverted by the next provisioning pass. W1_MAIN overrides both.
MAIN_DEFAULT="claude-termlink"
FOREIGN="${W1_FOREIGN:-0}"
if [ "$FOREIGN" = 1 ]; then
    [ -n "${W1_PROJECT:-}" ] && [ -n "${W1_PROJECT_DIR:-}" ] && [ -n "${W1_PAIR:-}" ] || {
        echo "  NOT READY  W1_FOREIGN=1 needs W1_PROJECT, W1_PROJECT_DIR and W1_PAIR"; exit 2; }
    MAIN_DEFAULT="${PAIR%% *}"
fi
IDENT="${W1_IDENT_DIR:-${HOME:-/root}/.termlink/identities}"
ETC="${W1_ETC:-/etc/termlink-sidecar}"
VARLIB="${W1_VARLIB:-/var/lib/termlink-sidecar}"
HUB_RT="${W1_HUB_RT:-/var/lib/termlink}"
# T-3845: a fixed default, not `command -v termlink`: that followed the PATH of whoever ran it, so one
# run wrote SIDECAR_BIN=/root/.local/bin/termlink and runme's restart check then disagreed with it.
_cargo_bin="${HOME:-/root}/.cargo/bin/termlink"
if [ -n "${W1_BIN:-}" ]; then BIN="$W1_BIN"
elif [ -x "$_cargo_bin" ]; then BIN="$_cargo_bin"
else BIN="$(command -v termlink || echo "$_cargo_bin")"; fi
SHOME="${W1_HOME:-${HOME:-/root}}"
SUPERVISE="${W1_SUPERVISE:-$ROOT/scripts/sidecar-supervise.sh}"
CFG_CHANGED=""   # T-3823: agents whose config this run changed (restarted to load it)
if [ "$FOREIGN" = 1 ]; then ADMIN_LIST="${W1_ADMIN_LIST:-$ETC/$PROJECT.admin-sockets.list}"
else ADMIN_LIST="${W1_ADMIN_LIST:-$PDIR/.context/working/sidecar-admin-sockets.list}"; fi
# Operator ruling A (2026-12-11): the mail partner of another project's sidecar is this project's main sidecar
# agent, named in the book with its provisioned instance id. Its key is not put on the roster (admitted by the
# operator at the receiving sidecar instead). W1_BOOK_EXTRA, when given, is used as it is.
BOOK_EXTRA="${W1_BOOK_EXTRA:-}"
PARTNER="${W1_PARTNER-claude-termlink}"
PARTNER_MISSING=""
if [ "$FOREIGN" = 1 ] && [ -z "$BOOK_EXTRA" ] && [ -n "$PARTNER" ]; then
    if [ -s "$ETC/instances/$PARTNER" ]; then BOOK_EXTRA="$PARTNER=$(cat "$ETC/instances/$PARTNER")"
    else PARTNER_MISSING=1; fi
fi
CONS_WAIT="${W1_CONSUMERS_WAIT:-45}"
MINT="${W1_MINT:-0}"; [ "$FOREIGN" = 1 ] && MINT=1
API_RT="${W1_API_RT:-$HUB_RT}"
SESSION_USER="${W1_SESSION_USER:-}"
SESSION_WORK="${W1_SESSION_WORK:-}"
CLAUDE_PROJECTS="${W1_CLAUDE_PROJECTS:-}"
if [ -n "$SESSION_USER" ] && [ -z "$CLAUDE_PROJECTS" ]; then
    _h="$(getent passwd "$SESSION_USER" 2>/dev/null | cut -d: -f6)"
    [ -n "$_h" ] && CLAUDE_PROJECTS="$_h/.claude/projects"
fi
WAIT="${W1_WAIT_SECS:-30}"
EXPECT_SUP="${W1_EXPECT_SUPERVISOR:-systemd}"
MAGIC="termlink-sidecar-production v1"
FAILED=0

ok()   { echo "  OK      $*"; }
skip() { echo "  skip    $*"; }
bad()  { echo "  FAILED  $*"; FAILED=$((FAILED + 1)); }

pubkey() {  # <key file> -> 64 hex, or nothing
    TERMLINK_IDENTITY_FILE="$1" "$BIN" identity show --resolve --no-create --json 2>/dev/null |
        python3 -c 'import json,sys; print(json.load(sys.stdin).get("public_key_hex",""))' 2>/dev/null
}
hub_id() { "$BIN" sidecar hub-id --hub-socket "$HUB_RT/hub.sock" 2>/dev/null; }
# Read exactly as scripts/sidecar-supervise.sh keep_running() reads it (first line, quotes and blanks dropped, any
# case): the supervisor is what acts on the setting, so the check must not be stricter or laxer than it.
keep_running_on() {
    local v
    v=$(sed -n 's/^SIDECAR_KEEP_RUNNING:[[:space:]]*//p' "$PDIR/.framework.yaml" 2>/dev/null | head -1 | tr -d '"'"'"' ' | tr 'A-Z' 'a-z')
    case "$v" in true|on|yes|1) return 0 ;; *) return 1 ;; esac
}
status_of() { TERMLINK_SIDECAR_STATUS_SOCKET="$API_RT/sidecar/$1.status.sock" "$BIN" sidecar status --json 2>/dev/null; }
in_production() {  # <status json> <agent>
    # JSON on stdin, not argv: one argument is capped at 131072 bytes and a sidecar status JSON passed it
    # (testdev-canary-b, 134103 bytes, 2026-12-26), which read as "not in production mode".
    printf '%s' "$1" | python3 -c 'import json,sys; d=json.load(sys.stdin); sys.exit(0 if d.get("mode")=="production" and d.get("agent")==sys.argv[1] else 1)' "$2" 2>/dev/null
}

# The project's own part (D-4): never written from here, only read.
check_foreign() {
    local rc=0 a out
    [ -d "$PDIR" ] || { echo "  NOT READY  project directory $PDIR does not exist"; return 1; }
    if [ -n "$PARTNER_MISSING" ]; then
        echo "  NOT READY  the mail partner $PARTNER has no provisioned instance id ($ETC/instances/$PARTNER); provision this project's own sidecars first"; rc=1
    fi
    for a in $PAIR; do
        [ "$a" = "$PARTNER" ] && { echo "  NOT READY  $a: the agent id is the mail partner's own id"; rc=1; }
    done
    # A sidecar refuses to start with a book that names itself or a partner twice; never write one.
    local x
    for x in $BOOK_EXTRA; do
        case " $PAIR " in *" ${x%%=*} "*) echo "  NOT READY  the extra book peer ${x%%=*} is one of this project's own agent ids ($PAIR); a book never lists its own agents twice"; rc=1 ;; esac
        case "$x" in ?*=?*) ;; *) echo "  NOT READY  the extra book peer '$x' is not <agent>=<instance>"; rc=1 ;; esac
    done
    for a in $PAIR; do
        if [ "$a" = "$PROJECT" ]; then
            echo "  NOT READY  $a: the agent id equals the project id; AEF's receiver reads inbox $PROJECT, and an inbox has one reader (R-49). Name another id"; rc=1
        fi
    done
    if keep_running_on; then echo "  ready      SIDECAR_KEEP_RUNNING is on in $PDIR/.framework.yaml"
    else echo "  NOT READY  SIDECAR_KEEP_RUNNING is not on in $PDIR/.framework.yaml (that project's own agent sets it; nothing is written there from here)"; rc=1; fi
    if out=$("$BIN" sidecar hooks check --settings "$PDIR/.claude/settings.json" 2>&1); then
        echo "  ready      the four session hooks are wired in $PDIR/.claude/settings.json"
    else
        echo "  NOT READY  session hooks: ${out:-check failed} (that project wires them itself; the lines: termlink sidecar hooks print --lines)"; rc=1
    fi
    return $rc
}

has_sidecar() {
    local a st rc=0
    [ -x "$BIN" ] || { echo "  cannot look: termlink binary not found at $BIN"; return 2; }
    for a in $PAIR; do
        st=$(status_of "$a")
        if in_production "$st" "$a"; then echo "  has     $PROJECT: $a answers status in production mode"
        else echo "  none    $PROJECT: $a does not answer status in production mode"; rc=1; fi
    done
    return $rc
}

check() {
    local a k p reg rc=0 hid
    [ -x "$BIN" ] || { echo "  NOT READY  termlink binary not found at $BIN"; return 2; }
    local usage; usage=$("$BIN" sidecar 2>&1)   # usage exits 2; captured, never piped (pipefail)
    grep -q 'hub-id' <<< "$usage" || { echo "  NOT READY  $BIN has no 'sidecar hub-id' verb (install the current build first)"; rc=1; }
    hid=$(hub_id)
    [ -n "$hid" ] && echo "  ready      hub $HUB_RT/hub.sock answers with id $hid" || { echo "  NOT READY  hub at $HUB_RT/hub.sock does not answer with an id"; rc=1; }
    if [ "$FOREIGN" = 1 ]; then check_foreign || rc=1; fi
    if [ -n "$SESSION_USER" ]; then
        if ! id -u "$SESSION_USER" >/dev/null 2>&1; then echo "  NOT READY  the session account $SESSION_USER does not exist on this host"; rc=1
        elif [ "$API_RT" = "$HUB_RT" ]; then echo "  NOT READY  a pair with a session account needs a socket directory of its own (W1_API_RT); $HUB_RT is shared with other sidecars"; rc=1
        elif [ -z "$CLAUDE_PROJECTS" ]; then echo "  NOT READY  cannot tell where $SESSION_USER's Claude Code writes its transcripts (W1_CLAUDE_PROJECTS)"; rc=1
        else echo "  ready      sessions run as $SESSION_USER; sockets in $API_RT/sidecar; transcripts under $CLAUDE_PROJECTS"; fi
    fi
    for a in $PAIR; do
        k="$IDENT/$a.key"
        if [ ! -f "$k" ] && [ "$MINT" = 1 ] && [ ! -e "$ETC/keys/$a.pub" ]; then
            echo "  ready      $a: no key and no register entry yet; the key is minted at provisioning (first use of this agent id)"; continue
        fi
        if [ ! -f "$k" ]; then echo "  NOT READY  $a: key file $k is missing (W1 never mints a key; a key is never re-minted beside a register entry)"; rc=1; continue; fi
        p=$(pubkey "$k")
        [ ${#p} -eq 64 ] || { echo "  NOT READY  $a: cannot read the public key of $k"; rc=1; continue; }
        reg="$ETC/keys/$a.pub"
        if [ -f "$reg" ] && [ "$(tr -d '[:space:]' < "$reg")" != "$p" ]; then
            echo "  NOT READY  $a: $reg holds a different key than $k (a key change needs its own named runme action)"; rc=1
        else
            echo "  ready      $a: key ${p:0:16}…${reg:+ (register $([ -f "$reg" ] && echo matches || echo to be written))}"
        fi
    done
    return $rc
}

write_if_changed() {  # <path> <mode> <content> <label>
    # Byte-for-byte (cmp), never $(cat …): command substitution strips trailing
    # newlines, so a file ending in one would never compare equal.
    local path="$1" mode="$2" content="$3" label="$4" tmp
    if [ -f "$path" ] && cmp -s <(printf '%s' "$content") "$path"; then skip "$label unchanged: $path"; return 0; fi
    tmp="$path.tmp.$$"
    printf '%s' "$content" > "$tmp" && chmod "$mode" "$tmp" && mv -f "$tmp" "$path" || { bad "$label: cannot write $path"; return 1; }
    cmp -s <(printf '%s' "$content") "$path" && ok "$label written and verified: $path" || bad "$label: $path does not read back"
}

apply() {
    local a k p reg inst hid peer
    declare -A PUB INST
    check >/dev/null || { echo "  FAILED  not ready; run the check:"; check; FAILED=$((FAILED + 1)); return; }
    hid=$(hub_id)
    install -d -m 0755 "$ETC" "$ETC/keys" "$ETC/instances" || { bad "cannot create $ETC"; return; }
    install -d -m 0755 "$VARLIB" || { bad "cannot create $VARLIB"; return; }
    if [ "$API_RT" != "$HUB_RT" ]; then install -d -m 0755 "$API_RT" || { bad "cannot create $API_RT"; return; }; fi
    if [ -n "$SESSION_USER" ] && [ -n "$SESSION_WORK" ]; then
        # the sessions' working directory: the account's own; its parent stays root's (the canary writes its
        # settings files there)
        if install -d -m 0755 "$SESSION_WORK" && install -d -m 0700 -o "$SESSION_USER" "$SESSION_WORK/session" \
           && [ "$(stat -c %U "$SESSION_WORK/session" 2>/dev/null)" = "$SESSION_USER" ]; then
            skip "session directory $SESSION_WORK/session belongs to $SESSION_USER"
        else bad "cannot create $SESSION_WORK/session for $SESSION_USER"; return; fi
    fi
    local stamp="${W1_STAMP:-w1-$(date -u +%Y%m%d)}"
    # 1-3: register, instance, store + marker
    for a in $PAIR; do
        k="$IDENT/$a.key"; reg="$ETC/keys/$a.pub"
        if [ "$MINT" = 1 ] && [ ! -f "$k" ] && [ ! -e "$reg" ]; then
            # D-3: first provisioning of this agent id. The resolver creates the key on first use.
            install -d -m 0700 "$IDENT" && TERMLINK_IDENTITY_FILE="$k" "$BIN" identity show --resolve --json >/dev/null 2>&1
            p=""; [ -f "$k" ] && chmod 600 "$k" && p=$(pubkey "$k")
            if [ ${#p} -eq 64 ]; then ok "$a: key minted (first provisioning of this agent id): $k"
            else bad "$a: could not mint a key at $k"; continue; fi
        fi
        p=$(pubkey "$k"); PUB[$a]="$p"
        if [ -f "$reg" ]; then
            [ "$(tr -d '[:space:]' < "$reg")" = "$p" ] && skip "$a: key register matches" || { bad "$a: $reg differs from $k; not changed"; continue; }
        else
            write_if_changed "$reg" 0644 "$p" "$a key register"
        fi
        inst="$ETC/instances/$a"
        if [ -s "$inst" ]; then skip "$a: instance id kept ($(cat "$inst"))"
        else write_if_changed "$inst" 0644 "$a.$stamp" "$a instance id"; fi
        INST[$a]="$(cat "$inst" 2>/dev/null)"
        install -d -m 0700 "$VARLIB/$a" || bad "$a: cannot create $VARLIB/$a"
        write_if_changed "$VARLIB/$a/.termlink-sidecar-root" 0644 "$MAGIC
" "$a production marker"
    done
    [ "$FAILED" = 0 ] || return
    # 4-5: config and settings, each needs the partner's key and instance
    for a in $PAIR; do
        local roster="" peers="" sep=""
        for peer in $PAIR; do
            [ "$peer" = "$a" ] && continue
            # T-3823 (T-3704 r3): a named entry binds the partner's key to its agent name (the receiver refuses a
            # post signed by that key that claims another name)
            roster="$roster$sep\"$peer=${PUB[$peer]}\""; peers="$peers$sep\"$peer\": \"${INST[$peer]}\""; sep=", "
        done
        local x xsep=""; [ -n "$peers" ] && xsep=", "
        for x in $BOOK_EXTRA; do peers="$peers$xsep\"${x%%=*}\": \"${x#*=}\""; xsep=", "; done
        local cfg main="${W1_MAIN:-}"
        [ -n "$main" ] || main=$(python3 -c 'import json,sys; print((json.load(open(sys.argv[1])).get("book") or {}).get("main") or "")' "$ETC/$a.json" 2>/dev/null)
        [ -n "$main" ] || main="$MAIN_DEFAULT"
        # T-3713 (P-31): the encryption key register, once runme action 35 has provisioned it, is part of the config;
        # rebuilding the config without it would start the sidecar with encryption "not provisioned".
        local encreg=""
        [ -e "$ETC/keys/$a.x25519.pub" ] && encreg="$ETC/keys/$a.x25519.pub"
        cfg=$(python3 - "$a" "${INST[$a]}" "$HUB_RT/hub.sock" "$hid" "$IDENT/$a.key" "$VARLIB/$a/outbox.sqlite" "$ETC/keys/$a.pub" "$main" "[$roster]" "{$peers}" "$encreg" "$SESSION_USER" "$CLAUDE_PROJECTS" <<'EOF'
import json, sys
a, inst, sock, hid, key, queue, reg, main, roster, peers, encreg, session_user, claude_projects = sys.argv[1:14]
cfg = {
    "agent": a, "instance": inst,
    "hub": {"type": "unix", "path": sock}, "hub_id": hid,
    "key_file": key, "roster": json.loads(roster), "queue_path": queue,
    "key_register": reg,
    "book": {"peers": json.loads(peers), "main": main},
}
if encreg:
    cfg["enc_key_register"] = encreg
if session_user:
    # T-3361: the sidecar hands its send and status sockets to this account and reads its transcripts
    cfg["session_user"] = session_user
    cfg["claude_projects"] = claude_projects
print(json.dumps(cfg, indent=2, sort_keys=True))
EOF
)
        [ -n "$cfg" ] || { bad "$a: cannot build the config"; continue; }
        # T-3823: a running sidecar reads its config at start; a changed config takes effect only after a restart
        if [ -f "$ETC/$a.json" ] && ! cmp -s <(printf '%s' "$cfg") "$ETC/$a.json"; then CFG_CHANGED="$CFG_CHANGED $a"; fi
        write_if_changed "$ETC/$a.json" 0644 "$cfg" "$a sidecar config"
        write_if_changed "$ETC/$PROJECT--$a.env" 0644 "# Written by scripts/arc011-w1-provision.sh (T-3438, arc-011 W1)
PROJECT_DIR=$PDIR
AGENT=$a
SIDECAR_CONFIG=$ETC/$a.json
SIDECAR_BIN=$BIN
TERMLINK_SIDECAR_STORE=$VARLIB/$a
TERMLINK_RUNTIME_DIR=$API_RT
HOME=$SHOME
TERMLINK_MAIN_PROJECT=$PROJECT
" "$a settings"
    done
    # 6: admin-socket list (the fleet kill switch and the alerts read it)
    local list="" ; for a in $PAIR; do list="$list$API_RT/sidecar/$a.admin.sock
"; done
    write_if_changed "$ADMIN_LIST" 0644 "$list" "admin-socket list"
    # 7: the project setting (P7-3 B)
    local y="$PDIR/.framework.yaml"
    if [ "$FOREIGN" = 1 ]; then skip "SIDECAR_KEEP_RUNNING is the project's own setting (checked on, not written)"
    elif grep -qE '^SIDECAR_KEEP_RUNNING:[[:space:]]*(on|true|yes|1)[[:space:]]*$' "$y" 2>/dev/null; then skip "SIDECAR_KEEP_RUNNING already on in $y"
    elif grep -q '^SIDECAR_KEEP_RUNNING:' "$y" 2>/dev/null; then
        sed -i 's/^SIDECAR_KEEP_RUNNING:.*/SIDECAR_KEEP_RUNNING: on/' "$y" && grep -q '^SIDECAR_KEEP_RUNNING: on$' "$y" && ok "SIDECAR_KEEP_RUNNING set on in $y" || bad "cannot set SIDECAR_KEEP_RUNNING in $y"
    else
        printf '\n# arc-011 OQ-f D+ / P7-3: keep this project'"'"'s sidecars running under supervision\nSIDECAR_KEEP_RUNNING: on\n' >> "$y" && grep -q '^SIDECAR_KEEP_RUNNING: on$' "$y" && ok "SIDECAR_KEEP_RUNNING added (on) to $y" || bad "cannot add SIDECAR_KEEP_RUNNING to $y"
    fi
    [ "$FAILED" = 0 ] || return
    # 8-9: start and verify
    for a in $PAIR; do
        case " $CFG_CHANGED " in
          *" $a "*)
            # stop (marker first) then start below: the sidecar re-reads the changed config
            if env ${W1_SUPERVISE_ENV:-} bash "$SUPERVISE" stop "$PROJECT--$a" >/tmp/.w1-stop-"$a".log 2>&1; then
                ok "$a: config changed, sidecar stopped to load it"
            else
                bad "$a: config changed but the sidecar could not be stopped (see /tmp/.w1-stop-$a.log)"; continue
            fi ;;
        esac
        if env ${W1_SUPERVISE_ENV:-} bash "$SUPERVISE" start "$PROJECT--$a" >/tmp/.w1-start-"$a".log 2>&1; then :; else
            bad "$a: sidecar did not start (see /tmp/.w1-start-$a.log)"; continue
        fi
        local hb="$VARLIB/$a/sidecar/$a/heartbeat.json" i good=0
        for ((i = 0; i < WAIT; i++)); do
            if [ -r "$hb" ] && python3 - "$hb" "$EXPECT_SUP" <<'EOF'
import json, sys, time
h = json.load(open(sys.argv[1]))
sys.exit(0 if time.time() * 1000 - h["ts_ms"] < 120000 and h["supervisor"] == sys.argv[2] and h["keep_running"] == "on" and not h["stale"] else 1)
EOF
            then good=1; break; fi
            sleep 1
        done
        [ "$good" = 1 ] || { bad "$a: no fresh heartbeat under supervisor $EXPECT_SUP within ${WAIT}s ($hb)"; continue; }
        local st
        st=$(status_of "$a")
        if in_production "$st" "$a"; then
            ok "$a: running in production mode under $EXPECT_SUP, heartbeat fresh, instance ${INST[$a]}"
        else
            bad "$a: status does not answer in production mode (got: ${st:0:160})"; continue
        fi
        [ "$FOREIGN" = 1 ] || continue
        # One reader per inbox (R-49): the sidecar checks its inbox's consumer list every 30 s.
        local line="" w=0
        while :; do
            line=$(status_of "$a" | python3 -c 'import json,sys
try: print(((json.load(sys.stdin).get("consumers") or {}).get("consumers")) or "")
except Exception: print("")' 2>/dev/null)
            case "$line" in "one (proven)"|"inbox consumed by"*|"no reader in the window") break ;; esac
            [ "$w" -ge "$CONS_WAIT" ] && break
            sleep 5; w=$((w + 5))
        done
        case "$line" in
            "one (proven)") ok "$a: inbox has one reader (itself, proven)" ;;
            "inbox consumed by"*) bad "$a: $line (a second reader on its inbox)" ;;
            # A new agent id has no inbox on the hub until its first message: the hub then lists no reader at
            # all, this sidecar included. That is "no second reader"; "one (proven)" is asserted at the probe.
            "no reader in the window") ok "$a: no reader on its inbox yet (no mail has arrived; no second reader)" ;;
            *) bad "$a: the inbox's reader list is not known after ${CONS_WAIT}s (got: '${line}')" ;;
        esac
        local sw on=""
        for sw in forward-on election-on ladder-on; do [ -e "$VARLIB/$a/sidecar/$a/$sw" ] && on="$on $sw"; done
        if [ -z "$on" ]; then ok "$a: switches off (forwarding, election, ladder)"; else skip "$a: switched on by its operator:$on"; fi
    done
}

case "${1:-}" in
    --check) check; exit $? ;;
    --apply) apply; [ "$FAILED" = 0 ]; exit $? ;;
    --has-sidecar) has_sidecar; exit $? ;;
    *) sed -n '2,47p' "$0" | sed 's/^# \{0,1\}//'; exit 2 ;;
esac
