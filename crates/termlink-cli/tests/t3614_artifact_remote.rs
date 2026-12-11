//! T-3614 (arc-011 P-22, B-13; ARC4 6.4.6, 06a AL-28; operator ruling O-1 A; spec E-49):
//! `termlink artifact put --hub <addr>` stores a file in ANOTHER hub's artifact store only as
//! ciphertext (`--encrypt-to <agent>`); a plaintext cross-hub put is refused with a reason and
//! leaves nothing at the remote store; `artifact get --hub` fetches it and opens it with the receipt.
//!
//! Two throwaway TCP hubs (EP-3): the sender's own hub and the remote one, each in its own temp dir.
//! A canary string is searched for in every file under both hub dirs.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use assert_cmd::cargo;
use termlink_test_utils::{ProcessGuard, TestDir};

const CANARY: &str = "CANARY-t3614-plaintext-must-never-reach-the-remote-store";

fn bin() -> &'static Path {
    cargo::cargo_bin!("termlink")
}

fn cmd(home: &TestDir, args: &[&str]) -> Command {
    let mut c = termlink_test_utils::termlink_cmd(bin(), &home.path);
    c.env("HOME", &home.path).env("TERMLINK_IDENTITY_DIR", home.path.join("id")).args(args).stdin(Stdio::null());
    c
}

fn out(mut c: Command) -> (i32, String, String) {
    let o = c.output().expect("run termlink");
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into(), String::from_utf8_lossy(&o.stderr).into())
}

struct Hub {
    dir: TestDir,
    addr: String,
    _proc: ProcessGuard,
}

fn hub(tag: &str) -> Hub {
    let dir = TestDir::new(&format!("t3614-{tag}"));
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let addr = format!("127.0.0.1:{port}");
    let p = cmd(&dir, &["hub", "start", "--tcp", &addr]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("hub");
    let guard = ProcessGuard::new(p, "t3614-hub");
    let deadline = Instant::now() + Duration::from_secs(20);
    while !dir.path.join("hub.secret").exists() || std::net::TcpStream::connect(&addr).is_err() {
        assert!(Instant::now() < deadline, "hub never came up");
        std::thread::sleep(Duration::from_millis(50));
    }
    Hub { dir, addr, _proc: guard }
}

/// Every regular file under `dir`.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    let Ok(rd) = std::fs::read_dir(dir) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        match e.file_type() {
            Ok(t) if t.is_dir() => out.extend(files(&p)),
            Ok(t) if t.is_file() => out.push(p),
            _ => {}
        }
    }
    out
}

fn holds(dir: &Path, needle: &[u8]) -> bool {
    files(dir).iter().any(|p| std::fs::read(p).map(|b| b.windows(needle.len()).any(|w| w == needle)).unwrap_or(false))
}

/// The wrapped objects (files starting with the TLBLOB header) under `dir`.
fn wrapped_objects(dir: &Path) -> Vec<PathBuf> {
    files(dir).into_iter().filter(|p| std::fs::read(p).map(|b| b.starts_with(b"TLBLOB")).unwrap_or(false)).collect()
}

struct World {
    local: Hub,
    remote: Hub,
    work: TestDir,
    canary: PathBuf,
    secret: String,
    register: PathBuf,
    key_file: PathBuf,
}

/// Two hubs, a canary file, and agent-x's encryption key: private half in a 0600 file, public half in a register entry.
fn world(tag: &str) -> World {
    use std::os::unix::fs::PermissionsExt;
    let local = hub(&format!("{tag}-local"));
    let remote = hub(&format!("{tag}-remote"));
    let work = TestDir::new(&format!("t3614-{tag}-work"));
    let canary = work.path.join("pool-bundle.txt");
    std::fs::write(&canary, format!("line one\n{CANARY}\nline three\n")).unwrap();
    let key_file = work.path.join("x25519.key");
    let key = termlink_sidecar::enckey::load_key(&key_file, false).expect("a test key is minted");
    let register = work.path.join("agent-x.x25519.pub");
    std::fs::write(&register, format!("{}\n", key.public_hex())).unwrap();
    std::fs::set_permissions(&register, std::fs::Permissions::from_mode(0o644)).unwrap();
    let secret = remote.dir.path.join("hub.secret").to_string_lossy().into_owned();
    World { local, remote, work, canary, secret, register, key_file }
}

fn put(w: &World, extra: &[&str]) -> (i32, String, String) {
    let mut args = vec!["artifact", "put", w.canary.to_str().unwrap(), "--hub", &w.remote.addr, "--secret-file", &w.secret];
    args.extend_from_slice(extra);
    out(cmd(&w.local.dir, &args))
}

