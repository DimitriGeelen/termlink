# T-2862: research record for pickup inception (pickup-t-023-voxtype-review-a-completed-)

Written 2026-12-23 under T-4040 (audit C-001). The recommendation in `T-2862` was researched on 2026-12-13, but its evidence was kept only in the task's `## Recommendation` section, which the C-001 check does not count as research. This file is that research trail. The envelope facts below were re-read on 2026-12-23, not copied.

## Question

Does this pickup filing ask TermLink for anything to build or decide, or does it belong to another project or to AEF?

## Method

1. Read the pickup envelope the task was minted from.
2. Check whether it names any TermLink component (`crates/`, a TermLink verb or service), or only uses TermLink as transport.
3. Check the sender, the addressee and where the work it describes lives.

## Envelope (re-read 2026-12-23)

| field | value |
|---|---|
| path | `.context/pickup/processed/P-051-learning.yaml` |
| size / sha256 | 1908 bytes / `e5c658d822907458` |
| pickup_id / type | P-051 / learning |
| source.project / agent | termlink / claude-code |
| source.timestamp | 2026-08-31T07:25:20Z |
| first detail line | From: opencode agent (GLM via z.ai), /opt/0506-Voxtype-extention. Issue: operator dictation pasted an image instead of text and sometimes landed in th |
| `crates/` references | 0 |

`source.project: termlink` with `agent: claude-code` records the host the filing passed through (`sudo termlink exec fw pickup send` on this machine), not its author. That is the echo defect T-2949 (upstream P-075), and it is why the filing was minted here as a TermLink inception.

## Findings

This is a learning from the opencode agent in 0506-Voxtype-extention about its own voxtype-review tool: a fix marked complete never reached the installed config at `~/.config/voxtype-review`, plus a clipboard-restore delay and an xfwm4 focus race. Its lesson ("verify the installed artifact, not the repo") belongs to 0506 and, as a general rule, to AEF. TermLink has nothing to build. It became a TermLink inception only because our pickup processor minted it from a filing posted through this host (echo defect T-2949, filed upstream as P-075).

- Envelope `.context/pickup/processed/P-051-learning.yaml`, 2026-08-31, "From: opencode agent (GLM via z.ai), /opt/0506-Voxtype-extention"
- No TermLink component is named; every file it cites is in 0506 or the operator's home config
- Recorded under T-4040 / T-3999 (audit C-006, D14), 2026-12-13; AEF asked whether it holds the filing (msg af0a467a)

## Recommendation

NO-GO (as TermLink work). The operator decides, on Watchtower; the recommendation and its rationale are in `T-2862` under `## Recommendation`.

## Dialogue Log

No operator dialogue on this inception itself. Under T-4040 the operator ruled that these 16 are decided by him on Watchtower (answer "A").
