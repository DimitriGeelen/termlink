//! T-3361 (arc-011 P-29; operator ruling A, 2026-12-12): a sidecar hands its send and status sockets to one named
//! account, so that account's sessions can use a sidecar that runs as another user (the canary pair: sidecar as
//! root on the real hub, sessions as `testdev`). The admin socket stays the owner's.
//!
//! The rule itself is a pure function and is tested everywhere. The live cases connect as another account and
//! therefore need root; without root they print `NOT RUN` and assert nothing (the fixture script reports that
//! line as not run, never as a pass).
use serde_json::{Value, json};
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;
use termlink_sidecar::api::{self, Scope, lookup_user, peer_allowed};
use termlink_sidecar::daemon::{self, Config};
use termlink_sidecar::testkit::Estate;

const AGENT: &str = "fx-su";
/// An unprivileged account every Linux host has.
const OTHER: &str = "nobody";

static HUB_SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn serial() -> std::sync::MutexGuard<'static, ()> {
    HUB_SERIAL.lock().unwrap_or_else(|p| p.into_inner())
}

fn is_root() -> bool {
    // SAFETY: geteuid has no preconditions.
    unsafe { libc::geteuid() == 0 }
}

fn cfg(e: &Estate, session_user: Option<&str>) -> Config {
    Config {
        agent: AGENT.into(),
        instance: format!("{AGENT}.w1-test"),
        hub: e.hub_addr(),
        hub_id: e.hub_id().unwrap(),
        key_file: e.root().join("keys").join("su.key"),
        roster: vec![],
        queue_path: e.root().join("outbox.sqlite"),
        poll_ms: 200,
        timeout_ms: 2_000,
        claude_projects: None,
        key_register: None,
        book: Default::default(),
        main_project: None,
        enc_key_register: None,
        project_file: None,
        mail_hub: None,
        session_user: session_user.map(str::to_owned),
    }
}