/// E-49: `--hub` without `--encrypt-to` exits non-zero with the reason and leaves nothing at the remote
/// store; with `--encrypt-to` exactly one wrapped object is there and the canary is in no file of either hub.
#[test]
fn e49_plaintext_cross_hub_put_is_refused_and_the_encrypted_one_leaves_only_ciphertext() {
    let w = world("e49");
    // the hub writes its own files as it runs, so "nothing stored" is judged on the artifact store alone
    let in_store = |d: &Path| files(d).into_iter().filter(|p| p.to_string_lossy().contains("artifact")).count();
    let before = in_store(&w.remote.dir.path);

    let (rc, so, se) = put(&w, &[]);
    assert_ne!(rc, 0, "a plaintext cross-hub put is refused: {so}{se}");
    let said = format!("{so}{se}");
    assert!(said.contains("O-1 A") && said.contains("--encrypt-to <agent>"), "the reason names the rule and the form: {said}");
    assert!(said.contains("nothing was sent"), "{said}");
    assert!(wrapped_objects(&w.remote.dir.path).is_empty() && in_store(&w.remote.dir.path) == before, "nothing at the remote store");
    assert!(!holds(&w.remote.dir.path, CANARY.as_bytes()));
    // the same refusal as JSON, for scripts
    let (rc, so, _) = put(&w, &["--json"]);
    assert_ne!(rc, 0);
    let v: serde_json::Value = serde_json::from_str(so.lines().last().unwrap_or("{}")).unwrap_or_default();
    assert_eq!((v["ok"].as_bool(), v["code"].as_str()), (Some(false), Some("plaintext-cross-hub-refused")), "{so}");

    let receipt = w.work.path.join("receipt.json");
    let (rc, so, se) = put(&w, &["--encrypt-to", "agent-x", "--key-register", w.register.to_str().unwrap(), "--receipt", receipt.to_str().unwrap(), "--json"]);
    assert_eq!(rc, 0, "the encrypted put works: {so}{se}");
    let v: serde_json::Value = serde_json::from_str(so.lines().last().unwrap()).unwrap();
    let sha = v["cipher_sha256"].as_str().unwrap().to_owned();
    assert_eq!(v["encrypt_to"], "agent-x");
    assert_eq!(v["wrapped_key_hex"].as_str().unwrap().len(), 160, "an 80-byte sealed content key");
    let objs = wrapped_objects(&w.remote.dir.path);
    assert_eq!(objs.len(), 1, "one wrapped object at the remote store: {objs:?}");
    assert!(objs[0].to_string_lossy().contains("artifact") && in_store(&w.remote.dir.path) > before, "it is in the artifact store: {objs:?}");
    assert!(!holds(&w.remote.dir.path, CANARY.as_bytes()), "the canary is absent from the remote hub's files");
    assert!(!holds(&w.local.dir.path, CANARY.as_bytes()), "and from the sender's own hub");
    assert!(wrapped_objects(&w.local.dir.path).is_empty(), "nothing was stored at the sender's own hub");
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&std::fs::read(&receipt).unwrap()).unwrap()["cipher_sha256"], sha.as_str());
}

/// The recipient fetches the object from the other hub and opens it with the receipt and its own key;
/// without the receipt it gets ciphertext; a wrong key or a changed receipt opens nothing and writes nothing.
#[test]
fn get_from_the_other_hub_opens_with_the_receipt_and_the_recipients_key_only() {
    let w = world("get");
    let receipt = w.work.path.join("receipt.json");
    let (rc, so, se) = put(&w, &["--encrypt-to", "agent-x", "--key-register", w.register.to_str().unwrap(), "--receipt", receipt.to_str().unwrap(), "--json"]);
    assert_eq!(rc, 0, "{so}{se}");
    let v: serde_json::Value = serde_json::from_str(so.lines().last().unwrap()).unwrap();
    let sha = v["cipher_sha256"].as_str().unwrap().to_owned();
    let get = |extra: &[&str], outp: &Path| {
        let mut args = vec!["artifact", "get", sha.as_str(), "--expected-sha256", sha.as_str(), "--hub", w.remote.addr.as_str(), "--secret-file", w.secret.as_str(), "-o", outp.to_str().unwrap()];
        args.extend_from_slice(extra);
        out(cmd(&w.local.dir, &args))
    };

    let plain = w.work.path.join("opened.txt");
    let (rc, so, se) = get(&["--decrypt-with", receipt.to_str().unwrap(), "--enc-key", w.key_file.to_str().unwrap()], &plain);
    assert_eq!(rc, 0, "{so}{se}");
    assert_eq!(std::fs::read(&plain).unwrap(), std::fs::read(&w.canary).unwrap(), "the recipient reads the file as it was");

    let raw = w.work.path.join("as-stored.bin");
    assert_eq!(get(&[], &raw).0, 0);
    let stored = std::fs::read(&raw).unwrap();
    assert!(stored.starts_with(b"TLBLOB") && !stored.windows(CANARY.len()).any(|x| x == CANARY.as_bytes()), "without the receipt: ciphertext");

    // another agent's key opens nothing and writes nothing
    let other_key = w.work.path.join("other.key");
    termlink_sidecar::enckey::load_key(&other_key, false).unwrap();
    let not_mine = w.work.path.join("not-mine.txt");
    let (rc, so, se) = get(&["--decrypt-with", receipt.to_str().unwrap(), "--enc-key", other_key.to_str().unwrap()], &not_mine);
    assert_ne!(rc, 0, "{so}{se}");
    assert!(!not_mine.exists(), "nothing written with the wrong key");
    // a receipt whose addressee was changed opens nothing (the associated data names the recipient)
    let mut rc_json: serde_json::Value = serde_json::from_slice(&std::fs::read(&receipt).unwrap()).unwrap();
    rc_json["aad"]["to"] = "agent-y".into();
    let forged = w.work.path.join("forged.json");
    std::fs::write(&forged, rc_json.to_string()).unwrap();
    let nope = w.work.path.join("nope.txt");
    assert_ne!(get(&["--decrypt-with", forged.to_str().unwrap(), "--enc-key", w.key_file.to_str().unwrap()], &nope).0, 0);
    assert!(!nope.exists());
    // a receipt that belongs to another object is refused as that, before anything is fetched
    let mut other: serde_json::Value = serde_json::from_slice(&std::fs::read(&receipt).unwrap()).unwrap();
    other["cipher_sha256"] = "0".repeat(64).into();
    let other_path = w.work.path.join("other-receipt.json");
    std::fs::write(&other_path, other.to_string()).unwrap();
    let (rc, so, se) = get(&["--decrypt-with", other_path.to_str().unwrap(), "--enc-key", w.key_file.to_str().unwrap()], &nope);
    assert_ne!(rc, 0);
    assert!(format!("{so}{se}").contains("the receipt is for object"), "{so}{se}");
    assert!(!nope.exists());
    // a private key that does not exist is not minted: nothing fetched, nothing written
    let absent = w.work.path.join("absent.key");
    assert_ne!(get(&["--decrypt-with", receipt.to_str().unwrap(), "--enc-key", absent.to_str().unwrap()], &nope).0, 0);
    assert!(!absent.exists() && !nope.exists());
}

