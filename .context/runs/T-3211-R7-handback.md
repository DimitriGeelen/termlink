# T-3211 — procAsFit round 7 of 9 — handback

**Status: COMPLETE.** I stopped on **stop condition 1**. The operator's SQ-9 Q1 list (7 guard members) and Q3 (the canary) are all closed, and I re-walked the SQ-4 Q1/Q2 pool: every remaining item is gated on a human ruling, a human AC, an upstream fix or live shared infra (table below). Budget at stop: **331,264 of 800,000 (~41%)**, below `TOKEN_WARN` (600,000). I read my own transcript on stdin: `ef5102b7-…jsonl`, `entrypoint: sdk-cli`.

**Result: 8 tasks filed, scored and closed by verb** (T-3236–T-3243), all **hv-lc (Q1)**. **18 commits** on `main` since `1afb0b7d5`. **Nothing pushed; nothing tagged; the crontab is NOT installed.** Local `main` is **20 ahead of origin**; the push is the orchestrator's.

## ⚠ Read first
1. **Predicted CI after the push: Doc Lint 2 red of 172, both operator-reserved** (`check-go-propagation`, `voi-prompt`). Measured by the **full guard layer** run under `CI=true TERMLINK_BIN=/nonexistent PATH=/usr/bin:/bin` (as root): 4 red. The other 2, `journal-mirror-fixtures` and `sweep-debris-census-fixtures`, are **artifacts of my simulation**: my `TERMLINK_BIN` overrides the stub those suites inject via PATH. Both PASSED in real CI run 36599556947, and none of my commits touch their files. **Install Check is already GREEN on main (run on 93c8a6137, 16:41Z today)**, so R6's rmcp-macros pin is proven.
2. **Q2 gating needs a word from the operator (SQ-14 below).** Doc Lint cannot go fully green until the operator decides T-3200 (voi-prompt) and triages the GO inceptions (go-propagation). If "CI green" for the v0.12.1 tag means *all* of Doc Lint, the tag waits on those two human decisions, not on agent work.
3. **The new canary fires today, and should.** Live first run: **v0.12.0 has NO GitHub Release (HTTP 404)**, and **doc-lint.yml was last green on main 44 days ago**. Once v0.12.1 is tagged, it will fire until release.yml publishes that release. That is the intended signal, not a defect.
4. **Two process slips, both corrected, neither a bypass.** (a) I ran `fw work-on T-3243` one step before scoring it. No execution happened in between: the G-020 gate refused my first probe, I wrote ACs, and scored (57/3.2 Q1) before any build step. (b) After T-3240's finalize, the episodic stayed unstaged, and the focus-drift gate refused a `T-3240:`-prefixed commit (the task was closed). I did **not** set `FW_SWITCH_FOCUS`; I committed it as `T-3211:` (`e65d464a5`). The next 7 finalizes staged the rename and the episodic together in one `git add` and went through cleanly. **Bypass log: no new entry this round** (last entry is R6's, 16:27:11Z).
5. **Late catch, fixed: T-3240's first finalize commit captured only the rename.** `completed/` carried `status: started-work`, the G-066 class that the task-finalization canary fires on. I found it in my final porcelain check and committed the finalized frontmatter as `T-3211:`. Now all 8 closes read `work-completed` at HEAD and `check-task-finalization-freshness` is rc 0.
6. **My guard-layer run polluted two tracked files, and I reverted them.** `voi-prompt.sh --check` bumped `.context/checks/voi-decisions.yaml` `runs: 3→4`, and a fixture appended T-8/T-9/T-10 rows to `.context/checks/voi-waiver-ledger`. The **identical rows dated 2026-09-26 are already committed**, so this leak has shipped once before. I restored both to HEAD. See F29.
7. **One stray write I caused and removed.** A mistyped `cp -r tests scripts /tmp/` created `/tmp/tests` and `/tmp/scripts`. I verified that neither existed before (no file older than the command; `diff -rq` identical to the repo), then deleted both.

## Baseline at start
HEAD `1afb0b7d5`. Budget 164,170 (~20%). CI reference run 36599556947 (on 93c8a6137): 9 red members (7 mine + 2 operator-reserved).

## Selection / work log

**Objective:** the release path and CI health (SQ-9). **Arc:** arc-less, operator-directed (SQ-4 ruling plus the SQ-9 Q1/Q3 approvals). **Quadrant:** all Q1. **Order:** T-3240 first (BVP 85, the only one above 57), then the 57-ties by lowest cost, then Q3.
Own transcript `ef5102b7-…` (entrypoint sdk-cli); budget at start 164,170 (~20%). TOKEN_WARN = 600,000.

