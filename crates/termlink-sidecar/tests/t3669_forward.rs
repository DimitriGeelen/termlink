//! T-3669 (arc-011 P-30, B-20; ARC4 7) at L4 on a real hub: forward-once of role mail.
//!
//! E-32 (happy path across two sidecars), the E-34 refusals that need a receiver (holder
//! check, hop rule at Y, exact-instance mail, lease unknown / vacant), E-33.6 (b) (mail stored
//! while the lease was vacant is forwarded on the first tick after it names another agent),
//! E-165 (no intent, no forward), and the switch (off: nothing moves).
//!
//! Three agents of one project on one throwaway hub: `fx-s` sends, `fx-y` is not main, `fx-x`
//! holds main. Each has its own store, sender and receiver. The lease VIEW each sidecar reads
//! is set by the test (as tests/p5_withhold.rs does); the lease protocol itself is covered by
//! termlink-session's main_lease tests.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use termlink_session::main_lease::{Folded, Holder, Row, Timing, View, fold, view};
use termlink_sidecar::deliver::{Deliverer, Pulled};
use termlink_sidecar::forward::{self, Forwarder, State};
use termlink_sidecar::lease::Shared;
use termlink_sidecar::policy::BuiltIn;
use termlink_sidecar::pull::{PassResult, ReceiveConfig, Receiver};
use termlink_sidecar::send::{SendConfig, Sender};
use termlink_sidecar::store::{Store, now_ms};
use termlink_sidecar::testkit::Estate;
use termlink_sidecar::wire::{self, Roster};

fn rpc(e: &Estate, method: &str, params: Value) -> Value {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let resp = rt
        .block_on(termlink_session::client::rpc_call_addr_with_timeout(&e.hub_addr(), method, params, Duration::from_secs(10)))
        .unwrap();
    serde_json::to_value(&resp).unwrap()
}

struct Side {
    store: Arc<Store>,
    sender: Arc<Sender>,
    rx: Receiver,
    d: Deliverer,
    fwd: Forwarder,
    lease: Arc<Shared>,
}

/// The project's roster as every sidecar holds it: the three agents, bound by name.
fn roster(e: &Estate, who: &[&str]) -> Roster {
    let mut r = Roster::new();
    for w in who {
        r.bind(&format!("fx-{w}"), e.identity(w).unwrap().verifying_key());
    }
    r
}

fn side(e: &Estate, id: &str, who: &str, members: &[&str]) -> Side {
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
    let r = roster(e, members);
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
    Side { store, sender, rx, d, fwd, lease }
}

fn held_by(session: &str, agent: &str, generation: u64) -> View {
    let h = Holder { session: session.into(), agent: agent.into(), host: "h".into(), pid: 1, start: 0 };
    let mut f: Folded = fold(&[]);
    f.generation = generation;
    let row = Row { claim_id: "c".into(), claimer: h.claimer(), claimed_at: 0, claimed_until: i64::MAX };
    view("proj-p", &f, Some(&row), 10, Timing::default())
}

fn vacant() -> View {
    view("proj-p", &fold(&[]), None, 10, Timing::default())
}

/// Everyone's lease view names `agent` as main at `generation`.
fn lease_on(sides: &[&Side], agent: &str, generation: u64) {
    for s in sides {
        s.lease.set(now_ms(), Ok(held_by("S-main", agent, generation)));
    }
}

fn on(s: &Side) {
    std::fs::write(s.store.dir().join(forward::FORWARD_ON_FLAG), b"").unwrap();
}

struct World {
    e: Estate,
    id: String,
    s: Side,
    y: Side,
    x: Side,
    /// A third agent of the project: the main a lease moves to.
    z: Side,
}

fn world() -> World {
    let e = Estate::create().unwrap();
    let id = e.hub_id().unwrap();
    let members = ["s", "y", "x", "z"];
    let (s, y, x) = (side(&e, &id, "s", &members), side(&e, &id, "y", &members), side(&e, &id, "x", &members));
    let z = side(&e, &id, "z", &members);
    World { e, id, s, y, x, z }
}

/// `fx-s` sends role mail to `fx-y`; Y reads its inbox. Returns (conv, msg_id).
fn send_to_y(w: &World, body: &str) -> (String, String) {
    let sent = w.s.sender.send("fx-y", "inst-y", None, body, None).expect("send");
    w.s.sender.pump();
    assert!(matches!(w.y.rx.pass(), PassResult::CaughtUp { .. }));
    (sent.conv, sent.msg_id)
}

fn events(s: &Side, conv: &str, id: &str) -> Vec<String> {
    s.store.chain_lines(conv).unwrap_or_default().into_iter().filter(|l| l.msg_id == id && l.peer_ts_ms.is_none()).map(|l| l.event).collect()
}

fn fstate(s: &Side, conv: &str, id: &str, sender_fp: &str) -> State {
    forward::state(&s.store.chain_lines(conv).unwrap_or_default(), id, sender_fp)
}

/// The lines of `event` a PEER reported about `id`, as (peer fingerprint, reason).
fn peer_lines(s: &Side, conv: &str, id: &str, event: &str) -> Vec<(String, String)> {
    s.store
        .chain_lines(conv)
        .unwrap_or_default()
        .into_iter()
        .filter(|l| l.msg_id == id && l.peer_ts_ms.is_some() && l.event == event)
        .map(|l| (l.sender, l.reason.unwrap_or_default()))
        .collect()
}

fn count(s: &Side, conv: &str, id: &str, event: &str) -> usize {
    events(s, conv, id).iter().filter(|e| e.as_str() == event).count()
}

fn frame_ids(p: &Pulled) -> Vec<String> {
    match p {
        Pulled::Nothing { .. } => vec![],
        Pulled::Frame { frame, .. } => frame.msg_ids.clone(),
    }
}

/// The posts of `msg_type` on `agent`'s inbox, as the hub holds them.
fn inbox(w: &World, agent: &str, msg_type: &str) -> Vec<Value> {
    let r = rpc(&w.e, "channel.subscribe", json!({"topic": format!("inbox:{}/{agent}", w.id), "cursor": 0, "limit": 200}));
    r["result"]["messages"].as_array().cloned().unwrap_or_default().into_iter().filter(|m| m["msg_type"] == msg_type).collect()
}

fn payload_of(m: &Value) -> Vec<u8> {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.decode(m["payload_b64"].as_str().unwrap()).unwrap()
}

