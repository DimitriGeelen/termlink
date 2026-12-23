# T-2932: research record for pickup inception (pickup-autonomous-run-record-arc-001-t-0)

Written 2026-12-23 under T-4040 (audit C-001). The recommendation in `T-2932` was researched on 2026-12-13, but its evidence was kept only in the task's `## Recommendation` section, which the C-001 check does not count as research. This file is that research trail. The envelope facts below were re-read on 2026-12-23, not copied.

## Question

Does this pickup filing ask TermLink for anything to build or decide, or does it belong to another project or to AEF?

## Method

1. Read the pickup envelope the task was minted from.
2. Check whether it names any TermLink component (`crates/`, a TermLink verb or service), or only uses TermLink as transport.
3. Check the sender, the addressee and where the work it describes lives.

## Envelope (re-read 2026-12-23)

| field | value |
|---|---|
| path | `.context/pickup/processed/P-069-learning.yaml` |
| size / sha256 | 2443 bytes / `15de4410e6606784` |
| pickup_id / type | P-069 / learning |
| source.project / agent | termlink / claude-code |
| source.timestamp | 2026-09-08T21:45:32Z |
| first detail line | From: opencode agent (dimitri-mint-dev) on 0506-Voxtype-extention |
| `crates/` references | 0 |

`source.project: termlink` with `agent: claude-code` records the host the filing passed through (`sudo termlink exec fw pickup send` on this machine), not its author. That is the echo defect T-2949 (upstream P-075), and it is why the filing was minted here as a TermLink inception.

## Findings

Minted from the same envelope P-069 as T-2931, one minute later (2026-09-08 21:46 / 21:47). That is the non-idempotent minting recorded in T-2870 / T-2949 (filed upstream as P-075): one filing became two tasks. The substance is assessed once, on T-2931 (a 0506 run record for AEF, nothing for TermLink); this copy carries no information of its own.

- Envelope `.context/pickup/processed/P-069-learning.yaml`; T-2931 and T-2932 both name it
- Recorded under T-4040 / T-4010, 2026-12-13

## Recommendation

NO-GO (duplicate of T-2931). The operator decides, on Watchtower; the recommendation and its rationale are in `T-2932` under `## Recommendation`.

## Dialogue Log

No operator dialogue on this inception itself. Under T-4040 the operator ruled that these 16 are decided by him on Watchtower (answer "A").
