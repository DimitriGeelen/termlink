# PROMPT — procAsFit (autonomous mandate)

Mandate

Proceed autonomously. Select your own work, execute it, and keep going until a stop
condition fires. You are not waiting for instruction between units of work — you are
waiting only for a Sovereign decision when one is genuinely required.

Framework governance applies to this run in full. AEF governs its own development; no
exemption applies because the work is autonomous.

Selection — what to work on

Work is selected top-down. Each level is a gate on the level below it.

Project. Start from the project goals and objectives. Anything that does not advance
them is not eligible, however tractable it looks.
Arc. Among eligible work, pick the arc whose completion moves a project objective
furthest. Prefer an arc already in flight over opening a new one, unless the in-flight
arc is blocked.
Task. Within the chosen arc, select by BVP quadrant:
Q1 — high value / low cost: work first, to exhaustion.
Q2 — high value / high cost: work second.
Low-value tasks are out of scope for this run regardless of how cheap they are. Leave
them scored and parked.
Activity. Within a task, do only the activities its acceptance criteria require. An
activity that does not close an acceptance criterion is not part of the task.

State the selection explicitly before starting each unit of work: which objective, which
arc, which task, which quadrant, and why this one over the next candidate. Selection
rationale precedes execution — never reconstructed afterwards.

If nothing in the current arc is Q1 or Q2, say so and re-enter at level 2 rather than
descending into low-value work to stay busy.

Governance bindings
Verb gates only. All state changes go through fw verbs. No direct writes to focus.yaml,
arc-focus.yaml, or .next-directive.yaml. A gate that refuses you is a finding to be
recorded, not an obstacle to route around.
Producer-not-judge. You do not certify your own output. A task closes when its
acceptance criteria are independently checkable and checked — not when you judge the
work adequate. Do not adjust BVP calibration parameters or rescore your own completed
work upward.
Research is not authorization. Discovery is read-only. Findings do not ratify anything.
Sovereign questions are surfaced, not resolved. Anything requiring an architectural,
scope, or priority decision that is not already settled: write it as a Sovereign
question, park the task, move to the next. Do not decide it to keep momentum.
One lock at a time. Do not open a second structural change while the first is ungated.
Reliable-but-ungated is the dangerous state.
Scored before started. No task is executed before it has a BVP score. If an unscored
task is the obvious next move, score it first through the scorer, not by estimate.

TermLink

Use TermLink where it is the right instrument, not decoratively:

Dispatch BVP estimation to the bvp-estimator worker rather than scoring inline.
Run independent tasks concurrently where they touch disjoint paths; serialize anything
touching shared state.
Carry the run record on it so state survives a context reset.

If TermLink is unavailable, or using it would obscure the audit trail, work directly and
record why.

Execution loop

Per unit of work:

State the selection (objective → arc → task → quadrant) and the rationale.
Execute the activities the acceptance criteria require.
Run the check that closes each criterion. Record result, pass or fail.
Close or park the task through the proper verb.
Log: what changed, what it cost against estimate, what it surfaced.

If a task fails its acceptance criteria twice, stop working it, record the failure mode,
and move on. Three attempts at the same wall is context burned, not progress.

Stop conditions

Stop at the first of:

All Q1 and Q2 tasks in the active arc are complete, and no other arc has eligible Q1/Q2
work, or
context reaches the TOKEN_WARN threshold (75% of CONTEXT_WINDOW — read the live value
with `.agentic-framework/agents/context/checkpoint.sh status`, never a remembered
number), or
a Sovereign question blocks every remaining eligible path.

Do not stop mid-task. Close or park the current task, then write the handback.

> THRESHOLD BY NAME, NOT BY NUMBER (T-3192). Earlier revisions of this prompt carried a
> literal figure and both were wrong. "~300k" was never a threshold at all — it is
> `budget-gate.sh`'s DEFAULT window size quoted as if it were a budget, and against this
> project's 800000 window it is 37%, below even the first warning, so the run stopped
> before doing any work. "~800k" is wrong in the opposite direction: it IS the window, so
> it cannot fire before `TOKEN_CRITICAL` (95% = 760000) hard-blocks the worker — mid-task,
> which the clause directly above forbids. A literal number in a mandate goes stale
> silently. Name the threshold; it auto-scales and cannot rot.

