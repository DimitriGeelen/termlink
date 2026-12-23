# T-2944: research record for pickup inception (pickup-guard-gap-verb-gated-verification)

Written 2026-12-23 under T-4040 (audit C-001). The recommendation in `T-2944` was researched on 2026-12-13, but its evidence was kept only in the task's `## Recommendation` section, which the C-001 check does not count as research. This file is that research trail. The envelope facts below were re-read on 2026-12-23, not copied.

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

A guard-gap proposal addressed "To: aef / framework-agent-systemd" by the opencode agent in 0506: its fixture-guard inspects the agent's own bash calls, but the P-011 completion gate and `fw verify-queue` run STORED Verification commands without that guard, so old tasks with desktop-touching commands re-arm on every gate or queue run (the operator saw tests on his desktop). It asks AEF for a framework-level lint or gate coverage; the agent shipped a local `check-verify-scope.sh`. The gate and verify-queue are AEF's. It is the same operator-safety class as P-054, which AEF filed today as inception T-5802 (via our T-2867). It is here only through the echo defect (T-2949 / P-075). Its twin T-2945 is a duplicate.

- Envelope `.context/pickup/processed/P-072-feature-proposal.yaml`, 2026-09-09, "To: aef / framework-agent-systemd", "PROPOSALS FOR AEF"
- Related: T-2867 / P-054 (NO-GO here, forwarded; AEF T-5802)
- Recorded under T-4040 / T-4014, 2026-12-13; AEF asked whether it holds the filing (msg af0a467a)

## Recommendation

NO-GO (as TermLink work); same class as AEF T-5802. The operator decides, on Watchtower; the recommendation and its rationale are in `T-2944` under `## Recommendation`.

## Dialogue Log

No operator dialogue on this inception itself. Under T-4040 the operator ruled that these 16 are decided by him on Watchtower (answer "A").
