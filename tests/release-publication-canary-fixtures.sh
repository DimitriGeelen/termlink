#!/usr/bin/env bash
# T-3243 — fixtures for scripts/check-release-publication-freshness.sh.
#
# Hermetic (PL-213): every case drives the canary through RELEASE_PUB_TEST_DIR
# (canned raw `gh api` responses + rc + stderr) and RELEASE_PUB_TEST_NOW, so no
# network, no gh, no GitHub state. Every case passes --no-heartbeat except the
# heartbeat case, which runs a COPY inside a scratch git repo so a fixture run can
# never refresh the real cron heartbeat (that would mask a dead cron, T-1723).
#
# Weighted toward the firing and fail-closed cases: a canary that is trivially
# green when its inputs are healthy proves nothing on its own.
set -uo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CHK="${CHK:-$REPO_ROOT/scripts/check-release-publication-freshness.sh}"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
PASS=0; FAIL=0
ok()  { PASS=$((PASS+1)); echo "  ok   $1"; }
bad() { FAIL=$((FAIL+1)); echo "  FAIL $1 — $2"; }

NOW=1790000000                           # 2026-09-21T14:13:20Z
iso() { date -u -d "@$1" +%Y-%m-%dT%H:%M:%SZ; }
RECENT="$(iso $((NOW - 2*86400)))"       # 2 days old
OLD="$(iso $((NOW - 10*86400)))"         # 10 days old

# world <name> — a healthy baseline: published release, both workflows green 2d ago
world() {
    W="$TMP/$1"; mkdir -p "$W"
    echo "v9.9.9" > "$W/tag.txt"
    echo '{"tag_name":"v9.9.9","draft":false,"published_at":"2026-09-20T10:00:00Z"}' > "$W/release.json"
    for wf in install-check.yml doc-lint.yml; do
        echo "{\"total_count\":1,\"workflow_runs\":[{\"created_at\":\"$RECENT\",\"head_sha\":\"abcdef0123456\",\"conclusion\":\"success\"}]}" > "$W/runs-$wf.json"
    done
}
# T-3260: never read the real WARN ledger from a fixture — point at an absent file;
# the escalation cases below set their own.
export GUARD_WARN_LEDGER="$TMP/no-warn-ledger"
run() { # run <world-dir> [args...] → OUT, RC
    local w="$1"; shift
    OUT="$(RELEASE_PUB_TEST_DIR="$w" RELEASE_PUB_TEST_NOW="$NOW" bash "$CHK" --no-heartbeat "$@" 2>&1)"; RC=$?
}
expect() { # expect <label> <rc> [grep-pattern]
    if [ "$RC" = "$2" ] && { [ -z "${3:-}" ] || grep -- "$3" <<< "$OUT" >/dev/null; }; then ok "$1 (rc=$RC)"
    else bad "$1" "want rc=$2${3:+ + /$3/}, got rc=$RC: $(head -3 <<< "$OUT")"; fi
}

echo "T-3243 release-publication canary fixtures"

echo "== healthy =="
world h; run "$W";           expect "H1 published release + both workflows green is healthy" 0 "healthy"
run "$W" --quiet
if [ "$RC" = "0" ] && [ -z "$OUT" ]; then ok "H2 --quiet is SILENT when healthy (empty log = healthy)"
else bad "H2 --quiet healthy" "rc=$RC out=[$OUT]"; fi

echo "== firing: release =="
world r1; printf '' > "$W/release.json"; echo 1 > "$W/release.rc"; echo "gh: Not Found (HTTP 404)" > "$W/release.err"
run "$W";                    expect "R1 newest tag with NO release (HTTP 404) FIRES and names the tag" 1 "v9.9.9 has NO GitHub Release"
world r2; echo '{"tag_name":"v9.9.9","draft":true,"published_at":null}' > "$W/release.json"
run "$W";                    expect "R2 a DRAFT release FIRES" 1 "only a DRAFT"

