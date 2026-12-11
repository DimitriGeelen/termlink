#!/usr/bin/env bash
# T-3936 (arc-011 P-36a, CR-8.11) — hermetic fixtures for the other-project mode of
# scripts/arc011-w1-provision.sh (W1_FOREIGN=1): a TermLink sidecar for every project on a host.
# A fake termlink and a fake supervise script in a scratch tree; nothing touches /etc, /var/lib,
# a hub, systemd, a real key or any real project directory.
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SUT="${SUT_OVERRIDE:-$ROOT/scripts/arc011-w1-provision.sh}"
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
PASS=0; FAIL=0
ok() { PASS=$((PASS + 1)); echo "ok   $*"; }
bad() { FAIL=$((FAIL + 1)); echo "FAIL $*"; }
check() { if eval "$2"; then ok "$1"; else bad "$1"; fi; }
grep_all() { grep "$@" >/dev/null; }

P=117-game; A=claude-117
mkdir -p "$T/proj/.claude" "$T/bin" "$T/etc/instances"
echo "claude-termlink.w1-20261014" > "$T/etc/instances/claude-termlink"   # this project's main sidecar: the mail partner
printf 'project_name: %s\nSIDECAR_KEEP_RUNNING: on\n' "$P" > "$T/proj/.framework.yaml"
echo '{"hooks":"wired"}' > "$T/proj/.claude/settings.json"

cat > "$T/bin/termlink" <<'EOF'
#!/usr/bin/env bash
case "$*" in
    "identity show --resolve --no-create --json")
        [ -f "$TERMLINK_IDENTITY_FILE" ] || { echo '{"ok":false}'; exit 3; }
        echo "{\"public_key_hex\":\"$(sha256sum < "$TERMLINK_IDENTITY_FILE" | cut -c1-64)\"}" ;;
    "identity show --resolve --json")
        [ -e "$FAKE_NO_MINT" ] && exit 1
        [ -f "$TERMLINK_IDENTITY_FILE" ] || { echo "minted-$RANDOM-$RANDOM" > "$TERMLINK_IDENTITY_FILE"; echo "$TERMLINK_IDENTITY_FILE" >> "$FAKE_MINTS"; }
        echo '{"ok":true}' ;;
    "sidecar") echo "usage: termlink sidecar hub-id --hub-socket <path>" >&2; exit 2 ;;
    "sidecar hub-id --hub-socket "*) echo feedfacefeedface ;;
    "sidecar hooks check --settings "*)
        f="${@: -1}"
        [ -r "$f" ] || { echo "hooks check: cannot look: $f" >&2; exit 2; }
        grep -q wired "$f" && { echo "wired"; exit 0; }
        echo "missing in $f: Stop"; exit 1 ;;
    "sidecar status --json")
        a=$(basename "$TERMLINK_SIDECAR_STATUS_SOCKET" .status.sock)
        [ -e "$FAKE_SILENT" ] && exit 1
        echo "{\"ok\":true,\"mode\":\"${FAKE_MODE:-production}\",\"agent\":\"$a\",\"consumers\":{\"consumers\":\"${FAKE_CONSUMERS-one (proven)}\"}}" ;;
    *) exit 9 ;;
esac
EOF
cat > "$T/bin/supervise" <<'EOF'
#!/usr/bin/env bash
echo "$*" >> "$FAKE_CALLS"
[ "$1" = start ] || exit 0
[ -e "$FAKE_START_FAIL" ] && exit 1
f="$W1_ETC/$2.env"
store=$(sed -n 's/^TERMLINK_SIDECAR_STORE=//p' "$f"); agent=$(sed -n 's/^AGENT=//p' "$f")
mkdir -p "$store/sidecar/$agent"
echo "{\"pid\":1,\"ts_ms\":$(( $(date +%s) * 1000 )),\"supervisor\":\"systemd\",\"keep_running\":\"on\",\"stale\":[]}" > "$store/sidecar/$agent/heartbeat.json"
EOF
chmod +x "$T/bin/termlink" "$T/bin/supervise"

