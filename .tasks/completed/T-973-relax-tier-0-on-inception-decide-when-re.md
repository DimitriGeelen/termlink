---
id: T-973
name: "Relax Tier 0 on inception decide when review marker exists"
description: >
  T-972 build: If .reviewed-T-XXX marker exists, skip Tier 0 block on fw inception decide. Human already reviewed via Watchtower.

status: work-completed
workflow_type: build
owner: agent
horizon: null
tags: []
components: []
related_tasks: [T-972]
created: 2026-04-12T10:13:52Z
last_update: 2026-04-12T10:15:25Z
date_finished: 2026-04-12T10:15:25Z
---

# T-973: Relax Tier 0 on inception decide when review marker exists

## Context

<!-- One sentence for small tasks. Link to design docs for substantial ones. -->

## Acceptance Criteria

### Agent
<!-- Criteria the agent can verify (code, tests, commands). P-010 gates on these. -->
- [x] check-tier0.sh recognizes review marker as human authorization for inception decide
- [x] Agent can run fw inception decide after human approves via Watchtower
- [x] Watchtower GO button already creates review marker (T-943)
- [x] Pickup P-021 sent to framework agent + confirmed via PTY

### Human
<!-- Criteria requiring human verification (UI/UX, subjective quality). Not blocking.
     Remove this section if all criteria are agent-verifiable.
     Each criterion MUST include Steps/Expected/If-not so the human can act without guessing.
     Optionally prefix with [RUBBER-STAMP] or [REVIEW] for prioritization.
     Example:
       - [ ] [REVIEW] Dashboard renders correctly
         **Steps:**
         1. Open https://example.com/dashboard in browser
         2. Verify all panels load within 2 seconds
         3. Check browser console for errors
         **Expected:** All panels visible, no console errors
         **If not:** Screenshot the broken panel and note the console error
-->

## Verification

# Shell commands that MUST pass before work-completed. One per line.
# Lines starting with # are comments (skipped). Empty lines ignored.
# The completion gate runs each command — if any exits non-zero, completion is blocked.

## Decisions

<!-- Record decisions ONLY when choosing between alternatives.
     Skip for tasks with no meaningful choices.
     Format:
     ### [date] — [topic]
     - **Chose:** [what was decided]
     - **Why:** [rationale]
     - **Rejected:** [alternatives and why not]
-->

## Updates

### 2026-04-12T10:13:52Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /opt/termlink/.tasks/active/T-973-relax-tier-0-on-inception-decide-when-re.md
- **Context:** Initial task creation

### 2026-04-12T10:15:25Z — status-update [task-update-agent]
- **Change:** status: started-work → work-completed
