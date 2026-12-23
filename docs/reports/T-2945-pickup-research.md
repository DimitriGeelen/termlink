# T-2945: research record for pickup inception (pickup-guard-gap-verb-gated-verification)

Written 2026-12-23 under T-4040 (audit C-001). The recommendation in `T-2945` was researched on 2026-12-13, but its evidence was kept only in the task's `## Recommendation` section, which the C-001 check does not count as research. This file is that research trail. The envelope facts below were re-read on 2026-12-23, not copied.

## Question

Does this pickup filing ask TermLink for anything to build or decide, or does it belong to another project or to AEF?

## Method

1. Read the pickup envelope the task was minted from.
2. Check whether it names any TermLink component (`crates/`, a TermLink verb or service), or only uses TermLink as transport.
3. Check the sender, the addressee and where the work it describes lives.

## Envelope (re-read 2026-12-23)

| field | value |
|---|---|
| path | `.context/pickup/processed/P-072-feature-proposal.yaml` |
| size / sha256 | 2454 bytes / `175ccffc440c1c64` |
| pickup_id / type | P-072 / feature-proposal |
| source.project / agent | termlink / claude-code |
| source.timestamp | 2026-09-09T18:06:19Z |
| first detail line | From: opencode agent (dimitri-mint-dev) on 0506-Voxtype-extention |
| `crates/` references | 0 |

`source.project: termlink` with `agent: claude-code` records the host the filing passed through (`sudo termlink exec fw pickup send` on this machine), not its author. That is the echo defect T-2949 (upstream P-075), and it is why the filing was minted here as a TermLink inception.

## Findings

Minted from the same envelope P-072 as T-2944, one minute later (2026-09-09 18:07 / 18:08): the non-idempotent minting recorded in T-2870 / T-2949 (filed upstream as P-075). The substance is assessed once, on T-2944 (a verification-guard proposal for AEF, same class as AEF T-5802); this copy carries no information of its own.

- Envelope `.context/pickup/processed/P-072-feature-proposal.yaml`; T-2944 and T-2945 both name it
- Recorded under T-4040 / T-4015, 2026-12-13

## Recommendation

NO-GO (duplicate of T-2944). The operator decides, on Watchtower; the recommendation and its rationale are in `T-2945` under `## Recommendation`.

## Dialogue Log

No operator dialogue on this inception itself. Under T-4040 the operator ruled that these 16 are decided by him on Watchtower (answer "A").
