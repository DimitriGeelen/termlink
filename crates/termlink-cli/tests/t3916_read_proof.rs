//! T-3916: a reader that shells out to the `termlink` CLI can be a PROVEN inbox consumer.
//!
//! A real hub binary in a throwaway runtime dir. The CLI reads / claims with
//! `--read-proof-agent` + `--read-proof-instance`; the hub's own `inbox.consumers` answer is
//! the evidence (never the CLI's exit code): `proven` with a key card for the signing key,
//! `claimed` ("no key card") without one, and a refusal when the card holds another key.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use assert_cmd::cargo;
use serde_json::{Value, json};
use termlink_session::agent_identity::Identity;
use termlink_test_utils::{ProcessGuard, TestDir};

fn cmd(dir: &TestDir, key: Option<&Path>, args: &[&str]) -> Command {
    let mut c = termlink_test_utils::termlink_cmd(cargo::cargo_bin!("termlink"), &dir.path);
    c.env("HOME", &dir.path).env("TERMLINK_IDENTITY_DIR", dir.path.join("id")).args(args).stdin(Stdio::null());
    if let Some(k) = key {
        c.env("TERMLINK_IDENTITY_FILE", k);
    }
    c
}

fn rpc(sock: &Path, method: &str, params: Value) -> Value {
    let mut s = UnixStream::connect(sock).expect("connect hub");
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let req = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    s.write_all(format!("{req}\n").as_bytes()).unwrap();
    let mut line = String::new();
    BufReader::new(s).read_line(&mut line).unwrap();
    serde_json::from_str(&line).expect("json reply")
}

fn start(dir: &TestDir, tag: &str) -> ProcessGuard {
    let log = |n: &str| std::fs::OpenOptions::new().create(true).append(true).open(dir.path.join(n)).unwrap();
    let child = cmd(dir, None, &["hub", "start"]).stdout(log("hub.out.log")).stderr(log("hub.err.log")).spawn().expect("spawn hub");
    let g = ProcessGuard::new(child, tag);
    let deadline = Instant::now() + Duration::from_secs(20);
    while UnixStream::connect(dir.path.join("hub.sock")).is_err() {
        assert!(Instant::now() < deadline, "{tag}: hub never accepted");
        std::thread::sleep(Duration::from_millis(50));
    }
    g
}

/// A key file the CLI will sign with, and the identity it holds.
fn key_file(dir: &TestDir, name: &str) -> (PathBuf, Identity) {
    let p = dir.path.join(format!("{name}.key"));
    let id = Identity::load_or_create_from_file(&p).expect("write key file");
    (p, id)
}

fn put_card(dir: &TestDir, agent: &str, key: &Identity) {
    let k = format!("ed25519-pub:{}", key.public_key_hex());
    let o = cmd(dir, None, &["hub", "key-card", "put", "--agent", agent, "--project", "proj-p", "--signing-key", &k, "--json"])
        .output()
        .unwrap();
    assert!(o.status.success(), "key-card put {agent}: {}", String::from_utf8_lossy(&o.stderr));
}

fn consumers(sock: &Path, topic: &str) -> Vec<Value> {
    let r = rpc(sock, "inbox.consumers", json!({"topic": topic}));
    r["result"]["consumers"].as_array().cloned().unwrap_or_else(|| panic!("inbox.consumers: {r}"))
}

fn find<'a>(list: &'a [Value], agent: &str, instance: &str) -> Option<&'a Value> {
    list.iter().find(|c| c["agent"] == agent && c["instance"] == instance)
}

fn err(o: &std::process::Output) -> String {
    String::from_utf8_lossy(&o.stderr).to_string()
}

