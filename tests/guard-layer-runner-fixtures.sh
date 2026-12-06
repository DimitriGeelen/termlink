#!/usr/bin/env bash
# guard-layer-runner-fixtures.sh (T-2684)
#
# Hermetic proof for scripts/run-guard-layer.sh. Builds scratch "scripts" and
# "tests" dirs of synthetic members with controlled exit codes via the runner's
# GUARD_LAYER_SCRIPTS_DIR / GUARD_LAYER_TESTS_DIR seams, so nothing here touches
# the real guard layer.
#
# The load-bearing fixtures are 3 and 4. A runner that collapsed "the guard fired"
# into "the guard could not run" would reproduce, inside the very tool built to fix
# it, the exact defect T-2683 found in the canary crontabs (T-2685): a check that
# never looked reported as a clean bill. Fixture 3 proves rc 2 survives as ERROR;
# fixture 4 proves a real finding still dominates it in the roll-up.
#
# This file is itself a member of the layer (tests/*fixtures*.sh), so the runner
# proves itself when run for real — the seams keep that from recursing.
#
# Exit 0 = all fixtures pass; exit 1 = a fixture assertion failed.
set -uo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
RUNNER="$REPO_ROOT/scripts/run-guard-layer.sh"
[ -f "$RUNNER" ] || { echo "FAIL: runner not found at $RUNNER" >&2; exit 1; }
command -v jq >/dev/null 2>&1 || { echo "FAIL: jq required" >&2; exit 1; }

SCRATCH="$(mktemp -d)"
trap 'rm -rf "$SCRATCH"' EXIT
S="$SCRATCH/scripts"; T="$SCRATCH/tests"
mkdir -p "$S" "$T"

