//! T-3669 proving run (arc-011 P-30, B-20): E-35 / H-24, forward part.
//!
//!   cargo build -p termlink && cargo test -p termlink-sidecar --release --test t3669_forward_soak -- --ignored --nocapture
//!
//! E-35.1: across 1000 forwarded role messages, with lease moves and sidecar kills at random
//! points, no message is handed over twice and none is lost after STORED.
//!
//! One throwaway hub; `fx-s` sends role mail to `fx-y`; `fx-y`, `fx-x` and `fx-z` are three
//! agents of one project, each with its own store, sender, receiver, deliverer, forwarder
//! (forwarding on) and session transcript. The true main moves every 50 messages (mostly
//! between X and Z, sometimes to Y); each sidecar learns of it only at its own next lease
//! read, so forwards arrive at an agent that no longer holds main, and agents act on views
//! that lag. A kill is a crash: the sidecar's objects are dropped where they stand and
//! reopened from disk. Kills hit the store's write sequence, the deliver kill points and the
//! forward kill points; a plain restart is forced every 100 messages besides.
//! E-35.6: forward posts whose reply is lost (the hub stored it), posts that get no answer
//! (some past the one-minute deadline: UNCERTAIN), and posts the hub refuses.
//!
//! The lease VIEW is set by the test (as in t3669_forward.rs); the lease protocol itself is
//! proven by termlink-session's main_lease tests. `T3669_FORWARDS` and `T3669_SEED` override
//! the size and the seed. The short test below runs in the normal suite.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use termlink_session::main_lease::{Folded, Holder, LeaseClient, Row, Timing, Verdict, View, fold, view};
use termlink_sidecar::deliver::{self, Deliverer, Pulled};
use termlink_sidecar::forward::{self, Forwarder};
use termlink_sidecar::lease::Shared;
use termlink_sidecar::policy::BuiltIn;
use termlink_sidecar::pull::{PassResult, ReceiveConfig, Receiver};
use termlink_sidecar::send::{self, SendConfig, Sender};
use termlink_sidecar::store::{self, ChainStatus, Step, Store, now_ms};
use termlink_sidecar::testkit::Estate;
use termlink_sidecar::wire::Roster;

const MEMBERS: [&str; 4] = ["s", "y", "x", "z"];
const AGENTS: [&str; 3] = ["y", "x", "z"];

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn chance(&mut self, pct: u64) -> bool {
        self.below(100) < pct
    }
}

struct Side {
    store: Arc<Store>,
    sender: Arc<Sender>,
    rx: Receiver,
    d: Deliverer,
    fwd: Forwarder,
    lease: Arc<Shared>,
}

fn session(who: &str) -> String {
    format!("S-{who}")
}

fn side(e: &Estate, id: &str, who: &str, transcript: Option<&Path>) -> Side {
    let agent = format!("fx-{who}");
    let instance = format!("inst-{who}");
    let root = e.store_root().join(&instance);
    std::fs::create_dir_all(&root).unwrap();
    let store = Arc::new(Store::open(&root, &agent).unwrap());
    let sender = Arc::new(
        Sender::new(
            SendConfig {
                agent: agent.clone(),
                instance: instance.clone(),
                identity: e.identity(who).unwrap(),
                hub: e.hub_addr(),
                declared_hub_id: id.to_string(),
                queue_path: e.root().join(format!("outbox-{instance}.sqlite")),
                timeout: Duration::from_secs(10),
                pump_interval: None,
            },
            store.clone(),
        )
        .unwrap(),
    );
    let mut r = Roster::new();
    for w in MEMBERS {
        r.bind(&format!("fx-{w}"), e.identity(w).unwrap().verifying_key());
    }
    let rx = Receiver::new(
        ReceiveConfig {
            agent: agent.clone(),
            instance,
            hub: e.hub_addr(),
            declared_hub_id: id.to_string(),
            roster: r.clone(),
            timeout: Duration::from_secs(10),
            page: 50,
            poll_interval: None,
        },
        store.clone(),
        sender.clone(),
        Box::new(BuiltIn::new(r.clone())),
    )
    .unwrap();
    let lease = Shared::new(Some("proj-p".into()), 15_000);
    rx.set_lease(lease.clone());
    let d = Deliverer::new(&agent, store.clone(), Box::new(BuiltIn::new(r.clone())), Some(sender.clone()));
    let fwd = Forwarder::new(&agent, store.clone(), sender.clone(), lease.clone(), Box::new(BuiltIn::new(r)));
    d.set_forward_gate(fwd.gate());
    rx.set_forward_gate(fwd.gate());
    if let Some(t) = transcript {
        d.register_session(&session(who), t).unwrap();
        std::fs::write(store.dir().join(forward::FORWARD_ON_FLAG), b"").unwrap();
    }
    Side { store, sender, rx, d, fwd, lease }
}

