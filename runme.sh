#!/usr/bin/env bash
# runme.sh — pending operator actions for 010-termlink.
#
# Run this from the project root instead of pasting commands:
#
#     sudo ./runme.sh --dry-run     # read what it intends to do
#     sudo ./runme.sh --decide T-XXXX=go        # record ONE human decision
#     sudo ./runme.sh --disable-mismatch-plugins  # opt-in plugin cleanup
#     sudo ./runme.sh               # do it
#
# WHY THIS EXISTS. Operator steps were being handed over as copy-pasteable shell
# lines. That puts correct transcription on the human, leaves no record of what
# was asked, and — worst — cannot check itself: the operator runs it and both
# sides assume it worked. That is the same silent-failure class this repo's whole
# guard layer exists to prevent, reproduced in the one place a human is acting.
#
# So every action here VERIFIES itself after running and this script exits
# non-zero if any verification fails. A green run is evidence, not an assumption.
#
# IDEMPOTENT: each action checks whether it is already done and skips if so. Safe
# to re-run at any time; that is the point, not a caveat.
#
# Actions are removed once they are permanently done and no longer pending, so a
# short file means little is waiting on you.
#
# Exit: 0 all actions done+verified · 1 an action failed verification · 2 refused
set -uo pipefail
# T-3627: grep that reads ALL its input. Under pipefail, `producer | grep -q` returns 141 when grep
# matches and exits while the producer is still writing (L-387), which read as "no match" at random.
grep_all() { grep "$@" >/dev/null; }

PROJECT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$PROJECT_ROOT" || { echo "runme: cannot cd to $PROJECT_ROOT" >&2; exit 2; }

# Test seam (PL-213): fixtures point the installs at a scratch dir so this script's
# own logic — install, idempotence, tamper-detection, verification — can be proven
# without writing to real host state. Default is the real path.
# T-3299: every default below that touches REAL host state goes through `seam`.
# Twice in one session a test reached a real default because its seam was
# missing — a hub test reaped ~10k real files (T-3293), and a fixture run
# overwrote /etc/systemd/system/termlink-hub.service (T-3299). Under
# RUNME_FIXTURE=1 (exported by tests/runme-fixtures.sh) reaching a real default
# ABORTS the run (exit 2) before anything is touched, so a new action is
# protected even when its fixture seam was forgotten.
seam() {  # seam <VAR> <RUNME_SEAM> <real default>
    if [ -n "${!2+x}" ]; then printf -v "$1" '%s' "${!2}"; return; fi
    if [ "${RUNME_FIXTURE:-0}" = "1" ]; then
        echo "runme: FIXTURE run reached the REAL default for $2 ($3) — refusing before touching host state (T-3299)" >&2
        exit 2
    fi
    printf -v "$1" '%s' "$3"
}

# T-3571: every local polling sleep goes through nap, so a fixture run (RUNME_NAP=0)
# does not spend wall-clock time waiting for fakes that change state on the next call.
# Real runs leave RUNME_NAP unset and sleep the stated seconds.
nap() { sleep "${RUNME_NAP:-$1}"; }

seam CRON_DIR RUNME_CRON_DIR "/etc/cron.d"
# Keep the drift checker pointed at the same place, or the verification step would
# arbitrate against a directory this run never touched.
[ -n "${RUNME_CRON_DIR:-}" ] && export CRON_DRIFT_INSTALLED_DIR="$RUNME_CRON_DIR"
# T-3272 seams: the closure action reads/writes task files through these, so the
# fixtures can prove it against a scratch tree and a fake fw — never real tasks.
seam TASKS_DIR RUNME_TASKS_DIR "$PROJECT_ROOT/.tasks"
seam FW RUNME_FW "$PROJECT_ROOT/.agentic-framework/bin/fw"

RUNME_ARGS="$*"   # captured before parsing shifts them away (logged, T-3273)
DRY_RUN=0
DECIDE=""
DISABLE_MISMATCH=0
SIDECAR_DELIVERY=""
SIDECAR_WHY=""
while [ $# -gt 0 ]; do
    case "$1" in
        --dry-run) DRY_RUN=1 ;;
        --decide)  shift; [ $# -ge 1 ] || { echo "runme: --decide needs <ID>=<verdict>" >&2; exit 2; }; DECIDE="$1" ;;
        --disable-mismatch-plugins) DISABLE_MISMATCH=1 ;;
        # T-3438 (arc-011 OQ-e, SI-23): the fleet kill switch for this host's
        # sidecars. Runs ONLY the switch (no other action), every flip read back.
        --sidecar-delivery) shift; case "${1:-}" in on|off) SIDECAR_DELIVERY="$1" ;; *) echo "runme: --sidecar-delivery needs on|off" >&2; exit 2 ;; esac ;;
        --why) shift; [ $# -ge 1 ] || { echo "runme: --why needs a reason" >&2; exit 2; }; SIDECAR_WHY="$1" ;;
        -h|--help) sed -n '2,27p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "runme: unknown arg: $1" >&2; exit 2 ;;
    esac
    shift
done

# T-3273 — LOG EVERY RUN. The operator runs this; the agent reads the log afterwards
# to confirm what happened, remediate any FAILED line, and ask for a re-run. So the
# log holds the COMPLETE stdout+stderr, a header saying what ran, and a final rc line.
# It is written for refusals and dry runs too — a refusal is an outcome worth reading.
# Logging never blocks the actions: an unwritable log dir falls back, and says so.
LOG_DIR="${RUNME_LOG_DIR:-$PROJECT_ROOT/.context/working/runme-logs}"
LOG_NOTE=""
if ! mkdir -p "$LOG_DIR" 2>/dev/null || [ ! -w "$LOG_DIR" ]; then
    LOG_NOTE="log dir $LOG_DIR not writable — using fallback"
    LOG_DIR="${TMPDIR:-/tmp}/runme-logs-$(id -u)"; mkdir -p "$LOG_DIR" 2>/dev/null
fi

# T-3574 — ONE RUN AT A TIME. On 2026-10-24 two runs overlapped: both staged the new
# binary at the same remote /tmp path and wrote the same per-hub deploy log, the first
# run's staging FAILED and the second run overwrote the evidence of why. A second start
# now refuses before doing anything, naming the run that holds the lock.
# A lock DIRECTORY holding the pid, not flock: runme starts long-lived children
# (Watchtower, sidecars) that would inherit a flock fd and hold the lock forever.
# A lock whose pid is gone, or is no longer a runme.sh, is stale and is taken over.
# Checked BEFORE the log is created, so a refusal does not repoint latest.log away
# from the run that is actually in progress; refusals are appended to refused.log.
RUNME_LOCK="$LOG_DIR/.runme.lock"
RUNME_LOCK_HELD=0
release_lock() { [ "$RUNME_LOCK_HELD" = "1" ] && rm -rf "$RUNME_LOCK" 2>/dev/null; RUNME_LOCK_HELD=0; }
lock_holder_alive() {  # lock_holder_alive <pid>: true when <pid> runs and is a runme.sh
    [ -n "$1" ] && kill -0 "$1" 2>/dev/null && ps -p "$1" -o args= 2>/dev/null | grep_all 'runme'
}
if ! mkdir "$RUNME_LOCK" 2>/dev/null; then
    holder="$(cat "$RUNME_LOCK/pid" 2>/dev/null)"
    # An empty pid file is a lock being taken this instant: treat it as held.
    if [ -z "$holder" ] || lock_holder_alive "$holder"; then
        msg="runme: another run is already in progress (pid ${holder:-?}, log $(cat "$RUNME_LOCK/log" 2>/dev/null || echo '?')). Nothing was applied. Wait for it to finish; its log ends with a 'finished rc=' line (T-3574)."
        echo "$msg" >&2
        printf '%s %s\n' "$(date -u +%FT%TZ)" "$msg" >> "$LOG_DIR/refused.log" 2>/dev/null
        exit 2
    fi
    echo "runme: taking over a stale lock (pid $holder is gone) (T-3574)" >&2
    rm -rf "$RUNME_LOCK"
    mkdir "$RUNME_LOCK" 2>/dev/null || { echo "runme: could not take the lock at $RUNME_LOCK. Nothing was applied." >&2; exit 2; }
fi
RUNME_LOCK_HELD=1
echo "$$" > "$RUNME_LOCK/pid"
trap release_lock EXIT
RUNME_LOG="$LOG_DIR/runme-$(date -u +%Y%m%dT%H%M%SZ)-$$.log"
if : > "$RUNME_LOG" 2>/dev/null; then
    ln -sfn "$(basename "$RUNME_LOG")" "$LOG_DIR/latest.log" 2>/dev/null || true
    exec > >(tee -a "$RUNME_LOG") 2>&1
    # The rc line is the reader's success/failure signal; print it on every exit path.
    echo "$RUNME_LOG" > "$RUNME_LOCK/log"
    trap 'rc=$?; release_lock; printf "\n=== runme.sh finished rc=%s at %s — log: %s ===\n" "$rc" "$(date -u +%FT%TZ)" "$RUNME_LOG"; runme_notice finish "$rc"' EXIT
else
    LOG_NOTE="${LOG_NOTE:+$LOG_NOTE; }could not create any log file — output is terminal-only"
    RUNME_LOG=""
fi
printf '=== runme.sh start %s  args=[%s]  uid=%s  head=%s ===\n' \
    "$(date -u +%FT%TZ)" "$RUNME_ARGS" "$(id -u)" "$(git -C "$PROJECT_ROOT" rev-parse --short HEAD 2>/dev/null || echo '?')"
[ -n "$RUNME_LOG" ] && printf 'log: %s\n' "$RUNME_LOG"
# T-3884: tell the main session a run started (and, from the EXIT trap, that it finished) through the
# local sidecar receiver, which wakes an idle agent and survives a session restart; an agent-held watch
# was the only trigger and missed two runs on 2026-11-29. Bounded, best effort: never changes the rc.
# Seam (fixtures only): RUNME_NOTICE_CMD.
seam NOTICE_CMD RUNME_NOTICE_CMD "python3 $PROJECT_ROOT/scripts/lib/runme-notice.py"
NOTICE_TIMEOUT_S="${RUNME_NOTICE_TIMEOUT_S:-15}"
RUNME_RUN_ID="$(basename "${RUNME_LOG:-none}" .log)"
runme_notice() {  # <start|finish> [rc]
    [ -n "$RUNME_LOG" ] || return 0
    # finish: posted after the 'finished rc=' line and silent, so that line stays the log's last
    if timeout "$NOTICE_TIMEOUT_S" $NOTICE_CMD --event "$1" --run-id "$RUNME_RUN_ID" --log "$RUNME_LOG" ${2:+--rc "$2"} </dev/null >/dev/null 2>&1; then
        [ "$1" = finish ] || printf 'notice: %s posted to the main session (T-3884)\n' "$1"
    else
        [ "$1" = finish ] || printf 'notice: %s NOT posted to the main session (the run is unaffected) (T-3884)\n' "$1"
    fi
    return 0
}
runme_notice start
[ -n "$LOG_NOTE" ] && printf 'note: %s\n' "$LOG_NOTE"

# Refuse rather than half-apply. A partial application is worse than none: it
# leaves the host in a state nobody described, and the operator believes it ran.
# T-3443: a FIXTURE run may opt out (RUNME_FIXTURE=1 plus RUNME_FIXTURE_ALLOW_NONROOT=1).
# Safe because fixture mode aborts before reaching any real host default (T-3299),
# and needed because CI runners are not root: without it 76 fixture cases failed on
# this refusal there, so the guard layer stayed red for weeks for nothing they test.
FIXTURE_NONROOT=0
[ "${RUNME_FIXTURE:-0}" = "1" ] && [ "${RUNME_FIXTURE_ALLOW_NONROOT:-0}" = "1" ] && FIXTURE_NONROOT=1
if [ "$DRY_RUN" = "0" ] && [ -z "$DECIDE" ] && [ "$DISABLE_MISMATCH" = "0" ] && [ "$(id -u)" != "0" ] && [ "$FIXTURE_NONROOT" = "0" ]; then
    echo "runme: needs root (these write to /etc/cron.d). Nothing was applied." >&2
    echo "       Run:  sudo ./runme.sh          (or ./runme.sh --dry-run to preview)" >&2
    exit 2
fi

DONE=0; SKIPPED=0; FAILED=0
# T-3606: HELD = the action correctly refused to act because a safety condition is not met yet
# (e.g. an inbox reader has not passed the cut). Listed and counted, but not a failure: there
# is nothing to remediate, it resolves when the condition does.
HELD=0
INSTALLED_NAMES=()   # basenames this run is responsible for

say()  { printf '%s\n' "$*"; }
head2() { printf '\n\033[1m%s\033[0m\n' "$*"; }

# ---------------------------------------------------------------------------
# KILL SWITCH — `runme.sh --sidecar-delivery off|on --why "<reason>"` (T-3438;
# OQ-e ruled A, SI-23). Flips delivery on EVERY sidecar in the host's admin-socket
# list, each flip read back by the client (`admin delivery ... --all --list`), and
# runs nothing else. Off stops new hand-overs within one tick; mail keeps arriving
# and is stored. Seams (fixtures only): RUNME_SIDECAR_TL, RUNME_SIDECAR_ADMIN_LIST.
# ---------------------------------------------------------------------------
if [ -n "$SIDECAR_DELIVERY" ]; then
    seam SC_TL RUNME_SIDECAR_TL "$(command -v termlink || echo /root/.cargo/bin/termlink)"
    seam SC_ADMIN_LIST RUNME_SIDECAR_ADMIN_LIST "$PROJECT_ROOT/.context/working/sidecar-admin-sockets.list"
    head2 "Kill switch: sidecar delivery $SIDECAR_DELIVERY on every listed sidecar (T-3438)"
    if [ -z "$SIDECAR_WHY" ]; then say "  FAILED  --why \"<reason>\" is required (the reason is logged on each sidecar)"; exit 1; fi
    if [ ! -s "$SC_ADMIN_LIST" ]; then say "  FAILED  no sidecars listed in $SC_ADMIN_LIST (W1 not provisioned?) — nothing switched"; exit 1; fi
    if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would set delivery $SIDECAR_DELIVERY on: $(tr '\n' ' ' < "$SC_ADMIN_LIST")"; exit 0; fi
    if "$SC_TL" sidecar admin delivery "$SIDECAR_DELIVERY" --why "$SIDECAR_WHY" --all --list "$SC_ADMIN_LIST"; then
        say "  OK      delivery $SIDECAR_DELIVERY on every listed sidecar, each read back"; exit 0
    else
        say "  FAILED  at least one sidecar did not confirm delivery $SIDECAR_DELIVERY (lines above name it)"; exit 1
    fi
fi

# install_crontab <source-basename> <installed-path>
# Installs a git-tracked crontab, then VERIFIES the installed copy matches source.
install_crontab() {
    local src=".context/cron/$1" dest="$2"
    INSTALLED_NAMES+=("$(basename "$dest")")
    if [ ! -r "$src" ]; then
        say "  FAILED  source missing: $src"; FAILED=$((FAILED+1)); return
    fi
    if [ -f "$dest" ] && cmp -s "$src" "$dest"; then
        say "  skip    already installed and identical: $dest"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would install $src -> $dest"; DONE=$((DONE+1)); return
    fi
    if ! cp "$src" "$dest"; then
        say "  FAILED  could not copy $src -> $dest"; FAILED=$((FAILED+1)); return
    fi
    chmod 644 "$dest" 2>/dev/null || true
    # Verify rather than assume. cp can succeed onto a full disk or a read-only
    # remount and still leave the destination wrong.
    if cmp -s "$src" "$dest"; then
        say "  OK      installed and verified: $dest"; DONE=$((DONE+1))
    else
        say "  FAILED  copied but destination does not match source: $dest"; FAILED=$((FAILED+1))
    fi
}

# ---------------------------------------------------------------------------
# ACTION 1 — notify-rail cron (T-3050 supervisor + T-3051 liveness canary)
#
# The arc-003 deterministic wake rail was measured dark for 82 days (T-3049):
# nothing started it and nothing noticed. The supervisor is the trigger it never
# had (autostart + self-heal, every 5 min); the canary is independent detection
# for when the supervisor cannot fix it. Until these are installed the rail stays
# alive only for as long as the session that started it by hand, and dies on
# reboot.
#
# No cron reload is needed — cron re-reads /etc/cron.d within a minute. (Note
# `systemctl reload cron` is NOT valid on this host: "Job type reload is not
# applicable for unit cron.service".)
# ---------------------------------------------------------------------------
head2 "1. Cron installs (notify-rail T-3050/T-3051/T-3068, arc-claim-drift T-3288, session-leak T-3296)"
install_crontab notify-sidecar-supervisor.crontab "$CRON_DIR/termlink-notify-sidecar-supervisor"
install_crontab notify-sidecar-canary.crontab     "$CRON_DIR/termlink-notify-sidecar-canary"

# T-3068 — the WAKE trigger (path A). Without this the rail delivers and
# confirms, but nothing reads the flag durably: the consumers this starts are
# the only thing that climbs L2 -> L3, and only cron restarts them after a
# reboot or a crash. Proven live before being offered here: a real message
# produced stage=delivered from both sidecars and then stage=read
# (evidence=wake-consumer) from the supervised consumer, correctly signed as the
# receiving agent, with no runaway.
install_crontab notify-wake-supervisor.crontab    "$CRON_DIR/termlink-notify-wake-supervisor"

# T-3288 — the only place arc-003's "no silent loss" and arc-004's push-wake
# claims can be re-verified. CI skips both provers (no hub, no key), and the
# host's other guard-layer run is WARN-tier only, so without this daily job
# nothing re-checks a closed arc's claim unless someone runs it by hand.
install_crontab arc-claim-drift-canary.crontab    "$CRON_DIR/termlink-arc-claim-drift-canary"

# T-3296 (T-3291 S4) — daily detection for the session leak: zombie register
# sessions and orphaned data sockets, both invisible for weeks before T-3291.
install_crontab session-leak-canary.crontab       "$CRON_DIR/termlink-session-leak-canary"

# T-3551 (SEV-1 T-3549, operator ruling A) — hourly: a registered session carrying
# another project's variables, or a project variable in the tmux server's global env.
install_crontab env-leak-canary.crontab           "$CRON_DIR/termlink-env-leak-canary"

# T-3425 (operator ruling A) — `/` lost its execute bits on 2026-10-12 (an agent's
# `tmux -S /proc/<pid>/cwd`) and the host could not boot. Checks at boot and hourly
# that `/` is a 755 root-owned directory; alerts only, never repairs.
install_crontab root-mode-canary.crontab          "$CRON_DIR/termlink-root-mode-canary"

# T-3310 (arc-012 step 5, D1 backstop) — fires if the hub opts out of "forever
# needs an owner", or is still not enforcing it after 2026-11-15; files one task.
install_crontab forever-owner-canary.crontab      "$CRON_DIR/termlink-forever-owner-canary"
install_crontab agent-send-suites-canary.crontab  "$CRON_DIR/termlink-agent-send-suites-canary"
install_crontab vector-index-canary.crontab       "$CRON_DIR/termlink-vector-index-canary"

# T-3466 (R5b, T-2250 GO) — daily rollup of this host's telemetry to telemetry:daily.
install_crontab telemetry-rollup.crontab          "$CRON_DIR/termlink-telemetry-rollup"

# T-3491 — daily zombie-session reap (same code as action 7), before the session-leak canary.
install_crontab zombie-reap.crontab               "$CRON_DIR/termlink-zombie-reap"

# T-3432 (arc-011 FX-5 ruling C) — daily: files sent as ordinary messages outside the artifact path.
install_crontab file-shaped-posts-canary.crontab  "$CRON_DIR/termlink-file-shaped-posts-canary"

# T-3383 (arc-011 PH-0 6.2.1.a (1)) — per-minute hub outage sampler for the H-1 / PN-1 re-check,
# plus its 15-min liveness canary (a dead collector would silently shorten the 7-day run).
install_crontab hub-outage-collector.crontab     "$CRON_DIR/termlink-hub-outage-collector"

# T-3917 (operator ruling A, 2026-12-06) — the release canary's daily run now carries
# --fail-sweep (the guard layer's FAIL class, reported by name). This crontab was installed
# before runme existed and was never in this list, so a change to it had no way to /etc/cron.d.
install_crontab release-publication-canary.crontab "$CRON_DIR/termlink-release-publication-canary"

# T-3435 (arc-011 PH-2 row P3, OQ-f ruling D+) — supervision for project sidecars:
# the systemd template unit (Restart=always, starts only while the project's
# SIDECAR_KEEP_RUNNING is on and it was not explicitly stopped), the settings dir
# for per-project env files (written in row P7), and the 10-minute cron backstop
# that repairs THROUGH systemd and records each time it had to act. Installing
# these starts nothing: no project is configured until row P7.
# Seams (fixtures only): RUNME_SIDECAR_UNIT_DIR, RUNME_SIDECAR_ENV_DIR,
# RUNME_SIDECAR_SYSTEMCTL, RUNME_SIDECAR_SYSTEMD_RUN.
seam SC_UNIT_DIR RUNME_SIDECAR_UNIT_DIR "/etc/systemd/system"
seam SC_ENV_DIR RUNME_SIDECAR_ENV_DIR "/etc/termlink-sidecar"
seam SC_SYSTEMCTL RUNME_SIDECAR_SYSTEMCTL "systemctl"
seam SC_SYSTEMD_RUN RUNME_SIDECAR_SYSTEMD_RUN "/run/systemd/system"
install_sidecar_supervision() {
    local src="systemd-templates/termlink-sidecar@.service" dest="$SC_UNIT_DIR/termlink-sidecar@.service"
    if [ -d "$SC_ENV_DIR" ]; then
        say "  skip    settings dir exists: $SC_ENV_DIR"; SKIPPED=$((SKIPPED+1))
    elif [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would create $SC_ENV_DIR (0755)"; DONE=$((DONE+1))
    elif install -d -m 0755 "$SC_ENV_DIR" && [ -d "$SC_ENV_DIR" ]; then
        say "  OK      created and verified: $SC_ENV_DIR"; DONE=$((DONE+1))
    else
        say "  FAILED  could not create $SC_ENV_DIR"; FAILED=$((FAILED+1))
    fi
    if [ ! -d "$SC_SYSTEMD_RUN" ]; then
        say "  skip    no systemd on this host: the cron backstop is the sidecar supervisor"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ ! -r "$src" ]; then
        say "  FAILED  source missing: $src"; FAILED=$((FAILED+1)); return
    fi
    if [ -f "$dest" ] && cmp -s "$src" "$dest"; then
        say "  skip    already installed and identical: $dest"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would install $src -> $dest and daemon-reload"; DONE=$((DONE+1)); return
    fi
    if ! cp "$src" "$dest" || ! chmod 644 "$dest" || ! cmp -s "$src" "$dest"; then
        say "  FAILED  could not install $dest"; FAILED=$((FAILED+1)); return
    fi
    if ! "$SC_SYSTEMCTL" daemon-reload; then
        say "  FAILED  installed $dest but daemon-reload failed"; FAILED=$((FAILED+1)); return
    fi
    # Verify systemd itself now knows the template, not only that the file exists.
    if "$SC_SYSTEMCTL" cat termlink-sidecar@verify.service >/dev/null 2>&1; then
        say "  OK      installed, reloaded and verified: $dest"; DONE=$((DONE+1))
    else
        say "  FAILED  $dest installed but systemd does not resolve termlink-sidecar@<project>"; FAILED=$((FAILED+1))
    fi
}
install_sidecar_supervision
install_crontab sidecar-backstop.crontab          "$CRON_DIR/termlink-sidecar-backstop"

# T-3443 (operator ruling, decision 5 B): this host no longer expects the legacy
# push-wake rail armed (--expect-armed dropped); agents not expected armed are named
# in .context/checks/waker-not-expected-allowlist. Revisit at arc-011 W2.
install_crontab waker-liveness-canary.crontab     "$CRON_DIR/termlink-waker-liveness-canary"
# T-2985 (value review C-19): a FIRING/ERRORING/STALE canary files a de-duplicated task daily.
install_crontab canary-escalation.crontab         "$CRON_DIR/termlink-canary-escalation"
# T-3799 (operator yes 2026-11-15): weekly trim of target/debug when no build runs.
install_crontab target-cache-trim.crontab         "$CRON_DIR/termlink-target-cache-trim"

# T-3858 / T-3859 (operator "A", 2026-11-24) — nightly test + clippy on the ring20 build pool, only through
# scripts/pool-run.sh, which refuses unless ring20's code matches the reviewed pins. Results are advisory.
install_crontab pool-run.crontab                  "$CRON_DIR/termlink-pool-run"

# ---------------------------------------------------------------------------
# ACTION 1b — the background-class env line on every other installed crontab (T-3615)
#
# Every .context/cron/*.crontab now sets TERMLINK_WORKER_CLASS=background, so the
# termlink calls a cron job makes are attributed `background` in the invocation
# audit instead of `unknown` (measured 2026-10-28: 88% of .107's attributed rows
# were `unknown`, nearly all such loops). Action 1 reinstalls the crontabs it
# manages; this one covers the rest (heartbeat, presence-sweep, the canaries
# installed by hand). It only touches an installed copy that differs from its
# source by EXACTLY that one line; any other difference is left alone and named,
# because that drift is not this action's to settle. A crontab that is not
# installed at all stays that way (check-cron-install-drift reports it).
# Idempotent: identical -> skip. Verified byte-for-byte after each copy.
# Seam: RUNME_CRON_DIR (shared with action 1).
# ---------------------------------------------------------------------------
resync_background_class_crontabs() {
    local f dest n=0 left=""
    for f in .context/cron/*.crontab; do
        grep -qx 'TERMLINK_WORKER_CLASS=background' "$f" || continue
        dest="$(sed -n 's/^# Installed to: *\([^ ]*\).*/\1/p' "$f" | head -1)"
        [ -n "$dest" ] || continue
        dest="$CRON_DIR/$(basename "$dest")"
        [ -f "$dest" ] || continue
        cmp -s "$f" "$dest" && continue
        if ! grep -vx 'TERMLINK_WORKER_CLASS=background' "$f" | cmp -s - "$dest"; then
            left="$left $(basename "$dest")"; continue
        fi
        INSTALLED_NAMES+=("$(basename "$dest")")
        if [ "$DRY_RUN" = "1" ]; then
            say "  [DRY]   would add the background-class line: $f -> $dest"; n=$((n+1)); continue
        fi
        cp "$f" "$dest" 2>/dev/null; chmod 644 "$dest" 2>/dev/null || true
        if cmp -s "$f" "$dest"; then
            n=$((n+1))
        else
            say "  FAILED  copied but destination does not match source: $dest"; FAILED=$((FAILED+1))
        fi
    done
    [ -n "$left" ] && say "  note    left alone (differ from source by more than the class line):$left"
    if [ "$n" -gt 0 ]; then
        if [ "$DRY_RUN" = "1" ]; then DONE=$((DONE+1))
        else say "  OK      $n installed crontab(s) now carry TERMLINK_WORKER_CLASS=background, each verified identical to source"; DONE=$((DONE+1)); fi
    else
        say "  skip    every installed crontab already carries the background-class line"; SKIPPED=$((SKIPPED+1))
    fi
}

head2 "1b. Background-class line on the other installed crontabs (T-3615)"
resync_background_class_crontabs

# close_task <T-ID> <reason>
# Closes a task the operator has ALREADY approved closing, then VERIFIES it
# landed in completed/ with status work-completed.
close_task() {
    # $3 (optional) names the ONE bypass the operator approved; default --skip-acceptance-criteria.
    # Allow-listed: never --force, never a bypass nobody ruled on (T-4074: T-1799's self-deferral).
    # $3 may list several space-separated bypasses; each must be on the allow-list.
    # --skip-sovereignty is allowed for an operator-owned task the operator ruled closed
    # (T-4074 decision 13, T-1420: operator "yes" 2026-12-25) — he runs this script himself.
    local id="$1" reason="$2" flag="${3:---skip-acceptance-criteria}" done_f act_f f finalize=0
    local -a flags raw
    read -r -a raw <<< "$flag"
    for f in "${raw[@]}"; do
        case "$f" in
            --skip-acceptance-criteria|--skip-self-deferral|--skip-sovereignty) flags+=("$f") ;;
            --finalize-partial) finalize=1 ;;
            *) say "  FAILED  $id: bypass '$f' is not on action 2's allow-list (nothing run)"; FAILED=$((FAILED+1)); return ;;
        esac
    done
    if [ "$finalize" = 1 ] && [[ " ${flags[*]} " != *" --skip-acceptance-criteria "* ]]; then
        say "  FAILED  $id: --finalize-partial needs --skip-acceptance-criteria in the same row (nothing run)"; FAILED=$((FAILED+1)); return
    fi
    done_f=$(ls "$TASKS_DIR"/completed/"$id"-*.md 2>/dev/null | head -1)
    if [ -n "$done_f" ] && grep -q '^status: work-completed' "$done_f"; then
        say "  skip    already closed: $id"; SKIPPED=$((SKIPPED+1)); return
    fi
    act_f=$(ls "$TASKS_DIR"/active/"$id"-*.md 2>/dev/null | head -1)
    if [ -z "$act_f" ]; then
        say "  FAILED  $id is in neither active/ nor completed/"; FAILED=$((FAILED+1)); return
    fi
    # T-2940 R2 (T-1419): --finalize-partial (runme's own token, never passed to fw) marks a ruling that
    # closes a partial-complete task with its Human box unticked: the close is re-run with
    # --skip-acceptance-criteria and fw's T-1559 recheck archives it. Without the token it waits.
    if grep -q '^status: work-completed' "$act_f" && [ "$finalize" != 1 ]; then
        say "  skip    already work-completed (partial-complete, Human ACs the operator's): $id"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would close $id ($flag: $reason)"; DONE=$((DONE+1)); return
    fi
    : > /tmp/.runme-close-"$id"
    # T-3275: fw refuses captured -> work-completed ("Invalid transition"); a
    # captured task must pass through started-work first. Measured on the
    # operator's first run: T-3132 and T-3130 failed exactly this way.
    if grep -q '^status: captured' "$act_f"; then
        "$FW" task update "$id" --status started-work >>/tmp/.runme-close-"$id" 2>&1
    fi
    # Narrow bypass: only the one gate the operator approved skipping —
    # not the deprecated blanket --force, which would also skip verification.
    "$FW" task update "$id" --status work-completed "${flags[@]}" --reason "$reason" >>/tmp/.runme-close-"$id" 2>&1
    done_f=$(ls "$TASKS_DIR"/completed/"$id"-*.md 2>/dev/null | head -1)
    # --finalize-partial: a first close that landed partial-complete is re-run once to archive it.
    if [ -z "$done_f" ] && [ "$finalize" = 1 ] && grep -q '^status: work-completed' "$act_f" 2>/dev/null; then
        "$FW" task update "$id" --status work-completed "${flags[@]}" --reason "$reason" >>/tmp/.runme-close-"$id" 2>&1
        done_f=$(ls "$TASKS_DIR"/completed/"$id"-*.md 2>/dev/null | head -1)
    fi
    # Verify the result, not fw's exit code: the close must be visible on disk.
    if [ -n "$done_f" ] && grep -q '^status: work-completed' "$done_f"; then
        say "  OK      closed and verified: $id"; DONE=$((DONE+1))
    elif [ "$finalize" = 1 ]; then
        say "  FAILED  $id: --finalize-partial was ruled but the task is not in completed/ (fw output: /tmp/.runme-close-$id)"
        FAILED=$((FAILED+1))
    elif grep -q '^status: work-completed' "$act_f" 2>/dev/null; then
        # T-4074 (T-1420, T-1885): the framework keeps a work-completed task with unticked
        # Human ACs in active/ (partial-complete). That is the correct landing, not a failure.
        say "  OK      work-completed, partial-complete (Human ACs stay the operator's): $id"; DONE=$((DONE+1))
    else
        say "  FAILED  $id did not land in completed/ as work-completed (fw output: /tmp/.runme-close-$id)"
        FAILED=$((FAILED+1))
    fi
}

# ---------------------------------------------------------------------------
# ACTION 2 — closures the operator has ALREADY approved (T-3272, T-3276)
#
# One "T-ID|reason" per entry. A closure belongs here only when the operator has
# approved it and the approval is recorded in the task's Updates; completion then
# needs a bypass of the approved AC (--skip-acceptance-criteria), which the agent
# cannot run, so the operator does, by running this script. Remove entries once the
# log shows them closed (a finished action is removed, CLAUDE.md runme rule).
# History: T-3132/T-3128/T-3130 (SQ-3) closed 2026-09-30, log runme-20260930T103733Z.
# RUNME_TEST_CLOSES is a FIXTURE seam (newline-separated entries), never set by hand;
# when SET (even empty) it replaces the real list (T-3592), like RUNME_TEST_APPROVED_DECISIONS.
# T-3592 stage 4 group A (operator "proceed as suggested", 2026-10-26; approval recorded in
# each task's Updates with the evidence): criteria already satisfied, close approved.
# A1 T-1696, A2 T-3052, A3 T-1691, A5 T-1635 closed 2026-10-27 (logs runme-20261027T111448Z,
# runme-20261027T140637Z) and removed.
# ---------------------------------------------------------------------------
# An optional third field names a different approved bypass ("T-ID|reason|--skip-self-deferral").
# T-2013 (T-3592 A6) closed earlier and showed "already closed"; T-1799 (operator "A" 2026-12-24 via T-4074,
# --skip-self-deferral, AEF T-5827 class) closed 2026-12-24, log runme-20261224T124058Z. Both removed.
# T-1420: operator "B" 2026-12-25 (T-4074 decision 13) ran in runme-20261225T124602Z: work-completed with both
# bypasses logged; it stays in active/ as partial-complete until the operator ticks its 2 Human ACs. Removed.
# T-1885: operator "A" 2026-12-25 (T-4074 decision 14) ran in runme-20261225T130357Z: work-completed,
# partial-complete (1 Human AC the operator's). Removed.
# T-3654: operator "A" 2026-12-25 (T-4074 decision 17) ran in runme-20261225T174150Z: work-completed, partial-complete;
# the 7 dormant projects are carried by T-4093. Removed.
# T-1429: operator "proceed as suggested" 2026-12-25 (T-4074 decision 18) ran in runme-20261225T185522Z:
# work-completed, partial-complete; leftovers carried by T-4094. Removed.
# T-1432: operator "A" 2026-12-25 (T-4074 decision 20) ran in runme-20261225T193311Z: work-completed,
# partial-complete. Removed.
# T-2550: operator "A" 2026-12-25 (T-4074 decision 23) ran in runme-20261225T210425Z: work-completed,
# partial-complete. Removed.
# T-1633: operator "do as suggested" = A, 2026-12-25 (T-4074 decision 24) ran in runme-20261225T212600Z:
# work-completed, partial-complete. Removed.
# T-2567: operator "A" 2026-12-25 (T-4074 decision 25): force -1 when truncated; built by T-4095.
APPROVED_CLOSES=(
    "T-2567|operator A 2026-12-25 (T-4074 decision 25): force exit_code -1 whenever truncated; caller audit, code change and test carried by T-4095|--skip-sovereignty"
)
# T-1419: operator A 2026-12-27 (T-2940 R2) ran in runme-20261227T084125Z: closed and verified. Removed.
if [ -n "${RUNME_TEST_CLOSES+x}" ]; then
    APPROVED_CLOSES=()
    [ -n "$RUNME_TEST_CLOSES" ] && mapfile -t APPROVED_CLOSES <<< "$RUNME_TEST_CLOSES"
fi
if [ "${#APPROVED_CLOSES[@]}" -gt 0 ]; then
    head2 "2. Approved closures"
    for entry in "${APPROVED_CLOSES[@]}"; do
        [ -n "$entry" ] || continue
        rest="${entry#*|}"
        if [[ "$rest" == *"|--"* ]]; then
            close_task "${entry%%|*}" "${rest%|*}" "${rest##*|}"
        else
            close_task "${entry%%|*}" "$rest"
        fi
    done
fi

# ---------------------------------------------------------------------------
# ACTION 2b — hand human-owned tasks back to the agent (T-3592 stage 1; operator
# ruling A, 2026-10-26, recorded in T-3592 ## Decisions)
#
# These tasks are owner: human only because the old rule sent every `### Human`
# criterion to the operator; none of them has an open `### Human` criterion. Human
# ownership is protected (R-033) and the bypass is refused to agents, so the
# operator carries out the recorded ruling by running this script. Excluded on
# purpose: tasks whose close confirms an act in the world (T-2858, T-2938, T-2939,
# T-3178), work addressed to the operator (T-3578, T-3259, T-3315, T-2994) and
# inceptions (the GO/NO-GO is the operator's). Verified on disk: owner: agent.
# Idempotent: already agent-owned or no longer active => skip.
# RUNME_TEST_HANDBACKS is a FIXTURE seam; when SET (even empty) it replaces the list.
# ---------------------------------------------------------------------------
HANDBACKS=(T-1428 T-1451 T-1665 T-1723 T-212 T-2271 T-2371 T-2534 T-2541 T-2586
           T-2696 T-2700 T-2701 T-2704 T-2878 T-2916 T-2917 T-2993 T-3040 T-3100
           T-3107 T-3109 T-3110 T-3111 T-3112 T-3114 T-3115 T-3118 T-3119 T-3120
           T-3121 T-3122 T-3123 T-3124 T-3125 T-3126 T-3179 T-3180 T-3181 T-3182
           T-3183 T-3188 T-3250)
# T-3800 (operator ruling 2026-11-15, recorded in T-3800 ## Decisions): a task whose remaining
# act-in-the-world step the agent measured as done, AND that an independent reviewer passed per
# the review protocol, is the agent's to close. These four were excluded above for exactly that
# reason; each now carries the measurement and two PASS verdicts in its Updates
# (docs/reports/T-3800-reviews/). Handed back here, the agent closes them through the normal gate.
# Round 1 (T-2858 T-2938 T-2939 T-3178) handed back 2026-11-15T20:22Z and closed (a9a3c8320); removed.
# Round 2 (T-1632 T-2258 T-3685) handed back 2026-11-15T22:19Z (runme-20261115T221921Z log); the
# close then went partial-complete (open act-in-the-world Human criterion, pending AEF T-5171),
# which resets owner: human by design, so re-handing them would only churn. Removed.
HANDBACKS_T3800=()
if [ -n "${RUNME_TEST_HANDBACKS+x}" ]; then
    HANDBACKS=() HANDBACKS_T3800=()
    [ -n "$RUNME_TEST_HANDBACKS" ] && read -r -a HANDBACKS <<< "$RUNME_TEST_HANDBACKS"
fi
# Fixture seam for 2c alone (when SET, even empty, it replaces the T-3800 list).
if [ -n "${RUNME_TEST_HANDBACKS_T3800+x}" ]; then
    HANDBACKS_T3800=()
    [ -n "$RUNME_TEST_HANDBACKS_T3800" ] && read -r -a HANDBACKS_T3800 <<< "$RUNME_TEST_HANDBACKS_T3800"
fi

handback_task() {  # <T-ID> [reason]
    local id="$1" f reason="${2:-T-3592 stage 1, operator ruling A 2026-10-26: no open Human criterion}"
    f=$(ls "$TASKS_DIR"/active/"$id"-*.md 2>/dev/null | head -1)
    if [ -z "$f" ]; then
        say "  skip    $id is no longer active"; SKIPPED=$((SKIPPED+1)); return
    fi
    if grep -q '^owner: agent' "$f"; then
        say "  skip    $id already owner: agent"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would hand $id back to owner: agent"; DONE=$((DONE+1)); return
    fi
    "$FW" task update "$id" --owner agent --skip-human-ownership \
        --reason "$reason" >>/tmp/.runme-handback-"$id" 2>&1
    if grep -q '^owner: agent' "$f"; then
        say "  OK      handed back and verified: $id owner: agent"; DONE=$((DONE+1))
    else
        say "  FAILED  $id still not owner: agent (fw output: /tmp/.runme-handback-$id)"; FAILED=$((FAILED+1))
    fi
}

if [ "${#HANDBACKS[@]}" -gt 0 ]; then
    head2 "2b. Hand ${#HANDBACKS[@]} human-owned tasks with no Human criterion back to the agent (T-3592, ruling A)"
    for id in "${HANDBACKS[@]}"; do handback_task "$id"; done
fi
if [ "${#HANDBACKS_T3800[@]}" -gt 0 ]; then
    head2 "2c. Hand ${#HANDBACKS_T3800[@]} measured-and-reviewed tasks back to the agent to close (T-3800, operator ruling 2026-11-15)"
    for id in "${HANDBACKS_T3800[@]}"; do
        handback_task "$id" "T-3800, operator ruling 2026-11-15: remaining act-in-the-world step measured as done, independent review PASS (docs/reports/T-3800-reviews)"
    done
fi

# ---------------------------------------------------------------------------
# ACTION 2d — declare the GO build links on CLOSED building tasks (T-3944)
#
# The audit flags a GO inception until some task names it on a related_tasks: line
# (go-scope-unpropagated, criterion 4). docs/reports/T-3944-go-build-links.md section A
# lists, per inception, the task that by its own name or body builds that GO. The five
# still open were linked in the session; these 50 are closed records, which the agent
# may not edit (closed-record gate T-4285), so the operator applies them by running this.
# Each entry is "BUILDER|INCEPTION". The ONLY change is adding INCEPTION to the builder's
# one related_tasks: line ([] -> [INC]; [a, b] -> [a, b, INC], quoting kept). Idempotent:
# a builder that already names INCEPTION is a skip. Verified on disk per entry; any other
# related_tasks: shape is FAILED, never guessed. Remove the list once the log shows rc=0.
# RUNME_TEST_GO_LINKS is a FIXTURE seam; when SET (even empty) it replaces the real list.
# ---------------------------------------------------------------------------
GO_LINKS=(
    "T-3908|T-3903" "T-3147|T-3144" "T-2915|T-2828" "T-2703|T-2702" "T-2699|T-2698"
    "T-2695|T-2694" "T-2691|T-2690" "T-2684|T-2683" "T-2480|T-2477" "T-2420|T-2419"
    "T-2384|T-2380" "T-1636|T-1635" "T-973|T-972"   "T-3897|T-3896" "T-3176|T-3170"
    "T-2679|T-2678" "T-2479|T-2476" "T-2432|T-2430" "T-2426|T-2425" "T-2394|T-2393"
    "T-2349|T-2348" "T-2230|T-2229" "T-2103|T-2089" "T-1832|T-1830" "T-1255|T-1253"
    "T-1102|T-1101" "T-1131|T-1071" "T-1134|T-1070" "T-1026|T-1025" "T-986|T-984"
    "T-981|T-980"   "T-987|T-959"   "T-987|T-942"   "T-989|T-951"   "T-988|T-946"
    "T-964|T-690"   "T-535|T-534"   "T-961|T-292"   "T-288|T-287"   "T-285|T-283"
    "T-234|T-232"   "T-210|T-207"   "T-211|T-206"   "T-150|T-149"   "T-080|T-066"
    "T-014|T-013"   "T-077|T-008"   "T-022|T-007"   "T-015|T-006"   "T-016|T-005"
    "T-016|T-004"   "T-018|T-003"
)
if [ -n "${RUNME_TEST_GO_LINKS+x}" ]; then
    GO_LINKS=()
    [ -n "$RUNME_TEST_GO_LINKS" ] && read -r -a GO_LINKS <<< "$RUNME_TEST_GO_LINKS"
fi

go_link() {  # <BUILDER> <INCEPTION>
    local b="$1" inc="$2" f line new tmp
    f=$(ls "$TASKS_DIR"/completed/"$b"-*.md "$TASKS_DIR"/active/"$b"-*.md 2>/dev/null | head -1)
    [ -n "$f" ] || { say "  FAILED  $b: no task file in completed/ or active/"; FAILED=$((FAILED+1)); return; }
    [ "$(grep -c '^related_tasks:' "$f")" = 1 ] || { say "  FAILED  $b: not exactly one related_tasks: line"; FAILED=$((FAILED+1)); return; }
    line=$(grep -m1 '^related_tasks:' "$f")
    if printf '%s\n' "$line" | grep -Eq "(^|[^0-9-])${inc}([^0-9]|\$)"; then
        say "  skip    $b already names $inc"; SKIPPED=$((SKIPPED+1)); return
    fi
    case "$line" in
        'related_tasks: []') new="related_tasks: [$inc]" ;;
        'related_tasks: ["'*'"]') new="${line%]}, \"$inc\"]" ;;
        'related_tasks: ['*']') new="${line%]}, $inc]" ;;
        *) say "  FAILED  $b: related_tasks: shape not understood ($line); nothing changed"; FAILED=$((FAILED+1)); return ;;
    esac
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would link $b -> $inc ($new)"; DONE=$((DONE+1)); return
    fi
    tmp="$f.t3944.$$"
    awk -v old="$line" -v new="$new" 'done!=1 && $0==old {print new; done=1; next} {print}' "$f" > "$tmp" \
        && chmod --reference="$f" "$tmp" 2>/dev/null; mv "$tmp" "$f"
    if [ "$(grep -m1 '^related_tasks:' "$f")" = "$new" ]; then
        say "  OK      linked and verified: $b related_tasks names $inc"; DONE=$((DONE+1))
    else
        say "  FAILED  $b: related_tasks: does not read '$new' after the write"; FAILED=$((FAILED+1))
    fi
}

if [ "${#GO_LINKS[@]}" -gt 0 ]; then
    head2 "2d. Declare ${#GO_LINKS[@]} GO build links on closed building tasks (T-3944; docs/reports/T-3944-go-build-links.md section A)"
    for pair in "${GO_LINKS[@]}"; do go_link "${pair%%|*}" "${pair##*|}"; done
fi

# ---------------------------------------------------------------------------
# ACTION 3 — inception decisions the operator has ALREADY made (T-3285)
#
# One "T-ID|verdict|rationale" per entry (verdict: go | no-go | defer). An entry
# belongs here only when the operator stated the ruling and it is recorded in the
# task's Updates. Recording it is Tier 0 (human authority), so the operator carries
# it out by running this script. Verified on disk: the task file must then carry
# "**Decision**: <VERDICT>". Remove the entry once the log shows it recorded.
# RUNME_TEST_APPROVED_DECISIONS is a FIXTURE seam; when SET (even empty) it
# replaces the real list, so fixtures never touch a real task.
# ---------------------------------------------------------------------------
# T-3284 = go recorded 2026-09-30 (log runme-20260930T185754Z, rc=0)
# T-3291 = go recorded 2026-09-30 (log runme-20260930T215045Z, rc=0)
# T-3302 = go, T-3006 = no-go, T-3200 = no-go recorded 2026-10-01 (log runme-20261001T132546Z, rc=0)
# T-3304 = go recorded 2026-10-01 (log runme-20261001T193212Z, rc=0)
# T-3319 = go recorded 2026-10-02 (log runme-20261002T175105Z, rc=0)
APPROVED_DECISIONS=()
if [ -n "${RUNME_TEST_APPROVED_DECISIONS+x}" ]; then
    APPROVED_DECISIONS=()
    [ -n "$RUNME_TEST_APPROVED_DECISIONS" ] && mapfile -t APPROVED_DECISIONS <<< "$RUNME_TEST_APPROVED_DECISIONS"
fi

# record_decision <T-ID> <verdict> <rationale>
record_decision() {
    local id="$1" verdict="$2" why="$3" f want
    want="$(printf '%s' "$verdict" | tr '[:lower:]' '[:upper:]')"
    case "$verdict" in go|no-go|defer) : ;; *) say "  FAILED  $id: verdict must be go/no-go/defer (got '$verdict')"; FAILED=$((FAILED+1)); return ;; esac
    f=$(ls "$TASKS_DIR"/active/"$id"-*.md "$TASKS_DIR"/completed/"$id"-*.md 2>/dev/null | head -1)
    [ -n "$f" ] || { say "  FAILED  $id: no task file in active/ or completed/"; FAILED=$((FAILED+1)); return; }
    if grep -q "^\*\*Decision\*\*: $want\$" "$f"; then
        say "  skip    already recorded: $id = $verdict"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would record $id = $verdict"; DONE=$((DONE+1)); return
    fi
    # T-973: decide refuses without a review marker, which `fw task review` creates. The
    # operator running this script IS the human review (the ruling is recorded in the
    # task), so review runs here, then decide. Review's exit code is not trusted either
    # way — decide enforces the marker, and the on-disk check below is the verdict.
    "$FW" task review "$id" >/tmp/.runme-decide-"$id" 2>&1
    "$FW" inception decide "$id" "$verdict" --rationale "$why" >>/tmp/.runme-decide-"$id" 2>&1
    f=$(ls "$TASKS_DIR"/active/"$id"-*.md "$TASKS_DIR"/completed/"$id"-*.md 2>/dev/null | head -1)
    if [ -n "$f" ] && grep -q "^\*\*Decision\*\*: $want\$" "$f"; then
        say "  OK      recorded and verified: $id = $verdict"; DONE=$((DONE+1))
    else
        say "  FAILED  $id: decision not found in the task file after recording (fw output: /tmp/.runme-decide-$id)"
        FAILED=$((FAILED+1))
    fi
}

if [ "${#APPROVED_DECISIONS[@]}" -gt 0 ]; then
    head2 "3. Approved inception decisions"
    for entry in "${APPROVED_DECISIONS[@]}"; do
        [ -n "$entry" ] || continue
        e_id="${entry%%|*}"; rest="${entry#*|}"
        record_decision "$e_id" "${rest%%|*}" "${rest#*|}"
    done
fi

# ---------------------------------------------------------------------------
# ACTION 3b — finish an inception whose decision is recorded but whose close was blocked (T-3909)
#
# The operator rules in Watchtower; the decision is written, then the close runs through
# every gate. When a gate holds it, the page says "decision saved, completion blocked" and
# names `fw inception sweep <id>` for the operator's terminal: an agent session cannot close
# an operator-owned task (T-3586). Action 3 skips such a task (its Decision line exists).
# One "T-ID|where the ruling is recorded" per entry, added only after the agent fixed the
# blocker. Refused unless the task file already carries a GO or NO-GO Decision: this action
# never records a ruling, it only finishes one. Verified on disk: the task must be in
# completed/ with status work-completed. Remove the entry once the log shows it closed.
# RUNME_TEST_FINISH_DECIDED is a FIXTURE seam; when SET (even empty) it replaces the list.
# ---------------------------------------------------------------------------
# T-3903 = GO (Watchtower 2026-12-04T23:36:57Z, commit 980f59db8; blocked by an unqualified foreign
#   task id, fixed) closed 2026-12-05 (log runme-20261205T000413Z-2570903, rc=0) and removed.
# T-2875 = NO-GO (Watchtower 2026-12-24, commit b293ef40f; blocked by the self-deferral gate on the agent's
#   own note sentence, removed in 65244cf10) closed 2026-12-24 (log runme-20261224T142803Z-1468446, rc=0) and removed.
FINISH_DECIDED=()
if [ -n "${RUNME_TEST_FINISH_DECIDED+x}" ]; then
    FINISH_DECIDED=()
    [ -n "$RUNME_TEST_FINISH_DECIDED" ] && mapfile -t FINISH_DECIDED <<< "$RUNME_TEST_FINISH_DECIDED"
fi

# finish_decided <T-ID> <where the ruling is recorded>
finish_decided() {
    local id="$1" where="$2" done_f act_f
    done_f=$(ls "$TASKS_DIR"/completed/"$id"-*.md 2>/dev/null | head -1)
    if [ -n "$done_f" ] && grep -q '^status: work-completed' "$done_f"; then
        say "  skip    already closed: $id"; SKIPPED=$((SKIPPED+1)); return
    fi
    act_f=$(ls "$TASKS_DIR"/active/"$id"-*.md 2>/dev/null | head -1)
    if [ -z "$act_f" ]; then
        say "  FAILED  $id is in neither active/ nor completed/"; FAILED=$((FAILED+1)); return
    fi
    if ! grep -qE '^\*\*Decision\*\*: (GO|NO-GO)$' "$act_f"; then
        say "  FAILED  $id carries no recorded GO or NO-GO decision: nothing to finish, nothing run ($where)"; FAILED=$((FAILED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would finish the close of $id (decision already recorded: $where)"; DONE=$((DONE+1)); return
    fi
    "$FW" inception sweep "$id" >/tmp/.runme-sweep-"$id" 2>&1
    done_f=$(ls "$TASKS_DIR"/completed/"$id"-*.md 2>/dev/null | head -1)
    # Verify the result, not fw's exit code: the close must be visible on disk.
    if [ -n "$done_f" ] && grep -q '^status: work-completed' "$done_f"; then
        say "  OK      closed and verified: $id (decision was already recorded)"; DONE=$((DONE+1))
    else
        say "  FAILED  $id did not land in completed/ as work-completed; a gate still holds it (fw output: /tmp/.runme-sweep-$id)"
        FAILED=$((FAILED+1))
    fi
}

if [ "${#FINISH_DECIDED[@]}" -gt 0 ]; then
    head2 "3b. Finish inceptions already decided (T-3909)"
    for entry in "${FINISH_DECIDED[@]}"; do
        [ -n "$entry" ] && finish_decided "${entry%%|*}" "${entry#*|}"
    done
fi

# ---------------------------------------------------------------------------
# ACTION 4 — install the current termlink build into every termlink on this host
# (T-3287, widened by T-3289)
#
# ~/.cargo/bin/termlink is what the guard layer's provers, systemd, and the arc
# canary call. But it is NOT the only copy: /usr/local/bin/termlink and
# ~/.local/bin/termlink sat at 0.12.13 while cargo moved on, and 32 of the 33
# termlink cron jobs declare PATH=/usr/local/bin:... — so nearly every canary and
# the notify-rail sidecars executed six-day-stale code. check-installed-binary-drift
# reported "DRIFT: 0.12.13 0.12.21" and, being WARN-tier, nothing acted on it.
#
# Policy: ~/.cargo/bin is always installed. The other paths are REFRESHED only
# where a termlink already exists — this fixes stale copies without spreading new
# ones onto a host that never had them.
# Idempotent per path: skipped when it already reports the build's version AND
# accepts --no-create. Verified per path on disk after installing: the version
# matches, and a real `--resolve --no-create` probe against a throwaway HOME exits
# 3 (no key) WITHOUT writing one. Replacing a binary does not touch a process
# already running it (install unlinks + creates); crons pick the new one up on
# their next run. Restarting the hub / MCP server is a separate decision.
# Seams (fixtures only): RUNME_TERMLINK_SRC (built binary); RUNME_TERMLINK_DEST
# (ONE install path, as before) or RUNME_TERMLINK_DESTS (space-separated list,
# first = always-install, rest = refresh-if-present); RUNME_SKIP_BUILD=1.
# ---------------------------------------------------------------------------
seam TL_SRC RUNME_TERMLINK_SRC "$PROJECT_ROOT/target/local-fast/termlink"

# --- Cached builds (T-3292) -------------------------------------------------
# Builds dominated runme (11-32 min per run). Two causes, both fixed here:
#  * build.rs re-derives the version from git on EVERY commit (it watches
#    .git/logs/HEAD), so even a docs-only commit recompiled four crates and redid
#    `release`'s fat single-unit LTO link. runme now records the commit each build
#    came from and SKIPS cargo when nothing under crates/, Cargo.toml or Cargo.lock
#    changed since (committed or in the working tree). The installed version string
#    may then trail HEAD across docs-only commits — same code, by construction.
#  * `release` is lto=true + codegen-units=1. Host installs use `local-fast`
#    (thin LTO, 16 units, incremental). Published binaries (release.yml) keep
#    `release`.
# Seams (fixtures only): RUNME_CARGO, RUNME_BUILD_REPO, RUNME_BUILD_STAMP_DIR;
# RUNME_SKIP_BUILD=1 skips building entirely and treats outputs as current.
seam BUILD_STAMP_DIR RUNME_BUILD_STAMP_DIR "$PROJECT_ROOT/.context/working/runme-build-stamps"
seam BUILD_REPO RUNME_BUILD_REPO "$PROJECT_ROOT"
seam CARGO RUNME_CARGO "$(command -v cargo || echo "${HOME:-/root}/.cargo/bin/cargo")"
CODE_PATHS="crates Cargo.toml Cargo.lock"

build_is_current() {  # <label> <output-binary> -> 0 when <output> was built from the current code
    [ "${RUNME_SKIP_BUILD:-0}" = "1" ] && return 0
    local stamp="$BUILD_STAMP_DIR/$1" built head
    [ -x "$2" ] && [ -f "$stamp" ] || return 1
    built="$(cat "$stamp")"; head="$(git -C "$BUILD_REPO" rev-parse HEAD 2>/dev/null)" || return 1
    git -C "$BUILD_REPO" diff --quiet "$built" "$head" -- $CODE_PATHS 2>/dev/null || return 1
    [ -z "$(git -C "$BUILD_REPO" status --porcelain -- $CODE_PATHS 2>/dev/null)" ]
}

cached_build() {  # <label> <output-binary> <cargo args...> -> 0 built or current; 1 failed (counted)
    local label="$1" out="$2"; shift 2
    if build_is_current "$label" "$out"; then
        [ "${RUNME_SKIP_BUILD:-0}" = "1" ] || say "  cached  $label build is current (no change under crates/, Cargo.toml, Cargo.lock since $(cut -c1-9 "$BUILD_STAMP_DIR/$label")) — not rebuilding"
        return 0
    fi
    if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would build ($label): cargo $*"; return 0; fi
    local head t0; head="$(git -C "$BUILD_REPO" rev-parse HEAD 2>/dev/null)"; t0=$(date +%s)
    say "  build   ($label) cargo $*"
    if ! (cd "$PROJECT_ROOT" && "$CARGO" "$@") >"/tmp/.runme-build-$label.log" 2>&1; then
        say "  FAILED  $label build failed (see /tmp/.runme-build-$label.log)"; FAILED=$((FAILED+1)); return 1
    fi
    mkdir -p "$BUILD_STAMP_DIR" && printf '%s\n' "$head" > "$BUILD_STAMP_DIR/$label"
    say "  built   $label in $(( $(date +%s) - t0 ))s"
}
if [ -n "${RUNME_TERMLINK_DESTS:-}" ]; then
    TL_DESTS="$RUNME_TERMLINK_DESTS"
elif [ -n "${RUNME_TERMLINK_DEST:-}" ]; then
    TL_DESTS="$RUNME_TERMLINK_DEST"
else
    seam TL_DESTS RUNME_TERMLINK_DESTS "${HOME:-/root}/.cargo/bin/termlink /usr/local/bin/termlink ${HOME:-/root}/.local/bin/termlink"
fi

tl_accepts_no_create() {  # <binary> -> 0 if the flag is accepted and nothing is minted
    local bin="$1" h rc=0
    h="$(mktemp -d)" || return 1
    env -u TERMLINK_IDENTITY_FILE -u TERMLINK_IDENTITY_DIR HOME="$h" TERMLINK_AGENT_ID=runme-probe \
        "$bin" agent identity --resolve --no-create --json >/dev/null 2>&1 || rc=$?
    local minted=0; [ -e "$h/.termlink" ] && minted=1
    rm -rf "$h"
    [ "$rc" = "3" ] && [ "$minted" = "0" ]
}

install_termlink_to() {  # <dest> <want-version>
    local dest="$1" want="$2" have
    have="$("$dest" --version 2>/dev/null || true)"
    if [ "$have" = "$want" ] && tl_accepts_no_create "$dest"; then
        say "  skip    already installed: $dest ($have, accepts --no-create)"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would install $TL_SRC ($want) -> $dest (now: ${have:-absent})"; DONE=$((DONE+1)); return
    fi
    mkdir -p "$(dirname "$dest")"
    if ! install -m 755 "$TL_SRC" "$dest"; then
        say "  FAILED  could not install $TL_SRC -> $dest"; FAILED=$((FAILED+1)); return
    fi
    have="$("$dest" --version 2>/dev/null || true)"
    if [ "$have" = "$want" ] && tl_accepts_no_create "$dest"; then
        say "  OK      installed and verified: $dest ($have; --resolve --no-create exits 3, writes nothing)"; DONE=$((DONE+1))
    else
        say "  FAILED  installed $dest reports '${have:-nothing}' (want '$want') or rejects --no-create"; FAILED=$((FAILED+1))
    fi
}

install_termlink() {
    cached_build host "$TL_SRC" build --profile local-fast -p termlink || return
    if [ ! -x "$TL_SRC" ]; then
        if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would build and install $TL_SRC -> $TL_DESTS"; DONE=$((DONE+1)); return; fi
        say "  FAILED  built binary missing: $TL_SRC"; FAILED=$((FAILED+1)); return
    fi
    # T-3366: migrate hub.id with the NEW binary before it replaces the hub's (review r1 #4).
    adopt_hub_id "$TL_SRC" || { say "  FAILED  not installing: the new binary would refuse to start this hub"; FAILED=$((FAILED+1)); return; }
    local want dest first=1
    want="$("$TL_SRC" --version 2>/dev/null)"
    for dest in $TL_DESTS; do
        if [ "$first" = "1" ]; then
            first=0
        elif [ ! -e "$dest" ]; then
            say "  note    no termlink at $dest — not creating one (refresh-if-present)"
            continue
        fi
        install_termlink_to "$dest" "$want"
    done
}

# T-3366 (AL-17 legacy migration): a hub binary with T-3366 refuses to start beside existing
# state without hub.id (FCW-79). `adopt_hub_id [binary]` makes <binary> write hub.id (the
# current certificate's first 16 hex, the id every inbox already uses) and hub.signing.key,
# only on a pre-T-3366 directory; a directory with one file but not the other is refused by
# adopt-id itself (review T-3366 r1 #1). It runs (a) in step 4 with the NEWLY BUILT binary
# BEFORE it is installed at the hub's path, so a crash/auto-restart between install and step 5
# cannot start a binary that would refuse (review r1 #4), and (b) again before every restart.
# The running hub's served id is passed as --expect, so a differing id is never written; the
# key must be owned by the hub process's user (FCW-82 would refuse it otherwise). Sets HUB_ID0.
# Returns 1 (caller must not install/restart) when anything cannot be verified.
# A binary that predates T-3366 (clap: "unrecognized subcommand") has nothing to migrate.
seam HUB_RT RUNME_HUB_RUNTIME_DIR "/var/lib/termlink"
seam HUB_PROC RUNME_HUB_PROC "/proc"
seam HUB_SYSTEMCTL RUNME_HUB_SYSTEMCTL "systemctl"
HUB_UNIT=termlink-hub
adopt_hub_id() {
    local bin="${1:-$HUB_BIN}" help served sid_err out line pid kuid puid user
    HUB_ID0=""
    [ -d "$HUB_RT" ] || { say "  note    no hub runtime dir $HUB_RT — nothing to migrate"; return 0; }
    if ! help="$("$bin" hub adopt-id --help 2>&1)"; then
        case "$help" in
          *"unrecognized subcommand"*)
            say "  note    $bin has no 'hub adopt-id' (pre-T-3366): no hub.id needed"; return 0 ;;
        esac
        say "  FAILED  cannot tell whether $bin supports 'hub adopt-id': $(printf '%s' "$help" | tail -1)"; return 1
    fi
    # The id the RUNNING hub serves (review r1 #1d / r2 #4): --expect for the migration.
    served=""
    if [ -S "$HUB_RT/hub.sock" ]; then
        if served="$("$bin" sidecar hub-id --hub-socket "$HUB_RT/hub.sock" 2>"$HUB_RT/.runme-hubid.err")" && [[ "$served" =~ ^[0-9a-f]{16}$ ]]; then
            :
        elif grep -q "states no hub_id" "$HUB_RT/.runme-hubid.err" 2>/dev/null && [ ! -e "$HUB_RT/hub.cert.pem" ]; then
            served=""   # a socket-only legacy hub (no certificate): CR-6.42, the id is minted at random
            say "  note    the running hub states no id and has no certificate: a migration mints a RANDOM id (CR-6.42); peers will see a new id"
        else
            rm -f "$HUB_RT/.runme-hubid.err"
            say "  FAILED  the running hub's id cannot be read from $HUB_RT/hub.sock — not migrating blind"; return 1
        fi
        rm -f "$HUB_RT/.runme-hubid.err"
    elif [ ! -e "$HUB_RT/hub.id" ] && [ ! -e "$HUB_RT/.hub-identity.pending" ]; then
        say "  FAILED  the hub is not running, so the id it serves cannot be read; an unmigrated hub is not migrated blind (start it, then re-run)"; return 1
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   $(TERMLINK_RUNTIME_DIR="$HUB_RT" "$bin" hub adopt-id --dry-run ${served:+--expect "$served"} 2>&1 | head -1)"; return 0
    fi
    if ! out="$(TERMLINK_RUNTIME_DIR="$HUB_RT" "$bin" hub adopt-id ${served:+--expect "$served"} 2>&1)"; then
        say "  FAILED  hub adopt-id refused in $HUB_RT: $(printf '%s' "$out" | tail -1)"; return 1
    fi
    HUB_ID0="$(tr -d '\n' < "$HUB_RT/hub.id" 2>/dev/null)"
    if ! [[ "$HUB_ID0" =~ ^[0-9a-f]{16}$ ]] || [ ! -s "$HUB_RT/hub.signing.key" ]; then
        say "  FAILED  hub adopt-id ran but $HUB_RT/hub.id or hub.signing.key is not on disk"; HUB_ID0=""; return 1
    fi
    # The key must belong to the user the hub runs as (FCW-82): the running process, else the unit's User.
    kuid="$(stat -c %u "$HUB_RT/hub.signing.key")"
    pid="$("$HUB_SYSTEMCTL" show -p MainPID --value "$HUB_UNIT" 2>/dev/null)"
    if [ -n "$pid" ] && [ "$pid" != "0" ] && [ -d "$HUB_PROC/$pid" ]; then
        puid="$(stat -c %u "$HUB_PROC/$pid")"
    else
        user="$("$HUB_SYSTEMCTL" show -p User --value "$HUB_UNIT" 2>/dev/null)"
        puid="$(id -u "${user:-root}" 2>/dev/null)"
    fi
    if [ -z "$puid" ] || [ "$kuid" != "$puid" ]; then
        say "  FAILED  hub.signing.key is owned by uid $kuid but the hub runs as uid ${puid:-unknown} (it would refuse it, FCW-82)"; return 1
    fi
    while IFS= read -r line; do say "  adopt   $line"; done <<< "$out"
}

# ---------------------------------------------------------------------------
# 34. Move aside the test-fixture key card a mutant run left in the live hub's runtime dir (T-3822)
# Runs BEFORE action 4, so the card-aware hub installed and restarted by 4/5 never loads the fixture card.
# A T-3704 mutant run of a hub unit test wrote `key-cards.json` (one card `fx-a`, project `p`, key 01..01) and
# `key-card-check` (`off`) into /var/lib/termlink, because the agent shell exports TERMLINK_RUNTIME_DIR there. The
# running hub predates key cards, so nothing read them; a card-aware hub (P-31) would. Moved aside ONLY when every
# card is a fixture (agent `fx-*`), the admin log has no `key-card-put` / `key-card-mode` row, and the setting reads
# `off`; anything else is left untouched and said so. Idempotent: no store file -> skip. Verified on disk: both files
# gone from the runtime dir and present in the aside dir.
# Seams (fixtures only): RUNME_T3822_RT (the hub runtime dir).
# ---------------------------------------------------------------------------
seam T3822_RT RUNME_T3822_RT "/var/lib/termlink"

t3822_fixture_store() {  # 0 when every card in the store is a fixture card
    python3 - "$1" <<'PYEOF' 2>/dev/null
import json, sys
d = json.load(open(sys.argv[1]))
cards = d.get("cards", {})
sys.exit(0 if cards and all(k.startswith("fx-") and c.get("agent", "").startswith("fx-") for k, c in cards.items()) else 1)
PYEOF
}

t3822_move_aside() {
    local store="$T3822_RT/key-cards.json" mode="$T3822_RT/key-card-check" aside="$T3822_RT/t3822-stray-test-fixtures"
    if [ ! -e "$store" ]; then
        say "  skip    no key-card store in $T3822_RT (nothing stray)"; SKIPPED=$((SKIPPED+1)); return
    fi
    if ! t3822_fixture_store "$store"; then
        say "  skip    $store holds non-fixture cards: real cards, left untouched"; SKIPPED=$((SKIPPED+1)); return
    fi
    if grep -qE '"event":"key-card-(put|mode)"' "$T3822_RT/rpc-admin.jsonl" 2>/dev/null; then
        say "  FAILED  the admin log records a card write: not a stray fixture; inspect $store by hand"; FAILED=$((FAILED+1)); return
    fi
    if [ -e "$mode" ] && [ "$(tr -d '[:space:]' < "$mode")" != "off" ]; then
        say "  FAILED  $mode is not 'off': inspect by hand before anything moves"; FAILED=$((FAILED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would move $store and $mode to $aside"; DONE=$((DONE+1)); return
    fi
    mkdir -p "$aside" && mv "$store" "$aside/" && { [ ! -e "$mode" ] || mv "$mode" "$aside/"; }
    if [ ! -e "$store" ] && [ ! -e "$mode" ] && [ -e "$aside/key-cards.json" ]; then
        say "  OK      stray fixture card store moved to $aside (the hub's card store is empty, the check unset = off)"; DONE=$((DONE+1))
    else
        say "  FAILED  move of the stray key-card files did not complete (see $aside)"; FAILED=$((FAILED+1))
    fi
}

head2 "34. Move aside the test-fixture key card in the live hub dir (T-3822)"
t3822_move_aside

head2 "4. termlink binary — every copy on this host (T-3287, T-3289)"
install_termlink

# ---------------------------------------------------------------------------
# ACTION 4e settings — a named termlink RELEASE on .107 (T-3698, arc-011 plan P-8).
# Defined here, before 4b, because once a release is selected 4b must restart the W1
# units onto the release, not onto the dev build of action 4. The action runs as 4e,
# after 4d; its comment block there says what it does.
# REL_TAG names the release to run. Empty = list-only (nothing installed, nothing restarted).
#   install or upgrade: set it to the new tag once G-1 cuts the release.
#   rollback:           set it back to the tag every run prints as `previous`.
# Seams (fixtures only): RUNME_REL_TAG, RUNME_REL_ROOT, RUNME_REL_INSTALLER,
#   RUNME_REL_BASE_URL, RUNME_REL_STATE.
# ---------------------------------------------------------------------------
REL_TAG="${RUNME_REL_TAG-}"
seam REL_ROOT RUNME_REL_ROOT "/usr/local/lib/termlink/releases"
seam REL_INSTALLER RUNME_REL_INSTALLER "$PROJECT_ROOT/install.sh"
seam REL_BASE_URL RUNME_REL_BASE_URL ""
seam REL_STATE RUNME_REL_STATE "$PROJECT_ROOT/.context/working/release-install"
REL_CUR_BIN="$REL_ROOT/current/bin/termlink"

# ---------------------------------------------------------------------------
# ACTION 4b — restart the W1 pair's sidecars onto the installed binary (T-3647)
#
# Installing a binary does not change a process already running it (action 4 says so).
# The W1 sidecars (systemd units) keep the old code until restarted, so a sidecar
# feature (T-3646: the pinned main's liveness note + alarm) stays dark after install.
# Idempotent: a unit whose running executable IS the installed binary (same inode,
# `-ef`) is skipped. Verified after restart: unit active and the new main process
# runs the installed binary. A unit that is not running is skipped (W1 not provisioned).
# Seams (fixtures only): RUNME_W1_UNITS, RUNME_W1_SYSTEMCTL, RUNME_W1_PROC, RUNME_W1_BIN.
# ---------------------------------------------------------------------------
seam W1_UNITS RUNME_W1_UNITS "termlink-sidecar@010-termlink--claude-termlink.service termlink-sidecar@010-termlink--claude-termlink-alt.service"
seam W1_SYSTEMCTL RUNME_W1_SYSTEMCTL "systemctl"
seam W1_PROC RUNME_W1_PROC "/proc"
seam W1_BIN RUNME_W1_BIN "${HOME:-/root}/.cargo/bin/termlink"
# T-3698: once 4e has selected a release, the W1 units run it (their SIDECAR_BIN is current/bin/termlink).
[ -n "$REL_TAG" ] && [ -x "$REL_CUR_BIN" ] && W1_BIN="$REL_CUR_BIN"
# T-3845: "runs the installed binary" = the same file, or a copy with identical content at another path
# (the unit's SIDECAR_BIN may name /root/.local/bin/termlink, which runme installs from the same build).
w1_same_bin() { [ "$1" -ef "$2" ] || cmp -s "$1" "$2"; }
w1_restart_onto_binary() {
    local unit pid i
    for unit in $W1_UNITS $(p36a_units); do
        pid="$($W1_SYSTEMCTL show -p MainPID --value "$unit" 2>/dev/null)"
        if [ -z "$pid" ] || [ "$pid" = "0" ]; then
            say "  skip    $unit not running (W1 not provisioned here, or stopped on purpose)"; SKIPPED=$((SKIPPED+1)); continue
        fi
        if w1_same_bin "$W1_PROC/$pid/exe" "$W1_BIN"; then
            say "  skip    $unit already runs the installed binary (pid $pid)"; SKIPPED=$((SKIPPED+1)); continue
        fi
        # T-3713: 4b runs after 4e now; with a release pinned, 4e owns the units (never move them off it here)
        if [ -n "$REL_TAG" ]; then
            say "  skip    $unit runs release $REL_TAG (4e owns it)"; SKIPPED=$((SKIPPED+1)); continue
        fi
        if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would restart $unit (pid $pid runs older code)"; DONE=$((DONE+1)); continue; fi
        if w1_restart_unit "$unit"; then
            say "  OK      $unit restarted and verified: active, pid $W1_PID runs the installed binary"; DONE=$((DONE+1))
        else
            say "  FAILED  $W1_WHY"; FAILED=$((FAILED+1))
        fi
    done
}
# w1_restart_unit <unit>: restart, then wait for an active unit whose main process runs the installed
# binary. 0 = verified (pid in W1_PID); 1 = not (reason in W1_WHY). Shared by 4b and 4c (T-3651).
w1_restart_unit() {
    local unit="$1" pid="" i
    W1_PID=""; W1_WHY=""
    if ! $W1_SYSTEMCTL restart "$unit"; then W1_WHY="systemctl restart $unit"; return 1; fi
    for i in 1 2 3 4 5 6 7 8 9 10; do
        pid="$($W1_SYSTEMCTL show -p MainPID --value "$unit" 2>/dev/null)"
        [ -n "$pid" ] && [ "$pid" != "0" ] && w1_same_bin "$W1_PROC/$pid/exe" "$W1_BIN" && break
        [ "${RUNME_FIXTURE:-0}" = "1" ] || sleep 1
    done
    W1_PID="$pid"
    if [ "$($W1_SYSTEMCTL is-active "$unit" 2>/dev/null)" = "active" ] && w1_same_bin "$W1_PROC/$pid/exe" "$W1_BIN"; then return 0; fi
    W1_WHY="$unit after restart: not active or not on the installed binary (pid ${pid:-none})"; return 1
}
# T-3703 (P-31 roll-out order): 4b runs AFTER 5, so the hub serves the revocation list before any sidecar
# with the revocation pull starts (a new sidecar against the old hub would read "hub predates revocation list").

# ---------------------------------------------------------------------------
# ACTION 4c — re-pin the W1 pair's main, audited (T-3651; T-3359 operator ruling C)
#
# Who is "main" lives in `book.main` of each W1 sidecar config (/etc/termlink-sidecar/<agent>.json).
# Changing it by hand leaves no record, so it is done here, and ONLY to a value the operator has
# recorded below. Empty (the default) = list-only: every run prints each sidecar's current pin and
# changes nothing. To re-pin: set W1_REPIN_MAIN="<agent>|<who decided, and where it is recorded>",
# run /opt/termlink/runme.sh, then empty it again (leaving it set is harmless: re-runs skip).
# Refused before any change when <agent> is not this agent or a peer in EVERY config (the sidecar
# would refuse to start on such a book). Per sidecar: back up the config (<cfg>.bak-<UTC>), write
# the new pin, restart through the same path as 4b, then verify `sidecar status` reports the pin.
# Skip when the config AND the live status already name it. One JSONL line per changing run goes
# to the audit log (time, from, to, recorded, outcome), failed attempts included.
# Action 17's provisioning keeps an existing pin (T-3651), so it does not revert this one.
# Seams (fixtures only): RUNME_W1_REPIN_MAIN, RUNME_W1_CONF_DIR, RUNME_W1_SOCK_DIR,
#   RUNME_W1_STATUS_TL, RUNME_W1_PIN_AUDIT (plus 4b's RUNME_W1_UNITS/SYSTEMCTL/PROC/BIN).
# ---------------------------------------------------------------------------
# The recorded operator re-pin: "<agent>|<who, date, where recorded>". Empty = list-only.
W1_REPIN_MAIN="${RUNME_W1_REPIN_MAIN-}"
seam W1_CONF_DIR RUNME_W1_CONF_DIR "/etc/termlink-sidecar"
seam W1_SOCK_DIR RUNME_W1_SOCK_DIR "/var/lib/termlink/sidecar"
# The P-36a table (action 17a), defined here because action 17 reads it for the pair's address book.
# Rows, in the ruled order: <project id>|<project directory>|<agent ids>. Each is added on the project's own report.
P36A_PROJECTS_DEFAULT="117-android-game-player|/opt/117-android-game-player|claude-117
832-Workflow-designer|/opt/832-Workflow-designer|claude-832-designer"
# The daily canary pair (action 43, T-3361; operator ruling A, 2026-12-12): two root sidecars on the real hub whose
# sessions run as the test user. Its units are read by 35 (encryption key, key card) and 4b (installed binary)
# through p36a_units, once action 43 has provisioned them (their settings files exist).
CANARY_PROJECT="termlink-canary"
CANARY_PAIR="testdev-canary-a testdev-canary-b"
seam CANARY_ROOT RUNME_CANARY_ROOT "/var/lib/termlink-canary"
seam CANARY_USER RUNME_CANARY_USER "testdev"
# p36a_units: the systemd unit of every agent id in the table that action 17a has provisioned (its settings file
# exists in $W1_CONF_DIR). Read by 35 (encryption key and key card: without a card the hub lists the sidecar's own
# reads as "claimed: no key card" and its reader check fails, operator run 2026-12-11 15:01Z) and by 4b (installed
# binary). A project never provisioned contributes nothing.
p36a_units() {
    local row proj agents a out=""
    while IFS= read -r row; do
        row="${row#"${row%%[![:space:]]*}"}"
        case "$row" in ""|"#"*) continue ;; esac
        proj="${row%%|*}"; agents="${row##*|}"
        for a in $agents; do
            [ -r "$W1_CONF_DIR/$proj--$a.env" ] && out="$out${out:+ }termlink-sidecar@$proj--$a.service"
        done
    done <<< "${RUNME_P36A_PROJECTS-$P36A_PROJECTS_DEFAULT}"
    for a in $CANARY_PAIR; do
        [ -r "$W1_CONF_DIR/$CANARY_PROJECT--$a.env" ] && out="$out${out:+ }termlink-sidecar@$CANARY_PROJECT--$a.service"
    done
    printf '%s' "$out"
}
# The status socket of a unit's agent: in the socket directory its settings file names (the canary pair has its
# own), else the shared one.
unit_status_sock() {  # <settings file> <agent>
    local rt; rt="$(sed -n 's/^TERMLINK_RUNTIME_DIR=//p' "$1" 2>/dev/null | tail -1)"
    if [ -n "$rt" ] && [ "$rt" != "$HUB_RT" ] && [ -d "$rt/sidecar" ]; then echo "$rt/sidecar/$2.status.sock"
    else echo "$W1_SOCK_DIR/$2.status.sock"; fi
}
seam W1_STATUS_TL RUNME_W1_STATUS_TL "$W1_BIN"
seam W1_PIN_AUDIT RUNME_W1_PIN_AUDIT "$PROJECT_ROOT/.context/audits/w1-main-repins.jsonl"
w1_agent_of() { local a="${1#termlink-sidecar@010-termlink--}"; echo "${a%.service}"; }
w1_conf_main() { python3 -c 'import json,sys; m=(json.load(open(sys.argv[1])).get("book") or {}).get("main"); print(m or "")' "$1" 2>/dev/null; }
w1_conf_knows() { python3 -c 'import json,sys; c=json.load(open(sys.argv[1])); sys.exit(0 if sys.argv[2]==c.get("agent") or sys.argv[2] in (c.get("book") or {}).get("peers",{}) else 1)' "$1" "$2" 2>/dev/null; }
w1_conf_write_main() { python3 -c 'import json,os,sys
p,to=sys.argv[1:3]; c=json.load(open(p)); c.setdefault("book",{})["main"]=to; t=p+".tmp.%d"%os.getpid()
open(t,"w").write(json.dumps(c,indent=2,sort_keys=True)); os.chmod(t,os.stat(p).st_mode&0o7777); os.replace(t,p)' "$1" "$2"; }
w1_live_main() {  # <agent>: the pin the running sidecar reports, empty if it cannot be read
    local out
    out="$(TERMLINK_SIDECAR_STATUS_SOCKET="$W1_SOCK_DIR/$1.status.sock" $W1_STATUS_TL sidecar status --json 2>/dev/null)"
    printf '%s' "$out" | python3 -c 'import json,sys; v=json.load(sys.stdin); print(((v.get("main") or {}).get("pinned") or "") if v.get("ok") else "")' 2>/dev/null
}
w1_repin_main() {
    local to="${W1_REPIN_MAIN%%|*}" rec="" unit a cfg cur live bak i got outcome="ok" from="" n=0 nfail=0
    [ "$W1_REPIN_MAIN" = "${W1_REPIN_MAIN#*|}" ] || rec="${W1_REPIN_MAIN#*|}"
    for unit in $W1_UNITS; do
        a="$(w1_agent_of "$unit")"; cfg="$W1_CONF_DIR/$a.json"
        if [ ! -f "$cfg" ]; then say "  skip    $a: no config at $cfg (W1 not provisioned here)"; SKIPPED=$((SKIPPED+1)); continue; fi
        cur="$(w1_conf_main "$cfg")"
        if [ -z "$to" ]; then
            say "  list    $a: main pinned to ${cur:-<none>} (no re-pin recorded; nothing changed)"; SKIPPED=$((SKIPPED+1)); continue
        fi
        if ! w1_conf_knows "$cfg" "$to"; then
            say "  FAILED  re-pin refused: $to is neither $a nor a peer in $cfg; nothing changed"; FAILED=$((FAILED+1)); return
        fi
    done
    [ -n "$to" ] || return 0
    if [ -z "$rec" ]; then
        say "  FAILED  re-pin refused: W1_REPIN_MAIN names no recorder (\"<agent>|<who, where recorded>\"); nothing changed"; FAILED=$((FAILED+1)); return
    fi
    for unit in $W1_UNITS; do
        a="$(w1_agent_of "$unit")"; cfg="$W1_CONF_DIR/$a.json"
        [ -f "$cfg" ] || continue
        cur="$(w1_conf_main "$cfg")"; live="$(w1_live_main "$a")"
        if [ "$cur" = "$to" ] && [ "$live" = "$to" ]; then
            say "  skip    $a: main already pinned to $to (config and live status)"; SKIPPED=$((SKIPPED+1)); continue
        fi
        if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would re-pin $a main ${cur:-<none>} -> $to and restart $unit"; DONE=$((DONE+1)); continue; fi
        n=$((n+1)); from="$from${from:+,}$a=${cur:-none}"
        if [ "$cur" != "$to" ]; then
            bak="$cfg.bak-$(date -u +%Y%m%dT%H%M%SZ)"
            if ! cp -p "$cfg" "$bak"; then say "  FAILED  $a: cannot back up $cfg; not changed"; FAILED=$((FAILED+1)); nfail=$((nfail+1)); continue; fi
            if ! w1_conf_write_main "$cfg" "$to" || [ "$(w1_conf_main "$cfg")" != "$to" ]; then
                say "  FAILED  $a: $cfg does not read back main=$to (backup at $bak)"; FAILED=$((FAILED+1)); nfail=$((nfail+1)); continue
            fi
        fi
        if ! w1_restart_unit "$unit"; then say "  FAILED  $W1_WHY"; FAILED=$((FAILED+1)); nfail=$((nfail+1)); continue; fi
        got=""
        for i in 1 2 3 4 5 6 7 8 9 10; do got="$(w1_live_main "$a")"; [ "$got" = "$to" ] && break; nap 1; done
        if [ "$got" = "$to" ]; then
            say "  OK      $a: main re-pinned ${cur:-<none>} -> $to; $unit restarted (pid $W1_PID) and status reports $to"; DONE=$((DONE+1))
        else
            say "  FAILED  $a: after restart status reports main=${got:-<unreadable>}, not $to"; FAILED=$((FAILED+1)); nfail=$((nfail+1))
        fi
    done
    [ "$n" -gt 0 ] || return 0
    [ "$nfail" = 0 ] || outcome="failed"
    if mkdir -p "$(dirname "$W1_PIN_AUDIT")" && python3 -c 'import json,sys; print(json.dumps(dict(zip(["ts","from","to","recorded","outcome","log"],sys.argv[1:]))))' \
        "$(date -u +%FT%TZ)" "$from" "$to" "$rec" "$outcome" "${RUNME_LOG:-}" >> "$W1_PIN_AUDIT"; then
        say "  audit   appended to $W1_PIN_AUDIT ($outcome)"
    else
        say "  FAILED  cannot append the re-pin audit line to $W1_PIN_AUDIT"; FAILED=$((FAILED+1))
    fi
}
head2 "4c. W1 pinned main — list, or re-pin to the recorded agent (T-3651)"
w1_repin_main

# ---------------------------------------------------------------------------
# ACTION 4d — give the W1 sidecars their project, so their main-lease view works (T-3654)
#
# The sidecar reads the project's main lease (`main:<project>` at the hub) only when it knows the
# project: `main_project` in its JSON config, else $TERMLINK_MAIN_PROJECT (daemon.rs). Without it
# `sidecar status` reports main.lease.state=unknown ("no main_project configured") and the pull
# gate never engages. The env file /etc/termlink-sidecar/<instance>.env is the unit's
# EnvironmentFile, and arc011-w1-provision.sh (action 17) writes the same line last, so the two
# never fight. Per sidecar: back up the env file (<env>.bak-<UTC>), drop any other
# TERMLINK_MAIN_PROJECT line, append ours, read it back, restart through 4b's w1_restart_unit,
# then verify status reports main.lease.state held or vacant (anything else is FAILED, with why).
# Idempotent: env already right and live state held|vacant => skip. Env right but the live
# sidecar has no project (it predates the line) => restart only. Env right, project set, state
# unknown for another reason (hub down) => FAILED without a restart (a restart would not help).
# Seams (fixtures only): RUNME_W1_MAIN_PROJECT (plus 4b/4c's W1 seams).
# ---------------------------------------------------------------------------
seam W1_MAIN_PROJECT RUNME_W1_MAIN_PROJECT "010-termlink"
w1_instance_of() { local i="${1#termlink-sidecar@}"; echo "${i%.service}"; }
w1_live_lease() {  # <agent>: "<state>|<project or empty>|<why>"; "unreadable||..." if status cannot be read
    local out
    out="$(TERMLINK_SIDECAR_STATUS_SOCKET="$W1_SOCK_DIR/$1.status.sock" $W1_STATUS_TL sidecar status --json 2>/dev/null)"
    printf '%s' "$out" | python3 -c 'import json,sys
try: v=json.load(sys.stdin)
except Exception: print("unreadable||status did not answer JSON"); sys.exit()
if not v.get("ok"): print("unreadable||status not ok"); sys.exit()
l=(v.get("main") or {}).get("lease") or {}
print("%s|%s|%s" % (l.get("state") or "absent", l.get("project") or "", l.get("why") or ""))' 2>/dev/null || echo "unreadable||python3"
}
w1_env_has_project() { grep -qx "TERMLINK_MAIN_PROJECT=$W1_MAIN_PROJECT" "$1" && [ "$(grep -c '^TERMLINK_MAIN_PROJECT=' "$1")" = 1 ]; }
w1_env_write_project() {  # <env file>: same mode, atomic
    local f="$1" t="$1.tmp.$$"
    { grep -v '^TERMLINK_MAIN_PROJECT=' "$f"; echo "TERMLINK_MAIN_PROJECT=$W1_MAIN_PROJECT"; } > "$t" \
        && chmod "$(stat -c %a "$f")" "$t" && mv -f "$t" "$f"
}
w1_set_main_project() {
    local unit a env live state proj why changed bak i
    for unit in $W1_UNITS; do
        a="$(w1_agent_of "$unit")"; env="$W1_CONF_DIR/$(w1_instance_of "$unit").env"
        if [ ! -f "$env" ]; then say "  skip    $a: no settings at $env (W1 not provisioned here)"; SKIPPED=$((SKIPPED+1)); continue; fi
        live="$(w1_live_lease "$a")"; state="${live%%|*}"; proj="${live#*|}"; why="${proj#*|}"; proj="${proj%%|*}"
        if w1_env_has_project "$env"; then
            case "$state" in
                # T-3818: all four lease states the sidecar defines (lease.rs:99, B-25) prove the lease is READ, which is
                # what this action checks. "lapsed" only means the main session has been idle past its renewal window
                # (seen 2026-11-17 19:17Z while the main session waited on the operator); it renews on the next activity.
                held|vacant|lapsed|provisional) say "  skip    $a: project $W1_MAIN_PROJECT set and status reports main.lease.state=$state"; SKIPPED=$((SKIPPED+1)); continue ;;
            esac
            if [ -n "$proj" ]; then
                say "  FAILED  $a: project $proj set but main.lease.state=$state ($why); not restarted, a restart would not fix that"; FAILED=$((FAILED+1)); continue
            fi
            changed=0
        else
            changed=1
        fi
        if [ "$DRY_RUN" = "1" ]; then
            if [ "$changed" = 1 ]; then say "  [DRY]   would set TERMLINK_MAIN_PROJECT=$W1_MAIN_PROJECT in $env and restart $unit"
            else say "  [DRY]   would restart $unit (its running sidecar has no project; state=$state)"; fi
            DONE=$((DONE+1)); continue
        fi
        if [ "$changed" = 1 ]; then
            bak="$env.bak-$(date -u +%Y%m%dT%H%M%SZ)"
            if ! cp -p "$env" "$bak"; then say "  FAILED  $a: cannot back up $env; not changed"; FAILED=$((FAILED+1)); continue; fi
            if ! w1_env_write_project "$env" || ! w1_env_has_project "$env"; then
                say "  FAILED  $a: $env does not read back TERMLINK_MAIN_PROJECT=$W1_MAIN_PROJECT (backup at $bak)"; FAILED=$((FAILED+1)); continue
            fi
        fi
        if ! w1_restart_unit "$unit"; then say "  FAILED  $W1_WHY"; FAILED=$((FAILED+1)); continue; fi
        # The lease reader's first read lands within one interval (15 s); allow two.
        for i in $(seq 1 30); do
            live="$(w1_live_lease "$a")"; state="${live%%|*}"
            case "$state" in held|vacant|lapsed|provisional) break ;; esac
            nap 1
        done
        why="${live#*|}"; why="${why#*|}"
        case "$state" in
            held|vacant|lapsed|provisional) say "  OK      $a: TERMLINK_MAIN_PROJECT=$W1_MAIN_PROJECT; $unit restarted (pid $W1_PID); main.lease.state=$state"; DONE=$((DONE+1)) ;;
            *) say "  FAILED  $a: after restart main.lease.state=$state${why:+ ($why)}, not a lease state (held, vacant, lapsed, provisional)"; FAILED=$((FAILED+1)) ;;
        esac
    done
}
head2 "4d. W1 sidecars know their project, so main.lease is read (T-3654)"
w1_set_main_project

# ---------------------------------------------------------------------------
# ACTION 4f — forward-once field trial on the W1 pair (T-3669, arc-011 P-30; operator ruling A
# 2026-12-10: "A", a field trial on this project's own two sidecars).
#
# With `<store>/forward-on` present, a W1 sidecar whose agent is NOT main passes role mail to the
# agent that holds the main lease, once, and tells the sender which main has it. Accepting a
# forward needs no switch. Declared state below: `on` creates the file for every W1 unit, `off`
# removes it (the way back: set FWD_TRIAL_STATE to off and run this script; or delete the file,
# it is read at every tick, no restart). Nothing is restarted either way.
#
# `on` is all-or-nothing: every unit must first show, in its own status, (a) a forward section
# from the build that has the hold after a start (`holding_for_first_lease_read`), and (b) a
# main lease it reads (held, vacant, lapsed or provisional). One unit that does not => HELD for
# all, nothing created. Idempotent: file present and status says on => skip. Verified from the
# running sidecar, not from the file: after the change `main.forward.on` must read back.
# Seams (fixtures only): RUNME_FWD_TRIAL_STATE (plus the W1 seams of 4b..4d).
# ---------------------------------------------------------------------------
seam FWD_TRIAL_STATE RUNME_FWD_TRIAL_STATE "on"
fwd_env_get() { sed -n "s/^$2=//p" "$1" 2>/dev/null | tail -1; }
fwd_flag_of() {  # <env file>: the switch file of that sidecar, empty if the env names no store or agent
    local st ag; st="$(fwd_env_get "$1" TERMLINK_SIDECAR_STORE)"; ag="$(fwd_env_get "$1" AGENT)"
    [ -n "$st" ] && [ -n "$ag" ] && echo "$st/sidecar/$ag/forward-on"
}
fwd_live() {  # <agent>: "<on|off|absent|unreadable>|<has hold: yes|no>|<lease state>"
    local out
    out="$(TERMLINK_SIDECAR_STATUS_SOCKET="$W1_SOCK_DIR/$1.status.sock" $W1_STATUS_TL sidecar status --json 2>/dev/null)"
    printf '%s' "$out" | python3 -c 'import json,sys
try: v=json.load(sys.stdin)
except Exception: print("unreadable|no|"); sys.exit()
if not v.get("ok"): print("unreadable|no|"); sys.exit()
m=v.get("main") or {}; f=m.get("forward"); l=m.get("lease") or {}
if not isinstance(f, dict): print("absent|no|%s" % (l.get("state") or "absent")); sys.exit()
print("%s|%s|%s" % ("on" if f.get("on") is True else "off", "yes" if "holding_for_first_lease_read" in f else "no", l.get("state") or "absent"))' 2>/dev/null || echo "unreadable|no|"
}
fwd_wait_live() {  # <agent> <on|off>: 0 when status reports it within a few seconds (the flag is read per call)
    local i
    for i in 1 2 3 4 5; do [ "$(fwd_live "$1" | cut -d'|' -f1)" = "$2" ] && return 0; nap 1; done
    return 1
}
fwd_trial() {
    local unit a env flag live on hold lease ready=1 any=0
    case "$FWD_TRIAL_STATE" in on|off) ;; *) say "  FAILED  FWD_TRIAL_STATE is '$FWD_TRIAL_STATE'; it must be on or off"; FAILED=$((FAILED+1)); return ;; esac
    # pass 1 (on only): every unit must be ready, or nothing is created
    if [ "$FWD_TRIAL_STATE" = on ]; then
        for unit in $W1_UNITS; do
            a="$(w1_agent_of "$unit")"; env="$W1_CONF_DIR/$(w1_instance_of "$unit").env"
            [ -f "$env" ] || continue
            any=1; flag="$(fwd_flag_of "$env")"
            live="$(fwd_live "$a")"; on="${live%%|*}"; hold="$(echo "$live" | cut -d'|' -f2)"; lease="$(echo "$live" | cut -d'|' -f3)"
            if [ -z "$flag" ]; then say "  HELD    $a: $env names no store or agent, so its switch file is unknown"; ready=0; continue; fi
            if [ "$on" = unreadable ]; then say "  HELD    $a: its status does not answer, so readiness cannot be checked"; ready=0; continue; fi
            if [ "$on" = absent ] || [ "$hold" != yes ]; then say "  HELD    $a: the running sidecar predates the forward build with the hold after a start; install and restart it first (actions 4, 4b)"; ready=0; continue; fi
            case "$lease" in held|vacant|lapsed|provisional) ;; *) say "  HELD    $a: it does not read the main lease (main.lease.state=$lease), so it could not tell who is main"; ready=0 ;; esac
        done
        if [ "$any" = 1 ] && [ "$ready" = 0 ]; then
            say "  HELD    forwarding is not switched on for any W1 sidecar until every one of them is ready (nothing changed)"; HELD=$((HELD+1)); return
        fi
    fi
    for unit in $W1_UNITS; do
        a="$(w1_agent_of "$unit")"; env="$W1_CONF_DIR/$(w1_instance_of "$unit").env"
        if [ ! -f "$env" ]; then say "  skip    $a: no settings at $env (W1 not provisioned here)"; SKIPPED=$((SKIPPED+1)); continue; fi
        flag="$(fwd_flag_of "$env")"
        if [ -z "$flag" ]; then say "  FAILED  $a: $env names no store or agent"; FAILED=$((FAILED+1)); continue; fi
        on="$(fwd_live "$a" | cut -d'|' -f1)"
        if [ "$FWD_TRIAL_STATE" = on ]; then
            if [ -e "$flag" ] && [ "$on" = on ]; then say "  skip    $a: forwarding already on ($flag; status main.forward.on=true)"; SKIPPED=$((SKIPPED+1)); continue; fi
            if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would create $flag: $a forwards role mail to the agent holding main"; DONE=$((DONE+1)); continue; fi
            if ! : > "$flag" 2>/dev/null; then say "  FAILED  $a: cannot create $flag"; FAILED=$((FAILED+1)); continue; fi
            if fwd_wait_live "$a" on; then say "  OK      $a: forwarding on ($flag created; status main.forward.on=true). Way back: FWD_TRIAL_STATE=off in this script, or remove the file"; DONE=$((DONE+1))
            else say "  FAILED  $a: $flag created but status does not report main.forward.on=true"; FAILED=$((FAILED+1)); fi
        else
            if [ ! -e "$flag" ] && [ "$on" != on ]; then say "  skip    $a: forwarding already off (no $flag)"; SKIPPED=$((SKIPPED+1)); continue; fi
            if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would remove $flag: $a delivers role mail itself again"; DONE=$((DONE+1)); continue; fi
            if ! rm -f "$flag" 2>/dev/null || [ -e "$flag" ]; then say "  FAILED  $a: cannot remove $flag"; FAILED=$((FAILED+1)); continue; fi
            if fwd_wait_live "$a" off; then say "  OK      $a: forwarding off ($flag removed; status main.forward.on=false); forwards already posted stay where they are"; DONE=$((DONE+1))
            else say "  FAILED  $a: $flag removed but status still reports main.forward.on=true"; FAILED=$((FAILED+1)); fi
        fi
    done
}
head2 "4f. Forward-once field trial on the W1 pair: declared state '$FWD_TRIAL_STATE' (T-3669)"
fwd_trial

# ---------------------------------------------------------------------------
# ACTION 4g — admit the keys the operator ruled on, at the W1 sidecar that holds their mail
# (T-3669 field trial; operator ruling A 2026-12-10 on the held probe).
#
# A sidecar holds mail from a key that is not on its allow-list until the operator decides
# (`sidecar admin allow|deny`). Rows below are decisions already made and recorded in the task:
# <agent whose sidecar holds the mail>|<key fingerprint>|<the operator's reason>.
#   claude-termlink|6738c073bbcc587a: the main agent's own key. The trial's first probe was
#   sent by the main agent to the non-main agent, forwarded once and admitted at the main, then
#   held there because the main's own key is not on its own allow-list.
# Idempotent: nothing held from that key (decided earlier, or it never knocked) => skip.
# Verified from the sidecar: after `allow`, `held` must no longer list the key.
# Seams (fixtures only): RUNME_FWD_ALLOW_ROWS (plus the W1 seams).
# ---------------------------------------------------------------------------
#   T-3936 (P-36a; operator ruling A 2026-12-11, plan CR-8.12): the mail partner of another project's sidecar is
#   this project's main sidecar, by admission. Two rows per provisioned project, each effective only after that
#   key's first message is held (a key that never knocked cannot be admitted: skip):
#     <their agent>|6738c073bbcc587a   our main agent's key, admitted at their sidecar
#     claude-termlink|<their key>      their agent's key, admitted at our main sidecar
#   117-android-game-player: claude-117, key fingerprint 59b8deedc49e4d36 (sha256 of the registered public key).
#   832-Workflow-designer: claude-832-designer, key fingerprint 95dc180495844d02.
seam FWD_ALLOW_ROWS RUNME_FWD_ALLOW_ROWS "claude-termlink|6738c073bbcc587a|T-3669 field trial, operator ruling A 2026-12-10: the main agent may send role mail to its own project;claude-117|6738c073bbcc587a|T-3936 P-36a, operator ruling A 2026-12-11: the main sidecar of 010-termlink is the mail partner of 117-android-game-player;claude-termlink|59b8deedc49e4d36|T-3936 P-36a, operator ruling A 2026-12-11: claude-117 of 117-android-game-player is a mail partner of the main sidecar;claude-832-designer|6738c073bbcc587a|T-3936 P-36a, operator ruling A 2026-12-11: the main sidecar of 010-termlink is the mail partner of 832-Workflow-designer;claude-termlink|95dc180495844d02|T-3936 P-36a, operator ruling A 2026-12-11: claude-832-designer of 832-Workflow-designer is a mail partner of the main sidecar"
fwd_held_has() {  # <agent> <key>: 0 listed, 1 not listed, 2 the held list cannot be read
    local out
    out="$($W1_STATUS_TL sidecar admin held --socket "$W1_SOCK_DIR/$1.admin.sock" 2>/dev/null)"
    printf '%s' "$out" | python3 -c 'import json,sys
try: v=json.load(sys.stdin)
except Exception: sys.exit(2)
if v.get("ok") is not True or not isinstance(v.get("held"), list): sys.exit(2)
sys.exit(0 if any(h.get("key")==sys.argv[1] for h in v["held"]) else 1)' "$2" 2>/dev/null
}
fwd_allow_keys() {
    local row a key why rc out
    [ -n "$FWD_ALLOW_ROWS" ] || { say "  skip    no key decision is recorded"; SKIPPED=$((SKIPPED+1)); return; }
    while IFS= read -r row; do
        [ -n "$row" ] || continue
        a="${row%%|*}"; row="${row#*|}"; key="${row%%|*}"; why="${row#*|}"
        fwd_held_has "$a" "$key"; rc=$?
        if [ "$rc" = 2 ]; then say "  FAILED  $a: its held list cannot be read ($W1_SOCK_DIR/$a.admin.sock); key $key not decided"; FAILED=$((FAILED+1)); continue; fi
        if [ "$rc" = 1 ]; then say "  skip    $a: nothing is held from key $key (already admitted, or it never knocked)"; SKIPPED=$((SKIPPED+1)); continue; fi
        if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would admit key $key at $a and release its held mail ($why)"; DONE=$((DONE+1)); continue; fi
        out="$($W1_STATUS_TL sidecar admin allow --socket "$W1_SOCK_DIR/$a.admin.sock" --key "$key" --why "$why" 2>&1)"
        fwd_held_has "$a" "$key"; rc=$?
        if [ "$rc" = 1 ]; then say "  OK      $a: key $key admitted; its held mail is released and nothing from it is held any more"; DONE=$((DONE+1))
        else say "  FAILED  $a: after allow, key $key is still held or the list cannot be read: $(echo "$out" | tail -1 | cut -c1-200)"; FAILED=$((FAILED+1)); fi
    done <<< "$(echo "$FWD_ALLOW_ROWS" | tr ';' '\n')"
}
head2 "4g. Admit the keys you ruled on at the W1 sidecars (T-3669 field trial)"
fwd_allow_keys

# ---------------------------------------------------------------------------
# ACTION 4e — install a named termlink release on .107 and run the W1 sidecars on it
# (T-3698, arc-011 plan P-8; serves E-80, E-81, E-100). Settings: REL_TAG etc. above 4b.
#
# The waves (W2, W3) and every `live` edge of the plan need .107 on a published release,
# installed and checked the same way each time. Each release goes into its own directory,
# $REL_ROOT/<tag>/, by the repo's install.sh: it refuses an artifact whose sha256 is not
# in the release's checksums.txt and keeps checksums.txt beside the binary, where
# `sidecar status` re-checks the running binary against it (SI-27). $REL_ROOT/current
# and $REL_ROOT/previous are symlinks; the W1 units' SIDECAR_BIN is current/bin/termlink.
#
# One run, in order:
#  1. install REL_TAG unless $REL_ROOT/<tag> already verifies (binary's sha256 listed in its
#     checksums.txt, --version names the tag). A copy that no longer verifies is FLAGGED,
#     reinstalled from the artifact, and the run counts FAILED so it is seen.
#  2. drain every running W1 unit that is not yet on the tag (`sidecar admin drain`: mail
#     stays on the hub, every STORED message not yet handed over is kept and listed). The
#     drain must report listed == kept; a reply without that count compare, or with a
#     mismatch, is REFUSED: every unit drained by this run is undrained, nothing switches.
#  3. point current at the tag (the old target becomes previous).
#  4. per unit: SIDECAR_BIN set (env file backed up), restart (4b's verified path), status
#     `binary` verified "yes" against <tag>/share/termlink/checksums.txt, the new receiver
#     counts again and must keep the same number, the kept list is written to
#     $REL_STATE/<UTC>-<agent>-{before,after}.json and printed, then undrain.
# A unit already on the tag is only re-checked: status `binary` must still read "yes".
# Interrupted after a drain: $REL_STATE/pending.<agent> holds the count; the next run finishes
# (restart, recount, undrain). A unit left drained keeps its mail on the hub, never loses it.
# ---------------------------------------------------------------------------
rel_sha() { sha256sum "$1" 2>/dev/null | cut -d' ' -f1; }
rel_dir_ok() {  # <dir> <tag>: 0 when the binary's sha256 is in the dir's checksums.txt and --version names the tag
    local d="$1" t="$2" s v
    if [ ! -x "$d/bin/termlink" ] || [ ! -r "$d/share/termlink/checksums.txt" ]; then REL_WHY="no binary or no checksums.txt in $d"; return 1; fi
    s="$(rel_sha "$d/bin/termlink")"
    if ! awk -v s="$s" '$1==s{f=1} END{exit !f}' "$d/share/termlink/checksums.txt"; then
        REL_WHY="the sha256 of $d/bin/termlink (${s:0:16}…) is not in its checksums.txt"; return 1
    fi
    v="$("$d/bin/termlink" --version 2>/dev/null)"
    case " $v " in *" ${t#v} "*) return 0 ;; esac
    REL_WHY="$d/bin/termlink reports '${v:-nothing}', not ${t#v}"; return 1
}
rel_install_tag() {  # <tag>: 0 installed and verified; 1 FAILED (counted); 2 dry run, not installed
    local t="$1" d="$REL_ROOT/$1" out rc=0 flagged=0
    if [ -e "$d" ]; then
        if rel_dir_ok "$d" "$t"; then
            say "  skip    $t already installed and verified: $d (sha256 in its checksums.txt)"; SKIPPED=$((SKIPPED+1)); return 0
        fi
        say "  FLAGGED $t at $d does not verify: $REL_WHY — reinstalling from the release artifact"; flagged=1
    fi
    if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would install release $t into $d (install.sh, checksum-verified)"; DONE=$((DONE+1)); return 2; fi
    if [ -n "$REL_BASE_URL" ]; then
        out="$(TERMLINK_INSTALL_BASE_URL="$REL_BASE_URL/$t" sh "$REL_INSTALLER" --version="$t" --prefix="$d" 2>&1)" || rc=$?
    else
        out="$(sh "$REL_INSTALLER" --version="$t" --prefix="$d" 2>&1)" || rc=$?
    fi
    if [ "$rc" = 0 ] && rel_dir_ok "$d" "$t"; then
        if [ "$flagged" = 1 ]; then
            say "  FAILED  $t had been modified on disk; reinstalled and verified now. Find out what changed it (status flags it as SI-27)"; FAILED=$((FAILED+1))
        else
            say "  OK      installed release $t into $d and verified (sha256 in its checksums.txt, --version names it)"; DONE=$((DONE+1))
        fi
        return 0
    fi
    [ "$rc" = 0 ] || REL_WHY="install.sh rc=$rc"
    say "  FAILED  release $t did not install: $REL_WHY"; printf '%s\n' "$out" | tail -4 | sed 's/^/          /'
    FAILED=$((FAILED+1)); return 1
}
rel_env_of() { echo "$W1_CONF_DIR/$(w1_instance_of "$1").env"; }
rel_env_ok() { grep -qx "SIDECAR_BIN=$REL_CUR_BIN" "$1" && [ "$(grep -c '^SIDECAR_BIN=' "$1")" = 1 ]; }
rel_env_write() {  # <env file>: SIDECAR_BIN=current/bin/termlink, same mode, atomic, backed up first
    local f="$1" t="$1.tmp.$$"
    cp -p "$f" "$f.bak-$(date -u +%Y%m%dT%H%M%SZ)" || return 1
    { grep -v '^SIDECAR_BIN=' "$f"; echo "SIDECAR_BIN=$REL_CUR_BIN"; } > "$t" && chmod "$(stat -c %a "$f")" "$t" && mv -f "$t" "$f"
}
rel_status_binary() {  # <agent>: "<verified>|<record>" from the running sidecar's status
    local out
    out="$(TERMLINK_SIDECAR_STATUS_SOCKET="$W1_SOCK_DIR/$1.status.sock" $W1_STATUS_TL sidecar status --json 2>/dev/null)"
    printf '%s' "$out" | python3 -c 'import json,sys
try: v=json.load(sys.stdin)
except Exception: print("unreadable|"); sys.exit()
b=(v.get("binary") or {}) if v.get("ok") else {}
print("%s|%s" % (b.get("verified") or "unreadable", b.get("record") or ""))' 2>/dev/null || echo "unreadable|"
}
rel_check_binary() {  # <agent> <tag>: 0 when status `binary` is "yes" against that tag's checksums.txt
    local r i want
    want="$(readlink -m "$REL_ROOT/$2/share/termlink/checksums.txt")"
    for i in $(seq 1 60); do
        r="$(rel_status_binary "$1")"
        [ "${r%%|*}" = verifying ] || break
        nap 1
    done
    if [ "${r%%|*}" = yes ] && [ "$(readlink -m "${r#*|}")" = "$want" ]; then REL_REC="$want"; return 0; fi
    local rec="${r#*|}"
    REL_WHY="status binary verified=${r%%|*} record=${rec:-none} (want yes against $want)"; return 1
}
rel_drain() {  # <agent> <why>: REL_KEPT set; 0 only when the reply carries the count compare and it matches
    local out
    out="$($W1_STATUS_TL sidecar admin drain --socket "$W1_SOCK_DIR/$1.admin.sock" --why "$2" 2>&1)"
    if REL_KEPT="$(python3 -c 'import json,sys
try: v=json.loads(sys.argv[1].strip().splitlines()[-1])
except Exception: print("the drain reply is not JSON: %r" % sys.argv[1][:120]); sys.exit(1)
l,k,u=v.get("listed"),v.get("kept"),v.get("unreadable") or []
if v.get("drained") is not True: print("not drained: %s" % (v.get("error") or v)); sys.exit(1)
if type(l) is not int or type(k) is not int: print("the drain reply has no count compare (listed/kept missing)"); sys.exit(1)
if l!=k or u: print("%d listed, %d kept intact, %d unreadable" % (l,k,len(u))); sys.exit(1)
print(k)' "$out" 2>&1)"; then return 0; fi
    REL_WHY="$REL_KEPT"; REL_KEPT=""; return 1
}
rel_undrain() {  # <agent> <why>: 0 when the sidecar confirms it receives again
    local out
    out="$($W1_STATUS_TL sidecar admin undrain --socket "$W1_SOCK_DIR/$1.admin.sock" --why "$2" 2>&1)"
    python3 -c 'import json,sys; v=json.loads(sys.argv[1].strip().splitlines()[-1]); sys.exit(0 if v.get("ok") and v.get("drained") is False else 1)' "$out" 2>/dev/null
}
rel_keep_manifest() {  # <agent> <env> <want count> <dest>: copy the drain manifest; 1 if missing or its list != count
    local m
    m="$(sed -n 's/^TERMLINK_SIDECAR_STORE=//p' "$2" | tail -1)/state.drain-manifest"
    python3 -c 'import json,sys
m=json.load(open(sys.argv[1])); k=m.get("kept") or []
if len(k)!=int(sys.argv[2]): print("the manifest lists %d, the drain said %s" % (len(k),sys.argv[2])); sys.exit(1)' "$m" "$3" > /tmp/.runme-rel-why 2>&1 \
        && mkdir -p "$REL_STATE" && cp "$m" "$4" && return 0
    REL_WHY="drain manifest $m: $(tail -1 /tmp/.runme-rel-why 2>/dev/null)"; return 1
}
rel_list_kept() {  # <manifest copy>: print the kept STORED messages, one per line
    python3 -c 'import json,sys
for i in (json.load(open(sys.argv[1])).get("kept") or []):
    print("          kept    %s/%s from %s (seq %s)" % (i.get("conv"), i.get("msg_id"), i.get("from"), i.get("seq")))' "$1" 2>/dev/null
}
rel_unit_pid() { local p; p="$($W1_SYSTEMCTL show -p MainPID --value "$1" 2>/dev/null)"; [ -n "$p" ] && [ "$p" != 0 ] && echo "$p"; }
rel_needs_move() {  # <unit> <tag>: 0 when the running unit is not yet on the tag, or an earlier run left it drained
    local pid a; a="$(w1_agent_of "$1")"
    pid="$(rel_unit_pid "$1")" || return 1
    [ -e "$REL_STATE/pending.$a" ] && return 0
    ! { [ "$W1_PROC/$pid/exe" -ef "$REL_ROOT/$2/bin/termlink" ] && rel_env_ok "$(rel_env_of "$1")"; }
}
rel_finish_unit() {  # <unit> <tag>: steps 4 for one drained unit
    local unit="$1" t="$2" a env mk pre stamp pid saved="$W1_BIN"
    a="$(w1_agent_of "$unit")"; env="$(rel_env_of "$unit")"; mk="$REL_STATE/pending.$a"
    read -r pre stamp < "$mk"
    if ! rel_env_ok "$env" && ! rel_env_write "$env"; then
        say "  FAILED  $a: could not set SIDECAR_BIN in $env (still drained: mail waits on the hub; re-run)"; FAILED=$((FAILED+1)); return
    fi
    pid="$(rel_unit_pid "$unit")"
    if ! [ "$W1_PROC/${pid:-0}/exe" -ef "$REL_ROOT/$t/bin/termlink" ]; then
        W1_BIN="$REL_CUR_BIN"
        if ! w1_restart_unit "$unit"; then
            W1_BIN="$saved"; say "  FAILED  $W1_WHY (still drained: mail waits on the hub; re-run)"; FAILED=$((FAILED+1)); return
        fi
        W1_BIN="$saved"; pid="$W1_PID"
    fi
    if ! rel_check_binary "$a" "$t"; then
        say "  FAILED  $a on $t (pid $pid): $REL_WHY (still drained; re-run)"; FAILED=$((FAILED+1)); return
    fi
    if ! rel_drain "$a" "recount after moving to release $t (T-3698)"; then
        say "  FAILED  $a: recount on the new receiver refused: $REL_WHY (still drained; nothing lost, mail waits on the hub)"; FAILED=$((FAILED+1)); return
    fi
    if [ "$REL_KEPT" != "$pre" ]; then
        say "  FAILED  $a: count compare: $pre STORED kept before, $REL_KEPT after on $t; left drained (list: $REL_STATE/$stamp-$a-before.json)"; FAILED=$((FAILED+1)); return
    fi
    if ! rel_keep_manifest "$a" "$env" "$REL_KEPT" "$REL_STATE/$stamp-$a-after.json"; then
        say "  FAILED  $a: $REL_WHY (still drained; re-run)"; FAILED=$((FAILED+1)); return
    fi
    if ! rel_undrain "$a" "on release $t (T-3698)"; then
        say "  FAILED  $a: on $t and verified, but undrain was not confirmed (still drained; re-run)"; FAILED=$((FAILED+1)); return
    fi
    rm -f "$mk"
    say "  OK      $a: runs $t (pid $pid), status binary verified against $REL_REC; $pre STORED kept and listed before and after ($REL_STATE/$stamp-$a-after.json); receiving again"
    rel_list_kept "$REL_STATE/$stamp-$a-after.json"
    DONE=$((DONE+1))
}
rel_release() {
    local t="$REL_TAG" cur prev unit a env pid moving="" drained="" stamp
    cur="$(readlink "$REL_ROOT/current" 2>/dev/null)"; prev="$(readlink "$REL_ROOT/previous" 2>/dev/null)"
    if [ -z "$t" ]; then
        say "  list    no release named (REL_TAG is empty until G-1 cuts one); current=${cur:-none} previous=${prev:-none}; nothing installed or restarted"
        SKIPPED=$((SKIPPED+1)); return
    fi
    say "  release $t  (root $REL_ROOT; current=${cur:-none} previous=${prev:-none})"
    rel_install_tag "$t" || return
    for unit in $W1_UNITS; do
        a="$(w1_agent_of "$unit")"; env="$(rel_env_of "$unit")"
        if [ ! -f "$env" ]; then say "  skip    $a: no settings at $env (W1 not provisioned here)"; SKIPPED=$((SKIPPED+1)); continue; fi
        if ! pid="$(rel_unit_pid "$unit")"; then say "  skip    $unit not running (W1 not provisioned here, or stopped on purpose)"; SKIPPED=$((SKIPPED+1)); continue; fi
        if rel_needs_move "$unit" "$t"; then moving="$moving $unit"; continue; fi
        if rel_check_binary "$a" "$t"; then
            say "  skip    $a already runs $t (pid $pid); status binary verified against $REL_REC"; SKIPPED=$((SKIPPED+1))
        else
            say "  FAILED  $a runs $t but $REL_WHY"; FAILED=$((FAILED+1))
        fi
    done
    if [ "$DRY_RUN" = "1" ]; then
        [ "$cur" = "$t" ] || say "  [DRY]   would point current at $t (previous: ${cur:-none})"
        for unit in $moving; do say "  [DRY]   would drain $(w1_agent_of "$unit") (kept and listed), move it to $t, recount, undrain"; DONE=$((DONE+1)); done
        return
    fi
    # Step 2: drain every unit that moves; one refusal undoes this run's drains and stops.
    stamp="$(date -u +%Y%m%dT%H%M%SZ)"
    for unit in $moving; do
        a="$(w1_agent_of "$unit")"
        [ -e "$REL_STATE/pending.$a" ] && continue
        if rel_drain "$a" "moving to release $t (T-3698)" \
           && rel_keep_manifest "$a" "$(rel_env_of "$unit")" "$REL_KEPT" "$REL_STATE/$stamp-$a-before.json"; then
            printf '%s %s\n' "$REL_KEPT" "$stamp" > "$REL_STATE/pending.$a"; drained="$drained $a"
            continue
        fi
        say "  FAILED  refused: $a drain: $REL_WHY. Nothing switched; undraining$drained $a"; FAILED=$((FAILED+1))
        for a in $drained $a; do
            rel_undrain "$a" "release $t refused (T-3698)" || say "  FAILED  $a: undrain not confirmed; it stays drained (mail waits on the hub)"
            rm -f "$REL_STATE/pending.$a"
        done
        return
    done
    # Step 3: current -> tag (old target kept as previous).
    if [ "$cur" != "$t" ]; then
        if [ -n "$cur" ]; then ln -sfn "$cur" "$REL_ROOT/.previous.$$" && mv -Tf "$REL_ROOT/.previous.$$" "$REL_ROOT/previous"; fi
        ln -sfn "$t" "$REL_ROOT/.current.$$" && mv -Tf "$REL_ROOT/.current.$$" "$REL_ROOT/current"
        if [ "$(readlink "$REL_ROOT/current")" = "$t" ] && { [ -z "$cur" ] || [ "$(readlink "$REL_ROOT/previous")" = "$cur" ]; }; then
            say "  OK      current -> $t (previous: ${cur:-none})"; DONE=$((DONE+1))
        else
            say "  FAILED  could not point $REL_ROOT/current at $t (units stay drained on their old binary; re-run)"; FAILED=$((FAILED+1)); return
        fi
    else
        say "  skip    current already -> $t"; SKIPPED=$((SKIPPED+1))
    fi
    # Step 4: per drained unit.
    for unit in $moving; do rel_finish_unit "$unit" "$t"; done
    say "  note    rollback = set REL_TAG to $(readlink "$REL_ROOT/previous" 2>/dev/null || echo '<none yet>') (installed, no download) and run $PROJECT_ROOT/runme.sh"
}
head2 "4e. termlink release on .107: install, switch, restart, checksum in status (T-3698, arc-011 P-8)"
rel_release

# ---------------------------------------------------------------------------
# ACTION 5 — restart the local hub onto the installed binary (T-3290)
#
# Installing a binary does not change a running process. The hub kept serving
# 0.12.13 from a replaced file (/proc/<pid>/exe -> "... (deleted)") while every
# install path moved on; preflight check 5 flags exactly this. Restart ONLY
# through the systemd unit (G-070: a detached hub escapes supervision).
#
# Safe by measurement: runtime_dir is /var/lib/termlink (disk-backed), so the
# secret and TLS cert persist (persist-if-present); sessions are rediscovered
# from their registration files (supervisor.rs reads sessions_dir), not held in
# hub memory. Lost on restart: in-memory cv_index (repopulates within one
# heartbeat), dedupe LRU, rate/governor counters; TCP peers reconnect; posts
# during the gap go to each sender's offline queue.
# Idempotent: skipped when the running MainPID's exe IS the installed binary.
# Verified after: unit active, NEW MainPID, its exe is the installed path and not
# "(deleted)", `termlink hub status` reports that pid running, and hub.secret +
# hub.cert.pem hashes are byte-identical to before (a change = PL-021 rotation,
# every peer would need re-auth) — any miss is FAILED.
# Seams (fixtures only): RUNME_HUB_SYSTEMCTL, RUNME_HUB_PROC, RUNME_HUB_RUNTIME_DIR,
# RUNME_HUB_BIN, RUNME_HUB_WAIT_SECS.
# ---------------------------------------------------------------------------
HUB_UNIT=termlink-hub
seam HUB_SYSTEMCTL RUNME_HUB_SYSTEMCTL "systemctl"
seam HUB_PROC RUNME_HUB_PROC "/proc"
seam HUB_RT RUNME_HUB_RUNTIME_DIR "/var/lib/termlink"
HUB_BIN="${RUNME_HUB_BIN:-$(set -- $TL_DESTS; echo "$1")}"
HUB_WAIT="${RUNME_HUB_WAIT_SECS:-30}"

hub_mainpid() { "$HUB_SYSTEMCTL" show -p MainPID --value "$HUB_UNIT" 2>/dev/null; }
hub_exe()     { readlink "$HUB_PROC/$1/exe" 2>/dev/null; }
hub_hash()    { sha256sum "$HUB_RT/$1" 2>/dev/null | cut -d' ' -f1; }

restart_hub() {
    local pid exe
    pid="$(hub_mainpid)"
    if [ -z "$pid" ] || [ "$pid" = "0" ]; then
        say "  skip    $HUB_UNIT is not running under systemd here — nothing to restart"; SKIPPED=$((SKIPPED+1)); return
    fi
    exe="$(hub_exe "$pid")"
    if [ "$exe" = "$HUB_BIN" ]; then
        say "  skip    hub (pid $pid) already runs the installed binary: $exe"; SKIPPED=$((SKIPPED+1)); return
    fi
    adopt_hub_id || { FAILED=$((FAILED+1)); return; }
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would restart $HUB_UNIT (pid $pid runs '${exe:-unknown}', installed is $HUB_BIN)"; DONE=$((DONE+1)); return
    fi
    local sec0 crt0; sec0="$(hub_hash hub.secret)"; crt0="$(hub_hash hub.cert.pem)"
    if [ -z "$sec0" ] || [ -z "$crt0" ]; then
        say "  FAILED  cannot read $HUB_RT/hub.secret or hub.cert.pem — refusing to restart blind"; FAILED=$((FAILED+1)); return
    fi
    say "  restart $HUB_UNIT (pid $pid runs '$exe')"
    if ! "$HUB_SYSTEMCTL" restart "$HUB_UNIT"; then
        say "  FAILED  systemctl restart $HUB_UNIT failed"; FAILED=$((FAILED+1)); return
    fi
    local i npid="" nexe="" active=""
    for i in $(seq 1 "$HUB_WAIT"); do
        active="$("$HUB_SYSTEMCTL" is-active "$HUB_UNIT" 2>/dev/null)"; npid="$(hub_mainpid)"
        if [ "$active" = "active" ] && [ -n "$npid" ] && [ "$npid" != "0" ] && [ "$npid" != "$pid" ]; then break; fi
        nap 1
    done
    nexe="$(hub_exe "$npid")"
    local problems=""
    [ "$active" = "active" ] || problems="$problems unit=${active:-unknown};"
    { [ -n "$npid" ] && [ "$npid" != "$pid" ]; } || problems="$problems mainpid-unchanged($pid);"
    [ "$nexe" = "$HUB_BIN" ] || problems="$problems exe='${nexe:-none}';"
    [ "$(hub_hash hub.secret)" = "$sec0" ] || problems="$problems hub.secret-CHANGED(peers-need-reauth);"
    [ "$(hub_hash hub.cert.pem)" = "$crt0" ] || problems="$problems hub.cert-CHANGED(tofu-drift);"
    # T-3366: the id the NEW hub serves must be the adopted one (a changed id renames every inbox).
    if [ -n "$HUB_ID0" ]; then
        local served1=""
        for i in $(seq 1 "$HUB_WAIT"); do
            served1="$("$HUB_BIN" sidecar hub-id --hub-socket "$HUB_RT/hub.sock" 2>/dev/null)" && [ -n "$served1" ] && break
            nap 1
        done
        [ "$served1" = "$HUB_ID0" ] || problems="$problems hub.id-CHANGED(was $HUB_ID0, serves '${served1:-unreadable}');"
    fi
    # T-3450: systemd reports the unit active before the new hub has written its pidfile and
    # socket, so one read of `hub status` raced the startup (a false FAILED on 2026-10-17 at
    # load ~30). Re-read within the same bounded window; fail only if it never reads running.
    local st="" ok_status=0
    for i in $(seq 1 "$HUB_WAIT"); do
        st="$("$HUB_BIN" hub status --json 2>/dev/null)"
        case "$st" in *"\"pid\":$npid"*'"status":"running"'*|*'"status":"running"'*"\"pid\":$npid"*) ok_status=1; break ;; esac
        nap 1
    done
    [ "$ok_status" = 1 ] || problems="$problems hub-status-not-running-as-$npid;"
    if [ -z "$problems" ]; then
        say "  OK      restarted and verified: pid $pid -> $npid, exe $nexe ($("$HUB_BIN" --version 2>/dev/null)); secret + cert${HUB_ID0:+ + hub.id $HUB_ID0} unchanged"; DONE=$((DONE+1))
    else
        say "  FAILED  hub restart verification:$problems"; FAILED=$((FAILED+1))
    fi
}

# ---------------------------------------------------------------------------
# ACTION 5a — hub systemd unit (T-3299)
#
# termlink-hub.service runs with ProtectSystem=strict, so everything outside
# ReadWritePaths is read-only in the hub's namespace. T-3295 made the hub sweep
# the legacy /tmp/termlink-0 session pool, but /tmp was read-only for it: every
# delete failed with EROFS and, until T-3299, nothing said so. The tracked unit
# now adds `-/tmp/termlink-0` to ReadWritePaths. Installed when it differs;
# daemon-reload + restart; verified in the hub's OWN mount table
# (/proc/<pid>/mountinfo) that the pool is mounted read-write, and the unit is
# active. Idempotent: identical unit => skip.
# Seams (fixtures only): RUNME_HUB_UNIT_SRC, RUNME_HUB_UNIT_DEST, RUNME_HUB_RW_PATH
# (+ RUNME_HUB_SYSTEMCTL / RUNME_HUB_PROC from action 5).
# ---------------------------------------------------------------------------
seam HUB_UNIT_SRC RUNME_HUB_UNIT_SRC "$PROJECT_ROOT/.context/systemd/termlink-hub.service"
seam HUB_UNIT_DEST RUNME_HUB_UNIT_DEST "/etc/systemd/system/termlink-hub.service"
seam HUB_RW_PATH RUNME_HUB_RW_PATH "/tmp/termlink-0"

install_hub_unit() {
    if [ ! -f "$HUB_UNIT_SRC" ]; then
        say "  FAILED  tracked unit missing: $HUB_UNIT_SRC"; FAILED=$((FAILED+1)); return
    fi
    if cmp -s "$HUB_UNIT_SRC" "$HUB_UNIT_DEST"; then
        say "  skip    unit already installed and identical: $HUB_UNIT_DEST"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would install $HUB_UNIT_SRC -> $HUB_UNIT_DEST, daemon-reload, restart $HUB_UNIT"; DONE=$((DONE+1)); return
    fi
    local old_pid; old_pid="$(hub_mainpid)"
    adopt_hub_id || { FAILED=$((FAILED+1)); return; }   # T-3366: before any restart
    if ! install -m 644 "$HUB_UNIT_SRC" "$HUB_UNIT_DEST"; then
        say "  FAILED  could not install $HUB_UNIT_DEST"; FAILED=$((FAILED+1)); return
    fi
    "$HUB_SYSTEMCTL" daemon-reload
    if ! "$HUB_SYSTEMCTL" restart "$HUB_UNIT"; then
        say "  FAILED  systemctl restart $HUB_UNIT failed after installing the unit"; FAILED=$((FAILED+1)); return
    fi
    local i pid="" active=""
    for i in $(seq 1 "$HUB_WAIT"); do
        active="$("$HUB_SYSTEMCTL" is-active "$HUB_UNIT" 2>/dev/null)"; pid="$(hub_mainpid)"
        [ "$active" = "active" ] && [ -n "$pid" ] && [ "$pid" != "0" ] && [ "$pid" != "$old_pid" ] && break
        nap 1
    done
    local problems=""
    cmp -s "$HUB_UNIT_SRC" "$HUB_UNIT_DEST" || problems="$problems installed-unit-differs;"
    [ "$active" = "active" ] || problems="$problems unit=${active:-unknown};"
    if [ -d "$HUB_RW_PATH" ]; then
        awk -v p="$HUB_RW_PATH" '$5==p && $6 ~ /^rw/ {f=1} END{exit !f}' "$HUB_PROC/$pid/mountinfo" 2>/dev/null \
            || problems="$problems $HUB_RW_PATH-not-writable-in-hub-namespace;"
    fi
    if [ -z "$problems" ]; then
        say "  OK      unit installed and verified: $HUB_UNIT active (pid $pid); $HUB_RW_PATH read-write in the hub's namespace"; DONE=$((DONE+1))
    else
        say "  FAILED  hub unit verification:$problems"; FAILED=$((FAILED+1))
    fi
}

head2 "5a. Hub systemd unit (T-3299) — legacy session pool writable"
install_hub_unit

head2 "5. Local hub onto the installed binary (T-3290)"
restart_hub

# ---------------------------------------------------------------------------
# 35. Credentials for the W1 agents on .107: encryption keys and key cards (T-3713, arc-011 P-31)
# Per W1 unit (env file in $W1_CONF_DIR: AGENT, SIDECAR_CONFIG, TERMLINK_SIDECAR_STORE, TERMLINK_MAIN_PROJECT):
#   (a) `termlink sidecar enc-key provision`: mints the X25519 pair once (private 0600 in the agent's store, public in
#       the root-owned register /etc/termlink-sidecar/keys/<agent>.x25519.pub); an existing matching pair is kept; a
#       half pair or a mismatch is FAILED, never repaired (a key changes only through an action that names it);
#   (b) the sidecar config gets `enc_key_register` (backup kept); the unit restarts onto the installed binary when the
#       config changed, and its status must then read keys.encryption register=match (E-144);
#   (c) its key card is published at the hub (signing key from the agent's key register, the encryption key, the
#       instance, project = TERMLINK_MAIN_PROJECT); an existing card with the same keys is kept; one with other keys
#       is FAILED (replacing a card is its own named action).
# Runs after 5 (the hub serves key cards) and before 4b. Idempotent: everything present and matching => skip.
# Seams (fixtures only): RUNME_P31_UNITS, RUNME_P31_TL (the termlink answering enc-key / key-card / status),
#   RUNME_P31_KEYS_DIR (the key register dir); restarts use 4b's W1 seams.
# ---------------------------------------------------------------------------
seam P31_UNITS RUNME_P31_UNITS "$W1_UNITS"
seam P31_TL RUNME_P31_TL "$W1_BIN"
seam P31_KEYS_DIR RUNME_P31_KEYS_DIR "/etc/termlink-sidecar/keys"

p31_env_get() { sed -n "s/^$2=//p" "$1" | tail -1; }
p31_json() {  # <json> <python expression over v>: prints the value or nothing
    # The JSON goes on stdin, not argv: one argument is capped at 131072 bytes (MAX_ARG_STRLEN), and a sidecar's
    # status JSON passed it in the field (testdev-canary-b, 134103 bytes, 2026-12-26), so python never started
    # and E-144 read "not match" for a sidecar that matched. printf is a builtin, so it has no such limit.
    printf '%s' "$1" | python3 -c 'import json,sys
try: v=json.load(sys.stdin)
except Exception: sys.exit()
try: print(eval(sys.argv[1]))
except Exception: pass' "$2" 2>/dev/null
}

p31_credentials() {
    local unit inst env agent cfg store proj reg out st pub keyreg sig card cur_sig cur_enc changed nfail=0 want_enc tries card_inst
    local units="$P31_UNITS $(p36a_units)"
    if [ -z "${units// /}" ]; then say "  skip    no W1 units configured"; SKIPPED=$((SKIPPED+1)); return; fi
    for unit in $units; do
        inst="$(w1_instance_of "$unit")"; env="$W1_CONF_DIR/$inst.env"
        if [ ! -r "$env" ]; then say "  FAILED  $unit: no env file $env"; FAILED=$((FAILED+1)); continue; fi
        agent="$(p31_env_get "$env" AGENT)"; cfg="$(p31_env_get "$env" SIDECAR_CONFIG)"
        store="$(p31_env_get "$env" TERMLINK_SIDECAR_STORE)"; proj="$(p31_env_get "$env" TERMLINK_MAIN_PROJECT)"
        reg="$P31_KEYS_DIR/$agent.x25519.pub"; keyreg="$P31_KEYS_DIR/$agent.pub"
        if [ -z "$agent" ] || [ ! -r "$cfg" ] || [ -z "$store" ] || [ -z "$proj" ] || [ ! -r "$keyreg" ]; then
            say "  FAILED  $unit: env lacks AGENT/SIDECAR_CONFIG/TERMLINK_SIDECAR_STORE/TERMLINK_MAIN_PROJECT or $keyreg is missing"; FAILED=$((FAILED+1)); continue
        fi
        sig="ed25519-pub:$(tr -d '[:space:]' < "$keyreg" | tr 'A-F' 'a-f')"
        # (a) encryption key pair
        if [ "$DRY_RUN" = "1" ] && [ ! -e "$reg" ]; then
            say "  [DRY]   would provision $agent's encryption key ($reg), set enc_key_register in $cfg, restart $unit, publish its card"; DONE=$((DONE+1)); continue
        fi
        if ! out="$("$P31_TL" sidecar enc-key provision --agent "$agent" --store-root "$store" --register "$reg" 2>&1)"; then
            say "  FAILED  $agent: enc-key provision refused: $(printf '%s' "$out" | tail -1)"; FAILED=$((FAILED+1)); continue
        fi
        st="$(p31_json "$out" 'v["state"]')"; pub="$(p31_json "$out" 'v["public"]')"
        [ "$st" = provisioned ] && { say "  OK      $agent: encryption key provisioned (register $reg)"; DONE=$((DONE+1)); }
        want_enc="x25519-pub:$pub"
        # (b) config points at the register
        changed=0
        if [ "$(p31_json "$(cat "$cfg")" 'v.get("enc_key_register","")')" != "$reg" ]; then
            if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would set enc_key_register in $cfg, restart $unit, publish $agent's card"; DONE=$((DONE+1)); continue; fi
            cp -p "$cfg" "$cfg.bak-$(date -u +%Y%m%dT%H%M%SZ)-t3713"
            python3 -c 'import json,sys
p,r=sys.argv[1],sys.argv[2]; v=json.load(open(p)); v["enc_key_register"]=r
t=p+".tmp"; open(t,"w").write(json.dumps(v,indent=2)); import os; os.replace(t,p)' "$cfg" "$reg" || { say "  FAILED  $agent: could not write $cfg"; FAILED=$((FAILED+1)); continue; }
            changed=1
        fi
        if [ "$changed" = 1 ]; then
            if [ -n "$REL_TAG" ]; then
                say "  FAILED  $agent: config changed but release $REL_TAG is pinned (4e owns the unit); restart it through 4e"; FAILED=$((FAILED+1)); continue
            fi
            if ! w1_restart_unit "$unit"; then say "  FAILED  $W1_WHY"; FAILED=$((FAILED+1)); continue; fi
            say "  OK      $agent: $cfg names its register; $unit restarted (pid $W1_PID)"; DONE=$((DONE+1))
        fi
        # A sidecar restarted a moment ago does not answer its status socket yet (operator run 2026-12-11 15:30Z:
        # both new sidecars read "not match" here and "match" seconds later). After a restart, ask up to 10 times.
        tries=1; [ "$changed" = 1 ] && tries=10
        while :; do
            out="$(TERMLINK_SIDECAR_STATUS_SOCKET="$(unit_status_sock "$env" "$agent")" "$P31_TL" sidecar status --json 2>/dev/null)"
            [ "$(p31_json "$out" 'v["keys"]["encryption"]["register"]')" = "match" ] && break
            tries=$((tries-1)); [ "$tries" -le 0 ] && break
            [ "${RUNME_FIXTURE:-0}" = "1" ] || sleep 1
        done
        if [ "$(p31_json "$out" 'v["keys"]["encryption"]["register"]')" != "match" ]; then
            say "  FAILED  $agent: status does not read keys.encryption register=match after provisioning (E-144)"; FAILED=$((FAILED+1)); continue
        fi
        # (c) key card
        card="$(TERMLINK_RUNTIME_DIR="$HUB_RT" "$P31_TL" hub key-card get "$agent" --json 2>/dev/null)"
        cur_sig="$(p31_json "$card" '(v.get("card") or {}).get("signing_key","")')"
        cur_enc="$(p31_json "$card" '(v.get("card") or {}).get("encryption_key") or ""')"
        if [ "$cur_sig" = "$sig" ] && [ "$cur_enc" = "$want_enc" ]; then
            [ "$st" = present ] && [ "$changed" = 0 ] && { say "  skip    $agent: key pair, register in config, status match and card already in place"; SKIPPED=$((SKIPPED+1)); }
            continue
        fi
        # The card's instance is the sidecar's own instance id (the provisioning writes it to instances/<agent>),
        # not the systemd unit name: a unit name carries the project id, and the hub refuses capitals in an instance
        # name (operator run 2026-12-11 19:14Z, 832-Workflow-designer). Without that file, the unit name as before.
        card_inst="$inst"; [ -s "$W1_CONF_DIR/instances/$agent" ] && card_inst="$(tr -d '[:space:]' < "$W1_CONF_DIR/instances/$agent")"
        if [ -n "$cur_sig" ]; then
            say "  FAILED  $agent: the hub already holds a card with other keys ($cur_sig); replacing a card is its own named action"; FAILED=$((FAILED+1)); continue
        fi
        # a preview publishes nothing (before 2026-12-11 a --dry-run with the key present put the card)
        if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would publish $agent's key card (project $proj, instance $card_inst)"; DONE=$((DONE+1)); continue; fi
        if ! out="$(TERMLINK_RUNTIME_DIR="$HUB_RT" "$P31_TL" hub key-card put --agent "$agent" --project "$proj" --signing-key "$sig" \
                --encryption-key "$want_enc" --instance "$card_inst" --json 2>&1)"; then
            say "  FAILED  $agent: key-card put refused: $(printf '%s' "$out" | tail -1)"; FAILED=$((FAILED+1)); continue
        fi
        card="$(TERMLINK_RUNTIME_DIR="$HUB_RT" "$P31_TL" hub key-card get "$agent" --json 2>/dev/null)"
        if [ "$(p31_json "$card" 'v["card"]["signing_key"]')" = "$sig" ] && [ "$(p31_json "$card" 'v["card"]["encryption_key"]')" = "$want_enc" ]; then
            say "  OK      $agent: key card published (project $proj, $sig)"; DONE=$((DONE+1))
        else
            say "  FAILED  $agent: key-card put answered but the hub's card does not hold the keys"; FAILED=$((FAILED+1))
        fi
    done
}

# ---------------------------------------------------------------------------
# 36. Key-card check -> log, once every W1 card is published (T-3713; T-3704 design v2 O-M4)
# `log` refuses nothing: a post failing the card check is stored and counted (admin row, refusal counts). The
# move to `enforce` is a later action, only after 7 days of log with zero false refusals. Never moves backwards:
# a setting already `log` or `enforce` is kept. Verified on disk via `hub key-card list`.
# ---------------------------------------------------------------------------
p31_mode_log() {
    local list mode agent missing="" unit inst
    if [ -z "$P31_UNITS" ]; then say "  skip    no W1 units configured"; SKIPPED=$((SKIPPED+1)); return; fi
    list="$(TERMLINK_RUNTIME_DIR="$HUB_RT" "$P31_TL" hub key-card list --json 2>/dev/null)"
    mode="$(p31_json "$list" 'v["mode"]')"
    if [ -z "$mode" ]; then say "  FAILED  hub key-card list did not answer (is the hub on a card-aware binary?)"; FAILED=$((FAILED+1)); return; fi
    if [ "$mode" != off ]; then say "  skip    key-card check already '$mode' (never moved backwards here)"; SKIPPED=$((SKIPPED+1)); return; fi
    for unit in $P31_UNITS; do
        inst="$(w1_instance_of "$unit")"; agent="$(p31_env_get "$W1_CONF_DIR/$inst.env" AGENT)"
        [ -n "$(p31_json "$list" '[c for c in v["cards"] if c["agent"]=="'"$agent"'"][0]["agent"]')" ] || missing="$missing $agent"
    done
    if [ -n "$missing" ]; then say "  skip    cards not yet published for:$missing (the check stays off)"; SKIPPED=$((SKIPPED+1)); return; fi
    if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would set the key-card check to log"; DONE=$((DONE+1)); return; fi
    TERMLINK_RUNTIME_DIR="$HUB_RT" "$P31_TL" hub key-card mode log --json > /tmp/.runme-p31-mode 2>&1
    list="$(TERMLINK_RUNTIME_DIR="$HUB_RT" "$P31_TL" hub key-card list --json 2>/dev/null)"
    if [ "$(p31_json "$list" 'v["mode"]')" = log ]; then
        say "  OK      key-card check is now 'log' (counts, refuses nothing); enforce comes after 7 clean days"; DONE=$((DONE+1))
    else
        say "  FAILED  key-card check did not move to log: $(tail -1 /tmp/.runme-p31-mode)"; FAILED=$((FAILED+1))
    fi
}

head2 "35. Encryption keys and key cards for the W1 agents and the other projects' sidecars (T-3713, arc-011 P-31; T-3936)"
p31_credentials

head2 "36. Key-card check to log once the W1 cards are published (T-3713)"
p31_mode_log

head2 "4b. W1 sidecars onto the installed binary (T-3647, makes T-3646 live)"
w1_restart_onto_binary

# ---------------------------------------------------------------------------
# ACTION 4h — the election of the main on the W1 pair (T-3359; ruling OD-18 of 2026-10-06, and
# the operator on 2026-12-10: "if the one main agent is not available then we have an election
# process to select a new main agent", "The election doesn't need a human prompt").
#
# With `<store>/election-on` present, a W1 sidecar (a) stands for a vacant main when its agent
# has a session idle at its prompt, and claims it when the rule names it (pin, else the previous
# holder, else the lowest agent id); (b) renews the lease for its own agent's main while that
# session can take a turn; (c) together with forwarding, holds role mail until this agent is
# main or forwards it to the agent that is, and never hands it over at a non-main agent.
# Declared state below: `on` creates the file for every W1 unit, `off` removes it (the way
# back: set ELECT_STATE to off and run this script, or delete the file; it is read at every
# tick, no restart). Nothing is restarted either way.
#
# `on` is all-or-nothing: every unit must first show, in its own status, (1) an election
# section (a build that has the election; action 4 installs it, 4b restarts onto it),
# (2) a main lease it reads, and (3) forwarding on (action 4f), because the election makes a
# main and forwarding is what moves role mail to it. One unit that does not => HELD for all.
# Idempotent: file present and status says on => skip. Verified from the running sidecar:
# after the change `main.election.on` must read back.
# Runs after 4b so that a run which installs and restarts the new build can switch it on.
# Seams (fixtures only): RUNME_ELECT_STATE (plus the W1 seams of 4b..4d).
# ---------------------------------------------------------------------------
# Declared state: on (operator ruling 2026-12-10, option A: "A" - switch it on for this project's pair now, as a
# field trial; the agent watches the lease, the election steps and one probe message).
seam ELECT_STATE RUNME_ELECT_STATE "on"
elect_flag_of() {  # <env file>: the election switch file of that sidecar
    local st ag; st="$(fwd_env_get "$1" TERMLINK_SIDECAR_STORE)"; ag="$(fwd_env_get "$1" AGENT)"
    [ -n "$st" ] && [ -n "$ag" ] && echo "$st/sidecar/$ag/election-on"
}
elect_live() {  # <agent>: "<on|off|absent|unreadable>|<forwarding: on|off>|<lease state>"
    local out
    out="$(TERMLINK_SIDECAR_STATUS_SOCKET="$W1_SOCK_DIR/$1.status.sock" $W1_STATUS_TL sidecar status --json 2>/dev/null)"
    printf '%s' "$out" | python3 -c 'import json,sys
try: v=json.load(sys.stdin)
except Exception: print("unreadable|off|"); sys.exit()
if not v.get("ok"): print("unreadable|off|"); sys.exit()
m=v.get("main") or {}; e=m.get("election"); f=m.get("forward") or {}; l=m.get("lease") or {}
fw="on" if f.get("on") is True else "off"
if not isinstance(e, dict) or "last_step" not in e: print("absent|%s|%s" % (fw, l.get("state") or "absent")); sys.exit()
print("%s|%s|%s" % ("on" if e.get("on") is True else "off", fw, l.get("state") or "absent"))' 2>/dev/null || echo "unreadable|off|"
}
elect_wait_live() {  # <agent> <on|off>
    local i
    for i in 1 2 3 4 5; do [ "$(elect_live "$1" | cut -d'|' -f1)" = "$2" ] && return 0; nap 1; done
    return 1
}
elect_switch() {
    local unit a env flag live on fw lease ready=1 any=0
    case "$ELECT_STATE" in on|off) ;; *) say "  FAILED  ELECT_STATE is '$ELECT_STATE'; it must be on or off"; FAILED=$((FAILED+1)); return ;; esac
    if [ "$ELECT_STATE" = on ]; then
        for unit in $W1_UNITS; do
            a="$(w1_agent_of "$unit")"; env="$W1_CONF_DIR/$(w1_instance_of "$unit").env"
            [ -f "$env" ] || continue
            any=1; flag="$(elect_flag_of "$env")"
            live="$(elect_live "$a")"; on="${live%%|*}"; fw="$(echo "$live" | cut -d'|' -f2)"; lease="$(echo "$live" | cut -d'|' -f3)"
            if [ -z "$flag" ]; then say "  HELD    $a: $env names no store or agent, so its switch file is unknown"; ready=0; continue; fi
            if [ "$on" = unreadable ]; then say "  HELD    $a: its status does not answer, so readiness cannot be checked"; ready=0; continue; fi
            if [ "$on" = absent ]; then say "  HELD    $a: the running sidecar predates the election build; install and restart it first (actions 4, 4b)"; ready=0; continue; fi
            case "$lease" in held|vacant|lapsed|provisional) ;; *) say "  HELD    $a: it does not read the main lease (main.lease.state=$lease), so it could not tell whether there is a main"; ready=0; continue ;; esac
            if [ "$fw" != on ]; then say "  HELD    $a: forwarding is off there (action 4f); the election makes a main, forwarding moves role mail to it"; ready=0; fi
        done
        if [ "$any" = 1 ] && [ "$ready" = 0 ]; then
            say "  HELD    the election is not switched on for any W1 sidecar until every one of them is ready (nothing changed)"; HELD=$((HELD+1)); return
        fi
    fi
    for unit in $W1_UNITS; do
        a="$(w1_agent_of "$unit")"; env="$W1_CONF_DIR/$(w1_instance_of "$unit").env"
        if [ ! -f "$env" ]; then say "  skip    $a: no settings at $env (W1 not provisioned here)"; SKIPPED=$((SKIPPED+1)); continue; fi
        flag="$(elect_flag_of "$env")"
        if [ -z "$flag" ] && [ "$ELECT_STATE" = off ]; then say "  skip    $a: election off ($env names no store, so it has no switch file)"; SKIPPED=$((SKIPPED+1)); continue; fi
        if [ -z "$flag" ]; then say "  FAILED  $a: $env names no store or agent"; FAILED=$((FAILED+1)); continue; fi
        on="$(elect_live "$a" | cut -d'|' -f1)"
        if [ "$ELECT_STATE" = on ]; then
            if [ -e "$flag" ] && [ "$on" = on ]; then say "  skip    $a: election already on ($flag; status main.election.on=true)"; SKIPPED=$((SKIPPED+1)); continue; fi
            if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would create $flag: $a takes part in electing the main, and role mail there waits for the main"; DONE=$((DONE+1)); continue; fi
            if ! : > "$flag" 2>/dev/null; then say "  FAILED  $a: cannot create $flag"; FAILED=$((FAILED+1)); continue; fi
            if elect_wait_live "$a" on; then say "  OK      $a: election on ($flag created; status main.election.on=true). Way back: ELECT_STATE=off in this script, or remove the file"; DONE=$((DONE+1))
            else say "  FAILED  $a: $flag created but status does not report main.election.on=true"; FAILED=$((FAILED+1)); fi
        else
            if [ ! -e "$flag" ] && [ "$on" != on ]; then say "  skip    $a: election off (no $flag)"; SKIPPED=$((SKIPPED+1)); continue; fi
            if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would remove $flag: $a no longer takes part in electing the main"; DONE=$((DONE+1)); continue; fi
            if ! rm -f "$flag" 2>/dev/null || [ -e "$flag" ]; then say "  FAILED  $a: cannot remove $flag"; FAILED=$((FAILED+1)); continue; fi
            if elect_wait_live "$a" off; then say "  OK      $a: election off ($flag removed; status main.election.on=false); whoever holds main keeps it until its lease ends"; DONE=$((DONE+1))
            else say "  FAILED  $a: $flag removed but status still reports main.election.on=true"; FAILED=$((FAILED+1)); fi
        fi
    done
}
head2 "4h. Election of the main on the W1 pair: declared state '$ELECT_STATE' (T-3359)"
elect_switch

# ---------------------------------------------------------------------------
# ACTION 4i — the sender's ladder on the W1 pair (T-3358, plan unit P-19; ruling OD-3 of
# 2026-10-06, and the operator on 2026-12-10: "there's a retry mechanism for the sender if
# there's not an acknowledgement of the receipt and injection ... at some point the sender
# would just ask, hey, have you got my email?").
#
# With `<store>/ladder-on` present, a W1 sidecar re-sends a message it sent on the ruled
# ladder of its priority class (normal: twice each at 1 min, 5 min, 15 min, 1 h, 4 h, 1 day ...;
# urgent: from 15 s) until the recipient reports that it was handed over to its agent, and
# never gives a message up after four tries: after the last rung the message stays on record
# and is shown. Without the file the T-3461 re-send (until stored, four tries) is unchanged.
# Declared state below: `on` creates the file for every W1 unit, `off` removes it (the way
# back; the file is read at every pass, no restart). Nothing is restarted either way.
#
# `on` is all-or-nothing: every unit's status must carry a `ladder` section (a build that has
# the ladder; action 4 installs it, 4b restarts onto it). Idempotent; verified from the running
# sidecar: after the change `ladder.on` must read back.
# Seams (fixtures only): RUNME_LADDER_STATE (plus the W1 seams of 4b..4d).
# ---------------------------------------------------------------------------
# Declared state: on (operator ruling 2026-12-10, option A: "A" - switch it on for this project's pair now, as a
# field trial; the agent sends one probe between the two sidecars and reports what the ladder does).
seam LADDER_STATE RUNME_LADDER_STATE "on"
ladder_flag_of() {  # <env file>
    local st ag; st="$(fwd_env_get "$1" TERMLINK_SIDECAR_STORE)"; ag="$(fwd_env_get "$1" AGENT)"
    [ -n "$st" ] && [ -n "$ag" ] && echo "$st/sidecar/$ag/ladder-on"
}
ladder_live() {  # <agent>: on | off | absent | unreadable
    local out
    out="$(TERMLINK_SIDECAR_STATUS_SOCKET="$W1_SOCK_DIR/$1.status.sock" $W1_STATUS_TL sidecar status --json 2>/dev/null)"
    printf '%s' "$out" | python3 -c 'import json,sys
try: v=json.load(sys.stdin)
except Exception: print("unreadable"); sys.exit()
if not v.get("ok"): print("unreadable"); sys.exit()
l=v.get("ladder")
if not isinstance(l, dict) or "on" not in l: print("absent"); sys.exit()
print("on" if l.get("on") is True else "off")' 2>/dev/null || echo "unreadable"
}
ladder_wait_live() {  # <agent> <on|off>
    local i
    for i in 1 2 3 4 5; do [ "$(ladder_live "$1")" = "$2" ] && return 0; nap 1; done
    return 1
}
ladder_switch() {
    local unit a env flag on ready=1 any=0
    case "$LADDER_STATE" in on|off) ;; *) say "  FAILED  LADDER_STATE is '$LADDER_STATE'; it must be on or off"; FAILED=$((FAILED+1)); return ;; esac
    if [ "$LADDER_STATE" = on ]; then
        for unit in $W1_UNITS; do
            a="$(w1_agent_of "$unit")"; env="$W1_CONF_DIR/$(w1_instance_of "$unit").env"
            [ -f "$env" ] || continue
            any=1; flag="$(ladder_flag_of "$env")"; on="$(ladder_live "$a")"
            if [ -z "$flag" ]; then say "  HELD    $a: $env names no store or agent, so its switch file is unknown"; ready=0; continue; fi
            if [ "$on" = unreadable ]; then say "  HELD    $a: its status does not answer, so readiness cannot be checked"; ready=0; continue; fi
            if [ "$on" = absent ]; then say "  HELD    $a: the running sidecar predates the ladder build; install and restart it first (actions 4, 4b)"; ready=0; fi
        done
        if [ "$any" = 1 ] && [ "$ready" = 0 ]; then
            say "  HELD    the ladder is not switched on for any W1 sidecar until every one of them is ready (nothing changed)"; HELD=$((HELD+1)); return
        fi
    fi
    for unit in $W1_UNITS; do
        a="$(w1_agent_of "$unit")"; env="$W1_CONF_DIR/$(w1_instance_of "$unit").env"
        if [ ! -f "$env" ]; then say "  skip    $a: no settings at $env (W1 not provisioned here)"; SKIPPED=$((SKIPPED+1)); continue; fi
        flag="$(ladder_flag_of "$env")"
        if [ -z "$flag" ] && [ "$LADDER_STATE" = off ]; then say "  skip    $a: ladder off ($env names no store, so it has no switch file)"; SKIPPED=$((SKIPPED+1)); continue; fi
        if [ -z "$flag" ]; then say "  FAILED  $a: $env names no store or agent"; FAILED=$((FAILED+1)); continue; fi
        on="$(ladder_live "$a")"
        if [ "$LADDER_STATE" = on ]; then
            if [ -e "$flag" ] && [ "$on" = on ]; then say "  skip    $a: ladder already on ($flag; status ladder.on=true)"; SKIPPED=$((SKIPPED+1)); continue; fi
            if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would create $flag: $a chases its sent mail on the ruled ladders until it is handed over"; DONE=$((DONE+1)); continue; fi
            if ! : > "$flag" 2>/dev/null; then say "  FAILED  $a: cannot create $flag"; FAILED=$((FAILED+1)); continue; fi
            if ladder_wait_live "$a" on; then say "  OK      $a: ladder on ($flag created; status ladder.on=true). Way back: LADDER_STATE=off in this script, or remove the file"; DONE=$((DONE+1))
            else say "  FAILED  $a: $flag created but status does not report ladder.on=true"; FAILED=$((FAILED+1)); fi
        else
            if [ ! -e "$flag" ] && [ "$on" != on ]; then say "  skip    $a: ladder off (no $flag)"; SKIPPED=$((SKIPPED+1)); continue; fi
            if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would remove $flag: $a re-sends as before (until stored, four tries)"; DONE=$((DONE+1)); continue; fi
            if ! rm -f "$flag" 2>/dev/null || [ -e "$flag" ]; then say "  FAILED  $a: cannot remove $flag"; FAILED=$((FAILED+1)); continue; fi
            if ladder_wait_live "$a" off; then say "  OK      $a: ladder off ($flag removed; status ladder.on=false); messages still held are re-sent as before"; DONE=$((DONE+1))
            else say "  FAILED  $a: $flag removed but status still reports ladder.on=true"; FAILED=$((FAILED+1)); fi
        fi
    done
}
head2 "4i. Sender's ladder on the W1 pair: declared state '$LADDER_STATE' (T-3358)"
ladder_switch

# ---------------------------------------------------------------------------
# 37. P-12 live check: each W1 sidecar sees its inbox's consumer list (T-3700, arc-011 B-2; operator rulings E, D)
# Verification only, changes nothing. After 4 installs the P-12 binary and 4b restarts the W1 sidecars, each one's
# `sidecar status` must carry a live `consumers` line within P12_WAIT seconds (the sidecar checks every 30 s):
#   one (proven)                -> skip (live, one consumer: itself, proven by its own key)
#   inbox consumed by N ...     -> FAILED, the line names every other reader (a second consumer: find it before any
#                                  bind; binding an inbox is its own later action, by the operator's ruling)
#   anything else (unknown, no field) -> FAILED with the line
# No inbox is bound here. Seams (fixtures only): RUNME_P31_UNITS, RUNME_P31_TL (as 35/36), RUNME_P12_WAIT.
# ---------------------------------------------------------------------------
seam P12_WAIT RUNME_P12_WAIT 75
p12_live_check() {
    local unit inst agent out line waited
    if [ -z "$P31_UNITS" ]; then say "  skip    no W1 units configured"; SKIPPED=$((SKIPPED+1)); return; fi
    for unit in $P31_UNITS; do
        inst="$(w1_instance_of "$unit")"; agent="$(p31_env_get "$W1_CONF_DIR/$inst.env" AGENT)"
        if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would read $agent's consumers status"; DONE=$((DONE+1)); continue; fi
        waited=0
        while :; do
            out="$(TERMLINK_SIDECAR_STATUS_SOCKET="$W1_SOCK_DIR/$agent.status.sock" "$P31_TL" sidecar status --json 2>/dev/null)"
            line="$(p31_json "$out" 'v["consumers"]["consumers"]')"
            case "$line" in "one (proven)"|"inbox consumed by"*) break ;; esac
            [ "$waited" -ge "$P12_WAIT" ] && break
            sleep 5; waited=$((waited+5))
        done
        case "$line" in
            "one (proven)") say "  skip    $agent: consumers one (proven) — P-12 live"; SKIPPED=$((SKIPPED+1)) ;;
            "inbox consumed by"*) say "  FAILED  $agent: $line — find the other reader before any bind"; FAILED=$((FAILED+1)) ;;
            "") say "  FAILED  $agent: status carries no consumers line after ${P12_WAIT}s (sidecar older than P-12?)"; FAILED=$((FAILED+1)) ;;
            *) say "  FAILED  $agent: consumers '$line' after ${P12_WAIT}s"; FAILED=$((FAILED+1)) ;;
        esac
    done
}

head2 "37. P-12 live: each W1 sidecar's inbox consumer list (T-3700)"
p12_live_check

# ---------------------------------------------------------------------------
# 38. P-24 live check: each W1 sidecar's status is stamped and honest (T-3708, arc-011 B-14 slice a; ruling D-2 A)
# Verification only, changes nothing. After 4 installs the P-24 binary and 4b restarts the W1 sidecars, within
# P24_WAIT seconds each one's `sidecar status --json` must carry `fields`, `clear` and `strength_host`, with the
# measured fields hub, revocation, consumers, skew and supervision all `fresh` (a restarted sidecar reads them
# unknown until its producers ran: pull pass, revocation tracker, 30 s consumers check, heartbeat tick),
# `strength_host.per_agent_accounts` never claiming per-agent accounts, and `latency_log` ok.
#   all of that     -> skip (live), naming CLEAR's state and why (CLEAR is reported, not judged here: a second
#                      reader on the inbox, action 37, legitimately reads NOT CLEAR)
#   no `fields`     -> FAILED (sidecar older than P-24, or the switch TERMLINK_SIDECAR_P24 is off)
#   anything else   -> FAILED naming what
# Seams (fixtures only): RUNME_P31_UNITS, RUNME_P31_TL (as 35-37), RUNME_P24_WAIT.
# ---------------------------------------------------------------------------
seam P24_WAIT RUNME_P24_WAIT 75
p24_live_check() {
    local unit inst agent out stale waited pa ll cl
    if [ -z "$P31_UNITS" ]; then say "  skip    no W1 units configured"; SKIPPED=$((SKIPPED+1)); return; fi
    for unit in $P31_UNITS; do
        inst="$(w1_instance_of "$unit")"; agent="$(p31_env_get "$W1_CONF_DIR/$inst.env" AGENT)"
        if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would read $agent's P-24 status fields"; DONE=$((DONE+1)); continue; fi
        waited=0
        while :; do
            out="$(TERMLINK_SIDECAR_STATUS_SOCKET="$W1_SOCK_DIR/$agent.status.sock" "$P31_TL" sidecar status --json 2>/dev/null)"
            stale="$(p31_json "$out" '"NOFIELDS" if "fields" not in v else ",".join(k for k in ["hub","revocation","consumers","skew","supervision"] if v["fields"].get(k,{}).get("state")!="fresh")')"
            [ -z "$stale" ] && [ -n "$out" ] && break
            [ "$waited" -ge "$P24_WAIT" ] && break
            sleep 5; waited=$((waited+5))
        done
        pa="$(p31_json "$out" 'v["strength_host"]["per_agent_accounts"]')"
        ll="$(p31_json "$out" 'v["latency_log"]')"
        cl="$(p31_json "$out" 'v["clear"]["state"] + " (" + v["clear"]["why"] + ")"')"
        if [ -z "$out" ] || [ "$stale" = "NOFIELDS" ]; then
            say "  FAILED  $agent: status carries no P-24 fields after ${P24_WAIT}s (sidecar older than P-24, or TERMLINK_SIDECAR_P24=off)"; FAILED=$((FAILED+1))
        elif [ -n "$stale" ]; then
            say "  FAILED  $agent: fields not fresh after ${P24_WAIT}s: $stale"; FAILED=$((FAILED+1))
        elif [ "${pa#no}" = "$pa" ]; then
            say "  FAILED  $agent: per_agent_accounts claims '$pa' (FCW-123: never claimed in PH-2)"; FAILED=$((FAILED+1))
        elif [ "$ll" != "ok" ]; then
            say "  FAILED  $agent: latency_log '$ll'"; FAILED=$((FAILED+1))
        else
            say "  skip    $agent: P-24 live — fields fresh; clear: $cl"; SKIPPED=$((SKIPPED+1))
        fi
    done
}

head2 "38. P-24 live: each W1 sidecar's status is stamped and honest (T-3708)"
p24_live_check

# ---------------------------------------------------------------------------
# 39. Origin reporting for one project, with a lockout guard (T-3850; T-3694 ruling A step 2)
# Switching a harness to origin reporting makes every claim without a checked origin `unknown`, and
# an unknown claim is ignored (FCW-53). On a project whose prompts cannot be proven human, that locks
# every session out of main. The hub cannot hold the evidence beforehand: a built-mode renewal writes
# no lease record. So the evidence is read where the origin is checked: the main holder's entry in its
# W1 sidecar's status (`activity.sessions[<session>]`: `s1` bound, `last_prompt.origin` human).
#   every run    -> readiness: holder, S1 bound, a checked human prompt within ORG_FRESH_S
#   off, no go   -> skip (listed only; the switch is the operator's act)
#   off, go, not ready -> FAILED naming every missing piece; nothing switched (the guard)
#   off, go, ready     -> switch on, read back `origin_reporting`, record the switch time -> OK
#   on, a human-counted record newer than the switch, or inside ORG_GRACE_S -> skip (live)
#   on, past the grace with none -> switch OFF, read back, REVERTED counted FAILED (look at why)
# The go is "<date>|<where it is recorded>"; empty until the operator rules (T-3694 step 5).
# Seams (fixtures only): RUNME_ORG_TL, RUNME_ORG_GO, RUNME_ORG_PROJECT, RUNME_ORG_HARNESS,
#   RUNME_ORG_SOCK_DIR, RUNME_ORG_STATE, RUNME_ORG_FRESH_S, RUNME_ORG_GRACE_S, RUNME_ORG_NOW_MS.
# ---------------------------------------------------------------------------
seam ORG_TL RUNME_ORG_TL "$(command -v termlink 2>/dev/null || echo termlink)"
# T-3694 step 5: operator ruling A, 2026-11-28, recorded in the task's Decisions. Fixtures set RUNME_ORG_GO="" (or
# their own value), so this default only applies to real runs.
ORG_GO="${RUNME_ORG_GO-2026-11-28|T-3694 Decisions (operator ruling A)}"
seam ORG_PROJECT RUNME_ORG_PROJECT "010-termlink"
seam ORG_HARNESS RUNME_ORG_HARNESS "claude-code"
seam ORG_SOCK_DIR RUNME_ORG_SOCK_DIR "/var/lib/termlink/sidecar"
seam ORG_STATE RUNME_ORG_STATE "$PROJECT_ROOT/.context/working/origin-reporting-switched-at"
seam ORG_FRESH_S RUNME_ORG_FRESH_S 86400
seam ORG_GRACE_S RUNME_ORG_GRACE_S 21600
org_now_ms() { if [ -n "${RUNME_ORG_NOW_MS:-}" ]; then echo "$RUNME_ORG_NOW_MS"; else echo $(( $(date +%s) * 1000 )); fi; }
org_reporting_on() {  # <main status json>: prints yes|no|"" (unreadable)
    p31_json "$1" '"yes" if "'"$ORG_HARNESS"'" in v["origin_reporting"] else "no"'
}
org_switch() {  # <on|off>: run the switch, then read it back; prints nothing, returns 0 when it reads back as asked
    local flag="" want=yes st
    [ "$1" = off ] && { flag="--off"; want=no; }
    "$ORG_TL" main origin-reporting --project "$ORG_PROJECT" --harness "$ORG_HARNESS" $flag --by "runme-T-3850" --json >/dev/null 2>&1
    st="$("$ORG_TL" main status --project "$ORG_PROJECT" --json 2>/dev/null)"
    [ "$(org_reporting_on "$st")" = "$want" ]
}
origin_reporting_guard() {
    local st on sess agent sc s1 po pat now missing="" since lh
    now="$(org_now_ms)"
    st="$("$ORG_TL" main status --project "$ORG_PROJECT" --json 2>/dev/null)"
    on="$(org_reporting_on "$st")"
    if [ -z "$on" ]; then
        say "  FAILED  $ORG_PROJECT: main status unreadable (no origin_reporting field): nothing judged, nothing switched"; FAILED=$((FAILED+1)); return
    fi
    sess="$(p31_json "$st" 'v["holder"]["session"]')"; agent="$(p31_json "$st" 'v["holder"]["agent"]')"
    if [ "$on" = yes ]; then
        since="$(cat "$ORG_STATE" 2>/dev/null)"; lh="$(p31_json "$st" 'v["last_human_at_ms"]')"
        [[ "$since" =~ ^[0-9]+$ ]] || since=0
        if [ "$since" -eq 0 ]; then
            # switched on outside this action: the revert clock starts the first time it is seen
            [ "$DRY_RUN" = "1" ] || echo "$now" > "$ORG_STATE"
            say "  skip    $ORG_PROJECT: origin reporting on ($ORG_HARNESS), switched outside this action; the ${ORG_GRACE_S}s revert clock starts now"; SKIPPED=$((SKIPPED+1)); return
        fi
        # T-3893: the hub leaves last_human_at_ms null when it cannot tie touches to the current claim
        # (main lapsed, a restart). Fall back to holder_human_age_s; neither readable is could-not-check,
        # never "no human" (runme-20261203T183322Z reverted 80 min after the operator typed).
        if ! [[ "$lh" =~ ^[0-9]+$ ]]; then
            local hage; hage="$(p31_json "$st" 'v["holder_human_age_s"]')"
            [[ "$hage" =~ ^[0-9]+$ ]] && lh=$(( now - hage * 1000 ))
        fi
        if [[ "$lh" =~ ^[0-9]+$ ]] && [ "$lh" -ge "$since" ] && [ "$since" -gt 0 ]; then
            say "  skip    $ORG_PROJECT: origin reporting on ($ORG_HARNESS); a human-counted record since the switch (last_human_at_ms $lh)"; SKIPPED=$((SKIPPED+1)); return
        fi
        if [ "$since" -gt 0 ] && [ $(( now - since )) -le $(( ORG_GRACE_S * 1000 )) ]; then
            say "  skip    $ORG_PROJECT: origin reporting on ($ORG_HARNESS); inside the ${ORG_GRACE_S}s grace, no human-counted record yet"; SKIPPED=$((SKIPPED+1)); return
        fi
        if ! [[ "$lh" =~ ^[0-9]+$ ]]; then
            say "  FAILED  $ORG_PROJECT: origin reporting on ($ORG_HARNESS); could not read the human record (last_human_at_ms and holder_human_age_s both missing) — nothing reverted; T-3893"; FAILED=$((FAILED+1)); return
        fi
        if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would switch $ORG_HARNESS origin reporting OFF for $ORG_PROJECT (no human-counted record since the switch)"; DONE=$((DONE+1)); return; fi
        if org_switch off; then
            rm -f "$ORG_STATE"
            say "  FAILED  REVERTED $ORG_PROJECT: origin reporting switched OFF ($ORG_HARNESS): no human-counted record since the switch, past the ${ORG_GRACE_S}s grace — claims count as built again; find why before switching again"
        else
            say "  FAILED  $ORG_PROJECT: origin reporting has no human-counted record since the switch, and switching it off did not read back — every claim may be ignored: switch it off by hand"
        fi
        FAILED=$((FAILED+1)); return
    fi
    # off: readiness from the holder's own sidecar
    if [ -z "$sess" ] || [ -z "$agent" ]; then missing="no main holder"
    else
        sc="$(TERMLINK_SIDECAR_STATUS_SOCKET="$ORG_SOCK_DIR/$agent.status.sock" "$ORG_TL" sidecar status --json 2>/dev/null)"
        s1="$(p31_json "$sc" 'v["activity"]["sessions"]["'"$sess"'"]["s1"]')"
        po="$(p31_json "$sc" '(v["activity"]["sessions"]["'"$sess"'"]["last_prompt"] or {}).get("origin","")')"
        pat="$(p31_json "$sc" '(v["activity"]["sessions"]["'"$sess"'"]["last_prompt"] or {}).get("at_ms","")')"
        # T-3881: the last CHECKED human prompt, whatever came after it. The last prompt alone is
        # always automated here: this agent's own runme watch delivers a task-notification to the
        # main session before action 39 runs (run of 2026-11-28 12:14Z refused on exactly that).
        # A sidecar older than T-3881 has no such field; the last_prompt reading stays the fallback.
        local hat
        hat="$(p31_json "$sc" '(v["activity"]["sessions"]["'"$sess"'"].get("last_human_prompt") or {}).get("at_ms","")')"
        if [[ "$hat" =~ ^[0-9]+$ ]]; then po=human pat="$hat"; fi
        if [ -z "$sc" ]; then missing="the holder's sidecar ($agent) status unreadable"
        else
            [ -z "$s1" ] || [ "${s1#unknown}" != "$s1" ] && missing="S1 not bound (${s1:-no entry for $sess})"
            if [ "$po" != human ]; then missing="${missing:+$missing; }no checked human prompt (last origin: ${po:-none})"
            elif ! [[ "$pat" =~ ^[0-9]+$ ]] || [ $(( now - pat )) -gt $(( ORG_FRESH_S * 1000 )) ]; then missing="${missing:+$missing; }the last human prompt is older than ${ORG_FRESH_S}s"
            fi
        fi
    fi
    if [ -z "$ORG_GO" ]; then
        say "  skip    $ORG_PROJECT: origin reporting off; no operator go recorded (readiness: ${missing:-ready})"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ -n "$missing" ]; then
        say "  FAILED  $ORG_PROJECT: go recorded ($ORG_GO) but NOT switched — the lockout guard refuses: $missing"; FAILED=$((FAILED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would switch $ORG_HARNESS to origin reporting for $ORG_PROJECT (go: $ORG_GO; ready)"; DONE=$((DONE+1)); return; fi
    if org_switch on; then
        echo "$now" > "$ORG_STATE"
        say "  OK      $ORG_PROJECT: $ORG_HARNESS switched to origin reporting and read back (go: $ORG_GO); revert check from the next run"; DONE=$((DONE+1))
    else
        say "  FAILED  $ORG_PROJECT: the switch did not read back as on"; FAILED=$((FAILED+1))
    fi
}

head2 "39. Origin reporting for $ORG_PROJECT, with a lockout guard (T-3850; T-3694 step 5 waits for your go)"
origin_reporting_guard

# ---------------------------------------------------------------------------
# ACTION 5b — acknowledge hub flap residue (T-3587; operator ruling 2026-10-26)
#
# After a crash loop the unit's NRestarts counter stays high once the hub is
# healthy again, and substrate-preflight warns "flap residue awaiting
# acknowledgment" (scripts/substrate-preflight.sh:739-743): clearing it is the
# operator's acknowledgement. 2026-10-25's stale-pidfile outage (T-3575) left 433.
# Runs `systemctl reset-failed` only when the unit is ACTIVE and NRestarts exceeds
# the preflight's max: a unit still failing is a live incident, not residue, and is
# never acknowledged. Verified by reading NRestarts back. Idempotent: at or below
# the max => skip.
# Seams (fixtures only): RUNME_HUB_SYSTEMCTL (from action 5).
# ---------------------------------------------------------------------------
HUB_NRESTARTS_MAX="${TERMLINK_PREFLIGHT_NRESTARTS_MAX:-5}"

ack_hub_flap() {
    local n state n2
    n="$("$HUB_SYSTEMCTL" show -p NRestarts --value "$HUB_UNIT" 2>/dev/null)"
    if [ -z "$n" ]; then
        say "  skip    $HUB_UNIT has no NRestarts here (no unit) — nothing to acknowledge"; SKIPPED=$((SKIPPED+1)); return
    fi
    if ! [[ "$n" =~ ^[0-9]+$ ]]; then
        say "  FAILED  unreadable NRestarts for $HUB_UNIT: '$n'"; FAILED=$((FAILED+1)); return
    fi
    if [ "$n" -le "$HUB_NRESTARTS_MAX" ]; then
        say "  skip    $HUB_UNIT NRestarts=$n (max $HUB_NRESTARTS_MAX) — no flap residue"; SKIPPED=$((SKIPPED+1)); return
    fi
    state="$("$HUB_SYSTEMCTL" is-active "$HUB_UNIT" 2>/dev/null)"
    if [ "$state" != "active" ]; then
        say "  FAILED  $HUB_UNIT is '${state:-unknown}' with NRestarts=$n — a live crash loop, not residue; not acknowledging"; FAILED=$((FAILED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would run: systemctl reset-failed $HUB_UNIT (NRestarts=$n, unit active)"; DONE=$((DONE+1)); return
    fi
    "$HUB_SYSTEMCTL" reset-failed "$HUB_UNIT" 2>/dev/null
    n2="$("$HUB_SYSTEMCTL" show -p NRestarts --value "$HUB_UNIT" 2>/dev/null)"
    state="$("$HUB_SYSTEMCTL" is-active "$HUB_UNIT" 2>/dev/null)"
    if [[ "$n2" =~ ^[0-9]+$ ]] && [ "$n2" -le "$HUB_NRESTARTS_MAX" ] && [ "$state" = "active" ]; then
        say "  OK      acknowledged: $HUB_UNIT NRestarts $n -> $n2, unit still active"; DONE=$((DONE+1))
    else
        say "  FAILED  reset-failed did not clear the counter: NRestarts=${n2:-?} (was $n), unit '${state:-unknown}'"; FAILED=$((FAILED+1))
    fi
}

head2 "5b. Acknowledge hub flap residue (T-3587, the 2026-10-25 outage)"
ack_hub_flap

# ---------------------------------------------------------------------------
# ACTION 6 — upgrade remote fleet hubs we have a foothold on (T-3290; operator
# authorized forced upgrades of .122 and .121, 2026-09-30)
#
# runme's install actions only touch THIS host. .122 (ring20-management) served
# 0.11.1411. It is upgraded through scripts/fleet-deploy-binary.sh (T-1420):
# stream the musl-static build over one of .122's remote-exec sessions and
# --probe that it executes there (PL-100). The swap then follows how the hub is
# supervised: if the host has a termlink-hub.service, install over the unit's
# ExecStart binary and `systemctl restart` (G-070; the first run found .122 had
# moved from a watchdog to systemd, and fleet-deploy-binary's guard rightly
# refused --swap-restart); otherwise --swap-restart for a watchdog-launched hub.
# .121 (ring20-dashboard) joined on 2026-10-02 (T-3323): it now has a root
# remote-exec session, and its hub runs detached (no systemd unit), so it takes the
# --swap-restart path. That path relaunches with the RUNNING hub's runtime dir and
# arguments, read from /proc, so the secret and cert stay where they are (PL-021).
# .132 (greenfield) joined on 2026-10-13 (operator: "upgrade 132 too"): it served
# 0.12.61; root remote-exec sessions exist there, and its hub runs detached
# (`hub start --tcp 0.0.0.0:9100`, no systemd unit), so it also takes --swap-restart.
# .141 (laptop-141) is deliberately NOT listed: a customer machine, operator ruling.
#
# Build cost (T-3292): the musl build runs only when some hub is behind. A hub is
# current if it serves the version of any current-code build (host or musl).
# The 0.11.679 musl that sat in target/ (shipping it would have DOWNGRADED .122)
# has no build record, so it is always rebuilt before anything ships.
# Verified after: fleet doctor status ok (the HMAC secret still authenticates) AND
# hub_version == the deployed musl version; `tofu verify` exits 0 (cert unchanged).
# Seams (fixtures only): RUNME_FLEET_HUBS, RUNME_MUSL_SRC, RUNME_FLEET_DEPLOY,
# RUNME_FLEET_DOCTOR, RUNME_FLEET_REMOTE, RUNME_TOFU, RUNME_FLEET_WAIT_SECS.
# ---------------------------------------------------------------------------
# greenfield (.132) was out between its first swap (2026-10-13: the hub moved to a
# fresh runtime dir, new cert + secret) and T-3437, which resolves the running
# hub's real dir from its own environment, refuses to stop it when that cannot be
# confirmed, and fails the deploy if the cert changes. Back in from 2026-10-14.
FLEET_HUBS="${RUNME_FLEET_HUBS:-ring20-management ring20-dashboard greenfield}"
# T-3887: hosts on scripts/fleet-hold.list are dropped here, so actions 6, 22b, 23 and 24 (and the re-mint they
# install) never contact them; action 6 prints one HELD line per held host with the reason.
seam FLEET_HOLD_FILE RUNME_FLEET_HOLD_FILE "$PROJECT_ROOT/scripts/fleet-hold.list"
FLEET_HELD=""
_fk=""
for _h in $FLEET_HUBS; do
    if awk -F'\t' -v h="$_h" '$1==h {f=1} END {exit !f}' "$FLEET_HOLD_FILE" 2>/dev/null; then FLEET_HELD="$FLEET_HELD $_h"; else _fk="$_fk $_h"; fi
done
FLEET_HUBS="${_fk# }"; FLEET_HELD="${FLEET_HELD# }"
fleet_hold_report() {
    local h
    for h in $FLEET_HELD; do
        say "  HELD    $h: $(awk -F'\t' -v h="$h" '$1==h {print $2; exit}' "$FLEET_HOLD_FILE") — nothing sent to it (scripts/fleet-hold.list, T-3887)"; HELD=$((HELD+1))
    done
}
seam MUSL_SRC RUNME_MUSL_SRC "$PROJECT_ROOT/target/x86_64-unknown-linux-musl/local-fast/termlink"
seam FLEET_DEPLOY RUNME_FLEET_DEPLOY "bash $PROJECT_ROOT/scripts/fleet-deploy-binary.sh"
seam FLEET_DOCTOR RUNME_FLEET_DOCTOR "termlink fleet doctor --json"
seam FLEET_REMOTE RUNME_FLEET_REMOTE ""
seam TOFU RUNME_TOFU "termlink tofu verify"
FLEET_WAIT="${RUNME_FLEET_WAIT_SECS:-90}"
STAGED=/tmp/termlink.new

fleet_hub_field() {  # <hub-name> <field> -> value from fleet doctor, empty if absent
    timeout 60 $FLEET_DOCTOR 2>/dev/null | python3 -c '
import json,sys
try: d=json.load(sys.stdin)
except Exception: sys.exit(0)
for h in d.get("hubs",[]):
    if h.get("hub")==sys.argv[1]: print(h.get(sys.argv[2]) or ""); break
' "$1" "$2"
}

fleet_remote() {  # <hub> <shell command> -> stdout of the command run on that hub's host
    if [ -n "$FLEET_REMOTE" ]; then $FLEET_REMOTE "$1" "$2"; return; fi
    local sid; sid="$(timeout 30 termlink remote list "$1" 2>/dev/null | awk 'NR==3 {print $1}')"
    [ -n "$sid" ] || return 3
    timeout 70 termlink remote exec --timeout 60 "$1" "$sid" "$2"
}

upgrade_fleet_hubs() {
    local host_ver musl_ver="" hub have addr pending=""
    host_ver="$("$TL_SRC" --version 2>/dev/null | awk '{print $2}')"
    build_is_current musl "$MUSL_SRC" && musl_ver="$("$MUSL_SRC" --version 2>/dev/null | awk '{print $2}')"
    # Which hubs are behind? A hub is current if it serves the version of ANY
    # current-code build (host or musl): across docs-only commits the two version
    # strings can differ while the code is identical, and treating that as "behind"
    # would redeploy on every run.
    for hub in $FLEET_HUBS; do
        have="$(fleet_hub_field "$hub" hub_version)"
        if [ -n "$have" ] && { [ "$have" = "$host_ver" ] || [ "$have" = "$musl_ver" ]; }; then
            say "  skip    $hub already serves $have (current code)"; SKIPPED=$((SKIPPED+1))
        else
            pending="$pending $hub"
        fi
    done
    [ -n "$pending" ] || return 0
    # Only now is the musl build worth its cost (T-3292). A musl binary with no
    # build record — like the 0.11.679 one in target/ — is never "current", so the
    # downgrade trap stays closed: it is rebuilt before anything ships.
    cached_build musl "$MUSL_SRC" build --profile local-fast --target x86_64-unknown-linux-musl -p termlink || return
    local want; want="$("$MUSL_SRC" --version 2>/dev/null | awk '{print $2}')"
    if [ -z "$want" ]; then
        if [ "$DRY_RUN" = "1" ]; then want="(to be built)"; else
            say "  FAILED  musl binary $MUSL_SRC does not run — nothing shipped"; FAILED=$((FAILED+1)); return; fi
    fi
    local i st unitbin out
    for hub in $pending; do
        have="$(fleet_hub_field "$hub" hub_version)"; addr="$(fleet_hub_field "$hub" address)"
        if [ -z "$addr" ]; then
            say "  FAILED  $hub not found or unreachable in fleet doctor — cannot upgrade"; FAILED=$((FAILED+1)); continue
        fi
        if [ "$DRY_RUN" = "1" ]; then
            say "  [DRY]   would stage musl $want on $hub ($addr, now ${have:-unknown}), probe it, then restart its hub (systemd unit if present)"; DONE=$((DONE+1)); continue
        fi
        say "  deploy  $hub ($addr): ${have:-unknown} -> $want"
        # Stage + probe only; the swap is chosen below by how the hub is supervised.
        if ! $FLEET_DEPLOY "$hub" --binary "$MUSL_SRC" --dst "$STAGED" --probe >/tmp/.runme-deploy-"$hub".log 2>&1; then
            say "  FAILED  staging on $hub failed (see /tmp/.runme-deploy-$hub.log)"; FAILED=$((FAILED+1)); continue
        fi
        unitbin="$(fleet_remote "$hub" 'systemctl cat termlink-hub 2>/dev/null | sed -n "s/^ExecStart=\([^ ]*\).*/\1/p" | head -1' 2>/dev/null | tr -d '\r' | tail -1)"
        # T-3366: the staged binary refuses to start beside existing state without hub.id
        # (FCW-79). Migrate first, against the RUNNING hub's own runtime dir (from its
        # environment); the adopted id must be the one fleet doctor already reports
        # (no inbox renamed). Not confirmed => no swap.
        local id0 adopt adopt_all
        id0="$(fleet_hub_field "$hub" hub_id)"
        if ! [[ "$id0" =~ ^[0-9a-f]{16}$ ]]; then
            say "  FAILED  $hub: fleet doctor states no hub_id for it — cannot migrate against the served id, not swapping"; FAILED=$((FAILED+1)); continue
        fi
        # --expect: adopt-id refuses, writing nothing, if the id it would write differs from the
        # served one (review r1 #4); the key must belong to the hub process's user (FCW-82).
        # T-4097 run 20261227T203153Z: the hub process is the unit's MainPID, else the oldest ROOT
        # `termlink hub start`. The oldest of any user was wrong on greenfield: a user's own hub
        # (pid 423, /home/dimitri/.termlink/hub-persist) outlived the fleet hub's restart, so
        # adopt-id read the wrong runtime dir and (rightly) refused.
        adopt="$(fleet_remote "$hub" "if ! h=\$($STAGED hub adopt-id --help 2>&1); then case \"\$h\" in *'unrecognized subcommand'*) echo RUNME-ADOPT-NA ;; *) echo RUNME-ADOPT-PROBEFAIL ;; esac; exit 0; fi; p=\$(systemctl show -p MainPID --value termlink-hub 2>/dev/null); case \"\$p\" in ''|0) p=\$(pgrep -o -u 0 -f '^[^ ]*termlink hub start') ;; esac; rt=\$(tr '\\0' '\\n' </proc/\$p/environ 2>/dev/null | sed -n 's/^TERMLINK_RUNTIME_DIR=//p'); if [ -z \"\$rt\" ] || [ ! -d \"\$rt\" ]; then echo RUNME-ADOPT-NORT; exit 0; fi; o=\$(TERMLINK_RUNTIME_DIR=\$rt $STAGED hub adopt-id --expect $id0 2>&1) || { echo RUNME-ADOPT-REFUSED \$o; exit 0; }; printf '%s\\n' \"\$o\" | sed 's/^/RUNME-ADOPT-LINE /'; [ \"\$(stat -c %u \$rt/hub.signing.key)\" = \"\$(stat -c %u /proc/\$p)\" ] || { echo RUNME-ADOPT-UID; exit 0; }; echo RUNME-ADOPT-OK \$(tr -d '\\n' < \$rt/hub.id) \$rt" 2>&1 | tr -d '\r')"
        case "$adopt" in
          *RUNME-ADOPT-NA*) id0="" ;;
          *RUNME-ADOPT-OK*)
            adopt_all="$adopt"
            adopt="$(printf '%s\n' "$adopt" | sed -n 's/.*RUNME-ADOPT-OK \([0-9a-f]\{16\}\) .*/\1/p' | tail -1)"
            if [ "$adopt" != "$id0" ]; then
                say "  FAILED  $hub: hub.id on disk '${adopt:-unreadable}' is not the id it serves ('$id0') — not swapping"; FAILED=$((FAILED+1)); continue
            fi
            printf '%s\n' "$adopt_all" | sed -n 's/.*RUNME-ADOPT-LINE //p' | while IFS= read -r l; do say "  adopt   $hub: $l"; done; say "  adopt   $hub hub.id $adopt (unchanged)" ;;
          *RUNME-ADOPT-NORT*)
            say "  FAILED  $hub: cannot confirm the running hub's TERMLINK_RUNTIME_DIR, so hub.id cannot be migrated — not swapping (the new hub would refuse to start)"; FAILED=$((FAILED+1)); continue ;;
          *RUNME-ADOPT-REFUSED*)
            say "  FAILED  $hub: hub adopt-id refused: $(printf '%s' "$adopt" | sed -n 's/.*RUNME-ADOPT-REFUSED //p' | tail -1) — nothing written, not swapping"; FAILED=$((FAILED+1)); continue ;;
          *RUNME-ADOPT-UID*)
            say "  FAILED  $hub: hub.signing.key is not owned by the hub process's user (it would refuse it) — not swapping"; FAILED=$((FAILED+1)); continue ;;
          *)
            say "  FAILED  $hub: hub adopt-id did not confirm: $(printf '%s' "$adopt" | tail -1) — not swapping"; FAILED=$((FAILED+1)); continue ;;
        esac
        if [ -n "$unitbin" ]; then
            # G-070: a systemd-supervised hub is restarted THROUGH its unit. The
            # restart is delayed and detached so this exec (which rides on that
            # hub) returns before the hub goes down.
            say "  swap    $hub runs under termlink-hub.service ($unitbin): install + systemctl restart"
            out="$(fleet_remote "$hub" "install -m 755 $STAGED $unitbin && (setsid sh -c 'sleep 2; systemctl restart termlink-hub' </dev/null >/dev/null 2>&1 &) && echo RUNME-SWAP-OK" 2>&1)"
            case "$out" in *RUNME-SWAP-OK*) : ;; *)
                say "  FAILED  install/restart on $hub did not confirm: $(printf '%s' "$out" | tail -1)"; FAILED=$((FAILED+1)); continue ;; esac
        else
            say "  swap    $hub has no termlink-hub unit: fleet-deploy-binary --swap-restart (watchdog-launched hub)"
            if ! $FLEET_DEPLOY "$hub" --binary "$MUSL_SRC" --dst "$STAGED" --probe --swap-restart >>/tmp/.runme-deploy-"$hub".log 2>&1; then
                say "  FAILED  swap-restart on $hub failed (see /tmp/.runme-deploy-$hub.log)"; FAILED=$((FAILED+1)); continue
            fi
        fi
        for i in $(seq 1 "$FLEET_WAIT"); do
            [ "$(fleet_hub_field "$hub" hub_version)" = "$want" ] && break; nap 1
        done
        have="$(fleet_hub_field "$hub" hub_version)"; st="$(fleet_hub_field "$hub" status)"
        local id1=""; [ -n "$id0" ] && id1="$(fleet_hub_field "$hub" hub_id)"
        if [ -n "$id0" ] && [ "$id1" != "$id0" ]; then
            say "  FAILED  $hub after deploy: hub_id '${id1:-none}' is not '$id0' (T-3366: the id must survive the restart)"; FAILED=$((FAILED+1))
        elif [ "$have" = "$want" ] && [ "$st" = "ok" ] && $TOFU "$addr" >/dev/null 2>&1; then
            say "  OK      upgraded and verified: $hub serves $have; fleet doctor ok (secret still authenticates); tofu verify ok (cert unchanged)${id0:+; hub_id $id0 unchanged}"; DONE=$((DONE+1))
        else
            say "  FAILED  $hub after deploy: version='${have:-none}' status='${st:-none}' (want $want/ok), or tofu verify failed — see /tmp/.runme-deploy-$hub.log"; FAILED=$((FAILED+1))
        fi
    done
}

head2 "6. Fleet hubs reachable from here (T-3290; .121 added by T-3323, .132 on 2026-10-13)"
fleet_hold_report
upgrade_fleet_hubs

# ---------------------------------------------------------------------------
# ACTION 7 — one-time reap of idle zombie `register --shell` sessions
# (T-3297, T-3291 S3b; operator GO on T-3291 recorded 2026-09-30)
#
# T-3291 measured ~480 idle, detached tmux shells nobody had touched since
# creation (~4 GB). T-3294 now ends a session when its shell ends, but a shell
# left idle at its prompt — the vendored dispatch never exits it (S3a, upstream)
# — stays a zombie. Targets come from scripts/lib/session-zombies.py, the SAME
# detector as the daily session-leak canary, so this terminates exactly what the
# canary flags: a tmux pane, older than 24 h, shell with no child, session not
# attached, launcher not alive. Systemd-supervised agents are never targets.
#
# Safety: every target is listed BEFORE any is touched; right before each signal
# /proc/<pid>/cmdline is re-read and must still be `termlink register --name
# <that name>` (pid reuse guard) — a mismatch is skipped and reported. SIGTERM
# only, never SIGKILL: a post-T-3293 register removes its own files on SIGTERM
# and its tmux pane closes; an older binary dies by default and the hub sweep
# removes what it leaves. A target still alive after the bound is FAILED, not
# escalated. Idempotent: no zombies => skip.
# Seams (fixtures only): RUNME_ZOMBIE_DETECT (command printing detector JSON),
# RUNME_ZOMBIE_PROC (proc root), RUNME_ZOMBIE_KILL (signal command),
# RUNME_ZOMBIE_WAIT_SECS.
# ---------------------------------------------------------------------------
seam ZOMBIE_DETECT RUNME_ZOMBIE_DETECT "python3 $PROJECT_ROOT/scripts/lib/session-zombies.py"
seam ZOMBIE_PROC RUNME_ZOMBIE_PROC "/proc"
seam ZOMBIE_KILL RUNME_ZOMBIE_KILL "kill -TERM"
ZOMBIE_WAIT="${RUNME_ZOMBIE_WAIT_SECS:-10}"

# T-3491: the reap itself lives in scripts/reap-zombie-sessions.sh so the daily cron
# runs the same code. The seams above are still resolved HERE (so a fixture run that
# misses one refuses, T-3299) and passed to the script explicitly.
reap_zombie_sessions() {
    local out rc
    local args=(); [ "$DRY_RUN" = "1" ] && args=(--dry-run)
    out="$(RUNME_ZOMBIE_DETECT="$ZOMBIE_DETECT" RUNME_ZOMBIE_PROC="$ZOMBIE_PROC" \
           RUNME_ZOMBIE_KILL="$ZOMBIE_KILL" RUNME_ZOMBIE_WAIT_SECS="$ZOMBIE_WAIT" \
           bash "$PROJECT_ROOT/scripts/reap-zombie-sessions.sh" "${args[@]}")"; rc=$?
    [ -n "$out" ] && say "$out"
    if [ "$rc" != "0" ]; then FAILED=$((FAILED+1))
    elif grep -q "^  skip    no zombie sessions" <<< "$out"; then SKIPPED=$((SKIPPED+1))
    else DONE=$((DONE+1)); fi
}

head2 "7. Zombie register sessions — one-time reap (T-3297, T-3291 S3b)"
reap_zombie_sessions

# ---------------------------------------------------------------------------
# ACTION 8 — this project's Claude sessions sign as claude-termlink's own key
# (T-3303; operator GO on T-3302 option B, 2026-10-01)
#
# Every session here signed with the shared host key (d1993c2c3ec44c94), so on
# the wire this agent, pen-agent and 126 other sessions were indistinguishable
# and attribution fell back to unsigned metadata. Setting
# TERMLINK_AGENT_ID=claude-termlink in the project's Claude settings env makes
# its sessions resolve the per-agent key (6738c073bbcc587a), as the systemd
# agents already do with --identity-key. Takes effect for NEW sessions.
# The enforcement-config file .claude/settings.json is protected (B-005) and
# untouched; this merges ONE key into .claude/settings.local.json and verifies
# every other key is unchanged. Idempotent. Both sidecar mailboxes stay watched
# through the transition (T-3303 AC2).
# Seam (fixtures only): RUNME_CLAUDE_LOCAL_SETTINGS.
# ---------------------------------------------------------------------------
seam CLAUDE_LOCAL_SETTINGS RUNME_CLAUDE_LOCAL_SETTINGS "$PROJECT_ROOT/.claude/settings.local.json"

set_agent_identity_env() {
    local f="$CLAUDE_LOCAL_SETTINGS" res
    res="$(python3 - "$f" "$DRY_RUN" <<'EOP'
import json, os, sys, copy
p, dry = sys.argv[1], sys.argv[2] == "1"
d = json.load(open(p)) if os.path.exists(p) else {}
if d.get("env", {}).get("TERMLINK_AGENT_ID") == "claude-termlink":
    print("skip"); sys.exit(0)
if dry:
    print("dry"); sys.exit(0)
before = copy.deepcopy(d)
d.setdefault("env", {})["TERMLINK_AGENT_ID"] = "claude-termlink"
tmp = p + ".runme-tmp"
with open(tmp, "w") as fh:
    json.dump(d, fh, indent=2); fh.write("\n")
os.replace(tmp, p)
after = json.load(open(p))
others_same = {k: v for k, v in after.items() if k != "env"} == {k: v for k, v in before.items() if k != "env"}
env_same = {k: v for k, v in after.get("env", {}).items() if k != "TERMLINK_AGENT_ID"} == before.get("env", {})
print("ok" if after["env"]["TERMLINK_AGENT_ID"] == "claude-termlink" and others_same and env_same else "mismatch")
EOP
)" || res="error"
    case "$res" in
        skip) say "  skip    $f already sets TERMLINK_AGENT_ID=claude-termlink"; SKIPPED=$((SKIPPED+1)) ;;
        dry)  say "  [DRY]   would add env.TERMLINK_AGENT_ID=claude-termlink to $f (all other keys preserved)"; DONE=$((DONE+1)) ;;
        ok)   say "  OK      set and verified: $f env.TERMLINK_AGENT_ID=claude-termlink; every other key unchanged (new sessions sign as 6738c073)"; DONE=$((DONE+1)) ;;
        *)    say "  FAILED  could not set or verify TERMLINK_AGENT_ID in $f ($res)"; FAILED=$((FAILED+1)) ;;
    esac
}

head2 "8. Claude sessions sign with claude-termlink's own key (T-3303, T-3302 GO option B)"
set_agent_identity_env

# ---------------------------------------------------------------------------
# ACTION 9 — keep one record per probe source on health:ring20-fedprobe
# (T-2988; operator ruling SQ-10 a+b, 2026-10-01)
#
# ring20's federation round-trip probe (scripts/check-termlink-federation.sh on .122)
# posts a FED-PROBE-RT marker here every ~15 min, reads it back, and alerts on a
# failed round trip; it needs only the latest record. The operator ruled: bound it,
# "latest-per-cv-key if ring20 tags, else keep the last 100". The first run (2026-10-01)
# applied messages:100. ring20 now tags every post metadata.cv_key=ring20-fedprobe-<host>
# (confirmed 2026-10-24, msg 28f8b888; all 104 records tagged), so this applies the
# ruling's first branch: latest-per-cv-key, i.e. one record per probe source. Untagged
# records would be kept, never dropped, so the count cannot fall below what is untagged.
# Idempotent: skips when already latest_per_cv_key with <= FEDPROBE_MAX_AFTER records;
# verifies by re-reading retention and count after the sweep. A missing topic is a skip.
# Seam (fixtures only): RUNME_FEDPROBE_TL (the termlink CLI).
# ---------------------------------------------------------------------------
seam FEDPROBE_TL RUNME_FEDPROBE_TL "termlink"
FEDPROBE_TOPIC="health:ring20-fedprobe"
FEDPROBE_MAX_AFTER=10   # one per probe source; ring20 runs one source today

fedprobe_state() {  # -> "<kind> <value> <count>" or "missing"
    $FEDPROBE_TL channel info "$FEDPROBE_TOPIC" --json 2>/dev/null | python3 -c '
import json, sys
try:
    d = json.load(sys.stdin)
except Exception:
    print("missing"); sys.exit(0)
r = d.get("retention") or {}
if "count" not in d:
    print("missing"); sys.exit(0)
print(r.get("kind", "?"), r.get("value", 0), d.get("count", 0))'
}

bound_fedprobe() {
    local st kind value count
    st="$(fedprobe_state)"
    if [ "$st" = "missing" ] || [ -z "$st" ]; then
        say "  skip    $FEDPROBE_TOPIC not found on the local hub (nothing to bound)"; SKIPPED=$((SKIPPED+1)); return
    fi
    read -r kind value count <<< "$st"
    if [ "$kind" = "latest_per_cv_key" ] && [ "$count" -le "$FEDPROBE_MAX_AFTER" ]; then
        say "  skip    $FEDPROBE_TOPIC already keeps the latest record per cv_key ($count records)"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would set $FEDPROBE_TOPIC retention $kind -> latest-per-cv-key and sweep ($count records now)"; DONE=$((DONE+1)); return
    fi
    $FEDPROBE_TL channel set-retention "$FEDPROBE_TOPIC" --retention latest-per-cv-key >/dev/null 2>&1
    $FEDPROBE_TL channel sweep "$FEDPROBE_TOPIC" >/dev/null 2>&1
    read -r kind value count <<< "$(fedprobe_state)"
    if [ "$kind" = "latest_per_cv_key" ] && [ "${count:-999999}" -le "$FEDPROBE_MAX_AFTER" ]; then
        say "  OK      $FEDPROBE_TOPIC now keeps the latest record per cv_key; swept to $count records (verified)"; DONE=$((DONE+1))
    else
        say "  FAILED  $FEDPROBE_TOPIC: after set-retention + sweep it reads '$kind $value $count'"; FAILED=$((FAILED+1))
    fi
}

head2 "9. Keep one record per probe source on health:ring20-fedprobe (T-2988, SQ-10)"
bound_fedprobe

# ---------------------------------------------------------------------------
# ACTION 10 — restart notify-sidecars that run stale code (T-3325)
#
# A sidecar is a long-lived process: editing scripts/notify-sidecar.sh changes nothing
# for one already running (T-3205). T-3325 changed it so a sidecar wakes only for mail
# addressed to its agent (five-level circuit, operator ruling Q1 = C). Until each
# sidecar restarts, it keeps waking the wrong agent. The supervisor never restarts a
# live sidecar, and a restart posts receipts peers can see and can inject into live
# prompts, so it is an operator action, here.
# Idempotent: skipped when check-stale-sidecar-code reports none stale. Otherwise each
# stale pid gets SIGTERM; one supervisor sweep starts the missing ones from
# notify-sidecar-agents.conf; then the detector runs again. Verified: stale_count is 0
# and at least as many sidecars run current code as were restarted. Fail-closed: an
# unreadable detector result is FAILED, never a skip.
# Seams (fixtures only): RUNME_SIDECAR_DETECT, RUNME_SIDECAR_KILL, RUNME_SIDECAR_SUPERVISOR.
# ---------------------------------------------------------------------------
seam SIDECAR_DETECT RUNME_SIDECAR_DETECT "bash $PROJECT_ROOT/scripts/check-stale-sidecar-code.sh --json"
seam SIDECAR_KILL RUNME_SIDECAR_KILL "kill"
seam SIDECAR_SUPERVISOR RUNME_SIDECAR_SUPERVISOR "bash $PROJECT_ROOT/scripts/notify-sidecar-supervisor.sh --quiet"

sidecar_state() {  # -> "<stale_count> <current_count> <pid:agent,...>" or "error"
    $SIDECAR_DETECT 2>/dev/null | python3 -c '
import json, sys
try:
    d = json.load(sys.stdin)
    s = d["stale_count"]; c = d["current_count"]
except Exception:
    print("error"); sys.exit(0)
print(s, c, ",".join("%s:%s" % (x.get("pid"), x.get("agent_id")) for x in d.get("stale", [])) or "-")'
}

restart_stale_sidecars() {
    local st stale current list pid agents="" n=0 i
    st="$(sidecar_state)"
    if [ "$st" = "error" ] || [ -z "$st" ]; then
        say "  FAILED  check-stale-sidecar-code gave no readable result; cannot tell which sidecars are stale"; FAILED=$((FAILED+1)); return
    fi
    read -r stale current list <<< "$st"
    if [ "$stale" = "0" ]; then
        say "  skip    all $current notify-sidecar(s) already run the current code"; SKIPPED=$((SKIPPED+1)); return
    fi
    for i in ${list//,/ }; do agents="$agents ${i#*:}"; done
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would restart $stale stale sidecar(s):$agents"; DONE=$((DONE+1)); return
    fi
    for i in ${list//,/ }; do
        pid="${i%%:*}"
        $SIDECAR_KILL "$pid" 2>/dev/null && n=$((n+1))
        for _ in 1 2 3 4 5 6 7 8 9 10; do kill -0 "$pid" 2>/dev/null || break; nap 1; done
    done
    $SIDECAR_SUPERVISOR >/dev/null 2>&1
    nap 2
    read -r stale current list <<< "$(sidecar_state)"
    if [ "$stale" = "0" ] && [ "${current:-0}" -ge "$n" ] 2>/dev/null; then
        say "  OK      restarted $n sidecar(s) onto current code:$agents (verified: 0 stale, $current current)"; DONE=$((DONE+1))
    else
        say "  FAILED  after restart: stale=$stale current=$current (wanted 0 stale, >= $n current). Check: bash scripts/check-stale-sidecar-code.sh"; FAILED=$((FAILED+1))
    fi
}

head2 "10. Restart notify-sidecars onto the current code (T-3325 addressing)"
restart_stale_sidecars

# ---------------------------------------------------------------------------
# ACTION 11 — schedule the hourly vector-index reindex (T-3336)
#
# The vector database behind `fw ask` / RAG stopped at T-2508 (early August): this
# project's .context/cron-registry.yaml never had `index-reindex-hourly`, and the
# reindex verb could not import the framework's web/ module in a vendored checkout
# anyway (fixed in T-3336). Installs the registry crontab via `fw cron install`
# (its dry run adds exactly this one line). Idempotent: skipped when the installed
# file already carries `fw" index reindex`. Verified on disk after installing.
# Seams (fixtures only): RUNME_AUDIT_CRON_FILE, RUNME_FW.
# ---------------------------------------------------------------------------
seam AUDIT_CRON_FILE RUNME_AUDIT_CRON_FILE "/etc/cron.d/agentic-audit-termlink"

schedule_reindex() {
    if grep -q 'index reindex' "$AUDIT_CRON_FILE" 2>/dev/null; then
        say "  skip    $AUDIT_CRON_FILE already schedules the hourly vector reindex"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would run: fw cron install (adds the hourly 'fw index reindex' line to $AUDIT_CRON_FILE)"; DONE=$((DONE+1)); return
    fi
    (cd "$PROJECT_ROOT" && $FW cron install >/dev/null 2>&1)
    if grep -q 'index reindex' "$AUDIT_CRON_FILE" 2>/dev/null; then
        say "  OK      hourly vector reindex installed and verified in $AUDIT_CRON_FILE"; DONE=$((DONE+1))
    else
        say "  FAILED  fw cron install ran but $AUDIT_CRON_FILE has no 'index reindex' line"; FAILED=$((FAILED+1))
    fi
}

head2 "11. Schedule the hourly vector-index reindex (T-3336)"
schedule_reindex

# ---------------------------------------------------------------------------
# ACTION 11a — upgrade the vendored framework to AEF v1.8.16-be.123 (T-4100; was be.122, T-4099)
#
# T-3880 retargeted be.73 -> be.74 (d00fd79ab) on 2026-11-28: be.73's T-5437 still missed, because a
# task-notification record is written AFTER the hook (our sample: hook_id == record id, record not yet on disk).
# be.74 carries AEF T-5439: origin from the "<task-notification>" envelope in the hook payload, no transcript
# needed. No preserved file changed and nothing deleted be.73 -> be.74; the T-3880 merge set still holds.
# Marker: lib/sidecar/adapter2.py defines TASK_NOTIFICATION_ENVELOPE (T-5439).
# T-3880 retarget be.70 -> be.73 (10a7ac986 -> 7046cc2fd): AEF T-5437. On task-notification turns the hook's
# prompt_id matches no transcript prompt record, so be.70 still classified them human/inferred (our T-3694, first
# field sample 2026-11-27); be.73 considers prompt records only and lets the newest one (written within 5 s) decide.
# No preserved file changed upstream; .context/vendor-merges/T-3880 restates the T-3876 merge (ours == merged).
# Marker: lib/sidecar/adapter2.py carries newest_kind (T-5437's new log field).
#
# T-3876 retarget be.67 -> be.70 (ca1f5fb45 -> 10a7ac986): AEF T-5379 (origin: match the transcript record by
# prompt_id with a bounded re-read; our T-3694 step 5 waits on it) and AEF T-5430 (replaces a fail-open claude-fw
# resume rule that be.67/be.68 carry). One preserved file changed (lib/sidecar_cli.py, one line; identical blob
# cbdcf9511373 at be.69 and be.70, confirmed by AEF msg 8ca6d694); merged clean into .context/vendor-merges/T-3876.
# Marker: lib/sidecar/adapter2.py carries REREAD_TOTAL_S (T-5379); lib/conversation-holder.sh carries T-5430.
#
# T-3875 retarget be.61 -> be.67 (a32434f98 -> ca1f5fb45): AEF T-5425, a hook that refuses by exit 2 counts as a
# refusal, not a failure (our report P-082, T-3670's Hook-threshold WARN). Three preserved files changed upstream
# (agents/termlink/bvp-estimator/estimator.py, lib/bvp.sh, lib/sidecar_cli.py); merges in .context/vendor-merges/T-3875.
# estimator.py had one conflict, resolved to keep BOTH fallbacks: upstream T-3513 (fabric paths) first, our T-3189
# (text-derived) last before UNMEASURED; tests/bvp-derived-blast-radius-fixtures.sh 34/0 on the merge.
#
# T-3824 retarget be.57 -> be.59 (tag -> commit ea167a69d, 170 commits; be.58 skipped): AEF T-5225, the PreToolUse
# hook agents/context/block-cross-session-messages.sh that refuses SendMessage / SendToProject / SendToProjectContext
# with the fixed line "FW-DENY: cross-session-messaging (T-5225)" (the operator's rule, our T-3712), T-5236 and the
# be.58 fixes T-5141/T-5142. Two preserved files changed be.57 -> be.59 (agents/handover/handover.sh,
# lib/sidecar_cli.py); both 3-way merged clean (base be.57) into .context/vendor-merges/T-3824 with a manifest whose
# "ours" hashes are the CURRENT vendored copies (checked 2026-11-18).
#
# T-3812 retarget: be.54 (tag object e85a75e09 -> commit c6c0a6738, 141 commits past be.52) carries
# AEF T-5180 (operator widening: `human_ac_ticks.py delegation widen`, for T-1632/T-2258/T-3685
# under ruling T-3800) and T-5170 (alias-aware hint on a refused bare-name send). No preserved
# file changed be.52 -> be.54 (all 9 present upstream compared blob-for-blob). The T-3802 set
# cannot be reused (its "ours" is be.51's copy; the operator run of 2026-11-17 08:50Z refused it,
# rightly), so .context/vendor-merges/T-3812 restates the two merged files: ours = the vendored
# T-3802 merge, theirs = be.54 (== be.52), merged = ours unchanged.
#
# T-3802 retarget (previous): be.52 (tag object 24308c846 -> commit 3e064047d) carries our T-3798 asks:
# T-5148 inbox aliases, T-5149 orphan detector, T-5150 refuse unknown bare names, T-5157
# `fw sidecar inbox --mark-read`. Two preserved files changed be.51 -> be.52: sidecar_cli.py
# (clean) and web/blueprints/discovery.py (one conflict, resolved to upstream's removal of the
# index-build helper; our comment wording kept). Merges + manifest in .context/vendor-merges/T-3802.
#
# T-3794 retarget (previous): be.51 (c27b56a1a) carries AEF T-5137, the send-guard fix we filed as T-3790
# (a reader that fetched within a day counts as present). Three preserved files changed
# be.49 -> be.51 and merged clean (check-active-task.sh, safe-commands.sh, sidecar_cli.py),
# stored with their manifest in .context/vendor-merges/T-3794. Below: the T-3778 history.
#
# be.49 carried AEF T-5105: termlink.sh _all_wdirs is linear and fork-free (60-80 s became
# 0.4 s per dispatch on .107), so `fw reviewer judge` no longer hits its 120 s dispatch
# timeout. The procedure is the .vendor-divergence.yaml checklist the T-3589..T-3662 workers
# ran by hand: refuse unless check-vendor-divergence is clean, the vendored commit is an
# ANCESTOR of the tag (T-3434), and the framework paths have no uncommitted changes; clone
# $AEFU_SRC fresh (fw upgrade writes into its source clone, T-4688), dry-run, upgrade with the
# session env unset (T-3489). Then verify on disk: VERSION at or past the tag, CLAUDE.md above
# `## Core Principle` byte-identical (T-2015), every .fwvendor-preserve.yaml file byte-identical
# (T-4870). Four preserved files changed upstream; two of them conflict, so the 3-way merges
# (base be.27) were resolved by the T-3778 agent and committed in .context/vendor-merges/T-3778
# with a hash manifest: they are installed only when ours and theirs are exactly the copies
# the merge was made from. Any failure before the commit rolls back every path the upgrade
# changed. Toolkit .upstream copies are parked in .context/working/vendor-upstream-<tag>/.
# be.46+ binds Watchtower to 127.0.0.1 by default (AEF T-4239), so HOST 0.0.0.0 is set
# explicitly and Watchtower restarted; verified by the LAN URL answering. Commit (T-3778) and
# push to origin only. fw doctor: a FAIL line that was not there before the upgrade is FAILED.
# Idempotent: at or past the tag with merges in place, pushed, HOST set and Watchtower
# answering -> skip; a missing HOST or a dead Watchtower is repaired.
# Seams (fixtures only): RUNME_AEFU_SRC, RUNME_AEFU_PROJECT, RUNME_AEFU_WORKROOT,
#   RUNME_AEFU_DIVCHECK, RUNME_AEFU_URL, RUNME_AEFU_CURL, RUNME_AEFU_MERGES.
# ---------------------------------------------------------------------------
seam AEFU_SRC RUNME_AEFU_SRC "/opt/999-Agentic-Engineering-Framework"
seam AEFU_PROJECT RUNME_AEFU_PROJECT "$PROJECT_ROOT"
seam AEFU_WORKROOT RUNME_AEFU_WORKROOT "/var/tmp"
seam AEFU_DIVCHECK RUNME_AEFU_DIVCHECK "$PROJECT_ROOT/scripts/check-vendor-divergence.sh"
seam AEFU_URL RUNME_AEFU_URL "http://192.168.10.107:3003"
seam AEFU_CURL RUNME_AEFU_CURL "curl"
seam AEFU_MERGES RUNME_AEFU_MERGES "$PROJECT_ROOT/.context/vendor-merges/T-4104"
# T-3794: retargeted be.49 -> be.51 (AEF T-5137, the send-guard fix from our T-3790). The tag,
# the marker that proves the wanted fix landed, and the task the commit names are seams, so the
# fixtures keep their be.49 scenario while a real run takes be.51.
# T-3818 retarget be.54 -> be.57 (tag object 69a795876 -> commit efdf6aa3c, 131 commits): AEF T-5210 (reply_address
# keeps same-hub sub-agent circuits; our T-3815) and T-5206 (delegate honours widenings). No preserved file changed
# be.54 -> be.57, and the T-3812 merge set's ours/theirs/merged hashes were re-checked against the CURRENT vendored
# tree and be.57 (all match), so AEFU_MERGES stays on T-3812.
# T-3851 retarget be.59 -> be.61 (a32434f98): AEF T-5351, the W1 prompt-origin report behind SIDECAR_W1_PROMPT_ORIGIN
# (T-3694 ruling A step 3). Five preserved files changed be.59 -> be.61 (check-active-task.sh, handover.sh, bvp.sh,
# sidecar/inject.py, sidecar_cli.py); all 3-way merged clean (base be.59) into .context/vendor-merges/T-3851, base and
# theirs from the public mirror at the tags with blob ids checked against AEF's (msg 0bee0f32).
# T-3886 retarget be.74 -> be.79 (71a2cb88c, 66 commits): AEF T-5452, generated runme scripts post sidecar notices
# (from our 2026-11-29 report). No preserved file changed; .context/vendor-merges/T-3886 restates the T-3880 file.
# T-3889 retarget be.79 -> be.82 (74b5189c9, 34 commits): AEF T-5459, vacant-main delivery to a live idle last
# holder (operator ruling A, T-3888). lib/sidecar/inject.py changed upstream: 3-way merged clean (base be.79, T-3533
# doorbell kept) into .context/vendor-merges/T-3889, which also restates sidecar_cli.py.
# T-3891 retarget be.82 -> be.85 (9a51e7b70, 25 commits): AEF T-5473 (vacancy from `main am-i --json`; be.82's
# text regex never matched) and T-5474 (last-holder liveness from our T-3888 lease pid+start). No preserved file
# changed; .context/vendor-merges/T-3891 restates the two installed merges.
# T-3892 retarget be.85 -> be.90 (41d2ea387, 55 commits): AEF T-5487, a lapsed lease (ran out, no release: the
# operator-went-quiet case) counts as no live holder, as vacant does. No preserved file changed; merges restated.
# T-3894 retarget be.90 -> be.93 (ad4e430a3, 41 commits): AEF T-5496, main status exit 0 or 1 with a JSON body is
# readable (exit 1 = caller not main, always the case while main is lapsed). estimator.py and bvp.sh changed upstream:
# 3-way merged clean (base be.90, all local lines kept) into .context/vendor-merges/T-3894.
# T-3895 retarget be.93 -> be.95 (5dd6a5f65, 35 commits): AEF T-5501, adapter2's project root in a vendored project
# (the receiver read .agentic-framework/.framework.yaml and found no sidecar socket). No preserved file changed.
# T-3911 retarget be.95 -> be.99 (2e79ffc60, 320 commits; operator ruling A "go now", 2026-12-05): AEF T-5572 (every
# output-redirect form is a write: `cmd >& file` and `1>&file` passed has_bash_write_pattern, confirmed on our copy)
# and AEF's share of our T-3903: T-5548 (fw sidecar send refuses an unknown numbered id instead of guessing this hub),
# T-5544, T-5553 (delivered only with a proven reader), T-5554 (nudge on another route). Six preserved files changed
# upstream; five merged clean (local delta unchanged), safe-commands.sh had 3 conflicts resolved to upstream's T-5572
# rules plus one local rule kept (a line ending in `>` is a write). Merges + manifest in .context/vendor-merges/T-3911.
# The marker is T-5548 in an unmerged file: our merged safe-commands.sh would carry "T-5572" whatever upstream did.
# T-3924 retarget be.99 -> be.101 (b7092968e; operator ruling "D, then A", 2026-12-07): AEF T-5592 + T-5605 (the Tier 0
# gate refuses bringing an outside pull request's code onto the host; push-URL-only remote changes pass), T-5599 (git
# credential commands gated), T-5604, T-5590 (sidecar send asks a remote hub for a proven reader). One preserved file
# changed upstream (lib/sidecar_cli.py): 3-way merged clean (base be.99, the T-3533 doorbell lines kept) into
# .context/vendor-merges/T-3924, which also restates the five other installed merges. The marker is T-5592 in
# check-tier0.sh (absent at be.99, an unmerged file); it is present from be.100 on, the tag commit pins be.101.
# T-4099 retarget be.101 -> be.122 (8ca6dbf37; operator ruling RV-122 A "yes", 2026-12-27): AEF T-5951 (each dispatched
# worker signs with its own TermLink key) and T-5952 (pid=pid-<16 hex> at registration, `fw project id --json`), both for
# our T-4097; T-5908 and T-5910 (our reports); T-5904, T-5930, T-5958, T-5962. Six preserved files changed upstream
# (check-active-task.sh, safe-commands.sh, handover.sh, sidecar/inject.py, sidecar_cli.py, web/blueprints/__init__.py);
# five merged clean, __init__.py had 2 conflicts (our triage_bp beside upstream's new mail_waiting_bp, both kept). Merges
# + manifest in .context/vendor-merges/T-4099. The marker is T-5952 in bin/fw (absent at be.101, not a merged file).
# T-4100 retarget be.122 -> be.123 (f963949dc; operator "proceed with be.123", 2026-12-27): AEF T-5977 (vocab lint reports
# an untyped edge instead of crashing: the be.122 push block), T-5978 (normalizer leaves untyped edges as written), T-5981
# (doctor/audit/upgrade WARN on a review backend the registry no longer has), T-5972, T-5974, T-5980. No preserved file
# changed upstream; .context/vendor-merges/T-4100 restates the eight T-4099 merges. Marker: T-5977 in
# agents/fabric/lib/normalize.py (absent at be.122, not a merged file).
# T-4104 retarget be.123 -> be.124 (a4351d2fb; operator ruling "A", 2026-12-27): AEF T-6000 (normalizer reads a source
# card's mirror of a flipped edge as the same relation; our T-4103), T-5987 (fw cron install from a linked worktree names
# the main checkout's crontab; our T-2815), T-5982, T-5985, T-5976. No preserved file changed upstream;
# .context/vendor-merges/T-4104 restates the eight T-4099 merges. Marker: T-6000 in agents/fabric/lib/normalize.py
# (absent at be.123, present twice at be.124, not a merged file).
seam AEFU_TAG RUNME_AEFU_TAG "v1.8.16-be.124"
seam AEFU_MARK_FILE RUNME_AEFU_MARK_FILE "agents/fabric/lib/normalize.py"
seam AEFU_MARK RUNME_AEFU_MARK "T-6000"
seam AEFU_TASK RUNME_AEFU_TASK "T-4104"
AEFU_PATHS=".agentic-framework CLAUDE.md .framework.yaml .claude/settings.json"

aefu_fw()  { (cd "$AEFU_PROJECT" && "$AEFU_PROJECT/.agentic-framework/bin/fw" "$@"); }
aefu_git() { git -C "$AEFU_PROJECT" "$@"; }
aefu_sha() { sha256sum < "$1" 2>/dev/null | cut -d' ' -f1; }
aefu_version() { tr -d '[:space:]' < "$AEFU_PROJECT/.agentic-framework/VERSION" 2>/dev/null; }
aefu_vend_commit() {  # the AEF commit the vendored copy was built from (VERSION <x>+<n>.g<sha>, or tag v<x>)
    local v ref; v="$(aefu_version)"; [ -n "$v" ] || return 1
    case "$v" in *+*.g*) ref="${v##*.g}" ;; *) ref="v$v" ;; esac
    git -C "$AEFU_SRC" rev-parse -q --verify "$ref^{commit}" 2>/dev/null
}
aefu_tag_commit() { git -C "$AEFU_SRC" rev-parse -q --verify "$AEFU_TAG^{commit}" 2>/dev/null; }
aefu_host_ok() { grep -qE "^HOST:[[:space:]]*[\"']?0\.0\.0\.0[\"']?[[:space:]]*$" "$AEFU_PROJECT/.framework.yaml" 2>/dev/null; }
aefu_wt_ok() { $AEFU_CURL -sf -o /dev/null --max-time 5 "$AEFU_URL" >/dev/null 2>&1; }
aefu_wt_wait() { local i; for i in 1 2 3 4 5 6 7 8 9 10 11 12; do aefu_wt_ok && return 0; nap 5; done; return 1; }
aefu_manifest() { grep -v '^#' "$AEFU_MERGES/MANIFEST.tsv" 2>/dev/null | grep -v '^[[:space:]]*$'; }
aefu_preserved() { sed -n 's/^[[:space:]]*-[[:space:]]*path:[[:space:]]*\([^[:space:]#]*\).*/\1/p' "$AEFU_PROJECT/.fwvendor-preserve.yaml" 2>/dev/null; }
aefu_commit_sha() { aefu_git log -1 --format=%H --grep="^$AEFU_TASK: fw upgrade" 2>/dev/null; }
aefu_pushed() { local c; c="$(aefu_commit_sha)"; [ -n "$c" ] && aefu_git merge-base --is-ancestor "$c" origin/main 2>/dev/null; }
aefu_merges_installed() {  # 0 when every manifest file in the vendored tree is the merged copy
    local p o t m n=0
    while IFS=$'\t' read -r p o t m; do
        [ "$(aefu_sha "$AEFU_PROJECT/.agentic-framework/$p")" = "$m" ] || return 1; n=$((n+1))
    done < <(aefu_manifest)
    [ "$n" -gt 0 ]
}
aefu_check_manifest() {  # <vendored commit> <tag commit> -> prints why the stored merges cannot be used; nothing if they can
    local p o t m listed=" "
    [ -n "$(aefu_manifest)" ] || { echo "merge manifest missing or empty: $AEFU_MERGES/MANIFEST.tsv"; return; }
    while IFS=$'\t' read -r p o t m; do
        listed="$listed$p "
        [ "$(aefu_sha "$AEFU_PROJECT/.agentic-framework/$p")" = "$o" ] || { echo "vendored $p is not the copy the stored merge was made from (re-merge needed)"; return; }
        [ "$(git -C "$AEFU_SRC" show "$2:$p" 2>/dev/null | sha256sum | cut -d' ' -f1)" = "$t" ] || { echo "$AEFU_TAG's $p is not the copy the stored merge was made from (re-merge needed)"; return; }
        [ "$(aefu_sha "$AEFU_MERGES/$p.merged")" = "$m" ] || { echo "stored merge $AEFU_MERGES/$p.merged does not match its manifest hash"; return; }
    done < <(aefu_manifest)
    for p in $(aefu_preserved); do
        git -C "$AEFU_SRC" diff --quiet "$1" "$2" -- "$p" 2>/dev/null && continue
        case "$listed" in *" $p "*) ;; *) echo "preserved $p changed upstream and has no stored merge"; return ;; esac
    done
}
aefu_rollback() {  # <porcelain-before>: undo every path that changed since, restoring HEAD's copy
    local line path
    aefu_git status --porcelain --untracked-files=all > "$1.now" 2>/dev/null
    while IFS= read -r line; do
        path="${line:3}"
        case "$line" in
            '?? '*) rm -f -- "$AEFU_PROJECT/$path" ;;
            *) aefu_git checkout -q HEAD -- "$path" 2>/dev/null ;;
        esac
    done < <(grep -vxFf "$1" "$1.now" | aefu_upgrade_paths)
}
aefu_upgrade_paths() {  # filter porcelain lines to the paths fw upgrade writes; a concurrent session's
    # edits elsewhere (active tasks, .context/project, crates/) are never rolled back or committed.
    local line
    while IFS= read -r line; do
        case "${line:3}" in
            .agentic-framework/*|CLAUDE.md|.framework.yaml|.claude/*|.tasks/templates/*|.tasks/workflow/*|.context/cron/*|.context/.gitignore|.gitignore|scripts/*) printf '%s\n' "$line" ;;
        esac
    done
}
aefu_net() {  # [force-restart]: HOST 0.0.0.0 on disk, Watchtower answering at $AEFU_URL; repairs both. 0 ok, 1 failed
    local force="${1:-0}"
    if ! aefu_host_ok; then
        aefu_fw config set HOST 0.0.0.0 >/dev/null 2>&1
        if ! aefu_host_ok; then say "  FAILED  fw config set HOST 0.0.0.0 ran but .framework.yaml has no 'HOST: 0.0.0.0'"; return 1; fi
        say "  OK      HOST 0.0.0.0 set in .framework.yaml (be.46+ binds 127.0.0.1 by default, AEF T-4239)"; force=1
    fi
    if [ "$force" = 1 ] || ! aefu_wt_ok; then
        aefu_fw watchtower restart >/dev/null 2>&1
        if ! aefu_wt_wait; then say "  FAILED  Watchtower restarted but $AEFU_URL does not answer (fw watchtower status; .framework.yaml HOST)"; return 1; fi
        say "  OK      Watchtower restarted and answering at $AEFU_URL"
    fi
    return 0
}

aefu_upgrade() {
    local tagc vendc why="" dirty W p o t m f n msg rc paths=() newfail
    tagc="$(aefu_tag_commit)"
    if [ -z "$tagc" ]; then
        say "  FAILED  $AEFU_TAG is not in $AEFU_SRC (its tags were not fetched); nothing changed"; FAILED=$((FAILED+1)); return
    fi
    vendc="$(aefu_vend_commit)"
    if [ -z "$vendc" ]; then
        say "  FAILED  vendored VERSION '$(aefu_version)' does not resolve to a commit in $AEFU_SRC; nothing changed"; FAILED=$((FAILED+1)); return
    fi

    # --- Already at or past the tag: verify, repair the network binding, push if needed. ---
    if git -C "$AEFU_SRC" merge-base --is-ancestor "$tagc" "$vendc" 2>/dev/null; then
        if [ "$vendc" = "$tagc" ] && ! aefu_merges_installed; then
            say "  FAILED  at $AEFU_TAG, but the merged preserved files from $AEFU_MERGES are not installed"; FAILED=$((FAILED+1)); return
        fi
        if ! grep -q "$AEFU_MARK" "$AEFU_PROJECT/.agentic-framework/$AEFU_MARK_FILE" 2>/dev/null; then
            say "  FAILED  VERSION says $AEFU_TAG or later, but $AEFU_MARK_FILE lacks $AEFU_MARK"; FAILED=$((FAILED+1)); return
        fi
        if [ -n "$(aefu_commit_sha)" ] && ! aefu_pushed; then
            if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would push the $AEFU_TASK upgrade commit to origin"; DONE=$((DONE+1)); return; fi
            aefu_git push -q origin HEAD:main >/dev/null 2>&1
            if ! aefu_pushed; then say "  FAILED  the $AEFU_TASK upgrade commit is not on origin/main and the push did not take"; FAILED=$((FAILED+1)); return; fi
            say "  OK      $AEFU_TASK upgrade commit pushed to origin"
            n=pushed
        fi
        if aefu_host_ok && aefu_wt_ok; then
            if [ "${n:-}" = pushed ]; then DONE=$((DONE+1)); return; fi
            say "  skip    vendored framework $(aefu_version) is at or past $AEFU_TAG, merges in place, HOST 0.0.0.0, Watchtower answers at $AEFU_URL"
            SKIPPED=$((SKIPPED+1)); return
        fi
        if [ "$DRY_RUN" = "1" ]; then
            say "  [DRY]   would set HOST 0.0.0.0 if missing and restart Watchtower until $AEFU_URL answers"; DONE=$((DONE+1)); return
        fi
        if aefu_net; then DONE=$((DONE+1)); else FAILED=$((FAILED+1)); fi
        return
    fi

    # --- Preflight: refuse before changing anything. ---
    git -C "$AEFU_SRC" merge-base --is-ancestor "$vendc" "$tagc" 2>/dev/null \
        || why="vendored commit ${vendc:0:9} is not an ancestor of $AEFU_TAG (${tagc:0:9}); a newer tag can be older code (T-3434)"
    if [ -z "$why" ] && ! (cd "$PROJECT_ROOT" && bash "$AEFU_DIVCHECK" --quiet >/dev/null 2>&1); then
        why="check-vendor-divergence.sh is not clean: an unregistered local fix would be deleted (CLAUDE.md rule 2)"
    fi
    if [ -z "$why" ]; then
        # shellcheck disable=SC2086
        dirty="$(aefu_git status --porcelain --untracked-files=all -- $AEFU_PATHS 2>&1)"
        [ -n "$dirty" ] && why="uncommitted changes under $AEFU_PATHS: $(printf '%s' "$dirty" | head -3 | tr '\n' ' ')"
    fi
    if [ -z "$why" ] && [ "$(grep -c '^## Core Principle$' "$AEFU_PROJECT/CLAUDE.md" 2>/dev/null)" != 1 ]; then
        why="CLAUDE.md has no single '## Core Principle' line, so its project part cannot be checked (T-2015)"
    fi
    [ -z "$why" ] && why="$(aefu_check_manifest "$vendc" "$tagc")"
    if [ -n "$why" ]; then
        say "  FAILED  refused before changing anything: $why"; FAILED=$((FAILED+1)); return
    fi
    n="$(git -C "$AEFU_SRC" rev-list --count "$vendc..$tagc" 2>/dev/null)"
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would upgrade $(aefu_version) -> $AEFU_TAG (${tagc:0:9}, $n commits) from a fresh clone of $AEFU_SRC,"
        say "          install $(aefu_manifest | wc -l) merged preserved files, set HOST 0.0.0.0, restart Watchtower, commit $AEFU_TASK, push to origin"
        DONE=$((DONE+1)); return
    fi

    # --- Fresh clone at the tag. ---
    W="$(mktemp -d "$AEFU_WORKROOT/t3778-aef.XXXXXX" 2>/dev/null)" || { say "  FAILED  cannot make a work dir under $AEFU_WORKROOT"; FAILED=$((FAILED+1)); return; }
    if ! git clone -q --no-hardlinks "$AEFU_SRC" "$W/aef" >"$W/clone.log" 2>&1 \
       || ! git -C "$W/aef" checkout -q --detach "$tagc" >>"$W/clone.log" 2>&1 \
       || [ "$(git -C "$W/aef" rev-parse HEAD 2>/dev/null)" != "$tagc" ]; then
        say "  FAILED  could not clone $AEFU_SRC at $AEFU_TAG (log: $W/clone.log); nothing changed"; FAILED=$((FAILED+1)); return
    fi

    # --- Before-state, for the on-disk checks and the rollback. ---
    aefu_git status --porcelain --untracked-files=all > "$W/porcelain-before" 2>&1
    sed '/^## Core Principle$/,$d' "$AEFU_PROJECT/CLAUDE.md" > "$W/claude-project-before"
    for p in $(aefu_preserved); do
        mkdir -p "$W/preserved/$(dirname "$p")"; cp -p "$AEFU_PROJECT/.agentic-framework/$p" "$W/preserved/$p" 2>/dev/null
    done
    aefu_fw doctor > "$W/doctor-before" 2>&1
    local ENVU=(env -u FRAMEWORK_ROOT -u PROJECT_ROOT -u FW_ROUTED_FROM -u TASKS_DIR -u CONTEXT_DIR -u CLAUDE_PROJECT_DIR -u _FW_PATHS_DERIVED_BY TMPDIR=/var/tmp)

    (cd "$AEFU_PROJECT" && "${ENVU[@]}" timeout 900 "$W/aef/bin/fw" upgrade --dry-run "$AEFU_PROJECT") > "$W/upgrade-dry.log" 2>&1; rc=$?
    aefu_git status --porcelain --untracked-files=all > "$W/porcelain-dry" 2>&1
    # T-3851: only the paths an upgrade writes count. The operator's run of 2026-11-22 13:04Z was refused because a
    # cron audit wrote .context/audits/* during the dry run; a concurrent writer elsewhere is not the dry run's doing.
    if [ "$rc" != 0 ] || ! cmp -s <(aefu_upgrade_paths < "$W/porcelain-before") <(aefu_upgrade_paths < "$W/porcelain-dry"); then
        aefu_rollback "$W/porcelain-before"
        say "  FAILED  fw upgrade --dry-run exited $rc or changed files (log: $W/upgrade-dry.log); rolled back"; FAILED=$((FAILED+1)); return
    fi
    say "  ...     fw upgrade $(aefu_version) -> $AEFU_TAG ($n commits); this takes a few minutes (log: $W/upgrade.log)"
    (cd "$AEFU_PROJECT" && "${ENVU[@]}" timeout 1800 "$W/aef/bin/fw" upgrade "$AEFU_PROJECT") > "$W/upgrade.log" 2>&1; rc=$?

    # --- On-disk checks; any miss rolls the upgrade back. ---
    why=""
    [ "$rc" = 0 ] || why="fw upgrade exited $rc: $(tail -3 "$W/upgrade.log" | tr '\n' ' ')"
    if [ -z "$why" ]; then
        f="$(aefu_vend_commit)"
        { [ -n "$f" ] && git -C "$AEFU_SRC" merge-base --is-ancestor "$tagc" "$f" 2>/dev/null; } \
            || why="after the upgrade VERSION reads '$(aefu_version)', not $AEFU_TAG or later"
    fi
    if [ -z "$why" ] && ! sed '/^## Core Principle$/,$d' "$AEFU_PROJECT/CLAUDE.md" | cmp -s - "$W/claude-project-before"; then
        why="CLAUDE.md above '## Core Principle' changed (T-2015); diff against $W/claude-project-before"
    fi
    if [ -z "$why" ]; then
        for p in $(aefu_preserved); do
            cmp -s "$W/preserved/$p" "$AEFU_PROJECT/.agentic-framework/$p" || { why="preserved $p was not kept byte-identical (T-4870)"; break; }
        done
    fi
    if [ -z "$why" ]; then
        while IFS=$'\t' read -r p o t m; do
            f="$AEFU_PROJECT/.agentic-framework/$p"
            cp "$AEFU_MERGES/$p.merged" "$f" 2>/dev/null
            [ "$(aefu_sha "$f")" = "$m" ] || { why="merged $p did not install (hash differs)"; break; }
            case "$p" in
                *.sh) bash -n "$f" 2>/dev/null || { why="merged $p does not parse (bash -n)"; break; } ;;
                *.py) python3 -I -c 'import ast,sys; ast.parse(open(sys.argv[1]).read())' "$f" 2>/dev/null || { why="merged $p does not parse"; break; } ;;
            esac
        done < <(aefu_manifest)
    fi
    if [ -z "$why" ] && ! grep -q "$AEFU_MARK" "$AEFU_PROJECT/.agentic-framework/$AEFU_MARK_FILE" 2>/dev/null; then
        why="$AEFU_MARK_FILE lacks $AEFU_MARK (the fix this upgrade is for)"
    fi
    if [ -n "$why" ]; then
        aefu_rollback "$W/porcelain-before"
        say "  FAILED  $why; every changed path rolled back to HEAD (logs: $W)"; FAILED=$((FAILED+1)); return
    fi
    say "  OK      upgraded to $(aefu_version); CLAUDE.md project part and $(aefu_preserved | wc -l) preserved files byte-identical; $(aefu_manifest | wc -l) merged files installed"

    # --- Park the toolkit .upstream copies the upgrade left beside KEPT files (T-3555). ---
    aefu_git status --porcelain --untracked-files=all > "$W/porcelain-after" 2>&1
    n=0
    while IFS= read -r p; do
        case "$p" in '?? '*.upstream) ;; *) continue ;; esac
        p="${p:3}"; f="$AEFU_PROJECT/.context/working/vendor-upstream-${AEFU_TAG//./}/$p"
        mkdir -p "$(dirname "$f")" && mv -f "$AEFU_PROJECT/$p" "$f" && n=$((n+1))
    done < <(grep -vxFf "$W/porcelain-before" "$W/porcelain-after")
    [ "$n" -gt 0 ] && say "  note    $n .upstream copies parked in .context/working/vendor-upstream-${AEFU_TAG//./}/"

    # --- HOST on disk before the commit, so .framework.yaml goes in with it. ---
    if ! aefu_host_ok; then
        aefu_fw config set HOST 0.0.0.0 >/dev/null 2>&1
        aefu_host_ok || { say "  FAILED  fw config set HOST 0.0.0.0 ran but .framework.yaml has no 'HOST: 0.0.0.0'"; FAILED=$((FAILED+1)); return; }
        say "  OK      HOST 0.0.0.0 set in .framework.yaml (be.46+ binds 127.0.0.1 by default, AEF T-4239)"
    fi

    # --- Commit exactly the paths this run changed, push to origin only. ---
    aefu_git status --porcelain --untracked-files=all > "$W/porcelain-after" 2>&1
    while IFS= read -r p; do paths+=("${p:3}"); done < <(grep -vxFf "$W/porcelain-before" "$W/porcelain-after" | aefu_upgrade_paths)
    f="$(grep -vxFf "$W/porcelain-before" "$W/porcelain-after" | grep -vxFf <(aefu_upgrade_paths < "$W/porcelain-after") | cut -c4- | head -5 | tr '\n' ' ')"
    [ -n "$f" ] && say "  note    changed during the run outside the upgrade's paths, left uncommitted: $f"
    msg="$AEFU_TASK: fw upgrade -> $AEFU_TAG (${tagc:0:9}, $(git -C "$AEFU_SRC" rev-list --count "$vendc..$tagc") commits; $AEFU_MARK; runme 11a)"
    if [ "${#paths[@]}" = 0 ] || ! aefu_git add -A -- "${paths[@]}" >"$W/commit.log" 2>&1 \
       || ! aefu_git commit -q -m "$msg" -- "${paths[@]}" >>"$W/commit.log" 2>&1; then
        say "  FAILED  the upgrade is on disk and verified, but the commit did not take (log: $W/commit.log); re-run to retry"; FAILED=$((FAILED+1)); return
    fi
    if [ -n "$(aefu_git status --porcelain -- "${paths[@]}" 2>/dev/null)" ]; then
        say "  FAILED  committed, but some upgraded paths are still uncommitted (log: $W/commit.log)"; FAILED=$((FAILED+1)); return
    fi
    say "  OK      committed $(aefu_git rev-parse --short HEAD) ($(printf '%s\n' "${paths[@]}" | wc -l) paths): $msg"
    aefu_git push -q origin HEAD:main >"$W/push.log" 2>&1
    if ! aefu_pushed; then
        say "  FAILED  push to origin did not take (log: $W/push.log); re-run to retry"; FAILED=$((FAILED+1)); return
    fi
    say "  OK      pushed to origin (OneDev; GitHub is mirrored from there)"

    # --- Watchtower onto the new code, on the LAN address. ---
    aefu_net 1 || { FAILED=$((FAILED+1)); return; }

    # --- fw doctor: no FAIL that was not there before. ---
    aefu_fw doctor > "$W/doctor-after" 2>&1
    newfail="$(grep 'FAIL' "$W/doctor-after" | grep -vxFf <(grep 'FAIL' "$W/doctor-before") | head -5)"
    if [ -n "$newfail" ]; then
        say "  FAILED  fw doctor has FAIL lines it did not have before the upgrade (log: $W/doctor-after):"
        printf '%s\n' "$newfail" | sed 's/^/          /'
        FAILED=$((FAILED+1)); return
    fi
    say "  OK      fw doctor: no new FAIL; vendored framework at $(aefu_version) (logs: $W)"
    DONE=$((DONE+1))
}

head2 "11a. Upgrade the vendored framework to AEF $AEFU_TAG, Watchtower kept on the network ($AEFU_TASK; operator go)"
aefu_upgrade

# ---------------------------------------------------------------------------
# ACTION 11b — deploy the regenerated audit crontab after a framework upgrade (T-3554)
#
# `fw upgrade` regenerates .context/cron/agentic-audit.crontab when the framework's
# cron renderer changes (v1.8.15-be.3 adds `; exit ${PIPESTATUS[0]}` so a failing
# audit job is no longer reported as success through `| logger`), and says
# "run 'fw cron install' to deploy". Writing /etc/cron.d is the operator's step.
# Idempotent: skipped when the installed file already equals the source. Verified
# byte-for-byte after installing. Seams (fixtures only): RUNME_AUDIT_CRON_SRC,
# RUNME_AUDIT_CRON_FILE, RUNME_FW.
# ---------------------------------------------------------------------------
seam AUDIT_CRON_SRC RUNME_AUDIT_CRON_SRC "$PROJECT_ROOT/.context/cron/agentic-audit.crontab"

sync_audit_crontab() {
    local src="$AUDIT_CRON_SRC"
    if [ ! -r "$src" ]; then
        say "  FAILED  source missing: $src"; FAILED=$((FAILED+1)); return
    fi
    if cmp -s "$src" "$AUDIT_CRON_FILE"; then
        say "  skip    $AUDIT_CRON_FILE already equals the registry source"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would run: fw cron install (deploy the regenerated registry crontab to $AUDIT_CRON_FILE)"; DONE=$((DONE+1)); return
    fi
    (cd "$PROJECT_ROOT" && $FW cron install >/dev/null 2>&1)
    if cmp -s "$src" "$AUDIT_CRON_FILE"; then
        say "  OK      registry crontab deployed and verified identical: $AUDIT_CRON_FILE"; DONE=$((DONE+1))
    else
        say "  FAILED  fw cron install ran but $AUDIT_CRON_FILE still differs from $src"; FAILED=$((FAILED+1))
    fi
}

head2 "11b. Deploy the regenerated audit crontab after the framework upgrade (T-3554)"
sync_audit_crontab
# ---------------------------------------------------------------------------
# ACTION 11c — Watchtower onto the current web/ code (T-3568)
#
# A framework upgrade replaces .agentic-framework/web/, but the running Watchtower
# keeps serving the code it started with: every review and decision page shows the
# old behaviour (G-104). `fw watchtower current` says whether the process predates
# web/ (exit 1). The be.11 keep-alive (`fw watchtower ensure`, cron) only starts a
# DEAD Watchtower; it never replaces a stale running one, so this action does.
# Idempotent: current -> skip. Verified after: current exits 0 and status exits 0.
# Seam (fixtures only): RUNME_FW.
# ---------------------------------------------------------------------------
watchtower_onto_current() {
    local rc
    (cd "$PROJECT_ROOT" && $FW watchtower current >/dev/null 2>&1); rc=$?
    if [ "$rc" = 0 ]; then
        say "  skip    Watchtower already serves the current web/ code"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$rc" != 1 ]; then
        say "  FAILED  fw watchtower current could not decide (exit $rc)"; FAILED=$((FAILED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would run: fw watchtower restart (the running Watchtower predates web/)"; DONE=$((DONE+1)); return
    fi
    (cd "$PROJECT_ROOT" && $FW watchtower restart >/dev/null 2>&1)
    if (cd "$PROJECT_ROOT" && $FW watchtower current >/dev/null 2>&1) \
        && (cd "$PROJECT_ROOT" && $FW watchtower status >/dev/null 2>&1); then
        say "  OK      Watchtower restarted onto the current web/ code and running (verified)"; DONE=$((DONE+1))
    else
        say "  FAILED  fw watchtower restart ran but Watchtower is still stale or not running"; FAILED=$((FAILED+1))
    fi
}
head2 "11c. Watchtower onto the current web/ code after the framework upgrade (T-3568)"
watchtower_onto_current

# ---------------------------------------------------------------------------
# 40. AEF T-5351's W1 prompt-origin report on for this project (T-3852; T-3694 ruling A step 4)
# After 11a vendors be.61, AEF's prompt hook sends one prompt_submit to the W1 sidecar and claims main with the
# receiver-checked origin, but only when SIDECAR_W1_PROMPT_ORIGIN=1. This switch changes no lease decision: the
# harness is not switched to origin reporting (action 39 holds that until the operator's go), so claims still
# count as built; it lets action 39 see checked human prompts.
#   vendored adapter2.py lacks T-5351 -> skip (waits for 11a)
#   .framework.yaml already reads 1   -> skip
#   otherwise -> fw config set, read back from the file (else FAILED), commit .framework.yaml alone
# Seams (fixtures only): RUNME_SWO_PROJECT, RUNME_SWO_FW.
# ---------------------------------------------------------------------------
seam SWO_PROJECT RUNME_SWO_PROJECT "$PROJECT_ROOT"
seam SWO_FW RUNME_SWO_FW "$PROJECT_ROOT/.agentic-framework/bin/fw"
SWO_KEY="SIDECAR_W1_PROMPT_ORIGIN"
w1_prompt_origin_on() {
    local cur
    if ! grep -q 'T-5351' "$SWO_PROJECT/.agentic-framework/lib/sidecar/adapter2.py" 2>/dev/null; then
        say "  skip    $SWO_KEY waits: the vendored framework does not carry AEF T-5351 yet (action 11a)"; SKIPPED=$((SKIPPED+1)); return
    fi
    cur="$(cd "$SWO_PROJECT" && "$SWO_FW" config get --file "$SWO_KEY" 2>/dev/null | tr -d '[:space:]')"
    if [ "$cur" = 1 ]; then say "  skip    $SWO_KEY already 1 in .framework.yaml"; SKIPPED=$((SKIPPED+1)); return; fi
    if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would set $SWO_KEY 1 in .framework.yaml (was '${cur:-unset}') and commit it"; DONE=$((DONE+1)); return; fi
    (cd "$SWO_PROJECT" && "$SWO_FW" config set "$SWO_KEY" 1) >/dev/null 2>&1
    cur="$(cd "$SWO_PROJECT" && "$SWO_FW" config get --file "$SWO_KEY" 2>/dev/null | tr -d '[:space:]')"
    if [ "$cur" != 1 ]; then
        say "  FAILED  fw config set $SWO_KEY 1 ran but .framework.yaml reads '${cur:-unset}'"; FAILED=$((FAILED+1)); return
    fi
    if git -C "$SWO_PROJECT" commit -q -m "T-3852: $SWO_KEY=1 for this project (AEF T-5351; runme 40)" -- .framework.yaml >/dev/null 2>&1; then
        say "  OK      $SWO_KEY=1 in .framework.yaml (read back) and committed"; DONE=$((DONE+1))
    else
        say "  FAILED  $SWO_KEY=1 is set (read back) but the commit of .framework.yaml failed: commit it by hand"; FAILED=$((FAILED+1))
    fi
}

head2 "40. AEF W1 prompt-origin report on for this project (T-3852; T-3694 step 4)"
w1_prompt_origin_on

# ---------------------------------------------------------------------------
# 42. The main Claude session runs with its sidecar socket (T-3882; operator 2026-11-29 "all commands in a runme")
# The W1 hooks and AEF's prompt-origin send find the sidecar only through TERMLINK_SIDECAR_SOCKET. It is
# launch-scoped: `claude-fw -c` typed into the TermLink PTY shell (the 2026-11-28 21:16Z restart) does not carry
# it, so the main session went silent to its sidecar and action 39 could not see S1 or any human prompt.
#   (a) AEF config key TERMLINK_SIDECAR_SOCKET = the holder's W1 send socket (adapter2 socket_path() falls back
#       to it), so the origin report survives any launch. Set, read back, .framework.yaml alone committed.
#   (b) the live main Claude process (cwd = project root, inside a `termlink register` PTY) without the socket
#       in its environment: SIGTERM it (and wait for its claude-fw parent), then inject into its PTY shell
#       `cd <root> && TERMLINK_SIDECAR_SOCKET=… TERMLINK_SIDECAR_STATUS_SOCKET=… claude-fw --resume <holder
#       session>`, and verify in /proc that the new Claude process there carries the socket.
#   has the socket -> skip; no such process -> skip (note); >1 without -> FAILED, nothing done; does not exit in
#   time -> FAILED, nothing relaunched; relaunched without the socket -> FAILED.
# Seams (fixtures only): RUNME_MRL_PROC, RUNME_MRL_PROJECT, RUNME_MRL_FW, RUNME_MRL_INJECT, RUNME_MRL_KILL,
#   RUNME_MRL_WAIT_S; main status and the socket dir come from action 39's RUNME_ORG_TL / RUNME_ORG_SOCK_DIR.
# ---------------------------------------------------------------------------
seam MRL_PROC RUNME_MRL_PROC "/proc"
seam MRL_PROJECT RUNME_MRL_PROJECT "$PROJECT_ROOT"
seam MRL_FW RUNME_MRL_FW "$PROJECT_ROOT/.agentic-framework/bin/fw"
seam MRL_INJECT RUNME_MRL_INJECT "$ORG_TL inject"
seam MRL_KILL RUNME_MRL_KILL "kill -TERM"
seam MRL_WAIT_S RUNME_MRL_WAIT_S 90
MRL_KEY="TERMLINK_SIDECAR_SOCKET"
mrl_scan() {  # prints "<pid>\t<has socket 0|1>\t<termlink session name>\t<claude-fw parent pid or ->" per main candidate
    python3 - "$MRL_PROC" "$MRL_PROJECT" <<'PY'
import os, sys
proc, root = sys.argv[1], os.path.realpath(sys.argv[2])
def rd(p, n):
    try:
        with open(os.path.join(proc, str(p), n), "rb") as f: return f.read()
    except OSError: return b""
def argv(p): return [a.decode("utf-8", "replace") for a in rd(p, "cmdline").split(b"\0") if a]
def ppid(p):
    for l in rd(p, "status").decode("utf-8", "replace").splitlines():
        if l.startswith("PPid:"):
            try: return int(l.split()[1])
            except (IndexError, ValueError): return 0
    return 0
for d in sorted(os.listdir(proc)):
    if not d.isdigit(): continue
    a = argv(d)
    if not a or os.path.basename(a[0]) != "claude" or "-p" in a or "--print" in a: continue
    try:
        if os.stat(os.path.join(proc, d)).st_uid != os.getuid(): continue  # another user's session (testdev) is not main
    except OSError: continue
    try: cwd = os.path.realpath(os.path.join(proc, d, "cwd"))
    except OSError: continue
    if cwd != root: continue
    env = rd(d, "environ").split(b"\0")
    sock = "1" if any(e.startswith(b"TERMLINK_SIDECAR_SOCKET=") and len(e) > 24 for e in env) else "0"
    name, cfw, p = "", "-", ppid(d)
    for _ in range(12):
        if p <= 1: break
        pa = argv(p)
        if cfw == "-" and any(os.path.basename(x) == "claude-fw" for x in pa[:2]): cfw = str(p)
        if pa and os.path.basename(pa[0]) == "termlink" and "register" in pa and "--name" in pa:
            i = pa.index("--name")
            if i + 1 < len(pa): name = pa[i + 1]
            break
        p = ppid(p)
    if name: print(f"{d}\t{sock}\t{name}\t{cfw}")
PY
}
mrl_alive() { [ -e "$MRL_PROC/$1/cmdline" ]; }
main_session_relaunch() {
    local st sess agent sock ssock cur lines n pid has name cfw i line new
    st="$("$ORG_TL" main status --project "$ORG_PROJECT" --json 2>/dev/null)"
    sess="$(p31_json "$st" 'v["holder"]["session"]')"; agent="$(p31_json "$st" 'v["holder"]["agent"]')"
    if [ -z "$sess" ] || [ -z "$agent" ]; then
        say "  skip    no main holder for $ORG_PROJECT to relaunch (nothing to bind)"; SKIPPED=$((SKIPPED+1)); return
    fi
    sock="$ORG_SOCK_DIR/$agent.send.sock"; ssock="$ORG_SOCK_DIR/$agent.status.sock"
    if [ ! -S "$sock" ]; then
        say "  FAILED  the holder's W1 sidecar socket $sock is not a socket (is its sidecar running? action 4b); nothing set, nothing relaunched"; FAILED=$((FAILED+1)); return
    fi
    # (a) the config fallback
    cur="$(cd "$MRL_PROJECT" && "$MRL_FW" config get --file "$MRL_KEY" 2>/dev/null | tr -d '[:space:]')"
    if [ "$cur" = "$sock" ]; then say "  skip    $MRL_KEY already $sock in .framework.yaml"; SKIPPED=$((SKIPPED+1))
    elif [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would set $MRL_KEY $sock in .framework.yaml (was '${cur:-unset}') and commit it"; DONE=$((DONE+1))
    else
        (cd "$MRL_PROJECT" && "$MRL_FW" config set "$MRL_KEY" "$sock") >/dev/null 2>&1
        cur="$(cd "$MRL_PROJECT" && "$MRL_FW" config get --file "$MRL_KEY" 2>/dev/null | tr -d '[:space:]')"
        if [ "$cur" != "$sock" ]; then
            say "  FAILED  fw config set $MRL_KEY ran but .framework.yaml reads '${cur:-unset}'"; FAILED=$((FAILED+1))
        elif git -C "$MRL_PROJECT" commit -q -m "T-3882: $MRL_KEY for this project's main session (runme 42)" -- .framework.yaml >/dev/null 2>&1; then
            say "  OK      $MRL_KEY=$sock in .framework.yaml (read back) and committed: the prompt origin reaches the sidecar whatever the launch"; DONE=$((DONE+1))
        else
            say "  FAILED  $MRL_KEY is set (read back) but the commit of .framework.yaml failed: commit it by hand"; FAILED=$((FAILED+1))
        fi
    fi
    # (b) the live main session
    lines="$(mrl_scan)"
    if [ -z "$lines" ]; then
        say "  skip    no live main Claude session for this project in a TermLink PTY; it binds its sidecar at its next start"; SKIPPED=$((SKIPPED+1)); return
    fi
    if printf '%s\n' "$lines" | awk -F'\t' '$2=="1"' | grep_all .; then
        say "  skip    the main Claude session (pid $(printf '%s\n' "$lines" | awk -F'\t' '$2=="1"{print $1; exit}')) already runs with its sidecar socket"; SKIPPED=$((SKIPPED+1)); return
    fi
    n="$(printf '%s\n' "$lines" | grep -c .)"
    if [ "$n" -gt 1 ]; then
        say "  FAILED  $n Claude sessions for this project run without the socket ($(printf '%s\n' "$lines" | awk -F'\t' '{printf "%s%s in %s", s, $1, $3; s=", "}')); not guessing which is main, nothing done"; FAILED=$((FAILED+1)); return
    fi
    IFS=$'\t' read -r pid has name cfw <<<"$lines"
    line="cd $(printf '%q' "$MRL_PROJECT") && TERMLINK_SIDECAR_SOCKET=$(printf '%q' "$sock") TERMLINK_SIDECAR_STATUS_SOCKET=$(printf '%q' "$ssock") claude-fw --resume $(printf '%q' "$sess")"
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would end the main Claude session (pid $pid in TermLink session $name, no sidecar socket) and relaunch it there: $line"; DONE=$((DONE+1)); return
    fi
    say "  ...     ending the main Claude session (pid $pid in $name; the conversation is kept) to relaunch it with its sidecar socket"
    $MRL_KILL "$pid" >/dev/null 2>&1
    for ((i = 0; i < MRL_WAIT_S; i++)); do
        mrl_alive "$pid" || { [ "$cfw" != "-" ] && mrl_alive "$cfw"; } || break
        sleep 1
    done
    if mrl_alive "$pid" || { [ "$cfw" != "-" ] && mrl_alive "$cfw"; }; then
        say "  FAILED  the main Claude session (pid $pid, claude-fw $cfw) did not exit within ${MRL_WAIT_S}s; nothing relaunched"; FAILED=$((FAILED+1)); return
    fi
    sleep 1
    if ! $MRL_INJECT "$name" "$line" --enter >/dev/null 2>&1; then
        say "  FAILED  the session ended, but injecting the relaunch into $name failed: start it there yourself with: $line"; FAILED=$((FAILED+1)); return
    fi
    for ((i = 0; i < MRL_WAIT_S; i++)); do
        new="$(mrl_scan | awk -F'\t' -v n="$name" -v old="$pid" '$3==n && $1!=old {print $1 "\t" $2; exit}')"
        [ -n "$new" ] && break
        sleep 1
    done
    if [ -z "$new" ]; then
        say "  FAILED  relaunch injected into $name, but no new Claude process appeared there within ${MRL_WAIT_S}s"; FAILED=$((FAILED+1))
    elif [ "${new#*$'\t'}" != 1 ]; then
        say "  FAILED  the main session was relaunched in $name (pid ${new%%$'\t'*}) but its environment has no $MRL_KEY"; FAILED=$((FAILED+1))
    else
        say "  OK      main Claude session relaunched in $name (pid ${new%%$'\t'*}, conversation $sess) with its sidecar socket (verified in its environment); type a message there, then run /opt/termlink/runme.sh again for action 39"; DONE=$((DONE+1))
    fi
}
head2 "42. The main Claude session runs with its sidecar socket, relaunched if not — ENDS AND RESTARTS that session (T-3882)"
main_session_relaunch

# ---------------------------------------------------------------------------
# ACTION 12 — stop the stray second hub at /tmp/termlink-0 (T-3343, ruling B)
#
# T-3340: an agent's `hub restart` without TERMLINK_RUNTIME_DIR left a second hub
# running at /tmp/termlink-0 beside the canonical /var/lib/termlink one; clients
# without the env var used it, and mail posted there never reached its readers. The
# operator ruled B: rescue the stranded mail first (done, T-3343 report), then stop.
# Preconditions, each FAILED (never skipped) when unmet: the pid is a termlink hub;
# every installed termlink carries the T-3340 guard (`hub start --allow-second-hub`
# exists), so nothing can recreate the stray hub; the rescue report exists.
# Graceful `hub stop` against the stray dir; no SIGKILL. Verified: the pid is gone AND
# a client without TERMLINK_RUNTIME_DIR now resolves the canonical hub's pid.
# Idempotent: skipped when no live hub is recorded in the stray dir.
# Seams (fixtures only): RUNME_STRAY_HUB_DIR, RUNME_CANON_HUB_DIR, RUNME_STRAY_TL,
#   RUNME_STRAY_ALIVE, RUNME_STRAY_PROC_ROOT, RUNME_STRAY_GUARD_BINS, RUNME_STRAY_RESCUE_REPORT.
# ---------------------------------------------------------------------------
seam STRAY_DIR RUNME_STRAY_HUB_DIR "/tmp/termlink-0"
seam CANON_DIR RUNME_CANON_HUB_DIR "/var/lib/termlink"
seam STRAY_TL RUNME_STRAY_TL "termlink"
seam STRAY_ALIVE RUNME_STRAY_ALIVE "kill -0"
seam STRAY_PROC RUNME_STRAY_PROC_ROOT "/proc"
seam STRAY_GUARD_BINS RUNME_STRAY_GUARD_BINS "${HOME:-/root}/.cargo/bin/termlink /usr/local/bin/termlink ${HOME:-/root}/.local/bin/termlink"
seam STRAY_REPORT RUNME_STRAY_RESCUE_REPORT "$PROJECT_ROOT/docs/reports/T-3343-stray-hub-rescue.md"

stop_stray_hub() {
    local pid canon_pid b missing="" now_pid i
    pid="$(tr -cd '0-9' 2>/dev/null < "$STRAY_DIR/hub.pid")"
    if [ -z "$pid" ] || ! $STRAY_ALIVE "$pid" 2>/dev/null; then
        say "  skip    no live hub recorded in $STRAY_DIR (already stopped)"; SKIPPED=$((SKIPPED+1)); return
    fi
    if ! tr '\0' ' ' < "$STRAY_PROC/$pid/cmdline" 2>/dev/null | grep_all 'termlink.*hub'; then
        say "  FAILED  pid $pid in $STRAY_DIR/hub.pid is not a termlink hub process; refusing to stop it"; FAILED=$((FAILED+1)); return
    fi
    for b in $STRAY_GUARD_BINS; do
        [ -x "$b" ] || continue
        "$b" hub start --help 2>/dev/null | grep_all -- '--allow-second-hub' || missing="$missing $b"
    done
    if [ -n "$missing" ]; then
        say "  FAILED  installed termlink lacks the T-3340 guard:$missing — run action 4 first (re-run this script)"; FAILED=$((FAILED+1)); return
    fi
    if [ ! -s "$STRAY_REPORT" ]; then
        say "  FAILED  rescue report $STRAY_REPORT missing — stranded mail must be rescued first (T-3343)"; FAILED=$((FAILED+1)); return
    fi
    canon_pid="$(tr -cd '0-9' 2>/dev/null < "$CANON_DIR/hub.pid")"
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would stop stray hub pid $pid ($STRAY_DIR); canonical hub is pid ${canon_pid:-?} ($CANON_DIR)"; DONE=$((DONE+1)); return
    fi
    TERMLINK_RUNTIME_DIR="$STRAY_DIR" $STRAY_TL hub stop >/dev/null 2>&1
    for i in $(seq 1 15); do $STRAY_ALIVE "$pid" 2>/dev/null || break; nap 1; done
    if $STRAY_ALIVE "$pid" 2>/dev/null; then
        say "  FAILED  stray hub pid $pid still alive 15 s after 'hub stop' (no SIGKILL by design; inspect it)"; FAILED=$((FAILED+1)); return
    fi
    now_pid="$(env -u TERMLINK_RUNTIME_DIR $STRAY_TL hub status --json 2>/dev/null | python3 -c 'import json,sys
try: print(json.load(sys.stdin).get("pid",""))
except Exception: print("")')"
    if [ -n "$canon_pid" ] && [ "$now_pid" = "$canon_pid" ]; then
        say "  OK      stray hub pid $pid stopped; a client without TERMLINK_RUNTIME_DIR now resolves the canonical hub pid $canon_pid (verified)"; DONE=$((DONE+1))
    else
        say "  FAILED  stray hub pid $pid stopped, but a client without TERMLINK_RUNTIME_DIR resolves pid '${now_pid:-none}', not the canonical ${canon_pid:-?}"; FAILED=$((FAILED+1))
    fi
}

head2 "12. Stop the stray second hub at /tmp/termlink-0 (T-3343, mail rescued first)"
stop_stray_hub

# ---------------------------------------------------------------------------
# ACTION 13 — install the cron jobs AEF 1.8.3 added (T-3370, operator ruling A)
#
# The re-vendor to AEF 1.8.3 added `sidecar-sweep-5m` to .context/cron-registry.yaml:
# it walks the peer-consult ack ledger and escalates unacknowledged consults along the
# retry ladder. Without the installed line, consults we send are never re-posted or
# escalated. `fw cron install` was measured (dry run, 2026-10-06) to add exactly this
# one line. Idempotent: skipped when the installed file already carries `sidecar sweep`.
# Verified on disk after installing. Seams (fixtures only): RUNME_AUDIT_CRON_FILE, RUNME_FW.
# ---------------------------------------------------------------------------
schedule_sidecar_sweep() {
    if grep -q 'sidecar sweep' "$AUDIT_CRON_FILE" 2>/dev/null; then
        say "  skip    $AUDIT_CRON_FILE already schedules the sidecar ack-ledger sweep"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would run: fw cron install (adds the 5-minute 'fw sidecar sweep' line to $AUDIT_CRON_FILE)"; DONE=$((DONE+1)); return
    fi
    (cd "$PROJECT_ROOT" && $FW cron install >/dev/null 2>&1)
    if grep -q 'sidecar sweep' "$AUDIT_CRON_FILE" 2>/dev/null; then
        say "  OK      sidecar ack-ledger sweep installed and verified in $AUDIT_CRON_FILE"; DONE=$((DONE+1))
    else
        say "  FAILED  fw cron install ran but $AUDIT_CRON_FILE has no 'sidecar sweep' line"; FAILED=$((FAILED+1))
    fi
}

head2 "13. Install the cron jobs AEF 1.8.3 added: sidecar ack-ledger sweep (T-3370)"
schedule_sidecar_sweep

# ---------------------------------------------------------------------------
# ACTION 14 — record the operator's own Human ticks in the provenance ledger (T-3351)
#
# The operator ticked T-3349 Human AC#1 ("Sign off step 1") in Watchtower on 2026-10-07.
# Watchtower wrote no provenance row (.context/reviews/human-ac-ticks.jsonl did not
# exist), so the pre-push audit FAILs on an "unprovenanced ### Human tick" and every push
# is blocked. Only the operator may record that tick: the framework refuses it under
# agent control. Running it here, from the operator's terminal, is that record.
# The decision is already made (the operator ticked the box); this only records who did.
# Idempotent: skipped when the ledger already holds an operator-ack row for the task.
# Verified on disk. Seams (fixtures only): RUNME_HUMAN_TICKS_LEDGER, RUNME_HUMAN_TICKS_PY.
# ---------------------------------------------------------------------------
HUMAN_TICKS_LEDGER="${RUNME_HUMAN_TICKS_LEDGER:-$PROJECT_ROOT/.context/reviews/human-ac-ticks.jsonl}"
HUMAN_TICKS_PY="${RUNME_HUMAN_TICKS_PY:-$PROJECT_ROOT/.agentic-framework/lib/human_ac_ticks.py}"
# T-3351:1 (accept step-2 residual risks) and T-3388:1 (sign off requirements v0.5.2): ticked by the operator in
# Watchtower on 2026-10-11, which again wrote no provenance row (T-3393).
# T-3291:1 and T-3302:1 ("approve go/no-go decision"): ticked by `fw inception decide` when the operator ruled GO
# (2026-09-30 and 2026-10-01; both files record "Operator ...: GO" with his rationale). That output sat
# uncommitted until T-3451 committed it under the agent's name on 2026-10-18 (T-3460), blocking pushes.
# T-3006:1 and T-3200:1 ("approve go/no-go decision"): ticked by `fw inception decide` when the operator ruled NO-GO
# through runme on 2026-10-01 (log runme-20261001T132546Z, commit c9daf9eab); the decision text sat uncommitted until
# T-3611 found it on 2026-10-27, the same class as T-3460.
OPERATOR_TICKS="T-3349:1 T-3351:1 T-3388:1 T-3291:1 T-3302:1 T-3006:1 T-3200:1"   # task:Human-AC-number, space-separated; each one the operator ticked themself

has_operator_ack() { grep -F "\"task\": \"$1\"" "$HUMAN_TICKS_LEDGER" 2>/dev/null | grep_all -F '"via": "operator-ack"'; }

ack_operator_ticks() {
    local spec task ac
    for spec in $OPERATOR_TICKS; do
        task="${spec%%:*}"; ac="${spec##*:}"
        if has_operator_ack "$task"; then
            say "  skip    $task Human AC#$ac: your tick is already recorded in $HUMAN_TICKS_LEDGER"; SKIPPED=$((SKIPPED+1)); continue
        fi
        if [ "$DRY_RUN" = "1" ]; then
            say "  [DRY]   would record that you ticked $task Human AC#$ac (human_ac_ticks ack)"; DONE=$((DONE+1)); continue
        fi
        # No env scrubbing: under agent control (CLAUDECODE/AI_AGENT set) the framework refuses, and must.
        (cd "$PROJECT_ROOT" && python3 "$HUMAN_TICKS_PY" ack "$task" --ac "$ac" >/dev/null 2>&1)
        if has_operator_ack "$task"; then
            say "  OK      recorded that you ticked $task Human AC#$ac (verified in $HUMAN_TICKS_LEDGER)"; DONE=$((DONE+1))
        else
            say "  FAILED  human_ac_ticks ack $task --ac $ac ran but $HUMAN_TICKS_LEDGER has no operator-ack row for $task"; FAILED=$((FAILED+1))
        fi
    done
}

head2 "14. Record your own ticks (T-3349 step 1, T-3351 step 2, T-3388 step 1 v0.5.2, T-3291 and T-3302 GO reviews, T-3006 and T-3200 NO-GO reviews) so pushes are not blocked"
ack_operator_ticks

# ---------------------------------------------------------------------------
# ACTION 15 — current Claude Code for the test user `testdev` (T-3416, arc-011 B14 prep)
#
# B14 runs two real Claude Code sessions as the unprivileged `testdev` user (OQ-3). You
# logged testdev in on 2026-10-12, but its `claude` is an old npm install (2.1.27) while
# the transcript evidence the sidecar relies on was measured on 2.1.296. This installs
# the native Claude Code for testdev with the official installer, run AS testdev, into
# testdev's own home. Nothing of yours is copied: not the binary, not the login.
# Idempotent: skipped when testdev's native claude already reports >= the minimum.
# Verified by running the installed binary's --version after installing.
# Seams (fixtures only): RUNME_TESTDEV_CLAUDE, RUNME_TESTDEV_INSTALL.
# ---------------------------------------------------------------------------
seam TESTDEV_CLAUDE RUNME_TESTDEV_CLAUDE "/home/testdev/.local/bin/claude"
seam TESTDEV_INSTALL RUNME_TESTDEV_INSTALL "su - testdev -c 'curl -fsSL https://claude.ai/install.sh | bash'"
TESTDEV_CLAUDE_MIN="2.1.296"

testdev_claude_version() {  # -> version number, or empty when absent/broken
    [ -x "$TESTDEV_CLAUDE" ] || return 0
    "$TESTDEV_CLAUDE" --version 2>/dev/null | grep -oE '[0-9]+\.[0-9]+\.[0-9]+' | head -1
}
version_at_least() {  # <have> <want> -> 0 when have >= want
    [ -n "$1" ] && [ "$(printf '%s\n%s\n' "$2" "$1" | sort -V | head -1)" = "$2" ]
}

install_testdev_claude() {
    local have
    have="$(testdev_claude_version)"
    if version_at_least "$have" "$TESTDEV_CLAUDE_MIN"; then
        say "  skip    testdev already has Claude Code $have at $TESTDEV_CLAUDE (>= $TESTDEV_CLAUDE_MIN)"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would install Claude Code for testdev (official installer, run as testdev) into $TESTDEV_CLAUDE; now: ${have:-none}"; DONE=$((DONE+1)); return
    fi
    say "  ...     installing Claude Code for testdev (downloads from claude.ai; ${have:-no native install yet})"
    bash -c "$TESTDEV_INSTALL" 2>&1 | tail -5 | sed 's/^/          /'
    have="$(testdev_claude_version)"
    if version_at_least "$have" "$TESTDEV_CLAUDE_MIN"; then
        say "  OK      testdev now has Claude Code $have at $TESTDEV_CLAUDE (verified by running it)"; DONE=$((DONE+1))
    else
        say "  FAILED  the installer ran but $TESTDEV_CLAUDE reports '${have:-nothing}', need >= $TESTDEV_CLAUDE_MIN"; FAILED=$((FAILED+1))
    fi
}

head2 "15. Current Claude Code for the test user testdev (T-3416, needed for the arc-011 two-agent test)"
install_testdev_claude

# ---------------------------------------------------------------------------
# ACTION 16 — `claude-fw` on PATH becomes AEF's router, not a stale fixed copy (T-3421)
#
# After the 2026-10-12 framework upgrade (T-3420), fw doctor warns that the claude-fw
# on your PATH (/root/.local/bin/claude-fw and /usr/bin/claude-fw) are full copies of
# the old 1.8.9 launcher: claude-fw sessions run that old launcher until it is
# replaced, and every future upgrade would leave them behind again. AEF's
# claude-fw-router is a small file that finds the project you start it in and runs
# THAT project's own, current claude-fw, so it never goes stale. You ruled A.
# For each path that exists and is not already the router: a backup copy is kept in
# .context/working/claude-fw-backups/, then the file is replaced (rm -f first, so a
# symlink is never written through) and checked on disk. A path that does not exist
# is left alone. Takes effect the next time a claude-fw session starts.
# Seams (fixtures only): RUNME_CLAUDE_FW_TARGETS, RUNME_CLAUDE_FW_ROUTER,
# RUNME_CLAUDE_FW_BACKUP_DIR.
# ---------------------------------------------------------------------------
seam CLAUDE_FW_TARGETS RUNME_CLAUDE_FW_TARGETS "/root/.local/bin/claude-fw /usr/bin/claude-fw"
seam CLAUDE_FW_ROUTER RUNME_CLAUDE_FW_ROUTER "$PROJECT_ROOT/.agentic-framework/bin/claude-fw-router"
seam CLAUDE_FW_BACKUP_DIR RUNME_CLAUDE_FW_BACKUP_DIR "$PROJECT_ROOT/.context/working/claude-fw-backups"

install_claude_fw_router() {
    if [ ! -x "$CLAUDE_FW_ROUTER" ]; then
        say "  FAILED  the router $CLAUDE_FW_ROUTER is missing or not executable (re-vendor incomplete?)"; FAILED=$((FAILED+1)); return
    fi
    local t backup
    for t in $CLAUDE_FW_TARGETS; do
        if [ ! -e "$t" ] && [ ! -L "$t" ]; then
            say "  skip    $t does not exist here; nothing to replace"; SKIPPED=$((SKIPPED+1)); continue
        fi
        if [ ! -L "$t" ] && cmp -s "$t" "$CLAUDE_FW_ROUTER"; then
            say "  skip    $t is already the claude-fw router"; SKIPPED=$((SKIPPED+1)); continue
        fi
        if [ "$DRY_RUN" = "1" ]; then
            say "  [DRY]   would replace $t (a fixed copy) with the claude-fw router, keeping a backup"; DONE=$((DONE+1)); continue
        fi
        mkdir -p "$CLAUDE_FW_BACKUP_DIR"
        backup="$CLAUDE_FW_BACKUP_DIR/$(printf '%s' "$t" | tr '/' '_').$(date -u +%Y%m%dT%H%M%SZ)"
        if ! cp -pL "$t" "$backup" 2>/dev/null; then
            say "  FAILED  could not back up $t to $backup; left unchanged"; FAILED=$((FAILED+1)); continue
        fi
        rm -f "$t" && cp "$CLAUDE_FW_ROUTER" "$t" && chmod 755 "$t"
        if [ ! -L "$t" ] && cmp -s "$t" "$CLAUDE_FW_ROUTER" && [ -x "$t" ] && bash -n "$t" 2>/dev/null; then
            say "  OK      $t is now the claude-fw router (checked on disk; old copy kept at $backup)"; DONE=$((DONE+1))
        else
            say "  FAILED  $t is not the router after replacing it; the old copy is at $backup"; FAILED=$((FAILED+1))
        fi
    done
}

head2 "16. claude-fw on your PATH becomes the router, so upgrades can never leave it stale again (T-3421)"
install_claude_fw_router

# ---------------------------------------------------------------------------
# ACTION 17 — arc-011 wave W1: the pair's sidecars (T-3438, row P7)
#
# Every run reports W1 READINESS (read-only: keys present and matching the
# register, hub answers with its id, the installed termlink has the sidecar
# verbs). Provisioning and switch-on run ONLY when the operator's W1 go is
# recorded below (rulings P7-1..P7-4 are made; the go itself is a separate
# operator decision: "each wave move is a runme.sh action the operator runs; the
# agent never switches a receiver itself", ARCH 3). Provisioning writes the key
# register, instance ids, store roots with the production marker, configs,
# per-agent settings, the admin-socket list and SIDECAR_KEEP_RUNNING: on, then
# starts both sidecars under systemd and verifies each in production mode with a
# fresh heartbeat. Idempotent: a second run changes nothing.
# Seams (fixtures only): RUNME_W1_PROVISION, RUNME_W1_GO.
# ---------------------------------------------------------------------------
# The recorded operator go for W1: "<date>|<where it is recorded>". Empty = not given.
ARC011_W1_GO="${RUNME_W1_GO-2026-10-14|T-3426 Decisions: W1 go, operator ruling B}"
# T-3845: the provisioner writes SIDECAR_BIN = the binary runme installs and verifies (W1_BIN), never
# whatever `command -v termlink` finds on the PATH of the shell runme was started from.
seam W1_PROVISION RUNME_W1_PROVISION "env W1_BIN=$W1_BIN bash $PROJECT_ROOT/scripts/arc011-w1-provision.sh"
# T-3936 (operator ruling A, 2026-12-11): this project's sidecars are the mail partner of every other project's
# sidecar on this host. Their address book therefore names each agent id of the P-36a table (action 17a) that has a
# provisioned instance id. Prints "agent=instance ..." in table order; empty when none is provisioned.
p36a_pair_extra() {
    local row agents a f out=""
    while IFS= read -r row; do
        row="${row#"${row%%[![:space:]]*}"}"
        case "$row" in ""|"#"*) continue ;; esac
        agents="${row##*|}"
        for a in $agents; do
            f="$W1_CONF_DIR/instances/$a"
            [ -s "$f" ] && out="$out${out:+ }$a=$(cat "$f")"
        done
    done <<< "${RUNME_P36A_PROJECTS-$P36A_PROJECTS_DEFAULT}"
    printf '%s' "$out"
}
arc011_w1() {
    local out rc
    # Never exported: it is the PAIR's book only. Exported, it reached action 17a's calls and wrote another
    # project's sidecar a book naming itself (operator run 2026-12-11 09:49Z: claude-117 refused to start).
    P36A_PAIR_EXTRA="$(p36a_pair_extra)"
    [ -z "$P36A_PAIR_EXTRA" ] || say "  book    other projects' sidecars this pair can write to: $P36A_PAIR_EXTRA"
    out=$(W1_BOOK_EXTRA="$P36A_PAIR_EXTRA" $W1_PROVISION --check 2>&1); rc=$?
    printf '%s\n' "$out" | sed 's/^/  /'
    if [ -z "$ARC011_W1_GO" ]; then
        if [ "$rc" = 0 ]; then say "  skip    W1 is ready; waiting for the operator's go (nothing provisioned or started)"
        else say "  skip    W1 not ready yet (see above); waiting for the operator's go in any case"; fi
        SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would provision and start the W1 pair (go: $ARC011_W1_GO)"; DONE=$((DONE+1)); return
    fi
    out=$(W1_BOOK_EXTRA="$P36A_PAIR_EXTRA" $W1_PROVISION --apply 2>&1); rc=$?
    printf '%s\n' "$out"
    if [ "$rc" = 0 ]; then
        if grep -qE "written and verified|SIDECAR_KEEP_RUNNING (set|added)" <<< "$out"; then
            say "  OK      W1 pair provisioned and running (go: $ARC011_W1_GO)"; DONE=$((DONE+1))
        else
            say "  skip    W1 pair already provisioned and running"; SKIPPED=$((SKIPPED+1))
        fi
    else
        say "  FAILED  W1 provisioning (lines above name each failed step)"; FAILED=$((FAILED+1))
    fi
}
head2 "17. arc-011 W1: the pair's sidecars (T-3438; readiness every run, switch-on only on your go)"
arc011_w1

# ---------------------------------------------------------------------------
# ACTION 17a — a TermLink sidecar for every other project on this host (T-3936, arc-011 P-36a)
#
# Plan change CR-8.11, approved by the operator on 2026-12-10 ("A"), order ruled 2026-12-11 ("yes":
# before P-36). One sidecar per agent id a project uses; order 117, 832, the framework project, the
# ontology agent, then the rest. The sidecar runs BESIDE AEF's receiver and reads only its own inbox.
#
# P36A_PROJECTS is the declared table, one line per project:
#     <project id>|<project directory>|<agent ids, space separated>
# A project is added to it when its own agent has named its agent id(s). The project's own part (the
# setting SIDECAR_KEEP_RUNNING and the four session hooks, `termlink sidecar hooks print --lines`) is
# written in its repository by that project, never from here: the action only reads it.
# Per project:
#   check not ready, never provisioned  -> skip (waiting for the project's own part; reasons printed)
#   check not ready, already provisioned -> FAILED (something that worked is broken)
#   ready -> provision (idempotent): key register (a key is minted only for an agent id with neither
#            key nor register entry), instance id, store root + production marker, config, settings
#            file, admin-socket list under /etc/termlink-sidecar, start under supervision; verified
#            from each sidecar's status (production mode, fresh heartbeat, one reader on its inbox).
#            Forwarding, election and ladder are never switched on here.
# Seams (fixtures only): RUNME_P36A_PROJECTS, RUNME_P36A_PROVISION; RUNME_W1_CONF_DIR as action 4c.
# ---------------------------------------------------------------------------
# Rows, in the ruled order. Each is added on the project's own report (tracker: docs/reports/T-3654-main-only-rollout.md, P-36a).
#   117: own part reported done 2026-12-11 (msg 90fbbb17: agent id claude-117, setting on, hooks check exit 0).
#   832: own part reported done 2026-12-11 (msg fc6c0318: agent id claude-832-designer, setting on, hooks check exit 0).
# (P36A_PROJECTS_DEFAULT is defined before action 17, which reads it for the pair's address book.)
P36A_PROJECTS="${RUNME_P36A_PROJECTS-$P36A_PROJECTS_DEFAULT}"
seam P36A_PROVISION RUNME_P36A_PROVISION "env W1_BIN=$W1_BIN bash $PROJECT_ROOT/scripts/arc011-w1-provision.sh"
p36a_provisioned() {  # <agent ids>: 0 when any of them already has a sidecar config
    local a; for a in $1; do [ -e "$W1_CONF_DIR/$a.json" ] && return 0; done; return 1
}
p36a_sidecars() {
    local units_before; units_before="$(p36a_units)"
    local row proj dir agents out rc n=0
    while IFS= read -r row; do
        row="${row#"${row%%[![:space:]]*}"}"
        case "$row" in ""|"#"*) continue ;; esac
        n=$((n+1))
        IFS='|' read -r proj dir agents <<< "$row"
        if [ -z "$proj" ] || [ -z "$dir" ] || [ -z "$agents" ]; then
            say "  FAILED  table line $n is not <project>|<directory>|<agent ids>: $row"; FAILED=$((FAILED+1)); continue
        fi
        out=$(env -u W1_BOOK_EXTRA W1_FOREIGN=1 W1_PROJECT="$proj" W1_PROJECT_DIR="$dir" W1_PAIR="$agents" $P36A_PROVISION --check 2>&1); rc=$?
        printf '%s\n' "$out" | sed 's/^/  /'
        if [ "$rc" != 0 ]; then
            if p36a_provisioned "$agents"; then
                say "  FAILED  $proj: was provisioned and is no longer ready (lines above)"; FAILED=$((FAILED+1))
            else
                say "  skip    $proj: not ready, nothing provisioned (waiting for the project's own part, lines above)"; SKIPPED=$((SKIPPED+1))
            fi
            continue
        fi
        if [ "$DRY_RUN" = "1" ]; then
            say "  [DRY]   would provision and start a sidecar for $proj: $agents"; DONE=$((DONE+1)); continue
        fi
        out=$(env -u W1_BOOK_EXTRA W1_FOREIGN=1 W1_PROJECT="$proj" W1_PROJECT_DIR="$dir" W1_PAIR="$agents" $P36A_PROVISION --apply 2>&1); rc=$?
        printf '%s\n' "$out"
        if [ "$rc" != 0 ]; then
            say "  FAILED  $proj: provisioning (lines above name each failed step)"; FAILED=$((FAILED+1))
        elif grep -qE "written and verified|key minted" <<< "$out"; then
            say "  OK      $proj: sidecar provisioned and running for $agents (switches off)"; DONE=$((DONE+1))
        else
            say "  skip    $proj: sidecar already provisioned and running for $agents"; SKIPPED=$((SKIPPED+1))
        fi
    done <<< "$P36A_PROJECTS"
    if [ "$n" = 0 ]; then say "  skip    no project declared yet (each is added when its agent has named its agent id)"; SKIPPED=$((SKIPPED+1)); fi
    # A sidecar provisioned in this run has no key card yet (action 35 ran before it existed). Without a card the
    # hub lists the sidecar's own first reads as "claimed: no key card", and that line stays in the reader list for
    # the 24 h window (field 2026-12-11, claude-117). So its key and card are made now, before mail can arrive.
    if [ "$(p36a_units)" != "$units_before" ] && [ "$DRY_RUN" != "1" ]; then
        say "  note    a sidecar was provisioned in this run: its encryption key and key card now (action 35 again)"
        p31_credentials
    fi
    # A sidecar provisioned in this run is new to the pair's address book: write it now, not one run later.
    local extra; extra="$(p36a_pair_extra)"
    if [ "$extra" != "${P36A_PAIR_EXTRA-}" ] && [ -n "$ARC011_W1_GO" ] && [ "$DRY_RUN" != "1" ]; then
        P36A_PAIR_EXTRA="$extra"
        out=$(W1_BOOK_EXTRA="$extra" $W1_PROVISION --apply 2>&1); rc=$?
        printf '%s\n' "$out"
        if [ "$rc" = 0 ]; then say "  OK      this project's pair now has in its address book: $extra"; DONE=$((DONE+1))
        else say "  FAILED  writing the new sidecars into the pair's address book (lines above)"; FAILED=$((FAILED+1)); fi
    fi
}
head2 "17a. A TermLink sidecar for every other project on this host (T-3936, P-36a)"
p36a_sidecars

# ---------------------------------------------------------------------------
# ACTION 43 — the daily two-agent canary: its pair, its cron, and the slot it takes (T-3361, arc-011 P-29)
#
# Operator rulings 2026-12-12 (T-3361 Decisions): "A" on the guard-cap slot (the two charter canaries become one
# cron job; both checks keep running) and "A" on the estate (root sidecars on the real hub; the daily sessions
# run as the test user, to whom each sidecar hands its send and status sockets, never the admin socket).
#   (a) the merged charter crontab is installed; the old separate file for the sentence check is removed from
#       /etc/cron.d ONLY when the installed merged file carries that check's line (so the check never stops);
#   (b) the pair `testdev-canary-a` / `testdev-canary-b` is provisioned by scripts/arc011-w1-provision.sh: its own
#       project directory and socket directory under $CANARY_ROOT, keys minted on first use, books and rosters
#       naming only each other, switches never created; a session directory owned by the test user;
#   (c) the pair's encryption keys and key cards (action 35 again), before any mail;
#   (d) the canary's crontab is installed only when both sidecars answer status in production mode.
# Skipped with a reason when the test user does not exist. Idempotent. The first canary run is the cron's.
# Seams (fixtures only): RUNME_CANARY_ROOT, RUNME_CANARY_USER, RUNME_CANARY_PROVISION, RUNME_CANARY_HAS_USER.
# ---------------------------------------------------------------------------
seam CANARY_PROVISION RUNME_CANARY_PROVISION "env W1_BIN=$W1_BIN bash $PROJECT_ROOT/scripts/arc011-w1-provision.sh"
seam CANARY_HAS_USER RUNME_CANARY_HAS_USER "id -u"
canary_env() {  # the provisioning call's settings, one place
    env -u W1_BOOK_EXTRA -u W1_FOREIGN W1_PROJECT="$CANARY_PROJECT" W1_PROJECT_DIR="$CANARY_ROOT/project" W1_PAIR="$CANARY_PAIR" \
        W1_MAIN="${CANARY_PAIR%% *}" W1_MINT=1 W1_API_RT="$CANARY_ROOT" W1_SESSION_USER="$CANARY_USER" W1_SESSION_WORK="$CANARY_ROOT/work" "$@"
}
canary_pair() {
    local sent_line="scripts/check-charter-sentence-drift.sh --quiet >>" old="$CRON_DIR/termlink-charter-sentence-drift-canary" merged="$CRON_DIR/termlink-charter-drift-canary"
    local out rc units_before
    # (a) the slot: one charter cron job, both checks
    install_crontab charter-drift-canary.crontab "$merged"
    if [ -e "$old" ]; then
        if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would remove $old (its check now runs from $merged)"; DONE=$((DONE+1))
        elif grep -qF -- "$sent_line" "$merged" 2>/dev/null; then
            if rm -f "$old" && [ ! -e "$old" ]; then say "  OK      removed $old; the sentence check runs from $merged (ruling A: nothing switched off)"; DONE=$((DONE+1))
            else say "  FAILED  could not remove $old"; FAILED=$((FAILED+1)); fi
        else
            say "  FAILED  $merged does not carry the sentence check's line; $old is kept so the check keeps running"; FAILED=$((FAILED+1))
        fi
    else say "  skip    no separate cron file for the charter sentence check ($old)"; SKIPPED=$((SKIPPED+1)); fi
    # (b) the pair
    if ! $CANARY_HAS_USER "$CANARY_USER" >/dev/null 2>&1; then
        say "  skip    the test user $CANARY_USER does not exist on this host: no canary pair here"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would provision the canary pair ($CANARY_PAIR) under $CANARY_ROOT with sessions as $CANARY_USER, publish its key cards, install its crontab"; DONE=$((DONE+1)); return
    fi
    if ! { mkdir -p "$CANARY_ROOT/project/.context/working" && chmod 755 "$CANARY_ROOT" "$CANARY_ROOT/project" \
           && { [ -e "$CANARY_ROOT/project/.framework.yaml" ] || printf '# The daily canary pair of 010-termlink (T-3361). Written by /opt/termlink/runme.sh action 43.\nproject_name: %s\n' "$CANARY_PROJECT" > "$CANARY_ROOT/project/.framework.yaml"; }; }; then
        say "  FAILED  cannot create the canary's project directory under $CANARY_ROOT"; FAILED=$((FAILED+1)); return
    fi
    units_before="$(p36a_units)"
    out=$(canary_env $CANARY_PROVISION --apply 2>&1); rc=$?
    printf '%s\n' "$out"
    if [ "$rc" != 0 ]; then say "  FAILED  canary pair: provisioning (lines above name each failed step)"; FAILED=$((FAILED+1)); return
    elif grep -qE "written and verified|key minted" <<< "$out"; then say "  OK      canary pair provisioned and running ($CANARY_PAIR; sessions as $CANARY_USER; switches off)"; DONE=$((DONE+1))
    else say "  skip    canary pair already provisioned and running"; SKIPPED=$((SKIPPED+1)); fi
    # (c) key cards before any mail (the lesson of 2026-12-11: a card published after the first read leaves a
    # "claimed: no key card" line in the hub's reader list for 24 h)
    if [ "$(p36a_units)" != "$units_before" ]; then
        say "  note    the canary pair is new in this run: its encryption keys and key cards now (action 35 again)"
        p31_credentials
    fi
    # (d) the cron, only for a pair that answers
    if canary_env $CANARY_PROVISION --has-sidecar >/dev/null 2>&1; then
        install_crontab message-canary.crontab "$CRON_DIR/termlink-message-canary"
    else
        say "  FAILED  the canary pair does not answer status in production mode; its crontab is not installed"; FAILED=$((FAILED+1))
    fi
}
head2 "43. The daily two-agent canary: its pair, its cron and its guard-cap slot (T-3361, arc-011 P-29; rulings A and A)"
canary_pair

# ---------------------------------------------------------------------------
# ACTION 18 — cap leftover forever project inboxes at the newest 1000 (T-3443, decision 6 B)
#
# T-3310 made "newest 1000" the default for inbox:* topics; inboxes auto-created before it
# fell through to forever by omission, and the forever-archival canary fires on them.
# Operator ruling 2026-10-15 (decision 6, option B): cap ours now, every other project's
# only after its owner confirms. Sweeping deletes everything older than the newest 1000,
# so each topic is capped ONLY when every known reader is already past the cut point:
# every hub read-receipt, plus this project's own alert marker where one is named. A
# topic with no reader positions, or one reader behind the cut, is REFUSED (FAILED, with
# the reader named) and left untouched — no mail is dropped to quiet a canary.
# Idempotent: a topic already at messages:1000 with <= 1000 records is a skip.
# Verified: retention reads messages 1000 and the count is <= 1000 after the sweep.
# Entries, one per line: "<topic>|<marker file or empty>". Add a project's inbox here only with its
# owner's confirmation recorded in T-3443.
# Seams (fixtures only): RUNME_INBOX_TL, RUNME_INBOX_TOPICS.
# ---------------------------------------------------------------------------
seam INBOX_TL RUNME_INBOX_TL "termlink"
INBOX_KEEP=1000
# 055 confirmed 2026-10-16 (msg 8873e607); 1409-sprind's operator 2026-10-16 (msg 2faa422d); 832's operator 2026-10-16 (msg 026fa4ce). T-3443 Decisions.
# AEF's operator approved 2026-10-16 (msgs d3ed390d, 2443f180). Its inbox carries no hub
# read-receipts, so its reader position is the one AEF stated (read through offset 1461,
# the newest then), kept in a git-tracked file; the cut check reads it like a marker.
INBOX_TOPICS="${RUNME_INBOX_TOPICS-inbox:cacc73ea32b121dd/010-termlink|$PROJECT_ROOT/.context/working/session-alerts/inbox_cacc73ea32b121dd_010_termlink.seen
inbox:cacc73ea32b121dd/055-agentic-fleet-cockpit|
inbox:cacc73ea32b121dd/1409-sprind|
inbox:cacc73ea32b121dd/832-Workflow-designer|
inbox:cacc73ea32b121dd/999-Agentic-Engineering-Framework|$PROJECT_ROOT/.context/checks/inbox-reader-attested/999-Agentic-Engineering-Framework}"

inbox_state() {  # <topic> -> "<kind> <value> <count> <min_receipt|none>" or "missing"
    $INBOX_TL channel info "$1" --json 2>/dev/null | python3 -c '
import json, sys
try:
    d = json.load(sys.stdin)
except Exception:
    print("missing"); sys.exit(0)
if "count" not in d:
    print("missing"); sys.exit(0)
r = d.get("retention") or {}
ups = [x.get("up_to") for x in d.get("receipts") or [] if isinstance(x.get("up_to"), int)]
print(r.get("kind", "?"), r.get("value") or 0, d.get("count", 0), min(ups) if ups else "none")'
}

inbox_newest() {  # <topic> -> newest offset, or empty
    $INBOX_TL channel subscribe "$1" --from-latest --once --json 2>/dev/null | python3 -c '
import json, sys
for line in sys.stdin:
    try:
        print(json.loads(line)["offset"]); break
    except Exception:
        continue'
}

bound_one_inbox() {  # <topic> <marker file or empty>
    local topic="$1" marker="$2" st kind value count minr newest cut m behind=""
    st="$(inbox_state "$topic")"
    if [ "$st" = "missing" ] || [ -z "$st" ]; then
        say "  FAILED  $topic: cannot read it on the local hub (nothing changed)"; FAILED=$((FAILED+1)); return
    fi
    read -r kind value count minr <<< "$st"
    if [ "$kind" = "messages" ] && [ "$value" = "$INBOX_KEEP" ] && [ "$count" -le "$INBOX_KEEP" ]; then
        say "  skip    $topic already keeps the newest $INBOX_KEEP ($count records)"; SKIPPED=$((SKIPPED+1)); return
    fi
    newest="$(inbox_newest "$topic")"
    case "$newest" in ''|*[!0-9]*) say "  FAILED  $topic: cannot read its newest offset (nothing changed)"; FAILED=$((FAILED+1)); return ;; esac
    cut=$((newest - INBOX_KEEP))   # offsets <= cut are deleted by the sweep
    if [ "$cut" -ge 0 ]; then
        if [ "$minr" = "none" ] && [ -z "$marker" ]; then
            say "  HELD    $topic: refused — no reader position is known, so deleting offsets 0..$cut could drop unread mail (nothing changed)"; HELD=$((HELD+1)); return
        fi
        [ "$minr" != "none" ] && [ "$minr" -lt "$cut" ] && behind="hub receipt at $minr"
        if [ -n "$marker" ]; then
            m="$(tr -dc '0-9' < "$marker" 2>/dev/null)"
            if [ -z "$m" ]; then
                say "  FAILED  $topic: alert marker unreadable ($marker); nothing changed"; FAILED=$((FAILED+1)); return
            elif [ "$m" -lt "$cut" ]; then behind="${behind:+$behind, }alert marker at $m"; fi
        fi
        if [ -n "$behind" ]; then
            say "  HELD    $topic: refused — a reader is behind the cut point $cut ($behind); nothing changed"; HELD=$((HELD+1)); return
        fi
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would set $topic retention $kind -> messages $INBOX_KEEP and sweep offsets <= $cut ($count records; readers at ${minr} / marker ${m:-n/a})"; DONE=$((DONE+1)); return
    fi
    $INBOX_TL channel set-retention "$topic" --retention "messages:$INBOX_KEEP" >/dev/null 2>&1
    $INBOX_TL channel sweep "$topic" >/dev/null 2>&1
    read -r kind value count minr <<< "$(inbox_state "$topic")"
    if [ "$kind" = "messages" ] && [ "$value" = "$INBOX_KEEP" ] && [ "${count:-999999}" -le "$INBOX_KEEP" ]; then
        if [ "$cut" -ge 0 ]; then
            say "  OK      $topic now keeps the newest $INBOX_KEEP; swept to $count records, every reader was past offset $cut (verified)"; DONE=$((DONE+1))
        else
            say "  OK      $topic now keeps the newest $INBOX_KEEP; $count records, nothing deleted (verified)"; DONE=$((DONE+1))
        fi
    else
        say "  FAILED  $topic: after set-retention + sweep it reads '$kind $value $count'"; FAILED=$((FAILED+1))
    fi
}

bound_project_inboxes() {
    local entry
    while IFS= read -r entry; do
        [ -n "$entry" ] || continue
        bound_one_inbox "${entry%%|*}" "${entry#*|}"
    done <<< "$INBOX_TOPICS"
}
head2 "18. Cap leftover forever project inboxes at the newest $INBOX_KEEP, only where every reader is past the cut (T-3443, decision 6 B)"
bound_project_inboxes

# ---------------------------------------------------------------------------
# ACTION 19 — the W1 kill-switch drill on the real pair (T-3426; design 6.2.3.b, R-8.e)
#
# scripts/arc011-w1-killswitch-drill.sh switches delivery off on both W1 sidecars, sends one
# probe, proves the partner refuses to hand it over (delivery-off), switches delivery on and
# proves the same claim now passes (the control), then SIGKILLs the partner's MainPID and
# proves systemd brings back a sidecar that still holds the probe. Delivery is put back on
# on every exit path. Runs once: a pass is recorded in the marker and later runs skip.
# A failed drill is FAILED and is re-run on the next runme.
# Seams (fixtures only): RUNME_W1_DRILL, RUNME_W1_DRILL_DONE.
# ---------------------------------------------------------------------------
seam W1_DRILL RUNME_W1_DRILL "bash $PROJECT_ROOT/scripts/arc011-w1-killswitch-drill.sh"
seam W1_DRILL_DONE RUNME_W1_DRILL_DONE "$PROJECT_ROOT/.context/working/w1-killswitch-drill.passed"
w1_killswitch_drill() {
    local out rc
    if [ -s "$W1_DRILL_DONE" ]; then
        say "  skip    the W1 kill-switch drill already passed ($(head -1 "$W1_DRILL_DONE"))"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would run the W1 kill-switch drill (delivery off, probe refused, on, control, SIGKILL + restart)"; DONE=$((DONE+1)); return
    fi
    out=$($W1_DRILL 2>&1); rc=$?
    printf '%s\n' "$out" | sed 's/^/  /'
    if [ "$rc" = 0 ]; then
        printf '%s %s\n' "$(date -u +%FT%TZ)" "$(tail -1 <<< "$out")" > "$W1_DRILL_DONE"
        say "  OK      W1 kill-switch drill passed (recorded in $W1_DRILL_DONE)"; DONE=$((DONE+1))
    else
        say "  FAILED  W1 kill-switch drill rc=$rc (the lines above name the step)"; FAILED=$((FAILED+1))
    fi
}
head2 "19. arc-011 W1: kill-switch drill on the pair, with a control and a SIGKILL restart (T-3426)"
w1_killswitch_drill

# ---------------------------------------------------------------------------
# ACTION 20 — attach scoring specs to arc-substrate-fitness's three drivers
# (T-3440 5c, operator ruling A′ 2026-10-18; operator "ja" to attaching after
# seeing the score spread in docs/reports/T-3440-driver-specs/README.md).
#
# Attaching a spec to an approved scoped driver is the operator's act, so it
# runs here, from the operator's own run, with --i-am-human. It needs the T-3472
# fix (approve-driver now stores the spec and attaches to an existing driver).
# Idempotent: a driver whose arc entry already carries a `scoring:` block is
# skipped. Verified on disk: after attaching, the arc YAML must hold a valid
# block the estimator reads, else FAILED.
# Seams (fixtures only): RUNME_ARCS_DIR, RUNME_ARC_ATTACH (command taking
# <arc> <driver> <spec-file>), RUNME_DRIVER_SPECS (spec dir).
# ---------------------------------------------------------------------------
seam ARCS_DIR RUNME_ARCS_DIR "$PROJECT_ROOT/.context/arcs"
seam DRIVER_SPECS RUNME_DRIVER_SPECS "$PROJECT_ROOT/docs/reports/T-3440-driver-specs"
seam ARC_ATTACH RUNME_ARC_ATTACH "arc_attach_real"
arc_attach_real() { "$FW" arc approve-driver "$1" "$2" --scoring-file "$3" --i-am-human; }

arc_driver_has_scoring() {  # <arc> <driver> -> 0 when the stored entry carries a valid scoring block
    FWR="$PROJECT_ROOT/.agentic-framework" python3 - "$ARCS_DIR/$1.yaml" "$2" <<'PY'
import importlib.util, os, sys, yaml
try:
    d = yaml.safe_load(open(sys.argv[1])) or {}
except Exception:
    sys.exit(2)
e = next((s for s in d.get("scoped_drivers") or [] if s.get("name") == sys.argv[2]), None)
b = (e or {}).get("scoring")
if not isinstance(b, dict) or not b:
    sys.exit(1)
p = os.path.join(os.environ["FWR"], "agents/termlink/bvp-estimator/estimator.py")
if os.path.isfile(p):
    s = importlib.util.spec_from_file_location("e", p); m = importlib.util.module_from_spec(s); s.loader.exec_module(m)
    sys.exit(1 if m.validate_scoring_spec(b) else 0)
sys.exit(0)
PY
}

# arc-011's three were added on the operator's second "ja" (2026-10-19), after the
# narrowed specs' spread (docs/reports/T-3440-driver-specs/README.md).
DRIVER_SPEC_PAIRS="arc-substrate-fitness:AS_COORDINATION_TRUTH arc-substrate-fitness:AS_FAILURE_OBSERVABILITY arc-substrate-fitness:AS_RESOURCE_FOOTPRINT arc-011:AS_DELIVERY_TRUTH arc-011:AS_FAILURE_SURFACED arc-011:AS_OPERATOR_SIMPLICITY"
attach_driver_specs() {
    local pair arc d spec
    for pair in $DRIVER_SPEC_PAIRS; do
        arc="${pair%%:*}"; d="${pair#*:}"
        spec="$DRIVER_SPECS/$d.yaml"
        if arc_driver_has_scoring "$arc" "$d"; then
            say "  skip    $arc $d already carries a scoring spec"; SKIPPED=$((SKIPPED+1)); continue
        fi
        if [ ! -f "$spec" ]; then
            say "  FAILED  $arc $d: spec file missing ($spec)"; FAILED=$((FAILED+1)); continue
        fi
        if [ "$DRY_RUN" = "1" ]; then
            say "  [DRY]   would attach $spec to $arc $d"; DONE=$((DONE+1)); continue
        fi
        if ! $ARC_ATTACH "$arc" "$d" "$spec" >/tmp/.runme-attach-"$d".log 2>&1; then
            say "  FAILED  attaching $d refused: $(tail -1 /tmp/.runme-attach-"$d".log)"; FAILED=$((FAILED+1)); continue
        fi
        if arc_driver_has_scoring "$arc" "$d"; then
            say "  OK      attached and verified: $arc $d now carries a valid scoring spec"; DONE=$((DONE+1))
        else
            say "  FAILED  $arc $d: attach reported success but no valid scoring block is stored"; FAILED=$((FAILED+1))
        fi
    done
}

head2 "20. Scoring specs for the value drivers of arc-substrate-fitness and arc-011 (T-3440 5c, T-3472)"
attach_driver_specs

# ---------------------------------------------------------------------------
# ACTION 21 — retention sweeper ON for the .122 hub (T-3311, arc-012 step 6)
#
# Bounded retention is enforced only when something sweeps; .122 ran with
# TERMLINK_SWEEP_INTERVAL_SECS unset (governor: interval 0, runs 0), so its
# bounded topics never shrank. ring20-management said yes on 2026-10-20 (msg
# 245b71d9) on one condition: say plainly that THE .122 HUB RESTARTS — its
# registered desk shells (operator desk, live agent, manager) drop off the hub for
# a moment and re-register — and tell them when it ran.
# How: a systemd drop-in (termlink-hub.service.d/t3311-sweep.conf), not an edit of
# their unit; daemon-reload, then a delayed, detached restart THROUGH the unit (G-070)
# so this exec returns first. Idempotent: skip when the hub already reports 3600.
# Verified after: governor interval 3600, fleet doctor ok (secret still
# authenticates), tofu verify ok (cert unchanged).
# Seams (fixtures only): RUNME_SWEEP_GOV (command printing `fleet governor-status
# --json`), plus the fleet seams above (RUNME_FLEET_REMOTE, RUNME_FLEET_DOCTOR,
# RUNME_TOFU, RUNME_FLEET_WAIT_SECS).
# ---------------------------------------------------------------------------
seam SWEEP_GOV RUNME_SWEEP_GOV "termlink fleet governor-status --json"
SWEEP_HUB="${RUNME_SWEEP_HUB:-ring20-management}"   # override: fixtures only
SWEEP_SECS=3600

sweep_interval_of() {  # <hub-name> -> retention_sweep_interval_secs, empty if unknown
    timeout 90 $SWEEP_GOV 2>/dev/null | python3 -c '
import json,sys
try: d=json.load(sys.stdin)
except Exception: sys.exit(0)
for h in d.get("hubs",[]):
    if (h.get("name") or h.get("hub"))==sys.argv[1]:
        g=h.get("governor") or h
        v=g.get("retention_sweep_interval_secs")
        print("" if v is None else v); break
' "$1"
}

enable_sweep_122() {
    local now addr out i
    now="$(sweep_interval_of "$SWEEP_HUB")"
    if [ "$now" = "$SWEEP_SECS" ]; then
        say "  skip    $SWEEP_HUB already sweeps every ${SWEEP_SECS}s"; SKIPPED=$((SKIPPED+1)); return
    fi
    addr="$(fleet_hub_field "$SWEEP_HUB" address)"
    if [ -z "$addr" ]; then
        say "  FAILED  $SWEEP_HUB not found or unreachable in fleet doctor — sweeper not enabled"; FAILED=$((FAILED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would add TERMLINK_SWEEP_INTERVAL_SECS=$SWEEP_SECS to termlink-hub.service on $SWEEP_HUB ($addr, now '${now:-unknown}') and RESTART that hub"
        DONE=$((DONE+1)); return
    fi
    say "  restart $SWEEP_HUB ($addr): the .122 hub restarts now; its registered sessions re-register"
    out="$(fleet_remote "$SWEEP_HUB" "systemctl cat termlink-hub >/dev/null 2>&1 || { echo NO-UNIT; exit 0; }; mkdir -p /etc/systemd/system/termlink-hub.service.d && printf '[Service]\nEnvironment=TERMLINK_SWEEP_INTERVAL_SECS=$SWEEP_SECS\n' > /etc/systemd/system/termlink-hub.service.d/t3311-sweep.conf && systemctl daemon-reload && (setsid sh -c 'sleep 2; systemctl restart termlink-hub' </dev/null >/dev/null 2>&1 &) && echo RUNME-SWEEP-OK" 2>&1)"
    case "$out" in
        *RUNME-SWEEP-OK*) : ;;
        *NO-UNIT*) say "  FAILED  $SWEEP_HUB has no termlink-hub.service — nothing changed"; FAILED=$((FAILED+1)); return ;;
        *) say "  FAILED  drop-in/restart on $SWEEP_HUB did not confirm: $(printf '%s' "$out" | tail -1)"; FAILED=$((FAILED+1)); return ;;
    esac
    for i in $(seq 1 "$FLEET_WAIT"); do
        [ "$(sweep_interval_of "$SWEEP_HUB")" = "$SWEEP_SECS" ] && break; nap 1
    done
    now="$(sweep_interval_of "$SWEEP_HUB")"
    if [ "$now" = "$SWEEP_SECS" ] && [ "$(fleet_hub_field "$SWEEP_HUB" status)" = "ok" ] && $TOFU "$addr" >/dev/null 2>&1; then
        say "  OK      $SWEEP_HUB restarted and sweeps every ${SWEEP_SECS}s (governor); fleet doctor ok; tofu verify ok (cert unchanged)"; DONE=$((DONE+1))
    else
        say "  FAILED  $SWEEP_HUB after restart: interval='${now:-none}' (want $SWEEP_SECS), or fleet doctor/tofu not ok"; FAILED=$((FAILED+1))
    fi
}

head2 "21. Retention sweeper on for the .122 hub — THE .122 HUB RESTARTS (T-3311; ring20-management agreed)"
enable_sweep_122

# ---------------------------------------------------------------------------
# 22. ring20's deep-inception pack (T-3477): move it from /var/tmp into a GITIGNORED
# folder and delete the drop. ring20 (msg c8880c1c, 2026-10-21) placed it on this host and
# asked: keep it inside the estate (never in a public repo; this repo mirrors to GitHub),
# copy it out of /var/tmp, then delete it there. The agent's session cannot read /var/tmp
# (project boundary), hence this action. Verified before AND after: the tarball's sha256
# must match ring20's, every file must match the SHA256SUMS inside, and git must ignore
# the destination; only then is the drop removed. Nothing in the pack is executed.
# Idempotent: skips when the destination already verifies and the drop is gone.
# Seams (fixtures only): RUNME_PACK_SRC, RUNME_PACK_DEST, RUNME_PACK_GITROOT, RUNME_PACK_SHA.
# ---------------------------------------------------------------------------
seam PACK_SRC RUNME_PACK_SRC "/var/tmp/ring20-deep-inception-pack.tgz"
seam PACK_DEST RUNME_PACK_DEST "$PROJECT_ROOT/.context/working/ring20-deep-inception"
seam PACK_GITROOT RUNME_PACK_GITROOT "$PROJECT_ROOT"
PACK_SHA="${RUNME_PACK_SHA:-2ee08f7818dbe2792d306052f5ae66c1663276bf5477c85b79a5e6b2c32834f7}"

pack_verifies() {  # 0 when $PACK_DEST holds the unpacked pack and every SHA256SUMS line matches
    local sums; sums="$(find "$PACK_DEST" -name SHA256SUMS -type f 2>/dev/null | head -1)"
    [ -n "$sums" ] || return 1
    # SHA256SUMS may list itself, hashed while it was still empty (ring20's pack does: "ignore its
    # own empty line"); a file cannot carry its own final hash, so that one entry is skipped.
    ( cd "$(dirname "$sums")" && grep -E '^[0-9a-f]{64}  ' SHA256SUMS | grep -vE '  (\./)?SHA256SUMS$' \
        | sha256sum -c --quiet - >/dev/null 2>&1 )
}

pack_private() {  # 0 when nothing under $PACK_DEST is group/other-accessible
    [ -d "$PACK_DEST" ] && [ -z "$(find "$PACK_DEST" -perm /077 -print -quit 2>/dev/null)" ]
}

pack_lockdown() {  # owner-only, checked on disk afterwards (tar resets the dir's mode from the archive's "." entry)
    chmod -R go-rwx "$PACK_DEST" 2>/dev/null; pack_private
}

import_ring20_pack() {
    if pack_verifies && [ ! -e "$PACK_SRC" ]; then
        if pack_private; then
            say "  skip    pack already in $PACK_DEST, owner-only and verified; the /var/tmp drop is gone"; SKIPPED=$((SKIPPED+1)); return
        fi
        if [ "$DRY_RUN" = "1" ]; then
            say "  [DRY]   would make $PACK_DEST owner-only (it is group/other-readable)"; DONE=$((DONE+1)); return
        fi
        if pack_lockdown; then
            say "  OK      $PACK_DEST was group/other-readable; now owner-only (verified on disk)"; DONE=$((DONE+1))
        else
            say "  FAILED  could not make $PACK_DEST owner-only"; FAILED=$((FAILED+1))
        fi
        return
    fi
    if [ ! -e "$PACK_SRC" ]; then
        say "  FAILED  no pack at $PACK_SRC and none verified in $PACK_DEST — ask ring20 to place it again"; FAILED=$((FAILED+1)); return
    fi
    local got; got="$(sha256sum "$PACK_SRC" | cut -d' ' -f1)"
    if [ "$got" != "$PACK_SHA" ]; then
        say "  FAILED  $PACK_SRC sha256 $got does not match ring20's $PACK_SHA — not copied, not deleted"; FAILED=$((FAILED+1)); return
    fi
    if ! git -C "$PACK_GITROOT" check-ignore -q "$PACK_DEST/probe" 2>/dev/null; then
        say "  FAILED  $PACK_DEST is not gitignored — refusing to place estate material where it could be committed"; FAILED=$((FAILED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would unpack $PACK_SRC (sha256 ok) into $PACK_DEST, verify SHA256SUMS, then delete the drop"; DONE=$((DONE+1)); return
    fi
    mkdir -p "$PACK_DEST" && chmod 700 "$PACK_DEST"
    if ! tar -xzf "$PACK_SRC" -C "$PACK_DEST" --no-same-owner --no-same-permissions; then
        say "  FAILED  could not unpack $PACK_SRC into $PACK_DEST — drop kept"; FAILED=$((FAILED+1)); return
    fi
    cp -p "$PACK_SRC" "$PACK_DEST/ring20-deep-inception-pack.tgz"
    if ! pack_verifies; then
        say "  FAILED  unpacked files do not match the SHA256SUMS inside — drop kept for ring20 to check"; FAILED=$((FAILED+1)); return
    fi
    if ! pack_lockdown; then
        say "  FAILED  unpacked and verified, but could not make $PACK_DEST owner-only — drop kept"; FAILED=$((FAILED+1)); return
    fi
    if rm -f "$PACK_SRC" && [ ! -e "$PACK_SRC" ]; then
        say "  OK      pack unpacked into $PACK_DEST (gitignored, owner-only, checked on disk), every file verified, /var/tmp drop deleted"; DONE=$((DONE+1))
    else
        say "  FAILED  verified copy in place but could not delete $PACK_SRC"; FAILED=$((FAILED+1))
    fi
}

head2 "22. ring20's deep-inception pack into a gitignored folder; delete the /var/tmp drop (T-3477)"
import_ring20_pack

# ---------------------------------------------------------------------------
# ACTION 22b — scoped .107 tokens on the fleet hubs, and their re-mint cron
# (T-3615, operator ruling Q3 = A on 2026-10-28; T-3542 "Option 1-lite", T-3543)
#
# .122 and .121 hold .107's FULL hub secret (measured 2026-10-28), against the rule
# that it never sits on a remote node. For each host in $FLEET_HUBS this mints an
# Interact token on .107 (largest TTL the ceiling allows, 7 days by default),
# installs it on the host at $TOKEN_REMOTE_TOKEN (0600 root, temp name + rename)
# through the remote-exec path action 6 uses, writes a TOKEN-ONLY config home there
# ($TOKEN_REMOTE_HOME, one .107 profile with token_file and no secret) and adds
# token_file to the host's own .107 profile (its secret_file line stays until
# action 24; a secret still wins while both are present). Verified on the host:
# sha256 equal to the minted token, mode 600 root, the token_file line, and with
# the token-only config (no secret reachable) `channel list --hub .107` plus a post
# to the scratch topic fleet-token-probe accepted by the hub. Any mismatch FAILED;
# the token and the secret are never printed. The logic is
# scripts/fleet-token-remint.sh, the same code the daily .107 cron
# (fleet-token-remint.crontab, installed here) runs to renew a token with < 3 days
# left; the cron only renews, it never does a first install. Each host's signing
# fingerprint is printed as a `note` line for the fleet view's sender inventory.
# Idempotent: a verified, unchanged, not-yet-due token is skipped.
# Seams (fixtures only): RUNME_TOKEN_REMINT, RUNME_TOKEN_STATE_DIR, RUNME_TOKEN_MINT,
# RUNME_TOKEN_LOCAL_TL, RUNME_TOKEN_REMOTE_{TOKEN,HOME,HUBS,ID,OWNER}, plus
# RUNME_FLEET_HUBS / RUNME_FLEET_REMOTE (action 6) and RUNME_REMOTE_TL (action 23).
# ---------------------------------------------------------------------------
seam TOKEN_REMINT RUNME_TOKEN_REMINT "bash $PROJECT_ROOT/scripts/fleet-token-remint.sh"
seam TOKEN_STATE_DIR RUNME_TOKEN_STATE_DIR "/var/lib/termlink/fleet-tokens"
seam TOKEN_MINT RUNME_TOKEN_MINT "termlink hub token"
seam TOKEN_LOCAL_TL RUNME_TOKEN_LOCAL_TL "termlink"
seam TOKEN_REMOTE_TOKEN RUNME_TOKEN_REMOTE_TOKEN "/root/.termlink/secrets/107-hub.token"
seam TOKEN_REMOTE_HOME RUNME_TOKEN_REMOTE_HOME "/root/.termlink/token-only-home"
seam TOKEN_REMOTE_HUBS RUNME_TOKEN_REMOTE_HUBS "/root/.termlink/hubs.toml"
seam TOKEN_REMOTE_ID RUNME_TOKEN_REMOTE_ID "/root/.termlink"
seam TOKEN_REMOTE_OWNER RUNME_TOKEN_REMOTE_OWNER "root"
seam TOKEN_REMOTE_TL RUNME_REMOTE_TL "termlink"

token_remint() {  # [script args...] -> the script's lines; FLEET_TOKEN_* from the seams above
    FLEET_HOLD_FILE="$FLEET_HOLD_FILE" FLEET_TOKEN_HUBS="$FLEET_HUBS" FLEET_TOKEN_REMOTE="$FLEET_REMOTE" FLEET_TOKEN_MINT="$TOKEN_MINT" \
    FLEET_TOKEN_LOCAL_TL="$TOKEN_LOCAL_TL" FLEET_TOKEN_RUNTIME_DIR="$HUB_RT" FLEET_TOKEN_STATE_DIR="$TOKEN_STATE_DIR" \
    FLEET_TOKEN_REMOTE_TOKEN="$TOKEN_REMOTE_TOKEN" FLEET_TOKEN_REMOTE_HOME="$TOKEN_REMOTE_HOME" \
    FLEET_TOKEN_REMOTE_HUBS="$TOKEN_REMOTE_HUBS" FLEET_TOKEN_REMOTE_ID="$TOKEN_REMOTE_ID" \
    FLEET_TOKEN_REMOTE_TL="$TOKEN_REMOTE_TL" FLEET_TOKEN_REMOTE_OWNER="$TOKEN_REMOTE_OWNER" \
        $TOKEN_REMINT "$@" 2>&1
}

install_fleet_tokens() {
    local out rc args=()
    [ "$DRY_RUN" = "1" ] && args=(--dry-run)
    out="$(token_remint "${args[@]}")"; rc=$?
    printf '%s\n' "$out" | grep -v '^  total ' | grep -v '^$'
    DONE=$((DONE + $(printf '%s\n' "$out" | grep -cE '^  (OK|\[DRY\]) ')))
    SKIPPED=$((SKIPPED + $(printf '%s\n' "$out" | grep -c '^  skip ')))
    FAILED=$((FAILED + $(printf '%s\n' "$out" | grep -c '^  FAILED ')))
    if [ "$rc" = 2 ]; then
        say "  FAILED  scripts/fleet-token-remint.sh could not run (rc 2, tooling)"; FAILED=$((FAILED+1))
    fi
    return 0
}

head2 "22b. Scoped .107 tokens on the fleet hubs ($FLEET_HUBS) + the daily re-mint cron (T-3615 Q3=A)"
RUNME_START_EPOCH="${RUNME_START_EPOCH:-$(date +%s)}"   # action 24 trusts only tokens verified BEFORE this run
install_fleet_tokens
install_crontab fleet-token-remint.crontab "$CRON_DIR/termlink-fleet-token-remint"

# ---------------------------------------------------------------------------
# ACTION 22c — the non-root design user reaches the .107 hub with its own token
# (T-3756, operator ruling A on 2026-11-12: "a")
#
# dimitri-mint-dev (uid 1000) runs the design session but cannot read /var/lib/termlink
# (root-only, it holds hub.secret), so reviews and sidecar messages fail for it. The
# directory stays closed. This mints the user its OWN Interact token on .107 (7-day TTL
# ceiling; never the hub secret) and installs it at
# ~dimitri-mint-dev/.termlink/secrets/107-local.token (owner the user, 600), a token-only
# config home beside it, and token_file on the 127.0.0.1:9100 profile in its hubs.toml
# (added if absent; other profiles and its old secret copy are left exactly as they are).
# Every write and check runs AS the user through runuser, with the script on stdin so
# the token never shows in a process list. Verified as the user with
# /usr/local/bin/termlink: sha256 = the minted token, 600:user, and over TCP a
# `channel list` + a post to fleet-token-probe with the token alone, then
# `channel list` with the user's own config. Any miss is FAILED. The logic is
# `scripts/fleet-token-remint.sh --local-user`; renewal is the daily .107 cron
# (fleet-token-remint.crontab, installed by 22b above): under 3 days left, it re-mints.
# A `note` line names the termlink on the user's own PATH and whether it can use
# token_file (0.11.x cannot: T-3543 added it on 2026-10-23).
# Idempotent: a verified, unchanged, not-yet-due token is skipped.
# Seams (fixtures only): RUNME_LOCALTOK_USER, RUNME_LOCALTOK_HOME, RUNME_LOCALTOK_RUN,
# RUNME_LOCALTOK_TL, RUNME_LOCALTOK_PATHTL, plus the 22b mint/state seams.
# ---------------------------------------------------------------------------
seam LOCALTOK_USER RUNME_LOCALTOK_USER "dimitri-mint-dev"
seam LOCALTOK_HOME RUNME_LOCALTOK_HOME ""
seam LOCALTOK_RUN RUNME_LOCALTOK_RUN ""
seam LOCALTOK_TL RUNME_LOCALTOK_TL "/usr/local/bin/termlink"
# Prints the user's PATH termlink, its version, and TOKEN-FILE-YES/NO (run as the user, login shell).
seam LOCALTOK_PATHTL RUNME_LOCALTOK_PATHTL "runuser -l $LOCALTOK_USER -c 't=\$(command -v termlink) && echo \"\$t\" && \"\$t\" --version </dev/null && { \"\$t\" remote profile add --help </dev/null 2>&1 | grep -c -- --token-file >/dev/null && echo TOKEN-FILE-YES || echo TOKEN-FILE-NO; }'"

install_local_user_token() {
    local out rc args=(--local-user "$LOCALTOK_USER")
    [ "$DRY_RUN" = "1" ] && args+=(--dry-run)
    out="$(FLEET_TOKEN_LOCAL_HOME="$LOCALTOK_HOME" FLEET_TOKEN_LOCAL_RUN="$LOCALTOK_RUN" FLEET_TOKEN_USER_TL="$LOCALTOK_TL" \
        token_remint "${args[@]}")"; rc=$?
    printf '%s\n' "$out" | grep -v '^  total ' | grep -v '^$'
    DONE=$((DONE + $(printf '%s\n' "$out" | grep -cE '^  (OK|\[DRY\]) ')))
    SKIPPED=$((SKIPPED + $(printf '%s\n' "$out" | grep -c '^  skip ')))
    FAILED=$((FAILED + $(printf '%s\n' "$out" | grep -c '^  FAILED ')))
    if [ "$rc" = 2 ]; then
        say "  FAILED  scripts/fleet-token-remint.sh --local-user could not run (rc 2, tooling)"; FAILED=$((FAILED+1))
    fi
    # Which termlink the user's own sessions run: informational, never counted.
    local p tl ver cap
    p="$(bash -c "$LOCALTOK_PATHTL" 2>/dev/null)"
    tl="$(printf '%s\n' "$p" | sed -n 1p)"; ver="$(printf '%s\n' "$p" | grep -oE '[0-9]+\.[0-9]+\.[0-9]+' | head -1)"
    cap="$(printf '%s\n' "$p" | grep -oE 'TOKEN-FILE-(YES|NO)' | tail -1)"
    case "$cap" in
        TOKEN-FILE-YES) say "  note    $LOCALTOK_USER's own PATH runs $tl ${ver:-?}, which reads token_file" ;;
        TOKEN-FILE-NO)  say "  note    $LOCALTOK_USER's own PATH runs $tl ${ver:-?}, which predates token_file (T-3543): bare \`termlink\` there will NOT use the token; $LOCALTOK_TL does. Upgrading the user's copy is your choice (see T-3756 handback)" ;;
        *)              say "  note    could not tell which termlink $LOCALTOK_USER's PATH runs (${tl:-none found})" ;;
    esac
    return 0
}

head2 "22c. $LOCALTOK_USER reaches the .107 hub over TCP with its own Interact token (T-3756, ruling A)"
install_local_user_token

# ---------------------------------------------------------------------------
# ACTION 22d — retire EVERY stale termlink ahead of the current one on the design user's PATH,
# backups kept (T-3758, operator ruling A on 2026-11-12: "A"; widened by T-3762)
#
# 22c's note: the user's PATH ran an old termlink (0.11.931, predates token_file, T-3543), so a
# bare `termlink` in that shell ignores the token 22c installed. T-3758 moved ~/.local/bin's copy
# aside; the 2026-11-13 run then proved a second 0.11.931 in ~/.cargo/bin still won (T-3762).
# So this asks the user's own login PATH: every directory in order, up to the first termlink that
# IS the current build (same sha256 as /usr/local/bin/termlink, or the same version). That copy
# and everything after it are never touched. Each copy ahead of it that is OLDER than the current
# version is MOVED to termlink.bak-<its version> in its own folder (never deleted; mv in one
# directory keeps mode and owner). A newer-but-not-current, unversioned, symlinked or non-regular
# copy is refused (FAILED, reported), as is a differing existing backup. Every check runs before
# the first move: one refusal means nothing is moved.
# Everything runs AS the user (runuser, fresh login shell, script on stdin). Verified on disk: each
# old path is gone and each backup's sha256 and mode:owner:group equal the original. Then, as the
# user in a NEW login shell: `termlink --version` equals /usr/local/bin/termlink's and
# `termlink channel list --hub 127.0.0.1:9100` (22c's token) succeeds. Any miss is FAILED.
# Idempotent: nothing stale ahead and the proof holds -> skip. Undo: rename each backup to termlink.
# Seams (fixtures only): RUNME_STALETL_RUN (command: <user> <home>, script on stdin),
# RUNME_STALETL_HOME, RUNME_STALETL_CUR; the user is 22c's RUNME_LOCALTOK_USER.
# ---------------------------------------------------------------------------
seam STALETL_RUN RUNME_STALETL_RUN ""
seam STALETL_HOME RUNME_STALETL_HOME ""
seam STALETL_CUR RUNME_STALETL_CUR "/usr/local/bin/termlink"

staletl_as_user() {  # <user> <home>, script on stdin
    if [ -n "$STALETL_RUN" ]; then $STALETL_RUN "$1" "$2"; return; fi
    runuser -l "$1" -c 'exec bash -s'
}
staletl_get() { printf '%s\n' "$1" | sed -n "s/^$2=//p" | tail -1; }
# The probe, run as the user: f <path> <key> describes one entry; then every termlink on the
# user's PATH in order (deduplicated by resolved directory) with the backup its version would get,
# the termlink.bak-* files already kept, and finally the entries named in chk=() (post-move check).
# shellcheck disable=SC2016
STALETL_PROBE='f() { fv=""
  if [ -L "$1" ] || [ -f "$1" ]; then
    if [ -L "$1" ]; then echo "$2=link"; else echo "$2=file"; fi
    if [ -f "$1" ]; then echo "${2}_stat=$(stat -c %a:%U:%G -- "$1")"; echo "${2}_sha=$(sha256sum < "$1" | cut -d" " -f1)"
      fv="$("$1" --version </dev/null 2>/dev/null | grep -oE "[0-9]+\.[0-9]+\.[0-9]+" | head -1)"; fi
    echo "${2}_ver=$fv"
  elif [ -e "$1" ]; then echo "$2=other"; else echo "$2=absent"; fi; }
i=0; seen=":"; IFS=: read -r -a dirs <<< "$PATH"
for d in "${dirs[@]}"; do
  [ -n "$d" ] || continue
  r="$(readlink -f -- "$d" 2>/dev/null)"; [ -n "$r" ] || r="$d"
  case "$seen" in *":$r:"*) continue ;; esac; seen="$seen$r:"
  for k in "$d"/termlink.bak-*; do [ -f "$k" ] && echo "kept=$k"; done
  c="$d/termlink"; { [ -e "$c" ] || [ -L "$c" ]; } || continue
  i=$((i+1)); echo "c${i}_path=$c"; f "$c" "c$i"
  if [ -n "$fv" ]; then echo "c${i}_bak=$c.bak-$fv"; f "$c.bak-$fv" "b$i"; fi
done
echo "n=$i"
j=0; for x in "${chk[@]}"; do j=$((j+1)); f "$x" "x$j"; done
echo END'

retire_stale_user_termlink() {
    local u="$LOCALTOK_USER" h="$STALETL_HOME" p cur_ver cur_sha
    [ -n "$h" ] || h="$(getent passwd "$u" | cut -d: -f6)"
    if [ -z "$h" ]; then say "  FAILED  $u: no such user on this host (no home directory)"; FAILED=$((FAILED+1)); return; fi
    cur_ver="$("$STALETL_CUR" --version </dev/null 2>/dev/null | grep -oE '[0-9]+\.[0-9]+\.[0-9]+' | head -1)"
    cur_sha="$(sha256sum < "$STALETL_CUR" 2>/dev/null | cut -d' ' -f1)"
    if [ -z "$cur_ver" ] || [ -z "$cur_sha" ]; then say "  FAILED  $STALETL_CUR gave no version or could not be read; nothing changed"; FAILED=$((FAILED+1)); return; fi
    p="$(printf 'chk=()\n%s\n' "$STALETL_PROBE" | staletl_as_user "$u" "$h" 2>/dev/null)"
    if ! printf '%s\n' "$p" | grep_all -x END; then
        say "  FAILED  $u: no answer over runuser as $u; nothing changed"; FAILED=$((FAILED+1)); return
    fi
    # Plan: walk the PATH copies in order, stop at the current build; collect moves and refusals.
    local n i c k v s bk bs newest
    local -a src=() dst=() stt=() sha=() ver=() flg=() refuse=()
    n="$(staletl_get "$p" n)"; n="${n:-0}"
    for ((i = 1; i <= n; i++)); do
        c="$(staletl_get "$p" "c${i}_path")"; k="$(staletl_get "$p" "c$i")"
        v="$(staletl_get "$p" "c${i}_ver")"; s="$(staletl_get "$p" "c${i}_sha")"
        if [ "$s" = "$cur_sha" ] || [ "$v" = "$cur_ver" ]; then break; fi   # IS the current build: never touched
        newest="$(printf '%s\n%s\n' "$cur_ver" "${v:-0}" | sort -V | tail -1)"
        if [ "$k" != file ]; then
            refuse+=("$c is a ${k:-unreadable entry} (version ${v:-unknown}), not a regular file; left untouched")
        elif [ -z "$v" ]; then
            refuse+=("$c gave no version; left untouched")
        elif [ "$newest" = "$v" ]; then
            refuse+=("$c is version $v, newer than the current $cur_ver but not it (not covered by the ruling); left untouched")
        else
            bk="$(staletl_get "$p" "b$i")"; bs="$(staletl_get "$p" "b${i}_sha")"
            if [ "$bk" != absent ] && { [ "$bk" != file ] || [ "$bs" != "$s" ]; }; then
                refuse+=("$c.bak-$v already exists with different content; refusing to overwrite it, $c left in place")
            else
                src+=("$c"); dst+=("$c.bak-$v"); stt+=("$(staletl_get "$p" "c${i}_stat")"); sha+=("$s"); ver+=("$v")
                if [ "$bk" = file ]; then flg+=(-f); else flg+=(-n); fi   # only an identical backup may be replaced
            fi
        fi
    done
    if [ "${#refuse[@]}" -gt 0 ]; then
        local m; for m in "${refuse[@]}"; do say "  FAILED  $m"; FAILED=$((FAILED+1)); done
        say "  note    nothing was moved (every copy ahead of the current $cur_ver on $u's PATH is checked before the first move)"
        return
    fi
    local moved=0 undo="" done_txt=""
    if [ "${#src[@]}" -gt 0 ]; then
        if [ "$DRY_RUN" = "1" ]; then
            for i in "${!src[@]}"; do say "  [DRY]   would move ${src[$i]} (${ver[$i]}, ${stt[$i]}) to ${dst[$i]} as $u"; done
            say "  [DRY]   then verify $u's PATH runs the current $cur_ver and the 127.0.0.1:9100 round trip"
            DONE=$((DONE+1)); return
        fi
        local script="" chk=""
        for i in "${!src[@]}"; do
            script+="mv ${flg[$i]} -- $(printf '%q' "${src[$i]}") $(printf '%q' "${dst[$i]}")"$'\n'
            chk+=" $(printf '%q' "${src[$i]}") $(printf '%q' "${dst[$i]}")"
            undo+="${undo:+; }rename ${dst[$i]} back to termlink"
            done_txt+="${done_txt:+, }moved ${src[$i]} to ${dst[$i]} (${stt[$i]}, same sha256)"
        done
        undo=" (moved; undo: $undo)"
        printf '%s' "$script" | staletl_as_user "$u" "$h" >/dev/null 2>&1
        p="$(printf 'chk=(%s)\n%s\n' "$chk" "$STALETL_PROBE" | staletl_as_user "$u" "$h" 2>/dev/null)"
        if ! printf '%s\n' "$p" | grep_all -x END; then
            say "  FAILED  $u: no answer over runuser after the move; cannot verify it on disk$undo"; FAILED=$((FAILED+1)); return
        fi
        for i in "${!src[@]}"; do
            local a=$((2 * i + 1)) b=$((2 * i + 2))
            if [ "$(staletl_get "$p" "x$a")" != absent ] || [ "$(staletl_get "$p" "x$b")" != file ] \
               || [ "$(staletl_get "$p" "x${b}_sha")" != "${sha[$i]}" ] || [ "$(staletl_get "$p" "x${b}_stat")" != "${stt[$i]}" ]; then
                say "  FAILED  the move of ${src[$i]} to ${dst[$i]} did not verify on disk (old=$(staletl_get "$p" "x$a"), backup=$(staletl_get "$p" "x$b") $(staletl_get "$p" "x${b}_stat"), want ${stt[$i]} and the same sha256)$undo"
                FAILED=$((FAILED+1)); return
            fi
        done
        moved=1
    fi
    # Proof, as the user in a NEW login shell: the bare `termlink` is the current one and authenticates.
    local r r_path r_ver r_rc
    # shellcheck disable=SC2016
    r="$(printf '%s\n' 'echo "resolved=$(command -v termlink)"
echo "resolved_ver=$(termlink --version </dev/null 2>/dev/null | grep -oE "[0-9]+\.[0-9]+\.[0-9]+" | head -1)"
termlink channel list --hub 127.0.0.1:9100 </dev/null >/dev/null 2>&1; echo "list_rc=$?"; echo END' | staletl_as_user "$u" "$h" 2>/dev/null)"
    r_path="$(staletl_get "$r" resolved)"; r_ver="$(staletl_get "$r" resolved_ver)"; r_rc="$(staletl_get "$r" list_rc)"
    if ! printf '%s\n' "$r" | grep_all -x END; then
        say "  FAILED  $u: no answer over runuser for the proof$undo"; FAILED=$((FAILED+1)); return
    fi
    if [ -z "$r_path" ] || [ "$r_ver" != "$cur_ver" ]; then
        say "  FAILED  $u's PATH still resolves termlink to ${r_path:-nothing} ${r_ver:-?}, not the current $cur_ver ($STALETL_CUR)$undo"
        FAILED=$((FAILED+1)); return
    fi
    if [ "$r_rc" != 0 ]; then
        say "  FAILED  $u's termlink is the current $cur_ver ($r_path), but 'termlink channel list --hub 127.0.0.1:9100' as $u failed (rc ${r_rc:-?}); is 22c's token installed?$undo"
        FAILED=$((FAILED+1)); return
    fi
    if [ "$moved" = 1 ]; then
        say "  OK      $done_txt; $u's PATH runs $r_path $cur_ver and 'channel list --hub 127.0.0.1:9100' works as $u"
        DONE=$((DONE+1))
    else
        local kept; kept="$(printf '%s\n' "$p" | sed -n 's/^kept=//p' | paste -sd, - | sed 's/,/, /g')"
        say "  skip    no stale termlink ahead of the current one on $u's PATH (backups kept: ${kept:-none}); $u's PATH runs $r_path $cur_ver and 'channel list --hub 127.0.0.1:9100' works as $u"
        SKIPPED=$((SKIPPED+1))
    fi
}

head2 "22d. $LOCALTOK_USER's shell runs the current termlink: every stale copy ahead of it on PATH moved aside, backups kept (T-3758 ruling A, T-3762)"
retire_stale_user_termlink

# ---------------------------------------------------------------------------
# ACTION 22e — the non-root design user's HUB LINK, so its sessions and dispatched
# workers register on the .107 hub over TCP (T-3781; operator ruling A on T-3759,
# 2026-11-13: "A + D"; expiry ruling A on T-3781, 2026-11-13: 7 days, renewed weekly)
#
# Mints a registration-claim token (principal dimitri-mint-dev, prefix "dimitri-mint-dev-",
# observe scope + claim: it may register only its own prefixed names; never the hub secret)
# and installs ~dimitri-mint-dev/.termlink/hub-register.token and hub-register.addr
# (127.0.0.1:9100), both 600 owned by the user, written AS the user through runuser with
# the token on stdin. Verified as the user: a plain `termlink register` with no hub flags
# must come up on the hub with owner dimitri-mint-dev. Any miss is FAILED. The logic is
# `scripts/hub-link-provision.sh`; renewal is the daily cron line in
# fleet-token-remint.crontab (installed by 22b): under 3 days left, it re-mints.
# Idempotent: a verified, unchanged, not-yet-due link is skipped.
# Seams (fixtures only): RUNME_HUBLINK_USER, RUNME_HUBLINK_HOME, RUNME_HUBLINK_RUN,
# RUNME_HUBLINK_MINT, RUNME_HUBLINK_STATE_DIR, RUNME_HUBLINK_TL.
# ---------------------------------------------------------------------------
seam HUBLINK_USER RUNME_HUBLINK_USER "dimitri-mint-dev"
seam HUBLINK_HOME RUNME_HUBLINK_HOME ""
seam HUBLINK_RUN RUNME_HUBLINK_RUN ""
seam HUBLINK_MINT RUNME_HUBLINK_MINT "termlink hub token"
seam HUBLINK_STATE_DIR RUNME_HUBLINK_STATE_DIR "/var/lib/termlink/hub-links"
seam HUBLINK_TL RUNME_HUBLINK_TL "/usr/local/bin/termlink"

install_hub_link() {
    local out rc args=(--user "$HUBLINK_USER")
    [ "$DRY_RUN" = "1" ] && args+=(--dry-run)
    out="$(HUBLINK_HOME="$HUBLINK_HOME" HUBLINK_RUN="$HUBLINK_RUN" HUBLINK_MINT="$HUBLINK_MINT" \
        HUBLINK_RUNTIME_DIR="$HUB_RT" HUBLINK_STATE_DIR="$HUBLINK_STATE_DIR" HUBLINK_TL="$HUBLINK_TL" \
        bash "$PROJECT_ROOT/scripts/hub-link-provision.sh" "${args[@]}")"; rc=$?
    printf '%s\n' "$out" | grep -v '^$'
    DONE=$((DONE + $(printf '%s\n' "$out" | grep -cE '^  (OK|\[DRY\]) ')))
    SKIPPED=$((SKIPPED + $(printf '%s\n' "$out" | grep -c '^  skip ')))
    FAILED=$((FAILED + $(printf '%s\n' "$out" | grep -c '^  FAILED ')))
    if [ "$rc" = 2 ]; then
        say "  FAILED  scripts/hub-link-provision.sh could not run (rc 2, tooling)"; FAILED=$((FAILED+1))
    fi
    return 0
}

head2 "22e. $HUBLINK_USER's hub link: its sessions and workers register on the .107 hub over TCP (T-3781, ruling A)"
install_hub_link

# ---------------------------------------------------------------------------
# ACTION 22f — restart AEF's trial meter, but only when a restart was requested (T-3789 test;
# operator ruling A on 2026-11-14: "a" — the meter restarts of the test go through runme)
#
# The AEF adapter trial (T-5054) runs its meter as our unit termlink-sidecar@999-Agentic-Engineering-
# Framework--aef-meter.service. Proving T-3787/T-3789 needs restarts at chosen moments, so this
# action restarts it ONLY when the agent filed a request file (one line: why); with no request it
# skips. Verified after the restart: unit active, a new main pid, and its executable not marked
# "(deleted)": it runs the installed binary at ~/.local/bin/termlink (same inode, `-ef`, as 4b checks). On success the request is removed and one line is
# appended to the restart log; on failure the request stays (a re-run tries again) and it is FAILED.
# Seams (fixtures only): RUNME_AEFM_UNIT, RUNME_AEFM_REQUEST, RUNME_AEFM_LOG, RUNME_AEFM_BIN (plus 4b's
# RUNME_W1_SYSTEMCTL and RUNME_W1_PROC).
# ---------------------------------------------------------------------------
seam AEFM_UNIT RUNME_AEFM_UNIT "termlink-sidecar@999-Agentic-Engineering-Framework--aef-meter.service"
seam AEFM_REQUEST RUNME_AEFM_REQUEST "$PROJECT_ROOT/.context/working/aef-meter-restart.request"
seam AEFM_LOG RUNME_AEFM_LOG "$PROJECT_ROOT/.context/working/aef-meter-restarts.log"
seam AEFM_BIN RUNME_AEFM_BIN "${HOME:-/root}/.local/bin/termlink"
restart_aef_meter_on_request() {
    local why old pid i exe
    if [ ! -s "$AEFM_REQUEST" ]; then
        say "  skip    no restart of $AEFM_UNIT requested (request file $AEFM_REQUEST absent)"; SKIPPED=$((SKIPPED+1)); return 0
    fi
    why="$(head -1 "$AEFM_REQUEST" | cut -c1-200)"
    old="$($W1_SYSTEMCTL show -p MainPID --value "$AEFM_UNIT" 2>/dev/null)"
    if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would restart $AEFM_UNIT (pid ${old:-none}; requested: $why)"; DONE=$((DONE+1)); return 0; fi
    if ! $W1_SYSTEMCTL restart "$AEFM_UNIT"; then
        say "  FAILED  systemctl restart $AEFM_UNIT; the request stays"; FAILED=$((FAILED+1)); return 0
    fi
    pid=""
    for i in 1 2 3 4 5 6 7 8 9 10; do
        pid="$($W1_SYSTEMCTL show -p MainPID --value "$AEFM_UNIT" 2>/dev/null)"
        [ -n "$pid" ] && [ "$pid" != "0" ] && [ "$pid" != "$old" ] && break
        [ "${RUNME_FIXTURE:-0}" = "1" ] || sleep 1
    done
    exe="$(readlink "$W1_PROC/$pid/exe" 2>/dev/null)"
    if [ "$($W1_SYSTEMCTL is-active "$AEFM_UNIT" 2>/dev/null)" != "active" ] || [ -z "$pid" ] || [ "$pid" = "0" ] \
       || [ "$pid" = "$old" ] || ! [ "$W1_PROC/$pid/exe" -ef "$AEFM_BIN" ]; then
        say "  FAILED  $AEFM_UNIT after restart: not active, same pid, or not on the installed binary (pid ${pid:-none}, exe ${exe:-?}); the request stays"
        FAILED=$((FAILED+1)); return 0
    fi
    printf '%s restarted %s pid %s -> %s exe %s requested: %s\n' "$(date -u +%FT%TZ)" "$AEFM_UNIT" "${old:-none}" "$pid" "$exe" "$why" >> "$AEFM_LOG"
    rm -f "$AEFM_REQUEST"
    say "  OK      $AEFM_UNIT restarted and verified: active, pid ${old:-none} -> $pid, runs $exe; request done ($why)"; DONE=$((DONE+1))
}

head2 "22f. Restart AEF's trial meter when requested (T-3789 test, ruling A)"
restart_aef_meter_on_request

# ---------------------------------------------------------------------------
# ACTION 23 — the daily telemetry rollup on the fleet hubs (T-3615)
#
# Only .107 reported to telemetry:daily, so the fleet view saw one host. This
# installs scripts/telemetry-rollup.sh on the hubs action 6 manages ($FLEET_HUBS,
# through the same remote-exec path) under /var/lib/termlink-telemetry, plus
# /etc/cron.d/termlink-telemetry-rollup running it daily with --catch-up 7. It
# posts to telemetry:daily on THIS hub (TELEMETRY_HUB=192.168.10.107:9100), where
# scripts/telemetry-fleet-view.sh reads, labelled with the hub's profile name.
# node1 is out of scope (ring20 installs it there).
#
# Preconditions, checked on the remote before anything is written (each one a
# FAILED line naming it, never a silent skip): python3 and termlink on the cron
# PATH, and a credential for .107: `termlink channel list --hub <.107>` must
# authenticate, i.e. the host's ~/.termlink/hubs.toml needs a profile at that
# address with a secret_file/secret/token_file. If that is missing it is an
# operator question (which credential .107 hands that host), not something this
# script invents.
# Idempotent: script and cron file both identical (sha256) -> skip. Verified after
# install: both sha256 sums match AND a --dry-run of the installed rollup exits 0
# on the remote. Writes go to a temp name and are renamed (cron ignores dotted names).
#
# The credential (T-3615 review Q3) was ruled on 2026-10-28: A, the scoped Interact
# token of action 22b, never .107's full secret. So the rollup's termlink is a small
# wrapper ($REMOTE_ROLLUP_ROOT/bin/termlink-107-token, installed and sha-checked with
# the script and cron file) that runs every --hub call with the TOKEN-ONLY config
# home of action 22b (HOME=$TOKEN_REMOTE_HOME, real identity dir): a secret still
# sitting in the host's own hubs.toml is never what the rollup posts with. The
# precondition probes that same path; no verified token there = FAILED naming
# action 22b. Setting ROLLUP_CREDENTIAL_DECISION to "" puts the action back on HELD.
# Seams (fixtures only): RUNME_FLEET_HUBS, RUNME_FLEET_REMOTE (shared with action 6),
# RUNME_ROLLUP_SRC, RUNME_REMOTE_ROLLUP_ROOT, RUNME_REMOTE_ROLLUP_CRON, RUNME_REMOTE_TL,
# RUNME_ROLLUP_CREDENTIAL_DECISION (set but empty = HELD), RUNME_TOKEN_REMOTE_* (22b).
# ---------------------------------------------------------------------------
seam ROLLUP_CREDENTIAL_DECISION RUNME_ROLLUP_CREDENTIAL_DECISION "Q3=A, 2026-10-28 (T-3615 Decisions): scoped Interact token, action 22b"
seam ROLLUP_SRC RUNME_ROLLUP_SRC "$PROJECT_ROOT/scripts/telemetry-rollup.sh"
seam REMOTE_ROLLUP_ROOT RUNME_REMOTE_ROLLUP_ROOT "/var/lib/termlink-telemetry"
seam REMOTE_ROLLUP_CRON RUNME_REMOTE_ROLLUP_CRON "/etc/cron.d/termlink-telemetry-rollup"
seam REMOTE_TL RUNME_REMOTE_TL "termlink"
TELEMETRY_COLLECTOR="192.168.10.107:9100"
REMOTE_ROLLUP_WRAPPER="$REMOTE_ROLLUP_ROOT/bin/termlink-107-token"
REMOTE_PATH="/root/.cargo/bin:/usr/local/bin:/usr/bin:/bin"

fleet_rollup_cron() {  # <hub> -> the cron file for that hub
    cat <<EOF
# T-3615 — daily telemetry rollup for $1, installed by /opt/termlink/runme.sh action 23 (from .107).
# Rolls up yesterday's local telemetry (counts only) and posts it to telemetry:daily on .107.
SHELL=/bin/bash
TERMLINK_WORKER_CLASS=background
PATH=$REMOTE_PATH
TELEMETRY_HUB=$TELEMETRY_COLLECTOR
TELEMETRY_HOST=$1
TELEMETRY_TERMLINK=$REMOTE_ROLLUP_WRAPPER
30 2 * * * root cd $REMOTE_ROLLUP_ROOT && bash scripts/telemetry-rollup.sh --catch-up 7 >> .context/working/.telemetry-rollup.log 2>> .context/working/.telemetry-rollup.log.stderr
EOF
}

fleet_rollup_wrapper() {  # the rollup's termlink on the host: --hub calls use the token-only config
    cat <<EOF
#!/bin/sh
# T-3615 — the telemetry rollup's termlink, installed by /opt/termlink/runme.sh action 23 (from .107).
# A call to a remote hub (--hub) runs with the token-only config home of action 22b, so the rollup
# posts to .107 with the scoped Interact token, never with a hub secret. Other calls are unchanged.
case " \$* " in *" --hub "*)
    exec env -u TERMLINK_AGENT_ID -u TERMLINK_IDENTITY_FILE HOME=$TOKEN_REMOTE_HOME TERMLINK_IDENTITY_DIR=$TOKEN_REMOTE_ID $REMOTE_TL "\$@" ;;
esac
exec $REMOTE_TL "\$@"
EOF
}

install_fleet_rollup() {
    local hub want_s want_c want_w probe got_s got_c got_w b64s b64c b64w out
    if [ -z "$ROLLUP_CREDENTIAL_DECISION" ]; then
        say "  HELD    no credential decision recorded (T-3615 Q3; ROLLUP_CREDENTIAL_DECISION is empty): nothing installed on $FLEET_HUBS, nothing probed"
        HELD=$((HELD+1)); return
    fi
    if [ ! -r "$ROLLUP_SRC" ]; then
        say "  FAILED  source missing: $ROLLUP_SRC"; FAILED=$((FAILED+1)); return
    fi
    want_s="$(sha256sum < "$ROLLUP_SRC" | cut -d' ' -f1)"
    want_w="$(fleet_rollup_wrapper | sha256sum | cut -d' ' -f1)"
    for hub in $FLEET_HUBS; do
        want_c="$(fleet_rollup_cron "$hub" | sha256sum | cut -d' ' -f1)"
        # Read-only probe; every answer is one tagged line (RUNME-ROLLUP marks our commands).
        probe="$(fleet_remote "$hub" "echo RUNME-ROLLUP-PROBE; export PATH=$REMOTE_PATH; \
s=\$(sha256sum < $REMOTE_ROLLUP_ROOT/scripts/telemetry-rollup.sh 2>/dev/null | cut -d' ' -f1); echo \"SCRIPT=\$s\"; \
c=\$(sha256sum < $REMOTE_ROLLUP_CRON 2>/dev/null | cut -d' ' -f1); echo \"CRON=\$c\"; \
w=\$(sha256sum < $REMOTE_ROLLUP_WRAPPER 2>/dev/null | cut -d' ' -f1); echo \"WRAP=\$w\"; \
command -v python3 >/dev/null && echo HAVE-PY; command -v $REMOTE_TL >/dev/null && echo HAVE-TL; \
env -u TERMLINK_AGENT_ID -u TERMLINK_IDENTITY_FILE HOME=$TOKEN_REMOTE_HOME TERMLINK_IDENTITY_DIR=$TOKEN_REMOTE_ID \
timeout 30 $REMOTE_TL channel list --hub $TELEMETRY_COLLECTOR </dev/null >/dev/null 2>&1 && echo HAVE-AUTH" 2>/dev/null | tr -d '\r')"
        case "$probe" in *RUNME-ROLLUP-PROBE*) : ;; *)
            say "  FAILED  $hub: no answer over remote exec (no session, or the hub is down) — nothing written"; FAILED=$((FAILED+1)); continue ;; esac
        got_s="$(printf '%s\n' "$probe" | sed -n 's/^SCRIPT=//p' | tail -1)"
        got_c="$(printf '%s\n' "$probe" | sed -n 's/^CRON=//p' | tail -1)"
        got_w="$(printf '%s\n' "$probe" | sed -n 's/^WRAP=//p' | tail -1)"
        if [ "$got_s" = "$want_s" ] && [ "$got_c" = "$want_c" ] && [ "$got_w" = "$want_w" ]; then
            say "  skip    $hub already runs the current rollup daily (script, cron file and token wrapper identical)"; SKIPPED=$((SKIPPED+1)); continue
        fi
        if ! printf '%s\n' "$probe" | grep_all -x HAVE-PY || ! printf '%s\n' "$probe" | grep_all -x HAVE-TL; then
            say "  FAILED  $hub lacks python3 or termlink on $REMOTE_PATH — the rollup needs both; nothing written"; FAILED=$((FAILED+1)); continue
        fi
        if ! printf '%s\n' "$probe" | grep_all -x HAVE-AUTH && [ "$DRY_RUN" = "1" ]; then
            # A dry run installs no token (22b only says it would), so its absence here is expected.
            say "  [DRY]   would install the rollup on $hub once action 22b's token is in place there (none verified yet)"; DONE=$((DONE+1)); continue
        fi
        if ! printf '%s\n' "$probe" | grep_all -x HAVE-AUTH; then
            say "  FAILED  $hub cannot authenticate to .107 ($TELEMETRY_COLLECTOR) with the token-only config ($TOKEN_REMOTE_HOME):"
            say "          no verified scoped token there yet; action 22b installs it (see its line above). Nothing written."
            FAILED=$((FAILED+1)); continue
        fi
        if [ "$DRY_RUN" = "1" ]; then
            say "  [DRY]   would install the rollup on $hub ($REMOTE_ROLLUP_ROOT + $REMOTE_ROLLUP_CRON, daily 02:30, posts to $TELEMETRY_COLLECTOR)"; DONE=$((DONE+1)); continue
        fi
        b64s="$(base64 -w0 < "$ROLLUP_SRC")"; b64c="$(fleet_rollup_cron "$hub" | base64 -w0)"; b64w="$(fleet_rollup_wrapper | base64 -w0)"
        out="$(fleet_remote "$hub" "echo RUNME-ROLLUP-INSTALL; set -e; mkdir -p $REMOTE_ROLLUP_ROOT/scripts $REMOTE_ROLLUP_ROOT/bin $REMOTE_ROLLUP_ROOT/.context/working; \
echo $b64w | base64 -d > $REMOTE_ROLLUP_WRAPPER.new; chmod 755 $REMOTE_ROLLUP_WRAPPER.new; mv $REMOTE_ROLLUP_WRAPPER.new $REMOTE_ROLLUP_WRAPPER; \
echo $b64s | base64 -d > $REMOTE_ROLLUP_ROOT/scripts/.telemetry-rollup.sh.new; mv $REMOTE_ROLLUP_ROOT/scripts/.telemetry-rollup.sh.new $REMOTE_ROLLUP_ROOT/scripts/telemetry-rollup.sh; \
echo $b64c | base64 -d > $REMOTE_ROLLUP_CRON.new; chmod 644 $REMOTE_ROLLUP_CRON.new; mv $REMOTE_ROLLUP_CRON.new $REMOTE_ROLLUP_CRON; \
s=\$(sha256sum < $REMOTE_ROLLUP_ROOT/scripts/telemetry-rollup.sh | cut -d' ' -f1); c=\$(sha256sum < $REMOTE_ROLLUP_CRON | cut -d' ' -f1); w=\$(sha256sum < $REMOTE_ROLLUP_WRAPPER | cut -d' ' -f1); \
export PATH=$REMOTE_PATH; cd $REMOTE_ROLLUP_ROOT && TELEMETRY_TERMLINK=$REMOTE_TL TELEMETRY_HOST=$hub bash scripts/telemetry-rollup.sh --dry-run --json >/dev/null 2>&1 && echo DRYRUN-OK; \
echo \"SCRIPT=\$s\"; echo \"CRON=\$c\"; echo \"WRAP=\$w\"" 2>&1 | tr -d '\r')"
        got_s="$(printf '%s\n' "$out" | sed -n 's/^SCRIPT=//p' | tail -1)"
        got_c="$(printf '%s\n' "$out" | sed -n 's/^CRON=//p' | tail -1)"
        got_w="$(printf '%s\n' "$out" | sed -n 's/^WRAP=//p' | tail -1)"
        if [ "$got_s" = "$want_s" ] && [ "$got_c" = "$want_c" ] && [ "$got_w" = "$want_w" ] && printf '%s\n' "$out" | grep_all -x DRYRUN-OK; then
            say "  OK      $hub: rollup installed and verified (sha256 of script, cron file and token wrapper match; a dry run of it exits 0 there)"; DONE=$((DONE+1))
        else
            say "  FAILED  $hub after install: script ${got_s:-missing}, cron ${got_c:-missing}, wrapper ${got_w:-missing}, dry run $(printf '%s\n' "$out" | grep_all -x DRYRUN-OK && echo ok || echo failed) (want $want_s / $want_c / $want_w / ok)"
            FAILED=$((FAILED+1))
        fi
    done
}

head2 "23. Daily telemetry rollup on the fleet hubs ($FLEET_HUBS), posting to .107 (T-3615)"
install_fleet_rollup

# ---------------------------------------------------------------------------
# ACTION 24 — remove .107's FULL secret from a fleet host, one host at a time
# (T-3615, operator ruling Q3 = A: "removed from those hosts only after each
# host's token path is proven")
#
# Per host, and only when ALL of these hold:
#   (a) the host's decision below is recorded (empty = HELD). ring20-management and
#       ring20-dashboard were told the change comes after THEY confirm; greenfield's
#       designer-107.hex IS .107's secret (2026-10-28 re-check: the earlier "differs" was
#       a trailing newline only); operator ruling B (2026-10-28): remove it after the first
#       automatic re-mint. A decision starting "after-remint" also needs mints >= 2 in the
#       22b state (fleet-token-remint.sh counts verified installs; 1 = the first install);
#   (b) action 22b's state on record shows the token path verified on an EARLIER run
#       (verified_at before this run started) and the token not expired;
#   (c) the host's .107 profile carries token_file = the installed token, there is
#       exactly one profile at .107, its secret is a secret_file (an inline `secret`
#       is refused: remove it by hand), and no other profile, cron.d file, systemd
#       unit or sidecar settings file on the host names that secret file.
# It then backs up hubs.toml, removes the profile's secret_file line, and MOVES the
# secret file to <file>.t3615-retired (0600, not deleted). Verified on the host with
# the host's REAL config: no secret left in the profile, the backup in place and the
# original gone, `channel list --hub .107` authenticates and a post to
# fleet-token-probe is accepted (mail and telemetry use the same CLI path). If that
# verification fails, hubs.toml and the secret file are put back and it is FAILED.
# Idempotent: no secret line and the retired file present -> re-verified, skip.
# Rollback by hand (on the host): mv <file>.t3615-retired <file>; cp hubs.toml.t3615-pre-removal hubs.toml.
# Seams (fixtures only): RUNME_SECRET_REMOVAL_DECISION_<hub with - as _> (overrides the
# recorded value), RUNME_SECRET_REMOVAL_HUBS (default $FLEET_HUBS), RUNME_SECRET_REF_DIRS (dirs
# searched ON THE HOST for other users of the secret file), plus the 22b seams.
# ---------------------------------------------------------------------------
SECRET_REMOVAL_HUBS="${RUNME_SECRET_REMOVAL_HUBS-$FLEET_HUBS}"
seam SECRET_REF_DIRS RUNME_SECRET_REF_DIRS "/etc/cron.d /etc/systemd/system /etc/termlink-sidecar"
secret_removal_decision() {  # <hub> -> the recorded decision; empty = HELD
    local v="RUNME_SECRET_REMOVAL_DECISION_${1//-/_}"
    if [ -n "${!v+x}" ]; then printf '%s' "${!v}"; return; fi
    case "$1" in
        ring20-management) printf '%s' "" ;;   # waits for ring20-management's confirmation
        ring20-dashboard)  printf '%s' "" ;;   # waits for ring20-dashboard's confirmation
        greenfield)        printf '%s' "after-remint: operator ruling B, 2026-10-28" ;;
    esac
}

remove_fleet_secret() {
    local hub dec st_ver st_exp now probe out sf shared refs edit
    now="$(date +%s)"
    [ -n "$SECRET_REMOVAL_HUBS" ] || say "  note    no fleet host in scope for this action"
    for hub in $SECRET_REMOVAL_HUBS; do
        dec="$(secret_removal_decision "$hub")"
        if [ -z "$dec" ]; then
            say "  HELD    $hub: no removal decision recorded (waits for the host's confirmation); its secret stays"; HELD=$((HELD+1)); continue
        fi
        st_ver="$(sed -n 's/^verified_at=//p' "$TOKEN_STATE_DIR/$hub.state" 2>/dev/null | tail -1)"
        st_exp="$(sed -n 's/^expires_at=//p' "$TOKEN_STATE_DIR/$hub.state" 2>/dev/null | tail -1)"
        if [ -z "$st_ver" ] || [ "$st_ver" -ge "$RUNME_START_EPOCH" ] || [ "${st_exp:-0}" -le "$now" ]; then
            say "  HELD    $hub: decided ($dec), but its token path was not verified on an earlier run (action 22b); re-run after it has"; HELD=$((HELD+1)); continue
        fi
        local st_mints; st_mints="$(sed -n 's/^mints=//p' "$TOKEN_STATE_DIR/$hub.state" 2>/dev/null | tail -1)"
        if [ "${dec#after-remint}" != "$dec" ] && [ "${st_mints:-1}" -lt 2 ]; then
            say "  HELD    $hub: decided ($dec), waits for the first automatic re-mint to verify (verified mints on record: ${st_mints:-1}); its secret stays"; HELD=$((HELD+1)); continue
        fi
        probe="$(fleet_remote "$hub" "echo RUNME-SECRET-PROBE; export PATH=$REMOTE_PATH; \
p=\$(python3 -c \"\$(echo $(printf '%s' "$SECRET_EDITOR_PY" | base64 -w0) | base64 -d)\" probe $TOKEN_REMOTE_HUBS $TELEMETRY_COLLECTOR </dev/null); \
echo \"\$p\"; f=\$(echo \"\$p\" | sed -n 's/^SECRET_FILE=//p'); \
[ -n \"\$f\" ] && [ -e \"\$f\" ] && echo SECRET-PRESENT; [ -n \"\$f\" ] && [ -e \"\$f.t3615-retired\" ] && echo RETIRED-PRESENT; \
[ -n \"\$f\" ] && echo \"REFS=\$(grep -rlF -- \"\$f\" $SECRET_REF_DIRS 2>/dev/null | tr '\n' ' ')\"" 2>/dev/null | tr -d '\r')"
        case "$probe" in *RUNME-SECRET-PROBE*) : ;; *)
            say "  FAILED  $hub: no answer over remote exec; nothing changed"; FAILED=$((FAILED+1)); continue ;; esac
        sf="$(printf '%s\n' "$probe" | sed -n 's/^SECRET_FILE=//p' | tail -1)"
        shared="$(printf '%s\n' "$probe" | sed -n 's/^SECRET_SHARED=//p' | tail -1)"
        refs="$(printf '%s\n' "$probe" | sed -n 's/^REFS=//p' | tail -1 | sed 's/ *$//')"
        if [ "$(printf '%s\n' "$probe" | sed -n 's/^PROFILES=//p' | tail -1)" != 1 ]; then
            say "  FAILED  $hub: not exactly one profile at $TELEMETRY_COLLECTOR in $TOKEN_REMOTE_HUBS; nothing changed"; FAILED=$((FAILED+1)); continue
        fi
        if [ "$(printf '%s\n' "$probe" | sed -n 's/^TOKEN_FILE=//p' | tail -1)" != "$TOKEN_REMOTE_TOKEN" ]; then
            say "  FAILED  $hub: its .107 profile has no token_file = $TOKEN_REMOTE_TOKEN (action 22b first); nothing changed"; FAILED=$((FAILED+1)); continue
        fi
        if [ "$(printf '%s\n' "$probe" | sed -n 's/^INLINE_SECRET=//p' | tail -1)" = 1 ]; then
            say "  FAILED  $hub: the .107 profile holds an inline secret = \"...\"; remove that line by hand (this action only moves secret files); nothing changed"; FAILED=$((FAILED+1)); continue
        fi
        if [ -n "$shared" ] || [ -n "$refs" ]; then
            say "  FAILED  $hub: the secret file $sf is still named elsewhere (profiles: ${shared:-none}; files: ${refs:-none}); nothing changed"; FAILED=$((FAILED+1)); continue
        fi
        if [ -z "$sf" ]; then
            # Already removed on an earlier run: re-verify with the real config, change nothing.
            out="$(fleet_remote "$hub" "echo RUNME-SECRET-VERIFY; export PATH=$REMOTE_PATH; $(secret_verify_cmd "$hub")" 2>/dev/null | tr -d '\r')"
            if printf '%s\n' "$out" | grep_all -x AUTH-OK && printf '%s\n' "$out" | grep_all -x POST-OK; then
                say "  skip    $hub: .107's secret already removed from its profile; mail still authenticates with the token (re-verified)"; SKIPPED=$((SKIPPED+1))
            else
                say "  FAILED  $hub: no secret in its .107 profile, and the real config does NOT authenticate to .107 now (token expired or not re-minted? see action 22b)"; FAILED=$((FAILED+1))
            fi
            continue
        fi
        if ! printf '%s\n' "$probe" | grep_all -x SECRET-PRESENT; then
            say "  FAILED  $hub: its .107 profile names $sf, which does not exist there; fix the profile by hand; nothing changed"; FAILED=$((FAILED+1)); continue
        fi
        if [ "$DRY_RUN" = "1" ]; then
            say "  [DRY]   would remove secret_file from $hub's .107 profile and move $sf to $sf.t3615-retired (decision: $dec), then verify mail with the real config"; DONE=$((DONE+1)); continue
        fi
        out="$(fleet_remote "$hub" "echo RUNME-SECRET-REMOVE; export PATH=$REMOTE_PATH; umask 077; \
cp -p $TOKEN_REMOTE_HUBS $TOKEN_REMOTE_HUBS.t3615-pre-removal && chmod 600 $TOKEN_REMOTE_HUBS.t3615-pre-removal || { echo ERR=backup; exit 0; }; \
python3 -c \"\$(echo $(printf '%s' "$SECRET_EDITOR_PY" | base64 -w0) | base64 -d)\" drop-secret $TOKEN_REMOTE_HUBS $TELEMETRY_COLLECTOR </dev/null; \
mv -f '$sf' '$sf.t3615-retired' && chmod 600 '$sf.t3615-retired' || echo ERR=move; \
$(secret_verify_cmd "$hub"); \
python3 -c \"\$(echo $(printf '%s' "$SECRET_EDITOR_PY" | base64 -w0) | base64 -d)\" probe $TOKEN_REMOTE_HUBS $TELEMETRY_COLLECTOR </dev/null | sed 's/^/AFTER_/'; \
[ -e '$sf' ] && echo ORIG-STILL-THERE; echo \"RETIRED_MODE=\$(stat -c '%a' '$sf.t3615-retired' 2>/dev/null)\"" 2>/dev/null | tr -d '\r')"
        edit="$(printf '%s\n' "$out" | sed -n 's/^EDIT=//p' | tail -1)"
        local bad=""
        printf '%s\n' "$out" | grep_all '^ERR=' && bad="step '$(printf '%s\n' "$out" | sed -n 's/^ERR=//p' | head -1)' failed"
        [ -z "$bad" ] && [ "$edit" != dropped ] && bad="the profile edit answered '${edit:-nothing}'"
        [ -z "$bad" ] && [ -n "$(printf '%s\n' "$out" | sed -n 's/^AFTER_SECRET_FILE=//p' | tail -1)" ] && bad="a secret_file line is still in the profile"
        [ -z "$bad" ] && printf '%s\n' "$out" | grep_all -x ORIG-STILL-THERE && bad="$sf is still in place"
        [ -z "$bad" ] && [ "$(printf '%s\n' "$out" | sed -n 's/^RETIRED_MODE=//p' | tail -1)" != 600 ] && bad="the retired copy is not mode 600"
        [ -z "$bad" ] && ! printf '%s\n' "$out" | grep_all -x AUTH-OK && bad="the real config no longer authenticates to .107"
        [ -z "$bad" ] && ! printf '%s\n' "$out" | grep_all -x POST-OK && bad="authenticated, but a post to fleet-token-probe was not accepted"
        if [ -z "$bad" ]; then
            say "  OK      $hub: .107's full secret removed from its profile, file moved to $sf.t3615-retired (600); mail authenticates with the token alone (list + post verified)"; DONE=$((DONE+1))
        else
            fleet_remote "$hub" "echo RUNME-SECRET-ROLLBACK; [ -e '$sf.t3615-retired' ] && [ ! -e '$sf' ] && mv '$sf.t3615-retired' '$sf'; [ -e $TOKEN_REMOTE_HUBS.t3615-pre-removal ] && cp -p $TOKEN_REMOTE_HUBS.t3615-pre-removal $TOKEN_REMOTE_HUBS" >/dev/null 2>&1
            say "  FAILED  $hub: $bad; put hubs.toml and $sf back as they were"; FAILED=$((FAILED+1))
        fi
    done
}

secret_verify_cmd() {  # <hub> -> remote shell: authenticate + post with the host's REAL config
    printf '%s' "env -u TERMLINK_AGENT_ID -u TERMLINK_IDENTITY_FILE timeout 30 $TOKEN_REMOTE_TL channel list --hub $TELEMETRY_COLLECTOR </dev/null >/dev/null 2>&1 && echo AUTH-OK; \
o=\$(env -u TERMLINK_AGENT_ID -u TERMLINK_IDENTITY_FILE timeout 30 $TOKEN_REMOTE_TL channel post fleet-token-probe --msg-type secret-removal-probe --payload '{\"t3615\":\"secret-removed\",\"host\":\"$1\"}' --hub $TELEMETRY_COLLECTOR </dev/null 2>&1); \
case \"\$o\" in *'Posted to '*'offset='*) echo POST-OK ;; esac"
}

# The same hubs.toml editor fleet-token-remint.sh runs on the host (one copy: read from it).
SECRET_EDITOR_PY="$(sed -n "/^read -r -d '' EDITOR_PY <<'PY'\$/,/^PY\$/p" "$PROJECT_ROOT/scripts/fleet-token-remint.sh" | sed '1d;$d')"

head2 "24. Remove .107's full secret from a fleet host whose token path is proven (T-3615 Q3=A; per-host decision)"
if [ -z "$SECRET_EDITOR_PY" ]; then
    say "  FAILED  could not read the hubs.toml editor from scripts/fleet-token-remint.sh"; FAILED=$((FAILED+1))
else
    remove_fleet_secret
fi

# ---------------------------------------------------------------------------
# ACTION 25 — drop 150-skills-manager's two retired ntfy cron lines from root's
# crontab on .107 (T-3618; 150's T-476 request of 2026-10-17, found unanswered by the
# loss sweep; operator ruling A, 2026-10-28)
#
# ntfy on .107 was retired 2026-10-13 (live one: ring20 CT 301). The */5 health check
# still starts the dead `ntfy` container, which exits at once (missing config):
# measured 12 starts in an hour on 2026-10-28. 150 asked: remove ONLY these lines
# (and their two comment lines), never pipe one line into `crontab -`, and do not
# touch the container, /opt/ntfy-data or snapshots. So: back the crontab up (0600),
# remove exactly the matching lines, then verify the installed crontab equals the
# old one minus those lines; any other difference restores the backup and is FAILED.
# Idempotent: no matching line -> skip. The container is left as it is.
# Seams (fixtures only): RUNME_CRONTAB (the crontab command), RUNME_CRONTAB_BACKUP.
# ---------------------------------------------------------------------------
seam CRONTAB_CMD RUNME_CRONTAB "crontab"
seam CRONTAB_BACKUP RUNME_CRONTAB_BACKUP "/root/crontab.bak.T-476"
NTFY_CRON_RE='^[^#]*/opt/150-skills-manager/deploy/ntfy/(backup|health-check)\.sh|^# ntfy (backup|health check) \(T-111\)$'

drop_ntfy_cron() {
    local cur new after n bk
    if ! cur="$($CRONTAB_CMD -l 2>/dev/null)"; then
        say "  skip    root has no crontab; nothing to remove"; SKIPPED=$((SKIPPED+1)); return
    fi
    n="$(printf '%s\n' "$cur" | grep -cE "$NTFY_CRON_RE")"
    if [ "$n" = 0 ]; then
        say "  skip    no ntfy line from 150-skills-manager in root's crontab (already removed)"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would remove $n ntfy line(s) from root's crontab (backup to $CRONTAB_BACKUP), nothing else"; DONE=$((DONE+1)); return
    fi
    bk="$CRONTAB_BACKUP"; [ -e "$bk" ] && bk="$CRONTAB_BACKUP.$(date -u +%Y%m%dT%H%M%SZ)"
    if ! ( umask 077; printf '%s\n' "$cur" > "$bk" ) || ! cmp -s <(printf '%s\n' "$cur") "$bk"; then
        say "  FAILED  could not write the crontab backup $bk; nothing changed"; FAILED=$((FAILED+1)); return
    fi
    new="$(printf '%s\n' "$cur" | grep -vE "$NTFY_CRON_RE")"
    if ! printf '%s\n' "$new" | $CRONTAB_CMD - 2>/dev/null; then
        $CRONTAB_CMD "$bk" 2>/dev/null
        say "  FAILED  crontab refused the edited table; restored from $bk"; FAILED=$((FAILED+1)); return
    fi
    after="$($CRONTAB_CMD -l 2>/dev/null)"
    if [ "$after" != "$new" ] || printf '%s\n' "$after" | grep_all -E "$NTFY_CRON_RE" \
       || [ "$(printf '%s\n' "$after" | wc -l)" != "$(( $(printf '%s\n' "$cur" | wc -l) - n ))" ]; then
        $CRONTAB_CMD "$bk" 2>/dev/null
        say "  FAILED  the installed crontab is not the old one minus the $n ntfy line(s); restored from $bk"; FAILED=$((FAILED+1)); return
    fi
    say "  OK      removed $n ntfy line(s) from root's crontab; every other line verified unchanged; backup $bk (0600); the ntfy container is untouched"
    DONE=$((DONE+1))
}

head2 "25. Remove 150-skills-manager's retired ntfy cron lines from root's crontab (T-3618; 150 T-476; ruling A)"
drop_ntfy_cron

# ---------------------------------------------------------------------------
# 26. Drop the waiting messages T-3656 proved harmless (T-3657; operator 2026-11-02 "both yes")
# T-3656 classified the 74 entries in `fw sidecar waiting`: 44 are test residue or already
# answered, each with its evidence, in the committed list .context/sidecar/drop-list-T-3656.tsv
# (<id> TAB <evidence>). This drops each one still waiting with its evidence as --reason (the
# sender is told), skips ids no longer waiting, then re-reads `fw sidecar waiting --json` and is
# FAILED if any listed id is still there. `fw sidecar drop` is operator-only: it refuses under
# CLAUDECODE=1 unless --i-am-human, and this script never passes that flag on anyone's behalf,
# so from an agent shell the action is FAILED with the instruction to run it from a terminal.
# Seams (fixtures only): RUNME_DROP_FW (the fw that answers `sidecar waiting|drop`),
# RUNME_DROP_LIST (the list).
# ---------------------------------------------------------------------------
seam DROP_FW RUNME_DROP_FW "$PROJECT_ROOT/.agentic-framework/bin/fw"
# T-3807 (operator "yes, prepare the cleanup runme", 2026-11-16): the T-3656 list was dropped on
# 2026-11-02; this run takes the T-3807 list instead, 35 provable drops from the approvals page
# (12 stale inbound duplicates from AEF whose task T-3336 is closed, 18 sends to peers with no live
# receiver, 3 rejected sends, 2 sends to the unread nickname inbox aef-greenfield-test). Escalated
# sends to live peers and the open 1409 design consults are deliberately NOT listed.
seam DROP_LIST RUNME_DROP_LIST "$PROJECT_ROOT/.context/sidecar/drop-list-T-3807.tsv"

waiting_ids() {  # prints the ids `fw sidecar waiting --json` lists, one per line; rc 1 if unreadable
    local j
    j="$("$DROP_FW" sidecar waiting --json 2>/dev/null)" || return 1
    printf '%s' "$j" | python3 -c 'import json,sys; [print(i["id"]) for i in json.load(sys.stdin)["items"]]' 2>/dev/null
}

drop_t3656_waiting() {
    local listed waiting pending=() id reason n_listed still=() bad=0
    if [ ! -s "$DROP_LIST" ]; then
        say "  FAILED  drop list missing or empty: $DROP_LIST"; FAILED=$((FAILED+1)); return
    fi
    if ! waiting="$(waiting_ids)"; then
        say "  FAILED  could not read 'fw sidecar waiting --json'; nothing dropped"; FAILED=$((FAILED+1)); return
    fi
    n_listed=0
    while IFS=$'\t' read -r id reason; do
        [ -n "$id" ] || continue
        n_listed=$((n_listed+1))
        grep -qxF -- "$id" <<< "$waiting" && pending+=("$id")
    done < "$DROP_LIST"
    if [ "${#pending[@]}" = 0 ]; then
        say "  skip    none of the $n_listed listed messages is still waiting (already dropped or handled)"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would drop ${#pending[@]} of $n_listed listed waiting messages, each with its recorded evidence as the reason ($((n_listed-${#pending[@]})) no longer waiting)"
        DONE=$((DONE+1)); return
    fi
    if [ "${CLAUDECODE:-}" = "1" ]; then
        say "  FAILED  ${#pending[@]} messages left to drop, but this shell is an agent's (CLAUDECODE=1): 'fw sidecar drop' is operator-only and this script will not pass --i-am-human for you. Run $PROJECT_ROOT/runme.sh from your own terminal."
        FAILED=$((FAILED+1)); return
    fi
    while IFS=$'\t' read -r id reason; do
        [ -n "$id" ] || continue
        grep -qxF -- "$id" <<< "$(printf '%s\n' "${pending[@]}")" || continue
        if ! "$DROP_FW" sidecar drop "$id" --reason "$reason" > /tmp/.runme-drop-out 2>&1; then
            say "  note    drop $id refused: $(tail -1 /tmp/.runme-drop-out)"; bad=$((bad+1))
        fi
    done < "$DROP_LIST"
    if ! waiting="$(waiting_ids)"; then
        say "  FAILED  dropped (refusals: $bad) but could not re-read 'fw sidecar waiting --json' to verify"; FAILED=$((FAILED+1)); return
    fi
    for id in "${pending[@]}"; do grep -qxF -- "$id" <<< "$waiting" && still+=("$id"); done
    if [ "${#still[@]}" -gt 0 ]; then
        say "  FAILED  ${#still[@]} of ${#pending[@]} listed messages are still waiting after the drop (first: ${still[0]})"; FAILED=$((FAILED+1)); return
    fi
    say "  OK      dropped ${#pending[@]} waiting messages with their evidence; 'fw sidecar waiting' no longer lists any of the $n_listed"
    DONE=$((DONE+1))
}

head2 "26. Drop the $(grep -c . "$DROP_LIST" 2>/dev/null || echo 0) waiting messages proved stale (T-3807; operator 2026-11-16)"
drop_t3656_waiting

# ---------------------------------------------------------------------------
# 27. Close .107's Docker API on tcp 2375 (T-3664; T-3663 finding B5; operator ruling A, 2026-11-03)
# /etc/docker/daemon.json had "hosts": ["fd://", "tcp://0.0.0.0:2375"]: dockerd answered on *:2375
# with no TLS and no auth, so anyone on the LAN was root on .107. This removes the tcp host(s) from
# the hosts array and nothing else: every byte outside that array is kept (insecure-registries,
# runtimes), the file keeps its mode and owner. The unit's ExecStart must not pass -H as well
# (dockerd refuses to start when flags and daemon.json both set hosts); on .107 the drop-in
# docker.service.d/override.conf clears ExecStart to a line with no -H, and the action refuses
# before changing anything if the effective ExecStart has -H/--host. Then `systemctl restart docker`
# (the containers stop briefly) and verify: active, no listener on :2375, `docker ps` works, and
# every container that ran before (by name) runs again; any miss is FAILED with the rollback line.
# Idempotent: no tcp host configured and nothing listening on 2375 -> skip.
# Seams (fixtures only): RUNME_DOCKER_CONF, RUNME_DOCKER_SYSTEMCTL, RUNME_DOCKER_SS, RUNME_DOCKER_CLI.
# ---------------------------------------------------------------------------
seam DOCKER_CONF RUNME_DOCKER_CONF "/etc/docker/daemon.json"
seam DOCKER_SYSTEMCTL RUNME_DOCKER_SYSTEMCTL "systemctl"
seam DOCKER_SS RUNME_DOCKER_SS "ss"
seam DOCKER_CLI RUNME_DOCKER_CLI "docker"
DOCKER_TCP_PORT=2375

docker_tcp_hosts() {  # prints the tcp:// entries of daemon.json "hosts", one per line; rc 2 if unreadable
    python3 -c 'import json,sys
d=json.load(open(sys.argv[1]))
h=d.get("hosts",[])
if not isinstance(h,list): sys.exit(2)
[print(x) for x in h if isinstance(x,str) and x.startswith("tcp://")]' "$DOCKER_CONF" 2>/dev/null || return 2
}
docker_port_listening() { "$DOCKER_SS" -ltnH 2>/dev/null | awk -v p=":$DOCKER_TCP_PORT" '{ if (substr($4, length($4)-length(p)+1) == p) f=1 } END { exit !f }'; }
docker_names() { "$DOCKER_CLI" ps --format '{{.Names}}' 2>/dev/null | sort; }

# Rewrites ONLY the "hosts" array without its tcp:// entries; verifies the result parses, equals the
# old document with hosts changed, and is byte-identical outside the array. rc 0 ok, 1 refused.
docker_strip_tcp() {  # docker_strip_tcp <file>
    python3 - "$1" <<'PY'
import json, re, sys
p = sys.argv[1]
raw = open(p, encoding="utf-8").read()
m = list(re.finditer(r'"hosts"\s*:\s*\[[^\]]*\]', raw))
if len(m) != 1:
    print("hosts array not found exactly once"); sys.exit(1)
m = m[0]
old = json.loads(raw)
keep = [h for h in old["hosts"] if not h.startswith("tcp://")]
if not keep:
    print("no non-tcp host would remain"); sys.exit(1)
new_raw = raw[:m.start()] + '"hosts": [' + ", ".join(json.dumps(h) for h in keep) + "]" + raw[m.end():]
new = json.loads(new_raw)
want = dict(old); want["hosts"] = keep
if new != want:
    print("rewritten document differs from the old one beyond hosts"); sys.exit(1)
with open(p, "r+", encoding="utf-8") as f:   # in place: inode, mode and owner kept
    f.seek(0); f.write(new_raw); f.truncate()
back = open(p, encoding="utf-8").read()
if back != new_raw or json.loads(back) != want:
    print("read-back differs from what was written"); sys.exit(1)
PY
}

close_docker_tcp() {
    local tcp listening=0 execstart before after missing=() n bk why i
    if [ ! -e "$DOCKER_CONF" ]; then
        if docker_port_listening; then
            say "  FAILED  something listens on :$DOCKER_TCP_PORT but $DOCKER_CONF does not exist; look with 'ss -ltnp'"; FAILED=$((FAILED+1))
        else
            say "  skip    no $DOCKER_CONF and nothing listens on :$DOCKER_TCP_PORT"; SKIPPED=$((SKIPPED+1))
        fi
        return
    fi
    if ! tcp="$(docker_tcp_hosts)"; then
        say "  FAILED  could not parse $DOCKER_CONF (or its hosts is not a list); nothing changed"; FAILED=$((FAILED+1)); return
    fi
    docker_port_listening && listening=1
    if [ -z "$tcp" ] && [ "$listening" = 0 ]; then
        say "  skip    $DOCKER_CONF has no tcp host and nothing listens on :$DOCKER_TCP_PORT (already closed)"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ -z "$tcp" ]; then
        say "  FAILED  $DOCKER_CONF has no tcp host, yet something listens on :$DOCKER_TCP_PORT; not restarting docker blind. Look with 'ss -ltnp'"; FAILED=$((FAILED+1)); return
    fi
    execstart="$("$DOCKER_SYSTEMCTL" show -p ExecStart docker 2>/dev/null)"
    if [ -z "$execstart" ]; then
        say "  FAILED  could not read docker's ExecStart; nothing changed"; FAILED=$((FAILED+1)); return
    fi
    if printf '%s\n' "$execstart" | grep_all -E '(^|[ =])(-H|--host)([ =]|$)'; then
        say "  FAILED  docker's ExecStart passes -H/--host and $DOCKER_CONF sets hosts too; dockerd would not start. Needs a drop-in that clears ExecStart (see .107's docker.service.d/override.conf). Nothing changed"
        FAILED=$((FAILED+1)); return
    fi
    if ! before="$(docker_names)" || ! "$DOCKER_CLI" ps >/dev/null 2>&1; then
        say "  FAILED  'docker ps' does not work before the change; nothing changed"; FAILED=$((FAILED+1)); return
    fi
    n="$(printf '%s' "$before" | grep -c .)"
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would remove $(echo $tcp) from $DOCKER_CONF hosts (backup first), restart docker, and verify :$DOCKER_TCP_PORT is closed and the $n running container(s) come back: $(echo $before)"
        DONE=$((DONE+1)); return
    fi
    bk="$DOCKER_CONF.bak-$(date -u +%Y%m%dT%H%M%SZ)"
    if ! cp -p "$DOCKER_CONF" "$bk" || ! cmp -s "$DOCKER_CONF" "$bk"; then
        say "  FAILED  could not write the backup $bk; nothing changed"; FAILED=$((FAILED+1)); return
    fi
    local rollback="cp -p $bk $DOCKER_CONF && systemctl restart docker"
    if ! why="$(docker_strip_tcp "$DOCKER_CONF" 2>&1)"; then
        cp -p "$bk" "$DOCKER_CONF"
        say "  FAILED  could not rewrite $DOCKER_CONF ($why); restored from $bk, docker not restarted"; FAILED=$((FAILED+1)); return
    fi
    if [ -n "$(docker_tcp_hosts)" ]; then
        cp -p "$bk" "$DOCKER_CONF"
        say "  FAILED  $DOCKER_CONF still lists a tcp host after the rewrite; restored from $bk, docker not restarted"; FAILED=$((FAILED+1)); return
    fi
    say "  note    $DOCKER_CONF: removed $(echo $tcp); backup $bk. Restarting docker (containers stop briefly)"
    if ! "$DOCKER_SYSTEMCTL" restart docker >/dev/null 2>&1; then
        say "  FAILED  'systemctl restart docker' failed. Roll back: $rollback"; FAILED=$((FAILED+1)); return
    fi
    for i in $(seq 1 30); do   # up to ~60 s for dockerd and the restart policies to settle
        if "$DOCKER_SYSTEMCTL" is-active --quiet docker && after="$(docker_names)" && "$DOCKER_CLI" ps >/dev/null 2>&1; then
            missing=()
            while IFS= read -r c; do [ -n "$c" ] && ! grep -qxF -- "$c" <<< "$after" && missing+=("$c"); done <<< "$before"
            [ "${#missing[@]}" = 0 ] && break
        fi
        nap 2
    done
    if ! "$DOCKER_SYSTEMCTL" is-active --quiet docker; then
        say "  FAILED  docker is not active after the restart. Roll back: $rollback"; FAILED=$((FAILED+1)); return
    fi
    if ! "$DOCKER_CLI" ps >/dev/null 2>&1; then
        say "  FAILED  docker is active but 'docker ps' does not work. Roll back: $rollback"; FAILED=$((FAILED+1)); return
    fi
    if docker_port_listening; then
        say "  FAILED  something still listens on :$DOCKER_TCP_PORT after the restart. Roll back: $rollback"; FAILED=$((FAILED+1)); return
    fi
    after="$(docker_names)"; missing=()
    while IFS= read -r c; do [ -n "$c" ] && ! grep -qxF -- "$c" <<< "$after" && missing+=("$c"); done <<< "$before"
    if [ "${#missing[@]}" -gt 0 ]; then
        say "  FAILED  :$DOCKER_TCP_PORT is closed, but ${#missing[@]} of $n container(s) did not come back: ${missing[*]}. Start them by name, or roll back: $rollback"
        FAILED=$((FAILED+1)); return
    fi
    say "  OK      :$DOCKER_TCP_PORT closed (dockerd on its local socket only), docker active, 'docker ps' works, all $n container(s) running again: $(echo $before); backup $bk"
    DONE=$((DONE+1))
}

head2 "27. Close .107's Docker API on tcp :2375, local socket only — DOCKER RESTARTS, containers stop briefly (T-3664; operator ruling A)"
close_docker_tcp

# ---------------------------------------------------------------------------
# ACTION 28 — a long-lived Claude token for the test user `testdev` (T-3685; T-3354
# hand-back 9a; operator ruling A, 2026-11-10: "its own token")
#
# testdev's claude.ai login from 2026-10-12 has expired ("OAuth session expired and
# could not be refreshed", measured 2026-11-10), so the arc-011 tier-3 tests and the
# daily two-agent canary cannot run as testdev. `claude setup-token` makes a long-lived
# token on your subscription for testdev alone: revocable on its own, and your own
# login is never copied.
#
# YOU ARE ASKED TWO THINGS AT THE TERMINAL: (1) `claude setup-token` runs as testdev and
# shows a link to open in your browser; (2) when it prints the token, paste it at the
# hidden prompt. Both talk to your terminal directly: the token is never written to the
# run log. It is stored only in testdev's home (owner testdev, mode 600), and testdev's
# ~/.profile exports it as CLAUDE_CODE_OAUTH_TOKEN for login shells.
# Verified by effect: one tiny prompt as testdev must answer "OK".
# Idempotent: skipped when a stored token already answers. Without a terminal (cron, a
# piped run) it is HELD, not FAILED.
# Seams (fixtures only): RUNME_TESTDEV_RUN, RUNME_TESTDEV_TOKEN_FILE,
# RUNME_TESTDEV_PROFILE, RUNME_TESTDEV_TTY_IN, RUNME_TESTDEV_TTY_OUT, RUNME_TESTDEV_OWNER,
# RUNME_TESTDEV_SCRIPT, RUNME_TESTDEV_REC_DIR.
# ---------------------------------------------------------------------------
seam TESTDEV_RUN RUNME_TESTDEV_RUN "su - testdev -c"
seam TESTDEV_TOKEN_FILE RUNME_TESTDEV_TOKEN_FILE "/home/testdev/.config/claude/oauth-token"
seam TESTDEV_PROFILE RUNME_TESTDEV_PROFILE "/home/testdev/.profile"
seam TESTDEV_TTY_IN RUNME_TESTDEV_TTY_IN "/dev/tty"
seam TESTDEV_TTY_OUT RUNME_TESTDEV_TTY_OUT "/dev/tty"
seam TESTDEV_OWNER RUNME_TESTDEV_OWNER "testdev:testdev"
seam TESTDEV_SCRIPT RUNME_TESTDEV_SCRIPT "script"
seam TESTDEV_REC_DIR RUNME_TESTDEV_REC_DIR "/root/.cache/runme-setup-token"
TESTDEV_PROFILE_MARK="# T-3685: long-lived Claude token for testdev (runme action 28)"
# T-3685 (run of 2026-11-11): /etc/environment sets CLAUDE_CODE_TMPDIR=/var/tmp/claude for every
# user, but that dir is root's (755), so testdev's claude died with "EACCES ... mkdir
# '/var/tmp/claude/claude-1001'" before it ever used the token. testdev gets its own temp dir in
# its ~/.profile (login shells, after /etc/environment); root's setting stays as it is.
TESTDEV_TMP_MARK="# T-3685: testdev's own Claude temp dir (/etc/environment's /var/tmp/claude is root's)"

testdev_token_answers() {  # 0 when a prompt run as testdev with the stored token answers OK
    [ -s "$TESTDEV_TOKEN_FILE" ] || return 1
    local out
    out="$($TESTDEV_RUN "cd /tmp && CLAUDE_CODE_OAUTH_TOKEN=\"\$(cat '$TESTDEV_TOKEN_FILE')\" timeout 120 claude -p --model haiku 'Reply with exactly: OK'" 2>&1 | tail -1)"
    TESTDEV_LAST_ANSWER="$out"
    [ "$out" = "OK" ]
}

# T-3877 (run of 2026-11-27): a usage-limit reply ("You've hit your weekly limit · resets ...") comes from
# an ACCEPTED token; reading it as a broken token sent the operator through `claude setup-token` for
# nothing, and would have again on every run until the reset. Such a reply is HELD, never a new login.
testdev_limited() {
    case "${TESTDEV_LAST_ANSWER:-}" in
        *"hit your"*"limit"*|*"usage limit"*|*"Usage limit"*|*"rate limit"*|*"Rate limit"*) return 0 ;;
    esac
    return 1
}

testdev_answer_shown() {  # the last answer, any token-shaped string hidden, one line
    printf '%s' "${TESTDEV_LAST_ANSWER:-nothing}" | sed -E 's/sk-ant-[A-Za-z0-9_-]+/sk-ant-<hidden>/g' | cut -c1-160
}

testdev_claude_token() {
    local tmp_added=0
    if ! grep -qxF "$TESTDEV_TMP_MARK" "$TESTDEV_PROFILE" 2>/dev/null; then
        if [ "$DRY_RUN" = "1" ]; then
            say "  [DRY]   would give testdev its own Claude temp dir in $TESTDEV_PROFILE (CLAUDE_CODE_TMPDIR=\$HOME/.cache/claude-tmp; /etc/environment's /var/tmp/claude is root's)"
        else
            printf '\n%s\nexport CLAUDE_CODE_TMPDIR="$HOME/.cache/claude-tmp"\n' "$TESTDEV_TMP_MARK" >> "$TESTDEV_PROFILE"
            if ! grep -qxF "$TESTDEV_TMP_MARK" "$TESTDEV_PROFILE" 2>/dev/null; then
                say "  FAILED  could not add testdev's own Claude temp dir to $TESTDEV_PROFILE"; FAILED=$((FAILED+1)); return
            fi
            chown "$TESTDEV_OWNER" "$TESTDEV_PROFILE" 2>/dev/null || true
            tmp_added=1
        fi
    fi
    if testdev_token_answers; then
        if [ "$tmp_added" = 1 ]; then
            say "  OK      testdev's Claude temp dir is now its own (\$HOME/.cache/claude-tmp, in $TESTDEV_PROFILE); the stored token answers (one prompt as testdev returned OK)"; DONE=$((DONE+1))
        else
            say "  skip    testdev's stored token answers (one prompt as testdev returned OK)"; SKIPPED=$((SKIPPED+1))
        fi
        return
    fi
    if testdev_limited; then
        say "  HELD    testdev's stored token is accepted but its account is at a usage limit (it said: $(testdev_answer_shown)); nothing asked, nothing changed; it answers again after the reset"; HELD=$((HELD+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would run 'claude setup-token' as testdev at your terminal, ask you to paste the token (hidden), store it in $TESTDEV_TOKEN_FILE (testdev, 600), export it from $TESTDEV_PROFILE, and check one prompt answers OK"; DONE=$((DONE+1)); return
    fi
    if ! { : <"$TESTDEV_TTY_IN"; } 2>/dev/null || ! { : >>"$TESTDEV_TTY_OUT"; } 2>/dev/null; then
        say "  HELD    no terminal to ask you on ($TESTDEV_TTY_IN); run /opt/termlink/runme.sh from a terminal"; HELD=$((HELD+1)); return
    fi
    say "  ...     running 'claude setup-token' as testdev ON YOUR TERMINAL (not logged): open the link and log in; the token is picked up for you"
    # T-3685 (runs of 2026-11-11): two pastes stored exactly 43 characters, a 401 each time.
    # setup-token prints the token wrapped over several lines, and a copied wrap brings a line
    # break, so `read` kept only the first line (and the rest fell through to the shell). Now
    # the session is recorded with script(1) into a root-only file, the token is taken from it
    # with its wrapped continuation lines joined, and the file is deleted at once. Only if no
    # token is found are you asked to paste, and then every pasted line is read.
    local token="" rec
    mkdir -p "$TESTDEV_REC_DIR" && chmod 700 "$TESTDEV_REC_DIR"
    rec="$(umask 077; mktemp -p "$TESTDEV_REC_DIR" .setup-token.XXXXXX)" || rec=""
    if [ -n "$rec" ]; then
        $TESTDEV_SCRIPT -q -e -c "$TESTDEV_RUN 'claude setup-token'" "$rec" <"$TESTDEV_TTY_IN" >>"$TESTDEV_TTY_OUT" 2>&1 || true
        token="$(python3 - "$rec" <<'PY' 2>/dev/null
import re, sys
s = open(sys.argv[1], encoding="utf-8", errors="replace").read()
s = re.sub(r"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07]*\x07|\x1b[()][A-Za-z0-9]", "", s).replace("\r", "")
lines = s.split("\n")
found = ""
for i, line in enumerate(lines):
    j = line.find("sk-ant-oat")
    if j < 0:
        continue
    m = re.match(r"[A-Za-z0-9_-]+", line[j:])
    tok = m.group(0)
    for nxt in lines[i + 1:]:
        part = nxt.strip()
        if part and re.fullmatch(r"[A-Za-z0-9_-]+", part):
            tok += part
        else:
            break
    found = tok
print(found)
PY
)"
        rm -f "$rec"
    else
        $TESTDEV_RUN "claude setup-token" <"$TESTDEV_TTY_IN" >>"$TESTDEV_TTY_OUT" 2>&1 || true
    fi
    if [ -z "$token" ]; then
        local fd more=""
        printf '\n  The token was not picked up. Paste it for testdev (input hidden; several lines are fine), then Enter: ' >>"$TESTDEV_TTY_OUT"
        exec {fd}<"$TESTDEV_TTY_IN"
        IFS= read -rs -u "$fd" token || true
        while IFS= read -rs -u "$fd" -t 1 more; do token+="$more"; done
        exec {fd}<&-
        printf '\n' >>"$TESTDEV_TTY_OUT"
    fi
    token="$(printf '%s' "$token" | tr -d '[:space:]')"
    case "$token" in
        sk-ant-oat*) : ;;
        "") say "  FAILED  no token pasted; nothing stored"; FAILED=$((FAILED+1)); return ;;
        *) token=""; say "  FAILED  that does not look like a setup-token (expected it to start with sk-ant-oat); nothing stored"; FAILED=$((FAILED+1)); return ;;
    esac
    local dir; dir="$(dirname "$TESTDEV_TOKEN_FILE")"
    mkdir -p "$dir" && chmod 700 "$dir"
    ( umask 077; printf '%s\n' "$token" > "$TESTDEV_TOKEN_FILE.new" ) && mv -f "$TESTDEV_TOKEN_FILE.new" "$TESTDEV_TOKEN_FILE"
    token=""
    chown "$TESTDEV_OWNER" "$dir" "$TESTDEV_TOKEN_FILE" 2>/dev/null || true
    chmod 600 "$TESTDEV_TOKEN_FILE"
    if ! grep -qxF "$TESTDEV_PROFILE_MARK" "$TESTDEV_PROFILE" 2>/dev/null; then
        printf '\n%s\n[ -r "%s" ] && export CLAUDE_CODE_OAUTH_TOKEN="$(cat "%s")"\n' \
            "$TESTDEV_PROFILE_MARK" "$TESTDEV_TOKEN_FILE" "$TESTDEV_TOKEN_FILE" >> "$TESTDEV_PROFILE"
    fi
    local mode; mode="$(stat -c %a "$TESTDEV_TOKEN_FILE" 2>/dev/null)"
    if [ "$mode" != "600" ]; then
        say "  FAILED  $TESTDEV_TOKEN_FILE has mode ${mode:-?}, need 600"; FAILED=$((FAILED+1)); return
    fi
    if ! grep -qxF "$TESTDEV_PROFILE_MARK" "$TESTDEV_PROFILE" 2>/dev/null; then
        say "  FAILED  $TESTDEV_PROFILE does not load the token"; FAILED=$((FAILED+1)); return
    fi
    if testdev_token_answers; then
        say "  OK      testdev has its own long-lived token ($TESTDEV_TOKEN_FILE, mode 600, loaded by $TESTDEV_PROFILE); one prompt as testdev answered OK"
        DONE=$((DONE+1))
    elif testdev_limited; then
        say "  HELD    token stored ($TESTDEV_TOKEN_FILE, mode 600, loaded by $TESTDEV_PROFILE) and accepted, but testdev's account is at a usage limit (it said: $(testdev_answer_shown)); nothing more to do, the prompt check passes after the reset"; HELD=$((HELD+1))
    else
        say "  FAILED  token stored, but a prompt as testdev did not answer OK (it said: $(printf '%s' "${TESTDEV_LAST_ANSWER:-nothing}" | sed -E 's/sk-ant-[A-Za-z0-9_-]+/sk-ant-<hidden>/g' | cut -c1-160)); re-run to paste a fresh token"; FAILED=$((FAILED+1))
    fi
}

head2 "28. A long-lived Claude token for the test user testdev — ASKS YOU at the terminal (T-3685; operator ruling A)"
testdev_claude_token

# ---------------------------------------------------------------------------
# 41. Homebrew tap: the public repo DimitriGeelen/homebrew-termlink and the Actions secret
# HOMEBREW_TAP_TOKEN on DimitriGeelen/termlink (T-3879; T-3754 option A, operator ruling
# 2026-11-28). The release job built in T-3754 writes the formula into that repo, so until both
# exist `brew install termlink` stays at 0.9.1. gh (logged in as DimitriGeelen, scopes repo +
# workflow) creates the repo and stores the secret; the token itself can only be made in the
# browser (GitHub has no API for fine-grained tokens), so this ASKS YOU for it at the terminal,
# input hidden. The token is read from the terminal, passed to `gh secret set` on stdin, and
# never written to a file, an argument, stdout or the run log.
#   repo missing            -> create it --public, verify PUBLIC (OK)
#   repo present and PUBLIC -> skip;  present but not public -> FAILED, nothing changed
#   secret listed           -> skip
#   secret missing          -> ask (HELD without a terminal), check github_pat_ shape, store, verify listed
# Seams (fixtures only): RUNME_TAP_GH, RUNME_TAP_TTY_IN, RUNME_TAP_TTY_OUT.
# ---------------------------------------------------------------------------
seam TAP_GH RUNME_TAP_GH "gh"
seam TAP_TTY_IN RUNME_TAP_TTY_IN "/dev/tty"
seam TAP_TTY_OUT RUNME_TAP_TTY_OUT "/dev/tty"
TAP_REPO="DimitriGeelen/homebrew-termlink"
TAP_SRC_REPO="DimitriGeelen/termlink"
TAP_SECRET="HOMEBREW_TAP_TOKEN"

homebrew_tap() {
    local vis
    vis="$($TAP_GH repo view "$TAP_REPO" --json visibility --jq .visibility 2>/dev/null || true)"
    if [ -z "$vis" ]; then
        if [ "$DRY_RUN" = "1" ]; then
            say "  [DRY]   would create the public repo $TAP_REPO (empty), then ask you for the tap token"; DONE=$((DONE+1)); return
        fi
        if ! $TAP_GH repo create "$TAP_REPO" --public --description "Homebrew tap for TermLink (formula written by the termlink release job)" >/dev/null 2>&1; then
            say "  FAILED  could not create $TAP_REPO with gh (gh auth status?)"; FAILED=$((FAILED+1)); return
        fi
        vis="$($TAP_GH repo view "$TAP_REPO" --json visibility --jq .visibility 2>/dev/null || true)"
        if [ "$vis" != "PUBLIC" ]; then
            say "  FAILED  created $TAP_REPO but it reads '${vis:-nothing}', not PUBLIC"; FAILED=$((FAILED+1)); return
        fi
        say "  OK      created the public repo $TAP_REPO (verified PUBLIC)"; DONE=$((DONE+1))
    elif [ "$vis" != "PUBLIC" ]; then
        say "  FAILED  $TAP_REPO exists but is $vis; brew needs it public. Nothing changed (make it public on github.com, or tell the agent)"; FAILED=$((FAILED+1)); return
    else
        say "  skip    $TAP_REPO exists and is public"; SKIPPED=$((SKIPPED+1))
    fi
    if $TAP_GH secret list -R "$TAP_SRC_REPO" 2>/dev/null | awk '{print $1}' | grep_all -x "$TAP_SECRET"; then
        say "  skip    $TAP_SECRET is already set on $TAP_SRC_REPO"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would ask you for a fine-grained token (only $TAP_REPO, Contents: Read and write) and store it as $TAP_SECRET on $TAP_SRC_REPO"; DONE=$((DONE+1)); return
    fi
    if ! { : <"$TAP_TTY_IN"; } 2>/dev/null || ! { : >>"$TAP_TTY_OUT"; } 2>/dev/null; then
        say "  HELD    no terminal to ask you on ($TAP_TTY_IN); run /opt/termlink/runme.sh from a terminal"; HELD=$((HELD+1)); return
    fi
    say "  ...     ASKING YOU at the terminal (not logged) for the tap token"
    local fd token="" more=""
    printf '\n  Homebrew tap token (T-3879). In the browser, open\n    https://github.com/settings/personal-access-tokens/new\n  Repository access: Only select repositories -> %s\n  Permissions: Repository -> Contents: Read and write.  Generate, copy the github_pat_... value.\n  Paste it here (input hidden), then Enter: ' "$TAP_REPO" >>"$TAP_TTY_OUT"
    exec {fd}<"$TAP_TTY_IN"
    IFS= read -rs -u "$fd" token || true
    while IFS= read -rs -u "$fd" -t 1 more; do token+="$more"; done
    exec {fd}<&-
    printf '\n' >>"$TAP_TTY_OUT"
    token="$(printf '%s' "$token" | tr -d '[:space:]')"
    case "$token" in
        github_pat_*) : ;;
        "") say "  FAILED  no token pasted; nothing stored"; FAILED=$((FAILED+1)); return ;;
        *) token=""; say "  FAILED  that does not look like a fine-grained token (expected github_pat_...); nothing stored"; FAILED=$((FAILED+1)); return ;;
    esac
    if ! printf '%s' "$token" | $TAP_GH secret set "$TAP_SECRET" -R "$TAP_SRC_REPO" >/dev/null 2>&1; then
        token=""; say "  FAILED  gh secret set $TAP_SECRET on $TAP_SRC_REPO failed; nothing stored"; FAILED=$((FAILED+1)); return
    fi
    token=""
    if $TAP_GH secret list -R "$TAP_SRC_REPO" 2>/dev/null | awk '{print $1}' | grep_all -x "$TAP_SECRET"; then
        say "  OK      $TAP_SECRET stored on $TAP_SRC_REPO and listed; the next release's Homebrew tap job uses it"; DONE=$((DONE+1))
    else
        say "  FAILED  $TAP_SECRET was set but is not listed on $TAP_SRC_REPO"; FAILED=$((FAILED+1))
    fi
}
head2 "41. Homebrew tap repo + HOMEBREW_TAP_TOKEN secret — ASKS YOU at the terminal for the token (T-3879; operator ruling A)"
homebrew_tap

# ---------------------------------------------------------------------------
# Verification — the project's own drift checker is the arbiter, not this script.
# Using the repo's existing check rather than a bespoke one means this cannot
# quietly disagree with what `fw audit` will say five minutes from now.
# ---------------------------------------------------------------------------
# ---------------------------------------------------------------------------
# PENDING DECISIONS — human authority required
#
# LISTED by default, never executed. That distinction is the whole point: a Tier 0
# gate exists to require a human, so a script recording decisions on its own would
# be precisely the laundering the gate prevents. Dispatching them to a TermLink
# peer would be the same thing by another route — a peer doing what was blocked
# here bypasses the operator's decision rather than honouring it.
#
# Recording one is deliberate and per-item:
#     /opt/termlink/runme.sh --decide T-XXXX=go
# The operator names BOTH the item and the verdict. No default verdict, no batch.
# ---------------------------------------------------------------------------
# Pending (undecided) human decisions, space-separated IDs. Empty = none pending.
# History: T-3055 was listed here and has since been decided and completed.
# RUNME_TEST_DECISIONS is a FIXTURE seam, never set by hand.
PENDING_DECISIONS="${RUNME_TEST_DECISIONS:-}"
decision_ids() { echo "$PENDING_DECISIONS"; }

decision_blurb() {
    case "$1" in
        *) echo "(no description)" ;;
    esac
}

if [ -n "$DECIDE" ]; then
    head2 "Recording decision"
    d_id="${DECIDE%%=*}"; d_verdict="${DECIDE#*=}"
    if [ "$d_id" = "$DECIDE" ] || [ -z "$d_verdict" ]; then
        say "  FAILED  --decide needs <ID>=<verdict>, e.g. T-1234=go"; exit 2
    fi
    if ! decision_ids | tr " " "\n" | grep_all -x -- "$d_id"; then
        say "  FAILED  unknown decision id '$d_id'. Pending: $(decision_ids)"; exit 2
    fi
    case "$d_verdict" in
        go|no-go|defer) : ;;
        *) say "  FAILED  verdict must be go, no-go or defer (got '$d_verdict')"; exit 2 ;;
    esac
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would record $d_id = $d_verdict"
    elif "$FW" inception decide "$d_id" "$d_verdict" --rationale "Operator decision via runme.sh --decide $DECIDE"; then
        say "  OK      recorded $d_id = $d_verdict"; DONE=$((DONE + 1))
    else
        say "  FAILED  fw refused the decision (output above)"; FAILED=$((FAILED + 1))
    fi
else
    head2 "Pending decisions (human authority — nothing here runs by default)"
    [ -z "$(decision_ids)" ] && say "  none pending"
    for d in $(decision_ids); do
        say "  $d  $(decision_blurb "$d" | head -1)"
        decision_blurb "$d" | tail -n +2 | sed "s/^/    /"
        say "    -> $PROJECT_ROOT/runme.sh --decide $d=go"
    done
fi

# ---------------------------------------------------------------------------
# OPT-IN — disable the purpose-mismatch plugins (T-3055)
# Never part of a default run: a recommendation, not a repair, and unapproved.
# ---------------------------------------------------------------------------
if [ "$DISABLE_MISMATCH" = "1" ]; then
    head2 "Disabling purpose-mismatch plugins (measured 1,835 always-on tok)"
    for pl in chrome-devtools-mcp modern-web-guidance superdesign frontend-design; do
        if [ "$DRY_RUN" = "1" ]; then
            say "  [DRY]   would disable $pl"
        elif claude plugin disable "$pl" >/dev/null 2>&1; then
            say "  OK      disabled $pl"; DONE=$((DONE + 1))
        else
            say "  FAILED  could not disable $pl"; FAILED=$((FAILED + 1))
        fi
    done
fi

# ---------------------------------------------------------------------------
# ACTION 29 — Podman + passt on .107 for the T-2722 spike (T-3811; operator ruling A,
# 2026-11-16: "a")
#
# ring20's group inception T-2722 asks whether pool workers should run as OCI containers;
# 010 measures whether a ROOTLESS Podman container reaches the TermLink hub (pasta vs host
# network, scoped Interact token, one claim round-trip). Podman is not installed here.
# Installs podman, passt (pasta networking) and uidmap (rootless subuid mapping) from the
# Ubuntu archive. Changes nothing else: Docker, its daemon and containers are untouched.
# Verified on disk: `podman --version` and `pasta --version` answer. Idempotent: both
# present => skip. A failed install or a binary that does not answer => FAILED.
# Seams (fixtures only): RUNME_PODMAN_APT, RUNME_PODMAN_BIN, RUNME_PASTA_BIN.
# ---------------------------------------------------------------------------
seam PODMAN_APT RUNME_PODMAN_APT "apt-get"
seam PODMAN_BIN RUNME_PODMAN_BIN "podman"
seam PASTA_BIN RUNME_PASTA_BIN "pasta"

install_podman() {
    local pv av
    pv="$("$PODMAN_BIN" --version 2>/dev/null | head -1)"; av="$("$PASTA_BIN" --version 2>/dev/null | head -1)"
    if [ -n "$pv" ] && [ -n "$av" ]; then
        say "  skip    already installed: $pv; $av"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would run: $PODMAN_APT install -y podman passt uidmap (Docker untouched)"; DONE=$((DONE+1)); return
    fi
    if ! DEBIAN_FRONTEND=noninteractive "$PODMAN_APT" install -y podman passt uidmap >/tmp/.runme-podman.log 2>&1; then
        say "  FAILED  $PODMAN_APT install podman passt uidmap failed: $(tail -1 /tmp/.runme-podman.log)"; FAILED=$((FAILED+1)); return
    fi
    pv="$("$PODMAN_BIN" --version 2>/dev/null | head -1)"; av="$("$PASTA_BIN" --version 2>/dev/null | head -1)"
    if [ -n "$pv" ] && [ -n "$av" ]; then
        say "  OK      installed and verified: $pv; $av"; DONE=$((DONE+1))
    else
        say "  FAILED  install reported success but podman ('${pv:-no answer}') or pasta ('${av:-no answer}') does not answer"; FAILED=$((FAILED+1))
    fi
}

head2 "29. Podman + passt for the T-2722 container spike (T-3811; operator ruling A)"
install_podman

# ---------------------------------------------------------------------------
# 30. Widen act-in-the-world for T-1632, T-2258, T-3685 under ruling T-3800 (T-3812; operator
#     2026-11-17 "proceed as seen fit" on the brief recommending A = 90 days, expires 2027-02-15)
# AEF T-5180 (vendored by action 11a, be.54): `human_ac_ticks.py delegation widen` lets a MEASURED
# act-in-the-world criterion close on an independent reviewer green, each tick annotated "widened
# by SD-... (ruling T-3800)" and WARNed by fw audit. It is the operator's own act: the script
# refuses under agent control (CLAUDECODE=1 or AI_AGENT), --i-am-human included, so from an agent
# shell this action is FAILED with the run-it-yourself line. Scope is the three task ids only; the
# pattern matches exactly their three open criterion titles. Idempotent: an active widening with
# ruling T-3800 covering all three tasks -> skip. Before 11a has landed be.54 (no widen verb) ->
# FAILED, nothing written. Verified on disk by `delegation list` afterwards.
# Seams (fixtures only): RUNME_WIDEN_PY (the human_ac_ticks.py that answers list/widen).
# ---------------------------------------------------------------------------
seam WIDEN_PY RUNME_WIDEN_PY "$PROJECT_ROOT/.agentic-framework/lib/human_ac_ticks.py"
WIDEN_TASKS="T-1632,T-2258,T-3685"
WIDEN_EXPIRES="2027-02-15"
WIDEN_PATTERN="control_plane_version: 3|Fixed binary deployed to the .\\.107. hub|Create testdev's token at the terminal"
WIDEN_TEXT="Yes, you may close the task yourself. -- of course assuming you got a positive review from the reviewers as we have defined it in our review protocol. (operator, 2026-11-15, T-3800 ruling A)"

widen_active() {  # rc 0 when `delegation list` shows an active T-3800 widening over all three tasks
    local out
    out="$(cd "$PROJECT_ROOT" && python3 "$WIDEN_PY" delegation list 2>/dev/null)" || return 2
    printf '%s\n' "$out" | grep ' widening active ' | grep -F 'ruling=T-3800 ' | grep_all -F "tasks=$WIDEN_TASKS "
}

widen_t3800() {
    if [ ! -f "$WIDEN_PY" ] || ! grep -q "T-5180" "$WIDEN_PY" 2>/dev/null; then
        if [ "$DRY_RUN" = "1" ]; then
            say "  [DRY]   would widen act-in-the-world for $WIDEN_TASKS (ruling T-3800, expires $WIDEN_EXPIRES) once action 11a has vendored be.54"; DONE=$((DONE+1)); return
        fi
        say "  FAILED  the vendored framework has no 'delegation widen' (AEF T-5180, be.54): action 11a must land first; nothing written"; FAILED=$((FAILED+1)); return
    fi
    if widen_active; then
        say "  skip    an active widening for $WIDEN_TASKS under ruling T-3800 is already recorded"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would record: delegation widen --class act-in-the-world --ruling T-3800 --tasks $WIDEN_TASKS --expires $WIDEN_EXPIRES"; DONE=$((DONE+1)); return
    fi
    if [ "${CLAUDECODE:-}" = "1" ] || [ -n "${AI_AGENT:-}" ]; then
        say "  FAILED  this shell is an agent's: a widening is your own ruling and AEF refuses it under agent control. Run $PROJECT_ROOT/runme.sh from your own terminal."
        FAILED=$((FAILED+1)); return
    fi
    if ! (cd "$PROJECT_ROOT" && python3 "$WIDEN_PY" delegation widen --class act-in-the-world --ruling "T-3800" \
            --text "$WIDEN_TEXT" --pattern "$WIDEN_PATTERN" --tasks "$WIDEN_TASKS" --expires "$WIDEN_EXPIRES") > /tmp/.runme-widen-out 2>&1; then
        say "  FAILED  delegation widen refused: $(tail -1 /tmp/.runme-widen-out)"; FAILED=$((FAILED+1)); return
    fi
    if widen_active; then
        say "  OK      widening recorded and listed active: act-in-the-world for $WIDEN_TASKS, ruling T-3800, expires $WIDEN_EXPIRES"; DONE=$((DONE+1))
    else
        say "  FAILED  delegation widen exited 0 but 'delegation list' shows no active T-3800 widening over $WIDEN_TASKS"; FAILED=$((FAILED+1))
    fi
}

head2 "30. Widen act-in-the-world for T-1632, T-2258, T-3685 under ruling T-3800, until 2027-02-15 (T-3812; operator ruling A)"
widen_t3800

# ---------------------------------------------------------------------------
# 31. Switch on per-project tmux servers on this host (T-3806; T-3552 operator ruling A 2026-10-23)
# T-3552's ruling: the host switch stays OFF until 055's cockpit reads the tl-* servers, then
# "turning the switch on is one runme action". 055 reported LIVE on .107 since 2026-11-17 11:25
# (msg de0a46c3, their T-732). This creates /etc/termlink/tmux-per-project (empty, root, 0644).
# From then on NEW TermLink tmux spawns go to tl-<slug>-<hash8> / tl-host; nothing running on the
# default server is touched or killed (T-3552 migration rule 1). Rollback: remove the file.
# Idempotent: present as a regular file -> skip. Verified on disk (regular file, mode 644).
# T-3816: the action drives the file to a DECLARED state, so a later run never re-creates a file that was
# switched off on purpose. TMUXPP_STATE=on|off below is the one line a ruling changes.
# Seams (fixtures only): RUNME_TMUXPP_FILE, RUNME_TMUXPP_STATE.
# ---------------------------------------------------------------------------
seam TMUXPP_FILE RUNME_TMUXPP_FILE "/etc/termlink/tmux-per-project"
# T-3816 operator ruling A (2026-11-17, "Okay, then do as recommend"): OFF until 055's cockpit finds claude-fw keepers
# on tl-* servers (their slice 2); then back to "on" by the same one-line change.
# T-3817: 055 T-736 LIVE (msg 473e2ab3, ~23:48 CET 2026-11-17): back to "on" under that ruling.
seam TMUXPP_STATE RUNME_TMUXPP_STATE "on"

tmux_per_project_off() {
    if [ ! -e "$TMUXPP_FILE" ]; then
        say "  skip    per-project tmux servers already off ($TMUXPP_FILE absent)"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ ! -f "$TMUXPP_FILE" ]; then
        say "  FAILED  $TMUXPP_FILE exists but is not a regular file; nothing changed"; FAILED=$((FAILED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would remove $TMUXPP_FILE: new TermLink tmux spawns go back to the default server"; DONE=$((DONE+1)); return
    fi
    rm -f "$TMUXPP_FILE" 2>/tmp/.runme-tmuxpp-err
    if [ ! -e "$TMUXPP_FILE" ]; then
        say "  OK      per-project tmux servers switched off: $TMUXPP_FILE removed; sessions already on tl-* servers keep running"; DONE=$((DONE+1))
    else
        say "  FAILED  could not remove $TMUXPP_FILE: $(tail -1 /tmp/.runme-tmuxpp-err)"; FAILED=$((FAILED+1))
    fi
}

tmux_per_project_on() {
    if [ "$TMUXPP_STATE" = "off" ]; then tmux_per_project_off; return; fi
    if [ "$TMUXPP_STATE" != "on" ]; then
        say "  FAILED  TMUXPP_STATE must be on or off, not '$TMUXPP_STATE'; nothing changed"; FAILED=$((FAILED+1)); return
    fi
    if [ -f "$TMUXPP_FILE" ]; then
        say "  skip    per-project tmux servers already on ($TMUXPP_FILE present)"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ -e "$TMUXPP_FILE" ]; then
        say "  FAILED  $TMUXPP_FILE exists but is not a regular file; nothing changed"; FAILED=$((FAILED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would create $TMUXPP_FILE (empty, 0644): new TermLink tmux spawns go to per-project servers"; DONE=$((DONE+1)); return
    fi
    if ! { mkdir -p "$(dirname "$TMUXPP_FILE")" && : > "$TMUXPP_FILE" && chmod 0644 "$TMUXPP_FILE"; } 2>/tmp/.runme-tmuxpp-err; then
        say "  FAILED  could not create $TMUXPP_FILE: $(tail -1 /tmp/.runme-tmuxpp-err)"; FAILED=$((FAILED+1)); return
    fi
    if [ -f "$TMUXPP_FILE" ] && [ "$(stat -c %a "$TMUXPP_FILE" 2>/dev/null)" = "644" ]; then
        say "  OK      per-project tmux servers switched on: $TMUXPP_FILE created (rollback: remove it); running sessions untouched"; DONE=$((DONE+1))
    else
        say "  FAILED  $TMUXPP_FILE was written but is not a mode-644 regular file"; FAILED=$((FAILED+1))
    fi
}

head2 "31. Per-project tmux servers: declared state '$TMUXPP_STATE' (T-3806 on; T-3816 rollback)"
tmux_per_project_on

# ---------------------------------------------------------------------------
# 32. Accept reviewer restatements the operator has ruled on (T-3814; AEF T-4916/T-4930)
# `fw reviewer restatement accept` is the operator's act: it refuses an agent shell and needs --i-am-human, which this
# script passes ONLY for the rows below, each a ruling recorded verbatim in its task (never on anyone's behalf for an
# unruled row). Row: <verdict id>|<task>|<ruling ref>|<criterion wording, at most 400 chars>.
#   T-2258: operator "A" 2026-11-17 on the brief recommending acceptance (reviewer V-20261117-f742f766 proposed 432
#   chars, over the 400 limit; the same meaning shortened to 364 chars, the --dry-run preview shown before the ruling).
#   T-1137: operator "A" 2026-12-24 (T-4074 decision 3) on the brief recommending acceptance of both reviewer
#   restatements (AC 2 V-20261223-be1092d2 with the reviewer's 80 % limit; AC 3 V-20261223-72c48c1d), verbatim;
#   then "A" again on the second AC 2 restatement V-20261223-89e241ca (any compressed rotated copy, not only .1.gz).
#   All three accepted (runs 20261223T234255Z, 20261224T001606Z), T-1137 closed; rows removed.
#   T-1415: operator "A" 2026-12-24 (T-4074 decision 7) on the brief recommending acceptance of both reviewer
#   restatements (AC 1 V-20261224-0c24a35b, AC 2 V-20261224-5cb856bb: drop the 7-day duration the logs cannot hold).
#   Both accepted (run 20261224T190239Z); rows removed.
#   T-2819: operator "A" 2026-12-25 (T-4074 decision 11) on the brief recommending acceptance of reviewer restatement
#   V-20261224-d07c3255 (the catch-up is done; "fresh worktree" replaced by "fresh clone"), two upstream host references accepted.
# Idempotent: a task whose criterion already carries "**Restated:** ... accepting <verdict id>" is skipped. Verified on
# disk: after accept, that line must be in the task file. Under an agent shell (CLAUDECODE=1 / AI_AGENT) -> FAILED.
# Seams (fixtures only): RUNME_RESTATE_FW (the fw that answers `reviewer restatement accept`), RUNME_RESTATE_TASKS_DIR,
# RUNME_RESTATE_ROWS (the rows; without it the fixtures would break each time a real ruling is added, T-4074).
# ---------------------------------------------------------------------------
seam RESTATE_FW RUNME_RESTATE_FW "$PROJECT_ROOT/.agentic-framework/bin/fw"
seam RESTATE_TASKS_DIR RUNME_RESTATE_TASKS_DIR "$PROJECT_ROOT/.tasks"
RESTATE_ROWS='V-20261117-f742f766|T-2258|operator A 2026-11-17 (T-3814)|[REVIEW] Fixed binary deployed to the `.107` hub and the live repro no longer hangs: `timeout -s KILL 12 termlink channel state framework:pickup --hub 192.168.10.107:9100` returns within the bound, and on a scratch topic of 1500+ posts on that hub a read right after a post, and during landing posts, returns within the bound (no probe post to `framework:pickup`).
V-20261224-d07c3255|T-2819|operator A 2026-12-25 (T-4074 decision 11)|[REVIEW] The vendored framework subset that the stale ignore rule hid is tracked in git: `git status --short .agentic-framework/` in the main checkout lists no untracked load-bearing file, `bash scripts/check-framework-tracking-drift.sh` exits 0 with no dangling references, no secret is among the tracked files, and `.agentic-framework/bin/fw bvp --quadrant hv-lc` runs from a fresh clone.
V-20261225-5f5bcf71|T-2837|operator A 2026-12-25 (T-4074 decision 15)|[REVIEW] P-043 (the T-2018 envelope) is disposed of deliberately — acted on or dropped, not left stranded: it is absent from `.context/pickup/auto-deferred/`, a disposition record in `.context/pickup/processed/` says what was done with it, and `cd /opt/termlink && bash scripts/check-pickup-deferred-freshness.sh` exits 0'
# T-1426 (operator "proceed as suggested" 2026-12-25, T-4074 decision 19). The reviewer's proposal was 1233
# characters and `restatement accept` refuses over 400 (run 20261225T182012Z), so the row carries a faithful
# 397-character form of the same check (same seven verbs, one line each, suppression); the full proposal stays
# in the verdict evidence. Reported to AEF.
# T-1633 (operator A 2026-12-25, T-4074 decision 22): 288 characters, no single quotes.
RESTATE_ROWS+=$'\n''V-20261225-d92f3e74|T-1633|operator A 2026-12-25 (T-4074 decision 22)|[REVIEW] The hub binary deployed on .122 contains the volatile-runtime-dir startup warning, .122 hub starts with TERMLINK_RUNTIME_DIR set log no such warning, and the env-unset case is proven by the runtime_dir_warn unit tests rather than by a deliberate misconfiguration of the live hub.'
RESTATE_ROWS+=$'\n''V-20261225-2e89cf0f|T-1426|operator proceed-as-suggested 2026-12-25 (T-4074 decision 19), shortened to the 400-character limit|[REVIEW] Verify the warning is informative without being noisy: each of the seven legacy verbs (remote push, event broadcast, file send, file receive, inbox status, inbox list, inbox clear), run with arguments that fail fast after the warning in an empty TERMLINK_RUNTIME_DIR, prints exactly one [DEPRECATED] line naming a replacement verb that exists, and none with TERMLINK_NO_DEPRECATION_WARN=1'

restate_done() {  # <verdict> <task>: 0 when the task file records the accepted restatement
    local f; f="$(ls "$RESTATE_TASKS_DIR"/active/"$2"-*.md "$RESTATE_TASKS_DIR"/completed/"$2"-*.md 2>/dev/null | head -1)"
    [ -n "$f" ] && grep -q "\*\*Restated:\*\*.*accepting $1" "$f"
}

restatements_accept() {
    local row v t ref text
    while IFS= read -r row; do
        [ -n "$row" ] || continue
        v="${row%%|*}"; row="${row#*|}"; t="${row%%|*}"; row="${row#*|}"; ref="${row%%|*}"; text="${row#*|}"
        if restate_done "$v" "$t"; then
            say "  skip    $t: restatement $v already accepted"; SKIPPED=$((SKIPPED+1)); continue
        fi
        if [ "$DRY_RUN" = "1" ]; then
            say "  [DRY]   would accept restatement $v for $t ($ref)"; DONE=$((DONE+1)); continue
        fi
        if [ "${CLAUDECODE:-}" = "1" ] || [ -n "${AI_AGENT:-}" ]; then
            say "  FAILED  $t: accepting a restatement is your act and this shell is an agent's; run $PROJECT_ROOT/runme.sh from your own terminal"
            FAILED=$((FAILED+1)); continue
        fi
        if ! (cd "$PROJECT_ROOT" && "$RESTATE_FW" reviewer restatement accept "$v" --text "$text" --i-am-human) > /tmp/.runme-restate-out 2>&1; then
            say "  FAILED  $t: restatement accept $v refused: $(tail -1 /tmp/.runme-restate-out)"; FAILED=$((FAILED+1)); continue
        fi
        if restate_done "$v" "$t"; then
            say "  OK      $t: restatement $v accepted ($ref); the criterion now reads the restated wording"; DONE=$((DONE+1))
        else
            say "  FAILED  $t: accept $v exited 0 but the task file has no **Restated:** line for it"; FAILED=$((FAILED+1))
        fi
    done <<< "${RUNME_RESTATE_ROWS-$RESTATE_ROWS}"
}

head2 "32. Accept the reviewer restatements you ruled on (T-3814: T-2258)"
restatements_accept

# ---------------------------------------------------------------------------
# 33. Revoke the agent keys you ruled on (T-3703, arc-011 P-15 / B-5; operator ruling A 2026-11-18)
# The hub's signed revocation list. A revocation cannot be undone: a wrongly revoked agent gets a new key and card.
# Row: <agent>|<project>|<raw 64-hex public key>|<ruling ref>|<reason>. Rows are added only for a revocation the
# operator has ruled on (a leaked key, the P-37 drill); with none, the action skips. Idempotent: the hub answers
# `already` for a listed key. Verified on disk: the hub's signed list (hub revocation show) must name the key's
# fingerprint (ed25519:<sha256 of the key>). Under an agent shell (CLAUDECODE=1 / AI_AGENT) -> FAILED.
# Seams (fixtures only): RUNME_REVOKE_TL (the termlink that answers `hub revocation`), RUNME_REVOKE_ROWS.
# ---------------------------------------------------------------------------
seam REVOKE_TL RUNME_REVOKE_TL "termlink"
seam REVOKE_ROWS RUNME_REVOKE_ROWS ""

revoke_fp() {  # <raw hex> -> ed25519:<sha256>
    python3 -c 'import hashlib,sys; print("ed25519:" + hashlib.sha256(bytes.fromhex(sys.argv[1])).hexdigest())' "$1" 2>/dev/null
}

revocations_apply() {
    local row agent project pk ref reason fp
    if [ -z "$REVOKE_ROWS" ]; then
        say "  skip    no revocation ruled on"; SKIPPED=$((SKIPPED+1)); return
    fi
    while IFS= read -r row; do
        [ -n "$row" ] || continue
        agent="${row%%|*}"; row="${row#*|}"; project="${row%%|*}"; row="${row#*|}"
        pk="${row%%|*}"; row="${row#*|}"; ref="${row%%|*}"; reason="${row#*|}"
        fp="$(revoke_fp "$pk")"
        if [ -z "$fp" ]; then
            say "  FAILED  $agent: the public key in the row is not hex"; FAILED=$((FAILED+1)); continue
        fi
        if "$REVOKE_TL" hub revocation show --json 2>/dev/null | grep_all -- "$fp"; then
            say "  skip    $agent: key $fp already revoked"; SKIPPED=$((SKIPPED+1)); continue
        fi
        if [ "$DRY_RUN" = "1" ]; then
            say "  [DRY]   would revoke $agent's key $fp ($ref)"; DONE=$((DONE+1)); continue
        fi
        if [ "${CLAUDECODE:-}" = "1" ] || [ -n "${AI_AGENT:-}" ]; then
            say "  FAILED  $agent: revoking a key is your act and this shell is an agent's; run $PROJECT_ROOT/runme.sh from your own terminal"
            FAILED=$((FAILED+1)); continue
        fi
        if ! "$REVOKE_TL" hub revocation revoke --public-key "$pk" --project "$project" --agent "$agent" --reason "$reason" --json \
                > /tmp/.runme-revoke-out 2>&1; then
            say "  FAILED  $agent: hub refused the revocation: $(tail -1 /tmp/.runme-revoke-out)"; FAILED=$((FAILED+1)); continue
        fi
        if "$REVOKE_TL" hub revocation show --json 2>/dev/null | grep_all -- "$fp"; then
            say "  OK      $agent: key $fp revoked ($ref); every receiver refuses it from its next pull"; DONE=$((DONE+1))
        else
            say "  FAILED  $agent: the revoke exited 0 but the hub's signed list does not name $fp"; FAILED=$((FAILED+1))
        fi
    done <<< "$REVOKE_ROWS"
}

head2 "33. Revoke the agent keys you ruled on (T-3703)"
revocations_apply

# ---------------------------------------------------------------------------
# 44. Delete the leftover refs/replace refs in this repository (T-1799; operator ruling A 2026-12-24 via T-4074)
# A filter-repo run on 2026-06-08 left 690 refs/replace/* refs. They no longer anchor the leaked-token blobs (both
# absent), but T-1799's own check requires 0. Deleting them is local only: no commit, branch or tag changes, and
# nothing is pushed. Idempotent: 0 refs -> skip. Verified on disk: the count must be 0 afterwards, else FAILED.
# Seam (fixtures only): RUNME_REPLACE_REPO (the repository to clean).
# ---------------------------------------------------------------------------
seam REPLACE_REPO RUNME_REPLACE_REPO "$PROJECT_ROOT"

replace_refs_count() { git -C "$REPLACE_REPO" for-each-ref refs/replace 2>/dev/null | wc -l | tr -d ' '; }

replace_refs_delete() {
    local n after
    if ! git -C "$REPLACE_REPO" rev-parse --git-dir >/dev/null 2>&1; then
        say "  FAILED  $REPLACE_REPO is not a git repository (could not look)"; FAILED=$((FAILED+1)); return
    fi
    n="$(replace_refs_count)"
    if [ "$n" = "0" ]; then
        say "  skip    no refs/replace refs left in $REPLACE_REPO"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would delete $n refs/replace refs in $REPLACE_REPO (local only, nothing pushed)"; DONE=$((DONE+1)); return
    fi
    git -C "$REPLACE_REPO" for-each-ref --format='delete %(refname)' refs/replace \
        | git -C "$REPLACE_REPO" update-ref --stdin > /tmp/.runme-replace-out 2>&1
    after="$(replace_refs_count)"
    if [ "$after" = "0" ]; then
        say "  OK      deleted $n refs/replace refs in $REPLACE_REPO; 0 left (T-1799's check now holds)"; DONE=$((DONE+1))
    else
        say "  FAILED  $after of $n refs/replace refs still present after the delete: $(tail -1 /tmp/.runme-replace-out)"; FAILED=$((FAILED+1))
    fi
}

head2 "44. Delete the leftover refs/replace refs (T-1799; operator ruling A)"
replace_refs_delete

# ---------------------------------------------------------------------------
# 45. One-use MCP egress approvals the operator ruled on (T-5394 gate; first use T-1415, operator ruling B 2026-12-24)
# `fw egress approve` is the operator's act and refuses an agent shell. Each row allows ONE call of the tool whose
# input contains the target text. Row: <tool>|<target>|<reason, which names the ruling>. Idempotent: an approval for
# the same tool and target that is still open, or already used under the same reason, is a skip (a re-run never
# re-opens a spent approval). Verified on disk: `fw egress list` must show the approval open, else FAILED.
# Under an agent shell (CLAUDECODE=1 / AI_AGENT) -> FAILED. Seams (fixtures only): RUNME_EGRESS_FW, RUNME_EGRESS_ROWS.
# ---------------------------------------------------------------------------
seam EGRESS_FW RUNME_EGRESS_FW "$PROJECT_ROOT/.agentic-framework/bin/fw"
# Round 1 (run 20261224T203002Z): both approvals were spent on calls the hubs refused, because the agent passed
# scope 'observe' and hub.capabilities requires 'execute' (-32010); nothing was read. Round 2 rows below, distinct
# reasons so the used round-1 approvals do not make them skip.
EGRESS_ROWS_REAL='mcp__termlink__termlink_remote_call|192.168.10.121:9100|T-1415 AC1 round 2 (operator B 2026-12-24): hub.capabilities at execute scope on ring20-dashboard .121
mcp__termlink__termlink_remote_call|192.168.10.122:9100|T-1415 AC1 round 2 (operator B 2026-12-24): hub.capabilities at execute scope on ring20-management .122'

egress_line() {  # <tool> <target> <status regex> [reason]: 0 when `fw egress list` has such a row
    "$EGRESS_FW" egress list 2>/dev/null | grep -F -- "$1" | grep -F -- "target=$2 " \
        | grep -E -- "^[^ ]+  ($3) " | { if [ -n "${4:-}" ]; then grep -F -- "$4"; else cat; fi; } | grep_all .
}

egress_approve_rows() {
    local row tool target reason
    while IFS= read -r row; do
        [ -n "$row" ] || continue
        tool="${row%%|*}"; row="${row#*|}"; target="${row%%|*}"; reason="${row#*|}"
        if egress_line "$tool" "$target" "open"; then
            say "  skip    $tool for $target: an open approval is already recorded"; SKIPPED=$((SKIPPED+1)); continue
        fi
        if egress_line "$tool" "$target" "used" "$reason"; then
            say "  skip    $tool for $target: approved and already used ($reason)"; SKIPPED=$((SKIPPED+1)); continue
        fi
        if [ "$DRY_RUN" = "1" ]; then
            say "  [DRY]   would approve ONE use of $tool for $target ($reason)"; DONE=$((DONE+1)); continue
        fi
        if [ "${CLAUDECODE:-}" = "1" ] || [ -n "${AI_AGENT:-}" ]; then
            say "  FAILED  $tool for $target: an egress approval is your act and this shell is an agent's; run $PROJECT_ROOT/runme.sh from your own terminal"
            FAILED=$((FAILED+1)); continue
        fi
        if ! "$EGRESS_FW" egress approve "$tool" --target "$target" --reason "$reason" > /tmp/.runme-egress-out 2>&1; then
            say "  FAILED  $tool for $target: approve refused: $(tail -1 /tmp/.runme-egress-out)"; FAILED=$((FAILED+1)); continue
        fi
        if egress_line "$tool" "$target" "open"; then
            say "  OK      ONE use of $tool approved for $target ($reason)"; DONE=$((DONE+1))
        else
            say "  FAILED  $tool for $target: approve exited 0 but fw egress list shows no open approval"; FAILED=$((FAILED+1))
        fi
    done <<< "${RUNME_EGRESS_ROWS-$EGRESS_ROWS_REAL}"
}

head2 "45. One-use MCP egress approvals you ruled on (T-5394; T-1415 ruling B)"
egress_approve_rows

# ---------------------------------------------------------------------------
# 46. T-1415 AC 2 evidence from YOUR run: `termlink fleet doctor --legacy-usage --json` (operator ruling B 2026-12-24)
# The independent reviewer (codex seat) asks for this output obtained by the operator, not by an agent. Read-only.
# Prints one line per production hub (.107, .121, .122) into this log and keeps the raw JSON at $LEGACY_OUT.
# OK only when each of the three reports audit_present true and total_legacy 0; FAILED naming any hub that is absent,
# unaudited or non-zero. Runs once: skip when $LEGACY_OUT exists. Seams: RUNME_LEGACY_TL, RUNME_LEGACY_OUT.
# ---------------------------------------------------------------------------
seam LEGACY_TL RUNME_LEGACY_TL "termlink"
seam LEGACY_OUT RUNME_LEGACY_OUT "$PROJECT_ROOT/.context/working/t1415-legacy-usage-operator.json"

legacy_usage_report() {
    if [ -s "$LEGACY_OUT" ]; then
        say "  skip    legacy-usage evidence already taken: $LEGACY_OUT"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would run $LEGACY_TL fleet doctor --legacy-usage --json and record it at $LEGACY_OUT"; DONE=$((DONE+1)); return
    fi
    local raw verdict
    raw="$(timeout 180 "$LEGACY_TL" fleet doctor --legacy-usage --json 2>/dev/null | sed -n '/^{/,$p')"
    verdict="$(printf '%s' "$raw" | python3 -c '
import json, sys
try:
    d = json.load(sys.stdin)
except Exception as e:
    print("BAD could not parse the output: %s" % e); sys.exit(0)
want = ["192.168.10.107:9100", "192.168.10.121:9100", "192.168.10.122:9100"]
by = {h.get("address"): h for h in d.get("hubs", [])}
bad = []
for a in want:
    h = by.get(a)
    if not h:
        print("LINE %s absent from the output" % a); bad.append(a); continue
    lu = h.get("legacy_usage") or {}
    print("LINE %s %s %s total_legacy=%s audit_present=%s last_legacy_ts_ms=%s window_seconds=%s" % (
        a, h.get("hub"), h.get("hub_version"), lu.get("total_legacy"), lu.get("audit_present"),
        lu.get("last_legacy_ts_ms"), lu.get("window_seconds")))
    if lu.get("total_legacy") != 0 or lu.get("audit_present") is not True:
        bad.append(a)
print("BAD " + " ".join(bad) if bad else "GOOD")
')"
    printf '%s\n' "$verdict" | sed -n 's/^LINE /  hub     /p' | while IFS= read -r l; do say "$l"; done
    case "$(printf '%s\n' "$verdict" | tail -1)" in
        GOOD)
            printf '%s\n' "$raw" > "$LEGACY_OUT"
            say "  OK      .107, .121 and .122 report total_legacy 0 with audit present; raw output kept at $LEGACY_OUT"; DONE=$((DONE+1)) ;;
        *)
            say "  FAILED  legacy-usage check: $(printf '%s\n' "$verdict" | tail -1 | sed 's/^BAD //') (nothing recorded)"; FAILED=$((FAILED+1)) ;;
    esac
}

head2 "46. T-1415 bake metric from your run: fleet doctor --legacy-usage (operator ruling B)"
legacy_usage_report

# ---------------------------------------------------------------------------
# 47. Record Human ticks the operator ruled are his (`human_ac_ticks.py ack`, T-3695 provenance ledger)
# T-2837 (operator ruling A 2026-12-25, T-4074 decision 16): the reviewer's green verdict ticked Human AC 1 at close,
# but the framework wrote its **Reviewer verdict:** note below a run of '#' template lines, where the tick detector
# stops reading, so the pre-push audit saw an unprovenanced tick. The operator chose to record the tick as his.
# Row: <task>|<ac number>|<reason>. Idempotent: skip when the ledger already has an operator-ack row for the task.
# Verified: `human_ac_ticks.py audit` must no longer name the task, else FAILED. Agent shell -> FAILED.
# Seams (fixtures only): RUNME_ACK_PY, RUNME_ACK_LEDGER, RUNME_ACK_ROWS.
# ---------------------------------------------------------------------------
seam ACK_PY RUNME_ACK_PY "$PROJECT_ROOT/.agentic-framework/lib/human_ac_ticks.py"
seam ACK_LEDGER RUNME_ACK_LEDGER "$PROJECT_ROOT/.context/reviews/human-ac-ticks.jsonl"
ACK_ROWS_REAL='T-2837|1|operator A 2026-12-25 (T-4074 decision 16): the reviewer-green tick recorded as the operator'"'"'s'

ack_recorded() {  # <task>: 0 when the ledger holds an operator-ack row for the task
    [ -f "$ACK_LEDGER" ] && grep -F -- "\"task\": \"$1\"" "$ACK_LEDGER" | grep_all -F -- '"operator-ack"'
}

human_ac_acks() {
    local row task ac reason
    while IFS= read -r row; do
        [ -n "$row" ] || continue
        task="${row%%|*}"; row="${row#*|}"; ac="${row%%|*}"; reason="${row#*|}"
        if ack_recorded "$task"; then
            say "  skip    $task Human AC $ac: an operator-ack row is already in the ledger"; SKIPPED=$((SKIPPED+1)); continue
        fi
        if [ "$DRY_RUN" = "1" ]; then
            say "  [DRY]   would record $task Human AC $ac as your tick ($reason)"; DONE=$((DONE+1)); continue
        fi
        if [ "${CLAUDECODE:-}" = "1" ] || [ -n "${AI_AGENT:-}" ]; then
            say "  FAILED  $task Human AC $ac: recording a Human tick is your act and this shell is an agent's; run $PROJECT_ROOT/runme.sh from your own terminal"
            FAILED=$((FAILED+1)); continue
        fi
        if ! (cd "$PROJECT_ROOT" && python3 "$ACK_PY" ack "$task" --ac "$ac") > /tmp/.runme-ack-out 2>&1; then
            say "  FAILED  $task Human AC $ac: ack refused: $(tail -1 /tmp/.runme-ack-out)"; FAILED=$((FAILED+1)); continue
        fi
        (cd "$PROJECT_ROOT" && python3 "$ACK_PY" audit) > /tmp/.runme-ack-audit 2>&1
        if ! ack_recorded "$task"; then
            say "  FAILED  $task Human AC $ac: ack exited 0 but the ledger has no operator-ack row"; FAILED=$((FAILED+1))
        elif grep_all -F -- "FAIL $task " /tmp/.runme-ack-audit; then
            say "  FAILED  $task Human AC $ac: recorded, but the tick audit still names $task (/tmp/.runme-ack-audit)"; FAILED=$((FAILED+1))
        else
            say "  OK      $task Human AC $ac recorded as your tick; the tick audit no longer names it ($reason)"; DONE=$((DONE+1))
        fi
    done <<< "${RUNME_ACK_ROWS-$ACK_ROWS_REAL}"
}

head2 "47. Record Human ticks you ruled are yours (T-2837; operator ruling A)"
human_ac_acks

# ---------------------------------------------------------------------------
# 48. Remove the unlocked duplicate pickup cron (T-2870; operator ruling A 2026-12-26, T-4074 decision 26)
# Two crons ran `fw pickup process` for this project every minute and raced (duplicate tasks, T-2870). Since
# 2026-10-23 the audit crontab carries the job wrapped in `flock -n /var/lock/agentic-pickup-termlink.lock`
# (proven in the field: runs every minute). The April file /etc/cron.d/agentic-pickup-termlink still runs an
# UNLOCKED copy. This removes that file, after a backup, ONLY when the locked replacement is installed.
# Idempotent: file absent and the lock check green -> skip. Verified: file gone, backup present, and
# scripts/check-pickup-cron-lock.sh exits 0; else FAILED. Agent shell -> FAILED.
# Seams (fixtures only): RUNME_PC_FILE, RUNME_PC_AUDIT, RUNME_PC_BACKUP, RUNME_PC_CHECK, RUNME_PC_RELOAD.
# ---------------------------------------------------------------------------
seam PC_FILE RUNME_PC_FILE "/etc/cron.d/agentic-pickup-termlink"
seam PC_AUDIT RUNME_PC_AUDIT "/etc/cron.d/agentic-audit-termlink"
seam PC_BACKUP RUNME_PC_BACKUP "/root/agentic-pickup-termlink.bak"
seam PC_CHECK RUNME_PC_CHECK "$PROJECT_ROOT/scripts/check-pickup-cron-lock.sh"
seam PC_RELOAD RUNME_PC_RELOAD "systemctl reload cron"

pickup_cron_dedupe() {
    if [ ! -e "$PC_FILE" ]; then
        if bash "$PC_CHECK" > /tmp/.runme-pc-check 2>&1; then
            say "  skip    $PC_FILE already removed; every pickup cron line is locked"; SKIPPED=$((SKIPPED+1))
        else
            say "  FAILED  $PC_FILE is gone but the lock check still fires: $(head -2 /tmp/.runme-pc-check | tail -1)"; FAILED=$((FAILED+1))
        fi
        return
    fi
    if ! grep -F 'pickup process' "$PC_AUDIT" 2>/dev/null | grep -F 'flock -n /var/lock/agentic-pickup-termlink.lock' | grep_all -E '^\* \* \* \* \* '; then
        say "  FAILED  the locked every-minute pickup line is not in $PC_AUDIT; $PC_FILE is kept (nothing would replace it)"; FAILED=$((FAILED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would back up $PC_FILE to $PC_BACKUP, remove it, reload cron and verify the lock check"; DONE=$((DONE+1)); return
    fi
    if [ "${CLAUDECODE:-}" = "1" ] || [ -n "${AI_AGENT:-}" ]; then
        say "  FAILED  removing a system cron file is your act and this shell is an agent's; run $PROJECT_ROOT/runme.sh from your own terminal"
        FAILED=$((FAILED+1)); return
    fi
    local bak="$PC_BACKUP"
    [ -e "$bak" ] && ! cmp -s "$PC_FILE" "$bak" && bak="$PC_BACKUP.$(date -u +%Y%m%dT%H%M%SZ)"
    if ! cp -p "$PC_FILE" "$bak"; then say "  FAILED  could not back up $PC_FILE to $bak; nothing removed"; FAILED=$((FAILED+1)); return; fi
    rm -f "$PC_FILE"
    $PC_RELOAD > /tmp/.runme-pc-reload 2>&1 || say "  note    cron reload reported: $(tail -1 /tmp/.runme-pc-reload) (cron re-reads /etc/cron.d each minute anyway)"
    if [ -e "$PC_FILE" ] || [ ! -s "$bak" ]; then
        say "  FAILED  $PC_FILE still present or backup $bak missing"; FAILED=$((FAILED+1))
    elif ! bash "$PC_CHECK" > /tmp/.runme-pc-check 2>&1; then
        say "  FAILED  removed $PC_FILE (backup $bak) but the lock check still fires: $(head -2 /tmp/.runme-pc-check | tail -1)"; FAILED=$((FAILED+1))
    else
        say "  OK      removed the unlocked $PC_FILE (backup $bak); every pickup cron line is now locked"; DONE=$((DONE+1))
    fi
}

head2 "48. Remove the unlocked duplicate pickup cron (T-2870; operator ruling A)"
pickup_cron_dedupe

# ---------------------------------------------------------------------------
# 49. Apply the operator's recorded review-queue rulings (T-2940; operator ruling A 2026-12-26, T-4074 decision 33)
# On 2026-12-12 the operator ruled 31 tasks "approve" (docs/reports/T-2940-review-queue-groups.md, Rulings
# table). They are work-completed and wait only on Human ticks, which were never made. This ticks exactly the
# ruled boxes through Watchtower's own tick endpoint (POST /api/task/<id>/toggle-ac with the page's CSRF token),
# so each tick carries the same provenance record a click does (via=watchtower), then finalizes a task whose
# Human boxes are all ticked. Row: <task>|<boxes: all | comma list of Human ordinals>|<ruling ref>.
# Idempotent: a box already ticked is never toggled (toggle would UNtick it); a closed task is a skip.
# Verified on disk after each tick and after finalizing; any mismatch is FAILED. Agent shell -> FAILED.
# Seams (fixtures only): RUNME_RT_ROWS, RUNME_WT_URL, RUNME_WT_CURL.
# ---------------------------------------------------------------------------
seam WT_URL RUNME_WT_URL "$(cat "$PROJECT_ROOT/.context/working/watchtower.url" 2>/dev/null)"
seam WT_CURL RUNME_WT_CURL "curl"
RT_ROWS_REAL='T-1502|all|group A
T-1529|all|group A
T-1530|all|group A
T-1531|all|group A
T-1532|all|group A
T-1533|all|group A
T-1534|all|group A
T-1535|all|group A
T-1536|all|group A
T-1537|all|group A
T-1570|all|group A
T-2209|all|group A
T-1417|all|group B
T-1435|all|group B
T-1695|1|group B (AC1 only; AC2 revoke-the-PAT stays the operator'"'"'s)
T-1795|all|group B
T-2297|all|group B
T-3337|all|group B
T-2014|all|group C
T-2015|all|group C
T-2016|all|group C
T-3139|all|group C
T-2210|all|group D part 1
T-2402|all|group D part 1
T-2409|all|group D part 1
T-2211|all|group D part 1
T-2839|all|group D part 1
T-2861|all|group D (T-2861 checked, holds)
T-2709|all|group D2 T-2709 option A
T-2385|all|group D1 T-2385 option B'

rt_boxes() {  # <task file>: one line per Human box, "<ordinal> <body line index> <x| >"
    python3 - "$1" <<'PY'
import re, sys
t = open(sys.argv[1]).read()
m = re.match(r"^---\n.*?\n---\n", t, re.S)
body = t[m.end():] if m else ""
n, inh = 0, False
for i, line in enumerate(body.split("\n")):
    if line.startswith("### Human"):
        inh = True; continue
    if inh and (line.startswith("## ") or line.startswith("### ")):
        inh = False
    mm = re.match(r"^- \[([ xX])\] ", line)
    if inh and mm:
        n += 1
        print(n, i, "x" if mm.group(1) in "xX" else "-")
PY
}

review_rulings_apply() {
    local row id spec ref f done_f want ord idx st tok jar resp nt nopen
    while IFS= read -r row; do
        [ -n "$row" ] || continue
        id="${row%%|*}"; row="${row#*|}"; spec="${row%%|*}"; ref="${row#*|}"
        done_f=$(ls "$TASKS_DIR"/completed/"$id"-*.md 2>/dev/null | head -1)
        if [ -n "$done_f" ]; then say "  skip    $id already closed"; SKIPPED=$((SKIPPED+1)); continue; fi
        f=$(ls "$TASKS_DIR"/active/"$id"-*.md 2>/dev/null | head -1)
        if [ -z "$f" ]; then say "  FAILED  $id is in neither active/ nor completed/"; FAILED=$((FAILED+1)); continue; fi
        want=""   # body line indices still to tick
        while read -r ord idx st; do
            [ -n "$ord" ] || continue
            if [ "$spec" = all ] || [[ ",$spec," == *",$ord,"* ]]; then [ "$st" = "-" ] && want="$want $idx"; fi
        done < <(rt_boxes "$f")
        nopen=$(rt_boxes "$f" | grep -c ' -$')
        if [ -z "${want// /}" ] && [ "$nopen" -gt 0 ]; then
            say "  skip    $id: the ruled box(es) are ticked; $nopen Human box(es) stay yours ($ref)"; SKIPPED=$((SKIPPED+1)); continue
        fi
        if [ "$DRY_RUN" = "1" ]; then
            say "  [DRY]   would tick $id Human box(es) [$spec] via Watchtower and finalize if none is left ($ref)"; DONE=$((DONE+1)); continue
        fi
        if [ "${CLAUDECODE:-}" = "1" ] || [ -n "${AI_AGENT:-}" ]; then
            say "  FAILED  $id: ticking a Human box is your act and this shell is an agent's; run $PROJECT_ROOT/runme.sh from your own terminal"
            FAILED=$((FAILED+1)); continue
        fi
        if [ -n "${want// /}" ]; then
            if [ -z "$WT_URL" ]; then say "  FAILED  $id: no Watchtower URL (.context/working/watchtower.url)"; FAILED=$((FAILED+1)); continue; fi
            jar=$(mktemp)
            tok=$($WT_CURL -s -c "$jar" -b "$jar" "$WT_URL/tasks/$id" | grep -oE 'name="csrf-token" content="[0-9a-f]+"' | head -1 | sed -E 's/.*content="([0-9a-f]+)"/\1/')
            if [ -z "$tok" ]; then say "  FAILED  $id: could not read the CSRF token from $WT_URL/tasks/$id"; FAILED=$((FAILED+1)); rm -f "$jar"; continue; fi
            nt=0
            for idx in $want; do
                resp=$($WT_CURL -s -c "$jar" -b "$jar" -H "X-CSRF-Token: $tok" --data-urlencode "line=$idx" "$WT_URL/api/task/$id/toggle-ac")
                case "$resp" in *checked*) nt=$((nt+1)) ;; *) say "  FAILED  $id: Watchtower refused the tick on body line $idx: ${resp:0:120}"; FAILED=$((FAILED+1)); continue 2 ;; esac
            done
            rm -f "$jar"
            # verify on disk: every ruled box now ticked
            while read -r ord idx st; do
                if { [ "$spec" = all ] || [[ ",$spec," == *",$ord,"* ]]; } && [ "$st" = "-" ]; then
                    say "  FAILED  $id: box $ord still unticked on disk after Watchtower answered"; FAILED=$((FAILED+1)); continue 2
                fi
            done < <(rt_boxes "$f")
        fi
        nopen=$(rt_boxes "$f" | grep -c ' -$')
        if [ "$nopen" -gt 0 ]; then
            say "  OK      $id: ruled box(es) [$spec] ticked via Watchtower; $nopen Human box(es) stay yours ($ref)"; DONE=$((DONE+1)); continue
        fi
        "$FW" task update "$id" --status work-completed --reason "operator ruling 2026-12-12 ($ref), applied by runme 49 (T-2940 A)" > /tmp/.runme-rt-"$id" 2>&1
        done_f=$(ls "$TASKS_DIR"/completed/"$id"-*.md 2>/dev/null | head -1)
        if [ -n "$done_f" ] && grep -q '^status: work-completed' "$done_f"; then
            say "  OK      $id: ticked via Watchtower and closed ($ref)"; DONE=$((DONE+1))
        else
            say "  FAILED  $id: boxes ticked but the close did not land in completed/ (fw output: /tmp/.runme-rt-$id)"; FAILED=$((FAILED+1))
        fi
    done <<< "${RUNME_RT_ROWS-$RT_ROWS_REAL}"
}

head2 "49. Apply your recorded review-queue rulings (T-2940; operator ruling A)"
review_rulings_apply

# ---------------------------------------------------------------------------
# 50. Hand the seven bug-waiting review tasks to the agent (T-2940; operator ruling A 2026-12-27, decision R1)
# T-1486/1487/1489/1498/1557/1558/1559 are built and wait only on agent bug tasks T-4080 (full-screen
# redraw) and T-4081 (no presence heartbeats). Human ownership is protected (R-033): only the operator
# may hand it over, so this runs `fw task update <id> --owner agent --i-am-human` from his terminal.
# Idempotent: owner already agent (or task closed) -> skip. Verified on disk; agent shell -> FAILED.
# Seam (fixtures only): RUNME_OH_ROWS.
# ---------------------------------------------------------------------------
OH_ROWS_REAL='T-1486 T-1487 T-1489 T-1498 T-1557 T-1558 T-1559'

owner_handover() {
    local id f
    for id in ${RUNME_OH_ROWS-$OH_ROWS_REAL}; do
        if ls "$TASKS_DIR"/completed/"$id"-*.md >/dev/null 2>&1; then say "  skip    $id already closed"; SKIPPED=$((SKIPPED+1)); continue; fi
        f=$(ls "$TASKS_DIR"/active/"$id"-*.md 2>/dev/null | head -1)
        if [ -z "$f" ]; then say "  FAILED  $id is in neither active/ nor completed/"; FAILED=$((FAILED+1)); continue; fi
        if grep -q '^owner: agent' "$f"; then say "  skip    $id already owned by the agent"; SKIPPED=$((SKIPPED+1)); continue; fi
        if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would hand $id to the agent (T-2940 R1)"; DONE=$((DONE+1)); continue; fi
        if [ "${CLAUDECODE:-}" = "1" ] || [ -n "${AI_AGENT:-}" ]; then
            say "  FAILED  $id: handing over a human-owned task is your act and this shell is an agent's; run $PROJECT_ROOT/runme.sh from your own terminal"
            FAILED=$((FAILED+1)); continue
        fi
        "$FW" task update "$id" --owner agent --i-am-human --reason "operator ruling A 2026-12-27 (T-2940 R1): waits only on agent bug tasks T-4080/T-4081" > /tmp/.runme-oh-"$id" 2>&1
        if grep -q '^owner: agent' "$f"; then
            say "  OK      $id handed to the agent"; DONE=$((DONE+1))
        else
            say "  FAILED  $id: owner is still not agent on disk (fw output: /tmp/.runme-oh-$id)"; FAILED=$((FAILED+1))
        fi
    done
}

head2 "50. Hand the seven bug-waiting review tasks to the agent (T-2940; your ruling A)"
owner_handover

# ---------------------------------------------------------------------------
# 51. Restore the four subscription review seats under estate ring20 (T-4099; operator ruling RS-1 A 2026-12-27)
# be.122 (AEF T-3773) keeps only generic seats in the vendored policy/review-backends.yaml; codex,
# antigravity, opencode and mistral-vibe are declared per estate in .context/estate/review-backends.yaml.
# We had none, so rung-5 panels went single-vendor. This copies the four entries VERBATIM from the
# be.101 registry (commit 5a764a3ab, the last vendored copy that carried them), adds `estate: ring20`
# (top level and per entry, AEF msg eae31dfd), sets ESTATE, commits and pushes. Verified after:
# the file parses with exactly those four ids bound to ring20, ESTATE reads ring20, the file is
# committed (the resolver reads the registry AS COMMITTED), and kind-vendors lists the four vendors.
# Idempotent: all of that already true -> skip. Agent shell -> FAILED (declaring review backends is the
# operator's act: `fw review backend add` takes --i-am-human).
# Seams (fixtures only): RUNME_ES_FILE, RUNME_ES_SRC, RUNME_ES_FWYAML, RUNME_ES_CONFIG, RUNME_ES_COMMIT,
#   RUNME_ES_COMMITTED, RUNME_ES_TRACKED, RUNME_ES_KV, RUNME_ES_PUSH, RUNME_ES_PUSHED, RUNME_ES_ADD.
# ---------------------------------------------------------------------------
ES_ID="ring20"
ES_IDS="codex antigravity opencode mistral-vibe"
ES_WANT="codex:openai antigravity:google opencode:zai vibe:mistral"
seam ES_FILE RUNME_ES_FILE "$PROJECT_ROOT/.context/estate/review-backends.yaml"
seam ES_SRC RUNME_ES_SRC "git -C $PROJECT_ROOT show 5a764a3ab:.agentic-framework/policy/review-backends.yaml"
seam ES_FWYAML RUNME_ES_FWYAML "$PROJECT_ROOT/.framework.yaml"
seam ES_CONFIG RUNME_ES_CONFIG "$FW config set ESTATE"
seam ES_COMMIT RUNME_ES_COMMIT "$FW git commit -m"
seam ES_COMMITTED RUNME_ES_COMMITTED "git -C $PROJECT_ROOT diff --quiet HEAD --"
seam ES_TRACKED RUNME_ES_TRACKED "git -C $PROJECT_ROOT ls-files --error-unmatch --"
seam ES_KV RUNME_ES_KV "python3 $PROJECT_ROOT/.agentic-framework/lib/verdict_ledger.py kind-vendors"
seam ES_PUSH RUNME_ES_PUSH "git -C $PROJECT_ROOT push origin main"
seam ES_PUSHED RUNME_ES_PUSHED "git -C $PROJECT_ROOT log -1 --format=%H origin/main --"
seam ES_ADD RUNME_ES_ADD "git -C $PROJECT_ROOT add --"

es_file_ok() {  # the estate file parses, holds exactly ES_IDS, each and the file bound to ES_ID
    python3 - "$ES_FILE" "$ES_ID" "$ES_IDS" <<'PY' 2>/dev/null
import sys, yaml
f, est, ids = sys.argv[1], sys.argv[2], sys.argv[3].split()
d = yaml.safe_load(open(f)) or {}
b = d.get("backends") or []
ok = d.get("estate") == est and sorted(e.get("id") for e in b) == sorted(ids) and all(e.get("estate") == est for e in b)
sys.exit(0 if ok else 1)
PY
}
es_estate_ok() { grep -qE "^ESTATE:[[:space:]]*[\"']?$ES_ID[\"']?[[:space:]]*$" "$ES_FWYAML" 2>/dev/null; }
es_vendors_ok() {  # every kind:vendor in ES_WANT appears in kind-vendors
    local kv w; kv=$($ES_KV 2>/dev/null) || return 1
    for w in $ES_WANT; do printf '%s\n' "$kv" | grep -qx "${w%%:*} ${w#*:}" || return 1; done
}
# Committed = tracked (an untracked file passes `diff --quiet HEAD`) and no change against HEAD.
es_committed() { $ES_TRACKED "$ES_FILE" >/dev/null 2>&1 && $ES_COMMITTED "$ES_FILE" "$ES_FWYAML" >/dev/null 2>&1; }
es_pushed() { [ -n "$($ES_PUSHED "$ES_FILE" 2>/dev/null)" ]; }   # origin/main has a commit touching the file

estate_seats_restore() {
    if [ -e "$ES_FILE" ] && es_file_ok && es_estate_ok && es_committed && es_vendors_ok; then
        if es_pushed; then
            say "  skip    estate $ES_ID already declares $ES_IDS (committed, pushed; kind-vendors lists all four)"; SKIPPED=$((SKIPPED+1)); return
        fi
        if [ "$DRY_RUN" = "1" ]; then say "  [DRY]   would push the committed estate file to origin"; DONE=$((DONE+1)); return; fi
        if $ES_PUSH > /tmp/.runme-es-push 2>&1 && es_pushed; then
            say "  OK      estate $ES_ID seats were committed; pushed to origin now"; DONE=$((DONE+1))
        else
            say "  FAILED  the estate file is committed but the push to origin did not take (log: /tmp/.runme-es-push)"; FAILED=$((FAILED+1))
        fi
        return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would write $ES_FILE (codex, antigravity, opencode, mistral-vibe verbatim from be.101, estate $ES_ID), set ESTATE $ES_ID, commit, push"; DONE=$((DONE+1)); return
    fi
    if [ "${CLAUDECODE:-}" = "1" ] || [ -n "${AI_AGENT:-}" ]; then
        say "  FAILED  declaring review backends is your act and this shell is an agent's; run $PROJECT_ROOT/runme.sh from your own terminal"
        FAILED=$((FAILED+1)); return
    fi
    local src tmp
    src=$($ES_SRC 2>/dev/null)
    if [ -z "$src" ]; then say "  FAILED  could not read the be.101 registry ($ES_SRC)"; FAILED=$((FAILED+1)); return; fi
    tmp=$(mktemp)
    if ! printf '%s\n' "$src" | python3 -c '
import re, sys
est, ids = sys.argv[1], sys.argv[2].split()
lines = sys.stdin.read().split("\n")
starts = [i for i, l in enumerate(lines) if re.match(r"^  - id: ", l)]
blocks = {}
for n, s in enumerate(starts):
    e = starts[n + 1] if n + 1 < len(starts) else len(lines)
    while e > s and not lines[e - 1].strip():
        e -= 1
    bid = lines[s].split(":", 1)[1].strip().strip("\"\x27")
    blocks[bid] = lines[s:e]
missing = [i for i in ids if i not in blocks]
if missing:
    sys.exit("missing in the be.101 registry: " + " ".join(missing))
out = ["# Estate review backends for estate %s (T-4099, operator ruling RS-1 A 2026-12-27)." % est,
       "# Copied VERBATIM from the be.101 vendored policy/review-backends.yaml (commit 5a764a3ab), the last",
       "# vendored copy that carried them; AEF T-3773 moved subscription seats out of the vendored registry.",
       "# Never vendored; the resolver reads this file AS COMMITTED (lib/review_cost.py).",
       "estate: %s" % est, "backends:"]
for i in ids:
    b = blocks[i]
    out += [b[0], "    estate: %s" % est] + b[1:] + [""]
print("\n".join(out).rstrip("\n"))
' "$ES_ID" "$ES_IDS" > "$tmp" 2>/tmp/.runme-es-err; then
        say "  FAILED  could not extract the four entries: $(tail -1 /tmp/.runme-es-err)"; FAILED=$((FAILED+1)); rm -f "$tmp"; return
    fi
    mkdir -p "$(dirname "$ES_FILE")"
    mv "$tmp" "$ES_FILE"
    if ! es_file_ok; then say "  FAILED  $ES_FILE was written but does not hold exactly $ES_IDS bound to $ES_ID"; FAILED=$((FAILED+1)); return; fi
    es_estate_ok || $ES_CONFIG "$ES_ID" > /tmp/.runme-es-config 2>&1
    if ! es_estate_ok; then say "  FAILED  ESTATE is not $ES_ID in $ES_FWYAML after setting it (log: /tmp/.runme-es-config)"; FAILED=$((FAILED+1)); return; fi
    if ! es_committed; then
        $ES_ADD "$ES_FILE" "$ES_FWYAML" >/dev/null 2>&1 || true
        $ES_COMMIT "T-4099: estate $ES_ID review seats restored (codex, antigravity, opencode, mistral-vibe verbatim from be.101; operator RS-1 A; runme 51)" > /tmp/.runme-es-commit 2>&1
    fi
    if ! es_committed; then say "  FAILED  $ES_FILE or ESTATE is not committed (log: /tmp/.runme-es-commit)"; FAILED=$((FAILED+1)); return; fi
    if ! es_vendors_ok; then say "  FAILED  committed, but kind-vendors does not list $ES_WANT"; FAILED=$((FAILED+1)); return; fi
    if ! { $ES_PUSH > /tmp/.runme-es-push 2>&1 && es_pushed; }; then
        say "  FAILED  seats restored and committed, but the push to origin did not take (log: /tmp/.runme-es-push); re-run to retry"; FAILED=$((FAILED+1)); return
    fi
    say "  OK      estate $ES_ID declares codex, antigravity, opencode, mistral-vibe; ESTATE set, committed, pushed; kind-vendors lists openai, google, zai, mistral"; DONE=$((DONE+1))
}

head2 "51. Restore the four subscription review seats under estate ring20 (T-4099; your ruling RS-1 A)"
estate_seats_restore

# ---------------------------------------------------------------------------
# 52. Caller check to LOG on the .107 hub, with the shared host key listed (T-4097 AC3 soak)
# The hub binary from action 4 (restarted by action 5) can record, per state-changing call, which
# agent signed it and whether that matches its key card (design note T-4097 §12). LOG ONLY: it
# refuses nothing; `enforce` is not built and runs as log. This writes two files in the hub's
# runtime dir, which the hub reads per call (no restart): `caller-check` = log, and
# `caller-check-shared-keys` = the host key fingerprints (a call signed by one is `shared-key`:
# valid signature, no identity above the host). Verified through the hub's own report
# (`termlink hub caller-check --json`): mode log, shared_keys = the number listed.
# Idempotent: both files as wanted and the report agrees -> skip. A hub that does not serve the
# report yet (action 5 did not restart it onto the new binary) -> FAILED, nothing written.
# Undo: write `off` into caller-check (or delete it); nothing else depends on it.
# Seams (fixtures only): RUNME_CC_RT, RUNME_CC_TL.
# ---------------------------------------------------------------------------
CC_KEYS="d1993c2c3ec44c94"   # .107 host key ~/.termlink/identity.key (whoami: identity_shared_with 34, 2026-12-27)
seam CC_RT RUNME_CC_RT "/var/lib/termlink"
seam CC_TL RUNME_CC_TL "${HOME:-/root}/.cargo/bin/termlink"
cc_report_field() {  # <field>: the field from the hub's caller-check report; non-zero when the hub has no report
    local r; r=$("$CC_TL" hub caller-check --json 2>/dev/null) || return 1
    printf '%s' "$r" | python3 -c 'import json,sys; v=json.load(sys.stdin).get(sys.argv[1]); print(v if v is not None else "")' "$1" 2>/dev/null
}
cc_files_ok() {
    [ -e "$CC_RT/caller-check" ] && [ "$(tr -d '[:space:]' < "$CC_RT/caller-check")" = "log" ] || return 1
    local k; for k in $CC_KEYS; do grep -qx "$k" "$CC_RT/caller-check-shared-keys" 2>/dev/null || return 1; done
}
cc_want_n() { set -- $CC_KEYS; echo $#; }
caller_check_log() {
    local mode n
    if ! mode=$(cc_report_field mode); then
        if [ "$DRY_RUN" = "1" ]; then
            say "  [DRY]   would turn the caller check to log once the hub runs the T-4097 binary (a dry run does not restart it)"; DONE=$((DONE+1)); return
        fi
        say "  FAILED  the hub does not serve hub.caller_check_report yet: action 5 has not restarted it onto the T-4097 binary; nothing written"; FAILED=$((FAILED+1)); return
    fi
    n=$(cc_report_field shared_keys)
    if cc_files_ok && [ "$mode" = "log" ] && [ "$n" = "$(cc_want_n)" ]; then
        say "  skip    caller check already logging on this hub ($n shared host key listed); read it with: termlink hub caller-check"; SKIPPED=$((SKIPPED+1)); return
    fi
    if [ "$DRY_RUN" = "1" ]; then
        say "  [DRY]   would write log to $CC_RT/caller-check and $(cc_want_n) host key fingerprint(s) to $CC_RT/caller-check-shared-keys (now: mode $mode)"; DONE=$((DONE+1)); return
    fi
    local tmp k
    tmp=$(mktemp "$CC_RT/.caller-check-shared-keys.XXXXXX") || { say "  FAILED  cannot write in $CC_RT"; FAILED=$((FAILED+1)); return; }
    { echo "# T-4097: key fingerprints shared by many registrations on a host (runme 52)"; for k in $CC_KEYS; do echo "$k"; done; } > "$tmp"
    chmod 644 "$tmp" && mv "$tmp" "$CC_RT/caller-check-shared-keys"
    printf 'log\n' > "$CC_RT/caller-check.tmp" && mv "$CC_RT/caller-check.tmp" "$CC_RT/caller-check"
    mode=$(cc_report_field mode); n=$(cc_report_field shared_keys)
    if cc_files_ok && [ "$mode" = "log" ] && [ "$n" = "$(cc_want_n)" ]; then
        say "  OK      caller check logging on this hub (nothing is refused); $n shared host key listed; the hub's report agrees"; DONE=$((DONE+1))
    else
        say "  FAILED  files written but the hub reports mode '${mode:-?}', shared keys '${n:-?}' (want log, $(cc_want_n))"; FAILED=$((FAILED+1))
    fi
}

head2 "52. Caller check to log on the .107 hub, refusing nothing (T-4097 soak)"
caller_check_log


head2 "Verification"
if [ "$DRY_RUN" = "1" ]; then
    say "  [DRY]   skipped (nothing was changed)"
else
    if bash scripts/check-cron-install-drift.sh > /tmp/.runme-drift 2>&1; then
        say "  OK      check-cron-install-drift.sh reports no uninstalled crontabs"
    else
        # Scope the verdict to what THIS script promised. The drift checker
        # arbitrates over every git-tracked crontab, so an unrelated uninstalled
        # one would otherwise make runme.sh report failure for work it never
        # undertook — and an operator script that cries wolf gets ignored, which
        # is the same fate as the guards this repo keeps having to rescue.
        ours=0
        for n in "${INSTALLED_NAMES[@]}"; do
            grep -q -- "$n" /tmp/.runme-drift && ours=1
        done
        if [ "$ours" = "1" ]; then
            say "  FAILED  a crontab THIS script installed is still reported as drifted:"
            sed 's/^/          /' /tmp/.runme-drift | head -12
            FAILED=$((FAILED+1))
        else
            say "  OK      none of this script's crontabs are drifted"
            say "  note    other crontabs are uninstalled — NOT this script's payload,"
            say "          reported so it is visible rather than hidden:"
            grep -E "MISSING|UNINSTALLED" /tmp/.runme-drift | sed 's/^/          /' | head -6
        fi
    fi
fi

head2 "Summary"
say "  $DONE done, $SKIPPED already-done, $HELD held, $FAILED failed"
[ "$HELD" -gt 0 ] && say "  HELD lines are refusals that wait on a safety condition or a pending operator decision; nothing to fix in the script."
if [ "$FAILED" -gt 0 ]; then
    say ""
    say "  Something did not verify. Nothing here is destructive and it is safe to"
    say "  re-run, but report the FAILED lines rather than assuming it took."
    exit 1
fi
[ "$DRY_RUN" = "1" ] && say "  (dry run — nothing was changed)"
exit 0