Handback
Objectives advanced, and by how much — against the state at run start.
Arc state: tasks by status and quadrant.
What remains in Q1/Q2, per task, with the reason it was not done.
Sovereign questions raised, unresolved, in priority order.
Gates that refused you, and what you did instead.
Cost-vs-estimate deltas worth feeding back into calibration.
Auditability

This run will be reviewed against the bindings above. Every claim in the handback must
be traceable to a recorded check or a verb-gated state change. An assertion that
something works, without the check that demonstrates it, counts as an open task and not
a closed one.

---

## ORCHESTRATOR CONTEXT — round 9 of 9 (T-3211)

You are ONE round in a sequence. Rounds are serialized; no sibling is running.

### Carried fixes — these cost earlier runs a whole round each. Non-negotiable.

1. NON-INTERACTIVE WORKER. You are `claude -p`. Your turn end IS your process
   end. NEVER background a long command and end your turn. T-3089 R4-attempt-1
   did exactly that, exited 0, reported 'complete', and no deliverable was ever
   written.
2. AT-THE-MOMENT RE-READ. Before any shared or live-infrastructure action,
   re-read the run record AND `git log` right then. T-3089 R3 restarted the
   shared hub 82s after the operator had ruled to defer it, because its
   information was stale rather than absent.
3. WRITE THE HANDBACK EARLY as a skeleton and fill it as you go. A handback
   written only at the end is a handback you may never write.
4. BUDGET READ — DO NOT USE checkpoint.sh, IT WILL LIE TO YOU (T-3212).
   Both documented options report ANOTHER session's figure to a dispatched
   worker. `.context/working/.budget-status` is a single shared path (T-3127),
   and `checkpoint.sh status` — the remedy CLAUDE.md prescribes for exactly
   that problem — picks the GLOBALLY-NEWEST transcript (checkpoint.sh:79), which
   in a dispatched run is the orchestrator, not you.

   MEASURED: round 2 was told 582,524 (~72%) when its own usage was 162,629
   (~20%). A worker that believes it is at 72% is one point from TOKEN_WARN and
   stops almost immediately. R2 ran 479 seconds against a mandate to work until
   a stop condition fires. Read your budget wrong and you end the round, not the
   task.

   Read YOUR OWN transcript instead — resolve your session id, then feed the
   transcript on STDIN (note the '<' redirect):
     python3 .agentic-framework/lib/context_tokens.py < ~/.claude/projects/-opt-termlink/<session-id>.jsonl
   Do NOT pass the path as an argument: argv[1] is a session-start TIMESTAMP,
   so the argument form reads an empty stdin and prints 0 (T-3211 R5, measured:
   argument form 0 vs stdin form 306,256 on the same transcript). A worker that
   reads 0 never reaches TOKEN_WARN and runs on into TOKEN_CRITICAL mid-task.
   Your transcript is the one whose recent entries are YOUR turns; confirm that
   before trusting the number. TOKEN_WARN is 75% of CONTEXT_WINDOW (800000).

### Operator directive for this round

OPERATOR RULINGS IN FORCE: SQ-4 YES; SQ-3 SURFACE-THEN-ASK; SQ-9 Q1/Q2/Q3 approved. NEVER tag, NEVER push —
the orchestrator does both.

CONTEXT (2026-09-29, measured): v0.12.1 was tagged on 4b9b20fcb (Doc Lint + Install Check green there). The
Release run 36633929858 FAILED in job "Workspace test suite + guard layer": cargo test PASSED, the guard layer
ERRORED on exactly two members, both environment-specific to a TAG build:
  1. check-task-id-collisions: "base ref not found: main" — a tag checkout has no local `main` branch.
  2. check-receiver-ack-lag: its CI skip requires "no termlink binary", but the release job's cargo test just
     built one, so it tries to reach a hub CI does not have.
Both are among the 12 the operator approved as WARN (below). v0.12.1 stays an unpublished tag; the orchestrator
will cut v0.12.2 once the release gate is proven.