echo "== firing: workflows =="
world w1; echo '{"total_count":0,"workflow_runs":[]}' > "$W/runs-install-check.yml.json"
run "$W";                    expect "W1 a workflow never green on main FIRES" 1 "install-check.yml has NO successful run"
world w2; echo "{\"workflow_runs\":[{\"created_at\":\"$OLD\",\"head_sha\":\"0123456789\"}]}" > "$W/runs-doc-lint.yml.json"
run "$W";                    expect "W2 last green older than the window FIRES with its age" 1 "doc-lint.yml last green on main 10d ago"
run "$W" --max-age-days 30;  expect "W3 the same run inside a wider window is healthy" 0
world w4; echo '{"total_count":0,"workflow_runs":[]}' > "$W/runs-doc-lint.yml.json"
echo 1 > "$W/release.rc"; echo "gh: Not Found (HTTP 404)" > "$W/release.err"
run "$W" --json
if [ "$RC" = "1" ] && python3 -c 'import json,sys; d=json.loads(sys.stdin.read()); sys.exit(0 if len(d["firing"])==2 and not d["ok"] else 1)' <<< "$OUT"
then ok "W4 two independent findings are BOTH reported (rc=1, 2 in firing[])"
else bad "W4 both findings" "rc=$RC: $OUT"; fi

echo "== fail-closed (exit 2, never healthy) =="
world t1; printf '' > "$W/tag.txt"
run "$W";                    expect "T1 no v* tag is tooling, not healthy" 2 "no v\* tag"
world t2; echo 1 > "$W/release.rc"; echo "gh: Bad credentials (HTTP 401)" > "$W/release.err"
run "$W";                    expect "T2 a non-404 release error (auth) is tooling, not a finding" 2 "release lookup"
world t3; echo 'not json' > "$W/release.json"
run "$W";                    expect "T3 an unparseable release response is tooling" 2 "unparseable release"
world t4; echo 1 > "$W/runs-doc-lint.yml.rc"; echo "error connecting to api.github.com" > "$W/runs-doc-lint.yml.err"
run "$W";                    expect "T4 a failed run lookup is tooling" 2 "run lookup for doc-lint.yml"
world t5; echo '{"nope":1}' > "$W/runs-install-check.yml.json"
run "$W";                    expect "T5 an unparseable runs response is tooling" 2 "unparseable runs"
world t6
echo 1 > "$W/release.rc"; echo "gh: HTTP 500" > "$W/release.err"
run "$W" --json
if [ "$RC" = "2" ] && python3 -c 'import json,sys; d=json.loads(sys.stdin.read().splitlines()[0]); sys.exit(0 if d["verdict"]=="tooling" and d["ok"] is False else 1)' <<< "$OUT"
then ok "T6 --json on tooling says verdict=tooling, ok=false (rc=2)"
else bad "T6 json tooling" "rc=$RC: $OUT"; fi

echo "== flags =="
world f1; run "$W" --json
if [ "$RC" = "0" ] && python3 -c 'import json,sys; d=json.loads(sys.stdin.read()); sys.exit(0 if d["ok"] and d["scope"] and len(d["checks"])==4 else 1)' <<< "$OUT"
then ok "F1 --json healthy carries ok, scope and one entry per check"
else bad "F1 json healthy" "rc=$RC: $OUT"; fi
world f2; echo 1 > "$W/release.rc"; echo "gh: Not Found (HTTP 404)" > "$W/release.err"
run "$W" --quiet
if [ "$RC" = "1" ] && head -1 <<< "$OUT" | grep -E '^=== [0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z ===$' >/dev/null
then ok "F2 a firing --quiet entry opens with a dated frame (T-3002)"
else bad "F2 dated frame" "rc=$RC: $(head -2 <<< "$OUT")"; fi
run "$W" --bogus;            expect "F3 unknown argument is rc=2" 2
run "$W" --max-age-days 0;   expect "F4 --max-age-days 0 is rc=2" 2
run "$W" --max-age-days x;   expect "F5 non-numeric --max-age-days is rc=2" 2
world f6; run "$W" --workflows "install-check.yml"
expect "F6 --workflows narrows the watched set" 0
grep -q "doc-lint" <<< "$OUT" && bad "F6b doc-lint excluded" "still reported: $OUT" || ok "F6b an unwatched workflow is not reported"

