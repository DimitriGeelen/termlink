//! Forward-once of role mail to the main behind another sidecar (T-3669, P-30 / B-20; ARC4 7).
//!
//! A sidecar Y holds role mail while the project's main lease names a session of ANOTHER agent
//! X. Left alone that mail waits at Y for a main that never reads Y's inbox. The forwarder
//! passes it on exactly once:
//!
//! 1. the message is STORED at Y (Y's promise, stays true);
//! 2. Y takes the message's delivery claim (the same atomic claim a hand-over takes, so a
//!    message is never both handed over at Y and forwarded);
//! 3. Y writes the forward INTENT durably (E-165: no intent, no forward);
//! 4. Y posts a [`wire::Forward`] envelope, signed by Y, carrying the original post unchanged,
//!    to X's inbox on the home hub;
//! 5. the hub stored it: Y's copy is FORWARDED, final at Y, never handed over at Y.
//!
//! What is never forwarded (ARC4 7.2.d): mail of a conversation bound to an exact session,
//! a message that itself arrived as a forward (hop rule), and anything while the lease is
//! unknown, stale, vacant or held by this agent. In those cases delivery at Y is unchanged
//! and [`Forwarder::last`] says why.
//!
//! OFF unless `<store>/forward-on` exists (one-step rollback: remove the file and role mail
//! waits at the non-main copy again, shown by the waiting-mail signal K-34). ACCEPTING a
//! forward at X is not behind the flag: a forward that is refused or ignored would be mail
//! lost after the forwarder marked it final.
//!
//! Notices: VIA to the sender after a stored forward; FORWARD_STALE from a receiver that no
//! longer holds main to the forwarder, which reopens its copy (operator ruling A, 2026-12-08).
//! A post with no answer is retried with the same id until the hub answers; past
//! [`FORWARD_DEADLINE_MS`] it is UNCERTAIN, shown, and still never offered here.

use crate::lease::HolderRead;
use crate::policy::Policy;
use crate::send::{ForwardPost, Sender};
use crate::store::{ChainLine, ClaimOutcome, LineExtra, Store};
use crate::wire::{self, Signed};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

/// The switch: forwarding runs only while this file exists in the store directory.
pub const FORWARD_ON_FLAG: &str = "forward-on";
/// Chain events (all on the message's own conversation chain, written by this store).
pub const FORWARD_INTENT: &str = "FORWARD_INTENT";
pub const FORWARDED: &str = "FORWARDED";
pub const FORWARD_ABORTED: &str = "FORWARD_ABORTED";
/// At the receiving main: this message arrived inside a forward envelope.
pub const FORWARD_IN: &str = "FORWARD_IN";
/// At a receiver that is not (or no longer) main: a forward arrived for a lease it does not hold.
pub const FORWARD_STALE: &str = "FORWARD_STALE";
/// Notice from the forwarder to the sender: which main got the message (ARC4 7.2.c).
pub const VIA: &str = "VIA";
/// At the forwarder: a forward whose post has had no stored answer for [`FORWARD_DEADLINE_MS`].
/// Shown to the operator; the copy is still never offered here (ARC4 7.2.e, FCW-71).
pub const FORWARD_UNCERTAIN: &str = "FORWARD_UNCERTAIN";
/// The operator settled an UNCERTAIN forward by hand (`admin forward-settle`); the reason says how.
pub const FORWARD_SETTLED: &str = "FORWARD_SETTLED";
/// How long a forward post may stay without a stored answer before it is UNCERTAIN (E-35.6: 1 min).
pub const FORWARD_DEADLINE_MS: u64 = 60_000;
/// At the forwarder: a forwarded copy reopened because its target no longer held main.
pub const FORWARD_READMIT: &str = "FORWARD_READMIT";
/// A message id reopened this often is delivered at the forwarder and not forwarded again
/// (the hop limit, PN-17 / ARC4 7.3.a).
pub const MAX_READMITS: usize = 3;
/// A forward that the hub refuses, or that cannot be posted, is tried this often; then the
/// message is delivered at this copy and shown, never left moving between "claimed" and "given up".
pub const MAX_ABORTS: usize = 3;
/// E-143: how long a stored forward may be without its VIA notice before that is shown.
pub const VIA_OVERDUE_MS: u64 = 5 * 60 * 1000;
/// State prefix under which the original post's signature is kept for a stored message.
pub const ORIG_PREFIX: &str = "orig-";
const NONCE: &str = "forward";

/// Where the forward of one message stands at this sidecar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// Never forwarded, or the last forward was aborted before anything could have left.
    None,
    /// An intent is written and the post is not yet known to be stored.
    Open { attempt: u32, to_agent: String, generation: u64 },
    /// The hub stored the forward: final at this copy.
    Forwarded,
}

fn own(l: &ChainLine) -> bool {
    l.peer_ts_ms.is_none()
}

fn word<'a>(reason: &'a str, key: &str) -> Option<&'a str> {
    reason.split_whitespace().find_map(|w| w.strip_prefix(key))
}

