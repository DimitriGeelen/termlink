//! T-3359 (OD-18, R-67.a): the election of the project's main, run as sidecar code.
//!
//! The operator's ruling: a project has one main; when it has none, the next ready, eligible
//! agent becomes main by a fixed rule run in code, with no AI agent and no person on the path
//! ("The election doesn't need a human prompt", 2026-12-10). The lease itself, its generation,
//! quiet period, cooldown and pin are `termlink_session::main_lease` (T-3654); this module is
//! what was missing: something that takes a vacant lease when nobody is typing.
//!
//! Each tick ([`EVERY_MS`]) this sidecar reads the lease view it already keeps
//! (`crate::lease`) and the readiness of its agent's sessions (`crate::meter`):
//!
//! * **Main is held by a session of this agent.** While that session shows evidence that it
//!   can take a turn ([`can_take_a_turn`]) the sidecar renews the lease for it. This is the
//!   readiness gate of R-67.a, not a heartbeat: a live sidecar with a dead, ended or stuck
//!   session renews nothing, the lease lapses, and the next agent is elected (R-67.c).
//! * **Main is held by another agent.** Nothing to do.
//! * **Main is vacant or lapsed.** If this agent has a session that is READY (idle at its
//!   prompt), it records the lapse, waits for the quiet period and the cooldown, announces
//!   itself as a candidate on `main-election:<project>`, waits [`main_lease::SETTLE_MS`], reads
//!   all live candidates from the hub and claims only if `main_lease::elect` names it: pin,
//!   else the healthy incumbent, else priority, then the stable id. Every sidecar computes the
//!   same answer from the same hub log, and the hub claim stays the mutual exclusion, so
//!   there is never more than one main.
//! * **Nobody can stand.** After [`UNASSIGNED_AFTER_MS`] of an eligible vacancy with no
//!   candidate this sidecar raises `main-unassigned` once per vacancy (R-67.a: a vacancy is
//!   shown "unassigned" to the operator).
//!
//! OFF unless `<store>/election-on` exists (one-step rollback: remove the file and the lease
//! behaves as before, taken only by the sessions' own hooks). Until signed profiles exist
//! (plan unit P-57) the flag, set by the operator's runme action, is the declaration that this
//! agent is eligible for main; priority is 0 for everyone, so the stable id decides.
//!
//! Fail direction: an unknown lease (hub down, stale read) means no step at all. The election
//! never takes main from a live holder and never acts on a guess.

use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use termlink_session::main_lease::{self, Cand, Holder, LeaseClient, LeaseError, Outcome, Verdict, View};

use crate::store::Store;

pub const ELECTION_ON_FLAG: &str = "election-on";
/// How often the election looks.
pub const EVERY_MS: u64 = 15_000;
/// An eligible vacancy with no candidate for this long is reported as unassigned.
pub const UNASSIGNED_AFTER_MS: u64 = 3 * 60_000;
/// A candidate re-announces after this long, so its candidacy never runs out while it waits.
pub const RESTAND_MS: u64 = main_lease::CANDIDACY_MS / 2;
/// Basis recorded on an election acquire.
pub const BASIS: &str = "readiness";

pub fn on(store: &Store) -> bool {
    std::fs::symlink_metadata(store.dir().join(ELECTION_ON_FLAG)).is_ok()
}

/// What the election reads of one session of this agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sess {
    pub name: String,
    pub ended: bool,
    pub harness_pid: Option<u32>,
    /// `Some(alive)` when the harness pid is known.
    pub harness_alive: Option<bool>,
    /// The READY record received by this sidecar process: (state, age in ms).
    pub ready: Option<(String, u64)>,
    /// Age in ms of the newest activity the meter saw (input, hook, output).
    pub active_age_ms: Option<u64>,
    /// The session's last turn has ended and no prompt came since (or it never had one): what
    /// the hooks in use today report at turn end. Field finding of 2026-12-10: those hooks send
    /// no READY record (that needs the adapter contract, plan request P-44), so with READY alone
    /// no session in the field was ever a candidate and main stayed unassigned.
    pub at_prompt: bool,
}

/// The idle readiness check for a CANDIDATE: the session is at its prompt and its harness
/// process is alive. A session in a turn does not stand; it has no free turn to give.
pub fn is_ready(s: &Sess) -> bool {
    if s.ended || s.harness_alive == Some(false) {
        return false;
    }
    match &s.ready {
        // an adapter that reports READY/BUSY is believed over the turn-end hook
        Some((st, _)) => st == "READY",
        // no READY record: the turn-end hook, and only with a harness process known to be alive
        None => s.at_prompt && s.harness_alive == Some(true),
    }
}

