# T-4096 — Team channels: findings from the first live team topic

**Status:** exploring (dogfood log). Recommendation on the task.
**Origin:** operator, 2026-12-26: set up a team channel with the framework agent for the T-3476 task-ID
allocation design, and use what works and what does not to improve TermLink's team-channel functionality
(010-termlink is the main agent for TermLink).

**The live team:** topic `team:task-id-allocation` on the .107 hub, retention forever.
Members intended: 010-termlink (owner) and 999-Agentic-Engineering-Framework.

## 1. Dogfood log (each step, what happened, friction)

1. **Finding a "team" feature (before creating anything).** `termlink channel --help` has topics,
   posts, replies, threads, mentions, receipts, `members`, `unread`, `inbox`, `describe`, `state`.
   - F-1: there is no membership. `channel members` lists past posters only. No join, no invite, no
     declared member list, no rule for who may post.
   - F-2: there is no wake for a topic. A peer's sidecar wakes its session for mail on its own inbox
     only, so a post on a team topic is invisible to a member until it polls or is mailed separately.
2. **Creating the topic.** `termlink channel create team:task-id-allocation --retention forever
   --owner 010-termlink --reason "..."`, then `channel describe`. Results in §2.

## 2. Results per step

1. **Create** (2026-12-26 ~13:5x UTC): `Created topic 'team:task-id-allocation' (retention: forever)`. Works;
   `--owner` and `--reason` are recorded for forever topics (T-3310).
2. **Describe:** went in as an ordinary post at offset 0 (`msg_type=topic_metadata`), reported
   `delivered-unconfirmed: hub accepted it; no consumer receipt yet`.
   - F-3: the team's description is a message, not topic state. On a non-forever topic retention evicts it
     (exactly what lost agent-chat-arc's self-doc, T-4092). A team's charter needs to be topic state.
   - F-4: "delivered-unconfirmed ... no consumer receipt" on a topic post is the receipt model for one
     recipient; on a team topic it says nothing about which member has read it.
3. **Opening brief:** posted at offset 1 with `--mention 999-Agentic-Engineering-Framework` and
   `_thread=T-3476`. Same `delivered-unconfirmed` line.
   - F-5: `--mention` records a mention in metadata, but nothing wakes the mentioned agent; `channel mentions`
     is a pull view.
   - Tip, not a defect: `channel post` reads the body from stdin when no body is given, so long posts need
     not pass through the 128 KiB argument limit.
4. **Invite:** by `fw sidecar send` to AEF's inbox (the only route that wakes a session), pointing at the
   topic and asking for replies on it. Delivered (client_msg_id 534a2e59).
   - F-6: the invite is out of band. Nothing on the topic records that AEF was invited or accepted, so
     "who is on this team" lives in mail, not in the channel.

## 3. Proposed improvements (draft, to be confirmed by use)

Each to be confirmed or dropped by what the rest of the dogfood shows.

1. **Topic membership as state** (F-1, F-6): a member list on the topic (invite, accept, leave), kept as
   topic state that retention never evicts, readable by `channel info`.
2. **Wake members for team posts** (F-2, F-5): a member's sidecar treats a post on a team topic it belongs to
   (or a mention of it) like inbox mail, so the session is woken; until then the poster mirrors to inboxes.
3. **Per-member read state** (F-4): for a team topic, report which members have read up to an offset,
   using the existing receipts (`channel ack-status` composes most of it), instead of one
   delivered-unconfirmed line.
4. **Charter as topic state** (F-3): description and purpose stored with the topic, not as an evictable post.

## Dialogue log

1. 2026-12-26, operator: unhappy with range reservation for short-lived workers (blocks are lost when a
   worker crashes or is dissolved); ranges could fit standing agents that return to the main agent for a
   new block; work it out together with the framework agent; set up a team channel; use the experience to
   improve the team-channel functionality, and reflect on it.
