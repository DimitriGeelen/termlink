#!/usr/bin/env bash
# T-3917 — fixtures for scripts/guard-fail-ledger.sh (the FAIL-class first-red ledger).
# Hermetic: a scratch dir, canned --jsonl files, a pinned --now. No hub, no network, no git.
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
H="$ROOT/scripts/guard-fail-ledger.sh"
W="$(mktemp -d)"; trap 'rm -rf "$W"' EXIT
PASS=0; FAIL=0
ok()  { PASS=$((PASS+1)); echo "  ok   $1"; }
bad() { FAIL=$((FAIL+1)); echo "  FAIL $1"; [ $# -gt 1 ] && echo "       $2"; }
grep_all() { grep "$@" >/dev/null; }

DAY=86400; T0=1796500000                      # 2026-12-05T20:26:40Z
ISO0="$(date -u -d "@$T0" +%Y-%m-%dT%H:%M:%SZ)"
L="$W/ledger"
j() { printf '{"name":"%s","kind":"static-check","rc":0,"verdict":"%s","elapsed_s":1.0,"output":""}\n' "$1" "$2"; }
run() { out="$(bash "$H" --ledger "$L" "$@" 2>"$W/err")"; rc=$?; }

echo "== guard-fail-ledger =="
# 1. all green, no ledger: clean, and the ledger is created with no member line
{ j check-a.sh PASS; j b-fixtures.sh PASS; } > "$W/r1"
run --jsonl "$W/r1" --now "$T0"
if [ "$rc" = 0 ] && [ -z "$out" ] && [ -f "$L" ] && ! grep_all -v '^#' "$L"; then ok "all green: rc 0, no line, empty ledger written"
else bad "all green" "rc=$rc out=$out"; fi

# 2. a member turns red: NEW, rc 1, first-red = now
{ j check-a.sh FAIL; j b-fixtures.sh PASS; } > "$W/r2"
run --jsonl "$W/r2" --now "$T0"
if [ "$rc" = 1 ] && [ "$out" = "NEW	check-a.sh	FAIL	$ISO0	0" ] && grep_all "^check-a.sh  $ISO0  FAIL$" "$L"; then ok "turned red: NEW with first-red = now, rc 1, recorded"
else bad "NEW" "rc=$rc out=$out ledger=$(grep -v '^#' "$L")"; fi

# 3. three days later still red: STANDING, the date does NOT move, age 3
run --jsonl "$W/r2" --now $((T0 + 3*DAY + 100))
if [ "$rc" = 1 ] && [ "$out" = "STANDING	check-a.sh	FAIL	$ISO0	3" ] && grep_all "^check-a.sh  $ISO0  FAIL$" "$L"; then ok "still red: STANDING, first-red unchanged, age 3 days"
else bad "STANDING" "rc=$rc out=$out"; fi

# 4. NEW sorts before STANDING, and an ERROR (a member that could not finish) counts as red
{ j check-a.sh FAIL; j b-fixtures.sh ERROR; } > "$W/r4"
run --jsonl "$W/r4" --now $((T0 + 4*DAY))
first="$(printf '%s\n' "$out" | head -1 | cut -f1,2,3)"; second="$(printf '%s\n' "$out" | sed -n 2p | cut -f1,2,5)"
if [ "$rc" = 1 ] && [ "$first" = "NEW	b-fixtures.sh	ERROR" ] && [ "$second" = "STANDING	check-a.sh	4" ]; then ok "ERROR is red; NEW is listed before STANDING"
else bad "ERROR + order" "rc=$rc out=$out"; fi

# 5. a member in the ledger that did NOT run is UNKNOWN: kept, rc 1, never assumed green
{ j b-fixtures.sh PASS; } > "$W/r5"
run --jsonl "$W/r5" --now $((T0 + 5*DAY))
if [ "$rc" = 1 ] && printf '%s\n' "$out" | grep_all "^UNKNOWN	check-a.sh	-	$ISO0	5$" \
   && printf '%s\n' "$out" | grep_all '^CLEARED	b-fixtures.sh	PASS' \
   && grep_all "^check-a.sh  $ISO0  FAIL$" "$L" && ! grep_all '^b-fixtures.sh' "$L"; then ok "absent from the run: UNKNOWN and kept (rc 1); the one that went green is CLEARED and dropped"
else bad "UNKNOWN / CLEARED" "rc=$rc out=$out ledger=$(grep -v '^#' "$L")"; fi

# 6. everything green again: CLEARED, rc 0, ledger empty
{ j check-a.sh PASS; j b-fixtures.sh PASS; } > "$W/r6"
run --jsonl "$W/r6" --now $((T0 + 6*DAY))
if [ "$rc" = 0 ] && [ "$(printf '%s\n' "$out" | cut -f1,2)" = "CLEARED	check-a.sh" ] && ! grep_all -v '^#' "$L"; then ok "green again: CLEARED, rc 0, ledger empty"
else bad "CLEARED" "rc=$rc out=$out"; fi

# 7. --no-write reports but leaves the ledger alone
before="$(sha256sum < "$L")"
run --jsonl "$W/r2" --now $((T0 + 7*DAY)) --no-write
if [ "$rc" = 1 ] && [ "$(printf '%s' "$out" | cut -f1)" = NEW ] && [ "$(sha256sum < "$L")" = "$before" ]; then ok "--no-write: reported, ledger byte-identical"
else bad "--no-write" "rc=$rc out=$out"; fi

echo "== tooling is never clean =="
: > "$W/empty"
run --jsonl "$W/empty" --now "$T0";        [ "$rc" = 2 ] && ok "empty jsonl => rc 2" || bad "empty jsonl" "rc=$rc"
run --jsonl "$W/nope" --now "$T0";         [ "$rc" = 2 ] && ok "missing jsonl => rc 2" || bad "missing jsonl" "rc=$rc"
printf 'not json\n' > "$W/garbage"
run --jsonl "$W/garbage" --now "$T0";      [ "$rc" = 2 ] && ok "unparseable jsonl => rc 2" || bad "garbage jsonl" "rc=$rc"
printf '{"name":"x","verdict":"MAYBE"}\n' > "$W/badverdict"
run --jsonl "$W/badverdict" --now "$T0";   [ "$rc" = 2 ] && ok "unknown verdict => rc 2" || bad "bad verdict" "rc=$rc"
printf 'check-a.sh  yesterday  FAIL\n' > "$W/badledger"
out="$(bash "$H" --ledger "$W/badledger" --jsonl "$W/r2" --now "$T0" 2>/dev/null)"; rc=$?
if [ "$rc" = 2 ] && [ "$(cat "$W/badledger")" = "check-a.sh  yesterday  FAIL" ]; then ok "unreadable ledger date => rc 2, ledger not overwritten"
else bad "bad ledger" "rc=$rc"; fi
bash "$H" --now "$T0" >/dev/null 2>&1;     [ $? = 2 ] && ok "no --jsonl => rc 2" || bad "no --jsonl"
bash "$H" --jsonl "$W/r2" --bogus >/dev/null 2>&1; [ $? = 2 ] && ok "unknown argument => rc 2" || bad "unknown argument"

echo "== mutant (must turn case 5 red) =="
# Treat a member that did not run as green: the UNKNOWN case must then go wrong.
sed 's/^    elif v is None:.*$/    elif False:/' "$H" > "$W/mutant.sh"
if cmp -s "$H" "$W/mutant.sh"; then bad "mutant did not apply (the anchor line changed)"
else
    printf 'check-a.sh  %s  FAIL\n' "$ISO0" > "$W/ml"
    mo="$(bash "$W/mutant.sh" --ledger "$W/ml" --jsonl "$W/r5" --now $((T0 + 5*DAY)) 2>/dev/null)"; mrc=$?
    if [ "$mrc" = 0 ] && ! printf '%s\n' "$mo" | grep_all '^UNKNOWN'; then ok "M absent-is-green → case 5 goes red (load-bearing)"
    else bad "mutant survived" "rc=$mrc out=$mo"; fi
fi

echo ""
echo "guard-fail-ledger fixtures: $PASS passed, $FAIL failed"
[ "$FAIL" = 0 ] || exit 1
exit 0
