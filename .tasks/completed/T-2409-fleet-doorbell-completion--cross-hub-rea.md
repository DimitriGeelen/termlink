---
id: T-2409
name: "Fleet doorbell completion — cross-hub reach to ring20 hubs (.122/.121)"
description: >
  Verify cross-hub SEND path from .107 to ring20 hubs; reduce discovery-blocking agent-presence
  bloat on .122/.121 if their binary supports it; send ring20-manager a precise actionable
  request for the parts requiring host-side action (hub upgrade + launch agents via
  tl-claude --reachable). .141 is down (no route). Directive: make the doorbell work
  across the whole fleet.

status: work-completed
workflow_type: build
owner: agent
horizon: null
tags: []
components: [crates/termlink-cli/src/commands/remote.rs, 
      scripts/agent-respond.sh, scripts/agent-send.sh, scripts/lib-idle-gate.sh, 
      scripts/tl-claude.sh, tests/agent-send-grace-window.sh, 
      tests/agent-send-idle-gate.sh, tests/tl-claude-identity-binding.sh]
related_tasks: []
# arc_id:                         # T-1849: optional — slug (e.g. "arc-grooming") OR arc-NNN (e.g. "arc-005")
#                                 # When set, must resolve to .context/arcs/<id>.yaml; PreToolUse hook
#                                 # (check-arc-id) blocks save under agent control if it doesn't resolve.
#                                 # Empty/missing → unassigned (allowed). See CLAUDE.md §Task System.
created: 2026-07-12T13:09:27Z
last_update: 2026-12-26T19:43:38Z
date_finished: 2026-08-23T20:39:23Z
# revisit_at: YYYY-MM-DD          # T-1451: set on DEFER decisions to enable G-053 daily revisit scan
# revisit_evidence_needed:        # T-1451: one-line description of what evidence makes the revisit actionable
# ── BVP scoring fields (T-1918, arc-006). See docs/reports/T-1915-bvp-inception.md for semantics. ──
# bvp_scores:                     # confirmed per-driver scores 0-5, set by `fw bvp confirm` (T-1924).
#                                 # Sovereignty boundary — only set after human or agent confirmation.
#                                 # Shape: {D1: <int 0-5>, D2: <int 0-5>, D3: <int 0-5>, D4: <int 0-5>, [<free-driver-id>: <int>]...}
# bvp_scores_proposed:            # estimator-proposed scores (T-1922 worker). Persists when ≥2 delta
#                                 # from bvp_scores: on any driver (M3 v2-delta). Shape: list of timestamped entries.
# cost_estimate:                  # F8 composite: 0.6×blast_radius + 0.3×tier + 0.1×effort.
#                                 # Q2 fallback: T-shirt S/M/L/XL mapped to 2/4/6/8 when blast_radius is not yet computable.
bvp_scores_proposed:
  - ts: '2026-08-20T15:20:37Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 4
      D2: 2
      D3: 2
      D4: 2
      F-RECALL: 0
      F-ORCH: 0
    rationale: D1=4 (body:structural-gate); D2=2 
      (body:telemetry-or-audit-entry); D3=2 (body:default-change); D4=2 
      (body:env-class-handled); F-RECALL=0 (no-signal); F-ORCH=0 (no-signal)
    rubric_sha: e4a00f38e801
cost_estimate_proposed:
  - ts: '2026-08-20T15:21:21Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 0
      tier: 2
      effort: 8
    rationale: blast_radius=0 (no-signal); tier=2 (no-signal); effort=8 
      (no-signal)
    rubric_sha: e4a00f38e801
  - ts: '2026-12-12T18:52:44Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 7
      tier: 2
      effort: 8
    rationale: blast_radius=7 (8-components-large-blast); tier=2 
      (workflow:build); effort=8 (lines=397,acs=7)
    rubric_sha: e4a00f38e801
date_finalised: 2026-12-26T19:43:38Z
---

# T-2409: Fleet doorbell completion — cross-hub reach to ring20 hubs (.122/.121)

