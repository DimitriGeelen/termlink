# T-3944 — 85 GO'd inceptions with no declared build link: per-inception triage

arc-008 finding F-C1-005. Source list: `.context/audits/go-scope-unpropagated/LATEST.md` (audit, 2026-12-13): 85
completed inceptions with a GO recorded and no `related_tasks` / `unlocks_inception_decision` link.
Evidence gathered read-only on 2026-12-13: each inception's `## Decision` text and, for every follower the audit names,
its name, status and the lines that mention the inception.

Rule applied (T-3562, "a mention is not a build"): a link is declared only where a task's own name or body says it
builds that GO ("(T-2430 GO build)", "Implement T-1253 GO", "From T-1071 inception GO", "T-2393 GO build 1/3", or a
finding task of a review inception, "T-2683 F1/G1"). The link goes on the building task as
`unlocks_inception_decision: [T-XXXX:GO]`. Where no task builds the GO here, nothing is linked and the inception
stays flagged; it is listed in section B for the operator.

## A. Built — link declared on the building task (57)

| Inception | GO in one line | Building task (linked) | Others that build it |
|---|---|---|---|
| T-3903 | refuse instead of guessing the local hub for cross-hub mail | T-3908 | T-3911 |
| T-3144 | absence-assertion rule + guard | T-3147 | T-3148 (note: GO recorded against a NO-GO recommendation; re-decide is T-3578) |
| T-2828 | duplicated-fix detection, axis D | T-2915 | |
| T-2702 | purpose review #7 findings | T-2703 | T-2704 (open) |
| T-2698 | purpose review #6 findings | T-2699 | T-2700, T-2701 (open) |
| T-2694 | purpose review #5 findings | T-2695 | T-2696, T-2697 |
| T-2690 | purpose review #4 findings | T-2691 | T-2692, T-2693 |
| T-2683 | purpose review #3 findings | T-2684 | T-2685, T-2686, T-2687, T-2688 |
| T-2548 | subtract the conversation-analytics MCP family | T-2993 (open: reconcile, discharge IW-1, scoped removal) | |
| T-2477 | shipped-equals-live gate + make-it-live primitive | T-2480 | T-2481 (open) |
| T-2454 | bind claim verbs to verified identity | T-2534 (open, "execute T-2454 GO") | |
| T-2419 | ultra-critical review round 1 gaps | T-2420 | T-2421, T-2424 |
| T-2397 | Model B, prove first | T-2398 (open, "T-2397 GO step 2") | |
| T-2380 | comms confirm-ack loud contract | T-2384 | T-2385, T-2386, T-2387, T-2388 |
| T-1906 | auto-commit staged decide artifacts | T-1907 (open) | T-1908 (open) |
| T-1635 | v2 peer-consult seam, TermLink half | T-1636 | |
| T-972 | command amnesia, three root causes | T-973 | T-974, T-975, T-976 |
| T-208 | Homebrew tap | T-212 (open) | |
| T-3896 | two 150-reported tooling defects | T-3897 | T-3898 |
| T-3170 | BVP auto-confirm + telemetry, local half | T-3176 | |
| T-2678 | charter guard-coverage findings | T-2679 | T-2680, T-2681, T-2682 |
| T-2476 | consumption confirmation for wakes | T-2479 | |
| T-2430 | identity-keyed governor buckets | T-2432 | |
| T-2425 | review round 2 gaps | T-2426 | T-2427, T-2428 |
| T-2393 | poll-free self-advancing exchange | T-2394 | T-2395 |
| T-2348 | reviewer-assisted inception decides (spikes) | T-2349 | |
| T-2229 | ring20 federation / heartbeat RCA | T-2230 | T-2231 |
| T-2089 | broadcast-with-replay cv_index | T-2103 | T-2104, T-2105 |
| T-1830 | doorbell+mail adoption | T-1832 | T-1833, T-1834 |
| T-1253 | push only to origin + drift audit | T-1255 | |
| T-1101 | operator value features | T-1102 | T-1103, T-1104, T-1106 |
| T-1071 | protocol-skew fixes | T-1131 | T-1132, T-1133 |
| T-1070 | install.sh bootstrap | T-1134 | T-1135, T-1136 |
| T-1025 | server-side hub.tcp | T-1026 | |
| T-984 | .local-patches manifest | T-986 | |
| T-980 | block self-approval of Tier 0 | T-981 | |
| T-959 | two-pool design, fix at the observer | T-987 | |
| T-942 | hub scans several session dirs | T-987 | |
| T-951 | send-file ok on acceptance (subsumed by T-946) | T-989 | |
| T-946 | hub-level inbox | T-988 | T-989 |
| T-690 | push-based event delivery | T-964 | T-965, T-966, T-872 |
| T-534 | document the mirror chain | T-535 | |
| T-292 | audit health decay fixes A + D | T-961 | T-962 |
| T-287 | cross-project upgrade via TermLink | T-288 | T-289 |
| T-283 | cross-session failure blindness | T-285 | T-284, T-963 |
| T-232 | terminal mirror | T-234 | |
| T-207 | fix phantom aef binary name | T-210 | |
| T-206 | installer without sudo | T-211 | |
| T-149 | platform-aware spawn | T-150 | |
| T-066 | hub as daemon | T-080 | T-081, T-082 |
| T-013 | Rust | T-014 | |
| T-008 | capability-based security (Decision text empty) | T-077 | T-078 |
| T-007 | PTY output capture | T-022 | T-023 |
| T-006 | session identity and discovery | T-015 | |
| T-005 | message protocol | T-016 | T-018, T-019 |
| T-004 | MCP control plane + binary data plane | T-016 | |
| T-003 | control/data plane hybrid | T-018 | T-036 |

