#!/usr/bin/env bash
# guard-fail-ledger.sh — T-3917 (operator ruling A, 2026-12-06)
#
# WHY: a FAIL-class member of the guard layer (scripts/run-guard-layer.sh) had no local,
# scheduled, surfaced run between releases. check-pipefail-grep-q.sh fired for up to 18 days
# (T-3912) and a commit-pending fixture was red for ~17 days (T-3914) with no task, alert or
# canary line; the first measured FAIL-class run (2026-12-06) found 7 FAIL + 1 ERROR.
# The host's daily release canary now runs the FAIL class and hands the per-member result
# to this helper.
#
# WHAT: reads the runner's --jsonl (one object per finished member: name, verdict, ...) and
# the first-red ledger, and prints one TSV line per member that is not green:
#
#     NEW       <member>  <verdict>  <first-red UTC>  0
#     STANDING  <member>  <verdict>  <first-red UTC>  <age in whole days>
#     UNKNOWN   <member>  -          <first-red UTC>  <age>     in the ledger, absent from this run
#     CLEARED   <member>  PASS       <first-red UTC>  <age>     was red, green now (informational)
#
# A daily "FIRING" that is red from day one is how a signal gets ignored, so NEW (turned red
# since the last recorded run) is kept apart from STANDING (red since <date>). A member that
# did not run is never assumed green: its entry stays (UNKNOWN), fail-closed.
#
# The ledger (.context/checks/guard-fail-first-red; override with --ledger) is git-tracked and
# written only here, on the host. Format, one member per line:  <member>  <first-red UTC>  <verdict>
# Do not hand-edit a date to make a red look new or old: fix the member, or reclassify it.
#
# Usage: guard-fail-ledger.sh --jsonl FILE [--ledger FILE] [--now EPOCH] [--no-write]
# Exit: 0 nothing red or unknown · 1 at least one NEW / STANDING / UNKNOWN · 2 tooling
#       (jsonl missing, empty or unparseable; ledger unwritable). A tooling error is never clean.
# Fixtures: bash tests/guard-fail-ledger-fixtures.sh
set -uo pipefail

JSONL=""; LEDGER=".context/checks/guard-fail-first-red"; NOW=""; WRITE=1
while [ $# -gt 0 ]; do
    case "$1" in
        --jsonl)  [ $# -ge 2 ] || { echo "guard-fail-ledger: --jsonl needs a file" >&2; exit 2; }; JSONL="$2"; shift 2 ;;
        --ledger) [ $# -ge 2 ] || { echo "guard-fail-ledger: --ledger needs a file" >&2; exit 2; }; LEDGER="$2"; shift 2 ;;
        --now)    [ $# -ge 2 ] || { echo "guard-fail-ledger: --now needs epoch seconds" >&2; exit 2; }; NOW="$2"; shift 2 ;;
        --no-write) WRITE=0; shift ;;
        -h|--help) sed -n '2,32p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "guard-fail-ledger: unknown argument: $1" >&2; exit 2 ;;
    esac
done
[ -n "$JSONL" ] || { echo "guard-fail-ledger: --jsonl is required" >&2; exit 2; }
[ -s "$JSONL" ] || { echo "guard-fail-ledger: $JSONL is missing or empty: the run produced no member result (fail-closed)" >&2; exit 2; }
command -v python3 >/dev/null 2>&1 || { echo "guard-fail-ledger: python3 not found" >&2; exit 2; }
[ -n "$NOW" ] || NOW="$(date -u +%s)"
case "$NOW" in ''|*[!0-9]*) echo "guard-fail-ledger: --now must be epoch seconds" >&2; exit 2 ;; esac

python3 - "$JSONL" "$LEDGER" "$NOW" "$WRITE" <<'PYEOF'
import json, os, sys, tempfile
from datetime import datetime, timezone

jsonl, ledger, now, write = sys.argv[1], sys.argv[2], int(sys.argv[3]), sys.argv[4] == "1"
iso = lambda t: datetime.fromtimestamp(t, timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

def epoch(s):
    try:
        return int(datetime.strptime(s, "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=timezone.utc).timestamp())
    except ValueError:
        return None

run = {}
try:
    with open(jsonl, encoding="utf-8", errors="replace") as f:
        for n, line in enumerate(f, 1):
            line = line.strip()
            if not line:
                continue
            o = json.loads(line)
            name, verdict = o.get("name"), o.get("verdict")
            if not isinstance(name, str) or not name or verdict not in ("PASS", "FAIL", "ERROR", "SKIP"):
                raise ValueError(f"line {n}: needs name and verdict PASS|FAIL|ERROR|SKIP")
            run[name] = verdict
except (OSError, ValueError) as e:
    print(f"guard-fail-ledger: cannot read {jsonl}: {e} (fail-closed)", file=sys.stderr)
    sys.exit(2)
if not run:
    print(f"guard-fail-ledger: {jsonl} holds no member result (fail-closed)", file=sys.stderr)
    sys.exit(2)

old = {}
if os.path.exists(ledger):
    try:
        with open(ledger, encoding="utf-8") as f:
            for line in f:
                if line.startswith("#") or not line.strip():
                    continue
                p = line.split()
                if len(p) < 2 or epoch(p[1]) is None:
                    raise ValueError(f"bad ledger line: {line.rstrip()!r}")
                old[p[0]] = (p[1], p[2] if len(p) > 2 else "-")
    except (OSError, ValueError) as e:
        print(f"guard-fail-ledger: cannot read ledger {ledger}: {e} (fail-closed)", file=sys.stderr)
        sys.exit(2)

days = lambda ts: max(0, (now - epoch(ts)) // 86400)
out, keep = [], {}
for name in sorted(set(run) | set(old)):
    v = run.get(name)
    if v in ("FAIL", "ERROR"):
        if name in old:
            ts = old[name][0]; out.append(("STANDING", name, v, ts, days(ts)))
        else:
            ts = iso(now); out.append(("NEW", name, v, ts, 0))
        keep[name] = (ts, v)
    elif v is None:                       # in the ledger, did not run: never assumed green
        ts = old[name][0]; out.append(("UNKNOWN", name, "-", ts, days(ts))); keep[name] = old[name]
    elif name in old:                     # PASS or SKIP now, was red
        ts = old[name][0]; out.append(("CLEARED", name, v, ts, days(ts)))

order = {"NEW": 0, "STANDING": 1, "UNKNOWN": 2, "CLEARED": 3}
for row in sorted(out, key=lambda r: (order[r[0]], r[1])):
    print("\t".join(str(x) for x in row))

if write:
    body = [
        "# guard-fail-first-red (T-3917) — FAIL-class guard-layer members currently red, with the",
        "# UTC time each was FIRST seen red and its last verdict. Written only by",
        "# scripts/guard-fail-ledger.sh from the host's daily release canary run.",
        "# Do not hand-edit a date: fix the member, or ask the operator to reclassify it.",
    ] + [f"{n}  {keep[n][0]}  {keep[n][1]}" for n in sorted(keep)]
    try:
        d = os.path.dirname(ledger) or "."
        os.makedirs(d, exist_ok=True)
        fd, tmp = tempfile.mkstemp(dir=d, prefix=".guard-fail-ledger.")
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            f.write("\n".join(body) + "\n")
        os.replace(tmp, ledger)
    except OSError as e:
        print(f"guard-fail-ledger: cannot write ledger {ledger}: {e}", file=sys.stderr)
        sys.exit(2)

sys.exit(1 if any(r[0] in ("NEW", "STANDING", "UNKNOWN") for r in out) else 0)
PYEOF
