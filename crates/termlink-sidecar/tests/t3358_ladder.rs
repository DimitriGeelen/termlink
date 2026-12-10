//! T-3358 (plan unit P-19, B-9; OD-3, R-30, R-31; E-54, E-89): the sender chases on the ruled
//! ladders until the recipient reports the message handed over to its agent, and never gives
//! a message up silently. Real hub (testkit estate), simulated clock: every pass is given its
//! own "now".

use std::sync::Arc;
use std::time::Duration;

use termlink_sidecar::deadline::Deadlines;
use termlink_sidecar::ladder;
use termlink_sidecar::send::*;
use termlink_sidecar::store::{ChainLine, LineExtra, Store, now_ms};
use termlink_sidecar::testkit::Estate;

const DL: Deadlines = Deadlines::R44E;
const MIN: u64 = 60_000;
const H: u64 = 60 * MIN;

struct Rig {
    e: Estate,
    store: Arc<Store>,
    sender: Sender,
}

fn cfg(e: &Estate) -> SendConfig {
    SendConfig {
        agent: "agent-a".into(),
        instance: "inst-a".into(),
        identity: e.identity("a").unwrap(),
        hub: e.hub_addr(),
        declared_hub_id: e.hub_id().unwrap(),
        queue_path: e.root().join("outbox-a.sqlite"),
        timeout: Duration::from_secs(3),
        pump_interval: None,
    }
}

fn rig(ladder_on: bool) -> Rig {
    let e = Estate::create().unwrap();
    let store = Arc::new(Store::open(&e.store_root(), "agent-a").unwrap());
    if ladder_on {
        std::fs::write(store.dir().join(LADDER_ON_FLAG), b"").unwrap();
    }
    let sender = Sender::new(cfg(&e), store.clone()).unwrap();
    Rig { e, store, sender }
}

fn lines(r: &Rig, conv: &str, msg_id: &str) -> Vec<ChainLine> {
    r.store.chain_lines(conv).unwrap().into_iter().filter(|l| l.msg_id == msg_id).collect()
}

fn count(r: &Rig, conv: &str, msg_id: &str, ev: &str) -> usize {
    lines(r, conv, msg_id).iter().filter(|l| l.event == ev).count()
}

/// The recipient's sidecar reported `stage` (what pull.rs records on the sender's chain).
fn peer_reports(r: &Rig, conv: &str, msg_id: &str, stage: &str) {
    let peer = r.e.identity("b").unwrap().fingerprint().to_owned();
    let sent = lines(r, conv, msg_id).into_iter().find(|l| l.event == "SENT").unwrap();
    r.store
        .append_event_unless(conv, stage, msg_id, &peer, &sent.digest, LineExtra { peer_ts_ms: Some(now_ms()), ..Default::default() }, |_| false)
        .unwrap();
}

/// Run a pass every `step` of simulated time from `from` for `span`; returns the times of the re-sends.
fn run(r: &Rig, id: &str, from: u64, span: u64, step: u64) -> Vec<u64> {
    let mut at = vec![];
    let mut t = from;
    while t <= from + span {
        let rep = r.sender.resend_overdue(t, &DL);
        assert!(rep.gave_up.is_empty(), "the ladder never gives a message up: {rep:?}");
        if rep.resent.iter().any(|m| m == id) {
            at.push(t);
        }
        t += step;
    }
    at
}

/// E-89: a message the recipient stored but never handed over is re-sent on each rung of the
/// normal ladder: in 24 simulated hours exactly the ten rungs up to 4 h (1, 1, 5, 5, 15, 15, 60,
/// 60, 240, 240 minutes), each between 0.8 and 1.2 of its rung after the previous one.
#[test]
fn e89_stored_but_not_handed_over_is_resent_on_each_rung_of_the_normal_ladder() {
    let r = rig(true);
    let s = r.sender.send("agent-b", "inst-b", Some("k-1"), "are you there", None).unwrap();
    // T-3461 released the message here; the ladder does not: stored is not handed over
    peer_reports(&r, "k-1", &s.msg_id, "RECEIVED");
    peer_reports(&r, "k-1", &s.msg_id, "STORED");
    let t0 = now_ms();
    let at = run(&r, &s.msg_id, t0, 24 * H, 5_000);
    assert_eq!(at.len(), 10, "re-sends in 24 h: {:?}", at.iter().map(|t| (t - t0) / 1000).collect::<Vec<_>>());
    let rungs_min = [1u64, 1, 5, 5, 15, 15, 60, 60, 240, 240];
    let mut prev = t0;
    for (k, t) in at.iter().enumerate() {
        let gap = t - prev;
        let i = rungs_min[k] * MIN;
        // 6 s of slack: the first pass may start up to a second after the post, and the passes are 5 s apart
        assert!(gap + 1_000 >= i * 8 / 10 && gap <= i * 12 / 10 + 6_000, "rung {k}: gap {} s for a rung of {} s", gap / 1000, i / 1000);
        prev = *t;
    }
    assert_eq!(count(&r, "k-1", &s.msg_id, RESENT), 10);
    let reasons: Vec<String> = lines(&r, "k-1", &s.msg_id).into_iter().filter(|l| l.event == RESENT).filter_map(|l| l.reason).collect();
    assert_eq!(reasons.first().map(String::as_str), Some("rung=1"));
    assert_eq!(reasons.last().map(String::as_str), Some("rung=10"));
    assert_eq!(r.sender.awaiting(), vec![s.msg_id.clone()], "still held: it is not handed over");
    let v = r.sender.ladder_view();
    assert_eq!((v["held"].as_u64(), v["ended"].as_u64(), v["messages"][0]["next_rung"].as_u64(), v["messages"][0]["rungs"].as_u64()), (Some(1), Some(0), Some(10), Some(22)), "{v}");
    assert_eq!(v["messages"][0]["class"], "normal");
    assert_eq!(count(&r, "k-1", &s.msg_id, NOT_ACCEPTED), 0, "never given up after four tries");
}

/// The chase ends when the recipient reports the hand-over (or a later stage), and only then.
#[test]
fn a_reported_hand_over_ends_the_chase() {
    let r = rig(true);
    let s = r.sender.send("agent-b", "inst-b", Some("k-2"), "hello", None).unwrap();
    let t0 = now_ms();
    assert_eq!(run(&r, &s.msg_id, t0, 3 * MIN, 5_000).len(), 2, "two rungs of one minute");
    peer_reports(&r, "k-2", &s.msg_id, "STORED");
    assert!(r.sender.resend_overdue(t0 + 3 * MIN, &DL).released.is_empty(), "STORED does not end it");
    peer_reports(&r, "k-2", &s.msg_id, "HANDED_OVER");
    let rep = r.sender.resend_overdue(t0 + 4 * MIN, &DL);
    assert_eq!(rep.released, vec![s.msg_id.clone()]);
    assert!(r.sender.awaiting().is_empty());
    assert!(run(&r, &s.msg_id, t0 + 4 * MIN, 24 * H, 10 * MIN).is_empty(), "never re-sent after the hand-over");
    // REPLIED alone (the hand-over receipt was lost) ends it as well
    let s2 = r.sender.send("agent-b", "inst-b", Some("k-2b"), "hello again", None).unwrap();
    peer_reports(&r, "k-2b", &s2.msg_id, "REPLIED");
    assert_eq!(r.sender.resend_overdue(now_ms() + H, &DL).released, vec![s2.msg_id]);
}

/// The urgent ladder: priority 5 and up is chased from 15 seconds, not from a minute.
#[test]
fn an_urgent_message_is_chased_on_the_urgent_ladder() {
    let r = rig(true);
    let u = r.sender.send("agent-b", "inst-b", Some("k-3"), "urgent", Some("9")).unwrap();
    let n = r.sender.send("agent-b", "inst-b", Some("k-3n"), "normal", Some("4")).unwrap();
    let t0 = now_ms();
    let at_u = run(&r, &u.msg_id, t0, 40_000, 1_000);
    assert!(at_u.len() >= 2, "15 s and 30 s rungs inside 40 s: {:?}", at_u.iter().map(|t| t - t0).collect::<Vec<_>>());
    assert!(at_u[0] - t0 + 1_000 >= 12_000 && at_u[0] - t0 <= 19_000, "first urgent re-send at 15 s x [0.8, 1.2]: {}", at_u[0] - t0);
    assert_eq!(count(&r, "k-3n", &n.msg_id, RESENT), 0, "priority 4 is on the normal ladder: nothing before 48 s");
}

/// E-89 control: after the last rung the message is not dropped. It stays held and marked, the
/// chain says LADDER_ENDED once, needs-attention names it, and a late hand-over still closes it.
#[test]
fn e89_after_the_last_rung_the_message_stays_on_record_and_is_shown() {
    let r = rig(true);
    let s = r.sender.send("agent-b", "inst-b", Some("k-4"), "nobody home", None).unwrap();
    let mut t = now_ms();
    for rung in 0..ladder::rungs(false) {
        // jump to 1.2 of the rung plus a second: due whatever the jitter drew
        t += ladder::interval(false, rung).unwrap() * 12 / 10 + 1_000;
        let rep = r.sender.resend_overdue(t, &DL);
        assert_eq!(rep.resent, vec![s.msg_id.clone()], "rung {rung}: {rep:?}");
    }
    assert_eq!(count(&r, "k-4", &s.msg_id, RESENT), 22);
    let rep = r.sender.resend_overdue(t + 1_000, &DL);
    assert_eq!(rep.ended, vec![s.msg_id.clone()], "{rep:?}");
    assert!(rep.resent.is_empty() && rep.gave_up.is_empty());
    assert_eq!(r.sender.awaiting(), vec![s.msg_id.clone()], "kept, not dropped");
    assert_eq!(count(&r, "k-4", &s.msg_id, LADDER_ENDED), 1);
    assert!(r.store.attention_entries().iter().any(|l| l.contains(ATTN_LADDER_ENDED) && l.contains(&s.msg_id)), "shown");
    let v = r.sender.ladder_view();
    assert_eq!((v["on"].as_bool(), v["held"].as_u64(), v["ended"].as_u64()), (Some(true), Some(1), Some(1)), "{v}");
    assert_eq!(v["messages"][0]["msg_id"], s.msg_id.as_str());
    assert!(v["messages"][0]["next_due_ms"].is_null(), "no rung left");
    // later passes neither re-send nor write the end twice
    for k in 1..5u64 {
        assert_eq!(r.sender.resend_overdue(t + k * 400 * 24 * H, &DL), ResendReport::default());
    }
    assert_eq!(count(&r, "k-4", &s.msg_id, LADDER_ENDED), 1);
    assert_eq!(r.sender.awaiting(), vec![s.msg_id.clone()]);
    peer_reports(&r, "k-4", &s.msg_id, "HANDED_OVER");
    assert_eq!(r.sender.resend_overdue(t + 2000 * 24 * H, &DL).released, vec![s.msg_id]);
}

/// The ladder position is durable: a sidecar restart neither starts the ladder again nor
/// re-sends early (AL-24: the stored draw survives a restart).
#[test]
fn the_ladder_position_survives_a_restart_of_the_sender() {
    let e = Estate::create().unwrap();
    let store = Arc::new(Store::open(&e.store_root(), "agent-a").unwrap());
    std::fs::write(store.dir().join(LADDER_ON_FLAG), b"").unwrap();
    let sender = Sender::new(cfg(&e), store.clone()).unwrap();
    let s = sender.send("agent-b", "inst-b", Some("k-5"), "hello", None).unwrap();
    let mut t = now_ms();
    for rung in 0..3 {
        t += ladder::interval(false, rung).unwrap() * 12 / 10 + 1_000;
        assert_eq!(sender.resend_overdue(t, &DL).resent.len(), 1);
    }
    drop(sender);
    let sender = Sender::new(cfg(&e), store.clone()).unwrap();
    // rung 3 is five minutes: nothing at one minute after the last re-send, although rung 0 would be due
    assert_eq!(sender.resend_overdue(t + 90_000, &DL), ResendReport::default(), "not restarted at rung 0");
    assert_eq!(sender.resend_overdue(t + 6 * MIN + 1_000, &DL).resent, vec![s.msg_id.clone()]);
    let last = store.chain_lines("k-5").unwrap().into_iter().filter(|l| l.event == RESENT).filter_map(|l| l.reason).next_back();
    assert_eq!(last.as_deref(), Some("rung=4"));
}

/// The switch decides: without `ladder-on` the T-3461 behaviour stands (STORED releases, four
/// tries, then NOT_ACCEPTED).
#[test]
fn without_the_switch_the_built_resend_is_unchanged() {
    let r = rig(false);
    let s = r.sender.send("agent-b", "inst-b", Some("k-6"), "hello", None).unwrap();
    peer_reports(&r, "k-6", &s.msg_id, "STORED");
    assert_eq!(r.sender.resend_overdue(now_ms() + H, &DL).released, vec![s.msg_id]);
    let s2 = r.sender.send("agent-b", "inst-b", Some("k-6b"), "hello", None).unwrap();
    let mut t = now_ms();
    for _ in 0..=MAX_RESENDS + 1 {
        t += 40 * MIN;
        r.sender.resend_overdue(t, &DL);
    }
    assert_eq!(count(&r, "k-6b", &s2.msg_id, NOT_ACCEPTED), 1);
    assert_eq!(count(&r, "k-6b", &s2.msg_id, LADDER_ENDED), 0);
}

/// "Have you got my mail?": a receiver that gets a re-sent copy answers with the stages it has
/// reached after STORED, from its own chain lines only.
#[test]
fn a_receiver_answers_a_resent_copy_with_the_later_stages_it_reached() {
    let e = Estate::create().unwrap();
    let store = Store::open(&e.store_root(), "agent-b").unwrap();
    let from = e.identity("a").unwrap().fingerprint().to_owned();
    let own = |ev: &str, id: &str| {
        store.append_event_unless("k-7", ev, id, &from, "d", LineExtra::default(), |_| false).unwrap();
    };
    own("STORED", "m1");
    let reached = |id: &str| termlink_sidecar::pull::later_stages_reached(&store.chain_lines("k-7").unwrap(), id, &from);
    assert!(reached("m1").is_empty(), "stored only: nothing more to say");
    own("HANDED_OVER", "m1");
    assert_eq!(reached("m1"), vec!["HANDED_OVER"]);
    own("REPLIED", "m1");
    assert_eq!(reached("m1"), vec!["HANDED_OVER", "REPLIED"]);
    assert!(reached("m2").is_empty(), "another message");
    // a peer's report about a message this agent SENT is not this agent's own stage
    store.append_event_unless("k-7", "HANDED_OVER", "m3", &from, "d", LineExtra { peer_ts_ms: Some(1), ..Default::default() }, |_| false).unwrap();
    assert!(reached("m3").is_empty());
}

/// E-89 / E-123: the owed list names every message that waits for an answer, on both sides, and
/// is the same computation as the one-bit owed rule. A hand-over is not an answer.
#[test]
fn e89_the_owed_list_names_each_unanswered_message_and_agrees_with_the_owed_rule() {
    use termlink_sidecar::meter::{owed_in, owed_list_in, owed_view};
    let e = Estate::create().unwrap();
    let store = Store::open(&e.store_root(), "agent-a").unwrap();
    let me = e.identity("a").unwrap().fingerprint().to_owned();
    let peer = e.identity("b").unwrap().fingerprint().to_owned();
    let t0 = now_ms();
    let own = |conv: &str, ev: &str, id: &str, by: &str| {
        store.append_event_unless(conv, ev, id, by, "d", LineExtra::default(), |_| false).unwrap();
    };
    let from_peer = |conv: &str, ev: &str, id: &str| {
        store.append_event_unless(conv, ev, id, &peer, "d", LineExtra { peer_ts_ms: Some(now_ms()), ..Default::default() }, |_| false).unwrap();
    };
    // c1: this agent sent m1; the peer handed it over and never answered (the silent agent of E-123)
    own("c1", "SENT", "m1", &me);
    from_peer("c1", "HANDED_OVER", "m1");
    // c2: m2 was handed over to this agent, which has not answered; m3 was, and it replied
    own("c2", "HANDED_OVER", "m2", &peer);
    own("c2", "HANDED_OVER", "m3", &peer);
    own("c2", "REPLIED", "m3", &peer);
    // c3: this agent sent m4 and the peer replied: nothing owed
    own("c3", "SENT", "m4", &me);
    from_peer("c3", "REPLIED", "m4");
    let now = t0 + 60_000;
    let list = |c: &str| owed_list_in(&store.chain_lines(c).unwrap(), now, DL.answer(false));
    assert_eq!(list("c1").iter().map(|o| (o.msg_id.as_str(), o.by_me)).collect::<Vec<_>>(), [("m1", false)], "handed over is not answered");
    assert_eq!(list("c2").iter().map(|o| (o.msg_id.as_str(), o.by_me)).collect::<Vec<_>>(), [("m2", true)]);
    assert!(list("c3").is_empty());
    for c in ["c1", "c2", "c3"] {
        assert_eq!(owed_in(&store.chain_lines(c).unwrap(), now, DL.answer(false)), !list(c).is_empty(), "{c}: the two readers agree");
    }
    let v = owed_view(&store, now, DL.answer(false));
    assert_eq!((v["by_this_agent"].as_u64(), v["by_peers"].as_u64()), (Some(1), Some(1)), "{v}");
    assert_eq!(v["this_agent_owes"][0]["msg_id"], "m2");
    assert_eq!(v["peers_owe"][0]["msg_id"], "m1");
    // past the answer deadline a message is ended for the owed list (it shows as STUCK "not answered" instead)
    let late = owed_view(&store, t0 + DL.answer(false) + 120_000, DL.answer(false));
    assert_eq!((late["by_this_agent"].as_u64(), late["by_peers"].as_u64()), (Some(0), Some(0)), "{late}");
}

/// CAND-4 (task criteria 1 to 3): `termlink channel post --priority N` writes
/// `metadata.priority`, takes the bounds, and refuses a value outside -9..9 at the sender.
#[test]
fn channel_post_priority_is_written_and_out_of_range_is_refused_at_the_sender() {
    let e = Estate::create().unwrap();
    let bin = termlink_sidecar::testkit::termlink_bin().unwrap();
    let post = |extra: &[&str]| {
        let mut c = e.command(&bin);
        c.args(["channel", "post", "t3358-prio", "--payload", "hello", "--ensure-topic"]).args(extra);
        let o = c.output().unwrap();
        (o.status.code(), String::from_utf8_lossy(&o.stderr).into_owned() + &String::from_utf8_lossy(&o.stdout))
    };
    for p in ["5", "-9", "9"] {
        let (rc, out) = post(&["--priority", p]);
        assert_eq!(rc, Some(0), "priority {p}: {out}");
    }
    let (rc, out) = post(&[]);
    assert_eq!(rc, Some(0), "no priority: {out}");
    for p in ["10", "-10", "high"] {
        let (rc, out) = post(&["--priority", p]);
        assert_ne!(rc, Some(0), "priority {p} must be refused");
        assert!(out.contains("--priority"), "the refusal names the option: {out}");
    }
    let (rc, out) = post(&["--priority", "10"]);
    assert!(rc != Some(0) && out.contains("-9..=9"), "the refusal names the range: {out}");
    // what is on the hub: four posts, with the priority where one was given and none where not
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let resp = rt
        .block_on(termlink_session::client::rpc_call_addr_with_timeout(
            &e.hub_addr(),
            "channel.subscribe",
            serde_json::json!({"topic": "t3358-prio", "cursor": 0, "limit": 100}),
            Duration::from_secs(5),
        ))
        .unwrap();
    let v = termlink_session::client::unwrap_result(resp).unwrap();
    let prios: Vec<Option<String>> = v["messages"].as_array().unwrap().iter().map(|m| m["metadata"]["priority"].as_str().map(str::to_owned)).collect();
    assert_eq!(prios, vec![Some("5".into()), Some("-9".into()), Some("9".into()), None], "{v}");
}