export W1_FOREIGN=1 W1_PROJECT="$P" W1_PROJECT_DIR="$T/proj" W1_PAIR="$A" W1_IDENT_DIR="$T/ident" W1_ETC="$T/etc" \
       W1_VARLIB="$T/varlib" W1_HUB_RT="$T/rt" W1_BIN="$T/bin/termlink" W1_HOME="$T/home" \
       W1_SUPERVISE="$T/bin/supervise" W1_STAMP=p36a-20261211 W1_WAIT_SECS=3 W1_CONSUMERS_WAIT=0 \
       FAKE_CALLS="$T/calls" FAKE_START_FAIL="$T/start-fail" FAKE_MINTS="$T/mints" FAKE_NO_MINT="$T/no-mint" FAKE_SILENT="$T/silent"
pub() { sha256sum < "$T/ident/$1.key" | cut -c1-64; }
tree() { (cd "$T/proj" && find . -type f -exec sha256sum {} + | sort | sha256sum); }
cfg() { python3 -c 'import json,sys; c=json.load(open(sys.argv[1])); print(eval(sys.argv[2]))' "$T/etc/$1.json" "$2"; }
BEFORE=$(tree)

# 1 readiness: the project's own part is read, never written
out=$(bash "$SUT" --check 2>&1); rc=$?
check "1a ready: setting on, hooks wired, no key yet (minted at provisioning)" '[ $rc = 0 ] && ! grep_all "NOT READY" <<< "$out" && grep_all "minted at provisioning" <<< "$out" && [ ! -e "$T/ident/$A.key" ]'
sed -i 's/^SIDECAR_KEEP_RUNNING: on/SIDECAR_KEEP_RUNNING: off/' "$T/proj/.framework.yaml"
out=$(bash "$SUT" --check 2>&1); rc=$?
check "1b the setting off is NOT READY" '[ $rc = 1 ] && grep_all "SIDECAR_KEEP_RUNNING is not on" <<< "$out"'
out=$(bash "$SUT" --apply 2>&1); rc=$?
check "1c apply with the setting off is FAILED, provisions nothing and does not write the setting" '[ $rc = 1 ] && grep_all FAILED <<< "$out" && [ ! -e "$T/etc/keys" ] && [ ! -e "$T/etc/$A.json" ] && grep_all -x "SIDECAR_KEEP_RUNNING: off" "$T/proj/.framework.yaml"'
sed -i 's/^SIDECAR_KEEP_RUNNING: off/SIDECAR_KEEP_RUNNING: on/' "$T/proj/.framework.yaml"
for form in "'on'" '"on"' True YES 1 "true   "; do
    printf 'SIDECAR_KEEP_RUNNING: %s\n' "$form" > "$T/proj/.framework.yaml"
    out=$(bash "$SUT" --check 2>&1); rc=$?
    check "1j the setting written as [$form] reads as on, as the supervisor reads it" '[ $rc = 0 ] && grep_all "SIDECAR_KEEP_RUNNING is on" <<< "$out"'
done
for form in "'off'" no 0 "" "maybe"; do
    printf 'SIDECAR_KEEP_RUNNING: %s\n' "$form" > "$T/proj/.framework.yaml"
    out=$(bash "$SUT" --check 2>&1); rc=$?
    check "1k the setting written as [$form] is NOT READY" '[ $rc = 1 ] && grep_all "SIDECAR_KEEP_RUNNING is not on" <<< "$out"'
done
printf 'SIDECAR_KEEP_RUNNING: off\nSIDECAR_KEEP_RUNNING: on\n' > "$T/proj/.framework.yaml"
out=$(bash "$SUT" --check 2>&1); rc=$?
check "1l with two lines the first one counts, as for the supervisor" '[ $rc = 1 ]'
printf 'project_name: %s\nSIDECAR_KEEP_RUNNING: on\n' "$P" > "$T/proj/.framework.yaml"
echo '{}' > "$T/proj/.claude/settings.json"
out=$(bash "$SUT" --check 2>&1); rc=$?
check "1d hooks not wired is NOT READY and names the missing hook" '[ $rc = 1 ] && grep_all "session hooks: missing" <<< "$out" && grep_all "hooks print --lines" <<< "$out"'
rm -f "$T/proj/.claude/settings.json"
out=$(bash "$SUT" --check 2>&1); rc=$?
check "1e a settings file that cannot be read is NOT READY, never ready" '[ $rc = 1 ] && grep_all "session hooks:" <<< "$out"'
echo '{"hooks":"wired"}' > "$T/proj/.claude/settings.json"
out=$(W1_PAIR="$P" bash "$SUT" --check 2>&1); rc=$?
check "1f an agent id equal to the project id is NOT READY (one reader per inbox)" '[ $rc = 1 ] && grep_all "equals the project id" <<< "$out"'
out=$(W1_PROJECT_DIR="$T/nowhere" bash "$SUT" --check 2>&1); rc=$?
check "1g a project directory that does not exist is NOT READY" '[ $rc = 1 ] && grep_all "does not exist" <<< "$out"'
out=$(W1_PAIR="" bash "$SUT" --check 2>&1); rc=$?
check "1h no agent ids given is a tooling error (2), not ready" '[ $rc = 2 ]'
check "1i the checks changed nothing in the project directory" '[ "$(tree)" = "$BEFORE" ]'

