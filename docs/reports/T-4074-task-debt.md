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

## Cycle-4 re-read (2026-12-23 ~22:40Z)

`fw doctor`: "Task debt: 463 active tasks with last_update older than 7 days or unreadable". `fw task stale` at the
same time: 461 stale, split as follows.

| Status | Horizon | 12-23 (filing) | 12-23 (cycle 4) | Change |
|---|---|---:|---:|---|
| captured | later | 212 | 208 | |
| captured | next | 100 | 100 | |
| captured | now | 63 | 62 | |
| work-completed | now | 48 | 48 | the operator's review queue (T-2940), unchanged |
| started-work | now | 80 | 39 | 37 set back to `captured` in batches 1-3 (operator-approved per batch); arc-008 tasks closed this cycle |
| started-work | later / next | 4 | 4 | |

How to read it:
1. The headline rose (341 at cycle 1, 463 now) because of file age, not new work. Note 1 above explains it: the
   2026-12-12 sweep reset the clock on hundreds of files, and those files have now aged past 7 days again.
2. The bucket this task acts on, `started-work now`, halved: 80 → 39. The 39 are 28 operator-owned tasks, not
   touched by the agent and waiting for him, and 11 agent-owned tasks that are in flight with a named open
   criterion each (T-3358, T-3488, T-3670, T-3704, T-3713, T-3714, T-3757, T-3936, T-3955, T-3958) or closed in
   this cycle (T-4001).
3. No `last_update` was touched to lower the number. AEF T-5832 (split by status, WARN only on untouched
   `started-work`) would make the doctor report the bucket that matters.
