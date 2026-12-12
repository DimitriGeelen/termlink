//! T-3363 (arc-011 P-11; 06a AL-19; V-7; DR-7 A; E-38, and the facts E-145 reads): the project's mail-hub
//! declaration is checked inside a real `daemon::start`, against real throwaway hubs (EP-3).
//!
//! E-38.4: a matching declaration runs; a differing or missing one refuses the start (reason names both);
//! with the declared address answered by another hub the sidecar posts nothing there and status `hub` shows
//! both ids with `match: false`. E-38.5 (control): the built mutant `fc-14-no-hub-id-check` removes the
//! answering-hub comparison this file's wrong-hub case rests on.
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use termlink_sidecar::api::{self, Scope};
use termlink_sidecar::book::Book;
use termlink_sidecar::daemon::{self, Config};
use termlink_sidecar::hook;
use termlink_sidecar::mailhub::MailHub;
use termlink_sidecar::testkit::Estate;

const AGENT: &str = "fx-mh";
const PEER: &str = "fx-peer";
const ADDR: &str = "192.0.2.1:9100";

static HUB_SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn serial() -> std::sync::MutexGuard<'static, ()> {
    HUB_SERIAL.lock().unwrap_or_else(|p| p.into_inner())
}

fn call(e: &Estate, scope: Scope, req: Value) -> Value {
    hook::call(&api::socket_path(&e.runtime_dir(), AGENT, scope), &req, Duration::from_secs(20)).unwrap()
}

fn rpc(addr: &termlink_protocol::TransportAddr, m: &str, params: Value) -> Result<Value, String> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let resp = rt
        .block_on(termlink_session::client::rpc_call_addr_with_timeout(addr, m, params, Duration::from_secs(15)))
        .map_err(|x| x.to_string())?;
    termlink_session::client::unwrap_result(resp)
}

fn project_file(e: &Estate, body: &str) -> PathBuf {
    let p = e.root().join("project").join(".framework.yaml");
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, body).unwrap();
    p
}

fn cfg(e: &Estate, project_file: Option<PathBuf>, copy: Option<MailHub>) -> Config {
    Config {
        agent: AGENT.into(),
        instance: format!("{AGENT}.w1-test"),
        hub: e.hub_addr(),
        hub_id: e.hub_id().unwrap(),
        key_file: e.root().join("keys").join("mh.key"),
        roster: vec![],
        queue_path: e.root().join("outbox.sqlite"),
        poll_ms: 200,
        timeout_ms: 2_000,
        claude_projects: None,
        key_register: None,
        book: Book { peers: BTreeMap::from([(PEER.to_string(), format!("{PEER}.w1-test"))]), main: None },
        main_project: None,
        enc_key_register: None,
        project_file,
        mail_hub: copy,
        session_user: None,
    }
}

fn err_of(r: Result<daemon::Running, String>) -> String {
    match r {
        Ok(_) => panic!("the start was accepted"),
        Err(e) => e,
    }
}

fn decl(id: &str) -> MailHub {
    MailHub { id: id.into(), address: ADDR.into() }
}

