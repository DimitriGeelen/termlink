# T-3476 — Deterministic task-assignment sidecar (inception research)

**Status:** researched 2026-12-26 (§2c answers IW-1..5). Recommendation on the task.
**Origin:** operator, 2026-10-19, after the T-3469 IW-3 external review: "task assignment is
a purely deterministic process in essence: a routine, called from the main agent or the
framework, that checks what is there and assigns tasks according to availability, and can
have a queue for requests."

## 1. The idea in one paragraph

Two jobs that agents do by hand today are mechanical: (a) handing out task IDs, and
(b) deciding which free worker gets which unit of work. Neither needs judgement, so neither
should need an LLM. A small always-on process (a sidecar) does both. Agents and the
framework *ask* it ("I need a task ID", "assign me work", "here is work to hand out"); it
answers from what it can see (free workers, open units, claims), in order, from a queue.

## 2. What exists today (measured 2026-10-19)

1. **Task-ID allocation** is per checkout: `create-task.sh` takes a lock, reads the highest
   ID in its own `.tasks/` and adds one (`.agentic-framework/agents/task-create/create-task.sh`
   lines 15-24, 238-311; G-052, T-1279/T-1424). Safe inside one checkout; blind across
   branches, worktrees and clones. T-2800 (2026-08-20) measured 12 colliding IDs across 3
   branches and built only the detector; the allocation fix was filed upstream
   (PD-120, `framework:pickup` offsets 15-16) and has not landed in the vendored copy.
2. **Availability** exists on the hub: `agent find-idle` = live agents on `agent-presence`
   minus those holding a claim (T-2045/T-2109), with role/capability filters and a
   `--watch --notify` event loop (T-2078/T-2079).
3. **Exclusive hand-out** exists on the hub: `channel.claim` / `renew` / `release` /
   `transfer_claim` (T-2019..T-2046).
4. **A typed assignment message** exists: `termlink.assignment.v0` and
   `termlink.result_manifest.v0` (T-2838, `crates/termlink-session/src/assignment.rs`).
5. **A working orchestrator loop** exists as a script only:
   `scripts/orchestrator-backlog-drain.sh` + `worker-backlog-drain.sh` (T-2204..T-2206):
   read agent-eligible units from `.tasks/active/`, find-idle, claim, transfer, DM. Proven
   live once in June; not scheduled; no production caller.
6. **A per-agent sidecar** exists in AEF (`fw sidecar`, arc-011): an always-on process per
   agent identity that receives consults and replies. The operator said on 2026-09-20 (AEF
   project) that functions now living as TermLink primitives could move into that sidecar
   as API services.
7. AEF's claim-based election (T-3310, `lib/aef_election.py`) states that "bidding /
   supervisor-assign are v2 options and deliberately absent".

**Not found:** the earlier discussion the operator remembers (orchestrator must assign tasks /
an assignment sidecar). Operator messages in all local Claude sessions of the last 60 days
were searched for assignment/sidecar/queue wording; the closest records are items 4-7.

So the parts exist; what is missing is the one deterministic place that composes them, owns
the queue, and hands out IDs.

**AEF answer (999 agent via sidecar, 2026-10-19, msg a2e5989e):**

1. No task, report or decision in AEF records a deterministic assignment service; if the
   discussion happened it never reached a file. Nearest: AEF
   `docs/reports/T-1061-termlink-governance-substrate.md` (TermLink as governance/dispatch
   substrate) and `docs/reports/T-3287-identity-taxonomy-circuit-model.md` §Election policy
   (~l.122, ~l.180): first-claim, bid or supervisor-assign listed as an open choice.
2. AEF today: `lib/aef_election.py` (first-to-claim; bid/supervisor-assign not built);
   `fw termlink dispatch` (the orchestrating agent picks the task and spawns a worker, max 5,
   no queue, no availability matching); `fw resolver loop` / `fw outcome` route by task type
   to a workflow and model, not to workers. Nothing assigns by worker availability and nothing
   holds a request queue.
3. Task IDs: AEF T-1279 locks allocation inside one checkout only. Cross-checkout uniqueness
   was AEF T-1107 ("globally unique IDs vs collision defense"), decided DEFER; no central
   allocator exists. (Our August pickup landed under another AEF id; they offered to trace it.)
4. AEF suggests building on T-3287's election question and T-1107's deferred ID question,
   and names AEF dispatch as a natural first client (relevant to IW-5).

