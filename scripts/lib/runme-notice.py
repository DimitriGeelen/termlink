#!/usr/bin/env python3
"""runme-notice — runme.sh tells this project's main session that a run started or finished (T-3884).

Usage: runme-notice.py --event start|finish --run-id ID --log PATH [--rc N]

Why: the agent's own background watch on latest.log was the only trigger, and it dies with the session
(2026-11-29: runme action 42 restarted the session, and the next run was watched by nobody). A local
notice is stored by the vendored sidecar receiver and injected into the main session's PTY, which wakes
an idle agent and survives a restart. Same path as the T-3750 relay's outage notice. Body kept plain
(name, run id, event, exit code, log path, next step) as agreed with AEF T-5452.

Exit: 0 stored, 1 the receiver refused it, 2 could not look (receiver not importable, bad arguments).
"""
import argparse
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def load_receiver():
    fw = Path(os.environ.get("FRAMEWORK_ROOT") or ROOT / ".agentic-framework")
    os.environ.setdefault("PROJECT_ROOT", str(ROOT))
    sys.path.insert(0, str(fw))
    from lib.sidecar import receiver  # noqa: E402  (vendored AEF; read, never edited)
    return receiver


def notice(event, run_id, log, rc):
    mid = f"runme-{event}-{run_id}"
    if event == "start":
        body = (f"runme.sh start: run {run_id}, log {log}. "
                f"Next: read the log now and watch it until its 'finished rc=' line, then report each action.")
    else:
        body = (f"runme.sh finish: run {run_id}, exit code {rc}, log {log}. "
                f"Next: read the log, report every action (OK / skip / HELD / FAILED) and remediate each FAILED line.")
    return mid, {"client_msg_id": mid, "from": "010-termlink-runme", "conversation_id": None,
                 "notice": True, "urgent": False, "via": "local-notice", "body": body}


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("--event", required=True, choices=("start", "finish"))
    p.add_argument("--run-id", required=True)
    p.add_argument("--log", required=True)
    p.add_argument("--rc", default="")
    try:
        a = p.parse_args()
    except SystemExit:
        return 2
    if not re.fullmatch(r"[A-Za-z0-9_:-]{1,100}", a.run_id) or (a.event == "finish" and not a.rc.isdigit()):
        print("runme-notice: NOT SENT: bad run id or rc", file=sys.stderr)
        return 2
    try:
        receiver = load_receiver()
    except Exception as e:  # noqa: BLE001 - could not look is never "sent"
        print(f"runme-notice: NOT SENT: receiver not importable ({type(e).__name__}: {e})"[:300], file=sys.stderr)
        return 2
    mid, env = notice(a.event, a.run_id, a.log, a.rc)
    ok, err = receiver.store_message(mid, env)
    if not ok:
        print(f"runme-notice: NOT SENT: receiver refused {mid}: {err}"[:300], file=sys.stderr)
        return 1
    print(f"runme-notice: stored {mid}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
