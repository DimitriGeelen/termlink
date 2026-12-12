## 19–23

**19. Shape.** Yes; it fits the principle and 10.2 ("in operation over the period observed"). Two changes. "Probe only where no real data can exist" is too narrow: where the designed check is a drill or injection (K-9b, K-15, K-16, K-17), real data can exist but is rare, so E-127, E-133 and E-134 (E-135 once built) will sit at NO TRAFFIC for long stretches. Say what that means: not judged, the drill remaining the only firing evidence, labelled simulated. And "simulated" for the canary is not supported by the bundle (B2).

**20. Placement.** Defensible by the letter of 10.1 ("or folded into an existing check"). Conditions: the mode must not feed the push gate's verdict, and I would drop the per-push run. None of the checks the reader carries is designed as per push, and the bundle does not say where the guard runs; on a host without production sidecars every line would be NO TRAFFIC. The design's third route, "carried by the status call and the phase report instead (YR-3)", is not considered. I prefer a separate script: folding into an inventory-drift check meets the cap's wording, not its purpose.

**21. Three figures.** Two of three, with limits stated. Visible failure and zero false delivered rest on records one sidecar holds. Reach needs attempts joined to HANDED_OVER across sender and receiver, plus the deadline; the triage itself lists E-146 as NOT READABLE (P-40 unbuilt), so 14(a) overpromises. Traps:
- The design's source of truth is the hub record (R-35.o), so sidecar-only figures are an approximation. The proposal calls the hub copy "not verified"; R-35.g says "Status: designed only."
- Canary mail left in the denominators inflates reach (K-21).
- Forwarded mail: once per message for per-message reach, once per copy for per-attempt (E-143).
- Skew: R-35 tags hub telemetry with "a skew estimate (R-57)"; nothing in the bundle says sidecar records carry one.
- Retention: "14 days after the message reaches a final state" is a trimming ceiling stated for hub events only; sidecar retention is not stated.
- E-147 reads sender states "each tick"; a daily retrospective sees the state now, not that it was shown by the deadline.

**22. Missing, order, risks.**
- Cadence: see A.
- The reader's own effectiveness: no staleness check (the canary has "no completed run for 26 h") and no negative control that a BROKEN line lands, which R-37.o (5) requires of the canary. Without a slot, nothing watches it.
- A parse failure must give "could not look", never HOLDS.
- "19 readable" includes two the triage marks partial (E-139, E-144), and E-125 on this host only; E-137 and E-155 are partial and counted with the 11.
- Root reader risks: one silent failure blanks every line; it reads other projects' sidecars, and the bundle does not say that is in charter; like K-13, K-24 and E-155 it proves nothing against root, so it shows records are consistent, not true.
- The order of steps 1 and 2 is right.

**23. Digest.** Worth raising, briefly. R-36's rationale ("traffic data is only useful if someone reads it") covers what the reader does not: it prints HOLDS/BROKEN, not the delays that R-35.c says the operator wants. But the digest reads the hub copy that R-35.g marks "designed only", so moving it means moving R-35 too. The bundle does not show P-67's dependencies; no view on feasibility.

## A. Most important miss

The reader would print HOLDS for checks it has only sampled. Ten of the 19 rows are specified "each tick" or "each call" (E-126, 127, 130, 133, 134, 139, 142, 145, 147, 148), and most read a status field, a sender state or the process list, which hold the current tick. Run daily, the reader observes one tick a day for each. Step 2 covers missing fields, not missing history. Either persist each tick's verdict so the reader covers the period, or label those lines "sampled at <time>". The bundle does not say whether earlier ticks' verdicts are persisted; if they are, this reduces to reading them.

## B. Contradictions with the excerpts

1. **Source.** Proposal 14: "It reads stage records and status fields, never message bodies." R-38.e: "a test reader that uses only the pull of R-35 and the event fields of R-35.e reads all of them". R-35.o: "the hub record is the single source of truth for a message's state". The design names one reader interface; the proposal builds another.
2. **Canary.** Proposal 6: "The canary put live today is a simulated test." R-37.o: "A daily end-to-end canary between two real agents checks RECEIVED, STORED, HANDED_OVER in the receiver's transcript, and REPLIED". Whether it is simulated depends on T-3361, which is not in the bundle.
3. **States.** Proposal 14(b): "HOLDS, BROKEN with what was seen, NO TRAFFIC to judge, or NOT IMPLEMENTED". 10.1: "0 holds, 1 firing, 2 could not look; a 2 is never reported as holding". No exit code is defined for the last two states, or for the reader as a whole.

## C. Verdict

PROCEED WITH CHANGES:
1. Step 1 now, as written.
2. Map states to exit codes: NO TRAFFIC, NOT IMPLEMENTED and parse failure are 2.
3. Extend step 2 to persist per-tick verdicts for the ten each-tick rows, or label those lines as sampled.
4. Per line: window, designed cadence, number of real messages, canary mail excluded. Reach prints NOT IMPLEMENTED until P-40 exists.
5. Give the reader a staleness check and a negative control of its landing before calling it evidence.
6. Keep `--invariants` out of the push verdict; drop the per-push run unless the operator wants BROKEN to block.
7. Record the local read as a deviation from R-35/R-38, with a switch to the pull once built.
8. Report 17 full, 2 partial, and E-125 as this-host only, instead of 19.
