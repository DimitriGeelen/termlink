#!/usr/bin/env bash
# T-3718 (arc-011 plan unit P-39): the "PH-1 built" specs re-asserted on every push and release.
#
#   bash tests/ph1-built-specs.sh list             the specs and how each is re-asserted
#   bash tests/ph1-built-specs.sh run              run the ci specs; one PASS / FAIL line per spec
#   bash tests/ph1-built-specs.sh mutant <patch>   seed one mutant; exit 0 only when it is KILLED
#
# The specs and their tests are in tests/ph1-built-specs.tsv (one row per E-n of 05-evidence
# section 8). `run` runs each test binary the manifest names once, then judges every spec from
# that output. A named test that did not run (renamed, deleted, ignored, filtered out) is a FAIL,
# never a pass: this file exists so that a built invariant cannot disappear quietly while the rest
# of arc-011 is built on the same code.
#
# `mutant` is the control: scripts/arc011-mutants.sh applies the patch to a scratch copy, and the
# test the patch names must go red. A surviving mutant means the CI job would not notice the break.
#
# Exit: 0 all green (run) / the mutant was killed (mutant); 1 a spec failed / the mutant survived;
# 2 tooling (manifest unreadable, cargo missing, a patch that does not exist, a build that fails).
#
# Seams (tests/ph1-built-specs-fixtures.sh only): PH1_MANIFEST, PH1_CARGO, PH1_MUTANTS,
# PH1_PATCH_DIR, PH1_ROOT, PH1_SKIP_BUILD.
set -uo pipefail

ROOT="${PH1_ROOT:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"
MANIFEST="${PH1_MANIFEST:-$ROOT/tests/ph1-built-specs.tsv}"
CARGO="${PH1_CARGO:-cargo}"
MUTANTS="${PH1_MUTANTS:-$ROOT/scripts/arc011-mutants.sh}"
PATCH_DIR="${PH1_PATCH_DIR:-$ROOT/crates/termlink-sidecar/tests/mutants}"
PKG="termlink-sidecar"

die() { echo "ph1-built-specs: $*" >&2; exit 2; }

# rows: spec<TAB>where<TAB>tests<TAB>control<TAB>note
rows() { grep -v '^#' "$MANIFEST" | grep -v '^[[:space:]]*$'; }

check_manifest() {
    [ -r "$MANIFEST" ] || die "manifest not readable: $MANIFEST"
    local n=0 spec where tests control note
    while IFS=$'\t' read -r spec where tests control note; do
        n=$((n+1))
        [[ "$spec" =~ ^E-[0-9]+$ ]] || die "manifest row $n: '$spec' is not a spec id"
        [ -n "$note" ] || die "manifest row $n ($spec): fewer than five columns"
        case "$where" in
            ci) [ "$tests" != "-" ] || die "$spec: a ci row names no test" ;;
            guard) [ -f "$ROOT/$tests" ] || die "$spec: guard-layer suite $tests does not exist" ;;
            manual) ;;
            *) die "$spec: where is '$where' (ci, guard or manual)" ;;
        esac
        # a control that names a patch file must name one that exists
        if [[ "$control" == fc-* ]] && [ ! -f "$PATCH_DIR/${control%% *}.patch" ]; then
            die "$spec: control patch ${control%% *} is not in $PATCH_DIR"
        fi
    done < <(rows)
    [ "$n" -gt 0 ] || die "manifest has no rows"
    [ "$(rows | cut -f1 | sort | uniq -d | wc -l)" = 0 ] || die "manifest names a spec twice: $(rows | cut -f1 | sort | uniq -d | tr '\n' ' ')"
}

cmd_list() {
    check_manifest
    printf '%-6s %-7s %s\n' SPEC WHERE "HOW (control)"
    local spec where tests control note
    while IFS=$'\t' read -r spec where tests control note; do
        case "$where" in
            ci) printf '%-6s %-7s %s (control: %s)\n' "$spec" "$where" "${tests//,/, }" "$control" ;;
            guard) printf '%-6s %-7s %s, in the guard-layer job\n' "$spec" "$where" "$tests" ;;
            manual) printf '%-6s %-7s %s\n' "$spec" "$where" "$note" ;;
        esac
    done < <(rows)
    echo "$(rows | awk -F'\t' '$2=="ci"' | wc -l) run here, $(rows | awk -F'\t' '$2=="guard"' | wc -l) in the guard-layer job, $(rows | awk -F'\t' '$2=="manual"' | wc -l) not runnable in CI"
}

