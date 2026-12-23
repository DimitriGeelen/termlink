# T-2908: research record for pickup inception (pickup-install-voxtype-hotkeyservice-lis)

Written 2026-12-23 under T-4040 (audit C-001). The recommendation in `T-2908` was researched on 2026-12-13, but its evidence was kept only in the task's `## Recommendation` section, which the C-001 check does not count as research. This file is that research trail. The envelope facts below were re-read on 2026-12-23, not copied.

## Question

Does this pickup filing ask TermLink for anything to build or decide, or does it belong to another project or to AEF?

## Method

1. Read the pickup envelope the task was minted from.
2. Check whether it names any TermLink component (`crates/`, a TermLink verb or service), or only uses TermLink as transport.
3. Check the sender, the addressee and where the work it describes lives.

## Envelope (re-read 2026-12-23)

| field | value |
|---|---|
| path | `.context/pickup/processed/P-061-feature-proposal.yaml` |
| size / sha256 | 1905 bytes / `dbe1dd83390f9a36` |
| pickup_id / type | P-061 / feature-proposal |
| source.project / agent | termlink / claude-code |
| source.timestamp | 2026-09-06T16:15:05Z |
| first detail line | From: opencode agent. To: aef. Thread: voxtype-hotkey-service. Date: 2026-09-06. Type: feature-proposal. Priority: medium. CONTEXT: the werkbank/RIGHT |
| `crates/` references | 0 |

`source.project: termlink` with `agent: claude-code` records the host the filing passed through (`sudo termlink exec fw pickup send` on this machine), not its author. That is the echo defect T-2949 (upstream P-075), and it is why the filing was minted here as a TermLink inception.

## Findings

A request addressed "To: aef" by the opencode agent in 0506 to install its hotkey listener as a system unit (`voxtype-hotkey.service`, runs as the user with `SupplementaryGroups=input`) with root commands on the operator's workstation. It is a host action for a 0506 service, three months old; whether it is still wanted is for 0506 and the operator, and a system unit is installed by the operator, not by TermLink. It is here only through the echo defect (T-2949 / P-075).

- Envelope `.context/pickup/processed/P-061-feature-proposal.yaml`, 2026-09-06, "From: opencode agent. To: aef. Thread: voxtype-hotkey-service"
- The asks are `cp … /etc/systemd/system/`, `systemctl enable --now`, as root
- Recorded under T-4040 / T-4004, 2026-12-13; AEF asked whether it holds the filing (msg af0a467a)

## Recommendation

NO-GO (as TermLink work). The operator decides, on Watchtower; the recommendation and its rationale are in `T-2908` under `## Recommendation`.

## Dialogue Log

No operator dialogue on this inception itself. Under T-4040 the operator ruled that these 16 are decided by him on Watchtower (answer "A").
