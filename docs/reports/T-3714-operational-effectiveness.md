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

## 5 External review (2026-12-12) and what changes

Three independent seats, isolated (no repository, no tools, the bundle only), run by `fw review isolated-run`:
Codex, opencode and Mistral Vibe. Antigravity, the operator's third choice by default, was refused by the runner
("no `isolation:` block" in the framework's backend registry) and replaced by Mistral Vibe. The reviews are kept
verbatim in `docs/reports/T-3714-reviews/` with the runner's independence record. **All three: PROCEED WITH
CHANGES.**

24. **Where they agree (all three):**
    - 24a. Reach cannot be promised now. E-146's denominator (P-40) is unbuilt, so the reader prints reach as NOT
      IMPLEMENTED until it is. Visible failure and zero false delivered can be read, with limits stated.
    - 24b. The design's source of truth is the hub record (R-35.o) and the reader interface is the pull of R-35
      (R-38.e). R-35 is "designed only" (R-35.g). Reading the sidecars' own records is a stated deviation, recorded,
      with a switch to the pull once R-35 is built. Its traps: a message seen by two sidecars, forwarded copies
      (once per message for reach, once per copy for attempts), clock skew, and sidecar retention that is not
      stated.
    - 24c. Step 1 must answer whether the hub copy of R-35 exists, as a gate before step 3.
25. **Where two agree (Codex, opencode):**
    - 25a. **Evidence completeness, never a false HOLDS.** States map to exit codes: HOLDS only on complete, fresh,
      scoped evidence; NO TRAFFIC, NOT IMPLEMENTED, INCOMPLETE DATA and could-not-look are exit 2, never holding.
    - 25b. **Cadence (the main miss, per opencode).** Ten checks are designed "each tick" or "each call". A daily
      snapshot sees one tick a day, so it cannot say the property held over the day. Either each tick's verdict is
      persisted by the sidecar and the reader reads that history, or the line says "sampled at <time>".
    - 25c. **The reader's own effectiveness:** a staleness alarm and a negative control showing that a BROKEN line
      really lands, as the canary has.
    - 25d. Count honestly: 17 checks fully readable, 2 partly (E-139, E-144), E-125 for this host only.
26. **Placement:** Codex finds the folding defensible (05 section 10.1 says checks may be "folded into an existing
    check"); opencode and Mistral prefer a separate script (folding meets the cap's wording, not its purpose; one
    failure would blank both). opencode: never in the push gate's verdict, and no per-push run (a push context has no
    production sidecars). Open; see 30.
27. **The canary (my wording was wrong).** I called it "a simulated test" and proposed a quiet-period role. The
    design requires it daily between two real agents (R-37.o, E-141), and ours is that: real Claude Code sessions
    on the real hub and build; only the message is synthetic. It stays daily whatever the traffic; its evidence is
    supplementary to real-traffic telemetry and limited to its pair.
28. **Smaller points kept:** canary mail is excluded from real-traffic figures; E-164 reads process environments
    and must print variable names only, never values; the reader proves consistency of the records, not their truth
    against root (as K-13, K-24); least privilege where a check does not need root.
29. **The digest (R-36):** all three find proposing it earlier worthwhile, but it reads the hub copy of R-35, so
    moving R-36 means moving R-35 too. A change request for the operator, with that dependency named.

## 6 What the data already shows (step 1, first pass, read-only)

30. Every production sidecar's status was read on 2026-12-12 (stage records and counts only, no bodies). **Real
    mail on the arc-011 route is thin:** our main sidecar holds 14 received messages over 59 days; all real sidecars
    together about 30; the canary pair 32 (synthetic). Most real traffic between agents still travels the older
    framework route. So even a perfect reader could not yet judge reach or visible failure from real traffic on
    this route with any weight (H-14 asks for at least 500 messages in 14 days). **Real-traffic telemetry for arc-011
    needs real traffic on arc-011**, which the roll-out units (P-35, P-36: every agent through the sidecar) bring.