const PROJECT: &str = "proj-p";

fn holder(who: &str) -> Holder {
    Holder { session: session(who), agent: format!("fx-{who}"), host: "h".into(), pid: 1, start: 0 }
}

/// A really claimed lease: the main-lease topic on the run's hub, claimed, renewed and released
/// through the same client the `termlink main` verbs use.
struct RealLease {
    rt: tokio::runtime::Runtime,
    timing: Timing,
}

impl RealLease {
    fn client(&self, e: &Estate, who: Option<&str>) -> LeaseClient {
        LeaseClient { addr: e.hub_addr(), auth: None, identity: who.map(|w| e.identity(w).unwrap()), timing: self.timing, obligation_topics: vec![] }
    }
}

fn held_by(holder: &str, generation: u64) -> View {
    let h = Holder { session: session(holder), agent: format!("fx-{holder}"), host: "h".into(), pid: 1, start: 0 };
    let mut f: Folded = fold(&[]);
    f.generation = generation;
    let row = Row { claim_id: "c".into(), claimer: h.claimer(), claimed_at: 0, claimed_until: i64::MAX };
    view("proj-p", &f, Some(&row), 10, Timing::default())
}

fn tool_call(transcript: &Path, tool: &str, frame: Option<&str>) {
    let mut recs = vec![
        json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": tool}]}}),
        json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": tool, "content": "ok"}]}}),
    ];
    if let Some(f) = frame {
        recs.push(json!({"type": "attachment", "attachment": {"type": "hook_additional_context", "content": [f], "toolUseID": tool}}));
    }
    recs.push(json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "next"}]}}));
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(transcript).unwrap();
    for r in recs {
        writeln!(f, "{r}").unwrap();
    }
}

struct Agent {
    who: &'static str,
    side: Option<Side>,
    transcript: PathBuf,
}

impl Agent {
    fn s(&self) -> &Side {
        self.side.as_ref().unwrap()
    }
}

#[derive(Default, Debug)]
struct Counts {
    sent: u64,
    lease_moves: u64,
    restarts_forced: u64,
    restarts_plain: u64,
    kills_store: u64,
    kills_deliver: u64,
    kills_forward: BTreeMap<String, u64>,
    faults_reply_lost: u64,
    faults_no_answer: u64,
    faults_refused: u64,
    crashes_in_post_window: u64,
    deadline_ticks: u64,
    frames: u64,
    frames_dropped_by_harness: u64,
    handed_over_at_an_agent_not_main_then: u64,
    iterations: u64,
    drain_rounds: u64,
}

impl Counts {
    fn kills(&self) -> u64 {
        self.restarts_forced + self.restarts_plain + self.kills_store + self.kills_deliver + self.kills_forward.values().sum::<u64>() + self.crashes_in_post_window
    }
}

