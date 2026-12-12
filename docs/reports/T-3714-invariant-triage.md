# T-3714 (arc-011 P-33) — the production invariant checks: what can be read today

Source: `docs/design/interactive-agent-communication-05-evidence.md` section 10 (E-125..E-152, E-155, E-164),
plan 08 row P-33. Triage of 2026-12-12 by the agent: for each check, whether the thing it reads exists in the built
system, and which reader the plan's "status, the canary or the guard layer" points to. "Producer" = the unit that
writes what the check reads.

## Summary

1. **Readable today (producer built): 19.** E-125, E-126, E-127, E-128, E-130, E-133, E-134, E-139 (in-band part),
   E-140, E-141, E-142, E-143, E-144, E-145, E-147, E-148, E-150, E-151, E-164.
2. **Not readable yet (producer unbuilt): 11.** E-129 (quotas, P-17), E-131 (blobs, P-21), E-132 (daily head compare,
   P-20), E-135 (fault injectors, P-25), E-136, E-137, E-138 (doorbell rings and watchdog, P-7 in work), E-146 (reach
   report over a 14-day window; needs the H-14 denominator, P-40), E-149 (alarm classes; needs the needs-attention
   rows typed urgent / not urgent), E-152 (bypass inventory, E-83), E-155 (human-claim detector; prompt-origin
   reports exist for this project only, T-3694 step 4). E-139's out-of-band half needs AEF's P-45.
3. **Already read somewhere: 6.** E-126, E-127, E-133 and part of E-147 are in each sidecar's own status verdict
   (`clear`: hub, revocation, consumers, last_surface); E-141 is the daily canary (T-3361); E-150 is
   `scripts/check-arc011-inventory.sh` in the guard layer.
4. **What is missing for all of them:** one reader on the HOST that looks at every production sidecar (not one
   sidecar's view of itself), runs daily, prints one line per E-n (PASS, FIRING with what it saw, or NOT READABLE
   naming the unbuilt producer) and lands in needs-attention like a canary. Nothing like it exists.

## Per check

| E-n | Reads | Producer | State | Reader proposed |
|---|---|---|---|---|
| E-125 | `command -v sidecar` on doorbell hosts | none needed | readable (this host; fleet hosts need remote exec) | host reader |
| E-126 | status `hub` per sidecar | P-10, P-24 | readable; in `clear` | host reader (all sidecars) |
| E-127 | status `revocation` | P-15 | readable; in `clear` | host reader |
| E-128 | receipts `up_to`, equivocations, `max_held` | P-18 | readable | host reader (weekly figure, reported not fired) |
| E-129 | quota notices, receipt share | P-17 | **unbuilt** | NOT READABLE |
| E-130 | owed list vs hub record | P-19 (started) | readable: owed list; hub-record recount partial | host reader |
| E-131 | FX-5 probe, blob log | P-21 | **unbuilt** (no blobs) | NOT READABLE |
| E-132 | daily head compare | P-20 | **unbuilt** | NOT READABLE |
| E-133 | `inbox.consumers`, admin log | P-12, P-13 | readable; in `clear` | host reader |
| E-134 | status latency log | P-24 | readable | host reader |
| E-135 | E-62, E-63 per release | P-25 | **unbuilt** | NOT READABLE |
| E-136 | ring log, transcripts | P-7 | **in work** | NOT READABLE |
| E-137 | status `activity`, ring decisions | P-7, B-27 | activity readable; rings not | partial |
| E-138 | watchdog audit rows | P-7 | **in work** | NOT READABLE |
| E-139 | `main.mail_waiting`; OOB log | P-4 (in work); P-45 (AEF) | in-band readable; OOB not | partial |
| E-140 | admin chain vs session tool logs | P-26 | readable | host reader |
| E-141 | canary log | P-29 | readable; is the canary | canary (done) |
| E-142 | `termlink main status` records | P-4, T-3359 | readable | host reader |
| E-143 | forward and VIA records | P-30 | readable | host reader |
| E-144 | start-up check, FX-5 probe | P-6, P-31 | start-up part readable; probe needs blobs | partial |
| E-145 | status `hub`, process list | P-11 (today), P-24 | readable | host reader |
| E-146 | stage records with `via`, 14 days | P-40 denominator | **not yet** | NOT READABLE |
| E-147 | sender states by deadline | P-19, B-9 | readable in part (`clear` last_surface) | host reader |
| E-148 | HANDED_OVER evidence events | PH-1 | readable | host reader |
| E-149 | needs-attention classes | — | **not typed yet** | NOT READABLE |
| E-150 | inventory script | GP-12 | readable; guard layer | guard layer (done) |
| E-151 | mutants report | E-93 | readable (`scripts/arc011-mutants.sh`) | guard layer, per push |
| E-152 | bypass inventory | E-83 | **not built** | NOT READABLE |
| E-155 | lease and touch topics vs prompt origins | T-3694 | this project only | partial |
| E-164 | `/proc/<pid>/environ` of units, sidecars, hub | none needed | readable | host reader |

## The design point (for the operator)

The host reader is one new check. The guard cap is full (99 of 99 check scripts, 34 of 34 canary cron files) and
the plan row requires one-in-one-out. Where the reader lives is the operator's choice; see T-3714 Decisions.
