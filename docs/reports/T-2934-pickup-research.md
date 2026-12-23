# T-2934: research record for pickup inception (pickup-structural-learnings-session-2026)

Written 2026-12-23 under T-4040 (audit C-001). The recommendation in `T-2934` was researched on 2026-12-13, but its evidence was kept only in the task's `## Recommendation` section, which the C-001 check does not count as research. This file is that research trail. The envelope facts below were re-read on 2026-12-23, not copied.

## Question

Does this pickup filing ask TermLink for anything to build or decide, or does it belong to another project or to AEF?

## Method

1. Read the pickup envelope the task was minted from.
2. Check whether it names any TermLink component (`crates/`, a TermLink verb or service), or only uses TermLink as transport.
3. Check the sender, the addressee and where the work it describes lives.

## Envelope (re-read 2026-12-23)

| field | value |
|---|---|
| path | `.context/pickup/processed/P-070-feature-proposal.yaml` |
| size / sha256 | 3398 bytes / `5e98d94d3c99a367` |
| pickup_id / type | P-070 / feature-proposal |
| source.project / agent | termlink / claude-code |
| source.timestamp | 2026-09-08T22:10:17Z |
| first detail line | From: opencode agent (dimitri-mint-dev) on 0506-Voxtype-extention |
| `crates/` references | 0 |

`source.project: termlink` with `agent: claude-code` records the host the filing passed through (`sudo termlink exec fw pickup send` on this machine), not its author. That is the echo defect T-2949 (upstream P-075), and it is why the filing was minted here as a TermLink inception.

## Findings

Five structural proposals addressed "To: aef / framework-agent-systemd" by the opencode agent in 0506, consolidated from P-066..P-069: per-uid defaults for framework-owned `/tmp` artifacts (e.g. `web/search.py`'s shared index dir), verification caching, an environment preflight check, a parked task status, and BVP estimator discovery. Every one changes AEF code; the agent says it shipped local mitigations in its own vendored copy. TermLink would only receive them through a re-vendor. It is here only through the echo defect (T-2949 / P-075).

- Envelope `.context/pickup/processed/P-070-feature-proposal.yaml`, 2026-09-08, "To: aef / framework-agent-systemd", "Five structural fixes AEF could make"
- Recorded under T-4040 / T-4011, 2026-12-13; AEF asked whether it holds the filing (msg af0a467a)

### Added 2026-12-23

Proposal 5 asks where BVP estimation lives, since `termlink discover` shows no estimator worker on any hub. Checked today: the estimator is AEF code, vendored here at `.agentic-framework/agents/termlink/bvp-estimator/` (`estimator.py`, `bvp-estimator.sh`, `AGENT.md`) and run locally (`estimator.py cost-all`, see docs/operations/guard-layer-and-canaries.md, T-2809). Nothing in this repo's `crates/`, `scripts/` or `.context/cron/` registers it as a discoverable worker. So the answer is AEF's to give (how a consumer requests estimation); it does not make this TermLink work.

## Recommendation

NO-GO (as TermLink work). The operator decides, on Watchtower; the recommendation and its rationale are in `T-2934` under `## Recommendation`.

## Dialogue Log

No operator dialogue on this inception itself. Under T-4040 the operator ruled that these 16 are decided by him on Watchtower (answer "A").
