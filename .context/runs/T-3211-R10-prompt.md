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

## ORCHESTRATOR CONTEXT — round 10 of 10 (T-3211)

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

OPERATOR RULINGS IN FORCE: SQ-4 YES; SQ-3 SURFACE-THEN-ASK; SQ-9 approved; guard classification approved in full
(docs/reports/T-3258-guard-classification-draft.md: 35 FAIL / 23 WARN / 1 INFO — do NOT change any member's tier).
v0.12.3 is PUBLISHED (2026-09-30). NEVER tag, NEVER push — the orchestrator does both.
Operator, 2026-09-30: "please proceed". Two units, in order.

UNIT 1 — the operator's BINDING CONDITION on WARN (recorded in the draft's "Operator rulings"):
  "when warnings build up ... after the 14-day limit it becomes an action. We don't want things to go stale or
   debt to build up."
  Today scripts/check-release-publication-freshness.sh (T-3243/T-3260) refreshes the git-tracked ledger
  .context/checks/guard-warn-first-red and only REPORTS age / fires the canary. A canary line does NOT satisfy the
  condition. Build:
   (a) STALE: a WARN member red > GUARD_WARN_ESCALATE_DAYS (14) => a task is FILED (owner agent, horizon now,
       the member's current output + first-red date + the member's tier reason in Context, a real AC "member is
       green or reclassified by the operator"). One open task per member — de-duplicate against open tasks
       (active/, any status) by a stable marker, never file a second while one is open.
   (b) ACCUMULATION: more than 5 WARN members red at the same time => file ONE umbrella task naming all of them
       (same de-dup rule), immediately, regardless of age.
   (c) The canary still fires on both, so the operator sees it daily.
   (d) Filing must come from the daily host cron path (the canary), not CI. Decide and state who COMMITS the
       filed task files and the ledger (this is SQ-22). A cron job committing to git concurrently with live
       sessions is a known hazard (see the T-3231 / whole-index sweep lessons): prefer leaving them uncommitted
       but LOUD (surfaced by the canary and `fw audit`/handover) over an unattended commit — or justify otherwise.
       Record the choice in the draft's rulings section as a PROPOSAL for the operator, not a ruling.
   (e) Fixtures via the existing test seam, with mutants: 13d does not file / 15d files once / second run does not
       duplicate / 6 red members files one umbrella / 5 does not / closing the task and still red after a new
       14-day window files again (define and test that rule) / canary still fires.
   Scope fence: do not auto-FIX anything, do not change tiers, do not touch FAIL members.

UNIT 2 — T-3266: tools::tests::mcp_procfs_probe_matches_cli_semantics fails on macOS (assumes /proc). Fix it the
  platform-lock way (T-2690/T-2693/procfs_available()): the test must assert the right thing where /proc exists
  and the documented degradation where it does not — never just #[cfg]-skip it silently. Prove the non-Linux branch
  with a seam if you cannot run macOS here (say so plainly). check-platform-lock must stay clean.

Then continue down the SQ-4 pool if budget remains. Before any commit after a refused finalize: git status
--porcelain, and `git add` the completed/ file AND the episodic together. Never self-grant FW_SWITCH_FOCUS.

### Your handback

Write it to EXACTLY this path, in markdown, following the Handback section of
the mandate above:

    /opt/termlink/.context/runs/T-3211-R10-handback.md

It is the only thing the next round receives. A claim in it that is not
traceable to a recorded check or a verb-gated state change counts as an open
task, not a closed one.

### Previous round's handback (round 9)

This is the state you inherit. Do not redo its completed work; do pick up
its unfinished Q1/Q2 items and its unresolved Sovereign questions.

```markdown
# T-3211 — procAsFit round 9 of 9 — handback

**Status: COMPLETE.** I stopped on **stop condition 1**: the operator-directed work for this round is done and proven, and every Q1/Q2 item left is gated on an operator ruling (listed below). Budget at stop: **≈330K of 800K (~41%)**, under `TOKEN_WARN` (600K). I read it from my own transcript on stdin (`8ad200c4-…jsonl`; its recent entries are my turns).

**Result:** the release gate that failed v0.12.1 now **passes a CI-faithful simulation of the release job: EXIT 0, 177/177 members**. The operator-approved three-tier design shipped, with the exact markings. The two root-cause fixes shipped, plus a third bug of the same class that the simulation exposed. That is **4 tasks filed, scored before starting, and closed by verb** (T-3260, T-3261, T-3262, T-3263) in **4 commits** on `main` since `c957ab556`. Local `main` is **7 ahead of origin**. **Nothing pushed, nothing tagged, no crontab installed.**

## ⚠ Read first
1. **The release gate is proven here, not on GitHub.** The simulation reproduces the release job's conditions as closely as I could (details and limits in *Proof*). A real run on a real tag is still the orchestrator's step.
2. **One release-flake risk remains:** `check-verification-heading-shadow` (FAIL tier) took **226s against the 300s per-member timeout** in the faithful run. In the stricter run it **timed out (ERROR)**, under heavier load. See SQ-21.
3. **The tracked ledger `.context/checks/guard-warn-first-red` is committed with 1 entry**: check-receiver-ack-lag, red since 2026-09-29T22:04:59Z. That date is when the clock was **seeded**, not when the member first went red; the true first-red is earlier (R8 recorded it red). Escalation fires on 2026-10-13 unless SQ-19 is resolved.

## Selection
- **Objective:** a releasable v0.12.2 (the release gate green).
- **Arc:** guard-layer severity (T-3258's successor).
- **Priority:** operator-directed, which outranks the BVP order.
- **Order:**
  1. The two root-cause bugs first. They are small, independent, and each alone blocked the release.
  2. Then the tier design (T-3260).
  3. Then T-3263, surfaced by the proof itself. It is the same class as T-3262 and is a real way for a FAIL-tier member to hold a release.

Each unit was scored before starting (`fw bvp estimate` + `estimator.py cost-one`): all four scored D1=4 D2=0 D3=3 D4=2. Costs: T-3260 blast 7/tier 2/effort 8; T-3261 3/2/8; T-3262 1/2/8; T-3263 1/2/8.

## Work log

| task | outcome | evidence | commit |
|---|---|---|---|
| **T-3261** | **closed**. `check-task-id-collisions`: a *defaulted* base `main` falls back to `origin/main` when absent, and says so on stderr. An explicit `--base` never falls back; with neither ref present it still exits 2. Detached-HEAD lines are no longer shredded into bogus refs. `release.yml` adds an explicit `git fetch … refs/remotes/origin/main` step | Fixture 9b (4 legs); mutant = pre-fix script → 2 FAIL. Scratch repo built like actions/checkout, detached at v0.12.1: **pre-fix rc 2 "base ref not found: main" (the exact CI message), post-fix rc 0**. P-011 4/4 | `14a12f518` |
| **T-3262** | **closed**. `check-receiver-ack-lag`: under `CI`, probes `channel list` and SKIPs rc 0 when the hub is unreachable, whether or not a binary exists. Off CI, the same state is still NO VERDICT rc 2 | Fixtures C1/C2 plus mutant M2 (binary-only skip) killed. Real binaries (debug and release) with an empty runtime dir: **pre-fix rc 2, post-fix SKIP rc 0**. P-011 3/3 | `ff552ec8d` |
| **T-3260** | **closed**. The three tiers FAIL/WARN/INFO, the 14-day escalation, and the approved markings (details below) | Severity fixtures **32/32, 6 mutants killed**; runner fixtures 57/57; canary fixtures 30/30 (E1–E4 + mutant M2); marker checker: `93 marked, 16 warn, 1 info`; the `--list --json` membership matches the rulings exactly. P-011 8/8 | `796959a66` |
| **T-3263** | **closed**. `check-fleet-recipient-agreement`: the CI skip keys on an unreadable fleet map, not on "termlink absent from PATH". It is a FAIL-tier member that errored rc 2 in the stricter simulation | New fixture suite (S1–S3 + mutant M1 killed); live host non-CI unchanged (AGREE, rc 0 old and new). P-011 2/2 | `5f48acd91` |

### T-3260 design, as built
- **Marker:** `# guard-layer: source [fail|warn|info] [args]  # <reason>`. No word means FAIL.
  - **`advisory` is kept as an alias for `warn`.** Kept for compatibility: nothing in the tree uses it now, but T-3258 documented it.
  - A `warn`/`info` marker with no reason runs as **FAIL** and prints `MALFORMED`.
  - A demotion word on a `tests/*fixtures*.sh` suite is ignored (the suite stays FAIL) and reported.
  - `cargo test` is FAIL.
- **Gates:** under both `--gate all` (Doc Lint) and `--gate release`, only FAIL-tier reds set the exit code. `--gate` stays accepted so the workflow invocations did not change.
- **A red WARN member** (FAIL *or* ERROR; an ERROR is shown as `WARN … [warn: ERROR]`, never as a pass):
  - is printed in a `WARN (non-gating)` section with its reason and clock;
  - emits `::warning title=guard-layer WARN: <member>::…` (automatic under `GITHUB_ACTIONS`, or `--annotate`), written to stderr in `--json` mode;
  - is appended to `$GITHUB_STEP_SUMMARY`;
  - is counted in `--json` (`warn_fired`/`warn_errored`, with `advisory_*` kept as aliases).
- **INFO** is shown as `INFO`, its output is printed, and it is never red or annotated.
- **New flags:** `--only-class`, `--record-warn`, `--annotate`.

**How a fresh CI checkout cannot reset the 14-day clock (the requirement):**
- The clock lives in a **git-tracked** ledger, `.context/checks/guard-warn-first-red`.
- **Only a run given `--record-warn` writes it.**
  - That run adds a member the first time it is seen red, **keeps an existing date**, and drops the member the first time it is seen green.
  - The release canary does this refresh on the host, as step (c) of `check-release-publication-freshness.sh`, and then fires if any entry is older than 14 days.
- **CI never passes `--record-warn`, so CI has no write path.** A fresh checkout reads the committed dates and cannot reset them.
- A red WARN member with no entry is printed as **"clock not started"**, never silently as new.

**Limits I could not remove:**
1. The clock starts when the host first *records* a red, not when the member really went red.
2. Until someone commits the ledger, the durable copy is the host's working tree. Re-cloning the host or checking out the file before a commit resets it, and CI only sees committed dates. That is SQ-22.
3. Escalation needs the release canary's cron actually installed (SQ-9, still pending).
4. Nothing stops a human from hand-editing a date. The ledger header says not to.

These limits are documented in CLAUDE.md (*Severity tiers*, above `## Core Principle`).

**Markings applied exactly as ruled:**
- **INFO:** invocation-usage.
- **WARN (16):** voi-prompt, check-go-propagation, check-human-ac-escalation, check-human-ac-steps-heading, check-handover-staleness, check-pickup-deferred-freshness, check-stranded-finalized-tasks, check-task-id-collisions, check-arc-slice-drift, check-installed-binary-drift, check-receiver-ack-lag, check-audit-warning-acknowledgement, check-budget-ladder-drift, check-episodic-parse, check-vendor-divergence, fabric-workflow-link.
- **check-arc-claim-drift** stays FAIL (no word, which is the default).
- Every other member is FAIL. **Part 3 of the draft and its rulings section are untouched.**
- Reasons come from the draft's rows, trimmed to a line.

## Proof: the release gate under simulated release-job conditions

**Setup, CI-faithful run (the result that counts):**
- Scratch repo built the way `actions/checkout` builds one: `git init` + fetch of `refs/heads/*` → `refs/remotes/origin/*` + tags, then `checkout --detach 5f48acd91` (HEAD). **No local branch at all.** Then release.yml's new `fetch … origin/main` step, replayed.
- `target/` symlinked to the host's, so `./target/{debug,release}/termlink` exist, as after `cargo test`.
- `env -i` with a **fresh HOME**, an **empty runtime dir (no hub; `channel list` rc 1 verified)**, and a **PATH without termlink**. That matches the real run: fleet-recipient-agreement's 0.013s PASS in run 36633929858 shows termlink was not on its PATH.
- `CI=true GITHUB_ACTIONS=true GITHUB_STEP_SUMMARY=…`, then `run-guard-layer.sh --gate release`.

**Result: `guard layer: PASS — 177/177 members clean (980.7s wall)`, EXIT 0.** Tiers: 160 fail, 16 warn, 1 info.
- check-task-id-collisions: PASS, "using origin/main as base".
- check-receiver-ack-lag: PASS, "SKIP — CI is set and no reachable hub ('./target/release/termlink channel list' failed)".
- fleet-recipient-agreement: PASS, SKIP (the T-3263 path).
- arc-claim-drift: PASS, arc-003 `SKIP(CI)`.
- heading-shadow: PASS in **226s**.

The raw record is `/tmp/r9-rel2.jsonl` and `/tmp/r9-rel2.out` (scratch; not kept).

**Stricter run (first attempt): termlink also on PATH, at the T-3260 commit.** EXIT 1, with 4 FAIL-tier reds. That surfaced the proxy-skip class beyond the two known members:
1. **fleet-recipient-agreement**: ERROR. Fixed in T-3263.
2. **check-arc-claim-drift**: FAIL. The arc-003 E4 prover exits **1** when a binary exists but no identity resolves. By T-3238's own design comment, that is "a real observable answer", so I did not change it (SQ-20).
3. **check-verification-heading-shadow**: rc 124, timed out at 300s under load (SQ-21).
4. **notify-wake-supervisor-fixtures** T13 (husk heartbeat 0s): timing. It passed 14/14 in the faithful run. **This is a flake, not a regression**, but a FAIL-tier flake can hold a release.

**What I could NOT simulate:**
- GitHub's actual runner image, its PATH and its tool versions.
- The `cargo test` step itself. The real run passed it and I did not re-run it; target/ was the host's, not a fresh debug build.
- A real `v*` tag: I detached at a commit. The checks care only about "detached, no local main", but a tag ref was not literally present at HEAD.
- The runner's load and CPU. The heading-shadow timing is host-specific.
- In the faithful run no WARN member was red, so **no annotation fired there**. WARN annotation was proven separately:
  - on this host with `GITHUB_ACTIONS=true`: real red check-receiver-ack-lag, `--gate release` rc 0, `::warning::` line plus step summary written, ledger untouched without `--record-warn`;
  - by fixture.
- The live release canary ran (`--json`): rc 1, firing **only** on the known "v0.12.1 has NO GitHub Release". Its (c) refresh kept the recorded date and reported "0d, escalates after 14d".

## What remains in Q1/Q2, and why it was not done
- **SQ-20, SQ-21, SQ-22** below. Each is a design or policy call, not an agent decision.
- **Carried from R8, unchanged:**
  - T-3245/T-3246/T-3247 (SQ-17).
  - T-3250 through T-3253 (T-3250 is human-owned).
  - T-3255 (needs a sha in `hub.version` plus a fleet redeploy).
  - R7's gated pool.
  - The human-owned hv items.
- I opened **no second structural change**. T-3263 is a one-line predicate change in the same lock as T-3262.

## Sovereign questions (priority order)
1. **SQ-20 (new): arc-003's E4 prover on a runner with a binary but no identity store.** It currently exits 1 ("cannot resolve identity"). check-arc-claim-drift, explicitly ruled FAIL, then holds the release. The real release runner has no termlink on PATH, so the prover exits 2 and is skipped, and **today this is latent**. Options:
   - (a) treat an empty resolve with no identity store as tooling (exit 2, skip in CI);
   - (b) keep FAIL and require release runners never to have termlink on PATH;
   - (c) something else.

   T-3238 made (b)'s behaviour deliberate, so this is yours to decide.
2. **SQ-21 (new): heading-shadow vs the 300s per-member timeout.** It took 226s here with no other load from me, and timed out at 300s in the stricter run. A timeout is ERROR on a FAIL-tier member, which fails the release. Options:
   - (a) raise `GUARD_LAYER_TIMEOUT` in release.yml;
   - (b) optimise heading-shadow (T-3090 names it the long pole, ~29% of wall);
   - (c) accept the risk.
3. **SQ-22 (new): who commits the WARN ledger?** The host's canary cron will modify a tracked file. Uncommitted, CI sees stale dates and new reds show "clock not started". Options:
   - (a) the handover commit picks it up;
   - (b) the canary commits it;
   - (c) a manual step.
4. **SQ-19 (carried, now clocked):** check-receiver-ack-lag is WARN and red on this host (DM never-ackers). **It escalates on 2026-10-13.**
5. **SQ-9 (carried):** install `release-publication-canary.crontab`. Escalation is dead without it. Also `gh` auth for root: it worked for me interactively.
6. **Draft Part 3** (41 rows): still yours; untouched.
7. **Carried unchanged:** SQ-17, SQ-15 (hermeticity lint; see F37), SQ-16, SQ-1/2, SQ-6/7/8, SQ-10–13, and R6's self-granted bypass entry.

## Findings for the operator
- **F35: the release job had never been rehearsed before tagging.** The recipe that worked here, listed under *Proof*, is scriptable. I recommend it as a pre-tag step (e.g. `scripts/rehearse-release-gate.sh`). **I did not file it.** It would be a new structural change, and it is yours to prioritise.
- **F36: the "skip on a proxy for the prerequisite" class had three live instances**: ack-lag (T-3262), fleet-recipient (T-3263), and E4 (SQ-20). Only a run with *more* tooling present than doc-lint CI has exposes it. The T-3234 rule now reads, in every fix comment: skip on the **absent prerequisite AND CI**.
- **F37: `voi-prompt --check` increments `runs` in the tracked `.context/checks/voi-decisions.yaml` on every guard run.** That is a write from a "source" (hermetic) member: R7's SQ-15 and R8's F29. I restored my own increments 3 times (I read HEAD's content back; no reset or checkout).
- **F38: the first attempt at the tag simulation, `git branch -D main` inside a /tmp scratch clone, was refused by Tier-0 ("FORCE DELETE BRANCH").** I did not approve or bypass it. I used `init` + `fetch` instead, which is also what actions/checkout does, so the simulation got *more* faithful. The Tier-0 pattern does not distinguish a scratch clone, which is correct and conservative.

## Gates that refused, and what I did
1. **Tier-0** on `git branch -D` (scratch clone): not approved; I switched to the init+fetch construction (F38).
2. **P-002 active-task** after the T-3260 finalize cleared focus: I refocused T-3211 with `fw context focus T-3211`. **No `FW_SWITCH_FOCUS`.**
3. **No `--force`, no `--skip-*`, no `--no-verify`.** The bypass log's last entry is still 2026-09-29T16:27:11Z (R6); there are **no R9 entries**.
4. Before every commit I checked the finalize rc, then ran `git add` with explicit paths (R8 F34's pattern). Final porcelain holds only pre-existing modifications plus the untracked run files.

## Cost-vs-estimate
- All four tasks scored effort 8, yet actual cost spread roughly 10×. T-3262 and T-3263 took minutes; T-3260 took most of the round. Blast radius (7 vs 1) was the only discriminating input, and it was right in direction.
- Each full-layer simulation took ~17–20 min wall (980s and 1214s summed member time). Waiting cost almost no context: bounded foreground polls.
- The stricter simulation was not planned as a finding generator, but it produced T-3263 and SQ-20/21. A deliberately *over-provisioned* environment is a cheap way to flush out proxy-keyed skips.

## Checks recorded
| # | check | result |
|---|---|---|
| 1 | own transcript + budget (stdin form) | 8ad200c4; 165K → 300K → 321K → ~330K |
| 2 | T-3261: collision fixtures / mutant / scratch tag checkout old vs new | 43/0 / 2 FAIL on pre-fix / rc 2 → rc 0 |
| 3 | T-3262: scope fixtures / real-binary no-hub old vs new | ALL PASS (C1, C2, M2) / rc 2 → rc 0 (debug + release) |
| 4 | T-3260: severity / runner / canary fixtures | 32/0 (6 mutants) / 57/0 / 30/0 |
| 5 | marker checker; `--list --json` membership | 16 warn, 1 info; exact match to rulings |
| 6 | ledger seed (`--only-class warn --record-warn`) | 1 red: check-receiver-ack-lag |
| 7 | T-3263: fixtures / live host old vs new | ALL PASS (M1 killed) / rc 0 both |
| 8 | P-011 at each close | T-3261 4/4, T-3262 3/3, T-3260 8/8, T-3263 2/2 |
| 9 | stricter release sim (termlink on PATH) | EXIT 1: arc-claim-drift, fleet-recipient, heading-shadow (timeout), notify-wake T13 |
| 10 | **CI-faithful release sim at 5f48acd91** | **EXIT 0, 177/177 PASS** |
| 11 | live WARN annotation (host, GITHUB_ACTIONS=true, `--gate release`) | rc 0, `::warning::` + step summary, ledger untouched |
| 12 | live release canary `--json` | rc 1 on v0.12.1-unpublished only; (c) 0d, not escalated |
| 13 | bypass log tail | last 16:27:11Z (R6); none in R9 |
| 14 | `git rev-list --count origin/main..main` | 7 (4 mine) |
```