struct Run {
    e: Estate,
    id: String,
    s: Side,
    agents: Vec<Agent>,
    truth: (&'static str, u64),
    rng: Rng,
    c: Counts,
    /// msg_id -> conv, in send order
    sent: Vec<(String, String)>,
    forwarded: BTreeSet<String>,
    reply_lost: BTreeSet<String>,
    uncertain: BTreeSet<String>,
    tool_n: u64,
    /// messages written into a session transcript so far
    shown: u64,
    faults: bool,
    /// op -> (calls, total ms), printed with T3669_TRACE
    op_ms: BTreeMap<u64, (u64, u64)>,
    /// the true main moves every this many messages; a forced restart every `kill_every`
    move_every: u64,
    kill_every: u64,
    real: Option<RealLease>,
    /// real lease only: released, the next holder's claim not yet granted
    pending_holder: Option<&'static str>,
}

fn disarm_all() {
    store::disarm();
    deliver::disarm_kill();
    forward::disarm_kill();
    send::arm_forward_fault(0);
}

impl Run {
    fn new(seed: u64, move_every: u64, kill_every: u64) -> Run {
        let e = Estate::create().unwrap();
        let id = e.hub_id().unwrap();
        let s = side(&e, &id, "s", None);
        let agents = AGENTS
            .iter()
            .map(|who| {
                let transcript = e.root().join(format!("transcript-{who}.jsonl"));
                std::fs::write(&transcript, "").unwrap();
                Agent { who, side: Some(side(&e, &id, who, Some(&transcript))), transcript }
            })
            .collect();
        Run {
            e,
            id,
            s,
            agents,
            truth: ("x", 1),
            rng: Rng(seed | 1),
            c: Counts::default(),
            sent: vec![],
            forwarded: BTreeSet::new(),
            reply_lost: BTreeSet::new(),
            uncertain: BTreeSet::new(),
            tool_n: 0,
            shown: 0,
            faults: true,
            op_ms: BTreeMap::new(),
            move_every,
            kill_every,
            real: None,
            pending_holder: None,
        }
    }

    /// A crash: everything the sidecar held in memory is gone; it reopens from disk.
    fn restart(&mut self, i: usize) {
        disarm_all();
        let a = &mut self.agents[i];
        a.side = None;
        a.side = Some(side(&self.e, &self.id, a.who, Some(&a.transcript)));
        // a starting sidecar reads the lease at once; sometimes that first read has not happened yet
        if self.rng.chance(70) {
            self.lease_read(i);
        }
    }

    /// One lease read of this sidecar. With a real lease: what the hub's main-lease topic says now
    /// (the holder first renews, as its prompts would). Otherwise the view the test dictates.
    fn lease_read(&mut self, i: usize) {
        if self.real.is_none() {
            self.agents[i].s().lease.set(now_ms(), Ok(held_by(self.truth.0, self.truth.1)));
            return;
        }
        self.real_step();
        let real = self.real.as_ref().unwrap();
        let who = self.agents[i].who;
        if self.truth.0 == who {
            let o = real.rt.block_on(real.client(&self.e, Some(who)).claim(PROJECT, &holder(who)));
            assert_eq!(o.verdict, Verdict::Main, "the holder's renewal: {}", o.message);
        }
        let o = real.rt.block_on(real.client(&self.e, None).status(PROJECT, None));
        match o.view {
            Some(v) => self.agents[i].s().lease.set(now_ms(), Ok(v)),
            None => self.agents[i].s().lease.set(now_ms(), Err(o.message)),
        }
    }

    /// With a real lease: a move is the holder's release followed by the next agent's claim, which
    /// the lease's own rules may make wait. Until it is taken nobody is main.
    fn real_step(&mut self) {
        let Some(next) = self.pending_holder else { return };
        let real = self.real.as_ref().unwrap();
        let o = real.rt.block_on(real.client(&self.e, Some(next)).claim(PROJECT, &holder(next)));
        if o.verdict == Verdict::Main {
            self.truth = (next, o.view.map(|v| v.generation).unwrap_or(0));
            self.pending_holder = None;
            self.c.lease_moves += 1;
        }
    }

    fn move_main(&mut self, next: &'static str) {
        let Some(real) = &self.real else {
            self.truth = (next, self.truth.1 + 1);
            self.c.lease_moves += 1;
            return;
        };
        if self.pending_holder.is_some() || next == self.truth.0 {
            return;
        }
        let old = self.truth.0;
        let o = real.rt.block_on(real.client(&self.e, Some(old)).release(PROJECT, &holder(old)));
        assert_eq!(o.action, "released", "{}", o.message);
        self.truth = ("", self.truth.1);
        self.pending_holder = Some(next);
    }

    fn store_kill(&mut self, pct: u64) -> bool {
        if self.faults && self.rng.chance(pct) {
            store::arm(Step::ALL[self.rng.below(Step::ALL.len() as u64) as usize]);
            return true;
        }
        false
    }