#[test]
fn cli_reads_and_claims_are_proven_with_a_card_and_claimed_without() {
    let dir = TestDir::new("t3916-proof");
    let _g = start(&dir, "t3916-proof-hub");
    let sock = dir.path.join("hub.sock");
    let topic = "inbox:0000000000000000/fx-a";
    let created = rpc(&sock, "channel.create", json!({"name": topic}));
    assert!(created.get("result").is_some(), "{created}");
    let (carded_key, carded) = key_file(&dir, "carded");
    let (plain_key, _plain) = key_file(&dir, "plain");
    put_card(&dir, "fx-a", &carded);

    // --- subscribe, key on fx-a's card: proven
    let o = cmd(&dir, Some(&carded_key), &["channel", "subscribe", topic, "--read-proof-agent", "fx-a", "--read-proof-instance", "sub-1", "--json"])
        .output()
        .unwrap();
    assert!(o.status.success(), "carded subscribe: {}", err(&o));
    let list = consumers(&sock, topic);
    let c = find(&list, "fx-a", "sub-1").unwrap_or_else(|| panic!("fx-a/sub-1 not listed: {list:?}"));
    assert_eq!(c["strength"], "proven", "{c}");

    // --- subscribe, agent with no card: listed, but only claimed, and the reason says why
    let o = cmd(&dir, Some(&plain_key), &["channel", "subscribe", topic, "--read-proof-agent", "fx-nocard", "--read-proof-instance", "sub-2", "--json"])
        .output()
        .unwrap();
    assert!(o.status.success(), "uncarded subscribe: {}", err(&o));
    let list = consumers(&sock, topic);
    let c = find(&list, "fx-nocard", "sub-2").unwrap_or_else(|| panic!("fx-nocard/sub-2 not listed: {list:?}"));
    assert_eq!(c["strength"], "claimed", "{c}");
    assert!(c.to_string().contains("no key card"), "the reason is named: {c}");

    // --- subscribe as fx-a with a key that is NOT on fx-a's card: refused, shown, exit non-zero,
    //     and nothing is recorded for that instance (not downgraded to an unnamed read)
    let o = cmd(&dir, Some(&plain_key), &["channel", "subscribe", topic, "--read-proof-agent", "fx-a", "--read-proof-instance", "sub-forged", "--json"])
        .output()
        .unwrap();
    assert!(!o.status.success(), "a read signed by the wrong key must fail");
    assert!(err(&o).contains("card"), "the hub's reason is shown: {}", err(&o));
    assert!(find(&consumers(&sock, topic), "fx-a", "sub-forged").is_none());

    // --- the same refusal ends --follow instead of retrying forever
    let started = Instant::now();
    let o = cmd(&dir, Some(&plain_key), &["channel", "subscribe", topic, "--follow", "--read-proof-agent", "fx-a", "--read-proof-instance", "sub-follow"])
        .output()
        .unwrap();
    assert!(!o.status.success(), "--follow must end on a refused proof");
    assert!(started.elapsed() < Duration::from_secs(20), "it ended at once, not after retries");
    assert!(err(&o).contains("not retried"), "{}", err(&o));

    // --- claim, key on the card: proven. One post so offset 0 exists.
    let posted = cmd(&dir, Some(&carded_key), &["channel", "post", topic, "--payload", "hello", "--json"]).output().unwrap();
    assert!(posted.status.success(), "post: {}", err(&posted));
    let posted = cmd(&dir, Some(&carded_key), &["channel", "post", topic, "--payload", "again", "--json"]).output().unwrap();
    assert!(posted.status.success(), "post 2: {}", err(&posted));
    let o = cmd(
        &dir,
        Some(&carded_key),
        &["channel", "claim", topic, "0", "--claimer", "w1", "--read-proof-agent", "fx-a", "--read-proof-instance", "claim-1", "--json"],
    )
    .output()
    .unwrap();
    assert!(o.status.success(), "carded claim: {}", err(&o));
    let list = consumers(&sock, topic);
    let c = find(&list, "fx-a", "claim-1").unwrap_or_else(|| panic!("fx-a/claim-1 not listed: {list:?}"));
    assert_eq!(c["strength"], "proven", "{c}");
    assert!(c["actions"].to_string().contains("claim"), "recorded as a claim: {c}");

    // --- claim by an agent with no card: recorded, but only claimed
    let o = cmd(
        &dir,
        Some(&plain_key),
        &["channel", "claim", topic, "1", "--claimer", "w3", "--read-proof-agent", "fx-nocard", "--read-proof-instance", "claim-2", "--json"],
    )
    .output()
    .unwrap();
    assert!(o.status.success(), "uncarded claim: {}", err(&o));
    let list = consumers(&sock, topic);
    let c = find(&list, "fx-nocard", "claim-2").unwrap_or_else(|| panic!("fx-nocard/claim-2 not listed: {list:?}"));
    assert_eq!(c["strength"], "claimed", "{c}");
    assert!(c.to_string().contains("no key card"), "{c}");

    // --- claim with the wrong key for fx-a: refused, and the offset is NOT claimed by it
    let o = cmd(
        &dir,
        Some(&plain_key),
        &["channel", "claim", topic, "0", "--claimer", "w2", "--read-proof-agent", "fx-a", "--read-proof-instance", "claim-forged", "--json"],
    )
    .output()
    .unwrap();
    assert!(!o.status.success(), "a claim signed by the wrong key must fail");
    assert!(find(&consumers(&sock, topic), "fx-a", "claim-forged").is_none());
}