cmd_run() {
    check_manifest
    command -v "$CARGO" >/dev/null 2>&1 || die "cargo not found ($CARGO)"
    local out; out="$(mktemp -d "${TMPDIR:-/tmp}/ph1-built.XXXXXX")" || die "no temp dir"
    # shellcheck disable=SC2064
    trap "rm -rf '$out'" EXIT
    cd "$ROOT" || die "cannot enter $ROOT"
    if [ "${PH1_SKIP_BUILD:-}" != 1 ]; then
        # the integration tests start a throwaway hub from this binary
        "$CARGO" build -p termlink >"$out/build.log" 2>&1 || { tail -20 "$out/build.log" >&2; die "cargo build -p termlink failed"; }
    fi
    local bins bin
    bins="$(rows | awk -F'\t' '$2=="ci"{print $3}' | tr ',' '\n' | sed 's/::.*//' | sort -u)"
    for bin in $bins; do
        echo "ph1-built-specs: running test binary $bin"
        "$CARGO" test -p "$PKG" --test "$bin" >"$out/$bin.log" 2>&1
        echo "$?" >"$out/$bin.rc"
    done
    local spec where tests control note fails=0 pass=0 t name why n
    while IFS=$'\t' read -r spec where tests control note; do
        case "$where" in
            guard) echo "GUARD  $spec  $tests (run by the guard-layer job)"; continue ;;
            manual) echo "MANUAL $spec  $note"; continue ;;
        esac
        why=""; n=0
        for t in ${tests//,/ }; do
            bin="${t%%::*}"; name="${t#*::}"
            if [ "$name" = "*" ]; then
                if [ "$(cat "$out/$bin.rc")" != 0 ]; then why="test binary $bin failed"
                elif ! grep -Eq '^test result: ok\. [1-9][0-9]* passed; 0 failed' "$out/$bin.log"; then why="test binary $bin ran no test"
                else n=$((n + $(grep -c '^test .* \.\.\. ok$' "$out/$bin.log"))); fi
            elif grep -Fxq "test $name ... ok" "$out/$bin.log"; then n=$((n+1))
            elif grep -Fq "test $name ... FAILED" "$out/$bin.log"; then why="$bin::$name FAILED"
            elif grep -Fq "test $name ... ignored" "$out/$bin.log"; then why="$bin::$name is ignored"
            else why="$bin::$name did not run (renamed or deleted?)"; fi
            [ -z "$why" ] || break
        done
        if [ -z "$why" ]; then echo "PASS   $spec  $n test(s); control: $control"; pass=$((pass+1))
        else echo "FAIL   $spec  $why"; fails=$((fails+1)); fi
    done < <(rows)
    echo "ph1-built-specs: $pass passed, $fails failed (of the specs run here)"
    if [ "$fails" -gt 0 ]; then
        for bin in $bins; do [ "$(cat "$out/$bin.rc")" = 0 ] || { echo "--- tail of $bin ---"; tail -25 "$out/$bin.log"; }; done
        return 1
    fi
    return 0
}

cmd_mutant() {
    local name="${1:-}"
    [ -n "$name" ] || die "usage: $0 mutant <patch name without .patch>"
    [ -f "$PATCH_DIR/$name.patch" ] || die "no such mutant: $PATCH_DIR/$name.patch"
    local log; log="$(mktemp "${TMPDIR:-/tmp}/ph1-mutant.XXXXXX")" || die "no temp file"
    # shellcheck disable=SC2064
    trap "rm -f '$log'" EXIT
    bash "$MUTANTS" --only "$name" >"$log" 2>&1
    local rc=$?
    cat "$log"
    # the runner's exit code alone is not enough: with no patch selected it reports "all 0 mutants"
    if [ "$rc" = 0 ] && grep -Eq "[[:space:]]$name[[:space:]]+killed" "$log"; then
        echo "ph1-built-specs: KILLED: the seeded mutant $name turned its test red"
        return 0
    fi
    if [ "$rc" = 1 ]; then echo "ph1-built-specs: SURVIVED: $name did not turn its test red; a broken invariant would pass CI"; return 1; fi
    echo "ph1-built-specs: the mutant run did not give a verdict for $name (exit $rc)" >&2
    return 2
}

case "${1:-}" in
    list) cmd_list ;;
    run) cmd_run ;;
    mutant) shift; cmd_mutant "$@" ;;
    *) sed -n '2,8p' "$0"; exit 2 ;;
esac