/// Evidence that the HOLDER can take a turn: at its prompt, or busy with activity inside the
/// lease length ("busy keeps main"). An ended session, a dead harness, or a session that says
/// BUSY and has shown nothing for a whole lease (stuck) gives none, and the lease lapses.
pub fn can_take_a_turn(s: &Sess, lease_ms: u64) -> bool {
    if s.ended || s.harness_alive == Some(false) {
        return false;
    }
    match &s.ready {
        Some((st, _)) if st == "READY" => true,
        Some((st, _)) if st == "BUSY" => s.active_age_ms.is_some_and(|a| a <= lease_ms),
        Some(_) => false,
        // no READY record (the hooks in use today): at its prompt with a live harness, or in a
        // turn with activity inside one lease length
        None => s.harness_alive == Some(true) && (s.at_prompt || s.active_age_ms.is_some_and(|a| a <= lease_ms)),
    }
}

/// The session this agent would put forward: the previous holder when it is ready (the healthy
/// incumbent), else the ready session with the lowest name.
pub fn my_candidate<'a>(sessions: &'a [Sess], previous: Option<&str>) -> Option<&'a Sess> {
    let ready = || sessions.iter().filter(|s| is_ready(s));
    previous.and_then(|p| ready().find(|s| s.name == p)).or_else(|| ready().min_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes())))
}

/// The hub side of the election, behind a trait so the rule is tested without a hub.
pub trait Ops: Send {
    fn claim(&self, me: &Holder) -> Outcome;
    fn stand(&self, me: &Holder, priority: u8, generation: u64) -> Result<(), String>;
    fn candidates(&self, generation: u64) -> Result<Vec<Cand>, String>;
}

/// What one tick did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Off,
    LeaseUnknown,
    HeldByOther { holder: String },
    HeldByMine { session: String, renewed: bool },
    /// Main is a session of this agent that shows no evidence of a possible turn: not renewed.
    HolderNotReady { session: String },
    NoReadySession { unassigned: bool },
    LapseRecorded,
    Waiting { eligible_at_ms: u64 },
    Stood { session: String, generation: u64 },
    Settling { session: String },
    NotWinner { winner: String },
    Took { session: String, generation: u64 },
    /// The claim did not make this session main (another candidate was faster, or the hub
    /// refused); the next tick reads the lease again.
    NotTaken { why: String },
    Failed { why: String },
}

impl Step {
    pub fn name(&self) -> &'static str {
        match self {
            Step::Off => "off",
            Step::LeaseUnknown => "lease-unknown",
            Step::HeldByOther { .. } => "held-by-other-agent",
            Step::HeldByMine { .. } => "held-by-this-agent",
            Step::HolderNotReady { .. } => "holder-not-ready",
            Step::NoReadySession { .. } => "no-ready-session",
            Step::LapseRecorded => "lapse-recorded",
            Step::Waiting { .. } => "waiting-quiet-period",
            Step::Stood { .. } => "stood",
            Step::Settling { .. } => "settling",
            Step::NotWinner { .. } => "not-winner",
            Step::Took { .. } => "took-main",
            Step::NotTaken { .. } => "not-taken",
            Step::Failed { .. } => "failed",
        }
    }
    fn detail(&self) -> Value {
        match self {
            Step::HeldByOther { holder } => json!({"holder": holder}),
            Step::HeldByMine { session, renewed } => json!({"session": session, "renewed": renewed}),
            Step::HolderNotReady { session } | Step::Settling { session } => json!({"session": session}),
            Step::NoReadySession { unassigned } => json!({"unassigned": unassigned}),
            Step::Waiting { eligible_at_ms } => json!({"eligible_at_ms": eligible_at_ms}),
            Step::Stood { session, generation } | Step::Took { session, generation } => json!({"session": session, "generation": generation}),
            Step::NotWinner { winner } => json!({"winner": winner}),
            Step::NotTaken { why } | Step::Failed { why } => json!({"why": why}),
            _ => Value::Null,
        }
    }
}

#[derive(Default)]
struct State {
    /// (generation, session, when) of this sidecar's live candidacy.
    stood: Option<(u64, String, u64)>,
    /// When this sidecar first saw the current vacancy eligible with nobody to put forward.
    empty_since: Option<(u64, u64)>,
    /// Generations already reported as unassigned.
    reported: Option<u64>,
    last: Option<(u64, Step)>,
    /// The sessions as the last tick saw them: why a session was or was not a candidate.
    seen: Vec<Value>,
    took: u64,
    renewed: u64,
}

pub struct Election {
    pub agent: String,
    pub host: String,
    pub priority: u8,
    pub settle_ms: u64,
    store: Arc<Store>,
    state: Mutex<State>,
}

impl Election {
    pub fn new(agent: &str, host: &str, store: Arc<Store>) -> Election {
        Election { agent: agent.into(), host: host.into(), priority: 0, settle_ms: main_lease::SETTLE_MS, store, state: Mutex::new(State::default()) }
    }

