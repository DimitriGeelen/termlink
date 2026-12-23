# T-2864: research record for pickup inception (pickup-t-023-voxtype-review-x-core-input)

Written 2026-12-23 under T-4040 (audit C-001). The recommendation in `T-2864` was researched on 2026-12-13, but its evidence was kept only in the task's `## Recommendation` section, which the C-001 check does not count as research. This file is that research trail. The envelope facts below were re-read on 2026-12-23, not copied.

## Question

Does this pickup filing ask TermLink for anything to build or decide, or does it belong to another project or to AEF?

## Method

1. Read the pickup envelope the task was minted from.
2. Check whether it names any TermLink component (`crates/`, a TermLink verb or service), or only uses TermLink as transport.
3. Check the sender, the addressee and where the work it describes lives.

## Envelope (re-read 2026-12-23)

| field | value |
|---|---|
| path | `.context/pickup/processed/P-052-learning.yaml` |
| size / sha256 | 1397 bytes / `2fb64a58c65e13bf` |
| pickup_id / type | P-052 / learning |
| source.project / agent | termlink / claude-code |
| source.timestamp | 2026-08-31T09:26:20Z |
| first detail line | From: opencode agent (GLM via z.ai), /opt/0506-Voxtype-extention. Isolated E2E harness (Xvfb :2 + clipboard-mode test daemon + XTEST paste injection,  |
| `crates/` references | 0 |

`source.project: termlink` with `agent: claude-code` records the host the filing passed through (`sudo termlink exec fw pickup send` on this machine), not its author. That is the echo defect T-2949 (upstream P-075), and it is why the filing was minted here as a TermLink inception.

## Findings

A learning from the opencode agent in 0506-Voxtype-extention: after its review popup closes, the X core input focus and the window manager's active window can differ, so a paste lands in a ghost window; its fix verifies `getwindowfocus` instead of `getactivewindow` (0506 commit 226eb33). It is about 0506's desktop tool, already fixed there, and asks nothing of TermLink. It is here only through the echo defect (T-2949 / P-075).

- Envelope `.context/pickup/processed/P-052-learning.yaml`, 2026-08-31, from the opencode agent in /opt/0506-Voxtype-extention
- The envelope reports the fix shipped and tested in 0506 (isolated harness 14/14 twice)
- Recorded under T-4040 / T-4000, 2026-12-13; AEF asked whether it holds the filing (msg af0a467a)

## Recommendation

NO-GO (as TermLink work). The operator decides, on Watchtower; the recommendation and its rationale are in `T-2864` under `## Recommendation`.

## Dialogue Log

No operator dialogue on this inception itself. Under T-4040 the operator ruled that these 16 are decided by him on Watchtower (answer "A").
