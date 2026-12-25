# T-3169 — Triage of framework:pickup offsets 168, 180 and 181

Research record, written 2026-12-25 (T-4074, decision 12). The filings were re-read on the hub today
(`termlink channel subscribe framework:pickup --cursor 180 --limit 2 --json`, payloads base64-decoded).

## Question

Three filings on `framework:pickup` were left for the operator in September. Do any of them still need a
ruling, or a TermLink task?

## Findings

1. **Offset 168** (832-Workflow-designer): proposed removing the `--i-am-human` gate from `fw bvp confirm`.
   **Settled by the operator on 2026-09-27**: T-3184, "BVP scoring becomes an agent decision: open all five verbs,
   sticky human override", says "Operator ruling 2026-09-27, which goes further than 832's offset 168 proposal". It
   was built and closed, and T-3170 evaluated the proposal. Nothing is left open here.
2. **Offset 180** (832-Workflow-designer, conversation `t864-f1-f3-f4-scorers`, event `finding`, 4655 bytes):
   addressed "832-Workflow-designer -> AEF". A declared value driver with no scorer is silently weightless: 832's
   BVP norms were computed over 36 of 63 weight units for six weeks. It concerns AEF's BVP model.
3. **Offset 181** (832-Workflow-designer, conversation `t865-template-strip-and-sticky`, event `bug-report`,
   5805 bytes): addressed "832-Workflow-designer -> AEF". `_template_lines()` in AEF's
   `agents/termlink/bvp-estimator/estimator.py` strips only `default.md`, so declarative scoring specs match
   template boilerplate in other task types corpus-wide. It concerns AEF's estimator (vendored here, fixed only
   upstream).

## Conclusion

No filing needs a TermLink build. 168 is settled by the operator's own ruling. 180 and 181 are 832's reports to
AEF about AEF code; TermLink would receive any fix through a re-vendor.

## Dialogue Log

1. 2026-12-25: agent recommended NO-GO to the operator (T-4074 decision 12).