/// Send one request line to a socket as account `(uid, gid)` and return the answer line, or the client's error.
fn call_as(uid: u32, gid: u32, sock: &Path, req: &Value) -> Result<Value, String> {
    let py = "import socket,sys\ns=socket.socket(socket.AF_UNIX)\ns.settimeout(20)\ns.connect(sys.argv[1])\ns.sendall((sys.argv[2]+'\\n').encode())\nb=b''\nwhile not b.endswith(b'\\n'):\n    c=s.recv(65536)\n    if not c: break\n    b+=c\nsys.stdout.write(b.decode())\n";
    let out = Command::new("/usr/bin/python3")
        .args(["-I", "-c", py])
        .arg(sock)
        .arg(req.to_string())
        .env_clear()
        .current_dir("/")
        .gid(gid)
        .uid(uid)
        .output()
        .map_err(|e| format!("spawn: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    serde_json::from_slice(&out.stdout).map_err(|e| format!("answer is not JSON ({e}): {}", String::from_utf8_lossy(&out.stdout)))
}

/// The other account must be able to walk to the socket directory: an estate lives under a private temp root.
fn open_path_to(dir: &Path) {
    for anc in dir.ancestors().skip(1) {
        if anc == Path::new("/") || anc == Path::new("/tmp") {
            break;
        }
        let mode = fs::metadata(anc).unwrap().permissions().mode();
        fs::set_permissions(anc, fs::Permissions::from_mode(mode | 0o011)).unwrap();
    }
}

#[test]
fn the_owner_may_use_every_scope_and_the_session_user_only_send_and_status() {
    let su = Some((1001, 1001));
    for scope in Scope::ALL {
        assert!(peer_allowed(scope, 0, 0, None), "owner, {}", scope.name());
        assert!(peer_allowed(scope, 0, 0, su), "owner beside a session user, {}", scope.name());
        assert!(!peer_allowed(scope, 1001, 0, None), "another uid without a session user, {}", scope.name());
        assert!(!peer_allowed(scope, 1002, 0, su), "a third uid, {}", scope.name());
    }
    assert!(peer_allowed(Scope::Send, 1001, 0, su));
    assert!(peer_allowed(Scope::Status, 1001, 0, su));
    assert!(!peer_allowed(Scope::Admin, 1001, 0, su), "the admin socket is never the session user's");
    // the gid of the session user grants nothing by itself
    assert!(!peer_allowed(Scope::Send, 1001, 0, Some((2000, 1001))));
}

#[test]
fn an_account_name_resolves_or_is_refused() {
    assert_eq!(lookup_user("root").unwrap(), (0, 0));
    let e = lookup_user("no-such-account-t3361").unwrap_err();
    assert!(e.contains("no-such-account-t3361") && e.contains("does not exist"), "{e}");
    assert!(lookup_user("a\0b").is_err());
}

#[test]
fn a_session_user_that_does_not_exist_refuses_the_start() {
    let _s = serial();
    let e = Estate::create().unwrap();
    let err = match daemon::start(&cfg(&e, Some("no-such-account-t3361")), &e.store_root(), &e.runtime_dir(), &e.home()) {
        Ok(_) => panic!("the start was accepted"),
        Err(err) => err,
    };
    assert!(err.contains("session_user") && err.contains("no-such-account-t3361"), "{err}");
}

#[test]
fn live_the_session_user_reaches_send_and_status_and_never_admin() {
    if !is_root() {
        println!("NOT RUN live_the_session_user_reaches_send_and_status_and_never_admin: needs root to connect as another account");
        return;
    }
    let _s = serial();
    let e = Estate::create().unwrap();
    let (uid, gid) = lookup_user(OTHER).unwrap();
    let running = daemon::start(&cfg(&e, Some(OTHER)), &e.store_root(), &e.runtime_dir(), &e.home()).unwrap();
    let dir = e.runtime_dir().join("sidecar");
    open_path_to(&dir);
    // the directory: the owner's, opened to the session user's group for search and list, never for write
    let md = fs::metadata(&dir).unwrap();
    assert_eq!((md.uid(), md.gid(), md.permissions().mode() & 0o7777), (0, gid, 0o750));
    // the two handed sockets belong to the session user; the admin socket stays the owner's; all 0600
    for (scope, owner) in [(Scope::Send, uid), (Scope::Status, uid), (Scope::Admin, 0)] {
        let m = fs::metadata(api::socket_path(&e.runtime_dir(), AGENT, scope)).unwrap();
        assert_eq!((m.uid(), m.permissions().mode() & 0o777), (owner, 0o600), "{}", scope.name());
    }
    // as the session user: status answers, a send is taken
    let st = call_as(uid, gid, &api::socket_path(&e.runtime_dir(), AGENT, Scope::Status), &json!({"op": "status"})).unwrap();
    assert_eq!(st["agent"], AGENT, "{st}");
    let sent = call_as(uid, gid, &api::socket_path(&e.runtime_dir(), AGENT, Scope::Send), &json!({"op": "send", "to": AGENT, "body": "x"})).unwrap();
    assert_ne!(sent["code"], "peer-refused", "{sent}");
    // as the session user: the admin socket cannot be used
    let adm = call_as(uid, gid, &api::socket_path(&e.runtime_dir(), AGENT, Scope::Admin), &json!({"op": "held"}));
    match adm {
        Err(e) => assert!(e.contains("Permission denied"), "{e}"),
        Ok(v) => assert_eq!(v["code"], "peer-refused", "{v}"),
    }
    // the owner still uses all three
    let own = call_as(0, 0, &api::socket_path(&e.runtime_dir(), AGENT, Scope::Admin), &json!({"op": "held"})).unwrap();
    assert_ne!(own["code"], "peer-refused", "{own}");
    let own = call_as(0, 0, &api::socket_path(&e.runtime_dir(), AGENT, Scope::Status), &json!({"op": "status"})).unwrap();
    assert_eq!(own["agent"], AGENT);
    drop(running);
}

#[test]
fn live_control_without_a_session_user_another_account_reaches_nothing() {
    if !is_root() {
        println!("NOT RUN live_control_without_a_session_user_another_account_reaches_nothing: needs root to connect as another account");
        return;
    }
    let _s = serial();
    let e = Estate::create().unwrap();
    let (uid, gid) = lookup_user(OTHER).unwrap();
    let running = daemon::start(&cfg(&e, None), &e.store_root(), &e.runtime_dir(), &e.home()).unwrap();
    let dir = e.runtime_dir().join("sidecar");
    open_path_to(&dir);
    let md = fs::metadata(&dir).unwrap();
    assert_eq!((md.uid(), md.permissions().mode() & 0o7777), (0, 0o700));
    for scope in Scope::ALL {
        let p = api::socket_path(&e.runtime_dir(), AGENT, scope);
        assert_eq!(fs::metadata(&p).unwrap().uid(), 0, "{}", scope.name());
        let r = call_as(uid, gid, &p, &json!({"op": "status"}));
        assert!(r.is_err(), "another account reached the {} socket: {r:?}", scope.name());
    }
    // even with the directory and the socket file opened by hand, the uid check refuses
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    let p = api::socket_path(&e.runtime_dir(), AGENT, Scope::Status);
    fs::set_permissions(&p, fs::Permissions::from_mode(0o666)).unwrap();
    let v = call_as(uid, gid, &p, &json!({"op": "status"})).unwrap();
    assert_eq!(v["code"], "peer-refused", "{v}");
    drop(running);
}

#[test]
fn live_a_socket_directory_shared_with_another_sidecar_is_refused_not_opened() {
    if !is_root() {
        println!("NOT RUN live_a_socket_directory_shared_with_another_sidecar_is_refused_not_opened: needs root (another account's group)");
        return;
    }
    let _s = serial();
    let e = Estate::create().unwrap();
    // a sidecar without a session user runs here first
    let first = daemon::start(&cfg(&e, None), &e.store_root(), &e.runtime_dir(), &e.home()).unwrap();
    let dir = e.runtime_dir().join("sidecar");
    // a second sidecar WITH a session user is pointed at the same directory
    let mut c = cfg(&e, Some(OTHER));
    c.agent = "fx-su2".into();
    c.instance = "fx-su2.w1-test".into();
    c.key_file = e.root().join("keys").join("su2.key");
    c.queue_path = e.root().join("outbox2.sqlite");
    let err = match daemon::start(&c, &e.store_root(), &e.runtime_dir(), &e.home()) {
        Ok(_) => panic!("a shared socket directory was opened"),
        Err(err) => err,
    };
    assert!(err.contains("socket directory of its own") && err.contains("fx-su.send.sock"), "{err}");
    let md = fs::metadata(&dir).unwrap();
    assert_eq!((md.gid(), md.permissions().mode() & 0o7777), (0, 0o700), "the shared directory was changed");
    drop(first);
}
