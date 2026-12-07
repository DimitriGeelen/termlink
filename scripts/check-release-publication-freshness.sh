#!/usr/bin/env bash
# check-release-publication-freshness.sh — T-3243 (SQ-9 Q3, G-069 class at the release layer)
#
# THE BLINDNESS THIS CLOSES
# -------------------------
# v0.12.0 was tagged and pushed, the OneDev->GitHub mirror carried the tag (the
# mirror-drift canary, T-1140, was green), and NO GitHub Release was ever
# published: the newest release stayed v0.11.2 while every install path
# (install.sh, Homebrew) kept serving it. Separately, `install-check.yml` was red
# on main for ~3 months — 947 consecutive failures, last green 2026-06-12 — and
# `doc-lint.yml` had no green run on main since 2026-08-16. Nothing fired on any
# of it (F19, T-3211 R6). The mirror canary proves a tag REACHES GitHub; nothing
# proved it became a RELEASE, or that the workflows gating a release still pass.
# That is shipped != live (G-069) one layer past where the other canaries look.
#
# WHAT IT CHECKS
# --------------
#   (a) RELEASE  — the newest local `v*` tag has a PUBLISHED (non-draft) GitHub
#                  Release. HTTP 404 on releases/tags/<tag> FIRES; a draft FIRES.
#   (b) WORKFLOW — each watched workflow (default install-check.yml, doc-lint.yml)
#                  has a SUCCESSFUL run on `main` created within --max-age-days
#                  (default 7). Never-green FIRES; last-green-too-old FIRES.
# It reads the REST API directly (`gh api`), NOT `gh run list --status success`:
# measured 2026-09-29, the list form reported install-check's last green as
# 2026-06-12 while the API returned a green run from that same afternoon.
#
# SCOPE: this detects whether the newest tag was PUBLISHED and whether the named
# workflows have been GREEN recently. It does NOT verify that release assets are
# downloadable or correct (check-release-artifact-drift.sh compares names), that
# the tag reached GitHub (check-mirror-freshness.sh), or that a green run tested
# anything in particular.
#
# EXIT: 0 healthy · 1 FIRING · 2 tooling (no gh, a failed/unauthenticated call,
#       an unparseable response, no v* tag). FAIL-CLOSED: "I could not look" is
#       never reported as healthy.
#
# FLAGS: --json · --quiet (silent when healthy; firing entries open with a dated
#        `=== <UTC> ===` frame, T-3002) · --no-heartbeat · --max-age-days N ·
#        --workflows "a.yml b.yml" · --repo OWNER/NAME · --no-warn-refresh (T-3260) ·
#        --no-file-tasks (T-3267) · --fail-sweep (T-3917: also run the guard layer's FAIL
#        class, ~45 min, and FIRE each red member by name; the daily cron passes it)
#
# TEST SEAM (PL-213 — no network): RELEASE_PUB_TEST_DIR=<dir> containing
#   tag.txt                      newest v* tag (empty file = no tag)
#   release.json / release.rc / release.err   raw releases/tags/<tag> response
#   runs-<workflow>.json / .rc / .err         raw workflows/<wf>/runs response
# RELEASE_PUB_TEST_NOW=<epoch seconds> pins "now".
#
# (c) WARN-GUARD ESCALATION (T-3260). A guard-layer member the operator classified
# WARN never blocks CI or a release — so a WARN red for weeks would be ignored for
# ever. This canary FIRES when a WARN member has been red for more than
# GUARD_WARN_ESCALATE_DAYS (default 14). The clock is the git-tracked ledger
# .context/checks/guard-warn-first-red (GUARD_WARN_LEDGER), which this canary first
# REFRESHES by running `run-guard-layer.sh --only-class warn --record-warn` — so the
# host that runs the canary daily is the one place the clock is written, and a fresh
# CI checkout (which only reads) can never reset it. --no-warn-refresh skips the
# refresh (read the ledger as-is); the test seam (RELEASE_PUB_TEST_DIR) never refreshes.
#
# (c2) ESCALATION IS AN ACTION (T-3267, operator binding condition). It also FIRES
# when more than GUARD_WARN_MAX_RED (default 5) WARN members are red at once, and on
# the host path it runs scripts/warn-escalation-file.sh, which FILES a task per stale
# member and one umbrella task for accumulation (de-duplicated by a body marker,
# re-filed only after a new window past the close date). Filed task files are left
# UNCOMMITTED and FIRE here as "filed T-XXXX … UNCOMMITTED" (SQ-22 proposal). A
# filing failure FIRES, never exits 2. --no-file-tasks skips filing; the test seam
# files only with RELEASE_PUB_TEST_FILE_TASKS=1 (seam WARN_ESC_FILER for the filer).
set -uo pipefail

