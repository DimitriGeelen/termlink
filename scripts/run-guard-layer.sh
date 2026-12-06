#!/usr/bin/env bash
# T-2684 (T-2683 F1/G1) — single entry point for the source-level guard layer.
#
# THE PROBLEM THIS CLOSES
#
# TermLink's guard layer splits cleanly in two, and only one half was automated:
#
#   runtime guards  — 17 cron canaries watching hubs, wakers, queues, claims.
#                     Wired to cron, they heartbeat, a meta-canary watches them.
#                     These genuinely run.
#   source guards   — the static checks that guard the CODE, plus the fixture
#                     suites that prove those checks can still fire.
#                     Executed by NOTHING.
#
# T-2683 established the second half with a tree-wide grep: no CI job, no cron
# entry, no git hook, no `fw doctor` step, and no aggregate runner invokes any of
# `check-alloc-sink-clamps` / `check-drain-sink-caps` / `check-silent-exit` /
# `check-busy-spin`. Their only references outside their own implementation are
# their own fixture suites and `.context/episodic/*` — the records of the tasks
# that created them. `release.yml` runs `cargo build --release` and never
# `cargo test`; `doc-lint.yml` runs 2 of 28 check scripts; the pre-push audit runs
# the `structure` section only.
#
# That is the exact disease the static checks were built to cure, one level up.
# From check-alloc-sink-clamps.sh's own header: "the convention is by discipline,
# not enforced — two instances in one window means the mechanism recurs." The
# check converts a convention into structure; but invoking the check was itself
# left to discipline, and nothing was watching that.
#
# This script is deliberately the SMALLEST thing that fixes it: one command that
# runs the layer. It does not schedule itself, does not install anything, and
# takes no position on where it should be wired in — CI, a git hook, a cron entry,
# or an agent typing it are all now possible, and none of them were before.
#
# MEMBERSHIP IS DECLARED, NOT GUESSED
#
# A static check joins the layer by carrying a marker in its own header:
#
#     # guard-layer: source [extra args...]
#
# `source` means "safe to run anywhere: no live hub, no network, no host state".
# Anything else (a runtime canary, a deploy-time host check) is not a member.
# The optional trailing args are how the check wants to be invoked here — chiefly
# `--no-heartbeat`, because a check that writes its cron heartbeat when run from
# this runner would mask a dead cron from the T-1723 meta-canary. Declaring the
# invocation next to the membership keeps those two facts from drifting apart.
#
# A `scripts/check-*.sh` with NO marker is reported as SKIP(unclassified) rather
# than silently ignored — a forgotten marker is exactly the shipped-but-dark
# condition this script exists to surface, so it stays visible. It does not fire:
# most unmarked checks are legitimately runtime canaries.
#
# Fixture suites (`tests/*fixtures*.sh`) are members by naming convention. They are
# hermetic by construction — each builds a scratch dir and drives its check through
# documented test seams (PL-213) — so there is nothing to declare.
#
# VERDICTS mirror the contract the layer already uses everywhere else:
#
#   PASS   rc 0   the guard ran and found nothing
#   FAIL   rc 1   the guard FIRED — a real finding, act on it
#   ERROR  rc 2   the guard could NOT RUN — tooling/environment, you know nothing
#   SKIP          not a member, or unclassified
#
# Keeping ERROR distinct from PASS is the whole point: a check that could not run
# must never read as a clean bill. (This is the same split T-2683 found the canary
# CRONTABS destroying with `2>&1` — see T-2685. Here it is preserved by construction.)
#
# ROLL-UP: any FAIL → exit 1. Else any ERROR → exit 2. Else 0. Findings dominate
# tooling errors, mirroring `fleet verify`'s "drift dominates".
#
# SEVERITY TIERS (T-3260, operator-approved; supersedes T-3258's two classes).
#
#     # guard-layer: source [extra args...]                 FAIL (the default)
#     # guard-layer: source warn [extra args...]  # <reason — required>
#     # guard-layer: source info [extra args...]  # <reason — required>
#
#   FAIL  a red member sets the exit code under EVERY gate (push CI and release).
#   WARN  never sets the exit code. Each red WARN member (FAIL *or* ERROR — a WARN
#         guard that could not run is reported as WARN, never as a pass) is printed
#         in its own section, emitted as a GitHub `::warning::` annotation under
#         GitHub Actions (or --annotate), and counted. A WARN member red for more
#         than 14 days ESCALATES: check-release-publication-freshness.sh fires on it,
#         reading the first-seen-red ledger below.
#   INFO  never sets the exit code and is never shown red; its output is printed.
#
# `advisory` (T-3258) is accepted as an alias for `warn` so an older marker keeps
# its meaning. A warn/info/advisory marker with no reason is NOT honoured: the
# member runs as FAIL (fail-safe — a malformed demotion must never quietly weaken a
# gate), is reported MALFORMED, and scripts/check-guard-severity-markers.sh fires.
# `cargo test` and tests/*fixtures*.sh are ALWAYS FAIL: a demotion word on a
# fixture suite is ignored and reported MALFORMED.
#
# FIRST-SEEN-RED LEDGER (the 14-day clock). `.context/checks/guard-warn-first-red`
# (git-tracked; override GUARD_WARN_LEDGER) holds `<member>  <UTC ISO time>` for every
# WARN member currently red. It is written ONLY by a run given --record-warn (the
# host's daily release canary does that); a red member is added the first time it
# is seen red and removed the first time it is seen green. Every other run, CI
# included, only READS it — a fresh checkout cannot reset the clock because it never
# writes. A red WARN member with no ledger entry is reported "clock not started"
# rather than silently treated as new.
#
# Exit codes: 0 all members passed · 1 a member fired · 2 a member errored, or the
#             runner could not enumerate members (fail-closed)
set -uo pipefail

