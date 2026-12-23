# T-2909: research record for pickup inception (pickup-ring20-onedev-remote-for-0506-vox)

Written 2026-12-23 under T-4040 (audit C-001). The recommendation in `T-2909` was researched on 2026-12-13, but its evidence was kept only in the task's `## Recommendation` section, which the C-001 check does not count as research. This file is that research trail. The envelope facts below were re-read on 2026-12-23, not copied.

## Question

Does this pickup filing ask TermLink for anything to build or decide, or does it belong to another project or to AEF?

## Method

1. Read the pickup envelope the task was minted from.
2. Check whether it names any TermLink component (`crates/`, a TermLink verb or service), or only uses TermLink as transport.
3. Check the sender, the addressee and where the work it describes lives.

## Envelope (re-read 2026-12-23)

| field | value |
|---|---|
| path | `.context/pickup/processed/P-062-feature-proposal.yaml` |
| size / sha256 | 1612 bytes / `d0fddb21cdfbd5b6` |
| pickup_id / type | P-062 / feature-proposal |
| source.project / agent | termlink / claude-code |
| source.timestamp | 2026-09-06T20:12:57Z |
| first detail line | From: opencode agent, project /opt/0506-Voxtype-extention. To: aef. Thread: ring20-onedev-remote. Date: 2026-09-06. Type: feature-proposal. Priority:  |
| `crates/` references | 0 |

`source.project: termlink` with `agent: claude-code` records the host the filing passed through (`sudo termlink exec fw pickup send` on this machine), not its author. That is the echo defect T-2949 (upstream P-075), and it is why the filing was minted here as a TermLink inception.

## Findings

A request addressed "To: aef" by the opencode agent in 0506: provision a OneDev git remote and a code-write token for 0506-Voxtype-extention, or name the Ring20 manager/concierge session that can. Creating repositories and issuing credentials is an operator / Ring20 matter, not TermLink code; it is three months old and may be done or obsolete. It is here only through the echo defect (T-2949 / P-075).

- Envelope `.context/pickup/processed/P-062-feature-proposal.yaml`, 2026-09-06, "To: aef. Thread: ring20-onedev-remote", priority high
- The asks are a OneDev project, a token over a secure channel, or a session name on the .122 hub
- Recorded under T-4040 / T-4005, 2026-12-13; AEF asked whether it holds the filing (msg af0a467a)

## Recommendation

NO-GO (as TermLink work). The operator decides, on Watchtower; the recommendation and its rationale are in `T-2909` under `## Recommendation`.

## Dialogue Log

No operator dialogue on this inception itself. Under T-4040 the operator ruled that these 16 are decided by him on Watchtower (answer "A").