cd "$(git rev-parse --show-toplevel 2>/dev/null || (cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd))" || exit 2

HEARTBEAT_FILE=".context/working/.release-publication-canary.heartbeat"
FORMAT=text; QUIET=0; HEARTBEAT=1; WARN_REFRESH=1
WARN_LEDGER="${GUARD_WARN_LEDGER:-.context/checks/guard-warn-first-red}"
WARN_ESC_DAYS="${GUARD_WARN_ESCALATE_DAYS:-14}"
WARN_MAX_RED="${GUARD_WARN_MAX_RED:-5}"
WARN_FILER="${WARN_ESC_FILER:-scripts/warn-escalation-file.sh}"
FILE_TASKS=1
FAIL_SWEEP=0   # T-3917: the FAIL-class sweep runs only with --fail-sweep (~45 min)
FAIL_LEDGER="${GUARD_FAIL_LEDGER:-.context/checks/guard-fail-first-red}"
FAIL_HELPER="${GUARD_FAIL_HELPER:-scripts/guard-fail-ledger.sh}"
FAIL_JSONL="${GUARD_FAIL_JSONL:-.context/working/.guard-fail-sweep.jsonl}"
MAX_AGE_DAYS="${RELEASE_PUB_MAX_AGE_DAYS:-7}"
WORKFLOWS="${RELEASE_PUB_WORKFLOWS:-install-check.yml doc-lint.yml}"
REPO="${RELEASE_PUB_REPO:-}"
[ -n "$REPO" ] || REPO='{owner}/{repo}'   # gh resolves these from the git remotes
TD="${RELEASE_PUB_TEST_DIR:-}"

usage() {
    sed -n '2,45p' "$0" | sed 's/^# \{0,1\}//'
}

while [ $# -gt 0 ]; do
    case "$1" in
        --json)          FORMAT=json; shift ;;
        --quiet)         QUIET=1; shift ;;
        --no-heartbeat)  HEARTBEAT=0; shift ;;
        --max-age-days)  MAX_AGE_DAYS="${2:-}"; shift 2 ;;
        --workflows)     WORKFLOWS="${2:-}"; shift 2 ;;
        --repo)          REPO="${2:-}"; shift 2 ;;
        --no-warn-refresh) WARN_REFRESH=0; shift ;;
        --no-file-tasks) FILE_TASKS=0; shift ;;
        --fail-sweep)    FAIL_SWEEP=1; shift ;;
        -h|--help)       usage; exit 0 ;;
        *) echo "check-release-publication: unknown arg: $1" >&2; exit 2 ;;
    esac
done

case "$MAX_AGE_DAYS" in ''|*[!0-9]*) echo "check-release-publication: --max-age-days must be a positive integer" >&2; exit 2 ;; esac
[ "$MAX_AGE_DAYS" -ge 1 ] || { echo "check-release-publication: --max-age-days must be >= 1" >&2; exit 2; }
[ -n "$WORKFLOWS" ] || { echo "check-release-publication: no workflows to watch" >&2; exit 2; }

# Heartbeat on EXIT (T-2691/T-2843): freshness proves the run FINISHED. A tooling
# exit (2) still writes it — that run completed; its stderr is what /canaries reads.
_canary_hb() {
    mkdir -p "$(dirname "$HEARTBEAT_FILE")" 2>/dev/null && date -u +%Y-%m-%dT%H:%M:%SZ > "$HEARTBEAT_FILE" 2>/dev/null || true
}
if [ "$HEARTBEAT" -eq 1 ]; then trap _canary_hb EXIT; fi

command -v python3 >/dev/null 2>&1 || { echo "check-release-publication: python3 not found — no verdict" >&2; exit 2; }
if [ -z "$TD" ]; then
    command -v gh >/dev/null 2>&1 || { echo "check-release-publication: gh CLI not found — no verdict" >&2; exit 2; }
