# T-3928 — Forward-once: role mail when the project's main is unreachable

Research artifact for inception T-3928 (filed 2026-12-09 from the CR-8.9 consultation in T-3669). Written
2026-12-22 under T-3998 (audit finding C-001), from the recorded consultation, the plan and the running sidecars.

## The question, as filed

With forwarding on, role mail for a project goes to the agent the lease names as main. Two cases delay it
(T-3928 description):

1. The lease names X and **X's sidecar is down**: Y's forward is stored on the hub and waits there.
2. **X's sidecar is up but its session is not pulling**: the mail is stored at X and nobody reads it.

Neither loses or doubles mail; both delay it, and only the first is visible to the sender. The question for the
operator was which next step, and the bound.

## What the consulted projects said (consult-cr-8-9-2026-12-09, recorded in T-3669 Decisions)

| Project | Main unreachable |
|---|---|
| 832-Workflow-designer | hold and show, then hand to the non-main after a bound, marked as fallback |
| 1409-sprind | same as 832 |
| 999-Agentic-Engineering-Framework | hold and show, escalate to the operator; the non-main takes the lease explicitly, never a silent hand-over |
| proxmox-ring20-management (after the ruling) | hold and show, escalate after N minutes, **never deliver to a non-main**; held mail follows the lease when main moves (its incident G-215: two sessions of one project acting on the same request) |

All agree on hold and show. They split on "hand over to a non-main after a bound" (832, 1409) versus "the main
moves, and the mail follows it" (AEF, ring20).

## What changed after the filing: the election (CR-8.10, ruled 2026-12-10, built in T-3359)

The day after T-3928 was filed, the operator ruled CR-8.10: "if the one main agent is not available then we have an
election process to select a new main agent"; "The election doesn't need a human prompt." Plan section 14.10 states
its effect on this question directly: replace CR-8.9 (c), the hand-over of role mail at a non-main agent, by "role
mail waits for the main and follows the lease" once the election and the sender's ladder (P-19) are live.

As built (`crates/termlink-sidecar/src/election.rs`, T-3359 completed):

- The holder's sidecar renews the lease **only while the holder's session shows it can take a turn** (READY, or busy
  with activity inside one lease length). A dead, ended or stuck session renews nothing.
- So both cases above end in a lapsed lease: case 1 (sidecar down) renews nothing; case 2 (session not pulling)
  fails the readiness gate.
- A lapsed lease is taken by the next ready, eligible agent's sidecar after the quiet period and the cooldown, by a
  fixed rule computed the same way by every sidecar (pin, healthy incumbent, priority, stable id); the hub claim
  keeps it to one main.
- With no eligible agent, the sidecar raises `main-unassigned` once per vacancy (shown to the operator).
- Timings (`crates/termlink-session/src/main_lease.rs`): lease 15 min, quiet period 5 min, cooldown 10 min. So the
  bound the question asked for now exists in code: role mail waits at most about one lease plus quiet plus cooldown
  for a new main, then follows the lease.

Live 2026-12-22: both W1 sidecars report `election.on: true`; the lease (generation 6) is held by claude-termlink,
`last_step: held-by-this-agent`.

This is the AEF and ring20 answer, built: the mail is never handed to a non-main; the non-main becomes main
first, by code, with no person on the path. The 832/1409 option (hand over on a bound) is no longer needed.

## What is still open, and where it already lives

1. **Saying so to the sender while it waits.** "Show" is the half everyone agreed on. The sender's ladder (T-3358,
   P-19, started) asks "have you got my mail?" when no receipt comes; T-3930 says so when mail is handed over at a
   non-main. Both are existing tasks.
2. **No eligible agent at all.** `main-unassigned` is raised once per vacancy; whether the operator sees it in time
   is a question for the operator's view, not for forwarding.
3. **Field proof.** No lease move by election has been observed live yet with role mail waiting. That is a
   verification of T-3359 in the field (the OE principle: data from the running process), not a new design.

## Recommendation for T-3928

**NO-GO on a separate mechanism** (dissolved by CR-8.10). The case it asked about now ends in an election, and role
mail follows the lease, which is what two of the four consulted projects asked for and what plan 14.10 records as
the replacement. The remaining "show while waiting" belongs to T-3358 and T-3930. If the operator wants evidence
first, the cheapest check is to observe one real election with role mail waiting (stop the main session for longer
than lease plus quiet plus cooldown, then read both sidecars' stage chains).

## Sources

- T-3928 description; T-3669 Decisions 2026-12-09 (consultation, four answers), 2026-12-10 (field trial)
- `docs/design/interactive-agent-communication-08-plan.md` 14.9 (CR-8.9) and 14.10 (CR-8.10)
- `crates/termlink-sidecar/src/election.rs` module header; `crates/termlink-session/src/main_lease.rs` constants
- Live sidecar status, `termlink sidecar status --agent claude-termlink|claude-termlink-alt --json`, 2026-12-22