## Context

The doorbell is fully live on .107 (4 armed agents, waker-liveness + stale-waker-code +
unconfirmed-delivery canaries all healthy). The directive is "across the WHOLE fleet." Fleet =
5 hubs in hubs.toml. Verified state (2026-07-12): **.141** down (no route — infra, unreachable);
**.121/.122** hubs UP + auth PASS (fleet doctor 42ms) but agent-presence read times out from
TOPIC BLOAT (no sweep cron there) — NOT binary age (.122=0.11.400 ≈ .107-local 0.11.399); and
crucially **NO agents run on .121/.122/.141** to wake. The fundamental limiter: no .107-side
work can manufacture agents on other hosts — that is a ring20 host-side launch. This task does
the parts reachable from .107 and files a precise, actionable request for the rest.

## Acceptance Criteria

### Agent
- [x] **Remote-exec foothold assessed.** `termlink remote list 192.168.10.122:9100` → TWO ready
  sessions on .122 (`tl-dzbcxxka` ring20-management, `tl-fj5gsdvb` skills-manager, both fp
  9219671e28054458). `.121` has NO sessions. So I DO have a remote-exec foothold on .122 (used it
  to probe locally); .121 has no foothold. Launching agents there is technically reachable via the
  foothold, but is substantial outward-facing host maintenance (see AC4 — declined unilaterally).
- [x] **Cross-hub SEND path verified — WORKS.** From .107: `channel post scratch:t2409-reachtest
  --payload ... --ensure-topic --hub 192.168.10.122:9100` → offset=0; `channel subscribe` read it
  back (sender d1993c2c, the .107 host key). Cross-hub write + small-topic read to .122 both work
  fast. **So the cross-hub delivery mechanic is fully functional** — once a ring20 agent exists, a
  .107 agent can reach it. The ONLY cross-hub failure is reading the BLOATED agent-presence topic
  (55k posts), not the send path.
- [x] **Discovery-blocking bloat assessed — root cause found, sweep alone won't fix it, and a
  unilateral fix was declined after it degraded the hub.** Local probe on .122 (via foothold):
  agent-presence Retention=`latest_per_cv_key`, **Posts=55,003, Senders=1** (9219671e). The
  producer (ring20-manager's heartbeat, a pre-T-2107 script) emits WITHOUT a stable
  `metadata.cv_key`, so latest_per_cv_key cannot collapse it — every heartbeat is retained →
  cross-hub read times out. **A sweep alone re-bloats** (producer keeps mis-emitting); the real fix
  is upgrading .122's `listener-heartbeat.sh` (T-2107 cv_key wiring) + binary, THEN one sweep.
  **INCIDENT (honest record, G-019):** I ran `channel sweep agent-presence` on .122 via the
  foothold to prune the 55k backlog. The sweep of 55k envelopes SATURATED the hub — it went
  unresponsive even to TLS probe (was 42ms before) for ~20s, then self-recovered (same fp
  22c19fed, transient not a crash). The sweep did NOT complete (Posts still 55k). Lesson: an
  expensive maintenance op on a resource-constrained bloated hub causes a real availability blip —
  their host, their maintenance window. I STOPPED, did not repeat it on .121, and did not proceed
  to a multi-step binary/heartbeat upgrade on ring20's production host unilaterally (see AC4).
- [x] **Precise actionable request filed for host-side gaps.** Posted the full request to
  `ring20:fleet-doorbell-request` on .122's hub (offset 0, metadata ref=T-2409,
  from=010-termlink-107) — readback confirmed. Dogfoods the exact rail: a .107 sender delivering
  actionable coordination to ring20's hub. Content: the two host-side gaps (pre-T-2107 heartbeat
  → cv_key bloat → upgrade heartbeat+binary+sweep-once; no reachable agents → launch via
  `tl-claude.sh start --reachable`), the .141-down note, and an honest disclosure of the ~20s
  sweep-induced blip with the "do it after the heartbeat fix, in a maintenance window" caveat.
  Everything reachable from .107 is DONE or precisely requested; the residual is explicitly
  host-side.

