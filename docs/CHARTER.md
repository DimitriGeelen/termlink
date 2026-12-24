# TermLink Charter

> The single owned statement of what TermLink is — and deliberately is not.
> README and `docs/ARCHITECTURE.md` both carry a copy of the canonical sentence
> below (markdown has no transclusion, so they are copies, not references). The
> three copies are kept in sync by a canary — `scripts/check-charter-sentence-drift.sh`
> (T-2484) fires if any diverges. Edit the sentence here (it is authoritative), then
> re-sync the two copies. Origin: T-2468 P1 / T-2470.

## Canonical purpose

**TermLink makes sure every message reaches the recipient it is meant for: it finds
that recipient, wakes it in its terminal when it must, hands the message over, and
shows where it is until an agent that can act has it, or it is loudly stuck.**

It is the base layer: it records work handed off between agents, and leaves what
work to do, and who should do it, to the framework above.

This states the product's intended contract; what is covered today and what is not
yet built is listed with each objective (`.context/project/objectives.yaml`, P-1..P-7),
so the sentence is not a claim that every gap is closed.

*(This sentence is human-blessed per the Authority Model — sovereignty over the
project's stated purpose is the human's. Agents propose; the human owns the final
wording.)*

## What TermLink is (the load-bearing nouns)

- **Durable topic records** — append-log channel topics with retention, offsets,
  acks, and replay. The hub is authoritative for coordination within its retention
  window; it is not an archival database. Delivery to an agent that can act is the
  product; everything else is built on it.
- **Hub-mediated** — hubs own their topic records and never relay topic messages
  between hubs; signed directory cards and hub-brokered direct circuits with hub
  fallback are permitted (direct circuits not yet implemented). See
  `docs/ARCHITECTURE.md`.
- **With terminal endpoints** — sessions are real PTYs: peers can stream output,
  inject keystrokes, exec, and doorbell-wake them, not just exchange text.
- **A coordination substrate** — presence, claim/lease work-stealing, DM threads,
  and push-wake exist so N agents can divide and hand off work reliably.

## Non-goals (what TermLink deliberately is NOT)

The six product non-goals adopted with the purpose (T-3612 GO, 2026-11-01; draft v0.9 §4,
`docs/reports/T-3612-round4-draft.md`). The same list is `out_of_scope` in
`.context/project/objectives.yaml`.

1. **No federation of topics.** Hubs never relay each other's messages. Hubs may exchange
   signed project directory cards (OD-11), and may broker a direct circuit between two
   agents while remaining the fallback path (Q4, OD-1). Cross-hub visibility of topic
   messages stays explicit, client-driven cross-posting (G-060); a count delta between hubs
   for a same-named topic is expected, not a bug.
   *Guarded by* `crates/termlink-hub/tests/no_federation_tripwire.rs` (T-2569, narrowed by
   T-3643 to "never relay topic messages between hubs; signed directory cards are
   permitted"). Adding an auto-relay fails the build.
2. **Not an archival database.** The hub is the authoritative record of coordination
   within a declared retention window. Long-term records belong in purpose-built stores;
   "forever" topics are an owned exception (Q3, T-3304 IW-1 B).
3. **Not a social or engagement platform.** Reactions, pins, polls and leaderboards with
   no coordination purpose are removal candidates (acted on through P-7 once Q6 is
   decided).
4. **No planning or task policy.** TermLink routes for deliverability; what work runs
   where and when, priorities and placement belong to AEF and the projects (Q2).
5. **Not a boundary between hostile tenants.** Trust is a cooperating fleet in which every
   act is still attributable and authorised (Q5).
6. **Not a governance or host-operations platform** (Q7). The machinery that builds and
   runs TermLink belongs to the development project (`project_objectives` in
   `objectives.yaml`), not to the product.

*Until 2026-12-24 this section still carried the five pre-T-3612 non-goals: T-3642
applied the sentence and §6.1–§6.3 but not §4 here. Found by the T-2470 reviewers.*

## Origin and evolution

TermLink began as a cross-terminal session-control tool (attach to and mirror a
running terminal from elsewhere) and grew into the coordination layer for
multi-agent parallel execution. The authoritative statement of the substrate
design and its invariants is
[`docs/architecture/parallel-execution-substrate.md`](architecture/parallel-execution-substrate.md).
This charter is the *purpose* layer above that *design* document: the design says
how the substrate works; the charter says what it is for and what it refuses to be.
