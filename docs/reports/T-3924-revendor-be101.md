# T-3924 — Re-vendor the framework be.99 → be.101: pre-flight

Operator ruling 2026-12-07: "D, then A" (recorded in the task's Decisions).

## What moves

| | |
|---|---|
| From | v1.8.16-be.99, commit 2e79ffc60 (vendored `VERSION` 1.8.15+3685.g2e79ffc60; our T-3911) |
| To | v1.8.16-be.101, commit b7092968e (AEF msgs 30c5283a, b474839c) |
| Size | 101 upstream commits (runme dry run) |
| How | runme action 11a, retargeted (tag, marker, task, merge set), as for T-3911 |

## What it brings

1. AEF T-5592: the Tier 0 gate refuses, under agent control, commands that bring an outside pull
   request's code onto the host (fetching or checking out PR refs, `gh pr checkout`, `gh run download`,
   PR patch/archive downloads, `git fetch/pull <URL>`, `git remote add/set-url`). Reading a PR as text
   and push/pull/fetch of our own remotes still pass. T-5605 (be.101): a push-URL-only change
   (`git remote set-url --push`) passes.
2. AEF T-5599: `git credential` / credential-store commands are gated.
3. AEF T-5604: `lib/upgrade.sh` run without `bin/fw` refuses with the real cause.
4. AEF T-5590: `fw sidecar send` asks a remote hub for a proven reader.

Something to watch after it lands: this session used `git ls-remote <URL>` and `curl` of raw files
from the public mirror for this pre-flight. `ls-remote` reads refs only; whether T-5592 gates it is
checked after the upgrade and reported to AEF.

## Preserved files (`.fwvendor-preserve.yaml`, 12)

Base and theirs were fetched from the public mirror at the two tags and compared by sha256.

| File | Upstream be.99 → be.101 | Action |
|---|---|---|
| `agents/context/check-active-task.sh` | unchanged | kept by the upgrade |
| `agents/context/lib/safe-commands.sh` | unchanged | installed merge restated |
| `agents/handover/handover.sh` | unchanged | installed merge restated |
| `agents/termlink/bvp-estimator/estimator.py` | unchanged | installed merge restated |
| `lib/bvp.sh` | unchanged | installed merge restated |
| `lib/sidecar/inject.py` | unchanged | installed merge restated |
| `lib/sidecar_cli.py` | **changed** (18 changed lines) | 3-way merged, clean |
| `web/blueprints/discovery.py` | unchanged | kept by the upgrade |
| `web/blueprints/__init__.py` | unchanged | kept by the upgrade |
| `web/blueprints/triage.py`, `web/templates/triage.html`, `web/test_triage.py` | not in upstream at either tag (local files) | kept by the upgrade |

### `lib/sidecar_cli.py`

`git merge-file` (ours = vendored, base = be.99 blob 85ce8e66, theirs = be.101 blob 79300235): no
conflicts. The merged file differs from be.101 by exactly our local lines, the T-3533 doorbell
warning (three lines), and compiles. The local delta before and after the merge is identical.

Merges and manifest: `.context/vendor-merges/T-3924` (six files; runme installs a merge only when
ours and theirs are exactly the copies it was made from).

## Guards (unchanged from T-3911)

runme refuses unless `check-vendor-divergence.sh` is clean (it is: 17 commits touch vendored code,
all registered), the vendored commit is an ancestor of the tag, and the framework paths have no
uncommitted changes. Dry-run first; a failure before the commit rolls back every changed path; the
part of CLAUDE.md above `## Core Principle` must stay byte-identical; a new `fw doctor` FAIL fails
the action. The marker is `T-5592` in `agents/context/check-tier0.sh` (absent at be.99, not a
merged file). It is present from be.100 on; the tag commit is what pins be.101.

## Rollback

Before the commit: automatic. After it: `git revert` of the one commit `T-3924: fw upgrade -> v1.8.16-be.101 …`,
then restart Watchtower.

## After it lands

1. `VERSION` names b7092968e; runme log rc=0.
2. Fixtures for the kept divergences; `fw doctor` no new FAIL.
3. T-3914 follows (operator: "then A"): the `/resume` commit-pending steps, checked against the
   be.101 text of `.claude/commands/resume.md`.
4. Report to AEF: doctor, our tests, anything T-5592 refused.