    fn holder(&self, s: &Sess) -> Holder {
        let pid = s.harness_pid.unwrap_or(0);
        let start = if pid == 0 { 0 } else { termlink_session::procinfo::start_time(pid).unwrap_or(0) };
        Holder { session: s.name.clone(), agent: self.agent.clone(), host: self.host.clone(), pid, start }
    }

    /// One tick. `view` is the fresh lease view (`None` = unknown).
    pub fn step(&self, view: Option<&View>, sessions: &[Sess], ops: &dyn Ops, now: u64) -> Step {
        let s = self.decide(view, sessions, ops, now);
        if let Ok(mut g) = self.state.lock() {
            match &s {
                Step::Took { .. } => g.took += 1,
                Step::HeldByMine { renewed: true, .. } => g.renewed += 1,
                _ => {}
            }
            g.last = Some((now, s.clone()));
            g.seen = sessions
                .iter()
                .map(|x| {
                    json!({
                        "session": x.name,
                        "ended": x.ended,
                        "harness_pid": x.harness_pid,
                        "harness_alive": x.harness_alive,
                        "ready_record": x.ready.as_ref().map(|(st, _)| st),
                        "at_prompt": x.at_prompt,
                        "active_age_s": x.active_age_ms.map(|a| a / 1000),
                        "candidate": is_ready(x),
                    })
                })
                .collect();
        }
        s
    }

    fn decide(&self, view: Option<&View>, sessions: &[Sess], ops: &dyn Ops, now: u64) -> Step {
        if !on(&self.store) {
            return Step::Off;
        }
        let Some(v) = view else { return Step::LeaseUnknown };
        let mut g = match self.state.lock() {
            Ok(g) => g,
            Err(_) => return Step::Failed { why: "election state lock poisoned".into() },
        };
        if let Some(h) = &v.holder {
            g.stood = None;
            g.empty_since = None;
            if h.agent != self.agent {
                return Step::HeldByOther { holder: h.display() };
            }
            let Some(s) = sessions.iter().find(|s| s.name == h.session) else {
                return Step::HolderNotReady { session: h.session.clone() };
            };
            if !can_take_a_turn(s, v.timing.lease_ms) {
                return Step::HolderNotReady { session: h.session.clone() };
            }
            // renew in the last two thirds of the lease: often enough to survive one missed
            // tick, rare enough to be one hub call every few minutes
            let left = v.claimed_until_ms.unwrap_or(0).saturating_sub(now);
            if left > v.timing.lease_ms / 3 * 2 {
                return Step::HeldByMine { session: h.session.clone(), renewed: false };
            }
            drop(g);
            let o = ops.claim(&self.holder(s));
            return match o.verdict {
                Verdict::Main => Step::HeldByMine { session: h.session.clone(), renewed: true },
                _ => Step::Failed { why: format!("renewal for {}: {}", h.session, o.message) },
            };
        }
        // vacant or lapsed
        let previous = v.previous.as_ref().map(|p| p.session.as_str());
        let Some(mine) = my_candidate(sessions, previous) else {
            g.stood = None;
            return Step::NoReadySession { unassigned: self.unassigned(&mut g, v, ops, now) };
        };
        g.empty_since = None;
        let me = self.holder(mine);
        if v.ever_held && v.eligible_at_ms.is_none() && v.pinned.as_deref() != Some(mine.name.as_str()) {
            // the lapse is not on the record yet: the claim records it and takes nothing
            drop(g);
            let o = ops.claim(&me);
            return match o.action.as_str() {
                "lapse-recorded" => Step::LapseRecorded,
                "acquired" | "resumed" if o.verdict == Verdict::Main => Step::Took { session: mine.name.clone(), generation: o.view.map(|v| v.generation).unwrap_or(0) },
                _ => Step::NotTaken { why: o.message },
            };
        }
        if let Some(t) = v.eligible_at_ms
            && now < t
        {
            return Step::Waiting { eligible_at_ms: t };
        }
        let generation = v.generation;
        let stood_at = match &g.stood {
            Some((gen_, s, at)) if *gen_ == generation && *s == mine.name => Some(*at),
            _ => None,
        };
        let Some(stood_at) = stood_at else {
            return match ops.stand(&me, self.priority, generation) {
                Ok(()) => {
                    g.stood = Some((generation, mine.name.clone(), now));
                    Step::Stood { session: mine.name.clone(), generation }
                }
                Err(e) => Step::Failed { why: format!("could not announce the candidacy: {e}") },
            };
        };
        if now.saturating_sub(stood_at) < self.settle_ms {
            return Step::Settling { session: mine.name.clone() };
        }
        let cands = match ops.candidates(generation) {
            Ok(c) => c,
            Err(e) => return Step::Failed { why: format!("could not read the candidates: {e}") },
        };
        let winner = main_lease::elect(&cands, v.pinned.as_deref(), previous).map(|c| c.holder.clone());
        match winner {
            Some(w) if w.session == mine.name && w.agent == self.agent => {
                drop(g);
                let o = ops.claim(&me);
                if o.verdict == Verdict::Main {
                    let generation = o.view.as_ref().map(|v| v.generation).unwrap_or(generation + 1);
                    if let Ok(mut g) = self.state.lock() {
                        g.stood = None;
                    }
                    Step::Took { session: mine.name.clone(), generation }
                } else {
                    Step::NotTaken { why: o.message }
                }
            }
            other => {
                // keep the candidacy alive while another is expected to claim; if it never
                // does, its record runs out and the next settle names someone else
                if now.saturating_sub(stood_at) >= RESTAND_MS {
                    match ops.stand(&me, self.priority, generation) {
                        Ok(()) => g.stood = Some((generation, mine.name.clone(), now.saturating_sub(self.settle_ms))),
                        Err(e) => return Step::Failed { why: format!("could not renew the candidacy: {e}") },
                    }
                }
                Step::NotWinner { winner: other.map(|w| w.display()).unwrap_or_else(|| "nobody (own candidacy not on the hub yet)".into()) }
            }
        }
    }