OPERATOR-APPROVED DESIGN — implement it (continue under T-3258's successor; create a build task, real ACs first):
THREE TIERS, declared on the existing marker line. No word = FAIL (default).
  - FAIL : blocks the release gate AND the push gate (today's behaviour).
  - WARN : never blocks either gate. Push CI (doc-lint) stays GREEN; each red WARN member is surfaced as a
           GitHub Actions `::warning::` annotation and in the runner summary. A WARN member red for more than
           14 days ESCALATES — extend scripts/check-release-publication-freshness.sh (T-3243) or add a sibling so
           the release canary fires on it. You need a durable "first seen red" record to measure 14 days; design
           it so a fresh CI checkout cannot reset the clock silently (say how you solved it, or say that you could
           not and what the limit is).
  - INFO : never blocks, never red; printed only.
  Marker form e.g. `# guard-layer: source warn  # <reason>` / `# guard-layer: source info  # <reason>`. Keep
  accepting the T-3258 `advisory` word only if needed for compatibility — map it to WARN and say so.
  check-guard-severity-markers.sh must refuse a WARN/INFO marker with no reason. ERROR (could not run) on a WARN
  member is reported as a WARN, never silently as a pass. cargo test and tests/*fixtures*.sh are always FAIL.
  Fixtures with mutants for: WARN red does not fail either gate but IS annotated; FAIL red fails both; missing
  reason refused; INFO never red; escalation fires past 14 days and not before.

APPROVED MARKINGS (apply exactly these, with the reasons from docs/reports/T-3258-guard-classification-draft.md):
  INFO: invocation-usage
  WARN: voi-prompt, check-go-propagation, check-human-ac-escalation, check-human-ac-steps-heading,
        check-handover-staleness, check-pickup-deferred-freshness, check-stranded-finalized-tasks,
        check-task-id-collisions, check-arc-slice-drift, check-installed-binary-drift, check-receiver-ack-lag,
        check-audit-warning-acknowledgement, check-budget-ladder-drift, check-episodic-parse,
        check-vendor-divergence, fabric-workflow-link
  FAIL (explicitly ruled): check-arc-claim-drift
  EVERYTHING ELSE stays FAIL by default. Part 3 of the draft (the 41 BLOCKING rows) is STILL BEING DECIDED by the
  operator — do NOT mark any of them WARN/INFO and do not edit the draft's rulings section.

ROOT-CAUSE FIXES (in addition, not instead): make check-task-id-collisions work on a tag checkout (e.g. fall back
to origin/main or fetch it; the release job's checkout may need the branch) and make check-receiver-ack-lag's CI
skip key on "no reachable hub" rather than "no binary". Follow the T-3234 rule: skip only when the prerequisite is
absent AND CI is set.

PROOF BEFORE YOU STOP: simulate the release job's conditions as closely as you can (tag checkout without a local
main, a built termlink binary present, CI=true) and report what the release gate returns. State plainly what you
could and could not simulate.
Before any commit after a refused finalize: git status --porcelain. Never self-grant FW_SWITCH_FOCUS.

### Your handback

Write it to EXACTLY this path, in markdown, following the Handback section of
the mandate above:

    /opt/termlink/.context/runs/T-3211-R9-handback.md

It is the only thing the next round receives. A claim in it that is not
traceable to a recorded check or a verb-gated state change counts as an open
task, not a closed one.

### Previous round's handback (round 8)

This is the state you inherit. Do not redo its completed work; do pick up
its unfinished Q1/Q2 items and its unresolved Sovereign questions.

```markdown
# T-3211 — procAsFit round 8 of 9 — handback

**Status: COMPLETE.** I stopped on **stop condition 1**. Route A and Route B are both done. Every agent-owned Q1/Q2 item left in arc-009 and in the SQ-4 pool is either closed or gated on a human ruling, a human-owned design, or live fleet infra (table below). Budget at stop: **≈395K of 800K (~49%)**, under `TOKEN_WARN` (600K). I read it from my own transcript on stdin (`6b1a2c12-…jsonl`; the recent entries are my turns).

**Result:** Route A cleared check-go-propagation from 11 firing inceptions to 1, and that 1 is the operator's. Route B shipped as T-3258. I filed 15 tasks (T-3244–T-3258), all scored before starting, and closed 7 of them by verb: **T-3258, T-3248, T-3254, T-3256, T-3244, T-3257, T-3249**. That is **17 commits** on `main` since `b023a6545`; local `main` is **19 ahead of origin**. **Nothing pushed, nothing tagged, no crontab installed.**

## ⚠ Read first
1. **Predicted Doc Lint after the push: red only on `check-go-propagation`, and only for T-3012**, a human sovereign-question session (closure request below). **voi-prompt now PASSES.** Another session recorded a T-3200 `waive` in `.context/checks/voi-decisions.yaml` at 20:09:23Z; the entry's reason is "Operator 2026-09-29 … Operator delegated recording this reply". **That was not me.** The file is **uncommitted** in the working tree and I did not touch it (see item 5). If it should ship, the orchestrator must commit it. Otherwise voi-prompt goes red again in CI.
2. **Full guard layer, `--gate release`, on this host** (`/tmp/r8-guard.jsonl`, 174 members): 3 FAIL, the other 171 PASS, including the new members.
   - `check-absence-assertion`: **my own** vacuous verification leg on T-3258. **Fixed**, now rc 0.
   - `check-go-propagation`: T-3012.
   - `check-receiver-ack-lag`: live-host state, now a real signal (T-3256 below); it SKIPs in CI.
3. **Nothing is classified advisory.** The mechanism is inert until the operator approves `docs/reports/T-3258-guard-classification-draft.md`.
4. **Two process slips on T-3254, both corrected, neither a bypass.**
   - (a) The arc-build **Evolution gate refused** my finalize, correctly, but my chained commit still ran: `105e46093` is labelled "finalize" and carries only a timestamp bump.
   - (b) The next finalize commit `890c2ad2a` captured **only the rename** (the R7 F28 slip again: my porcelain-parsing `git add` matched nothing). `223d14308` fixed it.
   - HEAD is correct for every close, and the task-finalization canary is rc 0. **Robust pattern, used cleanly 4/4 afterwards:** after `fw task update … --status work-completed` returns rc 0, run `git add .tasks/completed/<file> .context/episodic/T-XXXX.yaml` with explicit paths. The finalize's own `git mv` already staged the removal.
5. **Guard-run residue (R7 F29) was handled selectively.** My run leaked the fake T-8/T-9/T-10 rows into `voi-waiver-ledger`; that diff was exactly those 3 lines, so I restored the file. I did **not** restore `voi-decisions.yaml`, because it now holds the operator-delegated decision from item 1. Its `runs` counter carries my run's increments.

## Baseline at start
HEAD `b023a6545`. go-propagation: 11 firing. Budget ~165K (~21%).

## Selection / work log

**Route A (operator-directed, first).** Objective: CI health. Arc: arc-009 (value-review GO propagation). Commit `ee485ccf1`. **11 firing → 1.**
- I read each inception's Recommendation, then searched task bodies, commits and episodics. Batch 1 was researched by one Explore sub-agent; batches 2–3 I did directly (see Gates).
- **Linked existing follow-ups, both directions:**
  - T-2971↔T-2973, T-2974 (the GO approved running the review only; T-2973:46 cites it)
  - T-2995↔T-1415 (step 3's event.broadcast residue is T-1415's scope)
  - T-3048↔T-3100
  - T-3055↔T-3056, T-3057, T-3060
- **Filed the approved slices that were never filed**, with a backward link via `create-task --related`:
  - T-2989 → T-3244..47
  - T-2995 → T-3248, T-3249 (its step 4, orchestrator.route, is human → SQ)
  - T-3001 → T-3250..53 (T-3250 is a design task, owner human; the rest are ordered behind it)
  - T-3004 → T-3254
  - T-3005 → T-3255
  - T-3007 → T-3256
  - T-3011 → T-3257
- The forward link needed a frontmatter edit, following the T-3038 precedent: **no update verb exists for `related_tasks`**.
- All 14 scored (`fw bvp estimate` + `estimator.py cost-one`). Cost was only measurable once each body named real files, so I added file-citing Context to 10 of them. Result: 12 hv-lc, and T-3249/T-3250 hv-hc.
- **Coming soon:** 3 GO inceptions in their grace period will start firing: T-3075, T-3076 (decided 09-25) and T-3166 (09-26).

**Route B: T-3258** (filed; hv-hc 69/4.4; operator-directed). Commits `bfa433b81` + `9a94b17bc`. **Closed**, P-011 6/6.
- `run-guard-layer.sh` parses `# guard-layer: source advisory [args]  # <reason>`. The default is BLOCKING; `cargo test` is always BLOCKING.
- Under `--gate release`, only BLOCKING members gate. Advisory reds are printed in their own section, with their reason, and counted: `--json` carries `gate`, `class`, `advisory_fired` and `advisory_errored`.
- The default gate `all` is today's roll-up (runner fixtures 57/57). An unknown gate exits rc 2.
- A reasonless advisory marker runs as BLOCKING and prints MALFORMED.
- New member `check-guard-severity-markers.sh` fires on NO-REASON and MISPLACED markers.
- `release.yml` test job now runs `--gate release`; `doc-lint.yml` is untouched. CLAUDE.md documents it (above Core Principle).
- Fixtures `tests/guard-layer-severity-fixtures.sh`: 20/20, **5 mutants killed**.
- **Draft classification:** 59 static members, proposed 41 BLOCKING / 12 ADVISORY / 6 DECIDE. Risk cases are listed up top: framework-tracking-drift (looks like bookkeeping, but it catches clean-clone breakage), **voi-prompt's header saying it "never blocks — it only reports" (voi-prompt.sh:287,314) while it exits 1**, go-propagation, arc-claim-drift, and vendor-divergence.

**Then the SQ-4/arc-009 pool, in cost order. Each unit was selected and scored before it started.**

| task | quad | outcome | evidence | commits |
|---|---|---|---|---|
| T-3248 | Q1 57/2.3 | **closed**. Removed the orphan constants `EVENT_STATE_CHANGE` and `EVENT_ERROR` (T-2995 step 1) | zero refs (grep); cargo build/test -p termlink-protocol; error-code checks; P-011 5/5 | `5a9cb5a89` `359b2160c` |
| T-3254 | Q1 57/3.2 | **closed**. The snapshot pages FORWARD to the true chat-arc tail when `latest_offset` is absent and never uses receipt up_to (T-3004 GO) | new fixture 4/4 → 154 in-window posts; **the pre-fix derivation as a mutant reads 0 (the T-3004 reproduce)**; P-011 3/3 | `e7e55781a` `105e46093`(mislabelled) `890c2ad2a` `223d14308` |
| T-3256 | Q1 57/2.0 | **closed**. check-receiver-ack-lag is scoped to ack-contract topics (dm:* + `ACK_LAG_INCLUDE_TOPICS`); broadcast rails are excluded and counted; unreadable list → rc 2; zero topics → "nothing to measure" (T-3007 GO) | fixtures 7/7, mutant killed; self-test PASS; live: 19 dm scanned / 83 excluded, **still rc 1 on real DM never-ackers**; P-011 3/3 | `efb2ae36f` `0d21b605c` |
| T-3244 | Q1 57/2.3 | **closed**. **CLAUDE.md `@imports` are INLINED at launch.** Paired `claude -p` in a scratch dir: **93,346 vs 32,683 input tokens; the 60,663 delta is the whole 137 KB file, never used** | `docs/reports/T-3244-claudemd-import-loading.md`; repo CLAUDE.md untouched; P-011 3/3 | `027144729` `3c60bd4dc` |
| T-3257 | Q1 57/3.2 | **closed, NO BUILD**. On an isolated hub, create-on-existing costs about a read (13.5–15.5 ms vs 13.0–13.5 ms; a post is 30.7 ms). C-34's 0.98 ratio is the ensure-topic idiom | `docs/reports/T-3257-create-on-existing-cost.md`; hub stopped, temp dir removed; P-011 3/3 | `3322cfebc` `f48143376` |
| T-3249 | Q2 60/4.4 | **closed**. `dialog.presence` gets its first client surface: CLI `channel dialog-presence` + MCP `termlink_dialog_presence` (T-2995 step 2) | renderer unit test; new no-hub parity case (census 34 asserted, 0 unexamined); desc budget, unbounded-rpc, alloc-sink, silent-exit all rc 0; **live proof on an isolated hub** (presence returned, unknown id stated); P-011 6/6 | `f4419df0b` `377509c2e` |

### What remains in Q1/Q2, and why it was not done
| task | why |
|---|---|
| T-3245, T-3246 (Q1) | **SQ-17 below.** T-3244 proved `@import` saves nothing. The only split that cuts preload makes the guard and skills docs Read-on-demand, a trade-off the T-2989 GO did not weigh |
| T-3247 (Q1) | blocked on T-3245/46 |
| T-3250 (Q2, owner human) | the design question T-3001 left open deliberately |
| T-3251, T-3252, T-3253 (Q1) | the T-3001 GO orders them behind T-3250 ("do not start (1) before (2) is decided") |
| T-3255 (Q1) | **gated.** `hub.version` returns only `hub_version`/`protocol_version` (router.rs:815), with no build sha. The floors need a sha field in hub.version plus a fleet redeploy (operator/shared infra), or a session on .121 (ring20 scope). Not filed |
| R7's gated pool | unchanged: T-3214 (SQ-8), T-3103, T-2978, T-3010, the R6 closure requests (T-3132/T-2958/T-3130/T-3177), T-2573/T-2606/T-3091 (SQ-11/12/13), T-2886/T-2911/T-3227, T-3089/T-3093 |
| other hv-lc/hv-hc items | T-2203, T-2550, T-2858, T-3178, T-2576/7, T-3117, T-2938/9 and most hv-hc are **owner: human**, outside the SQ-4 ruling |

## Closure requests (SQ-3)
1. **T-3012** (GO 2026-09-21, "Sovereign-question review session (12 questions + bypass-sample audit)", owner human). It is the **only** remaining go-propagation firing. Its body is an empty template; the GO approved "one batched session", which is the operator's own work. No task implements it (search: `S-30`, "sovereign-question review", `C-37`, and `bypass-sample` match nothing but T-1986, which is unrelated). Options: file the session as a human task and link it, or acknowledge it in `.context/checks/go-propagation-allowlist` as lapsed. **I did not allowlist it.**
2. **For awareness, not closure:** T-3005 and T-3011 were GO'd via Watchtower within 2 minutes of each other with **empty investigation bodies**. The GOs approved the fix path from the value-review row. I filed and executed per the GO (T-3257 measured and concluded no-build), but those GOs were not evidence-backed at decision time.
3. R6's five (T-3132, T-3128, T-2958, T-3130, T-3177) are **still open**; untouched.

## Sovereign questions (priority order)
1. **SQ-18 (new): approve or amend the guard classification draft** (`docs/reports/T-3258-guard-classification-draft.md`). It decides the moment the release gate diverges from push CI. voi-prompt needs a specific ruling: ADVISORY, or change its exit contract. Its header and its behaviour contradict each other.
2. **SQ-14 (carried, now simpler):** after this push, Doc Lint is predicted red **only** on go-propagation/T-3012. If "CI green" is required for the v0.12.1 tag, it now waits only on Closure request 1, plus committing the voi decision (⚠1).
3. **SQ-17 (new): T-2989's split.** `@import` is inlined (measured), so cutting CLAUDE.md preload means moving the guard/canary docs and the skills table to files agents only Read on demand. Accept that trade (T-3245/T-3246 go ahead with pointer text saying when to open each doc), or keep them preloaded and drop the <20k target.
4. **SQ-19 (new): DM never-ackers.** After T-3256, check-receiver-ack-lag fires on this host only for ack-contract topics: NEVER-ACKED DM peers, several under `d1993c2c3ec44c94` (the shared dev-host identity, T-3004 F4). Should those peers ack DMs (a comms-policy fix), or should dm topics with bot senders go to `ACK_LAG_INCLUDE_TOPICS`-style exclusion? I left it red; the red is real.
5. **SQ-15/SQ-16 (R7, carried):** a lint for the `source` marker's hermeticity claim; filing the F-ORCH namespace collision upstream.
6. **SQ-9 (carried):** Q2 tag held by the orchestrator; install `release-publication-canary.crontab`; `gh` auth for root.
7. **Carried unchanged:** SQ-1/2, SQ-6, SQ-7, SQ-8, SQ-10, SQ-11/12/13, T-2532, T-2669, T-2385 `[REVIEW]`, T-3006 `decide no-go`, the human ACs on T-2644/T-3139, and R6's self-granted bypass entry.

## Findings for the operator
- **F30: no verb writes `related_tasks` after creation.** `create-task --related` covers the new side only, so every GO propagation needs a hand edit of the inception's frontmatter. That is the mechanism behind C-35. The vendored decide path writes nothing (T-3039 already filed upstream).
- **F31: the "canonical" `agent-chat-arc-recent.sh::derive_tail_offset` has the T-3004 defect too**: it trusts a receipt beyond the tail and does not page. The snapshot's own comment points at it as canonical, so the two now diverge. Recorded in T-3254's Evolution section; **not filed**.
- **F32: `find_termlink_bin()` prefers `target/release` over `target/debug`.** A local parity run for a new verb silently uses a stale release binary and fails "unrecognized subcommand". CI builds debug only, so it is unaffected. Locally, set `TERMLINK_BIN=target/debug/termlink`.
- **F33: dialog presence is keyed on the VERIFIED sender identity.** A `--sender-id` override adds no entry. That is correct (T-1427), but on shared-keypair hosts "agent" means host (T-2838).
- **F34: the Evolution gate and the RCA gate hold, but chaining `&& commit` after a refused finalize still commits.** That is how `105e46093` happened. Check the finalize rc before committing.

## Gates that refused, and what I did
1. **Agent-dispatch limit** (T-533), on sub-agents #3 and #4 (the counter seems to carry across rounds). I did **not** run `fw dispatch approve`; I did those two batches directly.
2. **G-020** (×3), on T-3256/T-3249 (reads and edits before real ACs) and on a shell write to the task file. Each time I wrote the ACs with the Edit tool first.
3. **P-002 active-task** (×3): focus is cleared after each finalize. I refocused with the bare `fw context focus` / `fw work-on`. **No `FW_SWITCH_FOCUS`.**
4. **Arc-build Evolution gate** on T-3254's finalize: correct. I added a substantive entry, and wrote Evolution entries for every later arc-tagged close.
5. **Bypass log: no entries in R8** (last entry 2026-09-29T16:27:11Z, R6). No `--force`, no skip flags.

## Cost-vs-estimate
- Route A was 14 filings, not 1: the GO backlog was mostly *unfiled work* (7 of 11), not missing links. A GO-propagation check that fires 11 times implies a queue of builds, not a queue of edits.
- The estimator could not cost 10 of the 14 new tasks until their bodies named files. Scoring a freshly filed task needs a file-citing Context first.
- The four 57/≤3.2 Q1 closes took from minutes (T-3248, T-3257) to about an hour (T-3254 with its fixture and mutant). The 57-tie still gives no ordering signal.
- T-3244 cost one paired `claude -p` run (≈126K tokens billed in the child sessions) and settled a gate the GO called blocking. Cheap for the certainty it bought.
- The full guard layer took about 50 min wall on a loaded host (cargo builds ran concurrently), and I polled it at near-zero context cost.

## Checks recorded
| # | check | result |
|---|---|---|
| 1 | own transcript + budget (stdin form) | 6b1a2c12; 165K → 270K → 308K → 342K → 387K → ~395K |
| 2 | check-go-propagation before / after route A | 11 firing / 1 (T-3012) |
| 3 | task-id collisions after filing | rc 0 |
| 4 | guard-layer-severity-fixtures / runner fixtures | 20/0 (5 mutants killed) / 57/0 |
| 5 | check-guard-severity-markers on tree | clean, 93 marked, 0 advisory |
| 6 | full layer `--gate release` (`/tmp/r8-guard.jsonl`) | 174 members; FAIL absence-assertion (mine, fixed), go-propagation, receiver-ack-lag |
| 7 | T-3248: grep, cargo build, cargo test protocol, error-code checks | all rc 0 |
| 8 | T-3254: tail fixtures / adoption fixtures / mutant | 4/0 / ALL PASS / reads 0 |
| 9 | T-3256: scope fixtures / self-test / live | 7/0 / PASS / rc 1 (19 dm, 83 excluded) |
| 10 | T-3244: paired `claude -p` usage | 93,346 vs 32,683 |
| 11 | T-3257: isolated-hub bench | info 13.0/13.5, create 15.5/13.5, post 30.7 ms; count 60 |
| 12 | T-3249: unit, parity (fresh bin), census, desc budget, unbounded-rpc, live isolated hub | all pass; presence returned |
| 13 | P-011 at each close | T-3258 6/6, T-3248 5/5, T-3254 3/3, T-3256 3/3, T-3244 3/3, T-3257 3/3, T-3249 6/6 |
| 14 | HEAD status of the 7 closes; task-finalization canary | 7/7 work-completed; rc 0 |
| 15 | check-absence-assertion after fix | rc 0 |
| 16 | bypass log tail | last 16:27:11Z (R6); none in R8 |
| 17 | `git rev-list --count origin/main..main` | 19 (17 mine) |
| 18 | final porcelain | only pre-existing modifications + the operator-delegated voi-decisions.yaml; waiver-ledger residue restored |
```