echo "== heartbeat (EXIT trap, T-2843) =="
HR="$TMP/hbrepo"; mkdir -p "$HR/scripts" && git -C "$HR" init -q && cp "$CHK" "$HR/scripts/"
world hb
( cd "$HR" && RELEASE_PUB_TEST_DIR="$W" RELEASE_PUB_TEST_NOW="$NOW" bash scripts/check-release-publication-freshness.sh >/dev/null 2>&1 )
[ -s "$HR/.context/working/.release-publication-canary.heartbeat" ] && ok "B1 a completed run writes the heartbeat" || bad "B1 heartbeat" "not written"
rm -rf "$HR/.context"
( cd "$HR" && RELEASE_PUB_TEST_DIR="$W" RELEASE_PUB_TEST_NOW="$NOW" bash scripts/check-release-publication-freshness.sh --no-heartbeat >/dev/null 2>&1 )
[ -e "$HR/.context/working/.release-publication-canary.heartbeat" ] && bad "B2 --no-heartbeat" "heartbeat written anyway" || ok "B2 --no-heartbeat writes no heartbeat"
echo 1 > "$W/release.rc"; echo "gh: HTTP 500" > "$W/release.err"
( cd "$HR" && RELEASE_PUB_TEST_DIR="$W" RELEASE_PUB_TEST_NOW="$NOW" bash scripts/check-release-publication-freshness.sh >/dev/null 2>&1 )
[ -s "$HR/.context/working/.release-publication-canary.heartbeat" ] && ok "B3 a tooling exit still writes the heartbeat (the run completed)" || bad "B3 heartbeat on tooling" "not written"

echo "== WARN-guard escalation (T-3260) =="
iso() { date -u -d "@$1" +%Y-%m-%dT%H:%M:%SZ; }
LED="$TMP/warn-ledger"
world e1; printf '# hdr\ncheck-old-warn.sh  %s\n' "$(iso $((NOW - 15*86400)))" > "$LED"
OUT="$(GUARD_WARN_LEDGER="$LED" RELEASE_PUB_TEST_DIR="$W" RELEASE_PUB_TEST_NOW="$NOW" bash "$CHK" --no-heartbeat 2>&1)"; RC=$?
expect "E1 a WARN member red 15d (> 14d) ESCALATES and names the member" 1 "check-old-warn.sh has been red since"
world e2; printf 'check-new-warn.sh  %s\n' "$(iso $((NOW - 13*86400)))" > "$LED"
OUT="$(GUARD_WARN_LEDGER="$LED" RELEASE_PUB_TEST_DIR="$W" RELEASE_PUB_TEST_NOW="$NOW" bash "$CHK" --no-heartbeat 2>&1)"; RC=$?
expect "E2 a WARN member red 13d does NOT escalate yet (clock shown)" 0 "escalates after 14d"
world e3; printf 'check-x.sh  %s\n' "$(iso $((NOW - 14*86400 + 60)))" > "$LED"
OUT="$(GUARD_WARN_LEDGER="$LED" RELEASE_PUB_TEST_DIR="$W" RELEASE_PUB_TEST_NOW="$NOW" bash "$CHK" --no-heartbeat 2>&1)"; RC=$?
expect "E3 just under 14d does not escalate" 0
world e4; printf 'check-x.sh  not-a-date\n' > "$LED"
OUT="$(GUARD_WARN_LEDGER="$LED" RELEASE_PUB_TEST_DIR="$W" RELEASE_PUB_TEST_NOW="$NOW" bash "$CHK" --no-heartbeat 2>&1)"; RC=$?
expect "E4 an unparseable ledger time is tooling, never healthy" 2 "unparseable first-red"
MUTE="$TMP/mutant-esc.sh"
sed 's/? "ESC" : "OK"/? "OK" : "OK"/' "$CHK" > "$MUTE"
if cmp -s "$CHK" "$MUTE"; then bad "M2 escalation mutant applied" "sed matched nothing"
else
    world m2; printf 'check-old-warn.sh  %s\n' "$(iso $((NOW - 15*86400)))" > "$LED"
    OUT="$(GUARD_WARN_LEDGER="$LED" RELEASE_PUB_TEST_DIR="$W" RELEASE_PUB_TEST_NOW="$NOW" bash "$MUTE" --no-heartbeat 2>&1)"; RC=$?
    [ "$RC" = "0" ] && ok "M2 with escalation muted, E1's input reads healthy — so E1 is load-bearing" \
                    || bad "M2 escalation mutant" "expected rc=0, got rc=$RC"
