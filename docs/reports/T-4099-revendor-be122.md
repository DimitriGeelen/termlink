# T-4099 — Re-vendor the framework be.101 → be.122: pre-flight

Operator ruling 2026-12-27, decision RV-122: "yes" (option A), recorded in the task's Decisions.

## What moves

| | |
|---|---|
| From | v1.8.16-be.101, commit b7092968e (vendored `VERSION` 1.8.15+3786.gb7092968e; our T-3924) |
| To | v1.8.16-be.122, commit 8ca6dbf37 (tag object a06b1f667; AEF msg 077164fe; matched on the public mirror with `git ls-remote`) |
| Size | 1780 upstream commits over 21 be-tags (be.102 … be.122, 2026-12-07 … 2026-12-27; runme dry run) |
| How | runme action 11a, retargeted (tag, marker, task, merge set), as for T-3924 |

be.122 is a field-test tag: AEF's master is unchanged until field reports come back.

## What it brings (AEF's list, msg 077164fe)

1. T-5951: each dispatched worker signs with its own TermLink key. For our T-4097.
2. T-5952: every registration publishes `pid=pid-<16 hex>`; `fw project id --json`. For our T-4097.
3. T-5908 (our report): verdict_ledger and human_ac_ticks agree on where a Human criterion ends.
4. T-5910 (our report): the judge cannot propose a restatement longer than the 400 characters `restatement accept` takes.
5. T-5904: review greens stand only while the reviewed change ships as reviewed at HEAD.
6. T-5892, T-5879: review records read and written exactly as committed; T-5846 `fw reviewer verdict status`.
7. T-5930: Watchtower Tier 0 approvals single-use and logged.
8. T-5958: `fw sidecar alerts --mark-seen` marks only named ids; a bare `--mark-seen` refuses afterwards.
9. T-5962, T-5968: `fw upgrade` keeps a consumer's cron schedule; `fw cron restore-defaults`; WARN when no audit is scheduled.

## Preserved files (`.fwvendor-preserve.yaml`, 12)

Base and theirs were fetched from the public mirror (raw files at the two tag commits) and compared by sha256.

| File | Upstream be.101 → be.122 | Action |
|---|---|---|
| `agents/context/check-active-task.sh` | **changed** (37 lines) | 3-way merged, clean |
| `agents/context/lib/safe-commands.sh` | **changed** (180 lines) | 3-way merged, clean |
| `agents/handover/handover.sh` | **changed** (41 lines) | 3-way merged, clean |
| `lib/sidecar/inject.py` | **changed** (45 lines) | 3-way merged, clean |
| `lib/sidecar_cli.py` | **changed** (213 lines) | 3-way merged, clean |
| `web/blueprints/__init__.py` | **changed** (3 lines) | 3-way merged, 2 conflicts resolved (below) |
| `agents/termlink/bvp-estimator/estimator.py` | unchanged | installed merge restated |
| `lib/bvp.sh` | unchanged | installed merge restated |
| `web/blueprints/discovery.py` | unchanged | kept by the upgrade |
| `web/blueprints/triage.py`, `web/templates/triage.html`, `web/test_triage.py` | not upstream at either tag (local files) | kept by the upgrade |

Merges: `git merge-file` (ours = vendored, base = be.101, theirs = be.122). For every merged file, the set of lines
where our copy differs from be.101 is identical to the set where the merge differs from be.122 (sorted-diff hash
compared), so no local line was lost and none was added. `__init__.py` is the exception by construction: upstream's
new blueprint now shares the line with ours. All `.sh` merges pass `bash -n`, all `.py` merges compile.

### `web/blueprints/__init__.py`

Both sides added one blueprint at the same two places: ours `triage_bp` (T-3649, the local /triage page), upstream
`mail_waiting_bp` (new in be.122). Resolved to keep both: the two imports one after the other, and
`embeddings_bp, mail_waiting_bp, triage_bp,` in the registration tuple. The merge differs from be.122 only by our
import line and `triage_bp` in the tuple.

Merges and manifest: `.context/vendor-merges/T-4099` (eight files; runme installs a merge only when ours and theirs
are exactly the copies it was made from). The dry run passed `aefu_check_manifest` (no "re-merge needed").

## Guards (unchanged from T-3924)

runme refuses unless `check-vendor-divergence.sh` is clean (it is: 18 commits touch vendored code since 5db3d2dbb,
all registered), the vendored commit is an ancestor of the tag, and the framework paths have no uncommitted changes.
Dry-run first; a failure before the commit rolls back every changed path; the part of CLAUDE.md above
`## Core Principle` must stay byte-identical; a new `fw doctor` FAIL fails the action. The marker is `T-5952` in
`bin/fw` (absent at be.101, present at be.122, not a merged file).

## Rollback

Before the commit: automatic. After it: `git revert` of the one commit `T-4099: fw upgrade -> v1.8.16-be.122 …`,
then restart Watchtower.

## After it lands

1. `VERSION` names 8ca6dbf37; runme log rc=0.
2. `fw doctor` no new FAIL; runme fixtures; `.vendor-divergence.yaml` `current_vendored` updated.
3. Mail: after the upgrade `fw sidecar alerts --mark-seen` needs the message ids (T-5958).
4. Field report to AEF: doctor, our tests, T-5951 (a dispatched worker's `whoami` differs from the project key),
   T-5952 (registration tag and `fw project id --json`), T-5908, T-5910.
5. Tell AEF-ontology-agent (their T-202 read-only re-run on our file map).
6. Unblocked here: T-1415, T-2815, T-2819 (T-1426 also waits on AEF T-5921).
