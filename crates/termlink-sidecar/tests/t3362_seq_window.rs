//! T-3362 (arc-011 P-18, B-8; R-59, V-6, DR-12 A; 06a AL-36): sender-assigned numbers per conversation,
//! the receiver's window and gap wait, and `up_to` on the signed receipt. Real hub (testkit estate);
//! the gap wait runs on a clock the test passes in. Specs: E-86, E-87, E-88 (and the facts E-128 reads).

use base64::Engine as _;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;
use termlink_protocol::control::channel::canonical_sign_bytes;
use termlink_session::agent_identity::Identity;
use termlink_sidecar::deliver::{Deliverer, Pulled};
use termlink_sidecar::frame::{self, Item};
use termlink_sidecar::policy::{BuiltIn, Policy};
use termlink_sidecar::pull::*;
use termlink_sidecar::send::*;
use termlink_sidecar::seqwin::{self, TICK_MS};
use termlink_sidecar::store::{ChainLine, LineExtra, Store};
use termlink_sidecar::testkit::Estate;
use termlink_sidecar::wire::{self, Msg, Roster, Stage};

const A: &str = "agent-a";
const B: &str = "agent-b";
const INST_A: &str = "inst-a";
const INST_B: &str = "inst-b";

static HUB_SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn serial() -> std::sync::MutexGuard<'static, ()> {
    HUB_SERIAL.lock().unwrap_or_else(|p| p.into_inner())
}

struct Agent {
    store: Arc<Store>,
    sender: Arc<Sender>,
    rx: Receiver,
    d: Deliverer,
}

/// Both agents bound by name, as a provisioned project's roster is (T-3704). `a_key` is the identity
/// the roster binds `agent-a` to ("a", or "a2" after a key rotation).
fn roster(e: &Estate, a_key: &str) -> Roster {
    let mut r = Roster::new();
    r.bind(A, e.identity(a_key).unwrap().verifying_key());
    r.bind(B, e.identity("b").unwrap().verifying_key());
    r
}

fn agent(e: &Estate, who: &str, name: &str, inst: &str, id: &str, a_key: &str) -> Agent {
    let store = Arc::new(Store::open(&e.store_root(), name).unwrap());
    let sender = Arc::new(
        Sender::new(
            SendConfig {
                agent: name.into(),
                instance: inst.into(),
                identity: e.identity(who).unwrap(),
                hub: e.hub_addr(),
                declared_hub_id: id.into(),
                queue_path: e.root().join(format!("outbox-{who}.sqlite")),
                timeout: Duration::from_secs(15),
                pump_interval: None,
            },
            store.clone(),
        )
        .unwrap(),
    );
    let rx = Receiver::new(
        ReceiveConfig {
            agent: name.into(),
            instance: inst.into(),
            hub: e.hub_addr(),
            declared_hub_id: id.into(),
            roster: roster(e, a_key),
            timeout: Duration::from_secs(15),
            page: 50,
            poll_interval: None,
        },
        store.clone(),
        sender.clone(),
        Box::new(BuiltIn::new(roster(e, a_key))),
    )
    .unwrap();
    let d = Deliverer::new(name, store.clone(), Box::new(BuiltIn::new(roster(e, a_key))), Some(sender.clone()));
    Agent { store, sender, rx, d }
}

/// A and B on one hub; the window is ON at B unless `on` is false.
fn pair(on: bool) -> (Estate, Agent, Agent) {
    let e = Estate::create().unwrap();
    let id = e.hub_id().unwrap();
    let a = agent(&e, "a", A, INST_A, &id, "a");
    let b = agent(&e, "b", B, INST_B, &id, "a");
    if on {
        std::fs::write(b.store.dir().join(seqwin::ON_FLAG), b"").unwrap();
    }
    (e, a, b)
}

fn caught_up(r: PassResult) -> usize {
    match r {
        PassResult::CaughtUp { handled } => handled,
        other => panic!("expected CaughtUp, got {other:?}"),
    }
}

fn rpc(e: &Estate, m: &str, params: Value) -> Result<Value, String> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let resp = rt
        .block_on(termlink_session::client::rpc_call_addr_with_timeout(&e.hub_addr(), m, params, Duration::from_secs(5)))
        .map_err(|x| x.to_string())?;
    termlink_session::client::unwrap_result(resp)
}