#[test]
fn e32_role_mail_is_forwarded_once_and_handed_over_only_at_the_main() {
    let w = world();
    let s_fp = w.s.sender.fingerprint().to_owned();
    lease_on(&[&w.y, &w.x], "fx-x", 7);
    on(&w.y);
    let (conv, id) = send_to_y(&w, "role mail for whoever is main");
    assert!(events(&w.y, &conv, &id).contains(&"STORED".to_string()), "STORED at Y first");
    let original = payload_of(&inbox(&w, "fx-y", wire::MSG_TYPE)[0]);

    let t = w.y.fwd.tick(now_ms());
    assert_eq!(t.forwarded, vec![id.clone()], "{t:?}");
    assert_eq!(fstate(&w.y, &conv, &id, &s_fp), State::Forwarded);
    assert!(frame_ids(&w.y.d.pull("S-y", "post-tool-use", Some("t1")).unwrap()).is_empty(), "final at Y: never handed over at Y");
    assert!(w.y.d.pending().is_empty(), "and not counted as waiting mail at Y");

    // exactly one FORWARD on X's inbox, signed by Y, carrying the original bytes and signature
    let posts = inbox(&w, "fx-x", wire::FORWARD_TYPE);
    assert_eq!(posts.len(), 1, "{posts:?}");
    let env: Value = serde_json::from_slice(&payload_of(&posts[0])).unwrap();
    assert_eq!((env["from_agent"].as_str(), env["via"].as_str(), env["to_agent"].as_str()), (Some("fx-y"), Some("inst-y"), Some("fx-x")));
    assert_eq!((env["generation"].as_u64(), env["hop"].as_u64()), (Some(7), Some(1)));
    assert_eq!(posts[0]["sender_id"], w.y.sender.fingerprint(), "the outer signer is Y");
    {
        use base64::Engine as _;
        let inner = base64::engine::general_purpose::STANDARD.decode(env["inner_b64"].as_str().unwrap()).unwrap();
        assert_eq!(inner, original, "inner bytes equal the original byte for byte");
    }
    assert_eq!(env["inner_topic"], format!("inbox:{}/fx-y", w.id), "the inner signature is for the original topic");

    // a second tick posts nothing more
    assert!(w.y.fwd.tick(now_ms()).forwarded.is_empty());
    assert_eq!(inbox(&w, "fx-x", wire::FORWARD_TYPE).len(), 1);

    // X admits it as its own message and hands it over once
    assert!(matches!(w.x.rx.pass(), PassResult::CaughtUp { .. }));
    let ev = events(&w.x, &conv, &id);
    assert!(ev.contains(&forward::FORWARD_IN.to_string()) && ev.contains(&"STORED".to_string()), "{ev:?}");
    let first = w.x.d.pull("S-main", "post-tool-use", Some("t1")).unwrap();
    assert_eq!(frame_ids(&first), vec![id.clone()], "handed over at X");
    assert!(frame_ids(&w.x.d.pull("S-main", "post-tool-use", Some("t2")).unwrap()).is_empty(), "once");
    // what X stored is the sender's message, from the sender
    let stored = w.x.store.chain_lines(&conv).unwrap().into_iter().find(|l| l.event == "STORED" && l.msg_id == id).unwrap();
    assert_eq!(stored.sender, s_fp, "the original sender, not the forwarder");

    // the sender hears from X (its stages name X's key), so it can see who has the message
    w.x.sender.pump();
    assert!(matches!(w.s.rx.pass(), PassResult::CaughtUp { .. }));
    let from_x: Vec<String> = w
        .s
        .store
        .chain_lines(&conv)
        .unwrap()
        .into_iter()
        .filter(|l| l.msg_id == id && l.sender == w.x.sender.fingerprint())
        .map(|l| l.event)
        .collect();
    assert!(from_x.contains(&"STORED".to_string()), "X's STORED reaches the sender: {from_x:?}");
    // E-32.4: the sender's record shows the VIA line, from Y, in this side's own words
    w.y.sender.pump();
    assert!(matches!(w.s.rx.pass(), PassResult::CaughtUp { .. }));
    let via: Vec<String> = peer_lines(&w.s, &conv, &id, forward::VIA).into_iter().filter(|(from, _)| from == w.y.sender.fingerprint()).map(|(_, r)| r).collect();
    assert_eq!(via, vec!["delivered via fx-y; main is fx-x (generation 7)".to_string()]);
    // and Y's status says what the forwarder did
    let sv = w.y.fwd.status_view();
    assert_eq!(sv["on"], true, "{sv}");

    // X never forwards what arrived as a forward, even if the lease later names another agent
    on(&w.x);
    lease_on(&[&w.x], "fx-y", 8);
    // (a fresh copy for this check: the first one is handed over already)
    let (conv2, id2) = send_to_y(&w, "second role mail");
    lease_on(&[&w.y], "fx-x", 7);
    assert_eq!(w.y.fwd.tick(now_ms()).forwarded, vec![id2.clone()]);
    lease_on(&[&w.x], "fx-x", 7);
    assert!(matches!(w.x.rx.pass(), PassResult::CaughtUp { .. }));
    lease_on(&[&w.x], "fx-y", 8);
    let t = w.x.fwd.tick(now_ms());
    assert!(t.forwarded.is_empty(), "hop rule: {t:?}");
    assert!(t.not_forwarded.iter().any(|(i, why)| i == &id2 && why.contains("arrived as a forward")), "{t:?}");
    assert!(inbox(&w, "fx-y", wire::FORWARD_TYPE).is_empty(), "nothing bounced back to Y");
    // ... and it is not left waiting for a forwarder that will never move it: X, although no longer
    // main and with forwarding on, hands the forward it accepted to its own session
    assert_eq!(frame_ids(&w.x.d.pull("S-x", "post-tool-use", Some("t3")).unwrap()), vec![id2], "delivered at the agent that accepted it");
    let _ = conv2;
}

#[test]
fn nothing_is_forwarded_with_the_switch_off_or_on_a_lease_that_names_no_other_agent() {
    let w = world();
    let s_fp = w.s.sender.fingerprint().to_owned();
    lease_on(&[&w.y, &w.x], "fx-x", 7);
    let (conv, id) = send_to_y(&w, "waits at Y");

    // switch off: nothing moves, and the tick says why
    let t = w.y.fwd.tick(now_ms());
    assert!(t.forwarded.is_empty() && t.idle.as_deref().unwrap_or("").contains("off"), "{t:?}");
    assert!(inbox(&w, "fx-x", wire::FORWARD_TYPE).is_empty());
    assert_eq!(w.y.d.pending(), vec![id.clone()], "offerable at Y as before");

    on(&w.y);
    // E-34 (f): lease unknown, stale, vacant, or held by this agent itself: delivered at Y as before
    let unknown = Shared::new(Some("proj-p".into()), 15_000);
    for (label, set) in [
        ("unknown", Box::new(|| w.y.lease.set(now_ms(), Err("hub down".into()))) as Box<dyn Fn()>),
        ("stale", Box::new(|| w.y.lease.set(now_ms().saturating_sub(10 * 60_000), Ok(held_by("S-main", "fx-x", 7))))),
        ("vacant", Box::new(|| w.y.lease.set(now_ms(), Ok(vacant())))),
        ("own", Box::new(|| w.y.lease.set(now_ms(), Ok(held_by("S-y", "fx-y", 7))))),
    ] {
        set();
        let t = w.y.fwd.tick(now_ms());
        assert!(t.forwarded.is_empty() && t.idle.is_some(), "{label}: {t:?}");
        assert_eq!(fstate(&w.y, &conv, &id, &s_fp), State::None, "{label}");
        assert_eq!(w.y.d.pending(), vec![id.clone()], "{label}: still offerable at Y");
    }
    assert!(inbox(&w, "fx-x", wire::FORWARD_TYPE).is_empty());
    drop(unknown);

    // E-33.6 (b): stored while the lease was vacant, forwarded on the first tick after it names X
    lease_on(&[&w.y], "fx-x", 9);
    assert_eq!(w.y.fwd.tick(now_ms()).forwarded, vec![id.clone()]);
    let env: Value = serde_json::from_slice(&payload_of(&inbox(&w, "fx-x", wire::FORWARD_TYPE)[0])).unwrap();
    assert_eq!(env["generation"], 9);
}

#[test]
fn e34_exact_instance_mail_stays_and_a_forward_for_a_lease_x_does_not_hold_is_not_handed_over() {
    let w = world();
    lease_on(&[&w.y, &w.x], "fx-x", 7);
    on(&w.y);

    // (e) mail of a conversation bound to an exact session of Y is that session's: never forwarded
    let (conv, id) = send_to_y(&w, "for one exact session");
    assert!(w.y.d.bind(&conv, "S-y").unwrap());
    let t = w.y.fwd.tick(now_ms());
    assert!(t.forwarded.is_empty(), "{t:?}");
    assert!(t.not_forwarded.iter().any(|(i, why)| i == &id && why.contains("bound to an exact session")), "{t:?}");
    assert_eq!(frame_ids(&w.y.d.pull("S-y", "post-tool-use", Some("t1")).unwrap()), vec![id], "delivered at Y as addressed");

    // the lease moves between Y's forward and X's read: X is no longer main
    let (conv2, id2) = send_to_y(&w, "role mail, lease moves in flight");
    assert_eq!(w.y.fwd.tick(now_ms()).forwarded, vec![id2.clone()]);
    lease_on(&[&w.x], "fx-z", 8);
    assert!(matches!(w.x.rx.pass(), PassResult::CaughtUp { .. }));
    let ev = events(&w.x, &conv2, &id2);
    assert!(ev.contains(&forward::FORWARD_STALE.to_string()), "{ev:?}");
    assert!(!ev.contains(&"STORED".to_string()) && !ev.contains(&forward::FORWARD_IN.to_string()), "not admitted at X: {ev:?}");
    assert!(frame_ids(&w.x.d.pull("S-x", "post-tool-use", Some("t1")).unwrap()).is_empty(), "no hand-over at X");
    assert!(w.x.store.attention_entries().iter().any(|l| l.contains("forward-stale")), "and it is shown");

    // a lease X cannot read: the forward is not judged, it stays on the hub for the next pass
    let (conv3, id3) = send_to_y(&w, "role mail, X's lease unknown");
    std::thread::sleep(Duration::from_millis(3));
    lease_on(&[&w.y], "fx-x", 7);
    // (the stale message above was reopened at Y by X's FORWARD_STALE, so this tick forwards it again too)
    let mut again = w.y.fwd.tick(now_ms()).forwarded;
    again.sort();
    let mut want = vec![id2.clone(), id3.clone()];
    want.sort();
    assert_eq!(again, want);
    w.x.lease.set(now_ms(), Err("hub down".into()));
    assert!(matches!(w.x.rx.pass(), PassResult::Stalled { .. }), "held, not dropped");
    lease_on(&[&w.x], "fx-x", 7);
    assert!(matches!(w.x.rx.pass(), PassResult::CaughtUp { .. }));
    assert!(events(&w.x, &conv3, &id3).contains(&"STORED".to_string()), "admitted once the lease is readable");
    let mut handed = frame_ids(&w.x.d.pull("S-main", "post-tool-use", Some("t2")).unwrap());
    handed.sort();
    assert_eq!(handed, want, "both handed over at X, each once");
    assert!(frame_ids(&w.x.d.pull("S-main", "post-tool-use", Some("t3")).unwrap()).is_empty());
}

#[test]
fn e34_a_forward_from_outside_the_roster_or_with_a_changed_message_is_refused_at_x() {
    let w = world();
    lease_on(&[&w.x], "fx-x", 7);
    // `fx-c` is not in the project's roster; it has hub access and its own key.
    let c = side(&w.e, &w.id, "c", &["s", "y", "x", "z", "c"]);
    let orig = wire::sign(
        &w.e.identity("s").unwrap(),
        &format!("inbox:{}/fx-y", w.id),
        1_800_000_000_000,
        &wire::Msg {
            from: w.s.sender.fingerprint().to_owned(),
            from_agent: "fx-s".into(),
            from_instance: "inst-s".into(),
            to_agent: "fx-y".into(),
            to_instance: "inst-y".into(),
            conv: "conv-forged".into(),
            msg_id: "00112233445566778899aabbccddeeff".into(),
            seq: 0,
            priority: "0".into(),
            ts_ms: 1,
            body: "original".into(),
        },
    );
    // (a) a valid original, wrapped and signed by the project-foreign `fx-c`
    let by_c = c.sender.wrap_forward("fx-x", 7, 1, now_ms() as i64, &orig);
    assert_eq!(c.sender.post_forward(&by_c), termlink_sidecar::send::ForwardPost::Stored, "the hub takes the post (cards are not enforced here)");
    // (b) Y's own envelope around a message with one byte changed
    let mut flipped = orig.clone();
    let at = flipped.payload.iter().position(|b| *b == b'o').unwrap();
    flipped.payload[at] = b'0';
    let bad = w.y.sender.wrap_forward("fx-x", 7, 1, now_ms() as i64, &flipped);
    assert_eq!(w.y.sender.post_forward(&bad), termlink_sidecar::send::ForwardPost::Stored);

    assert!(matches!(w.x.rx.pass(), PassResult::CaughtUp { handled: 2 }));
    assert!(w.x.d.pending().is_empty(), "nothing admitted");
    assert!(frame_ids(&w.x.d.pull("S-main", "post-tool-use", Some("t1")).unwrap()).is_empty(), "no hand-over");
    let refused: Vec<String> = w
        .x
        .store
        .conversations()
        .iter()
        .flat_map(|c| w.x.store.chain_lines(c).unwrap_or_default())
        .filter(|l| l.event == "REFUSED")
        .filter_map(|l| l.reason)
        .collect();
    assert!(refused.contains(&"forward-outer".to_string()) && refused.contains(&"forward-inner".to_string()), "each recorded with its reason: {refused:?}");
    assert_eq!(w.x.store.attention_entries().iter().filter(|l| l.contains("refused")).count(), 2, "and shown");
}

#[test]
fn e165_a_forward_intent_that_cannot_be_written_means_no_forward() {
    let w = world();
    lease_on(&[&w.y, &w.x], "fx-x", 7);
    on(&w.y);
    let (conv, id) = send_to_y(&w, "the chain cannot take the intent");
    // The chain refuses the next line (the store's own fault injector: the write that a full disk fails).
    termlink_sidecar::store::arm(termlink_sidecar::store::Step::AppendChain);
    let t = w.y.fwd.tick(now_ms());
    termlink_sidecar::store::disarm();
    assert!(t.forwarded.is_empty() && t.open.is_empty(), "{t:?}");
    assert!(t.not_forwarded.iter().any(|(i, why)| i == &id && why.contains("intent could not be written")), "the tick says why: {t:?}");
    assert!(inbox(&w, "fx-x", wire::FORWARD_TYPE).is_empty(), "no FORWARD posted");
    assert_eq!(fstate(&w.y, &conv, &id, w.s.sender.fingerprint()), State::None);
    assert_eq!(w.y.d.pending(), vec![id.clone()], "the message is offerable at Y");
    assert_eq!(frame_ids(&w.y.d.pull("S-y", "post-tool-use", Some("t1")).unwrap()), vec![id], "and can be handed over there");
}

/// E-33 with operator ruling A (2026-12-08): the lease moves between Y's forward and X's read.
/// X tells the forwarder; Y reopens its copy and forwards to the main the lease names now.
/// Exactly one hand-over, at the new main.
#[test]
fn e33_a_stale_forward_is_reopened_by_the_forwarder_and_handed_over_once_at_the_new_main() {
    let w = world();
    let s_fp = w.s.sender.fingerprint().to_owned();
    lease_on(&[&w.y, &w.x, &w.z], "fx-x", 7);
    on(&w.y);
    let (conv, id) = send_to_y(&w, "role mail, the main changes in flight");
    assert_eq!(w.y.fwd.tick(now_ms()).forwarded, vec![id.clone()]);

    // the lease moves to fx-z before X reads the forward
    lease_on(&[&w.y, &w.x, &w.z], "fx-z", 8);
    assert!(matches!(w.x.rx.pass(), PassResult::CaughtUp { .. }));
    assert_eq!(count(&w.x, &conv, &id, forward::FORWARD_STALE), 1, "X records it");
    assert!(frame_ids(&w.x.d.pull("S-x", "post-tool-use", Some("t1")).unwrap()).is_empty(), "no hand-over at X");
    w.x.sender.pump();

    // Y gets FORWARD_STALE from the agent it forwarded to, and reopens its copy
    assert!(matches!(w.y.rx.pass(), PassResult::CaughtUp { .. }));
    assert_eq!(count(&w.y, &conv, &id, forward::FORWARD_READMIT), 1, "{:?}", events(&w.y, &conv, &id));
    assert_eq!(fstate(&w.y, &conv, &id, &s_fp), State::None, "reopened");
    // the same notice again changes nothing (recorded once)
    w.x.sender.post_stage(
        "fx-y",
        &termlink_sidecar::pull::build_notice(&w.x.store, w.x.sender.fingerprint(), "fx-x", "fx-y", &conv, &id, forward::FORWARD_STALE, &stale_detail_of(&w, &conv, &id, "fx-x")).unwrap(),
    )
    .unwrap();
    w.x.sender.pump();
    assert!(matches!(w.y.rx.pass(), PassResult::CaughtUp { .. }));
    assert_eq!(count(&w.y, &conv, &id, forward::FORWARD_READMIT), 1);

    // Y's lease read is older than the reopening: the read that chose the stale target is not used again
    let t = w.y.fwd.tick(now_ms());
    assert!(t.forwarded.is_empty(), "{t:?}");
    assert!(t.not_forwarded.iter().any(|(i, why)| i == &id && why.contains("lease read newer")), "{t:?}");
    // after a fresh read the next tick forwards it to the main the lease names now
    std::thread::sleep(Duration::from_millis(3));
    lease_on(&[&w.y], "fx-z", 8);
    assert_eq!(w.y.fwd.tick(now_ms()).forwarded, vec![id.clone()]);
    assert_eq!(inbox(&w, "fx-z", wire::FORWARD_TYPE).len(), 1);
    assert!(matches!(w.z.rx.pass(), PassResult::CaughtUp { .. }));
    assert_eq!(frame_ids(&w.z.d.pull("S-main", "post-tool-use", Some("t1")).unwrap()), vec![id.clone()], "handed over at the new main");
    // exactly one hand-over across X, Y and Z
    assert!(frame_ids(&w.x.d.pull("S-x", "post-tool-use", Some("t2")).unwrap()).is_empty());
    assert!(frame_ids(&w.y.d.pull("S-y", "post-tool-use", Some("t2")).unwrap()).is_empty());
    assert!(frame_ids(&w.z.d.pull("S-main", "post-tool-use", Some("t2")).unwrap()).is_empty());

    // a late FORWARD_STALE about the FIRST forward (to X) reopens nothing now: only the newest forward can be stale
    w.x.sender.post_stage(
        "fx-y",
        &termlink_sidecar::pull::build_notice(&w.x.store, w.x.sender.fingerprint(), "fx-x", "fx-y", &conv, &id, forward::FORWARD_STALE, &format!("{} again=1", stale_detail_of(&w, &conv, &id, "fx-x"))).unwrap(),
    )
    .unwrap();
    w.x.sender.pump();
    assert!(matches!(w.y.rx.pass(), PassResult::CaughtUp { .. }));
    assert_eq!(fstate(&w.y, &conv, &id, &s_fp), State::Forwarded, "still forwarded to fx-z");
    // ... and one from an agent the forward did not go to is ignored and shown
    let newest = stale_detail_of(&w, &conv, &id, "fx-z");
    w.x.sender
        .post_stage("fx-y", &termlink_sidecar::pull::build_notice(&w.x.store, w.x.sender.fingerprint(), "fx-x", "fx-y", &conv, &id, forward::FORWARD_STALE, &newest).unwrap())
        .unwrap();
    w.x.sender.pump();
    assert!(matches!(w.y.rx.pass(), PassResult::CaughtUp { .. }));
    assert_eq!(fstate(&w.y, &conv, &id, &s_fp), State::Forwarded, "X cannot reopen a forward that went to Z");
    assert!(w.y.store.attention_entries().iter().any(|l| l.contains("which that forward did not go to")));

    // the sender's record: one FORWARD_STALE from X, and a VIA line for each forward
    w.y.sender.pump();
    assert!(matches!(w.s.rx.pass(), PassResult::CaughtUp { .. }));
    assert_eq!(peer_lines(&w.s, &conv, &id, forward::FORWARD_STALE).len(), 1);
    let via: Vec<String> = peer_lines(&w.s, &conv, &id, forward::VIA).into_iter().map(|(_, r)| r).collect();
    assert_eq!(via, vec!["delivered via fx-y; main is fx-x (generation 7)".to_string(), "delivered via fx-y; main is fx-z (generation 8)".to_string()]);
}

/// The FORWARD_STALE detail for Y's stored forward of `id` to `to`, as that receiver would write it.
fn stale_detail_of(w: &World, conv: &str, id: &str, to: &str) -> String {
    let line = w
        .y
        .store
        .chain_lines(conv)
        .unwrap()
        .into_iter()
        .rev()
        .find(|l| l.event == forward::FORWARDED && l.msg_id == id && l.reason.as_deref().is_some_and(|r| r.contains(&format!("to={to} "))))
        .expect("a stored forward to that agent");
    let r = line.reason.unwrap();
    let word = |k: &str| r.split_whitespace().find_map(|x| x.strip_prefix(k)).unwrap().to_owned();
    forward::stale_detail("fx-y", word("gen=").parse().unwrap(), &word("id="))
}

/// ARC4 7.3.a: a message found stale three times is delivered at the forwarder, shown, and
/// never left with no offerable copy anywhere.
#[test]
fn e33_6_after_three_reopenings_it_is_delivered_at_the_forwarder() {
    let w = world();
    on(&w.y);
    lease_on(&[&w.y], "fx-x", 1);
    let (conv, id) = send_to_y(&w, "the main keeps changing");
    for round in 1..=forward::MAX_READMITS as u64 {
        // Y believes X is main at generation `round` (a read made after any reopening); X knows it is not
        std::thread::sleep(Duration::from_millis(3));
        lease_on(&[&w.y], "fx-x", round);
        assert_eq!(w.y.fwd.tick(now_ms()).forwarded, vec![id.clone()], "round {round}");
        lease_on(&[&w.x], "fx-z", round + 100);
        assert!(matches!(w.x.rx.pass(), PassResult::CaughtUp { .. }));
        w.x.sender.pump();
        assert!(matches!(w.y.rx.pass(), PassResult::CaughtUp { .. }));
        assert_eq!(count(&w.y, &conv, &id, forward::FORWARD_READMIT), round as usize, "round {round}");
    }
    std::thread::sleep(Duration::from_millis(3));
    lease_on(&[&w.y], "fx-x", 9);
    let t = w.y.fwd.tick(now_ms());
    assert!(t.forwarded.is_empty(), "{t:?}");
    assert!(t.not_forwarded.iter().any(|(i, why)| i == &id && why.contains("reopened three times")), "{t:?}");
    assert!(w.y.store.attention_entries().iter().any(|l| l.contains("forward-limit")), "shown");
    assert_eq!(frame_ids(&w.y.d.pull("S-y", "post-tool-use", Some("t1")).unwrap()), vec![id], "delivered at Y");
    assert_eq!(inbox(&w, "fx-x", wire::FORWARD_TYPE).len(), forward::MAX_READMITS, "three forwards, no fourth");
}

/// E-35.6 (FCW-71): the hub stores Y's forward and the reply is lost. Y never offers the copy
/// locally, posts again with the same id, and there is exactly one hand-over, at the main.
#[test]
fn e35_6_a_lost_reply_never_leads_to_a_second_hand_over() {
    let _fault = FaultGuard;
    let w = world();
    let s_fp = w.s.sender.fingerprint().to_owned();
    lease_on(&[&w.y, &w.x], "fx-x", 7);
    on(&w.y);
    let (conv, id) = send_to_y(&w, "the reply to the forward post is lost");
    termlink_sidecar::send::arm_forward_fault(1);
    let t = w.y.fwd.tick(now_ms());
    assert_eq!((t.forwarded.len(), t.open.clone()), (0, vec![id.clone()]), "{t:?}");
    assert!(matches!(fstate(&w.y, &conv, &id, &s_fp), State::Open { .. }));
    assert!(frame_ids(&w.y.d.pull("S-y", "post-tool-use", Some("t1")).unwrap()).is_empty(), "not offered at Y while the post is unanswered");
    assert_eq!(inbox(&w, "fx-x", wire::FORWARD_TYPE).len(), 1, "the hub did store it");

    // the hub answers again: the same id is posted once more and the forward stands
    termlink_sidecar::send::arm_forward_fault(0);
    assert_eq!(w.y.fwd.tick(now_ms()).forwarded, vec![id.clone()]);
    assert_eq!(fstate(&w.y, &conv, &id, &s_fp), State::Forwarded);
    assert!(matches!(w.x.rx.pass(), PassResult::CaughtUp { .. }));
    assert_eq!(frame_ids(&w.x.d.pull("S-main", "post-tool-use", Some("t1")).unwrap()), vec![id.clone()], "one hand-over, at X");
    assert!(frame_ids(&w.x.d.pull("S-main", "post-tool-use", Some("t2")).unwrap()).is_empty(), "a second copy of the forward, if the hub kept one, is the same message");
    assert!(frame_ids(&w.y.d.pull("S-y", "post-tool-use", Some("t2")).unwrap()).is_empty(), "never at Y");
    assert_eq!(count(&w.x, &conv, &id, "STORED"), 1);
}