# 2 apply for a project with one agent id
out=$(bash "$SUT" --apply 2>&1); rc=$?
check "2a apply succeeds" '[ $rc = 0 ] && ! grep_all FAILED <<< "$out"'
check "2b the key is minted once, owner-only, and registered" '[ "$(wc -l < "$T/mints")" = 1 ] && [ "$(stat -c %a "$T/ident/$A.key")" = 600 ] && [ "$(cat "$T/etc/keys/$A.pub")" = "$(pub $A)" ] && grep_all "key minted" <<< "$out"'
check "2c instance id and production marker" '[ "$(cat "$T/etc/instances/$A")" = "$A.p36a-20261211" ] && [ "$(head -1 "$T/varlib/$A/.termlink-sidecar-root")" = "termlink-sidecar-production v1" ] && [ "$(stat -c %a "$T/varlib/$A")" = 700 ]'
check "2d config: empty roster (the partner is admitted, not rostered), the main sidecar of this project as book peer with its instance, main = the agent" '[ "$(cfg $A "c[\"roster\"]==[] and c[\"book\"]=={\"peers\":{\"claude-termlink\":\"claude-termlink.w1-20261014\"},\"main\":\"$A\"} and c[\"agent\"]==\"$A\"")" = True ]'
check "2e settings file names the project directory and the main project" 'grep_all -x "PROJECT_DIR=$T/proj" "$T/etc/$P--$A.env" && [ "$(tail -1 "$T/etc/$P--$A.env")" = "TERMLINK_MAIN_PROJECT=$P" ]'
check "2f admin-socket list is under the config directory, not in the project" 'grep_all -x "$T/rt/sidecar/$A.admin.sock" "$T/etc/$P.admin-sockets.list" && [ ! -e "$T/proj/.context" ]'
check "2g nothing in the project directory was written" '[ "$(tree)" = "$BEFORE" ]'
check "2h started through the supervise script, verified in production with one reader" 'grep_all -x "start $P--$A" "$T/calls" && grep_all "running in production mode" <<< "$out" && grep_all "inbox has one reader" <<< "$out"'
check "2i the switches are off and none was created" 'grep_all "switches off (forwarding, election, ladder)" <<< "$out" && [ -z "$(find "$T/varlib" -name "*-on")" ]'

# 3 idempotent
out=$(W1_STAMP=p36a-20991231 bash "$SUT" --apply 2>&1); rc=$?
check "3a a second apply writes nothing, mints nothing, keeps the instance id" '[ $rc = 0 ] && ! grep_all "written and verified" <<< "$out" && ! grep_all minted <<< "$out" && [ "$(wc -l < "$T/mints")" = 1 ] && [ "$(cat "$T/etc/instances/$A")" = "$A.p36a-20261211" ]'
touch "$T/varlib/$A/sidecar/$A/election-on"
out=$(bash "$SUT" --apply 2>&1); rc=$?
check "3b a switch its operator turned on is reported and left alone" '[ $rc = 0 ] && grep_all "switched on by its operator: election-on" <<< "$out" && [ -e "$T/varlib/$A/sidecar/$A/election-on" ]'
rm -f "$T/varlib/$A/sidecar/$A/election-on"

# 4 keys: a different key is FAILED, a lost key beside a register entry is never re-minted
cp "$T/etc/$A.json" "$T/cfg.before"; cp "$T/ident/$A.key" "$T/key.keep"
echo "another-key" > "$T/ident/$A.key"
out=$(bash "$SUT" --apply 2>&1); rc=$?
check "4a a key that differs from the register is FAILED, register and config unchanged" '[ $rc = 1 ] && grep_all FAILED <<< "$out" && cmp -s "$T/cfg.before" "$T/etc/$A.json" && [ "$(cat "$T/etc/keys/$A.pub")" = "$(sha256sum < "$T/key.keep" | cut -c1-64)" ]'
rm -f "$T/ident/$A.key"
out=$(bash "$SUT" --check 2>&1); rc=$?
check "4b a missing key file beside a register entry is NOT READY" '[ $rc = 1 ] && grep_all "is missing" <<< "$out"'
out=$(bash "$SUT" --apply 2>&1); rc=$?
check "4c and apply does not mint a new one" '[ $rc = 1 ] && [ ! -e "$T/ident/$A.key" ] && [ "$(wc -l < "$T/mints")" = 1 ]'
cp "$T/key.keep" "$T/ident/$A.key"

