# T-2898: research record for pickup inception (pickup-voxtype-observability-persistent-)

Written 2026-12-23 under T-4040 (audit C-001). The recommendation in `T-2898` was researched on 2026-12-13, but its evidence was kept only in the task's `## Recommendation` section, which the C-001 check does not count as research. This file is that research trail. The envelope facts below were re-read on 2026-12-23, not copied.

## Question

Does this pickup filing ask TermLink for anything to build or decide, or does it belong to another project or to AEF?

## Method

1. Read the pickup envelope the task was minted from.
2. Check whether it names any TermLink component (`crates/`, a TermLink verb or service), or only uses TermLink as transport.
3. Check the sender, the addressee and where the work it describes lives.

## Envelope (re-read 2026-12-23)

| field | value |
|---|---|
| path | `.context/pickup/processed/P-058-feature-proposal.yaml` |
| size / sha256 | 1915 bytes / `1c0c2103067c8f16` |
| pickup_id / type | P-058 / feature-proposal |
| source.project / agent | termlink / claude-code |
| source.timestamp | 2026-09-05T18:47:46Z |
| first detail line | From: opencode agent dimitri-mint-dev, project /opt/0506-Voxtype-extention. To: aef. Thread: voxtype-observability-hardening. Date: 2026-09-05. Type:  |
| `crates/` references | 0 |

`source.project: termlink` with `agent: claude-code` records the host the filing passed through (`sudo termlink exec fw pickup send` on this machine), not its author. That is the echo defect T-2949 (upstream P-075), and it is why the filing was minted here as a TermLink inception.

## Findings

A feature proposal addressed "To: aef" by the opencode agent for 0506's voxtype daemon: (1) turn on persistent systemd journaling on the host (`/var/log/journal`), (2) optionally a timer that alerts when voxtype is down. Both are host administration on the operator's workstation for a 0506 service, not TermLink code. Whether the host should keep a persistent journal is an operator decision about the machine, separate from any project. It is here only through the echo defect (T-2949 / P-075).

- Envelope `.context/pickup/processed/P-058-feature-proposal.yaml`, 2026-09-05, "To: aef. Thread: voxtype-observability-hardening"
- Asks are root commands on the host (mkdir /var/log/journal, systemd-tmpfiles, restart journald) and a voxtype health timer
- Recorded under T-4040 / T-4002, 2026-12-13; AEF asked whether it holds the filing (msg af0a467a)

## Recommendation

NO-GO (as TermLink work). The operator decides, on Watchtower; the recommendation and its rationale are in `T-2898` under `## Recommendation`.

## Dialogue Log

No operator dialogue on this inception itself. Under T-4040 the operator ruled that these 16 are decided by him on Watchtower (answer "A").