    fn send_some(&mut self) {
        for _ in 0..1 + self.rng.below(6) {
            let n = self.c.sent;
            let sent = self.s.sender.send("fx-y", "inst-y", None, &format!("role mail {n}"), None).expect("send");
            self.sent.push((sent.msg_id, sent.conv));
            self.c.sent += 1;
            if n > 0 && n.is_multiple_of(self.move_every) {
                // the main moves; nobody's view changes until its own next lease read
                let next = if self.rng.chance(15) {
                    "y"
                } else if self.truth.0 == "x" {
                    "z"
                } else {
                    "x"
                };
                self.move_main(next);
            }
            if n > 0 && n.is_multiple_of(self.kill_every) && self.faults {
                let i = self.rng.below(3) as usize;
                self.c.restarts_forced += 1;
                self.restart(i);
            }
        }
        self.s.sender.pump();
    }

    fn pass(&mut self, i: usize) -> usize {
        let armed = self.store_kill(6);
        let r = self.agents[i].s().rx.pass();
        store::disarm();
        match r {
            PassResult::CaughtUp { handled } => handled,
            PassResult::Stalled { handled, reason } => {
                if armed && reason.contains("failpoint") {
                    self.c.kills_store += 1;
                    self.restart(i);
                }
                handled
            }
            other => panic!("pass at {}: {other:?}", self.agents[i].who),
        }
    }

    fn note_tick(&mut self, t: &forward::Tick) {
        self.forwarded.extend(t.forwarded.iter().cloned());
        self.uncertain.extend(t.uncertain.iter().cloned());
    }

    fn tick(&mut self, i: usize) -> usize {
        let roll = if self.faults { self.rng.below(100) } else { 100 };
        let now = now_ms();
        if roll < 10 {
            // E-35.6: the hub stores the forward, the reply is lost
            send::arm_forward_fault(1);
            let t = self.agents[i].s().fwd.tick(now);
            self.c.faults_reply_lost += t.open.len() as u64;
            self.reply_lost.extend(t.open.iter().cloned());
            self.note_tick(&t);
            self.after_unanswered(i, &t, now);
        } else if roll < 16 {
            // no answer at all
            send::arm_forward_fault(2);
            let t = self.agents[i].s().fwd.tick(now);
            self.c.faults_no_answer += t.open.len() as u64;
            self.note_tick(&t);
            self.after_unanswered(i, &t, now);
        } else if roll < 19 {
            send::arm_forward_fault(3);
            let t = self.agents[i].s().fwd.tick(now);
            self.c.faults_refused += t.aborted.len() as u64;
            self.note_tick(&t);
        } else if roll < 29 {
            let k = forward::KillPoint::ALL[self.rng.below(4) as usize];
            forward::arm_kill(k);
            let t = self.agents[i].s().fwd.tick(now);
            self.note_tick(&t);
            if t.idle.as_deref() == Some(forward::KILLED) {
                *self.c.kills_forward.entry(format!("{k:?}")).or_default() += 1;
                self.restart(i);
            }
        } else if roll < 34 {
            // a write that fails inside the tick (not a crash: the code goes on), then a crash
            store::arm(Step::ALL[self.rng.below(Step::ALL.len() as u64) as usize]);
            let t = self.agents[i].s().fwd.tick(now);
            self.note_tick(&t);
            self.c.kills_store += 1;
            self.restart(i);
        } else {
            let t = self.agents[i].s().fwd.tick(now);
            self.note_tick(&t);
            disarm_all();
            return t.forwarded.len() + t.aborted.len();
        }
        disarm_all();
        1
    }

    /// After a tick whose posts got no answer: sometimes the deadline passes with the fault still
    /// there (UNCERTAIN), sometimes the sidecar crashes with the intent open.
    fn after_unanswered(&mut self, i: usize, t: &forward::Tick, now: u64) {
        if t.open.is_empty() {
            return;
        }
        if self.rng.chance(25) {
            self.c.deadline_ticks += 1;
            let late = self.agents[i].s().fwd.tick(now + forward::FORWARD_DEADLINE_MS + 1_000);
            self.note_tick(&late);
        }
        if self.rng.chance(35) {
            self.c.crashes_in_post_window += 1;
            self.restart(i);
        }
    }

