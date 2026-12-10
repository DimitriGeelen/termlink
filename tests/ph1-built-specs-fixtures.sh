#!/usr/bin/env bash
# Fixtures for tests/ph1-built-specs.sh (T-3718, arc-011 plan unit P-39). Hermetic: a fake cargo
# and a fake mutant runner through the PH1_* seams; no build, no hub, no network.
# What is pinned: a spec passes only on named tests that RAN and passed; a missing, ignored or
# failed test, an empty test binary, a surviving mutant and a broken manifest are each red.
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
RUNNER="$ROOT/tests/ph1-built-specs.sh"
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
PASS=0; FAIL=0
# L-387: never pipe into `grep -q` under pipefail (it can exit 141 on a match); grep_all reads all input.
grep_all() { grep "$@" >/dev/null; }
ok()  { PASS=$((PASS+1)); printf '  PASS  %s\n' "$1"; }
bad() { FAIL=$((FAIL+1)); printf '  FAIL  %s\n' "$1"; [ $# -gt 1 ] && printf '        %s\n' "$2"; }

mkdir -p "$T/root/tests" "$T/patches" "$T/out"
: > "$T/root/tests/suite-fixtures.sh"; : > "$T/patches/fc-04-no-claim-file.patch"
# fake cargo: `test -p <pkg> --test <bin>` prints $T/out/<bin>.log and exits with $T/out/<bin>.rc (default 0)
cat > "$T/cargo" <<'EOS'
#!/usr/bin/env bash
D="${FAKE_OUT:?}"
[ "$1" = build ] && exit "${FAKE_BUILD_RC:-0}"
bin=""; while [ $# -gt 0 ]; do [ "$1" = --test ] && bin="$2"; shift; done
cat "$D/$bin.log" 2>/dev/null; exit "$(cat "$D/$bin.rc" 2>/dev/null || echo 0)"
EOS
# fake mutant runner: prints what $FAKE_MUTANT says and exits accordingly
cat > "$T/mutants" <<'EOS'
#!/usr/bin/env bash
name="$2"
case "${FAKE_MUTANT:-killed}" in
    killed)   printf 'FC-4   %-40s killed    --test deliver_tests x\n' "$name"; echo "arc011-mutants: PASS: all 1 mutants turned their test red"; exit 0 ;;
    survived) printf 'FC-4   %-40s SURVIVED  --test deliver_tests x\n' "$name"; echo "arc011-mutants: FAIL: 1 of 1 mutants survived"; exit 1 ;;
    none)     echo "arc011-mutants: PASS: all 0 mutants turned their test red"; exit 0 ;;
    tooling)  echo "arc011-mutants: BASELINE RED" >&2; exit 2 ;;