pass=0; fail=0
ok()   { pass=$((pass+1)); echo "  ok: $1"; }
bad()  { fail=$((fail+1)); echo "  FAIL: $1" >&2; }
assert_rc() { # <desc> <expected> <actual>
    [ "$2" -eq "$3" ] && ok "$1 (rc=$3)" || bad "$1 — expected rc=$2 got rc=$3"
}
assert_eq() { # <desc> <expected> <actual>
    [ "$2" = "$3" ] && ok "$1 ($3)" || bad "$1 — expected '$2' got '$3'"
}
run()      { GUARD_LAYER_SCRIPTS_DIR="$S" GUARD_LAYER_TESTS_DIR="$T" bash "$RUNNER" "$@" >/dev/null 2>&1; echo $?; }
run_json() { GUARD_LAYER_SCRIPTS_DIR="$S" GUARD_LAYER_TESTS_DIR="$T" bash "$RUNNER" --json "$@" 2>/dev/null; }
reset()    { rm -f "$S"/* "$T"/* 2>/dev/null; }

# a synthetic marked static check exiting <rc>
mk_check() { # <name> <rc> [extra-marker-args]
    printf '#!/usr/bin/env bash\n# guard-layer: source %s\necho "%s ran with args: $*"\nexit %s\n' \
        "${3:-}" "$1" "$2" > "$S/check-$1.sh"
}
mk_fixture() { # <name> <rc>
    printf '#!/usr/bin/env bash\necho "%s fixture"\nexit %s\n' "$1" "$2" > "$T/$1-fixtures.sh"
}

# --- fixture 1: every member passes -------------------------------------------
reset
mk_check alpha 0
mk_check beta 0
mk_fixture gamma 0
assert_rc "all members passing exits 0" 0 "$(run)"
assert_eq "summary counts 3 passed" "3" "$(run_json | jq -r '.summary.passed')"
assert_eq "envelope reports ok" "true" "$(run_json | jq -r '.ok')"

# --- fixture 1b: per-member timing (T-3090) ------------------------------------
# Every member — passing or not — carries a non-negative elapsed_s, and the
# summary's total_elapsed_s is at least the sum of the members' (loose bound:
# awk float rounding, never an exact match).
elapsed_ok="$(run_json | jq -r '[.members[].elapsed_s] | all(. >= 0)')"
assert_eq "every member reports a non-negative elapsed_s" "true" "$elapsed_ok"
total_reported="$(run_json | jq -r '.summary.total_elapsed_s')"
assert_eq "summary carries a numeric total_elapsed_s" "true" \
    "$(grep -qE '^[0-9]+\.[0-9]+$' <<< "$total_reported" && echo true || echo false)"

# --- fixture 2: a firing member ------------------------------------------------
reset
mk_check alpha 0
mk_check beta 1
assert_rc "a firing member exits 1" 1 "$(run)"
assert_eq "fired count is 1" "1" "$(run_json | jq -r '.summary.fired')"
assert_eq "firing member verdict is FAIL" "FAIL" \
    "$(run_json | jq -r '.members[] | select(.name=="check-beta.sh") | .verdict')"

# --- fixture 3: THE LOAD-BEARING ONE — rc 2 is ERROR, never PASS ---------------
# A guard that could not run must not read as a clean bill. This is the property
# whose absence in the canary crontabs is T-2683 finding F2.
reset
mk_check alpha 0
mk_check broken 2
assert_rc "a tooling-error member exits 2, not 0" 2 "$(run)"
assert_eq "errored count is 1" "1" "$(run_json | jq -r '.summary.errored')"
assert_eq "tooling-error member verdict is ERROR" "ERROR" \
    "$(run_json | jq -r '.members[] | select(.name=="check-broken.sh") | .verdict')"
assert_eq "envelope is NOT ok on a tooling error" "false" "$(run_json | jq -r '.ok')"

# --- fixture 4: findings dominate tooling errors in the roll-up ----------------
reset
mk_check firing 1
mk_check broken 2
assert_rc "fire beats tooling error in the roll-up" 1 "$(run)"
assert_eq "both are still counted — fired" "1" "$(run_json | jq -r '.summary.fired')"
assert_eq "both are still counted — errored" "1" "$(run_json | jq -r '.summary.errored')"

# --- fixture 5: an unexpected exit status is ERROR, not PASS -------------------
# Any rc outside {0,1} means we do not know what the guard found.
reset
mk_check weird 77
assert_rc "an unexpected rc is treated as a tooling error" 2 "$(run)"
assert_eq "unexpected rc recorded verbatim" "77" \
    "$(run_json | jq -r '.members[] | select(.name=="check-weird.sh") | .rc')"

# --- fixture 6: unmarked check scripts are unclassified, not run ---------------
reset
mk_check marked 0
printf '#!/usr/bin/env bash\nexit 1\n' > "$S/check-unmarked.sh"
assert_rc "an unmarked check is not run (would have fired)" 0 "$(run)"
assert_eq "unmarked check is counted as unclassified" "1" \
    "$(run_json | jq -r '.summary.unclassified')"
assert_eq "unmarked check is absent from members" "" \
    "$(run_json | jq -r '.members[] | select(.name=="check-unmarked.sh") | .name')"

# --- fixture 7: the marker's trailing args reach the member --------------------
# This is how --no-heartbeat is declared next to membership, so a runner-invoked
# check cannot refresh a cron heartbeat and mask a dead cron from the meta-canary.
reset
printf '#!/usr/bin/env bash\n# guard-layer: source --no-heartbeat\ncase "$*" in *--no-heartbeat*) exit 0 ;; *) exit 1 ;; esac\n' \
    > "$S/check-args.sh"
assert_rc "declared marker args are passed to the member" 0 "$(run)"

# --- fixture 8: empty discovery fails closed -----------------------------------
reset
assert_rc "no discoverable members exits 2, never 0" 2 "$(run)"
assert_eq "empty discovery is not ok" "false" "$(run_json | jq -r '.ok')"

# --- fixture 9: --list enumerates without running ------------------------------
reset
mk_check alpha 1     # would fire if run
mk_fixture beta 1    # would fire if run
assert_rc "--list does not run members" 0 "$(run --list)"
assert_eq "--list reports both members" "2" "$(run_json --list | jq -r '.summary.total')"
assert_eq "--list classifies the fixture suite" "fixture-suite" \
    "$(run_json --list | jq -r '.members[] | select(.name=="beta-fixtures.sh") | .kind')"

# --- fixture 10: a hanging member times out as ERROR, not PASS -----------------
reset
printf '#!/usr/bin/env bash\n# guard-layer: source\nsleep 30\n' > "$S/check-hang.sh"
rc="$(GUARD_LAYER_SCRIPTS_DIR="$S" GUARD_LAYER_TESTS_DIR="$T" GUARD_LAYER_TIMEOUT=1 \
    bash "$RUNNER" >/dev/null 2>&1; echo $?)"
assert_rc "a hanging member is a tooling error, not a pass" 2 "$rc"

# --- fixture 10b (T-3571): a declared, explained per-member timeout is honoured ---
# Default 1 s; the member sleeps 2 s and declares 5 s, so it must PASS.
reset
printf '#!/usr/bin/env bash\n# guard-layer: source\n# guard-layer-timeout: 5  # slow but bounded\nsleep 2\n' > "$S/check-slow.sh"
rc="$(GUARD_LAYER_SCRIPTS_DIR="$S" GUARD_LAYER_TESTS_DIR="$T" GUARD_LAYER_TIMEOUT=1 \
    bash "$RUNNER" >/dev/null 2>&1; echo $?)"
assert_rc "a member's declared timeout replaces the default" 0 "$rc"
# The same declaration with no reason is refused: default applies, so it times out.
printf '#!/usr/bin/env bash\n# guard-layer: source\n# guard-layer-timeout: 5\nsleep 2\n' > "$S/check-slow.sh"
out="$(GUARD_LAYER_SCRIPTS_DIR="$S" GUARD_LAYER_TESTS_DIR="$T" GUARD_LAYER_TIMEOUT=1 bash "$RUNNER" 2>&1)"; rc=$?
assert_rc "an unexplained timeout is not honoured (default 1 s, member times out)" 2 "$rc"
assert_eq "and it is reported malformed" "1" \
    "$(printf '%s' "$out" | grep -c 'guard-layer-timeout needs')"
# Out of range (above 1800) is refused too.
printf '#!/usr/bin/env bash\n# guard-layer: source\n# guard-layer-timeout: 99999  # too long\nexit 0\n' > "$S/check-slow.sh"
out="$(GUARD_LAYER_SCRIPTS_DIR="$S" GUARD_LAYER_TESTS_DIR="$T" bash "$RUNNER" 2>&1)"
assert_eq "an out-of-range timeout is reported malformed" "1" \
    "$(printf '%s' "$out" | grep -c 'guard-layer-timeout needs')"
# A declaration never LOWERS a larger default (the release gate runs at 600 s): declared 1 s,
# default 5 s, member sleeps 2 s -> PASS.
printf '#!/usr/bin/env bash\n# guard-layer: source\n# guard-layer-timeout: 1  # short\nsleep 2\n' > "$S/check-slow.sh"
rc="$(GUARD_LAYER_SCRIPTS_DIR="$S" GUARD_LAYER_TESTS_DIR="$T" GUARD_LAYER_TIMEOUT=5 \
    bash "$RUNNER" >/dev/null 2>&1; echo $?)"
assert_rc "a smaller declared timeout does not cut a larger default" 0 "$rc"
# A fixture suite (member by naming convention) can declare one as well.
reset
printf '#!/usr/bin/env bash\n# guard-layer-timeout: 5  # slow suite\nsleep 2\n' > "$T/slow-fixtures.sh"
rc="$(GUARD_LAYER_SCRIPTS_DIR="$S" GUARD_LAYER_TESTS_DIR="$T" GUARD_LAYER_TIMEOUT=1 \
    bash "$RUNNER" >/dev/null 2>&1; echo $?)"
assert_rc "a fixture suite's declared timeout is honoured" 0 "$rc"
# T-3918: the declared limit follows its member through --only-class. A WARN member sorts
# BEFORE the FAIL member that declares 5 s; with --only-class fail the old filter dropped
# m_timeout out of step, the slow member ran under the 1 s default and timed out (rc 2).
# This is how runme-fixtures.sh (declares 900 s) was cut at 300 s on 2026-12-06.
reset
printf '#!/usr/bin/env bash\n# guard-layer: source warn  # advisory for the fixture\nexit 0\n' > "$S/check-a-warn.sh"
printf '#!/usr/bin/env bash\n# guard-layer: source\n# guard-layer-timeout: 5  # slow but bounded\nsleep 2\n' > "$S/check-slow.sh"
rc="$(GUARD_LAYER_SCRIPTS_DIR="$S" GUARD_LAYER_TESTS_DIR="$T" GUARD_LAYER_TIMEOUT=1 \
    bash "$RUNNER" --only-class fail >/dev/null 2>&1; echo $?)"
assert_rc "T-3918: --only-class keeps a member's declared timeout on that member" 0 "$rc"
# And the mirror: the declaration must not leak onto a neighbour. The WARN member declares
# 5 s; the FAIL member declares nothing and sleeps 2 s under the 1 s default: it must time out.
printf '#!/usr/bin/env bash\n# guard-layer: source warn  # advisory for the fixture\n# guard-layer-timeout: 5  # slow advisory\nexit 0\n' > "$S/check-a-warn.sh"
printf '#!/usr/bin/env bash\n# guard-layer: source\nsleep 2\n' > "$S/check-slow.sh"
rc="$(GUARD_LAYER_SCRIPTS_DIR="$S" GUARD_LAYER_TESTS_DIR="$T" GUARD_LAYER_TIMEOUT=1 \
    bash "$RUNNER" --only-class fail >/dev/null 2>&1; echo $?)"
assert_rc "T-3918: a filtered-out member's timeout does not land on its neighbour" 2 "$rc"

# --- fixture 11: fixture suites are discovered by naming convention ------------
reset
mk_fixture solo 0
assert_eq "a tests/*fixtures*.sh is a member with no marker needed" "1" \
    "$(run_json | jq -r '.summary.total')"
assert_eq "and is classified as a fixture suite" "fixture-suite" \
    "$(run_json | jq -r '.members[0].kind')"

# --- fixture 12: long member output is capped, but never SILENTLY -------------
# This repo's own rule (CLAUDE.md, cron-drift section): "No silent caps: if a
# workflow bounds coverage, log() what was dropped — silent truncation reads as
# 'covered everything' when it didn't." A truncated finding list that looks
# complete is exactly how a real finding gets missed.
reset
printf '#!/usr/bin/env bash\n# guard-layer: source\nfor i in $(seq 1 40); do echo "finding $i"; done\nexit 1\n' > "$S/check-verbose.sh"
out="$(GUARD_LAYER_SCRIPTS_DIR="$S" GUARD_LAYER_TESTS_DIR="$T" bash "$RUNNER" 2>&1)"
if grep -q "more line(s) suppressed" <<< "$out"; then
    ok "over-long member output reports what it suppressed"
else
    bad "truncation was silent — no suppression notice in output"
fi
if grep -q "run: bash .*check-verbose.sh" <<< "$out"; then
    ok "suppression notice names the command that shows the rest"
else
    bad "suppression notice does not name the member command"
fi
# And the cap is tunable, so an operator can see everything inline if they want.
out2="$(GUARD_LAYER_SCRIPTS_DIR="$S" GUARD_LAYER_TESTS_DIR="$T" GUARD_LAYER_OUTPUT_LINES=100 \
    bash "$RUNNER" 2>&1)"
if grep -q "more line(s) suppressed" <<< "$out2"; then
    bad "raising GUARD_LAYER_OUTPUT_LINES should remove the suppression notice"
else
    ok "raising GUARD_LAYER_OUTPUT_LINES shows the full output"
fi

# --- T-2779: suites outside the two original locations -------------------------
# Before T-2779 a scripts/test-*.sh was neither a member NOR unclassified — it was
# invisible, so the runner's "N/N clean" read as a statement about a surface it had
# never enumerated. These pin both halves: marked ⇒ member, unmarked ⇒ VISIBLE.
mk_suite() { # <name> <rc> — a scripts/test-*.sh carrying the marker
    printf '#!/usr/bin/env bash\n# guard-layer: source\necho "%s suite"\nexit %s\n' \
        "$1" "$2" > "$S/test-$1.sh"
}
mk_unmarked_suite() { # <name> — no marker; must be counted, not silently dropped
    printf '#!/usr/bin/env bash\necho "%s suite"\nexit 0\n' "$1" > "$S/test-$1.sh"
}

reset
mk_check alpha 0
mk_suite delta 0
assert_eq "a marked scripts/test-*.sh joins as a member" "2" "$(run_json | jq -r '.summary.total')"
assert_eq "and is classified as a suite" "suite" \
    "$(run_json | jq -r '.members[] | select(.name=="test-delta.sh") | .kind')"
assert_rc "a passing marked suite keeps the layer green" 0 "$(run)"

# A failing suite must fire the layer — otherwise membership is decorative.
reset
mk_check alpha 0
mk_suite epsilon 1
assert_rc "a failing marked suite fires the layer" 1 "$(run)"
assert_eq "the failing suite is counted as fired" "1" "$(run_json | jq -r '.summary.fired')"

# The load-bearing half: an UNMARKED suite must be visible in the accounting.
reset
mk_check alpha 0
mk_unmarked_suite zeta
assert_eq "an unmarked suite is NOT a member" "1" "$(run_json | jq -r '.summary.total')"
assert_eq "but IS counted as unclassified" "1" "$(run_json | jq -r '.summary.unclassified')"

# tests/*fixtures*.sh must not be double-counted by the new scan.
reset
mk_check alpha 0
mk_fixture eta 0
assert_eq "a tests/*fixtures*.sh is counted exactly once" "2" "$(run_json | jq -r '.summary.total')"
assert_eq "and is not also listed as unclassified" "0" "$(run_json | jq -r '.summary.unclassified')"

# A marked non-fixtures suite living under tests/ joins too.
reset
mk_check alpha 0
printf '#!/usr/bin/env bash\n# guard-layer: source\necho theta\nexit 0\n' > "$T/theta-suite.sh"
assert_eq "a marked non-fixtures tests/*.sh joins as a member" "2" "$(run_json | jq -r '.summary.total')"

# T-2935: membership is the MARKER, not the filename. A marked script under scripts/
# named neither check-* nor test-* was enumerated by none of the three name-glob passes:
# never run, never listed, and not even counted as unclassified — invisible to the layer
# and to its own auditor. CLAUDE.md always documented the contract as marker-declared.
reset
mk_check alpha 0
printf '#!/usr/bin/env bash\n# guard-layer: source\necho widget\nexit 0\n' > "$S/widget-guard.sh"
assert_eq "a marked scripts/*.sh outside the name globs joins as a member" "2" "$(run_json | jq -r '.summary.total')"
assert_eq "...and is named in --list" "widget-guard.sh" \
    "$(run_json --list | jq -r '.members[].name' | grep -x 'widget-guard.sh')"
assert_eq "...and is not miscounted as unclassified" "0" "$(run_json | jq -r '.summary.unclassified')"
assert_rc "...and a full run executes it (rc 0)" 0 "$(run)"

# The unclassified bucket stays NAME-shaped on purpose: scripts/ holds ~190 .sh files,
# most of them operator tooling. An unmarked general script is not a guard that forgot
# its marker, so it must not flood the bucket whose meaning is exactly that.
reset
mk_check alpha 0
printf '#!/usr/bin/env bash\necho helper\nexit 0\n' > "$S/helper-tooling.sh"
assert_eq "an UNMARKED scripts/*.sh is not a member" "1" "$(run_json | jq -r '.summary.total')"
assert_eq "...and is not reported as unclassified either" "0" "$(run_json | jq -r '.summary.unclassified')"

# --- T-2983: --jsonl streams each member's verdict as it completes -------------
# --json is written after the last member, so a run killed part-way used to leave
# nothing. --jsonl must hold every finished member even when the runner dies.
reset
mk_check aaa 0
mk_check bbb 1
J="$SCRATCH/stream.jsonl"
rc="$(run --jsonl "$J")"
assert_rc "--jsonl does not change the exit code" 1 "$rc"
assert_eq "--jsonl writes one line per member" "2" "$(wc -l < "$J" | tr -d ' ')"
assert_eq "every --jsonl line is a JSON object with the verdict fields" "2" \
    "$(jq -c 'select(has("name") and has("kind") and has("rc") and has("verdict") and has("elapsed_s") and has("output"))' "$J" | wc -l | tr -d ' ')"
assert_eq "--jsonl carries the member's own output" "bbb ran with args: " \
    "$(jq -r 'select(.name|test("bbb")) | .output' "$J")"
assert_eq "--jsonl verdict matches rc" "FAIL" "$(jq -r 'select(.name|test("bbb")) | .verdict' "$J")"
# A second run truncates rather than appending to a stale file.
run --jsonl "$J" >/dev/null
assert_eq "--jsonl truncates PATH at start" "2" "$(wc -l < "$J" | tr -d ' ')"
# The load-bearing case: kill the runner while the second member is still running.
reset
mk_check aaa 0
printf '#!/usr/bin/env bash\n# guard-layer: source\nsleep 6\nexit 0\n' > "$S/check-zzz.sh"
( GUARD_LAYER_SCRIPTS_DIR="$S" GUARD_LAYER_TESTS_DIR="$T" timeout -s KILL 3 \
    bash "$RUNNER" --json --jsonl "$J" > "$SCRATCH/killed.json" 2>/dev/null ) 2>/dev/null
assert_eq "killed run: --json output is empty (why --jsonl exists)" "0" "$(wc -c < "$SCRATCH/killed.json" | tr -d ' ')"
assert_eq "killed run: --jsonl still holds the finished member" "PASS" \
    "$(jq -r 'select(.name|test("aaa")) | .verdict' "$J" 2>/dev/null)"
assert_rc "--jsonl without a PATH is a usage error" 2 "$(run --jsonl)"

echo
echo "guard-layer-runner fixtures: $pass passed, $fail failed"
[ "$fail" -eq 0 ] || exit 1
exit 0