5. Follow-up (msg 349ce580): our August pickup (offsets 15-16) never became an AEF task.
   It is now AEF T-4393 (inception, horizon next): decide with T-1107's options and align
   with our T-3476 so central ID allocation is designed once; it also asks why the pickup
   did not surface. We re-sent the pickup text verbatim on the conversation.

## 2b. Evidence since filing (2026-10-19/20)

1. **ID allocation is moving upstream.** Our August pickup became AEF T-4393 (inception, horizon
   next), to be decided with AEF T-1107's options and designed once together with T-3476.
2. **Perplexity (T-3477 review):** "A central ID allocator prevents ID collisions, not redundant
   work. Assignments need explicit scope, ownership and overlap checks." So allocation (IW-3) and
   assignment (IW-4) are different problems; one service may host both, but solving one does not
   solve the other.
3. **The shared dispatched-worker contract (T-3483 GO, T-3484 in progress)** already puts part
   of this in the hub: a per-dispatch record keyed by dispatch id, with attempts and nonces
   allocated by the hub, `done`/`lost` lifecycle and a CAS on every transition (AEF conditions,
   AEF T-4435). An assignment service would consume that record ("worker N is free again") and
   create dispatches; it should not invent a second state store.
4. **ring20 (orchestration, arc-009)** runs a supervisor as the single writer of commission
   records; one-shot workers have no hub access. Where assignment lives in their picture is part
   of the T-3477 question still open with them.
5. **AEF dispatch today** picks the task in the orchestrating agent and spawns up to 5 workers,
   with no queue and no availability matching (AEF answer, 2026-10-19).

Implication for sequencing: T-3476's assignment half depends on the T-3484 transition table
(the record it reads and writes); its ID half depends on AEF T-4393. Shaping can continue, but a
recommendation should wait for both, or the design will be built on a record shape that is
still being agreed.

## 2c. Evidence since then (measured 2026-12-26, operator asked to continue the research)

1. **One task-ID allocator now exists upstream** (AEF T-5217, slice 1 of inception T-5212; vendored here,
   `.agentic-framework/lib/idalloc.sh`). It hands out every task id of a repository from a counter under
   `<main worktree>/.tasks/` (`.id-highwater`, lock, `.id-ledger.jsonl` with `reserve`/`created` events,
   in use here since 2026-11-19). It reserves ranges (`first`..`last`) as well as single ids. **Scope: the
   worktrees of one repository on one host.** It does not see a separate clone.
2. **Dispatched workers will use separate clones, not worktrees.** Operator ruling 2026-10-21 (T-3469 IW-3,
   option B): each worker owns its own clone per claim under `/var/lib/termlink/work/<hub8>/<claim_id>`
   (a btrfs snapshot or `git clone`). So the August collision class (T-2800) returns the day workers create
   tasks in their clones: the T-5217 allocator in each clone counts on its own.
3. **None of it is running yet.** `/var/lib/termlink/work` does not exist on .107; the launch surface
   (T-2026) is at horizon later; container isolation (T-3477) is captured, later; the shared
   dispatched-worker contract (T-3484) is captured and has not started. No worker clone creates tasks today.
4. **A per-project singleton across hosts already exists on the hub:** the main lease (T-3654, done) is "a
   lease at the project's home hub, built on the ordinary claim primitives" (`docs/operations/main-lease.md:9`).
   It answers G-060 (no federation) for one question per project: one home hub decides, every host asks it.
5. **The other primitives are unchanged and live:** `agent find-idle` (availability), `channel.claim` /
   `renew` / `release` / `transfer_claim` (exclusive hand-out), `termlink.assignment.v0` (the message), and
   `fw termlink dispatch` in AEF (picks the task in the orchestrator, up to 5 workers, no queue).

### What the evidence says about each question

- **IW-1 (one service or two):** two concerns (Perplexity, §2b.2), but co-located: ID reservation and
  assignment both need the same single place per project, so they belong on the same home hub, as two
  separate methods with separate state.
- **IW-2 (where it runs):** the project's home hub, the same pattern as the main lease. Workers on other
  hosts ask the home hub; no federation is needed. Not an AEF sidecar (that is per agent, not per project)
  and not a new daemon (the hub already holds claims and the lease).