/// ARC4 7.2.e: a forward post with no answer past the deadline is UNCERTAIN: shown by name,
/// never offered at Y, never called forwarded, and settled when the hub answers.
#[test]
fn a_forward_with_no_answer_for_a_minute_is_uncertain_and_never_offered_locally() {
    let _fault = FaultGuard;
    let w = world();
    let s_fp = w.s.sender.fingerprint().to_owned();
    lease_on(&[&w.y, &w.x], "fx-x", 7);
    on(&w.y);
    let (conv, id) = send_to_y(&w, "the hub never answers the forward post");
    termlink_sidecar::send::arm_forward_fault(2);
    let t0 = now_ms();
    let t = w.y.fwd.tick(t0);
    assert_eq!(t.open, vec![id.clone()], "{t:?}");
    assert!(t.uncertain.is_empty(), "not yet: {t:?}");
    // just inside the deadline: still only open
    assert!(w.y.fwd.tick(t0 + forward::FORWARD_DEADLINE_MS - 2_000).uncertain.is_empty());
    // past it: UNCERTAIN, recorded once, shown, still not offered here
    let late = t0 + forward::FORWARD_DEADLINE_MS + 2_000;
    let t = w.y.fwd.tick(late);
    assert_eq!(t.uncertain, vec![id.clone()], "{t:?}");
    let _ = w.y.fwd.tick(late + 1_000);
    assert_eq!(count(&w.y, &conv, &id, forward::FORWARD_UNCERTAIN), 1, "recorded once");
    assert_eq!(w.y.store.attention_entries().iter().filter(|l| l.contains("forward-uncertain")).count(), 1, "shown once");
    assert!(matches!(fstate(&w.y, &conv, &id, &s_fp), State::Open { .. }), "not called forwarded");
    assert!(frame_ids(&w.y.d.pull("S-y", "post-tool-use", Some("t1")).unwrap()).is_empty(), "never offered at Y");
    assert!(w.y.d.pending().is_empty());
    assert_eq!(w.y.fwd.status_view()["uncertain"][0], id.as_str(), "status names it");
    assert!(inbox(&w, "fx-x", wire::FORWARD_TYPE).is_empty(), "nothing reached X");

    // the hub answers: it settles itself
    termlink_sidecar::send::arm_forward_fault(0);
    assert_eq!(w.y.fwd.tick(late + 2_000).forwarded, vec![id.clone()]);
    assert!(matches!(w.x.rx.pass(), PassResult::CaughtUp { .. }));
    assert_eq!(frame_ids(&w.x.d.pull("S-main", "post-tool-use", Some("t1")).unwrap()), vec![id]);
}

/// With forwarding on and the lease on another agent, the agent's own session (which pulls at
/// every tool call) must not take role mail before the forwarder's tick: without that nothing
/// would be forwarded in practice. Off, vacant or unknown: delivered here as before.
#[test]
fn the_non_main_agents_own_session_leaves_role_mail_for_the_forwarder() {
    let w = world();
    lease_on(&[&w.y, &w.x], "fx-x", 7);
    on(&w.y);
    let (_, id) = send_to_y(&w, "the session pulls before the forwarder ticks");
    assert!(frame_ids(&w.y.d.pull("S-y", "post-tool-use", Some("t1")).unwrap()).is_empty(), "left for the forwarder");
    assert!(w.y.d.pending().is_empty(), "and not counted as offerable at Y");
    assert_eq!(w.y.fwd.tick(now_ms()).forwarded, vec![id]);

    // the lease is vacant: nothing is reserved, the next message is handed over at Y
    for s in [&w.y, &w.x] {
        s.lease.set(now_ms(), Ok(vacant()));
    }
    let (_, id2) = send_to_y(&w, "main is vacant");
    assert_eq!(frame_ids(&w.y.d.pull("S-y", "post-tool-use", Some("t2")).unwrap()), vec![id2]);

    // the switch is off: the same
    lease_on(&[&w.y, &w.x], "fx-x", 7);
    std::fs::remove_file(w.y.store.dir().join(forward::FORWARD_ON_FLAG)).unwrap();
    let (_, id3) = send_to_y(&w, "forwarding is off");
    assert_eq!(frame_ids(&w.y.d.pull("S-y", "post-tool-use", Some("t3")).unwrap()), vec![id3]);
}

/// A forward the hub refuses is tried three times, then the message is delivered at Y and shown:
/// never left between "claimed" and "given up" with no copy anyone is offered.
#[test]
fn a_forward_refused_three_times_is_delivered_at_the_forwarder() {
    let _fault = FaultGuard;
    let w = world();
    lease_on(&[&w.y, &w.x], "fx-x", 7);
    on(&w.y);
    let (conv, id) = send_to_y(&w, "the hub refuses the forward");
    termlink_sidecar::send::arm_forward_fault(3);
    for round in 1..=forward::MAX_ABORTS {
        let t = w.y.fwd.tick(now_ms());
        assert_eq!(t.aborted, vec![id.clone()], "round {round}: {t:?}");
        if round < forward::MAX_ABORTS {
            assert!(frame_ids(&w.y.d.pull("S-y", "post-tool-use", Some(&format!("t{round}"))).unwrap()).is_empty(), "round {round}: still the forwarder's");
        }
    }
    let t = w.y.fwd.tick(now_ms());
    assert!(t.aborted.is_empty() && t.forwarded.is_empty(), "{t:?}");
    assert!(t.not_forwarded.iter().any(|(i, why)| i == &id && why.contains("could not be posted")), "{t:?}");
    assert!(w.y.store.attention_entries().iter().any(|l| l.contains("forward-limit")), "shown");
    assert_eq!(count(&w.y, &conv, &id, forward::FORWARD_ABORTED), forward::MAX_ABORTS);
    assert_eq!(frame_ids(&w.y.d.pull("S-y", "post-tool-use", Some("t9")).unwrap()), vec![id], "delivered at Y");
    assert!(inbox(&w, "fx-x", wire::FORWARD_TYPE).is_empty(), "nothing reached X");
}

/// Found by the proving run (1 of 1211 lost): the reply to Y's forward post is lost, so Y's intent
/// is still open when X, which no longer holds main, reports the forward stale. The notice names a
/// forward Y has not recorded as stored yet. It must not be dropped: Y's next tick would record the
/// forward as final at an agent that already turned it away, and nobody would ever hand it over.
#[test]
fn a_stale_notice_that_arrives_while_the_forward_post_is_unanswered_is_not_dropped() {
    let _fault = FaultGuard;
    let w = world();
    let s_fp = w.s.sender.fingerprint().to_owned();
    lease_on(&[&w.y, &w.x, &w.z], "fx-x", 7);
    on(&w.y);
    let (conv, id) = send_to_y(&w, "stale notice before the forwarder knows its post was stored");
    termlink_sidecar::send::arm_forward_fault(1);
    assert_eq!(w.y.fwd.tick(now_ms()).open, vec![id.clone()]);
    termlink_sidecar::send::arm_forward_fault(0);
    // the main moves; X reads the forward, turns it away and tells Y
    lease_on(&[&w.x, &w.z], "fx-z", 8);
    assert!(matches!(w.x.rx.pass(), PassResult::CaughtUp { .. }));
    assert_eq!(count(&w.x, &conv, &id, forward::FORWARD_STALE), 1);
    w.x.sender.pump();
    // Y cannot act on the notice yet (its intent is open): the notice waits, it is not consumed
    assert!(matches!(w.y.rx.pass(), PassResult::Stalled { .. }), "the notice is kept for the next pass");
    assert_eq!(count(&w.y, &conv, &id, forward::FORWARD_READMIT), 0);
    // Y's next tick learns the post was stored; the waiting notice then reopens the copy
    assert_eq!(w.y.fwd.tick(now_ms()).forwarded, vec![id.clone()]);
    assert!(matches!(w.y.rx.pass(), PassResult::CaughtUp { .. }));
    assert_eq!(count(&w.y, &conv, &id, forward::FORWARD_READMIT), 1, "{:?}", events(&w.y, &conv, &id));
    assert_eq!(fstate(&w.y, &conv, &id, &s_fp), State::None);
    std::thread::sleep(Duration::from_millis(3));
    lease_on(&[&w.y], "fx-z", 8);
    assert_eq!(w.y.fwd.tick(now_ms()).forwarded, vec![id.clone()]);
    assert!(matches!(w.z.rx.pass(), PassResult::CaughtUp { .. }));
    assert_eq!(frame_ids(&w.z.d.pull("S-main", "post-tool-use", Some("t1")).unwrap()), vec![id], "handed over once, at the new main");
    assert!(frame_ids(&w.x.d.pull("S-x", "post-tool-use", Some("t2")).unwrap()).is_empty());
    assert!(frame_ids(&w.y.d.pull("S-y", "post-tool-use", Some("t2")).unwrap()).is_empty());
}

/// CR-8.8 (ruling D): the operator settles an UNCERTAIN forward by hand, either way, and only
/// an UNCERTAIN one.
#[test]
fn the_operator_settles_an_uncertain_forward_by_hand() {
    let _fault = FaultGuard;
    let w = world();
    let s_fp = w.s.sender.fingerprint().to_owned();
    lease_on(&[&w.y, &w.x], "fx-x", 7);
    on(&w.y);
    let (conv_a, a) = send_to_y(&w, "settled as not delivered");
    let (conv_b, b) = send_to_y(&w, "settled as forwarded");
    termlink_sidecar::send::arm_forward_fault(2);
    let t0 = now_ms();
    assert_eq!(w.y.fwd.tick(t0).open.len(), 2);
    // open but not yet uncertain: refused, nothing changes
    let early = w.y.fwd.settle(&a, false, "op", "too early").unwrap_err();
    assert!(early.contains("not UNCERTAIN yet"), "{early}");
    assert_eq!(w.y.fwd.tick(t0 + forward::FORWARD_DEADLINE_MS + 2_000).uncertain.len(), 2);
    assert!(w.y.fwd.settle("no-such-id", false, "op", "x").is_err());

    // a: not at the main -> delivered at Y, never forwarded again
    let r = w.y.fwd.settle(&a, false, "op", "checked the main's record: not there").unwrap();
    assert_eq!(r["settled"], "local", "{r}");
    assert_eq!(fstate(&w.y, &conv_a, &a, &s_fp), State::None);
    // b: at the main -> the forward stands
    let r = w.y.fwd.settle(&b, true, "op", "the main has it").unwrap();
    assert_eq!(r["settled"], "forwarded", "{r}");
    assert_eq!(fstate(&w.y, &conv_b, &b, &s_fp), State::Forwarded);
    assert_eq!(count(&w.y, &conv_b, &b, forward::VIA), 1, "the sender is told");
    // a second settle of either is refused: nothing is open any more
    assert!(w.y.fwd.settle(&a, true, "op", "again").is_err());
    assert!(w.y.fwd.settle(&b, false, "op", "again").is_err());

    termlink_sidecar::send::arm_forward_fault(0);
    let t = w.y.fwd.tick(now_ms());
    assert!(t.forwarded.is_empty() && t.open.is_empty(), "nothing is posted for either: {t:?}");
    assert!(t.not_forwarded.iter().any(|(i, why)| i == &a && why.contains("operator settled")), "{t:?}");
    assert_eq!(frame_ids(&w.y.d.pull("S-y", "post-tool-use", Some("t1")).unwrap()), vec![a], "a is handed over at Y, b is not");
    assert!(w.y.store.attention_entries().iter().filter(|l| l.contains("forward-settled")).count() == 2, "both decisions are on record");
    assert!(inbox(&w, "fx-x", wire::FORWARD_TYPE).is_empty(), "the hub never had either");
}

/// CR-8.9 (operator ruling C): forward at arrival; after a start, role mail is held for the first
/// lease read instead of going to this agent's session at once; a fallback delivery on an unknown
/// lease is shown, not silent.
#[test]
fn role_mail_is_forwarded_at_arrival_and_held_for_the_first_lease_read_after_a_start() {
    let w = world();
    on(&w.y);
    // Y has just started: no lease read has returned yet
    assert!(w.y.fwd.gate().holding(now_ms()));
    assert!(!w.y.fwd.gate().holding(now_ms() + forward::HOLD_AFTER_START_MS + 1), "the hold is bounded");
    let _ = w.y.fwd.due(now_ms());
    let (_, id) = send_to_y(&w, "arrives before Y knows who is main");
    assert!(w.y.fwd.due(now_ms()), "a stored message asks the forwarder to look at once");
    assert!(!w.y.fwd.due(now_ms()), "once");
    assert!(frame_ids(&w.y.d.pull("S-y", "post-tool-use", Some("t1")).unwrap()).is_empty(), "held, not handed to Y's session");
    assert_eq!(w.y.fwd.status_view()["holding_for_first_lease_read"], true);
    assert!(!w.y.store.attention_entries().iter().any(|l| l.contains("forward-fallback")), "a hold is not a fallback");
    // the first read names X: the forwarder is due again and forwards without waiting for a tick
    lease_on(&[&w.y, &w.x], "fx-x", 7);
    assert!(w.y.fwd.due(now_ms()), "the lease read changed who is main");
    assert_eq!(w.y.fwd.tick(now_ms()).forwarded, vec![id]);

    // a second sidecar whose first lease read FAILS: the hold ends, the mail is delivered here and that is shown
    let w2 = world();
    on(&w2.y);
    let (_, id2) = send_to_y(&w2, "the lease cannot be read");
    assert!(frame_ids(&w2.y.d.pull("S-y", "post-tool-use", Some("t1")).unwrap()).is_empty(), "held first");
    w2.y.lease.set(now_ms(), Err("hub unreachable".into()));
    assert!(!w2.y.fwd.gate().holding(now_ms()));
    assert_eq!(frame_ids(&w2.y.d.pull("S-y", "post-tool-use", Some("t2")).unwrap()), vec![id2.clone()], "fallback delivery at Y");
    let shown: Vec<String> = w2.y.store.attention_entries().into_iter().filter(|l| l.contains("forward-fallback")).collect();
    assert!(shown.len() == 1 && shown[0].contains(&id2), "shown once, by id: {shown:?}");
}

/// E-143 (H-24), the monitor inside the sidecar. Sender's half: hand-over records for one message
/// from two different agents raise an alarm, once (the seeded double); one hand-over raises none.
/// Forwarder's half: a stored forward that is still without its VIA notice after five minutes is shown.
#[test]
fn e143_a_double_hand_over_and_a_forward_without_via_are_shown() {
    let w = world();
    lease_on(&[&w.y, &w.x], "fx-x", 7);
    on(&w.y);
    // an ordinary forward, handed over once at X: no alarm at the sender
    let (conv, id) = send_to_y(&w, "handed over once");
    assert_eq!(w.y.fwd.tick(now_ms()).forwarded, vec![id.clone()]);
    assert!(matches!(w.x.rx.pass(), PassResult::CaughtUp { .. }));
    let f = w.x.d.pull("S-main", "post-tool-use", Some("t1")).unwrap();
    assert_eq!(frame_ids(&f), vec![id.clone()]);
    let Pulled::Frame { frame, .. } = f else { unreachable!() };
    let transcript = w.e.root().join("x.jsonl");
    std::fs::write(
        &transcript,
        format!(
            "{}\n{}\n",
            json!({"type": "attachment", "attachment": {"type": "hook_additional_context", "content": [frame.text], "toolUseID": "t1"}}),
            json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "next"}]}})
        ),
    )
    .unwrap();
    w.x.d.register_session("S-main", &transcript).unwrap();
    w.x.d.sweep(now_ms(), u64::MAX);
    w.x.sender.pump();
    w.y.sender.pump();
    assert!(matches!(w.s.rx.pass(), PassResult::CaughtUp { .. }));
    assert_eq!(peer_lines(&w.s, &conv, &id, "HANDED_OVER").len(), 1, "X's hand-over reached the sender");
    assert!(!w.s.store.attention_entries().iter().any(|l| l.contains("handed-over-twice")), "one hand-over is no alarm");

    // the seeded double: a second agent also reports a hand-over of the same message
    let twice = termlink_sidecar::pull::build_notice(&w.y.store, w.y.sender.fingerprint(), "fx-y", "fx-s", &conv, &id, "HANDED_OVER", "seeded=1").unwrap();
    w.y.sender.post_stage("fx-s", &twice).unwrap();
    w.y.sender.pump();
    assert!(matches!(w.s.rx.pass(), PassResult::CaughtUp { .. }));
    let alarms: Vec<String> = w.s.store.attention_entries().into_iter().filter(|l| l.contains("handed-over-twice")).collect();
    assert!(alarms.len() == 1 && alarms[0].contains(&id), "{alarms:?}");

    // forwarder's half: FORWARDED is written, the sidecar stops before VIA, and VIA then cannot be written
    let (conv2, id2) = send_to_y(&w, "forwarded, the sender is never told");
    forward::arm_kill(forward::KillPoint::AfterForwarded);
    assert_eq!(w.y.fwd.tick(now_ms()).idle.as_deref(), Some(forward::KILLED));
    assert_eq!((count(&w.y, &conv2, &id2, forward::FORWARDED), count(&w.y, &conv2, &id2, forward::VIA)), (1, 0));
    termlink_sidecar::store::arm(termlink_sidecar::store::Step::AppendChain);
    let _ = w.y.fwd.tick(now_ms());
    assert!(!w.y.store.attention_entries().iter().any(|l| l.contains("forward-without-via")), "not shown before it is overdue");
    // the bound is five minutes, stated here and not taken from the code under test
    termlink_sidecar::store::arm(termlink_sidecar::store::Step::AppendChain);
    let _ = w.y.fwd.tick(now_ms() + 6 * 60 * 1000);
    termlink_sidecar::store::disarm();
    let shown: Vec<String> = w.y.store.attention_entries().into_iter().filter(|l| l.contains("forward-without-via")).collect();
    assert!(shown.len() == 1 && shown[0].contains(&id2), "{shown:?}");
    // once the chain takes the line again the notice is recorded and nothing new is shown
    let _ = w.y.fwd.tick(now_ms() + 7 * 60 * 1000);
    assert_eq!(count(&w.y, &conv2, &id2, forward::VIA), 1);
}

// ---------------------------------------------------------------- T-3359: role mail waits for the main

/// The election is on at this sidecar: role mail waits for the main (operator, 2026-12-10).
fn election_on(s: &Side) {
    std::fs::write(s.store.dir().join(termlink_sidecar::election::ELECTION_ON_FLAG), b"").unwrap();
}

/// With forwarding and the election on, a project with no main hands role mail over to nobody:
/// it waits. The agent that is then elected gets it; at the other agent it is forwarded.
#[test]
fn t3359_with_no_main_role_mail_waits_and_goes_to_whoever_is_elected() {
    let w = world();
    for s in [&w.y, &w.x] {
        on(s);
        election_on(s);
        s.lease.set(now_ms(), Ok(vacant()));
    }
    let (_, id) = send_to_y(&w, "nobody is main");
    assert!(frame_ids(&w.y.d.pull("S-y", "post-tool-use", Some("t1")).unwrap()).is_empty(), "not handed over at a non-main agent");
    let t = w.y.fwd.tick(now_ms());
    assert!(t.forwarded.is_empty() && t.idle.as_deref().is_some_and(|i| i.contains("waits for the election")), "{t:?}");
    // the lease cannot be read: the same, it waits for a read
    let unknown = Shared::new(Some("proj-p".into()), 15_000);
    assert!(forward::waits_for_main(&w.y.store) && unknown.not_known_main("fx-y", now_ms()));
    // Y is elected: now it is main, and the waiting copy is handed over there, once
    lease_on(&[&w.y, &w.x], "fx-y", 8);
    assert_eq!(frame_ids(&w.y.d.pull("S-main", "post-tool-use", Some("t2")).unwrap()), vec![id.clone()], "handed over at the elected main");

    // a second message arrives while there is no main; this time X is elected: Y forwards it
    for s in [&w.y, &w.x] {
        s.lease.set(now_ms(), Ok(vacant()));
    }
    let (_, id2) = send_to_y(&w, "nobody is main, again");
    assert!(frame_ids(&w.y.d.pull("S-main", "post-tool-use", Some("t3")).unwrap()).is_empty(), "waits");
    lease_on(&[&w.y, &w.x], "fx-x", 9);
    assert_eq!(w.y.fwd.tick(now_ms()).forwarded, vec![id2.clone()], "forwarded to the elected main");
    assert!(matches!(w.x.rx.pass(), PassResult::CaughtUp { .. }));
    assert_eq!(frame_ids(&w.x.d.pull("S-main", "post-tool-use", Some("t4")).unwrap()), vec![id2], "handed over at X");
    assert!(frame_ids(&w.y.d.pull("S-y", "post-tool-use", Some("t5")).unwrap()).is_empty(), "never at Y");
}

/// With the election on, a forward the hub keeps refusing is NOT given up to a hand-over at the
/// non-main agent. The copy waits, the forwarder says so and tries again after a back-off, and
/// the message reaches the main when the hub takes the post.
#[test]
fn t3359_a_forward_refused_three_times_waits_for_the_main_and_is_never_handed_over_at_a_non_main() {
    let _fault = FaultGuard;
    let w = world();
    lease_on(&[&w.y, &w.x], "fx-x", 7);
    on(&w.y);
    election_on(&w.y);
    let (conv, id) = send_to_y(&w, "the hub refuses the forward");
    termlink_sidecar::send::arm_forward_fault(3);
    for round in 1..=forward::MAX_ABORTS {
        let t = w.y.fwd.tick(now_ms());
        assert_eq!(t.aborted, vec![id.clone()], "round {round}: {t:?}");
    }
    // three failures: still not Y's to hand over, and the next try waits for the back-off
    let t = w.y.fwd.tick(now_ms());
    assert!(t.aborted.is_empty() && t.forwarded.is_empty(), "{t:?}");
    assert!(t.not_forwarded.iter().any(|(i, why)| i == &id && why.contains("waiting for the main")), "{t:?}");
    assert!(frame_ids(&w.y.d.pull("S-y", "post-tool-use", Some("t1")).unwrap()).is_empty(), "never handed over at the non-main agent");
    assert!(w.y.d.pending().is_empty(), "and not offerable there");
    assert!(w.y.store.attention_entries().iter().any(|l| l.contains("forward-waiting")), "shown");
    assert!(!w.y.store.attention_entries().iter().any(|l| l.contains("forward-limit")), "the old give-up notice is not raised");
    // the hub takes posts again; after the back-off the forwarder tries again and it arrives
    termlink_sidecar::send::arm_forward_fault(0);
    let later = now_ms() + forward::retry_after_ms(forward::MAX_ABORTS) + 1;
    assert_eq!(w.y.fwd.tick(later).forwarded, vec![id.clone()]);
    assert!(matches!(w.x.rx.pass(), PassResult::CaughtUp { .. }));
    assert_eq!(frame_ids(&w.x.d.pull("S-main", "post-tool-use", Some("t2")).unwrap()), vec![id.clone()], "handed over at the main");
    assert_eq!(count(&w.y, &conv, &id, forward::FORWARD_ABORTED), forward::MAX_ABORTS);
    assert_eq!(forward::retry_after_ms(forward::MAX_ABORTS), 30_000);
    assert_eq!(forward::retry_after_ms(forward::MAX_ABORTS + 20), 15 * 60_000, "bounded");
}

/// The switch decides: with the election off, the T-3669 behaviour stands unchanged (a vacant
/// lease delivers at this agent); exact-session mail is never held either way.
#[test]
fn t3359_without_the_election_switch_nothing_changes_and_bound_mail_is_never_held() {
    let w = world();
    on(&w.y);
    w.y.lease.set(now_ms(), Ok(vacant()));
    assert!(!forward::waits_for_main(&w.y.store));
    let (_, id) = send_to_y(&w, "main is vacant, election off");
    assert_eq!(frame_ids(&w.y.d.pull("S-y", "post-tool-use", Some("t1")).unwrap()), vec![id], "delivered here as before");
    // a holder record without an agent name names nobody to wait for: delivered as before
    election_on(&w.y);
    let nameless = Shared::new(Some("proj-p".into()), 15_000);
    nameless.set(now_ms(), Ok(held_by("S-old", "", 3)));
    assert!(!nameless.not_known_main("fx-y", now_ms()));
    // a sidecar that reads no lease at all never holds mail for one
    assert!(!Shared::new(None, 15_000).not_known_main("fx-y", now_ms()));
}

/// T-3358 ("have you got my mail?"): a copy re-sent after the hub's duplicate window reaches the
/// receiver again. The receiver does not hand it over a second time; it answers with the stages
/// it has reached, so a sender whose HANDED_OVER receipt was lost learns it and stops chasing.
#[test]
fn t3358_a_resent_copy_is_answered_with_the_hand_over_and_not_handed_over_twice() {
    let w = world();
    lease_on(&[&w.y, &w.x], "fx-y", 3);
    let (conv, id) = send_to_y(&w, "did you get this");
    let f = w.y.d.pull("S-main", "post-tool-use", Some("t1")).unwrap();
    assert_eq!(frame_ids(&f), vec![id.clone()]);
    let Pulled::Frame { frame, .. } = f else { unreachable!() };
    // the frame is in Y's transcript: the hand-over is proven and recorded
    let transcript = w.e.root().join("y.jsonl");
    std::fs::write(
        &transcript,
        format!(
            "{}\n{}\n",
            json!({"type": "attachment", "attachment": {"type": "hook_additional_context", "content": [frame.text], "toolUseID": "t1"}}),
            json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "next"}]}})
        ),
    )
    .unwrap();
    w.y.d.register_session("S-main", &transcript).unwrap();
    w.y.d.sweep(now_ms(), u64::MAX);
    w.y.sender.pump();
    let stages = |w: &World| -> Vec<String> {
        inbox(w, "fx-s", wire::STAGE_TYPE)
            .iter()
            .filter_map(|m| serde_json::from_slice::<Value>(&payload_of(m)).ok())
            .filter(|v| v["msg_id"] == id.as_str())
            .filter_map(|v| v["stage"].as_str().map(str::to_owned))
            .collect()
    };
    let before = stages(&w);
    assert_eq!(before.iter().filter(|s| *s == "HANDED_OVER").count(), 1, "{before:?}");
    // the sender's ladder re-sends the same signed post; the hub's 5-minute duplicate window is over
    // (here: the same post under another client id, which is what the hub then sees)
    let orig = inbox(&w, "fx-y", wire::MSG_TYPE).into_iter().next().expect("the original post");
    let mut again = json!({
        "topic": format!("inbox:{}/fx-y", w.id),
        "msg_type": orig["msg_type"],
        "payload_b64": orig["payload_b64"],
        "ts": if orig["ts"].is_null() { orig["ts_unix_ms"].clone() } else { orig["ts"].clone() },
        "sender_id": orig["sender_id"],
        "sender_pubkey_hex": orig["metadata"]["sidecar_pk"],
        "signature_hex": orig["metadata"]["sidecar_sig"],
        "client_msg_id": format!("{id}-rung-9"),
    });
    if !orig["metadata"].is_null() {
        again["metadata"] = orig["metadata"].clone();
    }
    let r = rpc(&w.e, "channel.post", again);
    assert!(r["result"]["offset"].is_u64(), "the re-sent copy is on the hub: {r} (original keys: {:?})", orig.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()));
    assert!(matches!(w.y.rx.pass(), PassResult::CaughtUp { .. }));
    w.y.sender.pump();
    assert!(frame_ids(&w.y.d.pull("S-main", "post-tool-use", Some("t2")).unwrap()).is_empty(), "not handed over a second time");
    assert_eq!(count(&w.y, &conv, &id, "HANDED_OVER"), 1);
    let after = stages(&w);
    assert_eq!(after.iter().filter(|s| *s == "HANDED_OVER").count(), 2, "the hand-over is reported again: {after:?}");
    assert_eq!(after.iter().filter(|s| *s == "STORED").count(), 2, "{after:?}");
}

/// T-3358 (R-28): the receiving agent answers "no action needed". The sender sees the terminal
/// stage, stops chasing, and the message is owed by nobody; a silent agent stays owed (E-123).
#[test]
fn t3358_no_action_is_an_answer_the_sender_sees_and_it_ends_the_chase() {
    use termlink_sidecar::deadline::Deadlines;
    use termlink_sidecar::meter::owed_view;
    let w = world();
    lease_on(&[&w.y, &w.x], "fx-y", 3);
    std::fs::write(w.s.store.dir().join(termlink_sidecar::send::LADDER_ON_FLAG), b"").unwrap();
    let (conv, id) = send_to_y(&w, "for your information");
    let (conv2, id2) = send_to_y(&w, "the agent stays silent on this one");
    let dl = Deadlines::R44E;
    let owed_by_peers = |w: &World| owed_view(&w.s.store, now_ms(), dl.answer(false))["by_peers"].as_u64().unwrap();
    assert_eq!(owed_by_peers(&w), 2, "both are owed an answer");

    // not a message stored here; and the real one, twice
    assert!(w.y.sender.no_action(&conv, "ffffffffffffffffffffffffffffffff", "x").is_err());
    assert!(w.y.sender.no_action(&conv, &id, "read; nothing to do\nsecond line").unwrap());
    assert!(!w.y.sender.no_action(&conv, &id, "again").unwrap(), "said before: recorded once");
    assert_eq!(count(&w.y, &conv, &id, wire::ACKNOWLEDGED_NO_ACTION), 1);
    let why = w.y.store.chain_lines(&conv).unwrap().into_iter().find(|l| l.event == wire::ACKNOWLEDGED_NO_ACTION).and_then(|l| l.reason);
    assert_eq!(why.as_deref(), Some("why=read; nothing to dosecond line"), "the reason is kept on one line");

    w.y.sender.pump();
    assert!(matches!(w.s.rx.pass(), PassResult::CaughtUp { .. }));
    let seen: Vec<(String, String)> = peer_lines(&w.s, &conv, &id, wire::ACKNOWLEDGED_NO_ACTION);
    assert_eq!(seen.len(), 1, "the sender's record shows the answer once, although it was reported twice: {seen:?}");
    assert_eq!(owed_by_peers(&w), 1, "only the silent one is still owed");
    // the chase: the answered message is released, the silent one is re-sent on its ladder
    let rep = w.s.sender.resend_overdue(now_ms() + 80_000, &dl);
    assert_eq!(rep.released, vec![id.clone()], "{rep:?}");
    assert_eq!(rep.resent, vec![id2.clone()], "stored at Y, never handed over, never answered: {rep:?}");
    let _ = conv2;
    // a message that was replied to cannot be turned into "no action" afterwards
    w.y.sender.reply(&conv2, &id2, "on it").unwrap();
    assert!(w.y.sender.no_action(&conv2, &id2, "x").is_err());
}

/// T-3358, field finding 2026-12-10: the SENDER holds main. Role mail it sends to another agent
/// of its project is forwarded back to it and handed over at its own sidecar. No peer reports
/// that hand-over, so the ladder must read its own record, or it chases a delivered message.
#[test]
fn t3358_mail_forwarded_back_to_the_sending_main_ends_the_chase_at_its_own_hand_over() {
    use termlink_sidecar::deadline::Deadlines;
    let w = world();
    lease_on(&[&w.y, &w.s], "fx-s", 4);
    on(&w.y);
    std::fs::write(w.s.store.dir().join(termlink_sidecar::send::LADDER_ON_FLAG), b"").unwrap();
    let (conv, id) = send_to_y(&w, "to my project's other agent");
    assert_eq!(w.y.fwd.tick(now_ms()).forwarded, vec![id.clone()], "Y is not main: forwarded to the main, which is the sender");
    assert!(matches!(w.s.rx.pass(), PassResult::CaughtUp { .. }));
    let dl = Deadlines::R44E;
    // stored at the sender's own sidecar, not yet handed over: still chased
    let rep = w.s.sender.resend_overdue(now_ms() + 80_000, &dl);
    assert!(rep.released.is_empty() && rep.resent == vec![id.clone()], "{rep:?}");
    // handed over to the sender's own session, proven by its transcript
    let f = w.s.d.pull("S-main", "post-tool-use", Some("t1")).unwrap();
    assert_eq!(frame_ids(&f), vec![id.clone()]);
    let Pulled::Frame { frame, .. } = f else { unreachable!() };
    let transcript = w.e.root().join("s.jsonl");
    std::fs::write(
        &transcript,
        format!(
            "{}\n{}\n",
            json!({"type": "attachment", "attachment": {"type": "hook_additional_context", "content": [frame.text], "toolUseID": "t1"}}),
            json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "next"}]}})
        ),
    )
    .unwrap();
    w.s.d.register_session("S-main", &transcript).unwrap();
    w.s.d.sweep(now_ms(), u64::MAX);
    assert_eq!(count(&w.s, &conv, &id, "HANDED_OVER"), 1);
    let rep = w.s.sender.resend_overdue(now_ms() + 10 * 60_000, &dl);
    assert_eq!(rep.released, vec![id.clone()], "its own hand-over ends the chase: {rep:?}");
    assert!(rep.resent.is_empty());
}

/// The forward-post fault seam is per thread; a test that arms it disarms on drop even when it fails.
struct FaultGuard;
impl Drop for FaultGuard {
    fn drop(&mut self) {
        termlink_sidecar::send::arm_forward_fault(0);
    }
}
