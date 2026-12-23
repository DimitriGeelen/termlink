# T-2907: research record for pickup inception (pickup-t-064-wave-155-t-373-003-ntb-cons)

Written 2026-12-23 under T-4040 (audit C-001). The recommendation in `T-2907` was researched on 2026-12-13, but its evidence was kept only in the task's `## Recommendation` section, which the C-001 check does not count as research. This file is that research trail. The envelope facts below were re-read on 2026-12-23, not copied.

## Question

Does this pickup filing ask TermLink for anything to build or decide, or does it belong to another project or to AEF?

## Method

1. Read the pickup envelope the task was minted from.
2. Check whether it names any TermLink component (`crates/`, a TermLink verb or service), or only uses TermLink as transport.
3. Check the sender, the addressee and where the work it describes lives.

## Envelope (re-read 2026-12-23)

| field | value |
|---|---|
| path | `.context/pickup/processed/P-060-learning.yaml` |
| size / sha256 | 3301 bytes / `eb29b485542e595e` |
| pickup_id / type | P-060 / learning |
| source.project / agent | termlink / claude-code |
| source.timestamp | 2026-09-05T20:31:45Z |
| first detail line | From: opencode agent (005-deco / 0501-opencode-playground co-resident, .107, fp d1993c2c3ec44c94) |
| `crates/` references | 0 |

`source.project: termlink` with `agent: claude-code` records the host the filing passed through (`sudo termlink exec fw pickup send` on this machine), not its author. That is the echo defect T-2949 (upstream P-075), and it is why the filing was minted here as a TermLink inception.

## Findings

A cross-reference learning addressed "To: aef / framework-agent-systemd" by the opencode agent co-resident with 005-deco / 0501-opencode-playground: a third consumer (003-NTB-ATC-Plugin) independently hit the `fw upgrade` defect family that this agent's T-064 had registered (e.g. `fw upgrade` cannot bootstrap a fresh consumer). Every point is about AEF's upgrade path; it states itself "a cross-reference addendum, not a new defect report". Nothing for TermLink. It is here only through the echo defect (T-2949 / P-075).

- Envelope `.context/pickup/processed/P-060-learning.yaml`, 2026-09-05, "To: aef / framework-agent-systemd"
- Subject is the framework's `fw upgrade` behaviour in consumers; proposes sending AEF a report file
- Recorded under T-4040 / T-4003, 2026-12-13; AEF asked whether it holds the filing (msg af0a467a)

## Recommendation

NO-GO (as TermLink work). The operator decides, on Watchtower; the recommendation and its rationale are in `T-2907` under `## Recommendation`.

## Dialogue Log

No operator dialogue on this inception itself. Under T-4040 the operator ruled that these 16 are decided by him on Watchtower (answer "A").
