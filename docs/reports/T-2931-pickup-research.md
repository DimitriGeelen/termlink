# T-2931: research record for pickup inception (pickup-autonomous-run-record-arc-001-t-0)

Written 2026-12-23 under T-4040 (audit C-001). The recommendation in `T-2931` was researched on 2026-12-13, but its evidence was kept only in the task's `## Recommendation` section, which the C-001 check does not count as research. This file is that research trail. The envelope facts below were re-read on 2026-12-23, not copied.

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

A run record addressed "To: aef / framework-agent-systemd" by the opencode agent in 0506 after an autonomous mandate (its arc-001: T-029 and T-023 closed, T-051 4/6 criteria proven). Its one framework point is that BVP quadrants were uncomputable because no task carried a measured cost, so selection fell back to arc order; that is AEF's estimator (and the same gap our own arc-008 work met, T-3512 / AEF T-5779). A report of another project's run asks nothing of TermLink. It is here only through the echo defect (T-2949 / P-075). Its twin T-2932 is a duplicate minted from the same envelope.

- Envelope `.context/pickup/processed/P-069-learning.yaml`, 2026-09-08, "To: aef / framework-agent-systemd"
- Recorded under T-4040 / T-4009, 2026-12-13; AEF asked whether it holds the filing (msg af0a467a)

## Recommendation

NO-GO (as TermLink work). The operator decides, on Watchtower; the recommendation and its rationale are in `T-2931` under `## Recommendation`.

## Dialogue Log

No operator dialogue on this inception itself. Under T-4040 the operator ruled that these 16 are decided by him on Watchtower (answer "A").
