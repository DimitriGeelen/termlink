===VERDICT===
format: verdict/1
task: T-2819
reviewer: rung-5-panel:claude-code
round: 1
vote: amber
failed: [1]

## AC1 Vendored framework subset tracked, no drift, no secret, fw bvp runs from a fresh clone
Vote: amber
Evidence: (no output)
Location: command: git status --short .agentic-framework/
Evidence: "check-framework-tracking-drift: no load-bearing drift (4766 file(s) scanned, 176 reference(s) resolved, 5 informational)"
Location: command: bash scripts/check-framework-tracking-drift.sh
Evidence: "No tasks have `bvp_scores:` set yet."
Location: command: .agentic-framework/bin/fw bvp --quadrant hv-lc
Evidence: "Token embedded in .git/config remote URL (leading substring):"
Location: .agentic-framework/docs/reports/T-3040-recovered-messages-20260816.md:63
Evidence: "your ask posted the leading 40 chars of the old token on this rail — it is the revoked one, so no live exposure"
Location: .agentic-framework/docs/reports/T-3040-recovered-messages-20260816.md:112
Rule: criterion: "no secret is among the tracked files" (the other three clauses, tracking, drift check and fresh-clone fw bvp, are met)
Conclusion: Tracking, drift check and fresh-clone fw bvp all hold, but a tracked vendored report carries a 40-character OneDev access token in clear text (recorded as revoked), so the no-secret clause does not hold as written.
Guidance: Mask the 40-character OneDev token at lines 32 and 63 of .agentic-framework/docs/reports/T-3040-recovered-messages-20260816.md, and have AEF mask it at the source so that a re-vendor does not bring it back. The same value is also in .context/handovers/archive/S-2026-0310-1034.md, outside the vendored tree. The file records the token as revoked and verified dead (401) on 2026-08-16; I did not test it. Alternatively the operator can explicitly accept a revoked token as not a secret. The other three clauses are met.

## Counter-search
Searched: the tracked vendored tree at the reviewed revision with the framework's own secret catalogue without its allowlist, with issuer-prefix patterns, and for unprefixed mixed-case strings of 32 to 64 characters; the context of every hit; a fresh clone for the drift check and fw bvp
Found: in favour of green, the token is recorded as revoked and 401-verified, the oauth2 URL hit is the placeholder TOK, the T-3782 token values are recovery claim ids, and the ANTHROPIC_API_KEY value in lib/ollama_loop.py is a local example; nothing shows the token string itself to be a placeholder

## Change-my-mind
Lines 32 and 63 of the T-3040 report no longer containing the token value, or a recorded operator decision that this revoked token does not count as a secret, would make this green; the token still authenticating would make it red.
===END===

Free notes

- degraded: single-vendor panel. Fewer vendors can be dispatched than the panel requires, so this run cannot satisfy a multi-vendor requirement; the verdict is recorded and the criterion stays open.
- Reviewed revision: 5da0fa0b010d6d09b91f93884032725fdf82bb02, equal to HEAD when checked. The token value is deliberately not reproduced here.
- Fresh clone: made with git clone --no-hardlinks into a temporary directory, removed afterwards. The drift check there exited 0 (4761 files scanned, 0 informational). fw bvp --quadrant hv-lc exited 0; its answer "No tasks have bvp_scores set yet" is the same in the main checkout and is correct, since no task has a confirmed score. With --include-proposed it also exited 0 and scored tasks, so lib/bvp.sh and policy/ are usable in the clone.
- Why the framework's scanner misses the token: it has no issuer prefix and is not in URL form, so no catalogue pattern matches it.
- Earlier reports on this criterion, including green ones, state that no secret was found. Their recorded searches name prefixed keys, URL credentials and assignments; none mentions this string.
- The T-3040 report entered this repository in 9b47462c5 (2026-08-25, T-2015/T-2819). Masking the current file does not remove the value from git history.
- The two upstream host references (policy/review-backends.yaml, policy/designer-pin.yaml) were accepted by the operator on 2026-12-25 and did not affect this vote.