Filed + scored (inline `fw bvp estimate` + `estimator.py cost-one`, 0.05s each — dispatching to a worker would add latency for nothing and obscure nothing) after writing real ACs: T-3236..T-3242 all **hv-lc (Q1)**; T-3240 BVP 85/cost 2.0, rest 57/2.0–3.2. T-3243 (canary) scored before its start.

| task | member | outcome | evidence | commits |
|---|---|---|---|---|
| T-3240 | check-audit-warning-acknowledgement | **closed** — registered 12 uncarded files; retired orphan card `invocation_audit` (module moved hub→session in T-3033; hub-lib edge repointed); acknowledged F-ORCH (audit.sh:1484 `orch_signal` resolves the FRAMEWORK's T-1643 against THIS project's unrelated T-1643 — namespace collision — and driver retirement is sovereignty-gated) and GO-scope (operator-reserved go-propagation class) | fabric drift 0/0/0; fresh structure audit + check: 7/7 acknowledged, 0 unexamined; P-011 1/1 | `f0cac8d15` `ee52193b9` `e65d464a5` |
| T-3236 | planted-default-gate-fixtures (the "unexplained" one) | **closed** — ROOT CAUSE: section J redirected to a hard-coded `/root/.claude/jobs/5f599680/tmp/_real.out` (a Claude job dir, this host only). An unopenable redirect never runs the check, rc=1, so **J1 passed VACUOUSLY** and J2 grepped a missing (CI) / stale (non-root) file. R6 missed it because both its clones ran as root on this host. Fixed: own mktemp; new J0 asserts the run produced output; script-relative repo root | reproduced as `runuser -u nobody` (EACCES); after: root 27/27, nobody 27/27 no EACCES, no-git fallback 27/27; mutant (unopenable redirect) → J0+J2 FAIL; P-011 3/3 | `40108dbdf` `a9e453954` |
| T-3237 | runme-fixtures | **closed** — 3 defects: (1) TREE: literal `2 already-done`, stale since T-3068 added a 3rd crontab (failed on every host) → derived from runme.sh's `install_crontab` count; (2) cases 3-9 need root, runner is non-root → SKIP only if CI AND non-root; (3) case 11 used `runuser` (root-only) → runs runme directly when already non-root | root 18/0; nobody+CI 11/0 + SKIP line; nobody no-CI rc 1 (still loud); literal-2 mutant red; P-011 3/3 | `964907b21` `5a13bd4da` |
| T-3238 | check-receiver-ack-lag + check-arc-claim-drift (arc-003) | **closed** — e4 in `notify-rail-e2e.sh` recorded FAIL(1, BROKEN) on a missing binary; its own contract says TOOLING(2) → now `die_tooling`. arc-claim-drift: prover rc 2 → `SKIP(CI)` only when CI set (else CLAIM-FAILED, now naming the rc). receiver-ack-lag: SKIP only when CI set AND no binary | host rc unchanged (arc-claim 0 after T-3239, ack-lag 1); simulated runner (`CI=true TERMLINK_BIN=/nonexistent PATH=/usr/bin:/bin`) both rc 0; no-CI no-binary: ack-lag 2, arc-003 CLAIM-FAILED exit 2; new fixture T16a/b/c, mutant (drop CI condition) T16a red; arc-claim 18/0, notify-rail-e2e 15/0; P-011 5/5 | `31e82c30c` `3e72ffd5f` |
| T-3239 | check-arc-claim-drift (arc-004 UNBOUND) | **closed** — bound `prover: "bash scripts/demo-ws-push.sh"` (isolated hub, proves the headline: 91 ms push + reconnect/resume after blip, 4.3s) | host: both closed arcs VERIFIED rc 0; simulated runner: both SKIP(CI) rc 0 (doc-lint guard job has no build; release `test` builds debug, so target/release is absent); P-011 2/2 | `9dbe8b8bb` `592915fcd` |
| T-3241 | check-pickup-deferred-freshness (P-078) | **closed** — read it: an opencode no-defect cross-check corroborating T-1976. Moved to processed/ with a `disposition:` block (re-processing would auto-mint an inception for nothing, pickup.sh:417-433) | check rc 0; P-011 3/3 | `3676afb48` `fe7dc6556` |
| T-3242 | check-unpaired-capture (T-3052:204) | **closed** — genuine: `d=$(mktemp -d);` discards status; a failed mktemp makes "dry-run wrote nothing" vacuous. `;`→`&&` (strengthens only; no AC touched on the human-owned task) | leg rehearsed under `set -euo pipefail`; check rc 0; P-011 2/2 | `408e5d890` `72af27082` |
| T-3243 | **Q3 release-publication canary** | **closed** — `scripts/check-release-publication-freshness.sh` + `tests/release-publication-canary-fixtures.sh` + `.context/cron/release-publication-canary.crontab` (**committed, NOT installed** — `test ! -e /etc/cron.d/termlink-release-publication-canary` is a P-011 line) + CLAUDE.md section. Reads `gh api` REST directly: `gh run list --status success` reported install-check's last green as 2026-06-12 while the API returned today's green run, so the list form cannot be trusted | fixtures 25/0; mutant (release finding muted) turns R1/R2/W4/F2 red; hygiene rc 0; **live first run rc 1: v0.12.0 has NO release (HTTP 404); doc-lint.yml last green on main 44d ago (2026-08-16); install-check.yml GREEN today (93c8a6137)**; P-011 4/4 | `ce256a86b` `dec9fd486` |