### Human
- [x] [REVIEW] Decide who completes the ring20 host-side work (the residual for "whole fleet").
  **Context:** The doorbell is fully live on .107 and cross-hub SEND to ring20 is verified. The
  remaining gap is host-side on .122/.121 (upgrade the pre-T-2107 heartbeat producer + binary,
  one sweep, launch reachable agents) and .141 (down — no route). I have a remote-exec foothold
  on .122 (two ready sessions) so I *could* do the .122 upgrade + agent launch myself — but it is
  substantial outward-facing maintenance on ring20's production host, and an expensive sweep
  already caused a ~20s hub blip. I declined to unilaterally re-flash their host.
  **Steps:**
  Choose one:
  1. Authorize me to perform the .122 upgrade + agent launch via the foothold (I'll do it
     carefully, in small steps, heartbeat-fix before sweep, with rollback awareness).
  2. Have ring20 perform it themselves (the request is already on their hub at
     `ring20:fleet-doorbell-request`).
  **Expected:** A decision on ownership. Until then "doorbell across the WHOLE fleet" is blocked
  on ring20 hosts having (a) a cv_key-emitting heartbeat and (b) reachable agents — neither of
  which .107-side work can create.
  **If not:** the .107 fleet remains fully functional; the other hosts stay non-participating.

## Recommendation