esac
EOS
chmod +x "$T/cargo" "$T/mutants"
manifest() { printf '# comment\n%s\n' "$1" > "$T/m.tsv"; }
good_logs() {
    printf 'running 2 tests\ntest alpha_one ... ok\ntest alpha_two ... ok\n\ntest result: ok. 2 passed; 0 failed; 0 ignored\n' > "$T/out/alpha.log"
    printf 'running 1 test\ntest beta_one ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored\n' > "$T/out/beta.log"
    rm -f "$T"/out/*.rc
}
run() { PH1_ROOT="$T/root" PH1_MANIFEST="$T/m.tsv" PH1_CARGO="$T/cargo" PH1_MUTANTS="$T/mutants" PH1_PATCH_DIR="$T/patches" FAKE_OUT="$T/out" bash "$RUNNER" "$@" 2>&1; }
TAB=$'\t'
BASE="E-1${TAB}ci${TAB}alpha::alpha_one,beta::beta_one${TAB}fc-04-no-claim-file${TAB}-
E-2${TAB}ci${TAB}alpha::*${TAB}-${TAB}whole binary
E-3${TAB}guard${TAB}tests/suite-fixtures.sh${TAB}-${TAB}a suite
E-4${TAB}manual${TAB}-${TAB}-${TAB}needs an operator"

manifest "$BASE"; good_logs
out=$(run run); rc=$?
if [ "$rc" = 0 ] && echo "$out" | grep_all '^PASS   E-1  2 test(s); control: fc-04-no-claim-file' && echo "$out" | grep_all '^PASS   E-2  2 test(s)' \
   && echo "$out" | grep_all '^GUARD  E-3  tests/suite-fixtures.sh' && echo "$out" | grep_all '^MANUAL E-4  needs an operator' \
   && echo "$out" | grep_all '2 passed, 0 failed'; then ok "all named tests ran and passed => one line per spec, exit 0"
else bad "green run" "rc=$rc: $out"; fi

out=$(run list); rc=$?
if [ "$rc" = 0 ] && echo "$out" | grep_all '^E-1 .*alpha::alpha_one, beta::beta_one (control: fc-04-no-claim-file)' && echo "$out" | grep_all '2 run here, 1 in the guard-layer job, 1 not runnable in CI'; then ok "list names every spec, its tests and its control"
else bad "list" "rc=$rc: $out"; fi

good_logs; sed -i 's/^test beta_one ... ok$/test beta_renamed ... ok/' "$T/out/beta.log"
out=$(run run); rc=$?
if [ "$rc" = 1 ] && echo "$out" | grep_all '^FAIL   E-1  beta::beta_one did not run (renamed or deleted?)' && echo "$out" | grep_all '^PASS   E-2'; then ok "a named test that did not run => that spec FAILs, exit 1 (never a silent pass)"
else bad "renamed test" "rc=$rc: $out"; fi

good_logs; sed -i 's/^test alpha_one ... ok$/test alpha_one ... FAILED/; s/ok. 2 passed; 0 failed/FAILED. 1 passed; 1 failed/' "$T/out/alpha.log"; echo 101 > "$T/out/alpha.rc"
out=$(run run); rc=$?
if [ "$rc" = 1 ] && echo "$out" | grep_all '^FAIL   E-1  alpha::alpha_one FAILED' && echo "$out" | grep_all '^FAIL   E-2  test binary alpha failed' && echo "$out" | grep_all 'tail of alpha'; then ok "a failing test => both specs that depend on it FAIL, the log tail is shown, exit 1"
else bad "failing test" "rc=$rc: $out"; fi

good_logs; sed -i 's/^test beta_one ... ok$/test beta_one ... ignored/' "$T/out/beta.log"
out=$(run run); rc=$?
if [ "$rc" = 1 ] && echo "$out" | grep_all '^FAIL   E-1  beta::beta_one is ignored'; then ok "an ignored test => FAIL"
else bad "ignored test" "rc=$rc: $out"; fi

good_logs; printf 'running 0 tests\n\ntest result: ok. 0 passed; 0 failed; 1 ignored\n' > "$T/out/alpha.log"
manifest "E-2${TAB}ci${TAB}alpha::*${TAB}-${TAB}whole binary"
out=$(run run); rc=$?
if [ "$rc" = 1 ] && echo "$out" | grep_all '^FAIL   E-2  test binary alpha ran no test'; then ok "a test binary that runs no test => FAIL (the case found on the real acceptance binary)"
else bad "empty binary" "rc=$rc: $out"; fi

manifest "$BASE"; good_logs
out=$(FAKE_BUILD_RC=1 run run); rc=$?
if [ "$rc" = 2 ] && echo "$out" | grep_all 'cargo build -p termlink failed'; then ok "the hub binary does not build => tooling, exit 2, not a verdict"
else bad "build fails" "rc=$rc: $out"; fi

for bad_m in "E-1${TAB}ci${TAB}-${TAB}-${TAB}x|a ci row names no test" "E-1${TAB}guard${TAB}tests/absent.sh${TAB}-${TAB}x|does not exist" \
             "E-1${TAB}ci${TAB}alpha::alpha_one${TAB}fc-99-not-there${TAB}x|control patch fc-99-not-there is not in" "E-1${TAB}somewhere${TAB}a::b${TAB}-${TAB}x|where is 'somewhere'" \
             "X-1${TAB}ci${TAB}a::b${TAB}-${TAB}x|is not a spec id" "E-1${TAB}ci${TAB}a::b|fewer than five columns"; do
    manifest "${bad_m%%|*}"
    out=$(run run); rc=$?
    if [ "$rc" = 2 ] && echo "$out" | grep_all -F "${bad_m##*|}"; then ok "broken manifest (${bad_m##*|}) => exit 2"
    else bad "manifest: ${bad_m##*|}" "rc=$rc: $out"; fi
done
manifest "E-1${TAB}ci${TAB}alpha::alpha_one${TAB}-${TAB}x
E-1${TAB}ci${TAB}alpha::alpha_two${TAB}-${TAB}y"
out=$(run list); rc=$?
if [ "$rc" = 2 ] && echo "$out" | grep_all 'names a spec twice: E-1'; then ok "a spec named twice => exit 2"
else bad "duplicate spec" "rc=$rc: $out"; fi

manifest "$BASE"
out=$(FAKE_MUTANT=killed run mutant fc-04-no-claim-file); rc=$?
if [ "$rc" = 0 ] && echo "$out" | grep_all 'KILLED: the seeded mutant fc-04-no-claim-file turned its test red'; then ok "the seeded mutant is killed => exit 0"
else bad "mutant killed" "rc=$rc: $out"; fi
out=$(FAKE_MUTANT=survived run mutant fc-04-no-claim-file); rc=$?
if [ "$rc" = 1 ] && echo "$out" | grep_all 'SURVIVED: fc-04-no-claim-file did not turn its test red'; then ok "the seeded mutant survives => exit 1"
else bad "mutant survived" "rc=$rc: $out"; fi
out=$(FAKE_MUTANT=none run mutant fc-04-no-claim-file); rc=$?
if [ "$rc" = 2 ] && echo "$out" | grep_all 'did not give a verdict'; then ok "the runner reports 'all 0 mutants' => no verdict, exit 2 (never counted as killed)"
else bad "mutant none" "rc=$rc: $out"; fi
out=$(FAKE_MUTANT=tooling run mutant fc-04-no-claim-file); rc=$?
if [ "$rc" = 2 ]; then ok "the mutant runner's own tooling error => exit 2"
else bad "mutant tooling" "rc=$rc: $out"; fi
out=$(run mutant fc-77-absent); rc=$?
if [ "$rc" = 2 ] && echo "$out" | grep_all 'no such mutant'; then ok "a mutant that does not exist => exit 2"
else bad "mutant absent" "rc=$rc: $out"; fi

# the real manifest is well-formed and every control patch it names exists
out=$(bash "$RUNNER" list); rc=$?
if [ "$rc" = 0 ] && [ "$(echo "$out" | grep -c '^E-')" -ge 20 ]; then ok "the real manifest lists its specs (at least the 20 of plan row P-39)"
else bad "real manifest" "rc=$rc: $out"; fi

echo "----------------------------------------"
echo "ph1-built-specs fixtures: $PASS passed, $FAIL failed"
[ "$FAIL" = 0 ]