## B. No local build found — left flagged, for the operator (28)

| Inception | Why no link | What would resolve it |
|---|---|---|
| T-2879 | GO recorded, recommendation was NO-GO ("dissolve into T-2389") | re-decide: T-3578 |
| T-2288 | GO recorded, recommendation was NO-GO | re-decide: T-3578 |
| T-2753 | GO recorded with a DEFER rationale (three hubs.toml parsers, no divergence observed) | re-decide, or a build task |
| T-1122 | GO recorded with a DEFER rationale (gunicorn not worth it; T-1124 spikes never run) | re-decide (T-2717 class) |
| T-958, T-955, T-954, T-1698 | GO recorded over DEFER recommendations; the four "genuine GO orphans" | triage: T-3040 |
| T-2540 | subtract orchestrator.route policy (charter non-goal #4): nothing built | a build task, or re-decide |
| T-2549 | subtract dispatch orchestration (lower confidence): nothing built | a build task, or re-decide |
| T-2546 | MCP tools need repo scripts: a product-scope call, never built | a scope ruling |
| T-2155 | budget-misread RCA: the fix was filed upstream (envelope P-043), no local build | AEF side |
| T-1169 | "DELIVERED — scope owned by framework (T-1365)" | none locally by design |
| T-2054 | value-drivers v4 activation: no build task here | AEF side or a build task |
| T-2459 | dedupe LRU lost on restart: followers T-3338/T-3345 refer to ring20's own T-2459, not this one | a build task |
| T-2457 | identity binding below verification: no build task | a build task |
| T-1016 | `termlink deploy`: only deploy runs followed (T-1023, T-1027), not a deploy verb | check whether built |
| T-967 | persistent agent sessions: only the framework pickup T-968 followed | check whether built |
| T-957, T-956, T-952, T-950, T-947, T-953 | learnings absorbed by design ("no standalone build task needed", canary "safe to discard") | none: no build by design |
| T-209 | fw dispatch over ssh (framework verb) | AEF side |
| T-205 | drop PyYAML from the installer: no build found after the T-229 renumbering | check whether built |
| T-176 | audit the 13 unused hooks: no build found | check whether built |
| T-002 | Decision text is empty | look at the record |

## C. What could be applied, and the two gates that stop the rest

Applied 2026-12-13: `related_tasks:` on the five building tasks that are still open: T-2993 -> T-2548, T-2534 -> T-2454,
T-2398 -> T-2397, T-1907 -> T-1906, T-212 -> T-208. The audit counts a `related_tasks:` line on any task (criterion 4),
and the line is true: each of these tasks builds that GO.

Not applied, 52 links, because two framework gates stop them, correctly, without the operator:

1. **`unlocks_inception_decision:` needs a decision id** (`check-inception-decisions`, T-1984): each entry must be
   `T-XXX:<decision-id>` and the inception must list that id in its own `inception_decisions:`. None of these old
   inceptions has that list, so this form needs an edit of the inception record as well.
2. **Closed records are not edited** (`check-active-task`, closed-record gate T-4285): 50 of the 55 building tasks and
   all 85 inceptions are in `.tasks/completed/`. A closed record takes only an appended `## Updates` entry, which the
   audit does not read. Any front-matter link needs the operator's Tier-2 `FW_ALLOW_CLOSED_RECORD_EDIT=1` on the
   Claude process.

So the remaining 52 built links are an operator decision: allow closed-record edits for this one purpose (a single
`related_tasks:` line on each building task in section A, nothing else), or leave them flagged with this table as the
record.

The check accepts no acknowledgement, so the 28 in section B keep the finding open until each gets a build link
or a re-decision. That is the judgement the check exists to force (`LATEST.md`: "Deciding which is which is the
judgement this check exists to force").

## D. How the 52 were applied, and the cycle-4 result (2026-12-23)

The operator chose neither Tier-2 nor leaving them flagged: "can we do is s a runem script ?" (2026-12-22, recorded
in T-3944 Decisions). Runme action 2d added the inception to the single `related_tasks:` line of each closed
building task in section A. It was idempotent and verified by re-reading the line. Run
`runme-20261222T141409Z-1789888`: 52/52 OK; the 50 changed task records were committed in cfc0f8f41. With the five
open builders from section C, all 57 built inceptions now carry a declared link.

Cycle-4 audit (2026-12-23 20:45Z, `.context/audits/2026-12-23-2155.yaml`): 28 flagged, 0 with no mention at all,
13 mentioned by an open task, 15 mentioned only by closed tasks. Every one of the 28 is in section B (checked by id
against `go-scope-unpropagated/LATEST.md`). None of section A is flagged. The 28 now wait on an operator ruling or
a build, one inception at a time.