/// The forward state of `(msg_id, sender)` from its conversation's chain lines.
pub fn state(lines: &[ChainLine], msg_id: &str, sender: &str) -> State {
    let last = lines
        .iter()
        .rev()
        .find(|l| own(l) && l.msg_id == msg_id && l.sender == sender && [FORWARD_INTENT, FORWARDED, FORWARD_ABORTED, FORWARD_READMIT].contains(&l.event.as_str()));
    match last {
        None => State::None,
        Some(l) if l.event == FORWARDED => State::Forwarded,
        Some(l) if l.event == FORWARD_ABORTED || l.event == FORWARD_READMIT => State::None,
        Some(l) => {
            let r = l.reason.as_deref().unwrap_or("");
            match (word(r, "attempt=").and_then(|a| a.parse().ok()), word(r, "to="), word(r, "gen=").and_then(|g| g.parse().ok())) {
                (Some(attempt), Some(to), Some(generation)) => State::Open { attempt, to_agent: to.to_owned(), generation },
                // an intent line this code cannot read is treated as forwarded: never offered here
                _ => State::Forwarded,
            }
        }
    }
}

/// The newest stored forward of `(msg_id, sender)`: (attempt, target agent, generation, forward id).
pub fn forwarded_to(lines: &[ChainLine], msg_id: &str, sender: &str) -> Option<(u32, String, u64, String)> {
    let l = lines.iter().rev().find(|l| own(l) && l.event == FORWARDED && l.msg_id == msg_id && l.sender == sender)?;
    let r = l.reason.as_deref()?;
    Some((word(r, "attempt=")?.parse().ok()?, word(r, "to=")?.to_owned(), word(r, "gen=")?.parse().ok()?, word(r, "id=")?.to_owned()))
}

/// How often this copy was reopened after a FORWARD_STALE.
pub fn readmits(lines: &[ChainLine], msg_id: &str, sender: &str) -> usize {
    lines.iter().filter(|l| own(l) && l.event == FORWARD_READMIT && l.msg_id == msg_id && l.sender == sender).count()
}

/// How often a forward of this copy was given up before anything left (hub refusal, nothing posted).
pub fn aborts(lines: &[ChainLine], msg_id: &str, sender: &str) -> usize {
    lines.iter().filter(|l| own(l) && l.event == FORWARD_ABORTED && l.msg_id == msg_id && l.sender == sender).count()
}

/// True when the operator settled an UNCERTAIN forward of this copy as "not at the main".
pub fn settled_local(lines: &[ChainLine], msg_id: &str, sender: &str) -> bool {
    lines.iter().any(|l| own(l) && l.event == FORWARD_SETTLED && l.msg_id == msg_id && l.sender == sender && l.reason.as_deref().is_some_and(|r| r.split_whitespace().any(|w| w == "as=local")))
}

/// T-3359 (operator, 2026-12-10: a non-main never takes role mail; with no main one is elected):
/// with forwarding AND the election on, role mail waits for the main. It is handed over at
/// this agent only while this agent holds main, and the forwarder never gives a message up to a
/// local hand-over after failed or stale forwards: it keeps trying, with a back-off, and says
/// so. With the election off the T-3669 behaviour stands (the fallback hand-over).
pub fn waits_for_main(store: &Store) -> bool {
    enabled(store) && crate::election::on(store)
}

/// How long the forwarder waits after `aborts` failed posts before the next try, when role
/// mail waits for the main: 30 s, doubling, at most 15 min.
pub fn retry_after_ms(aborts: usize) -> u64 {
    let over = aborts.saturating_sub(MAX_ABORTS).min(5) as u32;
    (30_000u64 << over).min(15 * 60_000)
}

/// Why this copy is delivered at this sidecar and is not the forwarder's to move; `None` when
/// the forwarder decides it. One rule for both sides: the forwarder skips what this names, and
/// the hand-over leaves alone what it does not (see `reserved`).
pub fn local_reason(store: &Store, bound: bool, lines: &[ChainLine], st: &ChainLine) -> Option<&'static str> {
    if bound {
        return Some("the conversation is bound to an exact session (never forwarded)");
    }
    if arrived_as_forward(lines, &st.msg_id, &st.sender) {
        return Some("it arrived as a forward (a forward is never forwarded)");
    }
    let waits = waits_for_main(store);
    if !waits && readmits(lines, &st.msg_id, &st.sender) >= MAX_READMITS {
        return Some("reopened three times after stale forwards: delivered here");
    }
    if !waits && aborts(lines, &st.msg_id, &st.sender) >= MAX_ABORTS {
        return Some("three forwards could not be posted: delivered here");
    }
    if settled_local(lines, &st.msg_id, &st.sender) {
        return Some("the operator settled its uncertain forward as not delivered: delivered here");
    }
    if !matches!(store.read_state(&orig_name(&st.msg_id, &st.digest)), Ok(Some(_))) {
        return Some("its original signature was not kept (stored before forwarding existed)");
    }
    None
}

/// True when the hand-over at this sidecar must leave this stored role message alone because
/// the forwarder will move it: forwarding is on, a fresh lease names ANOTHER agent as main, and
/// nothing makes the copy local. Without this the agent's own session, which pulls at every tool
/// call, takes role mail before the forwarder's next tick and nothing is ever forwarded. On an
/// unknown, stale or vacant lease, or with the switch off, nothing is reserved (delivered here
/// as before).
pub fn reserved(store: &Store, lease: &crate::lease::Shared, agent: &str, now_ms: u64, bound: bool, lines: &[ChainLine], st: &ChainLine) -> bool {
    if !enabled(store) {
        return false;
    }
    match lease.holder_agent(now_ms) {
        HolderRead::Held { agent: main, .. } if main != agent => local_reason(store, bound, lines, st).is_none(),
        HolderRead::Held { .. } => false,
        // T-3359: no main, or none this sidecar can read: the copy waits for the election (or
        // the next lease read) instead of being handed over at an agent that is not main.
        HolderRead::Vacant | HolderRead::Unknown => waits_for_main(store) && lease.not_known_main(agent, now_ms) && local_reason(store, bound, lines, st).is_none(),
    }
}

