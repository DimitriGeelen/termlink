# T-4074 — Task debt: what the doctor's number is made of

arc-008 finding F-C1-138 (fw doctor): "Task debt: 341 active tasks with last_update older than 7 days or unreadable".
Measured 2026-12-23 with `fw task stale`: **507 of 514 active tasks** are older than 7 days.

The check (`bin/fw` ~4920, `lib/task_debt.py`) counts every file in `.tasks/active/` whose `last_update` is older
than 7 days. It does not look at status or horizon.

| Status | Horizon | Count | What it is |
|---|---|---|---|
| captured | later | 212 | parked on purpose; being untouched is what parking means |
| captured | next | 100 | backlog |
| started-work | now | 80 | claimed as in flight, untouched for 7+ days: the real "is this still being worked?" debt |
| captured | now | 63 | backlog marked urgent |
| work-completed | now | 48 | partial-complete: agent work done, a Human criterion open (the D2 review queue, T-2940) |
| started-work | later / next | 4 | |

Notes:

1. Cycle 1 counted 341 and cycle 3 counted 123 only because the 2026-12-12 cost sweep rewrote `last_update` on
   hundreds of files without any work being done. The number measures file touches, not progress.
2. Touching `last_update` to lower the number would repeat that artefact on purpose. Not done.
3. The 212 parked tasks are counted as debt. Whether a parked task should count is a framework question (reported to AEF).
4. The 48 partial-completes are the operator's review queue (T-2940), already triaged into groups A-E on 2026-12-12.
5. The 80 `started-work now` tasks are where a decision helps most: each is either still in flight or should go back to
   `captured` (the framework's own hint: "Consider pausing tasks you're not actively working on").