# 5 a sidecar that does not start, does not answer, or shares its inbox is FAILED
touch "$T/start-fail"; out=$(bash "$SUT" --apply 2>&1); rc=$?; rm -f "$T/start-fail"
check "5a a sidecar that does not start is FAILED" '[ $rc = 1 ] && grep_all "did not start" <<< "$out"'
touch "$T/silent"; out=$(bash "$SUT" --apply 2>&1); rc=$?
check "5b a sidecar that does not answer status is FAILED" '[ $rc = 1 ] && grep_all "does not answer in production mode" <<< "$out"'
out2=$(bash "$SUT" --has-sidecar 2>&1); rc2=$?; rm -f "$T/silent"
check "5c --has-sidecar says none (1) for a sidecar that does not answer" '[ $rc2 = 1 ] && grep_all "none    $P: $A" <<< "$out2"'
out=$(FAKE_MODE=estate bash "$SUT" --apply 2>&1); rc=$?
check "5d a sidecar not in production mode is FAILED" '[ $rc = 1 ] && grep_all "does not answer in production mode" <<< "$out"'
out=$(FAKE_CONSUMERS="inbox consumed by 2: $A, other" bash "$SUT" --apply 2>&1); rc=$?
check "5e a second reader on the inbox is FAILED and named" '[ $rc = 1 ] && grep_all "a second reader on its inbox" <<< "$out" && grep_all "other" <<< "$out"'
out=$(FAKE_CONSUMERS="unknown (no check yet)" bash "$SUT" --apply 2>&1); rc=$?
check "5f an unknown reader list is FAILED, never OK" '[ $rc = 1 ] && grep_all "reader list is not known" <<< "$out"'
out=$(FAKE_CONSUMERS="no reader in the window" bash "$SUT" --apply 2>&1); rc=$?
check "5h a new inbox with no reader at all (no mail yet) passes and says so; it is not reported as one reader" '[ $rc = 0 ] && grep_all "no reader on its inbox yet" <<< "$out" && ! grep_all "inbox has one reader" <<< "$out"'
out=$(FAKE_CONSUMERS="" bash "$SUT" --apply 2>&1); rc=$?
check "5g a status without a reader list is FAILED" '[ $rc = 1 ] && grep_all "reader list is not known" <<< "$out"'

# 6 --has-sidecar (what P-41's action asks before it switches AEF's receiver off for a project)
out=$(bash "$SUT" --has-sidecar 2>&1); rc=$?
check "6a has (0) when the agent answers in production mode" '[ $rc = 0 ] && grep_all "has     $P: $A" <<< "$out"'
out=$(FAKE_MODE=estate bash "$SUT" --has-sidecar 2>&1); rc=$?
check "6b none (1) when it answers in another mode" '[ $rc = 1 ]'
out=$(W1_BIN="$T/bin/absent" bash "$SUT" --has-sidecar 2>&1); rc=$?
check "6c cannot look (2) without the binary, never has" '[ $rc = 2 ] && grep_all "cannot look" <<< "$out"'
out=$(W1_PAIR="$A never-provisioned" FAKE_SILENT="$T/silent" bash "$SUT" --has-sidecar 2>&1); rc=$?
check "6d read-only: asking changes nothing in the config directory" '[ ! -e "$T/etc/never-provisioned.json" ]'

