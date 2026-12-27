#!/usr/bin/env bash
# T-3052 — fixtures for runme.sh, the operator-action script.
# guard-layer-timeout: 1800  # 510 cases, each a full runme run: ~25 min on this host (T-3917; was 900 s for 137 cases, T-3571)
#
# The whole reason runme.sh exists is that a human running a command and assuming
# it worked is the silent-failure class this repo guards against everywhere else.
# So the script verifies itself — and that self-verification has to be proven,
# or it is just a longer assumption.
#
# Hermetic (PL-213): RUNME_CRON_DIR points every install at a scratch directory,
# so nothing here writes real host state.

set -uo pipefail
# T-3627: grep that reads ALL its input. Under pipefail, `producer | grep -q` returns 141 when grep
# matches and exits while the producer is still writing (L-387), which read as "no match" at random.
grep_all() { grep "$@" >/dev/null; }

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
# T-3850: a negative-control run points the suite at a mutated copy beside runme.sh (so PROJECT_ROOT is the
# same) and never edits the operator's script.
RUNME="${RUNME_FIXTURE_TARGET:-$REPO_ROOT/runme.sh}"

PASS=0; FAIL=0
ok()  { PASS=$((PASS+1)); printf '  \033[0;32mPASS\033[0m  %s\n' "$1"; }
bad() { FAIL=$((FAIL+1)); printf '  \033[0;31mFAIL\033[0m  %s\n' "$1"; [ $# -gt 1 ] && printf '        %s\n' "$2"; }

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

run() { RUNME_CRON_DIR="$TMP/cron" bash "$RUNME" "$@" 2>&1; }

mkdir -p "$TMP/cron"

# T-3884: every run posts a start and a finish notice; the fake records them (FAKE_NOTICE_FAIL=1 refuses,
# FAKE_NOTICE_HANG=1 hangs past RUNME_NOTICE_TIMEOUT_S).
cat > "$TMP/notice" <<EOS
#!/usr/bin/env bash
[ "\${FAKE_NOTICE_HANG:-}" = 1 ] && sleep 30
printf '%s\n' "\$*" >> "$TMP/notices.log"
[ "\${FAKE_NOTICE_FAIL:-}" = 1 ] && exit 1
exit 0
EOS
chmod +x "$TMP/notice"
export RUNME_NOTICE_CMD="$TMP/notice" RUNME_NOTICE_TIMEOUT_S=2
# T-3887: the fleet hold list; empty by default, a case writes held-hub into it.
printf '# fixture hold list\n' > "$TMP/fleet-hold.list"
export RUNME_FLEET_HOLD_FILE="$TMP/fleet-hold.list"

# T-3311 (action 21): fake `fleet governor-status --json`. $FAKE_SWEEP_FILE holds the
# hub's interval; default 3600 = already on, so every other case skips action 21
# without touching a real hub.
export FAKE_SWEEP_FILE="$TMP/sweep.interval" RUNME_SWEEP_GOV="$TMP/fake-gov"
echo 3600 > "$FAKE_SWEEP_FILE"
cat > "$TMP/fake-gov" <<'EOS'
#!/usr/bin/env bash
printf '{"hubs":[{"name":"%s","retention_sweep_interval_secs":%s}]}\n' "${RUNME_SWEEP_HUB:-ring20-management}" "$(cat "$FAKE_SWEEP_FILE")"
EOS
chmod +x "$TMP/fake-gov"

# T-3477 (action 22): ring20's deep-inception pack. A scratch git repo whose .gitignore covers
# work/*, a fake pack (two files + SHA256SUMS), and a default state of "already imported, drop
# gone" so every other case skips action 22 without touching /var/tmp or the real repo.
PACK_REPO="$TMP/packrepo"; mkdir -p "$PACK_REPO/work" "$TMP/packsrc/pack"
git -C "$PACK_REPO" init -q 2>/dev/null; printf 'work/*\n' > "$PACK_REPO/.gitignore"
printf 'plan\n' > "$TMP/packsrc/pack/plan.md"; printf 'chain: v2\n' > "$TMP/packsrc/pack/role-chain.yaml"
# Shaped like ring20's real pack: SHA256SUMS lists itself first, hashed while still empty.
( cd "$TMP/packsrc/pack" && : > SHA256SUMS && sha256sum ./SHA256SUMS ./plan.md ./role-chain.yaml > SHA256SUMS.new && mv SHA256SUMS.new SHA256SUMS && echo >> SHA256SUMS )
tar -czf "$TMP/pack-good.tgz" -C "$TMP/packsrc" pack
export RUNME_PACK_GITROOT="$PACK_REPO" RUNME_PACK_DEST="$PACK_REPO/work/pack" RUNME_PACK_SRC="$TMP/pack-drop.tgz"
export RUNME_PACK_SHA="$(sha256sum "$TMP/pack-good.tgz" | cut -d' ' -f1)"
mkdir -p "$RUNME_PACK_DEST" && tar -xzf "$TMP/pack-good.tgz" -C "$RUNME_PACK_DEST" && chmod -R go-rwx "$RUNME_PACK_DEST"

# T-2988 (action 9): stateful fake termlink for health:ring20-fedprobe. State is
# "<kind> <value> <count>" in $FAKE_FEDPROBE_STATE; default = already bounded, so
# every other case below skips action 9 without touching a real hub.
export FAKE_FEDPROBE_STATE="$TMP/fedprobe.state"
echo "latest_per_cv_key 0 1" > "$FAKE_FEDPROBE_STATE"
cat > "$TMP/fake-tl-fedprobe" <<'EOS'
#!/usr/bin/env bash
read -r kind value count < "$FAKE_FEDPROBE_STATE"
case "$1 $2" in
  "channel info")
    [ -n "${FAKE_FEDPROBE_MISSING:-}" ] && { echo "unknown topic" >&2; exit 1; }
    printf '{"topic":"%s","count":%s,"retention":{"kind":"%s","value":%s}}\n' "$3" "$count" "$kind" "$value" ;;
  "channel set-retention")
    spec="$5"
    if [ "$spec" = "latest-per-cv-key" ]; then echo "latest_per_cv_key 0 $count" > "$FAKE_FEDPROBE_STATE"
    else echo "${spec%%:*} ${spec#*:} $count" > "$FAKE_FEDPROBE_STATE"; fi ;;
  "channel sweep")
    [ -n "${FAKE_FEDPROBE_NOSWEEP:-}" ] && exit 0
    [ "$kind" = "messages" ] && [ "$count" -gt "$value" ] && count=$value
    [ "$kind" = "latest_per_cv_key" ] && count=1   # one probe source, every record tagged
    echo "$kind $value $count" > "$FAKE_FEDPROBE_STATE" ;;
esac
EOS
chmod +x "$TMP/fake-tl-fedprobe"
export RUNME_FEDPROBE_TL="$TMP/fake-tl-fedprobe"

# T-3443 (action 18): stateful fake termlink for one project inbox. State is
# "<kind> <value> <count> <newest offset> <min receipt|none>" in $FAKE_INBOX_STATE;
# default = already capped, so every other case skips action 18 without a real hub.
export FAKE_INBOX_STATE="$TMP/inbox.state"
echo "messages 1000 1000 4999 4999" > "$FAKE_INBOX_STATE"
echo 4999 > "$TMP/inbox.marker"
cat > "$TMP/fake-tl-inbox" <<'EOS'
#!/usr/bin/env bash
read -r kind value count newest minr < "$FAKE_INBOX_STATE"
case "$1 $2" in
  "channel info")
    [ -n "${FAKE_INBOX_MISSING:-}" ] && { echo "unknown topic" >&2; exit 1; }
    if [ "$minr" = none ]; then rc='[]'; else rc="[{\"sender_id\":\"a\",\"up_to\":$minr}]"; fi
    [ "$value" = 0 ] && v=null || v=$value
    printf '{"topic":"%s","count":%s,"retention":{"kind":"%s","value":%s},"receipts":%s}\n' "$3" "$count" "$kind" "$v" "$rc" ;;
  "channel subscribe")
    printf '{"msg_type":"note","offset":%s}\n' "$newest" ;;
  "channel set-retention")
    spec="$5"; echo "${spec%%:*} ${spec#*:} $count $newest $minr" > "$FAKE_INBOX_STATE" ;;
  "channel sweep")
    [ -n "${FAKE_INBOX_NOSWEEP:-}" ] && exit 0
    [ "$kind" = "messages" ] && [ "$count" -gt "$value" ] && count=$value
    echo "$kind $value $count $newest $minr" > "$FAKE_INBOX_STATE" ;;
esac
EOS
chmod +x "$TMP/fake-tl-inbox"
export RUNME_INBOX_TL="$TMP/fake-tl-inbox"
export RUNME_INBOX_TOPICS="inbox:t/010|$TMP/inbox.marker"

# T-3426 (action 19): fake W1 kill-switch drill; default = already passed (marker present).
cat > "$TMP/fake-drill" <<'EOS'
#!/usr/bin/env bash
echo "drill ran" >> "$FAKE_DRILL_RAN"; echo "W1 kill-switch drill: 8 passed, 0 failed (probe m1)"; exit "${FAKE_DRILL_RC:-0}"
EOS
chmod +x "$TMP/fake-drill"
export FAKE_DRILL_RAN="$TMP/drill.ran"
export RUNME_W1_DRILL="$TMP/fake-drill"
export RUNME_W1_DRILL_DONE="$TMP/drill.passed"
echo "2026-10-16T00:00:00Z earlier pass" > "$RUNME_W1_DRILL_DONE"

# T-3440 5c (action 20): scratch arc dir + scratch spec dir + a fake attach that
# writes a valid scoring block (unless FAKE_ATTACH_LIE is set). Default state:
# all three drivers already carry a spec, so every other case skips the action.
export RUNME_ARCS_DIR="$TMP/arcs" RUNME_DRIVER_SPECS="$TMP/specs" RUNME_ARC_ATTACH="$TMP/fake-attach"
mkdir -p "$RUNME_ARCS_DIR" "$RUNME_DRIVER_SPECS"
for d in AS_COORDINATION_TRUTH AS_FAILURE_OBSERVABILITY AS_RESOURCE_FOOTPRINT AS_DELIVERY_TRUTH AS_FAILURE_SURFACED AS_OPERATOR_SIMPLICITY; do
    printf 'kind: signals\nlevels:\n  3: {keywords: [x]}\n' > "$RUNME_DRIVER_SPECS/$d.yaml"
done
arcs_specced() {  # write both scratch arcs with (1) or without (0) scoring blocks
    local arc drivers d
    for arc in arc-substrate-fitness arc-011; do
        case $arc in
            arc-011) drivers="AS_DELIVERY_TRUTH AS_FAILURE_SURFACED AS_OPERATOR_SIMPLICITY" ;;
            *)       drivers="AS_COORDINATION_TRUTH AS_FAILURE_OBSERVABILITY AS_RESOURCE_FOOTPRINT" ;;
        esac
        { echo "id: $arc"; echo "scoped_drivers:"
          for d in $drivers; do
              echo "  - name: $d"; echo "    weight: 4"
              [ "$1" = 1 ] && echo "    scoring: {kind: signals, levels: {3: {keywords: [x]}}}"
          done; } > "$RUNME_ARCS_DIR/$arc.yaml"
    done
}
arcs_specced 1
cat > "$TMP/fake-attach" <<'EOS'
#!/usr/bin/env bash
[ -n "${FAKE_ATTACH_LIE:-}" ] && exit 0
python3 - "$RUNME_ARCS_DIR/$1.yaml" "$2" <<'PY'
import sys, yaml
d = yaml.safe_load(open(sys.argv[1]))
for s in d["scoped_drivers"]:
    if s["name"] == sys.argv[2]:
        s["scoring"] = {"kind": "signals", "levels": {3: {"keywords": ["x"]}}}
yaml.safe_dump(d, open(sys.argv[1], "w"))
PY
EOS
chmod +x "$TMP/fake-attach"

# T-3325 (action 10): stateful fake stale-sidecar detector. State file holds the
# detector's JSON; default = nothing stale, so every other case skips the action.
# The fake supervisor flips stale -> current unless FAKE_SIDECAR_NOFIX is set. The
# fake kill only records pids, so no real process is ever signalled.
export FAKE_SIDECAR_STATE="$TMP/sidecar.state" FAKE_SIDECAR_KILLED="$TMP/sidecar.killed"
echo '{"stale_count":0,"current_count":3,"stale":[]}' > "$FAKE_SIDECAR_STATE"
printf '#!/usr/bin/env bash\ncat "$FAKE_SIDECAR_STATE"\n' > "$TMP/fake-sidecar-detect"
printf '#!/usr/bin/env bash\necho "$1" >> "$FAKE_SIDECAR_KILLED"\n' > "$TMP/fake-sidecar-kill"
printf '#!/usr/bin/env bash\n[ -n "${FAKE_SIDECAR_NOFIX:-}" ] && exit 0\necho %s > "$FAKE_SIDECAR_STATE"\n' \
    "'{\"stale_count\":0,\"current_count\":2,\"stale\":[]}'" > "$TMP/fake-sidecar-supervisor"
chmod +x "$TMP/fake-sidecar-detect" "$TMP/fake-sidecar-kill" "$TMP/fake-sidecar-supervisor"
export RUNME_SIDECAR_DETECT="$TMP/fake-sidecar-detect" RUNME_SIDECAR_KILL="$TMP/fake-sidecar-kill" \
       RUNME_SIDECAR_SUPERVISOR="$TMP/fake-sidecar-supervisor"

# T-3272: the closure action goes through RUNME_TASKS_DIR + RUNME_FW. Exported for
# EVERY invocation below (including the --decide cases, which do a real run) so no
# fixture can ever close a real task.
CLOSE_IDS="T-3132 T-3128 T-3130"
mkdir -p "$TMP/tasks/active" "$TMP/tasks/completed"
for id in $CLOSE_IDS; do printf -- '---\nid: %s\nstatus: started-work\n---\n' "$id" > "$TMP/tasks/active/$id-fixture.md"; done
# T-3275: T-3132 and T-3130 were `captured` on the real tree and the operator's
# first run failed on them. Model that state for one of them.
sed -i 's/^status: .*/status: captured/' "$TMP/tasks/active/T-3132-fixture.md"
cat > "$TMP/fake-fw" <<'EOF'
#!/usr/bin/env bash
# fake `fw task update <id> --status <s> [...]` enforcing the REAL transition rule:
# captured -> work-completed is refused ("Invalid transition"), as fw does.
[ -n "${FAKE_FW_CALLS:-}" ] && echo "$*" >> "$FAKE_FW_CALLS"   # T-4074: which bypass a close passed
[ "$1 $2" = "task review" ] && exit 0      # T-3285: review marker step (a no-op here)
if [ "$1" = "watchtower" ]; then            # T-3568 (action 11c): stale iff the marker file exists
    case "$2" in
        current) [ -e "$TMP_WT_STALE" ] && exit 1; exit 0 ;;
        restart) [ -n "${FAKE_WT_RESTART_NOOP:-}" ] || rm -f "$TMP_WT_STALE"; exit 0 ;;
        status)  exit 0 ;;
    esac
    exit 9
fi
if [ "$1 $2" = "cron install" ]; then       # T-3336: writes ONLY the fixture's audit cron file
    [ -n "${FAKE_CRON_NOINSTALL:-}" ] && exit 0
    # T-3554: like the real verb, deploy the registry source verbatim (action 11b case).
    if [ -n "${FAKE_CRON_COPY_SRC:-}" ]; then cp "$RUNME_AUDIT_CRON_SRC" "$RUNME_AUDIT_CRON_FILE"; exit 0; fi
    echo '20 * * * * root cd "/x" && "/x/fw" index reindex' >> "$RUNME_AUDIT_CRON_FILE"
    echo '3,8 * * * * root cd "/x" && "/x/fw" sidecar sweep' >> "$RUNME_AUDIT_CRON_FILE"; exit 0
fi
if [ "$1 $2" = "inception decide" ]; then   # T-3285: record like fw does, on disk
    f=$(ls "$RUNME_TASKS_DIR"/active/"$3"-*.md 2>/dev/null | head -1); [ -n "$f" ] || exit 1
    printf '\n## Decision\n\n**Decision**: %s\n' "$(printf '%s' "$4" | tr '[:lower:]' '[:upper:]')" >> "$f"; exit 0
fi
if [ "$1 $2" = "inception sweep" ]; then    # T-3909: close like fw does, on disk
    f=$(ls "$RUNME_TASKS_DIR"/active/"$3"-*.md 2>/dev/null | head -1); [ -n "$f" ] || exit 1
    sed -i "s/^status: .*/status: work-completed/" "$f"; mv "$f" "$RUNME_TASKS_DIR/completed/"; exit 0
fi
[ "$1 $2" = "task update" ] || exit 9
id="$3"; new="$5"
f=$(ls "$RUNME_TASKS_DIR"/active/"$id"-*.md 2>/dev/null | head -1)
[ -n "$f" ] || exit 1
if [ "$4" = "--owner" ]; then   # T-3592: hand-back; FAKE_HANDBACK_REFUSE=1 claims success, changes nothing
    [ "${FAKE_HANDBACK_REFUSE:-0}" = 1 ] && exit 0
    sed -i "s/^owner: .*/owner: $5/" "$f"; exit 0
fi
cur=$(sed -n 's/^status: //p' "$f")
if [ "$cur" = "captured" ] && [ "$new" = "work-completed" ]; then
    echo "ERROR: Invalid transition 'captured' → 'work-completed'"; exit 1
fi
sed -i "s/^status: .*/status: $new/" "$f"
# FAKE_PARTIAL=1: fw's partial-complete landing (work-completed, kept in active/ for Human ACs).
[ "$new" = "work-completed" ] && [ "${FAKE_PARTIAL:-0}" != 1 ] && mv "$f" "$RUNME_TASKS_DIR/completed/"
exit 0
EOF
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMP/noop-fw"   # claims success, moves nothing
chmod +x "$TMP/fake-fw" "$TMP/noop-fw"
export RUNME_TASKS_DIR="$TMP/tasks" RUNME_FW="$TMP/fake-fw"
export TMP_WT_STALE="$TMP/watchtower-stale"   # T-3568: absent = Watchtower current, so other cases skip 11c
# T-3336 (action 11) + T-3370 (action 13): default = reindex AND sidecar sweep already
# scheduled, so every other case skips both.
export RUNME_AUDIT_CRON_FILE="$TMP/agentic-audit-termlink"
# T-3554 (action 11b): default source = the installed file itself, so every other case skips it.
export RUNME_AUDIT_CRON_SRC="$RUNME_AUDIT_CRON_FILE"
cron_both() { printf '%s\n' '20 * * * * root cd "/x" && "/x/fw" index reindex' '3,8 * * * * root cd "/x" && "/x/fw" sidecar sweep' > "$RUNME_AUDIT_CRON_FILE"; }
cron_both
# T-3351 (action 14): temp tick ledger + a fake human_ac_ticks.py that appends an
# operator-ack row (or nothing, under FAKE_TICK_NOWRITE=1). Default = T-3349 already
# recorded, so every other case skips the action. The real ledger is never touched.
export RUNME_HUMAN_TICKS_LEDGER="$TMP/human-ac-ticks.jsonl" RUNME_HUMAN_TICKS_PY="$TMP/fake-ticks.py"
cat > "$RUNME_HUMAN_TICKS_PY" <<'EOF'
import json, os, sys
if os.environ.get("FAKE_TICK_NOWRITE") == "1":
    sys.exit(0)
task = sys.argv[2]
with open(os.environ["RUNME_HUMAN_TICKS_LEDGER"], "a") as f:
    f.write(json.dumps({"task": task, "via": "operator-ack", "by": "fixture"}, sort_keys=True) + "\n")
EOF
ticks_recorded() { : > "$RUNME_HUMAN_TICKS_LEDGER"; for t in T-3349 T-3351 T-3388; do echo "{\"by\": \"fixture\", \"task\": \"$t\", \"via\": \"operator-ack\"}" >> "$RUNME_HUMAN_TICKS_LEDGER"; done; }   # every tick runme lists (T-3393)
ticks_recorded
# T-3416 (action 15): fake testdev claude + fake installer. FAKE_CLAUDE_NEW is the
# version the installer leaves (empty = installs nothing). Default = current version
# already installed, so every other case skips the action. No real user, download or
# binary is touched.
export RUNME_TESTDEV_CLAUDE="$TMP/testdev-claude" RUNME_TESTDEV_INSTALL="bash $TMP/fake-claude-install"
fake_claude() { printf '#!/usr/bin/env bash\necho "%s (Claude Code)"\n' "$1" > "$RUNME_TESTDEV_CLAUDE"; chmod +x "$RUNME_TESTDEV_CLAUDE"; }
cat > "$TMP/fake-claude-install" <<'EOF'
#!/usr/bin/env bash
[ -n "${FAKE_CLAUDE_NEW:-}" ] || exit 0
printf '#!/usr/bin/env bash\necho "%s (Claude Code)"\n' "$FAKE_CLAUDE_NEW" > "$RUNME_TESTDEV_CLAUDE"; chmod +x "$RUNME_TESTDEV_CLAUDE"
EOF
fake_claude 2.1.296
# T-3421 (action 16): a fake router and one fake claude-fw on PATH. Default = that path
# already IS the router, so every other case skips the action once. No real PATH file.
export RUNME_CLAUDE_FW_ROUTER="$TMP/claude-fw-router" RUNME_CLAUDE_FW_TARGETS="$TMP/cfw-a" RUNME_CLAUDE_FW_BACKUP_DIR="$TMP/cfw-backups"
printf '#!/bin/bash\n# claude-fw-router (fixture)\nexec true "$@"\n' > "$RUNME_CLAUDE_FW_ROUTER"; chmod 755 "$RUNME_CLAUDE_FW_ROUTER"
cfw_router() { cp "$RUNME_CLAUDE_FW_ROUTER" "$1"; chmod 755 "$1"; }
cfw_old()    { printf '#!/bin/bash\n# old fixed copy of claude-fw\nexit 0\n' > "$1"; chmod 755 "$1"; }
cfw_router "$TMP/cfw-a"
# T-3343 (action 12): fake stray hub. Default = no pidfile in the stray dir, so every
# other case skips the action. The fake termlink records a stop and then answers
# status with the canonical pid; the fake liveness reads a state file; no real
# process or hub is ever touched.
mkdir -p "$TMP/stray" "$TMP/canon" "$TMP/proc/4242" "$TMP/guardbin"
echo 906 > "$TMP/canon/hub.pid"
printf 'termlink\0hub\0start\0' > "$TMP/proc/4242/cmdline"
export FAKE_STRAY_STATE="$TMP/stray.state"; echo alive > "$FAKE_STRAY_STATE"
cat > "$TMP/fake-stray-tl" <<'EOS'
#!/usr/bin/env bash
case "$1 $2" in
  "hub start") [ -n "${FAKE_STRAY_NOGUARD:-}" ] || echo "      --allow-second-hub" ;;
  "hub stop") [ -n "${FAKE_STRAY_NOSTOP:-}" ] || echo dead > "$FAKE_STRAY_STATE" ;;
  "hub status") if grep -q dead "$FAKE_STRAY_STATE"; then echo '{"pid":906}'; else echo '{"pid":4242}'; fi ;;
esac
EOS
printf '#!/usr/bin/env bash\ngrep -q alive "$FAKE_STRAY_STATE"\n' > "$TMP/fake-stray-alive"
cp "$TMP/fake-stray-tl" "$TMP/guardbin/termlink"
chmod +x "$TMP/fake-stray-tl" "$TMP/fake-stray-alive" "$TMP/guardbin/termlink"
echo "rescued" > "$TMP/rescue-report.md"
export RUNME_STRAY_HUB_DIR="$TMP/stray" RUNME_CANON_HUB_DIR="$TMP/canon" RUNME_STRAY_TL="$TMP/fake-stray-tl" \
       RUNME_STRAY_ALIVE="$TMP/fake-stray-alive" RUNME_STRAY_PROC_ROOT="$TMP/proc" \
       RUNME_STRAY_GUARD_BINS="$TMP/guardbin/termlink" RUNME_STRAY_RESCUE_REPORT="$TMP/rescue-report.md"
# T-3276: the real runme.sh carries no pending closures or decisions once they are
# done, so the fixtures feed the machinery through its test seams instead.
export RUNME_TEST_CLOSES="T-3132|fixture approved closure
T-3128|fixture approved closure
T-3130|fixture approved closure"
export RUNME_TEST_DECISIONS="T-9055"
# T-3285: approved inception decisions go through their own seam (SET replaces the real list).
printf -- '---\nid: T-9284\nworkflow_type: inception\n---\n' > "$TMP/tasks/active/T-9284-fixture.md"
export RUNME_TEST_APPROVED_DECISIONS="T-9284|go|fixture approved decision"
export RUNME_TEST_FINISH_DECIDED=""   # T-3909: action 3b is off unless a case sets it (never the real list)
# T-3592 action 2b: hand-backs go through their own seam (SET replaces the real list).
# Default = empty, so ordinary cases run no hand-back and never touch a real task.
export RUNME_TEST_HANDBACKS=""
# T-3944 action 2d: GO build links go through their own seam; default empty (never the real list).
export RUNME_TEST_GO_LINKS=""
# T-3287: the termlink install action must NEVER build or touch ~/.cargo/bin in a
# fixture. A fake "built" binary that accepts --no-create (exit 3, writes nothing),
# and an "old" one that rejects it, as installed binaries would.
mkdir -p "$TMP/bin"
cat > "$TMP/tl-new" <<'EOS'
#!/usr/bin/env bash
[ "$1" = "--version" ] && { echo "termlink 9.9.9"; exit 0; }
case " $* " in *" --no-create "*) echo '{"ok":false,"error":"no_identity"}'; exit 3 ;; esac
# T-3366: `hub adopt-id` / `sidecar hub-id` behave like the fake hub binary when FAKE_TL_ADOPT=1,
# else like a binary that predates T-3366.
if [ "$1 $2" = "hub adopt-id" ] || [ "$1 $2" = "sidecar hub-id" ]; then
    [ "${FAKE_TL_ADOPT:-0}" = 1 ] && exec "$FAKE_HUB_BIN" "$@"
    echo "error: unrecognized subcommand '$2'" >&2; exit 2
fi
exit 0
EOS
cat > "$TMP/tl-old" <<'EOS'
#!/usr/bin/env bash
[ "$1" = "--version" ] && { echo "termlink 0.0.1"; exit 0; }
# T-3366: an old binary has neither verb; clap says so.
if [ "$1 $2" = "hub adopt-id" ] || [ "$1 $2" = "sidecar hub-id" ]; then echo "error: unrecognized subcommand '$2'" >&2; exit 2; fi
echo "error: unexpected argument '--no-create' found" >&2; exit 2
EOS
chmod +x "$TMP/tl-new" "$TMP/tl-old"
cp "$TMP/tl-old" "$TMP/bin/termlink"
# T-3299: fixture mode — runme ABORTS (exit 2) if any action reaches a REAL
# host default because its seam is missing, instead of touching the host.
export RUNME_FIXTURE=1
# T-3811 action 29: never the real apt or a real podman. The fake apt "installs" two fake
# binaries into $TMP/podman (FAKE_APT_MODE: ok | fail | nobin).
mkdir -p "$TMP/podman"
cat > "$TMP/podman/apt" <<'EOS'
#!/usr/bin/env bash
echo "$*" >> "$(dirname "$0")/apt-calls"
case "${FAKE_APT_MODE:-ok}" in
  fail) echo "E: Unable to locate package podman"; exit 100 ;;
  nobin) exit 0 ;;
esac
d="$(dirname "$0")"
printf '#!/bin/sh\necho "podman version 4.9.3"\n' > "$d/podman"; printf '#!/bin/sh\necho "pasta 0.0~git20240220"\n' > "$d/pasta"
chmod +x "$d/podman" "$d/pasta"
EOS
chmod +x "$TMP/podman/apt"
export RUNME_PODMAN_APT="$TMP/podman/apt" RUNME_PODMAN_BIN="$TMP/podman/podman" RUNME_PASTA_BIN="$TMP/podman/pasta"
# T-3618 action 25: a fake `crontab` over a scratch file (no ntfy lines by default,
# so ordinary runs skip; the action-25 cases at the end seed them).
CT="$TMP/crontab-root"
cat > "$TMP/crontab" <<EOS
#!/usr/bin/env bash
case "\$1" in
    -l) [ -e "$CT" ] || exit 1; [ -n "\${FAKE_CT_DRIFT:-}" ] && { cat "$CT"; echo "* * * * * injected"; exit 0; }; cat "$CT" ;;
    -)  [ -n "\${FAKE_CT_REFUSE:-}" ] && exit 1; cat > "$CT" ;;
    *)  cp "\$1" "$CT" ;;
esac
EOS
chmod +x "$TMP/crontab"
printf '0 6 * * * /opt/x/update.sh\n# other job\n' > "$CT"
export RUNME_CRONTAB="$TMP/crontab" RUNME_CRONTAB_BACKUP="$TMP/crontab.bak.T-476"
# T-3657 action 26: a fake fw answering `sidecar waiting --json` / `sidecar drop` over a
# scratch id file. Empty by default, so ordinary runs skip; the action-26 cases seed it.
# The fake refuses a drop under CLAUDECODE=1 without --i-am-human, exactly as the real one.
export FAKE_WAIT_IDS="$TMP/waiting.ids" FAKE_DROP_LOG="$TMP/drops.log"
: > "$FAKE_WAIT_IDS"
cat > "$TMP/fake-drop-fw" <<'EOS'
#!/usr/bin/env bash
[ "$1" = sidecar ] || exit 3
case "$2" in
  waiting) [ -n "${FAKE_WAIT_UNREADABLE:-}" ] && { echo "boom" >&2; exit 1; }
           python3 -c 'import json,sys; print(json.dumps({"items":[{"id":l.strip(),"side":"inbound"} for l in open(sys.argv[1]) if l.strip()]}))' "$FAKE_WAIT_IDS" ;;
  drop)    id="$3"; reason=""; human=0; shift 3
           while [ $# -gt 0 ]; do case "$1" in --reason) reason="$2"; shift ;; --i-am-human) human=1 ;; esac; shift; done
           if [ "${CLAUDECODE:-}" = 1 ] && [ "$human" = 0 ]; then echo "operator-only — refused under CLAUDECODE=1" >&2; exit 2; fi
           [ "$human" = 1 ] && echo "FORGED $id" >> "$FAKE_DROP_LOG"
           [ "${FAKE_DROP_REFUSE:-}" = "$id" ] && { echo "refused $id" >&2; exit 1; }
           printf '%s|%s\n' "$id" "$reason" >> "$FAKE_DROP_LOG"
           grep -vxF -- "$id" "$FAKE_WAIT_IDS" > "$FAKE_WAIT_IDS.n"; mv "$FAKE_WAIT_IDS.n" "$FAKE_WAIT_IDS" ;;
esac
EOS
chmod +x "$TMP/fake-drop-fw"
printf 'aaaa-1111\tT-3656: e2e residue: selftest conv x\nbbbb-2222\tT-3656: answered: reply "ok" posted 2026-10-06\ncccc-3333\tT-3656: answered: gone already\n' > "$TMP/drop-list.tsv"
export RUNME_DROP_FW="$TMP/fake-drop-fw" RUNME_DROP_LIST="$TMP/drop-list.tsv"
# T-3812 action 30: a fake human_ac_ticks.py answering `delegation list|widen` over a scratch
# state file. Default state = an active T-3800 widening, so ordinary runs skip. It refuses a
# widen under CLAUDECODE=1 as the real one does (T-5180), and logs every widen it accepts.
export FAKE_WIDEN_STATE="$TMP/widen.state" FAKE_WIDEN_LOG="$TMP/widen.log"
echo active > "$FAKE_WIDEN_STATE"
cat > "$TMP/fake_human_ac_ticks.py" <<'EOS'
# fake for runme action 30 (AEF T-5180 delegation widen)
import os, sys
a, st = sys.argv[1:], os.environ["FAKE_WIDEN_STATE"]
if a[:2] == ["delegation", "list"]:
    if open(st).read().strip() == "active":
        print("SD-0123abcd widening active class=act-in-the-world ruling=T-3800 expires=2027-02-15 arc=- "
              "tasks=T-1632,T-2258,T-3685 pattern='x' by=op text='y'")
    sys.exit(0)
if a[:2] == ["delegation", "widen"]:
    if os.environ.get("CLAUDECODE") == "1" or os.environ.get("AI_AGENT", "").strip():
        print("REFUSED: under agent control"); sys.exit(2)
    open(os.environ["FAKE_WIDEN_LOG"], "a").write("\x1f".join(a) + "\n")
    mode = os.environ.get("FAKE_WIDEN_MODE", "")
    if mode == "refuse":
        print("ValueError: --expires must be today..365 days ahead"); sys.exit(1)
    if mode != "noop":
        open(st, "w").write("active")
    sys.exit(0)
sys.exit(3)
EOS
export RUNME_WIDEN_PY="$TMP/fake_human_ac_ticks.py"
# T-3806 action 31: a scratch switch file, present by default so ordinary runs skip.
mkdir -p "$TMP/etc-termlink"; : > "$TMP/etc-termlink/tmux-per-project"
export RUNME_TMUXPP_FILE="$TMP/etc-termlink/tmux-per-project" RUNME_TMUXPP_STATE=on
# T-3814 action 32: a fake fw answering `reviewer restatement accept` over a scratch task tree. Default: the
# T-2258 file already records the accepted restatement, so ordinary runs skip.
RS="$TMP/restate"; mkdir -p "$RS/tasks/active"
RS_TASK="$RS/tasks/active/T-2258-fake.md"
rs_seed() { printf -- '- [ ] [REVIEW] old wording\n' > "$RS_TASK"; [ "${1:-}" = done ] && printf '  **Restated:** 2026-11-17, accepting V-20261117-f742f766; was: old\n' >> "$RS_TASK"; : > "$RS/calls"; }
rs_seed done
cat > "$RS/fw" <<EOS
#!/usr/bin/env bash
echo "\$*" >> "$RS/calls"
[ "\$1 \$2 \$3" = "reviewer restatement accept" ] || exit 3
case " \$* " in *" --i-am-human "*) ;; *) echo "REFUSED: operator only"; exit 2 ;; esac
[ "\${FAKE_RS_MODE:-}" = refuse ] && { echo "REFUSED: the restatement is 432 characters (limit 400)"; exit 1; }
[ "\${FAKE_RS_MODE:-}" = noop ] && exit 0
printf '  **Restated:** 2026-11-17, accepting %s; was: old\n' "\$4" >> "$RS_TASK"
EOS
chmod +x "$RS/fw"
export RUNME_RESTATE_FW="$RS/fw" RUNME_RESTATE_TASKS_DIR="$RS/tasks"
# T-1799 action 44: a scratch repository; by default it has no refs/replace refs, so ordinary runs skip.
RR="$TMP/replace-repo"; mkdir -p "$RR"
git -C "$RR" init -q 2>/dev/null
git -C "$RR" -c user.name=fx -c user.email=fx@example.invalid commit -q --allow-empty -m one 2>/dev/null
RR_HEAD="$(git -C "$RR" rev-parse HEAD)"
rr_seed() {  # rr_seed <n>: exactly n refs/replace refs
    git -C "$RR" for-each-ref --format='delete %(refname)' refs/replace | git -C "$RR" update-ref --stdin
    local i; for i in $(seq 1 "${1:-0}"); do
        git -C "$RR" update-ref "refs/replace/$(printf '%040x' "$i")" "$RR_HEAD"
    done
}
export RUNME_REPLACE_REPO="$RR"
# T-4074 action 45: a fake `fw egress list|approve` over a state file in the real list format; no rows by default.
EG="$TMP/egress"; mkdir -p "$EG"; : > "$EG/state"
cat > "$EG/fw" <<EOS
#!/usr/bin/env bash
case "\$1 \$2" in
  "egress list") [ -s "$EG/state" ] && cat "$EG/state" || echo "no MCP egress approvals recorded"; exit 0 ;;
  "egress approve")
    [ "\${FAKE_EG_MODE:-}" = refuse ] && { echo "REFUSED: operator only"; exit 2; }
    [ "\${FAKE_EG_MODE:-}" = noop ] && exit 0
    tool="\$3"; shift 3; tgt=""; rsn=""
    while [ \$# -gt 0 ]; do case "\$1" in --target) tgt="\$2"; shift 2 ;; --reason) rsn="\$2"; shift 2 ;; *) shift ;; esac; done
    printf 'E-%s  %-8s  %s  target=%s  expires=2099-01-01T00:00:00Z  %s\n' "\$(wc -l < "$EG/state")" open "\$tool" "\$tgt" "\$rsn" >> "$EG/state"; exit 0 ;;
esac
exit 9
EOS
chmod +x "$EG/fw"
export RUNME_EGRESS_FW="$EG/fw" RUNME_EGRESS_ROWS=""
# T-4074 action 46: a fake `termlink fleet doctor --legacy-usage --json`; by default the evidence file exists, so it skips.
LG="$TMP/legacy"; mkdir -p "$LG"; echo '{"taken":1}' > "$LG/taken.json"
cat > "$LG/tl" <<'EOS'
#!/usr/bin/env bash
[ "$1 $2 $3 $4" = "fleet doctor --legacy-usage --json" ] || exit 9
hub() { printf '{"address":"%s","hub":"h%s","hub_version":"9.9.9","legacy_usage":{"total_legacy":%s,"audit_present":true,"last_legacy_ts_ms":null,"window_seconds":604800}}' "$1" "$2" "$3"; }
echo "note: a stderr-ish line before the JSON"
case "${FAKE_LEG_MODE:-}" in
  nonzero) echo "{\"hubs\":[$(hub 192.168.10.107:9100 1 0),$(hub 192.168.10.121:9100 2 3),$(hub 192.168.10.122:9100 3 0)]}" ;;
  missing) echo "{\"hubs\":[$(hub 192.168.10.107:9100 1 0),$(hub 192.168.10.121:9100 2 0)]}" ;;
  garbage) echo "not json" ;;
  *)       echo "{\"hubs\":[$(hub 192.168.10.107:9100 1 0),$(hub 192.168.10.121:9100 2 0),$(hub 192.168.10.122:9100 3 0)]}" ;;
esac
EOS
chmod +x "$LG/tl"
export RUNME_LEGACY_TL="$LG/tl" RUNME_LEGACY_OUT="$LG/taken.json"
# T-4074 action 47: a fake human_ac_ticks.py (ack appends a ledger row; audit names tasks listed in $AK/still).
AK="$TMP/ack"; mkdir -p "$AK"; : > "$AK/ledger.jsonl"; : > "$AK/still"
cat > "$AK/hat.py" <<EOS
import os, sys
cmd = sys.argv[1]
if cmd == "ack":
    task = sys.argv[2]
    if os.environ.get("FAKE_ACK_MODE") == "noop":
        sys.exit(0)
    with open("$AK/ledger.jsonl", "a") as f:
        f.write('{"task": "%s", "via": "operator-ack", "digest": "d"}\n' % task)
    sys.exit(0)
if cmd == "audit":
    for t in open("$AK/still").read().split():
        print("FAIL %s ticked in abc by AGENT" % t)
    sys.exit(0)
sys.exit(9)
EOS
export RUNME_ACK_PY="$AK/hat.py" RUNME_ACK_LEDGER="$AK/ledger.jsonl" RUNME_ACK_ROWS=""
# T-4074 action 48 (T-2870): scratch cron files; the fake lock check is green unless $PC/firing exists.
PC="$TMP/pc"; mkdir -p "$PC"
printf '#!/usr/bin/env bash\n[ -e "%s/firing" ] && { echo "check-pickup-cron-lock: FIRING"; echo "  x: pickup line has NO flock"; exit 1; }\necho clean; exit 0\n' "$PC" > "$PC/check.sh"
pc_seed() {  # <with locked line in audit 0|1>
    printf '* * * * * root PROJECT_ROOT="/x" "/x/fw" pickup process 2>&1 | logger -t agentic-pickup\n' > "$PC/pickup"
    : > "$PC/audit"; [ "$1" = 1 ] && printf '* * * * * root cd "/x" && flock -n /var/lock/agentic-pickup-termlink.lock -c %s 2>&1\n' "'fw pickup process'" > "$PC/audit"
    rm -f "$PC/pickup.bak"*
}
export RUNME_PC_FILE="$PC/absent" RUNME_PC_AUDIT="$PC/audit" RUNME_PC_BACKUP="$PC/pickup.bak" RUNME_PC_CHECK="$PC/check.sh" RUNME_PC_RELOAD="true"
# T-4074 action 49 (T-2940): a fake Watchtower behind a fake curl. GET prints the page's CSRF meta; POST to
# /api/task/<id>/toggle-ac toggles that body line of the task file (FAKE_WT=refuse: Error; =notoken: no meta;
# =noop: answers "checked" but writes nothing).
WT="$TMP/wt"; mkdir -p "$WT"
cat > "$WT/curl" <<'EOS'
#!/usr/bin/env bash
url=""; line=""; post=0
while [ $# -gt 0 ]; do case "$1" in
  --data-urlencode) post=1; line="${2#line=}"; shift 2 ;;
  -c|-b|-H) shift 2 ;;
  -s) shift ;;
  *) url="$1"; shift ;;
esac; done
if [ "$post" = 0 ]; then
  [ "${FAKE_WT:-}" = notoken ] && { echo "<html></html>"; exit 0; }
  echo '<meta name="csrf-token" content="abc123def456">'; exit 0
fi
[ "${FAKE_WT:-}" = refuse ] && { echo '<p>Error: Not an AC checkbox line</p>'; exit 0; }
id=$(echo "$url" | sed -E 's#.*/api/task/(T-[0-9]+)/toggle-ac#\1#')
f=$(ls "$RUNME_TASKS_DIR"/active/"$id"-*.md | head -1)
[ "${FAKE_WT:-}" = noop ] || python3 - "$f" "$line" <<'PY'
import re, sys
p, i = sys.argv[1], int(sys.argv[2]); t = open(p).read()
m = re.match(r"^---\n.*?\n---\n", t, re.S); body = t[m.end():].split("\n")
body[i] = re.sub(r"^- \[ \]", "- [x]", body[i]); open(p, "w").write(t[:m.end()] + "\n".join(body))
PY
echo '<input type="checkbox" checked onchange="x">'
EOS
chmod +x "$WT/curl"
export RUNME_WT_URL="http://fake-wt" RUNME_WT_CURL="$WT/curl" RUNME_RT_ROWS=""
export RUNME_OH_ROWS=""   # T-2940 action 50: no rows by default, so ordinary runs print nothing
# T-4099 action 51: fakes for every seam. State lives in $FAKE_ES_DIR (files: estate.yaml, fw.yaml,
# committed, untracked, pushed, kv). Default dir $ESD is the DONE state, so ordinary runs skip.
ESB="$TMP/es-bin"; mkdir -p "$ESB"
cat > "$ESB/src" <<'EOS'
#!/usr/bin/env bash
[ "${FAKE_ES_SRC:-}" = none ] && exit 1
printf 'backends:\n  - id: claude-code\n    vendor: anthropic\n'
for i in codex antigravity opencode mistral-vibe; do
  [ "${FAKE_ES_SRC:-}" = partial ] && [ "$i" = opencode ] && continue
  printf '  - id: %s\n    name: "%s seat"\n    worker_kind: %s\n\n' "$i" "$i" "${i#mistral-}"
done
EOS
printf '#!/usr/bin/env bash\nprintf "ESTATE: %%s\\n" "$1" >> "$FAKE_ES_DIR/fw.yaml"\n' > "$ESB/config"
printf '#!/usr/bin/env bash\n[ "${FAKE_ES_COMMIT:-}" = noop ] && exit 0\ntouch "$FAKE_ES_DIR/committed"\n' > "$ESB/commit"
printf '#!/usr/bin/env bash\n[ -e "$FAKE_ES_DIR/committed" ]\n' > "$ESB/committed"
printf '#!/usr/bin/env bash\n[ ! -e "$FAKE_ES_DIR/untracked" ]\n' > "$ESB/tracked"
printf '#!/usr/bin/env bash\ncat "$FAKE_ES_DIR/kv" 2>/dev/null\n' > "$ESB/kv"
printf '#!/usr/bin/env bash\n[ "${FAKE_ES_PUSH:-}" = fail ] && exit 1\ntouch "$FAKE_ES_DIR/pushed"\n' > "$ESB/push"
printf '#!/usr/bin/env bash\n[ -e "$FAKE_ES_DIR/pushed" ] && echo abc123\n' > "$ESB/pushed"
chmod +x "$ESB"/*
es_kv_all() { printf 'claude anthropic\ncodex openai\nantigravity google\nopencode zai\nvibe mistral\n' > "$1/kv"; }
ESD="$TMP/es-done"; mkdir -p "$ESD"
{ printf 'estate: ring20\nbackends:\n'; for i in codex antigravity opencode mistral-vibe; do printf '  - id: %s\n    estate: ring20\n' "$i"; done; } > "$ESD/estate.yaml"
printf 'ESTATE: ring20\n' > "$ESD/fw.yaml"; touch "$ESD/committed" "$ESD/pushed"; es_kv_all "$ESD"
# T-4097 action 52: a fake `termlink hub caller-check --json` that reports from the fake runtime
# dir's files (FAKE_CC_HUB=old: the hub has no report; =stuck: always reports mode off).
CCB="$TMP/cc-bin"; mkdir -p "$CCB"
cat > "$CCB/termlink" <<'EOS'
#!/usr/bin/env bash
[ "$1 $2 $3" = "hub caller-check --json" ] || exit 9
[ "${FAKE_CC_HUB:-}" = old ] && { echo "Error: hub.caller_check_report: JSON-RPC error -32001: Missing 'target' in params" >&2; exit 1; }
# as the hub: absent or "off" = off; "log" or anything else = log
m=off
if [ -e "$RUNME_CC_RT/caller-check" ] && [ "$(tr -d '[:space:]' < "$RUNME_CC_RT/caller-check")" != off ]; then m=log; fi
[ "${FAKE_CC_HUB:-}" = stuck ] && m=off
n=$(grep -cE '^[0-9a-f]{16}$' "$RUNME_CC_RT/caller-check-shared-keys" 2>/dev/null); n=${n:-0}
printf '{"mode":"%s","enforce_built":false,"shared_keys":%s,"totals":{},"rows":[]}\n' "$m" "$n"
EOS
chmod +x "$CCB/termlink"
CCD="$TMP/cc-done"; mkdir -p "$CCD"; printf 'log\n' > "$CCD/caller-check"; printf '# x\nd1993c2c3ec44c94\n' > "$CCD/caller-check-shared-keys"
export RUNME_CC_RT="$CCD" RUNME_CC_TL="$CCB/termlink"
export FAKE_ES_DIR="$ESD" RUNME_ES_FILE="$ESD/estate.yaml" RUNME_ES_FWYAML="$ESD/fw.yaml" \
       RUNME_ES_SRC="$ESB/src" RUNME_ES_CONFIG="$ESB/config" RUNME_ES_COMMIT="$ESB/commit" \
       RUNME_ES_COMMITTED="$ESB/committed" RUNME_ES_TRACKED="$ESB/tracked" RUNME_ES_KV="$ESB/kv" \
       RUNME_ES_PUSH="$ESB/push" RUNME_ES_PUSHED="$ESB/pushed" RUNME_ES_ADD="true"
rt_seed() {  # <id> <n Human boxes>
    { printf -- '---\nid: %s\nstatus: work-completed\nowner: human\n---\n## Acceptance Criteria\n### Agent\n- [x] done\n### Human\n' "$1"
      for i in $(seq "$2"); do printf -- '- [ ] [REVIEW] box %s\n' "$i"; done; printf '## Verification\n'; } > "$TMP/tasks/active/$1-fixture.md"
}
# The cases below are written for the T-2258 row; pin it so a newly ruled real row cannot change them (T-4074).
RUNME_RESTATE_ROWS="$(grep -m1 "^RESTATE_ROWS='V-20261117-f742f766|" "$RUNME" | sed -E "s/^RESTATE_ROWS='//")"
export RUNME_RESTATE_ROWS
# T-3703 action 33: a fake termlink answering `hub revocation show|revoke` from a scratch list of fingerprints.
# Default: no rows (nothing ruled on), so ordinary runs skip.
RV="$TMP/revoke"; mkdir -p "$RV"; : > "$RV/list"; : > "$RV/calls"
cat > "$RV/termlink" <<EOS
#!/usr/bin/env bash
echo "\$*" >> "$RV/calls"
[ "\$1 \$2" = "hub revocation" ] || exit 3
case "\$3" in
  show) printf '{"text":"%s"}\n' "\$(tr '\n' ' ' < "$RV/list")" ;;
  revoke) [ "\${FAKE_RV_MODE:-}" = refuse ] && { echo "hub.revoke: refused: reason must be 1..200 characters" >&2; exit 1; }
          [ "\${FAKE_RV_MODE:-}" = noop ] && { echo '{"ok":true,"seq":1}'; exit 0; }
          pk=""; while [ \$# -gt 0 ]; do [ "\$1" = --public-key ] && pk="\$2"; shift; done
          python3 -c 'import hashlib,sys; print("ed25519:" + hashlib.sha256(bytes.fromhex(sys.argv[1])).hexdigest())' "\$pk" >> "$RV/list"
          echo '{"ok":true,"seq":1,"already":false}' ;;
  *) exit 4 ;;
esac
EOS
chmod +x "$RV/termlink"
export RUNME_REVOKE_TL="$RV/termlink" RUNME_REVOKE_ROWS=""
# T-3822 action 34: a scratch hub runtime dir. Default: empty (no stray store), so ordinary runs skip.
T22="$TMP/t3822"; mkdir -p "$T22"
export RUNME_T3822_RT="$T22"
# T-3713 actions 35/36: a fake termlink for `sidecar enc-key provision`, `sidecar status`, `hub key-card get|put|list|mode`,
# its state in files under $P3. Default: no units, so ordinary runs skip both.
P3="$TMP/p31"; mkdir -p "$P3/keys" "$P3/store"
cat > "$P3/tl" <<EOS
#!/usr/bin/env bash
D="$P3"; echo "\$*" >> "\$D/calls"
arg() { local k="\$1"; shift; while [ \$# -gt 0 ]; do [ "\$1" = "\$k" ] && { echo "\$2"; return; }; shift; done; }
case "\$1 \$2" in
  "sidecar enc-key")
    [ "\${FAKE_P31_PROV:-}" = refuse ] && { echo "enc-key provision: register exists without the private key" >&2; exit 1; }
    a=\$(arg --agent "\$@"); r=\$(arg --register "\$@")
    if [ -e "\$r" ]; then st=present; else echo "ab\$(printf 'cd%.0s' \$(seq 31))" > "\$r"; st=provisioned; fi
    printf '{"ok":true,"agent":"%s","state":"%s","fingerprint":"x25519:f","public":"%s"}\n' "\$a" "\$st" "\$(cat "\$r")" ;;
  "sidecar status")
    a=\$(basename "\$TERMLINK_SIDECAR_STATUS_SOCKET" .status.sock)
    if [ "\${FAKE_P31_STATUS:-}" = late ] && [ "\$(grep -c '^sidecar status' "\$D/calls")" -le 3 ]; then echo '{"ok":true,"keys":{"encryption":{"state":"unknown"}}}'
    elif [ "\${FAKE_P31_STATUS:-}" = nomatch ]; then echo '{"ok":true,"keys":{"encryption":{"state":"unknown"}}}'
    elif [ "\${FAKE_P31_STATUS:-}" = big ]; then printf '{"ok":true,"pad":"%s","keys":{"encryption":{"register":"match"}}}\n' "\$(head -c 140000 /dev/zero | tr '\\0' x)"
    elif [ "\${FAKE_P12:-}" = none ]; then echo '{"ok":true,"keys":{"encryption":{"register":"match"}}}'
    else
      f='"state":"fresh","value":{}'; st=fresh; [ "\${FAKE_P24:-}" = stale ] && st=unknown
      pa="no: 2 agents run under 1 account(s)"; [ "\${FAKE_P24:-}" = yes ] && pa=yes
      ll=ok; [ "\${FAKE_P24:-}" = badlog ] && ll="failing (1 appends failed: disk full)"
      p24=",\"fields\":{\"hub\":{\$f},\"revocation\":{\$f},\"consumers\":{\$f},\"skew\":{\"state\":\"\$st\"},\"supervision\":{\$f}},\"clear\":{\"state\":\"CLEAR\",\"why\":\"every field fresh and good; mail surfaced\"},\"strength_host\":{\"per_agent_accounts\":\"\$pa\"},\"latency_log\":\"\$ll\""
      [ "\${FAKE_P24:-}" = none ] && p24=""
      printf '{"ok":true,"keys":{"encryption":{"register":"match"}},"consumers":{"consumers":"%s"}%s}\n' "\${FAKE_P12:-one (proven)}" "\$p24"; fi ;;
  "hub key-card")
    case "\$3" in
      get) if [ -f "\$D/card.\$4" ]; then printf '{"card":%s}\n' "\$(cat "\$D/card.\$4")"; else echo '{"card":null}'; fi ;;
      put) a=\$(arg --agent "\$@"); printf '{"agent":"%s","signing_key":"%s","encryption_key":"%s"}' "\$a" "\$(arg --signing-key "\$@")" "\$(arg --encryption-key "\$@")" > "\$D/card.\$a"; echo '{"ok":true}' ;;
      list) m=\$(cat "\$D/mode" 2>/dev/null || echo off); cards=\$(cat "\$D"/card.* 2>/dev/null | paste -sd, -); printf '{"mode":"%s","cards":[%s]}\n' "\$m" "\$cards" ;;
      mode) echo "\$4" > "\$D/mode"; echo '{"ok":true}' ;;
    esac ;;
  *) exit 4 ;;
esac
EOS
chmod +x "$P3/tl"
export RUNME_P31_UNITS="" RUNME_P31_TL="$P3/tl" RUNME_P31_KEYS_DIR="$P3/keys" RUNME_P12_WAIT=0 RUNME_P24_WAIT=0
# T-3850 action 39: a fake termlink for `main status`, `main origin-reporting` and `sidecar status`.
# The switch state lives in $ORG/on; FAKE_ORG_* shape the replies. Default: off, no go -> ordinary runs skip.
ORG="$TMP/t3850"; mkdir -p "$ORG"
cat > "$ORG/tl" <<EOS
#!/usr/bin/env bash
D="$ORG"; echo "\$*" >> "\$D/calls"
case "\$1 \$2" in
  "main status")
    [ "\${FAKE_ORG_STATUS:-}" = broken ] && { echo 'not json'; exit 2; }
    rep='[]'; [ -f "\$D/on" ] && rep='["claude-code"]'
    lh=null; [ -n "\${FAKE_ORG_LH:-}" ] && lh="\$FAKE_ORG_LH"
    hage=null; [ -n "\${FAKE_ORG_HAGE:-}" ] && hage="\$FAKE_ORG_HAGE"   # T-3893: holder_human_age_s
    hold='{"agent":"fx-a","session":"S-1","host":"h","pid":2}'; [ "\${FAKE_ORG_HOLDER:-}" = none ] && hold=null
    printf '{"origin_reporting":%s,"holder":%s,"last_human_at_ms":%s,"holder_human_age_s":%s}\n' "\$rep" "\$hold" "\$lh" "\$hage" ;;
  "main origin-reporting")
    [ "\${FAKE_ORG_STUCK:-}" = 1 ] && { echo '{"action":"none"}'; exit 0; }
    case " \$* " in *" --off "*) rm -f "\$D/on" ;; *) touch "\$D/on" ;; esac; echo '{"ok":true}' ;;
  "sidecar status")
    [ "\${FAKE_ORG_SC:-}" = none ] && exit 2
    s1="\${FAKE_ORG_S1:-known}"; po="\${FAKE_ORG_PO:-human}"; pat="\${FAKE_ORG_PAT:-1000000}"
    # T-3881: FAKE_ORG_SCLH = the sidecar's last_human_prompt.at_ms (absent = a sidecar older than T-3881).
    lhp=""; [ -n "\${FAKE_ORG_SCLH:-}" ] && lhp=',"last_human_prompt":{"at_ms":'"\$FAKE_ORG_SCLH"',"basis":"inferred"}'
    printf '{"activity":{"sessions":{"S-1":{"s1":"%s","last_prompt":{"origin":"%s","at_ms":%s}%s}}}}\n' "\$s1" "\$po" "\$pat" "\$lhp" ;;
  *) exit 4 ;;
esac
EOS
chmod +x "$ORG/tl"
# T-3852 action 40: a scratch project (git) and a fake fw whose `config get --file` / `config set` use .framework.yaml.
# Default: no T-5351 marker in the vendored adapter2.py -> ordinary runs skip ("waits for 11a").
SWO="$TMP/t3852"; mkdir -p "$SWO/proj/.agentic-framework/lib/sidecar"
git -C "$SWO/proj" init -q && git -C "$SWO/proj" config user.email f@x && git -C "$SWO/proj" config user.name f
echo "project_name: fx" > "$SWO/proj/.framework.yaml"; echo "# adapter" > "$SWO/proj/.agentic-framework/lib/sidecar/adapter2.py"
git -C "$SWO/proj" add -A && git -C "$SWO/proj" commit -qm "T-1: seed"
cat > "$SWO/fw" <<'EOS'
#!/usr/bin/env bash
case "$1 $2" in
  "config get") k="$4"; sed -n "s/^$k: *//p" .framework.yaml ;;
  "config set") [ -n "${FAKE_SWO_NOSET:-}" ] && exit 0; sed -i "/^$3:/d" .framework.yaml; echo "$3: $4" >> .framework.yaml ;;
  *) exit 4 ;;
esac
EOS
chmod +x "$SWO/fw"
export RUNME_SWO_PROJECT="$SWO/proj" RUNME_SWO_FW="$SWO/fw"
# T-3882 action 42: a scratch project (git) with its own fake fw, a fake /proc, a fake kill and a fake inject.
# The holder (fx-a / S-1) and its socket dir come from action 39's fake tl and $ORG; the send socket is a real
# unix socket so `-S` holds. Default: an empty fake /proc -> ordinary runs skip (b).
MRL="$TMP/t3882"; mkdir -p "$MRL/proj" "$MRL/proc"
git -C "$MRL/proj" init -q && git -C "$MRL/proj" config user.email f@x && git -C "$MRL/proj" config user.name f
echo "project_name: fx" > "$MRL/proj/.framework.yaml"; git -C "$MRL/proj" add -A && git -C "$MRL/proj" commit -qm "T-1: seed"
python3 -c 'import socket,sys; s=socket.socket(socket.AF_UNIX); s.bind(sys.argv[1])' "$ORG/fx-a.send.sock"
sed 's/FAKE_SWO_NOSET/FAKE_MRL_NOSET/' "$SWO/fw" > "$MRL/fw"; chmod +x "$MRL/fw"
mrl_pid() {  # <pid> <ppid> <has socket 0|1> <argv...>: one fake /proc entry (cwd = the scratch project)
    local p="$1" pp="$2" s="$3"; shift 3; mkdir -p "$MRL/proc/$p"
    printf '%s\0' "$@" > "$MRL/proc/$p/cmdline"; printf 'Name:\tx\nPPid:\t%s\n' "$pp" > "$MRL/proc/$p/status"
    ln -sfn "$MRL/proj" "$MRL/proc/$p/cwd"
    if [ "$s" = 1 ]; then printf 'A=1\0TERMLINK_SIDECAR_SOCKET=%s\0' "$ORG/fx-a.send.sock"; else printf 'A=1\0'; fi > "$MRL/proc/$p/environ"
}
mrl_reset() {  # main session pid 100 under claude-fw 90 in TermLink PTY cm-1 (80); no socket
    rm -rf "$MRL/proc" "$MRL/inject.log"; mkdir -p "$MRL/proc"
    mrl_pid 80 1 0 termlink register --name cm-1; mrl_pid 90 80 0 /usr/bin/bash /x/claude-fw -c; mrl_pid 100 90 0 claude --resume S-1
}
cat > "$MRL/kill" <<EOS
#!/usr/bin/env bash
[ "\${FAKE_MRL_STUCK:-}" = 1 ] && exit 0
rm -rf "$MRL/proc/\$1" "$MRL/proc/90"
EOS
cat > "$MRL/inject" <<EOS
#!/usr/bin/env bash
printf '%s\n' "\$*" >> "$MRL/inject.log"
[ "\${FAKE_MRL_NOSPAWN:-}" = 1 ] && exit 0
s=1; [ "\${FAKE_MRL_NOSOCK:-}" = 1 ] && s=0
mkdir -p "$MRL/proc/101"; printf '%s\0' claude --resume S-1 > "$MRL/proc/101/cmdline"; printf 'PPid:\t80\n' > "$MRL/proc/101/status"
ln -sfn "$MRL/proj" "$MRL/proc/101/cwd"
if [ "\$s" = 1 ]; then printf 'TERMLINK_SIDECAR_SOCKET=%s\0' "$ORG/fx-a.send.sock"; else printf 'A=1\0'; fi > "$MRL/proc/101/environ"
EOS
chmod +x "$MRL/kill" "$MRL/inject"
export RUNME_MRL_PROC="$MRL/proc" RUNME_MRL_PROJECT="$MRL/proj" RUNME_MRL_FW="$MRL/fw" RUNME_MRL_INJECT="$MRL/inject" RUNME_MRL_KILL="$MRL/kill" RUNME_MRL_WAIT_S=2
export RUNME_ORG_TL="$ORG/tl" RUNME_ORG_PROJECT="010-termlink" RUNME_ORG_HARNESS="claude-code" RUNME_ORG_GO="" RUNME_ORG_STATE="$ORG/switched-at" RUNME_ORG_NOW_MS=1000000 RUNME_ORG_FRESH_S=86400 RUNME_ORG_GRACE_S=3600 RUNME_ORG_SOCK_DIR="$ORG"
p3_seed() {  # fresh scratch state for one W1-like unit `termlink-sidecar@u-p31.service`, agent fx-p
    rm -rf "$P3/keys" "$P3/store" "$P3"/card.* "$P3/mode" "$P3/calls" "$P3/fx-p.json"*; mkdir -p "$P3/keys" "$P3/store"
    printf '%s\n' "$(printf '12%.0s' $(seq 32))" > "$P3/keys/fx-p.pub"
    echo '{"agent":"fx-p","key_register":"'"$P3"'/keys/fx-p.pub"}' > "$P3/fx-p.json"
    printf 'AGENT=fx-p\nSIDECAR_CONFIG=%s\nSIDECAR_BIN=%s\nTERMLINK_SIDECAR_STORE=%s\nTERMLINK_MAIN_PROJECT=010-termlink\n' "$P3/fx-p.json" "$W1R/termlink-new" "$P3/store" > "$W1R/conf/u-p31.env"
    # the later fake systemctl (4e cases) re-reads SIDECAR_BIN from conf/<unit>.env on restart, as systemd does
    cp "$W1R/conf/u-p31.env" "$W1R/conf/termlink-sidecar@u-p31.service.env"
    return 0
}
t22_seed() {  # <agent> <mode-content> [admin-row]
    rm -rf "$T22"; mkdir -p "$T22"
    printf '{"schema":"termlink.key-cards/1","cards":{"%s":{"agent":"%s","project":"p","signing_key":"ed25519-pub:%s","seq":3}}}' "$1" "$1" "$(printf '01%.0s' $(seq 32))" > "$T22/key-cards.json"
    printf '%s\n' "$2" > "$T22/key-card-check"
    [ -n "${3:-}" ] && printf '%s\n' "$3" > "$T22/rpc-admin.jsonl"
    return 0
}
RV_ROW="fx-a|010-termlink|d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a|drill (fixture)|key exposed"
RV_FP="ed25519:21fe31dfa154a261626bf854046fd2271b7bed4b6abe45aa58877ef47f9721b9"
# T-3685 action 28: a fake `su - testdev -c` that answers OK only for the GOOD token in the
# scratch token file, and fake terminal files. Default = a working token, so ordinary runs skip.
TD="$TMP/testdev"; mkdir -p "$TD/home/.config/claude"
TD_GOOD="sk-ant-oat01-FIXTUREgoodTOKEN0123456789"
cat > "$TD/run" <<'EOS'
#!/usr/bin/env bash
case "$1" in
  *setup-token*) echo "fake setup-token: open https://claude.ai/oauth/fixture and log in"; echo "fake setup-token printed a token" ;;
  *"claude -p"*) if ! grep -q "testdev's own Claude temp dir" "${FAKE_TD_PROFILE:?}" 2>/dev/null; then echo "EACCES: permission denied, mkdir '/var/tmp/claude/claude-1001'"
                 elif [ "$(cat "${FAKE_TD_TOKEN_FILE:?}" 2>/dev/null)" = "${FAKE_TD_GOOD:?}" ]; then
                   if [ -n "${FAKE_TD_LIMIT:-}" ]; then echo "You've hit your weekly limit · resets Nov 30, 12pm (Europe/Berlin)"; else echo OK; fi
                 else echo "Failed to authenticate: OAuth session expired"; fi ;;
  *) echo "fake su: unexpected command: $1" >&2; exit 9 ;;
esac
EOS
chmod +x "$TD/run"
# Fake script(1): the recording gets $FAKE_TD_SETUP_OUT (what setup-token "printed"), the terminal a line.
cat > "$TD/script" <<'EOS'
#!/usr/bin/env bash
rec="${@: -1}"; cat "${FAKE_TD_SETUP_OUT:?}" > "$rec" 2>/dev/null || : > "$rec"
cp "$rec" "${FAKE_TD_SETUP_OUT}.seen-rec" 2>/dev/null || true; echo "fake setup-token: open https://claude.ai/oauth/fixture and log in"
EOS
chmod +x "$TD/script"
printf 'Welcome to setup-token\nOpen the link above and log in.\n' > "$TD/setup-out-notoken"
export FAKE_TD_SETUP_OUT="$TD/setup-out-notoken" RUNME_TESTDEV_SCRIPT="$TD/script" RUNME_TESTDEV_REC_DIR="$TD/rec"
export FAKE_TD_TOKEN_FILE="$TD/home/.config/claude/oauth-token" FAKE_TD_GOOD="$TD_GOOD" FAKE_TD_PROFILE="$TD/home/.profile"
export RUNME_TESTDEV_RUN="$TD/run" RUNME_TESTDEV_TOKEN_FILE="$TD/home/.config/claude/oauth-token" \
       RUNME_TESTDEV_PROFILE="$TD/home/.profile" RUNME_TESTDEV_TTY_IN="$TD/tty-in" RUNME_TESTDEV_TTY_OUT="$TD/tty-out" \
       RUNME_TESTDEV_OWNER="$(id -u):$(id -g)"
printf '%s\n' "$TD_GOOD" > "$TD/home/.config/claude/oauth-token"; chmod 600 "$TD/home/.config/claude/oauth-token"
TD_TMPLINE="# T-3685: testdev's own Claude temp dir (/etc/environment's /var/tmp/claude is root's)"
printf '%s\nexport CLAUDE_CODE_TMPDIR="$HOME/.cache/claude-tmp"\n' "$TD_TMPLINE" > "$TD/home/.profile"
# T-3879 action 41: a fake gh over scratch files, so no fixture ever reaches GitHub. $FAKE_TAP/vis holds
# the tap repo's visibility (absent = no repo), $FAKE_TAP/secrets the listed secret names, secret set
# stores stdin in $FAKE_TAP/secret-value and logs argv (which must never carry the token).
# Default = repo PUBLIC and the secret listed, so ordinary runs skip 41.
TAPF="$TMP/tap"; mkdir -p "$TAPF"
cat > "$TAPF/gh" <<'EOS'
#!/usr/bin/env bash
D="${FAKE_TAP:?}"; printf '%s\n' "$*" >> "$D/argv"
case "$1 $2" in
  "repo view")   [ -s "$D/vis" ] && cat "$D/vis" || exit 1 ;;
  "repo create") [ -n "${FAKE_TAP_CREATE_FAILS:-}" ] && exit 1; echo "${FAKE_TAP_CREATE_VIS:-PUBLIC}" > "$D/vis" ;;
  "secret list") cat "$D/secrets" 2>/dev/null; true ;;
  "secret set")  cat > "$D/secret-value"; [ -n "${FAKE_TAP_SET_FAILS:-}" ] && exit 1; echo "$3	Updated 2026-11-28" >> "$D/secrets" ;;
  *) echo "fake gh: unexpected: $*" >&2; exit 9 ;;
esac
EOS
chmod +x "$TAPF/gh"
tap_state() { rm -f "$TAPF/vis" "$TAPF/secrets" "$TAPF/secret-value" "$TAPF/argv" "$TAPF/tty-out"; [ -n "$1" ] && echo "$1" > "$TAPF/vis"; [ "${2:-}" = secret ] && printf 'HOMEBREW_TAP_TOKEN\tUpdated 2026-11-01\n' > "$TAPF/secrets"; return 0; }
export FAKE_TAP="$TAPF" RUNME_TAP_GH="$TAPF/gh" RUNME_TAP_TTY_IN="$TAPF/tty-in" RUNME_TAP_TTY_OUT="$TAPF/tty-out"
tap_state PUBLIC secret
# T-3664 action 27: fake systemctl/ss/docker over a scratch daemon.json. Default = already closed
# (fd:// only, nothing on :2375), so ordinary runs skip; the action-27 cases seed the open state.
DK="$TMP/docker"; mkdir -p "$DK"
export FAKE_DK="$DK" RUNME_DOCKER_CONF="$DK/daemon.json" RUNME_DOCKER_SYSTEMCTL="$DK/systemctl" RUNME_DOCKER_SS="$DK/ss" RUNME_DOCKER_CLI="$DK/docker"
printf '{\n    "hosts": ["fd://"]\n}\n' > "$DK/daemon.json"
cat > "$DK/systemctl" <<'EOS'
#!/usr/bin/env bash
D="$FAKE_DK"
case "$1" in
  show) echo "ExecStart={ path=/usr/bin/dockerd ; argv[]=/usr/bin/dockerd ${FAKE_DK_EXECARGS:---containerd=/run/containerd/containerd.sock} ; }" ;;
  is-active) [ -n "${FAKE_DK_INACTIVE:-}" ] && exit 3; exit 0 ;;
  restart) echo restart >> "$D/restarts"
           if grep -q 'tcp://' "$D/daemon.json" || [ -n "${FAKE_DK_PORT_STAYS:-}" ]; then : > "$D/listen"; else rm -f "$D/listen"; fi
           grep -vxF -- "${FAKE_DK_LOST:-@none@}" "$D/names.before" > "$D/names" || true ;;
esac
EOS
cat > "$DK/ss" <<'EOS'
#!/usr/bin/env bash
echo "LISTEN 0      4096   127.0.0.1:9100 0.0.0.0:*"
[ -e "$FAKE_DK/listen" ] && echo "LISTEN 0      4096   *:2375 *:*"
exit 0
EOS
cat > "$DK/docker" <<'EOS'
#!/usr/bin/env bash
[ -n "${FAKE_DK_PS_BROKEN:-}" ] && exit 1
[ "$1" = ps ] || exit 3
if [ "${2:-}" = --format ]; then cat "$FAKE_DK/names" 2>/dev/null; else echo "CONTAINER ID   IMAGE"; fi
EOS
chmod +x "$DK/systemctl" "$DK/ss" "$DK/docker"
printf 'watchtower\nsprechloop-dev\nopen-webui\n' > "$DK/names"
# T-3778 action 11a: a scratch AEF source repo (commit A = what is vendored; tag v1.8.16-be.49
# changes the one preserved file and carries T-5105; a side-branch commit for the ancestry
# control) and a scratch project repo with a bare origin, a fake project fw (config set HOST,
# watchtower restart, doctor) and a fake curl. aefu_state done|fresh rebuilds the project.
# Default = done, so ordinary runs skip 11a. Nothing outside $TMP is read or written.
AE="$TMP/aefu"; mkdir -p "$AE"
aefu_g() { git -c user.name=fx -c user.email=fx@example.invalid -c init.defaultBranch=main -c commit.gpgsign=false "$@"; }
mkdir -p "$AE/src/bin" "$AE/src/lib" "$AE/src/agents/termlink"
cat > "$AE/src/bin/fw" <<'EOS'
#!/usr/bin/env bash
# fake AEF `fw upgrade [--dry-run] <project>` (T-3778 fixture); knobs FAKE_AEFU_*
[ "$1" = upgrade ] || exit 9
if [ "$2" = --dry-run ]; then
  # T-3851: FAKE_AEFU_DRY_WRITE=inside writes an upgrade path (must refuse); =outside plays a concurrent writer
  # (a cron audit) elsewhere in the checkout (must not refuse)
  case "${FAKE_AEFU_DRY_WRITE:-}" in
    inside) echo "leak" > "$3/.agentic-framework/lib/dry-leak.py" ;;
    outside) mkdir -p "$3/.context/audits" && echo "audit row" > "$3/.context/audits/concurrent.yaml" ;;
  esac
  echo "3 change(s) would be made"; exit 0
fi
P="$2"; S="$(cd "$(dirname "$0")/.." && pwd)"
[ -n "${FAKE_AEFU_UP_RC:-}" ] && { echo "x" > "$P/.agentic-framework/lib/half-written.py"; echo "upgrade broke"; exit "$FAKE_AEFU_UP_RC"; }
echo "new upstream file" > "$P/.agentic-framework/lib/new-upstream.py"
[ -n "${FAKE_AEFU_OLDVER:-}" ] || echo "1.8.15+2.g$(git -C "$S" rev-parse --short=9 HEAD)" > "$P/.agentic-framework/VERSION"
cp "$S/agents/termlink/termlink.sh" "$P/.agentic-framework/agents/termlink/termlink.sh"
echo "upstream toolkit copy" > "$P/scripts/tool.sh.upstream"
[ -n "${FAKE_AEFU_CLOBBER:-}" ] && sed -i 's/^project rule$/project rule CLOBBERED/' "$P/CLAUDE.md"
[ -n "${FAKE_AEFU_TOUCH_KEEP:-}" ] && echo "upstream overwrote it" > "$P/.agentic-framework/lib/keep.sh"
echo "21 change(s) applied"
EOS
chmod +x "$AE/src/bin/fw"
printf '1.8.15\n' > "$AE/src/VERSION"; printf 'upstream v1\n' > "$AE/src/lib/keep.sh"; printf 'old scan\n' > "$AE/src/agents/termlink/termlink.sh"
aefu_g -C "$AE/src" init -q && aefu_g -C "$AE/src" add -A && aefu_g -C "$AE/src" commit -q -m "A: vendored"
AEFU_A="$(git -C "$AE/src" rev-parse HEAD)"
aefu_g -C "$AE/src" checkout -q -b side && echo side > "$AE/src/side.txt" && aefu_g -C "$AE/src" add -A && aefu_g -C "$AE/src" commit -q -m "S: side"
AEFU_S="$(git -C "$AE/src" rev-parse HEAD)"; aefu_g -C "$AE/src" checkout -q main
printf 'upstream v1\nupstream v2 line\n' > "$AE/src/lib/keep.sh"; printf 'T-5105 linear scan\n' > "$AE/src/agents/termlink/termlink.sh"
aefu_g -C "$AE/src" add -A && aefu_g -C "$AE/src" commit -q -m "B: be.49" && aefu_g -C "$AE/src" tag v1.8.16-be.49
AEFU_B="$(git -C "$AE/src" rev-parse HEAD)"
mkdir -p "$AE/merges/lib"
printf 'upstream v1\nlocal fix T-1\nupstream v2 line\n' > "$AE/merges/lib/keep.sh.merged"
printf '# path\tours\ttheirs\tmerged\nlib/keep.sh\t%s\t%s\t%s\n' "$(printf 'upstream v1\nlocal fix T-1\n' | sha256sum | cut -d' ' -f1)" \
    "$(sha256sum < "$AE/src/lib/keep.sh" | cut -d' ' -f1)" "$(sha256sum < "$AE/merges/lib/keep.sh.merged" | cut -d' ' -f1)" > "$AE/merges/MANIFEST.tsv"
cat > "$AE/proj-fw" <<'EOS'
#!/usr/bin/env bash
# fake project fw for action 11a: config set HOST, watchtower restart, doctor
P="$(cd "$(dirname "$0")/../.." && pwd)"
case "$1" in
  config) [ "$2 $3" = "set HOST" ] || exit 9; [ -n "${FAKE_AEFU_NOHOST:-}" ] && exit 0
          sed -i '/^HOST:/d' "$P/.framework.yaml"; echo "HOST: $4" >> "$P/.framework.yaml" ;;
  watchtower) [ "$2" = restart ] || exit 9; echo restart >> "$FAKE_AEFU_WTUP.restarts"; [ -n "${FAKE_AEFU_WT_DEAD:-}" ] || : > "$FAKE_AEFU_WTUP" ;;
  doctor) echo "PASS  all fine"   # the FAIL appears only once the upgrade has written its files
          [ -n "${FAKE_AEFU_DOCTOR_FAIL:-}" ] && [ -e "$P/.agentic-framework/lib/new-upstream.py" ] && echo "FAIL  something new"; exit 0 ;;
  *) exit 9 ;;
esac
EOS
printf '#!/usr/bin/env bash\n[ -e "$FAKE_AEFU_WTUP" ] && grep -qx "HOST: 0.0.0.0" "$FAKE_AEFU_PROJ/.framework.yaml"\n' > "$AE/curl"
printf '#!/usr/bin/env bash\n[ -z "${FAKE_AEFU_DIV_DIRTY:-}" ]\n' > "$AE/divcheck"
chmod +x "$AE/proj-fw" "$AE/curl" "$AE/divcheck"
aefu_state() {  # done|fresh [vendored-commit]
    local P="$AE/proj" v="${2:-$AEFU_A}"
    rm -rf "$P" "$AE/origin.git" "$AE/wtup" "$AE/wtup.restarts" "$AE/work"; mkdir -p "$AE/work"
    aefu_g init -q --bare "$AE/origin.git"
    mkdir -p "$P/.agentic-framework/bin" "$P/.agentic-framework/lib" "$P/.agentic-framework/agents/termlink" "$P/scripts"
    printf '# proj\nproject rule\n## Core Principle\ngovernance\n' > "$P/CLAUDE.md"
    printf 'PORT: 3003\n' > "$P/.framework.yaml"
    printf 'files:\n  - path: lib/keep.sh\n    reason: fixture\n' > "$P/.fwvendor-preserve.yaml"
    printf '.context/working/\n' > "$P/.gitignore"
    cp "$AE/proj-fw" "$P/.agentic-framework/bin/fw"
    echo "1.8.15+1.g${v:0:9}" > "$P/.agentic-framework/VERSION"
    printf 'upstream v1\nlocal fix T-1\n' > "$P/.agentic-framework/lib/keep.sh"
    printf 'old scan\n' > "$P/.agentic-framework/agents/termlink/termlink.sh"
    printf '#!/bin/sh\n' > "$P/scripts/existing.sh"
    aefu_g -C "$P" init -q; git -C "$P" config user.name fx; git -C "$P" config user.email fx@example.invalid
    git -C "$P" config commit.gpgsign false; git -C "$P" remote add origin "$AE/origin.git"
    aefu_g -C "$P" add -A && aefu_g -C "$P" commit -q -m "T-1: fixture project"
    if [ "$1" = done ]; then
        echo "1.8.15+2.g${AEFU_B:0:9}" > "$P/.agentic-framework/VERSION"
        cp "$AE/merges/lib/keep.sh.merged" "$P/.agentic-framework/lib/keep.sh"
        printf 'T-5105 linear scan\n' > "$P/.agentic-framework/agents/termlink/termlink.sh"
        echo "HOST: 0.0.0.0" >> "$P/.framework.yaml"; : > "$AE/wtup"
        aefu_g -C "$P" add -A && aefu_g -C "$P" commit -q -m "T-3778: fw upgrade fixture"
    fi
    aefu_g -C "$P" push -q origin HEAD:main 2>/dev/null
}
aefu_state done
export RUNME_AEFU_SRC="$AE/src" RUNME_AEFU_PROJECT="$AE/proj" RUNME_AEFU_WORKROOT="$AE/work" RUNME_AEFU_DIVCHECK="$AE/divcheck" \
       RUNME_AEFU_URL="http://fixture.invalid:3003" RUNME_AEFU_CURL="$AE/curl" RUNME_AEFU_MERGES="$AE/merges" \
       RUNME_AEFU_TAG="v1.8.16-be.49" RUNME_AEFU_MARK_FILE="agents/termlink/termlink.sh" RUNME_AEFU_MARK="T-5105" RUNME_AEFU_TASK="T-3778" \
       FAKE_AEFU_WTUP="$AE/wtup" FAKE_AEFU_PROJ="$AE/proj"
# T-3443: let the real-run cases run as a non-root CI user too (fixture mode only;
# case 11 unsets this to test the real non-root refusal).
export RUNME_FIXTURE_ALLOW_NONROOT=1
# T-3435 (P3): sidecar supervision — scratch unit dir, settings dir, a fake
# systemd marker dir, and a fake systemctl that logs calls and resolves the
# template only when the unit file is really in the scratch unit dir.
SCU="$TMP/sidecar-sup"; mkdir -p "$SCU/units" "$SCU/run-systemd"
cat > "$SCU/systemctl" <<EOS
#!/usr/bin/env bash
echo "\$*" >> "$SCU/calls"
case "\$1" in
    daemon-reload) exit 0 ;;
    cat) [ -f "$SCU/units/termlink-sidecar@.service" ] && [ ! -e "$SCU/broken" ] ;;
    *) exit 1 ;;
esac
EOS
chmod +x "$SCU/systemctl"
# T-3438 (P7): W1 provisioning and the kill switch — fakes only.
cat > "$SCU/w1" <<'EOS'
#!/usr/bin/env bash
echo "$*" >> "$FAKE_W1_CALLS"
[ -z "${FAKE_W1_ENVLOG:-}" ] || echo "$1 extra=${W1_BOOK_EXTRA-unset}" >> "$FAKE_W1_ENVLOG"
case "$1" in
    --check) echo "  ready      fake"; exit "${FAKE_W1_CHECK_RC:-0}" ;;
    --apply) echo "  OK      fake key register written and verified: /x"; exit "${FAKE_W1_APPLY_RC:-0}" ;;
esac
EOS
cat > "$SCU/tl" <<'EOS'
#!/usr/bin/env bash
echo "$*" >> "$FAKE_W1_CALLS"
exit "${FAKE_KS_RC:-0}"
EOS
# T-3936 (P-36a): the provisioning script in its other-project mode, faked; it records each call with its env.
cat > "$SCU/p36a" <<'EOS'
#!/usr/bin/env bash
echo "$1 foreign=${W1_FOREIGN:-} project=${W1_PROJECT:-} dir=${W1_PROJECT_DIR:-} agents=${W1_PAIR:-}" >> "$FAKE_P36A_CALLS"
[ -z "${FAKE_P36A_ENVLOG:-}" ] || echo "$1 project=${W1_PROJECT:-} extra=${W1_BOOK_EXTRA-unset}" >> "$FAKE_P36A_ENVLOG"
case " ${FAKE_P36A_NOTREADY:-} " in *" ${W1_PROJECT:-} "*) [ "$1" = --check ] && { echo "  NOT READY  fake"; exit 1; } ;; esac
case "$1" in
    --check) echo "  ready      fake"; exit 0 ;;
    --apply) [ "${FAKE_P36A_APPLY_RC:-0}" = 0 ] || { echo "  FAILED  fake step"; exit 1; }
             [ -z "${FAKE_P36A_INSTANCE:-}" ] || echo "claude-117.fake" > "$FAKE_P36A_INSTANCE"
             if [ "${FAKE_P36A_DONE:-0}" = 1 ]; then echo "  skip    fake unchanged"; else echo "  OK      fake config written and verified: /x"; fi; exit 0 ;;
esac
exit 9
EOS
chmod +x "$SCU/p36a"
export RUNME_P36A_PROJECTS= RUNME_P36A_PROVISION="bash $SCU/p36a" FAKE_P36A_CALLS="$SCU/p36a-calls"
# T-3361 action 43: the canary pair. Default in this suite: the test user does not exist (the action then only
# settles the charter crontab). A fake provisioner; with FAKE_CANARY_FILES it writes the pair's settings files.
cat > "$SCU/canary" <<'EOS'
#!/usr/bin/env bash
echo "$1 project=${W1_PROJECT:-} dir=${W1_PROJECT_DIR:-} agents=${W1_PAIR:-} mint=${W1_MINT:-} rt=${W1_API_RT:-} user=${W1_SESSION_USER:-} work=${W1_SESSION_WORK:-} foreign=${W1_FOREIGN-unset} extra=${W1_BOOK_EXTRA-unset}" >> "$FAKE_CANARY_CALLS"
case "$1" in
    --has-sidecar) [ "${FAKE_CANARY_NOSIDECAR:-0}" = 1 ] && exit 1; exit 0 ;;
    --apply) [ "${FAKE_CANARY_APPLY_RC:-0}" = 0 ] || { echo "  FAILED  fake canary step"; exit 1; }
             if [ -n "${FAKE_CANARY_FILES:-}" ]; then
                 for a in $W1_PAIR; do
                     [ -e "$FAKE_CANARY_FILES/conf/$W1_PROJECT--$a.env" ] && continue
                     printf '%s\n' "$(printf '34%.0s' $(seq 32))" > "$FAKE_CANARY_FILES/keys/$a.pub"
                     echo "{\"agent\":\"$a\"}" > "$FAKE_CANARY_FILES/$a.json"
                     printf 'AGENT=%s\nSIDECAR_CONFIG=%s\nSIDECAR_BIN=%s\nTERMLINK_SIDECAR_STORE=%s\nTERMLINK_RUNTIME_DIR=%s\nTERMLINK_MAIN_PROJECT=%s\n' "$a" "$FAKE_CANARY_FILES/$a.json" "$FAKE_CANARY_BIN" "$FAKE_CANARY_FILES/store" "$W1_API_RT" "$W1_PROJECT" > "$FAKE_CANARY_FILES/conf/$W1_PROJECT--$a.env"
                     cp "$FAKE_CANARY_FILES/conf/$W1_PROJECT--$a.env" "$FAKE_CANARY_FILES/conf/termlink-sidecar@$W1_PROJECT--$a.service.env"
                 done
             fi
             if [ "${FAKE_CANARY_DONE:-0}" = 1 ]; then echo "  skip    fake unchanged"; else echo "  OK      fake config written and verified: /x"; fi; exit 0 ;;
esac
exit 9
EOS
chmod +x "$SCU/canary"
export RUNME_CANARY_ROOT="$SCU/canary-root" RUNME_CANARY_USER=fx-user RUNME_CANARY_PROVISION="bash $SCU/canary" RUNME_CANARY_HAS_USER=false FAKE_CANARY_CALLS="$SCU/canary-calls"
chmod +x "$SCU/w1" "$SCU/tl"
printf '/x/sidecar/claude-termlink.admin.sock\n' > "$SCU/admin.list"
export RUNME_W1_GO= RUNME_W1_PROVISION="bash $SCU/w1" FAKE_W1_CALLS="$SCU/w1-calls" \
       RUNME_SIDECAR_TL="$SCU/tl" RUNME_SIDECAR_ADMIN_LIST="$SCU/admin.list"
export RUNME_SIDECAR_UNIT_DIR="$SCU/units" RUNME_SIDECAR_ENV_DIR="$SCU/env" \
       RUNME_SIDECAR_SYSTEMCTL="$SCU/systemctl" RUNME_SIDECAR_SYSTEMD_RUN="$SCU/run-systemd"
# T-3303 action 8: a scratch Claude local-settings file, already carrying the
# env key by default (=> skip); never the real .claude/settings.local.json.
printf '{"permissions":{"allow":["Bash(ls:*)"]},"env":{"TERMLINK_AGENT_ID":"claude-termlink"}}\n' > "$TMP/claude-local.json"
export RUNME_CLAUDE_LOCAL_SETTINGS="$TMP/claude-local.json"
# Build seams: SKIP_BUILD means these are never used, but fixture mode requires
# every host default to be explicit. `false` as cargo can never build anything.
export RUNME_BUILD_STAMP_DIR="$TMP/build-stamps" RUNME_BUILD_REPO="$REPO_ROOT" RUNME_CARGO=false
export RUNME_SKIP_BUILD=1 RUNME_TERMLINK_SRC="$TMP/tl-new" RUNME_TERMLINK_DEST="$TMP/bin/termlink"
# T-3647 (action 4b): never the real systemctl or /proc. No units by default, so other
# cases see nothing from 4b; its own cases below set RUNME_W1_UNITS.
W1R="$TMP/w1r"; mkdir -p "$W1R/proc"
export RUNME_W1_UNITS="" RUNME_W1_SYSTEMCTL="$W1R/systemctl" RUNME_W1_PROC="$W1R/proc" RUNME_W1_BIN="$W1R/termlink-new"
# T-3789 action 22f: no restart request by default (=> skip); scratch request and log paths.
export RUNME_AEFM_UNIT="u-aef" RUNME_AEFM_REQUEST="$TMP/aefm.request" RUNME_AEFM_LOG="$TMP/aefm.log" RUNME_AEFM_BIN="$W1R/termlink-new"
# T-3651 (action 4c): scratch configs, sockets, status client and audit log; no re-pin recorded.
mkdir -p "$W1R/conf"
export RUNME_W1_REPIN_MAIN="" RUNME_W1_CONF_DIR="$W1R/conf" RUNME_W1_SOCK_DIR="$W1R/sock" \
       RUNME_W1_STATUS_TL="$W1R/status-tl" RUNME_W1_PIN_AUDIT="$W1R/repins.jsonl"
# T-3654 (action 4d): the project the W1 sidecars are given; scratch env files live in $W1R/conf.
export RUNME_W1_MAIN_PROJECT="010-termlink"
# T-3669 (action 4f): the declared state of the forward-once field trial; no units by default, so nothing happens.
export RUNME_FWD_TRIAL_STATE="on"
# T-3359 (action 4h): the declared state of the election switch; off by default, so nothing is created.
export RUNME_ELECT_STATE="off"
# T-3358 (action 4i): the declared state of the sender's ladder switch; off by default.
export RUNME_LADDER_STATE="off"
# T-3669 (action 4g): no key decision by default (=> skip).
export RUNME_FWD_ALLOW_ROWS=""
# T-3698 (action 4e): no release named by default (list-only); scratch release root and state;
# the REAL install.sh, fed from a local file:// "release" built in the 4e cases below.
export RUNME_REL_TAG="" RUNME_REL_ROOT="$TMP/rel-root" RUNME_REL_INSTALLER="$REPO_ROOT/install.sh" \
       RUNME_REL_BASE_URL="file://$TMP/rel-pub" RUNME_REL_STATE="$TMP/rel-state"
# T-3290: the hub-restart action must NEVER reach the real systemctl, /proc or
# /var/lib/termlink. A fake systemctl keeps MainPID in a state file; `restart`
# bumps the pid and points its fake /proc exe at the installed binary (or, with
# FAKE_HUB_RESTART_MODE, misbehaves). Default state: hub already on the installed
# binary, so ordinary cases see a skip.
H="$TMP/hub"; mkdir -p "$H/proc" "$H/rt"
printf 'secret-bytes' > "$H/rt/hub.secret"; printf 'cert-bytes' > "$H/rt/hub.cert.pem"
# T-3366: a running hub has its socket (runme reads the served id from it before migrating).
python3 -c 'import socket,sys; s=socket.socket(socket.AF_UNIX); s.bind(sys.argv[1])' "$H/rt/hub.sock"
cat > "$H/systemctl" <<'EOS'
#!/usr/bin/env bash
H="${FAKE_HUB_DIR:?}"; pid=$(cat "$H/pid")
case "$1" in
  # T-3587: NRestarts lives in a file (default 0, so other cases skip action 5b);
  # reset-failed zeroes it unless FAKE_HUB_RESET_STICKY=1.
  show) if [ "${3:-}" = "NRestarts" ]; then cat "$H/nrestarts" 2>/dev/null || echo 0
        elif [ "${3:-}" = "User" ]; then echo "${FAKE_HUB_USER:-}"   # T-3366: the unit's User (empty = root)
        elif [ "${FAKE_HUB_NOPID:-0}" = 1 ]; then echo ""; else echo "$pid"; fi ;;
  reset-failed) echo reset-failed >> "$H/resets"; [ "${FAKE_HUB_RESET_STICKY:-0}" = 1 ] || echo 0 > "$H/nrestarts" ;;
  is-active) echo "${FAKE_HUB_ACTIVE:-active}" ;;
  restart)
    echo restart >> "$H/restarts"
    case "${FAKE_HUB_RESTART_MODE:-ok}" in
      fail) exit 1 ;;
      rotate) printf 'new-secret' > "$H/rt/hub.secret" ;;
      reid) printf 'ffffffffffffffff\n' > "$H/rt/hub.id" ;;   # T-3366: an id that changed
    esac
    n=$((pid+1)); echo "$n" > "$H/pid"; mkdir -p "$H/proc/$n"
    ln -sfn "${FAKE_HUB_NEW_EXE:-$FAKE_HUB_BIN}" "$H/proc/$n/exe"
    if [ -n "${FAKE_HUB_MOUNTINFO:-}" ]; then printf '%s\n' "$FAKE_HUB_MOUNTINFO" > "$H/proc/$n/mountinfo"; fi ;;
esac
EOS
chmod +x "$H/systemctl"
cat > "$H/hubbin" <<'EOS'
#!/usr/bin/env bash
[ "$1" = "--version" ] && { echo "termlink 9.9.9"; exit 0; }
if [ "$1 $2" = "hub status" ]; then
    # T-3450: FAKE_HUB_STATUS_LAG=N reports "stopped" for the first N reads (the new hub has not
    # written its pidfile yet), then running.
    n=$(( $(cat "$FAKE_HUB_DIR/status-reads" 2>/dev/null || echo 0) + 1 )); echo "$n" > "$FAKE_HUB_DIR/status-reads"
    if [ "$n" -le "${FAKE_HUB_STATUS_LAG:-0}" ]; then echo '{"ok":true,"status":"stopped"}'; exit 0; fi
    echo "{\"ok\":true,\"pid\":$(cat "$FAKE_HUB_DIR/pid"),\"status\":\"running\"}"; exit 0
fi
# T-3366: `sidecar hub-id` serves hub.id (FAKE_SERVED overrides: the id the RUNNING hub serves).
if [ "$1 $2" = "sidecar hub-id" ]; then
    rt="$(dirname "$4")"
    if [ "${FAKE_SERVED_NONE:-0}" = 1 ]; then echo "hub-id: the hub at $4 states no hub_id" >&2; exit 2; fi
    if [ -n "${FAKE_SERVED:-}" ]; then echo "$FAKE_SERVED"; exit 0; fi
    [ -s "$rt/hub.id" ] && { tr -d '\n' < "$rt/hub.id"; echo; exit 0; }
    echo cacc73ea32b121dd; exit 0
fi
# T-3366: `hub adopt-id`. FAKE_HUB_ADOPT: ok (default: the real rules — both files absent: write
# both; both present: kept; one missing: refuse; --expect mismatch: refuse, write nothing),
# none (pre-T-3366 binary), broken (probe fails), refuse (exit 1), noop (exit 0, writes nothing).
# FAKE_HUB_KEY_UID: chown the written key to this uid.
if [ "$1 $2" = "hub adopt-id" ]; then
    case "${FAKE_HUB_ADOPT:-ok}" in
      none) echo "error: unrecognized subcommand 'adopt-id'" >&2; exit 2 ;;
      broken) echo "error while loading shared libraries" >&2; exit 127 ;;
    esac
    [ "${3:-}" = "--help" ] && exit 0
    [ "${FAKE_HUB_ADOPT:-ok}" = refuse ] && { echo "hub adopt-id: hub.id unreadable or malformed" >&2; exit 1; }
    rt="${TERMLINK_RUNTIME_DIR:?}"; dry=0; expect=""
    shift 2; while [ $# -gt 0 ]; do case "$1" in --dry-run) dry=1 ;; --expect) expect="$2"; shift ;; esac; shift; done
    if [ "$dry" = 1 ]; then echo "hub.id cacc73ea32b121dd would write from the current certificate in $rt"; exit 0; fi
    [ "${FAKE_HUB_ADOPT:-ok}" = noop ] && exit 0
    echo adopt >> "$FAKE_HUB_DIR/adopts"
    if [ -s "$rt/hub.id" ] && [ -s "$rt/hub.signing.key" ]; then
        id=$(tr -d '\n' < "$rt/hub.id")
        [ -z "$expect" ] || [ "$expect" = "$id" ] || { echo "hub adopt-id: hub.id would be $id but the hub serves $expect; nothing written" >&2; exit 1; }
        echo "hub.id $id kept (already present) in $rt"; echo "hub.signing.key kept (ed25519:fake)"; exit 0
    fi
    if [ -s "$rt/hub.id" ] || [ -s "$rt/hub.signing.key" ]; then echo "hub adopt-id: a migrated hub lost a file; adopt-id does not re-mint or re-key" >&2; exit 1; fi
    [ -z "$expect" ] || [ "$expect" = cacc73ea32b121dd ] || { echo "hub adopt-id: hub.id would be cacc73ea32b121dd but the hub serves $expect; nothing written" >&2; exit 1; }
    printf 'cacc73ea32b121dd\n' > "$rt/hub.id"; printf '%064d\n' 0 > "$rt/hub.signing.key"; chmod 600 "$rt/hub.signing.key"
    [ -n "${FAKE_HUB_KEY_UID:-}" ] && chown "$FAKE_HUB_KEY_UID" "$rt/hub.signing.key"
    echo "hub.id cacc73ea32b121dd wrote from the current certificate in $rt"; echo "hub.signing.key generated (ed25519:fake)"
    exit 0
fi
exit 0
EOS
chmod +x "$H/hubbin"
hub_state() { # hub_state <pid> <exe-target>
    echo "$1" > "$H/pid"; mkdir -p "$H/proc/$1"; ln -sfn "$2" "$H/proc/$1/exe"; rm -f "$H/restarts" "$H/status-reads"
    printf 'secret-bytes' > "$H/rt/hub.secret"
}
export FAKE_HUB_DIR="$H" FAKE_HUB_BIN="$H/hubbin"
export RUNME_HUB_SYSTEMCTL="$H/systemctl" RUNME_HUB_PROC="$H/proc" RUNME_HUB_RUNTIME_DIR="$H/rt" \
       RUNME_HUB_BIN="$H/hubbin" RUNME_HUB_WAIT_SECS=2
hub_state 100 "$H/hubbin"
# T-3299 action 5a: tracked vs installed unit (identical by default => skip);
# NEVER the real /etc/systemd/system unit. RW path is a scratch dir checked
# against the fake hub's mountinfo.
printf 'unit-v1\n' > "$H/unit.src"; cp "$H/unit.src" "$H/unit.dest"; mkdir -p "$H/rwpool"
export RUNME_HUB_UNIT_SRC="$H/unit.src" RUNME_HUB_UNIT_DEST="$H/unit.dest" RUNME_HUB_RW_PATH="$H/rwpool"
# T-3290 action 6: the fleet upgrade must NEVER reach the real fleet. Fake fleet
# doctor reads a hub version from a state file; fake deploy records the call and
# (FAKE_DEPLOY_MODE) sets the new version, fails, or rotates the secret; fake tofu
# honours FAKE_TOFU_RC. The fake musl binary reports the same version as tl-new.
F="$TMP/fleet"; mkdir -p "$F"
cat > "$F/doctor" <<'EOS'
#!/usr/bin/env bash
v=$(cat "$FAKE_FLEET_DIR/ver"); st=$(cat "$FAKE_FLEET_DIR/status" 2>/dev/null || echo ok)
id=$(cat "$FAKE_FLEET_DIR/hubid" 2>/dev/null || echo cacc73ea32b121dd)
echo "{\"hubs\":[{\"hub\":\"fake-hub\",\"address\":\"10.0.0.1:9100\",\"hub_version\":\"$v\",\"status\":\"$st\",\"hub_id\":\"$id\"}]}"
EOS
# The swap (not the staging) changes the served version: via the fake remote's
# install+restart when the hub has a unit (FAKE_UNIT=1), else via --swap-restart.
cat > "$F/swap" <<'EOS'
#!/usr/bin/env bash
case "${FAKE_DEPLOY_MODE:-ok}" in
  auth) echo "9.9.9" > "$FAKE_FLEET_DIR/ver"; echo "auth-mismatch" > "$FAKE_FLEET_DIR/status" ;;
  nochange) : ;;
  reid) echo "9.9.9" > "$FAKE_FLEET_DIR/ver"; echo ffffffffffffffff > "$FAKE_FLEET_DIR/hubid" ;;
  *) echo "9.9.9" > "$FAKE_FLEET_DIR/ver" ;;
esac
EOS
cat > "$F/deploy" <<'EOS'
#!/usr/bin/env bash
echo "$*" >> "$FAKE_FLEET_DIR/deploys"
[ "${FAKE_DEPLOY_MODE:-ok}" = "fail" ] && exit 4
case " $* " in *" --swap-restart "*) bash "$FAKE_FLEET_DIR/swap" ;; esac
exit 0
EOS
cat > "$F/remote" <<'EOS'
#!/usr/bin/env bash
# T-3615 action 23: the rollup's probe/install run LOCALLY against scratch paths (the
# RUNME_REMOTE_ROLLUP_* seams), with every rollup input seamed, so nothing real is read
# or written. Logged apart so action 6's "dry run sent no remote command" check holds.
# T-3615 actions 22b/24: token and secret commands run as the fleet host's root, whose HOME is
# scratch ($F/tok-remote/root); logged apart (they carry a fake token, never a real one).
case "$2" in *RUNME-TOKEN-*|*RUNME-SECRET-*)
    echo "$2" >> "$FAKE_FLEET_DIR/tok-cmds"
    [ "${FAKE_TOK_DOWN:-0}" = "1" ] && exit 3
    HOME="$FAKE_FLEET_DIR/tok-remote/root" bash -c "$2"
    exit $? ;;
esac
case "$2" in *RUNME-ROLLUP*)
    echo "$2" >> "$FAKE_FLEET_DIR/rollup-cmds"
    [ "${FAKE_RR_DOWN:-0}" = "1" ] && exit 3
    TELEMETRY_QUEUE_LOG=/nonexistent TELEMETRY_RECONNECT_LOG=/nonexistent TELEMETRY_BREAKER_LOG=/nonexistent \
    TELEMETRY_OUTAGE_SAMPLES=/nonexistent TELEMETRY_INVOCATION_SINKS=/nonexistent TELEMETRY_DISPATCH_DIRS=/nonexistent \
    TELEMETRY_CLOSE_STATES=/nonexistent TELEMETRY_VERDICTS=/nonexistent TELEMETRY_APPLIED=/nonexistent \
    TELEMETRY_STANDING_UNITS_JSON="$FAKE_FLEET_DIR/rr-units" TELEMETRY_QUEUE_STATUS_JSON="$FAKE_FLEET_DIR/rr-qs" \
    TELEMETRY_USER_HOMES="" TELEMETRY_PROJECT_ROOT=none TELEMETRY_STANDING_STATE="$FAKE_FLEET_DIR/rr-nrestarts" \
    TERMLINK_RUNTIME_DIR="$FAKE_FLEET_DIR/rr-runtime" bash -c "$2"
    exit $? ;;
esac
echo "$2" >> "$FAKE_FLEET_DIR/remote-cmds"
case "$2" in
  *"hub adopt-id"*)   # T-3366: FAKE_FLEET_ADOPT na (default: pre-T-3366 binary) | ok | nort | other | fail
    case "${FAKE_FLEET_ADOPT:-na}" in
      na) echo RUNME-ADOPT-NA ;;
      ok) echo "RUNME-ADOPT-LINE hub.id cacc73ea32b121dd kept (already present) in /var/lib/termlink"; echo "RUNME-ADOPT-OK cacc73ea32b121dd /var/lib/termlink" ;;
      other) echo "RUNME-ADOPT-OK 0123456789abcdef /var/lib/termlink" ;;
      nort) echo RUNME-ADOPT-NORT ;;
      refused) echo "RUNME-ADOPT-REFUSED Error: hub adopt-id: hub.id would be 0123456789abcdef but the hub serves cacc73ea32b121dd; nothing written" ;;
      uid) echo RUNME-ADOPT-UID ;;
      fail) echo "hub adopt-id: hub.id unreadable or malformed"; exit 1 ;;
    esac ;;
  *"t3311-sweep.conf"*)   # T-3311 action 21: drop-in + restart; must match BEFORE the plain unit probe
    [ "${FAKE_UNIT:-1}" = "1" ] || { echo NO-UNIT; exit 0; }
    [ "${FAKE_SWEEP_APPLIES:-1}" = "1" ] && echo 3600 > "$FAKE_SWEEP_FILE"
    echo RUNME-SWEEP-OK ;;
  *"systemctl cat termlink-hub"*) [ "${FAKE_UNIT:-1}" = "1" ] && echo "/usr/local/bin/termlink" ;;
  *"systemctl restart termlink-hub"*)
    [ "${FAKE_SWAP_CONFIRM:-1}" = "1" ] || { echo "install: cannot create regular file: Text file busy"; exit 1; }
    bash "$FAKE_FLEET_DIR/swap"; echo RUNME-SWAP-OK ;;
esac
EOS
cat > "$F/tofu" <<'EOS'
#!/usr/bin/env bash
exit "${FAKE_TOFU_RC:-0}"
EOS
cp "$TMP/tl-new" "$F/musl"
chmod +x "$F/doctor" "$F/deploy" "$F/tofu" "$F/musl" "$F/swap" "$F/remote"
fleet_state() { echo "$1" > "$F/ver"; echo ok > "$F/status"; rm -f "$F/deploys" "$F/remote-cmds" "$F/hubid"; }
export FAKE_FLEET_DIR="$F" RUNME_FLEET_HUBS=fake-hub RUNME_MUSL_SRC="$F/musl" \
       RUNME_FLEET_DEPLOY="$F/deploy" RUNME_FLEET_DOCTOR="$F/doctor" RUNME_TOFU="$F/tofu" RUNME_FLEET_WAIT_SECS=2 \
       RUNME_FLEET_REMOTE="$F/remote"
# T-3615 action 23 + 22b/24: the "remote" termlink. channel list/post authenticate the way the
# real CLI does: the profile at --hub in $HOME/.termlink/hubs.toml; a secret_file wins (a missing
# file is an error), else token_file, else nothing. Each call logs which credential it used, so a
# case can assert the TOKEN was what authenticated. FAKE_RR_AUTH_RC overrides `channel list`;
# FAKE_TOK_POST_FAIL=1 makes a post come back queued, not accepted.
echo none > "$F/rr-units"; echo '{}' > "$F/rr-qs"; mkdir -p "$F/rr-cron"
cat > "$F/rr-tl" <<'EOS'
#!/usr/bin/env bash
hub=""; a=("$@"); for ((i = 0; i < ${#a[@]}; i++)); do [ "${a[$i]}" = --hub ] && hub="${a[$((i + 1))]}"; done
cred() { python3 - "$HOME/.termlink/hubs.toml" "$hub" <<'P'
import os, re, sys
try:
    t = open(sys.argv[1]).read()
except OSError:
    print("none"); sys.exit()
for sec in re.split(r'(?m)^\[', t)[1:]:
    kv = dict(re.findall(r'(?m)^(\w+)\s*=\s*"([^"]*)"', sec))
    if kv.get("address") != sys.argv[2]:
        continue
    if "secret_file" in kv:
        ok = os.path.exists(os.path.expanduser(kv["secret_file"])) and not os.environ.get("FAKE_SECRET_STALE")
        print("secret" if ok else "none"); break
    print("token" if kv.get("token_file") and os.path.exists(kv["token_file"]) else "none"); break
else:
    print("none")
P
}
case "$1 $2" in
  "channel list")
    [ -n "${FAKE_RR_AUTH_RC:-}" ] && exit "$FAKE_RR_AUTH_RC"
    c="$(cred)"; echo "list $c $HOME" >> "$FAKE_FLEET_DIR/tok-auth"; [ "$c" != none ]; exit $? ;;
  "channel post")
    c="$(cred)"; echo "post $c $HOME" >> "$FAKE_FLEET_DIR/tok-auth"
    [ "$c" = none ] && { echo "auth failed" >&2; exit 1; }
    [ "${FAKE_TOK_POST_FAIL:-0}" = 1 ] && { echo "Queued to $3 (offline)"; exit 0; }
    echo "Posted to $3 — offset=7"; exit 0 ;;
  "channel queue-status") echo '{}' ;;
  "identity show") echo '{"action":"loaded","fingerprint":"0123456789abcdef","ok":true}' ;;
esac
exit 0
EOS
# The .107 side: a fake mint (a fresh fake token per call, logged) and a fake local termlink.
cat > "$F/tok-mint" <<'EOS'
#!/usr/bin/env bash
[ "${FAKE_MINT_FAIL:-0}" = 1 ] && { echo "cannot read hub.secret" >&2; exit 1; }
out=""; while [ $# -gt 0 ]; do [ "$1" = --out ] && out="$2"; shift; done
echo "fake-token-$(date +%s%N)-$RANDOM" > "$out"; chmod 600 "$out"
echo mint >> "$FAKE_FLEET_DIR/tok-mints"
echo "{\"ok\":true,\"out\":\"$out\",\"scope\":\"${FAKE_MINT_SCOPE:-interact}\",\"expires_at\":$(( $(date +%s) + ${FAKE_MINT_TTL:-604800} )),\"ttl_secs\":604800,\"clamped\":true}"
EOS
printf '#!/usr/bin/env bash\necho "$*" >> "$FAKE_FLEET_DIR/tok-local"\nexit 0\n' > "$F/tok-ltl"
chmod +x "$F/rr-tl" "$F/tok-mint" "$F/tok-ltl"
TR="$F/tok-remote/root"   # the fleet host's root HOME, in scratch
tok_reset() {  # a host holding .107's secret in its profile, no token yet; .107 has no record
    rm -rf "$F/tok-remote" "$F/tok-state" "$F/tok-auth" "$F/tok-mints" "$F/tok-cmds"
    mkdir -p "$TR/.termlink/secrets" "$F/tok-refs"
    echo "fixture-not-a-secret" > "$TR/.termlink/secrets/107-hub.hex"; chmod 600 "$TR/.termlink/secrets/107-hub.hex"
    printf '# fleet host hubs.toml (fixture)\n[hubs.local]\naddress = "127.0.0.1:9100"\nsecret_file = "/nonexistent/local.hex"\n\n[hubs.home-107]\naddress = "192.168.10.107:9100"\nsecret_file = "%s"\nscope = "interact"\n' \
        "$TR/.termlink/secrets/107-hub.hex" > "$TR/.termlink/hubs.toml"
}
tok_reset
export RUNME_TOKEN_REMINT="bash $REPO_ROOT/scripts/fleet-token-remint.sh" RUNME_TOKEN_STATE_DIR="$F/tok-state" \
       RUNME_TOKEN_MINT="$F/tok-mint" RUNME_TOKEN_LOCAL_TL="$F/tok-ltl" RUNME_HUB_RUNTIME_DIR="${RUNME_HUB_RUNTIME_DIR:-$F/tok-rt}" \
       RUNME_TOKEN_REMOTE_TOKEN="$TR/.termlink/secrets/107-hub.token" RUNME_TOKEN_REMOTE_HOME="$TR/.termlink/token-only-home" \
       RUNME_TOKEN_REMOTE_HUBS="$TR/.termlink/hubs.toml" RUNME_TOKEN_REMOTE_ID="$TR/.termlink" \
       RUNME_TOKEN_REMOTE_OWNER="$(id -un)" RUNME_SECRET_REMOVAL_HUBS="" RUNME_SECRET_REF_DIRS="$F/tok-refs"
# T-3756 action 22c: the local design user is the fixture's own user with a scratch home. The
# "runuser" is a fake that logs its ARGV (the token must never be in it) and runs the stdin
# script with HOME = that home; FAKE_LT_DOWN=1 makes it answer nothing. The user's PATH termlink
# is a canned old 0.11 build.
LTU="$(id -un)"; LH="$F/lt-home"
cat > "$F/lt-run" <<'EOS'
#!/usr/bin/env bash
echo "argv: $*" >> "$FAKE_FLEET_DIR/lt-argv"
[ "${FAKE_LT_DOWN:-0}" = 1 ] && { cat >/dev/null; exit 3; }
HOME="$2" bash -s
EOS
printf '#!/usr/bin/env bash
echo /home/u/.local/bin/termlink
echo "termlink 0.11.931"
echo TOKEN-FILE-NO
' > "$F/lt-pathtl"
chmod +x "$F/lt-run" "$F/lt-pathtl"
lt_reset() {  # the user's own hubs.toml: two profiles and its old secret copy; no token, no record
    rm -rf "$LH"; rm -f "$F/tok-state/local-$LTU.state" "$F/lt-argv"; mkdir -p "$LH/.termlink/secrets"
    echo "fixture-user-secret-copy" > "$LH/.termlink/secrets/hub.secret"; chmod 600 "$LH/.termlink/secrets/hub.secret"
    printf '# user hubs.toml (fixture)\n[hubs.ring20]\naddress = "192.168.10.122:9100"\nsecret_file = "/nonexistent/x.hex"\n\n[hubs.home]\naddress = "192.168.10.107:9100"\nsecret_file = "%s"\n' \
        "$LH/.termlink/secrets/hub.secret" > "$LH/.termlink/hubs.toml"
}
lt_reset
export RUNME_LOCALTOK_USER="$LTU" RUNME_LOCALTOK_HOME="$LH" RUNME_LOCALTOK_RUN="$F/lt-run" \
       RUNME_LOCALTOK_TL="$F/rr-tl" RUNME_LOCALTOK_PATHTL="$F/lt-pathtl"
# T-3781 action 22e: the hub link of the same scratch user, in its own scratch home. Its own fake
# mint (logged to hl-mints, so 22b/22c mint counts are untouched), a fake "runuser" that logs its
# ARGV and runs the stdin script with HOME = that home (FAKE_HL_DOWN=1: no answer), and a fake
# user-side termlink whose `register --json` prints a linked record with owner FAKE_HL_OWNER
# (default: the user) and stays up until killed. Every other case sees a verified, unchanged,
# not-yet-due link (skip), so 22e never mints or fails outside its own cases.
HLH="$F/hl-home"; HLS="$F/hl-state"
cat > "$F/hl-mint" <<'EOS'
#!/usr/bin/env bash
[ "${FAKE_HL_MINT_FAIL:-0}" = 1 ] && exit 1
args="$*"
out=""; while [ $# -gt 0 ]; do [ "$1" = --out ] && out="$2"; shift; done
echo "fake-claim-token-$(date +%s%N)-$RANDOM" > "$out"; chmod 600 "$out"
echo "mint $args" >> "$FAKE_FLEET_DIR/hl-mints"
echo "{\"ok\":true,\"out\":\"$out\",\"scope\":\"observe\",\"expires_at\":$(( $(date +%s) + 604800 ))}"
EOS
cat > "$F/hl-run" <<'EOS'
#!/usr/bin/env bash
echo "argv: $*" >> "$FAKE_FLEET_DIR/hl-argv"
[ "${FAKE_HL_DOWN:-0}" = 1 ] && { cat >/dev/null; exit 3; }
HOME="$2" bash -s
EOS
cat > "$F/hl-tl" <<'EOS'
#!/usr/bin/env bash
[ "${1:-}" = register ] || exit 0
echo "{\"ok\":true,\"hub_link\":{\"owner\":\"${FAKE_HL_OWNER:-$(id -un)}\",\"name\":\"x\"}}"
echo "register $HOME" >> "$FAKE_FLEET_DIR/hl-registers"
exec sleep 30
EOS
chmod +x "$F/hl-mint" "$F/hl-run" "$F/hl-tl"
hl_skip_state() {  # a verified link on record matching the installed files, 5 days left
    rm -rf "$HLH" "$HLS"; mkdir -p "$HLH/.termlink" "$HLS"
    echo "fixture-claim-token" > "$HLH/.termlink/hub-register.token"; chmod 600 "$HLH/.termlink/hub-register.token"
    echo "127.0.0.1:9100" > "$HLH/.termlink/hub-register.addr"
    printf 'expires_at=%s\ntoken_sha256=%s\n' "$(( $(date +%s) + 432000 ))" "$(sha256sum < "$HLH/.termlink/hub-register.token" | cut -d' ' -f1)" > "$HLS/$LTU.state"
}
hl_skip_state
export RUNME_HUBLINK_USER="$LTU" RUNME_HUBLINK_HOME="$HLH" RUNME_HUBLINK_RUN="$F/hl-run" \
       RUNME_HUBLINK_MINT="$F/hl-mint" RUNME_HUBLINK_STATE_DIR="$HLS" RUNME_HUBLINK_TL="$F/hl-tl"
# T-3758 action 22d: the user's scratch home holds the old 0.11.931 copy in ~/.local/bin (mode 750).
# The fake "runuser" logs its argv and runs the stdin script with HOME = that home and a login-like
# PATH: ~/bin, ~/.local/bin, ~/.cargo/bin (T-3762), then the "system" dir with the current fake termlink (0.12.77), whose
# `channel list` logs who called it and exits FAKE_STL_AUTH_RC. FAKE_STL_DOWN=1 answers nothing.
SH="$F/stl-home"; SSYS="$F/stl-sys"; mkdir -p "$SSYS"
cat > "$F/stl-run" <<'EOS'
#!/usr/bin/env bash
echo "argv: $*" >> "$FAKE_FLEET_DIR/stl-argv"
[ "${FAKE_STL_DOWN:-0}" = 1 ] && { cat >/dev/null; exit 3; }
sys="$FAKE_STL_SYS:"; [ "${FAKE_STL_NOSYS:-0}" = 1 ] && sys=""   # T-3762: no current termlink on PATH
HOME="$2" PATH="$2/bin:$2/.local/bin:$2/.cargo/bin:${sys}$2/after:/usr/bin:/bin" bash -s
EOS
cat > "$SSYS/termlink" <<'EOS'
#!/usr/bin/env bash
[ "${1:-}" = --version ] && { echo "termlink 0.12.77"; exit 0; }
[ "${1:-} ${2:-}" = "channel list" ] && { echo "list $HOME $*" >> "$FAKE_FLEET_DIR/stl-auth"; exit "${FAKE_STL_AUTH_RC:-0}"; }
exit 0
EOS
chmod +x "$F/stl-run" "$SSYS/termlink"
stl_old() { printf '#!/usr/bin/env bash\necho "termlink %s"\n' "$1" > "$2"; chmod 750 "$2"; }   # <version> <path>
stl_reset() { rm -rf "$SH" "$F/stl-argv" "$F/stl-auth"; mkdir -p "$SH/.local/bin"; stl_old 0.11.931 "$SH/.local/bin/termlink"; }
stl_reset
export FAKE_STL_SYS="$SSYS" RUNME_STALETL_RUN="$F/stl-run" RUNME_STALETL_HOME="$SH" RUNME_STALETL_CUR="$SSYS/termlink"
# The install cases run with the recorded ruling (Q3 = A); the held default has its own case
# (RUNME_ROLLUP_CREDENTIAL_DECISION set but empty).
export RUNME_ROLLUP_CREDENTIAL_DECISION="fixture: decided"
export RUNME_ROLLUP_SRC="$REPO_ROOT/scripts/telemetry-rollup.sh" RUNME_REMOTE_ROLLUP_ROOT="$F/rr-root" \
       RUNME_REMOTE_ROLLUP_CRON="$F/rr-cron/termlink-telemetry-rollup" RUNME_REMOTE_TL="$F/rr-tl"
fleet_state 9.9.9
# T-3297 action 7: the zombie reap must NEVER see or signal a real process. A
# fake detector prints canned JSON (FAKE_ZOMBIES: "pid:name ..."), a fake /proc
# holds cmdline files, and a fake kill deletes the pid's /proc entry (the process
# "exits") unless it is listed in FAKE_STUCK.
Z="$TMP/zombie"; mkdir -p "$Z/proc"
cat > "$Z/detect" <<'EOS'
#!/usr/bin/env bash
python3 - "${FAKE_ZOMBIES:-}" <<'EOP'
import json,sys
zs=[]
for tok in sys.argv[1].split():
    pid,name=tok.split(":",1); zs.append({"pid":int(pid),"name":name,"age_s":200000,"tmux_session":"tl-"+name})
print(json.dumps({"zombie":zs}))
EOP
EOS
cat > "$Z/kill" <<'EOS'
#!/usr/bin/env bash
pid="${!#}"; echo "$pid" >> "$FAKE_ZOMBIE_DIR/killed"
case " ${FAKE_STUCK:-} " in *" $pid "*) exit 0 ;; esac
rm -rf "$FAKE_ZOMBIE_DIR/proc/$pid"
EOS
chmod +x "$Z/detect" "$Z/kill"
zombie_proc() { # zombie_proc <pid> <name>  -> fake /proc/<pid>/cmdline for a register session
    mkdir -p "$Z/proc/$1"; printf '/root/.cargo/bin/termlink\0register\0--name\0%s\0--shell\0' "$2" > "$Z/proc/$1/cmdline"; }
zombie_reset() { rm -rf "$Z/proc" "$Z/killed"; mkdir -p "$Z/proc"; }
export FAKE_ZOMBIE_DIR="$Z" RUNME_ZOMBIE_DETECT="$Z/detect" RUNME_ZOMBIE_PROC="$Z/proc" \
       RUNME_ZOMBIE_KILL="$Z/kill" RUNME_ZOMBIE_WAIT_SECS=1 FAKE_ZOMBIES=""
# T-3273: logs go to scratch (world-writable so the non-root case logs here too).
mkdir -p "$TMP/logs" && chmod 1777 "$TMP/logs"
export RUNME_LOG_DIR="$TMP/logs"
# T-3571: no wall-clock polling waits in fixture runs (the fakes change state per call).
export RUNME_NAP=0

echo "T-3052 runme.sh fixtures"
echo ""

# ---------------------------------------------------------------------------
# 1-2. --dry-run reports intent and changes NOTHING. This is the mode a human
#      reads before granting root, so it must never have a side effect.
# ---------------------------------------------------------------------------
out=$(run --dry-run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "would install"; then ok "--dry-run reports what it would install"
else bad "--dry-run reports intent" "rc=$rc: $out"; fi
if [ -z "$(ls -A "$TMP/cron")" ]; then ok "--dry-run wrote nothing"
else bad "--dry-run wrote nothing" "$(ls -A "$TMP/cron")"; fi
# T-3272: dry-run names each approved close and performs none.
if echo "$out" | grep_all "would close T-3132" && [ "$(ls "$TMP/tasks/active" | grep -cE '^T-31(32|28|30)-')" = "3" ] && [ -z "$(ls -A "$TMP/tasks/completed")" ]; then
    ok "--dry-run reports the approved closes and closes nothing"
else bad "--dry-run closes nothing" "$(ls "$TMP/tasks/active" "$TMP/tasks/completed"): $out"; fi
if echo "$out" | grep_all "would record T-9284 = go" && ! grep -q '^\*\*Decision\*\*' "$TMP/tasks/active/T-9284-fixture.md"; then
    ok "--dry-run reports the approved decision and records nothing"
else bad "--dry-run decision" "$out"; fi
if echo "$out" | grep_all "would install $TMP/tl-new" && cmp -s "$TMP/tl-old" "$TMP/bin/termlink"; then
    ok "--dry-run reports the termlink install and replaces nothing"
else bad "--dry-run termlink install" "$out"; fi
# T-3273: the run left a readable log — full output, header, rc line — and
# latest.log resolves to it. The agent reads this after the operator runs it.
LOGF="$TMP/logs/latest.log"
if [ -f "$LOGF" ] && grep -q '^=== runme.sh start .*args=\[--dry-run\]' "$LOGF" \
   && grep -q 'would close T-3132' "$LOGF" && grep -q '=== runme.sh finished rc=0' "$LOGF"; then
    ok "every run is logged: header + full output + rc line, via latest.log"
else bad "run is logged" "$(ls -la "$TMP/logs"; cat "$LOGF" 2>/dev/null | head -5)"; fi
if echo "$out" | grep_all "^log: $TMP/logs/runme-"; then ok "the log's full path is printed to the operator"
else bad "log path printed" "$out"; fi

# T-3574: one run at a time. The lock lives in the (scratch) log dir.
LOCK="$TMP/logs/.runme.lock"
if [ ! -e "$LOCK" ]; then ok "lock: a finished run leaves no lock behind"
else bad "lock: released at exit" "$(ls -la "$LOCK")"; fi
# A live runme.sh holds the lock: a second start refuses, applies nothing and leaves
# latest.log on the running run's log.
bash -c 'exec -a runme.sh sleep 60' & HOLDER=$!
mkdir -p "$LOCK"; echo "$HOLDER" > "$LOCK/pid"; echo "$TMP/logs/the-running-one.log" > "$LOCK/log"
before="$(readlink "$TMP/logs/latest.log")"
out=$(run --dry-run); rc=$?
if [ "$rc" = "2" ] && echo "$out" | grep_all "already in progress (pid $HOLDER, log $TMP/logs/the-running-one.log)" \
   && ! echo "$out" | grep_all "would install" && [ "$(readlink "$TMP/logs/latest.log")" = "$before" ] \
   && grep -q "already in progress (pid $HOLDER" "$TMP/logs/refused.log" && [ -d "$LOCK" ]; then
    ok "lock: a second start refuses (exit 2), names the holder, does nothing, keeps latest.log"
else bad "lock: second start refused" "rc=$rc latest=$(readlink "$TMP/logs/latest.log") before=$before: $out"; fi
kill "$HOLDER" 2>/dev/null; wait "$HOLDER" 2>/dev/null
# The holder is gone: the lock is stale and is taken over, then released at exit.
out=$(run --dry-run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "taking over a stale lock (pid $HOLDER is gone)" && [ ! -e "$LOCK" ]; then
    ok "lock: a stale lock (holder gone) is taken over and released"
else bad "lock: stale takeover" "rc=$rc: $out"; fi
# Control for the name check: a live process that is NOT a runme.sh (pid reuse) is stale too.
sleep 60 & OTHER=$!
mkdir -p "$LOCK"; echo "$OTHER" > "$LOCK/pid"
out=$(run --dry-run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "taking over a stale lock (pid $OTHER" && [ ! -e "$LOCK" ]; then
    ok "lock: a live pid that is not a runme.sh does not hold the lock (pid reuse)"
else bad "lock: pid-reuse control" "rc=$rc: $out"; fi
kill "$OTHER" 2>/dev/null; wait "$OTHER" 2>/dev/null

# T-3237: cases 3-9 perform a REAL run, and runme.sh refuses non-root by design
# (case 11 pins that). A GitHub runner is non-root, so there these cases can only
# fail on the refusal they are not testing. Skip them ONLY when CI is set AND we
# are not root (T-3234 pattern) — non-root anywhere else still fails loudly.
# T-3443: no longer skipped — RUNME_FIXTURE_ALLOW_NONROOT lets fixture mode run as
# a non-root CI user, so cases 3-9 are asserted everywhere.
REAL_RUN=1
# The summary's already-done count is derived from runme.sh itself, never a literal:
# a literal went stale when T-3068 added a third crontab and failed on every host.
EXPECT_N=$(( $(grep -c '^install_crontab ' "$RUNME") + $(printf '%s\n' "$RUNME_TEST_CLOSES" | grep -c '|') + $(printf '%s\n' "$RUNME_TEST_APPROVED_DECISIONS" | grep -c '|')  + 75 ))   # +1 caller check already logging (T-4097 action 52); +1 estate ring20 seats already declared (T-4099 action 51); +1 duplicate pickup cron already gone (T-2870 action 48); +1 legacy-usage evidence already taken (T-1415 action 46); +1 no refs/replace refs left (T-1799 action 44); +3 canary action 43 without the test user: merged charter crontab identical, no separate sentence cron file, test user absent (T-3361); +1 no project declared for P-36a (T-3936 action 17a); +1 no key decision recorded (T-3669 action 4g); +2 main session socket: config key already set + no live main session (T-3882 action 42); +2 Homebrew tap repo + secret already in place (T-3879 action 41); +1 W1 prompt origin waits for 11a (T-3852 action 40); +1 origin reporting off, no go (T-3850 action 39); +1 no W1 units for P-24 (T-3708 action 38); +1 no W1 units for P-12 (T-3700 action 37); +2 no W1 units for P-31 (T-3713 actions 35, 36); +1 no stray key-card store (T-3822 action 34); +1 no revocation ruled on (T-3703 action 33); +1 restatement accepted (T-3814 action 32); +1 per-project tmux switch (T-3806 action 31); +1 T-3800 widening (T-3812 action 30); +1 podman install (T-3811 action 29); +1 aef-meter restart request (T-3789 action 22f); +1 hub link (T-3781 action 22e); +1 vendored framework at be.49 (T-3778 action 11a); +1 stale user termlink moved aside (T-3758 action 22d); +1 local design user token (T-3756 action 22c); +1 release list-only (T-3698 action 4e); +1 testdev long-lived token (T-3685 action 28); +1 docker tcp 2375 closed (T-3664 action 27); +1 drop T-3656 waiting (T-3657 action 26); +1 ntfy cron lines (T-3618 action 25); +3 T-3615 (action 1b background-class resync, action 23 fleet rollup, action 22b fleet token); +2 operator tick records (T-3611: T-3006, T-3200); +1 hub flap ack (T-3587 action 5b); +1 watchtower onto current (T-3568 action 11c); +1 audit crontab sync (T-3554 action 11b); +1 ring20 pack (T-3477 action 22); +1 .122 retention sweeper (T-3311 action 21); +6 driver specs (T-3440 5c: arc-substrate-fitness 3, arc-011 3); +1 W1 drill (T-3426); +1 inbox cap (T-3443); +1 W1 readiness/wait (T-3438); +2 sidecar supervision: settings dir + unit template (T-3435); +1 claude-fw router (T-3421); +1 testdev claude (T-3416); +5 operator tick records (T-3351, T-3393: T-3349, T-3351, T-3388; T-3460: T-3291, T-3302); +1 sidecar sweep cron (T-3370); +1 stray-hub stop (T-3343); +1 reindex schedule (T-3336); +1 termlink install (T-3287); +1 hub unit (T-3299); +1 hub restart (T-3290); +1 fleet hub (T-3290 action 6); +1 zombie reap (T-3297); +1 identity env (T-3303); +1 fedprobe bound (T-2988); +1 sidecar restart (T-3325)

if [ "$REAL_RUN" = "1" ]; then
# ---------------------------------------------------------------------------
# 3-4. A real run installs and VERIFIES. The installed copy must match source
#      byte-for-byte — cp can succeed onto a full disk or a read-only remount
#      and still leave the destination wrong, which is the case "assume success"
#      misses.
# ---------------------------------------------------------------------------
out=$(run); rc=$?
if [ "$rc" = "0" ]; then ok "real run exits 0 when everything installs and verifies"
else bad "real run exits 0" "rc=$rc: $out"; fi
if cmp -s "$REPO_ROOT/.context/cron/notify-sidecar-supervisor.crontab" "$TMP/cron/termlink-notify-sidecar-supervisor"; then
    ok "installed copy is byte-identical to the git-tracked source"
else bad "installed copy matches source"; fi
# T-3272: a default run (no flags) closes all three and verifies each on disk.
n_closed=0
for id in $CLOSE_IDS; do
    f=$(ls "$TMP/tasks/completed/$id"-*.md 2>/dev/null | head -1)
    [ -n "$f" ] && grep -q '^status: work-completed' "$f" && n_closed=$((n_closed+1))
done
if [ "$n_closed" = "3" ] && [ "$(echo "$out" | grep -c 'closed and verified')" = "3" ]; then
    ok "default run closes the 3 approved tasks and verifies each in completed/"
else bad "default run closes approved tasks" "closed=$n_closed: $out"; fi
if echo "$out" | grep_all "recorded and verified: T-9284 = go" && grep -q '^\*\*Decision\*\*: GO$' "$TMP/tasks/active/T-9284-fixture.md"; then
    ok "default run records the approved decision and verifies it on disk"
else bad "default run records decision" "$out"; fi
if echo "$out" | grep_all "installed and verified: $TMP/bin/termlink (termlink 9.9.9" && cmp -s "$TMP/tl-new" "$TMP/bin/termlink"; then
    ok "default run installs the new termlink and verifies version + --no-create on disk"
else bad "termlink install" "$out"; fi

if cmp -s .context/cron/hub-outage-collector.crontab "$TMP/cron/termlink-hub-outage-collector"; then
    ok "default run installs the hub-outage collector + canary crontab and verifies it on disk (T-3383)"
else bad "hub-outage-collector crontab install" "$out"; fi
if cmp -s .context/cron/root-mode-canary.crontab "$TMP/cron/termlink-root-mode-canary"; then
    ok "default run installs the root-mode canary crontab and verifies it on disk (T-3425)"
else bad "root-mode-canary crontab install" "$out"; fi
if cmp -s systemd-templates/termlink-sidecar@.service "$SCU/units/termlink-sidecar@.service" \
   && grep -q '^daemon-reload' "$SCU/calls" && [ -d "$SCU/env" ] \
   && echo "$out" | grep_all "installed, reloaded and verified: $SCU/units/termlink-sidecar@.service"; then
    ok "default run installs the sidecar unit template, reloads systemd, verifies systemd resolves it, creates the settings dir (T-3435)"
else bad "sidecar unit template install" "$out"; fi
if cmp -s .context/cron/sidecar-backstop.crontab "$TMP/cron/termlink-sidecar-backstop"; then
    ok "default run installs the sidecar cron backstop and verifies it on disk (T-3435)"
else bad "sidecar-backstop crontab install" "$out"; fi
if cmp -s .context/cron/pool-run.crontab "$TMP/cron/termlink-pool-run"; then
    ok "default run installs the nightly ring20 pool-run crontab and verifies it on disk (T-3858)"
else bad "pool-run crontab install" "$out"; fi

# ---------------------------------------------------------------------------
# 5-6. IDEMPOTENCE. Re-running must do nothing and say so — the operator has to
#      be able to re-run without wondering whether they already did.
# ---------------------------------------------------------------------------
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "already installed and identical"; then ok "second run skips as already-done"
else bad "idempotent second run" "rc=$rc: $out"; fi
if echo "$out" | grep_all -E "0 done, ${EXPECT_N} already-done"; then ok "summary counts the skips rather than re-claiming the work"
else bad "summary counts skips" "$out"; fi

# ---------------------------------------------------------------------------
# 7. TAMPER / DRIFT. If the installed copy has been edited out-of-band, the
#    script must re-install rather than trust its presence.
# ---------------------------------------------------------------------------
echo "# tampered out of band" >> "$TMP/cron/termlink-notify-sidecar-canary"
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "installed and verified.*termlink-notify-sidecar-canary"; then
    ok "a drifted installed copy is re-installed, not trusted"
else bad "drifted copy re-installed" "rc=$rc: $out"; fi

# ---------------------------------------------------------------------------
# 8-9. A missing source is a FAILED action and a non-zero exit — never a quiet
#      skip. A script that reports success for work it did not do is worse than
#      the copy-paste it replaced.
# ---------------------------------------------------------------------------
STASH="$TMP/stash.crontab"
mv "$REPO_ROOT/.context/cron/notify-sidecar-canary.crontab" "$STASH"
out=$(run); rc=$?
mv "$STASH" "$REPO_ROOT/.context/cron/notify-sidecar-canary.crontab"
if [ "$rc" = "1" ]; then ok "missing source => exit 1 (not a silent skip)"
else bad "missing source => exit 1" "rc=$rc: $out"; fi
if echo "$out" | grep_all "FAILED  source missing"; then ok "missing source names the file"
else bad "missing source named" "$out"; fi

# T-3272: fw exiting 0 is NOT evidence. A fw that claims success but moves nothing
# must be a FAILED close and exit 1 — the verification reads disk, not exit codes.
mv "$TMP/tasks/completed/T-3130-fixture.md" "$TMP/tasks/active/"
sed -i 's/^status: .*/status: started-work/' "$TMP/tasks/active/T-3130-fixture.md"
out=$(RUNME_FW="$TMP/noop-fw" run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "FAILED  T-3130 did not land"; then
    ok "a close that fw reports but disk does not show => FAILED, exit 1"
else bad "unverified close is a failure" "rc=$rc: $out"; fi
# T-3273: a failed run's log says so — the agent reading it must see rc=1 and the FAILED line.
sleep 1   # tee flushes the trap line asynchronously after the script exits
if grep -q 'FAILED  T-3130 did not land' "$TMP/logs/latest.log" && grep -q '=== runme.sh finished rc=1' "$TMP/logs/latest.log"; then
    ok "a failed run's log carries the FAILED line and rc=1"
else bad "failed run logged" "$(tail -5 "$TMP/logs/latest.log" 2>/dev/null)"; fi
printf -- '---\nid: T-9285\n---\n' > "$TMP/tasks/active/T-9285-fixture.md"
out=$(RUNME_FW="$TMP/noop-fw" RUNME_TEST_APPROVED_DECISIONS="T-9285|no-go|fixture" run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "FAILED  T-9285: decision not found"; then
    ok "a decision fw reports but disk does not show => FAILED, exit 1"
else bad "unverified decision is a failure" "rc=$rc: $out"; fi
out=$(RUNME_TERMLINK_SRC="$TMP/tl-old" RUNME_TERMLINK_DEST="$TMP/bin/termlink-2" run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "rejects --no-create"; then
    ok "installing a binary that rejects --no-create => FAILED, exit 1"
else bad "bad termlink install is a failure" "rc=$rc: $out"; fi

fi

# ---------------------------------------------------------------------------
# 10. Unknown argument is refused rather than ignored — a typo'd flag must not
#     silently run the full thing.
# ---------------------------------------------------------------------------
out=$(run --no-such-flag); rc=$?
if [ "$rc" = "2" ]; then ok "unknown argument => exit 2"
else bad "unknown arg => 2" "rc=$rc: $out"; fi

# ---------------------------------------------------------------------------
# 11. Non-root refusal. Skipped rather than faked when the sandbox cannot drop
#     privileges — a fixture that silently tests nothing is worse than an
#     honest skip (T-3105).
# ---------------------------------------------------------------------------
# T-3237: when we are ALREADY non-root (a CI runner), no privilege drop is needed —
# run it as ourselves; that is the real non-root refusal. runuser only works as root.
if [ "$(id -u)" != "0" ]; then
    out=$(env -u RUNME_FIXTURE_ALLOW_NONROOT RUNME_CRON_DIR="$TMP/cron" bash "$RUNME" 2>&1); rc=$?
    if [ "$rc" = "2" ] && echo "$out" | grep_all "needs root"; then ok "non-root run refuses with exit 2 and applies nothing"
    else bad "non-root refusal" "rc=$rc: $out"; fi
elif command -v runuser >/dev/null 2>&1 && id nobody >/dev/null 2>&1; then
    chmod -R a+rx "$TMP" 2>/dev/null || true
    # TMPDIR=/tmp (T-3647): the close gate runs verification under a private root-only
    # TMPDIR (AEF T-4846); `nobody` cannot create runme's fallback log dir there, and the
    # failed lock mkdir then reads as "another run is already in progress".
    out=$(runuser -u nobody -- env -u RUNME_FIXTURE_ALLOW_NONROOT TMPDIR=/tmp RUNME_CRON_DIR="$TMP/cron" bash "$RUNME" 2>&1); rc=$?
    if [ "$rc" = "2" ] && echo "$out" | grep_all "needs root"; then ok "non-root run refuses with exit 2 and applies nothing"
    else bad "non-root refusal" "rc=$rc: $out"; fi
else
    echo "  SKIP  non-root refusal (no runuser/nobody available) — NOT asserted"
fi

# ---------------------------------------------------------------------------
# 12. DECISIONS ARE LISTED, NEVER EXECUTED by a default run. This is the
#     load-bearing property of the whole section: a Tier 0 gate exists to require
#     a human, so a script that recorded decisions on its own would be exactly the
#     laundering the gate prevents.
# ---------------------------------------------------------------------------
out=$(run --dry-run)
if echo "$out" | grep_all "Pending decisions"; then ok "default run LISTS pending decisions"
else bad "lists pending decisions" "$out"; fi
if echo "$out" | grep_all "nothing here runs by default"; then ok "the listing states that nothing runs by default"
else bad "listing states non-execution" "$out"; fi
# T-3285: APPROVED decisions (action 3) do run; a PENDING, undecided one (T-9055) never does.
if echo "$out" | grep_all "would record T-9055"; then bad "default run must not record a pending decision" "$out"
else ok "default run records NO pending (undecided) decision"; fi

# ---------------------------------------------------------------------------
# 13. A typo must never resolve to a default verdict. Both halves are checked,
#     because a wrong id and a wrong verdict fail for different reasons and either
#     one silently defaulting would record a decision the human did not make.
# ---------------------------------------------------------------------------
rc=0; RUNME_CRON_DIR="$TMP/cron" bash "$RUNME" --decide T-9999=go >/dev/null 2>&1 || rc=$?
if [ "$rc" = "2" ]; then ok "unknown decision id => exit 2, nothing recorded"
else bad "unknown id refused" "rc=$rc"; fi
rc=0; vout=$(RUNME_CRON_DIR="$TMP/cron" bash "$RUNME" --decide T-9055=maybe 2>&1) || rc=$?
# T-3276: must be refused FOR THE VERDICT — not because the id is unknown, which
# would pass this case vacuously once the real pending list is empty.
if [ "$rc" = "2" ] && echo "$vout" | grep_all "verdict must be go, no-go or defer"; then ok "verdict outside go/no-go/defer => exit 2 (refused for the verdict)"
else bad "bad verdict refused" "rc=$rc: $vout"; fi
rc=0; RUNME_CRON_DIR="$TMP/cron" bash "$RUNME" --decide T-9055 >/dev/null 2>&1 || rc=$?
if [ "$rc" = "2" ]; then ok "malformed --decide (no '=') => exit 2"
else bad "malformed refused" "rc=$rc"; fi

# ---------------------------------------------------------------------------
# 14. The plugin cleanup is OPT-IN: absent from a default run, since it is a
#     recommendation the operator has not approved, not a repair.
# ---------------------------------------------------------------------------
if echo "$out" | grep_all -i "disabling purpose-mismatch"; then bad "plugin disable must be opt-in" "$out"
else ok "plugin cleanup absent from a default run"; fi

# ---------------------------------------------------------------------------
# 15. T-3276 — the REAL shape: with no approved closures and no pending decisions
#     (seams unset), a run shows no closures section and says decisions are none.
# ---------------------------------------------------------------------------
eout=$(env -u RUNME_TEST_DECISIONS RUNME_TEST_CLOSES= RUNME_TEST_APPROVED_DECISIONS= RUNME_CRON_DIR="$TMP/cron" bash "$RUNME" --dry-run 2>&1); rc=$?
if [ "$rc" = "0" ] && ! echo "$eout" | grep_all "Approved closures" && ! echo "$eout" | grep_all "Approved inception decisions" && echo "$eout" | grep_all "none pending"; then
    ok "empty lists: no closures section, decisions read 'none pending'"
else bad "empty lists render cleanly" "rc=$rc: $eout"; fi

# ---------------------------------------------------------------------------
# 13. T-3289 — every termlink copy on the host. First destination is always
#     installed; the rest are refreshed only where a copy already exists (a stale
#     /usr/local/bin/termlink was what 32 of 33 crons ran). All paths are scratch.
# ---------------------------------------------------------------------------
M="$TMP/multi"; mkdir -p "$M/cargo" "$M/usrlocal" "$M/dotlocal"
cp "$TMP/tl-old" "$M/usrlocal/termlink"          # stale copy that must be refreshed
DESTS="$M/cargo/termlink $M/usrlocal/termlink $M/dotlocal/termlink"
out=$(RUNME_TERMLINK_DESTS="$DESTS" run); rc=$?
if [ "$rc" = "0" ] && cmp -s "$TMP/tl-new" "$M/cargo/termlink" && cmp -s "$TMP/tl-new" "$M/usrlocal/termlink" \
   && echo "$out" | grep_all "installed and verified: $M/usrlocal/termlink (termlink 9.9.9"; then
    ok "multi-dest: always-install path + stale existing copy both installed and verified"
else bad "multi-dest install" "rc=$rc: $out"; fi
if [ ! -e "$M/dotlocal/termlink" ] && echo "$out" | grep_all "no termlink at $M/dotlocal/termlink — not creating one"; then
    ok "multi-dest: absent optional path is NOT created, and the log says so"
else bad "refresh-if-present must not create" "$(ls -la "$M/dotlocal"): $out"; fi
out=$(RUNME_TERMLINK_DESTS="$DESTS" run); rc=$?
if [ "$rc" = "0" ] && [ "$(echo "$out" | grep -c "skip    already installed: $M/")" = "2" ]; then
    ok "multi-dest: second run skips both installed paths (idempotent)"
else bad "multi-dest idempotence" "rc=$rc: $out"; fi
: > "$M/blocker"                                   # a FILE where a directory must be
cp "$TMP/tl-old" "$M/usrlocal/termlink"
out=$(RUNME_TERMLINK_DESTS="$M/cargo/termlink $M/usrlocal/termlink $M/blocker/sub/termlink" run); rc=$?
# the blocker path does not exist, so refresh-if-present skips it; force it as the FIRST (always) dest:
out2=$(RUNME_TERMLINK_DESTS="$M/blocker/sub/termlink $M/usrlocal/termlink" run 2>&1); rc2=$?
if [ "$rc" = "0" ] && [ "$rc2" = "1" ] && echo "$out2" | grep_all "FAILED  could not install $TMP/tl-new -> $M/blocker/sub/termlink" \
   && cmp -s "$TMP/tl-new" "$M/usrlocal/termlink"; then
    ok "multi-dest: one failing path => FAILED naming it, exit 1, the other path still installed"
else bad "per-path failure" "rc=$rc rc2=$rc2: $out2"; fi

# ---------------------------------------------------------------------------
# 14. T-3290 — hub restart. All through the fake systemctl / proc / runtime dir.
# ---------------------------------------------------------------------------
hub_state 200 "$H/hubbin"
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    hub (pid 200) already runs the installed binary" && [ ! -e "$H/restarts" ]; then
    ok "hub: already on the installed binary => skip, no restart"
else bad "hub idempotent skip" "rc=$rc: $out"; fi
hub_state 300 "/old/termlink (deleted)"
out=$(run --dry-run); rc=$?
if echo "$out" | grep_all "would restart termlink-hub (pid 300 runs '/old/termlink (deleted)'" && [ ! -e "$H/restarts" ]; then
    ok "hub: --dry-run reports the restart and does NOT perform it"
else bad "hub dry-run" "rc=$rc: $out"; fi
hub_state 400 "/old/termlink (deleted)"
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      restarted and verified: pid 400 -> 401" && [ "$(wc -l < "$H/restarts")" = "1" ]; then
    ok "hub: stale hub restarted once, new pid on the installed exe, secret+cert unchanged => OK"
else bad "hub restart" "rc=$rc: $out"; fi
hub_state 450 "/old/termlink (deleted)"
out=$(FAKE_HUB_STATUS_LAG=1 run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      restarted and verified: pid 450 -> 451"; then
    ok "hub (T-3450): hub status lagging one read behind the restart is re-read, not a false FAILED"
else bad "hub status lag" "rc=$rc: $out"; fi
hub_state 460 "/old/termlink (deleted)"
out=$(FAKE_HUB_STATUS_LAG=999 run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "hub-status-not-running-as-461"; then
    ok "hub (T-3450): hub status that never reads running still FAILS, named"
else bad "hub status never running" "rc=$rc: $out"; fi
# T-3587 action 5b: acknowledge flap residue with reset-failed (hub already current, so 5 skips).
hub_state 100 "$H/hubbin"; rm -f "$H/resets"
echo 3 > "$H/nrestarts"; out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    termlink-hub NRestarts=3 (max 5)" && [ ! -e "$H/resets" ]; then
    ok "flap ack: NRestarts at or below the max is a skip, nothing reset"
else bad "flap ack skip" "rc=$rc: $out"; fi
echo 433 > "$H/nrestarts"; out=$(run --dry-run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "would run: systemctl reset-failed termlink-hub (NRestarts=433" && [ ! -e "$H/resets" ]; then
    ok "flap ack: --dry-run names the reset and performs none"
else bad "flap ack dry-run" "rc=$rc: $out"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      acknowledged: termlink-hub NRestarts 433 -> 0" && [ "$(wc -l < "$H/resets")" = "1" ]; then
    ok "flap ack: active unit above the max is reset once and verified (433 -> 0)"
else bad "flap ack reset" "rc=$rc: $out"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    termlink-hub NRestarts=0" && [ "$(wc -l < "$H/resets")" = "1" ]; then
    ok "flap ack: second run skips (idempotent)"
else bad "flap ack idempotent" "rc=$rc: $out"; fi
echo 433 > "$H/nrestarts"; rm -f "$H/resets"; out=$(FAKE_HUB_ACTIVE=activating run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "live crash loop, not residue; not acknowledging" && [ ! -e "$H/resets" ]; then
    ok "flap ack: a unit that is not active is a live incident => FAILED, never reset"
else bad "flap ack not active" "rc=$rc: $out"; fi
out=$(FAKE_HUB_RESET_STICKY=1 run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "reset-failed did not clear the counter: NRestarts=433"; then
    ok "flap ack: a reset that does not clear the counter is FAILED, not OK"
else bad "flap ack sticky" "rc=$rc: $out"; fi
echo 0 > "$H/nrestarts"; rm -f "$H/resets"
# T-3592 action 2b: hand human-owned tasks back to the agent (scratch tasks only).
printf -- '---\nid: T-9592\nstatus: captured\nowner: human\n---\n' > "$TMP/tasks/active/T-9592-fixture.md"
printf -- '---\nid: T-9593\nstatus: captured\nowner: agent\n---\n' > "$TMP/tasks/active/T-9593-fixture.md"
out=$(RUNME_TEST_HANDBACKS="T-9592 T-9593 T-9594" run --dry-run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "would hand T-9592 back" && grep -q '^owner: human' "$TMP/tasks/active/T-9592-fixture.md"; then
    ok "handback: --dry-run names the hand-back and changes nothing"
else bad "handback dry-run" "rc=$rc: $out"; fi
out=$(RUNME_TEST_HANDBACKS="T-9592 T-9593 T-9594" run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      handed back and verified: T-9592 owner: agent" \
   && echo "$out" | grep_all "skip    T-9593 already owner: agent" && echo "$out" | grep_all "skip    T-9594 is no longer active" \
   && grep -q '^owner: agent' "$TMP/tasks/active/T-9592-fixture.md"; then
    ok "handback: human-owned task handed back and verified; agent-owned and missing ones skip"
else bad "handback run" "rc=$rc: $out"; fi
sed -i 's/^owner: .*/owner: human/' "$TMP/tasks/active/T-9592-fixture.md"
out=$(FAKE_HANDBACK_REFUSE=1 RUNME_TEST_HANDBACKS="T-9592" run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "FAILED  T-9592 still not owner: agent"; then
    ok "handback: fw that claims success but changes nothing => FAILED, not OK"
else bad "handback refuse" "rc=$rc: $out"; fi
rm -f "$TMP/tasks/active/T-9592-fixture.md" "$TMP/tasks/active/T-9593-fixture.md"
# T-3800 action 2c: measured-and-reviewed tasks handed back (scratch task only).
printf -- '---\nid: T-9800\nstatus: started-work\nowner: human\n---\n' > "$TMP/tasks/active/T-9800-fixture.md"
out=$(RUNME_TEST_HANDBACKS_T3800="T-9800" run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "2c. Hand 1 measured-and-reviewed tasks back to the agent to close (T-3800" \
   && echo "$out" | grep_all "OK      handed back and verified: T-9800 owner: agent" && grep -q '^owner: agent' "$TMP/tasks/active/T-9800-fixture.md"; then
    ok "T-3800 handback (2c): a listed human-owned task is handed back and verified"
else bad "T-3800 handback" "rc=$rc: $out"; fi
out=$(RUNME_TEST_HANDBACKS_T3800="T-9800" run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    T-9800 already owner: agent"; then
    ok "T-3800 handback (2c): second run skips (idempotent)"
else bad "T-3800 handback idempotent" "rc=$rc: $out"; fi
rm -f "$TMP/tasks/active/T-9800-fixture.md"
# T-3944 action 2d: GO build links on closed building tasks (scratch tasks only).
printf -- '---\nid: T-9901\nrelated_tasks: []\nstatus: work-completed\n---\nbody related_tasks: [] stays\n' > "$TMP/tasks/completed/T-9901-fixture.md"
printf -- '---\nid: T-9902\nrelated_tasks: ["T-1804", "T-1818"]\n---\n' > "$TMP/tasks/completed/T-9902-fixture.md"
printf -- '---\nid: T-9903\nrelated_tasks:\n  - T-1\n---\n' > "$TMP/tasks/completed/T-9903-fixture.md"
GL="T-9901|T-9951 T-9901|T-9952 T-9902|T-9961"
out=$(RUNME_TEST_GO_LINKS="$GL" run --dry-run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "would link T-9901 -> T-9951" && grep -qx 'related_tasks: \[\]' "$TMP/tasks/completed/T-9901-fixture.md"; then
    ok "go links (2d): --dry-run names the link and changes nothing"
else bad "go links dry-run" "rc=$rc: $out"; fi
out=$(RUNME_TEST_GO_LINKS="$GL" run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      linked and verified: T-9901 related_tasks names T-9952" \
   && grep -qx 'related_tasks: \[T-9951, T-9952\]' "$TMP/tasks/completed/T-9901-fixture.md" \
   && grep -qx 'body related_tasks: \[\] stays' "$TMP/tasks/completed/T-9901-fixture.md" \
   && grep -qx 'related_tasks: \["T-1804", "T-1818", "T-9961"\]' "$TMP/tasks/completed/T-9902-fixture.md"; then
    ok "go links (2d): [] and a quoted list both gain the inception; nothing else in the file changes"
else bad "go links run" "rc=$rc: $out $(cat "$TMP/tasks/completed/T-9901-fixture.md")"; fi
out=$(RUNME_TEST_GO_LINKS="$GL" run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    T-9901 already names T-9951" && echo "$out" | grep_all "skip    T-9902 already names T-9961" \
   && grep -qx 'related_tasks: \[T-9951, T-9952\]' "$TMP/tasks/completed/T-9901-fixture.md"; then
    ok "go links (2d): second run skips every link (idempotent)"
else bad "go links idempotent" "rc=$rc: $out"; fi
out=$(RUNME_TEST_GO_LINKS="T-9901|T-995 T-9903|T-9971 T-9904|T-9981" run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "OK      linked and verified: T-9901 related_tasks names T-995" \
   && echo "$out" | grep_all "FAILED  T-9903: related_tasks: shape not understood" && echo "$out" | grep_all "FAILED  T-9904: no task file" \
   && grep -qx '  - T-1' "$TMP/tasks/completed/T-9903-fixture.md"; then
    ok "go links (2d): T-995 is not mistaken for T-9951; a block list and a missing task are FAILED, never guessed"
else bad "go links failures" "rc=$rc: $out"; fi
rm -f "$TMP/tasks/completed/T-990"[1-3]"-fixture.md"
hub_state 500 "/old/termlink (deleted)"
out=$(FAKE_HUB_RESTART_MODE=rotate run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "hub.secret-CHANGED"; then
    ok "hub: secret rotated by the restart => FAILED naming it (PL-021 class)"
else bad "hub secret rotation must fail" "rc=$rc: $out"; fi
hub_state 600 "/old/termlink (deleted)"
out=$(FAKE_HUB_NEW_EXE="/old/termlink (deleted)" run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "exe='/old/termlink (deleted)'"; then
    ok "hub: restarted onto the wrong binary => FAILED"
else bad "hub wrong exe must fail" "rc=$rc: $out"; fi
hub_state 700 "/old/termlink (deleted)"
out=$(FAKE_HUB_RESTART_MODE=fail run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "FAILED  systemctl restart termlink-hub failed"; then
    ok "hub: systemctl restart failure => FAILED, exit 1"
else bad "hub restart failure" "rc=$rc: $out"; fi
hub_state 800 "/old/termlink (deleted)"
out=$(FAKE_HUB_ACTIVE=failed run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "unit=failed"; then
    ok "hub: unit not active after restart => FAILED"
else bad "hub inactive must fail" "rc=$rc: $out"; fi
# T-3366: adopt-id runs before the restart; the id must survive it. The running hub's socket is
# present (r2 #4: an unmigrated hub that is not running is never migrated blind).
mksock() { python3 -c 'import socket,sys; s=socket.socket(socket.AF_UNIX); s.bind(sys.argv[1])' "$1"; }
rm -f "$H/rt/hub.sock"; mksock "$H/rt/hub.sock"
hub_state 900 "/old/termlink (deleted)"; rm -f "$H/rt/hub.id" "$H/rt/hub.signing.key" "$H/adopts"
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "adopt   hub.id cacc73ea32b121dd wrote from the current certificate" \
   && echo "$out" | grep_all "+ hub.id cacc73ea32b121dd unchanged" && [ "$(cat "$H/rt/hub.id")" = "cacc73ea32b121dd" ] \
   && [ "$(wc -l < "$H/adopts")" = "1" ] && [ "$(wc -l < "$H/restarts")" = "1" ]; then
    ok "hub (T-3366): legacy hub gets hub.id from adopt-id BEFORE the restart; id verified unchanged after"
else bad "hub adopt before restart" "rc=$rc: $out"; fi
hub_state 910 "/old/termlink (deleted)"
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "adopt   hub.id cacc73ea32b121dd kept (already present)"; then
    ok "hub (T-3366): second migration keeps the existing id (idempotent)"
else bad "hub adopt idempotent" "rc=$rc: $out"; fi
hub_state 920 "/old/termlink (deleted)"
out=$(FAKE_HUB_ADOPT=refuse run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "FAILED  hub adopt-id refused" && [ ! -e "$H/restarts" ]; then
    ok "hub (T-3366): adopt-id refused => FAILED and NO restart (the new hub would refuse to start)"
else bad "hub adopt refuse" "rc=$rc: $out"; fi
hub_state 930 "/old/termlink (deleted)"; rm -f "$H/rt/hub.id" "$H/rt/hub.signing.key"
out=$(FAKE_HUB_ADOPT=noop run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "is not on disk" && [ ! -e "$H/restarts" ]; then
    ok "hub (T-3366): adopt-id that claims success but writes nothing => FAILED by the on-disk read, no restart"
else bad "hub adopt noop" "rc=$rc: $out"; fi
hub_state 940 "/old/termlink (deleted)"; rm -f "$H/rt/hub.id" "$H/rt/hub.signing.key"
out=$(FAKE_HUB_ADOPT=none run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "has no 'hub adopt-id' (pre-T-3366)" && echo "$out" | grep_all "OK      restarted and verified: pid 940 -> 941"; then
    ok "hub (T-3366): a pre-T-3366 binary restarts as before (nothing to migrate)"
else bad "hub adopt none" "rc=$rc: $out"; fi
hub_state 950 "/old/termlink (deleted)"
out=$(FAKE_HUB_RESTART_MODE=reid run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "hub.id-CHANGED(was cacc73ea32b121dd, serves 'ffffffffffffffff')"; then
    ok "hub (T-3366): an id changed by the restart => FAILED naming it"
else bad "hub reid" "rc=$rc: $out"; fi
hub_state 955 "/old/termlink (deleted)"
out=$(FAKE_HUB_ADOPT=broken run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "cannot tell whether" && [ ! -e "$H/restarts" ]; then
    ok "hub (T-3366): a binary whose adopt-id probe fails for another reason => FAILED, no restart (never taken as pre-T-3366)"
else bad "hub adopt broken" "rc=$rc: $out"; fi
hub_state 960 "/old/termlink (deleted)"; rm -f "$H/rt/hub.id" "$H/rt/hub.signing.key" "$H/adopts"
out=$(run --dry-run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all -F "[DRY]   hub.id cacc73ea32b121dd would write" && [ ! -e "$H/rt/hub.id" ] && [ ! -e "$H/adopts" ]; then
    ok "hub (T-3366): --dry-run previews the migration and writes nothing"
else bad "hub adopt dry-run" "rc=$rc: $out"; fi
# Review r1 #4: the NEW binary migrates in step 4, BEFORE it is installed over the hub's binary.
hub_state 970 "/old/termlink (deleted)"; rm -f "$H/rt/hub.id" "$H/rt/hub.signing.key" "$H/adopts"; cp "$TMP/tl-old" "$TMP/bin/termlink"
out=$(FAKE_TL_ADOPT=1 run); rc=$?
s4="$(printf '%s\n' "$out" | sed -n '/4\. termlink binary/,/^.\[1m4[a-z]\?\./p')"
if [ "$rc" = "0" ] && echo "$s4" | grep_all "adopt   hub.id cacc73ea32b121dd wrote" \
   && [ "$(echo "$s4" | grep -n 'adopt   hub.id' | head -1 | cut -d: -f1)" -lt "$(echo "$s4" | grep -n 'installed and verified' | head -1 | cut -d: -f1)" ]; then
    ok "hub (T-3366 r1): step 4 migrates hub.id with the NEW binary before installing it (no crash window)"
else bad "hub adopt in step 4" "rc=$rc: $s4"; fi
hub_state 975 "/old/termlink (deleted)"; rm -f "$H/rt/hub.id" "$H/rt/hub.signing.key"; cp "$TMP/tl-old" "$TMP/bin/termlink"
out=$(FAKE_TL_ADOPT=1 FAKE_HUB_ADOPT=refuse run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "FAILED  not installing: the new binary would refuse to start this hub" \
   && "$TMP/bin/termlink" --version | grep_all "0.0.1"; then
    ok "hub (T-3366 r1): step 4 migration refused => FAILED, the new binary is NOT installed"
else bad "hub adopt refuse in step 4" "rc=$rc: $out"; fi
cp "$TMP/tl-old" "$TMP/bin/termlink"
# served id differs from what adopt would write: refused, nothing written
hub_state 980 "/old/termlink (deleted)"; rm -f "$H/rt/hub.id" "$H/rt/hub.signing.key"
out=$(FAKE_SERVED=0123456789abcdef run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "but the hub serves 0123456789abcdef; nothing written" && [ ! -e "$H/rt/hub.id" ] && [ ! -e "$H/restarts" ]; then
    ok "hub (T-3366 r1): adopted id would differ from the RUNNING hub's served id => refused, nothing written, no restart"
else bad "hub served mismatch" "rc=$rc: $out"; fi
# a migrated hub that lost its key is refused, never re-keyed
hub_state 985 "/old/termlink (deleted)"; printf 'cacc73ea32b121dd\n' > "$H/rt/hub.id"; rm -f "$H/rt/hub.signing.key"
out=$(run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "does not re-mint or re-key" && [ ! -e "$H/rt/hub.signing.key" ] && [ ! -e "$H/restarts" ]; then
    ok "hub (T-3366 r1): a migrated hub that lost its key => FAILED, no re-key, no restart"
else bad "hub lost key" "rc=$rc: $out"; fi
# key owned by another uid than the hub process => FAILED, no restart
hub_state 990 "/old/termlink (deleted)"; rm -f "$H/rt/hub.id" "$H/rt/hub.signing.key"
if [ "$(id -u)" = 0 ]; then
    out=$(FAKE_HUB_KEY_UID=65534 run); rc=$?
    if [ "$rc" = "1" ] && echo "$out" | grep_all "hub.signing.key is owned by uid 65534 but the hub runs as uid 0" && [ ! -e "$H/restarts" ]; then
        ok "hub (T-3366 r1): key not owned by the hub's user => FAILED, no restart (FCW-82 would refuse it)"
    else bad "hub key uid" "rc=$rc: $out"; fi
else ok "hub (T-3366 r1): key-owner case needs root to chown; skipped as non-root"; fi
# r2 #4: the key owner is compared with the unit's User when no hub process is running
hub_state 100 "$H/hubbin"; rm -f "$H/rt/hub.id" "$H/rt/hub.signing.key"
out=$(FAKE_TL_ADOPT=1 FAKE_HUB_NOPID=1 FAKE_HUB_USER=nobody run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "but the hub runs as uid $(id -u nobody)"; then
    ok "hub (T-3366 r2): no hub process => key owner compared with the unit's User, mismatch FAILED"
else bad "hub key uid via unit user" "rc=$rc: $out"; fi
# r2 #4: an unmigrated hub that is not running is never migrated blind
hub_state 100 "$H/hubbin"; rm -f "$H/rt/hub.id" "$H/rt/hub.signing.key" "$H/rt/hub.sock"
out=$(FAKE_TL_ADOPT=1 run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "an unmigrated hub is not migrated blind" && [ ! -e "$H/rt/hub.id" ]; then
    ok "hub (T-3366 r2): hub not running and no hub.id => FAILED, nothing written (no blind migration)"
else bad "hub blind" "rc=$rc: $out"; fi
# r2 #4: socket-only legacy hub (states no id, no certificate) takes the CR-6.42 random path, said loudly
mksock "$H/rt/hub.sock"; mv "$H/rt/hub.cert.pem" "$H/cert.saved"
out=$(FAKE_TL_ADOPT=1 FAKE_SERVED_NONE=1 run); rc=$?
mv "$H/cert.saved" "$H/rt/hub.cert.pem"
if echo "$out" | grep_all "mints a RANDOM id (CR-6.42)" && [ -s "$H/rt/hub.id" ]; then
    ok "hub (T-3366 r2): socket-only legacy hub (no id served, no certificate) => random-id migration, named"
else bad "hub socket-only" "rc=$rc: $out"; fi
# ... but a hub that states no id WHILE it has a certificate is not migrated blind
rm -f "$H/rt/hub.id" "$H/rt/hub.signing.key"
out=$(FAKE_TL_ADOPT=1 FAKE_SERVED_NONE=1 run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "cannot be read from" && [ ! -e "$H/rt/hub.id" ]; then
    ok "hub (T-3366 r2): no id served but a certificate present => FAILED, nothing written"
else bad "hub no id with cert" "rc=$rc: $out"; fi
rm -f "$H/rt/hub.id" "$H/rt/hub.signing.key" "$H/rt/hub.sock"; mksock "$H/rt/hub.sock"
printf 'cacc73ea32b121dd\n' > "$H/rt/hub.id"; printf '%064d\n' 0 > "$H/rt/hub.signing.key"; chmod 600 "$H/rt/hub.signing.key"
hub_state 100 "$H/hubbin"

# T-3811 action 29: Podman + passt install
rm -f "$TMP/podman/podman" "$TMP/podman/pasta" "$TMP/podman/apt-calls"
out=$(run --dry-run); rc=$?
if echo "$out" | grep_all "would run: $TMP/podman/apt install -y podman passt uidmap" && [ ! -e "$TMP/podman/apt-calls" ]; then
    ok "podman (T-3811): --dry-run names the install and runs nothing"
else bad "podman dry-run" "rc=$rc: $(echo "$out" | grep -A2 '29\. Podman')"; fi
out=$(FAKE_APT_MODE=fail run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "FAILED  $TMP/podman/apt install podman passt uidmap failed: E: Unable to locate package podman"; then
    ok "podman (T-3811): a failed apt install => FAILED with apt's error"
else bad "podman apt fail" "rc=$rc: $(echo "$out" | grep -A2 '29\. Podman')"; fi
out=$(FAKE_APT_MODE=nobin run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "install reported success but podman ('no answer')"; then
    ok "podman (T-3811): apt says OK but the binaries do not answer => FAILED (verified on disk)"
else bad "podman nobin" "rc=$rc: $(echo "$out" | grep -A2 '29\. Podman')"; fi
out=$(run); rc=$?
if echo "$out" | grep_all "OK      installed and verified: podman version 4.9.3; pasta 0.0~git20240220"; then
    ok "podman (T-3811): install, then both versions verified"
else bad "podman install" "rc=$rc: $(echo "$out" | grep -A2 '29\. Podman')"; fi
out=$(run); rc=$?
if echo "$out" | grep_all "skip    already installed: podman version 4.9.3" && [ "$(wc -l < "$TMP/podman/apt-calls")" = "3" ]; then
    ok "podman (T-3811): second run skips, apt not called again (idempotent)"
else bad "podman idempotent" "rc=$rc: $(echo "$out" | grep -A2 '29\. Podman')"; fi

# ---------------------------------------------------------------------------
# 15. T-3290 action 6 — remote fleet upgrade, all through fakes.
# ---------------------------------------------------------------------------
fleet_state 9.9.9
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    fake-hub already serves 9.9.9" && [ ! -e "$F/deploys" ]; then
    ok "fleet: hub already at a current-code version => skip, no deploy"
else bad "fleet idempotent skip" "rc=$rc: $out"; fi
fleet_state 0.11.1
out=$(run --dry-run); rc=$?
if echo "$out" | grep_all "would stage musl 9.9.9 on fake-hub (10.0.0.1:9100, now 0.11.1)" && [ ! -e "$F/deploys" ] && [ ! -e "$F/remote-cmds" ]; then
    ok "fleet: --dry-run reports the upgrade and does NOT perform it"
else bad "fleet dry-run" "rc=$rc: $out"; fi
fleet_state 0.11.1
out=$(FAKE_UNIT=1 run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      upgraded and verified: fake-hub serves 9.9.9" \
   && grep -q -- "--binary $F/musl --dst /tmp/termlink.new --probe" "$F/deploys" && ! grep -q -- "--swap-restart" "$F/deploys" \
   && grep -q "install -m 755 /tmp/termlink.new /usr/local/bin/termlink" "$F/remote-cmds" && grep -q "systemctl restart termlink-hub" "$F/remote-cmds"; then
    ok "fleet: systemd-supervised hub => stage+probe, install over the unit's binary, restart THROUGH systemd (G-070), no --swap-restart"
else bad "fleet systemd path" "rc=$rc: $out $(cat "$F/deploys" "$F/remote-cmds" 2>/dev/null)"; fi
fleet_state 0.11.1
out=$(FAKE_UNIT=0 run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      upgraded and verified" && grep -q -- "--swap-restart" "$F/deploys" \
   && ! grep -q "systemctl restart" "$F/remote-cmds"; then
    ok "fleet: hub with no unit (watchdog-launched) => --swap-restart, never systemctl"
else bad "fleet watchdog path" "rc=$rc: $out $(cat "$F/deploys" 2>/dev/null)"; fi
fleet_state 0.11.1
out=$(FAKE_SWAP_CONFIRM=0 run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "install/restart on fake-hub did not confirm: install: cannot create"; then
    ok "fleet: unconfirmed systemd install/restart => FAILED naming the remote error"
else bad "fleet unconfirmed swap" "rc=$rc: $out"; fi
fleet_state 0.11.1
cp "$TMP/tl-old" "$F/musl"; printf '#!/usr/bin/env bash\nexit 1\n' > "$F/musl"
out=$(run); rc=$?
cp "$TMP/tl-new" "$F/musl"
if [ "$rc" = "1" ] && echo "$out" | grep_all "musl binary $F/musl does not run — nothing shipped" && [ ! -e "$F/deploys" ]; then
    ok "fleet: musl binary that does not run => FAILED, nothing shipped"
else bad "fleet broken musl" "rc=$rc: $out"; fi
fleet_state 0.11.1
out=$(FAKE_DEPLOY_MODE=fail run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "FAILED  staging on fake-hub failed" && [ ! -e "$F/remote-cmds" ]; then
    ok "fleet: staging/probe failure => FAILED, no swap attempted"
else bad "fleet staging failure" "rc=$rc: $out"; fi
fleet_state 0.11.1
out=$(FAKE_DEPLOY_MODE=auth run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "status='auth-mismatch'"; then
    ok "fleet: hub up but auth broken after the swap (secret rotated) => FAILED"
else bad "fleet auth regression must fail" "rc=$rc: $out"; fi
fleet_state 0.11.1
out=$(FAKE_TOFU_RC=1 run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "tofu verify failed"; then
    ok "fleet: cert changed (tofu verify fails) => FAILED"
else bad "fleet cert rotation must fail" "rc=$rc: $out"; fi
# T-3366: hub.id is migrated on the remote host BEFORE the swap, against the running hub's dir.
fleet_state 0.11.1
out=$(FAKE_FLEET_ADOPT=ok FAKE_UNIT=1 run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "adopt   fake-hub hub.id cacc73ea32b121dd (unchanged)" \
   && echo "$out" | grep_all "adopt   fake-hub: hub.id cacc73ea32b121dd kept (already present)" \
   && echo "$out" | grep_all "hub_id cacc73ea32b121dd unchanged" \
   && [ "$(grep -n 'hub adopt-id' "$F/remote-cmds" | head -1 | cut -d: -f1)" -lt "$(grep -n 'systemctl restart' "$F/remote-cmds" | head -1 | cut -d: -f1)" ]; then
    ok "fleet (T-3366): adopt-id runs remotely BEFORE the restart; the served id is verified unchanged after"
else bad "fleet adopt ok" "rc=$rc: $out $(cat "$F/remote-cmds" 2>/dev/null)"; fi
# T-4097 (greenfield, run 20261227T203153Z): the runtime dir is read from the SERVING hub — the unit's
# MainPID, else the oldest root-owned hub — never the oldest hub of any user.
adopt_cmd="$(grep 'hub adopt-id' "$F/remote-cmds" | head -1)"
if printf '%s' "$adopt_cmd" | grep -qF 'systemctl show -p MainPID --value termlink-hub' \
   && printf '%s' "$adopt_cmd" | grep -qF "pgrep -o -u 0 -f '^[^ ]*termlink hub start'" \
   && ! printf '%s' "$adopt_cmd" | grep -qF "p=\$(pgrep -o -f"; then
    ok "fleet (T-4097): adopt-id reads the serving hub's dir (unit MainPID, else oldest root hub), not another user's hub"
else bad "fleet adopt pid choice" "$adopt_cmd"; fi
fleet_state 0.11.1
out=$(FAKE_FLEET_ADOPT=nort FAKE_UNIT=1 run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "cannot confirm the running hub's TERMLINK_RUNTIME_DIR" && ! grep -q "systemctl restart" "$F/remote-cmds"; then
    ok "fleet (T-3366): running hub's runtime dir unconfirmable => FAILED, no swap"
else bad "fleet adopt nort" "rc=$rc: $out"; fi
fleet_state 0.11.1
out=$(FAKE_FLEET_ADOPT=other FAKE_UNIT=1 run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "hub.id on disk '0123456789abcdef' is not the id it serves ('cacc73ea32b121dd')" && ! grep -q "systemctl restart" "$F/remote-cmds"; then
    ok "fleet (T-3366): adopted id differs from the served id (an inbox would be renamed) => FAILED, no swap"
else bad "fleet adopt other" "rc=$rc: $out"; fi
fleet_state 0.11.1
out=$(FAKE_FLEET_ADOPT=fail FAKE_UNIT=0 run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "hub adopt-id did not confirm" && ! grep -q -- "--swap-restart" "$F/deploys"; then
    ok "fleet (T-3366): adopt-id refused => FAILED, no --swap-restart"
else bad "fleet adopt fail" "rc=$rc: $out"; fi
fleet_state 0.11.1
out=$(FAKE_FLEET_ADOPT=ok FAKE_DEPLOY_MODE=reid FAKE_UNIT=1 run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "hub_id 'ffffffffffffffff' is not 'cacc73ea32b121dd'"; then
    ok "fleet (T-3366): an id changed by the restart => FAILED naming both"
else bad "fleet reid" "rc=$rc: $out"; fi
fleet_state 0.11.1; : > "$F/hubid"
out=$(FAKE_FLEET_ADOPT=ok FAKE_UNIT=1 run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "fleet doctor states no hub_id for it" && [ ! -e "$F/remote-cmds" -o -z "$(grep -l 'systemctl restart' "$F/remote-cmds" 2>/dev/null)" ]; then
    ok "fleet (T-3366 r1): no served hub_id to check against => FAILED, no swap (never skipped)"
else bad "fleet no served id" "rc=$rc: $out"; fi
fleet_state 0.11.1
out=$(FAKE_FLEET_ADOPT=refused FAKE_UNIT=1 run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "hub adopt-id refused: Error: hub adopt-id: hub.id would be 0123456789abcdef but the hub serves cacc73ea32b121dd" && ! grep -q "systemctl restart" "$F/remote-cmds"; then
    ok "fleet (T-3366 r1): remote adopt-id refused (--expect mismatch / lost file) => FAILED, no swap"
else bad "fleet refused" "rc=$rc: $out"; fi
fleet_state 0.11.1
out=$(FAKE_FLEET_ADOPT=uid FAKE_UNIT=1 run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "not owned by the hub process's user" && ! grep -q "systemctl restart" "$F/remote-cmds"; then
    ok "fleet (T-3366 r1): remote key owned by another user => FAILED, no swap"
else bad "fleet uid" "rc=$rc: $out"; fi
fleet_state 9.9.9

# ---------------------------------------------------------------------------
# 16. T-3292 — cached builds. A fake cargo counts invocations; a scratch git repo
#     stands in for the project (RUNME_BUILD_REPO) so commits are controlled.
#     The fleet hub is current, so only the HOST build is ever considered.
# ---------------------------------------------------------------------------
B="$TMP/build"; mkdir -p "$B/repo/crates/x" "$B/stamps"
printf '#!/usr/bin/env bash\necho "$*" >> "%s/cargo-calls"\n' "$B" > "$B/cargo"; chmod +x "$B/cargo"
git -C "$B/repo" init -q && git -C "$B/repo" config user.email f@x && git -C "$B/repo" config user.name f
echo a > "$B/repo/crates/x/lib.rs"; echo d > "$B/repo/README"; git -C "$B/repo" add -A && git -C "$B/repo" commit -qm init
brun() { env -u RUNME_SKIP_BUILD RUNME_CARGO="$B/cargo" RUNME_BUILD_REPO="$B/repo" RUNME_BUILD_STAMP_DIR="$B/stamps" \
             RUNME_CRON_DIR="$TMP/cron" bash "$RUNME" "$@" 2>&1; }
calls() { [ -f "$B/cargo-calls" ] && wc -l < "$B/cargo-calls" || echo 0; }
out=$(brun); rc=$?
if [ "$rc" = "0" ] && [ "$(calls)" = "1" ] && grep -q -- "--profile local-fast -p termlink" "$B/cargo-calls" \
   && [ "$(cat "$B/stamps/host")" = "$(git -C "$B/repo" rev-parse HEAD)" ]; then
    ok "build cache: no record yet => cargo builds with the local-fast profile and records HEAD"
else bad "first build" "rc=$rc calls=$(calls): $out"; fi
out=$(brun); rc=$?
if [ "$rc" = "0" ] && [ "$(calls)" = "1" ] && echo "$out" | grep_all "cached  host build is current"; then
    ok "build cache: nothing changed => no cargo, says cached"
else bad "cached rerun" "rc=$rc calls=$(calls): $out"; fi
echo d2 > "$B/repo/README"; git -C "$B/repo" commit -qam docs
out=$(brun); rc=$?
if [ "$rc" = "0" ] && [ "$(calls)" = "1" ]; then
    ok "build cache: docs-only commit => still no rebuild (the every-commit rebuild is gone)"
else bad "docs-only commit must not rebuild" "rc=$rc calls=$(calls): $out"; fi
echo b > "$B/repo/crates/x/lib.rs"
out=$(brun); rc=$?
if [ "$rc" = "0" ] && [ "$(calls)" = "2" ]; then
    ok "build cache: uncommitted change under crates/ => rebuild"
else bad "dirty crates must rebuild" "rc=$rc calls=$(calls): $out"; fi
git -C "$B/repo" commit -qam code
out=$(brun); rc=$?
if [ "$rc" = "0" ] && [ "$(calls)" = "3" ]; then
    ok "build cache: committed change under crates/ since the recorded build => rebuild"
else bad "code commit must rebuild" "rc=$rc calls=$(calls): $out"; fi

# ---------------------------------------------------------------------------
# 17. T-3297 — zombie reap, all through a fake detector / proc / kill.
# ---------------------------------------------------------------------------
zombie_reset; zombie_proc 501 z-one; zombie_proc 502 z-two
out=$(FAKE_ZOMBIES="501:z-one 502:z-two" run --dry-run); rc=$?
if echo "$out" | grep_all "targets 2 zombie session(s) — listed before any is touched" && echo "$out" | grep_all "pid 501  z-one" \
   && echo "$out" | grep_all "would SIGTERM these 2" && [ ! -e "$Z/killed" ]; then
    ok "zombie: --dry-run lists every target and signals nothing"
else bad "zombie dry-run" "rc=$rc: $out"; fi
out=$(FAKE_ZOMBIES="501:z-one 502:z-two" run); rc=$?
lst=$(echo "$out" | grep -n "pid 502  z-two" | cut -d: -f1); okl=$(echo "$out" | grep -n "OK      reaped and verified: 2 session" | cut -d: -f1)
if [ "$rc" = "0" ] && [ -n "$lst" ] && [ -n "$okl" ] && [ "$lst" -lt "$okl" ] && [ "$(wc -l < "$Z/killed")" = "2" ]; then
    ok "zombie: targets listed before acting, both SIGTERMed and verified gone"
else bad "zombie reap" "rc=$rc: $out"; fi
if ! echo "$out" | grep_all "No such file or directory"; then
    ok "zombie: an exited session's re-check prints no shell error into the log (T-3301)"
else bad "zombie re-check stderr noise" "$(echo "$out" | grep -m2 'No such file')"; fi
zombie_reset; zombie_proc 601 z-real
mkdir -p "$Z/proc/602"; printf 'vim\0notes.txt\0' > "$Z/proc/602/cmdline"   # pid 602 was reused
out=$(FAKE_ZOMBIES="601:z-real 602:z-gone" run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "pid 602 is no longer register 'z-gone' — not signalled" \
   && ! grep -qx 602 "$Z/killed" && grep -qx 601 "$Z/killed" && [ -d "$Z/proc/602" ]; then
    ok "zombie: a reused pid (cmdline no longer that session) is skipped, never signalled"
else bad "zombie pid-reuse guard" "rc=$rc: $out $(cat "$Z/killed" 2>/dev/null)"; fi
zombie_reset; zombie_proc 701 z-stuck
out=$(FAKE_ZOMBIES="701:z-stuck" FAKE_STUCK=701 run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "still running after SIGTERM (not escalated to SIGKILL): 701(z-stuck)" \
   && [ "$(wc -l < "$Z/killed")" = "1" ]; then
    ok "zombie: a session that ignores SIGTERM => FAILED naming it, signalled once, no SIGKILL"
else bad "zombie stuck" "rc=$rc: $out"; fi
zombie_reset
out=$(FAKE_ZOMBIES="" run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    no zombie sessions" && [ ! -e "$Z/killed" ]; then
    ok "zombie: no zombies => skip (idempotent)"
else bad "zombie idempotent" "rc=$rc: $out"; fi
out=$(RUNME_ZOMBIE_DETECT=false run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "zombie detector could not run — nothing reaped"; then
    ok "zombie: detector failure => FAILED, nothing reaped (fail-closed)"
else bad "zombie detector failure" "rc=$rc: $out"; fi

# ---------------------------------------------------------------------------
# 18. T-3299 — hub unit install, through the fake systemctl / proc.
# ---------------------------------------------------------------------------
hub_state 900 "$H/hubbin"; printf 'unit-v2\n' > "$H/unit.src"
out=$(run --dry-run); rc=$?
if echo "$out" | grep_all "would install $H/unit.src -> $H/unit.dest, daemon-reload, restart termlink-hub" && grep -q unit-v1 "$H/unit.dest" && [ ! -e "$H/restarts" ]; then
    ok "hub unit: --dry-run reports the install and changes nothing"
else bad "hub unit dry-run" "rc=$rc: $out"; fi
hub_state 910 "$H/hubbin"
out=$(FAKE_HUB_MOUNTINFO="36 25 0:1 / $H/rwpool rw,relatime - btrfs /dev/x rw" run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      unit installed and verified: termlink-hub active (pid 911); $H/rwpool read-write" \
   && cmp -s "$H/unit.src" "$H/unit.dest"; then
    ok "hub unit: differing unit installed, hub restarted, pool verified read-write in the hub's namespace"
else bad "hub unit install" "rc=$rc: $out"; fi
hub_state 920 "$H/hubbin"; printf 'unit-v3\n' > "$H/unit.src"
out=$(FAKE_HUB_MOUNTINFO="36 25 0:1 / $H/rwpool ro,relatime - btrfs /dev/x ro" run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "rwpool-not-writable-in-hub-namespace"; then
    ok "hub unit: pool still read-only for the hub after install => FAILED (the T-3299 defect)"
else bad "hub unit ro must fail" "rc=$rc: $out"; fi
cp "$H/unit.src" "$H/unit.dest"; hub_state 100 "$H/hubbin"

# ---------------------------------------------------------------------------
# 19. T-3299 — fixture mode refuses real defaults. Dropping one seam must abort
#     the whole run before any action touches the host.
# ---------------------------------------------------------------------------
before="$(sha256sum /etc/systemd/system/termlink-hub.service 2>/dev/null)"
out=$(env -u RUNME_HUB_UNIT_DEST RUNME_CRON_DIR="$TMP/cron" bash "$RUNME" 2>&1); rc=$?
after="$(sha256sum /etc/systemd/system/termlink-hub.service 2>/dev/null)"
if [ "$rc" = "2" ] && echo "$out" | grep_all "FIXTURE run reached the REAL default for RUNME_HUB_UNIT_DEST" && [ "$before" = "$after" ]; then
    ok "fixture mode: a missing seam aborts the run (exit 2) and the real unit file is untouched"
else bad "fixture guard" "rc=$rc: $(echo "$out" | tail -3)"; fi

# ---------------------------------------------------------------------------
# 20. T-3303 — identity env merged into Claude local settings, scratch file only.
# ---------------------------------------------------------------------------
CL="$TMP/claude-local.json"
printf '{"permissions":{"allow":["Bash(ls:*)"]},"enableAllProjectMcpServers":true,"env":{"KEEP":"1"}}\n' > "$CL"
out=$(run --dry-run); rc=$?
if echo "$out" | grep_all "would add env.TERMLINK_AGENT_ID=claude-termlink" && ! grep -q TERMLINK_AGENT_ID "$CL"; then
    ok "identity env: --dry-run reports and changes nothing"
else bad "identity env dry-run" "rc=$rc: $out"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      set and verified: $CL" && python3 -c "
import json,sys; d=json.load(open('$CL'))
assert d['env']=={'KEEP':'1','TERMLINK_AGENT_ID':'claude-termlink'}, d
assert d['permissions']=={'allow':['Bash(ls:*)']} and d['enableAllProjectMcpServers'] is True"; then
    ok "identity env: key added, existing env and all other keys preserved"
else bad "identity env merge" "rc=$rc: $out $(cat "$CL")"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    $CL already sets TERMLINK_AGENT_ID=claude-termlink"; then
    ok "identity env: second run skips (idempotent)"
else bad "identity env idempotent" "rc=$rc: $out"; fi

# ---------------------------------------------------------------------------
# 21. T-2988 — bound health:ring20-fedprobe (fake termlink, scratch state only).
# ---------------------------------------------------------------------------
# State at the first run's end (messages:100, 104 records) -> latest-per-cv-key.
echo "messages 100 104" > "$FAKE_FEDPROBE_STATE"
out=$(run --dry-run); rc=$?
if echo "$out" | grep_all "would set health:ring20-fedprobe retention messages -> latest-per-cv-key" && grep -q "^messages 100 104$" "$FAKE_FEDPROBE_STATE"; then
    ok "fedprobe: --dry-run reports and changes nothing"
else bad "fedprobe dry-run" "rc=$rc: $out"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      health:ring20-fedprobe now keeps the latest record per cv_key; swept to 1 records (verified)" && grep -q "^latest_per_cv_key 0 1$" "$FAKE_FEDPROBE_STATE"; then
    ok "fedprobe: latest-per-cv-key set, swept to one record, verified"
else bad "fedprobe bound" "rc=$rc: $out $(cat "$FAKE_FEDPROBE_STATE")"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    health:ring20-fedprobe already keeps the latest record per cv_key"; then
    ok "fedprobe: second run skips (idempotent)"
else bad "fedprobe idempotent" "rc=$rc: $out"; fi
echo "forever 0 2777" > "$FAKE_FEDPROBE_STATE"
out=$(FAKE_FEDPROBE_NOSWEEP=1 run); rc=$?
if [ "$rc" != "0" ] && echo "$out" | grep_all "FAILED  health:ring20-fedprobe: after set-retention + sweep it reads 'latest_per_cv_key 0 2777'"; then
    ok "fedprobe: a sweep that does not take effect is FAILED, not OK"
else bad "fedprobe no-sweep" "rc=$rc: $out"; fi
out=$(FAKE_FEDPROBE_MISSING=1 run); rc=$?
if echo "$out" | grep_all "skip    health:ring20-fedprobe not found on the local hub"; then
    ok "fedprobe: missing topic is a skip"
else bad "fedprobe missing" "rc=$rc: $out"; fi
echo "latest_per_cv_key 0 1" > "$FAKE_FEDPROBE_STATE"

# ---------------------------------------------------------------------------
# 22. T-3325 — restart stale notify-sidecars (fake detector/kill/supervisor only).
# ---------------------------------------------------------------------------
STALE2='{"stale_count":2,"current_count":0,"stale":[{"pid":111,"agent_id":"a1"},{"pid":222,"agent_id":"a2"}]}'
echo "$STALE2" > "$FAKE_SIDECAR_STATE"; : > "$FAKE_SIDECAR_KILLED"
out=$(run --dry-run); rc=$?
if echo "$out" | grep_all "would restart 2 stale sidecar(s): a1 a2" && [ ! -s "$FAKE_SIDECAR_KILLED" ]; then
    ok "sidecars: --dry-run reports and signals nothing"
else bad "sidecars dry-run" "rc=$rc: $out"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      restarted 2 sidecar(s) onto current code: a1 a2 (verified: 0 stale, 2 current)" \
   && [ "$(tr '\n' ' ' < "$FAKE_SIDECAR_KILLED")" = "111 222 " ]; then
    ok "sidecars: stale pids signalled, supervisor restarts them, verified"
else bad "sidecars restart" "rc=$rc: $out killed=$(cat "$FAKE_SIDECAR_KILLED")"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    all 2 notify-sidecar(s) already run the current code"; then
    ok "sidecars: second run skips (idempotent)"
else bad "sidecars idempotent" "rc=$rc: $out"; fi
echo "$STALE2" > "$FAKE_SIDECAR_STATE"
out=$(FAKE_SIDECAR_NOFIX=1 run); rc=$?
if [ "$rc" != "0" ] && echo "$out" | grep_all "FAILED  after restart: stale=2"; then
    ok "sidecars: a restart that leaves them stale is FAILED, not OK"
else bad "sidecars no-fix" "rc=$rc: $out"; fi
echo "not json" > "$FAKE_SIDECAR_STATE"
out=$(run); rc=$?
if [ "$rc" != "0" ] && echo "$out" | grep_all "FAILED  check-stale-sidecar-code gave no readable result"; then
    ok "sidecars: unreadable detector output is FAILED (fail-closed), never a skip"
else bad "sidecars unreadable" "rc=$rc: $out"; fi
echo '{"stale_count":0,"current_count":3,"stale":[]}' > "$FAKE_SIDECAR_STATE"

# ---------------------------------------------------------------------------
# 23. T-3336 — schedule the hourly vector reindex (fake fw cron install, temp file only).
# ---------------------------------------------------------------------------
: > "$RUNME_AUDIT_CRON_FILE"
out=$(run --dry-run); rc=$?
if echo "$out" | grep_all "would run: fw cron install" && [ ! -s "$RUNME_AUDIT_CRON_FILE" ]; then
    ok "reindex: --dry-run reports and installs nothing"
else bad "reindex dry-run" "rc=$rc: $out"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      hourly vector reindex installed and verified" && grep -q 'index reindex' "$RUNME_AUDIT_CRON_FILE"; then
    ok "reindex: installed and verified on disk"
else bad "reindex install" "rc=$rc: $out"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    .* already schedules the hourly vector reindex"; then
    ok "reindex: second run skips (idempotent)"
else bad "reindex idempotent" "rc=$rc: $out"; fi
: > "$RUNME_AUDIT_CRON_FILE"
out=$(FAKE_CRON_NOINSTALL=1 run); rc=$?
if [ "$rc" != "0" ] && echo "$out" | grep_all "FAILED  fw cron install ran but"; then
    ok "reindex: an install that leaves no line is FAILED, not OK"
else bad "reindex no-install" "rc=$rc: $out"; fi
cron_both

# 25b. T-3554 — deploy the regenerated audit crontab when source and installed differ.
SRC_SAVED="$RUNME_AUDIT_CRON_SRC"
export RUNME_AUDIT_CRON_SRC="$TMP/agentic-audit-src.crontab"
{ cat "$RUNME_AUDIT_CRON_FILE"; echo '# regenerated by fw upgrade'; } > "$RUNME_AUDIT_CRON_SRC"
out=$(run --dry-run); rc=$?
if echo "$out" | grep_all "would run: fw cron install (deploy the regenerated registry crontab" && ! cmp -s "$RUNME_AUDIT_CRON_SRC" "$RUNME_AUDIT_CRON_FILE"; then
    ok "audit crontab: --dry-run reports and installs nothing"
else bad "audit crontab dry-run" "rc=$rc: $out"; fi
out=$(FAKE_CRON_NOINSTALL=1 run); rc=$?
if [ "$rc" != "0" ] && echo "$out" | grep_all "FAILED  fw cron install ran but .* still differs"; then
    ok "audit crontab: an install that leaves it different is FAILED, not OK"
else bad "audit crontab no-install" "rc=$rc: $out"; fi
out=$(FAKE_CRON_COPY_SRC=1 run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      registry crontab deployed and verified identical" && cmp -s "$RUNME_AUDIT_CRON_SRC" "$RUNME_AUDIT_CRON_FILE"; then
    ok "audit crontab: deployed and verified identical on disk"
else bad "audit crontab install" "rc=$rc: $out"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    .* already equals the registry source"; then
    ok "audit crontab: second run skips (idempotent)"
else bad "audit crontab idempotent" "rc=$rc: $out"; fi
export RUNME_AUDIT_CRON_SRC="$SRC_SAVED"
cron_both

# 25c. T-3568 — restart a stale Watchtower onto current web/ code; skip a current one.
: > "$TMP_WT_STALE"
out=$(run --dry-run); rc=$?
if echo "$out" | grep_all "would run: fw watchtower restart" && [ -e "$TMP_WT_STALE" ]; then
    ok "watchtower: --dry-run reports and restarts nothing"
else bad "watchtower dry-run" "rc=$rc: $out"; fi
out=$(FAKE_WT_RESTART_NOOP=1 run); rc=$?
if [ "$rc" != "0" ] && echo "$out" | grep_all "FAILED  fw watchtower restart ran but Watchtower is still stale"; then
    ok "watchtower: a restart that leaves it stale is FAILED, not OK"
else bad "watchtower restart-noop" "rc=$rc: $out"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      Watchtower restarted onto the current web/ code" && [ ! -e "$TMP_WT_STALE" ]; then
    ok "watchtower: stale -> restarted and verified current"
else bad "watchtower restart" "rc=$rc: $out"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    Watchtower already serves the current web/ code"; then
    ok "watchtower: second run skips (idempotent)"
else bad "watchtower idempotent" "rc=$rc: $out"; fi

# 25. T-3370 — install the cron jobs AEF 1.8.3 added (sidecar sweep), temp file only.
echo '20 * * * * root cd "/x" && "/x/fw" index reindex' > "$RUNME_AUDIT_CRON_FILE"
out=$(run --dry-run); rc=$?
if echo "$out" | grep_all "would run: fw cron install (adds the 5-minute 'fw sidecar sweep'" && ! grep -q 'sidecar sweep' "$RUNME_AUDIT_CRON_FILE"; then
    ok "sidecar sweep: --dry-run reports and installs nothing"
else bad "sweep dry-run" "rc=$rc: $out"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      sidecar ack-ledger sweep installed and verified" && grep -q 'sidecar sweep' "$RUNME_AUDIT_CRON_FILE"; then
    ok "sidecar sweep: installed and verified on disk"
else bad "sweep install" "rc=$rc: $out"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    .* already schedules the sidecar ack-ledger sweep"; then
    ok "sidecar sweep: second run skips (idempotent)"
else bad "sweep idempotent" "rc=$rc: $out"; fi
echo '20 * * * * root cd "/x" && "/x/fw" index reindex' > "$RUNME_AUDIT_CRON_FILE"
out=$(FAKE_CRON_NOINSTALL=1 run); rc=$?
if [ "$rc" != "0" ] && echo "$out" | grep_all "FAILED  fw cron install ran but .* has no 'sidecar sweep' line"; then
    ok "sidecar sweep: an install that leaves no line is FAILED, not OK"
else bad "sweep no-install" "rc=$rc: $out"; fi
cron_both

# 24. T-3343 — stop the stray hub (fake termlink, fake liveness, fake /proc only).
out=$(run); rc=$?
if echo "$out" | grep_all "skip    no live hub recorded in $TMP/stray"; then
    ok "stray hub: no pidfile in the stray dir -> skip"
else bad "stray none" "rc=$rc: $out"; fi
echo 4242 > "$TMP/stray/hub.pid"; echo alive > "$FAKE_STRAY_STATE"
out=$(run --dry-run); rc=$?
if echo "$out" | grep_all "would stop stray hub pid 4242" && grep -q alive "$FAKE_STRAY_STATE"; then
    ok "stray hub: --dry-run reports and stops nothing"
else bad "stray dry-run" "rc=$rc: $out"; fi
out=$(FAKE_STRAY_NOGUARD=1 run); rc=$?
if [ "$rc" != "0" ] && echo "$out" | grep_all "FAILED  installed termlink lacks the T-3340 guard" && grep -q alive "$FAKE_STRAY_STATE"; then
    ok "stray hub: refuses while an installed termlink lacks the guard"
else bad "stray noguard" "rc=$rc: $out"; fi
out=$(RUNME_STRAY_RESCUE_REPORT="$TMP/no-such-report.md" run); rc=$?
if [ "$rc" != "0" ] && echo "$out" | grep_all "FAILED  rescue report" && grep -q alive "$FAKE_STRAY_STATE"; then
    ok "stray hub: refuses before the mail is rescued"
else bad "stray noreport" "rc=$rc: $out"; fi
printf 'bash\0sleep\0' > "$TMP/proc/4242/cmdline"
out=$(run); rc=$?
if [ "$rc" != "0" ] && echo "$out" | grep_all "is not a termlink hub process" && grep -q alive "$FAKE_STRAY_STATE"; then
    ok "stray hub: a reused pid that is not a termlink hub is never stopped"
else bad "stray foreign pid" "rc=$rc: $out"; fi
printf 'termlink\0hub\0start\0' > "$TMP/proc/4242/cmdline"
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      stray hub pid 4242 stopped; a client without TERMLINK_RUNTIME_DIR now resolves the canonical hub pid 906"; then
    ok "stray hub: stopped and the canonical hub verified"
else bad "stray stop" "rc=$rc: $out"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    no live hub recorded"; then
    ok "stray hub: second run skips (idempotent)"
else bad "stray idempotent" "rc=$rc: $out"; fi
echo alive > "$FAKE_STRAY_STATE"
out=$(FAKE_STRAY_NOSTOP=1 run); rc=$?
if [ "$rc" != "0" ] && echo "$out" | grep_all "still alive 15 s after 'hub stop'"; then
    ok "stray hub: a hub that will not stop is FAILED, never killed hard"
else bad "stray nostop" "rc=$rc: $out"; fi
rm -f "$TMP/stray/hub.pid"; echo alive > "$FAKE_STRAY_STATE"

# 26. T-3351 — record the operator's own Human tick (T-3349), temp ledger only.
: > "$RUNME_HUMAN_TICKS_LEDGER"
out=$(run --dry-run); rc=$?
if echo "$out" | grep_all "would record that you ticked T-3349 Human AC#1" && [ ! -s "$RUNME_HUMAN_TICKS_LEDGER" ]; then
    ok "operator tick: --dry-run reports and records nothing"
else bad "tick dry-run" "rc=$rc: $out"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      recorded that you ticked T-3349 Human AC#1 (verified" \
   && grep -q '"via": "operator-ack"' "$RUNME_HUMAN_TICKS_LEDGER"; then
    ok "operator tick: recorded and verified in the ledger"
else bad "tick record" "rc=$rc: $out"; fi
# T-3393: every listed tick is recorded, one row per task, not just the first.
if echo "$out" | grep_all "OK      recorded that you ticked T-3351 Human AC#1" \
   && echo "$out" | grep_all "OK      recorded that you ticked T-3388 Human AC#1" \
   && echo "$out" | grep_all "OK      recorded that you ticked T-3291 Human AC#1" \
   && echo "$out" | grep_all "OK      recorded that you ticked T-3302 Human AC#1" \
   && echo "$out" | grep_all "OK      recorded that you ticked T-3006 Human AC#1" \
   && echo "$out" | grep_all "OK      recorded that you ticked T-3200 Human AC#1" \
   && [ "$(grep -c '"via": "operator-ack"' "$RUNME_HUMAN_TICKS_LEDGER")" = "7" ]; then
    ok "operator tick: all seven listed ticks recorded, one ledger row each"
else bad "tick record all" "rows=$(grep -c operator-ack "$RUNME_HUMAN_TICKS_LEDGER"): $out"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    T-3349 Human AC#1: your tick is already recorded"; then
    ok "operator tick: second run skips (idempotent)"
else bad "tick idempotent" "rc=$rc: $out"; fi
: > "$RUNME_HUMAN_TICKS_LEDGER"
out=$(FAKE_TICK_NOWRITE=1 run); rc=$?
if [ "$rc" != "0" ] && echo "$out" | grep_all "FAILED  human_ac_ticks ack T-3349 --ac 1 ran but"; then
    ok "operator tick: an ack that records nothing is FAILED, not OK"
else bad "tick nowrite" "rc=$rc: $out"; fi
ticks_recorded

# 27. T-3416 — current Claude Code for testdev (fake binary and installer only).
rm -f "$RUNME_TESTDEV_CLAUDE"
out=$(run --dry-run); rc=$?
if echo "$out" | grep_all "would install Claude Code for testdev" && [ ! -e "$RUNME_TESTDEV_CLAUDE" ]; then
    ok "testdev claude: --dry-run reports and installs nothing"
else bad "testdev dry-run" "rc=$rc: $out"; fi
fake_claude 2.1.27
out=$(FAKE_CLAUDE_NEW=2.1.300 run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      testdev now has Claude Code 2.1.300" && "$RUNME_TESTDEV_CLAUDE" --version | grep_all 2.1.300; then
    ok "testdev claude: an old version is replaced and verified by running it"
else bad "testdev install" "rc=$rc: $out"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    testdev already has Claude Code 2.1.300"; then
    ok "testdev claude: second run skips (idempotent)"
else bad "testdev idempotent" "rc=$rc: $out"; fi
fake_claude 2.1.27
out=$(FAKE_CLAUDE_NEW= run); rc=$?
if [ "$rc" != "0" ] && echo "$out" | grep_all "FAILED  the installer ran but .* reports '2.1.27', need >= 2.1.296"; then
    ok "testdev claude: an installer that leaves the old version is FAILED, not OK"
else bad "testdev old stays" "rc=$rc: $out"; fi
rm -f "$RUNME_TESTDEV_CLAUDE"
out=$(FAKE_CLAUDE_NEW= run); rc=$?
if [ "$rc" != "0" ] && echo "$out" | grep_all "FAILED  the installer ran but .* reports 'nothing'"; then
    ok "testdev claude: an installer that leaves no binary is FAILED, not OK"
else bad "testdev none" "rc=$rc: $out"; fi
fake_claude 2.1.296

# 28. T-3421 — claude-fw on PATH becomes the router (fake files only).
cfw_old "$TMP/cfw-a"; rm -f "$TMP/cfw-b"; rm -rf "$RUNME_CLAUDE_FW_BACKUP_DIR"
out=$(RUNME_CLAUDE_FW_TARGETS="$TMP/cfw-a $TMP/cfw-b" run --dry-run); rc=$?
if echo "$out" | grep_all "would replace $TMP/cfw-a" && grep -q "old fixed copy" "$TMP/cfw-a" && [ ! -e "$TMP/cfw-b" ]; then
    ok "claude-fw router: --dry-run reports and changes nothing"
else bad "cfw dry-run" "rc=$rc: $out"; fi
out=$(RUNME_CLAUDE_FW_TARGETS="$TMP/cfw-a $TMP/cfw-b" run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      $TMP/cfw-a is now the claude-fw router" && cmp -s "$TMP/cfw-a" "$RUNME_CLAUDE_FW_ROUTER" \
   && ls "$RUNME_CLAUDE_FW_BACKUP_DIR" | grep_all cfw-a && grep -q "old fixed copy" "$RUNME_CLAUDE_FW_BACKUP_DIR"/*cfw-a*; then
    ok "claude-fw router: a fixed copy is replaced, verified on disk, and backed up"
else bad "cfw replace" "rc=$rc: $out"; fi
if echo "$out" | grep_all "skip    $TMP/cfw-b does not exist here" && [ ! -e "$TMP/cfw-b" ]; then
    ok "claude-fw router: an absent path is left alone, never created"
else bad "cfw absent" "rc=$rc: $out"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    $TMP/cfw-a is already the claude-fw router"; then
    ok "claude-fw router: second run skips (idempotent)"
else bad "cfw idempotent" "rc=$rc: $out"; fi
cfw_old "$TMP/cfw-a"
out=$(RUNME_CLAUDE_FW_ROUTER="$TMP/no-such-router" run); rc=$?
if [ "$rc" != "0" ] && echo "$out" | grep_all "FAILED  the router .* is missing" && grep -q "old fixed copy" "$TMP/cfw-a"; then
    ok "claude-fw router: a missing router is FAILED and nothing is touched"
else bad "cfw no router" "rc=$rc: $out"; fi
cfw_router "$TMP/cfw-a"

# T-3435 (P3): sidecar supervision install — systemd must RESOLVE the template,
# a host without systemd skips the unit and says cron supervises.
rm -f "$SCU/units/termlink-sidecar@.service"; touch "$SCU/broken"
out=$(run); rc=$?
if [ "$rc" != "0" ] && echo "$out" | grep_all "FAILED  .*termlink-sidecar@.service installed but systemd does not resolve"; then
    ok "sidecar unit: a template systemd does not resolve is FAILED, not OK"
else bad "sidecar unit unresolved" "rc=$rc: $out"; fi
rm -f "$SCU/broken" "$SCU/units/termlink-sidecar@.service"
printf '#!/usr/bin/env bash\nexit 1\n' > "$SCU/systemctl-fail"; chmod +x "$SCU/systemctl-fail"
out=$(RUNME_SIDECAR_SYSTEMCTL="$SCU/systemctl-fail" run); rc=$?
if [ "$rc" != "0" ] && echo "$out" | grep_all "FAILED  installed .* but daemon-reload failed"; then
    ok "sidecar unit: a failed daemon-reload is FAILED"
else bad "sidecar unit daemon-reload" "rc=$rc: $out"; fi
rm -f "$SCU/units/termlink-sidecar@.service"
out=$(RUNME_SIDECAR_SYSTEMD_RUN="$SCU/no-systemd" run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "no systemd on this host: the cron backstop is the sidecar supervisor" \
   && [ ! -e "$SCU/units/termlink-sidecar@.service" ]; then
    ok "sidecar unit: a host without systemd skips the unit and names cron as the supervisor"
else bad "sidecar no-systemd" "rc=$rc: $out"; fi
run >/dev/null 2>&1

# T-3438 (P7): W1 — readiness every run, switch-on only on a recorded go.
: > "$SCU/w1-calls"; out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "W1 is ready; waiting for the operator's go" && grep -qx -- "--check" "$SCU/w1-calls" && ! grep -q -- "--apply" "$SCU/w1-calls"; then
    ok "W1: without a recorded go only the read-only check runs"
else bad "W1 default" "rc=$rc: $out"; fi
: > "$SCU/w1-calls"; out=$(RUNME_W1_GO="2026-10-13|fixture" run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      W1 pair provisioned and running" && grep -qx -- "--apply" "$SCU/w1-calls"; then
    ok "W1: with a recorded go it provisions and reports OK"
else bad "W1 go" "rc=$rc: $out"; fi
out=$(RUNME_W1_GO="2026-10-13|fixture" FAKE_W1_APPLY_RC=1 run); rc=$?
if [ "$rc" != "0" ] && echo "$out" | grep_all "FAILED  W1 provisioning"; then
    ok "W1: a failed provisioning is FAILED, not OK"
else bad "W1 apply fail" "rc=$rc: $out"; fi

# T-3936 (P-36a): a sidecar for every other project, from the declared table.
P36A_ROW="117-game|/x/117|claude-117"
: > "$SCU/p36a-calls"; out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    no project declared yet" && [ ! -s "$SCU/p36a-calls" ]; then
    ok "P-36a: an empty table provisions nothing and says so"
else bad "P-36a empty" "rc=$rc: $out"; fi
: > "$SCU/p36a-calls"; out=$(RUNME_P36A_PROJECTS="$P36A_ROW" run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      117-game: sidecar provisioned and running for claude-117 (switches off)" \
   && grep -qx -- "--check foreign=1 project=117-game dir=/x/117 agents=claude-117" "$SCU/p36a-calls" \
   && grep -qx -- "--apply foreign=1 project=117-game dir=/x/117 agents=claude-117" "$SCU/p36a-calls"; then
    ok "P-36a: a ready project is provisioned in the other-project mode with its id, directory and agent ids"
else bad "P-36a ready" "rc=$rc: $out"; fi
out=$(RUNME_P36A_PROJECTS="$P36A_ROW" FAKE_P36A_DONE=1 run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    117-game: sidecar already provisioned and running" && ! echo "$out" | grep_all "OK      117-game"; then
    ok "P-36a: a second run that writes nothing is skip, not OK"
else bad "P-36a idempotent" "rc=$rc: $out"; fi
: > "$SCU/p36a-calls"; out=$(RUNME_P36A_PROJECTS="$P36A_ROW" FAKE_P36A_NOTREADY="117-game" run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    117-game: not ready, nothing provisioned" && echo "$out" | grep_all "NOT READY  fake" && ! grep -q -- "--apply" "$SCU/p36a-calls"; then
    ok "P-36a: a project whose own part is not done is skip with its reasons, and is not provisioned"
else bad "P-36a waiting" "rc=$rc: $out"; fi
echo '{}' > "$W1R/conf/claude-117.json"
: > "$SCU/p36a-calls"; out=$(RUNME_P36A_PROJECTS="$P36A_ROW" FAKE_P36A_NOTREADY="117-game" run); rc=$?
if [ "$rc" != "0" ] && echo "$out" | grep_all "FAILED  117-game: was provisioned and is no longer ready" && ! grep -q -- "--apply" "$SCU/p36a-calls"; then
    ok "P-36a: a provisioned project that is no longer ready is FAILED, not skip"
else bad "P-36a regression" "rc=$rc: $out"; fi
rm -f "$W1R/conf/claude-117.json"
out=$(RUNME_P36A_PROJECTS="$P36A_ROW" FAKE_P36A_APPLY_RC=1 run); rc=$?
if [ "$rc" != "0" ] && echo "$out" | grep_all "FAILED  117-game: provisioning" && ! echo "$out" | grep_all "OK      117-game"; then
    ok "P-36a: a failed provisioning is FAILED, not OK"
else bad "P-36a apply fail" "rc=$rc: $out"; fi
: > "$SCU/p36a-calls"; out=$(RUNME_P36A_PROJECTS="117-game|/x/117" run); rc=$?
if [ "$rc" != "0" ] && echo "$out" | grep_all "FAILED  table line 1 is not <project>|<directory>|<agent ids>" && [ ! -s "$SCU/p36a-calls" ]; then
    ok "P-36a: a table line without agent ids is FAILED and nothing is called"
else bad "P-36a bad row" "rc=$rc: $out"; fi
: > "$SCU/p36a-calls"; out=$(RUNME_P36A_PROJECTS="# order ruled 2026-12-10
$P36A_ROW

832-wf|/x/832|wf-main wf-alt" FAKE_P36A_NOTREADY="117-game" run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    117-game: not ready" && echo "$out" | grep_all "OK      832-wf: sidecar provisioned and running for wf-main wf-alt" \
   && grep -qx -- "--apply foreign=1 project=832-wf dir=/x/832 agents=wf-main wf-alt" "$SCU/p36a-calls" \
   && [ "$(grep -c -- "--apply" "$SCU/p36a-calls")" = 1 ] && ! echo "$out" | grep_all "no project declared yet"; then
    ok "P-36a: each project is handled on its own; a waiting one does not hold back a ready one; comments and blank lines are ignored"
else bad "P-36a two rows" "rc=$rc: $out"; fi
# Ruling A: the pair's address book names every provisioned sidecar of the table.
mkdir -p "$W1R/conf/instances"; : > "$SCU/w1-env"
out=$(RUNME_P36A_PROJECTS="$P36A_ROW" RUNME_W1_GO="2026-10-13|fixture" FAKE_W1_ENVLOG="$SCU/w1-env" run); rc=$?
if [ "$rc" = "0" ] && grep -qx -- "--check extra=" "$SCU/w1-env" && ! grep -q "extra=claude-117" "$SCU/w1-env"; then
    ok "P-36a: an agent id with no instance id yet is not written into the pair's address book"
else bad "P-36a pair book none" "rc=$rc: $(cat "$SCU/w1-env")"; fi
echo "claude-117.w1-x" > "$W1R/conf/instances/claude-117"; : > "$SCU/w1-env"; : > "$SCU/p36a-env"
out=$(RUNME_P36A_PROJECTS="$P36A_ROW
832-wf|/x/832|wf-main wf-alt" RUNME_W1_GO="2026-10-13|fixture" FAKE_W1_ENVLOG="$SCU/w1-env" FAKE_P36A_ENVLOG="$SCU/p36a-env" run); rc=$?
if [ "$(grep -c "extra=unset" "$SCU/p36a-env")" = 4 ] && ! grep -q "extra=claude" "$SCU/p36a-env"; then
    ok "P-36a: the pair's book peers never reach another project's provisioning (field: a sidecar was written a book naming itself)"
else bad "P-36a pair book leak" "$(cat "$SCU/p36a-env")"; fi
if [ "$rc" = "0" ] && grep -qx -- "--apply extra=claude-117=claude-117.w1-x" "$SCU/w1-env" && echo "$out" | grep_all "book    other projects' sidecars this pair can write to: claude-117=claude-117.w1-x" \
   && [ "$(grep -c -- "--apply" "$SCU/w1-env")" = 1 ]; then
    ok "P-36a: a provisioned sidecar is passed to the pair's provisioning as a book peer, once, and unprovisioned ids are left out"
else bad "P-36a pair book" "rc=$rc: $(cat "$SCU/w1-env")"; fi
# a sidecar provisioned DURING the run reaches the pair's book in the same run (the fake writes the instance on apply)
rm -f "$W1R/conf/instances/claude-117"; : > "$SCU/w1-env"
out=$(RUNME_P36A_PROJECTS="$P36A_ROW" RUNME_W1_GO="2026-10-13|fixture" FAKE_W1_ENVLOG="$SCU/w1-env" FAKE_P36A_INSTANCE="$W1R/conf/instances/claude-117" run); rc=$?
if [ "$rc" = "0" ] && [ "$(tail -1 "$SCU/w1-env")" = "--apply extra=claude-117=claude-117.fake" ] && echo "$out" | grep_all "OK      this project's pair now has in its address book: claude-117=claude-117.fake"; then
    ok "P-36a: a sidecar provisioned in this run is written into the pair's address book in the same run"
else bad "P-36a pair book same run" "rc=$rc: $(cat "$SCU/w1-env")"; fi
: > "$SCU/w1-env"
out=$(RUNME_P36A_PROJECTS="$P36A_ROW" RUNME_W1_GO="2026-10-13|fixture" FAKE_W1_ENVLOG="$SCU/w1-env" FAKE_W1_APPLY_RC=1 FAKE_P36A_INSTANCE="$W1R/conf/instances/claude-117b" run); rc=$?
rm -f "$W1R/conf/instances/claude-117" "$W1R/conf/instances/claude-117b"
if [ "$rc" != "0" ]; then ok "P-36a: a pair provisioning that fails is FAILED"
else bad "P-36a pair book fail" "rc=$rc"; fi
: > "$SCU/p36a-calls"; out=$(RUNME_P36A_PROJECTS="$P36A_ROW" run --dry-run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "would provision and start a sidecar for 117-game: claude-117" && ! grep -q -- "--apply" "$SCU/p36a-calls"; then
    ok "P-36a: a dry run reads readiness and provisions nothing"
else bad "P-36a dry run" "rc=$rc: $out"; fi

# T-3438: the kill switch runs alone, needs a reason, reads each flip back.
: > "$SCU/w1-calls"; out=$(run --sidecar-delivery off --why "fixture drill"); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      delivery off on every listed sidecar" \
   && grep -q "sidecar admin delivery off --why fixture drill --all --list $SCU/admin.list" "$SCU/w1-calls" \
   && ! echo "$out" | grep_all "1. Cron installs"; then
    ok "kill switch: flips every listed sidecar and runs no other action"
else bad "kill switch" "rc=$rc: $out"; fi
out=$(run --sidecar-delivery off); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all -- "--why"; then ok "kill switch: refuses without a reason"
else bad "kill switch no why" "rc=$rc: $out"; fi
out=$(FAKE_KS_RC=1 run --sidecar-delivery off --why x); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "FAILED  at least one sidecar did not confirm"; then ok "kill switch: an unconfirmed flip is FAILED"
else bad "kill switch unconfirmed" "rc=$rc: $out"; fi
out=$(RUNME_SIDECAR_ADMIN_LIST="$SCU/none.list" run --sidecar-delivery on --why x); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "no sidecars listed"; then ok "kill switch: an empty list switches nothing and says so"
else bad "kill switch empty list" "rc=$rc: $out"; fi


# ---------------------------------------------------------------------------
# 23. T-3443 — cap leftover forever project inboxes (fake termlink, scratch state only).
# ---------------------------------------------------------------------------
echo "forever 0 1042 1041 969" > "$FAKE_INBOX_STATE"; echo 1040 > "$TMP/inbox.marker"
out=$(run --dry-run); rc=$?
if echo "$out" | grep_all "would set inbox:t/010 retention forever -> messages 1000 and sweep offsets <= 41" && grep -q "^forever 0 1042 1041 969$" "$FAKE_INBOX_STATE"; then
    ok "inbox: --dry-run reports the cut and changes nothing"
else bad "inbox dry-run" "rc=$rc: $out"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      inbox:t/010 now keeps the newest 1000; swept to 1000 records, every reader was past offset 41 (verified)" && grep -q "^messages 1000 1000 " "$FAKE_INBOX_STATE"; then
    ok "inbox: readers past the cut -> capped, swept, verified"
else bad "inbox cap" "rc=$rc: $out $(cat "$FAKE_INBOX_STATE")"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    inbox:t/010 already keeps the newest 1000"; then ok "inbox: second run skips (idempotent)"
else bad "inbox idempotent" "rc=$rc: $out"; fi
echo "forever 0 1500 1499 300" > "$FAKE_INBOX_STATE"
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "HELD    inbox:t/010: refused — a reader is behind the cut point 499 (hub receipt at 300)" && echo "$out" | grep_all " 1 held, 0 failed" && grep -q "^forever 0 1500 1499 300$" "$FAKE_INBOX_STATE"; then
    ok "inbox: a hub reader behind the cut is HELD (rc 0, T-3606), nothing changed"
else bad "inbox receipt behind" "rc=$rc: $out"; fi
echo "forever 0 1500 1499 1499" > "$FAKE_INBOX_STATE"; echo 200 > "$TMP/inbox.marker"
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "HELD .*alert marker at 200" && grep -q "^forever 0 1500 " "$FAKE_INBOX_STATE"; then
    ok "inbox: our own alert marker behind the cut is HELD"
else bad "inbox marker behind" "rc=$rc: $out"; fi
echo "forever 0 1500 1499 none" > "$FAKE_INBOX_STATE"
out=$(RUNME_INBOX_TOPICS="inbox:t/aef|" run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "HELD    inbox:t/aef: refused — no reader position is known" && grep -q "^forever 0 1500 " "$FAKE_INBOX_STATE"; then
    ok "inbox: no known reader position is HELD, never assumed read"
else bad "inbox no readers" "rc=$rc: $out"; fi
echo "forever 0 1500 1499 1499" > "$FAKE_INBOX_STATE"; printf 'x' > "$TMP/inbox.marker"
out=$(run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "FAILED  inbox:t/010: alert marker unreadable" && grep -q "^forever 0 1500 " "$FAKE_INBOX_STATE"; then
    ok "inbox: an unreadable alert marker is FAILED (could not look), not HELD"
else bad "inbox marker unreadable" "rc=$rc: $out"; fi
echo "forever 0 1500 1499 1499" > "$FAKE_INBOX_STATE"; echo 1499 > "$TMP/inbox.marker"
out=$(FAKE_INBOX_NOSWEEP=1 run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "FAILED  inbox:t/010: after set-retention + sweep it reads 'messages 1000 1500'"; then
    ok "inbox: a sweep that does not take effect is FAILED, not OK"
else bad "inbox no-sweep" "rc=$rc: $out"; fi
echo "forever 0 182 181 none" > "$FAKE_INBOX_STATE"
out=$(RUNME_INBOX_TOPICS="inbox:t/small|" run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      inbox:t/small now keeps the newest 1000; 182 records, nothing deleted (verified)"; then
    ok "inbox: under the cap with no known reader -> policy set, nothing deleted, said so"
else bad "inbox small" "rc=$rc: $out"; fi
echo "messages 1000 1000 4999 4999" > "$FAKE_INBOX_STATE"
out=$(FAKE_INBOX_MISSING=1 run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "FAILED  inbox:t/010: cannot read it on the local hub"; then ok "inbox: an unreadable topic is FAILED, never a skip"
else bad "inbox missing" "rc=$rc: $out"; fi
echo "messages 1000 1000 4999 4999" > "$FAKE_INBOX_STATE"; echo 4999 > "$TMP/inbox.marker"


# ---------------------------------------------------------------------------
# 24. T-3426 — the W1 kill-switch drill runs once and records a pass (fake drill only).
# ---------------------------------------------------------------------------
rm -f "$RUNME_W1_DRILL_DONE" "$FAKE_DRILL_RAN"
out=$(run --dry-run); rc=$?
if echo "$out" | grep_all "would run the W1 kill-switch drill" && [ ! -f "$FAKE_DRILL_RAN" ]; then ok "drill: --dry-run runs nothing"
else bad "drill dry-run" "rc=$rc: $out"; fi
out=$(FAKE_DRILL_RC=1 run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "FAILED  W1 kill-switch drill rc=1" && [ ! -s "$RUNME_W1_DRILL_DONE" ]; then ok "drill: a failed drill is FAILED and records no pass"
else bad "drill fail" "rc=$rc: $out"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      W1 kill-switch drill passed" && grep -q "8 passed, 0 failed" "$RUNME_W1_DRILL_DONE"; then ok "drill: a pass is recorded"
else bad "drill pass" "rc=$rc: $out"; fi
: > "$FAKE_DRILL_RAN"; out=$(run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    the W1 kill-switch drill already passed" && [ ! -s "$FAKE_DRILL_RAN" ]; then ok "drill: once passed it never runs again (idempotent)"
else bad "drill idempotent" "rc=$rc: $out"; fi

# ---------------------------------------------------------------------------
# 25. T-3440 5c — attach driver scoring specs (scratch arc + fake attach only).
# ---------------------------------------------------------------------------
arcs_specced 0
out=$(run --dry-run); rc=$?
if echo "$out" | grep_all "would attach .*AS_FAILURE_OBSERVABILITY" && ! grep -q "scoring:" "$RUNME_ARCS_DIR/arc-substrate-fitness.yaml"; then ok "specs: --dry-run attaches nothing"
else bad "specs dry-run" "rc=$rc: $out"; fi
out=$(FAKE_ATTACH_LIE=1 run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "attach reported success but no valid scoring block is stored"; then ok "specs: a claimed attach that stored nothing is FAILED"
else bad "specs lie" "rc=$rc: $out"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && [ "$(echo "$out" | grep -c "OK      attached and verified")" = "6" ] && grep -q "scoring:" "$RUNME_ARCS_DIR/arc-011.yaml"; then ok "specs: all six attached and verified on disk, both arcs"
else bad "specs attach" "rc=$rc: $out"; fi
out=$(run); rc=$?
if [ "$rc" = "0" ] && [ "$(echo "$out" | grep -c "already carries a scoring spec")" = "6" ]; then ok "specs: idempotent (skips once attached)"
else bad "specs idempotent" "rc=$rc: $out"; fi

# ---------------------------------------------------------------------------
# T-3311 action 21 — retention sweeper on the .122 hub, through fakes only.
# ---------------------------------------------------------------------------
sweep_case() { echo "$1" > "$FAKE_SWEEP_FILE"; rm -f "$F/remote-cmds"; }
export RUNME_SWEEP_HUB=fake-hub
sweep_case 3600
out=$(run); s21=$(echo "$out" | sed -n '/^.*21\. Retention sweeper/,/^.*Verification/p')
if echo "$s21" | grep_all "skip    fake-hub already sweeps every 3600s" && ! grep -q "t3311" "$F/remote-cmds" 2>/dev/null; then
    ok "sweeper: already on => skip, nothing sent to the hub"
else bad "sweeper skip" "$s21"; fi
sweep_case 0
out=$(run --dry-run); s21=$(echo "$out" | sed -n '/^.*21\. Retention sweeper/,/^.*Verification/p')
if echo "$out" | grep_all "21. Retention sweeper on for the .122 hub — THE .122 HUB RESTARTS" \
   && echo "$s21" | grep_all "would add TERMLINK_SWEEP_INTERVAL_SECS=3600 .* and RESTART that hub" \
   && ! grep -q "t3311" "$F/remote-cmds" 2>/dev/null; then
    ok "sweeper: heading says the hub restarts; --dry-run sends nothing"
else bad "sweeper dry-run" "$s21"; fi
sweep_case 0
out=$(run); s21=$(echo "$out" | sed -n '/^.*21\. Retention sweeper/,/^.*Verification/p')
if echo "$s21" | grep_all "OK      fake-hub restarted and sweeps every 3600s" \
   && grep -q "termlink-hub.service.d/t3311-sweep.conf" "$F/remote-cmds" && grep -q "daemon-reload" "$F/remote-cmds" \
   && grep -q "systemctl restart termlink-hub" "$F/remote-cmds"; then
    ok "sweeper: drop-in written, daemon-reload, restart through the unit, verified 3600"
else bad "sweeper apply" "$s21 // $(cat "$F/remote-cmds" 2>/dev/null)"; fi
sweep_case 0
out=$(FAKE_UNIT=0 run); rc=$?; s21=$(echo "$out" | sed -n '/^.*21\. Retention sweeper/,/^.*Verification/p')
if [ "$rc" = "1" ] && echo "$s21" | grep_all "FAILED  fake-hub has no termlink-hub.service — nothing changed"; then
    ok "sweeper: no unit => FAILED, nothing changed"
else bad "sweeper no unit" "rc=$rc: $s21"; fi
sweep_case 0
out=$(FAKE_SWEEP_APPLIES=0 run); rc=$?; s21=$(echo "$out" | sed -n '/^.*21\. Retention sweeper/,/^.*Verification/p')
if [ "$rc" = "1" ] && echo "$s21" | grep_all "FAILED  fake-hub after restart: interval='0' (want 3600)"; then
    ok "sweeper: restart that does not take effect => FAILED (verified, not trusted)"
else bad "sweeper not applied" "rc=$rc: $s21"; fi
sweep_case 3600; unset RUNME_SWEEP_HUB

# ---------------------------------------------------------------------------
# T-3477 action 22 — ring20's pack: verify before and after, delete the drop only when
# the copy verifies, never place it where git would track it.
# ---------------------------------------------------------------------------
s22() { echo "$1" | sed -n '/^.*22\. ring20.s deep-inception pack/,/^.*Verification/p'; }
pack_reset() { rm -rf "$RUNME_PACK_DEST"; rm -f "$RUNME_PACK_SRC"; }
out=$(run); x=$(s22 "$out")
if echo "$x" | grep_all "skip    pack already in .* verified; the /var/tmp drop is gone"; then ok "pack: already imported, drop gone => skip"
else bad "pack skip" "$x"; fi
pack_reset; cp "$TMP/pack-good.tgz" "$RUNME_PACK_SRC"
out=$(run --dry-run); x=$(s22 "$out")
if echo "$x" | grep_all "\[DRY\]   would unpack" && [ -e "$RUNME_PACK_SRC" ] && [ ! -d "$RUNME_PACK_DEST" ]; then ok "pack: --dry-run changes nothing"
else bad "pack dry-run" "$x"; fi
out=$(run); x=$(s22 "$out")
if echo "$x" | grep_all "OK      pack unpacked into" && [ ! -e "$RUNME_PACK_SRC" ] && [ -f "$RUNME_PACK_DEST/pack/plan.md" ]; then
    ok "pack: unpacked, verified, drop deleted"
else bad "pack apply" "$x"; fi
if [ -z "$(find "$RUNME_PACK_DEST" -perm /077 -print -quit)" ]; then ok "pack: unpacked tree is owner-only on disk (tar does not leave it 755)"
else bad "pack mode" "$(find "$RUNME_PACK_DEST" -perm /077 | head -3)"; fi
chmod -R go+rX "$RUNME_PACK_DEST"
out=$(run); rc=$?; x=$(s22 "$out")
if [ "$rc" = "0" ] && echo "$x" | grep_all "OK      .* was group/other-readable; now owner-only" && [ -z "$(find "$RUNME_PACK_DEST" -perm /077 -print -quit)" ]; then
    ok "pack: imported but readable => tightened to owner-only"
else bad "pack tighten" "rc=$rc: $x"; fi
pack_reset; printf 'not the pack' > "$RUNME_PACK_SRC"
out=$(run); rc=$?; x=$(s22 "$out")
if [ "$rc" = "1" ] && echo "$x" | grep_all "FAILED  .* sha256 .* does not match" && [ -e "$RUNME_PACK_SRC" ] && [ ! -d "$RUNME_PACK_DEST" ]; then
    ok "pack: wrong sha256 => FAILED, nothing copied, drop kept"
else bad "pack wrong sha" "rc=$rc: $x"; fi
pack_reset; mkdir -p "$TMP/packbad/pack"; cp "$TMP/packsrc/pack/"* "$TMP/packbad/pack/"; printf 'tampered\n' > "$TMP/packbad/pack/plan.md"
tar -czf "$RUNME_PACK_SRC" -C "$TMP/packbad" pack
out=$(RUNME_PACK_SHA="$(sha256sum "$RUNME_PACK_SRC" | cut -d' ' -f1)" run); rc=$?; x=$(s22 "$out")
if [ "$rc" = "1" ] && echo "$x" | grep_all "FAILED  unpacked files do not match the SHA256SUMS inside" && [ -e "$RUNME_PACK_SRC" ]; then
    ok "pack: contents not matching SHA256SUMS => FAILED, drop kept"
else bad "pack tampered" "rc=$rc: $x"; fi
pack_reset; cp "$TMP/pack-good.tgz" "$RUNME_PACK_SRC"; mkdir -p "$TMP/plainrepo"; git -C "$TMP/plainrepo" init -q 2>/dev/null
out=$(RUNME_PACK_GITROOT="$TMP/plainrepo" RUNME_PACK_DEST="$TMP/plainrepo/pack" run); rc=$?; x=$(s22 "$out")
if [ "$rc" = "1" ] && echo "$x" | grep_all "FAILED  .* is not gitignored" && [ ! -d "$TMP/plainrepo/pack" ] && [ -e "$RUNME_PACK_SRC" ]; then
    ok "pack: destination git would track => FAILED, nothing placed"
else bad "pack not ignored" "rc=$rc: $x"; fi
pack_reset; mkdir -p "$RUNME_PACK_DEST" && tar -xzf "$TMP/pack-good.tgz" -C "$RUNME_PACK_DEST" && chmod -R go-rwx "$RUNME_PACK_DEST"

# ---------------------------------------------------------------------------
# T-3615 action 1b — the background-class line on installed crontabs it does not manage.
# ---------------------------------------------------------------------------
s1b() { echo "$1" | sed -n '/^.*1b\. Background-class line/,/^.*2\. /p'; }
grep -vx 'TERMLINK_WORKER_CLASS=background' "$REPO_ROOT/.context/cron/heartbeat.crontab" > "$TMP/cron/termlink-heartbeat"
{ grep -vx 'TERMLINK_WORKER_CLASS=background' "$REPO_ROOT/.context/cron/presence-sweep.crontab"; echo '# hand edit'; } > "$TMP/cron/termlink-presence-sweep"
cp "$TMP/cron/termlink-presence-sweep" "$TMP/presence.before"
out=$(run --dry-run); x=$(s1b "$out")
if echo "$x" | grep_all "would add the background-class line: .*heartbeat.crontab" && ! grep -q TERMLINK_WORKER_CLASS "$TMP/cron/termlink-heartbeat"; then
    ok "1b: --dry-run names the env-only drift and writes nothing"
else bad "1b dry-run" "$x"; fi
out=$(run); rc=$?; x=$(s1b "$out")
if [ "$rc" = "0" ] && echo "$x" | grep_all "OK      1 installed crontab(s) now carry TERMLINK_WORKER_CLASS=background" \
   && cmp -s "$REPO_ROOT/.context/cron/heartbeat.crontab" "$TMP/cron/termlink-heartbeat"; then
    ok "1b: an installed copy differing ONLY by the class line is reinstalled and verified identical"
else bad "1b resync" "rc=$rc: $x"; fi
if echo "$x" | grep_all "left alone .*termlink-presence-sweep" && cmp -s "$TMP/presence.before" "$TMP/cron/termlink-presence-sweep"; then
    ok "1b: an installed copy with any other drift is named and left untouched"
else bad "1b other drift" "$x"; fi
rm -f "$TMP/cron/termlink-presence-sweep"
out=$(run); x=$(s1b "$out")
if echo "$x" | grep_all "skip    every installed crontab already carries"; then ok "1b: second run skips (idempotent)"
else bad "1b idempotent" "$x"; fi
rm -f "$TMP/cron/termlink-heartbeat"

# ---------------------------------------------------------------------------
# T-3615 action 22b — scoped .107 tokens on the fleet hubs, through fakes.
# ---------------------------------------------------------------------------
s22b() { echo "$1" | sed -n '/^.*22b\. Scoped .107 tokens/,/^.*22c\. /p'; }
TOKF="$TR/.termlink/secrets/107-hub.token"; TOKSTATE="$F/tok-state/fake-hub.state"
mints() { [ -f "$F/tok-mints" ] && wc -l < "$F/tok-mints" || echo 0; }
tok_reset; rm -f "$TMP/cron/termlink-fleet-token-remint"; cp "$TR/.termlink/hubs.toml" "$TMP/hubs.before"
out=$(run --dry-run); x=$(s22b "$out")
if echo "$x" | grep_all "\[DRY\]   fake-hub: would mint an Interact token on .107 (no verified token on record)" && [ ! -e "$TOKF" ] \
   && [ "$(mints)" = 0 ] && cmp -s "$TMP/hubs.before" "$TR/.termlink/hubs.toml" && [ ! -e "$TOKSTATE" ]; then
    ok "22b: --dry-run probes, names the mint, mints and writes nothing"
else bad "22b dry-run" "$x"; fi
out=$(run); rc=$?; x=$(s22b "$out")
if [ "$rc" = "0" ] && echo "$x" | grep_all "OK      fake-hub: Interact token installed and proven" \
   && [ "$(stat -c %a "$TOKF")" = 600 ] && [ "$(sha256sum < "$TOKF" | cut -d' ' -f1)" = "$(sed -n 's/^token_sha256=//p' "$TOKSTATE")" ] \
   && grep -q "^token_file = \"$TOKF\"$" "$TR/.termlink/hubs.toml" && grep -q '^secret_file = ".*/107-hub.hex"$' "$TR/.termlink/hubs.toml" \
   && grep -q '^secret_file = "/nonexistent/local.hex"$' "$TR/.termlink/hubs.toml" \
   && ! grep -qE "^(secret_file|secret) *=" "$TR/.termlink/token-only-home/.termlink/hubs.toml" && grep -q "^token_file = " "$TR/.termlink/token-only-home/.termlink/hubs.toml"; then
    ok "22b: mints, installs (0600, sha on record), adds token_file and KEEPS the secret_file line; the token-only home holds no secret"
else bad "22b install" "rc=$rc: $x"; fi
if grep -qx "list token $TR/.termlink/token-only-home" "$F/tok-auth" && grep -qx "post token $TR/.termlink/token-only-home" "$F/tok-auth" \
   && ! grep -q "secret" "$F/tok-auth"; then
    ok "22b: the proof authenticated with the TOKEN (list + accepted post), never the secret"
else bad "22b token proof" "$(cat "$F/tok-auth" 2>/dev/null)"; fi
if ! echo "$out" | grep_all -F "$(cat "$TOKF")" && ! echo "$out" | grep_all -F "fixture-not-a-secret"; then
    ok "22b: neither the token nor the secret appears in runme's output"
else bad "22b leak" "token or secret printed"; fi
if echo "$x" | grep_all "note    fake-hub signs its posts as 0123456789abcdef" && cmp -s "$REPO_ROOT/.context/cron/fleet-token-remint.crontab" "$TMP/cron/termlink-fleet-token-remint" \
   && grep -q "fleet-token-probe" "$F/tok-local"; then
    ok "22b: names the host's signing fingerprint, installs the re-mint cron, creates the scratch topic on .107"
else bad "22b note/cron" "$x"; fi
n=$(mints); out=$(run); rc=$?; x=$(s22b "$out")
if [ "$rc" = "0" ] && echo "$x" | grep_all "skip    fake-hub: verified token on record, installed unchanged" && [ "$(mints)" = "$n" ]; then
    ok "22b: second run skips (idempotent), mints nothing"
else bad "22b idempotent" "rc=$rc: $x"; fi
old_sha=$(sha256sum < "$TOKF"); sed -i "s/^expires_at=.*/expires_at=$(( $(date +%s) + 3600 ))/" "$TOKSTATE"
out=$(run); rc=$?; x=$(s22b "$out")
if [ "$rc" = "0" ] && echo "$x" | grep_all "OK      fake-hub: Interact token installed" && [ "$(mints)" = $((n + 1)) ] && [ "$(sha256sum < "$TOKF")" != "$old_sha" ]; then
    ok "22b: a token with under 3 days left is re-minted and replaced"
else bad "22b renew" "rc=$rc: $x"; fi
echo "tampered" > "$TOKF"; chmod 600 "$TOKF"; out=$(run); rc=$?; x=$(s22b "$out")
if [ "$rc" = "0" ] && echo "$x" | grep_all "OK      fake-hub: Interact token installed" && [ "$(sha256sum < "$TOKF" | cut -d' ' -f1)" = "$(sed -n 's/^token_sha256=//p' "$TOKSTATE")" ]; then
    ok "22b: an installed token that differs from the record is replaced"
else bad "22b tamper" "rc=$rc: $x"; fi
cp "$TOKSTATE" "$TMP/state.before"; rm -f "$TOKSTATE"
out=$(FAKE_TOK_POST_FAIL=1 run); rc=$?; x=$(s22b "$out")
if [ "$rc" = "1" ] && echo "$x" | grep_all "FAILED  fake-hub: token authenticated but a post to fleet-token-probe on .107 was not accepted" && [ ! -e "$TOKSTATE" ]; then
    ok "22b: a post that is not accepted => FAILED, nothing recorded"
else bad "22b post fail" "rc=$rc: $x"; fi
out=$(FAKE_RR_AUTH_RC=1 run); rc=$?; x=$(s22b "$out")
if [ "$rc" = "1" ] && echo "$x" | grep_all "FAILED  fake-hub: channel list --hub 192.168.10.107:9100 with the token-only config did not authenticate" && [ ! -e "$TOKSTATE" ]; then
    ok "22b: token-only config does not authenticate => FAILED, nothing recorded"
else bad "22b auth fail" "rc=$rc: $x"; fi
n=$(mints); out=$(FAKE_TOK_DOWN=1 run); rc=$?; x=$(s22b "$out")
if [ "$rc" = "1" ] && echo "$x" | grep_all "FAILED  fake-hub: no answer over remote exec" && [ "$(mints)" = "$n" ]; then
    ok "22b: unreachable host => FAILED, nothing minted"
else bad "22b down" "rc=$rc: $x"; fi
out=$(FAKE_MINT_FAIL=1 run); rc=$?; x=$(s22b "$out")
if [ "$rc" = "1" ] && echo "$x" | grep_all "FAILED  fake-hub: minting on .107 failed" && [ ! -e "$TOKSTATE" ]; then
    ok "22b: the mint fails => FAILED, nothing written"
else bad "22b mint fail" "rc=$rc: $x"; fi
out=$(FAKE_MINT_SCOPE=execute run); rc=$?; x=$(s22b "$out")
if [ "$rc" = "1" ] && echo "$x" | grep_all "FAILED  fake-hub: the mint did not produce an Interact token" && [ ! -e "$TOKSTATE" ]; then
    ok "22b: a mint that is not Interact is refused, nothing written"
else bad "22b scope" "rc=$rc: $x"; fi
printf '\n[hubs.other-107]\naddress = "192.168.10.107:9100"\nsecret_file = "/x"\n' >> "$TR/.termlink/hubs.toml"
out=$(run); rc=$?; x=$(s22b "$out")
if [ "$rc" = "1" ] && echo "$x" | grep_all "FAILED  fake-hub has 2 profiles at 192.168.10.107:9100" && [ ! -e "$TOKSTATE" ]; then
    ok "22b: two profiles at .107 (which one the CLI uses is undefined) => FAILED, nothing written"
else bad "22b ambiguous" "rc=$rc: $x"; fi
tok_reset; out=$(run); rc=$?
if [ "$rc" = "0" ] && [ -e "$TOKSTATE" ]; then ok "22b: restored to the installed state for later cases"; else bad "22b restore" "rc=$rc: $(s22b "$out")"; fi

# ---------------------------------------------------------------------------
# T-3756 action 22c — the non-root design user's own .107 token, through fakes.
# ---------------------------------------------------------------------------
s22c() { echo "$1" | sed -n '/^.*22c\. /,/^.*22d\. /p'; }
LTOK="$LH/.termlink/secrets/107-local.token"; LSTATE="$F/tok-state/local-$LTU.state"; LT="local:$LTU"
lt_reset; cp "$LH/.termlink/hubs.toml" "$TMP/lt-hubs.before"; cp "$LH/.termlink/secrets/hub.secret" "$TMP/lt-secret.before"
n=$(mints); out=$(run --dry-run); x=$(s22c "$out")
if echo "$x" | grep_all -F "[DRY]   $LT: would mint an Interact token on .107 (no verified token on record)" && [ ! -e "$LTOK" ] \
   && [ "$(mints)" = "$n" ] && cmp -s "$TMP/lt-hubs.before" "$LH/.termlink/hubs.toml" && [ ! -e "$LSTATE" ]; then
    ok "22c: --dry-run probes as the user, names the mint, mints and writes nothing"
else bad "22c dry-run" "$x"; fi
rm -f "$F/tok-auth"; out=$(run); rc=$?; x=$(s22c "$out")
if [ "$rc" = "0" ] && echo "$x" | grep_all -F "OK      $LT: Interact token installed and proven" && echo "$x" | grep_all -F "$LTU's own config authenticates too" \
   && [ "$(stat -c %a:%U "$LTOK")" = "600:$LTU" ] && [ "$(sha256sum < "$LTOK" | cut -d' ' -f1)" = "$(sed -n 's/^token_sha256=//p' "$LSTATE")" ] \
   && [ "$(head -c "$(stat -c %s "$TMP/lt-hubs.before")" "$LH/.termlink/hubs.toml" | sha256sum)" = "$(sha256sum < "$TMP/lt-hubs.before")" ] \
   && python3 -c 'import re,sys; t=open(sys.argv[1]).read(); s=[x for x in re.split(r"(?m)^\[",t) if "address = \"127.0.0.1:9100\"" in x]; sys.exit(0 if len(s)==1 and ("token_file = \"%s\"" % sys.argv[2]) in s[0] and not re.search(r"(?m)^(secret|secret_file)\s*=", s[0]) else 1)' "$LH/.termlink/hubs.toml" "$LTOK" \
   && cmp -s "$TMP/lt-secret.before" "$LH/.termlink/secrets/hub.secret" \
   && ! grep -qE "^(secret_file|secret) *=" "$LH/.termlink/token-only-home/.termlink/hubs.toml" && grep -q '^address = "127.0.0.1:9100"$' "$LH/.termlink/token-only-home/.termlink/hubs.toml"; then
    ok "22c: mints, installs 600:user (sha on record), adds a 127.0.0.1:9100 token_file profile; the user's other profiles and secret copy are byte-identical"
else bad "22c install" "rc=$rc: $x"; fi
if grep -qx "list token $LH/.termlink/token-only-home" "$F/tok-auth" && grep -qx "post token $LH/.termlink/token-only-home" "$F/tok-auth" \
   && grep -qx "list token $LH" "$F/tok-auth"; then
    ok "22c: proven with the TOKEN over TCP (token-only list + accepted post) and with the user's own config"
else bad "22c token proof" "$(cat "$F/tok-auth" 2>/dev/null)"; fi
if [ -s "$F/lt-argv" ] && ! grep -qF "$(cat "$LTOK")" "$F/lt-argv" && ! echo "$out" | grep_all -F "$(cat "$LTOK")" && grep -qx "argv: $LTU $LH" "$F/lt-argv"; then
    ok "22c: runs as the user (runuser argv = user + home only); the token is in no argv and not in runme's output"
else bad "22c leak" "$(cat "$F/lt-argv" 2>/dev/null)"; fi
if echo "$x" | grep_all -F "note    $LTU's own PATH runs /home/u/.local/bin/termlink 0.11.931, which predates token_file" \
   && grep -q -- '--cron --local-user dimitri-mint-dev ' "$REPO_ROOT/.context/cron/fleet-token-remint.crontab"; then
    ok "22c: names the user's old PATH termlink as unable to use token_file; the daily cron carries the renewal line"
else bad "22c note/cron" "$x"; fi
n=$(mints); out=$(run); rc=$?; x=$(s22c "$out")
if [ "$rc" = "0" ] && echo "$x" | grep_all -F "skip    $LT: verified token on record, installed unchanged" && [ "$(mints)" = "$n" ]; then
    ok "22c: second run skips (idempotent), mints nothing"
else bad "22c idempotent" "rc=$rc: $x"; fi
old_sha=$(sha256sum < "$LTOK"); sed -i "s/^expires_at=.*/expires_at=$(( $(date +%s) + 3600 ))/" "$LSTATE"
out=$(run); rc=$?; x=$(s22c "$out")
if [ "$rc" = "0" ] && echo "$x" | grep_all -F "OK      $LT: Interact token installed" && [ "$(mints)" = $((n + 1)) ] && [ "$(sha256sum < "$LTOK")" != "$old_sha" ]; then
    ok "22c: a token with under 3 days left is re-minted and replaced"
else bad "22c renew" "rc=$rc: $x"; fi
# Negative controls: each must be FAILED with rc 1, never OK or skip.
rm -f "$LSTATE"; out=$(FAKE_RR_AUTH_RC=1 run); rc=$?; x=$(s22c "$out")
if [ "$rc" = "1" ] && echo "$x" | grep_all -F "FAILED  $LT: channel list --hub 127.0.0.1:9100 with the token-only config did not authenticate" && [ ! -e "$LSTATE" ] \
   && ! echo "$x" | grep_all -E "^  (OK|skip) +$LT"; then
    ok "22c control: the round trip as the user does not authenticate => FAILED rc 1, nothing recorded"
else bad "22c auth fail" "rc=$rc: $x"; fi
n=$(mints); out=$(FAKE_LT_DOWN=1 run); rc=$?; x=$(s22c "$out")
if [ "$rc" = "1" ] && echo "$x" | grep_all -F "FAILED  $LT: no answer over runuser as $LTU" && [ "$(mints)" = "$n" ]; then
    ok "22c control: runuser gives no answer => FAILED, nothing minted"
else bad "22c down" "rc=$rc: $x"; fi
out=$(RUNME_LOCALTOK_HOME="" RUNME_LOCALTOK_USER=no-such-user-t3756 run); rc=$?; x=$(s22c "$out")
if [ "$rc" = "1" ] && echo "$x" | grep_all -F "FAILED  local:no-such-user-t3756: no such user on this host"; then
    ok "22c control: an unknown user => FAILED"
else bad "22c no user" "rc=$rc: $x"; fi
# A 127.0.0.1:9100 profile whose (stale) secret_file wins over the token: the token is proven and
# recorded, but the user's own config does not authenticate => FAILED, and a re-run does not re-mint.
lt_reset; printf '\n[hubs.local]\naddress = "127.0.0.1:9100"\nsecret_file = "%s"\n' "$LH/.termlink/secrets/hub.secret" >> "$LH/.termlink/hubs.toml"
out=$(FAKE_SECRET_STALE=1 run); rc=$?; x=$(s22c "$out")
if [ "$rc" = "1" ] && echo "$x" | grep_all -F "FAILED  $LT: token installed, proven with the token-only config and recorded, but $LTU's own config" \
   && [ -e "$LSTATE" ] && grep -q "^secret_file = \"$LH/.termlink/secrets/hub.secret\"$" "$LH/.termlink/hubs.toml" && grep -q "^token_file = \"$LTOK\"$" "$LH/.termlink/hubs.toml"; then
    ok "22c control: a winning stale secret_file in the user's profile => FAILED (token kept + recorded, secret line untouched)"
else bad "22c stale secret" "rc=$rc: $x"; fi
n=$(mints); out=$(FAKE_SECRET_STALE=1 run); rc=$?; x=$(s22c "$out")
if [ "$rc" = "1" ] && echo "$x" | grep_all -F "FAILED  $LT: token on record and verified, but $LTU's own config" && [ "$(mints)" = "$n" ]; then
    ok "22c control: re-run with the stale secret still FAILED, and re-mints nothing"
else bad "22c stale secret rerun" "rc=$rc: $x"; fi
# The cron renews the local user: quiet when healthy; re-mints when due; the first install is runme's.
ltcron() {
    FLEET_TOKEN_MINT="$F/tok-mint" FLEET_TOKEN_LOCAL_TL="$F/tok-ltl" FLEET_TOKEN_RUNTIME_DIR="$F/tok-rt" FLEET_TOKEN_STATE_DIR="$F/tok-state" \
    FLEET_TOKEN_LOCAL_HOME="$LH" FLEET_TOKEN_LOCAL_RUN="$F/lt-run" FLEET_TOKEN_USER_TL="$F/rr-tl" \
    FLEET_TOKEN_HEARTBEAT="$F/lt-hb" FLEET_TOKEN_NOTE="$F/tok-note" bash "$REPO_ROOT/scripts/fleet-token-remint.sh" --cron --local-user "$LTU" 2>&1
}
lt_reset; n=$(mints); o=$(ltcron); rc=$?
if [ "$rc" = 0 ] && [ -z "$o" ] && [ "$(mints)" = "$n" ] && [ ! -e "$LTOK" ]; then
    ok "22c cron: no token on record => renews nothing (the first install is runme's), silent"
else bad "22c cron first" "rc=$rc: $o"; fi
out=$(run); rc=$?; sed -i "s/^expires_at=.*/expires_at=$(( $(date +%s) + 7200 ))/" "$LSTATE"; old_sha=$(sha256sum < "$LTOK"); n=$(mints); o=$(ltcron); rc2=$?
if [ "$rc" = 0 ] && [ "$rc2" = 0 ] && [ -z "$o" ] && [ "$(mints)" = $((n + 1)) ] && [ "$(sha256sum < "$LTOK")" != "$old_sha" ] && [ -e "$F/lt-hb" ]; then
    ok "22c cron: a due local token is re-minted silently (empty findings log), heartbeat touched"
else bad "22c cron renew" "rc=$rc/$rc2: $o"; fi

# The same script as the .107 cron runs it: quiet when healthy, loud when not.
cronrun() {
    FLEET_TOKEN_HUBS=fake-hub FLEET_TOKEN_REMOTE="$F/remote" FLEET_TOKEN_MINT="$F/tok-mint" FLEET_TOKEN_LOCAL_TL="$F/tok-ltl" \
    FLEET_TOKEN_RUNTIME_DIR="$F/tok-rt" FLEET_TOKEN_STATE_DIR="$F/tok-state" FLEET_TOKEN_REMOTE_TOKEN="$TOKF" \
    FLEET_TOKEN_REMOTE_HOME="$TR/.termlink/token-only-home" FLEET_TOKEN_REMOTE_HUBS="$TR/.termlink/hubs.toml" \
    FLEET_TOKEN_REMOTE_ID="$TR/.termlink" FLEET_TOKEN_REMOTE_TL="$F/rr-tl" FLEET_TOKEN_REMOTE_OWNER="$(id -un)" \
    FLEET_TOKEN_HEARTBEAT="$F/tok-hb" FLEET_TOKEN_NOTE="$F/tok-note" bash "$REPO_ROOT/scripts/fleet-token-remint.sh" --cron "$@" 2>&1
}
printf '#!/usr/bin/env bash\necho "$1|$2" >> "$FAKE_FLEET_DIR/tok-notes"\n' > "$F/tok-note"; chmod +x "$F/tok-note"
rm -f "$F/tok-hb" "$F/tok-notes"; n=$(mints); o=$(cronrun); rc=$?
if [ "$rc" = 0 ] && [ -z "$o" ] && [ -e "$F/tok-hb" ] && [ "$(mints)" = "$n" ] && [ ! -e "$F/tok-notes" ]; then
    ok "remint cron: healthy and not due => no output (empty findings log), heartbeat touched, nothing minted"
else bad "remint cron healthy" "rc=$rc: $o"; fi
sed -i "s/^expires_at=.*/expires_at=$(( $(date +%s) + 7200 ))/" "$TOKSTATE"
o=$(FAKE_TOK_POST_FAIL=1 cronrun); rc=$?
if [ "$rc" = 1 ] && echo "$o" | grep_all -E '^[0-9T:-]+Z FAILED  fake-hub: token authenticated but a post' && grep -q '^token-expiring|T-3615: 1 fleet token re-mint(s) failed; EXPIRES WITHIN A DAY' "$F/tok-notes" && ! grep -q '^urgent-' "$F/tok-notes"; then
    ok "remint cron: a failed re-mint is one timestamped FAILED line + a token-expiring note saying it expires within a day (never urgent-*, which the sidecar refuses, T-3793)"
else bad "remint cron fail" "rc=$rc: $o / $(cat "$F/tok-notes" 2>/dev/null)"; fi
sed -i "s/^expires_at=.*/expires_at=$(( $(date +%s) + 200000 ))/" "$TOKSTATE"; rm -f "$F/tok-notes"
o=$(FAKE_TOK_DOWN=1 cronrun --force); rc=$?
if [ "$rc" = 1 ] && grep -q '^token-remint|' "$F/tok-notes"; then
    ok "remint cron: a failure with days left is noted as token-remint (not urgent)"
else bad "remint cron kind" "rc=$rc: $o"; fi
o=$(cronrun); rc=$?
if [ "$rc" = 0 ] && [ -z "$o" ] && [ "$(sha256sum < "$TOKF" | cut -d' ' -f1)" = "$(sed -n 's/^token_sha256=//p' "$TOKSTATE")" ]; then
    ok "remint cron: renews a due token silently (under 3 days left) and records it"
else bad "remint cron renew" "rc=$rc: $o"; fi
mv "$TOKSTATE" "$TMP/state.keep"; n=$(mints); o=$(cronrun); rc=$?
if [ "$rc" = 0 ] && [ -z "$o" ] && [ "$(mints)" = "$n" ]; then
    ok "remint cron: a host with no token on record is left to runme (the cron never does a first install)"
else bad "remint cron first install" "rc=$rc: $o"; fi
mv "$TMP/state.keep" "$TOKSTATE"
if grep -q '2>> .context/working/.fleet-token-remint-canary.log.stderr$' "$REPO_ROOT/.context/cron/fleet-token-remint.crontab" \
   && grep -q -- '--cron >> .context/working/.fleet-token-remint-canary.log ' "$REPO_ROOT/.context/cron/fleet-token-remint.crontab"; then
    ok "remint cron: findings and stderr go to separate sinks (T-2685), named for /canaries discovery"
else bad "remint crontab sinks"; fi

# ---------------------------------------------------------------------------
# T-3758 action 22d — the design user's stale termlink copies moved aside, through fakes.
# T-3762: every stale copy AHEAD of the current one on the user's PATH, not just ~/.local/bin.
# ---------------------------------------------------------------------------
s22d() { echo "$1" | sed -n '/^.*22d\. /,/^.*22e\. /p'; }
SOLD="$SH/.local/bin/termlink"; SBAK="$SOLD.bak-0.11.931"
SCARGO="$SH/.cargo/bin/termlink"; SCBAK="$SCARGO.bak-0.11.931"
stl_reset; orig_sha=$(sha256sum < "$SOLD"); out=$(run --dry-run); x=$(s22d "$out")
if echo "$x" | grep_all -F "[DRY]   would move $SOLD (0.11.931, 750:$LTU:" && [ -f "$SOLD" ] && [ ! -e "$SBAK" ] && [ ! -e "$F/stl-auth" ]; then
    ok "22d: --dry-run names the move, moves nothing, runs no round trip"
else bad "22d dry-run" "$x"; fi
out=$(run); rc=$?; x=$(s22d "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all -F "OK      moved $SOLD to $SBAK (750:$LTU:" && echo "$x" | grep_all -F "PATH runs $SSYS/termlink 0.12.77" \
   && [ ! -e "$SOLD" ] && [ -f "$SBAK" ] && [ "$(sha256sum < "$SBAK")" = "$orig_sha" ] && [ "$(stat -c %a:%U "$SBAK")" = "750:$LTU" ]; then
    ok "22d: moves the 0.11.931 copy to termlink.bak-0.11.931 (same sha256, mode 750 and owner kept); the user's PATH runs the current one"
else bad "22d move" "rc=$rc: $x"; fi
if grep -qx "list $SH channel list --hub 127.0.0.1:9100" "$F/stl-auth" && [ -s "$F/stl-argv" ] && ! grep -vqx "argv: $LTU $SH" "$F/stl-argv"; then
    ok "22d: every step runs as the user (runuser argv = user + home only), and the bare termlink round trip used 127.0.0.1:9100"
else bad "22d as user" "$(cat "$F/stl-auth" "$F/stl-argv" 2>/dev/null)"; fi
bak_before=$(sha256sum < "$SBAK"); out=$(run); rc=$?; x=$(s22d "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all -F "skip    no stale termlink ahead of the current one on $LTU's PATH (backups kept: $SBAK)" \
   && [ "$(sha256sum < "$SBAK")" = "$bak_before" ] && [ ! -e "$SOLD" ]; then
    ok "22d: second run skips (idempotent), names the kept backup, backup unchanged"
else bad "22d idempotent" "rc=$rc: $x"; fi
# T-3762: the field case — a second 0.11.931 in ~/.cargo/bin. Both go, in one OK line, both kept.
stl_reset; mkdir -p "$SH/.cargo/bin"; stl_old 0.11.931 "$SCARGO"; chmod 755 "$SCARGO"; c_sha=$(sha256sum < "$SCARGO")
out=$(run --dry-run); x=$(s22d "$out")
if echo "$x" | grep_all -F "[DRY]   would move $SOLD (0.11.931" && echo "$x" | grep_all -F "[DRY]   would move $SCARGO (0.11.931, 755:$LTU:" \
   && [ -f "$SOLD" ] && [ -f "$SCARGO" ] && [ ! -e "$SBAK" ] && [ ! -e "$SCBAK" ]; then
    ok "22d: --dry-run names both stale copies, moves neither"
else bad "22d dry-run two" "$x"; fi
out=$(run); rc=$?; x=$(s22d "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all -F "OK      moved $SOLD to $SBAK (750:$LTU:" && echo "$x" | grep_all -F ", moved $SCARGO to $SCBAK (755:$LTU:" \
   && [ ! -e "$SOLD" ] && [ ! -e "$SCARGO" ] && [ "$(sha256sum < "$SBAK")" = "$orig_sha" ] && [ "$(sha256sum < "$SCBAK")" = "$c_sha" ] \
   && [ "$(stat -c %a:%U "$SCBAK")" = "755:$LTU" ] && echo "$x" | grep_all -F "PATH runs $SSYS/termlink 0.12.77"; then
    ok "22d: two stale copies (~/.local/bin and ~/.cargo/bin) are both moved to termlink.bak-0.11.931 in their own folder (sha256 and mode kept); PATH runs the current one"
else bad "22d two stale" "rc=$rc: $x"; fi
out=$(run); rc=$?; x=$(s22d "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all -F "skip    no stale termlink ahead of the current one on $LTU's PATH (backups kept: $SBAK, $SCBAK)"; then
    ok "22d: after two moves a re-run skips and lists both backups"
else bad "22d two stale rerun" "rc=$rc: $x"; fi
# A copy that IS the current build stops the walk: it and everything after it stay untouched.
stl_reset; mkdir -p "$SH/.cargo/bin" "$SH/after"; cp -p "$SSYS/termlink" "$SCARGO"; chmod 700 "$SCARGO"; cur_copy=$(sha256sum < "$SCARGO")
stl_old 0.11.931 "$SH/after/termlink"; after_sha=$(sha256sum < "$SH/after/termlink")
out=$(run); rc=$?; x=$(s22d "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all -F "OK      moved $SOLD to $SBAK" && ! echo "$x" | grep_all -F "moved $SCARGO" \
   && [ "$(sha256sum < "$SCARGO")" = "$cur_copy" ] && [ "$(stat -c %a "$SCARGO")" = 700 ] && ! compgen -G "$SH/.cargo/bin/*bak*" >/dev/null \
   && [ "$(sha256sum < "$SH/after/termlink")" = "$after_sha" ] && [ ! -e "$SH/after/termlink.bak-0.11.931" ] && echo "$x" | grep_all -F "PATH runs $SCARGO 0.12.77"; then
    ok "22d: a copy that IS the current build (~/.cargo/bin) is never touched, nor the stale copy after it on PATH; the one ahead is moved"
else bad "22d current build" "rc=$rc: $x"; fi
# An identical backup left by an earlier attempt may be replaced: same bytes, nothing lost.
stl_reset; cp -p "$SOLD" "$SBAK"; out=$(run); rc=$?; x=$(s22d "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all -F "OK      moved $SOLD to $SBAK" && [ ! -e "$SOLD" ] && [ "$(sha256sum < "$SBAK")" = "$orig_sha" ]; then
    ok "22d: an existing byte-identical backup => moved, still one copy of the same bytes"
else bad "22d identical backup" "rc=$rc: $x"; fi
# An older copy at another version is stale too: it gets its own version in the backup name.
stl_reset; stl_old 0.11.900 "$SOLD"; s_before=$(sha256sum < "$SOLD"); out=$(run); rc=$?; x=$(s22d "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all -F "OK      moved $SOLD to $SOLD.bak-0.11.900" && [ "$(sha256sum < "$SOLD.bak-0.11.900")" = "$s_before" ] && [ ! -e "$SOLD" ]; then
    ok "22d: an older copy at another version (0.11.900) is moved to termlink.bak-0.11.900"
else bad "22d older version" "rc=$rc: $x"; fi
# Negative controls: each FAILED with rc 1, never OK or skip.
stl_reset; mkdir -p "$SH/.cargo/bin"; stl_old 0.13.0 "$SCARGO"; n_sha=$(sha256sum < "$SCARGO"); out=$(run); rc=$?; x=$(s22d "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all -F "FAILED  $SCARGO is version 0.13.0, newer than the current 0.12.77 but not it" \
   && echo "$x" | grep_all -F "note    nothing was moved" && [ "$(sha256sum < "$SCARGO")" = "$n_sha" ] && [ "$(sha256sum < "$SOLD")" = "$orig_sha" ] \
   && [ ! -e "$SBAK" ] && [ ! -e "$SCARGO.bak-0.13.0" ] && [ ! -e "$F/stl-auth" ] && ! echo "$x" | grep_all -E '^  (OK|skip) '; then
    ok "22d control: a newer-but-not-current copy is refused and reported => FAILED rc 1; nothing moved, not even the stale copy beside it"
else bad "22d newer" "rc=$rc: $x"; fi
stl_reset; echo "someone else's file" > "$SBAK"; cp "$SBAK" "$TMP/stl-bak.before"; out=$(run); rc=$?; x=$(s22d "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all -F "FAILED  $SBAK already exists with different content; refusing to overwrite it" \
   && cmp -s "$SBAK" "$TMP/stl-bak.before" && [ "$(sha256sum < "$SOLD")" = "$orig_sha" ] && ! echo "$x" | grep_all -E '^  (OK|skip) '; then
    ok "22d control: backup already exists with different content => FAILED rc 1, both files byte-identical"
else bad "22d backup differs" "rc=$rc: $x"; fi
stl_reset; mkdir -p "$SH/.cargo/bin"; printf '#!/usr/bin/env bash\necho no version here\n' > "$SCARGO"; chmod 755 "$SCARGO"; out=$(run); rc=$?; x=$(s22d "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all -F "FAILED  $SCARGO gave no version; left untouched" && [ -f "$SOLD" ] && [ ! -e "$SBAK" ]; then
    ok "22d control: an unversioned copy ahead of the current one => FAILED rc 1, nothing moved"
else bad "22d unversioned" "rc=$rc: $x"; fi
stl_reset; mkdir -p "$SH/.cargo/bin" "$SH/elsewhere"; stl_old 0.11.931 "$SH/elsewhere/tl"; ln -s "$SH/elsewhere/tl" "$SCARGO"; out=$(run); rc=$?; x=$(s22d "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all -F "FAILED  $SCARGO is a link (version 0.11.931), not a regular file; left untouched" && [ -L "$SCARGO" ] && [ -f "$SOLD" ]; then
    ok "22d control: a stale symlink ahead of the current one => FAILED rc 1, left untouched"
else bad "22d symlink" "rc=$rc: $x"; fi
stl_reset; mkdir -p "$SH/.cargo/bin"; stl_old 0.11.931 "$SCARGO"; out=$(FAKE_STL_NOSYS=1 run); rc=$?; x=$(s22d "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all -F "FAILED  $LTU's PATH still resolves termlink to nothing ?, not the current 0.12.77" \
   && echo "$x" | grep_all -F "undo: rename $SBAK back to termlink; rename $SCBAK back to termlink" && [ -f "$SBAK" ] && [ -f "$SCBAK" ] \
   && ! echo "$x" | grep_all -E '^  (OK|skip) '; then
    ok "22d control: no current termlink on PATH after the move => FAILED rc 1, names the undo for every moved copy"
else bad "22d nothing current" "rc=$rc: $x"; fi
out=$(FAKE_STL_NOSYS=1 run); rc=$?; x=$(s22d "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all -F "FAILED  $LTU's PATH still resolves termlink to nothing" && ! echo "$x" | grep_all -E '^  (OK|skip) '; then
    ok "22d control: re-run with still no current termlink on PATH => still FAILED (never skip)"
else bad "22d nothing current rerun" "rc=$rc: $x"; fi
stl_reset; out=$(FAKE_STL_AUTH_RC=1 run); rc=$?; x=$(s22d "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all -F "FAILED  $LTU's termlink is the current 0.12.77 ($SSYS/termlink), but 'termlink channel list --hub 127.0.0.1:9100' as $LTU failed (rc 1)" \
   && ! echo "$x" | grep_all -E '^  (OK|skip) '; then
    ok "22d control: the round trip as the user fails => FAILED rc 1"
else bad "22d round trip" "rc=$rc: $x"; fi
stl_reset; out=$(FAKE_STL_DOWN=1 run); rc=$?; x=$(s22d "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all -F "FAILED  $LTU: no answer over runuser as $LTU; nothing changed" && [ -f "$SOLD" ] && [ ! -e "$SBAK" ]; then
    ok "22d control: runuser gives no answer => FAILED rc 1, nothing moved"
else bad "22d down" "rc=$rc: $x"; fi
stl_reset; out=$(RUNME_STALETL_HOME="" RUNME_LOCALTOK_USER=no-such-user-t3758 run); rc=$?; x=$(s22d "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all -F "FAILED  no-such-user-t3758: no such user on this host"; then
    ok "22d control: an unknown user => FAILED"
else bad "22d no user" "rc=$rc: $x"; fi
# Restore the installed state for later cases (moved and verified).
stl_reset; out=$(run); rc=$?
if [ "$rc" = 0 ] && [ -f "$SBAK" ] && [ ! -e "$SOLD" ]; then ok "22d: restored to the moved state for later cases"; else bad "22d restore" "rc=$rc: $(s22d "$out")"; fi

# ---------------------------------------------------------------------------
# T-3781 action 22e — the design user's hub link, through fakes (no real mint, user or hub).
# ---------------------------------------------------------------------------
s22e() { echo "$1" | sed -n '/^.*22e\. /,/^.*22f\. /p'; }
hlm() { [ -f "$F/hl-mints" ] && wc -l < "$F/hl-mints" || echo 0; }
HLT="$HLH/.termlink/hub-register.token"; HLA="$HLH/.termlink/hub-register.addr"; HLST="$HLS/$LTU.state"; HL="hub-link:$LTU"
hl_skip_state; rm -f "$F/hl-mints"   # counts below are this block's own
out=$(run); rc=$?; x=$(s22e "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all -F "skip    $HL: verified link on record, installed unchanged" && [ "$(hlm)" = 0 ]; then
    ok "22e: a verified, unchanged, not-yet-due link is skipped and nothing is minted"
else bad "22e skip" "rc=$rc: $x"; fi
rm -rf "$HLH" "$HLS" "$F/hl-argv" "$F/hl-registers"; mkdir -p "$HLH"
out=$(run --dry-run); x=$(s22e "$out")
if echo "$x" | grep_all -F "[DRY]   $HL: would mint a registration claim (principal $LTU, prefix $LTU-, 7 days)" && [ ! -e "$HLT" ] && [ "$(hlm)" = 0 ]; then
    ok "22e --dry-run: says what it would mint, writes and mints nothing"
else bad "22e dry-run" "$x"; fi
out=$(run); rc=$?; x=$(s22e "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all -F "OK      $HL: registration claim (prefix $LTU-) installed 600:$LTU with address 127.0.0.1:9100 and proven" \
   && [ "$(stat -c %a:%U "$HLT")" = "600:$LTU" ] && [ "$(stat -c %a "$HLA")" = 600 ] && [ "$(cat "$HLA")" = "127.0.0.1:9100" ] \
   && [ "$(sha256sum < "$HLT" | cut -d' ' -f1)" = "$(sed -n 's/^token_sha256=//p' "$HLST")" ] \
   && grep -qF -- "--register-principal $LTU --register-prefix $LTU- --ttl 604800" "$F/hl-mints" && grep -qx "register $HLH" "$F/hl-registers"; then
    ok "22e: mints a 7-day claim for the user, installs token + address 600:user, proves it with a plain register as the user, records the sha"
else bad "22e install" "rc=$rc: $x"; fi
if [ -s "$F/hl-argv" ] && ! grep -qF "$(cat "$HLT")" "$F/hl-argv" && ! echo "$out" | grep_all -F "$(cat "$HLT")" && grep -qx "argv: $LTU $HLH" "$F/hl-argv"; then
    ok "22e: runs as the user (argv = user + home only); the token is in no argv and not in runme's output"
else bad "22e leak" "$(cat "$F/hl-argv" 2>/dev/null)"; fi
n=$(hlm); out=$(run); rc=$?; x=$(s22e "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all -F "skip    $HL: verified link on record" && [ "$(hlm)" = "$n" ]; then
    ok "22e: second run skips (idempotent), mints nothing"
else bad "22e idempotent" "rc=$rc: $x"; fi
old=$(sha256sum < "$HLT"); sed -i "s/^expires_at=.*/expires_at=$(( $(date +%s) + 3600 ))/" "$HLST"
out=$(run); rc=$?; x=$(s22e "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all -F "OK      $HL: registration claim" && [ "$(hlm)" = $((n + 1)) ] && [ "$(sha256sum < "$HLT")" != "$old" ]; then
    ok "22e: a link with under 3 days left is re-minted and replaced"
else bad "22e renew" "rc=$rc: $x"; fi
if grep -qE -- '^[0-9]+ [0-9]+ \* \* \* root cd /opt/termlink && bash scripts/hub-link-provision.sh --cron --user dimitri-mint-dev ' "$REPO_ROOT/.context/cron/fleet-token-remint.crontab"; then
    ok "22e: the daily cron (installed by 22b) carries the renewal line"
else bad "22e cron" "no hub-link-provision line"; fi
out=$(HUBLINK_HOME="$HLH" HUBLINK_RUN="$F/hl-run" HUBLINK_MINT="$F/hl-mint" HUBLINK_STATE_DIR="$F/hl-nostate" HUBLINK_TL="$F/hl-tl" \
      bash "$REPO_ROOT/scripts/hub-link-provision.sh" --cron --user "$LTU" 2>&1); rc=$?
if [ "$rc" = 0 ] && echo "$out" | grep_all -F "skip    $HL: no link on record; the first install is runme.sh action 22e" && [ "$(hlm)" = $((n + 1)) ]; then
    ok "22e cron: with no link on record the cron installs nothing (the first install is runme's)"
else bad "22e cron first" "rc=$rc: $out"; fi
# Negative controls: each FAILED with rc 1, nothing recorded.
rm -f "$HLST"; n=$(hlm); out=$(FAKE_HL_OWNER=someone-else run); rc=$?; x=$(s22e "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all -F "FAILED  $HL: a plain 'termlink register' as $LTU did not come up linked with owner $LTU" && [ ! -e "$HLST" ] \
   && ! echo "$x" | grep_all -E "^  (OK|skip) +$HL"; then
    ok "22e control: the register proof shows another owner => FAILED rc 1, nothing recorded"
else bad "22e owner" "rc=$rc: $x"; fi
n=$(hlm); out=$(FAKE_HL_DOWN=1 run); rc=$?; x=$(s22e "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all -F "FAILED  $HL: no answer over runuser as $LTU" && [ "$(hlm)" = "$n" ]; then
    ok "22e control: runuser gives no answer => FAILED, nothing minted"
else bad "22e down" "rc=$rc: $x"; fi
out=$(FAKE_HL_MINT_FAIL=1 run); rc=$?; x=$(s22e "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all -F "FAILED  $HL: minting on .107 failed" && [ ! -e "$HLST" ]; then
    ok "22e control: the mint fails => FAILED, nothing written"
else bad "22e mint fail" "rc=$rc: $x"; fi
out=$(RUNME_HUBLINK_HOME="" RUNME_HUBLINK_USER=no-such-user-t3781 run); rc=$?; x=$(s22e "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all -F "FAILED  hub-link:no-such-user-t3781: no such user on this host"; then
    ok "22e control: an unknown user => FAILED"
else bad "22e no user" "rc=$rc: $x"; fi
hl_skip_state   # later cases see the skip state again

# ---------------------------------------------------------------------------
# T-3615 action 23 — the daily telemetry rollup on the fleet hubs, through fakes.
# ---------------------------------------------------------------------------
s23() { echo "$1" | sed -n '/^.*23\. Daily telemetry rollup/,/^.*Verification/p'; }
rr_reset() { rm -rf "$F/rr-root" "$F/rollup-cmds"; rm -f "$RUNME_REMOTE_ROLLUP_CRON"; }
rr_reset
out=$(RUNME_ROLLUP_CREDENTIAL_DECISION="" run); rc=$?; x=$(s23 "$out")
if [ "$rc" = "0" ] && echo "$x" | grep_all "HELD    no credential decision recorded (T-3615 Q3" \
   && [ ! -e "$F/rr-root" ] && [ ! -e "$RUNME_REMOTE_ROLLUP_CRON" ] && [ ! -s "$F/rollup-cmds" ] \
   && echo "$out" | grep_all -E " 1 held, 0 failed"; then
    ok "rollup: default (no credential decision recorded) is HELD, rc 0, nothing probed or written (T-3615 Q3)"
else bad "rollup held default" "rc=$rc: $x"; fi
out=$(run --dry-run); x=$(s23 "$out")
if echo "$x" | grep_all "would install the rollup on fake-hub" && [ ! -e "$F/rr-root" ] && [ ! -e "$RUNME_REMOTE_ROLLUP_CRON" ]; then
    ok "rollup: --dry-run probes, reports the install, writes nothing"
else bad "rollup dry-run" "$x"; fi
out=$(run); rc=$?; x=$(s23 "$out")
if [ "$rc" = "0" ] && echo "$x" | grep_all "OK      fake-hub: rollup installed and verified" \
   && cmp -s "$REPO_ROOT/scripts/telemetry-rollup.sh" "$F/rr-root/scripts/telemetry-rollup.sh" \
   && grep -q '^TELEMETRY_HUB=192.168.10.107:9100$' "$RUNME_REMOTE_ROLLUP_CRON" && grep -q '^TELEMETRY_HOST=fake-hub$' "$RUNME_REMOTE_ROLLUP_CRON" \
   && grep -q '^TERMLINK_WORKER_CLASS=background$' "$RUNME_REMOTE_ROLLUP_CRON" \
   && grep -q "^30 2 \* \* \* root cd $F/rr-root && bash scripts/telemetry-rollup.sh --catch-up 7 " "$RUNME_REMOTE_ROLLUP_CRON"; then
    ok "rollup: installs script + cron file (posts to .107, host label, background class, --catch-up 7) and verifies both plus a remote dry run"
else bad "rollup install" "rc=$rc: $x"; fi
: > "$F/tok-auth"
if grep -q "^TELEMETRY_TERMLINK=$F/rr-root/bin/termlink-107-token$" "$RUNME_REMOTE_ROLLUP_CRON" && [ -x "$F/rr-root/bin/termlink-107-token" ] \
   && HOME="$TR" "$F/rr-root/bin/termlink-107-token" channel post telemetry:daily --payload '{}' --hub 192.168.10.107:9100 >/dev/null \
   && grep -qx "post token $TR/.termlink/token-only-home" "$F/tok-auth" && ! grep -q "post secret" "$F/tok-auth"; then
    ok "rollup: the cron's termlink is the token wrapper: a --hub post uses the token-only config even though the host's profile still has the secret (Q3=A)"
else bad "rollup token wrapper" "$(cat "$F/tok-auth" 2>/dev/null)"; fi
: > "$F/rollup-cmds"
out=$(run); rc=$?; x=$(s23 "$out")
if [ "$rc" = "0" ] && echo "$x" | grep_all "skip    fake-hub already runs the current rollup daily" && ! grep -q RUNME-ROLLUP-INSTALL "$F/rollup-cmds" 2>/dev/null; then
    ok "rollup: second run skips (sha256 identical), no install command sent"
else bad "rollup idempotent" "rc=$rc: $x"; fi
echo "# stale" >> "$F/rr-root/scripts/telemetry-rollup.sh"; : > "$F/rollup-cmds"
out=$(run); rc=$?; x=$(s23 "$out")
if [ "$rc" = "0" ] && echo "$x" | grep_all "OK      fake-hub: rollup installed" && cmp -s "$REPO_ROOT/scripts/telemetry-rollup.sh" "$F/rr-root/scripts/telemetry-rollup.sh"; then
    ok "rollup: a drifted remote script is reinstalled"
else bad "rollup drift" "rc=$rc: $x"; fi
rr_reset
out=$(FAKE_RR_AUTH_RC=1 run); rc=$?; x=$(s23 "$out")
if [ "$rc" = "1" ] && echo "$x" | grep_all "FAILED  fake-hub cannot authenticate to .107 (192.168.10.107:9100) with the token-only config" && echo "$x" | grep_all "action 22b installs it" \
   && [ ! -e "$F/rr-root" ] && [ ! -e "$RUNME_REMOTE_ROLLUP_CRON" ]; then
    ok "rollup: no verified token for .107 => FAILED naming action 22b, nothing written"
else bad "rollup no auth" "rc=$rc: $x"; fi
out=$(FAKE_RR_DOWN=1 run); rc=$?; x=$(s23 "$out")
if [ "$rc" = "1" ] && echo "$x" | grep_all "FAILED  fake-hub: no answer over remote exec" && [ ! -e "$F/rr-root" ]; then
    ok "rollup: unreachable hub => FAILED, nothing written"
else bad "rollup down" "rc=$rc: $x"; fi
out=$(RUNME_REMOTE_TL="$F/no-such-termlink" run); rc=$?; x=$(s23 "$out")
if [ "$rc" = "1" ] && echo "$x" | grep_all "FAILED  fake-hub lacks python3 or termlink" && [ ! -e "$F/rr-root" ]; then
    ok "rollup: termlink missing on the remote => FAILED, nothing written"
else bad "rollup no termlink" "rc=$rc: $x"; fi
printf '#!/bin/sh\nexit 1\n' > "$F/bad-src.sh"; rr_reset
out=$(RUNME_ROLLUP_SRC="$F/bad-src.sh" run); rc=$?; x=$(s23 "$out")
if [ "$rc" = "1" ] && echo "$x" | grep_all "FAILED  fake-hub after install: .*dry run failed"; then
    ok "rollup: files in place but the installed rollup's dry run fails => FAILED (verified, not assumed)"
else bad "rollup verify dry run" "rc=$rc: $x"; fi
rr_reset
mkdir -p "$F/rr-root/scripts"; out=$(run); rc=$?
if [ "$rc" = "0" ]; then ok "rollup: restored to installed state for later cases"; else bad "rollup restore" "rc=$rc: $(s23 "$out")"; fi

# ---------------------------------------------------------------------------
# T-3615 action 24 — remove .107's full secret from a host whose token path is proven.
# ---------------------------------------------------------------------------
s24() { echo "$1" | sed -n '/^.*24\. Remove .107.s full secret/,/^.*Verification/p'; }
SECF="$TR/.termlink/secrets/107-hub.hex"
earlier() { sed -i "s/^verified_at=.*/verified_at=$(( $(date +%s) - 100 ))/" "$TOKSTATE"; }
r24() { RUNME_SECRET_REMOVAL_HUBS=fake-hub run "$@"; }
tok_reset; run >/dev/null; earlier; cp "$TR/.termlink/hubs.toml" "$TMP/hubs.before"
out=$(r24); rc=$?; x=$(s24 "$out")
if [ "$rc" = "0" ] && echo "$x" | grep_all "HELD    fake-hub: no removal decision recorded" && [ -e "$SECF" ] && cmp -s "$TMP/hubs.before" "$TR/.termlink/hubs.toml"; then
    ok "24: default (no per-host decision) is HELD, rc 0, the secret stays"
else bad "24 held default" "rc=$rc: $x"; fi
export RUNME_SECRET_REMOVAL_DECISION_fake_hub="fixture: host confirmed"
rm -f "$TOKSTATE"; out=$(r24); rc=$?; x=$(s24 "$out")
if [ "$rc" = "0" ] && echo "$x" | grep_all "HELD    fake-hub: decided (fixture: host confirmed), but its token path was not verified on an earlier run" && [ -e "$SECF" ]; then
    ok "24: decided, but the token was proven only in THIS run => HELD, the secret stays"
else bad "24 same run" "rc=$rc: $x"; fi
# greenfield ruling B: an "after-remint" decision also waits for the first automatic re-mint.
export RUNME_SECRET_REMOVAL_DECISION_fake_hub="after-remint: fixture"
earlier; first0="$(sed -n 's/^first_verified_at=//p' "$TOKSTATE")"
out=$(r24); rc=$?; x=$(s24 "$out")
if [ "$rc" = "0" ] && grep -qx 'mints=1' "$TOKSTATE" && echo "$x" | grep_all "HELD    fake-hub: decided (after-remint: fixture), waits for the first automatic re-mint to verify (verified mints on record: 1)" && [ -e "$SECF" ]; then
    ok "24: after-remint decision with only the first install on record (mints=1) => HELD, the secret stays"
else bad "24 after-remint held" "rc=$rc: $(grep mints "$TOKSTATE") $x"; fi
sed -i "s/^expires_at=.*/expires_at=$(( $(date +%s) + 60 ))/" "$TOKSTATE"; out=$(r24); x=$(s24 "$out")
if grep -qx 'mints=2' "$TOKSTATE" && grep -qx "first_verified_at=$first0" "$TOKSTATE" && echo "$x" | grep_all "HELD    fake-hub: decided (after-remint: fixture), but its token path was not verified on an earlier run"; then
    ok "24: a re-mint counts (mints=2, first_verified_at kept); proven in THIS run => still HELD until the next run"
else bad "24 remint counted" "$(cat "$TOKSTATE") / $x"; fi
earlier; out=$(r24 --dry-run); x=$(s24 "$out")
if echo "$x" | grep_all "\[DRY\]   would remove secret_file from fake-hub's .107 profile .*(decision: after-remint: fixture)" && [ -e "$SECF" ]; then
    ok "24: after the re-mint verified on an earlier run, the after-remint decision proceeds (dry-run names it)"
else bad "24 after-remint proceeds" "$x"; fi
export RUNME_SECRET_REMOVAL_DECISION_fake_hub="fixture: host confirmed"
earlier; out=$(r24 --dry-run); x=$(s24 "$out")
if echo "$x" | grep_all "\[DRY\]   would remove secret_file from fake-hub's .107 profile and move $SECF" && [ -e "$SECF" ] && grep -q '^secret_file = ".*/107-hub.hex"' "$TR/.termlink/hubs.toml"; then
    ok "24: --dry-run names the removal and changes nothing"
else bad "24 dry-run" "$x"; fi
echo "secret_file = \"$SECF\"" > "$F/tok-refs/sidecar.env"
out=$(r24); rc=$?; x=$(s24 "$out")
if [ "$rc" = "1" ] && echo "$x" | grep_all "FAILED  fake-hub: the secret file .* is still named elsewhere (profiles: none; files: $F/tok-refs/sidecar.env)" && [ -e "$SECF" ]; then
    ok "24: another file on the host still names the secret file => FAILED, nothing changed"
else bad "24 refs" "rc=$rc: $x"; fi
rm -f "$F/tok-refs/sidecar.env"
cp "$TR/.termlink/hubs.toml" "$TMP/hubs.pre"; : > "$F/tok-auth"
out=$(FAKE_TOK_POST_FAIL=1 r24); rc=$?; x=$(s24 "$out")
if [ "$rc" = "1" ] && echo "$x" | grep_all "FAILED  fake-hub: authenticated, but a post to fleet-token-probe was not accepted; put hubs.toml and .* back" \
   && [ -e "$SECF" ] && [ ! -e "$SECF.t3615-retired" ] && cmp -s "$TMP/hubs.pre" "$TR/.termlink/hubs.toml"; then
    ok "24: verification fails after the removal => FAILED and hubs.toml + the secret file are put back"
else bad "24 rollback" "rc=$rc: $x"; fi
: > "$F/tok-auth"; out=$(r24); rc=$?; x=$(s24 "$out")
if [ "$rc" = "0" ] && echo "$x" | grep_all "OK      fake-hub: .107's full secret removed from its profile" \
   && [ ! -e "$SECF" ] && [ "$(stat -c %a "$SECF.t3615-retired")" = 600 ] && [ -e "$TR/.termlink/hubs.toml.t3615-pre-removal" ] \
   && ! grep -q '107-hub.hex' "$TR/.termlink/hubs.toml" && grep -q '^secret_file = "/nonexistent/local.hex"$' "$TR/.termlink/hubs.toml" \
   && grep -q "^token_file = \"$TOKF\"$" "$TR/.termlink/hubs.toml" && grep -qx "post token $TR" "$F/tok-auth"; then
    ok "24: removes only the .107 secret_file line, moves the file to a 0600 .t3615-retired copy, and mail authenticates with the token through the REAL config"
else bad "24 remove" "rc=$rc: $x / $(cat "$F/tok-auth")"; fi
out=$(r24); rc=$?; x=$(s24 "$out")
if [ "$rc" = "0" ] && echo "$x" | grep_all "skip    fake-hub: .107's secret already removed from its profile; mail still authenticates"; then
    ok "24: second run re-verifies and skips (idempotent)"
else bad "24 idempotent" "rc=$rc: $x"; fi
out=$(r24); x=$(s22b "$out")
if echo "$x" | grep_all "skip    fake-hub: verified token on record"; then
    ok "24: action 22b still recognises the host after the removal (token_file line intact)"
else bad "24 then 22b" "$x"; fi
tok_reset; run >/dev/null; earlier
sed -i 's|^secret_file = ".*/107-hub.hex"$|secret = "00"|' "$TR/.termlink/hubs.toml"
out=$(r24); rc=$?; x=$(s24 "$out")
if [ "$rc" = "1" ] && echo "$x" | grep_all 'FAILED  fake-hub: the .107 profile holds an inline secret' && grep -q '^secret = "00"$' "$TR/.termlink/hubs.toml"; then
    ok "24: an inline secret is refused (left for a hand edit), nothing changed"
else bad "24 inline" "rc=$rc: $x"; fi
unset RUNME_SECRET_REMOVAL_DECISION_fake_hub
tok_reset; out=$(run); rc=$?
if [ "$rc" = "0" ]; then ok "24: restored for later cases"; else bad "24 restore" "rc=$rc"; fi

# ---------------------------------------------------------------------------
# T-3618 action 25 — remove 150's retired ntfy cron lines, nothing else.
# ---------------------------------------------------------------------------
s25() { echo "$1" | sed -n '/^.*25\. Remove 150-skills-manager/,/^.*Verification/p'; }
seed_ct() { cat > "$CT" <<'EOC'
0 3 * * * /opt/150-skills-manager/deploy/ntfy/backup.sh >> /opt/150-skills-manager/.context/working/ntfy-backup.log 2>&1
0 6 * * * /opt/x/update.sh
*/5 * * * * /opt/150-skills-manager/deploy/ntfy/health-check.sh 2>&1
# ntfy backup (T-111)
# ntfy health check (T-111)
# other job
EOC
rm -f "$TMP"/crontab.bak.T-476*; }
want_ct=$'0 6 * * * /opt/x/update.sh\n# other job'
seed_ct; out=$(run --dry-run); x=$(s25 "$out")
if echo "$x" | grep_all '\[DRY\]   would remove 4 ntfy line(s)' && grep -q ntfy "$CT"; then
    ok "25: --dry-run names the 4 lines and changes nothing"
else bad "25 dry-run" "$x"; fi
out=$(run); rc=$?; x=$(s25 "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'OK      removed 4 ntfy line(s) from root.s crontab; every other line verified unchanged' \
   && [ "$(cat "$CT")" = "$want_ct" ] && [ "$(stat -c %a "$TMP/crontab.bak.T-476")" = 600 ] && grep -q 'health-check.sh' "$TMP/crontab.bak.T-476"; then
    ok "25: removes exactly the 2 ntfy jobs + 2 comments, keeps every other line in order, 0600 backup holds the original"
else bad "25 remove" "rc=$rc: $x / $(cat "$CT")"; fi
out=$(run); x=$(s25 "$out")
if echo "$x" | grep_all 'skip    no ntfy line from 150-skills-manager'; then ok "25: second run skips (idempotent)"; else bad "25 idempotent" "$x"; fi
seed_ct; out=$(FAKE_CT_REFUSE=1 run); rc=$?; x=$(s25 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  crontab refused the edited table; restored' && [ "$(grep -c ntfy "$CT")" = 4 ]; then
    ok "25: crontab refuses the edit => FAILED, the original is restored"
else bad "25 refuse" "rc=$rc: $x"; fi
seed_ct; out=$(FAKE_CT_DRIFT=1 run); rc=$?; x=$(s25 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  the installed crontab is not the old one minus the 4 ntfy line(s); restored' && [ "$(grep -c ntfy "$CT")" = 4 ]; then
    ok "25: installed table differs from old-minus-ntfy => FAILED, the original is restored"
else bad "25 drift" "rc=$rc: $x"; fi
printf '0 6 * * * /opt/x/update.sh\n# other job\n' > "$CT"; rm -f "$TMP"/crontab.bak.T-476*

# ---------------------------------------------------------------------------
# T-3657 action 26 — drop the waiting messages T-3656 proved harmless.
# ---------------------------------------------------------------------------
s26() { echo "$1" | sed -n '/^.*26\. Drop the/,/^.*Verification/p'; }
seed_w() { printf 'aaaa-1111\nbbbb-2222\nzzzz-9999\n' > "$FAKE_WAIT_IDS"; : > "$FAKE_DROP_LOG"; }
seed_w; out=$(CLAUDECODE= run --dry-run); x=$(s26 "$out")
if echo "$x" | grep_all '\[DRY\]   would drop 2 of 3 listed waiting messages' && [ "$(wc -l < "$FAKE_WAIT_IDS")" = 3 ] && [ ! -s "$FAKE_DROP_LOG" ]; then
    ok "26: --dry-run counts the 2 still waiting of 3 listed and drops nothing"
else bad "26 dry-run" "$x"; fi
seed_w; out=$(CLAUDECODE=1 run); rc=$?; x=$(s26 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  2 messages left to drop, but this shell is an agent's (CLAUDECODE=1)" \
   && [ ! -s "$FAKE_DROP_LOG" ] && [ "$(wc -l < "$FAKE_WAIT_IDS")" = 3 ]; then
    ok "26: under CLAUDECODE=1 => FAILED with the run-it-yourself line; no drop attempted, no --i-am-human forged"
else bad "26 agent shell" "rc=$rc: $x"; fi
seed_w; out=$(CLAUDECODE= run); rc=$?; x=$(s26 "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'OK      dropped 2 waiting messages with their evidence' \
   && [ "$(cat "$FAKE_WAIT_IDS")" = "zzzz-9999" ] && grep -qxF 'bbbb-2222|T-3656: answered: reply "ok" posted 2026-10-06' "$FAKE_DROP_LOG" \
   && grep -qxF 'aaaa-1111|T-3656: e2e residue: selftest conv x' "$FAKE_DROP_LOG" && ! grep -q FORGED "$FAKE_DROP_LOG" && ! grep -q cccc "$FAKE_DROP_LOG"; then
    ok "26: drops exactly the listed ids still waiting, each with its evidence as --reason; unlisted id untouched"
else bad "26 drop" "rc=$rc: $x / $(cat "$FAKE_DROP_LOG")"; fi
out=$(CLAUDECODE= run); x=$(s26 "$out")
if echo "$x" | grep_all 'skip    none of the 3 listed messages is still waiting'; then ok "26: second run skips (idempotent)"; else bad "26 idempotent" "$x"; fi
seed_w; out=$(CLAUDECODE= FAKE_DROP_REFUSE=bbbb-2222 run); rc=$?; x=$(s26 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  1 of 2 listed messages are still waiting after the drop (first: bbbb-2222)'; then
    ok "26: a drop that does not take => FAILED by the on-disk re-read, naming the id"
else bad "26 refuse" "rc=$rc: $x"; fi
seed_w; out=$(CLAUDECODE= FAKE_WAIT_UNREADABLE=1 run); rc=$?; x=$(s26 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  could not read 'fw sidecar waiting --json'; nothing dropped" && [ ! -s "$FAKE_DROP_LOG" ]; then
    ok "26: unreadable waiting list => FAILED, nothing dropped (never a skip)"
else bad "26 unreadable" "rc=$rc: $x"; fi
: > "$FAKE_WAIT_IDS"; : > "$FAKE_DROP_LOG"

# ---------------------------------------------------------------------------
# T-3664 action 27 — close .107's Docker API on tcp 2375 (operator ruling A).
# ---------------------------------------------------------------------------
s27() { echo "$1" | sed -n '/^.*27\. Close .107.s Docker API/,/^.*Verification/p'; }
DK_OPEN='{
    "hosts": ["fd://", "tcp://0.0.0.0:2375"],
    "insecure-registries": ["192.168.10.201:5000"],
    "runtimes": {
        "nvidia": {
            "args": [],
            "path": "nvidia-container-runtime"
        }
    }
}'
DK_CLOSED='{
    "hosts": ["fd://"],
    "insecure-registries": ["192.168.10.201:5000"],
    "runtimes": {
        "nvidia": {
            "args": [],
            "path": "nvidia-container-runtime"
        }
    }
}'
seed_dk() { printf '%s\n' "$DK_OPEN" > "$DK/daemon.json"; chmod 640 "$DK/daemon.json"; : > "$DK/listen"
            printf 'watchtower\nsprechloop-dev\nopen-webui\n' > "$DK/names"; cp "$DK/names" "$DK/names.before"
            rm -f "$DK/restarts" "$DK"/daemon.json.bak-*; }
seed_dk; out=$(run --dry-run); x=$(s27 "$out")
if echo "$x" | grep_all '\[DRY\]   would remove tcp://0.0.0.0:2375 from .*daemon.json hosts .* the 3 running container(s) come back' \
   && [ "$(cat "$DK/daemon.json")" = "$DK_OPEN" ] && [ ! -e "$DK/restarts" ] && ! ls "$DK" | grep_all bak-; then
    ok "27: --dry-run names the tcp host and the 3 containers, changes nothing, no restart"
else bad "27 dry-run" "$x"; fi
seed_dk; out=$(run); rc=$?; x=$(s27 "$out"); bk=$(ls "$DK"/daemon.json.bak-* 2>/dev/null | head -1)
if [ "$rc" = 0 ] && echo "$x" | grep_all 'OK      :2375 closed (dockerd on its local socket only), docker active, .docker ps. works, all 3 container(s) running again' \
   && [ "$(cat "$DK/daemon.json")" = "$DK_CLOSED" ] && [ -n "$bk" ] && [ "$(cat "$bk")" = "$DK_OPEN" ] \
   && [ "$(stat -c %a "$bk")" = 640 ] && [ "$(stat -c %a "$DK/daemon.json")" = 640 ] && [ "$(wc -l < "$DK/restarts")" = 1 ]; then
    ok "27: open -> closed: only the tcp host removed (rest byte-for-byte), mode kept, backup holds the original, one restart, all containers back"
else bad "27 close" "rc=$rc: $x / $(cat "$DK/daemon.json")"; fi
out=$(run); rc=$?; x=$(s27 "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'skip    .*daemon.json has no tcp host and nothing listens on :2375 (already closed)' && [ "$(wc -l < "$DK/restarts")" = 1 ]; then
    ok "27: second run skips (idempotent: no rewrite, no restart)"
else bad "27 idempotent" "rc=$rc: $x"; fi
seed_dk; out=$(FAKE_DK_PORT_STAYS=1 run); rc=$?; x=$(s27 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  something still listens on :2375 after the restart. Roll back: cp -p .*daemon.json.bak-.* && systemctl restart docker'; then
    ok "27: restart leaves the port open => FAILED, rc 1, prints the rollback with the backup path"
else bad "27 port stays" "rc=$rc: $x"; fi
seed_dk; out=$(FAKE_DK_LOST=sprechloop-dev run); rc=$?; x=$(s27 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  :2375 is closed, but 1 of 3 container(s) did not come back: sprechloop-dev\. .*roll back: cp -p'; then
    ok "27: a container that does not come back => FAILED, named, with the rollback"
else bad "27 lost container" "rc=$rc: $x"; fi
seed_dk; out=$(FAKE_DK_EXECARGS="-H fd:// --containerd=/run/containerd/containerd.sock" run); rc=$?; x=$(s27 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  docker.s ExecStart passes -H/--host' && [ "$(cat "$DK/daemon.json")" = "$DK_OPEN" ] && [ ! -e "$DK/restarts" ]; then
    ok "27: ExecStart with -H (no clearing drop-in) => refused before any change, no restart"
else bad "27 -H" "rc=$rc: $x"; fi
seed_dk; out=$(FAKE_DK_INACTIVE=1 run); rc=$?; x=$(s27 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  docker is not active after the restart. Roll back:'; then
    ok "27: docker not active after restart => FAILED with rollback"
else bad "27 inactive" "rc=$rc: $x"; fi
seed_dk; out=$(FAKE_DK_PS_BROKEN=1 run); rc=$?; x=$(s27 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  'docker ps' does not work before the change; nothing changed" && [ "$(cat "$DK/daemon.json")" = "$DK_OPEN" ] && [ ! -e "$DK/restarts" ]; then
    ok "27: docker ps broken beforehand => FAILED, nothing changed"
else bad "27 ps broken" "rc=$rc: $x"; fi
seed_dk; printf '{\n    "hosts": ["fd://"]\n}\n' > "$DK/daemon.json"; out=$(run); rc=$?; x=$(s27 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  .*has no tcp host, yet something listens on :2375; not restarting docker blind' && [ ! -e "$DK/restarts" ]; then
    ok "27: no tcp host but port open => FAILED, no blind restart"
else bad "27 unexplained listener" "rc=$rc: $x"; fi
printf '{\n    "hosts": ["fd://"]\n}\n' > "$DK/daemon.json"; rm -f "$DK/listen" "$DK/restarts" "$DK"/daemon.json.bak-*

# ---------------------------------------------------------------------------
# T-3685 action 28 — a long-lived Claude token for testdev (operator ruling A).
# ---------------------------------------------------------------------------
echo "T-3685: 28 testdev's long-lived Claude token"
s28() { echo "$1" | sed -n '/^.*28\. A long-lived Claude token/,/^.*Verification/p'; }
TDF="$TD/home/.config/claude/oauth-token"
expire_td() { printf 'sk-ant-oat01-EXPIRED\n' > "$TDF"; chmod 600 "$TDF"; rm -f "$TD/home/.profile" "$TD/tty-out"; }
out=$(run --dry-run); x=$(s28 "$out")
if echo "$x" | grep_all "skip    testdev's stored token answers"; then ok "28: a working token is skipped"
else bad "28 skip" "$x"; fi
expire_td; out=$(run --dry-run); x=$(s28 "$out")
if echo "$x" | grep_all "\[DRY\]   would run 'claude setup-token' as testdev" && [ "$(cat "$TDF")" = "sk-ant-oat01-EXPIRED" ] && [ ! -e "$TD/home/.profile" ]; then
    ok "28: --dry-run with an expired token describes the step and changes nothing"
else bad "28 dry-run" "$x"; fi
expire_td; out=$(RUNME_TESTDEV_TTY_IN="$TD/no-such-tty" run); rc=$?; x=$(s28 "$out")
if echo "$x" | grep_all "HELD    no terminal to ask you on" && [ "$(cat "$TDF")" = "sk-ant-oat01-EXPIRED" ]; then
    ok "28: no terminal => HELD, nothing stored"
else bad "28 no tty" "rc=$rc: $x"; fi
expire_td; printf 'hello there\n' > "$TD/tty-in"; out=$(run); rc=$?; x=$(s28 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  that does not look like a setup-token" && [ "$(cat "$TDF")" = "sk-ant-oat01-EXPIRED" ] && ! grep_all 'T-3685: long-lived Claude token' "$TD/home/.profile"; then
    ok "28: a paste that is not a setup-token => FAILED, nothing stored"
else bad "28 bad paste" "rc=$rc: $x"; fi
expire_td; : > "$TD/tty-in"; out=$(run); rc=$?; x=$(s28 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  no token pasted; nothing stored"; then ok "28: an empty paste => FAILED"
else bad "28 empty paste" "rc=$rc: $x"; fi
expire_td; printf '  %s  \n' "$TD_GOOD" > "$TD/tty-in"; out=$(run); rc=$?; x=$(s28 "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all "OK      testdev has its own long-lived token" && [ "$(cat "$TDF")" = "$TD_GOOD" ] \
   && [ "$(stat -c %a "$TDF")" = 600 ] && [ "$(stat -c %a "$(dirname "$TDF")")" = 700 ] \
   && grep_all -c 'T-3685: long-lived Claude token for testdev' "$TD/home/.profile" \
   && grep_all 'export CLAUDE_CODE_OAUTH_TOKEN=' "$TD/home/.profile" && grep_all 'fake setup-token: open' "$TD/tty-out" \
   && [ -z "$(ls -A "$TD/rec" 2>/dev/null)" ]; then
    ok "28: a good paste (whitespace trimmed) is stored 600 in a 700 dir, exported from .profile, verified OK; setup-token talked to the terminal"
else bad "28 good paste" "rc=$rc: $x"; fi
# Absence check that could have looked (T-3144): the log dir must exist and hold this run's log.
if [ -d "$RUNME_LOG_DIR" ] && ls "$RUNME_LOG_DIR"/runme-*.log >/dev/null 2>&1 \
   && ! echo "$out" | grep_all -F "$TD_GOOD" && ! grep -rlF "$TD_GOOD" "$RUNME_LOG_DIR" >/dev/null 2>&1; then
    ok "28: the token appears nowhere in the run's output or the run logs"
else bad "28 token leak" "the token appeared in stdout or in $RUNME_LOG_DIR (or that dir holds no log)"; fi
printf '%s\n' "$TD_GOOD" > "$TD/tty-in"; printf 'sk-ant-oat01-EXPIRED\n' > "$TDF"; out=$(run); x=$(s28 "$out")
if [ "$(grep -c 'T-3685: long-lived Claude token for testdev' "$TD/home/.profile")" = 1 ]; then
    ok "28: a second store does not add the .profile line twice"
else bad "28 profile twice" "$(cat "$TD/home/.profile")"; fi
# Run of 2026-11-11: token fine, but /etc/environment's root-owned temp dir broke testdev's claude.
printf '%s\n' "$TD_GOOD" > "$TDF"; chmod 600 "$TDF"; rm -f "$TD/tty-in" "$TD/tty-out" "$TD/home/.profile"
out=$(run); rc=$?; x=$(s28 "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all "OK      testdev's Claude temp dir is now its own" && grep_all -F "$TD_TMPLINE" "$TD/home/.profile" \
   && ! echo "$x" | grep_all 'HELD\|Paste the token'; then
    ok "28: a good stored token behind the root-owned temp dir => temp dir line added, OK, no new paste asked"
else bad "28 tmp dir" "rc=$rc: $x"; fi
# T-3877 (run of 2026-11-27): an accepted token on an account at its weekly limit is HELD, never a new login.
printf '%s\n' "$TD_GOOD" > "$TDF"; chmod 600 "$TDF"; rm -f "$TD/tty-out"; printf 'should-not-be-read\n' > "$TD/tty-in"
out=$(FAKE_TD_LIMIT=1 run); rc=$?; x=$(s28 "$out")
if echo "$x" | grep_all "HELD    testdev's stored token is accepted but its account is at a usage limit (it said: You've hit your weekly limit" \
   && [ "$(cat "$TDF")" = "$TD_GOOD" ] && ! grep_all 'fake setup-token' "$TD/tty-out" && ! echo "$x" | grep_all 'FAILED'; then
    ok "28: a stored token at its usage limit => HELD with the reset text, no setup-token, nothing changed"
else bad "28 limit (stored)" "rc=$rc: $x"; fi
expire_td; printf '%s\n' "$TD_GOOD" > "$TD/tty-in"; out=$(FAKE_TD_LIMIT=1 run); rc=$?; x=$(s28 "$out")
if echo "$x" | grep_all "HELD    token stored .* and accepted, but testdev's account is at a usage limit" \
   && [ "$(cat "$TDF")" = "$TD_GOOD" ] && ! echo "$x" | grep_all 'FAILED  token stored'; then
    ok "28: a fresh token on an account at its usage limit => stored and HELD, not FAILED"
else bad "28 limit (after store)" "rc=$rc: $x"; fi
printf '%s\n' "$TD_GOOD" > "$TDF"; chmod 600 "$TDF"; rm -f "$TD/tty-in" "$TD/tty-out"
printf '%s\n' "$TD_TMPLINE" > "$TD/home/.profile"
printf 'sk-ant-oat01-EXPIRED\n' > "$TDF"; printf '%s\n' "sk-ant-oat01-STILLBAD" > "$TD/tty-in"; out=$(run); x=$(s28 "$out")
if echo "$x" | grep_all 'FAILED  token stored, but a prompt as testdev did not answer OK (it said: Failed to authenticate' && ! echo "$x" | grep_all 'STILLBAD'; then
    ok "28: a failed check names what testdev's claude said, with any token masked"
else bad "28 failed check detail" "$x"; fi
# Runs of 2026-11-11: setup-token printed the token wrapped over three lines (ANSI around it);
# pasting kept only the first line (43 chars, 401). Now it is taken from the recording, joined.
expire_td; printf '%s\n' "$TD_TMPLINE" > "$TD/home/.profile"; : > "$TD/tty-in"
printf '\033[1mYour OAuth token (valid for 1 year):\033[0m\r\n\r\n  \033[32m%s\r\n  %s\r\n  %s\033[0m\r\n\r\nStore this token securely.\r\n' \
    "${TD_GOOD:0:16}" "${TD_GOOD:16:12}" "${TD_GOOD:28}" > "$TD/setup-out-wrapped"
out=$(FAKE_TD_SETUP_OUT="$TD/setup-out-wrapped" run); rc=$?; x=$(s28 "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all "OK      testdev has its own long-lived token" && [ "$(cat "$TDF")" = "$TD_GOOD" ] \
   && ! grep_all 'was not picked up' "$TD/tty-out" && [ -z "$(ls -A "$TD/rec" 2>/dev/null)" ] && ! echo "$out" | grep_all -F "${TD_GOOD:16:12}"; then
    ok "28: a token wrapped over 3 lines with colour codes is picked up whole from the recording, no paste asked, recording deleted, not in output"
else bad "28 wrapped token" "rc=$rc: $x / tty: $(cat "$TD/tty-out" 2>/dev/null | tail -2)"; fi
expire_td; printf '%s\n' "$TD_TMPLINE" > "$TD/home/.profile"; printf '%s\n%s\n' "${TD_GOOD:0:20}" "${TD_GOOD:20}" > "$TD/tty-in"
out=$(run); rc=$?; x=$(s28 "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all "OK      testdev has its own long-lived token" && [ "$(cat "$TDF")" = "$TD_GOOD" ] && grep_all 'was not picked up' "$TD/tty-out"; then
    ok "28: no token in the recording => paste asked; a paste over 2 lines is joined whole"
else bad "28 two-line paste" "rc=$rc: $x"; fi
printf '%s\n' "$TD_GOOD" > "$TDF"; chmod 600 "$TDF"; rm -f "$TD/tty-in" "$TD/tty-out"
printf '%s\nexport CLAUDE_CODE_TMPDIR="$HOME/.cache/claude-tmp"\n' "$TD_TMPLINE" > "$TD/home/.profile"

# ---------------------------------------------------------------------------
# T-3879 action 41 — Homebrew tap repo + HOMEBREW_TAP_TOKEN (operator ruling A, 2026-11-28).
# ---------------------------------------------------------------------------
echo "T-3879: 41 Homebrew tap"
s41() { echo "$1" | sed -n '/41\. Homebrew tap/,/29\. Podman/p'; }
TAP_TOK="github_pat_FIXTUREtapTOKEN0123456789abcdef"
tap_state PUBLIC secret; out=$(run); x=$(s41 "$out")
if echo "$x" | grep_all "skip    DimitriGeelen/homebrew-termlink exists and is public" && echo "$x" | grep_all "skip    HOMEBREW_TAP_TOKEN is already set"; then
    ok "41: repo public and secret listed => both skipped"
else bad "41 skip" "$x"; fi
tap_state ""; out=$(run --dry-run); x=$(s41 "$out")
if echo "$x" | grep_all "\[DRY\]   would create the public repo" && [ ! -e "$TAPF/vis" ] && ! grep_all "repo create" "$TAPF/argv"; then
    ok "41: --dry-run with no repo describes it and creates nothing"
else bad "41 dry-run" "$x"; fi
tap_state ""; printf '  %s  \n' "$TAP_TOK" > "$TAPF/tty-in"; out=$(run); rc=$?; x=$(s41 "$out")
if echo "$x" | grep_all "OK      created the public repo DimitriGeelen/homebrew-termlink (verified PUBLIC)" \
   && echo "$x" | grep_all "OK      HOMEBREW_TAP_TOKEN stored on DimitriGeelen/termlink and listed" \
   && [ "$(cat "$TAPF/secret-value")" = "$TAP_TOK" ] && grep_all "personal-access-tokens/new" "$TAPF/tty-out"; then
    ok "41: no repo, no secret, good paste => repo created public, token stored via stdin (trimmed), listed"
else bad "41 create+store" "rc=$rc: $x"; fi
if ! grep_all -F "$TAP_TOK" "$TAPF/argv" && ! echo "$out" | grep_all -F "$TAP_TOK" \
   && ! grep -rlF "$TAP_TOK" "$RUNME_LOG_DIR" >/dev/null 2>&1 && ls "$RUNME_LOG_DIR"/runme-*.log >/dev/null 2>&1; then
    ok "41: the token appears in no gh argument, no output and no run log"
else bad "41 token leak" "the token reached gh's argv, stdout or $RUNME_LOG_DIR"; fi
tap_state PRIVATE; out=$(run); rc=$?; x=$(s41 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  DimitriGeelen/homebrew-termlink exists but is PRIVATE" && ! grep_all "repo create\|secret set" "$TAPF/argv"; then
    ok "41: a private repo of that name => FAILED, nothing created or stored"
else bad "41 private" "rc=$rc: $x"; fi
tap_state PUBLIC; out=$(RUNME_TAP_TTY_IN="$TAPF/no-such-tty" run); x=$(s41 "$out")
if echo "$x" | grep_all "HELD    no terminal to ask you on" && [ ! -e "$TAPF/secret-value" ]; then
    ok "41: no terminal => HELD, nothing stored"
else bad "41 no tty" "$x"; fi
tap_state PUBLIC; printf 'ghp_classicTOKENnotfinegrained\n' > "$TAPF/tty-in"; out=$(run); rc=$?; x=$(s41 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  that does not look like a fine-grained token" && [ ! -e "$TAPF/secret-value" ]; then
    ok "41: a paste that is not a fine-grained token => FAILED, nothing stored"
else bad "41 bad paste" "rc=$rc: $x"; fi
tap_state PUBLIC secret; rm -f "$TAPF/tty-in"

# ---- T-3647: action 4b restarts W1 sidecars running older code -------------------
echo "T-3647: 4b W1 sidecars onto the installed binary"
s4b() { echo "$1" | sed -n '/^.*4b\. W1 sidecars onto the installed binary/,/^.*17\. arc-011 W1/p'; }
# T-3845: distinct contents, so the content check (an identical copy counts as installed) can tell them apart.
printf 'build-new\n' > "$W1R/termlink-new"; printf 'build-old\n' > "$W1R/termlink-old"
cat > "$W1R/systemctl" <<'EOS'
#!/usr/bin/env bash
D="${FAKE_W1_DIR:?}"; u="${@: -1}"; f="$D/pid.$u"
case "$1" in
  show) cat "$f" 2>/dev/null || echo 0 ;;
  is-active) echo active ;;
  restart) echo "$u" >> "$D/restarts"; n=$(( $(cat "$f") + 100 )); echo "$n" > "$f"
           mkdir -p "$D/proc/$n"
           if [ "${FAKE_W1_STALE_AFTER:-0}" = 1 ]; then ln -sf "$D/termlink-old" "$D/proc/$n/exe"; else ln -sf "$D/termlink-new" "$D/proc/$n/exe"; fi ;;
esac
EOS
chmod +x "$W1R/systemctl"
w1_unit() { echo "$2" > "$W1R/pid.$1"; mkdir -p "$W1R/proc/$2"; ln -sf "$W1R/$3" "$W1R/proc/$2/exe"; }
export FAKE_W1_DIR="$W1R"
rm -f "$W1R/restarts"; w1_unit u-main 11 termlink-old; w1_unit u-alt 12 termlink-new
out=$(RUNME_W1_UNITS="u-main u-alt" run); x=$(s4b "$out")
if echo "$x" | grep_all 'OK      u-main restarted and verified: active, pid 111 runs the installed binary' \
   && echo "$x" | grep_all 'skip    u-alt already runs the installed binary' && [ "$(cat "$W1R/restarts")" = u-main ]; then
    ok "T-3647: stale unit restarted and verified, current unit skipped (only one restart)"
else bad "T-3647 restart" "$x"; fi
out=$(RUNME_W1_UNITS="u-main u-alt" run); x=$(s4b "$out")
if echo "$x" | grep_all 'skip    u-main already runs' && [ "$(wc -l < "$W1R/restarts")" = 1 ]; then
    ok "T-3647: second run skips both (idempotent)"
else bad "T-3647 idempotent" "$x"; fi
rm -f "$W1R/restarts"; w1_unit u-main 21 termlink-old
out=$(FAKE_W1_STALE_AFTER=1 RUNME_W1_UNITS="u-main" run); rc=$?; x=$(s4b "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  u-main after restart: not active or not on the installed binary'; then
    ok "T-3647: restart that leaves old code => FAILED, rc 1"
else bad "T-3647 still-stale" "rc=$rc: $x"; fi
rm -f "$W1R/pid.u-none"; out=$(RUNME_W1_UNITS="u-none" run); x=$(s4b "$out")
if echo "$x" | grep_all 'skip    u-none not running'; then ok "T-3647: unit not running => skip, nothing restarted"
else bad "T-3647 absent" "$x"; fi
# T-3845: a unit running an identical copy of the installed binary at another path is on it (no restart);
# a copy with different content is not.
cp "$W1R/termlink-new" "$W1R/termlink-copy"; rm -f "$W1R/restarts"; w1_unit u-main 41 termlink-copy
out=$(RUNME_W1_UNITS="u-main" run); x=$(s4b "$out")
if echo "$x" | grep_all 'skip    u-main already runs the installed binary' && [ ! -s "$W1R/restarts" ]; then
    ok "T-3845: identical copy at another path => already on the installed binary, no restart"
else bad "T-3845 identical copy" "$x"; fi
printf 'build-other\n' > "$W1R/termlink-copy"; rm -f "$W1R/restarts"; w1_unit u-main 51 termlink-copy
out=$(RUNME_W1_UNITS="u-main" run); x=$(s4b "$out")
if echo "$x" | grep_all 'OK      u-main restarted and verified' && [ "$(cat "$W1R/restarts")" = u-main ]; then
    ok "T-3845: a copy with different content is stale => restarted onto the installed binary"
else bad "T-3845 different copy" "$x"; fi
# ---- T-3789: action 22f restarts aef-meter only on request ------------------------
s22f() { echo "$1" | sed -n '/^.*22f\. /,/^.*23\. Daily telemetry rollup/p'; }
rm -f "$W1R/restarts" "$TMP/aefm.request" "$TMP/aefm.log"; w1_unit u-aef 31 termlink-old
out=$(run); x=$(s22f "$out")
if echo "$x" | grep_all -F "skip    no restart of u-aef requested" && [ ! -s "$W1R/restarts" ]; then
    ok "22f: no request => skip, nothing restarted"
else bad "22f no request" "$x"; fi
echo "T-3789 test step a" > "$TMP/aefm.request"
out=$(run); rc=$?; x=$(s22f "$out")
if echo "$x" | grep_all -F "OK      u-aef restarted and verified: active, pid 31 -> 131" && [ ! -e "$TMP/aefm.request" ] \
   && grep -q "u-aef pid 31 -> 131 .*requested: T-3789 test step a" "$TMP/aefm.log" && [ "$(cat "$W1R/restarts")" = u-aef ]; then
    ok "22f: a request restarts once, verifies the new pid, logs it and removes the request"
else bad "22f restart" "rc=$rc: $x"; fi
out=$(run); x=$(s22f "$out")
if echo "$x" | grep_all -F "skip    no restart of u-aef requested" && [ "$(wc -l < "$W1R/restarts")" = 1 ]; then
    ok "22f: second run skips (the request was consumed)"
else bad "22f idempotent" "$x"; fi
echo "step c" > "$TMP/aefm.request"; w1_unit u-aef 41 termlink-old
out=$(FAKE_W1_STALE_AFTER=1 run); rc=$?; x=$(s22f "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all -F "FAILED  u-aef after restart" && [ -s "$TMP/aefm.request" ]; then
    ok "22f control: a restart that does not verify => FAILED rc 1, the request stays"
else bad "22f fail" "rc=$rc: $x"; fi
rm -f "$W1R"/pid.* "$W1R/restarts" "$TMP/aefm.request" "$TMP/aefm.log"

rm -f "$W1R"/pid.* "$W1R/restarts"

# ---- T-3651: action 4c lists or re-pins the W1 main, audited ----------------------
echo "T-3651: 4c W1 pinned main re-pin"
s4c() { echo "$1" | sed -n '/^.*4c\. W1 pinned main/,/^.*4d\. W1 sidecars know/p'; }
# The fake live sidecar: `restart` (fake systemctl above) re-reads nothing, so the live pin is
# kept in live.<agent> and refreshed from the config here on restart unless FAKE_W1_LIVE_STALE=1.
cat > "$W1R/status-tl" <<'EOS'
#!/usr/bin/env bash
D="${FAKE_W1_DIR:?}"; a=$(basename "${TERMLINK_SIDECAR_STATUS_SOCKET:?}" .status.sock)
[ -f "$D/live.$a" ] || { echo '{"ok":false,"error":"no socket"}'; exit 1; }
printf '{"ok":true,"main":{"pinned":"%s","liveness":{"state":"alive"}}}\n' "$(cat "$D/live.$a")"
EOS
chmod +x "$W1R/status-tl"
mv "$W1R/systemctl" "$W1R/systemctl.4b"
cat > "$W1R/systemctl" <<'EOS'
#!/usr/bin/env bash
D="${FAKE_W1_DIR:?}"; u="${@: -1}"
"$D/systemctl.4b" "$@"; rc=$?
if [ "$1" = restart ] && [ "${FAKE_W1_LIVE_STALE:-0}" != 1 ]; then
    python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["book"]["main"])' "$D/conf/$u.json" > "$D/live.$u" 2>/dev/null
fi
exit $rc
EOS
chmod +x "$W1R/systemctl"
w1_conf() {  # <agent> <peer> <main>
    printf '{\n  "agent": "%s",\n  "book": {\n    "main": "%s",\n    "peers": {\n      "%s": "%s.w1"\n    }\n  }\n}' "$1" "$3" "$2" "$2" > "$W1R/conf/$1.json"
    chmod 0644 "$W1R/conf/$1.json"; echo "$3" > "$W1R/live.$1"
}
w1_reset4c() { rm -f "$W1R"/restarts "$W1R"/repins.jsonl "$W1R"/conf/*; w1_conf u-main u-alt u-main; w1_conf u-alt u-main u-main
    w1_unit u-main 31 termlink-new; w1_unit u-alt 32 termlink-new; }
w1_reset4c
out=$(RUNME_W1_UNITS="u-main u-alt" run); x=$(s4c "$out")
if echo "$x" | grep_all 'list    u-main: main pinned to u-main (no re-pin recorded' && echo "$x" | grep_all 'list    u-alt: main pinned to u-main' \
   && [ ! -e "$W1R/restarts" ] && [ ! -e "$W1R/repins.jsonl" ] && ! ls "$W1R/conf" | grep_all bak; then
    ok "T-3651: empty W1_REPIN_MAIN => list-only, nothing restarted, written or audited"
else bad "T-3651 list-only" "$x"; fi
out=$(RUNME_W1_REPIN_MAIN="u-alt|operator 2026-11-02, T-3651 fixture" RUNME_W1_UNITS="u-main u-alt" run); rc=$?; x=$(s4c "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'OK      u-main: main re-pinned u-main -> u-alt; u-main restarted (pid 131) and status reports u-alt' \
   && echo "$x" | grep_all 'OK      u-alt: main re-pinned u-main -> u-alt' \
   && [ "$(w1_m=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["book"]["main"])' "$W1R/conf/u-alt.json"); echo "$w1_m")" = u-alt ] \
   && [ "$(ls "$W1R/conf" | grep -c '^u-main.json.bak-')" = 1 ] && [ "$(stat -c %a "$W1R/conf/u-main.json")" = 644 ] \
   && [ "$(wc -l < "$W1R/repins.jsonl")" = 1 ] \
   && python3 -c 'import json,sys; e=json.loads(open(sys.argv[1]).readline()); sys.exit(0 if e["to"]=="u-alt" and e["from"]=="u-main=u-main,u-alt=u-main" and e["recorded"].startswith("operator 2026-11-02") and e["outcome"]=="ok" and e["ts"] else 1)' "$W1R/repins.jsonl"; then
    ok "T-3651: recorded re-pin => both configs backed up + rewritten, restarted, status verified, one audit line"
else bad "T-3651 re-pin" "rc=$rc: $x"; fi
out=$(RUNME_W1_REPIN_MAIN="u-alt|operator 2026-11-02, T-3651 fixture" RUNME_W1_UNITS="u-main u-alt" run); rc=$?; x=$(s4c "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'skip    u-main: main already pinned to u-alt (config and live status)' \
   && echo "$x" | grep_all 'skip    u-alt: main already pinned' && [ "$(wc -l < "$W1R/restarts")" = 2 ] && [ "$(wc -l < "$W1R/repins.jsonl")" = 1 ]; then
    ok "T-3651: second run with the same recorded pin skips (idempotent, no restart, no audit line)"
else bad "T-3651 idempotent" "rc=$rc: $x"; fi
out=$(RUNME_W1_REPIN_MAIN="u-alt|x" RUNME_W1_UNITS="u-main u-alt" run --dry-run); x=$(s4c "$out")
if echo "$x" | grep_all 'skip    u-main: main already pinned'; then ok "T-3651: dry-run reads, changes nothing"; else bad "T-3651 dry" "$x"; fi
w1_reset4c
out=$(FAKE_W1_LIVE_STALE=1 RUNME_W1_REPIN_MAIN="u-alt|operator, fixture" RUNME_W1_UNITS="u-main" run); rc=$?; x=$(s4c "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  u-main: after restart status reports main=u-main, not u-alt' \
   && python3 -c 'import json,sys; sys.exit(0 if json.loads(open(sys.argv[1]).readline())["outcome"]=="failed" else 1)' "$W1R/repins.jsonl"; then
    ok "T-3651: status not reporting the new pin => FAILED, rc 1, audit line says failed"
else bad "T-3651 verify-miss" "rc=$rc: $x"; fi
w1_reset4c
out=$(RUNME_W1_REPIN_MAIN="u-ghost|operator, fixture" RUNME_W1_UNITS="u-main u-alt" run); rc=$?; x=$(s4c "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 're-pin refused: u-ghost is neither u-main nor a peer' && [ ! -e "$W1R/restarts" ] \
   && ! ls "$W1R/conf" | grep_all bak && [ ! -e "$W1R/repins.jsonl" ]; then
    ok "T-3651: pin to an agent outside the book => refused before any change"
else bad "T-3651 unknown agent" "rc=$rc: $x"; fi
out=$(RUNME_W1_REPIN_MAIN="u-alt" RUNME_W1_UNITS="u-main u-alt" run); rc=$?; x=$(s4c "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'names no recorder' && [ ! -e "$W1R/restarts" ]; then
    ok "T-3651: re-pin with no recorder => refused, nothing changed"
else bad "T-3651 no recorder" "rc=$rc: $x"; fi
rm -f "$W1R"/pid.* "$W1R"/live.* "$W1R/restarts" "$W1R/repins.jsonl" "$W1R"/conf/*

# ---- T-3654: action 4d gives the W1 sidecars their project (main.lease readable) ----
echo "T-3654: 4d W1 sidecars know their project"
s4d() { echo "$1" | sed -n '/^.*4d\. W1 sidecars know their project/,/^.*5\. /p'; }
# Fake live sidecar: lease.<agent> holds "state|project|why"; status reports it as main.lease.
cat > "$W1R/status-tl" <<'EOS'
#!/usr/bin/env bash
D="${FAKE_W1_DIR:?}"; a=$(basename "${TERMLINK_SIDECAR_STATUS_SOCKET:?}" .status.sock)
[ -f "$D/lease.$a" ] || { echo '{"ok":false,"error":"no socket"}'; exit 1; }
IFS='|' read -r st pr wy < "$D/lease.$a"
python3 -c 'import json,sys; s,p,w=sys.argv[1:4]; l={"state":s}; p and l.update(project=p); w and l.update(why=w); print(json.dumps({"ok":True,"main":{"pinned":"","lease":l}}))' "$st" "$pr" "$wy"
EOS
chmod +x "$W1R/status-tl"
mv "$W1R/systemctl" "$W1R/systemctl.4c"
cat > "$W1R/systemctl" <<'EOS'
#!/usr/bin/env bash
# On restart the fake sidecar re-reads its env file: with the project line it reads the lease.
D="${FAKE_W1_DIR:?}"; u="${@: -1}"
"$D/systemctl.4c" "$@"; rc=$?
if [ "$1" = restart ]; then
    p=$(sed -n 's/^TERMLINK_MAIN_PROJECT=//p' "$D/conf/$u.env" 2>/dev/null)
    if [ -n "$p" ]; then echo "${FAKE_W1_LEASE_STATE:-vacant}|$p|${FAKE_W1_LEASE_WHY:-}" > "$D/lease.$u"
    else echo "unknown||no main_project configured for this sidecar" > "$D/lease.$u"; fi
fi
exit $rc
EOS
chmod +x "$W1R/systemctl"
w1_env() {  # <unit> [extra line]: a provisioned env file without (or with) a project line
    printf 'PROJECT_DIR=/x\nAGENT=%s\nHOME=/root\n' "$1" > "$W1R/conf/$1.env"
    [ -z "${2:-}" ] || echo "$2" >> "$W1R/conf/$1.env"
    chmod 0640 "$W1R/conf/$1.env"
}
w1_reset4d() { rm -f "$W1R"/restarts "$W1R"/lease.* "$W1R"/conf/*; w1_unit u-main 41 termlink-new; w1_unit u-alt 42 termlink-new
    w1_env u-main; w1_env u-alt
    echo "unknown||no main_project configured for this sidecar" > "$W1R/lease.u-main"; cp "$W1R/lease.u-main" "$W1R/lease.u-alt"; }
w1_reset4d
out=$(RUNME_W1_UNITS="u-main u-alt" run --dry-run); x=$(s4d "$out")
if echo "$x" | grep_all '\[DRY\]   would set TERMLINK_MAIN_PROJECT=010-termlink in .*/u-main.env and restart u-main' \
   && ! grep -q TERMLINK_MAIN_PROJECT "$W1R/conf/u-main.env" && [ ! -e "$W1R/restarts" ]; then
    ok "T-3654: dry-run names the change, writes and restarts nothing"
else bad "T-3654 dry" "$x"; fi
out=$(RUNME_W1_UNITS="u-main u-alt" run); rc=$?; x=$(s4d "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'OK      u-main: TERMLINK_MAIN_PROJECT=010-termlink; u-main restarted (pid 141); main.lease.state=vacant' \
   && echo "$x" | grep_all 'OK      u-alt: TERMLINK_MAIN_PROJECT=010-termlink' \
   && [ "$(grep -cx 'TERMLINK_MAIN_PROJECT=010-termlink' "$W1R/conf/u-main.env")" = 1 ] && [ "$(tail -1 "$W1R/conf/u-main.env")" = "TERMLINK_MAIN_PROJECT=010-termlink" ] \
   && [ "$(stat -c %a "$W1R/conf/u-main.env")" = 640 ] && [ "$(ls "$W1R/conf" | grep -c '^u-main.env.bak-')" = 1 ] \
   && [ "$(wc -l < "$W1R/restarts")" = 2 ]; then
    ok "T-3654: env without project => backed up, line appended (mode kept), restarted, lease state verified"
else bad "T-3654 set" "rc=$rc: $x"; fi
out=$(RUNME_W1_UNITS="u-main u-alt" run); rc=$?; x=$(s4d "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'skip    u-main: project 010-termlink set and status reports main.lease.state=vacant' \
   && [ "$(wc -l < "$W1R/restarts")" = 2 ] && [ "$(ls "$W1R/conf" | grep -c '^u-main.env.bak-')" = 1 ]; then
    ok "T-3654: second run skips (idempotent: no write, no restart)"
else bad "T-3654 idempotent" "rc=$rc: $x"; fi
w1_reset4d; w1_env u-main "TERMLINK_MAIN_PROJECT=010-termlink"
out=$(RUNME_W1_UNITS="u-main" run); rc=$?; x=$(s4d "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'OK      u-main: TERMLINK_MAIN_PROJECT=010-termlink; u-main restarted' \
   && ! ls "$W1R/conf" | grep_all bak && [ "$(wc -l < "$W1R/restarts")" = 1 ]; then
    ok "T-3654: env right but running sidecar predates it => restart only, no rewrite"
else bad "T-3654 restart-only" "rc=$rc: $x"; fi
w1_reset4d; w1_env u-main "TERMLINK_MAIN_PROJECT=010-termlink"; echo "unknown|010-termlink|hub unreachable" > "$W1R/lease.u-main"
out=$(RUNME_W1_UNITS="u-main" run); rc=$?; x=$(s4d "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  u-main: project 010-termlink set but main.lease.state=unknown (hub unreachable); not restarted' \
   && [ ! -e "$W1R/restarts" ]; then
    ok "T-3654: project set but lease unknown for another reason => FAILED, rc 1, no restart"
else bad "T-3654 hub-down" "rc=$rc: $x"; fi
# T-3818: a lapsed lease (main session idle past its renewal window) is a READ lease: skip, no restart.
w1_reset4d; w1_env u-main "TERMLINK_MAIN_PROJECT=010-termlink"; echo "lapsed|010-termlink|" > "$W1R/lease.u-main"
out=$(RUNME_W1_UNITS="u-main" run); rc=$?; x=$(s4d "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'skip    u-main: project 010-termlink set and status reports main.lease.state=lapsed' \
   && [ ! -e "$W1R/restarts" ]; then
    ok "T-3818: project set and lease lapsed => skip (the lease is read), rc 0, no restart"
else bad "T-3818 lapsed" "rc=$rc: $x"; fi
w1_reset4d
out=$(FAKE_W1_LEASE_STATE=unknown FAKE_W1_LEASE_WHY="not read yet" RUNME_W1_UNITS="u-main" run); rc=$?; x=$(s4d "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  u-main: after restart main.lease.state=unknown (not read yet), not a lease state (held, vacant, lapsed, provisional)'; then
    ok "T-3654: lease still unknown after restart => FAILED, rc 1"
else bad "T-3654 verify-miss" "rc=$rc: $x"; fi
w1_reset4d; w1_env u-main "TERMLINK_MAIN_PROJECT=other-project"
out=$(FAKE_W1_LEASE_STATE=held RUNME_W1_UNITS="u-main" run); rc=$?; x=$(s4d "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'main.lease.state=held' && ! grep -q other-project "$W1R/conf/u-main.env" \
   && [ "$(grep -c '^TERMLINK_MAIN_PROJECT=' "$W1R/conf/u-main.env")" = 1 ]; then
    ok "T-3654: a different project line is replaced, never duplicated"
else bad "T-3654 replace" "rc=$rc: $x"; fi
w1_reset4d; rm -f "$W1R/conf/u-alt.env"
out=$(RUNME_W1_UNITS="u-alt" run); x=$(s4d "$out")
if echo "$x" | grep_all 'skip    u-alt: no settings at' && [ ! -e "$W1R/restarts" ]; then ok "T-3654: no env file => skip, nothing restarted"
else bad "T-3654 absent" "$x"; fi
# ---- T-3669: action 4f switches forward-once on (or off) for the W1 pair ----
echo "T-3669: 4f forward-once field trial on the W1 pair"
s4f() { echo "$1" | sed -n '/^.*4f\. Forward-once field trial/,/^.*4e\. /p'; }
cp "$W1R/status-tl" "$W1R/status-tl.4d"
# Fake live sidecar: main.lease from lease.<agent>; main.forward from build.<agent> ("new" has the hold
# field, "old" has none, absent = no forward section); `on` is the switch file itself, read per call
# (FAKE_FWD_BLIND=1: the sidecar never sees the file); mute.<agent> = its status does not answer, restart or not.
# The lease line carries its project, so action 4d, which runs first, leaves a unit with an unknown lease alone.
cat > "$W1R/status-tl" <<'EOS'
#!/usr/bin/env bash
D="${FAKE_W1_DIR:?}"; a=$(basename "${TERMLINK_SIDECAR_STATUS_SOCKET:?}" .status.sock)
{ [ -f "$D/lease.$a" ] && [ ! -e "$D/mute.$a" ]; } || { echo '{"ok":false,"error":"no socket"}'; exit 1; }
IFS='|' read -r st pr wy < "$D/lease.$a"
on=0; [ -e "$D/st-$a/sidecar/$a/forward-on" ] && [ "${FAKE_FWD_BLIND:-}" != 1 ] && on=1
# T-3359: main.election, unless elbuild.<agent> says "old" (a build without the election); `on` is its switch
# file (FAKE_ELECT_BLIND=1: the sidecar never sees it).
el=0; [ -e "$D/st-$a/sidecar/$a/election-on" ] && [ "${FAKE_ELECT_BLIND:-}" != 1 ] && el=1
# T-3358: `ladder`, unless ldbuild.<agent> says "old"; `on` is its switch file (FAKE_LADDER_BLIND=1: never seen).
ld=0; [ -e "$D/st-$a/sidecar/$a/ladder-on" ] && [ "${FAKE_LADDER_BLIND:-}" != 1 ] && ld=1
python3 -c 'import json,sys
s,b,on,p,w,eb,el,lb,ld=sys.argv[1:10]; l={"state":s}; p and l.update(project=p); w and l.update(why=w); m={"lease":l}
if b=="new": m["forward"]={"on":on=="1","holding_for_first_lease_read":False}
elif b=="old": m["forward"]={"on":on=="1"}
if eb!="old": m["election"]={"on":el=="1","last_step":None}
out={"ok":True,"main":m}
if lb!="old": out["ladder"]={"on":ld=="1","held":0}
print(json.dumps(out))' "$st" "$(cat "$D/build.$a" 2>/dev/null)" "$on" "$pr" "$wy" "$(cat "$D/elbuild.$a" 2>/dev/null)" "$el" "$(cat "$D/ldbuild.$a" 2>/dev/null)" "$ld"
EOS
chmod +x "$W1R/status-tl"
fwd_reset() {
    rm -rf "$W1R"/st-* "$W1R"/build.* "$W1R"/elbuild.* "$W1R"/ldbuild.* "$W1R"/mute.* "$W1R"/lease.* "$W1R"/conf/* "$W1R/restarts"
    local u
    for u in u-main u-alt; do
        mkdir -p "$W1R/st-$u/sidecar/$u"
        printf 'AGENT=%s\nTERMLINK_SIDECAR_STORE=%s\nTERMLINK_MAIN_PROJECT=010-termlink\n' "$u" "$W1R/st-$u" > "$W1R/conf/$u.env"
        echo "held|010-termlink|" > "$W1R/lease.$u"; echo new > "$W1R/build.$u"
    done
}
fwd_flag() { echo "$W1R/st-$1/sidecar/$1/forward-on"; }
fwd_reset
out=$(RUNME_W1_UNITS="u-main u-alt" run --dry-run); x=$(s4f "$out")
if echo "$x" | grep_all "\[DRY\]   would create $(fwd_flag u-main)" && echo "$x" | grep_all "\[DRY\]   would create $(fwd_flag u-alt)" \
   && [ ! -e "$(fwd_flag u-main)" ] && [ ! -e "$(fwd_flag u-alt)" ]; then ok "T-3669: dry run names both switch files, creates none"
else bad "T-3669 dry" "$x"; fi
out=$(RUNME_W1_UNITS="u-main u-alt" run); rc=$?; x=$(s4f "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'OK      u-main: forwarding on (.*status main.forward.on=true). Way back: FWD_TRIAL_STATE=off' \
   && echo "$x" | grep_all 'OK      u-alt: forwarding on' && [ -e "$(fwd_flag u-main)" ] && [ -e "$(fwd_flag u-alt)" ] && [ ! -e "$W1R/restarts" ]; then
    ok "T-3669: both ready => both switch files created, read back from status, nothing restarted"
else bad "T-3669 on" "rc=$rc: $x"; fi
out=$(RUNME_W1_UNITS="u-main u-alt" run); rc=$?; x=$(s4f "$out")
if [ "$rc" = 0 ] && [ "$(echo "$x" | grep -c 'skip    u-.*: forwarding already on')" = 2 ] && ! echo "$x" | grep_all 'OK      '; then ok "T-3669: second run => skip for both (idempotent)"
else bad "T-3669 idempotent" "rc=$rc: $x"; fi
fwd_reset; echo old > "$W1R/build.u-alt"
out=$(RUNME_W1_UNITS="u-main u-alt" run); rc=$?; x=$(s4f "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'HELD    u-alt: the running sidecar predates the forward build with the hold after a start' \
   && echo "$x" | grep_all 'HELD    forwarding is not switched on for any W1 sidecar until every one of them is ready' \
   && [ ! -e "$(fwd_flag u-main)" ] && [ ! -e "$(fwd_flag u-alt)" ]; then ok "T-3669: one sidecar on an older build => HELD for both, nothing created"
else bad "T-3669 old-build" "rc=$rc: $x"; fi
fwd_reset; rm -f "$W1R/build.u-main"
out=$(RUNME_W1_UNITS="u-main u-alt" run); x=$(s4f "$out")
if echo "$x" | grep_all 'HELD    u-main: the running sidecar predates the forward build' && [ ! -e "$(fwd_flag u-alt)" ]; then ok "T-3669: a sidecar with no forward section at all => HELD, nothing created"
else bad "T-3669 no-forward-section" "$x"; fi
fwd_reset; echo "unknown|010-termlink|hub unreachable" > "$W1R/lease.u-main"
out=$(RUNME_W1_UNITS="u-main u-alt" run); x=$(s4f "$out")
if echo "$x" | grep_all 'HELD    u-main: it does not read the main lease (main.lease.state=unknown)' && [ ! -e "$(fwd_flag u-main)" ] && [ ! -e "$(fwd_flag u-alt)" ]; then
    ok "T-3669: a sidecar that does not read the lease => HELD for both, nothing created"
else bad "T-3669 lease-unknown" "$x"; fi
fwd_reset; : > "$W1R/mute.u-alt"
out=$(RUNME_W1_UNITS="u-main u-alt" run); x=$(s4f "$out")
if echo "$x" | grep_all 'HELD    u-alt: its status does not answer' && [ ! -e "$(fwd_flag u-main)" ]; then ok "T-3669: a sidecar whose status does not answer => HELD, nothing created"
else bad "T-3669 status-unreadable" "$x"; fi
fwd_reset
out=$(FAKE_FWD_BLIND=1 RUNME_W1_UNITS="u-main" run); rc=$?; x=$(s4f "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  u-main: .*forward-on created but status does not report main.forward.on=true'; then ok "T-3669: file created but the sidecar does not report on => FAILED, rc 1"
else bad "T-3669 verify-miss" "rc=$rc: $x"; fi
fwd_reset; : > "$(fwd_flag u-main)"; : > "$(fwd_flag u-alt)"
out=$(RUNME_FWD_TRIAL_STATE=off RUNME_W1_UNITS="u-main u-alt" run); rc=$?; x=$(s4f "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all "declared state 'off'" && [ "$(echo "$x" | grep -c 'OK      u-.*: forwarding off')" = 2 ] \
   && [ ! -e "$(fwd_flag u-main)" ] && [ ! -e "$(fwd_flag u-alt)" ]; then ok "T-3669: declared off => both switch files removed, read back from status (the way back)"
else bad "T-3669 off" "rc=$rc: $x"; fi
out=$(RUNME_FWD_TRIAL_STATE=off RUNME_W1_UNITS="u-main u-alt" run); x=$(s4f "$out")
if [ "$(echo "$x" | grep -c 'skip    u-.*: forwarding already off')" = 2 ]; then ok "T-3669: off again => skip for both"
else bad "T-3669 off-idempotent" "$x"; fi
fwd_reset
out=$(RUNME_FWD_TRIAL_STATE=maybe RUNME_W1_UNITS="u-main" run); rc=$?; x=$(s4f "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  FWD_TRIAL_STATE is 'maybe'" && [ ! -e "$(fwd_flag u-main)" ]; then ok "T-3669: an unknown declared state => FAILED, nothing created"
else bad "T-3669 bad-state" "rc=$rc: $x"; fi
fwd_reset; rm -f "$W1R/conf/u-alt.env"
out=$(RUNME_W1_UNITS="u-alt" run); x=$(s4f "$out")
if echo "$x" | grep_all 'skip    u-alt: no settings at'; then ok "T-3669: no env file => skip"
else bad "T-3669 absent" "$x"; fi
# ---- T-3359: action 4h switches the election of the main on (or off) for the W1 pair ----
echo "T-3359: 4h election of the main on the W1 pair"
s4h() { echo "$1" | sed -n "/^.*4h\\. Election of the main/,/^.*4i\\. Sender's ladder/p"; }
el_flag() { echo "$W1R/st-$1/sidecar/$1/election-on"; }
el_ready() { fwd_reset; : > "$(fwd_flag u-main)"; : > "$(fwd_flag u-alt)"; }   # both units: new build, lease read, forwarding on
el_ready
out=$(RUNME_W1_UNITS="u-main u-alt" run); rc=$?; x=$(s4h "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all "declared state 'off'" && [ "$(echo "$x" | grep -c 'skip    u-.*: election off')" = 2 ] \
   && [ ! -e "$(el_flag u-main)" ] && [ ! -e "$(el_flag u-alt)" ]; then ok "T-3359: declared off (the default) => skip for both, nothing created"
else bad "T-3359 default-off" "rc=$rc: $x"; fi
out=$(RUNME_ELECT_STATE=on RUNME_W1_UNITS="u-main u-alt" run --dry-run); x=$(s4h "$out")
if echo "$x" | grep_all "\[DRY\]   would create $(el_flag u-main)" && echo "$x" | grep_all "\[DRY\]   would create $(el_flag u-alt)" \
   && [ ! -e "$(el_flag u-main)" ] && [ ! -e "$(el_flag u-alt)" ]; then ok "T-3359: dry run names both switch files, creates none"
else bad "T-3359 dry" "$x"; fi
out=$(RUNME_ELECT_STATE=on RUNME_W1_UNITS="u-main u-alt" run); rc=$?; x=$(s4h "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'OK      u-main: election on (.*status main.election.on=true). Way back: ELECT_STATE=off' \
   && echo "$x" | grep_all 'OK      u-alt: election on' && [ -e "$(el_flag u-main)" ] && [ -e "$(el_flag u-alt)" ] && [ ! -e "$W1R/restarts" ]; then
    ok "T-3359: both ready => both switch files created, read back from status, nothing restarted"
else bad "T-3359 on" "rc=$rc: $x"; fi
out=$(RUNME_ELECT_STATE=on RUNME_W1_UNITS="u-main u-alt" run); rc=$?; x=$(s4h "$out")
if [ "$rc" = 0 ] && [ "$(echo "$x" | grep -c 'skip    u-.*: election already on')" = 2 ] && ! echo "$x" | grep_all 'OK      '; then ok "T-3359: second run => skip for both (idempotent)"
else bad "T-3359 idempotent" "rc=$rc: $x"; fi
el_ready; echo old > "$W1R/elbuild.u-alt"
out=$(RUNME_ELECT_STATE=on RUNME_W1_UNITS="u-main u-alt" run); rc=$?; x=$(s4h "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'HELD    u-alt: the running sidecar predates the election build' \
   && echo "$x" | grep_all 'HELD    the election is not switched on for any W1 sidecar until every one of them is ready' \
   && [ ! -e "$(el_flag u-main)" ] && [ ! -e "$(el_flag u-alt)" ]; then ok "T-3359: one sidecar on a build without the election => HELD for both, nothing created"
else bad "T-3359 old-build" "rc=$rc: $x"; fi
el_ready; rm -f "$(fwd_flag u-alt)"
out=$(RUNME_FWD_TRIAL_STATE=off RUNME_ELECT_STATE=on RUNME_W1_UNITS="u-main u-alt" run); x=$(s4h "$out")
if echo "$x" | grep_all 'HELD    u-.*: forwarding is off there (action 4f)' && [ ! -e "$(el_flag u-main)" ] && [ ! -e "$(el_flag u-alt)" ]; then
    ok "T-3359: forwarding off at a sidecar => HELD for both, nothing created"
else bad "T-3359 forward-off" "$x"; fi
el_ready; echo "unknown|010-termlink|hub unreachable" > "$W1R/lease.u-main"
out=$(RUNME_ELECT_STATE=on RUNME_W1_UNITS="u-main u-alt" run); x=$(s4h "$out")
if echo "$x" | grep_all 'HELD    u-main: it does not read the main lease (main.lease.state=unknown)' && [ ! -e "$(el_flag u-main)" ] && [ ! -e "$(el_flag u-alt)" ]; then
    ok "T-3359: a sidecar that does not read the lease => HELD for both, nothing created"
else bad "T-3359 lease-unknown" "$x"; fi
el_ready; : > "$W1R/mute.u-alt"
out=$(RUNME_ELECT_STATE=on RUNME_W1_UNITS="u-main u-alt" run); x=$(s4h "$out")
if echo "$x" | grep_all 'HELD    u-alt: its status does not answer' && [ ! -e "$(el_flag u-main)" ]; then ok "T-3359: a sidecar whose status does not answer => HELD, nothing created"
else bad "T-3359 status-unreadable" "$x"; fi
el_ready
out=$(FAKE_ELECT_BLIND=1 RUNME_ELECT_STATE=on RUNME_W1_UNITS="u-main" run); rc=$?; x=$(s4h "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  u-main: .*election-on created but status does not report main.election.on=true'; then ok "T-3359: file created but the sidecar does not report on => FAILED, rc 1"
else bad "T-3359 verify-miss" "rc=$rc: $x"; fi
el_ready; : > "$(el_flag u-main)"; : > "$(el_flag u-alt)"
out=$(RUNME_ELECT_STATE=off RUNME_W1_UNITS="u-main u-alt" run); rc=$?; x=$(s4h "$out")
if [ "$rc" = 0 ] && [ "$(echo "$x" | grep -c 'OK      u-.*: election off')" = 2 ] && [ ! -e "$(el_flag u-main)" ] && [ ! -e "$(el_flag u-alt)" ] \
   && [ -e "$(fwd_flag u-main)" ]; then ok "T-3359: declared off => both switch files removed, read back from status; forwarding untouched (the way back)"
else bad "T-3359 off" "rc=$rc: $x"; fi
el_ready
out=$(RUNME_ELECT_STATE=maybe RUNME_W1_UNITS="u-main" run); rc=$?; x=$(s4h "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  ELECT_STATE is 'maybe'" && [ ! -e "$(el_flag u-main)" ]; then ok "T-3359: an unknown declared state => FAILED, nothing created"
else bad "T-3359 bad-state" "rc=$rc: $x"; fi
el_ready; printf 'AGENT=u-main\n' > "$W1R/conf/u-main.env"
out=$(RUNME_ELECT_STATE=off RUNME_W1_UNITS="u-main" run); rc=$?; x=$(s4h "$out")
if echo "$x" | grep_all 'skip    u-main: election off (.* names no store' && ! echo "$x" | grep_all 'FAILED'; then ok "T-3359: declared off and an env file without a store => skip, not a failure"
else bad "T-3359 off-no-store" "rc=$rc: $x"; fi
el_ready; rm -f "$W1R/conf/u-alt.env"
out=$(RUNME_ELECT_STATE=on RUNME_W1_UNITS="u-alt" run); x=$(s4h "$out")
if echo "$x" | grep_all 'skip    u-alt: no settings at'; then ok "T-3359: no env file => skip"
else bad "T-3359 absent" "$x"; fi
fwd_reset
# ---- T-3358: action 4i switches the sender's ladder on (or off) for the W1 pair ----
echo "T-3358: 4i sender's ladder on the W1 pair"
s4i() { echo "$1" | sed -n "/^.*4i\\. Sender's ladder/,/^.*37\\. P-12 live/p"; }
ld_flag() { echo "$W1R/st-$1/sidecar/$1/ladder-on"; }
fwd_reset
out=$(RUNME_W1_UNITS="u-main u-alt" run); rc=$?; x=$(s4i "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all "declared state 'off'" && [ "$(echo "$x" | grep -c 'skip    u-.*: ladder off')" = 2 ] \
   && [ ! -e "$(ld_flag u-main)" ] && [ ! -e "$(ld_flag u-alt)" ]; then ok "T-3358: declared off (the default) => skip for both, nothing created"
else bad "T-3358 default-off" "rc=$rc: $x"; fi
out=$(RUNME_LADDER_STATE=on RUNME_W1_UNITS="u-main u-alt" run --dry-run); x=$(s4i "$out")
if echo "$x" | grep_all "\[DRY\]   would create $(ld_flag u-main)" && echo "$x" | grep_all "\[DRY\]   would create $(ld_flag u-alt)" \
   && [ ! -e "$(ld_flag u-main)" ]; then ok "T-3358: dry run names both switch files, creates none"
else bad "T-3358 dry" "$x"; fi
out=$(RUNME_LADDER_STATE=on RUNME_W1_UNITS="u-main u-alt" run); rc=$?; x=$(s4i "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'OK      u-main: ladder on (.*status ladder.on=true). Way back: LADDER_STATE=off' \
   && echo "$x" | grep_all 'OK      u-alt: ladder on' && [ -e "$(ld_flag u-main)" ] && [ -e "$(ld_flag u-alt)" ] && [ ! -e "$W1R/restarts" ]; then
    ok "T-3358: both ready => both switch files created, read back from status, nothing restarted"
else bad "T-3358 on" "rc=$rc: $x"; fi
out=$(RUNME_LADDER_STATE=on RUNME_W1_UNITS="u-main u-alt" run); rc=$?; x=$(s4i "$out")
if [ "$rc" = 0 ] && [ "$(echo "$x" | grep -c 'skip    u-.*: ladder already on')" = 2 ] && ! echo "$x" | grep_all 'OK      '; then ok "T-3358: second run => skip for both (idempotent)"
else bad "T-3358 idempotent" "rc=$rc: $x"; fi
fwd_reset; echo old > "$W1R/ldbuild.u-alt"
out=$(RUNME_LADDER_STATE=on RUNME_W1_UNITS="u-main u-alt" run); rc=$?; x=$(s4i "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'HELD    u-alt: the running sidecar predates the ladder build' \
   && echo "$x" | grep_all 'HELD    the ladder is not switched on for any W1 sidecar until every one of them is ready' \
   && [ ! -e "$(ld_flag u-main)" ] && [ ! -e "$(ld_flag u-alt)" ]; then ok "T-3358: one sidecar on a build without the ladder => HELD for both, nothing created"
else bad "T-3358 old-build" "rc=$rc: $x"; fi
fwd_reset; : > "$W1R/mute.u-alt"
out=$(RUNME_LADDER_STATE=on RUNME_W1_UNITS="u-main u-alt" run); x=$(s4i "$out")
if echo "$x" | grep_all 'HELD    u-alt: its status does not answer' && [ ! -e "$(ld_flag u-main)" ]; then ok "T-3358: a sidecar whose status does not answer => HELD, nothing created"
else bad "T-3358 status-unreadable" "$x"; fi
fwd_reset
out=$(FAKE_LADDER_BLIND=1 RUNME_LADDER_STATE=on RUNME_W1_UNITS="u-main" run); rc=$?; x=$(s4i "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  u-main: .*ladder-on created but status does not report ladder.on=true'; then ok "T-3358: file created but the sidecar does not report on => FAILED, rc 1"
else bad "T-3358 verify-miss" "rc=$rc: $x"; fi
fwd_reset; : > "$(ld_flag u-main)"; : > "$(ld_flag u-alt)"
out=$(RUNME_LADDER_STATE=off RUNME_W1_UNITS="u-main u-alt" run); rc=$?; x=$(s4i "$out")
if [ "$rc" = 0 ] && [ "$(echo "$x" | grep -c 'OK      u-.*: ladder off')" = 2 ] && [ ! -e "$(ld_flag u-main)" ] && [ ! -e "$(ld_flag u-alt)" ]; then
    ok "T-3358: declared off => both switch files removed, read back from status (the way back)"
else bad "T-3358 off" "rc=$rc: $x"; fi
fwd_reset
out=$(RUNME_LADDER_STATE=maybe RUNME_W1_UNITS="u-main" run); rc=$?; x=$(s4i "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  LADDER_STATE is 'maybe'" && [ ! -e "$(ld_flag u-main)" ]; then ok "T-3358: an unknown declared state => FAILED, nothing created"
else bad "T-3358 bad-state" "rc=$rc: $x"; fi
fwd_reset; printf 'AGENT=u-main\n' > "$W1R/conf/u-main.env"
out=$(RUNME_LADDER_STATE=off RUNME_W1_UNITS="u-main" run); x=$(s4i "$out")
if echo "$x" | grep_all 'skip    u-main: ladder off (.* names no store' && ! echo "$x" | grep_all 'FAILED'; then ok "T-3358: declared off and an env file without a store => skip, not a failure"
else bad "T-3358 off-no-store" "$x"; fi
fwd_reset
# ---- T-3669: action 4g admits a ruled key at the sidecar that holds its mail ----
echo "T-3669: 4g admit the ruled keys"
s4g() { echo "$1" | sed -n '/^.*4g\. Admit the keys you ruled on/,/^.*4e\. /p'; }
# Fake admin side: held.<agent> lists the keys with held mail, one per line; `allow` removes the key
# (FAKE_ALLOW_DEAF=1: answers ok and changes nothing; no held.<agent> file = the list cannot be read).
mv "$W1R/status-tl" "$W1R/status-tl.4f"
cat > "$W1R/status-tl" <<'EOS'
#!/usr/bin/env bash
D="${FAKE_W1_DIR:?}"
if [ "$1 $2" = "sidecar admin" ]; then
    sub="$3"; shift 3; sock=""; key=""
    while [ $# -gt 0 ]; do case "$1" in --socket) sock="$2"; shift 2 ;; --key) key="$2"; shift 2 ;; --why) echo "$2" > "$D/allow-why"; shift 2 ;; *) shift ;; esac; done
    a=$(basename "$sock" .admin.sock)
    [ -f "$D/held.$a" ] || { echo '{"ok":false,"error":"no socket"}'; exit 1; }
    case "$sub" in
        held) python3 -c 'import json,sys; print(json.dumps({"ok":True,"held":[{"key":k} for k in open(sys.argv[1]).read().split()]}))' "$D/held.$a" ;;
        allow) echo "$a $key" >> "$D/allow-calls"; [ "${FAKE_ALLOW_DEAF:-}" = 1 ] || { grep -vx "$key" "$D/held.$a" > "$D/held.$a.new"; mv -f "$D/held.$a.new" "$D/held.$a"; }; echo '{"ok":true}' ;;
    esac
    exit 0
fi
exec "$D/status-tl.4f" "$@"
EOS
chmod +x "$W1R/status-tl"
ROW='u-main|aaaa1111bbbb2222|ruled A: own key'
g_reset() { rm -f "$W1R"/held.* "$W1R/allow-calls" "$W1R/allow-why"; printf 'aaaa1111bbbb2222\ncccc3333dddd4444\n' > "$W1R/held.u-main"; }
g_reset
out=$(run); x=$(s4g "$out")
if echo "$x" | grep_all 'skip    no key decision is recorded' && [ ! -e "$W1R/allow-calls" ]; then ok "T-3669: no recorded decision => skip, no allow call"
else bad "T-3669 4g none" "$x"; fi
out=$(RUNME_FWD_ALLOW_ROWS="$ROW" run --dry-run); x=$(s4g "$out")
if echo "$x" | grep_all '\[DRY\]   would admit key aaaa1111bbbb2222 at u-main' && [ ! -e "$W1R/allow-calls" ]; then ok "T-3669: dry run names the key and the sidecar, admits nothing"
else bad "T-3669 4g dry" "$x"; fi
out=$(RUNME_FWD_ALLOW_ROWS="$ROW" run); rc=$?; x=$(s4g "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'OK      u-main: key aaaa1111bbbb2222 admitted' && [ "$(cat "$W1R/allow-calls")" = "u-main aaaa1111bbbb2222" ] \
   && [ "$(cat "$W1R/allow-why")" = "ruled A: own key" ] && grep -qx cccc3333dddd4444 "$W1R/held.u-main"; then
    ok "T-3669: the ruled key is admitted with the recorded reason; another held key is left alone"
else bad "T-3669 4g allow" "rc=$rc: $x"; fi
out=$(RUNME_FWD_ALLOW_ROWS="$ROW" run); rc=$?; x=$(s4g "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'skip    u-main: nothing is held from key aaaa1111bbbb2222' && [ "$(wc -l < "$W1R/allow-calls")" = 1 ]; then ok "T-3669: second run => skip, no second allow"
else bad "T-3669 4g idempotent" "rc=$rc: $x"; fi
g_reset
out=$(FAKE_ALLOW_DEAF=1 RUNME_FWD_ALLOW_ROWS="$ROW" run); rc=$?; x=$(s4g "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  u-main: after allow, key aaaa1111bbbb2222 is still held'; then ok "T-3669: allow answered but the key is still held => FAILED, rc 1"
else bad "T-3669 4g verify-miss" "rc=$rc: $x"; fi
g_reset; rm -f "$W1R/held.u-main"
out=$(RUNME_FWD_ALLOW_ROWS="$ROW" run); rc=$?; x=$(s4g "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  u-main: its held list cannot be read' && [ ! -e "$W1R/allow-calls" ]; then ok "T-3669: held list unreadable => FAILED, nothing admitted blind"
else bad "T-3669 4g unreadable" "rc=$rc: $x"; fi
mv -f "$W1R/status-tl.4f" "$W1R/status-tl"; rm -f "$W1R"/held.* "$W1R/allow-calls" "$W1R/allow-why"
mv -f "$W1R/status-tl.4d" "$W1R/status-tl"; rm -rf "$W1R"/st-* "$W1R"/build.* "$W1R"/mute.*
rm -f "$W1R"/pid.* "$W1R"/live.* "$W1R"/lease.* "$W1R/restarts" "$W1R"/conf/*

# ---- T-3698: action 4e installs a named release, switches the W1 units, rolls back ----
echo "T-3698: 4e release install / upgrade / rollback / restart (arc-011 P-8)"
s4e() { echo "$1" | sed -n '/^.*4e\. termlink release on \.107/,/^.*5a\. /p'; }
REL="$RUNME_REL_ROOT"; RST="$RUNME_REL_STATE"
# A local "release" per tag, shaped like release.yml's: artifacts + checksums.txt (sha256sum *).
rel_publish() {  # <tag>
    local d="$TMP/rel-pub/$1" a
    mkdir -p "$d"
    for a in termlink-linux-x86_64 termlink-linux-x86_64-static termlink-linux-aarch64; do
        printf '#!/usr/bin/env bash\n# %s\n[ "$1" = --version ] && { echo "termlink %s"; exit 0; }\nexit 1\n' "$a" "${1#v}" > "$d/$a"
    done
    ( cd "$d" && sha256sum termlink-* > checksums.txt )
}
rel_publish v9.9.1; rel_publish v9.9.2
# Fake systemctl: restart re-reads SIDECAR_BIN from the unit's env file (as systemd does) and
# the new process runs what it resolves to (or old code with FAKE_REL_STALE_AFTER=1).
# FAKE_REL_LOSE=1 drops one STORED message on restart, so the after-count is short.
mv "$W1R/systemctl" "$W1R/systemctl.4d"
cat > "$W1R/systemctl" <<'EOS'
#!/usr/bin/env bash
D="${FAKE_W1_DIR:?}"; u="${@: -1}"; f="$D/pid.$u"
case "$1" in
  show) cat "$f" 2>/dev/null || echo 0 ;;
  is-active) echo active ;;
  restart) echo "$u" >> "$D/restarts"; n=$(( $(cat "$f") + 100 )); echo "$n" > "$f"; mkdir -p "$D/proc/$n"
           b=$(sed -n 's/^SIDECAR_BIN=//p' "$D/conf/$u.env")
           if [ "${FAKE_REL_STALE_AFTER:-0}" = 1 ]; then ln -sf "$D/termlink-old" "$D/proc/$n/exe"; else ln -sf "$(readlink -f "$b")" "$D/proc/$n/exe"; fi
           [ "${FAKE_REL_LOSE:-0}" = 1 ] && [ -s "$D/kept.$u" ] && sed -i '$d' "$D/kept.$u" ;;
esac
exit 0
EOS
chmod +x "$W1R/systemctl"
# Fake sidecar client: status computes `binary` like tools.rs binary_check (sha of the running exe
# against <exe>/../../share/termlink/checksums.txt); admin drain/undrain keep kept.<agent> and write
# the manifest into the store. FAKE_REL_DRAIN=nocount|mismatch, FAKE_REL_STATUS=<verdict> are controls.
cat > "$W1R/status-tl" <<'EOS'
#!/usr/bin/env bash
D="${FAKE_W1_DIR:?}"
if [ "$1 $2" = "sidecar status" ]; then
    a=$(basename "${TERMLINK_SIDECAR_STATUS_SOCKET:?}" .status.sock)
    pid=$(cat "$D/pid.$a" 2>/dev/null) || { echo '{"ok":false,"error":"no socket"}'; exit 1; }
    exe=$(readlink -f "$D/proc/$pid/exe"); sha=$(sha256sum "$exe" | cut -d' ' -f1)
    rec="$(dirname "$(dirname "$exe")")/share/termlink/checksums.txt"
    if [ ! -r "$rec" ]; then v=no-record; elif awk -v s="$sha" '$1==s{f=1} END{exit !f}' "$rec"; then v=yes; else v=no; fi
    v="${FAKE_REL_STATUS:-$v}"
    printf '{"ok":true,"main":{"pinned":"","lease":{"state":"vacant","project":"010-termlink"}},"binary":{"path":"%s","sha256":"%s","record":"%s","verified":"%s"}}\n' "$exe" "$sha" "$rec" "$v"
    exit 0
fi
sub="$3"; shift 3; sock=""
while [ $# -gt 0 ]; do [ "$1" = --socket ] && sock="$2"; shift; done
a=$(basename "$sock" .admin.sock); st="$D/store/$a"; mkdir -p "$st"
echo "$sub" >> "$D/drains.$a"
case "$sub" in
  drain)
    touch "$st/receive.drained"; n=$(grep -c . "$D/kept.$a" 2>/dev/null); n=${n:-0}
    case "${FAKE_REL_DRAIN:-}" in
      nocount)  echo '{"ok":true,"drained":true}'; exit 0 ;;
      mismatch) printf '{"ok":false,"drained":true,"listed":%d,"kept":%d,"unreadable":["c1/x: digest"],"code":"count-mismatch"}\n' $((n+1)) "$n"; exit 1 ;;
    esac
    python3 -c 'import json,sys
k=[dict(zip(("conv","msg_id","from","seq"),l.split())) for l in open(sys.argv[1]) if l.strip()] if len(sys.argv)>2 and sys.argv[2]=="1" else []
json.dump({"at_ms":1,"why":"x","by":"admin","listed":len(k),"kept":k,"unreadable":[]},open(sys.argv[3],"w"))' "$D/kept.$a" "$([ -s "$D/kept.$a" ] && echo 1 || echo 0)" "$st/state.drain-manifest"
    printf '{"ok":true,"drained":true,"listed":%d,"kept":%d,"unreadable":[],"manifest":"state.drain-manifest"}\n' "$n" "$n" ;;
  undrain) rm -f "$st/receive.drained"; echo '{"ok":true,"drained":false}' ;;
esac
EOS
chmod +x "$W1R/status-tl"
rel_env() {  # <unit>: a provisioned env file on the dev binary
    printf 'AGENT=%s\nSIDECAR_CONFIG=/x/%s.json\nSIDECAR_BIN=%s\nTERMLINK_SIDECAR_STORE=%s\nTERMLINK_MAIN_PROJECT=010-termlink\n' \
        "$1" "$1" "$W1R/termlink-new" "$W1R/store/$1" > "$W1R/conf/$1.env"
    chmod 0640 "$W1R/conf/$1.env"; mkdir -p "$W1R/store/$1"
}
rel_reset() { rm -rf "$REL" "$RST" "$W1R"/restarts "$W1R"/drains.* "$W1R"/store "$W1R"/kept.* "$W1R"/conf/*
    w1_unit u-main 51 termlink-new; w1_unit u-alt 52 termlink-new; rel_env u-main; rel_env u-alt
    printf 'c1 m-0001 peer-a 3\nc2 m-0002 peer-b 7\n' > "$W1R/kept.u-main"; : > "$W1R/kept.u-alt"; }
rel_drained() { ls "$W1R"/store/*/receive.drained 2>/dev/null | grep -c .; }
rel_ok_dir() {  # <tag>: installed binary's sha256 is in that tag's checksums.txt
    awk -v s="$(sha256sum "$REL/$1/bin/termlink" | cut -d' ' -f1)" '$1==s{f=1} END{exit !f}' "$REL/$1/share/termlink/checksums.txt"; }
U2="u-main u-alt"
rel_reset

out=$(RUNME_W1_UNITS="$U2" run); rc=$?; x=$(s4e "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'list    no release named (REL_TAG is empty' && [ ! -e "$REL" ] && [ ! -e "$W1R/restarts" ]; then
    ok "T-3698: no release named => list-only, nothing installed or restarted"
else bad "T-3698 list-only" "rc=$rc: $x"; fi

out=$(RUNME_REL_TAG=v9.9.1 RUNME_W1_UNITS="$U2" run --dry-run); x=$(s4e "$out")
if echo "$x" | grep_all '\[DRY\]   would install release v9.9.1' && [ ! -e "$REL/v9.9.1" ] && [ ! -e "$W1R/restarts" ] && [ "$(rel_drained)" = 0 ]; then
    ok "T-3698: dry-run names the install, writes, drains and restarts nothing"
else bad "T-3698 dry" "$x"; fi

out=$(RUNME_REL_TAG=v9.9.1 RUNME_W1_UNITS="$U2" run); rc=$?; x=$(s4e "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'OK      installed release v9.9.1 into .*/v9.9.1 and verified' \
   && echo "$x" | grep_all 'OK      current -> v9.9.1 (previous: none)' \
   && echo "$x" | grep_all 'OK      u-main: runs v9.9.1 (pid 151), status binary verified against .*/v9.9.1/share/termlink/checksums.txt; 2 STORED kept and listed' \
   && echo "$x" | grep_all 'kept    c1/m-0001 from peer-a (seq 3)' && echo "$x" | grep_all 'kept    c2/m-0002 from peer-b (seq 7)' \
   && echo "$x" | grep_all 'OK      u-alt: runs v9.9.1 (pid 152)' && rel_ok_dir v9.9.1 \
   && [ "$(readlink "$REL/current")" = v9.9.1 ] && grep -qx "SIDECAR_BIN=$REL/current/bin/termlink" "$W1R/conf/u-main.env" \
   && [ "$(stat -c %a "$W1R/conf/u-main.env")" = 640 ] && [ "$(ls "$W1R/conf" | grep -c '^u-main.env.bak-')" = 1 ] \
   && [ "$(wc -l < "$W1R/restarts")" = 2 ] && [ "$(rel_drained)" = 0 ] && ! ls "$RST"/pending.* >/dev/null 2>&1 \
   && ls "$RST"/*-u-main-before.json "$RST"/*-u-main-after.json >/dev/null 2>&1; then
    ok "T-3698: install => real install.sh verifies checksums, current set, units drained, moved, verified in status, recounted, undrained"
else bad "T-3698 install" "rc=$rc: $x"; fi

out=$(RUNME_REL_TAG=v9.9.1 RUNME_W1_UNITS="$U2" run); rc=$?; x=$(s4e "$out"); y=$(s4b "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'skip    v9.9.1 already installed and verified' && echo "$x" | grep_all 'skip    current already -> v9.9.1' \
   && echo "$x" | grep_all 'skip    u-main already runs v9.9.1 (pid 151); status binary verified against' \
   && echo "$y" | grep_all 'skip    u-main already runs the installed binary' && [ "$(wc -l < "$W1R/restarts")" = 2 ] && [ "$(rel_drained)" = 0 ]; then
    ok "T-3698: second run skips (idempotent: no download, drain or restart; 4b sees the release as the installed binary)"
else bad "T-3698 idempotent" "rc=$rc: $x"; fi

out=$(RUNME_REL_TAG=v9.9.2 RUNME_W1_UNITS="$U2" run); rc=$?; x=$(s4e "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'OK      current -> v9.9.2 (previous: v9.9.1)' \
   && echo "$x" | grep_all 'OK      u-main: runs v9.9.2 (pid 251), status binary verified against .*/v9.9.2/share/termlink/checksums.txt; 2 STORED kept' \
   && echo "$x" | grep_all 'note    rollback = set REL_TAG to v9.9.1' && [ "$(readlink "$REL/previous")" = v9.9.1 ] \
   && [ "$(wc -l < "$W1R/restarts")" = 4 ] && [ "$(rel_drained)" = 0 ]; then
    ok "T-3698: upgrade => v9.9.2 current, v9.9.1 kept as previous, units moved and verified"
else bad "T-3698 upgrade" "rc=$rc: $x"; fi

out=$(RUNME_REL_BASE_URL="file://$TMP/no-such-release" RUNME_REL_TAG=v9.9.1 RUNME_W1_UNITS="$U2" run); rc=$?; x=$(s4e "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'skip    v9.9.1 already installed' && echo "$x" | grep_all 'OK      current -> v9.9.1 (previous: v9.9.2)' \
   && echo "$x" | grep_all 'OK      u-main: runs v9.9.1 (pid 351), .*2 STORED kept and listed before and after' \
   && echo "$x" | grep_all 'kept    c1/m-0001 from peer-a' && [ "$(readlink "$REL/previous")" = v9.9.2 ] && [ "$(rel_drained)" = 0 ]; then
    ok "T-3698: rollback => previous release, no download, STORED messages kept, counted and listed"
else bad "T-3698 rollback" "rc=$rc: $x"; fi

# E-81.5 control: a drain without the count compare (and one with a mismatch) is refused.
for mode in nocount mismatch; do
    n0=$(wc -l < "$W1R/restarts")
    out=$(FAKE_REL_DRAIN=$mode RUNME_REL_TAG=v9.9.2 RUNME_W1_UNITS="$U2" run); rc=$?; x=$(s4e "$out")
    case $mode in nocount) why='the drain reply has no count compare (listed/kept missing)' ;; mismatch) why='3 listed, 2 kept intact, 1 unreadable' ;; esac
    if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  refused: u-main drain: $why. Nothing switched" \
       && [ "$(readlink "$REL/current")" = v9.9.1 ] && [ "$(wc -l < "$W1R/restarts")" = "$n0" ] \
       && [ "$(rel_drained)" = 0 ] && ! ls "$RST"/pending.* >/dev/null 2>&1; then
        ok "T-3698: drain $mode => refused, undrained, nothing switched or restarted (E-81.5 control)"
    else bad "T-3698 drain $mode" "rc=$rc: $x"; fi
done

# E-100 control: status `binary` not "yes" fails even with nothing to change.
out=$(FAKE_REL_STATUS=no RUNME_REL_TAG=v9.9.1 RUNME_W1_UNITS="$U2" run); rc=$?; x=$(s4e "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  u-main runs v9.9.1 but status binary verified=no'; then
    ok "T-3698: status binary not verified => FAILED, rc 1 (checked every run)"
else bad "T-3698 status no" "rc=$rc: $x"; fi

# Restart: a unit found on old code is put back on the release. Since T-3713 4b runs after 4e and leaves units to
# 4e while a release is pinned, so 4e itself restarts it onto the release and verifies it; 4b then skips it.
w1_unit u-alt 77 termlink-old
out=$(RUNME_REL_TAG=v9.9.1 RUNME_W1_UNITS="$U2" run); rc=$?; x=$(s4e "$out"); y=$(s4b "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'OK      u-alt: runs v9.9.1 (pid 177), status binary verified' \
   && ! echo "$y" | grep_all 'u-alt restarted'; then
    ok "T-3698: restart => a unit on old code goes back onto the selected release and is verified"
else bad "T-3698 restart" "rc=$rc: $x $y"; fi

# Tamper: the installed copy no longer matches checksums.txt => flagged, reinstalled, FAILED once.
printf '# modified\n' >> "$REL/v9.9.1/bin/termlink"
out=$(RUNME_REL_TAG=v9.9.1 RUNME_W1_UNITS="$U2" run); rc=$?; x=$(s4e "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FLAGGED v9.9.1 at .* does not verify: the sha256 of' \
   && echo "$x" | grep_all 'FAILED  v9.9.1 had been modified on disk; reinstalled and verified now' && rel_ok_dir v9.9.1; then
    ok "T-3698: modified release binary => flagged, reinstalled from the artifact, rc 1"
else bad "T-3698 tamper" "rc=$rc: $x"; fi
out=$(RUNME_REL_TAG=v9.9.1 RUNME_W1_UNITS="$U2" run); rc=$?
if [ "$rc" = 0 ]; then ok "T-3698: run after the reinstall is clean"; else bad "T-3698 after tamper" "rc=$rc: $(s4e "$out")"; fi

# A message lost across the move: the count compare fails, the unit stays drained (mail on the hub).
out=$(FAKE_REL_LOSE=1 RUNME_REL_TAG=v9.9.2 RUNME_W1_UNITS="$U2" run); rc=$?; x=$(s4e "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  u-main: count compare: 2 STORED kept before, 1 after on v9.9.2; left drained' \
   && [ -e "$W1R/store/u-main/receive.drained" ] && [ -e "$RST/pending.u-main" ] && echo "$x" | grep_all 'OK      u-alt: runs v9.9.2'; then
    ok "T-3698: count short after the move => FAILED, left drained with its pending record"
else bad "T-3698 lost" "rc=$rc: $x"; fi
# Release unknown to the publisher: FAILED, nothing switched.
out=$(RUNME_REL_TAG=v9.9.9 RUNME_W1_UNITS="$U2" run); rc=$?; x=$(s4e "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  release v9.9.9 did not install' && [ "$(readlink "$REL/current")" = v9.9.2 ]; then
    ok "T-3698: a release that cannot be fetched => FAILED, current unchanged"
else bad "T-3698 missing release" "rc=$rc: $x"; fi
rel_reset; rm -rf "$REL" "$RST" "$W1R"/pid.* "$W1R"/conf/* "$W1R"/kept.* "$W1R/restarts"

# ---------------------------------------------------------------------------
# T-3778 action 11a: vendored framework upgrade to v1.8.16-be.49 (scratch repos only).
# ---------------------------------------------------------------------------
s11a() { echo "$1" | sed -n '/11a\. Upgrade the vendored framework/,/11b\. Deploy/p'; }
AP="$AE/proj"
aefu_head() { git -C "$AP" rev-parse HEAD; }
aefu_untouched() {  # <head-before>: fresh project unchanged — VERSION, CLAUDE.md, HEAD, no stray files
    [ "$(cat "$AP/.agentic-framework/VERSION")" = "1.8.15+1.g${AEFU_A:0:9}" ] && [ "$(aefu_head)" = "$1" ] \
    && grep -qx 'project rule' "$AP/CLAUDE.md" && [ ! -e "$AP/.agentic-framework/lib/new-upstream.py" ] \
    && [ ! -e "$AP/.agentic-framework/lib/half-written.py" ] && [ -z "$(git -C "$AP" status --porcelain)" ]
}

out=$(run); rc=$?; x=$(s11a "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all "skip    vendored framework 1.8.15+2.g${AEFU_B:0:9} is at or past v1.8.16-be.49, merges in place, HOST 0.0.0.0, Watchtower answers"; then
    ok "T-3778: at be.49, merged, pushed, HOST set, Watchtower answering => skip"
else bad "T-3778 done skip" "rc=$rc: $x"; fi

aefu_state fresh; h0=$(aefu_head)
out=$(run --dry-run); rc=$?; x=$(s11a "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all "\[DRY\]   would upgrade 1.8.15+1.g${AEFU_A:0:9} -> v1.8.16-be.49 (${AEFU_B:0:9}, 1 commits)" \
   && aefu_untouched "$h0" && [ -z "$(ls "$AE/work")" ]; then
    ok "T-3778: --dry-run => says what it would do, clones and changes nothing"
else bad "T-3778 dry-run" "rc=$rc: $x"; fi

out=$(run); rc=$?; x=$(s11a "$out")
park="$AP/.context/working/vendor-upstream-v1816-be49/scripts/tool.sh.upstream"
if [ "$rc" = 0 ] && echo "$x" | grep_all "OK      upgraded to 1.8.15+2.g${AEFU_B:0:9}; CLAUDE.md project part and 1 preserved files byte-identical; 1 merged files installed" \
   && echo "$x" | grep_all 'OK      HOST 0.0.0.0 set in .framework.yaml' && echo "$x" | grep_all 'OK      pushed to origin' \
   && echo "$x" | grep_all 'OK      Watchtower restarted and answering at http://fixture.invalid:3003' \
   && echo "$x" | grep_all 'OK      fw doctor: no new FAIL' \
   && cmp -s "$AP/.agentic-framework/lib/keep.sh" "$AE/merges/lib/keep.sh.merged" && grep -qx 'HOST: 0.0.0.0' "$AP/.framework.yaml" \
   && git -C "$AP" log -1 --format=%s | grep_all '^T-3778: fw upgrade -> v1.8.16-be.49' \
   && [ "$(git -C "$AE/origin.git" rev-parse main)" = "$(aefu_head)" ] && [ -f "$park" ] && [ ! -e "$AP/scripts/tool.sh.upstream" ] \
   && git -C "$AP" ls-files --error-unmatch .agentic-framework/lib/new-upstream.py >/dev/null 2>&1 && [ -z "$(git -C "$AP" status --porcelain)" ]; then
    ok "T-3778: upgrade => at be.49, merge installed, HOST set, committed T-3778, pushed, .upstream parked, Watchtower answers, doctor clean"
else bad "T-3778 upgrade" "rc=$rc: $x"; fi

h1=$(aefu_head); out=$(run); rc=$?; x=$(s11a "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'skip    vendored framework' && [ "$(aefu_head)" = "$h1" ]; then
    ok "T-3778: second run skips (idempotent: no clone, no commit)"
else bad "T-3778 idempotent" "rc=$rc: $x"; fi

rm -f "$AE/wtup"; out=$(run); rc=$?; x=$(s11a "$out")
if [ "$rc" = 0 ] && echo "$x" | grep_all 'OK      Watchtower restarted and answering' && [ -e "$AE/wtup" ]; then
    ok "T-3778: Watchtower down after the upgrade => restarted and verified on the LAN URL"
else bad "T-3778 wt repair" "rc=$rc: $x"; fi

rm -f "$AE/wtup"; out=$(FAKE_AEFU_WT_DEAD=1 run); rc=$?; x=$(s11a "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  Watchtower restarted but http://fixture.invalid:3003 does not answer'; then
    ok "T-3778: Watchtower not answering after a restart => FAILED, rc 1 (control)"
else bad "T-3778 wt dead" "rc=$rc: $x"; fi
: > "$AE/wtup"

sed -i '/^HOST:/d' "$AP/.framework.yaml"; out=$(FAKE_AEFU_NOHOST=1 run); rc=$?; x=$(s11a "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  fw config set HOST 0.0.0.0 ran but .framework.yaml has no 'HOST: 0.0.0.0'"; then
    ok "T-3778: HOST not written => FAILED, rc 1 (control)"
else bad "T-3778 nohost" "rc=$rc: $x"; fi

# Each control on a fresh project: refused or rolled back, rc 1, the project left as it was.
for c in clobber oldver keep uprc doctor; do
    aefu_state fresh; h0=$(aefu_head)
    case $c in
        clobber) out=$(FAKE_AEFU_CLOBBER=1 run); rc=$?; why="CLAUDE.md above '## Core Principle' changed (T-2015)" ;;
        oldver)  out=$(FAKE_AEFU_OLDVER=1 run); rc=$?; why="after the upgrade VERSION reads '1.8.15+1.g${AEFU_A:0:9}', not v1.8.16-be.49 or later" ;;
        keep)    out=$(FAKE_AEFU_TOUCH_KEEP=1 run); rc=$?; why="preserved lib/keep.sh was not kept byte-identical (T-4870)" ;;
        uprc)    out=$(FAKE_AEFU_UP_RC=3 run); rc=$?; why="fw upgrade exited 3" ;;
        doctor)  out=$(FAKE_AEFU_DOCTOR_FAIL=1 run); rc=$?; why="fw doctor has FAIL lines it did not have before the upgrade" ;;
    esac
    x=$(s11a "$out")
    if [ "$c" = doctor ]; then
        if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  $why" && echo "$x" | grep_all 'FAIL  something new' \
           && git -C "$AP" log -1 --format=%s | grep_all '^T-3778: fw upgrade'; then
            ok "T-3778: a new fw doctor FAIL after the upgrade => FAILED and named, rc 1 (control)"
        else bad "T-3778 doctor" "rc=$rc: $x"; fi
    elif [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  $why" && echo "$x" | grep_all 'rolled back to HEAD' && aefu_untouched "$h0"; then
        ok "T-3778: $c => FAILED, every changed path rolled back, rc 1 (control)"
    else bad "T-3778 $c" "rc=$rc: $x"; fi
done

# T-3851: the dry-run check counts only the upgrade's own paths. A dry run that writes one is refused and rolled
# back; a concurrent writer elsewhere (the cron audit of 2026-11-22 13:04Z) neither refuses nor gets committed.
aefu_state fresh; h0=$(aefu_head); out=$(FAKE_AEFU_DRY_WRITE=inside run); rc=$?; x=$(s11a "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  fw upgrade --dry-run exited 0 or changed files' \
   && [ ! -e "$AP/.agentic-framework/lib/dry-leak.py" ] && aefu_untouched "$h0"; then
    ok "T-3851: a dry run that writes an upgrade path => refused, rolled back, rc 1 (control)"
else bad "T-3851 dry inside" "rc=$rc: $x"; fi
aefu_state fresh; out=$(FAKE_AEFU_DRY_WRITE=outside run); rc=$?; x=$(s11a "$out")
if echo "$x" | grep_all 'OK      upgraded to' && [ -e "$AP/.context/audits/concurrent.yaml" ] \
   && ! git -C "$AP" log -1 --name-only --format= | grep_all 'concurrent.yaml'; then
    ok "T-3851: a concurrent write outside the upgrade's paths during the dry run => upgraded, the write left uncommitted"
else bad "T-3851 dry outside" "rc=$rc: $x"; fi
rm -f "$AP/.context/audits/concurrent.yaml"

for c in div side dirty stale notag; do
    aefu_state fresh; h0=$(aefu_head); envs=()
    case $c in
        div)   envs=(FAKE_AEFU_DIV_DIRTY=1); why="check-vendor-divergence.sh is not clean" ;;
        side)  aefu_state fresh "$AEFU_S"; h0=$(aefu_head); why="vendored commit ${AEFU_S:0:9} is not an ancestor of v1.8.16-be.49" ;;
        dirty) echo "local edit" >> "$AP/.agentic-framework/lib/keep.sh"; why="uncommitted changes under .agentic-framework" ;;
        stale) echo "another local fix" >> "$AP/.agentic-framework/lib/keep.sh"; aefu_g -C "$AP" commit -qam "T-1: later fix"; h0=$(aefu_head)
               why="vendored lib/keep.sh is not the copy the stored merge was made from (re-merge needed)" ;;
        notag) git -C "$AE/src" tag -d v1.8.16-be.49 >/dev/null; why="v1.8.16-be.49 is not in $AE/src" ;;
    esac
    out=$(env "${envs[@]}" RUNME_CRON_DIR="$TMP/cron" bash "$RUNME" 2>&1); rc=$?; x=$(s11a "$out")
    [ "$c" = notag ] && git -C "$AE/src" tag v1.8.16-be.49 "$AEFU_B"
    if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  .*$why" && [ "$(aefu_head)" = "$h0" ] && [ -z "$(ls "$AE/work")" ] \
       && [ ! -e "$AP/.agentic-framework/lib/new-upstream.py" ]; then
        ok "T-3778: $c => refused before changing anything, rc 1 (control)"
    else bad "T-3778 refuse $c" "rc=$rc: $x"; fi
done
aefu_state done

# ---------------------------------------------------------------------------
# T-3812 action 30 — operator widening under ruling T-3800 (AEF T-5180).
# ---------------------------------------------------------------------------
s30() { echo "$1" | sed -n '/^.*30\. Widen act-in-the-world/,/^.*Verification/p'; }
seed30() { : > "$FAKE_WIDEN_STATE"; : > "$FAKE_WIDEN_LOG"; }
seed30; out=$(CLAUDECODE= run --dry-run); x=$(s30 "$out")
if echo "$x" | grep_all '\[DRY\]   would record: delegation widen --class act-in-the-world --ruling T-3800 --tasks T-1632,T-2258,T-3685 --expires 2027-02-15' && [ ! -s "$FAKE_WIDEN_LOG" ]; then
    ok "30: --dry-run names the widening and records nothing"
else bad "30 dry-run" "$x"; fi
seed30; printf 'print("old")\n' > "$TMP/old_hat.py"
out=$(CLAUDECODE= RUNME_WIDEN_PY="$TMP/old_hat.py" run); rc=$?; x=$(s30 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  the vendored framework has no 'delegation widen' (AEF T-5180, be.54): action 11a must land first" && [ ! -s "$FAKE_WIDEN_LOG" ]; then
    ok "30: before be.54 is vendored => FAILED, nothing written"
else bad "30 pre-be.54" "rc=$rc: $x"; fi
seed30; out=$(CLAUDECODE=1 AI_AGENT= run); rc=$?; x=$(s30 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  this shell is an agent's: a widening is your own ruling" && [ ! -s "$FAKE_WIDEN_LOG" ]; then
    ok "30: under CLAUDECODE=1 => FAILED with the run-it-yourself line; widen never called"
else bad "30 agent shell" "rc=$rc: $x"; fi
seed30; out=$(CLAUDECODE= AI_AGENT=x run); rc=$?; x=$(s30 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  this shell is an agent's" && [ ! -s "$FAKE_WIDEN_LOG" ]; then
    ok "30: under AI_AGENT => FAILED as well (the second agent marker AEF checks)"
else bad "30 AI_AGENT" "rc=$rc: $x"; fi
seed30; out=$(CLAUDECODE= AI_AGENT= FAKE_WIDEN_MODE=refuse run); rc=$?; x=$(s30 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  delegation widen refused: ValueError: --expires must be"; then
    ok "30: a refused widen => FAILED with the refusal"
else bad "30 refused" "rc=$rc: $x"; fi
seed30; out=$(CLAUDECODE= AI_AGENT= FAKE_WIDEN_MODE=noop run); rc=$?; x=$(s30 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  delegation widen exited 0 but 'delegation list' shows no active T-3800 widening"; then
    ok "30: widen exits 0 but nothing is listed => FAILED (verified on disk)"
else bad "30 noop" "rc=$rc: $x"; fi
seed30; out=$(CLAUDECODE= AI_AGENT= run); rc=$?; x=$(s30 "$out")
w="$(head -1 "$FAKE_WIDEN_LOG")"
if echo "$x" | grep_all "OK      widening recorded and listed active: act-in-the-world for T-1632,T-2258,T-3685, ruling T-3800, expires 2027-02-15" \
   && [ "$(wc -l < "$FAKE_WIDEN_LOG")" = 1 ] && [[ "$w" == *$'\x1f'--tasks$'\x1f'T-1632,T-2258,T-3685$'\x1f'* ]] \
   && [[ "$w" == *"Yes, you may close the task yourself."* ]] && [[ "$w" != *i-am-human* ]]; then
    ok "30: records one widening with the verbatim ruling and the three tasks; no --i-am-human"
else bad "30 widen" "rc=$rc: $x / $w"; fi
out=$(CLAUDECODE= AI_AGENT= run); x=$(s30 "$out")
if echo "$x" | grep_all "skip    an active widening for T-1632,T-2258,T-3685 under ruling T-3800 is already recorded" && [ "$(wc -l < "$FAKE_WIDEN_LOG")" = 1 ]; then
    ok "30: second run skips, widen not called again (idempotent)"
else bad "30 idempotent" "$x"; fi
python3 - "$RUNME" <<'EOP' && ok "30: the pattern matches exactly the three open criterion titles" || bad "30 pattern" "see python"
import re, sys
src = open(sys.argv[1]).read()
pat = re.search(r'^WIDEN_PATTERN="(.*)"$', src, re.M).group(1).replace('\\\\', '\\')
titles = ["[REVIEW] On next .122 deploy (after T-1166 bake clears), `hub.capabilities` returns `control_plane_version: 3` alongside `protocol_version: 1`.",
          "[REVIEW] Fixed binary deployed to the `.107` hub and the live repro no longer hangs (OPERATOR step — the `.107` hub is a live shared host; not agent-actionable).",
          "[RUBBER-STAMP] Create testdev's token at the terminal"]
controls = ["[REVIEW] Fixed binary deployed to the `.122` hub", "Create a token", "control_plane_version: 2"]
sys.exit(0 if all(re.search(pat, t) for t in titles) and not any(re.search(pat, c) for c in controls) else 1)
EOP
echo active > "$FAKE_WIDEN_STATE"

# ---------------------------------------------------------------------------
# T-3806 action 31 — switch on per-project tmux servers.
# ---------------------------------------------------------------------------
s31() { echo "$1" | sed -n '/^.*31\. Per-project tmux servers/,/^.*Verification/p'; }
SW="$RUNME_TMUXPP_FILE"
rm -rf "$TMP/etc-termlink"; out=$(run --dry-run); x=$(s31 "$out")
if echo "$x" | grep_all "\[DRY\]   would create $SW (empty, 0644)" && [ ! -e "$SW" ]; then
    ok "31: --dry-run names the switch file and creates nothing"
else bad "31 dry-run" "$x"; fi
out=$(run); rc=$?; x=$(s31 "$out")
if echo "$x" | grep_all "OK      per-project tmux servers switched on: $SW created" && [ -f "$SW" ] && [ "$(stat -c %a "$SW")" = 644 ] && [ ! -s "$SW" ]; then
    ok "31: creates the empty mode-644 switch file and verifies it on disk"
else bad "31 create" "rc=$rc: $x"; fi
out=$(run); x=$(s31 "$out")
if echo "$x" | grep_all "skip    per-project tmux servers already on ($SW present)"; then
    ok "31: second run skips (idempotent)"
else bad "31 idempotent" "$x"; fi
rm -f "$SW"; mkdir -p "$SW"; out=$(run); rc=$?; x=$(s31 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  $SW exists but is not a regular file; nothing changed" && [ -d "$SW" ]; then
    ok "31: a directory in the switch's place => FAILED, left alone"
else bad "31 not-a-file" "rc=$rc: $x"; fi
rmdir "$SW"; : > "$SW"
# T-3816: declared state off removes the file; a later run never re-creates it.
out=$(RUNME_TMUXPP_STATE=off run --dry-run); x=$(s31 "$out")
if echo "$x" | grep_all "\[DRY\]   would remove $SW" && [ -f "$SW" ]; then
    ok "31 off: --dry-run names the removal and removes nothing"
else bad "31 off dry-run" "$x"; fi
out=$(RUNME_TMUXPP_STATE=off run); rc=$?; x=$(s31 "$out")
if echo "$x" | grep_all "OK      per-project tmux servers switched off: $SW removed" && [ ! -e "$SW" ]; then
    ok "31 off: removes the switch file and verifies it is gone"
else bad "31 off" "rc=$rc: $x"; fi
out=$(RUNME_TMUXPP_STATE=off run); x=$(s31 "$out")
if echo "$x" | grep_all "skip    per-project tmux servers already off ($SW absent)" && [ ! -e "$SW" ]; then
    ok "31 off: second run skips and does not re-create the file (idempotent)"
else bad "31 off idempotent" "$x"; fi
out=$(RUNME_TMUXPP_STATE=maybe run); rc=$?; x=$(s31 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  TMUXPP_STATE must be on or off, not 'maybe'" && [ ! -e "$SW" ]; then
    ok "31: an unknown declared state => FAILED, nothing changed"
else bad "31 bad state" "rc=$rc: $x"; fi
: > "$SW"

# ---------------------------------------------------------------------------
# T-3814 action 32 — accept the restatements the operator ruled on.
# ---------------------------------------------------------------------------
s32() { echo "$1" | sed -n '/^.*32\. Accept the reviewer restatements/,/^.*Verification/p'; }
rs_seed; out=$(CLAUDECODE= AI_AGENT= run --dry-run); x=$(s32 "$out")
if echo "$x" | grep_all '\[DRY\]   would accept restatement V-20261117-f742f766 for T-2258' && [ ! -s "$RS/calls" ]; then
    ok "32: --dry-run names the restatement and calls nothing"
else bad "32 dry-run" "$x"; fi
rs_seed; out=$(CLAUDECODE=1 AI_AGENT= run); rc=$?; x=$(s32 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  T-2258: accepting a restatement is your act and this shell is an agent's" && [ ! -s "$RS/calls" ]; then
    ok "32: under an agent shell => FAILED, --i-am-human never passed"
else bad "32 agent shell" "rc=$rc: $x"; fi
rs_seed; out=$(CLAUDECODE= AI_AGENT= FAKE_RS_MODE=refuse run); rc=$?; x=$(s32 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  T-2258: restatement accept V-20261117-f742f766 refused: REFUSED: the restatement is 432 characters'; then
    ok "32: a refused accept => FAILED with the refusal"
else bad "32 refused" "rc=$rc: $x"; fi
rs_seed; out=$(CLAUDECODE= AI_AGENT= FAKE_RS_MODE=noop run); rc=$?; x=$(s32 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  T-2258: accept V-20261117-f742f766 exited 0 but the task file has no \*\*Restated:\*\* line'; then
    ok "32: accept exits 0 but nothing written => FAILED (verified on disk)"
else bad "32 noop" "rc=$rc: $x"; fi
rs_seed; out=$(CLAUDECODE= AI_AGENT= run); rc=$?; x=$(s32 "$out")
if echo "$x" | grep_all 'OK      T-2258: restatement V-20261117-f742f766 accepted' && grep -q -- '--text \[REVIEW\] Fixed binary deployed' "$RS/calls" && grep -q -- '--i-am-human' "$RS/calls"; then
    ok "32: accepts with the recorded wording and verifies the Restated line"
else bad "32 accept" "rc=$rc: $x / $(cat "$RS/calls")"; fi
out=$(CLAUDECODE= AI_AGENT= run); x=$(s32 "$out")
if echo "$x" | grep_all 'skip    T-2258: restatement V-20261117-f742f766 already accepted' && [ "$(wc -l < "$RS/calls")" = 1 ]; then
    ok "32: second run skips (idempotent)"
else bad "32 idempotent" "$x"; fi
rs_seed done

# ---------------------------------------------------------------------------
# T-1799 action 44 — delete the leftover refs/replace refs (local only), verified by count.
# ---------------------------------------------------------------------------
s44() { echo "$1" | sed -n '/^.*44\. Delete the leftover refs\/replace refs/,/^.*Verification/p'; }
rr_n() { git -C "$RR" for-each-ref refs/replace | wc -l | tr -d ' '; }
rr_seed 3; out=$(run --dry-run); x=$(s44 "$out")
if echo "$x" | grep_all '\[DRY\]   would delete 3 refs/replace refs' && [ "$(rr_n)" = 3 ]; then
    ok "44: --dry-run names the count and deletes nothing"
else bad "44 dry-run" "$x / n=$(rr_n)"; fi
rr_seed 3; out=$(run); x=$(s44 "$out")
if echo "$x" | grep_all 'OK      deleted 3 refs/replace refs' && [ "$(rr_n)" = 0 ] && git -C "$RR" rev-parse -q --verify HEAD >/dev/null; then
    ok "44: deletes every refs/replace ref, verifies 0 left, HEAD untouched"
else bad "44 delete" "$x / n=$(rr_n)"; fi
out=$(run); x=$(s44 "$out")
if echo "$x" | grep_all 'skip    no refs/replace refs left'; then
    ok "44: second run skips (idempotent)"
else bad "44 idempotent" "$x"; fi
out=$(RUNME_REPLACE_REPO="$TMP/not-a-repo-44" run); rc=$?; x=$(s44 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  .*not-a-repo-44 is not a git repository'; then
    ok "44: a missing repository is FAILED (could not look), never skip"
else bad "44 not a repo" "rc=$rc: $x"; fi
rr_seed 0

# ---------------------------------------------------------------------------
# T-4074 action 2 — an approved close may name ONE other allow-listed bypass (third field).
# ---------------------------------------------------------------------------
FWC="$TMP/fw-calls-2"
printf -- '---\nid: T-9799\nstatus: started-work\n---\n' > "$TMP/tasks/active/T-9799-fixture.md"
: > "$FWC"; out=$(FAKE_FW_CALLS="$FWC" RUNME_TEST_CLOSES="T-9799|fixture ruling|--skip-self-deferral" run)
if echo "$out" | grep_all "OK      closed and verified: T-9799" && grep -q -- 'T-9799 --status work-completed --skip-self-deferral --reason fixture ruling' "$FWC" \
   && ! grep -q -- '--skip-acceptance-criteria' "$FWC"; then
    ok "2: a third field passes exactly that bypass (and not the default) and the close is verified"
else bad "2 named bypass" "$out / $(cat "$FWC")"; fi
printf -- '---\nid: T-9798\nstatus: started-work\n---\n' > "$TMP/tasks/active/T-9798-fixture.md"
: > "$FWC"; out=$(FAKE_FW_CALLS="$FWC" RUNME_TEST_CLOSES="T-9798|fixture ruling|--force" run); rc=$?
if [ "$rc" = 1 ] && echo "$out" | grep_all "FAILED  T-9798: bypass '--force' is not on action 2's allow-list" && ! grep -q 'T-9798' "$FWC" \
   && [ -e "$TMP/tasks/active/T-9798-fixture.md" ]; then
    ok "2: a bypass off the allow-list is FAILED and nothing is run"
else bad "2 allow-list" "rc=$rc: $out / $(cat "$FWC")"; fi
rm -f "$TMP/tasks/active/T-9798-fixture.md"
# T-4074 decision 13 (T-1420): the third field may list several allow-listed bypasses.
printf -- '---\nid: T-9797\nstatus: started-work\nowner: human\n---\n' > "$TMP/tasks/active/T-9797-fixture.md"
: > "$FWC"; out=$(FAKE_FW_CALLS="$FWC" RUNME_TEST_CLOSES="T-9797|fixture ruling|--skip-acceptance-criteria --skip-sovereignty" run)
if echo "$out" | grep_all "OK      closed and verified: T-9797" \
   && grep -q -- 'T-9797 --status work-completed --skip-acceptance-criteria --skip-sovereignty --reason fixture ruling' "$FWC"; then
    ok "2: two allow-listed bypasses on one row are both passed, as separate arguments"
else bad "2 two bypasses" "$out / $(cat "$FWC")"; fi
printf -- '---\nid: T-9796\nstatus: started-work\n---\n' > "$TMP/tasks/active/T-9796-fixture.md"
: > "$FWC"; out=$(FAKE_FW_CALLS="$FWC" RUNME_TEST_CLOSES="T-9796|fixture ruling|--skip-sovereignty --force" run); rc=$?
if [ "$rc" = 1 ] && echo "$out" | grep_all "FAILED  T-9796: bypass '--force' is not on action 2's allow-list" && ! grep -q 'T-9796' "$FWC" \
   && [ -e "$TMP/tasks/active/T-9796-fixture.md" ]; then
    ok "2: one bypass off the allow-list in a list FAILs the row and nothing is run"
else bad "2 list allow-list" "rc=$rc: $out / $(cat "$FWC")"; fi
rm -f "$TMP/tasks/active/T-9796-fixture.md"
# T-4074 (T-1420, T-1885): partial-complete is a correct landing (OK), and a re-run skips it.
printf -- '---\nid: T-9795\nstatus: started-work\nowner: human\n---\n' > "$TMP/tasks/active/T-9795-fixture.md"
: > "$FWC"; out=$(FAKE_PARTIAL=1 FAKE_FW_CALLS="$FWC" RUNME_TEST_CLOSES="T-9795|fixture ruling|--skip-acceptance-criteria --skip-sovereignty" run); rc=$?
if [ "$rc" = 0 ] && echo "$out" | grep_all "OK      work-completed, partial-complete (Human ACs stay the operator's): T-9795" \
   && grep -q '^status: work-completed' "$TMP/tasks/active/T-9795-fixture.md"; then
    ok "2: a partial-complete landing (work-completed, kept in active/) is OK, not FAILED"
else bad "2 partial-complete" "rc=$rc: $out / $(cat "$FWC")"; fi
: > "$FWC"; out=$(FAKE_PARTIAL=1 FAKE_FW_CALLS="$FWC" RUNME_TEST_CLOSES="T-9795|fixture ruling|--skip-acceptance-criteria --skip-sovereignty" run); rc=$?
if [ "$rc" = 0 ] && echo "$out" | grep_all "skip    already work-completed (partial-complete, Human ACs the operator's): T-9795" && ! grep -q 'T-9795' "$FWC"; then
    ok "2: a re-run skips a partial-complete task and calls fw for nothing"
else bad "2 partial-complete re-run" "rc=$rc: $out / $(cat "$FWC")"; fi
rm -f "$TMP/tasks/active/T-9795-fixture.md"
# T-2940 R2 (T-1419): --finalize-partial closes a partial-complete task; runme's token never reaches fw.
printf -- '---\nid: T-9793\nstatus: work-completed\nowner: human\n---\n' > "$TMP/tasks/active/T-9793-fixture.md"
out=$(RUNME_TEST_CLOSES="T-9793|fixture ruling|--skip-acceptance-criteria --finalize-partial" run --dry-run)
if echo "$out" | grep_all '\[DRY\]   would close T-9793' && [ -e "$TMP/tasks/active/T-9793-fixture.md" ]; then
    ok "2: --finalize-partial on a partial-complete task: --dry-run names the close, touches nothing"
else bad "2 finalize dry-run" "$out"; fi
: > "$FWC"; out=$(FAKE_PARTIAL=1 FAKE_FW_CALLS="$FWC" RUNME_TEST_CLOSES="T-9793|fixture ruling|--skip-acceptance-criteria --finalize-partial" run); rc=$?
if [ "$rc" = 1 ] && echo "$out" | grep_all 'FAILED  T-9793: --finalize-partial was ruled but the task is not in completed/'; then
    ok "2: --finalize-partial that fw leaves in active/ => FAILED, not a partial OK"
else bad "2 finalize stays partial" "rc=$rc: $out"; fi
: > "$FWC"; out=$(FAKE_FW_CALLS="$FWC" RUNME_TEST_CLOSES="T-9793|fixture ruling|--skip-acceptance-criteria --finalize-partial" run); rc=$?
if [ "$rc" = 0 ] && echo "$out" | grep_all 'OK      closed and verified: T-9793' && [ -e "$TMP/tasks/completed/T-9793-fixture.md" ] \
   && grep -q -- '--skip-acceptance-criteria' "$FWC" && ! grep -q -- '--finalize-partial' "$FWC"; then
    ok "2: --finalize-partial re-runs the close, archives it, and never passes its token to fw"
else bad "2 finalize" "rc=$rc: $out / $(cat "$FWC")"; fi
rm -f "$TMP/tasks/completed/T-9793-fixture.md"
printf -- '---\nid: T-9792\nstatus: work-completed\nowner: human\n---\n' > "$TMP/tasks/active/T-9792-fixture.md"
: > "$FWC"; out=$(FAKE_FW_CALLS="$FWC" RUNME_TEST_CLOSES="T-9792|fixture ruling|--skip-sovereignty --finalize-partial" run); rc=$?
if [ "$rc" = 1 ] && echo "$out" | grep_all 'FAILED  T-9792: --finalize-partial needs --skip-acceptance-criteria' && ! grep -q 'T-9792' "$FWC"; then
    ok "2: --finalize-partial without --skip-acceptance-criteria => FAILED, fw not called"
else bad "2 finalize needs skip-ac" "rc=$rc: $out / $(cat "$FWC")"; fi
rm -f "$TMP/tasks/active/T-9792-fixture.md"
# Control: a fake that claims success and changes nothing is still FAILED.
printf -- '---\nid: T-9794\nstatus: started-work\n---\n' > "$TMP/tasks/active/T-9794-fixture.md"
out=$(RUNME_FW="$TMP/noop-fw" RUNME_TEST_CLOSES="T-9794|fixture ruling" run); rc=$?
if [ "$rc" = 1 ] && echo "$out" | grep_all "FAILED  T-9794 did not land in completed/ as work-completed"; then
    ok "2: a started-work task that fw left unchanged is still FAILED (control)"
else bad "2 partial control" "rc=$rc: $out"; fi
rm -f "$TMP/tasks/active/T-9794-fixture.md"

# ---------------------------------------------------------------------------
# T-4074 action 45 — one-use MCP egress approvals the operator ruled on.
# ---------------------------------------------------------------------------
s45() { echo "$1" | sed -n '/^.*45\. One-use MCP egress approvals/,/^.*Verification/p'; }
EGROW="mcp__fake_tool|10.0.0.1:9100|fixture ruling X"
: > "$EG/state"; out=$(RUNME_EGRESS_ROWS="$EGROW" run --dry-run); x=$(s45 "$out")
if echo "$x" | grep_all '\[DRY\]   would approve ONE use of mcp__fake_tool for 10.0.0.1:9100' && [ ! -s "$EG/state" ]; then
    ok "45: --dry-run names the approval and records nothing"
else bad "45 dry-run" "$x"; fi
: > "$EG/state"; out=$(CLAUDECODE=1 RUNME_EGRESS_ROWS="$EGROW" run); rc=$?; x=$(s45 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  mcp__fake_tool for 10.0.0.1:9100: an egress approval is your act" && [ ! -s "$EG/state" ]; then
    ok "45: under an agent shell => FAILED, nothing approved"
else bad "45 agent shell" "rc=$rc: $x"; fi
: > "$EG/state"; out=$(CLAUDECODE= AI_AGENT= FAKE_EG_MODE=noop RUNME_EGRESS_ROWS="$EGROW" run); rc=$?; x=$(s45 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  mcp__fake_tool for 10.0.0.1:9100: approve exited 0 but fw egress list shows no open approval'; then
    ok "45: approve exits 0 but nothing recorded => FAILED (verified from the list)"
else bad "45 noop" "rc=$rc: $x"; fi
: > "$EG/state"; out=$(CLAUDECODE= AI_AGENT= RUNME_EGRESS_ROWS="$EGROW" run); x=$(s45 "$out")
if echo "$x" | grep_all 'OK      ONE use of mcp__fake_tool approved for 10.0.0.1:9100' && grep -q -- 'open      mcp__fake_tool  target=10.0.0.1:9100 ' "$EG/state"; then
    ok "45: approves ONE use bound to the target and verifies it open"
else bad "45 approve" "$x / $(cat "$EG/state")"; fi
out=$(CLAUDECODE= AI_AGENT= RUNME_EGRESS_ROWS="$EGROW" run); x=$(s45 "$out")
if echo "$x" | grep_all 'skip    mcp__fake_tool for 10.0.0.1:9100: an open approval is already recorded' && [ "$(wc -l < "$EG/state")" = 1 ]; then
    ok "45: an open approval is a skip (no second approval)"
else bad "45 idempotent open" "$x"; fi
sed -i 's/  open      /  used      /' "$EG/state"; out=$(CLAUDECODE= AI_AGENT= RUNME_EGRESS_ROWS="$EGROW" run); x=$(s45 "$out")
if echo "$x" | grep_all 'skip    mcp__fake_tool for 10.0.0.1:9100: approved and already used' && [ "$(wc -l < "$EG/state")" = 1 ]; then
    ok "45: a spent approval under the same ruling is a skip (never re-opened)"
else bad "45 idempotent used" "$x / $(cat "$EG/state")"; fi
: > "$EG/state"

# ---------------------------------------------------------------------------
# T-4074 action 47 — record Human ticks the operator ruled are his (human_ac_ticks.py ack).
# ---------------------------------------------------------------------------
s47() { echo "$1" | sed -n '/^.*47\. Record Human ticks/,/^.*Verification/p'; }
AKROW="T-9747|1|fixture ruling Y"
: > "$AK/ledger.jsonl"; out=$(RUNME_ACK_ROWS="$AKROW" run --dry-run); x=$(s47 "$out")
if echo "$x" | grep_all '\[DRY\]   would record T-9747 Human AC 1 as your tick' && [ ! -s "$AK/ledger.jsonl" ]; then
    ok "47: --dry-run names the ack and records nothing"
else bad "47 dry-run" "$x"; fi
: > "$AK/ledger.jsonl"; out=$(CLAUDECODE=1 RUNME_ACK_ROWS="$AKROW" run); rc=$?; x=$(s47 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  T-9747 Human AC 1: recording a Human tick is your act" && [ ! -s "$AK/ledger.jsonl" ]; then
    ok "47: under an agent shell => FAILED, nothing recorded"
else bad "47 agent shell" "rc=$rc: $x"; fi
: > "$AK/ledger.jsonl"; out=$(CLAUDECODE= AI_AGENT= FAKE_ACK_MODE=noop RUNME_ACK_ROWS="$AKROW" run); rc=$?; x=$(s47 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  T-9747 Human AC 1: ack exited 0 but the ledger has no operator-ack row'; then
    ok "47: ack exits 0 but writes no row => FAILED (verified from the ledger)"
else bad "47 noop" "rc=$rc: $x"; fi
: > "$AK/ledger.jsonl"; echo T-9747 > "$AK/still"; out=$(CLAUDECODE= AI_AGENT= RUNME_ACK_ROWS="$AKROW" run); rc=$?; x=$(s47 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  T-9747 Human AC 1: recorded, but the tick audit still names T-9747'; then
    ok "47: recorded but the audit still names the task => FAILED"
else bad "47 still named" "rc=$rc: $x"; fi
: > "$AK/ledger.jsonl"; : > "$AK/still"; out=$(CLAUDECODE= AI_AGENT= RUNME_ACK_ROWS="$AKROW" run); x=$(s47 "$out")
if echo "$x" | grep_all 'OK      T-9747 Human AC 1 recorded as your tick; the tick audit no longer names it' && grep -q '"task": "T-9747"' "$AK/ledger.jsonl"; then
    ok "47: records the ack and verifies the audit no longer names the task"
else bad "47 ack" "$x / $(cat "$AK/ledger.jsonl")"; fi
out=$(CLAUDECODE= AI_AGENT= RUNME_ACK_ROWS="$AKROW" run); x=$(s47 "$out")
if echo "$x" | grep_all 'skip    T-9747 Human AC 1: an operator-ack row is already in the ledger' && [ "$(wc -l < "$AK/ledger.jsonl")" = 1 ]; then
    ok "47: a second run skips (one row, never two)"
else bad "47 idempotent" "$x"; fi
: > "$AK/ledger.jsonl"

# ---------------------------------------------------------------------------
# T-4074 action 49 — apply the operator's recorded review-queue rulings (T-2940).
# ---------------------------------------------------------------------------
s49() { echo "$1" | sed -n '/^.*49\. Apply your recorded review-queue rulings/,/^.*Verification/p'; }
rt_seed T-9491 1; out=$(RUNME_RT_ROWS="T-9491|all|fx" run --dry-run); x=$(s49 "$out")
if echo "$x" | grep_all '\[DRY\]   would tick T-9491 Human box(es) \[all\]' && grep -q '^- \[ \] \[REVIEW\] box 1' "$TMP/tasks/active/T-9491-fixture.md"; then
    ok "49: --dry-run names the ticks and touches nothing"
else bad "49 dry-run" "$x"; fi
out=$(CLAUDECODE=1 RUNME_RT_ROWS="T-9491|all|fx" run); rc=$?; x=$(s49 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  T-9491: ticking a Human box is your act' && grep -q '^- \[ \]' "$TMP/tasks/active/T-9491-fixture.md"; then
    ok "49: under an agent shell => FAILED, nothing ticked"
else bad "49 agent shell" "rc=$rc: $x"; fi
out=$(CLAUDECODE= AI_AGENT= FAKE_WT=notoken RUNME_RT_ROWS="T-9491|all|fx" run); rc=$?; x=$(s49 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  T-9491: could not read the CSRF token'; then
    ok "49: no CSRF token on the page => FAILED"
else bad "49 notoken" "rc=$rc: $x"; fi
out=$(CLAUDECODE= AI_AGENT= FAKE_WT=refuse RUNME_RT_ROWS="T-9491|all|fx" run); rc=$?; x=$(s49 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  T-9491: Watchtower refused the tick'; then
    ok "49: Watchtower refuses the tick => FAILED"
else bad "49 refuse" "rc=$rc: $x"; fi
out=$(CLAUDECODE= AI_AGENT= FAKE_WT=noop RUNME_RT_ROWS="T-9491|all|fx" run); rc=$?; x=$(s49 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  T-9491: box 1 still unticked on disk after Watchtower answered'; then
    ok "49: Watchtower says checked but the file is unchanged => FAILED (verified on disk)"
else bad "49 noop" "rc=$rc: $x"; fi
out=$(CLAUDECODE= AI_AGENT= RUNME_RT_ROWS="T-9491|all|fx" run); x=$(s49 "$out")
if echo "$x" | grep_all 'OK      T-9491: ticked via Watchtower and closed (fx)' && grep -q '^- \[x\] \[REVIEW\] box 1' "$TMP/tasks/completed/T-9491-fixture.md"; then
    ok "49: ticks the ruled box via Watchtower, finalizes, verifies completed/"
else bad "49 tick+close" "$x"; fi
out=$(CLAUDECODE= AI_AGENT= RUNME_RT_ROWS="T-9491|all|fx" run); x=$(s49 "$out")
if echo "$x" | grep_all 'skip    T-9491 already closed'; then ok "49: a second run skips a closed task"; else bad "49 idempotent" "$x"; fi
rt_seed T-9492 3; out=$(CLAUDECODE= AI_AGENT= RUNME_RT_ROWS="T-9492|1|fx part" run); x=$(s49 "$out")
if echo "$x" | grep_all 'OK      T-9492: ruled box(es) \[1\] ticked via Watchtower; 2 Human box(es) stay yours' \
   && [ "$(grep -c '^- \[x\] \[REVIEW\]' "$TMP/tasks/active/T-9492-fixture.md")" = 1 ]; then
    ok "49: a partial ruling ticks only the named box and leaves the rest open"
else bad "49 partial" "$x"; fi
out=$(CLAUDECODE= AI_AGENT= RUNME_RT_ROWS="T-9492|1|fx part" run); x=$(s49 "$out")
if echo "$x" | grep_all 'skip    T-9492: the ruled box(es) are ticked; 2 Human box(es) stay yours' \
   && [ "$(grep -c '^- \[x\] \[REVIEW\]' "$TMP/tasks/active/T-9492-fixture.md")" = 1 ]; then
    ok "49: a re-run never toggles a ticked box back (idempotent on a partial ruling)"
else bad "49 partial idempotent" "$x"; fi
rm -f "$TMP/tasks/active/T-9492-fixture.md" "$TMP/tasks/completed/T-9491-fixture.md"

# ---------------------------------------------------------------------------
# T-2940 action 50 — hand the bug-waiting review tasks to the agent (operator ruling R1 A).
# ---------------------------------------------------------------------------
s50() { echo "$1" | sed -n '/^.*50\. Hand the seven bug-waiting review tasks/,/^.*Verification/p'; }
rt_seed T-9501 1; OHF="$TMP/tasks/active/T-9501-fixture.md"
out=$(RUNME_OH_ROWS="T-9501" run --dry-run); x=$(s50 "$out")
if echo "$x" | grep_all '\[DRY\]   would hand T-9501 to the agent' && grep -q '^owner: human' "$OHF"; then
    ok "50: --dry-run names the hand-over and touches nothing"
else bad "50 dry-run" "$x"; fi
out=$(CLAUDECODE=1 RUNME_OH_ROWS="T-9501" run); rc=$?; x=$(s50 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  T-9501: handing over a human-owned task is your act' && grep -q '^owner: human' "$OHF"; then
    ok "50: under an agent shell => FAILED, owner unchanged"
else bad "50 agent shell" "rc=$rc: $x"; fi
out=$(CLAUDECODE= AI_AGENT= FAKE_HANDBACK_REFUSE=1 RUNME_OH_ROWS="T-9501" run); rc=$?; x=$(s50 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  T-9501: owner is still not agent on disk'; then
    ok "50: fw claims success but the owner is unchanged => FAILED (verified on disk)"
else bad "50 noop" "rc=$rc: $x"; fi
out=$(CLAUDECODE= AI_AGENT= RUNME_OH_ROWS="T-9501" run); x=$(s50 "$out")
if echo "$x" | grep_all 'OK      T-9501 handed to the agent' && grep -q '^owner: agent' "$OHF"; then
    ok "50: hands the task to the agent and verifies the owner on disk"
else bad "50 hand-over" "$x"; fi
out=$(CLAUDECODE= AI_AGENT= RUNME_OH_ROWS="T-9501" run); x=$(s50 "$out")
if echo "$x" | grep_all 'skip    T-9501 already owned by the agent'; then ok "50: a second run skips"; else bad "50 idempotent" "$x"; fi
out=$(CLAUDECODE= AI_AGENT= RUNME_OH_ROWS="T-9599" run); rc=$?; x=$(s50 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  T-9599 is in neither active/ nor completed/'; then
    ok "50: an unknown task => FAILED"
else bad "50 missing" "rc=$rc: $x"; fi
rm -f "$OHF"

# ---------------------------------------------------------------------------
# T-4097 action 52 — caller check to log on the .107 hub (refuses nothing).
# ---------------------------------------------------------------------------
s52() { echo "$1" | sed -n '/^.*52\. Caller check to log on the .107 hub/,/^.*Verification/p'; }
cc_fresh() { CC="$TMP/cc-case"; rm -rf "${CC:?}"; mkdir -p "$CC"; }
cc_run() { RUNME_CC_RT="$CC" run "$@"; }
out=$(run); x=$(s52 "$out")
if echo "$x" | grep_all 'skip    caller check already logging on this hub (1 shared host key listed)'; then
    ok "52: the done state (log, host key listed, report agrees) is a skip"
else bad "52 done skip" "$x"; fi
cc_fresh; out=$(cc_run --dry-run); x=$(s52 "$out")
if echo "$x" | grep_all '\[DRY\]   would write log to .*/caller-check and 1 host key fingerprint' && [ ! -e "$CC/caller-check" ] && [ ! -e "$CC/caller-check-shared-keys" ]; then
    ok "52: --dry-run names both writes and touches nothing"
else bad "52 dry-run" "$x"; fi
cc_fresh; out=$(FAKE_CC_HUB=old cc_run --dry-run); rc=$?; x=$(s52 "$out")
if echo "$x" | grep_all '\[DRY\]   would turn the caller check to log once the hub runs the T-4097 binary' && ! echo "$x" | grep_all FAILED; then
    ok "52: --dry-run before the hub is restarted is not a failure"
else bad "52 dry-run old hub" "rc=$rc: $x"; fi
cc_fresh; out=$(FAKE_CC_HUB=old cc_run); rc=$?; x=$(s52 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  the hub does not serve hub.caller_check_report yet' && [ ! -e "$CC/caller-check" ]; then
    ok "52: a hub without the report => FAILED, nothing written"
else bad "52 old hub" "rc=$rc: $x"; fi
cc_fresh; out=$(FAKE_CC_HUB=stuck cc_run); rc=$?; x=$(s52 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  files written but the hub reports mode 'off'"; then
    ok "52: files written but the hub's report disagrees => FAILED (verified, not trusted)"
else bad "52 stuck" "rc=$rc: $x"; fi
cc_fresh; printf 'off\n' > "$CC/caller-check"; out=$(cc_run); x=$(s52 "$out")
if echo "$x" | grep_all 'OK      caller check logging on this hub (nothing is refused); 1 shared host key listed' \
   && [ "$(cat "$CC/caller-check")" = log ] && grep -qx d1993c2c3ec44c94 "$CC/caller-check-shared-keys" \
   && [ -z "$(find "$CC" -name '.caller-check-shared-keys.*' -o -name 'caller-check.tmp')" ]; then
    ok "52: off -> log, host key listed, no temp files left, report agrees"
else bad "52 happy path" "$x / $(ls -a "$CC")"; fi
out=$(cc_run); x=$(s52 "$out")
if echo "$x" | grep_all 'skip    caller check already logging'; then ok "52: a second run skips"; else bad "52 idempotent" "$x"; fi
cc_fresh; printf 'log\n' > "$CC/caller-check"; out=$(cc_run); x=$(s52 "$out")
if echo "$x" | grep_all 'OK      caller check logging' && grep -qx d1993c2c3ec44c94 "$CC/caller-check-shared-keys"; then
    ok "52: log set but the host key not listed => lists it"
else bad "52 keys missing" "$x"; fi
rm -rf "${CC:?}"

# ---------------------------------------------------------------------------
# T-4099 action 51 — restore the four subscription review seats under estate ring20 (operator RS-1 A).
# ---------------------------------------------------------------------------
s51() { echo "$1" | sed -n '/^.*51\. Restore the four subscription review seats/,/^.*Verification/p'; }
es_fresh() { ES="$TMP/es-case"; rm -rf "${ES:?}"; mkdir -p "$ES"; : > "$ES/fw.yaml"; es_kv_all "$ES"; }
es_run() { FAKE_ES_DIR="$ES" RUNME_ES_FILE="$ES/estate.yaml" RUNME_ES_FWYAML="$ES/fw.yaml" run "$@"; }
out=$(run); x=$(s51 "$out")
if echo "$x" | grep_all 'skip    estate ring20 already declares codex antigravity opencode mistral-vibe (committed, pushed'; then
    ok "51: the done state (file, ESTATE, committed, pushed, vendors) is a skip"
else bad "51 done skip" "$x"; fi
es_fresh; out=$(es_run --dry-run); x=$(s51 "$out")
if echo "$x" | grep_all '\[DRY\]   would write .*estate.yaml (codex, antigravity, opencode, mistral-vibe verbatim from be.101, estate ring20)' && [ ! -e "$ES/estate.yaml" ]; then
    ok "51: --dry-run names the write and touches nothing"
else bad "51 dry-run" "$x"; fi
es_fresh; out=$(CLAUDECODE=1 es_run); rc=$?; x=$(s51 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  declaring review backends is your act' && [ ! -e "$ES/estate.yaml" ]; then
    ok "51: under an agent shell => FAILED, nothing written"
else bad "51 agent shell" "rc=$rc: $x"; fi
es_fresh; out=$(CLAUDECODE= AI_AGENT= FAKE_ES_SRC=none es_run); rc=$?; x=$(s51 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  could not read the be.101 registry'; then
    ok "51: the be.101 registry unreadable => FAILED"
else bad "51 no source" "rc=$rc: $x"; fi
es_fresh; out=$(CLAUDECODE= AI_AGENT= FAKE_ES_SRC=partial es_run); rc=$?; x=$(s51 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  could not extract the four entries: missing in the be.101 registry: opencode' && [ ! -e "$ES/estate.yaml" ]; then
    ok "51: an entry missing from the source => FAILED, no file written"
else bad "51 partial source" "rc=$rc: $x"; fi
es_fresh; out=$(CLAUDECODE= AI_AGENT= FAKE_ES_COMMIT=noop es_run); rc=$?; x=$(s51 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  .*estate.yaml or ESTATE is not committed'; then
    ok "51: commit claims success but nothing is committed => FAILED (verified)"
else bad "51 commit noop" "rc=$rc: $x"; fi
es_fresh; grep -v '^opencode' "$ES/kv" > "$ES/kv.1"; mv "$ES/kv.1" "$ES/kv"
out=$(CLAUDECODE= AI_AGENT= es_run); rc=$?; x=$(s51 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  committed, but kind-vendors does not list'; then
    ok "51: kind-vendors still lacks a vendor after the commit => FAILED"
else bad "51 vendors" "rc=$rc: $x"; fi
es_fresh; out=$(CLAUDECODE= AI_AGENT= FAKE_ES_PUSH=fail es_run); rc=$?; x=$(s51 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  seats restored and committed, but the push to origin did not take'; then
    ok "51: push fails => FAILED"
else bad "51 push fail" "rc=$rc: $x"; fi
out=$(CLAUDECODE= AI_AGENT= es_run); x=$(s51 "$out")
if echo "$x" | grep_all 'OK      estate ring20 seats were committed; pushed to origin now' && [ -e "$ES/pushed" ]; then
    ok "51: a re-run after a failed push pushes and reports it"
else bad "51 push retry" "$x"; fi
es_fresh; out=$(CLAUDECODE= AI_AGENT= es_run); x=$(s51 "$out")
if echo "$x" | grep_all 'OK      estate ring20 declares codex, antigravity, opencode, mistral-vibe; ESTATE set, committed, pushed' \
   && python3 -c 'import sys,yaml; d=yaml.safe_load(open(sys.argv[1])); b=d["backends"]; sys.exit(0 if d["estate"]=="ring20" and [e["id"] for e in b]==["codex","antigravity","opencode","mistral-vibe"] and all(e["estate"]=="ring20" for e in b) and b[0]["name"]=="codex seat" else 1)' "$ES/estate.yaml" \
   && grep -q '^ESTATE: ring20' "$ES/fw.yaml" && [ "$(grep -c '^ESTATE' "$ES/fw.yaml")" = 1 ]; then
    ok "51: writes the four entries verbatim with estate ring20, sets ESTATE once, commits, pushes"
else bad "51 happy path" "$x / $(cat "$ES/estate.yaml" 2>&1 | head -5)"; fi
out=$(CLAUDECODE= AI_AGENT= es_run); x=$(s51 "$out")
if echo "$x" | grep_all 'skip    estate ring20 already declares'; then ok "51: a second run skips"; else bad "51 idempotent" "$x"; fi
es_fresh; touch "$ES/untracked" "$ES/committed"; out=$(CLAUDECODE= AI_AGENT= FAKE_ES_COMMIT=noop es_run); rc=$?; x=$(s51 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'or ESTATE is not committed'; then
    ok "51: an untracked file is not 'committed' even when diff against HEAD is clean"
else bad "51 untracked" "rc=$rc: $x"; fi
rm -rf "${ES:?}"

# ---------------------------------------------------------------------------
# T-4074 action 48 — remove the unlocked duplicate pickup cron (T-2870).
# ---------------------------------------------------------------------------
s48() { echo "$1" | sed -n '/^.*48\. Remove the unlocked duplicate pickup cron/,/^.*Verification/p'; }
pc_seed 1; out=$(RUNME_PC_FILE="$PC/pickup" run --dry-run); x=$(s48 "$out")
if echo "$x" | grep_all '\[DRY\]   would back up .*/pickup to .*/pickup.bak, remove it' && [ -e "$PC/pickup" ] && [ ! -e "$PC/pickup.bak" ]; then
    ok "48: --dry-run names the removal and touches nothing"
else bad "48 dry-run" "$x"; fi
pc_seed 1; out=$(CLAUDECODE=1 RUNME_PC_FILE="$PC/pickup" run); rc=$?; x=$(s48 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  removing a system cron file is your act' && [ -e "$PC/pickup" ]; then
    ok "48: under an agent shell => FAILED, the file stays"
else bad "48 agent shell" "rc=$rc: $x"; fi
pc_seed 0; out=$(CLAUDECODE= AI_AGENT= RUNME_PC_FILE="$PC/pickup" run); rc=$?; x=$(s48 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  the locked every-minute pickup line is not in' && [ -e "$PC/pickup" ] && [ ! -e "$PC/pickup.bak" ]; then
    ok "48: no locked replacement installed => FAILED and the unlocked file is kept"
else bad "48 no replacement" "rc=$rc: $x"; fi
pc_seed 1; touch "$PC/firing"; out=$(CLAUDECODE= AI_AGENT= RUNME_PC_FILE="$PC/pickup" run); rc=$?; x=$(s48 "$out"); rm -f "$PC/firing"
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  removed .*/pickup (backup .*/pickup.bak) but the lock check still fires'; then
    ok "48: removed but the lock check still fires => FAILED (verified, not trusted)"
else bad "48 still firing" "rc=$rc: $x"; fi
pc_seed 1; out=$(CLAUDECODE= AI_AGENT= RUNME_PC_FILE="$PC/pickup" run); x=$(s48 "$out")
if echo "$x" | grep_all 'OK      removed the unlocked .*/pickup (backup .*/pickup.bak); every pickup cron line is now locked' \
   && [ ! -e "$PC/pickup" ] && grep -q 'pickup process' "$PC/pickup.bak"; then
    ok "48: backs up, removes, verifies the lock check green"
else bad "48 remove" "$x"; fi
out=$(CLAUDECODE= AI_AGENT= RUNME_PC_FILE="$PC/pickup" run); x=$(s48 "$out")
if echo "$x" | grep_all 'skip    .*/pickup already removed; every pickup cron line is locked'; then
    ok "48: a second run skips"
else bad "48 idempotent" "$x"; fi

# ---------------------------------------------------------------------------
# T-4074 action 46 — the T-1415 bake metric taken in the operator's run.
# ---------------------------------------------------------------------------
s46() { echo "$1" | sed -n '/^.*46\. T-1415 bake metric/,/^.*Verification/p'; }
LO="$LG/out.json"
rm -f "$LO"; out=$(RUNME_LEGACY_OUT="$LO" run --dry-run); x=$(s46 "$out")
if echo "$x" | grep_all '\[DRY\]   would run .* fleet doctor --legacy-usage --json' && [ ! -e "$LO" ]; then
    ok "46: --dry-run names the command and records nothing"
else bad "46 dry-run" "$x"; fi
rm -f "$LO"; out=$(RUNME_LEGACY_OUT="$LO" run); x=$(s46 "$out")
if echo "$x" | grep_all 'OK      .107, .121 and .122 report total_legacy 0' && echo "$x" | grep_all 'hub     192.168.10.122:9100 h3 9.9.9 total_legacy=0 audit_present=True' \
   && grep -q '"hubs"' "$LO"; then
    ok "46: all three at 0 => OK, one line per hub in the log, raw JSON kept"
else bad "46 ok" "$x"; fi
out=$(RUNME_LEGACY_OUT="$LO" run); x=$(s46 "$out")
if echo "$x" | grep_all 'skip    legacy-usage evidence already taken'; then
    ok "46: second run skips (taken once)"
else bad "46 idempotent" "$x"; fi
rm -f "$LO"; out=$(FAKE_LEG_MODE=nonzero RUNME_LEGACY_OUT="$LO" run); rc=$?; x=$(s46 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  legacy-usage check: 192.168.10.121:9100' && [ ! -e "$LO" ]; then
    ok "46: a non-zero hub is FAILED by name and nothing is recorded"
else bad "46 nonzero" "rc=$rc: $x"; fi
rm -f "$LO"; out=$(FAKE_LEG_MODE=missing RUNME_LEGACY_OUT="$LO" run); rc=$?; x=$(s46 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  legacy-usage check: 192.168.10.122:9100' && echo "$x" | grep_all '192.168.10.122:9100 absent'; then
    ok "46: a hub absent from the output is FAILED, never OK"
else bad "46 missing" "rc=$rc: $x"; fi
rm -f "$LO"; out=$(FAKE_LEG_MODE=garbage RUNME_LEGACY_OUT="$LO" run); rc=$?; x=$(s46 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  legacy-usage check: could not parse'; then
    ok "46: unparseable output is FAILED (could not look)"
else bad "46 garbage" "rc=$rc: $x"; fi
rm -f "$LO"

# ---------------------------------------------------------------------------
# T-3703 action 33 — revoke the agent keys the operator ruled on.
# ---------------------------------------------------------------------------
s33() { echo "$1" | sed -n '/^.*33\. Revoke the agent keys/,/^.*Verification/p'; }
rv_seed() { : > "$RV/list"; : > "$RV/calls"; }
rv_seed; out=$(run); x=$(s33 "$out")
if echo "$x" | grep_all 'skip    no revocation ruled on' && ! grep -q revoke "$RV/calls"; then
    ok "33: no ruled revocation => skip, nothing called"
else bad "33 empty" "$x"; fi
rv_seed; out=$(CLAUDECODE= AI_AGENT= RUNME_REVOKE_ROWS="$RV_ROW" run --dry-run); x=$(s33 "$out")
if echo "$x" | grep_all "\[DRY\]   would revoke fx-a's key $RV_FP (drill (fixture))" && ! grep -q ' revoke ' "$RV/calls"; then
    ok "33: --dry-run names the key fingerprint and revokes nothing"
else bad "33 dry-run" "$x"; fi
rv_seed; out=$(CLAUDECODE=1 AI_AGENT= RUNME_REVOKE_ROWS="$RV_ROW" run); rc=$?; x=$(s33 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  fx-a: revoking a key is your act and this shell is an agent's" && ! grep -q ' revoke ' "$RV/calls"; then
    ok "33: under an agent shell => FAILED, nothing revoked"
else bad "33 agent shell" "rc=$rc: $x"; fi
rv_seed; out=$(CLAUDECODE= AI_AGENT= FAKE_RV_MODE=refuse RUNME_REVOKE_ROWS="$RV_ROW" run); rc=$?; x=$(s33 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  fx-a: hub refused the revocation: hub.revoke: refused: reason must be'; then
    ok "33: a refused revocation => FAILED with the hub's reason"
else bad "33 refused" "rc=$rc: $x"; fi
rv_seed; out=$(CLAUDECODE= AI_AGENT= FAKE_RV_MODE=noop RUNME_REVOKE_ROWS="$RV_ROW" run); rc=$?; x=$(s33 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  fx-a: the revoke exited 0 but the hub's signed list does not name $RV_FP"; then
    ok "33: revoke exits 0 but the list lacks the key => FAILED (verified on disk)"
else bad "33 noop" "rc=$rc: $x"; fi
rv_seed; out=$(CLAUDECODE= AI_AGENT= RUNME_REVOKE_ROWS="$RV_ROW" run); rc=$?; x=$(s33 "$out")
if echo "$x" | grep_all "OK      fx-a: key $RV_FP revoked (drill (fixture))" && grep -q -- '--reason key exposed' "$RV/calls" && grep -q -- "--public-key d75a98" "$RV/calls"; then
    ok "33: revokes with the ruled row and verifies the fingerprint on the hub's list"
else bad "33 revoke" "rc=$rc: $x / $(cat "$RV/calls")"; fi
out=$(CLAUDECODE= AI_AGENT= RUNME_REVOKE_ROWS="$RV_ROW" run); x=$(s33 "$out")
if echo "$x" | grep_all "skip    fx-a: key $RV_FP already revoked" && [ "$(grep -c ' revoke ' "$RV/calls")" = 1 ]; then
    ok "33: second run skips (idempotent)"
else bad "33 idempotent" "$x"; fi
rv_seed

# ---------------------------------------------------------------------------
# T-3822 action 34 — move aside the stray fixture key card in the live hub dir.
# ---------------------------------------------------------------------------
s34() { echo "$1" | sed -n '/^.*34\. Move aside the test-fixture key card/,/^.*4\. termlink binary/p'; }
rm -rf "$T22"; mkdir -p "$T22"; out=$(run); x=$(s34 "$out")
if echo "$x" | grep_all 'skip    no key-card store in'; then ok "34: no store => skip"; else bad "34 none" "$x"; fi
t22_seed fx-a off; out=$(run --dry-run); x=$(s34 "$out")
if echo "$x" | grep_all '\[DRY\]   would move' && [ -e "$T22/key-cards.json" ]; then ok "34: --dry-run names the move, moves nothing"; else bad "34 dry" "$x"; fi
t22_seed claude-termlink off; out=$(run); x=$(s34 "$out")
if echo "$x" | grep_all 'holds non-fixture cards: real cards, left untouched' && [ -e "$T22/key-cards.json" ]; then ok "34: real cards are never moved"; else bad "34 real" "$x"; fi
t22_seed fx-a off '{"event":"key-card-put","agent":"fx-a"}'; out=$(run); rc=$?; x=$(s34 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  the admin log records a card write' && [ -e "$T22/key-cards.json" ]; then ok "34: a logged card write => FAILED, nothing moved"; else bad "34 logged" "rc=$rc: $x"; fi
t22_seed fx-a enforce; out=$(run); rc=$?; x=$(s34 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "is not 'off': inspect by hand" && [ -e "$T22/key-cards.json" ]; then ok "34: a setting other than off => FAILED, nothing moved"; else bad "34 mode" "rc=$rc: $x"; fi
t22_seed fx-a off; out=$(run); x=$(s34 "$out")
if echo "$x" | grep_all 'OK      stray fixture card store moved to' && [ ! -e "$T22/key-cards.json" ] && [ ! -e "$T22/key-card-check" ] && [ -e "$T22/t3822-stray-test-fixtures/key-cards.json" ]; then
    ok "34: moves both files aside and verifies it on disk"
else bad "34 move" "$x"; fi
out=$(run); x=$(s34 "$out")
if echo "$x" | grep_all 'skip    no key-card store in'; then ok "34: second run skips (idempotent)"; else bad "34 idem" "$x"; fi
rm -rf "$T22"; mkdir -p "$T22"

# ---------------------------------------------------------------------------
# T-3713 actions 35/36 — W1 encryption keys, key cards, check to log.
# ---------------------------------------------------------------------------
s35() { echo "$1" | sed -n '/^.*35\. Encryption keys and key cards/,/^.*36\. Key-card check/p'; }
s36() { echo "$1" | sed -n '/^.*36\. Key-card check to log/,/^.*4b\. W1 sidecars/p'; }
P3U="termlink-sidecar@u-p31.service"
out=$(run); x=$(s35 "$out"); y=$(s36 "$out")
if echo "$x" | grep_all 'skip    no W1 units configured' && echo "$y" | grep_all 'skip    no W1 units configured'; then ok "35/36: no units => skip"; else bad "35 none" "$x / $y"; fi
p3_seed; out=$(RUNME_P31_UNITS="$P3U" run --dry-run); x=$(s35 "$out")
if echo "$x" | grep_all "\[DRY\]   would provision fx-p's encryption key" && [ ! -e "$P3/keys/fx-p.x25519.pub" ]; then ok "35: --dry-run names it, writes nothing"; else bad "35 dry" "$x"; fi
p3_seed; rm -f "$W1R/restarts"; w1_unit "$P3U" 7021 termlink-old
out=$(RUNME_P31_UNITS="$P3U" run); rc=$?; x=$(s35 "$out"); y=$(s36 "$out")
if echo "$x" | grep_all 'OK      fx-p: encryption key provisioned' && echo "$x" | grep_all "names its register; $P3U restarted" \
   && echo "$x" | grep_all 'OK      fx-p: key card published (project 010-termlink' && grep -q '"enc_key_register"' "$P3/fx-p.json" \
   && ls "$P3"/fx-p.json.bak-*-t3713 >/dev/null 2>&1 && grep -q 'x25519-pub:abcd' "$P3/card.fx-p" \
   && echo "$y" | grep_all "OK      key-card check is now 'log'" && [ "$(cat "$P3/mode")" = log ]; then
    ok "35/36: provisions, points the config at the register, restarts, verifies E-144, publishes the card, check to log"
else bad "35 full" "rc=$rc: $x / $y / $(cat "$P3/calls")"; fi
out=$(RUNME_P31_UNITS="$P3U" run); x=$(s35 "$out"); y=$(s36 "$out")
if echo "$x" | grep_all 'skip    fx-p: key pair, register in config, status match and card already in place' \
   && echo "$y" | grep_all "skip    key-card check already 'log'" && [ "$(grep -c 'key-card put' "$P3/calls")" = 1 ]; then
    ok "35/36: second run skips (idempotent; never moves the check backwards)"
else bad "35 idem" "$x / $y"; fi
# T-4074 (2026-12-26 field): testdev-canary-b's status JSON reached 134103 bytes, over the 131072-byte single
# argument limit, so p31_json (JSON passed as argv) could not start python and E-144 read "not match".
out=$(FAKE_P31_STATUS=big RUNME_P31_UNITS="$P3U" run); x=$(s35 "$out")
if echo "$x" | grep_all 'skip    fx-p: key pair, register in config, status match and card already in place'; then
    ok "35: a status JSON over 128 KiB still reads register=match (p31_json reads stdin, not argv)"
else bad "35 big status" "$x"; fi
p3_seed; w1_unit "$P3U" 7041 termlink-new
printf '{"agent":"fx-p","signing_key":"ed25519-pub:%s","encryption_key":"x25519-pub:00"}' "$(printf '99%.0s' $(seq 32))" > "$P3/card.fx-p"
out=$(RUNME_P31_UNITS="$P3U" run); rc=$?; x=$(s35 "$out"); y=$(s36 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  fx-p: the hub already holds a card with other keys' && ! grep -q 'key-card put' "$P3/calls"; then
    ok "35: a card with other keys is FAILED, never replaced"
else bad "35 other card" "rc=$rc: $x"; fi
p3_seed; w1_unit "$P3U" 7051 termlink-new
out=$(FAKE_P31_PROV=refuse RUNME_P31_UNITS="$P3U" run); rc=$?; x=$(s35 "$out"); y=$(s36 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  fx-p: enc-key provision refused: enc-key provision: register exists without the private key' \
   && echo "$y" | grep_all 'skip    cards not yet published for: fx-p (the check stays off)'; then
    ok "35/36: a refused provision is FAILED and the check stays off"
else bad "35 refuse" "rc=$rc: $x / $y"; fi
p3_seed; w1_unit "$P3U" 7031 termlink-new
out=$(FAKE_P31_STATUS=nomatch RUNME_P31_UNITS="$P3U" run); rc=$?; x=$(s35 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  fx-p: status does not read keys.encryption register=match after provisioning (E-144)' && [ ! -e "$P3/card.fx-p" ]; then
    ok "35: E-144 not met => FAILED, no card published"
else bad "35 e144" "rc=$rc: $x"; fi
# T-3936: 35 and 4b also cover every other project's sidecar that 17a has provisioned (its settings file exists).
# Field 2026-12-11 15:01Z: without a key card the hub lists the sidecar's own reads as "claimed: no key card".
P36U="termlink-sidecar@Fx-Proj--fx-p.service"; P36ROW="Fx-Proj|/nonexistent/fxproj|fx-p"   # capitals, as real project ids have
p36u_seed() { p3_seed; rm -f "$W1R/conf/u-p31.env" "$W1R/conf/termlink-sidecar@u-p31.service.env"
    printf 'AGENT=fx-p\nSIDECAR_CONFIG=%s\nSIDECAR_BIN=%s\nTERMLINK_SIDECAR_STORE=%s\nTERMLINK_MAIN_PROJECT=Fx-Proj\n' "$P3/fx-p.json" "$W1R/termlink-new" "$P3/store" > "$W1R/conf/Fx-Proj--fx-p.env"
    cp "$W1R/conf/Fx-Proj--fx-p.env" "$W1R/conf/$P36U.env"; mkdir -p "$W1R/conf/instances"; echo fx-p.w1-fixture > "$W1R/conf/instances/fx-p"; }
p3_seed; rm -f "$W1R/conf/Fx-Proj--fx-p.env"
out=$(RUNME_P36A_PROJECTS="$P36ROW" run); x=$(s35 "$out"); y=$(s4b "$out")
if echo "$x" | grep_all 'skip    no W1 units configured' && ! echo "$x$y" | grep_all 'Fx-Proj'; then ok "35/4b: a table project never provisioned contributes no unit"; else bad "35 p36a unprovisioned" "$x / $y"; fi
p36u_seed; w1_unit "$P36U" 7071 termlink-old
out=$(RUNME_P36A_PROJECTS="$P36ROW" FAKE_P36A_DONE=1 run); rc=$?; x=$(s35 "$out"); y=$(s4b "$out")
if echo "$x" | grep_all 'OK      fx-p: encryption key provisioned' && echo "$x" | grep_all "names its register; $P36U restarted" \
   && echo "$x" | grep_all 'OK      fx-p: key card published (project Fx-Proj' && grep -q 'x25519-pub:abcd' "$P3/card.fx-p" \
   && echo "$y" | grep_all "skip    $P36U already runs the installed binary" \
   && grep_all -- '--project Fx-Proj .*--instance fx-p.w1-fixture --json' "$P3/calls" && ! grep_all -- '--instance Fx-Proj' "$P3/calls"; then
    ok "35: another project's provisioned sidecar gets its encryption key and key card (project from its own settings, the sidecar's instance id, never the unit name)"
else bad "35 p36a full" "rc=$rc: $x / $y"; fi
w1_unit "$P36U" 7072 termlink-old
out=$(RUNME_P36A_PROJECTS="$P36ROW" FAKE_P36A_DONE=1 run); rc=$?; x=$(s35 "$out"); y=$(s4b "$out")
if echo "$x" | grep_all 'skip    fx-p: key pair, register in config, status match and card already in place' \
   && echo "$y" | grep_all "OK      $P36U restarted and verified: active, pid" && [ "$(grep -c 'key-card put' "$P3/calls")" = 1 ]; then
    ok "4b: another project's sidecar on older code is restarted onto the installed binary; 35 skips the second time"
else bad "4b p36a restart" "rc=$rc: $x / $y"; fi
# a preview with the key already provisioned changes nothing: no config write, no restart, no card
p36u_seed; w1_unit "$P36U" 7076 termlink-new; echo "ab$(printf 'cd%.0s' $(seq 31))" > "$P3/keys/fx-p.x25519.pub"; rm -f "$W1R/restarts"
out=$(RUNME_P36A_PROJECTS="$P36ROW" FAKE_P36A_DONE=1 run --dry-run); x=$(s35 "$out")
if echo "$x" | grep_all '\[DRY\]   would set enc_key_register' && ! grep -q 'key-card put' "$P3/calls" && ! grep -q enc_key_register "$P3/fx-p.json" && [ ! -e "$W1R/restarts" ]; then
    ok "35: --dry-run with the key present writes no config, restarts nothing, publishes no card"
else bad "35 dry with key" "$x / $(cat "$P3/calls")"; fi
python3 -c 'import json,sys; p,r=sys.argv[1:3]; v=json.load(open(p)); v["enc_key_register"]=r; open(p,"w").write(json.dumps(v))' "$P3/fx-p.json" "$P3/keys/fx-p.x25519.pub"
out=$(RUNME_P36A_PROJECTS="$P36ROW" FAKE_P36A_DONE=1 run --dry-run); x=$(s35 "$out")
if echo "$x" | grep_all "\[DRY\]   would publish fx-p's key card (project Fx-Proj, instance fx-p.w1-fixture)" && ! grep -q 'key-card put' "$P3/calls"; then
    ok "35: --dry-run with key and config in place names the card it would publish and publishes none"
else bad "35 dry card" "$x / $(cat "$P3/calls")"; fi
# field 2026-12-11 15:30Z: a sidecar restarted a moment ago does not answer status yet; 35 asks again after a restart
p36u_seed; w1_unit "$P36U" 7073 termlink-old
out=$(FAKE_P31_STATUS=late RUNME_P36A_PROJECTS="$P36ROW" FAKE_P36A_DONE=1 run); rc=$?; x=$(s35 "$out")
if echo "$x" | grep_all "names its register; $P36U restarted" && echo "$x" | grep_all 'OK      fx-p: key card published (project Fx-Proj' \
   && ! echo "$x" | grep_all 'FAILED' && [ "$(grep -c '^sidecar status' "$P3/calls")" = 4 ]; then
    ok "35: after a restart the status is asked again until it reads match (3 late answers, then the card)"
else bad "35 late status" "rc=$rc: $x / $(grep -c '^sidecar status' "$P3/calls")"; fi
p36u_seed; w1_unit "$P36U" 7074 termlink-old
out=$(FAKE_P31_STATUS=nomatch RUNME_P36A_PROJECTS="$P36ROW" FAKE_P36A_DONE=1 run); rc=$?; x=$(s35 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  fx-p: status does not read keys.encryption register=match' && [ "$(grep -c '^sidecar status' "$P3/calls")" = 10 ] && [ ! -e "$P3/card.fx-p" ]; then
    ok "35: a status that never reads match is FAILED after 10 asks, no card"
else bad "35 never match" "rc=$rc: $x / $(grep -c '^sidecar status' "$P3/calls")"; fi
# a sidecar provisioned in this run gets its key and card in the same run (17a runs action 35 again)
p36u_seed; mv "$W1R/conf/Fx-Proj--fx-p.env" "$P3/fxproj.env.later"; w1_unit "$P36U" 7075 termlink-new
printf '#!/usr/bin/env bash\ncase "$*" in *--has-sidecar*) exit 1 ;; *--check*) exit 0 ;; esac\ncp "%s" "%s"\necho "  OK      fx-p sidecar config written and verified"\n' "$P3/fxproj.env.later" "$W1R/conf/Fx-Proj--fx-p.env" > "$P3/prov-new"
out=$(RUNME_P36A_PROJECTS="$P36ROW" RUNME_P36A_PROVISION="bash $P3/prov-new" run); rc=$?; x=$(s35 "$out"); z=$(echo "$out" | sed -n '/^.*17a\. A TermLink sidecar/,/^.*18\. Cap leftover/p')
if echo "$x" | grep_all 'skip    no W1 units configured' && echo "$z" | grep_all 'note    a sidecar was provisioned in this run' \
   && echo "$z" | grep_all 'OK      fx-p: key card published (project Fx-Proj' && [ -e "$P3/card.fx-p" ]; then
    ok "17a: a sidecar provisioned in this run gets its encryption key and key card in the same run"
else bad "17a credentials for a new sidecar" "rc=$rc: $x / $z"; fi
rm -f "$W1R/conf/Fx-Proj--fx-p.env" "$W1R/conf/$P36U.env" "$W1R/conf/instances/fx-p"

# T-3361 action 43 — the canary pair, its cron and the guard-cap slot (operator rulings A and A, 2026-12-12).
C43F="$TMP/c43f"; mkdir -p "$C43F"; ln -sfn "$W1R/conf" "$C43F/conf"; ln -sfn "$P3/keys" "$C43F/keys"; ln -sfn "$P3/store" "$C43F/store"
s43() { echo "$1" | sed -n '/^.*43\. The daily two-agent canary/,/^.*18\. Cap leftover/p'; }
CRON="$TMP/cron"; MERGED="$CRON/termlink-charter-drift-canary"; OLDSENT="$CRON/termlink-charter-sentence-drift-canary"; CANCRON="$CRON/termlink-message-canary"
c43_reset() { rm -rf "$MERGED" "$OLDSENT" "$CANCRON" "$SCU/canary-root" "$SCU/canary-calls" "$W1R/conf/termlink-canary--"* "$W1R/conf/termlink-sidecar@termlink-canary--"* "$C43F"/testdev-canary-*.json* "$P3/keys"/testdev-canary-* "$P3"/card.testdev-canary-*; : > "$SCU/canary-calls"; }
c43_reset; out=$(run); rc=$?; x=$(s43 "$out")
if echo "$x" | grep_all "installed and verified: $MERGED" && grep -q 'check-charter-sentence-drift.sh --quiet >>' "$MERGED" && grep -q 'check-charter-drift-freshness.sh --quiet >>' "$MERGED" \
   && echo "$x" | grep_all 'skip    no separate cron file for the charter sentence check' && echo "$x" | grep_all 'skip    the test user fx-user does not exist' \
   && [ ! -s "$SCU/canary-calls" ] && [ ! -e "$CANCRON" ]; then
    ok "43: without the test user only the merged charter crontab is installed (both checks in it); nothing is provisioned"
else bad "43 no user" "rc=$rc: $x"; fi
c43_reset; echo "old sentence cron" > "$OLDSENT"; out=$(run); rc=$?; x=$(s43 "$out")
if echo "$x" | grep_all "OK      removed $OLDSENT; the sentence check runs from $MERGED" && [ ! -e "$OLDSENT" ] && grep -q 'check-charter-sentence-drift.sh' "$MERGED"; then
    ok "43: the old separate cron file is removed only after the merged file carries the sentence check"
else bad "43 remove old" "rc=$rc: $x"; fi
c43_reset; echo "old sentence cron" > "$OLDSENT"; mkdir -p "$MERGED"; out=$(run); rc=$?; x=$(s43 "$out"); rmdir "$MERGED" 2>/dev/null; rm -rf "$MERGED"
if [ "$rc" != 0 ] && echo "$x" | grep_all "FAILED  $MERGED does not carry the sentence check's line; $OLDSENT is kept" && [ -e "$OLDSENT" ]; then
    ok "43: when the merged file cannot be installed the old cron file is KEPT (the check never stops) and the run FAILS"
else bad "43 keep old" "rc=$rc: $x"; fi
c43_reset; echo "old sentence cron" > "$OLDSENT"; out=$(RUNME_CANARY_HAS_USER=true run --dry-run); x=$(s43 "$out")
if echo "$x" | grep_all "\[DRY\]   would remove $OLDSENT" && echo "$x" | grep_all '\[DRY\]   would provision the canary pair (testdev-canary-a testdev-canary-b)' \
   && [ -e "$OLDSENT" ] && [ ! -e "$SCU/canary-root" ] && [ ! -s "$SCU/canary-calls" ] && [ ! -e "$CANCRON" ]; then
    ok "43: --dry-run names every step and changes nothing"
else bad "43 dry" "$x"; fi
c43_reset; w1_unit "termlink-sidecar@termlink-canary--testdev-canary-a.service" 7081 termlink-new; w1_unit "termlink-sidecar@termlink-canary--testdev-canary-b.service" 7082 termlink-new
out=$(RUNME_CANARY_HAS_USER=true FAKE_CANARY_FILES="$C43F" FAKE_CANARY_BIN="$W1R/termlink-new" run); rc=$?; x=$(s43 "$out")
if echo "$x" | grep_all 'OK      canary pair provisioned and running (testdev-canary-a testdev-canary-b; sessions as fx-user; switches off)' \
   && echo "$x" | grep_all 'note    the canary pair is new in this run' && echo "$x" | grep_all 'OK      testdev-canary-a: key card published (project termlink-canary' \
   && echo "$x" | grep_all 'OK      testdev-canary-b: key card published (project termlink-canary' && echo "$x" | grep_all "installed and verified: $CANCRON" \
   && grep_all -- "--apply project=termlink-canary dir=$SCU/canary-root/project agents=testdev-canary-a testdev-canary-b mint=1 rt=$SCU/canary-root user=fx-user work=$SCU/canary-root/work foreign=unset extra=unset" "$SCU/canary-calls" \
   && [ -d "$SCU/canary-root/project/.context/working" ] && grep -q 'project_name: termlink-canary' "$SCU/canary-root/project/.framework.yaml" \
   && grep -q 'scripts/message-canary.sh --quiet >>' "$CANCRON" && grep -q -- '--max-age-hours 26' "$CANCRON"; then
    ok "43: with the test user the pair is provisioned (own directories, keys minted on request, session user), gets its key cards in the same run, and the canary crontab is installed"
else bad "43 provision" "rc=$rc: $x / $(cat "$SCU/canary-calls")"; fi
: > "$SCU/canary-calls"; out=$(RUNME_CANARY_HAS_USER=true FAKE_CANARY_FILES="$C43F" FAKE_CANARY_BIN="$W1R/termlink-new" FAKE_CANARY_DONE=1 run); rc=$?; x=$(s43 "$out"); y=$(s35 "$out")
if echo "$x" | grep_all 'skip    canary pair already provisioned and running' && ! echo "$x" | grep_all 'the canary pair is new' && echo "$x" | grep_all "skip    already installed and identical: $CANCRON" \
   && echo "$y" | grep_all 'skip    testdev-canary-a: key pair, register in config, status match and card already in place'; then
    ok "43: a second run changes nothing; action 35 covers the pair from then on"
else bad "43 idem" "rc=$rc: $x / $y"; fi
c43_reset; out=$(RUNME_CANARY_HAS_USER=true FAKE_CANARY_APPLY_RC=1 run); rc=$?; x=$(s43 "$out")
if [ "$rc" != 0 ] && echo "$x" | grep_all 'FAILED  canary pair: provisioning' && [ ! -e "$CANCRON" ]; then ok "43: a failed provisioning is FAILED and no canary crontab is installed"; else bad "43 apply fail" "rc=$rc: $x"; fi
c43_reset; out=$(RUNME_CANARY_HAS_USER=true FAKE_CANARY_NOSIDECAR=1 run); rc=$?; x=$(s43 "$out")
if [ "$rc" != 0 ] && echo "$x" | grep_all 'FAILED  the canary pair does not answer status in production mode; its crontab is not installed' && [ ! -e "$CANCRON" ]; then
    ok "43: a pair that does not answer status gets no crontab (a canary that can only say 'could not look' is not installed)"
else bad "43 no sidecar" "rc=$rc: $x"; fi
c43_reset

# T-3700 action 37 — P-12 live check (verification only).
s37() { echo "$1" | sed -n '/^.*37\. P-12 live/,/^.*5b\. Acknowledge/p'; }
out=$(run); x=$(s37 "$out")
if echo "$x" | grep_all 'skip    no W1 units configured'; then ok "37: no units => skip"; else bad "37 none" "$x"; fi
p3_seed; w1_unit "$P3U" 7061 termlink-new
out=$(RUNME_P31_UNITS="$P3U" run --dry-run); x=$(s37 "$out")
if echo "$x" | grep_all "\[DRY\]   would read fx-p's consumers status"; then ok "37: --dry-run names the check"; else bad "37 dry" "$x"; fi
out=$(RUNME_P31_UNITS="$P3U" run); x=$(s37 "$out")
if echo "$x" | grep_all 'skip    fx-p: consumers one (proven)'; then ok "37: one proven consumer => skip (live)"; else bad "37 one" "$x"; fi
out=$(FAKE_P12='inbox consumed by two identities: fx-p (proven), fx-z (claimed: unsigned)' RUNME_P31_UNITS="$P3U" run); rc=$?; x=$(s37 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  fx-p: inbox consumed by two identities: fx-p (proven), fx-z (claimed: unsigned)'; then
    ok "37: a second consumer => FAILED naming it"
else bad "37 two" "rc=$rc: $x"; fi
out=$(FAKE_P12=none RUNME_P31_UNITS="$P3U" run); rc=$?; x=$(s37 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  fx-p: status carries no consumers line'; then ok "37: no consumers field => FAILED"; else bad "37 nofield" "rc=$rc: $x"; fi
out=$(FAKE_P12='unknown (hub predates the consumer list)' RUNME_P31_UNITS="$P3U" run); rc=$?; x=$(s37 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  fx-p: consumers 'unknown (hub predates the consumer list)'"; then ok "37: unknown => FAILED with the line"; else bad "37 unknown" "rc=$rc: $x"; fi

# T-3708 action 38 — P-24 live check (verification only).
s38() { echo "$1" | sed -n '/^.*38\. P-24 live/,/^.*5b\. Acknowledge/p'; }
p3_seed; out=$(run); x=$(s38 "$out")
if echo "$x" | grep_all 'skip    no W1 units configured'; then ok "38: no units => skip"; else bad "38 none" "$x"; fi
p3_seed; w1_unit "$P3U" 7081 termlink-new
out=$(RUNME_P31_UNITS="$P3U" run --dry-run); x=$(s38 "$out")
if echo "$x" | grep_all "\[DRY\]   would read fx-p's P-24 status fields"; then ok "38: --dry-run names the check"; else bad "38 dry" "$x"; fi
out=$(RUNME_P31_UNITS="$P3U" run); x=$(s38 "$out")
if echo "$x" | grep_all 'skip    fx-p: P-24 live — fields fresh; clear: CLEAR'; then ok "38: fresh fields => skip (live), CLEAR reported"; else bad "38 live" "$x"; fi
out=$(FAKE_P24=none RUNME_P31_UNITS="$P3U" run); rc=$?; x=$(s38 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  fx-p: status carries no P-24 fields'; then ok "38: no fields => FAILED"; else bad "38 nofields" "rc=$rc: $x"; fi
out=$(FAKE_P24=stale RUNME_P31_UNITS="$P3U" run); rc=$?; x=$(s38 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  fx-p: fields not fresh after 0s: skew'; then ok "38: a stale field => FAILED naming it"; else bad "38 stale" "rc=$rc: $x"; fi
out=$(FAKE_P24=yes RUNME_P31_UNITS="$P3U" run); rc=$?; x=$(s38 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  fx-p: per_agent_accounts claims 'yes'"; then ok "38: a per-agent-accounts claim => FAILED (FCW-123)"; else bad "38 yes" "rc=$rc: $x"; fi
out=$(FAKE_P24=badlog RUNME_P31_UNITS="$P3U" run); rc=$?; x=$(s38 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  fx-p: latency_log 'failing"; then ok "38: a failing latency log => FAILED"; else bad "38 log" "rc=$rc: $x"; fi
p3_seed; rm -f "$W1R/conf/u-p31.env" "$W1R/conf/termlink-sidecar@u-p31.service.env"

# T-3850 action 39 — origin reporting with a lockout guard.
s39() { echo "$1" | sed -n '/^.*39\. Origin reporting/,/^.*5b\. Acknowledge/p'; }
org_reset() { rm -f "$ORG/on" "$ORG/switched-at" "$ORG/calls"; }
GO="2026-11-22|T-3694 Decisions (fixture)"
org_reset; out=$(run); x=$(s39 "$out")
if echo "$x" | grep_all 'skip    010-termlink: origin reporting off; no operator go recorded (readiness: ready)' && [ ! -f "$ORG/on" ]; then ok "39: off, no go => listed, never switched"; else bad "39 nogo" "$x"; fi
org_reset; out=$(FAKE_ORG_S1="unknown: no TermLink PTY session is bound" FAKE_ORG_PO=unknown run); x=$(s39 "$out")
if echo "$x" | grep_all 'no operator go recorded (readiness: S1 not bound (unknown: no TermLink PTY session is bound); no checked human prompt (last origin: unknown))'; then ok "39: readiness names every missing piece"; else bad "39 readiness" "$x"; fi
org_reset; out=$(RUNME_ORG_GO="$GO" FAKE_ORG_S1="unknown: x" run); rc=$?; x=$(s39 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  010-termlink: go recorded .* but NOT switched — the lockout guard refuses: S1 not bound' && [ ! -f "$ORG/on" ] && ! grep -q 'origin-reporting' "$ORG/calls"; then ok "39: go but S1 unbound => guard refuses, nothing switched"; else bad "39 guard s1" "rc=$rc: $x"; fi
org_reset; out=$(RUNME_ORG_GO="$GO" FAKE_ORG_PAT=1 RUNME_ORG_NOW_MS=999999999 run); rc=$?; x=$(s39 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'the lockout guard refuses: the last human prompt is older than 86400s' && [ ! -f "$ORG/on" ]; then ok "39: go but the human prompt is stale => refused"; else bad "39 guard stale" "rc=$rc: $x"; fi
org_reset; out=$(RUNME_ORG_GO="$GO" FAKE_ORG_HOLDER=none run); rc=$?; x=$(s39 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'the lockout guard refuses: no main holder' && [ ! -f "$ORG/on" ]; then ok "39: go but no holder => refused"; else bad "39 guard holder" "rc=$rc: $x"; fi
org_reset; out=$(RUNME_ORG_GO="$GO" FAKE_ORG_SC=none run); rc=$?; x=$(s39 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "the holder's sidecar (fx-a) status unreadable" && [ ! -f "$ORG/on" ]; then ok "39: go but sidecar unreadable => refused"; else bad "39 guard sc" "rc=$rc: $x"; fi
org_reset; out=$(RUNME_ORG_GO="$GO" run --dry-run); x=$(s39 "$out")
if echo "$x" | grep_all '\[DRY\]   would switch claude-code to origin reporting for 010-termlink' && [ ! -f "$ORG/on" ] && [ ! -f "$ORG/switched-at" ]; then ok "39: --dry-run writes nothing"; else bad "39 dry" "$x"; fi
org_reset; out=$(RUNME_ORG_GO="$GO" run); x=$(s39 "$out")
if echo "$x" | grep_all 'OK      010-termlink: claude-code switched to origin reporting and read back' && [ -f "$ORG/on" ] && [ "$(cat "$ORG/switched-at")" = 1000000 ]; then ok "39: go and ready => switched, read back, switch time recorded"; else bad "39 switch" "$x"; fi
org_reset; out=$(RUNME_ORG_GO="$GO" FAKE_ORG_STUCK=1 run); rc=$?; x=$(s39 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  010-termlink: the switch did not read back as on' && [ ! -f "$ORG/switched-at" ]; then ok "39: a switch that does not read back => FAILED"; else bad "39 readback" "rc=$rc: $x"; fi
# T-3881 (run of 2026-11-28 12:14Z): the last prompt is the agent's own watch notification (automated),
# but the sidecar remembers a checked human prompt minutes earlier => ready, switched.
org_reset; out=$(RUNME_ORG_GO="$GO" FAKE_ORG_PO=automated FAKE_ORG_PAT=1000000 FAKE_ORG_SCLH=990000 run); x=$(s39 "$out")
if echo "$x" | grep_all 'OK      010-termlink: claude-code switched to origin reporting and read back' && [ -f "$ORG/on" ]; then
    ok "39: last prompt automated but a fresh last_human_prompt => ready, switched (T-3881)"
else bad "39 last_human" "$x"; fi
org_reset; out=$(RUNME_ORG_GO="$GO" FAKE_ORG_PO=automated FAKE_ORG_SCLH=1 RUNME_ORG_NOW_MS=999999999 run); rc=$?; x=$(s39 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'the lockout guard refuses: the last human prompt is older than 86400s' && [ ! -f "$ORG/on" ]; then
    ok "39: a last_human_prompt older than 24 h => still refused (T-3881)"
else bad "39 last_human stale" "rc=$rc: $x"; fi
# on: the revert check
org_reset; touch "$ORG/on"; out=$(run); x=$(s39 "$out")
if echo "$x" | grep_all 'switched outside this action; the 3600s revert clock starts now' && [ "$(cat "$ORG/switched-at")" = 1000000 ] && [ -f "$ORG/on" ]; then ok "39: on without a switch record => clock starts, nothing reverted"; else bad "39 outside" "$x"; fi
org_reset; touch "$ORG/on"; echo 1000000 > "$ORG/switched-at"; out=$(FAKE_ORG_LH=1000500 RUNME_ORG_NOW_MS=99000000 run); x=$(s39 "$out")
if echo "$x" | grep_all 'a human-counted record since the switch (last_human_at_ms 1000500)' && [ -f "$ORG/on" ]; then ok "39: on with a human record since the switch => live"; else bad "39 live" "$x"; fi
org_reset; touch "$ORG/on"; echo 1000000 > "$ORG/switched-at"; out=$(RUNME_ORG_NOW_MS=2000000 run); x=$(s39 "$out")
if echo "$x" | grep_all 'inside the 3600s grace, no human-counted record yet' && [ -f "$ORG/on" ]; then ok "39: on, inside the grace => kept"; else bad "39 grace" "$x"; fi
org_reset; touch "$ORG/on"; echo 1000000 > "$ORG/switched-at"; out=$(FAKE_ORG_LH=999000 RUNME_ORG_NOW_MS=9000000 run); rc=$?; x=$(s39 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  REVERTED 010-termlink: origin reporting switched OFF' && [ ! -f "$ORG/on" ] && [ ! -f "$ORG/switched-at" ]; then ok "39: past the grace, no human record since the switch => REVERTED (off, read back)"; else bad "39 revert" "rc=$rc: $x"; fi
org_reset; touch "$ORG/on"; echo 1000000 > "$ORG/switched-at"; out=$(FAKE_ORG_LH=999000 RUNME_ORG_NOW_MS=9000000 run --dry-run); x=$(s39 "$out")
if echo "$x" | grep_all '\[DRY\]   would switch claude-code origin reporting OFF' && [ -f "$ORG/on" ]; then ok "39: --dry-run never reverts"; else bad "39 dry revert" "$x"; fi
# T-3893: an unreadable human record is could-not-check, never a revert (runme-20261203T183322Z)
org_reset; touch "$ORG/on"; echo 1000000 > "$ORG/switched-at"; out=$(RUNME_ORG_NOW_MS=9000000 run); rc=$?; x=$(s39 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  010-termlink: origin reporting on (claude-code); could not read the human record .* nothing reverted' && [ -f "$ORG/on" ] && [ -f "$ORG/switched-at" ]; then ok "39: no readable human record past the grace => could-not-check FAILED, still on (T-3893)"; else bad "39 unreadable human" "rc=$rc: $x"; fi
org_reset; touch "$ORG/on"; echo 1000000 > "$ORG/switched-at"; out=$(FAKE_ORG_HAGE=60 RUNME_ORG_NOW_MS=9000000 run); x=$(s39 "$out")
if echo "$x" | grep_all 'a human-counted record since the switch (last_human_at_ms 8940000)' && [ -f "$ORG/on" ]; then ok "39: last_human_at_ms null, holder_human_age_s fresh => live from the age (T-3893)"; else bad "39 age fallback" "$x"; fi
org_reset; touch "$ORG/on"; echo 1000000 > "$ORG/switched-at"; out=$(FAKE_ORG_LH=999000 FAKE_ORG_STUCK=1 RUNME_ORG_NOW_MS=9000000 run); rc=$?; x=$(s39 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'switching it off did not read back .* switch it off by hand'; then ok "39: a revert that does not read back => FAILED, says so"; else bad "39 revert stuck" "rc=$rc: $x"; fi
org_reset; out=$(FAKE_ORG_STATUS=broken RUNME_ORG_GO="$GO" run); rc=$?; x=$(s39 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'main status unreadable .* nothing switched' && [ ! -f "$ORG/on" ]; then ok "39: unreadable main status => FAILED, nothing switched"; else bad "39 unreadable" "rc=$rc: $x"; fi
org_reset

# T-3852 action 40 — SIDECAR_W1_PROMPT_ORIGIN on after the be.61 vendor.
s40() { echo "$1" | grep 'SIDECAR_W1_PROMPT_ORIGIN'; }
swo_mark() { echo "# T-5351 w1_prompt_origin" > "$SWO/proj/.agentic-framework/lib/sidecar/adapter2.py"; git -C "$SWO/proj" commit -qam "T-1: vendor be.61"; }
out=$(run); x=$(s40 "$out")
if echo "$x" | grep_all 'skip    SIDECAR_W1_PROMPT_ORIGIN waits: the vendored framework does not carry AEF T-5351 yet' && ! grep -q SIDECAR "$SWO/proj/.framework.yaml"; then ok "40: no T-5351 vendored => waits, nothing set"; else bad "40 waits" "$x"; fi
swo_mark; h=$(git -C "$SWO/proj" rev-parse HEAD); out=$(run --dry-run); x=$(s40 "$out")
if echo "$x" | grep_all "\[DRY\]   would set SIDECAR_W1_PROMPT_ORIGIN 1" && ! grep -q SIDECAR "$SWO/proj/.framework.yaml" && [ "$(git -C "$SWO/proj" rev-parse HEAD)" = "$h" ]; then ok "40: --dry-run writes and commits nothing"; else bad "40 dry" "$x"; fi
out=$(FAKE_SWO_NOSET=1 run); rc=$?; x=$(s40 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  fw config set SIDECAR_W1_PROMPT_ORIGIN 1 ran but .framework.yaml reads 'unset'" && [ "$(git -C "$SWO/proj" rev-parse HEAD)" = "$h" ]; then ok "40: a set that does not read back => FAILED, nothing committed (control)"; else bad "40 noset" "rc=$rc: $x"; fi
out=$(run); x=$(s40 "$out")
if echo "$x" | grep_all 'OK      SIDECAR_W1_PROMPT_ORIGIN=1 in .framework.yaml (read back) and committed' && grep -qx 'SIDECAR_W1_PROMPT_ORIGIN: 1' "$SWO/proj/.framework.yaml" \
   && git -C "$SWO/proj" log -1 --format=%s | grep_all '^T-3852: SIDECAR_W1_PROMPT_ORIGIN=1' && [ "$(git -C "$SWO/proj" log -1 --name-only --format=)" = ".framework.yaml" ]; then ok "40: vendored and unset => set, read back, .framework.yaml alone committed"; else bad "40 set" "$x"; fi
out=$(run); x=$(s40 "$out")
if echo "$x" | grep_all 'skip    SIDECAR_W1_PROMPT_ORIGIN already 1 in .framework.yaml'; then ok "40: second run skips (idempotent)"; else bad "40 again" "$x"; fi
echo "# adapter" > "$SWO/proj/.agentic-framework/lib/sidecar/adapter2.py"; sed -i '/^SIDECAR/d' "$SWO/proj/.framework.yaml"; git -C "$SWO/proj" commit -qam "T-1: reset"

# T-3882 action 42 — the main Claude session runs with its sidecar socket.
s42() { echo "$1" | awk '/42\. The main Claude session/{f=1;next} f&&/^[^ ]/{exit} f'; }
mrl_cfg_reset() { sed -i '/^TERMLINK_SIDECAR_SOCKET/d' "$MRL/proj/.framework.yaml"; git -C "$MRL/proj" commit -qam "T-1: reset" >/dev/null 2>&1 || true; }
mrl_cfg_reset; mrl_reset; h=$(git -C "$MRL/proj" rev-parse HEAD); out=$(run --dry-run); x=$(s42 "$out")
if echo "$x" | grep_all '\[DRY\]   would set TERMLINK_SIDECAR_SOCKET' && echo "$x" | grep_all '\[DRY\]   would end the main Claude session (pid 100 in TermLink session cm-1' \
   && [ -d "$MRL/proc/100" ] && [ ! -f "$MRL/inject.log" ] && [ "$(git -C "$MRL/proj" rev-parse HEAD)" = "$h" ]; then ok "42: --dry-run ends nothing, injects nothing, commits nothing"; else bad "42 dry" "$x"; fi
mrl_reset; out=$(run); x=$(s42 "$out")
if echo "$x" | grep_all 'OK      TERMLINK_SIDECAR_SOCKET=.*fx-a.send.sock in .framework.yaml (read back) and committed' \
   && echo "$x" | grep_all 'OK      main Claude session relaunched in cm-1 (pid 101, conversation S-1) with its sidecar socket' \
   && grep_all 'cm-1 cd .*TERMLINK_SIDECAR_SOCKET=.*fx-a.send.sock TERMLINK_SIDECAR_STATUS_SOCKET=.*fx-a.status.sock claude-fw --resume S-1 --enter' "$MRL/inject.log" \
   && [ ! -d "$MRL/proc/100" ] && [ "$(git -C "$MRL/proj" log -1 --name-only --format=)" = ".framework.yaml" ]; then ok "42: no socket => config set and committed alone, session ended, relaunched with the socket (verified)"; else bad "42 relaunch" "$x"; fi
out=$(run); x=$(s42 "$out")
if echo "$x" | grep_all 'skip    TERMLINK_SIDECAR_SOCKET already' && echo "$x" | grep_all 'skip    the main Claude session (pid 101) already runs with its sidecar socket'; then ok "42: second run skips both (idempotent)"; else bad "42 again" "$x"; fi
mrl_reset; out=$(FAKE_MRL_STUCK=1 run); rc=$?; x=$(s42 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  the main Claude session (pid 100, claude-fw 90) did not exit within 2s; nothing relaunched' && [ ! -f "$MRL/inject.log" ]; then ok "42: a session that does not exit => FAILED, nothing injected"; else bad "42 stuck" "rc=$rc: $x"; fi
mrl_reset; out=$(FAKE_MRL_NOSOCK=1 run); rc=$?; x=$(s42 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  the main session was relaunched in cm-1 (pid 101) but its environment has no TERMLINK_SIDECAR_SOCKET'; then ok "42: relaunched without the socket => FAILED (control)"; else bad "42 nosock" "rc=$rc: $x"; fi
mrl_reset; out=$(FAKE_MRL_NOSPAWN=1 run); rc=$?; x=$(s42 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  relaunch injected into cm-1, but no new Claude process appeared there within 2s'; then ok "42: nothing starts after the inject => FAILED"; else bad "42 nospawn" "rc=$rc: $x"; fi
mrl_reset; mrl_pid 81 1 0 termlink register --name cm-2; mrl_pid 110 81 0 claude; out=$(run); rc=$?; x=$(s42 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  2 Claude sessions for this project run without the socket .*not guessing which is main, nothing done' && [ -d "$MRL/proc/100" ] && [ -d "$MRL/proc/110" ] && [ ! -f "$MRL/inject.log" ]; then ok "42: two candidates => FAILED, nothing ended"; else bad "42 two" "rc=$rc: $x"; fi
mrl_reset; mrl_pid 120 90 0 claude -p hi; rm -rf "$MRL/proc/100"; out=$(run); x=$(s42 "$out")
if echo "$x" | grep_all 'skip    no live main Claude session for this project in a TermLink PTY'; then ok "42: a claude -p worker is not the main session => skip"; else bad "42 print" "$x"; fi
mrl_cfg_reset; mrl_reset; out=$(FAKE_MRL_NOSET=1 run); rc=$?; x=$(s42 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all "FAILED  fw config set TERMLINK_SIDECAR_SOCKET ran but .framework.yaml reads 'unset'"; then ok "42: a config set that does not read back => FAILED (control)"; else bad "42 noset" "rc=$rc: $x"; fi
mrl_reset; out=$(RUNME_ORG_SOCK_DIR="$MRL" run); rc=$?; x=$(s42 "$out")
if [ "$rc" = 1 ] && echo "$x" | grep_all 'FAILED  the holder.s W1 sidecar socket .* is not a socket' && [ -d "$MRL/proc/100" ]; then ok "42: no sidecar socket => FAILED, nothing ended"; else bad "42 nosocket" "rc=$rc: $x"; fi
rm -rf "$MRL/proc" "$MRL/inject.log"; mkdir -p "$MRL/proc"

# T-3884 — every run posts a start and a finish notice to the main session; a failing one changes nothing.
rm -f "$TMP/notices.log"; out=$(run); rc=$?
n1="$(sed -n 1p "$TMP/notices.log" 2>/dev/null)"; n2="$(sed -n 2p "$TMP/notices.log" 2>/dev/null)"
if echo "$n1" | grep_all -E '^--event start --run-id runme-[0-9TZ]+-[0-9]+ --log .*/runme-[0-9TZ]+-[0-9]+\.log$' \
   && echo "$n2" | grep_all -E "^--event finish --run-id runme-[0-9TZ]+-[0-9]+ --log .*\.log --rc $rc\$" \
   && [ "$(grep -c . "$TMP/notices.log")" = 2 ] && echo "$out" | grep_all 'notice: start posted to the main session' \
   && echo "$out" | tail -1 | grep_all "finished rc=$rc"; then ok "notice: a run posts start then finish (with its rc and log); the finished line stays last (T-3884)"; else bad "notice posted" "rc=$rc n1=$n1 n2=$n2"; fi
base_rc=$rc
out=$(FAKE_NOTICE_FAIL=1 run); rc=$?
if [ "$rc" = "$base_rc" ] && echo "$out" | grep_all 'notice: start NOT posted to the main session (the run is unaffected)' && echo "$out" | tail -1 | grep_all "finished rc=$rc"; then ok "notice: a refused notice leaves the rc and the finished line unchanged (T-3884)"; else bad "notice refused" "rc=$rc base=$base_rc"; fi
t0=$(date +%s); out=$(FAKE_NOTICE_HANG=1 run); rc=$?; t1=$(date +%s)
if [ "$rc" = "$base_rc" ] && echo "$out" | tail -1 | grep_all "finished rc=$rc" && [ $((t1 - t0)) -lt 25 ]; then ok "notice: a hanging notice is cut off by its timeout; rc and finished line unchanged (T-3884)"; else bad "notice hang" "rc=$rc base=$base_rc took $((t1 - t0))s"; fi
# T-3887 — a held host is never contacted by actions 6, 22b, 23, 24; one HELD line names the reason.
printf 'held-hub\towner has not agreed (fixture)\n' >> "$TMP/fleet-hold.list"
cat > "$F/remote-rec" <<EOS
#!/usr/bin/env bash
echo "\$1" >> "$F/hubs-contacted"
exec "$F/remote" "\$@"
EOS
chmod +x "$F/remote-rec"; rm -f "$F/hubs-contacted" "$F/deploys"
out=$(RUNME_FLEET_HUBS="fake-hub held-hub" RUNME_FLEET_REMOTE="$F/remote-rec" run); rc=$?
if echo "$out" | grep_all 'HELD    held-hub: owner has not agreed (fixture) — nothing sent to it (scripts/fleet-hold.list, T-3887)' \
   && [ "$(echo "$out" | grep -c 'HELD    held-hub')" = 1 ] && ! grep -qx held-hub "$F/hubs-contacted" 2>/dev/null \
   && ! grep -q held-hub "$F/deploys" 2>/dev/null && ! echo "$out" | grep -v 'HELD    held-hub' | grep_all 'held-hub'; then
    ok "fleet hold: a held host gets one HELD line and is never contacted by actions 6/22b/23/24 (T-3887)"; else bad "fleet hold runme" "rc=$rc: $(echo "$out" | grep held-hub | head -5)"; fi
# the re-mint script on its own: a held host, even named with --hub, is never contacted
cat > "$TMP/remint-remote" <<EOS
#!/usr/bin/env bash
echo "\$1" >> "$TMP/remint-contacted"
exit 3
EOS
chmod +x "$TMP/remint-remote"; rm -f "$TMP/remint-contacted"
rout=$(FLEET_HOLD_FILE="$TMP/fleet-hold.list" FLEET_TOKEN_HUBS="held-hub" FLEET_TOKEN_REMOTE="$TMP/remint-remote" FLEET_TOKEN_STATE_DIR="$TMP/remint-state" \
       bash "$REPO_ROOT/scripts/fleet-token-remint.sh" --dry-run 2>&1); rrc=$?
rout2=$(FLEET_HOLD_FILE="$TMP/fleet-hold.list" FLEET_TOKEN_REMOTE="$TMP/remint-remote" FLEET_TOKEN_STATE_DIR="$TMP/remint-state" \
       bash "$REPO_ROOT/scripts/fleet-token-remint.sh" --dry-run --hub held-hub 2>&1); rrc2=$?
if [ "$rrc" = 0 ] && [ "$rrc2" = 0 ] && echo "$rout" | grep_all 'HELD    held-hub: owner has not agreed (fixture) (scripts/fleet-hold.list)' \
   && echo "$rout2" | grep_all 'HELD    held-hub' && [ ! -f "$TMP/remint-contacted" ]; then
    ok "fleet hold: fleet-token-remint.sh never contacts a held host, even with --hub, and exits 0 for it (T-3887)"; else bad "fleet hold remint" "rc=$rrc/$rrc2: $rout | $rout2"; fi
printf '# fixture hold list\n' > "$TMP/fleet-hold.list"
# the helper itself, against the REAL vendored receiver and a temp project root
NP="$TMP/t3884"; mkdir -p "$NP"; NH="$REPO_ROOT/scripts/lib/runme-notice.py"
PROJECT_ROOT="$NP" python3 "$NH" --event finish --run-id runme-1-2 --log /x/runme-1-2.log --rc 1 >/dev/null 2>&1; r1=$?
f="$(grep -rl 'runme.sh finish: run runme-1-2, exit code 1, log /x/runme-1-2.log' "$NP/.context" 2>/dev/null | head -1)"
PROJECT_ROOT="$NP" python3 "$NH" --event finish --run-id runme-1-2 --log /x/runme-1-2.log --rc 1 >/dev/null 2>&1; r2=$?
PROJECT_ROOT="$NP" python3 "$NH" --event finish --run-id runme-1-2 --log /x/runme-1-2.log --rc 0 >/dev/null 2>&1; r3=$?
PROJECT_ROOT="$NP" python3 "$NH" --event finish --run-id 'bad id' --log /x --rc 0 >/dev/null 2>&1; r4=$?
if [ "$r1" = 0 ] && [ -n "$f" ] && grep -q '"notice": true' "$f" && grep -q '010-termlink-runme' "$f" && [ "$r2" = 0 ] && [ "$r3" = 1 ] && [ "$r4" = 2 ]; then ok "runme-notice.py: stored as a notice from 010-termlink-runme; same again 0; same id other content refused 1; bad id 2 (T-3884)"; else bad "runme-notice.py" "r1=$r1 r2=$r2 r3=$r3 r4=$r4 f=$f"; fi

# ---------------------------------------------------------------------------
# T-3909 (action 3b): a decision already recorded, close blocked earlier -> finished by
# `fw inception sweep` and verified on disk. It never records a ruling itself.
# ---------------------------------------------------------------------------
mk3909() { printf -- '---\nid: %s\nstatus: started-work\n---\n%s' "$1" "$2" > "$TMP/tasks/active/$1-fixture.md"; }
mk3909 T-9390 $'\n## Decision\n\n**Decision**: GO\n'
out=$(RUNME_TEST_FINISH_DECIDED="T-9390|fixture ruling" run --dry-run); rc=$?
if echo "$out" | grep_all "\[DRY\]   would finish the close of T-9390" && [ -f "$TMP/tasks/active/T-9390-fixture.md" ]; then
    ok "3b dry-run names the close and moves nothing (T-3909)"
else bad "3b dry-run" "rc=$rc: $(echo "$out" | grep T-9390)"; fi
out=$(RUNME_FW="$TMP/noop-fw" RUNME_TEST_FINISH_DECIDED="T-9390|fixture ruling" run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "FAILED  T-9390 did not land in completed/"; then
    ok "3b: a sweep that reports success but moves nothing => FAILED, exit 1 (T-3909)"
else bad "3b unverified close is a failure" "rc=$rc: $(echo "$out" | grep T-9390)"; fi
out=$(RUNME_TEST_FINISH_DECIDED="T-9390|fixture ruling" run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "OK      closed and verified: T-9390" && grep -q '^status: work-completed' "$TMP/tasks/completed/T-9390-fixture.md"; then
    ok "3b: a recorded GO still in active/ is closed and verified in completed/ (T-3909)"
else bad "3b close" "rc=$rc: $(echo "$out" | grep T-9390)"; fi
out=$(RUNME_TEST_FINISH_DECIDED="T-9390|fixture ruling" run); rc=$?
if [ "$rc" = "0" ] && echo "$out" | grep_all "skip    already closed: T-9390"; then
    ok "3b: second run skips (idempotent) (T-3909)"
else bad "3b idempotent" "rc=$rc: $(echo "$out" | grep T-9390)"; fi
mk3909 T-9391 $'\n## Recommendation\n\n**Recommendation:** GO\n'
out=$(RUNME_TEST_FINISH_DECIDED="T-9391|fixture, never ruled" run); rc=$?
if [ "$rc" = "1" ] && echo "$out" | grep_all "FAILED  T-9391 carries no recorded GO or NO-GO decision" && [ -f "$TMP/tasks/active/T-9391-fixture.md" ]; then
    ok "3b: no recorded decision => refused, nothing run, exit 1 (a recommendation is not a ruling) (T-3909)"
else bad "3b refuses an undecided task" "rc=$rc: $(echo "$out" | grep T-9391)"; fi
rm -f "$TMP/tasks/active/T-9391-fixture.md"

echo ""
echo "----------------------------------------"
printf 'T-3052 fixtures: %d passed, %d failed\n' "$PASS" "$FAIL"
[ "$FAIL" = "0" ] || exit 1
exit 0
