**19. Is the proposed OE approach right?**  
Yes: observing real message journeys and adding missing measurement points follows the operator’s principle. But distinguish real traffic, direct inspection of production configuration, and synthetic exercises: checking whether `sidecar` is installed is direct inspection, not simulated traffic. Keep the required daily canary and its negative control even during busy periods; its evidence is supplementary and limited to the tested pairs.

**20. Is the placement defensible?**  
Yes. Section 10.1 explicitly permits checks to be “folded into an existing check,” so a separate script and retirement are not inherently required. The additional mode needs independently identifiable output, appropriate exit codes, and verification that inventory checking still runs correctly. Whether this creates an unacceptable maintenance burden: no view from this bundle. Running production checks per push must also preserve reporting-only semantics, particularly E-155’s “never a block.”

**21. Can the three figures be computed from sidecar records alone?**  
Only conditionally; the bundle does not establish sufficient coverage. Local records can support explicitly scoped observations, but cannot establish full-system reliability unless they contain all eligible messages, attempts, deadlines, sender-state history, and independently checkable handover evidence. E-146’s denominator is explicitly unbuilt, so the proposal cannot yet promise all three figures honestly.

Count distinct messages separately from attempts, correlate forward/VIA records, and avoid counting replicated events as repeated delivery while still detecting actual duplicate handovers. Use stamping-host and skew information when judging deadlines; account for retention trimming and missing hosts. A signed chain does not by itself establish completeness, and local reconstruction does not satisfy R-35’s authoritative, agent-readable hub-copy requirement.

**22. What is missing or wrongly ordered, and what risks does root add?**  
Before implementing the reader, define each check’s scope, required evidence, cadence, and completeness criteria. Audit partially readable checks and cross-source dependencies explicitly: the headline “19 readable” includes partial coverage. Add a **COULD NOT LOOK / INCOMPLETE DATA** outcome, distinct from NO TRAFFIC and NOT IMPLEMENTED, and preserve exit code 2; missing or stale telemetry must never produce HOLDS.

A daily reader needs historical evidence sufficient to establish tick-level and deadline properties; current status snapshots cannot do that retrospectively. Verify the reader’s own execution, staleness, and escalation delivery, including the fallback when main is unavailable. Root access broadens exposure to cross-project metadata, environments and potentially keys or content; prefer narrowly scoped read access, avoid logging environment values, and treat logs as untrusted input. The bundle does not establish that root is necessary for every check.

**23. Is moving the digest worthwhile?**  
Yes, provided it consumes trustworthy measurements rather than delaying the evidence audit. R-36 requires each agent to post a digest and reflect; a host report alone does not fulfill that requirement. Moving it earlier would connect evidence to actual review, but the meaning of reflection remains open and should be resolved explicitly.

**A. Most important omission**

The proposal lacks an evidence-completeness contract. It moves from “producer built” to whole-property verdicts despite partial inputs, unknown hub coverage, and an unavailable reach denominator. Instrumentation failure could therefore look like no traffic—or a healthy system. Require complete, fresh, scoped evidence before HOLDS; otherwise report the precise uncertainty and withhold unsupported reliability figures.

**B. Contradictions or unresolved conflicts with the excerpts**

- **Unsupported reach commitment:** Proposal §14 promises “the three 15.2 figures from real traffic,” while the triage says E-146 is “**not yet**” readable and requires the “P-40 denominator”; §18 excludes “building the 11 missing producers.” These commitments cannot all hold without making reach explicitly unavailable pending that producer.
- **Cadence mismatch:** Proposal §14 specifies a reader running “daily,” whereas E-147 and E-148 require checks “each tick,” among other more frequent checks. Daily aggregation can complement those checks, but cannot replace them. The proposal does not establish that the required checks or sufficient historical measurements already exist.
- **Canary narrowing, if literal:** Proposal §16 says “heartbeat when no real mail flows”; R-37.o requires “A daily end-to-end canary between two real agents,” and E-141 fires on “no completed run for 26 h; control green.” Quiet-period-only execution would contradict these requirements; describing its evidential role that way need not.
- **No cap contradiction:** Proposal §15’s folding approach is expressly allowed by §10.1: “or folded into an existing check.”

**C. Verdict: PROCEED WITH CHANGES**

Proceed with the read-only audit now. Before implementing the reader:

- Define completeness, scope, uncertainty states, and exit-code handling.
- Withhold reach until its denominator and attempt coverage exist.
- Preserve specified check cadences, the daily controlled canary, and reporting-only checks.
- Verify evidence provenance, reader staleness, escalation fallback, and least-privilege access.
- Track hub-copy compliance and per-agent digest/reflection separately from the host report.
