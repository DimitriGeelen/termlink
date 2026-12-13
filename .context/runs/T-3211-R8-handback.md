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
