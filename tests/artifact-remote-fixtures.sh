#!/usr/bin/env bash
# T-3614 (arc-011 P-22, B-13) — the unit's fixture suite: `termlink artifact put --hub` stores a file in
# another hub's artifact store only as ciphertext (`--encrypt-to`); a plaintext cross-hub put is refused
# (operator ruling O-1 A, DR-5 A). Runs the unit's tests on two throwaway TCP hubs (temp dirs, loopback;
# no host state, no live hub) and prints one PASS or FAIL line per spec the plan lists for P-22 (E-49),
# plus the lines for the refusals around it. Exit 0 only when every line is PASS; 2 when the tests could
# not be run (never a PASS).
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT" || exit 2
OUT="$(mktemp)"; trap 'rm -f "$OUT"' EXIT
grep_all() { grep "$@" >/dev/null; }

cargo test -p termlink --test t3614_artifact_remote >"$OUT" 2>&1; rc1=$?
cargo test -p termlink --bin termlink artifact >>"$OUT" 2>&1; rc2=$?
cargo test -p termlink-hub --lib t3696_wrapper_writer >>"$OUT" 2>&1; rc3=$?
cargo test -p termlink-session --lib t3614_wrapped_chunks >>"$OUT" 2>&1; rc4=$?
if ! grep_all '^test result:' "$OUT"; then echo "TOOLING  the tests did not run:"; tail -5 "$OUT"; exit 2; fi

FAIL=0; LINES=0
ok_test() { grep_all -E "^test ([a-z_:]+::)?$1 \.\.\. ok$" "$OUT"; }
spec() {  # <id> <what it shows> <test> [<test> ...]
    local id="$1" what="$2" t bad=""
    shift 2; LINES=$((LINES + 1))
    for t in "$@"; do ok_test "$t" || bad="$bad $t"; done
    if [ -z "$bad" ]; then echo "PASS  $id  $what"
    else echo "FAIL  $id  $what — not ok:$bad"; FAIL=$((FAIL + 1)); fi
}
spec E-49 "--hub without --encrypt-to exits non-zero with the reason and leaves nothing at the remote store; with it one wrapped object, canary absent" \
    e49_plaintext_cross_hub_put_is_refused_and_the_encrypted_one_leaves_only_ciphertext \
    artifact_put_hub_forms
spec FCW-119 "an agent without a usable encryption key is refused, never downgraded; an encryption flag on a local put is refused" \
    an_agent_without_a_usable_key_is_refused_and_nothing_is_stored
spec FCW-117 "the hub refuses an object of the wrapper writer class that is not wrapped (the control the CLI cannot bypass)" \
    t3696_wrapper_writer_plaintext_refused_and_never_stored \
    t3696_wrapper_writer_chunked_plaintext_refused_at_finalize \
    t3696_wrapper_writer_wrapped_object_accepted \
    t3614_wrapped_chunks_declare_the_writer_class
spec B-13-get "get from the other hub: opens with the receipt and the recipient's key only; ciphertext without the receipt" \
    get_from_the_other_hub_opens_with_the_receipt_and_the_recipients_key_only
spec NID "the local put and get parse and behave as before" \
    artifact_put_parses_to_flag artifact_get_parses_output_short_flag artifact_get_requires_expected_sha256

echo "---"
if [ "$rc1" != 0 ] || [ "$rc2" != 0 ] || [ "$rc3" != 0 ] || [ "$rc4" != 0 ]; then echo "artifact-remote fixtures: a test run exited non-zero ($rc1, $rc2, $rc3, $rc4)"; FAIL=$((FAIL + 1)); fi
echo "artifact-remote fixtures: $LINES spec lines, $FAIL failed"
[ "$FAIL" = 0 ]