/// FCW-119: an agent without an encryption key in the register is refused, never downgraded; a register
/// entry others can write is refused too. Nothing reaches the remote store in either case.
#[test]
fn an_agent_without_a_usable_key_is_refused_and_nothing_is_stored() {
    use std::os::unix::fs::PermissionsExt;
    let w = world("nokey");
    let missing = w.work.path.join("nobody.x25519.pub");
    // a name that is not a plain agent name is refused as such, while the register entry itself is good
    let (rc, so, se) = put(&w, &["--encrypt-to", "../agent-x", "--key-register", w.register.to_str().unwrap()]);
    assert_ne!(rc, 0);
    assert!(format!("{so}{se}").contains("is not a plain agent name"), "{so}{se}");
    let (rc, so, se) = put(&w, &["--encrypt-to", "nobody", "--key-register", missing.to_str().unwrap()]);
    assert_ne!(rc, 0);
    let said = format!("{so}{se}");
    assert!(said.contains("no encryption key in the register") && said.contains("nothing is sent in plaintext"), "{said}");
    // the default register path is used when none is named, and its absence is the same refusal
    let (rc, so, se) = put(&w, &["--encrypt-to", "agent-with-no-register-entry-t3614"]);
    assert_ne!(rc, 0);
    assert!(format!("{so}{se}").contains("/etc/termlink-sidecar/keys/agent-with-no-register-entry-t3614.x25519.pub"), "{so}{se}");
    std::fs::set_permissions(&w.register, std::fs::Permissions::from_mode(0o666)).unwrap();
    let (rc, so, se) = put(&w, &["--encrypt-to", "agent-x", "--key-register", w.register.to_str().unwrap()]);
    assert_ne!(rc, 0);
    assert!(format!("{so}{se}").contains("group- or world-writable"), "{so}{se}");
    std::fs::write(&w.register, "not a key\n").unwrap();
    std::fs::set_permissions(&w.register, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_ne!(put(&w, &["--encrypt-to", "agent-x", "--key-register", w.register.to_str().unwrap()]).0, 0);
    assert_ne!(put(&w, &["--encrypt-to", "../agent-x", "--key-register", w.register.to_str().unwrap()]).0, 0, "not a plain name");
    assert!(wrapped_objects(&w.remote.dir.path).is_empty() && !holds(&w.remote.dir.path, CANARY.as_bytes()), "nothing reached the remote store");
    // --encrypt-to with --to (a local put) would be silently unencrypted: refused, nothing uploaded anywhere
    let (rc, so, se) = out(cmd(&w.local.dir, &["artifact", "put", w.canary.to_str().unwrap(), "--to", "some-peer", "--encrypt-to", "agent-x"]));
    assert_ne!(rc, 0, "{so}{se}");
    assert!(format!("{so}{se}").contains("nothing is encrypted, so nothing was sent"), "{so}{se}");
    assert!(!holds(&w.local.dir.path, CANARY.as_bytes()) && !holds(&w.remote.dir.path, CANARY.as_bytes()));
}
