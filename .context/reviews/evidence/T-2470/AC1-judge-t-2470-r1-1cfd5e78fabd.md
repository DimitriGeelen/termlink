===VERDICT===
format: verdict/1
task: T-2470
reviewer: reviewer-judge-t-2470-r1-1cfd5e78fabd:reviewer
round: 1
vote: amber
failed: [1]

## AC1 Bless the canonical purpose sentence
Vote: amber
Evidence: "**Decision**: GO"
Location: .tasks/completed/T-3612-re-derive-termlink-purpose-intent-and-di.md:231
Evidence: "(the cap) whose every finding is accepted, rejected or deferred in v0.9. GO means: the operator blesses the charter"
Location: .tasks/completed/T-3612-re-derive-termlink-purpose-intent-and-di.md:235
Evidence: "**RULED (operator, 2026-10-28: "E"). The canonical sentence (one sentence, for the charter guard):**"
Location: docs/reports/T-3612-round4-draft.md:20
Evidence: "**TermLink makes sure every message reaches the recipient it is meant for: it finds"
Location: docs/CHARTER.md:12
Evidence: "check-charter-sentence-drift: in-sync — all 3 surfaces carry the identical canonical sentence."
Location: command: bash scripts/check-charter-sentence-drift.sh
Evidence: "6. **Not a governance or host-operations platform** (Q7). The machinery that builds and"
Location: docs/CHARTER.md:66
Evidence: "## Canonical purpose"
Location: docs/CHARTER.md:10
Evidence: "below (markdown has no transclusion, so they are copies, not references). The"
Location: docs/CHARTER.md:5
Rule: criterion: "Read the `## Charter` block", "The sentence captures what TermLink IS (and the non-goals capture what it deliberately is NOT) to your satisfaction" and "the docs quote it by reference so one edit propagates"
Conclusion: The operator's recorded GO adopted both the sentence and the six non-goals that docs/CHARTER.md now carries, but the criterion as written names a block that does not exist and says one edit propagates when the docs hold separate copies.
Guidance: No change to the charter is needed; only the criterion's literal is out of date. There is no "## Charter" block (the text is in docs/CHARTER.md under "## Canonical purpose" and "## Non-goals"), and README.md and docs/ARCHITECTURE.md hold copies, so an edit must be re-synced.
  PROPOSED RESTATEMENT: [REVIEW] The operator has adopted the canonical purpose sentence and the six non-goals in docs/CHARTER.md ("## Canonical purpose" and "## Non-goals"), and README.md and docs/ARCHITECTURE.md carry identical copies of the sentence
  The evidence at d823992a7 meets this restatement in full.

## Counter-search
Searched: the T-3612 decision, dialogue log items 15 and 21 and adopted draft sections 1 and 4, later commits to docs/CHARTER.md, objectives.yaml out_of_scope, the README and ARCHITECTURE copies, for a withdrawn blessing or a charter text that differs from what was adopted
Found: no withdrawal; all six non-goals match draft section 4 in substance, with non-goal 1 also keeping older explanatory text on cross-posting and its guard test; the task's own Recommendation section still quotes the superseded July sentence

## Change-my-mind
An operator-accepted restatement of the outdated literal would make this green; an operator ruling after 2026-11-01 that withdraws or changes the sentence or a non-goal would make it red.
===END===

Free notes:
- The earlier reviewers' finding (five old non-goals in the charter) is fixed at the reviewed revision.
- The GO is recorded by commits aeff3a0eb and 5ea76c82e (via Watchtower) and dialogue log item 21; I rely on that record and cannot prove independently who clicked.
- Outside this criterion: T-2470 "## Recommendation" asks the operator to bless the July "message bus" sentence, which is no longer the one in force. It should be updated so the operator is not asked about the wrong text.
- The brief's `bin/fw` does not exist in this repo; I used `.agentic-framework/bin/fw`.