/// The `detail` words of a VIA notice, and the sentence a sender's record shows for them.
pub fn via_detail(via_agent: &str, main_agent: &str, generation: u64) -> String {
    format!("via={via_agent} main={main_agent} generation={generation}")
}

/// "delivered via Y; main is X (generation N)" from a VIA detail; `None` when it is not one.
pub fn via_sentence(detail: &str) -> Option<String> {
    Some(format!("delivered via {}; main is {} (generation {})", word(detail, "via=")?, word(detail, "main=")?, word(detail, "generation=")?.parse::<u64>().ok()?))
}

/// The `detail` words of a FORWARD_STALE notice: which forward it is about.
pub fn stale_detail(forwarder: &str, generation: u64, fwd_id: &str) -> String {
    format!("via={forwarder} generation={generation} id={fwd_id}")
}

/// True when this copy must not be handed over here: an open intent or a stored forward.
pub fn blocks_delivery(lines: &[ChainLine], msg_id: &str, sender: &str) -> bool {
    state(lines, msg_id, sender) != State::None
}

/// True when the message reached this sidecar inside a forward envelope (hop rule).
pub fn arrived_as_forward(lines: &[ChainLine], msg_id: &str, sender: &str) -> bool {
    lines.iter().any(|l| own(l) && l.event == FORWARD_IN && l.msg_id == msg_id && l.sender == sender)
}

fn orig_name(msg_id: &str, digest: &str) -> String {
    format!("{ORIG_PREFIX}{msg_id}-{}", &digest[..digest.len().min(16)])
}

/// Keep the original post's topic, timestamp, signer key and signature beside the stored
/// payload, so the message can later be forwarded with its signature intact.
pub fn keep_original(store: &Store, msg_id: &str, digest: &str, s: &Signed) -> Result<(), String> {
    let v = json!({"topic": s.topic, "ts_ms": s.ts_ms, "pk": s.signer_pk, "sig": s.sig});
    store.write_state(&orig_name(msg_id, digest), &v.to_string()).map_err(|e| e.to_string())
}

/// The original post of a stored message, when its signature was kept.
pub fn original(store: &Store, msg_id: &str, digest: &str, payload: &[u8]) -> Option<Signed> {
    let v: Value = serde_json::from_str(&store.read_state(&orig_name(msg_id, digest)).ok()??).ok()?;
    Some(Signed {
        topic: v.get("topic")?.as_str()?.to_owned(),
        ts_ms: v.get("ts_ms")?.as_i64()?,
        payload: payload.to_vec(),
        signer_pk: v.get("pk")?.as_str()?.to_owned(),
        sig: v.get("sig")?.as_str()?.to_owned(),
    })
}

/// Is the switch on? A flag that cannot be read counts as OFF: forwarding fails toward the
/// built behaviour (mail waits at this copy), never toward moving mail on a doubtful switch.
pub fn enabled(store: &Store) -> bool {
    std::fs::symlink_metadata(store.dir().join(FORWARD_ON_FLAG)).is_ok()
}

/// Kill points of the forward path, for the proving run (E-35): like the deliver and store
/// kill points, one stands for a crash. The tick stops there at once, with no clean-up, and
/// the test drops and reopens the sidecar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KillPoint {
    /// After the claim file, before the FORWARD_INTENT line.
    AfterClaim,
    /// After the FORWARD_INTENT line, before the post.
    AfterIntent,
    /// After the hub stored the post, before the FORWARDED line.
    AfterPost,
    /// After the FORWARDED line, before the VIA notice.
    AfterForwarded,
}

impl KillPoint {
    pub const ALL: [KillPoint; 4] = [KillPoint::AfterClaim, KillPoint::AfterIntent, KillPoint::AfterPost, KillPoint::AfterForwarded];
}

#[cfg(feature = "failpoints")]
thread_local! {
    static KILL: std::cell::Cell<Option<KillPoint>> = const { std::cell::Cell::new(None) };
}

/// Arm one forward kill point on the current thread; it fires once.
#[cfg(feature = "failpoints")]
pub fn arm_kill(k: KillPoint) {
    KILL.with(|c| c.set(Some(k)));
}

#[cfg(feature = "failpoints")]
pub fn disarm_kill() {
    KILL.with(|c| c.set(None));
}

/// `Tick::idle` of a tick stopped at a kill point (tests match on it).
pub const KILLED: &str = "killed at a forward kill point";

#[allow(unused_variables)]
fn kp(k: KillPoint) -> bool {
    #[cfg(feature = "failpoints")]
    if KILL.with(|c| c.get()) == Some(k) {
        KILL.with(|c| c.set(None));
        return true;
    }
    false
}

/// What one tick did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tick {
    pub forwarded: Vec<String>,
    /// Intents still open after this tick (the post's fate is unknown).
    pub open: Vec<String>,
    /// Open intents past the deadline: UNCERTAIN, shown to the operator, still not offered here.
    pub uncertain: Vec<String>,
    /// Forwards given up before anything could have left; the message is offerable here again.
    pub aborted: Vec<String>,
    /// Role messages left for local delivery, with the reason.
    pub not_forwarded: Vec<(String, String)>,
    /// Why nothing was considered at all (switch off, lease not naming another agent).
    pub idle: Option<String>,
}

