# Review of T-3714 (arc‑011 P‑33) proposal

---

## Answers to the five questions

**19.** Yes. Real‑process telemetry first, with probes only where real data cannot exist, and a canary limited to quiet‑period heartbeat, matches the operator’s principle exactly. The shape is right; the only change is to make Step 1 (data audit) explicitly verify that R‑35’s hub copy exists and is pullable, because without it the three 15.2 figures cannot be trusted across sidecars.

**20.** The placement is defensible under the cap’s letter (one guard member now does two things), and the agent states the caveat. However, coupling the new reader to an existing script means one failure kills both functions. A separate script with one check retired is architecturally cleaner; the operator should choose, but the proposal’s logic is sound if the caveat is accepted.

**21.** No, not honestly. Traps: (i) double‑counting a message seen by two sidecars (forwarded mail), (ii) clock skew between sidecars corrupting reach windows, (iii) inconsistent retention causing gaps, and (iv) loss of the single source of truth (R‑35.o). If the hub copy of R‑35 is missing, per‑sidecar records alone cannot yield a reliable reach share or a global zero‑false‑delivered count.

**22.** Missing: explicit R‑35 hub‑copy verification in Step 1; a plan to report the 11 unbuilt producers as NOT IMPLEMENTED rather than leave them silent; and validation that the per‑sidecar records contain all fields required by 15.2. Order is correct. Risks of a root reader: single point of failure, privileged access surface, and potential performance load when scanning all sidecars daily.

**23.** Worthwhile. R‑36 is the scheduled reading of real telemetry the principle demands. Moving it earlier delivers exactly what the operator wants sooner; it is not a distraction.

---

## Additional items

**A. The single most important thing the proposal gets wrong or misses.**  
It does not make R‑35 hub‑copy verification a mandatory prerequisite for Step 3. The three 15.2 thresholds require a single source of truth (R‑35.o), yet Step 3 proposes to compute them from per‑sidecar records whose sufficiency is *not verified* until Step 1 completes. If the hub copy is missing, the reach, visible‑failure, and zero‑false‑delivered figures cannot be computed honestly.

**B. Contradictions (quotes).**  
- Proposal (insight 6): *“The canary put live today is a simulated test.”*  
- Design (R‑37.o): *“A daily end‑to‑end canary between two real agents checks RECEIVED, STORED, HANDED_OVER in the receiver’s transcript, and REPLIED”*  
The current canary is simulated; the design requires real agents.

**C. Verdict.** PROCEED WITH CHANGES:  
1. Add R‑35 hub‑copy verification as an explicit gate before Step 3.  
2. State that if the hub copy is absent, the three 15.2 figures are unreliably computed from per‑sidecar data (document the traps).  
3. Fix the canary to use real agents per R‑37.o, or treat the existing simulated canary as a temporary gap to be closed.
