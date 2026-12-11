#!/usr/bin/env bash
# T-3362 (arc-011 P-18, B-8) — the unit's fixture suite: sender-assigned numbers per conversation,
# the receiver's window and gap wait, `up_to` on the signed receipt.
# Runs the unit's tests on a real throwaway hub (testkit estate; no host state, no live hub) and prints
# one PASS or FAIL line per spec of docs/design/interactive-agent-communication-05-evidence.md that the
# plan lists for P-18 (E-86, E-87, E-88, E-128), each from the named test(s) that carry it.
# Exit 0 only when every line is PASS; 2 when the tests could not be run (never a PASS).
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT" || exit 2
OUT="$(mktemp)"; trap 'rm -f "$OUT"' EXIT
grep_all() { grep "$@" >/dev/null; }

# The integration tests start the termlink binary; it must be as new as the sources (T-3855).
cargo build -p termlink >"$OUT" 2>&1 || { echo "TOOLING  cargo build -p termlink failed:"; tail -5 "$OUT"; exit 2; }
: > "$OUT"
cargo test -p termlink-sidecar --test t3362_seq_window >>"$OUT" 2>&1; rc1=$?
cargo test -p termlink-sidecar --lib seqwin >>"$OUT" 2>&1; rc2=$?
if ! grep_all '^test result:' "$OUT"; then echo "TOOLING  the tests did not run:"; tail -5 "$OUT"; exit 2; fi

FAIL=0
ok_test() { grep_all -x "test $1 ... ok" "$OUT" || grep_all -x "test seqwin::tests::$1 ... ok" "$OUT"; }
spec() {  # <E-n> <what it shows> <test> [<test> ...]
    local id="$1" what="$2" t bad=""
    shift 2
    for t in "$@"; do ok_test "$t" || bad="$bad $t"; done
    if [ -z "$bad" ]; then echo "PASS  $id  $what"
    else echo "FAIL  $id  $what — not ok:$bad"; FAIL=$((FAIL + 1)); fi
}
spec E-86 "equivocation refused and first copy kept; 2^31 refused; a key rotation keeps the number space" \
    e86_equivocation_out_of_window_and_the_namespace_across_a_key_rotation \
    the_same_number_with_another_digest_is_an_equivocation_and_the_same_digest_is_not \
    numbers_below_one_or_beyond_the_window_are_refused
spec E-87 "beyond a gap: stored at once, held; one request at 2 ticks; released marked at 10; late number taken; max_held 2" \
    e87_gap_wait_stores_at_once_holds_asks_once_and_releases_marked_after_the_bound \
    a_gap_that_fills_releases_the_held_message_without_a_mark \
    a_given_up_gap_moves_the_floor_but_never_up_to \
    the_frame_shows_the_mark_and_a_frame_without_one_is_unchanged
spec E-88 "up_to is the highest contiguous stored number on the signed receipt; a forged receipt is not believed" \
    e88_receipts_carry_the_contiguous_up_to_and_a_forged_one_is_not_believed \
    up_to_is_the_highest_contiguous_stored_number_not_the_highest
spec E-128 "the facts the weekly report reads exist: up_to on receipts, equivocation count, max_held; no reuse by the sender" \
    e88_receipts_carry_the_contiguous_up_to_and_a_forged_one_is_not_believed \
    e86_equivocation_out_of_window_and_the_namespace_across_a_key_rotation \
    e87_gap_wait_stores_at_once_holds_asks_once_and_releases_marked_after_the_bound \
    the_sender_numbers_from_one_per_conversation_durably_and_never_reuses_a_number
spec R-59 "numbers from 1, durable across a restart, never reused; resend on request; rollback: window off, numbers still written" \
    the_sender_numbers_from_one_per_conversation_durably_and_never_reuses_a_number \
    a_resend_request_makes_the_sender_post_the_asked_numbers_again \
    with_the_window_off_nothing_is_held_or_refused_for_a_number_and_numbers_are_still_written

echo "---"
if [ "$rc1" != 0 ] || [ "$rc2" != 0 ]; then echo "conversation-seq fixtures: a test run exited non-zero (integration $rc1, unit $rc2)"; FAIL=$((FAIL + 1)); fi
echo "conversation-seq fixtures: $((5 - (FAIL > 5 ? 5 : FAIL))) of 5 spec lines PASS, $FAIL failed"
[ "$FAIL" = 0 ]