#[test]
fn the_flags_are_refused_where_they_would_mean_nothing() {
    let dir = TestDir::new("t3916-refuse");
    let _g = start(&dir, "t3916-refuse-hub");
    let sock = dir.path.join("hub.sock");
    let (key, _id) = key_file(&dir, "k");
    assert!(rpc(&sock, "channel.create", json!({"name": "plain-topic"})).get("result").is_some());
    assert!(rpc(&sock, "channel.create", json!({"name": "inbox:0000000000000000/fx-a"})).get("result").is_some());

    // not an inbox: refused for subscribe and claim
    for args in [
        vec!["channel", "subscribe", "plain-topic", "--read-proof-agent", "fx-a", "--read-proof-instance", "i"],
        vec!["channel", "claim", "plain-topic", "0", "--claimer", "w", "--read-proof-agent", "fx-a", "--read-proof-instance", "i"],
    ] {
        let o = cmd(&dir, Some(&key), &args).output().unwrap();
        assert!(!o.status.success(), "{args:?}");
        assert!(err(&o).contains("inbox: topic"), "{args:?}: {}", err(&o));
    }
    // one flag without the other, and the modes that read by another path
    for extra in [vec!["--read-proof-agent", "fx-a"], vec!["--read-proof-instance", "i"]] {
        let mut a = vec!["channel", "subscribe", "inbox:0000000000000000/fx-a"];
        a.extend(extra);
        assert!(!cmd(&dir, Some(&key), &a).output().unwrap().status.success(), "{a:?}");
    }
    for mode in [vec!["--push"], vec!["--show-parent"], vec!["--from-latest", "--once"]] {
        let mut a = vec!["channel", "subscribe", "inbox:0000000000000000/fx-a", "--read-proof-agent", "fx-a", "--read-proof-instance", "i"];
        a.extend(mode);
        assert!(!cmd(&dir, Some(&key), &a).output().unwrap().status.success(), "{a:?}");
    }
    // no key at the named path: an error, and no key file is minted for the proof
    let missing = dir.path.join("absent.key");
    let o = cmd(&dir, Some(&missing), &["channel", "subscribe", "inbox:0000000000000000/fx-a", "--read-proof-agent", "fx-a", "--read-proof-instance", "i"])
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(err(&o).contains("no identity key"), "{}", err(&o));
    assert!(!missing.exists(), "a proof never mints a key");
    // nothing above was recorded as a reader of the inbox
    let r = rpc(&sock, "inbox.consumers", json!({"topic": "inbox:0000000000000000/fx-a"}));
    assert_eq!(r["result"]["consumers"].as_array().map(|a| a.len()), Some(0), "{r}");
}