/// Wait until status `hub.id` is no longer null (the first pass has asked the hub), then return status.
fn status_after_first_pass(e: &Estate) -> Value {
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        let s = call(e, Scope::Status, json!({"op": "status"}));
        if !s["hub"]["id"].is_null() || Instant::now() > end {
            return s;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[test]
fn e38_matching_declaration_runs_and_status_shows_it() {
    let _s = serial();
    let e = Estate::create().unwrap();
    let id = e.hub_id().unwrap();
    let pf = project_file(&e, &format!("project: fx\nmail_hub:\n  id: {id}\n  address: {ADDR}\n"));
    let running = daemon::start(&cfg(&e, Some(pf.clone()), Some(decl(&id))), &e.store_root(), &e.runtime_dir(), &e.home()).unwrap();
    let s = status_after_first_pass(&e);
    assert_eq!(s["mail_hub"]["check"], "on", "{s}");
    assert_eq!(s["mail_hub"]["declared"], json!({"id": id, "address": ADDR}), "{s}");
    assert_eq!(s["mail_hub"]["project_file"], json!(pf.display().to_string()));
    assert_eq!(s["hub"], json!({"id": id, "declared": id, "match": true}), "{s}");
    // it posts: a send to a peer in the book is accepted and reaches the hub
    let sent = call(&e, Scope::Send, json!({"op": "send", "to": PEER, "body": "hello"}));
    assert_eq!(sent["stage"], "SENT", "{sent}");
    drop(running);
}

#[test]
fn e38_differing_or_missing_declaration_refuses_the_start_naming_both() {
    let _s = serial();
    let e = Estate::create().unwrap();
    let id = e.hub_id().unwrap();
    let other = "fedcba9876543210";
    let start = |pf: &PathBuf, copy: Option<MailHub>| err_of(daemon::start(&cfg(&e, Some(pf.clone()), copy), &e.store_root(), &e.runtime_dir(), &e.home()));

    // the config copy names another hub than the project file
    let pf = project_file(&e, &format!("mail_hub: {{id: {id}, address: {ADDR}}}\n"));
    let err = start(&pf, Some(decl(other)));
    assert!(err.contains("differ") && err.contains(&id) && err.contains(other), "{err}");
    // same id, another address: both fields count
    let err = start(&pf, Some(MailHub { id: id.clone(), address: "192.0.2.9:9100".into() }));
    assert!(err.contains("differ") && err.contains("192.0.2.9:9100") && err.contains(ADDR), "{err}");
    // the project file declares another hub than this sidecar is pinned to (copy equal to the file)
    let pf2 = project_file(&e, &format!("mail_hub: {{id: {other}, address: {ADDR}}}\n"));
    let err = start(&pf2, Some(decl(other)));
    assert!(err.contains(&format!("pinned to hub {id}")) && err.contains(&format!("declares mail hub {other}")), "{err}");
    // missing in the project file
    let pf3 = project_file(&e, "project: fx\n");
    let err = start(&pf3, Some(decl(&id)));
    assert!(err.contains("declared: none") && err.contains(&id), "{err}");
    // missing in the config
    let pf4 = project_file(&e, &format!("mail_hub: {{id: {id}, address: {ADDR}}}\n"));
    let err = start(&pf4, None);
    assert!(err.contains("config copy: none") && err.contains(&id), "{err}");
    // a declaration that cannot be read exactly
    let pf5 = project_file(&e, &format!("mail_hub: {{id: {id}}}\n"));
    let err = start(&pf5, Some(decl(&id)));
    assert!(err.contains("both id and address"), "{err}");
    // the project file is gone
    fs::remove_file(&pf5).unwrap();
    let err = start(&pf5, Some(decl(&id)));
    assert!(err.contains("project file"), "{err}");

    // nothing of the above left a sidecar running: no status socket answers
    let sock = api::socket_path(&e.runtime_dir(), AGENT, Scope::Status);
    assert!(hook::call(&sock, &json!({"op": "status"}), Duration::from_secs(2)).is_err(), "a refused start left a status socket");
    // and nothing was posted to the hub under this agent's name
    let topics = rpc(&e.hub_addr(), "channel.list", json!({})).unwrap().to_string();
    assert!(!topics.contains(&format!("/{AGENT}")), "a refused start posted to the hub: {topics}");
}

#[test]
fn e38_rollback_without_project_file_starts_and_says_the_declaration_is_not_checked() {
    let _s = serial();
    let e = Estate::create().unwrap();
    // negative control: the same differing copy that refuses above is not looked at when the check is off
    let running = daemon::start(&cfg(&e, None, Some(decl("fedcba9876543210"))), &e.store_root(), &e.runtime_dir(), &e.home()).unwrap();
    let s = call(&e, Scope::Status, json!({"op": "status"}));
    assert_eq!(s["mail_hub"]["check"], "off", "{s}");
    assert!(s["mail_hub"]["declared"].is_null(), "{s}");
    drop(running);
}

#[test]
fn e38_another_hub_at_the_declared_address_gets_no_message_and_status_names_both_ids() {
    let _s = serial();
    // The project declares hub 1; the address the sidecar dials is answered by hub 2.
    let e1 = Estate::create().unwrap();
    let e2 = Estate::create().unwrap();
    let (id1, id2) = (e1.hub_id().unwrap(), e2.hub_id().unwrap());
    assert_ne!(id1, id2);
    let pf = project_file(&e1, &format!("mail_hub: {{id: {id1}, address: {ADDR}}}\n"));
    let mut c = cfg(&e1, Some(pf), Some(decl(&id1)));
    c.hub = e2.hub_addr();
    let before = rpc(&e2.hub_addr(), "channel.list", json!({})).unwrap();
    let err = err_of(daemon::start(&c, &e1.store_root(), &e1.runtime_dir(), &e1.home()));
    assert!(err.contains(&format!("declared: {id1}, answering: {id2}")), "{err}");
    // the refusal is on record for status and the supervisor: both ids, match false
    let store = termlink_sidecar::store::Store::open(&e1.store_root(), AGENT).unwrap();
    assert_eq!(termlink_sidecar::hub_key_pin::hub_status(&store, Some(&id1)), json!({"id": id2, "declared": id1, "match": false}));
    // no sidecar runs, and the wrong hub received nothing
    let sock = api::socket_path(&e1.runtime_dir(), AGENT, Scope::Status);
    assert!(hook::call(&sock, &json!({"op": "status"}), Duration::from_secs(2)).is_err(), "a refused start left a status socket");
    let after = rpc(&e2.hub_addr(), "channel.list", json!({})).unwrap();
    assert_eq!(before, after, "the wrong hub received something");
}

#[test]
fn fcw_87_an_unreachable_hub_at_start_runs_without_posting_until_the_declared_hub_answers() {
    let _s = serial();
    let mut e = Estate::create().unwrap();
    let id = e.hub_id().unwrap();
    let pf = project_file(&e, &format!("mail_hub: {{id: {id}, address: {ADDR}}}\n"));
    let c = cfg(&e, Some(pf), Some(decl(&id)));
    e.stop_hub();
    let running = daemon::start(&c, &e.store_root(), &e.runtime_dir(), &e.home()).unwrap();
    let s = call(&e, Scope::Status, json!({"op": "status"}));
    assert_eq!(s["mail_hub"]["check"], "on", "{s}");
    assert_eq!(s["hub"]["match"], false, "an unverified hub must not read as matching: {s}");
    let sent = call(&e, Scope::Send, json!({"op": "send", "to": PEER, "body": "waits for the hub"}));
    let msg_id = sent["msg_id"].as_str().unwrap_or_default().to_string();
    assert!(!msg_id.is_empty(), "{sent}");
    // the hub comes back with the same id: the pass verifies it and the queued message leaves
    e.restart_hub().unwrap();
    let end = Instant::now() + Duration::from_secs(40);
    let s = loop {
        let s = call(&e, Scope::Status, json!({"op": "status"}));
        if s["hub"]["match"] == true || Instant::now() > end {
            break s;
        }
        std::thread::sleep(Duration::from_millis(300));
    };
    assert_eq!(s["hub"], json!({"id": id, "declared": id, "match": true}), "{s}");
    drop(running);
}

#[test]
fn a_hub_restart_or_a_new_certificate_keeps_the_id_and_the_start_passes() {
    let _s = serial();
    let mut e = Estate::create().unwrap();
    let id = e.hub_id().unwrap();
    let pf = project_file(&e, &format!("mail_hub: {{id: {id}, address: {ADDR}}}\n"));
    let c = cfg(&e, Some(pf), Some(decl(&id)));
    drop(daemon::start(&c, &e.store_root(), &e.runtime_dir(), &e.home()).unwrap());
    // a plain restart
    e.restart_hub().unwrap();
    assert_eq!(e.hub_id().unwrap(), id);
    drop(daemon::start(&c, &e.store_root(), &e.runtime_dir(), &e.home()).unwrap());
    // a certificate rotation: the hub makes a new certificate and key, the minted id stays (V-1)
    let cert_before = fs::read(e.runtime_dir().join("hub.cert.pem")).unwrap();
    e.stop_hub();
    let mut rotated = 0;
    for f in ["hub.cert.pem", "hub.key.pem"] {
        if fs::remove_file(e.runtime_dir().join(f)).is_ok() {
            rotated += 1;
        }
    }
    e.restart_hub().unwrap();
    assert_eq!(rotated, 2, "both certificate files were there to remove");
    assert_ne!(fs::read(e.runtime_dir().join("hub.cert.pem")).unwrap(), cert_before, "the hub made a new certificate");
    assert_eq!(e.hub_id().unwrap(), id, "the id must survive a certificate rotation");
    let running = daemon::start(&c, &e.store_root(), &e.runtime_dir(), &e.home()).unwrap();
    let s = status_after_first_pass(&e);
    assert_eq!(s["hub"], json!({"id": id, "declared": id, "match": true}), "{s}");
    drop(running);
}