- **IW-3 (ID scheme):** keep AEF's allocator as the per-clone allocator, and give it a home-hub source: the
  hub hands each clone a reserved range (the ledger already records ranges), so ids stay unique across
  clones and hosts without a round-trip per id. Because the allocator is AEF's, the hook into it is an AEF
  change (G-062), to be designed with AEF T-4393 / T-5212.
- **IW-4 (policy and queue):** compose what exists: free workers from `find-idle`, units in order of
  horizon then BVP rank, exclusive hand-out by claim, the dispatch record (T-3484) as the one state store;
  the queue is a durable hub topic, visible to the operator; a request that no worker fits is refused
  with the reason, never left waiting.
- **IW-5 (callers, smallest consumer):** the first real caller is the dispatcher that creates worker
  clones (T-2026 / AEF `fw termlink dispatch`). There is no such caller today, so there is no consumer to
  build for yet.

## 2d. Team design with the AEF framework agent (2026-12-26, topic `team:task-id-allocation`, offsets 1-6)

Operator objection first: ranges for short-lived workers strand blocks when a worker crashes or is
dissolved; blocks may fit standing agents that return to the main agent for a new one. Agreed design
(proposals for both operators; decisions are theirs):

1. **Ownership:** AEF owns the allocator and its ledger (AEF T-4393, built on T-5212/T-5217); TermLink owns
   the cross-clone transport.
2. **Blocks vs single ids:** blocks only for standing agents; a short-lived worker asks for ONE id per task
   create. A stranded block is a gap, never a reuse, because a reserved block is in the append-only ledger
   before the counter moves (AEF, offset 2). Lease reclaim (option 4) is not needed.
3. **The safety rule:** a worker clone that cannot reach the authority refuses task creation; it never
   counts locally.
4. **One counter:** the home hub is a thin proxy to the main checkout's existing allocator (shape C(i)); a
   hub outage blocks only clones, never the main.
5. **Transport (TermLink):** home-hub method `task.id_allocate` (project, n, purpose). A short-lived worker
   authenticates with its live claim (claim_id and the signing holder) and gets n=1; a standing agent with
   its own member identity and may ask n>1; scope execute; refusal by default; the hub refuses if it is not
   on the main checkout's host.
6. **AEF pieces:** `fw task id allocate N --purpose P --requester <claim_id|identity> --json`; create-task and
   create-batch accept a given id; claim_id on both the reserve and the created ledger rows, so reconcile
   pairs them and a dead worker shows as a gap.
7. **Clone marker:** the dispatcher writes `.git/termlink-worker.json` {project, home_hub, claim_id,
   created_ts, main_repo_id}, resolved via `git rev-parse --git-common-dir`; present means never count
   locally; an env var may add it, never remove it. Deleting it is the accepted same-user residual (T-3581),
   made visible at reconcile.
8. **Timing:** AEF files its side as a child of T-4393 after their be.122; nothing runs until a worker-clone
   dispatcher exists (§2c.3).

## 3. Questions (mirrored as IW-1..IW-5 on the task)

1. **Scope:** one service for both ID allocation and work assignment, or two?
2. **Where it runs:** inside the hub (one per host, already where claims live), as an AEF
   sidecar API, or as its own small daemon? Hubs do not federate (G-060), so a cross-host
   fleet needs one designated assigner or a partition.
3. **ID allocation:** a hub counter per project, reserved ranges per worker, or a
   claim-scoped namespace? It must reach the AEF that other projects vendor, so this
   touches AEF upstream (G-062).
4. **Policy and queue:** FIFO plus capability/availability matching; how priority (horizon,
   BVP rank) enters; durable (survives restart) and operator-visible; refuse loudly when
   no worker fits instead of waiting silently.
5. **Callers:** the orchestrator agent, `fw task create`, Watchtower, the 055 cockpit; and
   the smallest real consumer.

## 4. Relationship to T-3469

The T-3469 reviewers made central allocation a precondition for parallel checkouts; this
task would supply it. T-3469 IW-3 stays open until this and T-3477 have shaped.

## 5. Dialogue log

1. 2026-10-19, operator: switch to English. Task assignment should be a deterministic
   routine, ideally a sidecar process with a request queue, called by the main agent or the
   framework. Also explore containers (T-3477).
2. 2026-12-26, operator, after the brief "half of it is now solved upstream": option C, continue the
   research now (not defer, not drop). Outcome recorded in §2c.