    /// No session of this agent can stand. True when the vacancy has been eligible with no
    /// candidate from anyone for [`UNASSIGNED_AFTER_MS`]; raised once per vacancy.
    fn unassigned(&self, g: &mut State, v: &View, ops: &dyn Ops, now: u64) -> bool {
        if !v.ever_held && v.eligible_at_ms.is_none() {
            // never held: eligible from the start
        } else if v.eligible_at_ms.is_none_or(|t| now < t) {
            g.empty_since = None;
            return false;
        }
        let since = match g.empty_since {
            Some((gen_, at)) if gen_ == v.generation => at,
            _ => {
                g.empty_since = Some((v.generation, now));
                now
            }
        };
        if now.saturating_sub(since) < UNASSIGNED_AFTER_MS {
            return false;
        }
        if !ops.candidates(v.generation).is_ok_and(|c| c.is_empty()) {
            return false;
        }
        if g.reported != Some(v.generation) {
            g.reported = Some(v.generation);
            let _ = self.store.attention_coalesced(
                "main-unassigned",
                &format!("{}/{}", v.project, v.generation),
                &format!(
                    "project {} has no main and no agent is ready to become main (vacancy after generation {}); role mail waits until a session is ready or the operator pins one (termlink main pin)",
                    v.project, v.generation
                ),
            );
        }
        true
    }

    /// `main.election` for `status`.
    pub fn status_view(&self) -> Value {
        let on = on(&self.store);
        let g = match self.state.lock() {
            Ok(g) => g,
            Err(_) => return json!({"on": on, "state": "unknown", "why": "election state lock poisoned"}),
        };
        json!({
            "on": on,
            "priority": self.priority,
            "last_step": g.last.as_ref().map(|(_, s)| s.name()),
            "last_step_at_ms": g.last.as_ref().map(|(at, _)| at),
            "detail": g.last.as_ref().map(|(_, s)| s.detail()),
            "sessions": g.seen,
            "candidacy": g.stood.as_ref().map(|(generation, session, at)| json!({"generation": generation, "session": session, "at_ms": at})),
            "took": g.took,
            "renewed": g.renewed,
        })
    }
}

/// The meter's facts as the election reads them.
pub fn sessions_of(meter: &crate::meter::Meter) -> Vec<Sess> {
    let now = meter.now();
    meter
        .doorbell_facts(now)
        .into_iter()
        .map(|f| {
            let acts = [f.acts.0, f.acts.1, f.acts.2];
            Sess {
                harness_alive: f.harness_pid.map(|p| termlink_session::procinfo::start_time(p).is_some()),
                ready: f.ready.as_ref().filter(|(_, current)| *current).map(|(r, _)| (r.state.clone(), now.saturating_sub(r.rx_mono))),
                active_age_ms: acts.iter().flatten().max().map(|a| now.saturating_sub(*a)),
                at_prompt: f.at_prompt,
                name: f.name,
                ended: f.ended,
                harness_pid: f.harness_pid,
            }
        })
        .collect()
}

/// The real hub, through the lease client (which carries the agent's signing identity).
pub struct HubOps {
    pub client: LeaseClient,
    pub project: String,
    pub rt: tokio::runtime::Runtime,
}