/// What the hand-over asks before it offers a role message here (T-3669): is it the forwarder's
/// to move? Shared by this sidecar's forwarder and deliverer. `local` holds, for this process
/// only, the messages whose forward intent could not be written (E-165: delivered here as
/// before; a restart tries the forward again).
pub struct Gate {
    agent: String,
    lease: Arc<crate::lease::Shared>,
    local: Mutex<std::collections::BTreeSet<String>>,
    /// When this sidecar's forwarder was created (ms): the start of the hold of CR-8.9.
    started_ms: u64,
    /// Set when a message was stored: the forwarder runs at once, not at the next tick.
    nudge: std::sync::atomic::AtomicBool,
}

/// CR-8.9 (operator ruling C, 2026-12-09): right after a start the lease has not been read yet.
/// Role mail is held for the first read for at most this long, instead of being delivered to
/// this agent's session at once; a read that fails, or the bound, ends the hold.
pub const HOLD_AFTER_START_MS: u64 = 30_000;

impl Gate {
    fn is_local(&self, msg_id: &str) -> bool {
        self.local.lock().map(|g| g.contains(msg_id)).unwrap_or(false)
    }
    fn make_local(&self, msg_id: &str) {
        if let Ok(mut g) = self.local.lock() {
            g.insert(msg_id.to_owned());
        }
    }
    /// A message was stored: have the forwarder look now.
    pub fn nudge(&self) {
        self.nudge.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    fn take_nudge(&self) -> bool {
        self.nudge.swap(false, std::sync::atomic::Ordering::SeqCst)
    }
    /// True while this sidecar waits for its first lease read after a start (CR-8.9).
    pub fn holding(&self, now_ms: u64) -> bool {
        !self.lease.attempted() && now_ms.saturating_sub(self.started_ms) < HOLD_AFTER_START_MS
    }
    /// See `reserved`. Also true during the hold after a start. When forwarding is on and the
    /// message is offered here only because the lease is unknown or stale, that is a fallback
    /// delivery and is shown once per message, not silent.
    pub fn reserved(&self, store: &Store, now_ms: u64, bound: bool, lines: &[ChainLine], st: &ChainLine) -> bool {
        if self.is_local(&st.msg_id) {
            return false;
        }
        if reserved(store, &self.lease, &self.agent, now_ms, bound, lines, st) {
            return true;
        }
        if !enabled(store) || local_reason(store, bound, lines, st).is_some() || !matches!(self.lease.holder_agent(now_ms), HolderRead::Unknown) {
            return false;
        }
        if self.holding(now_ms) {
            return true;
        }
        let _ = store.attention_coalesced(
            "forward-fallback",
            &st.msg_id,
            &format!("role mail {} is offered at this agent, not forwarded: the main lease is unknown or stale (fallback delivery)", st.msg_id),
        );
        false
    }
}

pub struct Forwarder {
    agent: String,
    store: Arc<Store>,
    sender: Arc<Sender>,
    lease: Arc<crate::lease::Shared>,
    policy: Box<dyn Policy>,
    last: Mutex<Option<Tick>>,
    gate: Arc<Gate>,
    /// The lease holder as `due` last saw it.
    seen_holder: Mutex<Option<String>>,
}

const NOT_MAIL: [&str; 2] = [crate::api::ADMIN_CONV, crate::pull::UNPARSED_CONV];

impl Forwarder {
    pub fn new(agent: &str, store: Arc<Store>, sender: Arc<Sender>, lease: Arc<crate::lease::Shared>, policy: Box<dyn Policy>) -> Self {
        let gate = Arc::new(Gate { agent: agent.to_owned(), lease: lease.clone(), local: Mutex::new(Default::default()), started_ms: crate::store::now_ms(), nudge: std::sync::atomic::AtomicBool::new(false) });
        Forwarder { agent: agent.to_owned(), store, sender, lease, policy, last: Mutex::new(None), gate, seen_holder: Mutex::new(None) }
    }

    /// The gate this sidecar's deliverer asks (`Deliverer::set_forward_gate`).
    pub fn gate(&self) -> Arc<Gate> {
        self.gate.clone()
    }

    /// Should the forwarder run now, between ticks (CR-8.9: forward at arrival)? True once after
    /// a message was stored, and once when the lease read changes who is main (the first read
    /// after a start included), so held and waiting role mail moves without waiting for the tick.
    pub fn due(&self, now_ms: u64) -> bool {
        let holder = match self.lease.holder_agent(now_ms) {
            HolderRead::Held { agent, generation, .. } => format!("{agent}@{generation}"),
            HolderRead::Vacant => "vacant".to_owned(),
            HolderRead::Unknown => "unknown".to_owned(),
        };
        let changed = match self.seen_holder.lock() {
            Ok(mut g) => {
                let c = g.as_deref() != Some(holder.as_str());
                *g = Some(holder);
                c
            }
            Err(_) => false,
        };
        self.gate.take_nudge() || changed
    }

    /// The last tick, for `status` ("status says why no forward", E-34 (f), E-165).
    pub fn last(&self) -> Option<Tick> {
        self.last.lock().ok().and_then(|g| g.clone())
    }

    /// `forward` for `status`.
    pub fn status_view(&self) -> Value {
        let on = enabled(&self.store);
        let holding = on && self.gate.holding(crate::store::now_ms());
        match self.last() {
            None => json!({"on": on, "waits_for_main": waits_for_main(&self.store), "last": Value::Null, "holding_for_first_lease_read": holding}),
            Some(t) => json!({
                "on": on,
                "waits_for_main": waits_for_main(&self.store),
                "holding_for_first_lease_read": holding,
                "idle": t.idle,
                "forwarded": t.forwarded.len(),
                "open": t.open,
                "uncertain": t.uncertain,
                "aborted": t.aborted.len(),
                "not_forwarded": t.not_forwarded.iter().map(|(id, why)| json!({"msg_id": id, "why": why})).collect::<Vec<_>>(),
            }),
        }
    }

