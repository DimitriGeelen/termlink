# T-3714 (arc-011 P-33) — operational effectiveness: reflection and the way forward

Written 2026-12-12 by the agent after a discussion with the operator, before any of P-33 is built. Sent for
independent review by three external seats before the agent proceeds (operator's instruction: "reflect on what we
discussed, our insights, and then proceed on what you believe is the right way forward after you got an external
review from 3").

## 1 What was discussed

1. **The operator's frame (ISO 27001 control language).** For each part of arc-011 there must be: the control
   description (what risk or behaviour is managed), the control design (the mechanism), design effectiveness (is the
   design right: tested), operational effectiveness (does it work in real life) and regression (does it not break
   later).
2. **Mapping onto arc-011.** Control description = requirements R-n and rulings OD-n (documents 01-03). Control
   design = architecture and pseudo-code (04, 06), including each control's fail-closed behaviour. Design
   effectiveness = the evidence specs E-n run as each unit's suite, with mutants; the gate refuses to close a unit
   without them. Operational effectiveness = production checks (05 section 10), the daily canary, status fields.
   Regression = every unit's suite on each push and daily (guard layer, release canary).
3. **Where arc-011 stands in that frame.** Description and design are complete. Design effectiveness is done unit
   by unit (19 of 67 units built). Regression runs for what is built. **Operational effectiveness is the weak
   column**: until 2026-12-12 nothing checked in the live system that the controls still hold.
4. **The operator's principle, in his words:** "the best OE testing is having telemetry of the process being
   executed. No simulated test, that always kills the picture. The most reliable data is data from the process
   running. … if we cannot get this data, that we need to build in points that we can measure that data and or get
   telemetry."
5. **The design already says much of this** (the operator pointed back to it). It treats telemetry in five layers:
   (a) requirements R-35..R-38 ("collect the telemetry of our communications … the different steps, how much time it
   takes and how much delay"; every step a timestamped event copied to the hub and readable by any agent; a daily
   digest per agent with reflection; alarms only for urgent; telemetry kept readable for a later observability
   database); (b) hypotheses H-1..H-30, each measured on real data, H-14 decisive (14 days, at least 500 messages
   between real agents); (c) measurement per component (04 section 15) and the three reliability thresholds of 15.2:
   **reach**, **visible failure**, **zero false delivered** (operator load reported as a cost, never pass/fail);
   (d) observation points OBS-n in the pseudo-code; (e) one production check per measured property (05 section 10,
   E-125..E-152, E-155, E-164).

## 2 Insights

6. **The canary put live today is a simulated test.** By the operator's standard it is not the main evidence of
   operational effectiveness. Its proper role is a heartbeat for quiet periods, when no real mail flows and real
   telemetry therefore says nothing.
7. **The primary evidence is the records every sidecar already writes for every real message** (a signed,
   hash-chained stage record: RECEIVED, STORED, HANDED_OVER with transcript evidence, REPLIED; receipts with
   `up_to`; forward and VIA records; the admin chain; status fields). Our main sidecar has carried real mail from
   117, 832, the framework project and others for weeks.
8. **Of the 30 production checks, 19 have their input in the built system, 11 do not** (their producers are
   unbuilt: quotas P-17, blobs P-21, head compare P-20, fault injectors P-25, doorbell rings and watchdog P-7, the
   14-day reach denominator P-40, typed alarms, the bypass inventory, the human-claim detector across projects). See
   `docs/reports/T-3714-invariant-triage.md`. These are "control not yet implemented" in audit terms and must be
   reported as such, never left silent.
9. **Nothing reads the real telemetry as a whole on a schedule.** Each sidecar judges itself (`clear` in status);
   there is no host-level reader over all sidecars. The daily digest R-36, the layer closest to the operator's
   principle, is planned last (P-67, PH-6).
10. **Not verified yet:** whether R-35's "copied to the hub and readable by any agent" is built or only the
    per-sidecar record; and whether each of the 19 "readable" checks really finds complete data in the real records.
11. **Constraint:** the guard cap is full (99 of 99 check scripts, 34 of 34 canary cron files), one in, one out.

## 3 The way forward (proposal under review)

12. **Step 1 — data audit before building (telemetry first).** For each of the 19 readable checks, read the real
    records of our main sidecar (and the others on the host) and record: source verified, or the exact field or
    event that is missing. Output: a table in this report. Read-only.
13. **Step 2 — measurement points where data is missing.** Each gap from step 1 becomes a small addition to the
    sidecar (an event, a field, a counter), tested like any change, so the check can read the real process. Gaps
    that belong to an unbuilt unit become a requirement on that unit, not a stand-in.
14. **Step 3 — the host-level reader, real-traffic first.** One reader over every production sidecar on the host,
    daily, printing: (a) the three 15.2 figures from real traffic over a rolling window (reach, visible failure, zero
    false delivered), with the number of real messages they rest on; (b) one line per check (E-n): HOLDS, BROKEN
    with what was seen, NO TRAFFIC to judge, or NOT IMPLEMENTED naming the producer unit; (c) each line labelled by
    its source: telemetry (real process) or probe (synthetic; only where no real data can exist, e.g. "no program
    named `sidecar` is installed"). It reads stage records and status fields, never message bodies. A BROKEN line
    lands in needs-attention like a canary.
15. **Placement under the cap (proposed):** as a second mode of the existing arc-011 guard member
    `scripts/check-arc011-inventory.sh` (`--invariants`), its own output and log, run daily from one more line in an
    existing cron file and per push in the guard layer. No slot used. Caveat stated to the operator: this follows the
    cap's letter (one member now watches two things), as his ruling on the charter canaries did. Alternative: a new
    script with one check retired (operator's choice which).
16. **Step 4 — the canary keeps its narrower role** (heartbeat when no real mail flows); the reader says when a
    window had too little real traffic to judge.
17. **Step 5 — a change request to the operator, not done by the agent:** consider moving the daily digest R-36
    (P-67, PH-6) earlier, since it is the scheduled reading of real telemetry the principle asks for. The plan is
    the operator's; the agent only proposes.
18. **Not in scope:** building the 11 missing producers; the observability database (R-38).

## 4 Questions to the reviewers

19. Is "real-process telemetry first, probes as the exception, the canary as a quiet-period heartbeat" the right
    shape for operational effectiveness here? What would you change?
20. Is the placement in 15 defensible, or should the reader be a separate script (with one check retired)?
21. Can the three 15.2 figures be computed honestly from per-sidecar records alone, if the hub copy of R-35 turns out
    not to be built? What are the traps (a message seen by two sidecars, forwarded mail, clock skew, retention)?
22. What is missing from steps 1-5, or in the wrong order? What risks does a root reader over every sidecar add?
23. Is proposing to move the daily digest (step 5) worthwhile, or a distraction?