fi

tooling() { # tooling <message> — fail closed
    if [ "$FORMAT" = "json" ]; then
        python3 -c 'import json,sys; print(json.dumps({"ok": False, "verdict": "tooling", "error": sys.argv[1]}))' "$1"
    fi
    echo "check-release-publication: $1 — no verdict" >&2
    exit 2
}

# api_get <seam-key> <api-path> → sets API_OUT, API_RC, API_ERR
api_get() {
    if [ -n "$TD" ]; then
        API_OUT="$(cat "$TD/$1.json" 2>/dev/null)"
        API_RC="$(cat "$TD/$1.rc" 2>/dev/null || echo 0)"
        API_ERR="$(cat "$TD/$1.err" 2>/dev/null)"
        return 0
    fi
    local errf; errf="$(mktemp)"
    API_OUT="$(timeout 60 gh api "$2" 2>"$errf")"; API_RC=$?
    API_ERR="$(cat "$errf")"; rm -f "$errf"
}

NOW="${RELEASE_PUB_TEST_NOW:-$(date -u +%s)}"
FIRING=()   # "check<TAB>detail"
CHECKS=()   # "check<TAB>state<TAB>detail"
# ---- (c) WARN-GUARD ESCALATION (T-3260) — evaluated first so a gh failure below
#      cannot stop the clock from being refreshed on the host.
case "$WARN_ESC_DAYS" in ''|*[!0-9]*) echo "check-release-publication: GUARD_WARN_ESCALATE_DAYS must be an integer" >&2; exit 2 ;; esac
if [ "$WARN_REFRESH" -eq 1 ] && [ -z "$TD" ]; then
    [ -f scripts/run-guard-layer.sh ] || tooling "scripts/run-guard-layer.sh not found — cannot refresh the WARN ledger"
    GUARD_WARN_LEDGER="$WARN_LEDGER" bash scripts/run-guard-layer.sh --only-class warn --record-warn --quiet >/dev/null 2>&1
    wrc=$?
    # WARN members never set the runner's exit code, so only rc 2 (enumeration or a
    # ledger write failure) means the refresh did not happen.
    [ "$wrc" -eq 2 ] && tooling "WARN-ledger refresh failed (run-guard-layer.sh rc=2)"
    [ -f "$WARN_LEDGER" ] || tooling "WARN ledger $WARN_LEDGER missing after refresh"
    # T-3269 (SQ-22 option C): a refresh that changed the ledger is an unattended write;
    # record it so the next session commits it by name (never committed from here).
    if ! git diff --quiet HEAD -- "$WARN_LEDGER" 2>/dev/null \
       || ! git ls-files --error-unmatch -- "$WARN_LEDGER" >/dev/null 2>&1; then
        "${RELEASE_PUB_PENDING_CMD:-scripts/commit-pending.sh}" add T-3260 \
            "WARN first-red ledger refreshed by the release canary (--record-warn)" "$WARN_LEDGER" \
            || FIRING+=("warn-ledger	ledger changed but could not be recorded in the pending-commit manifest — commit $WARN_LEDGER by hand")
    fi