fi

echo "== mutant: the release check disabled must turn a case red =="
MUT="$TMP/mutant.sh"
sed 's/FIRING+=("release/CHECKS+=("release-muted/' "$CHK" > "$MUT"
if cmp -s "$CHK" "$MUT"; then bad "M0 mutant applied" "sed matched nothing — the mutant would test nothing"
else
    world m1; echo 1 > "$W/release.rc"; echo "gh: Not Found (HTTP 404)" > "$W/release.err"
    OUT="$(RELEASE_PUB_TEST_DIR="$W" RELEASE_PUB_TEST_NOW="$NOW" bash "$MUT" --no-heartbeat 2>&1)"; RC=$?
    [ "$RC" = "0" ] && ok "M1 with the release finding muted, R1's input reads healthy — so R1 is load-bearing" \
                    || bad "M1 mutant" "expected the mutant to go green (rc=0), got rc=$RC"
fi

echo "== FAIL-class sweep (T-3917) =="
# The layer is never run from a fixture: with RELEASE_PUB_TEST_DIR the canned per-member
# result is $W/guard-fail.jsonl. The ledger is a scratch file, never the real one.
gj() { printf '{"name":"%s","kind":"static-check","rc":0,"verdict":"%s","elapsed_s":1.0,"output":""}\n' "$1" "$2"; }
export GUARD_FAIL_LEDGER="$TMP/fail-ledger"
# T-3925: the cargo probe is pinned to a command every host has, so S0-S9 do not depend on this host's toolchain.
export GUARD_FAIL_CARGO_PROBE=bash
world s0; { gj check-a.sh FAIL; gj b-fixtures.sh PASS; } > "$W/guard-fail.jsonl"
run "$W"
if [ "$RC" = "0" ] && ! grep -- 'guard-fail' <<< "$OUT" >/dev/null && [ ! -e "$GUARD_FAIL_LEDGER" ]; then ok "S0 without --fail-sweep nothing is run, said or written (a plain run is unchanged)"
else bad "S0 no sweep by default" "rc=$RC: $(grep -- guard-fail <<< "$OUT" | head -2)"; fi
world s1; { gj check-a.sh PASS; gj b-fixtures.sh PASS; } > "$W/guard-fail.jsonl"
run "$W" --fail-sweep;       expect "S1 all FAIL-class members green: healthy, and says how many ran" 0 "guard-fail: no FAIL-class member red (2 ran)"
world s2; { gj check-a.sh FAIL; gj b-fixtures.sh PASS; } > "$W/guard-fail.jsonl"
run "$W" --fail-sweep;       expect "S2 a member turned red: FIRES naming it as NEW" 1 "NEW: FAIL-class guard check-a.sh is FAIL"
NOW=$((NOW + 3*86400)); run "$W" --fail-sweep; NOW=$((NOW - 3*86400))
expect "S3 three days later: FIRES as red since the first sweep (3d), not as new" 1 "check-a.sh is FAIL, red since $(iso "$NOW") (3d)"
if ! grep -- 'NEW: ' <<< "$OUT" >/dev/null; then ok "S3b a standing red is not called NEW again"; else bad "S3b" "$(grep -- 'NEW: ' <<< "$OUT")"; fi
{ gj check-a.sh FAIL; gj b-fixtures.sh ERROR; } > "$W/guard-fail.jsonl"
run "$W" --fail-sweep;       expect "S4 a member that could not finish (ERROR) is red too" 1 "NEW: FAIL-class guard b-fixtures.sh is ERROR"
{ gj b-fixtures.sh PASS; } > "$W/guard-fail.jsonl"
run "$W" --fail-sweep;       expect "S5 a red member missing from the sweep is reported, never assumed green" 1 "check-a.sh did not run on this sweep"
: > "$W/guard-fail.jsonl"
run "$W" --fail-sweep;       expect "S6 a sweep with no member result is a tooling error, never clean" 2 "FAIL-class sweep gave no usable result"
rm -f "$W/guard-fail.jsonl"
run "$W" --fail-sweep;       expect "S7 a missing sweep result is a tooling error" 2 "FAIL-class sweep gave no usable result"
world s8; { gj check-a.sh FAIL; } > "$W/guard-fail.jsonl"; rm -f "$GUARD_FAIL_LEDGER"
run "$W" --fail-sweep --json
if [ "$RC" = "1" ] && python3 -c 'import json,sys; d=json.loads(sys.stdin.read()); sys.exit(0 if d["verdict"]=="firing" and any(f["check"]=="guard-fail" and "check-a.sh" in f["detail"] for f in d["firing"]) and any(c["check"]=="guard-fail:check-a.sh" and c["state"]=="firing" for c in d["checks"]) else 1)' <<< "$OUT"
then ok "S8 --json carries the red member in firing[] and checks[]"
else bad "S8 json" "rc=$RC: $OUT"; fi
# S9: the LAST line of a firing run names the red FAIL-class guards (NEW apart from standing).
# canary-status.sh and the session-start alert show the last signal-bearing line; before this
# it was the generic SCOPE text and no guard was named where the operator looks.
world s9; rm -f "$GUARD_FAIL_LEDGER"; { gj check-a.sh FAIL; gj b-fixtures.sh PASS; } > "$W/guard-fail.jsonl"
run "$W" --fail-sweep >/dev/null
{ gj check-a.sh FAIL; gj b-fixtures.sh FAIL; } > "$W/guard-fail.jsonl"
NOW=$((NOW + 2*86400)); run "$W" --fail-sweep; NOW=$((NOW - 2*86400))
last="$(printf '%s\n' "$OUT" | grep -v '^[[:space:]]*$' | tail -1)"
if [ "$RC" = "1" ] && [ "$last" = "  FAIL-class red 2: NEW b-fixtures; standing a 2d" ]; then ok "S9 the last line names the red guards: NEW b-fixtures; standing a 2d"
else bad "S9 last line" "rc=$RC last=[$last]"; fi
# S10 (T-3925): no cargo for the sweep => one FIRING line naming that cause, even with every member green.
world s10; rm -f "$GUARD_FAIL_LEDGER"; { gj check-a.sh PASS; } > "$W/guard-fail.jsonl"; mkdir -p "$TMP/no-cargo-dir"
GUARD_FAIL_CARGO_PROBE=no-such-cargo-t3925 GUARD_FAIL_CARGO_DIR="$TMP/no-cargo-dir" run "$W" --fail-sweep
expect "S10 cargo not found for the sweep: FIRES naming the cause" 1 "cargo is not on the sweep's PATH"
# S11 (T-3925): the cargo dir is put on the PATH the layer runs under (a stub named like the probe is found there).
mkdir -p "$TMP/cargo-dir"; printf '#!/bin/sh\nexit 0\n' > "$TMP/cargo-dir/stub-cargo-t3925"; chmod +x "$TMP/cargo-dir/stub-cargo-t3925"
GUARD_FAIL_CARGO_PROBE=stub-cargo-t3925 GUARD_FAIL_CARGO_DIR="$TMP/cargo-dir" run "$W" --fail-sweep
expect "S11 a cargo that exists only in the cargo dir is found: healthy" 0 "guard-fail: no FAIL-class member red (1 ran)"
unset GUARD_FAIL_LEDGER GUARD_FAIL_CARGO_PROBE

echo ""
echo "release-publication canary fixtures: $PASS passed, $FAIL failed"
[ "$FAIL" = "0" ] || exit 1
