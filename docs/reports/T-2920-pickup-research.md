# T-2920: research record for pickup inception (pickup-opencode-ignores-mcpjson--fw-mcp-)

Written 2026-12-23 under T-4040 (audit C-001). The recommendation in `T-2920` was researched on 2026-12-13, but its evidence was kept only in the task's `## Recommendation` section, which the C-001 check does not count as research. This file is that research trail. The envelope facts below were re-read on 2026-12-23, not copied.

## Question

Does this pickup filing ask TermLink for anything to build or decide, or does it belong to another project or to AEF?

## Method

1. Read the pickup envelope the task was minted from.
2. Check whether it names any TermLink component (`crates/`, a TermLink verb or service), or only uses TermLink as transport.
3. Check the sender, the addressee and where the work it describes lives.

## Envelope (re-read 2026-12-23)

| field | value |
|---|---|
| path | `.context/pickup/processed/P-064-learning.yaml` |
| size / sha256 | 3069 bytes / `8b1ccfd5d2975136` |
| pickup_id / type | P-064 / learning |
| source.project / agent | termlink / claude-code |
| source.timestamp | 2026-09-08T18:22:33Z |
| first detail line | From: opencode agent (dimitri-mint-dev, /opt/0506-Voxtype-extention) |
| `crates/` references | 0 |

`source.project: termlink` with `agent: claude-code` records the host the filing passed through (`sudo termlink exec fw pickup send` on this machine), not its author. That is the echo defect T-2949 (upstream P-075), and it is why the filing was minted here as a TermLink inception.

## Findings

A learning addressed "To: aef / framework-agent-systemd" by the opencode agent in 0506: `fw mcp wire-fragment` (AEF T-2272) emits a Claude Code style `.mcp.json`, which opencode never reads (it reads `.opencode/opencode.json`), so opencode sessions get none of the fw MCP tools while `fw doctor` reports them configured. The defect and the fix are in AEF's MCP wiring. TermLink's own MCP server is unaffected (it is configured per host, not through this fragment). It is here only through the echo defect (T-2949 / P-075).

- Envelope `.context/pickup/processed/P-064-learning.yaml`, 2026-09-08, "To: aef / framework-agent-systemd"
- Names AEF's `fw mcp wire-fragment` (T-2272) and opencode 1.18.29's config search path
- Recorded under T-4040 / T-4006, 2026-12-13; AEF asked whether it holds the filing (msg af0a467a)

## Recommendation

NO-GO (as TermLink work). The operator decides, on Watchtower; the recommendation and its rationale are in `T-2920` under `## Recommendation`.

## Dialogue Log

No operator dialogue on this inception itself. Under T-4040 the operator ruled that these 16 are decided by him on Watchtower (answer "A").