fi
if [ -f "$WARN_LEDGER" ]; then
    esc="$(awk -v now="$NOW" -v days="$WARN_ESC_DAYS" '
        /^[[:space:]]*#/ || NF < 2 { next }
        {
            cmd = "date -u -d \"" $2 "\" +%s 2>/dev/null"; t = ""; cmd | getline t; close(cmd)
            if (t == "") { print "BAD\t" $1 "\t" $2; next }
            age = int((now - t) / 86400)
            print ((now - t > days * 86400) ? "ESC" : "OK") "\t" $1 "\t" $2 "\t" age
        }' "$WARN_LEDGER")"
    n_red=0; n_esc=0
    while IFS=$'\t' read -r st m ts age; do
        [ -n "$st" ] || continue
        case "$st" in
            BAD) tooling "unparseable first-red time '$ts' for $m in $WARN_LEDGER" ;;
            ESC) n_red=$((n_red+1))
                 # T-3632 (T-3580 ruling C): a member declared red BY DESIGN until a date is held
                 # until then; expired / malformed / absent escalates exactly as before (fail-safe).
                 IFS=$'\t' read -r xst xa xb <<< "$(GUARD_EXPECTED_RED_NOW="$NOW" bash scripts/guard-expected-red.sh "$m" 2>/dev/null || echo none)"
                 case "$xst" in
                     active)
                         CHECKS+=("warn-guard:$m	ok	red since $ts (${age}d) — expected red until $xa, not escalated: $xb") ;;
                     *)
                         n_esc=$((n_esc+1))
                         note=""
                         case "$xst" in
                             expired) note=" (its expected-red date $xa has passed)" ;;
                             invalid) note=" (its expected-red line is invalid: $xa)" ;;
                         esac
                         FIRING+=("warn-guard	WARN guard $m has been red since $ts (${age}d > ${WARN_ESC_DAYS}d) — escalated$note")
                         CHECKS+=("warn-guard:$m	firing	red since $ts (${age}d)$note") ;;
                 esac ;;
            OK)  n_red=$((n_red+1))
                 CHECKS+=("warn-guard:$m	ok	red since $ts (${age}d, escalates after ${WARN_ESC_DAYS}d)") ;;
        esac
    done <<< "$esc"
    [ "$n_red" -gt 0 ] || CHECKS+=("warn-guard	ok	no WARN member recorded red")
else
    n_red=0
    CHECKS+=("warn-guard	ok	no WARN ledger at $WARN_LEDGER (nothing recorded red)")
fi
# ---- (c2) WARN ACCUMULATION + FILING (T-3267) — the operator's binding condition:
#      a stale or accumulating WARN becomes a FILED TASK, not just this line.
case "$WARN_MAX_RED" in ''|*[!0-9]*) echo "check-release-publication: GUARD_WARN_MAX_RED must be an integer" >&2; exit 2 ;; esac
if [ "$n_red" -gt "$WARN_MAX_RED" ]; then
    FIRING+=("warn-accumulation	$n_red WARN guard members red at once (> $WARN_MAX_RED) — accumulation")
    CHECKS+=("warn-accumulation	firing	$n_red red at once (limit $WARN_MAX_RED)")
fi
# Filing runs only on the host path (never the test seam unless asked, never CI —
# the filer itself also refuses under $CI). Filed task files are left UNCOMMITTED
# and named here daily (SQ-22 proposal); a filing failure FIRES rather than exiting
# 2, so it cannot hide the release/workflow verdicts below.
if [ "$FILE_TASKS" -eq 1 ] && { [ -z "$TD" ] || [ "${RELEASE_PUB_TEST_FILE_TASKS:-0}" = 1 ]; }; then
    ferr="$(mktemp)"
    fout="$(GUARD_WARN_LEDGER="$WARN_LEDGER" GUARD_WARN_ESCALATE_DAYS="$WARN_ESC_DAYS" GUARD_WARN_MAX_RED="$WARN_MAX_RED" \
            WARN_ESC_NOW="$NOW" bash "$WARN_FILER" 2>"$ferr")"; frc=$?
    while IFS=$'\t' read -r act kind who extra; do
        case "$act" in
            FILED) FIRING+=("warn-task	filed $extra for $who ($kind) — UNCOMMITTED, recorded for commit: scripts/commit-pending.sh")
                   CHECKS+=("warn-task:$who	firing	filed $extra") ;;
            OPEN)  CHECKS+=("warn-task:$who	ok	escalation task $extra open") ;;
            WAIT)  CHECKS+=("warn-task:$who	ok	escalation task closed; re-files in ${extra}d if still red") ;;
            SKIP)  CHECKS+=("warn-task:$who	ok	filing skipped ($kind)") ;;
        esac
    done <<< "$fout"
    if [ "$frc" -ne 0 ]; then
        FIRING+=("warn-task	escalation filing FAILED (rc=$frc): $(tail -1 "$ferr")")
        cat "$ferr" >&2
    fi
    rm -f "$ferr"
fi