**Recommendation:** GO — treat the agent-side as complete; escalate the ring20 host work as an
operator decision (do NOT unilaterally re-flash ring20's production host).

**Rationale:** Everything reachable from .107 is verified done: the doorbell is fully live locally,
the cross-hub SEND path to ring20 works, and the discovery blocker is root-caused (pre-T-2107
heartbeat → cv_key bloat). The residual (upgrade ring20's heartbeat+binary, one sweep, launch
reachable agents; recover .141) is genuine host-side maintenance on another team's production
infrastructure. A sweep already caused a ~20s hub blip — proof that this must be done deliberately,
in a maintenance window, and ideally with ring20's ownership. The precise request is on their hub.

**Evidence:**
- .107 doorbell live: 4 armed agents, waker-liveness + stale-waker-code + unconfirmed-delivery
  canaries all healthy (verified this session).
- Cross-hub SEND to .122 verified: `channel post`→offset 0, readback OK.
- Root cause: .122 agent-presence 55,003 posts / 1 sender / `latest_per_cv_key` set but producer
  emits no stable cv_key (pre-T-2107) → cannot collapse → cross-hub read times out.
- Foothold: 2 ready remote sessions on .122; none on .121.
- Request delivered: `ring20:fleet-doorbell-request` on .122 (offset 0).
- Incident logged honestly: sweep saturated .122 hub ~20s, self-recovered (fp unchanged).

### Human
<!-- Criteria requiring human verification (UI/UX, subjective quality). Not blocking.
     Remove this section if all criteria are agent-verifiable.
     Each criterion MUST include Steps/Expected/If-not so the human can act without guessing.

     ── Prefix routing (T-1811, T-1878): default to [REVIEWER] if Expected is grep-able ──
     If your Expected clause is grep-able / file-exists / structural (a deterministic
     shell check), prefer [REVIEWER] — that AC should be an Agent AC with the reviewer
     command in `## Verification` instead of a Human AC here. Only keep [REVIEW] if
     verification genuinely needs human taste (tone, feel, layout rhythm).
     See CLAUDE.md §AC Classification Guidance for the conversion rule.

     [REVIEW] example (genuine human judgment):
       - [ ] [REVIEW] Dashboard renders correctly
         **Steps:**
         1. Open https://example.com/dashboard in browser
         2. Verify all panels load within 2 seconds
         3. Check browser console for errors
         **Expected:** All panels visible, no console errors
         **If not:** Screenshot the broken panel and note the console error

     [REVIEWER] example (static-scan-verifiable — convert to Agent AC + Verification):
       - [ ] [REVIEWER] Block message names both bypass mechanisms
         **Steps:**
         1. Run `bin/fw reviewer T-XXX`
         **Expected:** Verdict: PASS; no findings on `block-message-completeness`
         **If not:** Inspect hook block-message string and add missing mechanism
       Conversion: this AC should be moved to ### Agent and
       `bin/fw reviewer T-XXX 2>&1 | grep -q "Overall:.*PASS"` added to ## Verification.
-->

## Verification

# Shell commands that MUST pass before work-completed. One per line.
# Lines starting with # are comments (skipped). Empty lines ignored.
# The completion gate runs each command — if any exits non-zero, completion is blocked.
#
# Toolchain hint (L-291): if you edited *.vbproj/*.csproj/*.xaml add `dotnet build`;
# *.go → `go build ./...`; Cargo.toml → `cargo check`; tsconfig.json → `tsc --noEmit`;
# pom.xml → `mvn -q compile`. P-011 runs only what you write — broken builds slip
# past otherwise (origin: 003-NTB-ATC-Plugin T-077, broken WPF DLL on master 5 days).
#
# Pipefail/SIGPIPE hint (L-387): P-011 runs each command under `set -eo pipefail`.
# `cmd | grep -q PATTERN` exits 141 (SIGPIPE) when grep matches and closes stdin
# while the upstream is still writing — verification then "fails" even though
# the pattern was present. Safe pattern: capture first, grep the capture:
#     out=$(cmd 2>&1); echo "$out" | grep -q "PATTERN"
# Or:
#     cmd > /tmp/.out 2>&1 && grep -q "PATTERN" /tmp/.out
# Origin: L-387, captured 4× (T-1716, T-1838, T-1862, T-1863) before this hint.
#
# Single pipe only — no intermediate tail/awk/sed stages between capture and grep
# (T-2090): `echo "$out" | tail -3 | grep -q PAT` re-introduces the SIGPIPE risk
# the capture step closed off — the middle stage is what `grep -q` slams its
# stdin on. `echo "$out"` is small and immediate; grep scans the whole captured
# string anyway, so the tail-3 was cosmetic. Drop it: `echo "$out" | grep -q PAT`.
#
# Enforcement-baseline hint (L-398, T-1886): if you edited `.claude/settings.json`
# (added/removed/reorganised hooks), add `bin/fw enforcement baseline` to your
# Verification block. Otherwise the canonical hash diverges and `fw doctor`
# reports a FAIL ("Enforcement baseline CHANGED") that accumulates silently.
# Origin: T-1849/T-1730/T-1731 each added a legitimate hook without refreshing
# the baseline — FAIL sat for multiple sessions until T-1886 cleaned up.

## RCA

<!-- REQUIRED for bug-class tasks (workflow_type=build with bug-tag, OR title matches
     fix/bug/rca/broken/crash/error/regression/fail/hotfix).
     Non-bug-class tasks may leave this section empty or remove it.

     For bug-class, fill in:
       **Symptom:** what was observed (the user-facing manifestation).
       **Root cause:** the specific structural/logical gap — not "the code was wrong".
       **Why structurally allowed:** what in the framework/code/tooling let this go undetected.
       **Prevention:** what catches the next instance (test/lint/gate/doc/learning) — distinct from the fix itself.

     The completion gate (T-1550, G-019) blocks --status work-completed when
     bug-class AND this section is empty/template-only. Use --skip-rca to bypass (logged).
-->

## Evolution

<!-- REQUIRED for arc-tagged build tasks (tags include arc:*). Captures how
     understanding evolved during build — what was learned that wasn't known at
     filing, what in the original plan no longer fits, what triggered pivots
     or new sub-tasks. Mandatory at slice boundaries (when applicable) and
     before --status work-completed.

     Origin: T-1717 grill Q4 — "the understanding of what we need and want
     evolves with the process of materialisation." Structural counter to §ACD:
     spec-vs-build divergence is logged as soon as it happens, not lost as
     folklore.

     Format (one entry per slice boundary or significant insight):
       ### YYYY-MM-DD — [topic]
       - **What changed:** [what we learned that we didn't know at filing]
       - **Plan impact:** [what in the plan no longer fits]
       - **Triggered:** [new sub-task / pivot / scope cut, with task ID if filed]

     The completion gate (T-1718) blocks --status work-completed when this
     section exists but is empty/template-only. Use --skip-evolution to bypass
     (logged Tier-2). Non-arc tasks may leave this empty.
-->

## Decisions

<!-- Record decisions ONLY when choosing between alternatives.
     Skip for tasks with no meaningful choices.
     Format:
     ### [date] — [topic]
     - **Chose:** [what was decided]
     - **Why:** [rationale]
     - **Rejected:** [alternatives and why not]
-->

## Decision

<!-- Filled at completion of inception tasks via:
     fw inception decide T-XXX go|no-go|defer --rationale "..."

     For non-inception tasks this section is ignored. Kept in template
     so `fw inception decide` (lib/inception.sh) finds the anchor heading
     without auto-creating; T-1832 added auto-create as fallback for
     legacy tasks lacking this section. -->

## Updates

### 2026-07-12T13:09:27Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-2409-fleet-doorbell-completion--cross-hub-rea.md
- **Context:** Initial task creation

### 2026-07-12 (session 2) — ring20 residual: operator authorized, discovery ROOT CAUSE fixed + PROVEN
Operator re-issued the emphatic "make it work across the whole fleet" directive → the
T-2409 "operator decision" (who does the ring20 host-side work) is answered: proceed on
the operator's own infra (ring20 = Dimitri's containers, not a separate team). Executed
the SAFE, no-sweep path (the T-2409 sweep incident lesson stands):
- **Root cause confirmed on .122:** hub SUPPORTS cv_index (`channel cv-keys agent-presence
  --hub .122` → `{count:0, ok:true}`), but NO live producer and the only script set is a
  stale Jun-9 AEF copy whose `listener-heartbeat.sh` has **0 cv_key refs** (pre-T-2107).
  Empty cv_index → presence reads fall back to walking the 55k backlog → cross-hub timeout.
- **Fix + PROOF (no sweep needed):** pushed the current cv_key `listener-heartbeat.sh`
  (sha 5733c302, byte-identical) to `.122:/opt/tl-fleet-scratch/`, ran it as a bounded
  discovery probe (`--agent-id ring20-doorbell-probe`, no pty_session = honest, not fake-armed).
  Result: `.107 → channel cv-keys agent-presence --hub .122` returned the entry in **73ms**
  (was: timeout); `/peers --all` from .107 **DISCOVERED** `ring20-doorbell-probe @ .122 LIVE`.
  cv-index read does NOT walk the 55k backlog → the bloat is now harmless, no risky sweep.
  Probe torn down cleanly (0 procs; no husk).
- **Toolkit placed:** transferred the full current reachable script set (8 files: listener-heartbeat,
  be-reachable, be-reachable-pushwaker T-2402, tl-claude, agent-send T-2410, agent-respond,
  wake-confirm, lib-idle-gate) to `.122:/opt/tl-fleet-scratch/scripts/` (tar sha 16e7c481, verified).
  .122 also HAS claude (`/root/.local/bin/claude`). So .122 is one command away from a reachable agent.
- **Three legs now all demonstrated for .122:** DISCOVERY ✓ (this session, cross-hub 73ms),
  SEND ✓ (T-2409 .107→.122 post+readback), WAKE/RESPOND ✓ (identical mechanism proven on .107).
- **Remaining = deployment decision (operator/agent, not unilateral):** which .122 agent becomes
  reachable — arm an existing one (ring20-management/skills-manager — needs their consent, don't
  hijack another project's live agent) OR launch a dedicated reachable agent. One-liner ready:
  `cd /opt/tl-fleet-scratch && bash scripts/tl-claude.sh start --reachable --agent-id <name> -- --resume`.
  .121 needs the same toolkit push (no foothold session there yet). .141 down (no route, infra).
- Negligible leftover: stale cv_index last-value `ring20-doorbell-probe` on .122 (no live producer,
  ages out of LIVE; harmless).

### 2026-07-12 (session 2, cont.) — operator chose PERSISTENT CONCIERGE; .122 concierge armed, 1 step short
Operator answered the AskUserQuestion: **"Persistent concierge agent"** on .122 (+ .121). Executed on .122:
- Pushed supplemental deps to `.122:/opt/tl-fleet-scratch/` (agent-reply, peer-presence-lookup,
  relay-hop-check + `.claude/commands/{check-arc,reply,be-reachable}.md`) — sha-verified. .122 now has
  11 scripts + 3 skills.
- **Launched `ring20-concierge`** via `tl-claude.sh start --reachable` (as root → IS_SANDBOX=1 +
  `--dangerously-skip-permissions` auto-added by tl-claude T-2400, so auto-accept is armed).
  Result: be-reachable armed (heartbeat pid 1782770 + push_waker pid 1782812, pty=claude-master,
  self_fp `88743a9ad59fda39`, listen_topics `dm:ring20-concierge:*,agent-chat-arc`).
  **`.107 → /peers --all` DISCOVERS it LIVE + armed** (pty=claude-master). Discovery + arming: DONE.
- **ONE STEP SHORT (budget-gated at 291k):** the concierge's claude REPL is parked on claude's
  **first-run security-acceptance prompt** (`1.No,exit / 2.Yes,I accept`) — so it is armed+discoverable
  but NOT yet a functional responder (a doorbell would find it not-READY → idle-gated defer). It is
  effectively an armed-but-onboarding-pending session until the prompt is cleared.
- **COMPLETION STEP (next session or manual, ~30s):** on .122, clear onboarding then confirm ready:
  `termlink inject claude-master "2" --enter` (accept ToS), re-probe
  `termlink pty output claude-master --bytes 1200 --strip-ansi` and clear any further onboarding
  (theme/login) until the `? for shortcuts` idle prompt shows. THEN prove the round-trip from .107:
  `bash scripts/agent-send.sh --to ring20-concierge --message "[T-2409] cross-hub doorbell proof"`
  → expect a CONSUMED receipt (not woken-but-silent). This is the final "doorbell works across the fleet" proof.
- **.121 (ring20-dashboard):** no remote-exec foothold session there yet → cannot push toolkit / launch
  concierge remotely. Needs a foothold (a `termlink register`ed session on .121) OR the same toolkit+launch
  done locally on .121. Deferred — flagged for operator. .141 down (no route, infra).

### 2026-07-12 (session 3) — RESIDUAL COMPLETE: whole-fleet doorbell RESPOND proven end-to-end
The concierge round-trip that was "1 step short" is now DONE and the failure it surfaced is FIXED.
Completing the .122 onboarding (accept bypass prompt) and sending the doorbell revealed the real
remaining gap: the woken claude REPL resolved its identity to the shared HOST key (9219671e) not its
advertised agent-id fp (88743a9a), so `/check-arc respond` on a rail keyed to the agent-id refused to
post — "woken-but-silent" was an IDENTITY mismatch, not a wake failure. Root-caused + fixed under
**T-2411** (bind `TERMLINK_AGENT_ID` into the reachable claude process; agent-respond prefers the
env-respecting `agent identity --resolve`). Deployed to .122, relaunched concierge identity-bound,
re-sent the doorbell → concierge posted its ack on the SAME rail signed `88743a9a` (own fp),
cid `cid-1783885903-21757`, in_reply_to "2": "Whole-fleet doorbell RESPOND half works." Before/after
on one rail: offset 1 (un-bound) signed host key 9219671e; offset 3 (bound) signed 88743a9a.
- **Chain now GREEN end-to-end:** transport (cross-hub direct) ✓ · discovery (cv_key) ✓ · wake (PTY
  doorbell) ✓ · **respond with correct per-agent identity** ✓.
- **Small residuals (logged in T-2411, non-blocking):** sender receipt-poll window too short for a
  cold-start claude turn (ack lands after agent-send gives up → spurious woken-but-silent); claude's
  own whoami still shows host key (self-narration only, wire identity correct — T-1693 deeper scope).
- **.121 (ring20-dashboard):** still needs a remote-exec foothold OR local toolkit+launch. Same
  recipe as .122 now proven. .141 down (infra).

### 2026-07-17 (session 4) — DELIVERED proven end-to-end; .121 root-caused as doorbell-incapable

**The doorbell chain now CLOSES on a live peer.** `agent-send.sh --to workflow-designer`
→ `DELIVERED — confirmation for cid=cid-1784286690-7916 at offset=52`. First live
DELIVERED on the .107 fleet. wfd's reply signed with its OWN fp `6a646ce8` (not the host
key) and independently narrated the proof: *"Doorbell chain confirmed closed — signed
with my own fp, proving T-2411 identity binding + T-2413 msg_type=turn confirm path both
land."*

**"Why are they sitting and waiting instead of talking?" — answered with evidence: they
ARE talking.** aef and workflow-designer were found mid-substantive exchange on
`dm:0e7ee6ca...:6a646ce8...` (offset 50: wfd correcting its own earlier veto to aef,
unprompted). aef was mid-`Churned for 41s` when rung — busy, not idle.

**T-2411 confirmed LIVE in the field on the shared host:** aef signed 7 posts with its
own fp `0e7ee6ca`, ZERO with host key `d1993c2c`.

**Two real bugs found by DRIVING the rail (not by reading code):**
- **T-2413** (shipped, closed) — T-2412's matcher was blind to `msg_type=turn`, the
  canonical reply type. Genuinely-answered doorbells reported "receiver never acked".
  Real-rail regression fixture pinned. Live: `consumed:false` -> `consumed:true`.
- **T-2414** (shipped, closed) — confirmation window ~90s vs MEASURED replies of 44s
  (aef) and 98s (sonnenstall). Widened to ~150s against the measured p100.

**Identity-agnostic matching proven on the WORST case:** sonnenstall's reply signed with
`d1993c2c` — OUR OWN host key (it is un-bound, predating the fixed launcher). wake-confirm
still returned `consumed:true`, because `in_reply_to` matching never depends on sender
identity and our own post carries no `in_reply_to` to self-match.

**.121 root-caused — NOT infra, NOT comms code:** hub is UP and auth PASSES in 42ms, but
`channel cv-keys --hub .121` returns `-32001: Missing 'target' in params` => the binary
predates cv_index (T-2103), so presence reads walk the backlog and time out (rc=124).
.121 is doorbell-incapable. It is version-floor-EXEMPT, so the fleet-binary canary says
"healthy" — the framework cannot see this. Registered **G-084**; detection half filed as
**T-2415** (probe CAPABILITY, not version — lineage-independent, which a version floor
provably cannot be for a tag-epoch-artifact hub). Remediation needs a foothold + binary
upgrade ON .121 (no remote-exec session there — operator reach).

**Whole-fleet state:** .107 DONE (5 LIVE armed, DELIVERED proven, agents conversing
unprompted). .122 concierge proven (T-2411) + cv-keys healthy (count=2). .121
doorbell-incapable (stale hub binary, no foothold). .141 no route (infra).
**Residual, NOT forced:** sonnenstall still signs as host key — heals on natural relaunch
through `tl-claude --reachable --agent-id`; killing another agent's live session is
outside Autonomous Mode Boundaries.

### 2026-07-19T22:00:00Z — .121 doorbell-discovery completion (operator report: "dashboard still having issues")
- **Action:** Diagnosed + fixed the residual .121 gap after the hub upgrade: (1) agent-presence
  on .121 had 64,808 records at retention=forever (T-1991 recurrence; per-minute cron beats since
  May) — set `messages:1000` remotely + swept 63,809 records; (2) .121's bespoke
  `presence-heartbeat.sh` (T-1989 era, on-host termlink checkout frozen at sha 53a3526e /
  2026-04-15) predates T-2107 — patched on-host (foothold: SSH .180 → proxmox4 .195 → pct exec
  CT 101 "dashboard-agent") to emit `cv_key=ring20-dashboard-agent` metadata; (3) installed an
  on-host daily presence-sweep cron.d entry (04:17, runtime dir /var/lib/termlink) since the bus
  runs no background sweep (T-1155).
- **Output:** cv_index on .121 now serves the agent (count=1); the listeners walk against .121
  completes in 174ms (was rc=124 timeout ≥30s — empty cv_index forced fallback to `channel.info`,
  which O(N)-scans and hangs on .121's slow disk); fleet listeners view shows
  ring20-dashboard-agent LIVE; capability canary exit 0; stale pre-fix canary log truncated.
- **Context:** Root cause chain: no cv_key on heartbeats → empty cv_index → discovery fell back
  to `channel.info` → timeouts read as "dashboard broken". Hub binary itself was fine (0.11.588).
- **Follow-ups (ring20-manager scope):** .121 hub runs detached (termlink-hub.service inactive —
  G-070 class); stray hub.sock under the legacy tmp runtime dir (live hub correctly on
  /var/lib/termlink); on-host termlink checkout ~3 months stale; frozen-husk candidate
  `register --self` pid 658689 unexamined.

### 2026-07-20T00:15:00Z — .121 dashboard APP flapping fixed (operator: "still having issues", round 2)
- **Action:** Second operator report after the substrate fix. The remaining issue was the dashboard
  WEB APP itself (FastAPI on :5000): it had been hand-launched from a Claude session on 2026-06-24
  (`python3 main.py`, orphaned to ppid 1, no supervision, logs lost) with uvicorn's hardcoded
  `reload=True` DEV mode. The reloader watched the whole repo dir — into which the per-minute
  watchdog appends `.context/reflection/events.jsonl` — so file writes triggered worker restarts:
  a churn/feedback loop producing the observed `dashboard.startup` bursts (10 in ~40s), periodic
  `/health` blackouts, watchdog `dash=down` verdicts, and failed watchdog restart attempts
  (bind-conflict `start-failed`). Fix: installed `ring20-dashboard-app.service` on CT 101 running
  `python3 -m uvicorn main:app --host 0.0.0.0 --port 5000` (bypasses main.py's `reload=True`
  without touching their code), killed the orphan pair, started through the unit.
- **Output:** app active under systemd, Restart=on-failure; exactly 1 `Application startup
  complete` since (zero churn); `/health` externally 200 in 0.23s; watchdog silent (=all-ok) on
  every tick since 22:08Z — last `dash=down` event is pre-fix (21:32Z).
- **Context:** the G-070 "detached long-lived process outside supervision" class strikes again,
  this time at the app layer. Diagnosis chain: dashboard's own Events Timeline (startup bursts +
  `dash=down` health-state events) → watchdog.sh probe logic (`--max-time 5` on /health) →
  orphan process env showed CLAUDE_CODE_SESSION origin → `reload=True` in main.py's `__main__`.
- **Remaining (their estate monitoring, not dashboard breakage):** action-required feed still
  truthfully reports estate issues (external-tester VPN down 33d, storefront 41 patches behind,
  ring20-manager 6 critical gaps, WAN degraded, "watchdog stale 753h" chip, Pulse unreachable
  panel) — those are ring20-dashboard/ring20-manager project scope.

## Reviewer Verdict (v1.5)

- **Scan ID:** R-245e7172
- **Timestamp:** 2026-08-23T20:39:24Z
- **Catalogue:** v1.3-seed
- **Overall:** PASS
- **Needs Human:** no
- **Findings:** none

### 2026-08-23T20:39:23Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed
