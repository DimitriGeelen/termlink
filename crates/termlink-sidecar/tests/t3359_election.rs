//! T-3359 (OD-18, R-67.a): the election of the project's main against a real hub and a really
//! claimed lease. Nobody prompts anywhere in these tests: every change of main is made by the
//! election code of the agents' sidecars.
//!
//! The lease timings are shortened through the client's own `Timing` (the same way the
//! forward proving run does it); the rule is the production rule.

use std::sync::Arc;
use std::time::{Duration, Instant};

use termlink_session::main_lease::{self, Event, Holder, LeaseClient, Timing, Verdict, View};
use termlink_sidecar::election::{self, Election, HubOps, Sess, Step};
use termlink_sidecar::store::{Store, now_ms};
use termlink_sidecar::testkit::Estate;

const PROJECT: &str = "proj-election";
const T: Timing = Timing { lease_ms: 3_000, quiet_ms: 1_000, cooldown_ms: 1_000 };
const SETTLE_MS: u64 = 1_500;

fn client(e: &Estate, who: Option<&str>) -> LeaseClient {
    LeaseClient { addr: e.hub_addr(), auth: None, identity: who.map(|w| e.identity(w).unwrap()), timing: T, obligation_topics: vec![] }
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
}

struct Agent {
    who: &'static str,
    election: Election,
    ops: HubOps,
    steps: Vec<Step>,
}

impl Agent {
    fn new(e: &Estate, who: &'static str) -> Agent {
        let agent = format!("fx-{who}");
        let store = Arc::new(Store::open(&e.store_root(), &agent).unwrap());
        std::fs::write(store.dir().join(election::ELECTION_ON_FLAG), b"").unwrap();
        let mut election = Election::new(&agent, "h", store);
        election.settle_ms = SETTLE_MS;
        Agent { who, election, ops: HubOps { client: client(e, Some(who)), project: PROJECT.into(), rt: rt() }, steps: vec![] }
    }
    fn session(&self) -> String {
        format!("s-{}", self.who)
    }
    fn sess(&self, state: &str, ended: bool) -> Sess {
        Sess { name: self.session(), ended, harness_pid: None, harness_alive: None, ready: Some((state.into(), 100)), active_age_ms: Some(100), at_prompt: false }
    }
    fn took(&self) -> usize {
        self.steps.iter().filter(|s| matches!(s, Step::Took { .. })).count()
    }
}

fn read(e: &Estate, r: &tokio::runtime::Runtime) -> Option<View> {
    r.block_on(client(e, None).status(PROJECT, None)).view
}

/// Run every agent's election tick against the same fresh view until `done`, at most `max`.
fn run(e: &Estate, r: &tokio::runtime::Runtime, agents: &mut [Agent], sess: &dyn Fn(&Agent) -> Vec<Sess>, max: Duration, done: &dyn Fn(&View, &[Agent]) -> bool) -> View {
    let t0 = Instant::now();
    loop {
        let v = read(e, r).expect("the lease is readable");
        if done(&v, agents) {
            return v;
        }
        assert!(t0.elapsed() < max, "not done after {max:?}; view: holder {:?} state {} generation {}; steps: {:?}", v.holder, v.state, v.generation, agents.iter().map(|a| (a.who, a.steps.iter().rev().take(4).collect::<Vec<_>>())).collect::<Vec<_>>());
        for a in agents.iter_mut() {
            let ss = sess(a);
            let s = a.election.step(Some(&v), &ss, &a.ops, now_ms());
            a.steps.push(s);
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn acquires(e: &Estate, r: &tokio::runtime::Runtime) -> Vec<(u64, String, String, Option<String>)> {
    let (_, log) = r.block_on(client(e, None).read_log(PROJECT)).unwrap();
    log.iter()
        .filter_map(|l| match &l.event {
            Event::Acquire { generation, holder, reason, origin, .. } => Some((*generation, holder.session.clone(), reason.clone(), origin.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn with_no_main_and_nobody_typing_the_ready_agents_elect_exactly_one_and_keep_electing() {
    let e = Estate::create().unwrap();
    let r = rt();

    // A main that took the lease the built way and then goes away without releasing it.
    let x = Holder { session: "s-x".into(), agent: "fx-x".into(), host: "h".into(), pid: 1, start: 0 };
    let o = r.block_on(client(&e, Some("x")).claim(PROJECT, &x));
    assert_eq!(o.verdict, Verdict::Main, "{}", o.message);

    // Three other agents of the project, each with one session idle at its prompt. Created in
    // an order that is not the stable-id order.
    let mut agents = vec![Agent::new(&e, "d"), Agent::new(&e, "b"), Agent::new(&e, "c")];
    let ready = |a: &Agent| vec![a.sess("READY", false)];

    // While s-x holds main nobody stands and nobody takes it.
    let v = read(&e, &r).unwrap();
    for a in agents.iter_mut() {
        let s = a.election.step(Some(&v), &ready(a), &a.ops, now_ms());
        assert!(matches!(s, Step::HeldByOther { .. }), "{s:?}");
    }

    // s-x never renews. The lease lapses; after the quiet period and cooldown the three settle.
    let v = run(&e, &r, &mut agents, &ready, Duration::from_secs(40), &|v, _| v.holder.is_some() && v.holder.as_ref().unwrap().session != "s-x");
    let h = v.holder.clone().unwrap();
    assert_eq!((h.session.as_str(), h.agent.as_str()), ("s-b", "fx-b"), "the lowest stable id of the three wins");
    assert_eq!(v.generation, 2);
    assert_eq!(v.origin.as_deref(), Some(main_lease::ELECTION));
    assert_eq!(agents.iter().map(Agent::took).sum::<usize>(), 1, "exactly one agent took main");
    let acq = acquires(&e, &r);
    assert_eq!(acq.last().unwrap(), &(2, "s-b".to_string(), main_lease::ELECTION.to_string(), Some(main_lease::ELECTION.to_string())));
    // every agent announced itself on the hub before anyone claimed
    let cands = r.block_on(client(&e, None).candidates(PROJECT, 1)).unwrap();
    assert_eq!(cands.len(), 3, "{cands:?}");

    // The elected main keeps main past a whole lease while its session stays ready: its sidecar
    // renews on that evidence, and the others stay out.
    let t0 = Instant::now();
    let v = run(&e, &r, &mut agents, &ready, Duration::from_secs(30), &|_, _| t0.elapsed() > Duration::from_millis(2 * T.lease_ms));
    assert_eq!(v.holder.as_ref().map(|h| h.session.as_str()), Some("s-b"));
    assert_eq!(v.generation, 2, "no change of main while the holder is ready");
    assert!(agents[1].election.status_view()["renewed"].as_u64().unwrap() >= 1, "{}", agents[1].election.status_view());

    // The standing test "stuck holder with a live sidecar": s-b's session ends while its
    // sidecar keeps running. The sidecar renews nothing; the lease lapses; the next agent by
    // the rule (fx-c) becomes main. fx-b's sidecar never stands for the ended session.
    let b_gone = |a: &Agent| if a.who == "b" { vec![a.sess("READY", true)] } else { vec![a.sess("READY", false)] };
    let before_b = agents[1].steps.len();
    let v = run(&e, &r, &mut agents, &b_gone, Duration::from_secs(40), &|v, _| v.holder.as_ref().is_some_and(|h| h.session != "s-b"));
    let h = v.holder.clone().unwrap();
    assert_eq!((h.session.as_str(), h.agent.as_str()), ("s-c", "fx-c"));
    assert_eq!(v.generation, 3);
    assert_eq!(agents.iter().map(Agent::took).sum::<usize>(), 2, "one take per vacancy");
    let b_after: Vec<&Step> = agents[1].steps[before_b..].iter().collect();
    assert!(b_after.iter().any(|s| matches!(s, Step::HolderNotReady { .. })), "{b_after:?}");
    assert!(!b_after.iter().any(|s| matches!(s, Step::Stood { .. } | Step::Took { .. } | Step::HeldByMine { renewed: true, .. })), "{b_after:?}");
}

#[test]
fn with_no_ready_agent_main_stays_vacant_and_the_first_agent_that_becomes_ready_takes_it() {
    let e = Estate::create().unwrap();
    let r = rt();
    let mut agents = vec![Agent::new(&e, "a"), Agent::new(&e, "b")];
    // never held, and both agents are in a turn: nobody stands
    let busy = |a: &Agent| vec![a.sess("BUSY", false)];
    let t0 = Instant::now();
    let v = run(&e, &r, &mut agents, &busy, Duration::from_secs(20), &|_, _| t0.elapsed() > Duration::from_secs(3));
    assert!(v.holder.is_none());
    assert!(agents.iter().all(|a| a.steps.iter().all(|s| matches!(s, Step::NoReadySession { .. }))), "{:?}", agents.iter().map(|a| &a.steps).collect::<Vec<_>>());
    // fx-b finishes its turn and is at its prompt; fx-a is still busy. fx-b becomes main although
    // fx-a has the lower id: only a ready agent is a candidate.
    let b_ready = |a: &Agent| if a.who == "b" { vec![a.sess("READY", false)] } else { vec![a.sess("BUSY", false)] };
    let v = run(&e, &r, &mut agents, &b_ready, Duration::from_secs(30), &|v, _| v.holder.is_some());
    assert_eq!(v.holder.as_ref().map(|h| h.session.as_str()), Some("s-b"));
    assert_eq!(agents[0].took(), 0);
}
