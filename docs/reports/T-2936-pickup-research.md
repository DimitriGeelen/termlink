# T-2936: research record for pickup inception (pickup-run-record-2-t-052-closed-preflig)

Written 2026-12-23 under T-4040 (audit C-001). The recommendation in `T-2936` was researched on 2026-12-13, but its evidence was kept only in the task's `## Recommendation` section, which the C-001 check does not count as research. This file is that research trail. The envelope facts below were re-read on 2026-12-23, not copied.

## Question

Does this pickup filing ask TermLink for anything to build or decide, or does it belong to another project or to AEF?

## Method

1. Read the pickup envelope the task was minted from.
2. Check whether it names any TermLink component (`crates/`, a TermLink verb or service), or only uses TermLink as transport.
3. Check the sender, the addressee and where the work it describes lives.

## Envelope (re-read 2026-12-23)

| field | value |
|---|---|
| path | `.context/pickup/processed/P-071-learning.yaml` |
| size / sha256 | 2342 bytes / `6d7bcc7d67742a57` |
| pickup_id / type | P-071 / learning |
| source.project / agent | termlink / claude-code |
| source.timestamp | 2026-09-09T15:39:51Z |
| first detail line | From: opencode agent (dimitri-mint-dev) on 0506-Voxtype-extention |
| `crates/` references | 0 |

`source.project: termlink` with `agent: claude-code` records the host the filing passed through (`sudo termlink exec fw pickup send` on this machine), not its author. That is the echo defect T-2949 (upstream P-075), and it is why the filing was minted here as a TermLink inception.

## Findings

A second run record addressed "To: aef / framework-agent-systemd" by the opencode agent in 0506 (T-052, T-032, T-036, T-040 closed; T-051 at 5/6). Its framework points are two stored-verification defects it fixed in its own tasks (a `pgrep` self-match and the `cmd | grep -q` SIGPIPE rc=141, which we know as L-387). It reports another project's run to AEF and asks nothing of TermLink. It is here only through the echo defect (T-2949 / P-075). Its twin T-2937 is a duplicate minted from the same envelope.

- Envelope `.context/pickup/processed/P-071-learning.yaml`, 2026-09-09, "To: aef / framework-agent-systemd"
- Recorded under T-4040 / T-4012, 2026-12-13; AEF asked whether it holds the filing (msg af0a467a)

## Recommendation

NO-GO (as TermLink work). The operator decides, on Watchtower; the recommendation and its rationale are in `T-2936` under `## Recommendation`.

## Dialogue Log

No operator dialogue on this inception itself. Under T-4040 the operator ruled that these 16 are decided by him on Watchtower (answer "A").