SCRIPTS_DIR="${GUARD_LAYER_SCRIPTS_DIR:-scripts}"
TESTS_DIR="${GUARD_LAYER_TESTS_DIR:-tests}"
MEMBER_TIMEOUT="${GUARD_LAYER_TIMEOUT:-300}"
# Lines of a firing member's own output to echo inline. Exceeding it is reported
# explicitly (never a silent cap) along with the command that shows the rest.
OUTPUT_LINES="${GUARD_LAYER_OUTPUT_LINES:-12}"
FORMAT=human
QUIET=0
LIST_ONLY=0
WITH_TESTS=0
JSONL_PATH=""
GATE=all
ONLY_CLASS=""
RECORD_WARN=0
ANNOTATE=0; [ "${GITHUB_ACTIONS:-}" = true ] && ANNOTATE=1
LEDGER="${GUARD_WARN_LEDGER:-.context/checks/guard-warn-first-red}"
ESCALATE_DAYS="${GUARD_WARN_ESCALATE_DAYS:-14}"
NOW_EPOCH="${GUARD_LAYER_TEST_NOW:-$(date -u +%s)}"

usage() {
    cat <<'EOF'
run-guard-layer.sh — run TermLink's source-level guard layer in one command.

Members:
  * every scripts/check-*.sh carrying a `# guard-layer: source` header marker
  * every tests/*fixtures*.sh (hermetic by convention)
  * every scripts/test-*.sh and non-*fixtures* tests/*.sh carrying the SAME marker
    (T-2779 — opt-in, because many of these need a live hub and would make a
     run-anywhere layer flaky; un-marked ones are listed as unclassified, not hidden)
  * optionally `cargo test --workspace` (--tests)

Usage: run-guard-layer.sh [OPTIONS]
  --tests        Also run `cargo test --workspace` (default OFF — the fast path
                 is seconds; the suite is minutes)
  --list         Print the discovered members and exit without running them
  --json         Emit {ok, members[], summary} instead of human output
  --jsonl PATH   Also append one JSON object per member to PATH AS EACH COMPLETES
                 (name, kind, rc, verdict, elapsed_s, output). PATH is truncated
                 at start. A run killed part-way keeps every finished member's
                 verdict — --json is only written after the last member (T-2983)
  --quiet        Print only non-PASS members and the footer
  --gate G       all (default, push CI) | release (release.yml). Since T-3260 both
                 gate the same way: only FAIL-tier members set the exit code; WARN
                 reds are printed, annotated and counted; INFO is printed only
  --only-class C run only members of tier C (fail|warn|info)
  --record-warn  update the first-seen-red ledger (GUARD_WARN_LEDGER) from this
                 run: add newly-red WARN members, drop ones now green. Only the
                 host's release canary should pass this; CI never does
  --annotate     emit GitHub `::warning::` lines for red WARN members (automatic
                 when GITHUB_ACTIONS=true)
  -h, --help     This help

Verdicts: PASS (rc 0) · FAIL (rc 1, guard fired) · ERROR (rc 2, guard could not
run) · SKIP (not a member / unclassified).

Every member is timed (T-3090): human output shows elapsed seconds per member,
--json carries "elapsed_s" per member plus a summary "total_elapsed_s" — so a
cost question about the layer never again needs an ad-hoc timing wrapper.

Exit: 0 all passed · 1 a member fired · 2 a member errored or enumeration failed.
Findings dominate tooling errors.

Test seams: GUARD_LAYER_SCRIPTS_DIR, GUARD_LAYER_TESTS_DIR (point at fixture
dirs), GUARD_LAYER_TIMEOUT (per-member seconds, default 300). A member may
declare its own limit in its header (T-3571):
    # guard-layer-timeout: <1..1800>  # <reason — required>
An unexplained or out-of-range value is reported MALFORMED and the default is used.
Fixtures: bash tests/guard-layer-runner-fixtures.sh
EOF
}

while [ $# -gt 0 ]; do
    case "$1" in
        --tests) WITH_TESTS=1; shift ;;
        --list)  LIST_ONLY=1; shift ;;
        --json)  FORMAT=json; shift ;;
        --jsonl) [ $# -ge 2 ] || { echo "run-guard-layer: --jsonl needs a PATH" >&2; exit 2; }
                 JSONL_PATH="$2"; shift 2 ;;
        --quiet) QUIET=1; shift ;;
        --gate)  [ $# -ge 2 ] || { echo "run-guard-layer: --gate needs all|release" >&2; exit 2; }
                 case "$2" in all|release) GATE="$2" ;;
                     *) echo "run-guard-layer: unknown --gate '$2' (want all|release)" >&2; exit 2 ;;
                 esac
                 shift 2 ;;
        --only-class) [ $# -ge 2 ] || { echo "run-guard-layer: --only-class needs fail|warn|info" >&2; exit 2; }
                 case "$2" in fail|warn|info) ONLY_CLASS="$2" ;;
                     *) echo "run-guard-layer: unknown --only-class '$2' (want fail|warn|info)" >&2; exit 2 ;;
                 esac
                 shift 2 ;;
        --record-warn) RECORD_WARN=1; shift ;;
        --annotate) ANNOTATE=1; shift ;;
        -h|--help) usage; exit 0 ;;
        *) echo "run-guard-layer: unknown arg: $1" >&2; exit 2 ;;
    esac
done

if [ ! -d "$SCRIPTS_DIR" ]; then
    echo "run-guard-layer: scripts dir not found: $SCRIPTS_DIR" >&2
    exit 2
fi

# ---------------------------------------------------------------- discovery ---
# Parallel arrays; bash 3.2-compatible (no associative arrays — macOS ships 3.2).
m_name=(); m_kind=(); m_cmd=(); m_class=(); m_reason=(); m_timeout=()
unclassified=()
malformed=()   # "<member>: <why>" — a demotion that was refused (member runs as FAIL)

# parse_marker <file> <marker-line> — sets P_EXTRA (declared invocation args),
# P_CLASS (fail|warn|info) and P_REASON. Text after the first `#` following the
# `source` keyword is a comment and never reaches the command line.
parse_marker() {
    local rest pre
    rest="$(printf '%s' "$2" | sed -E 's/^#[[:space:]]*guard-layer:[[:space:]]*source[[:space:]]*//')"
    pre="${rest%%#*}"
    P_REASON=""
    [ "$pre" != "$rest" ] && P_REASON="$(printf '%s' "${rest#*#}" | sed -E 's/^[[:space:]]+//;s/[[:space:]]+$//')"
    P_CLASS=fail
    P_EXTRA="$(printf '%s' "$pre" | sed -E 's/[[:space:]]+$//')"
    local word="${P_EXTRA%%[[:space:]]*}"
    case "$word" in
        fail|warn|info|advisory)
            P_EXTRA="$(printf '%s' "${P_EXTRA#"$word"}" | sed -E 's/^[[:space:]]+//')"
            [ "$word" = advisory ] && word=warn   # T-3258 alias
            if [ "$word" = fail ]; then :
            elif [ -n "$P_REASON" ]; then P_CLASS="$word"
            else malformed+=("$(basename "$1"): '$word' with no '# <reason>' — runs as FAIL"); fi ;;
    esac
}
add_member() { # <name> <kind> <cmd> <class> <reason> [<file> for a declared timeout]
    m_name+=("$1"); m_kind+=("$2"); m_cmd+=("$3"); m_class+=("$4"); m_reason+=("$5")
    M_TIMEOUT=""
    [ -n "${6:-}" ] && member_timeout "$1" "$6"   # not in $(...): it records into malformed[]
    m_timeout+=("$M_TIMEOUT")
}

# T-3571: a member may declare its own time limit in its header:
#     # guard-layer-timeout: <seconds>  # <reason — required>
# For a suite whose honest run time sits near the default on a loaded host (runme-fixtures:
# 137 full runme runs, 183-303 s), so a slow day reads as ERROR rather than as a finding.
# 1..1800 s, reason required; anything else is refused, reported MALFORMED, and the
# member keeps the default — the same rule as an unexplained severity demotion.
member_timeout() { # <member-name> <file> — sets M_TIMEOUT to the declared seconds, or leaves it empty
    local line secs why
    line="$(grep -m1 -E '^#[[:space:]]*guard-layer-timeout:' "$2" 2>/dev/null || true)"
    [ -n "$line" ] || return 0
    secs="$(printf '%s' "$line" | sed -nE 's/^#[[:space:]]*guard-layer-timeout:[[:space:]]*([0-9]+)[[:space:]]*(#.*)?$/\1/p')"
    why="$(printf '%s' "$line" | sed -nE 's/^[^#]*#[^#]*#[[:space:]]*(.*[^[:space:]])[[:space:]]*$/\1/p')"
    if [ -z "$secs" ] || [ "$secs" -lt 1 ] || [ "$secs" -gt 1800 ] || [ -z "$why" ]; then
        malformed+=("$1: guard-layer-timeout needs <1..1800 seconds> and a '# <reason>' — default ${MEMBER_TIMEOUT}s used")
        return 0
    fi
    M_TIMEOUT="$secs"
}
# member_eff_timeout <index> — the limit a member runs under. A declaration only ever
# RAISES it, so the release gate's larger GUARD_LAYER_TIMEOUT (600 s, T-3281) is never
# cut down by a smaller declared value.
member_eff_timeout() {
    local t="${m_timeout[$1]:-0}"
    if [ "$t" -gt "$MEMBER_TIMEOUT" ] 2>/dev/null; then echo "$t"; else echo "$MEMBER_TIMEOUT"; fi
}

# Static checks: opt in via the header marker, which also carries the invocation.
for f in "$SCRIPTS_DIR"/check-*.sh; do
    [ -e "$f" ] || continue
    marker="$(grep -m1 -E '^#[[:space:]]*guard-layer:[[:space:]]*source' "$f" 2>/dev/null || true)"
    if [ -z "$marker" ]; then
        unclassified+=("$(basename "$f")")
        continue
    fi
    # Everything after `source` (bar a severity word and a `# comment`) is the
    # declared invocation (usually --no-heartbeat).
    parse_marker "$f" "$marker"
    add_member "$(basename "$f")" static-check "bash $f $P_EXTRA" "$P_CLASS" "$P_REASON" "$f"
done

# Fixture suites: members by naming convention, hermetic by construction.
if [ -d "$TESTS_DIR" ]; then
    for f in "$TESTS_DIR"/*fixtures*.sh; do
        [ -e "$f" ] || continue
        # Members by convention. Fixture suites prove the guards can fire, so they
        # are ALWAYS FAIL (T-3260): a demotion word here is refused and reported.
        P_CLASS=fail; P_REASON=""
        marker="$(grep -m1 -E '^#[[:space:]]*guard-layer:[[:space:]]*source' "$f" 2>/dev/null || true)"
        [ -n "$marker" ] && parse_marker "$f" "$marker"
        if [ "$P_CLASS" != fail ]; then
            malformed+=("$(basename "$f"): fixture suites are always FAIL — '$P_CLASS' ignored")
            P_CLASS=fail; P_REASON=""
        fi
        add_member "$(basename "$f")" fixture-suite "bash $f" "$P_CLASS" "$P_REASON" "$f"
    done
fi

# Suite-style tests that sit outside the fixture naming convention opt in exactly the
# way a static check does — by marker. Before T-2779 these were not merely un-run, they
# were INVISIBLE: the unclassified note counted only check-*.sh, so 38 suites under
# scripts/test-*.sh (plus the non-*fixtures* files in tests/) sat outside the accounting
# entirely, and "45/45 members clean" read as a statement about the whole guard layer.
# Marker-gated on purpose: many of these need a live hub / network and would make the
# layer flaky, violating its "safe to run anywhere" contract. Un-marked ones are now
# reported as unclassified — visible and countable, which is the actual fix.
for f in "$SCRIPTS_DIR"/test-*.sh "$TESTS_DIR"/*.sh; do
    [ -e "$f" ] || continue
    # *fixtures*.sh under TESTS_DIR already joined above by convention — never double-add.
    case "$(basename "$f")" in *fixtures*) continue ;; esac
    marker="$(grep -m1 -E '^#[[:space:]]*guard-layer:[[:space:]]*source' "$f" 2>/dev/null || true)"
    if [ -z "$marker" ]; then
        unclassified+=("$(basename "$f")")
        continue
    fi
    parse_marker "$f" "$marker"
    add_member "$(basename "$f")" suite "bash $f $P_EXTRA" "$P_CLASS" "$P_REASON" "$f"
done

# T-2935: membership is the MARKER, not the filename. The three passes above key on
# name globs (check-*.sh / *fixtures*.sh / test-*.sh + tests/*.sh), so a marked script in
# SCRIPTS_DIR named anything else was enumerated by NONE of them: never run, never listed,
# and never even reported unclassified — invisible to the layer and to its own auditor.
# CLAUDE.md has always documented the contract as "Membership is declared, not guessed. A
# static check joins the layer by carrying a marker in its own header." This pass makes the
# implementation match the documented contract instead of a name convention.
#
# Marker-only, deliberately — no unclassified reporting here. SCRIPTS_DIR holds 190 .sh
# files, the large majority operator tooling rather than guards; reporting the unmarked ones
# would add ~130 entries to a bucket whose meaning is "looks like a guard but forgot its
# marker", which is alarm fatigue in the accounting layer itself. A name-shaped candidate
# that forgets its marker is still caught as unclassified by the check-*/test-* passes above.
#
# TESTS_DIR needs no equivalent pass: the third loop already globs "$TESTS_DIR"/*.sh whole.
for f in "$SCRIPTS_DIR"/*.sh; do
    [ -e "$f" ] || continue
    b="$(basename "$f")"
    # Enumerated by the name-glob passes above — never double-add.
    case "$b" in check-*.sh|test-*.sh) continue ;; esac
    marker="$(grep -m1 -E '^#[[:space:]]*guard-layer:[[:space:]]*source' "$f" 2>/dev/null || true)"
    [ -n "$marker" ] || continue
    parse_marker "$f" "$marker"
    add_member "$b" static-check "bash $f $P_EXTRA" "$P_CLASS" "$P_REASON" "$f"
done

if [ "$WITH_TESTS" -eq 1 ]; then
    # Always FAIL: the unit suite is the floor the release gate stands on.
    add_member "cargo test --workspace" unit-tests "cargo test --workspace" fail ""
fi

if [ -n "$ONLY_CLASS" ]; then
    # T-3918: m_timeout is filtered WITH the others. It was left out, so after filtering
    # m_timeout[i] belonged to another member: runme-fixtures.sh (declares 900 s) ran under
    # the 300 s default and was reported ERROR on every --only-class fail run. Every array
    # add_member appends to must be rebuilt here, or the indices drift apart.
    f_name=(); f_kind=(); f_cmd=(); f_class=(); f_reason=(); f_timeout=()
    j=0
    while [ "$j" -lt "${#m_name[@]}" ]; do
        if [ "${m_class[$j]}" = "$ONLY_CLASS" ]; then
            f_name+=("${m_name[$j]}"); f_kind+=("${m_kind[$j]}"); f_cmd+=("${m_cmd[$j]}")
            f_class+=("${m_class[$j]}"); f_reason+=("${m_reason[$j]}"); f_timeout+=("${m_timeout[$j]:-}")
        fi
        j=$((j+1))
    done
    m_name=("${f_name[@]+"${f_name[@]}"}"); m_kind=("${f_kind[@]+"${f_kind[@]}"}")
    m_cmd=("${f_cmd[@]+"${f_cmd[@]}"}"); m_class=("${f_class[@]+"${f_class[@]}"}")
    m_reason=("${f_reason[@]+"${f_reason[@]}"}"); m_timeout=("${f_timeout[@]+"${f_timeout[@]}"}")
fi

total=${#m_name[@]}

if [ "$total" -eq 0 ]; then
    # Fail closed. An empty layer is never a clean bill — it means discovery broke
    # or every marker was lost, which is worse than any single guard firing.
    if [ "$FORMAT" = json ]; then
        printf '{"ok":false,"error":"no guard-layer members discovered","members":[],"summary":{"total":0}}\n'
    else
        echo "run-guard-layer: no members discovered under $SCRIPTS_DIR / $TESTS_DIR — enumeration failed" >&2
        echo "  A source-level check joins the layer with a '# guard-layer: source' header marker." >&2
    fi
    exit 2
fi

# ------------------------------------------------------------------- --list ---
if [ "$LIST_ONLY" -eq 1 ]; then
    if [ "$FORMAT" = json ]; then
        printf '{"ok":true,"members":['
        i=0
        while [ "$i" -lt "$total" ]; do
            [ "$i" -eq 0 ] || printf ','
            # reason + cmd (T-3267): the WARN escalation filer quotes both into the
            # task it files, so it reads them from here rather than re-parsing markers.
            printf '{"name":%s,"kind":%s,"class":%s,"reason":%s,"cmd":%s}' \
                "$(printf '%s' "${m_name[$i]}" | jq -R .)" \
                "$(printf '%s' "${m_kind[$i]}" | jq -R .)" \
                "$(printf '%s' "${m_class[$i]}" | jq -R .)" \
                "$(jq -n --arg v "${m_reason[$i]}" '$v')" \
                "$(jq -n --arg v "${m_cmd[$i]}" '$v')"
            i=$((i+1))
        done
        printf '],"summary":{"total":%s,"unclassified":%s,"malformed_markers":%s}}\n' "$total" "${#unclassified[@]}" "${#malformed[@]}"
    else
        echo "guard-layer members ($total):"
        i=0
        while [ "$i" -lt "$total" ]; do
            printf '  %-14s %-9s %s\n' "${m_kind[$i]}" "${m_class[$i]}" "${m_name[$i]}"
            i=$((i+1))
        done
        for u in "${malformed[@]+"${malformed[@]}"}"; do
            echo "  MALFORMED: $u"
        done
        if [ "${#unclassified[@]}" -gt 0 ]; then
            echo
            echo "unclassified checks + suites (${#unclassified[@]}) — no '# guard-layer:' marker:"
            for u in "${unclassified[@]}"; do echo "  $u"; done
        fi
    fi
    exit 0
fi

# -------------------------------------------------------------------- run -----
# T-3090: per-member elapsed_s is timed unconditionally (two `date` reads around
# an already-subprocessed member — negligible overhead) so a cost question about
# the layer never again needs an ad-hoc, one-off timing wrapper. `date +%s.%N` is
# GNU-coreutils (the layer already assumes bash arrays, not POSIX sh).
r_verdict=(); r_rc=(); r_elapsed=()
if [ -n "$JSONL_PATH" ]; then
    : > "$JSONL_PATH" || { echo "run-guard-layer: cannot write --jsonl $JSONL_PATH" >&2; exit 2; }
fi
pass_n=0; fail_n=0; err_n=0
# Per-tier tallies (T-3260). fail_n/err_n above stay the tier-blind totals.
ffail_n=0; ferr_n=0; wfail_n=0; werr_n=0; ifail_n=0; ierr_n=0

# ledger_get <member> — prints the recorded first-seen-red time, or nothing.
ledger_get() {
    [ -f "$LEDGER" ] || return 0
    awk -v m="$1" '!/^[[:space:]]*#/ && $1==m {print $2; exit}' "$LEDGER"
}
# red_age_days <iso> — whole days since <iso> relative to NOW_EPOCH (or empty).
red_age_days() {
    local t; t="$(date -u -d "$1" +%s 2>/dev/null)" || return 0
    [ -n "$t" ] && echo $(( (NOW_EPOCH - t) / 86400 ))
}

i=0
while [ "$i" -lt "$total" ]; do
    t0="$(date +%s.%N)"
    out="$(timeout "$(member_eff_timeout "$i")" bash -c "${m_cmd[$i]}" 2>&1)"; rc=$?
    t1="$(date +%s.%N)"
    elapsed="$(awk -v a="$t0" -v b="$t1" 'BEGIN{printf "%.3f", (b-a)}')"
    # `timeout` reports 124 on expiry — a member that hangs is a tooling error,
    # never a pass. Any rc outside {0,1} is treated as ERROR for the same reason:
    # an unexpected status means we do not know what the guard found.
    case "$rc" in
        0) verdict=PASS;  pass_n=$((pass_n+1)) ;;
        1) verdict=FAIL;  fail_n=$((fail_n+1)) ;;
        *) verdict=ERROR; err_n=$((err_n+1)) ;;
    esac
    r_verdict+=("$verdict"); r_rc+=("$rc"); r_elapsed+=("$elapsed")
    case "${m_class[$i]}:$verdict" in
        warn:FAIL) wfail_n=$((wfail_n+1)) ;; warn:ERROR) werr_n=$((werr_n+1)) ;;
        info:FAIL) ifail_n=$((ifail_n+1)) ;; info:ERROR) ierr_n=$((ierr_n+1)) ;;
        fail:FAIL) ffail_n=$((ffail_n+1)) ;; fail:ERROR) ferr_n=$((ferr_n+1)) ;;
    esac
    # T-2983: persist this member's verdict now, not after the last member, so an
    # interrupted run still leaves evidence. The full output is kept — CI's human
    # view caps each member at OUTPUT_LINES and the finding can be below the cap.
    if [ -n "$JSONL_PATH" ]; then
        jq -cn --arg name "${m_name[$i]}" --arg kind "${m_kind[$i]}" \
            --argjson rc "$rc" --arg verdict "$verdict" --argjson elapsed_s "$elapsed" \
            --arg output "$out" --arg class "${m_class[$i]}" \
            '{name:$name, kind:$kind, class:$class, rc:$rc, verdict:$verdict, elapsed_s:$elapsed_s, output:$output}' \
            >> "$JSONL_PATH"
    fi

    # What the operator is SHOWN. A FAIL-tier member shows its raw verdict. A red WARN
    # member shows WARN (its raw FAIL/ERROR in the tag). An INFO member never shows red.
    shown="$verdict"; tag=""
    case "${m_class[$i]}:$verdict" in
        warn:PASS) tag=" [warn]" ;;
        warn:*)    shown=WARN; tag=" [warn: $verdict]" ;;
        info:*)    shown=INFO; tag=" [info]" ;;
    esac
    if [ "$FORMAT" = human ]; then
        if [ "$verdict" != PASS ] || [ "$QUIET" -eq 0 ]; then
            printf '  %-5s %-14s %-6s %s%s\n' "$shown" "${m_kind[$i]}" "${elapsed}s" "${m_name[$i]}" "$tag"
        fi
        if [ "$verdict" != PASS ] || { [ "${m_class[$i]}" = info ] && [ "$QUIET" -eq 0 ]; }; then
            # Surface the member's own words — the runner never paraphrases a
            # finding, so the operator acts on the guard's message, not ours.
            printf '%s\n' "$out" | sed -n "1,${OUTPUT_LINES}p" | sed 's/^/        │ /'
            # No silent caps: if the member said more than we showed, say so and
            # name the command that prints the rest. A truncated finding list that
            # looks complete is how a real finding gets missed.
            outlines=$(printf '%s\n' "$out" | wc -l)
            if [ "$outlines" -gt "$OUTPUT_LINES" ]; then
                echo "        │ … $((outlines - OUTPUT_LINES)) more line(s) suppressed — run: ${m_cmd[$i]}"
            fi
            [ "$rc" -eq 124 ] && echo "        │ (timed out after $(member_eff_timeout "$i")s)"
        fi
    fi
    i=$((i+1))
done

# T-3260: under EVERY gate only FAIL-tier members set the exit code. WARN reds are
# reported (section + annotation + ledger clock); INFO is printed only. `--gate` is
# kept so release.yml / doc-lint.yml invocations stay valid and the JSON names it.
g_fail=$ffail_n; g_err=$ferr_n
if [ "$g_fail" -gt 0 ]; then exit_rc=1
elif [ "$g_err" -gt 0 ]; then exit_rc=2
else exit_rc=0
fi

# ---------------------------------------------------- WARN clock (ledger) -----
# r_first[i] = first-seen-red time for red WARN members ("" = clock not started).
r_first=()
i=0
while [ "$i" -lt "$total" ]; do
    fr=""
    if [ "${m_class[$i]}" = warn ] && [ "${r_verdict[$i]}" != PASS ]; then
        fr="$(ledger_get "${m_name[$i]}")"
    fi
    r_first+=("$fr"); i=$((i+1))
done
if [ "$RECORD_WARN" -eq 1 ]; then
    now_iso="$(date -u -d "@$NOW_EPOCH" +%Y-%m-%dT%H:%M:%SZ)"
    tmpl="$(mktemp)" || { echo "run-guard-layer: mktemp failed — ledger not updated" >&2; exit 2; }
    {
        echo "# guard-warn-first-red (T-3260) — WARN-tier guard members currently red, with"
        echo "# the UTC time each was FIRST seen red. Written only by run-guard-layer.sh"
        echo "# --record-warn (the host's release canary); read by every run and by"
        echo "# check-release-publication-freshness.sh, which escalates after ${ESCALATE_DAYS} days."
        echo "# Do not hand-edit a date to silence escalation — fix the member, or reclassify it."
        i=0
        while [ "$i" -lt "$total" ]; do
            if [ "${m_class[$i]}" = warn ] && [ "${r_verdict[$i]}" != PASS ]; then
                fr="${r_first[$i]}"; [ -n "$fr" ] || { fr="$now_iso"; r_first[$i]="$now_iso"; }
                printf '%s  %s\n' "${m_name[$i]}" "$fr"
            fi
            i=$((i+1))
        done
    } > "$tmpl"
    mkdir -p "$(dirname "$LEDGER")" && mv "$tmpl" "$LEDGER" || {
        rm -f "$tmpl"; echo "run-guard-layer: cannot write ledger $LEDGER" >&2; exit 2; }
fi

# ------------------------------------------------------------------ report ----
total_elapsed="$(printf '%s\n' "${r_elapsed[@]}" | awk '{s+=$1} END{printf "%.3f", s+0}')"

# warn_line <i> — one-line description of a red WARN member, with its clock.
warn_line() {
    local fr="${r_first[$1]}" age since
    if [ -n "$fr" ]; then
        age="$(red_age_days "$fr")"
        since="red since $fr (${age:-?}d)"
        if [ -n "$age" ] && [ "$age" -gt "$ESCALATE_DAYS" ]; then since="ESCALATED — $since, over ${ESCALATE_DAYS}d"; fi
    else
        since="clock not started (no entry in $LEDGER; the host's --record-warn run starts it)"
    fi
    printf '%s %s — %s; %s' "${m_name[$1]}" "${r_verdict[$1]}" "${m_reason[$1]}" "$since"
}
# GitHub annotations + step summary (T-3260). JSON mode writes annotations to stderr
# so stdout stays one JSON document; the runner reads workflow commands from both.
if [ "$ANNOTATE" -eq 1 ] && [ $((wfail_n + werr_n)) -gt 0 ]; then
    i=0
    while [ "$i" -lt "$total" ]; do
        if [ "${m_class[$i]}" = warn ] && [ "${r_verdict[$i]}" != PASS ]; then
            if [ "$FORMAT" = json ]; then
                printf '::warning title=guard-layer WARN: %s::%s\n' "${m_name[$i]}" "$(warn_line "$i")" >&2
            else
                printf '::warning title=guard-layer WARN: %s::%s\n' "${m_name[$i]}" "$(warn_line "$i")"
            fi
        fi
        i=$((i+1))
    done
fi
if [ -n "${GITHUB_STEP_SUMMARY:-}" ] && [ $((wfail_n + werr_n)) -gt 0 ]; then
    {
        echo "### guard layer — $((wfail_n + werr_n)) WARN member(s) red (non-gating)"
        i=0
        while [ "$i" -lt "$total" ]; do
            if [ "${m_class[$i]}" = warn ] && [ "${r_verdict[$i]}" != PASS ]; then
                echo "- $(warn_line "$i")"
            fi
            i=$((i+1))
        done
    } >> "$GITHUB_STEP_SUMMARY" 2>/dev/null || true
fi

if [ "$FORMAT" = json ]; then
    printf '{"ok":%s,"members":[' "$([ "$exit_rc" -eq 0 ] && echo true || echo false)"
    i=0
    while [ "$i" -lt "$total" ]; do
        [ "$i" -eq 0 ] || printf ','
        printf '{"name":%s,"kind":%s,"class":%s,"rc":%s,"verdict":%s,"first_red":%s,"elapsed_s":%s}' \
            "$(printf '%s' "${m_name[$i]}" | jq -R .)" \
            "$(printf '%s' "${m_kind[$i]}" | jq -R .)" \
            "$(printf '%s' "${m_class[$i]}" | jq -R .)" \
            "${r_rc[$i]}" \
            "$(printf '%s' "${r_verdict[$i]}" | jq -R .)" \
            "$([ -n "${r_first[$i]}" ] && printf '%s' "${r_first[$i]}" | jq -R . || echo null)" \
            "${r_elapsed[$i]}"
        i=$((i+1))
    done
    # advisory_fired/advisory_errored are kept as aliases of warn_* for T-3258 consumers.
    printf '],"summary":{"total":%s,"passed":%s,"fired":%s,"errored":%s,"gate":"%s","warn_fired":%s,"warn_errored":%s,"info_nonzero":%s,"advisory_fired":%s,"advisory_errored":%s,"malformed_markers":%s,"unclassified":%s,"with_tests":%s,"exit_code":%s,"total_elapsed_s":%s}}\n' \
        "$total" "$pass_n" "$fail_n" "$err_n" "$GATE" "$wfail_n" "$werr_n" "$((ifail_n + ierr_n))" "$wfail_n" "$werr_n" "${#malformed[@]}" "${#unclassified[@]}" \
        "$([ "$WITH_TESTS" -eq 1 ] && echo true || echo false)" "$exit_rc" "$total_elapsed"
    exit "$exit_rc"
fi

echo
# WARN section (T-3260): printed under EVERY gate whenever a WARN member is red, so a
# non-gating finding is never mistaken for a pass. An ERROR here is a guard that
# could not look — reported as WARN, never as clean.
if [ $((wfail_n + werr_n)) -gt 0 ]; then
    echo "WARN (non-gating) — $((wfail_n + werr_n)) member(s) red; still real, escalates after ${ESCALATE_DAYS}d red:"
    i=0
    while [ "$i" -lt "$total" ]; do
        if [ "${m_class[$i]}" = warn ] && [ "${r_verdict[$i]}" != PASS ]; then
            echo "  WARN  $(warn_line "$i")"
        fi
        i=$((i+1))
    done
    echo
fi
for u in "${malformed[@]+"${malformed[@]}"}"; do
    echo "  MALFORMED marker: $u"
done
w_red=$((wfail_n + werr_n))
if [ "$exit_rc" -eq 0 ] && [ "$w_red" -gt 0 ]; then
    echo "guard layer: PASS (gate=$GATE) — every FAIL-tier member clean; $w_red WARN member(s) red above (${total_elapsed}s wall)"
elif [ "$exit_rc" -eq 0 ] && [ $((fail_n + err_n)) -gt 0 ]; then
    echo "guard layer: PASS (gate=$GATE) — every FAIL-tier member clean; INFO members printed above (${total_elapsed}s wall)"
elif [ "$exit_rc" -eq 0 ]; then
    echo "guard layer: PASS — $pass_n/$total members clean (${total_elapsed}s wall)"
elif [ "$exit_rc" -eq 1 ]; then
    echo "guard layer: FIRING — $ffail_n FAIL-tier guard(s) found something ($pass_n passed, $ferr_n errored, $w_red WARN red, ${total_elapsed}s wall)"
    echo "  A firing guard is a real finding. Act on the member's own message above."
else
    echo "guard layer: TOOLING ERROR — $ferr_n FAIL-tier member(s) could not run ($pass_n passed, $w_red WARN red, ${total_elapsed}s wall)"
    echo "  This is NOT a clean bill: those guards found nothing because they never looked."
fi
if [ "${#unclassified[@]}" -gt 0 ] && [ "$QUIET" -eq 0 ]; then
    echo "  note: ${#unclassified[@]} check/suite script(s) carry no '# guard-layer:' marker and were not run"
    echo "        (runtime canaries belong to cron; live-hub suites cannot join a"
    echo "         run-anywhere layer — run --list to see them)"
fi
[ "$WITH_TESTS" -eq 0 ] && [ "$QUIET" -eq 0 ] && \
    echo "  note: cargo test --workspace not run — pass --tests to include it"
exit "$exit_rc"