# 7 a project with two agent ids: each has the other as roster and book, no receiver peer added
P2=832-wf; mkdir -p "$T/proj2/.claude"
printf 'SIDECAR_KEEP_RUNNING: on\n' > "$T/proj2/.framework.yaml"; echo '{"hooks":"wired"}' > "$T/proj2/.claude/settings.json"
out=$(W1_PROJECT="$P2" W1_PROJECT_DIR="$T/proj2" W1_PAIR="wf-main wf-alt" bash "$SUT" --apply 2>&1); rc=$?
check "7a apply for two agent ids succeeds and mints two keys" '[ $rc = 0 ] && [ "$(wc -l < "$T/mints")" = 3 ]'
check "7b roster binds the partner key to its name, book maps the partner, main = the first id" '[ "$(cfg wf-alt "c[\"roster\"]==[\"wf-main=$(pub wf-main)\"] and c[\"book\"]=={\"peers\":{\"wf-main\":\"wf-main.p36a-20261211\",\"claude-termlink\":\"claude-termlink.w1-20261014\"},\"main\":\"wf-main\"}")" = True ] && [ "$(cfg wf-main "c[\"book\"][\"main\"]")" = wf-main ]'
check "7c each project has its own admin-socket list; the first project is untouched" '[ "$(wc -l < "$T/etc/$P2.admin-sockets.list")" = 2 ] && [ "$(wc -l < "$T/etc/$P.admin-sockets.list")" = 1 ] && cmp -s "$T/cfg.before" "$T/etc/$A.json"'
out=$(W1_PROJECT="$P2" W1_PROJECT_DIR="$T/proj2" W1_PAIR="wf-main" W1_BOOK_EXTRA="x=x.inst" bash "$SUT" --check 2>&1); rc=$?
check "7d a declared extra book peer is accepted by the check" '[ $rc = 0 ]'
mv "$T/etc/instances/claude-termlink" "$T/partner.inst"
out=$(W1_PROJECT=p4 W1_PROJECT_DIR="$T/proj2" W1_PAIR="p4-agent" bash "$SUT" --check 2>&1); rc=$?
check "7e without the partner's instance id a new project is NOT READY" '[ $rc = 1 ] && grep_all "has no provisioned instance id" <<< "$out"'
out=$(W1_PROJECT=p4 W1_PROJECT_DIR="$T/proj2" W1_PAIR="p4-agent" bash "$SUT" --apply 2>&1); rc=$?
check "7f and apply provisions nothing for it" '[ $rc = 1 ] && [ ! -e "$T/etc/p4-agent.json" ] && [ ! -e "$T/etc/keys/p4-agent.pub" ]'
mv "$T/partner.inst" "$T/etc/instances/claude-termlink"
cp "$T/etc/$A.json" "$T/cfg.7i"
out=$(W1_BOOK_EXTRA="$A=$A.p36a-20261211" bash "$SUT" --apply 2>&1); rc=$?
check "7i a book peer that is the project's own agent id is refused and the config is not rewritten (field: 117 refused to start)" '[ $rc = 1 ] && grep_all "own agent ids" <<< "$out" && cmp -s "$T/cfg.7i" "$T/etc/$A.json"'
out=$(W1_BOOK_EXTRA="justaname" bash "$SUT" --check 2>&1); rc=$?
check "7j a book peer without an instance is refused" '[ $rc = 1 ] && grep_all "is not <agent>=<instance>" <<< "$out"'
out=$(W1_PROJECT=p4 W1_PROJECT_DIR="$T/proj2" W1_PAIR="claude-termlink" bash "$SUT" --check 2>&1); rc=$?
check "7g the partner's own id cannot be another project's agent id" '[ $rc = 1 ] && grep_all "mail partner.s own id" <<< "$out"'
check "7h the partner's key is on no roster of a provisioned project" '! grep_all -r "claude-termlink=" "$T/etc/$A.json" "$T/etc/wf-main.json" "$T/etc/wf-alt.json"'

# 8 a mint that fails is FAILED
touch "$T/no-mint"; mkdir -p "$T/proj3/.claude"; printf 'SIDECAR_KEEP_RUNNING: on\n' > "$T/proj3/.framework.yaml"; echo '{"hooks":"wired"}' > "$T/proj3/.claude/settings.json"
out=$(W1_PROJECT=p3 W1_PROJECT_DIR="$T/proj3" W1_PAIR="p3-agent" bash "$SUT" --apply 2>&1); rc=$?; rm -f "$T/no-mint"
check "8a a key that cannot be minted is FAILED and nothing is registered" '[ $rc = 1 ] && grep_all "could not mint" <<< "$out" && [ ! -e "$T/etc/keys/p3-agent.pub" ] && [ ! -e "$T/etc/p3-agent.json" ]'

echo "---"
echo "arc011-provision-foreign fixtures: $PASS passed, $FAIL failed"
[ "$FAIL" = 0 ]
