---
id: T-212
name: "Create Homebrew tap for TermLink distribution"
description: >
  Create Homebrew tap repo and formula for TermLink distribution — enables `brew install`
  on macOS without requiring Rust toolchain. Depends on release.yml CI and GitHub
  release artifacts.

status: started-work
workflow_type: build
owner: agent
horizon: later
tags: [homebrew]
components: []
related_tasks: [T-208]  # T-3944 (2026-12-13): "Build task from T-208 inception (GO)"
created: 2026-03-21T15:43:22Z
last_update: '2026-12-12T18:52:44Z'
date_finished:
bvp_scores_proposed:
  - ts: '2026-08-20T15:20:36Z'
    estimator: bvp-estimator-v1-heuristic
    scores:
      D1: 2
      D2: 0
      D3: 0
      D4: 2
      F-RECALL: 0
      F-ORCH: 0
    rationale: D1=2 (body:concern-ref); D2=0 (no-signal); D3=0 (no-signal); D4=2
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
  - ts: '2026-08-27T21:13:20Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius:
      tier: 2
      effort: 8
    rationale: blast_radius=? (no-components-UNMEASURED-not-zero); tier=2 
      (workflow:build); effort=8 (lines=112,acs=8)
    rubric_sha: e4a00f38e801
  - ts: '2026-09-27T21:34:04Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 3
      tier: 2
      effort: 8
    rationale: blast_radius=3 (3-file-refs-derived-T-3189); tier=2 
      (workflow:build); effort=8 (lines=112,acs=8)
    rubric_sha: e4a00f38e801
  - ts: '2026-12-12T18:52:44Z'
    estimator: bvp-estimator-v1-heuristic
    cost_estimate:
      blast_radius: 1
      tier: 2
      effort: 8
    rationale: blast_radius=1 (1-fabric-paths, 0-dependents); tier=2 
      (workflow:build); effort=8 (lines=116,acs=8)
    rubric_sha: e4a00f38e801
---

# T-212: Create Homebrew tap for TermLink distribution

## Context

Build task from T-208 inception (GO). Homebrew tap enables `brew install termlink` on macOS — solving Gatekeeper, PATH, and Rust toolchain barriers. Requires GitHub repo creation (human action) and formula authoring.

## Acceptance Criteria

### Agent
- [x] Homebrew formula file created (homebrew/Formula/termlink.rb)
- [x] Formula downloads pre-built binaries from GitHub Releases (aarch64 + x86_64 + linux)
- [x] Formula includes SHA256 verification of downloaded binaries
- [x] README documents `brew install` usage (homebrew/README.md)
- [x] SHA256 update script for releases (scripts/update-homebrew-sha.sh)
- [ ] The tap repo `DimitriGeelen/homebrew-termlink` actually serves `Formula/termlink.rb` from a real release (checked 2026-12-22 by T-3960: `gh api repos/DimitriGeelen/homebrew-termlink/contents` answers "This repository is empty"; waits for the next release, operator ruling E2, post-release check T-3754)

### Human
- [x] [RUBBER-STAMP] Create GitHub repo `DimitriGeelen/homebrew-termlink`
  **Steps:**
  1. Go to github.com/new
  2. Create repo named `homebrew-termlink` (public)
  3. Clone the new repo, copy `homebrew/Formula/` and `homebrew/README.md` into it
  4. Push to GitHub
  **Expected:** Repo exists and contains Formula/termlink.rb
  **If not:** Check repo name matches exactly `homebrew-termlink`
- [x] [RUBBER-STAMP] Create a release to generate binaries with real SHA256s
  **Steps:**
  1. `git push github main --tags` (pushes v0.9.0 tag to GitHub)
  2. Wait for GitHub Actions to complete (~5 min)
  3. `./scripts/update-homebrew-sha.sh v0.9.0`
  4. Commit and push updated formula to the tap repo
  **Expected:** Formula has real SHA256 hashes (not PLACEHOLDER)
  **If not:** Check release artifacts exist at GitHub releases page