fn raw_post(e: &Estate, topic: &str, msg_type: &str, payload: &[u8], ts: i64, signer: &Identity, meta: BTreeMap<String, String>) {
    let _ = rpc(e, "channel.create", json!({"name": topic}));
    let sig = signer.sign(&canonical_sign_bytes(topic, msg_type, payload, None, ts));
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    rpc(
        e,
        "channel.post",
        json!({
            "topic": topic, "msg_type": msg_type,
            "payload_b64": base64::engine::general_purpose::STANDARD.encode(payload),
            "ts": ts, "sender_id": signer.fingerprint(), "sender_pubkey_hex": signer.public_key_hex(),
            "signature_hex": hex(&sig.to_bytes()), "metadata": meta,
        }),
    )
    .expect("hub accepts the post");
}

fn meta_of(s: &wire::Signed) -> BTreeMap<String, String> {
    BTreeMap::from([(wire::META_PK.to_owned(), s.signer_pk.clone()), (wire::META_SIG.to_owned(), s.sig.clone())])
}

/// A message from agent-a to agent-b with the number `n`. The id is derived from `tag`.
fn numbered(key: &Identity, conv: &str, n: u64, tag: &str, body: &str) -> Msg {
    Msg {
        from: key.fingerprint().to_owned(),
        from_agent: A.into(),
        from_instance: INST_A.into(),
        to_agent: B.into(),
        to_instance: INST_B.into(),
        conv: conv.into(),
        msg_id: wire::digest_hex(format!("{conv}/{tag}").as_bytes())[..32].to_owned(),
        seq: n,
        priority: "0".into(),
        ts_ms: 1,
        body: body.into(),
    }
}

/// Sign `m` with `key` and post it to B's inbox, as A's sidecar would.
fn post(e: &Estate, key: &Identity, m: &Msg) {
    let topic = inbox_topic(&e.hub_id().unwrap(), B);
    let ts = termlink_sidecar::store::now_ms() as i64;
    let s = wire::sign(key, &topic, ts, m);
    raw_post(e, &topic, wire::MSG_TYPE, &s.payload, ts, key, meta_of(&s));
}

fn events(s: &Store, conv: &str, msg_id: &str) -> Vec<String> {
    s.chain_lines(conv).unwrap().into_iter().filter(|l| l.msg_id == msg_id).map(|l| l.event).collect()
}

fn line(s: &Store, conv: &str, msg_id: &str, event: &str) -> Option<ChainLine> {
    s.chain_lines(conv).unwrap().into_iter().find(|l| l.msg_id == msg_id && l.event == event)
}

/// The stage records B posted to A's inbox, decoded: (stage, msg_id, detail).
fn receipts(a: &Agent) -> Vec<(String, String, Option<String>)> {
    let v = a.sender.peek_inbox(0, 100).unwrap();
    v["result"]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["msg_type"] == wire::STAGE_TYPE)
        .map(|m| {
            let raw = base64::engine::general_purpose::STANDARD.decode(m["payload_b64"].as_str().unwrap()).unwrap();
            let p: Value = serde_json::from_slice(&raw).unwrap();
            (p["stage"].as_str().unwrap().to_owned(), p["msg_id"].as_str().unwrap().to_owned(), p["detail"].as_str().map(str::to_owned))
        })
        .collect()
}

fn held_at(s: &Store, conv: &str, msg_id: &str) -> u64 {
    line(s, conv, msg_id, seqwin::SEQ_HELD).expect("a SEQ_HELD line").ts_ms.expect("its time")
}

