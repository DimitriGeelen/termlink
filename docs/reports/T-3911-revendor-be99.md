# T-3911 — Re-vendor the framework be.95 → be.99: pre-flight

Operator ruling 2026-12-05: "A, go now" (recorded in the task's Decisions).

## What moves

| | |
|---|---|
| From | v1.8.16-be.95, commit 5dd6a5f65 (vendored `VERSION` 1.8.15+3365.g5dd6a5f65; our T-3895) |
| To | v1.8.16-be.99, commit 2e79ffc60 (AEF msg 129fb321) |
| Size | 320 upstream commits |
| How | runme action 11a, retargeted (tag, marker, task, merge set), as for the ten retargets before it |

Correction: the task was filed as "be.49 → be.98". be.49 was a stale `last_vendor_event` line in
`.vendor-divergence.yaml`; the vendored copy has been at be.95 since T-3895.

## What it brings

1. AEF T-5572: every bash output-redirect form is a write. Closes the bypass confirmed on our copy
   on 2026-12-05 (`echo x >& f` and `echo x 1>&f` read as "no write").
2. AEF's share of T-3903: T-5548 (`fw sidecar send` refuses an unknown numbered id instead of
   guessing this hub), T-5544 (the unread dm rail), T-5553 (says delivered only with a proven
   reader, otherwise accepted-no-proven-reader), T-5554 (nudge on another route).
3. T-5509 (be.97): runme notices with no receiver log CONFIRM_NOT_EXPECTED.

## Preserved files (`.fwvendor-preserve.yaml`, 12)

Six did not change upstream be.95 → be.99 and are kept byte-identical by the upgrade:
`agents/context/check-active-task.sh`, `web/blueprints/discovery.py`, `web/blueprints/triage.py`,
`web/templates/triage.html`, `web/test_triage.py`, `web/blueprints/__init__.py`.

Six changed upstream and were 3-way merged (`git merge-file`; ours = vendored, base = be.95,
theirs = be.99; base and theirs fetched from the public mirror at the tags). Stored with a sha256
manifest in `.context/vendor-merges/T-3911`; runme installs a merge only when ours and theirs are
exactly the copies it was made from.

| File | Upstream change | Merge | Local lines |
|---|---|---|---|
| `agents/handover/handover.sh` | +27 | clean | unchanged (T-2882, T-3269) |
| `agents/termlink/bvp-estimator/estimator.py` | +26 | clean | unchanged (T-3189) |
| `lib/bvp.sh` | +39 | clean | unchanged (T-3184) |
| `lib/sidecar/inject.py` | +8 | clean | unchanged (T-3533, T-3536) |
| `lib/sidecar_cli.py` | +196 / −15 | clean | unchanged (T-3533) |
| `agents/context/lib/safe-commands.sh` | +34 / −3 | 3 conflicts | see below |

### `safe-commands.sh`: the one hand-resolved merge

All three conflicts are in `has_bash_write_pattern`, where our T-3178 rule 1
(`'>>?($|[^&])'`) meets upstream's T-5572 rewrite (`_fw_redirect_write_rules`). Our rule read
`>&WORD` as descriptor duplication, which is the bypass. Resolution: upstream's version in all
three hunks, plus ONE local rule kept inside `_fw_redirect_write_rules` (Rule 1b): a line that
ends in `>` counts as a write. Upstream's rules need a character after the `>`, so `cmd >` and
`cmd 2>` (a truncated line) would pass; T-3178 made that fail closed on purpose.

Verdicts compared over 46 command forms, current vendored gate vs the merged file
(`.context/working/t3911-merge/cmp.sh`):

| Form | Now | After |
|---|---|---|
| `echo x >& f` | pass | WRITE |
| `echo x 1>&f` | pass | WRITE |
| `echo x 3>&f` | pass | WRITE |
| `echo x >&"$f"` | pass | WRITE |
| `echo x >&$f` | pass | WRITE |
| the other 41 (incl. `2>&1`, `>&2`, `>&-`, `> /dev/null`, `>& /dev/null`, quoted `>`, trailing `>`) | same | same |

No form went from WRITE to pass.

## Registered divergences after AEF's T-5571 check

`.vendor-divergence.yaml` now reads 22 landed-upstream, 12 local-only, 6 filed-upstream.

1. Marked landed (AEF: landed as filed in v1.8.15-be.1/be.2): T-2687, T-3176, T-3185, T-3464, T-3472.
2. Marked local-only, declined upstream, re-applied at every re-vendor: T-3184, T-3269, T-3270.
3. Still filed, kept local: T-2882 (landed differently; local lines kept, comparison still to do),
   T-3178 (only Rule 1b left), T-3189 (AEF T-5576), T-3533 ×2 (AEF T-5573, T-5575), T-3536 (AEF T-5574).
4. Two local-only entries sat on files NOT in the preserve list: T-3316 (`agents/context/checkpoint.sh`)
   and T-3336 (`web/embeddings.py`). Both vendored copies are byte-identical to upstream be.95, so
   upstream carries them; marked landed. Every remaining kept divergence is in a preserved file.

## What `fw upgrade` rewrites, and how runme guards it

1. CLAUDE.md from `## Core Principle` down (the governance template). The part above it must stay
   byte-identical; runme compares it and fails the action otherwise (T-2015).
2. `.claude/settings.json`, `.framework.yaml`: `HOST: 0.0.0.0` is re-asserted and Watchtower restarted.
3. Refuses unless `check-vendor-divergence.sh` is clean, the vendored commit is an ancestor of the
   tag, and the framework paths have no uncommitted changes. Dry-run first; any failure before the
   commit rolls back every path the upgrade changed. A new `fw doctor` FAIL fails the action.

## Rollback

Before the commit: automatic (runme restores the changed paths). After it: the upgrade is one
commit, `T-3911: fw upgrade -> v1.8.16-be.99 …`; `git revert` of that commit restores be.95 and the
previous merges, then Watchtower is restarted.

## After it lands (task ACs)

1. `VERSION` at be.99; runme log rc=0.
2. Fixtures for every kept divergence: write-pattern (44), handover suggested-action, commit-pending,
   focus-drift exception, pickup fail-open, sidecar doorbell, bvp, estimator.
3. `has_bash_write_pattern 'echo x >& f'` → WRITE.
4. T-3903 cases: a numbered id with no peer entry is refused; a send to an inbox with no proven
   reader says accepted-no-proven-reader. Report to AEF.
