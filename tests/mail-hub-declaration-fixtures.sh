#!/usr/bin/env bash
# T-3363 (arc-011 P-11) — the unit's fixture suite: the project's mail-hub declaration is read, compared with
# the sidecar's copy and with the answering hub, and a difference refuses the start (06a AL-19, V-7, DR-7 A).
# Runs the unit's tests on real throwaway hubs (testkit estate; no host state, no live hub) and prints one PASS
# or FAIL line per spec the plan lists for P-11 (E-38, E-145) and per fail-closed case of AL-19, each from the
# named test(s) that carry it. Exit 0 only when every line is PASS; 2 when the tests could not be run.
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT" || exit 2
OUT="$(mktemp)"; trap 'rm -f "$OUT"' EXIT
grep_all() { grep "$@" >/dev/null; }

# The integration tests start the termlink binary; it must be as new as the sources (T-3855).
cargo build -p termlink >"$OUT" 2>&1 || { echo "TOOLING  cargo build -p termlink failed:"; tail -5 "$OUT"; exit 2; }
: > "$OUT"
cargo test -p termlink-sidecar --test t3363_mail_hub >>"$OUT" 2>&1; rc1=$?
cargo test -p termlink-sidecar --lib mailhub >>"$OUT" 2>&1; rc2=$?
cargo test -p termlink-sidecar --test receive_hub receive_hub_wrong_hub_id_reads_nothing_and_says_so >>"$OUT" 2>&1; rc3=$?
if ! grep_all '^test result:' "$OUT"; then echo "TOOLING  the tests did not run:"; tail -5 "$OUT"; exit 2; fi

FAIL=0; N=0
ok_test() { grep_all -x "test $1 ... ok" "$OUT" || grep_all -x "test mailhub::tests::$1 ... ok" "$OUT"; }
spec() {  # <id> <what it shows> <test> [<test> ...]
    local id="$1" what="$2" t bad=""
    shift 2; N=$((N + 1))
    for t in "$@"; do ok_test "$t" || bad="$bad $t"; done
    if [ -z "$bad" ]; then echo "PASS  $id  $what"
    else echo "FAIL  $id  $what — not ok:$bad"; FAIL=$((FAIL + 1)); fi
}
spec E-38 "matching runs; differing and missing refuse the start naming both; another hub at the address: refused, both ids on record, nothing posted there" \
    e38_matching_declaration_runs_and_status_shows_it \
    e38_differing_or_missing_declaration_refuses_the_start_naming_both \
    e38_another_hub_at_the_declared_address_gets_no_message_and_status_names_both_ids \
    e38_rollback_without_project_file_starts_and_says_the_declaration_is_not_checked
spec E-145 "the facts the production check reads exist: status hub {id, declared, match} and mail_hub {check, declared}; a pass against another hub reads nothing" \
    e38_matching_declaration_runs_and_status_shows_it \
    e38_another_hub_at_the_declared_address_gets_no_message_and_status_names_both_ids \
    receive_hub_wrong_hub_id_reads_nothing_and_says_so
spec FCW-85 "the declaration missing in either place, or the two differing, refuses the start; what cannot be read exactly is refused" \
    fcw_85_missing_in_either_place_or_differing_is_refused_naming_both \
    what_cannot_be_read_exactly_is_refused \
    an_unreadable_project_file_is_an_error_never_no_declaration \
    both_written_forms_are_read_and_other_keys_are_left_alone \
    the_literal_output_of_the_framework_writer_is_read \
    a_file_without_the_key_has_no_declaration
spec FCW-86 "a pin, a dialled address or an answering hub other than the declared one is refused, naming both ids" \
    fcw_86_a_pin_or_a_dialled_address_other_than_the_declared_hub_is_refused \
    fcw_86_an_answer_with_another_id_or_none_is_refused_naming_both \
    e38_another_hub_at_the_declared_address_gets_no_message_and_status_names_both_ids
spec FCW-87 "the hub unreachable at start: the sidecar runs, reads no match, and moves mail only once the declared hub answers" \
    fcw_87_an_unreachable_hub_at_start_runs_without_posting_until_the_declared_hub_answers
spec R-54 "a restart or a new certificate keeps the id and passes; the check is off without project_file (rollback)" \
    a_hub_restart_or_a_new_certificate_keeps_the_id_and_the_start_passes \
    check_is_off_without_a_project_file_in_the_config \
    matching_declaration_copy_and_pin_pass

echo "---"
if [ "$rc1" != 0 ] || [ "$rc2" != 0 ] || [ "$rc3" != 0 ]; then echo "mail-hub-declaration fixtures: a test run exited non-zero (integration $rc1, unit $rc2, receive $rc3)"; FAIL=$((FAIL + 1)); fi
echo "mail-hub-declaration fixtures: $((N - (FAIL > N ? N : FAIL))) of $N spec lines PASS, $FAIL failed"
[ "$FAIL" = 0 ]
