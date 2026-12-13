//! Claim and deliver: hands stored messages to the agent at a tool call, re-running the receiver checks each time.
//! C-9 claim and deliver (architecture note sections 4.6, 6.4, 7.1, D-4; SI-30,
//! SI-17, FC-4, FC-11, FC-13, CR-17).
//!
//! `pull` is what the agent's hook calls at a tool call. It reads the delivery
//! switch and re-runs the receiver checks on every call (the second run of 7.1:
//! it catches a switch flipped or a policy changed since the message was
//! stored). It offers only messages that are STORED here, allow-listed, not yet
//! handed over and without an open attempt, urgent first. For each it takes an
//! `O_CREAT|O_EXCL` claim (`claims/<msg_id>.<attempt>`) holding the nonce and the
//! time *before* any content leaves the store, records CLAIMED, and only then
//! builds the frame. Exactly one caller wins a claim, so concurrent pulls cannot
//! hand out one message twice, and a killed sidecar's claim still blocks a
//! second hand-over after restart.
//!
//! `finalize` decides what happened to an attempt from the agent's transcript
//! (`adapter::claude::find`); nothing the hook or the agent says can set
//! HANDED_OVER:
//! - evidence found: HANDED_OVER, reported to the sender as a signed stage;
//! - unreadable: UNCERTAIN plus needs-attention, the attempt stays open;
//! - proven absent (completeness point reached): ABSENT closes the attempt, and
//!   the message is offered again as attempt n+1;
//! - absent without a completeness point: nothing yet; on the final check
//!   UNCERTAIN, and the attempt stays open for the operator. A timeout alone
//!   never re-delivers.
//!
//! Attempt bookkeeping is on the chain: an attempt is open from its claim until
//! an ABSENT line for it (reason `attempt=<n>`), or forever once HANDED_OVER.

use crate::adapter::claude::{self, Evidence};
use crate::frame::{self, Frame, Item};
use crate::policy::{self, Assessment, Policy};
use crate::send::Sender;
use crate::store::{ChainLine, ClaimOutcome, LineExtra, Store};
use crate::wire::{self, Msg, Stage};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

/// Kill points of the deliver path (B13, H-16), beside the store's write-sequence
/// steps. Like those, a kill point stands for a crash: the call stops there with
/// an error and the test then drops and reopens everything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KillPoint {
    /// After an attempt's claim file, before its attempt record.
    AfterClaim,
    /// After the attempt record, before the CLAIMED lines.
    AfterRecord,
    /// After the CLAIMED lines, before the frame is returned.
    AfterClaimed,
    /// In the finalizer, before the HANDED_OVER line.
    BeforeHandedOver,
    /// In the finalizer, before the ABSENT line.
    BeforeAbsent,
}

impl KillPoint {
    pub const ALL: [KillPoint; 5] = [
        KillPoint::AfterClaim,
        KillPoint::AfterRecord,
        KillPoint::AfterClaimed,
        KillPoint::BeforeHandedOver,
        KillPoint::BeforeAbsent,
    ];
}

#[cfg(feature = "failpoints")]
thread_local! {
    static KILL: std::cell::Cell<Option<KillPoint>> = const { std::cell::Cell::new(None) };
}

/// Arm one deliver kill point on the current thread; it fires once.
#[cfg(feature = "failpoints")]
pub fn arm_kill(k: KillPoint) {
    KILL.with(|c| c.set(Some(k)));
}

#[cfg(feature = "failpoints")]
pub fn disarm_kill() {
    KILL.with(|c| c.set(None));
}

/// The text of a fired kill point's error (tests match on it).
pub const KILLED: &str = "killed at a deliver kill point";

#[allow(unused_variables)]
fn kp(k: KillPoint) -> Result<(), String> {
    #[cfg(feature = "failpoints")]
    if KILL.with(|c| c.get()) == Some(k) {
        KILL.with(|c| c.set(None));
        return Err(format!("{KILLED} {k:?}"));
    }
    Ok(())
}

pub const CLAIMED: &str = "CLAIMED";
pub const HANDED_OVER: &str = "HANDED_OVER";
pub const UNCERTAIN: &str = "UNCERTAIN";
pub const ABSENT: &str = "ABSENT";

/// Conversations that hold no messages (switch log, unparseable refusals).
const NOT_MAIL: [&str; 2] = [crate::api::ADMIN_CONV, crate::pull::UNPARSED_CONV];

/// The pseudo session of the `claim` op's attempts: it binds no conversation (P-5).
const CLAIM_OP_SESSION: &str = "claim-op";
/// State-name prefix of a conversation's exact-session binding (P-5, T-3695).
pub const BOUND_PREFIX: &str = "bound-";
/// Flag file in the store directory: present = the built all-mail withhold (P-5 rollback).
pub const WITHHOLD_ALL_FLAG: &str = "withhold-all";

/// One claimed message inside an attempt record.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Claimed {
    pub conv: String,
    pub msg_id: String,
    pub sender: String,
    pub attempt: u32,
    pub digest: String,
}

/// What one `pull` handed out, kept until the finalizer is done with it.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AttemptRecord {
    pub nonce: String,
    pub session: String,
    pub hook: String,
    pub tool_use_id: Option<String>,
    pub ts_ms: u64,
    pub items: Vec<Claimed>,
}