# ---- (d) FAIL-CLASS SWEEP (T-3917, operator ruling A 2026-12-06) -------------
# A FAIL-class guard-layer member had no local scheduled run between releases:
# check-pipefail-grep-q fired for up to 18 days (T-3912) and a fixture was red for
# ~17 (T-3914) with nothing showing it; the first measured sweep found 7 FAIL + 1
# ERROR. With --fail-sweep (the host's daily cron passes it; a plain run stays fast)
# this canary runs `run-guard-layer.sh --only-class fail` (~45 min) and hands the
# per-member result to scripts/guard-fail-ledger.sh, which keeps the first-red clock
# in .context/checks/guard-fail-first-red. Every member that is not green FIRES by
# name: NEW (turned red since the last recorded sweep) apart from STANDING (red since
# <date>), so a red from day one is not the only thing the line ever says. A member
# on the ledger that did not run is reported, never assumed green. A sweep that
# produced no usable result is a tooling error (exit 2), never clean.
# Test seam: with RELEASE_PUB_TEST_DIR the layer is never run; the canned result is
# $TD/guard-fail.jsonl. Seams GUARD_FAIL_LEDGER, GUARD_FAIL_HELPER, GUARD_FAIL_JSONL.
if [ "$FAIL_SWEEP" -eq 1 ]; then
    # T-3925: the crontab's PATH (/usr/local/bin:/usr/bin:/bin) has no cargo, and nine fixture suites
    # build with it: the first cron-driven sweep reported all nine as ERROR ("cargo: command not found").
    # Put cargo's bin dir on the PATH the layer runs under. Seams: GUARD_FAIL_CARGO_DIR, GUARD_FAIL_CARGO_PROBE.
    fs_cargo_dir="${GUARD_FAIL_CARGO_DIR:-${CARGO_HOME:-${HOME:-/root}/.cargo}/bin}"
    fs_path="$PATH"; [ -d "$fs_cargo_dir" ] && fs_path="$fs_cargo_dir:$PATH"
    fs_no_cargo=0; PATH="$fs_path" command -v "${GUARD_FAIL_CARGO_PROBE:-cargo}" >/dev/null 2>&1 || fs_no_cargo=1   # seam: the name probed
    if [ -n "$TD" ]; then
        fsj="$TD/guard-fail.jsonl"
    else
        fsj="$FAIL_JSONL"
        [ -f scripts/run-guard-layer.sh ] || tooling "scripts/run-guard-layer.sh not found — cannot run the FAIL-class sweep"
        # rc 1 (a member fired) and rc 2 (a member errored) are FINDINGS the ledger names;
        # only a missing or empty result file means the sweep itself did not happen.
        PATH="$fs_path" bash scripts/run-guard-layer.sh --only-class fail --quiet --jsonl "$fsj" >/dev/null 2>&1
    fi
    fserr="$(mktemp)"
    fs_sha() { if [ -f "$FAIL_LEDGER" ]; then sha256sum < "$FAIL_LEDGER"; else echo absent; fi; }   # no redirect from a file that may not exist yet
    fsbefore="$(fs_sha)"
    fsout="$(bash "$FAIL_HELPER" --jsonl "$fsj" --ledger "$FAIL_LEDGER" --now "$NOW" 2>"$fserr")"; fsrc=$?
    if [ "$fsrc" -eq 2 ]; then
        fsmsg="$(tail -1 "$fserr")"; rm -f "$fserr"
        tooling "FAIL-class sweep gave no usable result: ${fsmsg:-guard-fail-ledger.sh rc=2}"
    fi
    rm -f "$fserr"
    fs_n=0; fs_new=""; fs_old=""
    fs_short() { local x="${1%.sh}"; printf '%s' "${x#check-}"; }   # compact names for the one-line summary
    while IFS=$'\t' read -r fk fm fv fts fage; do
        [ -n "$fk" ] || continue
        case "$fk" in
            NEW)      FIRING+=("guard-fail	NEW: FAIL-class guard $fm is $fv (first red on this sweep)")
                      CHECKS+=("guard-fail:$fm	firing	NEW $fv"); fs_n=$((fs_n+1)); fs_new="${fs_new:+$fs_new, }$(fs_short "$fm")" ;;
            STANDING) FIRING+=("guard-fail	FAIL-class guard $fm is $fv, red since $fts (${fage}d)")
                      CHECKS+=("guard-fail:$fm	firing	$fv, red since $fts (${fage}d)"); fs_n=$((fs_n+1)); fs_old="${fs_old:+$fs_old, }$(fs_short "$fm") ${fage}d" ;;
            UNKNOWN)  FIRING+=("guard-fail	FAIL-class guard $fm did not run on this sweep; last known red since $fts (${fage}d)")
                      CHECKS+=("guard-fail:$fm	firing	did not run; red since $fts (${fage}d)"); fs_n=$((fs_n+1)); fs_old="${fs_old:+$fs_old, }$(fs_short "$fm") not-run" ;;
            CLEARED)  CHECKS+=("guard-fail:$fm	ok	green again (had been red since $fts)") ;;
        esac
    done <<< "$fsout"
    if [ "$fs_no_cargo" -eq 1 ]; then   # T-3925: say the cause once, beside the suites' own ERROR lines
        FIRING+=("guard-fail-env	cargo is not on the sweep's PATH (looked in $fs_cargo_dir and PATH): every suite that builds reports ERROR for that reason, not for its own")
        CHECKS+=("guard-fail-env	firing	cargo not found for the sweep")
    fi
    [ "$fs_n" -gt 0 ] || CHECKS+=("guard-fail	ok	no FAIL-class member red ($(grep -c . "$fsj" 2>/dev/null || echo 0) ran)")
    # T-3269 (SQ-22 option C): a sweep that changed the ledger is an unattended write;
    # record it so the next session commits it by name (never committed from here).
    if [ -z "$TD" ] && [ "$(fs_sha)" != "$fsbefore" ]; then
        "${RELEASE_PUB_PENDING_CMD:-scripts/commit-pending.sh}" add T-3917 \
            "FAIL first-red ledger refreshed by the release canary (--fail-sweep)" "$FAIL_LEDGER" \
            || FIRING+=("guard-fail-ledger	ledger changed but could not be recorded in the pending-commit manifest — commit $FAIL_LEDGER by hand")
    fi