- [x] [REVIEW] Test `brew install DimitriGeelen/termlink/termlink` on macOS
  **Steps:**
  1. `brew tap DimitriGeelen/termlink`
  2. `brew install termlink`
  3. `termlink --version`
  **Expected:** termlink installed, no Gatekeeper warning
  **If not:** Check formula URL points to valid release artifact

## Verification

# Formula file exists with correct structure
test -f homebrew/Formula/termlink.rb
grep -q 'class Termlink < Formula' homebrew/Formula/termlink.rb
grep -q 'aarch64' homebrew/Formula/termlink.rb
grep -q 'x86_64' homebrew/Formula/termlink.rb
# README exists
test -f homebrew/README.md
grep -q 'brew install' homebrew/README.md
# SHA update script exists and is executable
test -x scripts/update-homebrew-sha.sh
# External-world assertion (G-010): the tap repo must exist on GitHub.
# A 200/301 HTTP code from the repo URL is required — Human AC 1 is meaningless without it.
test "$(curl -sf -o /dev/null -w '%{http_code}' https://github.com/DimitriGeelen/homebrew-termlink)" = "200"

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

### 2026-03-21T15:43:22Z — task-created [task-create-agent]
- **Action:** Created task via task-create agent
- **Output:** /Users/dimitri/.termlink/.tasks/active/T-212-create-homebrew-tap-for-termlink-distrib.md
- **Context:** Initial task creation

### 2026-03-21T15:43:46Z — status-update [task-update-agent]
- **Change:** tags: +homebrew

### 2026-03-22T17:23:11Z — status-update [task-update-agent]
- **Change:** horizon: now → later

### 2026-03-22T21:09:22Z — status-update [task-update-agent]
- **Change:** horizon: later → now

### 2026-03-22T21:09:22Z — status-update [task-update-agent]
- **Change:** status: captured → started-work

### 2026-03-23T07:48:24Z — status-update [task-update-agent]
- **Change:** owner: agent → human

### 2026-04-26T11:53Z — external-state divergence re-verified [agent]
- **Action:** `curl -sf -o /dev/null -w "%{http_code}" https://github.com/DimitriGeelen/homebrew-termlink` returns **404** (still). G-010's premise holds: all three Human ACs are ticked but Human AC 1 (create the GitHub repo) is verifiably false.
- **Structural change:** Added an external-world verification command to `## Verification` — the next attempt to mark this task `work-completed` will be blocked by P-011 until the repo actually exists on GitHub. This is the "framework asserts external state" mitigation G-010 itself proposed.
- **Sovereignty note:** Did not un-tick the Human AC checkboxes. Re-opening a human-attested AC is the human's prerogative; the framework's job is to make divergence detectable, which the new verification line does.
- **Workaround status:** install.sh curl-pipe (T-1134) and `cargo install --git` continue to work as install paths; only `brew install` is blocked.

### 2026-05-04T19:40:30Z — status-update [task-update-agent]
- **Change:** horizon: now → now

### 2026-05-15T14:55Z — external-state re-probe [agent]
- **Action:** `curl -sI https://github.com/DimitriGeelen/homebrew-termlink` → HTTP/2 **404**; raw `Formula/termlink.rb` fetch → **404**.
- **Status:** Divergence persists 60 days after Human ACs were ticked (2026-03-23). G-010 `last_reviewed` refreshed to 2026-05-15.
- **No autonomous AC change:** Per Human Task Completion Rule, the agent does not un-tick operator-attested ACs. Surface only.

### 2026-05-15T17:55:17Z — status-update [task-update-agent]
- **Change:** horizon: now → later
- **Change:** status: started-work → captured (auto-sync)
- **Reason:** DimitriGeelen/homebrew-termlink GitHub repo not yet created (G-010 60d divergence, reprobed 2026-05-15 → HTTP 404). Park until external prerequisite lands.

### 2026-05-15T17:56:24Z — status-update [task-update-agent]
- **Change:** status: captured → started-work
- **Change:** horizon: later → now (auto-sync)

### 2026-10-26T15:21:32Z — status-update [task-update-agent]
- **Change:** owner: human → agent
- **Reason:** T-3592 stage 1, operator ruling A 2026-10-26: no open Human criterion