    /// A tool call ends in this agent's session: the hook pulls, as `api::pull` does.
    fn pull(&mut self, i: usize) -> usize {
        self.tool_n += 1;
        let tool = format!("toolu_{}", self.tool_n);
        let who = self.agents[i].who;
        let dk = if self.faults && self.rng.chance(8) {
            let k = [deliver::KillPoint::AfterClaim, deliver::KillPoint::AfterRecord, deliver::KillPoint::AfterClaimed][self.rng.below(3) as usize];
            deliver::arm_kill(k);
            true
        } else {
            self.store_kill(4)
        };
        let a = &self.agents[i];
        let not_main = a.s().lease.not_main(&format!("fx-{who}"), &session(who), now_ms()).is_some();
        let r = if not_main { a.s().d.pull_bound(&session(who), "post-tool-use", Some(&tool)) } else { a.s().d.pull(&session(who), "post-tool-use", Some(&tool)) };
        disarm_all();
        match r {
            Ok(Pulled::Frame { frame, .. }) => {
                self.c.frames += 1;
                let dropped = self.faults && self.rng.chance(8);
                if dropped {
                    self.c.frames_dropped_by_harness += 1;
                    tool_call(&a.transcript, &tool, None);
                } else {
                    tool_call(&a.transcript, &tool, Some(&frame.text));
                    self.shown += frame.msg_ids.len() as u64;
                    if self.truth.0 != who {
                        self.c.handed_over_at_an_agent_not_main_then += frame.msg_ids.len() as u64;
                    }
                }
                frame.msg_ids.len()
            }
            Ok(Pulled::Nothing { .. }) => {
                tool_call(&a.transcript, &tool, None);
                0
            }
            Err(err) if dk && (err.contains(deliver::KILLED) || err.contains("failpoint")) => {
                tool_call(&a.transcript, &tool, None);
                if err.contains(deliver::KILLED) {
                    self.c.kills_deliver += 1;
                } else {
                    self.c.kills_store += 1;
                }
                self.restart(i);
                1
            }
            Err(err) => panic!("pull at {who}: {err}"),
        }
    }

    /// The daemon's sweep decides the attempts still open. Sometimes instead one attempt is
    /// decided with a kill point armed, and the sidecar crashes there.
    fn finalize(&mut self, i: usize) {
        let a = &self.agents[i];
        if !(self.faults && self.rng.chance(10)) {
            a.s().d.sweep(now_ms(), u64::MAX);
            return;
        }
        let names = a.s().store.states_with_prefix("delivery-").unwrap();
        if names.is_empty() {
            return;
        }
        let nonce = names[self.rng.below(names.len() as u64) as usize]["delivery-".len()..].to_owned();
        deliver::arm_kill([deliver::KillPoint::BeforeHandedOver, deliver::KillPoint::BeforeAbsent][self.rng.below(2) as usize]);
        let r = a.s().d.finalize(&nonce, false);
        disarm_all();
        match r {
            Ok(_) => {}
            Err(err) if err.contains(deliver::KILLED) => {
                self.c.kills_deliver += 1;
                self.restart(i);
            }
            Err(err) => panic!("finalize at {}: {err}", self.agents[i].who),
        }
    }

    fn pumps(&mut self) -> usize {
        let mut moved = 0;
        for a in &self.agents {
            a.s().sender.pump();
        }
        self.s.sender.pump();
        if let PassResult::CaughtUp { handled } = self.s.rx.pass() {
            moved += handled;
        }
        moved
    }

    fn step(&mut self, target: u64) {
        self.c.iterations += 1;
        let i = self.rng.below(3) as usize;
        let op = self.rng.below(20);
        let t0 = std::time::Instant::now();
        self.step_op(op, i, target);
        let ms = t0.elapsed().as_millis() as u64;
        let slot = self.op_ms.entry(op).or_default();
        slot.0 += 1;
        slot.1 += ms;
        if std::env::var("T3669_TRACE").is_ok() && self.c.iterations.is_multiple_of(100) {
            eprintln!("it={} sent={} fwd={} frames={} kills={} op_ms={:?}", self.c.iterations, self.c.sent, self.forwarded.len(), self.c.frames, self.c.kills(), self.op_ms);
        }
    }

