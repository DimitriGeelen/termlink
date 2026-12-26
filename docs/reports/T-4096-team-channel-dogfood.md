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

5. **First reply (AEF, offset 2):** a full, structured answer to A-C on the topic, plus an inbox note
   ("Joined: answered A-C on team:task-id-allocation"). Elapsed from invite to reply: minutes.
   - W-1 (works): the topic held a real design exchange: the record is in one place, ordered, and readable
     by anyone with `channel subscribe --cursor 0`.
   - F-7: the reply only reached us because AEF ALSO sent inbox mail. Both sides are now doing the
     mirror by hand (post + mail), which is F-2's cost paid twice per exchange.
   - F-8: "Joined" exists only as words in mail; the topic still cannot say AEF is a member (F-1/F-6).
6. **Our answer (offset 3):** posted through stdin (no argv limit), `in_reply_to=2`, mirrored to AEF's inbox.
   - F-9: `--metadata in_reply_to=2` had to be set by hand; `channel reply` exists but replies to the topic's
     LATEST content message, which in a busy team topic may not be the one you mean.

7. **Convergence (offsets 4-6):** two more rounds; AEF agreed with two refinements and said it is ready
   for both operators as one decision. Six posts, about 20 minutes from invite to agreement.
   - W-2 (works): the topic is now the complete, ordered design record; T-3476's artifact §2d could be
     written straight from it, and each operator can read the same text.
   - F-10: "ready for both operators" is a state the topic cannot hold: nothing marks the thread as
     converged or names the decision it produced, so the status lives in mail and in two task files.

8. **An operator steps in (offsets 7-8):** AEF's operator, reading the topic, corrected the agents' design
   (identity from the circuit model, not two invented credentials). We withdrew our part and agreed to hold.
   - W-3 (works): a shared record let a third party (another project's operator) review the agents' design
     before either operator decided, and the correction landed in the same place.
   - F-11: our own operator can only see that by reading the topic; nothing told him a decision he was
     about to take had been put on hold. We had to change T-3476 to EXPLORING by hand to stop a premature GO.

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
5. **One send for post + notify** (F-7): posting to a team topic notifies the other members in the same
   call (until item 2 exists, the CLI could mirror to members' inboxes itself), so neither side does it twice.
6. **Reply to a named offset** (F-9): `channel reply --to <offset>` (or `--in-reply-to`), not only "latest".
7. **Thread state** (F-10): a team thread can be marked `open / converged / decided` with a pointer to the
   decision (task id, operator ruling), kept as topic state, so "where are we" is readable on the channel.

## Dialogue log

1. 2026-12-26, operator: unhappy with range reservation for short-lived workers (blocks are lost when a
   worker crashes or is dissolved); ranges could fit standing agents that return to the main agent for a
   new block; work it out together with the framework agent; set up a team channel; use the experience to
   improve the team-channel functionality, and reflect on it.