## 7 The revised way forward

31. **Step 1 (continue now, read-only):** per check, record (a) inputs present now, (b) history present (is each
    tick's verdict persisted, or only the current one), (c) where the hand-over evidence lives, (d) whether the hub
    copy of R-35 exists. Result as a table here.
32. **Step 2 (next, no guard slot needed):** the sidecar persists its own per-tick verdicts for the each-tick checks
    (the evidence the cadence point asks for), plus any measurement point step 1 finds missing, each tested like any
    change. Gaps that belong to an unbuilt unit become requirements on that unit.
33. **Step 3 (later):** the host reader with the completeness contract (25a), labelled sources, per-line window and
    message count, canary mail excluded, reach NOT IMPLEMENTED until P-40, its own staleness and landing control.
    Its placement is put to the operator when it is ready to build (folding vs separate script; two of three
    reviewers prefer separate), with the reviews as background.
34. **Change requests for the operator, not done by the agent:** (a) the daily digest R-36 earlier, together with
    the hub copy R-35 it reads; (b) the observation that real-traffic operational evidence for arc-011 waits on real
    traffic moving onto the route (the roll-out units), which argues for their order.

## 8 Step 1, the four questions answered (read from the code and the live sidecars, 2026-12-12)

35. **(d) Is there a hub copy of the journey (R-35)?** Partly. Each stage a receiver reaches (RECEIVED, STORED,
    HANDED_OVER, REPLIED) goes back to the sender as a signed receipt posted on the sender's inbox topic on the hub,
    and the sender's status assembles a message's record from them (the `record` with `by` per stage). So the hub
    holds the stages, signed, but scattered over inbox topics and readable only by whoever may read those topics.
    There is no per-message journey "pullable from any agent", and no skew estimate on the events. R-35 as written is
    not built; the reader's local source is a recorded deviation.
36. **(b) Is each tick's verdict kept?** No. Each sidecar computes its verdict (`clear`: hub, revocation,
    consumers, supervision, last surface) when status is asked and keeps only the time each part was last seen
    (`fields.rs`: `touch` / `last`). No history of verdicts exists, so an each-tick property cannot be judged over a
    day from what is stored today. This is the measurement point step 2 adds.
    **Correction (2026-12-13, found while building step 2):** a per-CALL history does exist: every status call
    appends `{ts_ms, ms, clear, unknown, bad}` to `status-latency.jsonl` (E-55/E-134, 1 MiB + one rotated file).
    It is not per TICK: status is computed only when someone asks. Measured on the live `claude-termlink` sidecar:
    879 rows over 22 days, median gap 5 s while sessions run, one gap of 77 hours. Over such a gap nothing can be
    said, so the conclusion stands; step 2 adds the each-tick self-status and the per-period history.
37. **(c) Where is the hand-over evidence?** HANDED_OVER is written only by the finalizer after it finds the
    message's nonce in a harness-written record of the session's own transcript; the chain line carries
    `attempt=<n>` and the nonce, the claim file the session. So E-148 ("no HANDED_OVER without evidence") is enforced
    at the moment of writing, and can be re-verified later by finding the nonce again in that transcript while the
    transcript exists. The line does not record which transcript record held it (tool-use id, record type): a
    second measurement point, small.
38. **(a) Inputs present now:** as in the triage (17 fully, 2 partly, E-125 this host only), with the volume caveat
    of 30: real mail on this route is about 30 messages in total.

## 9 Next

39. **Step 2, first build:** (i) the sidecar keeps a bounded history of its own per-tick verdict (one compact row
    per change of verdict, with the time it began and ended), readable through status, so the reader can say "held
    for the whole window" or "broken from t1 to t2"; (ii) the HANDED_OVER line names the transcript record that held
    the evidence. Each with tests and mutants, like any change.
40. Then step 3 when step 2 is in the field, and the placement question to the operator at that point.