impl Ops for HubOps {
    fn claim(&self, me: &Holder) -> Outcome {
        self.rt.block_on(self.client.claim_election(&self.project, me, BASIS))
    }
    fn stand(&self, me: &Holder, priority: u8, generation: u64) -> Result<(), String> {
        self.rt.block_on(self.client.stand(&self.project, me, priority, generation)).map(|_| ()).map_err(|e: LeaseError| e.to_string())
    }
    fn candidates(&self, generation: u64) -> Result<Vec<Cand>, String> {
        self.rt.block_on(self.client.candidates(&self.project, generation)).map_err(|e: LeaseError| e.to_string())
    }
}

/// This host's name, as the sessions' own hooks put it in the lease record.
pub fn hostname() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: buf is valid for its length; gethostname NUL-terminates within it on success.
    let rc = unsafe { libc::gethostname(buf.as_mut_ptr() as *mut libc::c_char, buf.len()) };
    if rc != 0 {
        return String::new();
    }
    let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).into_owned()
}

/// Test seam, honoured only in a test estate: `TERMLINK_SIDECAR_TEST_ELECT_EVERY_MS` and
/// `TERMLINK_SIDECAR_TEST_ELECT_SETTLE_MS`.
pub fn timings(mode: &crate::estate::Mode) -> (u64, u64) {
    if !matches!(mode, crate::estate::Mode::Estate(_)) {
        return (EVERY_MS, main_lease::SETTLE_MS);
    }
    let num = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).filter(|n| *n > 0).unwrap_or(d);
    (num("TERMLINK_SIDECAR_TEST_ELECT_EVERY_MS", EVERY_MS), num("TERMLINK_SIDECAR_TEST_ELECT_SETTLE_MS", main_lease::SETTLE_MS))
}

