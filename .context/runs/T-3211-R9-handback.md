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
