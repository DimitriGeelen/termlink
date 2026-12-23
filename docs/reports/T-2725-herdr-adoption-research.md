# T-2725 — Herdr adoption research: what to adopt from the herdr codebase

Research record for inception T-2725 (2026-08-15). The research was done in August by five read-only workers
and a synthesis, written under `.context/upstream/`. This file was added on 2026-12-23, when the operator's
DEFER could not be committed without a `docs/reports/` artifact (C-001 / G-009). It indexes that research and
records what was built from it. It adds no new findings.

## Question

The replacement question was already settled NO: herdr's socket API cannot return exit codes or deliver
signals, both of which charter verb 4's prover `session-selftest.sh` asserts
(`.context/upstream/herdr-evaluation-synthesis-2026-08-15.md`). T-2725 asked the separate question: which
ideas, test cases and architectural patterns from herdr are worth adopting.

## Sources (all under `.context/upstream/`)

| file | content |
|---|---|
| `herdr-evaluation-recon-2026-08-15.md` | first reconnaissance |
| `herdr-evaluation-synthesis-2026-08-15.md` | the replacement question (NO) |
| `herdr-adoption-dispatch-briefs.md` | the five worker briefs |
| `herdr-adopt-1-terminal-correctness.md` | worker 1: 15 issue classes from herdr's backlog, 3 measured live defects |
| `herdr-adopt-2-agent-state.md` | worker 2: hybrid presence model |
| `herdr-adopt-3-parity.md` | worker 3: CLI / API parity |
| `herdr-adopt-4-persistence.md` | worker 4: client-server persistence |
| `herdr-adopt-5-distribution.md` | worker 5: onboarding and distribution |
| `herdr-adoption-backlog.md` | the ranked backlog of 23 items; nothing requires copying herdr code |

## Findings per question (from the task's Open Questions, all confidence 3)

1. **IW-1, terminal-correctness gaps:** worker 1 mapped 15 issue classes, 3 of them measured live defects in
   TermLink. The backlog names two of them as its demonstrated cases: PTY spawn at 0×0 (an `openpty` NULL
   `winp`) and `strip_ansi` deleting real text.
2. **IW-2, hybrid presence:** do not wire a screen-scrape heuristic into agent-presence, find-idle or peers. A
   heuristic that can lie breaks the liveness contract the T-2387 canary depends on.
3. **IW-3, parity:** herdr avoids drift because it has one implementation, not because of code generation.
   TermLink's CLI and MCP crates already share `termlink-protocol`; only the response-envelope literals are
   duplicated.
4. **IW-4, persistence:** herdr is not more robust; it is not looking rather than not failing. Two borrowable
   items (R1, R2); herdr's `--remote` was explicitly rejected.
5. **IW-5, onboarding:** several concrete items, including preflight resolving the wrong runtime_dir. Changing
   the default runtime_dir is owner-decided.

## What was built from it (checked 2026-12-23)

Backlog items 1–8 were filed and closed: T-2727 (PTY 0×0), T-2728 (`strip_ansi`), T-2729 and T-2730 (preflight
runtime_dir and its docs), T-2732 (private-mode restore on detach), T-2733 (UTF-8 cut mid-character),
T-2734 (volatile runtime_dir warning), T-2735 (inherited `TERMLINK_SESSION_ID`), T-2736 (interact timeout
names its cause). Items 9–23 have no task; they remain in `herdr-adoption-backlog.md`.

## Decision

The operator decided **DEFER** on Watchtower (2026-12-23T22:14:46Z). The open part is backlog items 9–23.

## Dialogue Log

1. 2026-12-23, T-4074 decision 2 of 28: the agent recommended A (GO, recording what was built). The operator
   chose DEFER on Watchtower.