/// Run the election every `every_ms` on its own thread until `stop`.
pub fn spawn(
    election: Arc<Election>,
    ops: HubOps,
    lease: Arc<crate::lease::Shared>,
    meter: Arc<crate::meter::Meter>,
    every_ms: u64,
    stop: Arc<AtomicBool>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let every = Duration::from_millis(every_ms);
        let mut waited = Duration::ZERO;
        while !stop.load(Ordering::SeqCst) {
            if waited >= every {
                waited = Duration::ZERO;
                let now = crate::store::now_ms();
                let view = lease.view(now);
                let step = election.step(view.as_ref(), &sessions_of(&meter), &ops, now);
                if let Step::Took { session, generation } = &step {
                    eprintln!("termlink-sidecar: election: session {session} of agent {} is main of {} (generation {generation})", election.agent, ops.project);
                    // read the lease at once so forwarding and delivery see the new holder
                    lease.request_read();
                }
            }
            std::thread::sleep(Duration::from_millis(100));
            waited += Duration::from_millis(100);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as M;
    use termlink_session::main_lease::{Folded, Timing, fold, view};

    const MIN: u64 = 60_000;

    #[derive(Default)]
    struct Fake {
        claims: M<Vec<String>>,
        stands: M<Vec<(String, u64)>>,
        cands: M<Vec<Cand>>,
        /// What a claim answers: (verdict, action).
        answer: M<Option<(Verdict, &'static str)>>,
    }
    impl Ops for Fake {
        fn claim(&self, me: &Holder) -> Outcome {
            self.claims.lock().unwrap().push(me.session.clone());
            let (verdict, action) = self.answer.lock().unwrap().unwrap_or((Verdict::Main, "acquired"));
            let mut o = Outcome::unknown(Some(&me.session), "fake");
            o.verdict = verdict;
            o.action = action.into();
            o
        }
        fn stand(&self, me: &Holder, priority: u8, generation: u64) -> Result<(), String> {
            self.stands.lock().unwrap().push((me.session.clone(), generation));
            self.cands.lock().unwrap().push(Cand { holder: me.clone(), priority, at_ms: 0 });
            Ok(())
        }
        fn candidates(&self, _generation: u64) -> Result<Vec<Cand>, String> {
            Ok(self.cands.lock().unwrap().clone())
        }
    }

    fn sess(name: &str, state: &str) -> Sess {
        Sess { name: name.into(), ended: false, harness_pid: None, harness_alive: None, ready: Some((state.into(), 1000)), active_age_ms: Some(1000), at_prompt: false }
    }

    /// A session as the hooks in use today report it: no READY record, a known harness process.
    fn hooked(name: &str, at_prompt: bool, alive: bool, active_age_ms: u64) -> Sess {
        Sess { name: name.into(), ended: false, harness_pid: Some(1), harness_alive: Some(alive), ready: None, active_age_ms: Some(active_age_ms), at_prompt }
    }

    /// Field finding 2026-12-10: the hooks in use send no READY record. A session whose turn
    /// ended, with a live harness, is a candidate and is renewed; one in a turn is not a
    /// candidate but keeps main while active; a dead or unknown harness gives nothing.
    #[test]
    fn without_a_ready_record_the_turn_end_hook_and_a_live_harness_are_the_evidence() {
        let lease = Timing::default().lease_ms;
        assert!(is_ready(&hooked("s", true, true, 5)));
        assert!(!is_ready(&hooked("s", false, true, 5)), "in a turn: no free turn to give");
        assert!(!is_ready(&hooked("s", true, false, 5)), "harness dead");
        assert!(!is_ready(&Sess { harness_alive: None, harness_pid: None, ..hooked("s", true, true, 5) }), "harness unknown: not enough");
        assert!(!is_ready(&Sess { ended: true, ..hooked("s", true, true, 5) }));
        // an adapter's BUSY is believed over an older turn-end
        assert!(!is_ready(&Sess { ready: Some(("BUSY".into(), 1)), ..hooked("s", true, true, 5) }));
        assert!(can_take_a_turn(&hooked("s", true, true, 10 * lease), lease), "idle at its prompt for hours is still able");
        assert!(can_take_a_turn(&hooked("s", false, true, 1000), lease), "in a turn, active");
        assert!(!can_take_a_turn(&hooked("s", false, true, lease + 1), lease), "in a turn, silent for a whole lease: stuck");
        assert!(!can_take_a_turn(&hooked("s", true, false, 5), lease), "harness dead");
        // and such a session is put forward and takes a vacant main
        let (e, _d) = election("agent-a", true);
        let ops = Fake::default();
        let t = 10 * MIN;
        let ss = [hooked("s1", true, true, 5)];
        assert!(matches!(e.step(Some(&lapsed(Some(0), t)), &ss, &ops, t), Step::Stood { .. }));
        let t2 = t + main_lease::SETTLE_MS;
        assert!(matches!(e.step(Some(&lapsed(Some(0), t2)), &ss, &ops, t2), Step::Took { .. }));
    }

    fn election(agent: &str, on_: bool) -> (Election, crate::testkit::Estate) {
        let dir = crate::testkit::Estate::create_without_hub().unwrap();
        let store = Arc::new(Store::open(&dir.store_root(), agent).unwrap());
        if on_ {
            std::fs::write(store.dir().join(ELECTION_ON_FLAG), b"").unwrap();
        }
        (Election::new(agent, "host", store), dir)
    }

    fn holder(session: &str, agent: &str) -> Holder {
        Holder { session: session.into(), agent: agent.into(), host: "host".into(), pid: 0, start: 0 }
    }

    /// A lapsed lease after generation 1, held last by `s-old` of `agent-z`, eligible from `eligible`.
    fn lapsed(eligible: Option<u64>, now: u64) -> View {
        let f = Folded::default();
        let mut v = view("p", &f, None, now, Timing::default());
        v.ever_held = true;
        v.generation = 1;
        v.previous = Some(holder("s-old", "agent-z"));
        v.state = "lapsed";
        v.eligible_at_ms = eligible;
        v
    }

    fn held(session: &str, agent: &str, until: u64, now: u64) -> View {
        let mut v = view("p", &fold(&[]), None, now, Timing::default());
        v.holder = Some(holder(session, agent));
        v.claimed_until_ms = Some(until);
        v.generation = 2;
        v.state = "held";
        v.ever_held = true;
        v
    }

    #[test]
    fn off_without_the_flag_and_silent_on_an_unknown_lease() {
        let (e, _d) = election("agent-a", false);
        let ops = Fake::default();
        assert_eq!(e.step(Some(&lapsed(Some(0), 10)), &[sess("s1", "READY")], &ops, 10), Step::Off);
        let (e, _d) = election("agent-a", true);
        assert_eq!(e.step(None, &[sess("s1", "READY")], &ops, 10), Step::LeaseUnknown);
        assert!(ops.claims.lock().unwrap().is_empty() && ops.stands.lock().unwrap().is_empty());
    }

    #[test]
    fn a_vacant_main_is_taken_with_no_prompt_lapse_then_wait_then_stand_settle_claim() {
        let (e, _d) = election("agent-a", true);
        let ops = Fake::default();
        let ss = [sess("s1", "READY")];
        // 1. the lapse is not recorded: the claim records it
        *ops.answer.lock().unwrap() = Some((Verdict::NotMain, "lapse-recorded"));
        assert_eq!(e.step(Some(&lapsed(None, 1000)), &ss, &ops, 1000), Step::LapseRecorded);
        // 2. quiet period
        assert_eq!(e.step(Some(&lapsed(Some(5 * MIN), 2000)), &ss, &ops, 2000), Step::Waiting { eligible_at_ms: 5 * MIN });
        assert!(ops.stands.lock().unwrap().is_empty());
        // 3. eligible: announce, do not claim yet
        *ops.answer.lock().unwrap() = None;
        let t = 5 * MIN;
        assert_eq!(e.step(Some(&lapsed(Some(t), t)), &ss, &ops, t), Step::Stood { session: "s1".into(), generation: 1 });
        assert_eq!(e.step(Some(&lapsed(Some(t), t + 5000)), &ss, &ops, t + 5000), Step::Settling { session: "s1".into() });
        assert_eq!(ops.claims.lock().unwrap().len(), 1, "only the lapse-recording call so far");
        // 4. settled, the only candidate: claim
        let t2 = t + main_lease::SETTLE_MS;
        assert!(matches!(e.step(Some(&lapsed(Some(t), t2)), &ss, &ops, t2), Step::Took { .. }));
        assert_eq!(ops.claims.lock().unwrap().last().unwrap(), "s1");
        assert_eq!(e.status_view()["took"], 1);
    }

    #[test]
    fn of_three_candidates_only_the_one_the_rule_names_claims() {
        // three sidecars share one hub (one candidate list); each has one ready session
        let ops = Fake::default();
        let es: Vec<(Election, crate::testkit::Estate)> = ["agent-c", "agent-a", "agent-b"].iter().map(|a| election(a, true)).collect();
        let t = 10 * MIN;
        for (i, (e, _)) in es.iter().enumerate() {
            let s = [sess(&format!("s-{}", e.agent), "READY")];
            assert!(matches!(e.step(Some(&lapsed(Some(0), t)), &s, &ops, t + i as u64), Step::Stood { .. }));
        }
        let t2 = t + main_lease::SETTLE_MS + 10;
        let steps: Vec<Step> = es.iter().map(|(e, _)| e.step(Some(&lapsed(Some(0), t2)), &[sess(&format!("s-{}", e.agent), "READY")], &ops, t2)).collect();
        assert!(matches!(steps[0], Step::NotWinner { .. }), "agent-c: {:?}", steps[0]);
        assert!(matches!(steps[1], Step::Took { .. }), "agent-a has the lowest stable id: {:?}", steps[1]);
        assert!(matches!(steps[2], Step::NotWinner { .. }), "agent-b: {:?}", steps[2]);
        assert_eq!(*ops.claims.lock().unwrap(), ["s-agent-a"], "exactly one claim");
    }

    #[test]
    fn the_previous_holder_is_put_forward_first_and_wins_as_incumbent() {
        let ops = Fake::default();
        let (ez, _d1) = election("agent-z", true);
        let (ea, _d2) = election("agent-a", true);
        let t = 10 * MIN;
        // agent-z has two ready sessions; it puts forward the one that held main
        let zs = [sess("s-aaa", "READY"), sess("s-old", "READY")];
        assert_eq!(ez.step(Some(&lapsed(Some(0), t)), &zs, &ops, t), Step::Stood { session: "s-old".into(), generation: 1 });
        assert!(matches!(ea.step(Some(&lapsed(Some(0), t)), &[sess("s-a", "READY")], &ops, t), Step::Stood { .. }));
        let t2 = t + main_lease::SETTLE_MS;
        assert!(matches!(ea.step(Some(&lapsed(Some(0), t2)), &[sess("s-a", "READY")], &ops, t2), Step::NotWinner { .. }));
        assert!(matches!(ez.step(Some(&lapsed(Some(0), t2)), &zs, &ops, t2), Step::Took { .. }));
    }

    #[test]
    fn an_agent_without_a_ready_session_never_stands_and_reports_unassigned_once() {
        let (e, _d) = election("agent-a", true);
        let ops = Fake::default();
        let t = 10 * MIN;
        for ss in [vec![], vec![sess("s1", "BUSY")], vec![sess("s1", "NOT_RUNNING")], vec![Sess { ended: true, ..sess("s1", "READY") }], vec![Sess { harness_alive: Some(false), ..sess("s1", "READY") }]] {
            assert_eq!(e.step(Some(&lapsed(Some(0), t)), &ss, &ops, t), Step::NoReadySession { unassigned: false }, "{ss:?}");
        }
        assert!(ops.stands.lock().unwrap().is_empty() && ops.claims.lock().unwrap().is_empty());
        let t2 = t + UNASSIGNED_AFTER_MS;
        assert_eq!(e.step(Some(&lapsed(Some(0), t2)), &[], &ops, t2), Step::NoReadySession { unassigned: true });
        assert_eq!(e.step(Some(&lapsed(Some(0), t2 + 1)), &[], &ops, t2 + 1), Step::NoReadySession { unassigned: true });
        let notices: Vec<String> = e.store.attention_entries().into_iter().filter(|l| l.contains("main-unassigned")).collect();
        assert_eq!(notices.len(), 1, "{notices:?}");
        // somebody else stands: not unassigned
        let (e2, _d2) = election("agent-b", true);
        ops.cands.lock().unwrap().push(Cand { holder: holder("s-x", "agent-x"), priority: 0, at_ms: 0 });
        assert_eq!(e2.step(Some(&lapsed(Some(0), t)), &[], &ops, t), Step::NoReadySession { unassigned: false });
        assert_eq!(e2.step(Some(&lapsed(Some(0), t2)), &[], &ops, t2), Step::NoReadySession { unassigned: false });
    }

    #[test]
    fn the_holder_is_renewed_only_on_evidence_of_a_possible_turn() {
        let (e, _d) = election("agent-a", true);
        let ops = Fake::default();
        *ops.answer.lock().unwrap() = Some((Verdict::Main, "renewed"));
        let lease = Timing::default().lease_ms;
        let now = 100 * MIN;
        // plenty of lease left: no hub call
        assert_eq!(e.step(Some(&held("s1", "agent-a", now + lease, now)), &[sess("s1", "READY")], &ops, now), Step::HeldByMine { session: "s1".into(), renewed: false });
        assert!(ops.claims.lock().unwrap().is_empty());
        // a third used: renew, at its prompt or busy with recent activity
        let due = held("s1", "agent-a", now + lease / 2, now);
        assert_eq!(e.step(Some(&due), &[sess("s1", "READY")], &ops, now), Step::HeldByMine { session: "s1".into(), renewed: true });
        assert_eq!(e.step(Some(&due), &[sess("s1", "BUSY")], &ops, now), Step::HeldByMine { session: "s1".into(), renewed: true });
        let n = ops.claims.lock().unwrap().len();
        // a live sidecar is not enough: ended, dead harness, unknown session, or stuck in BUSY
        let stuck = Sess { active_age_ms: Some(lease + 1), ..sess("s1", "BUSY") };
        for ss in [vec![], vec![Sess { ended: true, ..sess("s1", "READY") }], vec![Sess { harness_alive: Some(false), ..sess("s1", "READY") }], vec![stuck], vec![sess("s1", "NOT_RUNNING")], vec![sess("other", "READY")]] {
            assert_eq!(e.step(Some(&due), &ss, &ops, now), Step::HolderNotReady { session: "s1".into() }, "{ss:?}");
        }
        assert_eq!(ops.claims.lock().unwrap().len(), n, "no renewal without evidence");
        // another agent's main is none of this sidecar's business
        assert!(matches!(e.step(Some(&held("s9", "agent-b", now + 1, now)), &[sess("s1", "READY")], &ops, now), Step::HeldByOther { .. }));
        assert_eq!(ops.claims.lock().unwrap().len(), n);
    }

    #[test]
    fn a_winner_that_never_claims_runs_out_and_the_next_candidate_takes_main() {
        let ops = Fake::default();
        let (eb, _d) = election("agent-b", true);
        let t = 10 * MIN;
        // agent-a announced and died before claiming
        ops.cands.lock().unwrap().push(Cand { holder: holder("s-a", "agent-a"), priority: 0, at_ms: t });
        let ss = [sess("s-b", "READY")];
        assert!(matches!(eb.step(Some(&lapsed(Some(0), t)), &ss, &ops, t), Step::Stood { .. }));
        let t2 = t + main_lease::SETTLE_MS;
        assert!(matches!(eb.step(Some(&lapsed(Some(0), t2)), &ss, &ops, t2), Step::NotWinner { .. }));
        // the hub drops the dead candidacy after CANDIDACY_MS (live_candidates); the fake does it here
        ops.cands.lock().unwrap().retain(|c| c.holder.agent != "agent-a");
        let t3 = t + main_lease::CANDIDACY_MS + 1;
        let s3 = eb.step(Some(&lapsed(Some(0), t3)), &ss, &ops, t3);
        let s4 = eb.step(Some(&lapsed(Some(0), t3 + 1)), &ss, &ops, t3 + 1);
        assert!(matches!(s3, Step::Took { .. }) || matches!(s4, Step::Took { .. }), "{s3:?} {s4:?}");
    }

    #[test]
    fn a_pinned_session_elsewhere_is_never_stood_against() {
        let (e, _d) = election("agent-a", true);
        let ops = Fake::default();
        let t = 10 * MIN;
        let mut v = lapsed(Some(0), t);
        v.pinned = Some("s-pinned".into());
        assert!(matches!(e.step(Some(&v), &[sess("s1", "READY")], &ops, t), Step::Stood { .. }));
        v.now_ms = t + main_lease::SETTLE_MS;
        assert!(matches!(e.step(Some(&v), &[sess("s1", "READY")], &ops, t + main_lease::SETTLE_MS), Step::NotWinner { .. }));
        assert!(ops.claims.lock().unwrap().is_empty());
    }
}