fi   # without --fail-sweep nothing is added: a plain run's output is unchanged

# ---- (a) RELEASE -----------------------------------------------------------
if [ -n "$TD" ]; then
    TAG="$(head -1 "$TD/tag.txt" 2>/dev/null | tr -d '[:space:]')"
else
    TAG="$(git tag -l 'v*' --sort=-v:refname 2>/dev/null | head -1)"
fi
[ -n "$TAG" ] || tooling "no v* tag found — nothing to check a release against"

api_get release "repos/$REPO/releases/tags/$TAG"
if [ "$API_RC" != "0" ]; then
    if grep -q 'HTTP 404' <<< "$API_ERR"; then
        FIRING+=("release	newest tag $TAG has NO GitHub Release (HTTP 404) — tagged but never published")
        CHECKS+=("release	firing	$TAG: no release")
    else
        tooling "release lookup for $TAG failed (rc=$API_RC): $(printf '%s' "$API_ERR" | head -1)"
    fi
else
    rel="$(printf '%s' "$API_OUT" | python3 -c '
import json,sys
try:
    d=json.load(sys.stdin)
except Exception:
    print("PARSE"); sys.exit(0)
if not isinstance(d,dict) or "draft" not in d:
    print("PARSE"); sys.exit(0)
print("DRAFT" if d.get("draft") or not d.get("published_at") else "OK\t"+str(d.get("published_at")))
')"
    case "$rel" in
        PARSE)  tooling "unparseable release response for $TAG" ;;
        DRAFT)  FIRING+=("release	newest tag $TAG has only a DRAFT release — not published")
                CHECKS+=("release	firing	$TAG: draft") ;;
        OK*)    CHECKS+=("release	ok	$TAG published ${rel#OK	}") ;;
        *)      tooling "unexpected release classification for $TAG" ;;
    esac
fi

# ---- (b) WORKFLOWS ---------------------------------------------------------
for wf in $WORKFLOWS; do
    api_get "runs-$wf" "repos/$REPO/actions/workflows/$wf/runs?branch=main&status=success&per_page=1"
    [ "$API_RC" = "0" ] || tooling "run lookup for $wf failed (rc=$API_RC): $(printf '%s' "$API_ERR" | head -1)"
    res="$(printf '%s' "$API_OUT" | python3 -c '
import json,sys,datetime
now=int(sys.argv[1]); maxd=int(sys.argv[2])
try:
    d=json.load(sys.stdin); runs=d["workflow_runs"]
except Exception:
    print("PARSE"); sys.exit(0)