/// E-86: the same (sender, conversation, number) with other content is refused as an equivocation and the
/// first copy is kept; a number far beyond the window is refused; a key rotation keeps the number space.
#[test]
fn e86_equivocation_out_of_window_and_the_namespace_across_a_key_rotation() {
    let _serial = serial();
    let (e, a, b) = pair(true);
    let key = e.identity("a").unwrap();
    let first = numbered(&key, "k", 5, "five", "the first five");
    let second = numbered(&key, "k", 5, "five-again", "another five");
    let far = numbered(&key, "k", 1 << 31, "far", "far away");
    post(&e, &key, &first);
    post(&e, &key, &second);
    post(&e, &key, &far);
    assert_eq!(caught_up(b.rx.pass()), 3);

    assert!(events(&b.store, "k", &first.msg_id).contains(&"STORED".to_owned()), "the first copy is kept");
    assert_eq!(events(&b.store, "k", &second.msg_id), ["REFUSED"], "the second five is refused, never stored");
    assert_eq!(line(&b.store, "k", &second.msg_id, "REFUSED").unwrap().reason.as_deref(), Some(seqwin::EQUIVOCATION));
    assert_eq!(events(&b.store, "k", &far.msg_id), ["REFUSED"]);
    assert_eq!(line(&b.store, "k", &far.msg_id, "REFUSED").unwrap().reason.as_deref(), Some(seqwin::OUT_OF_WINDOW));
    let attn = b.store.attention_entries().join("\n");
    assert!(attn.contains(seqwin::ATTN_EQUIVOCATION) && attn.contains(&first.msg_id), "the entry names both copies: {attn}");
    assert_eq!(seqwin::status(&b.store)["equivocations"], 1);

    // every refusal carries a reason the sender can read: a signed notice on the sender's inbox
    let r = receipts(&a);
    assert!(r.iter().any(|(s, id, d)| s == seqwin::SEQ_REFUSED && *id == second.msg_id && d.as_deref() == Some("why=equivocation n=5 up_to=0")), "{r:?}");
    assert!(r.iter().any(|(s, id, d)| s == seqwin::SEQ_REFUSED && *id == far.msg_id && d.as_deref().is_some_and(|d| d.starts_with("why=out-of-window n=2147483648"))), "{r:?}");

    // the key rotates: the roster now binds agent-a to another key. Number 5 with other content,
    // signed by the new key, is still an equivocation, not a fresh number space.
    drop(b);
    let id = e.hub_id().unwrap();
    let b2 = agent(&e, "b", B, INST_B, &id, "a2");
    let new_key = e.identity("a2").unwrap();
    let rotated = numbered(&new_key, "k", 5, "five-rotated", "five under the new key");
    post(&e, &new_key, &rotated);
    assert_eq!(caught_up(b2.rx.pass()), 1);
    assert_eq!(events(&b2.store, "k", &rotated.msg_id), ["REFUSED"], "post-rotation 5 is refused");
    assert_eq!(line(&b2.store, "k", &rotated.msg_id, "REFUSED").unwrap().reason.as_deref(), Some(seqwin::EQUIVOCATION));
    // a new number under the new key continues the same space
    let six = numbered(&new_key, "k", 6, "six", "six");
    post(&e, &new_key, &six);
    assert_eq!(caught_up(b2.rx.pass()), 1);
    assert!(events(&b2.store, "k", &six.msg_id).contains(&"STORED".to_owned()));
}

/// E-87 (V-6, DR-12 A): 1, 3, 4 arrive and 2 does not. 3 and 4 are STORED at once and held from
/// hand-over; at 2 ticks one signed resend request for the gap goes out; at 10 ticks they are released
/// marked "gap before N" with a needs-attention entry; 2 is handed over on arrival; max_held is 2.
#[test]
fn e87_gap_wait_stores_at_once_holds_asks_once_and_releases_marked_after_the_bound() {
    let _serial = serial();
    let (e, a, b) = pair(true);
    let key = e.identity("a").unwrap();
    let m = |n: u64| numbered(&key, "g", n, &format!("n{n}"), &format!("message {n}"));
    for n in [1, 3, 4] {
        post(&e, &key, &m(n));
    }
    assert_eq!(caught_up(b.rx.pass()), 3);
    for n in [1, 3, 4] {
        assert!(events(&b.store, "g", &m(n).msg_id).contains(&"STORED".to_owned()), "{n} is STORED at tick 0");
    }
    assert_eq!(b.d.pending_ids(), [m(1).msg_id], "3 and 4 are held from hand-over, 1 is offered");
    assert_eq!(line(&b.store, "g", &m(3).msg_id, seqwin::SEQ_HELD).unwrap().reason.as_deref(), Some("n=3 gap=2-2"));
    assert_eq!(line(&b.store, "g", &m(4).msg_id, seqwin::SEQ_HELD).unwrap().reason.as_deref(), Some("n=4 gap=2-2"));
    let t0 = held_at(&b.store, "g", &m(3).msg_id).max(held_at(&b.store, "g", &m(4).msg_id));

    // ticks 0 and 1: nothing asked, nothing released
    for k in [0, 1] {
        let t = b.rx.seq_tick(t0 + k * TICK_MS - 1);
        assert!(t.requests.is_empty() && t.marked.is_empty() && t.filled.is_empty(), "tick {k}: {t:?}");
        assert_eq!(t.held_now, 2);
    }
    // tick 2: one request for the gap, signed, on the sender's inbox
    let t = b.rx.seq_tick(t0 + 2 * TICK_MS);
    assert_eq!(t.requests.len(), 1, "one request per gap, not one per held message: {t:?}");
    assert_eq!(t.requests[0].1, "gap=2-2");
    let asks: Vec<_> = receipts(&a).into_iter().filter(|(s, _, _)| s == seqwin::RESEND_REQUEST).collect();
    assert_eq!(asks.len(), 1, "{asks:?}");
    assert_eq!(asks[0].2.as_deref(), Some("gap=2-2"));
    // ticks 3..9: never asked again, still held
    for k in 3..10 {
        let t = b.rx.seq_tick(t0 + k * TICK_MS - 1);
        assert!(t.requests.is_empty() && t.marked.is_empty(), "tick {k}: {t:?}");
    }
    assert_eq!(receipts(&a).into_iter().filter(|(s, _, _)| s == seqwin::RESEND_REQUEST).count(), 1);
    assert_eq!(b.d.pending_ids(), [m(1).msg_id], "still held just before the bound");

    // tick 10: released marked, with the entry naming the gap
    let t = b.rx.seq_tick(t0 + 10 * TICK_MS);
    assert_eq!(t.marked.len(), 2, "{t:?}");
    let pending = b.d.pending_ids();
    assert!(pending.contains(&m(3).msg_id) && pending.contains(&m(4).msg_id), "released for hand-over: {pending:?}");
    let ls = b.store.chain_lines("g").unwrap();
    assert_eq!(seqwin::mark(&ls, &m(3).msg_id, &m(3).from).as_deref(), Some("gap before 3"));
    assert_eq!(seqwin::mark(&ls, &m(4).msg_id, &m(4).from).as_deref(), Some("gap before 4"));
    let attn = b.store.attention_entries().join("\n");
    assert!(attn.contains(seqwin::ATTN_GAP) && attn.contains("numbers 2-2"), "{attn}");
    let st = seqwin::status(&b.store);
    assert_eq!((st["max_held"].as_u64(), st["held"].as_u64(), st["resend_requests"].as_u64()), (Some(2), Some(0), Some(1)), "{st}");

    // the session reads the mark on the frame, on the two released messages and not on message 1
    let Pulled::Frame { frame, .. } = b.d.pull("sess-1", "post-tool-use", None).unwrap() else { panic!("a frame") };
    let header = |id: &str| frame.text.lines().find(|l| l.starts_with("--- message") && l.contains(id)).unwrap_or_default().to_owned();
    assert!(header(&m(3).msg_id).ends_with("note=\"gap-before-3\""), "{}", header(&m(3).msg_id));
    assert!(header(&m(4).msg_id).ends_with("note=\"gap-before-4\""), "{}", header(&m(4).msg_id));
    assert!(!header(&m(1).msg_id).contains("note="), "{}", header(&m(1).msg_id));

    // nothing waits behind the given-up gap any more: 5 arrives while 2 is still missing and is not held
    post(&e, &key, &m(5));
    assert_eq!(caught_up(b.rx.pass()), 1);
    assert!(line(&b.store, "g", &m(5).msg_id, seqwin::SEQ_HELD).is_none(), "the given-up gap moved the floor");
    assert!(b.d.pending_ids().contains(&m(5).msg_id));
    // 2 arrives late: taken, not held, offered on arrival
    post(&e, &key, &m(2));
    assert_eq!(caught_up(b.rx.pass()), 1);
    assert!(line(&b.store, "g", &m(2).msg_id, seqwin::SEQ_HELD).is_none(), "the late number is never held");
    assert!(b.d.pending_ids().contains(&m(2).msg_id));
}

/// A gap that fills before the bound: the held message is released unmarked on the next pass.
#[test]
fn a_gap_that_fills_releases_the_held_message_without_a_mark() {
    let _serial = serial();
    let (e, _a, b) = pair(true);
    let key = e.identity("a").unwrap();
    let m = |n: u64| numbered(&key, "f", n, &format!("n{n}"), "x");
    post(&e, &key, &m(1));
    post(&e, &key, &m(3));
    assert_eq!(caught_up(b.rx.pass()), 2);
    assert_eq!(b.d.pending_ids(), [m(1).msg_id]);
    post(&e, &key, &m(2));
    assert_eq!(caught_up(b.rx.pass()), 1, "the pass that stores 2 also releases 3");
    let ls = b.store.chain_lines("f").unwrap();
    assert_eq!(line(&b.store, "f", &m(3).msg_id, seqwin::SEQ_RELEASED).unwrap().reason.as_deref(), Some("filled"));
    assert_eq!(seqwin::mark(&ls, &m(3).msg_id, &m(3).from), None);
    assert_eq!(b.d.pending_ids().len(), 3);
    assert!(!b.store.attention_entries().join("\n").contains(seqwin::ATTN_GAP));
    // a re-sent copy of a held message is a duplicate, not a second hold and not an equivocation
    post(&e, &key, &m(5));
    post(&e, &key, &m(5));
    assert_eq!(caught_up(b.rx.pass()), 2);
    assert_eq!(b.store.chain_lines("f").unwrap().iter().filter(|l| l.event == seqwin::SEQ_HELD && l.msg_id == m(5).msg_id).count(), 1);
    assert_eq!(b.store.chain_lines("f").unwrap().iter().filter(|l| l.event == "REFUSED").count(), 0);
    // rollback: with the switch off a hold written earlier blocks nothing; on again, it holds again
    assert!(!b.d.pending_ids().contains(&m(5).msg_id), "held while the window is on");
    std::fs::remove_file(b.store.dir().join(seqwin::ON_FLAG)).unwrap();
    assert!(b.d.pending_ids().contains(&m(5).msg_id), "window off: the held message is offered");
    std::fs::write(b.store.dir().join(seqwin::ON_FLAG), b"").unwrap();
    assert!(!b.d.pending_ids().contains(&m(5).msg_id));
}

/// E-88: `up_to` on the signed STORED receipt is the highest CONTIGUOUS stored number (1 when 1 and 3 are
/// stored), with the message's number and hub offset. A receipt signed by a key that is not the
/// recorder's is not believed, and the sender keeps the message.
#[test]
fn e88_receipts_carry_the_contiguous_up_to_and_a_forged_one_is_not_believed() {
    let _serial = serial();
    let (e, a, b) = pair(true);
    let key = e.identity("a").unwrap();
    let m = |n: u64| numbered(&key, "r", n, &format!("n{n}"), "x");
    post(&e, &key, &m(1));
    post(&e, &key, &m(3));
    assert_eq!(caught_up(b.rx.pass()), 2);
    let r = receipts(&a);
    let stored_of = |id: &str| r.iter().find(|(s, i, _)| s == "STORED" && i == id).and_then(|(_, _, d)| d.clone()).expect("a STORED receipt");
    assert_eq!(stored_of(&m(1).msg_id), "n=1 off=0 up_to=1");
    assert_eq!(stored_of(&m(3).msg_id), "n=3 off=1 up_to=1", "stored 1 and 3: the genuine receipt says 1, never 3");
    // RECEIVED carries no detail: only the durable stage vouches for a number
    assert!(r.iter().filter(|(s, _, _)| s == "RECEIVED").all(|(_, _, d)| d.is_none()));

    // a real message of A's, and a forged STORED for it claiming up_to=5, signed by a key outside the roster
    let s = a.sender.send(B, INST_B, Some("r2"), "hello", None).unwrap();
    assert_eq!(s.seq, 1);
    let forger = e.identity("x").unwrap();
    let forged = Stage {
        from: forger.fingerprint().to_owned(),
        from_agent: B.into(),
        to_agent: A.into(),
        conv: "r2".into(),
        msg_id: s.msg_id.clone(),
        stage: "STORED".into(),
        ts_ms: 1,
        chain_head: "0".repeat(64),
        detail: Some("n=1 off=0 up_to=5".into()),
    };
    let topic = inbox_topic(&e.hub_id().unwrap(), A);
    let signed = wire::sign_stage(&forger, &topic, 2, &forged);
    raw_post(&e, &topic, wire::STAGE_TYPE, &signed.payload, 2, &forger, meta_of(&signed));
    a.rx.pass();
    assert!(line(&a.store, "r2", &s.msg_id, "STORED").is_none(), "the forged receipt is not recorded");
    assert_eq!(a.sender.awaiting(), vec![s.msg_id.clone()], "the sender keeps chasing");
    // the next number is not moved by a receipt that was not believed
    let s2 = a.sender.send(B, INST_B, Some("r2"), "again", None).unwrap();
    assert_eq!(s2.seq, 2);
}

/// R-59.a, R-59.e: numbers run from 1 per conversation, survive a sender restart, are never reused, and a
/// sender whose store went back to an older state continues above what the receiver's receipts say it holds.
#[test]
fn the_sender_numbers_from_one_per_conversation_durably_and_never_reuses_a_number() {
    let _serial = serial();
    let (e, a, b) = pair(true);
    let n = |conv: &str| a.sender.send(B, INST_B, Some(conv), "x", None).unwrap().seq;
    assert_eq!((n("p"), n("p"), n("p")), (1, 2, 3));
    assert_eq!(n("q"), 1, "each conversation has its own numbers");
    assert_eq!(caught_up(b.rx.pass()), 4);
    assert!(b.store.chain_lines("p").unwrap().iter().all(|l| l.event != seqwin::SEQ_HELD), "1, 2, 3 in order: nothing held");

    // a restart: a new sender on the same store continues
    let id = e.hub_id().unwrap();
    drop(a);
    let a = agent(&e, "a", A, INST_A, &id, "a");
    assert_eq!(a.sender.send(B, INST_B, Some("p"), "x", None).unwrap().seq, 4);

    // the store goes back to an older state (the number record says 1), but the receiver's signed
    // receipts, read from the hub, say it holds 1..4: the sender continues at 5
    assert_eq!(caught_up(b.rx.pass()), 1);
    a.rx.pass();
    a.store.write_state(&seq_state_name("p"), "1").unwrap();
    assert_eq!(a.sender.send(B, INST_B, Some("p"), "x", None).unwrap().seq, 5, "never 2 again");

    // a record that is not a number: nothing is sent rather than a number guessed
    a.store.write_state(&seq_state_name("p"), "garbage").unwrap();
    assert!(a.sender.send(B, INST_B, Some("p"), "x", None).is_err());

    // a conversation begun before numbers were durable counted its SENT lines from 0: it continues after them
    for i in 0..2 {
        let id = format!("{:032x}", i);
        a.store.append_event_unless("old", "SENT", &id, a.sender.fingerprint(), "d", LineExtra::default(), |_| false).unwrap();
    }
    assert_eq!(a.sender.send(B, INST_B, Some("old"), "x", None).unwrap().seq, 2, "0 and 1 were used");
}

/// The receiver's request reaches the sender, and the sender posts the asked numbers again (same message
/// id); a request for numbers it holds no copy of is said so.
#[test]
fn a_resend_request_makes_the_sender_post_the_asked_numbers_again() {
    let _serial = serial();
    let (e, a, b) = pair(false);
    let ids: Vec<String> = (0..3).map(|_| a.sender.send(B, INST_B, Some("w"), "x", None).unwrap().msg_id).collect();
    // B asks for number 2 (the notice its seq_tick posts, here built by hand: B has no gap in this test)
    let bkey = e.identity("b").unwrap();
    let ask = |gap: &str, about: &str| {
        let st = Stage {
            from: bkey.fingerprint().to_owned(),
            from_agent: B.into(),
            to_agent: A.into(),
            conv: "w".into(),
            msg_id: about.into(),
            stage: seqwin::RESEND_REQUEST.into(),
            ts_ms: 5,
            chain_head: "0".repeat(64),
            detail: Some(gap.into()),
        };
        let topic = inbox_topic(&e.hub_id().unwrap(), A);
        let signed = wire::sign_stage(&bkey, &topic, 5, &st);
        raw_post(&e, &topic, wire::STAGE_TYPE, &signed.payload, 5, &bkey, meta_of(&signed));
    };
    ask("gap=2-2", &ids[2]);
    a.rx.pass();
    let resent = |id: &str| a.store.chain_lines("w").unwrap().into_iter().filter(|l| l.event == RESENT && l.msg_id == id).filter_map(|l| l.reason).collect::<Vec<_>>();
    assert_eq!(resent(&ids[1]), ["gap-request n=2"], "number 2 is posted again");
    assert!(resent(&ids[0]).is_empty() && resent(&ids[2]).is_empty(), "only the asked number");
    // the same request again (a repeat of the notice) changes nothing
    ask("gap=2-2", &ids[2]);
    a.rx.pass();
    assert_eq!(resent(&ids[1]).len(), 1);
    // the copy reached B's inbox a second time: B stores it once
    b.rx.pass();
    assert_eq!(b.store.chain_lines("w").unwrap().iter().filter(|l| l.event == "STORED" && l.msg_id == ids[1]).count(), 1);
    // numbers it holds no copy of
    ask("gap=7-9", &ids[2]);
    a.rx.pass();
    assert!(a.store.attention_entries().join("\n").contains("resend-request-unmet"));
    assert_eq!(a.sender.resend_numbers("w", 1, 3).len(), 3, "the direct call re-posts each held number in the range");
}

/// The switch off (rollback): nothing is refused or held for its number and receipts carry no detail;
/// the sender numbers its messages all the same.
#[test]
fn with_the_window_off_nothing_is_held_or_refused_for_a_number_and_numbers_are_still_written() {
    let _serial = serial();
    let (e, a, b) = pair(false);
    let key = e.identity("a").unwrap();
    let one = numbered(&key, "o", 1, "one", "x");
    let three = numbered(&key, "o", 3, "three", "x");
    let three_b = numbered(&key, "o", 3, "three-b", "other content");
    let far = numbered(&key, "o", 1 << 31, "far", "x");
    for m in [&one, &three, &three_b, &far] {
        post(&e, &key, m);
    }
    assert_eq!(caught_up(b.rx.pass()), 4);
    assert_eq!(b.d.pending_ids().len(), 4, "all four are offered");
    let ls = b.store.chain_lines("o").unwrap();
    assert!(ls.iter().all(|l| l.event != seqwin::SEQ_HELD && l.event != "REFUSED"));
    assert!(b.rx.seq_tick(u64::MAX).requests.is_empty());
    assert!(receipts(&a).iter().all(|(_, _, d)| d.is_none()), "no detail on a receipt while the window is off");
    assert_eq!(seqwin::status(&b.store)["on"], false);
    assert_eq!(a.sender.send(B, INST_B, Some("o2"), "x", None).unwrap().seq, 1);
    // switched on later: a hold written while it was on would count; none was, so nothing is blocked
    std::fs::write(b.store.dir().join(seqwin::ON_FLAG), b"").unwrap();
    assert_eq!(b.d.pending_ids().len(), 4);
}

/// The mark is shown on the frame the session reads, in words this sidecar writes.
#[test]
fn the_frame_shows_the_mark_and_a_frame_without_one_is_unchanged() {
    let key = Identity::generate();
    let m = numbered(&key, "c", 3, "three", "body");
    let policy = BuiltIn::new(Roster::new());
    let a = policy.assess(&m);
    let plain = frame::build(&[Item { msg: &m, assessment: &a, note: None }], "nonce", 0);
    let marked = frame::build(&[Item { msg: &m, assessment: &a, note: Some("gap before 3") }], "nonce", 0);
    assert!(!plain.text.contains("note="));
    assert!(marked.text.contains("note=\"gap-before-3\""), "{}", marked.text);
}