#[derive(Debug)]
pub enum Pulled {
    /// Nothing to deliver; `why` says whether that is because delivery is off.
    Nothing { why: &'static str },
    Frame { frame: Frame, waiting: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    HandedOver,
    Absent,
    Uncertain(String),
    /// No conclusion yet; ask again.
    Pending,
}

struct Candidate {
    conv: String,
    msg_id: String,
    sender: String,
    digest: String,
    seq: u64,
    next_attempt: u32,
    msg: Msg,
    assessment: Assessment,
    /// T-3362: `gap before N` for a message released after its gap wait.
    note: Option<String>,
}

/// A message a drain keeps (PH-2 row P4).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DrainItem {
    pub conv: String,
    pub msg_id: String,
    pub from: String,
    pub seq: u64,
    pub digest: String,
}

/// What a drain found: `listed` stored-and-not-handed-over messages, of which
/// `kept` re-read intact; `unreadable` names the rest.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DrainInventory {
    pub listed: usize,
    pub kept: Vec<DrainItem>,
    pub unreadable: Vec<String>,
}

impl DrainInventory {
    /// The count compare of FP 6.2.3.e: every listed message is kept intact.
    pub fn counts_match(&self) -> bool {
        self.unreadable.is_empty() && self.kept.len() == self.listed
    }
}

pub struct Deliverer {
    agent: String,
    store: Arc<Store>,
    policy: Box<dyn Policy>,
    sender: Option<Arc<Sender>>,
    /// Where Claude Code keeps transcripts for this sidecar's HOME
    /// (`$HOME/.claude/projects`). The sidecar finds a session's transcript
    /// there itself; no caller ever hands it a path.
    projects_root: Option<PathBuf>,
    /// B-27: hand-overs move the session's S3.
    meter: Option<Arc<crate::meter::Meter>>,
    /// T-3669: with the forwarder's gate, role mail the forwarder will move is not offered here
    /// (`forward::reserved`).
    forward_gate: std::sync::Mutex<Option<Arc<crate::forward::Gate>>>,
}

/// Longest a ready flag counts (FC-5): older reads not ready.
pub const READY_MAX_AGE_MS: u64 = 24 * 3600 * 1000;

fn attempt_reason(attempt: u32, nonce: &str) -> String {
    format!("attempt={attempt} nonce={nonce}")
}

/// The HANDED_OVER reason: the attempt words plus a reference to the transcript
/// record that held the evidence (T-3714 step 2, E-148), so the hand-over can be
/// re-checked later with `claude::evidence_at` while the transcript exists.
/// Words, never spaces inside a value: `transcript=` is the file name only
/// (session ids carry no spaces), `evidence_line=` 1-based, `evidence_uuid=` when
/// the record had one.
pub fn handed_over_reason(attempt: u32, nonce: &str, transcript: Option<&std::path::Path>, line: usize, uuid: Option<&str>) -> String {
    let mut r = attempt_reason(attempt, nonce);
    if let Some(name) = transcript.and_then(|p| p.file_name()).and_then(|n| n.to_str()) {
        r.push_str(&format!(" transcript={name}"));
    }
    r.push_str(&format!(" evidence_line={line}"));
    if let Some(u) = uuid {
        r.push_str(&format!(" evidence_uuid={u}"));
    }
    r
}

/// Read the evidence reference back from a HANDED_OVER reason:
/// (transcript file name, line, uuid). None when the line predates step 2.
pub fn evidence_ref(reason: &str) -> Option<(Option<String>, usize, Option<String>)> {
    let word = |k: &str| reason.split_whitespace().find_map(|w| w.strip_prefix(k)).map(str::to_owned);
    let line = word("evidence_line=")?.parse().ok()?;
    Some((word("transcript="), line, word("evidence_uuid=")))
}

fn attempt_of(l: &ChainLine) -> Option<u32> {
    l.reason
        .as_deref()?
        .split_whitespace()
        .find_map(|w| w.strip_prefix("attempt="))?
        .parse()
        .ok()
}

/// An inbound record line: STORED written by this store, not a peer's report.
fn own(l: &ChainLine) -> bool {
    l.peer_ts_ms.is_none()
}

impl Deliverer {
    pub fn new(agent: &str, store: Arc<Store>, policy: Box<dyn Policy>, sender: Option<Arc<Sender>>) -> Self {
        let d = Deliverer { agent: agent.to_owned(), store, policy, sender, projects_root: None, meter: None, forward_gate: std::sync::Mutex::new(None) };
        if let Err(e) = d.recover() {
            let _ = d.store.attention("deliver-recovery", &e);
        }
        d
    }

    /// Start-up recovery (B13): close the attempts whose frame provably never
    /// left. `pull` writes claim file, attempt record and CLAIMED line, in that
    /// order, and builds the frame only after all three; a claim with no CLAIMED
    /// line for its attempt was cut off before that, so nothing was handed out
    /// and the attempt is closed (ABSENT, reason "orphan"). Run only at start,
    /// when no pull of this process can be half-way. Returns how many it closed.
    pub fn recover(&self) -> Result<usize, String> {
        let claims = self.store.all_claims().map_err(|e| e.to_string())?;
        if claims.is_empty() {
            return Ok(0);
        }
        // msg_id -> (conv, its lines)
        let mut by_msg: BTreeMap<String, (String, Vec<ChainLine>)> = BTreeMap::new();
        for conv in self.store.conversations() {
            let Ok(lines) = self.store.chain_lines(&conv) else { continue };
            for l in &lines {
                by_msg.entry(l.msg_id.clone()).or_insert_with(|| (conv.clone(), vec![])).1.push(l.clone());
            }
        }
        let mut closed = 0;
        for (msg_id, attempt) in claims {
            let Some((conv, lines)) = by_msg.get(&msg_id) else {
                let _ = self.store.attention("orphan-claim", &format!("{msg_id}.{attempt}: no message with that id in any chain"));
                continue;
            };
            let has = |ev: &str| lines.iter().any(|l| l.event == ev && own(l) && attempt_of(l) == Some(attempt));
            // T-3669: a claim taken by the forwarder is decided by its FORWARD_INTENT line and the
            // forwarder's own tick, never closed here as an orphan (the forward may have been stored).
            if has(CLAIMED) || has(ABSENT) || has(crate::forward::FORWARD_INTENT) {
                continue;
            }
            let Some(st) = lines.iter().find(|l| l.event == "STORED" && own(l)) else { continue };
            let it = Claimed {
                conv: conv.clone(),
                msg_id: msg_id.clone(),
                sender: st.sender.clone(),
                attempt,
                digest: st.digest.clone(),
            };
            let reason = format!("attempt={attempt} orphan: claimed, but the sidecar stopped before CLAIMED; no frame left");
            if self.line_once(&it, ABSENT, &reason)? {
                closed += 1;
            }
        }
        Ok(closed)
    }

    /// Run the finalizer over every attempt still open (B13): a crash after the
    /// frame left must not leave an attempt nobody decides. An attempt older than
    /// `window_ms` gets the final check (UNCERTAIN when still unprovable).
    /// Returns how many attempts were still open.
    pub fn sweep(&self, now_ms: u64, window_ms: u64) -> usize {
        let Ok(names) = self.store.states_with_prefix("delivery-") else { return 0 };
        let mut open = 0;
        for name in names {
            let nonce = &name["delivery-".len()..];
            let Some(rec) = self.attempt(nonce) else { continue };
            // `pull` writes the attempt record before the CLAIMED lines (T-3419). An
            // attempt without them is still inside a `pull` (it writes them next) or
            // was cut off by a crash (start-up recovery closes it as an orphan);
            // either way no frame can have left, so there is nothing to decide yet.
            let claimed = rec.items.iter().all(|it| {
                self.store
                    .chain_lines(&it.conv)
                    .map(|ls| ls.iter().any(|l| l.event == CLAIMED && own(l) && l.msg_id == it.msg_id && attempt_of(l) == Some(it.attempt)))
                    .unwrap_or(false)
            });
            if !claimed {
                continue;
            }
            let still_open = rec.items.iter().any(|it| {
                !self.handed(it)
                    && !self
                        .store
                        .chain_lines(&it.conv)
                        .map(|ls| ls.iter().any(|l| l.event == ABSENT && own(l) && l.msg_id == it.msg_id && attempt_of(l) == Some(it.attempt)))
                        .unwrap_or(false)
            });
            if still_open {
                open += 1;
                let _ = self.finalize(nonce, now_ms.saturating_sub(rec.ts_ms) >= window_ms);
            }
        }
        open
    }

    /// Resolve transcripts under `root` (normally `$HOME/.claude/projects`).
    pub fn with_projects_root(mut self, root: PathBuf) -> Self {
        self.projects_root = Some(root);
        self
    }

    /// T-3669: ask this sidecar's forwarder gate, so a role message the forwarder will move is
    /// left for it.
    pub fn set_forward_gate(&self, gate: Arc<crate::forward::Gate>) {
        if let Ok(mut g) = self.forward_gate.lock() {
            *g = Some(gate);
        }
    }

    /// B-27: report each hand-over to the activity meter (S3).
    pub fn with_meter(mut self, meter: Arc<crate::meter::Meter>) -> Self {
        self.meter = Some(meter);
        self
    }

    /// Record that `session` is live and can take mail (SessionStart, Stop).
    /// PH-1 only records it; the PH-2 doorbell reads it.
    pub fn mark_ready(&self, session: &str, now_ms: u64) -> Result<(), String> {
        crate::fields::register(now_ms);
        self.store.write_state(&format!("ready-{session}"), &now_ms.to_string()).map_err(|e| e.to_string())
    }

    /// FC-5: ready only when the flag exists, parses, and is younger than
    /// `max_age_ms`. Missing, empty, unreadable or stale all read not ready.
    pub fn is_ready(&self, session: &str, now_ms: u64, max_age_ms: u64) -> bool {
        match self.store.read_state(&format!("ready-{session}")) {
            Ok(Some(s)) => match s.trim().parse::<u64>() {
                Ok(ts) => ts <= now_ms && now_ms - ts <= max_age_ms,
                Err(_) => false,
            },
            _ => false,
        }
    }

    /// Bind a session id to its transcript (the SessionStart hook does this in B10).
    pub fn register_session(&self, session: &str, transcript: &std::path::Path) -> Result<(), String> {
        let p = transcript.to_str().ok_or("transcript path is not UTF-8")?;
        self.store.write_state(&format!("session-{session}"), p).map_err(|e| e.to_string())
    }

    pub fn transcript_of(&self, session: &str) -> Option<PathBuf> {
        if let Some(p) = self.store.read_state(&format!("session-{session}")).ok().flatten() {
            return Some(PathBuf::from(p.trim_end()));
        }
        // `<root>/<encoded cwd>/<session>.jsonl`; the session id is a checked name.
        let root = self.projects_root.as_ref()?;
        let file = format!("{session}.jsonl");
        std::fs::read_dir(root)
            .ok()?
            .filter_map(|e| e.ok())
            .map(|e| e.path().join(&file))
            .find(|p| p.is_file())
    }

    /// T-3708 (V-8): ids of the messages that may be offered now (stored, not handed over).
    pub fn pending_ids(&self) -> Vec<String> {
        self.candidates().into_iter().map(|c| c.msg_id).collect()
    }

    /// Everything that may be offered now, in delivery order (urgent first, then
    /// oldest first).
    fn candidates(&self) -> Vec<Candidate> {
        let mut out = vec![];
        let forward_gate = self.forward_gate.lock().ok().and_then(|g| g.clone());
        for conv in self.store.conversations() {
            if NOT_MAIL.contains(&conv.as_str()) {
                continue;
            }
            let Ok(lines) = self.store.chain_lines(&conv) else { continue };
            let bound = forward_gate.is_some() && self.bound_session(&conv).is_some();
            for st in lines.iter().filter(|l| l.event == "STORED" && own(l)) {
                let mine = |ev: &'static str| {
                    lines
                        .iter()
                        .filter(move |l| l.event == ev && own(l) && l.msg_id == st.msg_id && l.sender == st.sender)
                };
                if mine(HANDED_OVER).next().is_some() || mine("REFUSED").next().is_some() {
                    continue;
                }
                // T-3669 (ARC4 7.2.c): a copy with an open forward intent or a stored forward is
                // never handed over here. (Its claim already keeps it out; this says so by name.)
                if crate::forward::blocks_delivery(&lines, &st.msg_id, &st.sender) {
                    continue;
                }
                // T-3362 (AL-36, FCW-141): a message beyond a gap in its sender's numbers is not
                // offered until the gap is filled or the wait is over.
                if crate::seqwin::blocks_delivery(&self.store, &lines, &st.msg_id, &st.sender) {
                    continue;
                }
                // T-3669: forwarding is on and the lease names another agent as main: this role
                // message is the forwarder's to move, not this agent's session's to take.
                if let Some(gate) = &forward_gate
                    && gate.reserved(&self.store, crate::store::now_ms(), bound, &lines, st)
                {
                    continue;
                }
                let Ok(attempts) = self.store.claims_for(&st.msg_id) else { continue };
                let closed: BTreeSet<u32> = mine(ABSENT).filter_map(attempt_of).collect();
                if attempts.iter().any(|a| !closed.contains(a)) {
                    continue; // an attempt is open: never a second frame (FC-4)
                }
                // A record that fails its checksum is quarantined by the read and skipped.
                let Ok((_, payload)) = self.store.read_record(&conv, st.seq, &st.msg_id) else { continue };
                let Ok(msg) = wire::parse_payload(&payload) else { continue };
                if msg.from != st.sender || msg.msg_id != st.msg_id {
                    let _ = self.store.attention(
                        "record-mismatch",
                        &format!("{conv}/{}: stored payload does not match its chain line", st.msg_id),
                    );
                    continue;
                }
                // T-3703 (FCW-200, E-39.6): a key revoked since STORED: REFUSED now, with its notice, and out of
                // the pending set, so no ring or watchdog line names it afterwards.
                if crate::revocation::revoked_from(&self.store, &msg.from) {
                    crate::revocation::refuse_stored_now(&self.store, self.sender.as_deref());
                    continue;
                }
                // Second run of the receiver checks (7.1).
                let assessment = self.policy.assess(&msg);
                if assessment.withheld.is_some() {
                    continue;
                }
                out.push(Candidate {
                    conv: conv.clone(),
                    msg_id: st.msg_id.clone(),
                    sender: st.sender.clone(),
                    digest: st.digest.clone(),
                    seq: st.seq,
                    next_attempt: attempts.last().copied().unwrap_or(0) + 1,
                    note: crate::seqwin::mark(&lines, &st.msg_id, &st.sender),
                    msg,
                    assessment,
                });
            }
        }
        out.sort_by_key(|c| (!c.assessment.urgent, c.msg.ts_ms, c.seq));
        out
    }

    /// K-34 (T-3694, AL-13 step 1): every stored message not yet handed over, refused or
    /// withheld, with its STORED time and urgency, for the waiting-mail signal. P-5 (T-3695):
    /// mail of a conversation bound to an exact session is that session's (FCW-64: never
    /// counted); everything else is role mail, read by whichever session holds main. Under
    /// the `withhold-all` rollback the bound mail is withheld again, so it counts again
    /// (nothing withheld is silent, ARC4 7.1.a).
    /// A message whose STORED line has no time counts from `now_ms` (never older than it is).
    pub fn waiting_mail(&self, now_ms: u64) -> Vec<crate::mail_waiting::Waiting> {
        let all = self.withhold_all();
        self.candidates()
            .into_iter()
            .map(|c| {
                let stored_ms = self
                    .store
                    .chain_lines(&c.conv)
                    .ok()
                    .and_then(|ls| ls.into_iter().find(|l| l.event == "STORED" && own(l) && l.msg_id == c.msg_id))
                    .and_then(|l| l.ts_ms)
                    .unwrap_or(now_ms);
                let role = all || self.bound_session(&c.conv).is_none();
                crate::mail_waiting::Waiting { id: format!("{}/{}", c.conv, c.msg_id), stored_ms, role, urgent: c.assessment.urgent }
            })
            .collect()
    }

    /// The latest time any session of this agent marked itself ready, if a flag
    /// is still fresh (FC-5). A session that ended cleared its flag (`unready`).
    pub fn ready_since(&self, now_ms: u64) -> Option<u64> {
        let names = self.store.states_with_prefix("ready-").ok()?;
        names
            .iter()
            .filter_map(|n| self.store.read_state(n).ok().flatten())
            .filter_map(|s| s.trim().parse::<u64>().ok())
            .filter(|ts| *ts <= now_ms && now_ms - ts <= READY_MAX_AGE_MS)
            .max()
    }

    /// A session ended (SessionEnd hook): it is no longer ready.
    pub fn mark_unready(&self, session: &str) -> Result<(), String> {
        self.store.remove_state(&format!("ready-{session}")).map_err(|e| e.to_string())
    }

    /// R-44.e, receiver side, run once per tick (PH-2 row P2). Only this side
    /// knows when its agent became ready, so only it can tell the sender that a
    /// step it owns is overdue while the agent is alive: a stored message not
    /// handed over within the handover deadline after the agent became ready,
    /// or a handed-over message not answered within the answer deadline while
    /// the agent is ready. Each notice is sent once per message and step, and
    /// recorded on this chain after it is queued (a failed queue retries next
    /// tick). Returns how many notices were queued.
    pub fn check_overdue(&self, now_ms: u64, d: &crate::deadline::Deadlines) -> usize {
        use crate::deadline::{OVERDUE_ANSWER, OVERDUE_HANDOVER};
        let (Some(sender), Some(ready_at)) = (self.sender.as_ref(), self.ready_since(now_ms)) else {
            return 0;
        };
        let mut sent = 0;
        let mut notify = |conv: &str, msg: &Msg, digest: &str, step: &str, urgent: bool| {
            let done = self
                .store
                .chain_lines(conv)
                .map(|ls| ls.iter().any(|l| l.event == step && own(l) && l.msg_id == msg.msg_id))
                .unwrap_or(true);
            if done {
                return;
            }
            let Ok(st) = crate::pull::build_stage(&self.store, sender.fingerprint(), &self.agent, msg, step) else { return };
            if sender.post_stage(&msg.from_agent, &st).is_err() {
                return;
            }
            let id = msg.msg_id.clone();
            let ev = step.to_owned();
            let _ = self.store.append_event_unless(conv, step, &msg.msg_id, &msg.from, digest, LineExtra::default(), move |ls| {
                ls.iter().any(|l| l.event == ev && own(l) && l.msg_id == id)
            });
            // R-37: an urgent message unhandled past its deadline is an alarm at
            // once; a routine one only accumulates (its notice and the list).
            if urgent {
                let _ = self.store.attention(
                    crate::deadline::URGENT_OVERDUE,
                    &format!("{conv}/{} from {}: urgent, {step}", msg.msg_id, crate::pull::shown(&msg.from_agent)),
                );
            }
            sent += 1;
        };
        // Not handed over: counted from the later of storing and becoming ready.
        for c in self.candidates() {
            let stored_at = self
                .store
                .chain_lines(&c.conv)
                .ok()
                .and_then(|ls| ls.into_iter().find(|l| l.event == "STORED" && own(l) && l.msg_id == c.msg_id))
                .and_then(|l| l.ts_ms)
                .unwrap_or(now_ms);
            // T-3708 (E-59, r2 MAJOR 2): the later of storing and readiness is the younger of the two jump-corrected
            // ages; ordering the two wall stamps directly is wrong across a backward jump
            let age = crate::fields::age_ms(stored_at, now_ms).min(crate::fields::age_ms(ready_at, now_ms));
            if age > d.handover(c.assessment.urgent) {
                notify(&c.conv, &c.msg, &c.digest, OVERDUE_HANDOVER, c.assessment.urgent);
            }
        }
        // Not answered: handed over, no reply from this side, past the deadline.
        for conv in self.store.conversations() {
            if NOT_MAIL.contains(&conv.as_str()) {
                continue;
            }
            let Ok(lines) = self.store.chain_lines(&conv) else { continue };
            for h in lines.iter().filter(|l| l.event == HANDED_OVER && own(l)) {
                if lines.iter().any(|l| l.event == "REPLIED" && own(l) && l.msg_id == h.msg_id) {
                    continue;
                }
                let Some(st) = lines.iter().find(|l| l.event == "STORED" && own(l) && l.msg_id == h.msg_id) else { continue };
                let Ok((_, payload)) = self.store.read_record(&conv, st.seq, &h.msg_id) else { continue };
                let Ok(msg) = wire::parse_payload(&payload) else { continue };
                let urgent = self.policy.assess(&msg).urgent;
                let handed_at = h.ts_ms.unwrap_or(now_ms);
                if crate::fields::age_ms(handed_at, now_ms) > d.answer(urgent) {
                    notify(&conv, &msg, &st.digest, OVERDUE_ANSWER, urgent);
                }
            }
        }
        sent
    }

    /// Every message this store holds that was stored and never handed over or
    /// refused, whatever its state (held, withheld, an open attempt): what a drain
    /// keeps (PH-2 row P4). Each record is re-read and its digest compared; a
    /// record that fails is reported, never counted as kept.
    pub fn drain_inventory(&self) -> DrainInventory {
        use sha2::{Digest, Sha256};
        let mut inv = DrainInventory::default();
        for conv in self.store.conversations() {
            if NOT_MAIL.contains(&conv.as_str()) {
                continue;
            }
            let Ok(lines) = self.store.chain_lines(&conv) else {
                inv.unreadable.push(format!("{conv}: chain unreadable"));
                continue;
            };
            for st in lines.iter().filter(|l| l.event == "STORED" && own(l)) {
                let done = lines.iter().any(|l| {
                    own(l) && l.msg_id == st.msg_id && l.sender == st.sender && (l.event == HANDED_OVER || l.event == "REFUSED")
                }) || crate::forward::state(&lines, &st.msg_id, &st.sender) == crate::forward::State::Forwarded;
                if done {
                    continue;
                }
                inv.listed += 1;
                let ok = match self.store.read_record(&conv, st.seq, &st.msg_id) {
                    Ok((_, payload)) => {
                        let d: String = Sha256::digest(&payload).iter().map(|b| format!("{b:02x}")).collect();
                        d == st.digest
                    }
                    Err(_) => false,
                };
                if ok {
                    inv.kept.push(DrainItem { conv: conv.clone(), msg_id: st.msg_id.clone(), from: st.sender.clone(), seq: st.seq, digest: st.digest.clone() });
                } else {
                    inv.unreadable.push(format!("{conv}/{}: record missing or digest mismatch", st.msg_id));
                }
            }
        }
        inv
    }

    /// B-16 (06 AL-5 step 1): what the doorbell may ring for — every candidate (STORED,
    /// not handed over, no open claim, not withheld), with its STORED and last pull
    /// time moved onto `now_mono` (`now_ms` is the wall clock the chain lines carry),
    /// its attempts and the session its conversation is bound to.
    pub fn doorbell_pending(&self, now_ms: u64, now_mono: u64) -> Vec<crate::doorbell::Msg> {
        let to_mono = |t: u64| now_mono.saturating_sub(now_ms.saturating_sub(t));
        self.candidates()
            .into_iter()
            .map(|c| {
                let lines = self.store.chain_lines(&c.conv).unwrap_or_default();
                let mine = |ev: &str| lines.iter().filter(|l| l.event == ev && own(l) && l.msg_id == c.msg_id).filter_map(|l| l.ts_ms).collect::<Vec<_>>();
                let stored = mine("STORED").first().copied().unwrap_or(now_ms);
                let last_pull = mine(CLAIMED).into_iter().max();
                let typed = mine(crate::doorbell::ATTEMPTED).len() as u32;
                crate::doorbell::Msg {
                    id: c.msg_id.clone(),
                    conv: c.conv.clone(),
                    urgent: c.assessment.urgent,
                    stored_mono: to_mono(stored),
                    last_pull_mono: last_pull.map(to_mono),
                    attempts: (c.next_attempt - 1) + typed,
                    bound: self.bound_session(&c.conv),
                }
            })
            .collect()
    }

    /// B-16: was `msg_id` handed over (own HANDED_OVER line in any conversation)?
    pub fn is_handed(&self, msg_id: &str) -> bool {
        self.store.conversations().iter().filter(|c| !NOT_MAIL.contains(&c.as_str())).any(|c| {
            self.store.chain_lines(c).map(|ls| ls.iter().any(|l| l.event == HANDED_OVER && own(l) && l.msg_id == msg_id)).unwrap_or(false)
        })
    }

    /// B-16 (06 AL-6 step 11, OBS-10): the local ATTEMPTED stage of a typed line, with
    /// `via` and the ring id. Never HANDED_OVER: only the evidence check writes that (E-4).
    pub fn mark_stage(&self, msg_id: &str, stage: &str, reason: &str) -> Result<bool, String> {
        for conv in self.store.conversations() {
            if NOT_MAIL.contains(&conv.as_str()) {
                continue;
            }
            let Ok(lines) = self.store.chain_lines(&conv) else { continue };
            let Some(st) = lines.iter().find(|l| l.event == "STORED" && own(l) && l.msg_id == msg_id) else { continue };
            let extra = LineExtra { reason: Some(reason.to_owned()), ..Default::default() };
            let once = stage == crate::doorbell::HANDOVER_UNCONFIRMED;
            return self
                .store
                .append_event_unless(&conv, stage, msg_id, &st.sender, &st.digest, extra, |ls| once && ls.iter().any(|l| l.event == stage && l.msg_id == msg_id))
                .map(|s| s.is_some())
                .map_err(|e| e.to_string());
        }
        Err(format!("{msg_id}: no STORED line"))
    }

    /// Messages that would be offered now (for status and tests).
    pub fn pending(&self) -> Vec<String> {
        self.candidates().into_iter().map(|c| c.msg_id).collect()
    }

    /// P-5 (T-3695, ARC4 7.1.a, R-62): bind conversation `conv` to the exact session `session`.
    /// A conversation is bound at creation and never re-bound here: the first binding wins
    /// (`Ok(false)` when one exists). Called when a session sends or replies in a conversation
    /// and when a message of it is handed over to a session. A pseudo session (the `claim` op's)
    /// or a name the store cannot hold binds nothing.
    pub fn bind(&self, conv: &str, session: &str) -> Result<bool, String> {
        if session == CLAIM_OP_SESSION || NOT_MAIL.contains(&conv) {
            return Ok(false);
        }
        let name = format!("{BOUND_PREFIX}{conv}");
        if self.store.read_state(&name).map_err(|e| e.to_string())?.is_some() {
            return Ok(false);
        }
        self.store.write_state(&name, session).map_err(|e| e.to_string())?;
        Ok(true)
    }

    /// The exact session conversation `conv` is bound to, if any (P-5). Mail of a bound
    /// conversation is exact-instance (conversation) mail; any other mail is role mail.
    pub fn bound_session(&self, conv: &str) -> Option<String> {
        let s = self.store.read_state(&format!("{BOUND_PREFIX}{conv}")).ok()??;
        let s = s.trim();
        (!s.is_empty()).then(|| s.to_owned())
    }

    /// Rollback of P-5 (T-3695) in one step: the flag file `<store>/withhold-all` restores the
    /// built T-3654 pull, which withholds all mail from a non-main session. A flag that cannot
    /// be read counts as set: the rollback fails toward holding, never toward a wrong copy.
    pub fn withhold_all(&self) -> bool {
        match std::fs::symlink_metadata(self.store.dir().join(WITHHOLD_ALL_FLAG)) {
            Ok(_) => true,
            Err(e) => e.kind() != std::io::ErrorKind::NotFound,
        }
    }

    /// The hook's call at a tool call: claim and frame what is deliverable.
    pub fn pull(&self, session: &str, hook: &str, tool_use_id: Option<&str>) -> Result<Pulled, String> {
        self.pull_scoped(session, hook, tool_use_id, false)
    }

    /// P-5 (T-3695): the pull of a session that is not main. Only mail of conversations bound
    /// to `session` is offered; role mail stays stored for main.
    pub fn pull_bound(&self, session: &str, hook: &str, tool_use_id: Option<&str>) -> Result<Pulled, String> {
        self.pull_scoped(session, hook, tool_use_id, true)
    }

    fn pull_scoped(&self, session: &str, hook: &str, tool_use_id: Option<&str>, only_bound: bool) -> Result<Pulled, String> {
        // Read now, never cached (SI-23).
        if !policy::delivery_enabled(&self.store) {
            return Ok(Pulled::Nothing { why: "delivery-off" });
        }
        // Drained (PH-2 row P4): the kept messages stay kept; nothing leaves.
        if !policy::receiving_enabled(&self.store) {
            return Ok(Pulled::Nothing { why: "drained" });
        }
        let mut cands = self.candidates();
        if only_bound {
            cands.retain(|c| self.bound_session(&c.conv).as_deref() == Some(session));
        }
        if cands.is_empty() {
            return Ok(Pulled::Nothing { why: "none-pending" });
        }
        let nonce = wire::mint_msg_id();
        let now_ms = crate::store::now_ms();
        let mut won: Vec<&Candidate> = vec![];
        let mut size = 400usize;
        let mut waiting = 0usize;
        for c in &cands {
            let add = c.msg.body.len() + 300;
            if !won.is_empty() && size + add > frame::FRAME_CAP {
                waiting += 1;
                continue;
            }
            match self.store.claim(&c.msg_id, c.next_attempt, &nonce, now_ms / 1000) {
                Ok(ClaimOutcome::Won) => {
                    size += add;
                    won.push(c);
                    kp(KillPoint::AfterClaim)?;
                }
                Ok(ClaimOutcome::Held) => {} // another pull has it
                Err(e) => {
                    let _ = self.store.attention("claim-failed", &format!("{}: {e}", c.msg_id));
                }
            }
        }
        if won.is_empty() {
            return Ok(Pulled::Nothing { why: "none-pending" });
        }
        let rec = AttemptRecord {
            nonce: nonce.clone(),
            session: session.to_owned(),
            hook: hook.to_owned(),
            tool_use_id: tool_use_id.map(str::to_owned),
            ts_ms: now_ms,
            items: won
                .iter()
                .map(|c| Claimed {
                    conv: c.conv.clone(),
                    msg_id: c.msg_id.clone(),
                    sender: c.sender.clone(),
                    attempt: c.next_attempt,
                    digest: c.digest.clone(),
                })
                .collect(),
        };
        // The claims are taken; if what follows fails, they stay open and block a
        // second frame (fail closed) and the operator is told.
        let json = serde_json::to_string(&rec).map_err(|e| e.to_string())?;
        if let Err(e) = self.store.write_state(&format!("delivery-{nonce}"), &json) {
            let _ = self.store.attention("attempt-unrecorded", &format!("nonce {nonce}: {e}; claims stay open"));
            return Err(format!("attempt record: {e}"));
        }
        kp(KillPoint::AfterRecord)?;
        for c in &won {
            let extra = LineExtra { reason: Some(attempt_reason(c.next_attempt, &nonce)), ..Default::default() };
            if let Err(e) = self.store.append_event_unless(&c.conv, CLAIMED, &c.msg_id, &c.sender, &c.digest, extra, |_| false) {
                let _ = self.store.attention("claim-unlogged", &format!("{}: {e}", c.msg_id));
                return Err(format!("CLAIMED not recorded: {e}"));
            }
        }
        kp(KillPoint::AfterClaimed)?;
        let items: Vec<Item<'_>> = won.iter().map(|c| Item { msg: &c.msg, assessment: &c.assessment, note: c.note.as_deref() }).collect();
        let frame = frame::build(&items, &nonce, waiting);
        Ok(Pulled::Frame { frame, waiting })
    }

    /// Claim one message by id (the `claim` op): the atomic claim alone.
    pub fn claim_one(&self, msg_id: &str) -> Result<(u32, String), String> {
        if !policy::delivery_enabled(&self.store) {
            return Err("delivery-off".into());
        }
        if !policy::receiving_enabled(&self.store) {
            return Err("drained".into());
        }
        let c = self
            .candidates()
            .into_iter()
            .find(|c| c.msg_id == msg_id)
            .ok_or("not-deliverable")?;
        let nonce = wire::mint_msg_id();
        let now_ms = crate::store::now_ms();
        match self.store.claim(&c.msg_id, c.next_attempt, &nonce, now_ms / 1000) {
            Ok(ClaimOutcome::Won) => {}
            Ok(ClaimOutcome::Held) => return Err("held".into()),
            Err(e) => return Err(e.to_string()),
        }
        let rec = AttemptRecord {
            nonce: nonce.clone(),
            session: CLAIM_OP_SESSION.into(),
            hook: "claim".into(),
            tool_use_id: None,
            ts_ms: now_ms,
            items: vec![Claimed {
                conv: c.conv.clone(),
                msg_id: c.msg_id.clone(),
                sender: c.sender.clone(),
                attempt: c.next_attempt,
                digest: c.digest.clone(),
            }],
        };
        let json = serde_json::to_string(&rec).map_err(|e| e.to_string())?;
        self.store.write_state(&format!("delivery-{nonce}"), &json).map_err(|e| e.to_string())?;
        let extra = LineExtra { reason: Some(attempt_reason(c.next_attempt, &nonce)), ..Default::default() };
        self.store
            .append_event_unless(&c.conv, CLAIMED, &c.msg_id, &c.sender, &c.digest, extra, |_| false)
            .map_err(|e| e.to_string())?;
        Ok((c.next_attempt, nonce))
    }

    pub fn attempt(&self, nonce: &str) -> Option<AttemptRecord> {
        let s = self.store.read_state(&format!("delivery-{nonce}")).ok()??;
        serde_json::from_str(&s).ok()
    }

    /// Decide an attempt from the registered transcript of its session.
    /// `final_check`: the finalizer's last look; absence without a completeness
    /// point then becomes UNCERTAIN.
    pub fn finalize(&self, nonce: &str, final_check: bool) -> Result<Verdict, String> {
        let rec = self.attempt(nonce).ok_or("unknown nonce")?;
        let transcript = self.transcript_of(&rec.session);
        let ev = match &transcript {
            Some(p) => claude::find(p, &frame::header_prefix(nonce), rec.tool_use_id.as_deref()),
            None => Evidence::Unreadable(format!("no transcript registered for session {}", rec.session)),
        };
        match ev {
            Evidence::Found { line, uuid, .. } => {
                kp(KillPoint::BeforeHandedOver)?;
                for it in &rec.items {
                    let reason = handed_over_reason(it.attempt, nonce, transcript.as_deref(), line, uuid.as_deref());
                    self.line_once(it, HANDED_OVER, &reason)?;
                    self.report_handed_over(it);
                    if let Some(m) = &self.meter {
                        m.on_handed_over(&rec.session, &it.conv);
                    }
                    // P-5: the conversation is now this session's (first binding wins).
                    if let Err(e) = self.bind(&it.conv, &rec.session) {
                        let _ = self.store.attention("bind-failed", &format!("{}: not bound to {}: {e}", it.conv, rec.session));
                    }
                }
                Ok(Verdict::HandedOver)
            }
            Evidence::Absent { complete: true } => {
                kp(KillPoint::BeforeAbsent)?;
                for it in &rec.items {
                    if !self.handed(it) {
                        self.line_once(it, ABSENT, &attempt_reason(it.attempt, nonce))?;
                    }
                }
                Ok(Verdict::Absent)
            }
            Evidence::Unreadable(why) => {
                self.uncertain(&rec, nonce, &why)?;
                Ok(Verdict::Uncertain(why))
            }
            Evidence::Absent { complete: false } if final_check => {
                let why = "no evidence and no completeness point: the hand-over cannot be proven either way".to_owned();
                self.uncertain(&rec, nonce, &why)?;
                Ok(Verdict::Uncertain(why))
            }
            Evidence::Absent { complete: false } => Ok(Verdict::Pending),
        }
    }

    fn handed(&self, it: &Claimed) -> bool {
        self.store
            .chain_lines(&it.conv)
            .map(|ls| ls.iter().any(|l| l.event == HANDED_OVER && own(l) && l.msg_id == it.msg_id))
            .unwrap_or(false)
    }

    fn uncertain(&self, rec: &AttemptRecord, nonce: &str, why: &str) -> Result<(), String> {
        for it in &rec.items {
            if self.handed(it) {
                continue;
            }
            if self.line_once(it, UNCERTAIN, &attempt_reason(it.attempt, nonce))? {
                let _ = self.store.attention(
                    "hand-over-uncertain",
                    &format!("{}/{} attempt {}: {why}; the attempt stays open", it.conv, it.msg_id, it.attempt),
                );
            }
        }
        Ok(())
    }

    /// Append `event` for this attempt unless already there. True when written.
    fn line_once(&self, it: &Claimed, event: &'static str, reason: &str) -> Result<bool, String> {
        let attempt = it.attempt;
        let id = it.msg_id.clone();
        let extra = LineExtra { reason: Some(reason.to_owned()), ..Default::default() };
        self.store
            .append_event_unless(&it.conv, event, &it.msg_id, &it.sender, &it.digest, extra, move |ls| {
                ls.iter().any(|l| {
                    l.event == event
                        && own(l)
                        && l.msg_id == id
                        && (event == HANDED_OVER || attempt_of(l) == Some(attempt))
                })
            })
            .map(|r| r.is_some())
            .map_err(|e| format!("{event} not recorded: {e}"))
    }

    fn report_handed_over(&self, it: &Claimed) {
        let Some(sender) = &self.sender else { return };
        let Ok(lines) = self.store.chain_lines(&it.conv) else { return };
        let Some(st) = lines.iter().find(|l| l.event == "STORED" && own(l) && l.msg_id == it.msg_id) else { return };
        let Some(line) = lines.iter().find(|l| l.event == HANDED_OVER && own(l) && l.msg_id == it.msg_id) else { return };
        let Ok((_, payload)) = self.store.read_record(&it.conv, st.seq, &it.msg_id) else { return };
        let Ok(msg) = wire::parse_payload(&payload) else { return };
        let head = self.store.chain_head(&it.conv).unwrap_or_default();
        let stage = Stage {
            from: sender.fingerprint().to_owned(),
            from_agent: self.agent.clone(),
            to_agent: msg.from_agent.clone(),
            conv: it.conv.clone(),
            msg_id: it.msg_id.clone(),
            stage: HANDED_OVER.into(),
            ts_ms: line.ts_ms.unwrap_or(0) as i64,
            chain_head: head,
            detail: None,
        };
        if let Err(e) = sender.post_stage(&msg.from_agent, &stage) {
            let _ = self.store.attention("stage-not-queued", &format!("HANDED_OVER for {}: {e}", it.msg_id));
        }
    }

    /// Open attempts per message (for status): msg_id -> attempts not closed.
    pub fn open_attempts(&self) -> BTreeMap<String, Vec<u32>> {
        let mut out = BTreeMap::new();
        for conv in self.store.conversations() {
            let Ok(lines) = self.store.chain_lines(&conv) else { continue };
            for l in lines.iter().filter(|l| l.event == CLAIMED && own(l)) {
                let Some(a) = attempt_of(l) else { continue };
                let closed = lines.iter().any(|x| {
                    own(x)
                        && x.msg_id == l.msg_id
                        && (x.event == HANDED_OVER || (x.event == ABSENT && attempt_of(x) == Some(a)))
                });
                if !closed {
                    out.entry(l.msg_id.clone()).or_insert_with(Vec::new).push(a);
                }
            }
        }
        out
    }
}