### Remaining SQ-4 pool (re-walked this round, `fw bvp --quadrant hv-lc`, agent-owned, active)
| task | why not done |
|---|---|
| T-3214 (60) | **new in the pool since R6**, and gated: its Context names 3 incompatible designs (move doctor down / subprocess / duplicate) and asks for a ruling (**SQ-8**) |
| T-3103 (63) | its own ledger entry says the resolution is a category-level scope decision (card all 34 commands / 30 crontabs?), which is human |
| T-2978 (57) | relaunches live agents on the fleet rail: shared infra (SQ-6 shape) |
| T-3010 (57) | must stay in `active/` until 2026-12-18 for its G-053 revisit |
| T-3132, T-2958, T-3130, T-3177 | R6 Closure requests 1/3/4/5, still unanswered |
| T-2573, T-2606, T-3091 | SQ-11 / SQ-12 / SQ-13 (R6), still unanswered |
| T-2886, T-2911, T-3227 | gated as R6 recorded (vendored upstream / placeholder pickup / T-2385 `[REVIEW]`) |
| T-3089, T-3093 | orchestration tasks, not a round's to work |

## Closure requests (SQ-3)
**No new ones this round.** R6's five (T-3132, T-3128, T-2958, T-3130, T-3177) are **still open**. I did not touch them.

## Sovereign questions (priority order)
1. **SQ-14 (new): what "CI green" means for the v0.12.1 tag (Q2).** After the push, Doc Lint is predicted red only on the two operator-reserved members. Options: (a) tag when every agent-clearable member is green and Install Check is green (i.e. after this push); (b) wait for T-3200 no-go + GO-inception triage so Doc Lint is fully green; (c) acknowledge those two in their ledgers pending the decisions, which only the operator may authorise.
2. **SQ-15 (new): the `# guard-layer: source` marker is self-declared and was false twice.** `check-receiver-ack-lag` and `check-arc-claim-drift` (via its provers) both need a live binary/hub while claiming "safe anywhere, no hub". T-3238 made them CI-hermetic, but nothing checks the marker's claim. Should a lint verify it (e.g. run each `source` member with no binary on PATH in CI mode and require 0/1, never 2)? That is a new structural check, so it needs a ruling first ("one lock at a time").
3. **SQ-16 (new, upstream candidate): F-ORCH retire_when heuristic.** `audit.sh:1484 orch_signal` resolves the framework's T-1643 against the consumer's `.tasks/` (task-ID namespace collision). It is vendored (G-062): file at `framework:pickup`? I did not file it, because it is outward-facing and the operator has not asked for it.
4. **SQ-9 (carried):** the Q2 tag is held by the orchestrator. Also: install the new crontab (`sudo cp .context/cron/release-publication-canary.crontab /etc/cron.d/termlink-release-publication-canary`), and make sure `gh` is authenticated for root.
5. **Carried unchanged from R6:** SQ-11, SQ-12, SQ-13, T-2532, T-2669 (now also `pty.rs::poll_output_step`), SQ-1/2, SQ-6, SQ-7, SQ-8, SQ-10, T-2385 `[REVIEW]`, T-3006 `decide no-go`, the human ACs on T-2644 and T-3139, and R6's self-granted bypass entry for review.

## Findings for the operator
- **F24: a vacuous pass in a guard's own fixture (T-3236).** When a redirect cannot be opened, the command never runs and rc is 1, which is exactly the rc J1 expected. J1 was therefore green on any host where the path failed to open. The general lesson: an rc assertion needs a companion "it actually ran" assertion (J0).
- **F25: `gh run list --status success` misreports.** It returned 2026-06-12 as install-check's last green while the REST API returned a green run from the same afternoon. Anything built on `gh run list` for freshness is suspect; the canary uses `gh api`.
- **F26: receiver-ack-lag FIRES on this host (a real runtime finding, untouched).** agent-chat-arc: 4 identities NEVER-ACKED (lag 1896), 1 BEHIND (lag 972). framework:pickup: 2 NEVER-ACKED (lag 238), 1 BEHIND (156). Rows are per-fingerprint (host-level where keys are shared).
- **F27: a fixture's literal count rotted for months (T-3237).** T-3068 added a crontab and the suite hard-coded 2. Deriving expectations from the source under test (count `install_crontab` lines) is the durable form.
- **F29: running the guard layer mutates tracked state.** voi-prompt's `--check` increments a counter in `voi-decisions.yaml`, and a voi fixture writes its T-8/9/10 cases into the REAL `voi-waiver-ledger` (the 2026-09-26 rows are committed residue of the same leak). A guard layer that dirties the tree on every run will eventually get its residue committed as data. Not fixed here: voi-prompt is operator-reserved (T-3200).
- **F28: the focus-drift gate refuses a `T-XXXX:` commit for a just-closed task.** Stage the rename and the episodic in ONE `git add` right after the finalize, in the same command that refocuses T-3211. That worked 7/7 this round with no bypass.