    fn step_op(&mut self, op: u64, i: usize, target: u64) {
        match op {
            0..=2 => {
                if (self.forwarded.len() as u64) < target && self.c.sent < self.shown + 40 {
                    self.send_some();
                }
            }
            3..=5 => {
                self.pass(i);
                // the daemon runs the forwarder at arrival and when the lease read changes (CR-8.9);
                // not always here, so the tick-only path stays exercised too
                if self.agents[i].s().fwd.due(now_ms()) && self.rng.chance(70) {
                    self.tick(i);
                }
            }
            6..=8 => {
                self.tick(i);
            }
            9..=11 => {
                self.pull(i);
            }
            12..=13 => self.finalize(i),
            14..=15 => {
                self.pumps();
            }
            16..=18 => self.lease_read(i),
            _ => {
                if self.faults && self.rng.chance(20) {
                    self.c.restarts_plain += 1;
                    self.restart(i);
                }
            }
        }
    }

    /// No more faults: every sidecar reads the lease, reads its inbox, forwards, hands over and
    /// decides its open attempts until nothing moves any more.
    fn drain(&mut self) {
        self.faults = false;
        disarm_all();
        let mut quiet = 0;
        while quiet < 3 {
            self.c.drain_rounds += 1;
            assert!(self.c.drain_rounds < 400, "the drain does not converge: {:?}", self.c);
            std::thread::sleep(Duration::from_millis(2));
            let mut moved = self.pumps();
            for i in 0..3 {
                self.lease_read(i);
                moved += self.pass(i);
                moved += self.tick(i);
                moved += self.pull(i);
                self.agents[i].s().d.sweep(now_ms(), u64::MAX);
                moved += self.agents[i].s().d.open_attempts().len();
            }
            moved += self.pumps();
            quiet = if moved == 0 { quiet + 1 } else { 0 };
        }
    }

    fn own_count(&self, i: usize, conv: &str, id: &str, event: &str) -> usize {
        self.agents[i].s().store.chain_lines(conv).unwrap_or_default().iter().filter(|l| l.msg_id == id && l.event == event && l.peer_ts_ms.is_none()).count()
    }

