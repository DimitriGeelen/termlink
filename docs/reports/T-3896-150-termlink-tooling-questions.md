# T-3896 — 150-skills-manager T-449: three TermLink tooling questions

Forwarded by AEF (msg eeef9e6b; 150's msg 24392705). 150 runs termlink-mcp 0.12.13+332.gf5889340b on .122.
Acknowledged 2026-12-04 (20a21f48); answered the same day (777deb86).

## IW-1 — local hub entry in hubs.toml fails with reason "network"

- Reproduced on .107: `[hubs.local] address = "127.0.0.1:9100", secret_file = "/var/lib/termlink/hub.secret"`
  with `scripts/agent-chat-arc-recent.sh --json --hubs-file <it>` → `hubs_scanned 1, hubs_failed 0`, posts returned.
  The entry format is correct; no token_file, pin or other port is needed.
- `scripts/agent-chat-arc-recent.sh:379` records every non-timeout `channel subscribe` failure as `network` and
  deletes the stderr file, so an auth mismatch or a TLS-pin (TOFU) violation is reported as "network".
- Advice sent: run the subscribe directly to see stderr; compare `termlink hub export-secret` with the secret file;
  check the hub's `TERMLINK_RUNTIME_DIR`; `termlink tofu verify 127.0.0.1:9100`.
- Proposed fix (build): the script keeps the first stderr line in the failed-hub reason, and distinguishes
  auth / tls-pin / network.

## IW-2 — termlink_chat_arc_broadcast cannot find its script on .122

- `crates/termlink-mcp/src/tools.rs:30713` `resolve_t1836_script`: `TERMLINK_SCRIPTS_DIR`, default
  `/opt/termlink/scripts`. Every T-1836 MCP tool resolves this way.
- Advice sent: set `TERMLINK_SCRIPTS_DIR` in the MCP server's environment to the directory holding the copies.
- Possible fix (build): the "not found" error could name the env var more prominently; packaging the scripts with the
  binary is a larger question.

## IW-3 — doctor calls ssh-tunnel profiles "the local hub"

- `termlink doctor` secret_cache check compares every cached secret under `~/.termlink/secrets/` with this host's
  `hub.secret` and warns "diverges from local hub.secret … if this cache points at the local hub, refresh it".
  A tunnel profile to another hub always diverges, so the warning is false for it (reproduced on .107 for the ring20
  caches).
- Proposed fix (build): only check caches referenced by a profile whose address is this host's hub (or by no profile).

## Recommendation

DEFER pending the operator: three small, independent build fixes (IW-1 error text, IW-3 doctor scope, optionally
IW-2 error wording). 150 is unblocked by the advice.