    /// Re-evaluate every stored role message against the lease read now (ARC4 7.2.f): the
    /// decision is taken each tick, not once, so mail stored while the lease was unknown or
    /// vacant is forwarded on the first tick after a fresh lease names another agent.
    pub fn tick(&self, now_ms: u64) -> Tick {
        let t = self.run(now_ms);
        if let Ok(mut g) = self.last.lock() {
            *g = Some(t.clone());
        }
        t
    }

    fn run(&self, now_ms: u64) -> Tick {
        let mut t = Tick::default();
        if !enabled(&self.store) {
            t.idle = Some("forwarding is off (no forward-on flag)".into());
            return t;
        }
        // Intents already open are driven to an answer whatever the lease says now: the post
        // may have been stored, and only its own target can tell.
        let waits = waits_for_main(&self.store);
        let target = match self.lease.holder_agent(now_ms) {
            HolderRead::Held { agent, generation, .. } if agent != self.agent => Some((agent, generation)),
            HolderRead::Held { .. } => {
                t.idle = Some("this agent holds main: role mail is delivered here".into());
                None
            }
            HolderRead::Vacant => {
                t.idle = Some(if waits { "main is vacant: role mail waits for the election of a main" } else { "main is vacant: delivered here as before" }.into());
                None
            }
            HolderRead::Unknown => {
                t.idle = Some(if waits { "the main lease is unknown or stale: role mail waits for a lease read" } else { "the main lease is unknown or stale: delivered here as before" }.into());
                None
            }
        };
        for conv in self.store.conversations() {
            if NOT_MAIL.contains(&conv.as_str()) {
                continue;
            }
            let Ok(lines) = self.store.chain_lines(&conv) else { continue };
            let bound = self
                .store
                .read_state(&format!("{}{conv}", crate::deliver::BOUND_PREFIX))
                .ok()
                .flatten()
                .is_some_and(|s| !s.trim().is_empty());
            for st in lines.iter().filter(|l| l.event == crate::pull::STORED && own(l)) {
                if t.idle.as_deref() == Some(KILLED) {
                    return t;
                }
                let mine = |ev: &str| lines.iter().any(|l| l.event == ev && own(l) && l.msg_id == st.msg_id && l.sender == st.sender);
                if mine(crate::deliver::HANDED_OVER) || mine(crate::pull::REFUSED) {
                    continue;
                }
                match state(&lines, &st.msg_id, &st.sender) {
                    State::Forwarded => {
                        // E-143, the forwarder's half: a stored forward whose VIA notice is still
                        // missing after VIA_OVERDUE_MS is shown; the notice is tried again each tick.
                        if !self.ensure_via(&conv, &lines, st) {
                            let since = lines.iter().rev().find(|l| own(l) && l.event == FORWARDED && l.msg_id == st.msg_id && l.sender == st.sender).and_then(|l| l.ts_ms);
                            if since.is_some_and(|t| now_ms.saturating_sub(t) >= VIA_OVERDUE_MS) {
                                let _ = self.store.attention_coalesced(
                                    "forward-without-via",
                                    &st.msg_id,
                                    &format!("{conv}/{}: forwarded, and the sender has still not been told which main has it", st.msg_id),
                                );
                            }
                        }
                        continue;
                    }
                    State::Open { attempt, to_agent, generation } => {
                        self.retry(&mut t, &conv, st, attempt, &to_agent, generation, now_ms);
                        continue;
                    }
                    State::None => {}
                }
                let Some((to_agent, generation)) = &target else { continue };
                let mut skip = |why: &str| t.not_forwarded.push((st.msg_id.clone(), why.to_owned()));
                if self.gate.is_local(&st.msg_id) {
                    skip("its forward intent could not be written earlier: delivered here");
                    continue;
                }
                if bound {
                    skip("the conversation is bound to an exact session (never forwarded)");
                    continue;
                }
                if arrived_as_forward(&lines, &st.msg_id, &st.sender) {
                    skip("it arrived as a forward (a forward is never forwarded)");
                    continue;
                }
                // A reopened copy is forwarded again only on a lease read made AFTER it was reopened:
                // the read that chose the stale target must not choose it a second time.
                let reopened_at = lines
                    .iter()
                    .rev()
                    .find(|l| own(l) && l.event == FORWARD_READMIT && l.msg_id == st.msg_id && l.sender == st.sender)
                    .and_then(|l| l.ts_ms);
                if let Some(at) = reopened_at
                    && self.lease.read_at().is_none_or(|r| r <= at)
                {
                    skip("reopened after a stale forward: waiting for a lease read newer than that");
                    continue;
                }
                if waits {
                    // T-3359: no local hand-over at a non-main. Stale forwards are followed to
                    // the main the lease names now; failed posts are retried with a back-off.
                    let n = aborts(&lines, &st.msg_id, &st.sender);
                    if n >= MAX_ABORTS || readmits(&lines, &st.msg_id, &st.sender) >= MAX_READMITS {
                        let _ = self.store.attention_coalesced(
                            "forward-waiting",
                            &st.msg_id,
                            &format!("{conv}/{}: not yet at main {to_agent} after repeated forwards; it waits here and the forwarder keeps trying (it is not handed over at this agent, which is not main)", st.msg_id),
                        );
                    }
                    let last_abort = lines.iter().rev().find(|l| own(l) && l.event == FORWARD_ABORTED && l.msg_id == st.msg_id && l.sender == st.sender).and_then(|l| l.ts_ms);
                    if n >= MAX_ABORTS
                        && let Some(at) = last_abort
                        && now_ms.saturating_sub(at) < retry_after_ms(n)
                    {
                        skip("forwards could not be posted: waiting for the main, next try after the back-off");
                        continue;
                    }
                } else if readmits(&lines, &st.msg_id, &st.sender) >= MAX_READMITS {
                    // ARC4 7.3.a: never left with no offerable copy anywhere.
                    let _ = self.store.attention_coalesced(
                        "forward-limit",
                        &st.msg_id,
                        &format!("{conv}/{}: forwarded and found stale {MAX_READMITS} times; delivered here, not forwarded again", st.msg_id),
                    );
                    skip("reopened three times after stale forwards: delivered here");
                    continue;
                }
                if !waits && aborts(&lines, &st.msg_id, &st.sender) >= MAX_ABORTS {
                    let _ = self.store.attention_coalesced(
                        "forward-limit",
                        &st.msg_id,
                        &format!("{conv}/{}: {MAX_ABORTS} forwards could not be posted; delivered here, not forwarded again", st.msg_id),
                    );
                    skip("three forwards could not be posted: delivered here");
                    continue;
                }
                if settled_local(&lines, &st.msg_id, &st.sender) {
                    skip("the operator settled its uncertain forward as not delivered: delivered here");
                    continue;
                }
                let Ok((_, payload)) = self.store.read_record(&conv, st.seq, &st.msg_id) else {
                    skip("the stored record cannot be read");
                    continue;
                };
                let Ok(msg) = wire::parse_payload(&payload) else {
                    skip("the stored payload does not parse");
                    continue;
                };
                if msg.from != st.sender || msg.msg_id != st.msg_id {
                    skip("the stored payload does not match its chain line");
                    continue;
                }
                if crate::revocation::revoked_from(&self.store, &msg.from) {
                    skip("the sender's key is revoked");
                    continue;
                }
                if self.policy.assess(&msg).withheld.is_some() {
                    skip("held for or refused by this side's operator");
                    continue;
                }
                let Some(orig) = original(&self.store, &st.msg_id, &st.digest, &payload) else {
                    skip("its original signature was not kept (stored before forwarding existed)");
                    continue;
                };
                let Ok(attempts) = self.store.claims_for(&st.msg_id) else {
                    skip("its claims cannot be read");
                    continue;
                };
                let closed: Vec<u32> = lines
                    .iter()
                    .filter(|l| l.event == crate::deliver::ABSENT && own(l) && l.msg_id == st.msg_id && l.sender == st.sender)
                    .filter_map(|l| word(l.reason.as_deref().unwrap_or(""), "attempt=").and_then(|a| a.parse().ok()))
                    .collect();
                if attempts.iter().any(|a| !closed.contains(a)) {
                    skip("a hand-over attempt is open here");
                    continue;
                }
                let attempt = attempts.last().copied().unwrap_or(0) + 1;
                // The atomic claim: from here no pull can frame this message.
                match self.store.claim(&st.msg_id, attempt, NONCE, now_ms / 1000) {
                    Ok(ClaimOutcome::Won) => {}
                    Ok(ClaimOutcome::Held) => {
                        skip("a hand-over claimed it first");
                        continue;
                    }
                    Err(e) => {
                        skip(&format!("the claim could not be written: {e}"));
                        continue;
                    }
                }
                if kp(KillPoint::AfterClaim) {
                    t.idle = Some(KILLED.into());
                    return t;
                }
                let f = self.sender.wrap_forward(to_agent, *generation, attempt, now_ms as i64, &orig);
                // E-165: the intent is durable BEFORE anything is posted. If it cannot be written
                // nothing leaves, the claim is given back and the message stays offerable here.
                let reason = format!("attempt={attempt} to={to_agent} gen={generation} id={}", f.fwd_id);
                if let Err(e) = self.line(&conv, FORWARD_INTENT, st, &reason) {
                    let back = self.store.unclaim(&st.msg_id, attempt);
                    let why = match back {
                        Ok(()) => format!("the forward intent could not be written ({e}); nothing was posted"),
                        Err(u) => format!("the forward intent could not be written ({e}); nothing was posted; the claim could not be given back ({u})"),
                    };
                    self.gate.make_local(&st.msg_id);
                    let _ = self.store.attention_coalesced("forward-intent-unwritten", &st.msg_id, &format!("{conv}/{}: {why}", st.msg_id));
                    skip(&why);
                    continue;
                }
                if kp(KillPoint::AfterIntent) {
                    t.idle = Some(KILLED.into());
                    return t;
                }
                match self.sender.post_forward(&f) {
                    ForwardPost::Stored => self.stored(&mut t, &conv, st, &reason),
                    // Definitely not stored, and this is the first post of this intent: give up
                    // cleanly, the message is offerable here again and is re-evaluated next tick.
                    ForwardPost::Refused(why) | ForwardPost::NotPosted(why) => self.abort(&mut t, &conv, st, attempt, &why),
                    ForwardPost::Ambiguous(why) => {
                        let _ = self.store.attention_coalesced(
                            "forward-unanswered",
                            &st.msg_id,
                            &format!("{conv}/{}: forward to {to_agent} posted, no answer ({why}); retried until the hub answers, not offered here", st.msg_id),
                        );
                        t.open.push(st.msg_id.clone());
                    }
                }
            }
        }
        t
    }

    /// An open intent: post again to the SAME target with the same idempotency id until the
    /// hub answers. It is never aborted here: an earlier post may have been stored. The re-post
    /// is also how presence is established: a stored answer means the forward is at the target,
    /// whether this post or an earlier one put it there (the hub answers a repeat from its
    /// duplicate memory; a repeat it has forgotten is deduplicated by the receiver). The design's
    /// read of the target's inbox (ARC4 7.2.e) is not used: since T-3700 the hub records, and
    /// when the inbox is bound refuses, any reader of an inbox other than its owner.
    #[allow(clippy::too_many_arguments)]
    fn retry(&self, t: &mut Tick, conv: &str, st: &ChainLine, attempt: u32, to_agent: &str, generation: u64, now_ms: u64) {
        self.retry_post(t, conv, st, attempt, to_agent, generation, now_ms);
        // Still open after this try, and older than the deadline: UNCERTAIN (ARC4 7.2.e). The system
        // never settles it by its own choice: it is not offered here (the hub may have stored the
        // forward) and it is not called forwarded (it may not have). The post is tried again each
        // tick, so an answering hub settles it; until then the operator sees it by name.
        if !t.open.contains(&st.msg_id) {
            return;
        }
        let Ok(lines) = self.store.chain_lines(conv) else { return };
        let mark = format!("attempt={attempt} to={to_agent} gen={generation}");
        let since = lines
            .iter()
            .rev()
            .find(|l| own(l) && l.event == FORWARD_INTENT && l.msg_id == st.msg_id && l.sender == st.sender && l.reason.as_deref().is_some_and(|r| r.starts_with(&mark)))
            .and_then(|l| l.ts_ms);
        let Some(since) = since else { return };
        if now_ms.saturating_sub(since) < FORWARD_DEADLINE_MS {
            return;
        }
        t.uncertain.push(st.msg_id.clone());
        let reason = format!("{mark} no stored answer for {} s", FORWARD_DEADLINE_MS / 1000);
        if self.line(conv, FORWARD_UNCERTAIN, st, &reason).is_ok() {
            let _ = self.store.attention_coalesced(
                "forward-uncertain",
                &format!("{}.{attempt}", st.msg_id),
                &format!(
                    "UNCERTAIN: {conv}/{} was posted as a forward to {to_agent} and the hub has not confirmed it for {} s. It may or may not be at {to_agent}. It is not offered here and is not counted as forwarded; the post is retried every tick and settles itself when the hub answers.",
                    st.msg_id,
                    FORWARD_DEADLINE_MS / 1000
                ),
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn retry_post(&self, t: &mut Tick, conv: &str, st: &ChainLine, attempt: u32, to_agent: &str, generation: u64, now_ms: u64) {
        let orig = self
            .store
            .read_record(conv, st.seq, &st.msg_id)
            .ok()
            .and_then(|(_, payload)| original(&self.store, &st.msg_id, &st.digest, &payload));
        let Some(orig) = orig else {
            let _ = self.store.attention_coalesced(
                "forward-unresolved",
                &st.msg_id,
                &format!("{conv}/{}: an open forward to {to_agent} cannot be retried (record or signature unreadable); not offered here", st.msg_id),
            );
            t.open.push(st.msg_id.clone());
            return;
        };
        let f = self.sender.wrap_forward(to_agent, generation, attempt, now_ms as i64, &orig);
        let reason = format!("attempt={attempt} to={to_agent} gen={generation} id={}", f.fwd_id);
        match self.sender.post_forward(&f) {
            ForwardPost::Stored => self.stored(t, conv, st, &reason),
            ForwardPost::Refused(why) | ForwardPost::NotPosted(why) | ForwardPost::Ambiguous(why) => {
                let _ = self.store.attention_coalesced(
                    "forward-unanswered",
                    &st.msg_id,
                    &format!("{conv}/{}: forward to {to_agent} still without a stored answer ({why}); not offered here", st.msg_id),
                );
                t.open.push(st.msg_id.clone());
            }
        }
    }

    /// The VIA notice to the sender (ARC4 7.2.c), once per stored forward: queued in the durable
    /// outbox, then recorded on this chain. A notice that could not be queued is tried again on
    /// the next tick; the forward itself stands either way.
    fn ensure_via(&self, conv: &str, lines: &[ChainLine], st: &ChainLine) -> bool {
        let Some((_, to_agent, generation, fwd_id)) = forwarded_to(lines, &st.msg_id, &st.sender) else { return false };
        let mark = format!("id={fwd_id}");
        if lines.iter().any(|l| own(l) && l.event == VIA && l.msg_id == st.msg_id && l.sender == st.sender && l.reason.as_deref() == Some(mark.as_str())) {
            return true;
        }
        let Ok((_, payload)) = self.store.read_record(conv, st.seq, &st.msg_id) else { return false };
        let Ok(msg) = wire::parse_payload(&payload) else { return false };
        let detail = via_detail(&self.agent, &to_agent, generation);
        let Ok(notice) = crate::pull::build_notice(&self.store, self.sender.fingerprint(), &self.agent, &msg.from_agent, conv, &st.msg_id, VIA, &detail) else { return false };
        self.sender.post_stage(&msg.from_agent, &notice).is_ok() && self.line(conv, VIA, st, &mark).is_ok()
    }

    fn stored(&self, t: &mut Tick, conv: &str, st: &ChainLine, reason: &str) {
        if kp(KillPoint::AfterPost) {
            t.idle = Some(KILLED.into());
            return;
        }
        match self.line(conv, FORWARDED, st, reason) {
            Ok(()) => {
                t.forwarded.push(st.msg_id.clone());
                if kp(KillPoint::AfterForwarded) {
                    t.idle = Some(KILLED.into());
                    return;
                }
                if let Ok(lines) = self.store.chain_lines(conv) {
                    let _ = self.ensure_via(conv, &lines, st);
                }
            }
            // The hub has it; only this copy's line is missing. The intent stays open, the next
            // tick posts again (the same id) and writes the line. Never offered here meanwhile.
            Err(_) => t.open.push(st.msg_id.clone()),
        }
    }

    fn abort(&self, t: &mut Tick, conv: &str, st: &ChainLine, attempt: u32, why: &str) {
        let short: String = why.chars().take(120).collect();
        // ABORTED first: it is what turns the forward state back to None. ABSENT then closes the
        // claim's attempt so a hand-over can take the message. If either line cannot be written
        // the message stays not offered (fail closed) and the next tick retries the post.
        let done = self
            .line(conv, FORWARD_ABORTED, st, &format!("attempt={attempt} {short}"))
            .and_then(|()| self.line(conv, crate::deliver::ABSENT, st, &format!("attempt={attempt} forward aborted, nothing was posted")));
        match done {
            Ok(()) => t.aborted.push(st.msg_id.clone()),
            Err(_) => t.open.push(st.msg_id.clone()),
        }
    }

    /// The operator's decision on an UNCERTAIN forward (ARC4 7.2.e: "shown to the operator, who
    /// decides"; CR-8.8 ruling D). Only a forward that is open AND past its deadline can be
    /// settled: before that the system is still finding out.
    /// `forwarded`: the operator has seen it at the main; the forward stands (FORWARDED, VIA).
    /// `local`: the operator has seen it is not there; the forward is given up and the message is
    /// delivered at this sidecar and not forwarded again. If the hub did store it, the main hands
    /// it over too: that is the risk the operator takes by name.
    pub fn settle(&self, msg_id: &str, as_forwarded: bool, by: &str, why: &str) -> Result<Value, String> {
        for conv in self.store.conversations() {
            if NOT_MAIL.contains(&conv.as_str()) {
                continue;
            }
            let Ok(lines) = self.store.chain_lines(&conv) else { continue };
            let Some(st) = lines.iter().find(|l| l.event == crate::pull::STORED && own(l) && l.msg_id == msg_id) else { continue };
            let State::Open { attempt, to_agent, generation } = state(&lines, &st.msg_id, &st.sender) else {
                return Err(format!("{conv}/{msg_id} has no open forward (nothing to settle)"));
            };
            let mark = format!("attempt={attempt} to={to_agent} gen={generation}");
            let uncertain = lines.iter().any(|l| own(l) && l.event == FORWARD_UNCERTAIN && l.msg_id == st.msg_id && l.sender == st.sender && l.reason.as_deref().is_some_and(|r| r.starts_with(&mark)));
            if !uncertain {
                return Err(format!("{conv}/{msg_id}: its forward to {to_agent} is open but not UNCERTAIN yet; the post is still being retried"));
            }
            let intent = lines
                .iter()
                .rev()
                .find(|l| own(l) && l.event == FORWARD_INTENT && l.msg_id == st.msg_id && l.sender == st.sender && l.reason.as_deref().is_some_and(|r| r.starts_with(&mark)))
                .and_then(|l| l.reason.clone())
                .ok_or("the forward intent line cannot be read")?;
            let how = if as_forwarded { "forwarded" } else { "local" };
            let short: String = why.chars().filter(|c| !c.is_control()).take(120).collect();
            self.line(&conv, FORWARD_SETTLED, st, &format!("attempt={attempt} as={how} by={by} why={short}"))?;
            if as_forwarded {
                self.line(&conv, FORWARDED, st, &intent)?;
                if let Ok(lines) = self.store.chain_lines(&conv) {
                    let _ = self.ensure_via(&conv, &lines, st);
                }
            } else {
                self.line(&conv, FORWARD_ABORTED, st, &format!("attempt={attempt} settled as not delivered by the operator"))?;
                self.line(&conv, crate::deliver::ABSENT, st, &format!("attempt={attempt} forward settled as not delivered by the operator"))?;
            }
            let _ = self.store.attention("forward-settled", &format!("{conv}/{msg_id}: uncertain forward to {to_agent} settled as {how} by {by}: {short}"));
            return Ok(json!({"ok": true, "msg_id": msg_id, "conv": conv, "to": to_agent, "settled": how,
                "note": if as_forwarded { "the forward stands; the sender is told which main has it" } else { "delivered at this sidecar; if the hub did store the forward, the main hands it over as well" }}));
        }
        Err(format!("no stored message {msg_id} at this sidecar"))
    }

    fn line(&self, conv: &str, event: &str, st: &ChainLine, reason: &str) -> Result<(), String> {
        let (id, from, ev, why) = (st.msg_id.clone(), st.sender.clone(), event.to_owned(), reason.to_owned());
        self.store
            .append_event_unless(conv, event, &st.msg_id, &st.sender, &st.digest, LineExtra { reason: Some(reason.to_owned()), ..Default::default() }, move |ls| {
                ls.iter().any(|l| l.event == ev && l.msg_id == id && l.sender == from && l.reason.as_deref() == Some(why.as_str()))
            })
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}