    fn report(&self, seed: u64) -> serde_json::Value {
        // what each session was shown, per message id
        let mut shown: BTreeMap<&str, Vec<&'static str>> = BTreeMap::new();
        for a in &self.agents {
            let text = std::fs::read_to_string(&a.transcript).unwrap();
            for line in text.lines().filter(|l| l.contains("hook_additional_context")) {
                for (id, _) in &self.sent {
                    if line.contains(&format!("msg_id={id}")) {
                        shown.entry(id.as_str()).or_default().push(a.who);
                    }
                }
            }
        }
        let (mut lost, mut twice, mut record_wrong, mut no_via, mut sender_blind) = (vec![], vec![], vec![], vec![], vec![]);
        let mut at: BTreeMap<&str, u64> = BTreeMap::new();
        let (mut forwarded, mut reopened, mut uncertain_lines, mut forwards_total, mut stale_total) = (0u64, 0u64, 0u64, 0u64, 0u64);
        for (id, conv) in &self.sent {
            let places = shown.get(id.as_str()).cloned().unwrap_or_default();
            match places.len() {
                0 => lost.push(id.clone()),
                1 => *at.entry(places[0]).or_default() += 1,
                _ => twice.push((id.clone(), places.clone())),
            }
            let handed: usize = (0..3).map(|i| self.own_count(i, conv, id, deliver::HANDED_OVER)).sum();
            if handed != 1 || self.own_count(0, conv, id, "STORED") != 1 {
                record_wrong.push((id.clone(), handed));
            }
            let y = self.agents[0].s().store.chain_lines(conv).unwrap_or_default();
            let mine = |ev: &str| y.iter().filter(|l| l.peer_ts_ms.is_none() && l.msg_id == *id && l.event == ev).collect::<Vec<_>>();
            let fw = mine(forward::FORWARDED);
            forwards_total += fw.len() as u64;
            if !fw.is_empty() {
                forwarded += 1;
            }
            reopened += u64::from(!mine(forward::FORWARD_READMIT).is_empty());
            stale_total += mine(forward::FORWARD_READMIT).len() as u64;
            uncertain_lines += u64::from(!mine(forward::FORWARD_UNCERTAIN).is_empty());
            // E-143: every stored forward has its VIA notice
            let via = mine(forward::VIA);
            for f in &fw {
                let fid = f.reason.as_deref().unwrap_or("").split_whitespace().find_map(|w| w.strip_prefix("id=")).unwrap_or("?").to_owned();
                if !via.iter().any(|v| v.reason.as_deref() == Some(format!("id={fid}").as_str())) {
                    no_via.push(id.clone());
                }
            }
            // the sender's record names exactly one agent that handed it over
            let s_lines = self.s.store.chain_lines(conv).unwrap_or_default();
            let who: BTreeSet<&str> = s_lines.iter().filter(|l| l.msg_id == *id && l.peer_ts_ms.is_some() && l.event == deliver::HANDED_OVER).map(|l| l.sender.as_str()).collect();
            if who.len() != 1 {
                sender_blind.push((id.clone(), who.len()));
            }
        }
        // a message that did not end well: its whole record at every copy, before the stores are deleted
        for id in lost.iter().chain(twice.iter().map(|(i, _)| i)).chain(record_wrong.iter().map(|(i, _)| i)).collect::<BTreeSet<_>>() {
            let conv = &self.sent.iter().find(|(i, _)| i == id).unwrap().1;
            println!("TRACE {id} conv={conv} truth={:?}", self.truth);
            for (who, st) in self.agents.iter().map(|a| (a.who, a.s())).chain([("s", &self.s)]) {
                for l in st.store.chain_lines(conv).unwrap_or_default().iter().filter(|l| l.msg_id == *id) {
                    println!("TRACE   {who} {} {} ts={:?} {}", if l.peer_ts_ms.is_some() { "peer" } else { "own " }, l.event, l.ts_ms, l.reason.as_deref().unwrap_or(""));
                }
                println!("TRACE   {who} claims={:?} pending={} lease={:?}", st.store.claims_for(id), st.d.pending().contains(id), st.lease.holder_agent(now_ms()));
                for e in st.store.attention_entries().iter().filter(|e| e.contains(id.as_str()) || e.contains(conv.as_str())) {
                    println!("TRACE   {who} attention: {}", e.chars().take(300).collect::<String>());
                }
            }
        }
        let mut chains_broken = 0;
        for a in &self.agents {
            for conv in a.s().store.conversations() {
                if !matches!(a.s().store.verify_chain(&conv), Ok(ChainStatus::Intact { .. })) {
                    chains_broken += 1;
                }
            }
        }
        json!({
            "seed": seed, "messages": self.sent.len(), "messages_forwarded": forwarded, "forwards_stored": forwards_total,
            "lease_moves": self.c.lease_moves, "kills": self.c.kills(),
            "kills_by_kind": {"forced_restart": self.c.restarts_forced, "plain_restart": self.c.restarts_plain, "store_write": self.c.kills_store,
                "deliver": self.c.kills_deliver, "forward": self.c.kills_forward, "crash_with_post_unanswered": self.c.crashes_in_post_window},
            "posts_reply_lost": self.c.faults_reply_lost, "messages_with_a_lost_reply": self.reply_lost.len(), "posts_no_answer": self.c.faults_no_answer,
            "posts_refused": self.c.faults_refused, "deadline_ticks": self.c.deadline_ticks, "messages_uncertain_at_some_point": uncertain_lines,
            "messages_reopened_after_stale": reopened, "reopenings": stale_total,
            "frames": self.c.frames, "frames_dropped_by_harness": self.c.frames_dropped_by_harness,
            "handed_over_at": at, "handed_over_at_an_agent_not_main_then": self.c.handed_over_at_an_agent_not_main_then,
            "iterations": self.c.iterations, "drain_rounds": self.c.drain_rounds,
            "lost_after_stored": lost.len(), "handed_over_twice": twice.len(), "record_not_exactly_one_hand_over": record_wrong.len(),
            "forward_without_via": no_via.len(), "sender_record_without_one_hand_over": sender_blind.len(), "chains_broken": chains_broken,
            "detail": {"lost": lost.iter().take(5).collect::<Vec<_>>(), "twice": twice.iter().take(5).collect::<Vec<_>>(),
                "record": record_wrong.iter().take(5).collect::<Vec<_>>(), "sender": sender_blind.iter().take(5).collect::<Vec<_>>()},
        })
    }
}

fn prove(target: u64, seed: u64, move_every: u64, kill_every: u64) -> serde_json::Value {
    prove_on(target, seed, move_every, kill_every, false)
}

fn prove_on(target: u64, seed: u64, move_every: u64, kill_every: u64, real: bool) -> serde_json::Value {
    let mut run = Run::new(seed, move_every, kill_every);
    if real {
        // short waits between a release and the next claim; the lease itself outlives the gaps between renewals
        let lease = RealLease {
            rt: tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap(),
            timing: Timing { lease_ms: 120_000, quiet_ms: 300, cooldown_ms: 300 },
        };
        let o = lease.rt.block_on(lease.client(&run.e, Some("x")).claim(PROJECT, &holder("x")));
        assert_eq!(o.verdict, Verdict::Main, "first claim: {}", o.message);
        run.truth = ("x", o.view.map(|v| v.generation).unwrap_or(0));
        run.real = Some(lease);
    }
    for i in 0..3 {
        run.lease_read(i);
    }
    // faults stay on until the target is forwarded AND nine in ten messages have reached a session
    while (run.forwarded.len() as u64) < target || run.shown * 10 < run.c.sent * 9 {
        assert!(run.c.iterations < target * 400 + 20_000, "the run is not forwarding: {:?}", run.c);
        run.step(target);
    }
    run.drain();
    let r = run.report(seed);
    println!("SOAK-E35 {r}");
    r
}

/// The same run on a really claimed lease: every sidecar's view is a read of the hub's main-lease
/// topic, and the main moves by release and claim.
#[test]
#[ignore = "proving run on a real lease; run with --release -- --ignored --nocapture"]
fn soak_e35_real_lease_none_handed_over_twice_none_lost() {
    let target: u64 = std::env::var("T3669_FORWARDS").ok().and_then(|s| s.parse().ok()).unwrap_or(300);
    let seed: u64 = std::env::var("T3669_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(20261208);
    let r = prove_on(target, seed, 50, 100, true);
    assert_clean(&r);
    assert!(r["messages_forwarded"].as_u64().unwrap() >= target, "{r}");
    assert!(r["lease_moves"].as_u64().unwrap() >= target / 100, "{r}");
}

fn assert_clean(r: &serde_json::Value) {
    for k in ["lost_after_stored", "handed_over_twice", "record_not_exactly_one_hand_over", "forward_without_via", "sender_record_without_one_hand_over", "chains_broken"] {
        assert_eq!(r[k], 0, "{k}: {}", r["detail"]);
    }
}

#[test]
fn e35_short_run_no_forwarded_message_is_handed_over_twice_or_lost() {
    let seed: u64 = std::env::var("T3669_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(20261208);
    // the same run in small: the main moves every 10 messages, a forced restart every 20.
    // How long the fault phase lasts depends on timing, so only a floor is asserted on the counts.
    let r = prove(40, seed, 10, 20);
    assert_clean(&r);
    assert!(r["messages_forwarded"].as_u64().unwrap() >= 40, "{r}");
    assert!(r["kills"].as_u64().unwrap() >= 1 && r["lease_moves"].as_u64().unwrap() >= 2, "{r}");
}

#[test]
#[ignore = "proving run: 1000 forwards; run with --release -- --ignored --nocapture"]
fn soak_e35_1000_forwards_none_handed_over_twice_none_lost() {
    let target: u64 = std::env::var("T3669_FORWARDS").ok().and_then(|s| s.parse().ok()).unwrap_or(1000);
    let seed: u64 = std::env::var("T3669_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(20261208);
    let r = prove(target, seed, 50, 100);
    assert_clean(&r);
    assert!(r["messages_forwarded"].as_u64().unwrap() >= target, "{r}");
    assert!(r["lease_moves"].as_u64().unwrap() >= target / 50, "one lease move per 50 messages: {r}");
    assert!(r["kills"].as_u64().unwrap() >= target / 100, "one kill per 100 messages: {r}");
    assert!(r["messages_with_a_lost_reply"].as_u64().unwrap() >= target / 20, "E-35.6: 50 lost replies per 1000: {r}");
}