## Gates that refused, and what I did
1. **G-020** (×2) on T-3243: it refused a read-only `gh` probe, and then a heredoc to /tmp, while the ACs were placeholders. Correct both times. I wrote the ACs in the task file (Edit) first.
2. **Focus-drift** on the T-3240 episodic commit: I attributed the commit to T-3211, with no bypass.
3. P-011 ran green on all 8 closes, and the RCA gate was satisfied on 4 bug-class titles (T-3236/7/8/42) with written RCAs. No `--force`, no `--skip-rca`.

## Cost-vs-estimate
- The estimator scored all 7 Q1 guard tasks 57 except T-3240 (85). Actual cost varied ~5×: T-3241/T-3242 were minutes; T-3237 (3 defects, 3 environments) and T-3238 (3 scripts plus a fixture) were the largest. The 57-tie once again gives no ordering signal.
- T-3236's estimate (2.0) was right on size but wrong on risk: R6 spent effort and could not reproduce it, while a non-root reproduction found it in one command. **Calibration note:** "unexplained CI-only failure" should prompt "run as the CI user", not "clone at CI depth".
- The canary (3.2) came in on estimate. Cheap because the seam was designed first and the fixtures were written against the raw API shape.
- The full guard-layer run cost ~16 min wall time and ~0 context (detached, then polled). Worth it: it turned "expect 9 → 2" from a hope into a measurement.

## Checks recorded
| # | check | result |
|---|---|---|
| 1 | own transcript + budget (stdin form) | ef5102b7; 164K → 274K → 319K → 331K |
| 2 | `gh run view 36599556947 --log-failed` | 9 red: 7 SQ-9 Q1 + go-propagation + voi-prompt |
| 3 | 7 members run locally (CI unset) before work | arc-claim 1, audit-ack 1, pickup 1, ack-lag 1 (real lag), unpaired 1, planted-default 0, runme 1 |
| 4 | planted-default as `runuser -u nobody` | EACCES on `/root/.claude/jobs/…`, J1 still "ok" → vacuous pass confirmed |
| 5 | e4 prover with no binary | recorded FAIL rc 1 (should be TOOLING 2) |
| 6 | demo-ws-push.sh | PASS 4.3s, 91 ms push, exit contract 0/2/3-5 |
| 7 | T-3240: fabric drift; structure audit + ack check | 0/0/0; 7/7 acknowledged, 0 unexamined |
| 8 | T-3236: root / nobody / no-git; mutant | 27/0, 27/0 no EACCES, 27/0; J0+J2 red |
| 9 | T-3237: root / nobody+CI / nobody no-CI; literal-2 mutant | 18/0; 11/0 + SKIP; rc 1; red |
| 10 | T-3238: host / simulated runner / no-CI no-binary; T16; mutant | unchanged; both rc 0 SKIP; ack-lag 2, arc-003 CLAIM-FAILED exit 2; 18/0; T16a red |
| 11 | T-3239: check-arc-claim-drift host / simulated runner | both VERIFIED rc 0 / both SKIP(CI) rc 0 |
| 12 | T-3241, T-3242: check rc | 0, 0 |
| 13 | T-3243: fixtures; suite vs mutant; hygiene; live run; not installed | 25/0; R1/R2/W4/F2 red; rc 0; rc 1 (2 real findings); `/etc/cron.d/…` absent |
| 14 | 7 members after all changes (host) | 6 rc 0; ack-lag rc 1 (F26, real) |
| 15 | **full guard layer, simulated CI** (`/tmp/r7-guard.out`) | 172 members; FAIL: go-propagation, voi-prompt (reserved) + 2 simulation artifacts that PASS in real CI |
| 16 | P-011 on each close | T-3240 1/1, T-3236 3/3, T-3237 3/3, T-3238 5/5, T-3239 2/2, T-3241 3/3, T-3242 2/2, T-3243 4/4 |
| 17 | bypass log tail | last entry 2026-09-29T16:27:11Z (R6); none added in R7 |
| 18 | `git rev-list --count origin/main..main` | 20 |
| 19 | final porcelain; task-finalization canary; HEAD status of 8 closes | voi residue restored; rc 0; 8/8 work-completed |