if not runs:
    print("NEVER"); sys.exit(0)
r=runs[0]; ts=r.get("created_at") or ""
try:
    t=int(datetime.datetime.strptime(ts,"%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=datetime.timezone.utc).timestamp())
except Exception:
    print("PARSE"); sys.exit(0)
age=(now-t)//86400
sha=(r.get("head_sha") or "")[:9]
print(("STALE" if now-t > maxd*86400 else "OK")+"\t%s\t%d\t%s" % (ts, age, sha))
' "$NOW" "$MAX_AGE_DAYS")"
    case "$res" in
        PARSE)  tooling "unparseable runs response for $wf" ;;
        NEVER)  FIRING+=("workflow	$wf has NO successful run on main at all")
                CHECKS+=("workflow:$wf	firing	never green on main") ;;
        STALE*) IFS=$'\t' read -r _ ts age sha <<< "$res"
                FIRING+=("workflow	$wf last green on main ${age}d ago ($ts, $sha) — older than ${MAX_AGE_DAYS}d")
                CHECKS+=("workflow:$wf	firing	last green $ts") ;;
        OK*)    IFS=$'\t' read -r _ ts age sha <<< "$res"
                CHECKS+=("workflow:$wf	ok	last green $ts ($sha, ${age}d)") ;;
        *)      tooling "unexpected run classification for $wf" ;;
    esac
done

SCOPE="detects whether the newest v* tag has a published GitHub Release, whether the watched workflows had a successful run on main within the window, and whether any WARN-tier guard has been red longer than ${WARN_ESC_DAYS}d; does NOT verify release assets, tag mirroring, or what a green run tested"

# ---- verdict ---------------------------------------------------------------
if [ "$FORMAT" = "json" ]; then
    python3 - "$SCOPE" "$TAG" "$MAX_AGE_DAYS" "${#FIRING[@]}" <<'PYEOF' "${FIRING[@]+"${FIRING[@]}"}" "--CHECKS--" "${CHECKS[@]+"${CHECKS[@]}"}"
import json,sys
scope,tag,maxd,nf=sys.argv[1:5]; rest=sys.argv[5:]
i=rest.index("--CHECKS--"); fir=rest[:i]; chk=rest[i+1:]
print(json.dumps({
  "ok": len(fir)==0,
  "verdict": "healthy" if not fir else "firing",
  "newest_tag": tag, "max_age_days": int(maxd),
  "firing": [dict(zip(("check","detail"), f.split("\t",1))) for f in fir],
  "checks": [dict(zip(("check","state","detail"), c.split("\t",2))) for c in chk],
  "scope": scope}))
PYEOF
elif [ "${#FIRING[@]}" -gt 0 ]; then
    [ "$QUIET" -eq 1 ] && echo "=== $(date -u +%Y-%m-%dT%H:%M:%SZ) ==="
    echo "check-release-publication: FIRING — ${#FIRING[@]} finding(s)"
    for f in "${FIRING[@]}"; do echo "  FIRING  ${f#*	}"; done
    echo "  operator: publish the release (re-run release.yml for $TAG, or cut the next tag"
    echo "            once CI is green); for a stale workflow, open its latest run and fix main;"
    echo "            for an escalated WARN guard, fix it or ask the operator to reclassify it;"
    echo "            for a FAIL-class guard, run it by name (scripts/<name> or tests/<name>) and fix"
    echo "            what it reports: NEW means it turned red since the last sweep."
    echo "  SCOPE: $SCOPE"
    # T-3917: the LAST line names the red FAIL-class guards. canary-status.sh and the session-start
    # alert show the last signal-bearing log line (120 chars); without this it was the SCOPE text.
    if [ "${fs_n:-0}" -gt 0 ]; then
        echo "  FAIL-class red ${fs_n}:${fs_new:+ NEW $fs_new}${fs_new:+${fs_old:+;}}${fs_old:+ standing $fs_old}"
    fi
elif [ "$QUIET" -eq 0 ]; then
    echo "check-release-publication: healthy"
    for c in "${CHECKS[@]}"; do IFS=$'\t' read -r n s d <<< "$c"; echo "  $s  $n: $d"; done
    echo "  SCOPE: $SCOPE"
fi

[ "${#FIRING[@]}" -eq 0 ] || exit 1
exit 0
