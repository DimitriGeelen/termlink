//! The sidecar's local API on per-scope Unix sockets (send, status, admin) and the status view.
//! C-4 local API (architecture note section 3) and the C-10 status view.
//!
//! One unix stream socket per scope under `<runtime>/sidecar/` (dir 0700, sockets
//! 0600): `<agent>.send.sock`, `<agent>.status.sock`, `<agent>.admin.sock`. On
//! accept the peer uid is read with `SO_PEERCRED`; any uid other than the owner's
//! is refused (SI-14). Framing is one JSON object per line. An op is served only
//! on the socket of its own scope, so the agent sockets cannot reach `delivery`.
//!
//! B5 serves `status` and the admin `delivery` flag; B6 adds `send` (through
//! `send::Sender`), B9 adds `pull`, `claim` and `handed-over` (through
//! `deliver::Deliverer`); each answers `not-configured` when its path is not
//! attached. B11 adds `reply` (through the send path). Every op answers with
//! what actually happened; none is faked.
//!
//! No verb takes a path: every field is on a per-op allow-list and every name is
//! checked against the store's name charset, so a path or command cannot arrive.

use crate::estate;
use crate::deliver::{Deliverer, Pulled, Verdict};
use crate::send::Sender;
use crate::store::{ChainStatus, Store, TAIL_NOTE};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

/// Longest accepted request line.
pub const MAX_REQUEST: u64 = 64 * 1024;
/// The PH-1 stage vocabulary, in order. `status` uses nothing else for stages.
pub const STAGES: [&str; 5] = ["SENT", "RECEIVED", "STORED", "HANDED_OVER", "REPLIED"];
/// Flag file in the store dir; present means delivery is off (SI-23).
pub use crate::policy::DELIVERY_OFF_FLAG;
/// FX-7 / FC-16: the only stage and label words a sender may see for a message
/// that has no HANDED_OVER. Nothing in it says or implies delivery.
pub const PRE_HANDOVER_VOCAB: [&str; 12] = [
    "SENT",
    "RECEIVED",
    "STORED",
    "WAITING",
    "WAITING FOR RECIPIENT",
    "STUCK",
    "UNKNOWN",
    "REJECTED BY HUB",
    "REPLIED",
    HELD_BY_RECIPIENT,
    REFUSED_BY_RECIPIENTS_OPERATOR,
    HELD_FOR_OPERATOR,
];
/// Sender-side label: the recipient holds the message for its operator (OQ-2 E).
pub const HELD_BY_RECIPIENT: &str = "HELD BY RECIPIENT (awaiting their operator)";
/// Sender-side label: the recipient's operator refused this sender.
pub const REFUSED_BY_RECIPIENTS_OPERATOR: &str = "REFUSED BY RECIPIENT'S OPERATOR";
/// Receiver-side label: a message from outside the allow-list, awaiting `allow`/`deny`.
pub const HELD_FOR_OPERATOR: &str = "HELD FOR OPERATOR";
/// Conversation that holds the delivery switch's log lines (SI-23).
pub const ADMIN_CONV: &str = "_admin";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Scope {
    Send,
    Status,
    Admin,
}

impl Scope {
    pub const ALL: [Scope; 3] = [Scope::Send, Scope::Status, Scope::Admin];
    pub fn name(self) -> &'static str {
        match self {
            Scope::Send => "send",
            Scope::Status => "status",
            Scope::Admin => "admin",
        }
    }
}

/// Scope an op belongs to, and the fields it may carry.
fn op_spec(op: &str) -> Option<(Scope, &'static [&'static str])> {
    Some(match op {
        "send" => (Scope::Send, &["to", "to_instance", "conv", "body", "priority", "session"]),
        "reply" => (Scope::Send, &["conv", "in_reply_to", "body", "session"]),
        // T-3358 (R-28): the agent's explicit "no action needed" for a message stored here.
        "no-action" => (Scope::Send, &["conv", "msg_id", "why", "session"]),
        // P-2 (CR-6.24): the hooks' `boot_id` and `mono_ns` order the call in the meter.
        "pull" => (Scope::Send, &["session", "hook", "tool_use_id", "boot_id", "mono_ns"]),
        "claim" => (Scope::Send, &["msg_id"]),
        "handed-over" => (Scope::Send, &["msg_id", "nonce", "final"]),
        // T-3848: session-start also carries the harness pid, so S1 can bind.
        "ready" => (Scope::Send, &["session", "hook", "boot_id", "mono_ns", "harness_pid"]),
        // P-26 (AL-39, K-20): the PreToolUse hook reports one vendor-channel use.
        "vendor-use" => (Scope::Send, &["session", "tool", "boot_id", "mono_ns"]),
        "status" => (Scope::Status, &["msg_id", "conv"]),
        // T-3700 (ruling D): read the own inbox from `from` (default: the receive cursor), changing nothing
        "peek" => (Scope::Status, &["from", "limit"]),
        "delivery" => (Scope::Admin, &["state", "why"]),
        "held" => (Scope::Admin, &["body"]),
        "allow" => (Scope::Admin, &["key", "why"]),
        "deny" => (Scope::Admin, &["key", "why"]),
        "drain" => (Scope::Admin, &["why"]),
        "attention" => (Scope::Admin, &["since"]),
        // T-3358 (R-58, K-12): the owed answers, both ways, computed now.
        "owed" => (Scope::Admin, &[]),
        "undrain" => (Scope::Admin, &["why"]),
        "note" => (Scope::Admin, &["kind", "why"]),
        // T-3669 (CR-8.8): the operator settles an UNCERTAIN forward by hand.
        "forward-settle" => (Scope::Admin, &["msg_id", "as", "why"]),
        _ => return None,
    })
}

pub struct ApiConfig {
    pub agent: String,
    pub runtime: PathBuf,
    /// Uid allowed to connect. Defaults to the effective uid of this process.
    pub owner_uid: u32,
    /// T-3361 (operator ruling A, 2026-12-12): the account whose sessions use this sidecar when it is not the
    /// sidecar's own, as `(uid, gid)`. That uid may connect to the send and status sockets, never to the admin
    /// socket; the two socket files are handed to it and the socket directory is opened to its group.
    pub session_user: Option<(u32, u32)>,
    /// Declared hub id (FX-2); `status` names it, or says none is configured.
    pub hub_id: Option<String>,
    /// The send path (B6). Without it `send` is refused as not configured.
    pub sender: Option<Arc<Sender>>,
    /// The deliver path (B9). Without it `pull`, `claim`, `handed-over` are refused as not configured.
    pub deliverer: Option<Arc<Deliverer>>,
    /// The address book (P7): when set, `send` resolves `to` through it,
    /// fills `to_instance`, and refuses anyone outside it.
    pub book: Option<crate::book::Book>,
    /// The pinned main's liveness check (T-3646) and its interval in ms; `status` reads its verdict.
    pub liveness: Option<(Arc<crate::liveness::Shared>, u64)>,
    /// T-3654: the project's main lease as last read from the hub; `status` shows it, `pull` gates on it.
    pub lease: Option<Arc<crate::lease::Shared>>,
    /// K-34 (T-3694): the waiting-mail signal; `status` shows it as `main.mail_waiting`.
    pub mail_waiting: Option<Arc<crate::mail_waiting::Runner>>,
    /// B-27: the activity meter. With it the send socket also takes
    /// `termlink.adapter/2` reports (a line with no `op`), sends and hook calls
    /// feed it, and `status` shows `activity`. Without it nothing changes.
    pub meter: Option<Arc<crate::meter::Meter>>,
    /// P-26 (FCW-146): the hooks' error log, read by `status` for `vendor_log`.
    /// Defaults to `$TERMLINK_SIDECAR_HOOK_ERRORS`, else `hook-errors.log` beside
    /// the sockets (where a hook writes it by default).
    pub hook_errlog: Option<PathBuf>,
    /// B-16 (T-3697): the doorbell; `status` shows it as `doorbell`.
    pub doorbell: Option<Arc<crate::doorbell::Runner>>,
    /// T-3669: forward-once of role mail; `status` shows whether it is on and why mail was not forwarded.
    pub forwarder: Option<Arc<crate::forward::Forwarder>>,
    /// T-3359: the election of the project's main (`None` = this sidecar runs none).
    pub election: Option<Arc<crate::election::Election>>,
}

impl ApiConfig {
    pub fn new(agent: &str, runtime: &Path) -> Self {
        ApiConfig {
            agent: agent.to_string(),
            runtime: runtime.to_path_buf(),
            // SAFETY: geteuid has no preconditions.
            owner_uid: unsafe { libc::geteuid() },
            session_user: None,
            hub_id: None,
            sender: None,
            deliverer: None,
            book: None,
            liveness: None,
            lease: None,
            mail_waiting: None,
            meter: None,
            hook_errlog: crate::hook::errlog_path(Some(&socket_path(runtime, agent, Scope::Send))),
            doorbell: None,
            forwarder: None,
            election: None,
        }
    }
}

struct Shared {
    cfg: ApiConfig,
    store: Arc<Store>,
}

pub struct Api {
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
    paths: BTreeMap<Scope, PathBuf>,
    /// Per-scope accept-loop heartbeat (K-3).
    beats: BTreeMap<Scope, Arc<AtomicU64>>,
}

pub fn socket_path(runtime: &Path, agent: &str, scope: Scope) -> PathBuf {
    runtime.join("sidecar").join(format!("{agent}.{}.sock", scope.name()))
}

fn valid_name(n: &str) -> bool {
    !n.is_empty()
        && n != "."
        && n != ".."
        && n.len() <= 200
        && n.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':'))
}

fn err(code: &str, msg: &str, hint: &str) -> Value {
    json!({"error": msg, "code": code, "hint": hint})
}

/// Peer uid of a connected unix socket: `SO_PEERCRED` on Linux, `LOCAL_PEERCRED` on
/// macOS, through the session crate's one implementation (T-3763: the Linux-only
/// `libc::ucred` here never compiled on macOS, unseen while the macOS job was dead).
/// For a sidecar with a session user: is its socket directory already used by a sidecar that does not hand its
/// sockets to the same group? Returns what was found (the socket's file name). A send socket whose group is the
/// session user's belongs to a sidecar of the same kind; any other send socket does not.
fn foreign_socket_dir_owner(dir: &Path, gid: u32) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    for e in fs::read_dir(dir).ok()?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".send.sock") {
            continue;
        }
        match e.metadata() {
            Ok(m) if m.gid() == gid => {}
            _ => return Some(name),
        }
    }
    None
}

/// Who may use a scope's socket: the owner every scope; the session user (T-3361) the send and status scopes only.
pub fn peer_allowed(scope: Scope, peer: u32, owner_uid: u32, session_user: Option<(u32, u32)>) -> bool {
    peer == owner_uid || (scope != Scope::Admin && session_user.is_some_and(|(uid, _)| uid == peer))
}

/// Resolve an account name to `(uid, gid)` (`getpwnam_r`). `Err` names the account.
pub fn lookup_user(name: &str) -> Result<(u32, u32), String> {
    let c = std::ffi::CString::new(name).map_err(|_| format!("account name {name:?} holds a NUL byte"))?;
    let mut pwd: libc::passwd = unsafe { std::mem::zeroed() };
    let mut buf = vec![0u8; 16 * 1024];
    let mut out: *mut libc::passwd = std::ptr::null_mut();
    // SAFETY: every pointer is valid for the call; `buf` outlives the use of `pwd`.
    let rc = unsafe { libc::getpwnam_r(c.as_ptr(), &mut pwd, buf.as_mut_ptr().cast(), buf.len(), &mut out) };
    if rc != 0 || out.is_null() {
        return Err(format!("account {name:?} does not exist on this host"));
    }
    Ok((pwd.pw_uid, pwd.pw_gid))
}

pub fn peer_uid(s: &UnixStream) -> io::Result<u32> {
    termlink_session::auth::PeerCredentials::from_raw_fd(s.as_raw_fd()).map(|c| c.uid)
}

impl Api {
    /// Bind the three scope sockets and serve them. Refuses to run outside a
    /// marked estate or an operator-marked production root.
    pub fn start(cfg: ApiConfig, store: Arc<Store>) -> io::Result<Api> {
        estate::guard_any(&cfg.runtime, &cfg.runtime, store.dir())
            .map_err(|e| io::Error::new(io::ErrorKind::PermissionDenied, e.to_string()))?;
        if !valid_name(&cfg.agent) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad agent name"));
        }
        let dir = cfg.runtime.join("sidecar");
        fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
        // T-3361: with a session user the directory is opened to that account's group (search and list, no
        // write), so its sessions reach the two sockets handed to them; without one it stays the owner's alone.
        match cfg.session_user {
            Some((_, gid)) => {
                // The directory is opened to the session user's group, so it must hold this account's sidecars
                // only: a directory shared with a sidecar that has no session user (or another one) is refused,
                // never opened (and that sidecar's next start would close it again).
                if let Some(other) = foreign_socket_dir_owner(&dir, gid) {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        format!("session_user needs a socket directory of its own: {} is used by {other}; give this sidecar its own TERMLINK_RUNTIME_DIR", dir.display()),
                    ));
                }
                std::os::unix::fs::chown(&dir, None, Some(gid))?;
                fs::set_permissions(&dir, fs::Permissions::from_mode(0o750))?;
            }
            None => fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?,
        }
        let shared = Arc::new(Shared { cfg, store });
        let stop = Arc::new(AtomicBool::new(false));
        let mut threads = vec![];
        let mut paths = BTreeMap::new();
        let mut beats = BTreeMap::new();
        for scope in Scope::ALL {
            let path = socket_path(&shared.cfg.runtime, &shared.cfg.agent, scope);
            let _ = fs::remove_file(&path);
            let l = UnixListener::bind(&path)?;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
            if scope != Scope::Admin
                && let Some((uid, gid)) = shared.cfg.session_user
            {
                std::os::unix::fs::chown(&path, Some(uid), Some(gid))?;
            }
            l.set_nonblocking(true)?;
            paths.insert(scope, path);
            let (sh, st) = (shared.clone(), stop.clone());
            let beat = Arc::new(AtomicU64::new(crate::store::now_ms()));
            beats.insert(scope, beat.clone());
            threads.push(std::thread::spawn(move || accept_loop(l, scope, sh, st, beat)));
        }
        Ok(Api { stop, threads, paths, beats })
    }

    pub fn path(&self, scope: Scope) -> &Path {
        &self.paths[&scope]
    }

    /// Last beat of each scope's accept loop, as `("api.<scope>", ms)`.
    pub fn beats(&self) -> Vec<(String, u64)> {
        self.beats.iter().map(|(s, b)| (format!("api.{}", s.name()), b.load(Ordering::SeqCst))).collect()
    }

    pub fn shutdown(mut self) {
        self.stop_all();
    }

    fn stop_all(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
        for p in self.paths.values() {
            let _ = fs::remove_file(p);
        }
    }
}

impl Drop for Api {
    fn drop(&mut self) {
        self.stop_all();
    }
}

fn accept_loop(l: UnixListener, scope: Scope, sh: Arc<Shared>, stop: Arc<AtomicBool>, beat: Arc<AtomicU64>) {
    while !stop.load(Ordering::SeqCst) {
        beat.store(crate::store::now_ms(), Ordering::SeqCst);
        match l.accept() {
            Ok((s, _)) => {
                let sh = sh.clone();
                std::thread::spawn(move || {
                    let _ = serve(s, scope, &sh);
                });
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(10)),
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

fn serve(s: UnixStream, scope: Scope, sh: &Shared) -> io::Result<()> {
    s.set_nonblocking(false)?;
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut w = s.try_clone()?;
    match peer_uid(&s) {
        Ok(uid) if peer_allowed(scope, uid, sh.cfg.owner_uid, sh.cfg.session_user) => {}
        Ok(uid) => {
            let e = err(
                "peer-refused",
                &format!("peer uid {uid} is not the owner"),
                "only the owning user may use this socket",
            );
            return writeln!(w, "{e}");
        }
        Err(e) => {
            // Cannot establish who is calling: refuse.
            let v = err("peer-unknown", &format!("cannot read peer credentials: {e}"), "refused");
            return writeln!(w, "{v}");
        }
    }
    let mut r = BufReader::new(s);
    loop {
        let mut line = Vec::new();
        let n = (&mut r).take(MAX_REQUEST + 1).read_until(b'\n', &mut line)?;
        if n == 0 {
            return Ok(());
        }
        let resp = if line.len() as u64 > MAX_REQUEST || line.last() != Some(&b'\n') {
            err("bad-request", "request line too long or unterminated", "one JSON object per line, under 64 KiB")
        } else if let (Scope::Send, Some(m)) = (scope, sh.cfg.meter.as_deref())
            && is_report(&line)
        {
            // B-27 AL-1: an adapter report, parsed strictly by the meter.
            let raw = line.strip_suffix(b"\n").unwrap_or(&line);
            let applied = m.intake(raw);
            let ok = matches!(applied, crate::meter::Intake::Applied);
            let mut v = report_reply(applied);
            // CR-6.4 (T-3694, E-153): the hook claims the lease with the receiver-checked origin.
            if ok && let Some((o, b)) = m.checked_origin_of(raw) {
                v["origin_checked"] = Value::from(o);
                v["basis_checked"] = Value::from(b);
            }
            v
        } else {
            match serde_json::from_slice::<Value>(&line) {
                Ok(v) => handle(&v, scope, sh),
                Err(e) => err("bad-request", &format!("not valid JSON: {e}"), "send one JSON object per line"),
            }
        };
        writeln!(w, "{resp}")?;
        if line.len() as u64 > MAX_REQUEST {
            return Ok(());
        }
    }
}

/// A send-socket line that is not an `op` request is an adapter report (or an
/// unparseable one, which the meter counts).
fn is_report(line: &[u8]) -> bool {
    !matches!(serde_json::from_slice::<Value>(line), Ok(Value::Object(o)) if o.contains_key("op"))
}

fn report_reply(i: crate::meter::Intake) -> Value {
    match i {
        crate::meter::Intake::Applied => json!({"ok": true}),
        crate::meter::Intake::Dropped(why) => json!({"ok": true, "dropped": why}),
        crate::meter::Intake::Ignored(why) => json!({"ok": false, "ignored": why}),
    }
}

fn handle(req: &Value, scope: Scope, sh: &Shared) -> Value {
    // The peer passed the owner check, so its uid is the owner's.
    let who = format!("admin-uid-{}", sh.cfg.owner_uid);
    let ctx = Ctx { sender: sh.cfg.sender.as_deref(), deliverer: sh.cfg.deliverer.as_deref(), who: &who, book: sh.cfg.book.as_ref(), liveness: sh.cfg.liveness.as_ref().map(|(l, e)| (&**l, *e)), lease: sh.cfg.lease.as_deref(), mail_waiting: sh.cfg.mail_waiting.as_deref(), meter: sh.cfg.meter.as_deref(), hook_errlog: sh.cfg.hook_errlog.as_deref(), doorbell: sh.cfg.doorbell.as_deref(), forwarder: sh.cfg.forwarder.as_deref(), election: sh.cfg.election.as_deref() };
    dispatch_inner(req, scope, &sh.store, &sh.cfg.agent, sh.cfg.hub_id.as_deref(), ctx)
}

/// Parse and dispatch one request; independent of any socket.
pub fn dispatch(req: &Value, scope: Scope, store: &Store, agent: &str, hub_id: Option<&str>) -> Value {
    dispatch_with(req, scope, store, agent, hub_id, None)
}

/// [`dispatch`] with the send path attached.
pub fn dispatch_with(
    req: &Value,
    scope: Scope,
    store: &Store,
    agent: &str,
    hub_id: Option<&str>,
    sender: Option<&Sender>,
) -> Value {
    dispatch_inner(req, scope, store, agent, hub_id, Ctx { sender, deliverer: None, who: "admin-direct", book: None, liveness: None, lease: None, mail_waiting: None, meter: None, hook_errlog: None, doorbell: None, forwarder: None, election: None })
}

/// [`dispatch_with`] with the deliver path attached as well.
pub fn dispatch_full(
    req: &Value,
    scope: Scope,
    store: &Store,
    agent: &str,
    hub_id: Option<&str>,
    sender: Option<&Sender>,
    deliverer: Option<&Deliverer>,
) -> Value {
    dispatch_inner(req, scope, store, agent, hub_id, Ctx { sender, deliverer, who: "admin-direct", book: None, liveness: None, lease: None, mail_waiting: None, meter: None, hook_errlog: None, doorbell: None, forwarder: None, election: None })
}

/// [`dispatch_full`] with the main lease view attached (P-5 tests: the non-main pull).
pub fn dispatch_leased(
    req: &Value,
    scope: Scope,
    store: &Store,
    agent: &str,
    sender: Option<&Sender>,
    deliverer: Option<&Deliverer>,
    lease: Option<&crate::lease::Shared>,
) -> Value {
    dispatch_inner(req, scope, store, agent, None, Ctx { sender, deliverer, who: "admin-direct", book: None, liveness: None, lease, mail_waiting: None, meter: None, hook_errlog: None, doorbell: None, forwarder: None, election: None })
}

#[derive(Clone, Copy)]
struct Ctx<'a> {
    sender: Option<&'a Sender>,
    deliverer: Option<&'a Deliverer>,
    who: &'a str,
    book: Option<&'a crate::book::Book>,
    liveness: Option<(&'a crate::liveness::Shared, u64)>,
    lease: Option<&'a crate::lease::Shared>,
    mail_waiting: Option<&'a crate::mail_waiting::Runner>,
    meter: Option<&'a crate::meter::Meter>,
    doorbell: Option<&'a crate::doorbell::Runner>,
    forwarder: Option<&'a crate::forward::Forwarder>,
    election: Option<&'a crate::election::Election>,
    hook_errlog: Option<&'a Path>,
}

fn dispatch_inner(req: &Value, scope: Scope, store: &Store, agent: &str, hub_id: Option<&str>, ctx: Ctx<'_>) -> Value {
    let (sender, who, book) = (ctx.sender, ctx.who, ctx.book);
    let Some(obj) = req.as_object() else {
        return err("bad-request", "request must be a JSON object", "send {\"op\": ...}");
    };
    let Some(op) = obj.get("op").and_then(Value::as_str) else {
        return err("bad-request", "missing op", "send {\"op\": ...}");
    };
    let Some((need, fields)) = op_spec(op) else {
        return err("unknown-op", &format!("unknown op {op:?}"), "ops: send reply pull claim handed-over ready status delivery held allow deny");
    };
    if need != scope {
        return err(
            "wrong-scope",
            &format!("op {op:?} needs the {} socket, this is the {} socket", need.name(), scope.name()),
            "use the socket of the op's scope; the admin socket is not given to the agent",
        );
    }
    for (k, v) in obj {
        if k == "op" {
            continue;
        }
        if !fields.contains(&k.as_str()) {
            return err("unknown-field", &format!("field {k:?} is not accepted by {op}"), "no verb takes a path or a command");
        }
        if let Some(s) = v.as_str()
            && matches!(
                k.as_str(),
                "msg_id" | "conv" | "to" | "to_instance" | "in_reply_to" | "session" | "nonce" | "tool_use_id" | "hook" | "key" | "kind" | "tool"
            )
            && !valid_name(s)
        {
            return err("bad-name", &format!("field {k:?} is not a plain name"), "letters, digits, . _ - : only");
        }
    }
    match op {
        "status" => {
            let started = std::time::Instant::now();
            let mut v = status_at(obj, store, agent, hub_id, sender, crate::store::now_ms(), &crate::deadline::Deadlines::R44E);
            // SI-27 (P9): the running binary against the release checksum record.
            // Added here, on the live socket path, not in the pure view.
            if v.get("ok") == Some(&serde_json::Value::Bool(true)) {
                v["binary"] = crate::tools::binary_check();
                // T-3619 (OD-18 ruling C): who holds main, from the operator-written address book.
                v["main"] = crate::book::main_view(book, agent);
                // T-3646 (ruling B): whether that main is alive and draining, from its hub note.
                v["main"]["liveness"] = crate::liveness::status_view(book, ctx.liveness, crate::store::now_ms());
                // T-3654 (R-67): the lease holder (session, generation, since) next to pin and liveness.
                v["main"]["lease"] = match ctx.lease {
                    Some(l) => l.status_view(crate::store::now_ms()),
                    None => serde_json::json!({"state": "unknown", "why": "this sidecar reads no main lease"}),
                };
                // K-34 (T-3694, E-28): role mail waiting with no reading main; null while none waits.
                v["main"]["mail_waiting"] = match ctx.mail_waiting {
                    Some(m) => m.status_view(),
                    None => serde_json::json!({"state": "unknown", "why": "this sidecar reads no main lease"}),
                };
                // T-3669 (E-34 (f), E-165): whether forwarding is on, and why role mail was left here.
                v["main"]["forward"] = match ctx.forwarder {
                    Some(f) => f.status_view(),
                    None => serde_json::json!({"on": false, "why": "this sidecar runs no forwarder"}),
                };
                // T-3359 (OD-18): whether this sidecar takes part in electing the main, and its last step.
                v["main"]["election"] = match ctx.election {
                    Some(e) => e.status_view(),
                    None => serde_json::json!({"on": false, "why": "this sidecar runs no election (no main_project)"}),
                };
                // B-27 (6.14.5): per-session activity and conversation, fresh or unknown.
                if let Some(m) = ctx.meter {
                    v["activity"] = m.status_view();
                }
                // B-16 (T-3697, OBS-11, OBS-15): the doorbell switch, ring state, watchdog line, H-11.
                if let Some(d) = ctx.doorbell {
                    v["doorbell"] = d.status_view();
                }
                // B-11 (T-3696, AL-25 OBS): the encryption key start-up check, as recorded by this start.
                v["keys"] = serde_json::json!({"encryption": crate::enckey::recorded_status(store.dir())});
                // P-11 (T-3363, AL-19): the project's mail-hub declaration as checked at this start.
                v["mail_hub"] = crate::mailhub::recorded_status(store.dir());
                // P-26 (FCW-146, E-170): whether every vendor-channel use reached the log.
                let vl = vendor_log_view(ctx.hook_errlog, store);
                v["vendor_log"] = vl["state"].clone();
                v["vendor_log_detail"] = vl;
                // T-3708 (P-24 slice a): stamped fields, CLEAR, host strength, skew (additive; design 3.0).
                if crate::fields::enabled() {
                    let ready = ctx.deliverer.and_then(|d| d.ready_since(crate::store::now_ms()));
                    // r3 MAJOR-if (finding 3): CLEAR is over ALL mail, never the rows a --conv/--msg-id request filtered
                    let all_rows = if obj.contains_key("conv") || obj.contains_key("msg_id") {
                        status_at(&serde_json::Map::new(), store, agent, hub_id, sender, crate::store::now_ms(), &crate::deadline::Deadlines::R44E)["rows"].clone()
                    } else {
                        v["rows"].clone()
                    };
                    p24_fields(&mut v, crate::fields::global(), Some(store), ready, &all_rows, crate::store::now_ms());
                    // E-55 / E-134 (design 3.9): one latency line per call, bounded; a failing log is shown
                    v["latency_log"] = json!(latency_log(store.dir(), started.elapsed().as_millis() as u64, &v));
                    // T-3714 step 2: the verdict as data from the running process, one row per period
                    let now = crate::store::now_ms();
                    let recorded = crate::verdict::record(store.dir(), now, &v["clear"]);
                    v["verdict_history"] = crate::verdict::view(store.dir(), now);
                    v["verdict_history"]["record"] = json!(recorded);
                }
            }
            v
        }
        "peek" => peek(obj, sender, store),
        "send" => bound_send(metered_send(send(obj, sender, book, agent), obj, ctx.meter), obj, ctx.deliverer, store),
        "delivery" => delivery(obj, store, who),
        "held" => held(obj, store),
        "allow" => decide(obj, store, agent, sender, who, true),
        "deny" => decide(obj, store, agent, sender, who, false),
        "drain" => drain(obj, store, ctx.deliverer, who),
        "attention" => attention(obj, store),
        "owed" => {
            let mut v = crate::meter::owed_view(store, crate::store::now_ms(), crate::deadline::Deadlines::R44E.answer(false));
            v["ok"] = serde_json::json!(true);
            v
        }
        "note" => note(obj, store),
        "forward-settle" => {
            let text = |k: &str| obj.get(k).and_then(Value::as_str);
            let (Some(msg_id), Some(how), Some(why)) = (text("msg_id"), text("as"), text("why").filter(|w| !w.trim().is_empty())) else {
                return err("bad-request", "forward-settle needs msg_id, as and a why", "{\"op\":\"forward-settle\",\"msg_id\":...,\"as\":\"forwarded|local\",\"why\":...}");
            };
            if !matches!(how, "forwarded" | "local") {
                return err("bad-request", "as must be forwarded or local", "forwarded: it is at the main; local: it is not, deliver it here");
            }
            let Some(f) = ctx.forwarder else {
                return err("not-configured", "this sidecar runs no forwarder", "nothing to settle");
            };
            match f.settle(msg_id, how == "forwarded", who, why) {
                Ok(v) => v,
                Err(e) => err("not-settled", &e, "nothing changed; `status` names the uncertain forwards"),
            }
        }
        "vendor-use" => vendor_use(obj, store, crate::store::now_ms()),
        "undrain" => undrain(obj, store, who),
        "pull" => {
            if let (Some(m), Some(sess)) = (ctx.meter, obj.get("session").and_then(Value::as_str)) {
                m.legacy_hook(sess, "post-tool-use", None, crate::meter::adapter_ord(obj));
            }
            // T-3708 (V-8): a hook call ran while these messages were pending; the first such time counts.
            // r3 MINOR 11: inside the switch, like every other P-24 addition
            if let (true, Some(d)) = (crate::fields::enabled(), ctx.deliverer) {
                crate::fields::record_hook_call(store, &d.pending_ids(), crate::store::now_ms());
            }
            pull(obj, ctx.deliverer, ctx.lease, agent)
        }
        "claim" => claim(obj, ctx.deliverer),
        "handed-over" => handed_over(obj, ctx.deliverer),
        "ready" => {
            if let (Some(m), Some(sess), Some(hook)) =
                (ctx.meter, obj.get("session").and_then(Value::as_str), obj.get("hook").and_then(Value::as_str))
            {
                let tr = (hook == "session-start").then(|| ctx.deliverer.and_then(|d| d.transcript_of(sess))).flatten();
                m.legacy_hook(sess, hook, tr.as_deref(), crate::meter::adapter_ord(obj));
                // T-3848: the harness pid the W1 session-start hook found, so S1 can bind
                if hook == "session-start" {
                    m.legacy_harness(sess, obj.get("harness_pid").and_then(Value::as_u64));
                }
            }
            ready(obj, ctx.deliverer)
        }
        "reply" => bound_send(metered_send(reply(obj, sender), obj, ctx.meter), obj, ctx.deliverer, store),
        "no-action" => no_action(obj, sender),
        _ => err(
            "not-implemented",
            &format!("op {op:?} is not served yet"),
            "arrives with the reply path (B11)",
        ),
    }
}

/// T-3700 (ruling D): a diagnostic look at the own inbox through this sidecar's signed reader.
fn peek(obj: &serde_json::Map<String, Value>, sender: Option<&Sender>, store: &Store) -> Value {
    let Some(sender) = sender else {
        return err("not-configured", "this sidecar has no hub path configured", "start it with a hub address and a hub id");
    };
    let cursor = || -> u64 {
        store.read_state(crate::pull::CURSOR_STATE).ok().flatten().and_then(|s| s.trim().parse().ok()).unwrap_or(0)
    };
    let from = obj.get("from").and_then(Value::as_u64).unwrap_or_else(cursor);
    let limit = obj.get("limit").and_then(Value::as_u64).unwrap_or(20);
    match sender.peek_inbox(from, limit) {
        Ok(mut v) => {
            v["ok"] = Value::Bool(true);
            v
        }
        Err(e) => err("hub", &format!("peek: {e}"), "check `status` (hub, revocation, consumers)"),
    }
}

/// B-27 S3: a message the session's agent sent moves that session's S3. Only a
/// send that succeeded and names its session counts (D-3 in T-3687).
fn metered_send(resp: Value, obj: &serde_json::Map<String, Value>, meter: Option<&crate::meter::Meter>) -> Value {
    if let (Some(m), Some(conv)) = (meter, resp.get("conv").and_then(Value::as_str))
        && resp.get("stage").and_then(Value::as_str) == Some("SENT")
    {
        m.on_sent(obj.get("session").and_then(Value::as_str), conv);
    }
    resp
}

fn no_deliverer() -> Value {
    err("not-configured", "this sidecar has no deliver path configured", "start it with a store, a policy and a send path")
}

fn pull(obj: &serde_json::Map<String, Value>, d: Option<&Deliverer>, lease: Option<&crate::lease::Shared>, agent: &str) -> Value {
    let Some(d) = d else { return no_deliverer() };
    let text = |k: &str| obj.get(k).and_then(Value::as_str);
    let (Some(session), Some(hook)) = (text("session"), text("hook")) else {
        return err("bad-request", "pull needs session and hook", "{\"op\":\"pull\",\"session\":...,\"hook\":\"post-tool-use\"}");
    };
    if !matches!(hook, "post-tool-use" | "stop") {
        return err("bad-request", "hook must be post-tool-use or stop", "the hook that is calling");
    }
    // T-3654 (R-67.a1 (4), minimum): a session that is not main leaves role mail unread for main.
    // P-5 (T-3695, ARC4 7.1.a, CR-4.11): only role mail. Mail of a conversation bound to this
    // exact session is still handed to it; `<store>/withhold-all` restores the all-mail withhold.
    if let Some((l, (line, generation))) = lease.and_then(|l| l.not_main(agent, session, crate::store::now_ms()).map(|n| (l, n))) {
        if !d.withhold_all() {
            match d.pull_bound(session, hook, text("tool_use_id")) {
                Ok(Pulled::Nothing { why: "none-pending" }) => {}
                Ok(Pulled::Nothing { why }) => return json!({"none": true, "why": why}),
                Ok(Pulled::Frame { frame, waiting }) => return framed(frame, waiting),
                Err(e) => return err("deliver", &e, "nothing was handed out; the claims taken stay open and are named in needs-attention"),
            }
        }
        let notice = l.tell_once(session, generation);
        return json!({"none": true, "why": "not-main", "not_main": line, "notice": notice});
    }
    match d.pull(session, hook, text("tool_use_id")) {
        Ok(Pulled::Nothing { why }) => json!({"none": true, "why": why}),
        Ok(Pulled::Frame { frame, waiting }) => framed(frame, waiting),
        Err(e) => err("deliver", &e, "nothing was handed out; the claims taken stay open and are named in needs-attention"),
    }
}

fn framed(frame: crate::frame::Frame, waiting: usize) -> Value {
    json!({
        "frame": frame.text,
        "nonce": frame.nonce,
        "msg_ids": frame.msg_ids,
        "waiting": waiting,
        "stage": "CLAIMED",
    })
}

/// P-5 (T-3695, R-62): a session that sent or replied in a conversation is bound to it
/// (first binding wins), so the conversation's mail reaches that session whether or not it is
/// main. A binding that cannot be written is named in needs-attention, never fails the send.
fn bound_send(resp: Value, obj: &serde_json::Map<String, Value>, d: Option<&Deliverer>, store: &Store) -> Value {
    if let (Some(d), Some(sess), Some(conv)) =
        (d, obj.get("session").and_then(Value::as_str), resp.get("conv").and_then(Value::as_str))
        && resp.get("stage").and_then(Value::as_str) == Some("SENT")
        && let Err(e) = d.bind(conv, sess)
    {
        let _ = store.attention("bind-failed", &format!("{conv}: not bound to {sess}: {e}"));
    }
    resp
}

fn claim(obj: &serde_json::Map<String, Value>, d: Option<&Deliverer>) -> Value {
    let Some(d) = d else { return no_deliverer() };
    let Some(id) = obj.get("msg_id").and_then(Value::as_str) else {
        return err("bad-request", "claim needs msg_id", "{\"op\":\"claim\",\"msg_id\":...}");
    };
    match d.claim_one(id) {
        Ok((attempt, nonce)) => json!({"claimed": true, "attempt": attempt, "nonce": nonce}),
        Err(code) => err(&code, &format!("not claimed: {code}"), "held: another attempt is open; not-deliverable: not stored, refused, withheld or handed over"),
    }
}

fn handed_over(obj: &serde_json::Map<String, Value>, d: Option<&Deliverer>) -> Value {
    let Some(d) = d else { return no_deliverer() };
    let Some(nonce) = obj.get("nonce").and_then(Value::as_str) else {
        return err("bad-request", "handed-over needs nonce", "{\"op\":\"handed-over\",\"nonce\":...}");
    };
    if let Some(id) = obj.get("msg_id").and_then(Value::as_str) {
        match d.attempt(nonce) {
            Some(rec) if rec.items.iter().any(|i| i.msg_id == id) => {}
            Some(_) => return err("bad-request", "that message is not in this attempt", "use the nonce pull returned with it"),
            None => {}
        }
    }
    let final_check = obj.get("final").and_then(Value::as_bool).unwrap_or(false);
    // A caller cannot assert the hand-over: the verdict comes from the transcript only.
    match d.finalize(nonce, final_check) {
        Ok(Verdict::HandedOver) => json!({"stage": "HANDED_OVER"}),
        Ok(Verdict::Absent) => json!({"stage": "STORED", "attempt": "closed: not in the transcript, offered again"}),
        Ok(Verdict::Uncertain(why)) => json!({"stage": "STORED", "attempt": "open", "label": "UNCERTAIN", "why": why}),
        Ok(Verdict::Pending) => json!({"stage": "STORED", "attempt": "open", "label": "PENDING"}),
        Err(e) => err("bad-request", &e, "use the nonce pull returned"),
    }
}

fn ready(obj: &serde_json::Map<String, Value>, d: Option<&Deliverer>) -> Value {
    let Some(d) = d else { return no_deliverer() };
    let text = |k: &str| obj.get(k).and_then(Value::as_str);
    let (Some(session), Some(hook)) = (text("session"), text("hook")) else {
        return err("bad-request", "ready needs session and hook", "{\"op\":\"ready\",\"session\":...,\"hook\":\"session-start\"}");
    };
    if !matches!(hook, "session-start" | "stop" | "session-end") {
        return err("bad-request", "hook must be session-start, stop or session-end", "the hook that is calling");
    }
    // A session that ended is no longer ready (PH-2 row P2): its stored mail
    // reads WAITING FOR RECIPIENT, never an overdue hand-over.
    if hook == "session-end" {
        return match d.mark_unready(session) {
            Ok(()) => json!({"ok": true, "ready": false}),
            Err(e) => err("io", &format!("cannot clear the session: {e}"), "the hook fails open"),
        };
    }
    match d.mark_ready(session, crate::store::now_ms()) {
        Ok(()) => json!({"ok": true, "ready": true}),
        Err(e) => err("io", &format!("cannot record the session: {e}"), "the hook fails open; mail waits for the next tool call"),
    }
}

fn no_action(obj: &serde_json::Map<String, Value>, sender: Option<&Sender>) -> Value {
    let Some(sender) = sender else {
        return err("not-configured", "this sidecar has no send path configured", "start it with a hub address and a hub id");
    };
    let text = |k: &str| obj.get(k).and_then(Value::as_str);
    let (Some(conv), Some(msg_id)) = (text("conv"), text("msg_id")) else {
        return err("bad-request", "no-action needs conv and msg_id", "{\"op\":\"no-action\",\"conv\":...,\"msg_id\":...,\"why\":...}");
    };
    match sender.no_action(conv, msg_id, text("why").unwrap_or("")) {
        Ok(first) => json!({"ok": true, "conv": conv, "msg_id": msg_id, "stage": crate::wire::ACKNOWLEDGED_NO_ACTION, "recorded": if first { "now" } else { "before" }}),
        Err(e) => err(e.code(), &e.to_string(), "nothing was recorded; answer only a message stored here that was not replied to"),
    }
}

fn reply(obj: &serde_json::Map<String, Value>, sender: Option<&Sender>) -> Value {
    let Some(sender) = sender else {
        return err("not-configured", "this sidecar has no send path configured", "start it with a hub address and a hub id");
    };
    let text = |k: &str| obj.get(k).and_then(Value::as_str);
    let (Some(conv), Some(orig), Some(body)) = (text("conv"), text("in_reply_to"), text("body")) else {
        return err("bad-request", "reply needs conv, in_reply_to and body", "{\"op\":\"reply\",\"conv\":...,\"in_reply_to\":...,\"body\":...}");
    };
    match sender.reply(conv, orig, body) {
        // Only the outbox stage is ever claimed here (FX-7).
        Ok(s) => json!({"msg_id": s.msg_id, "conv": s.conv, "seq": s.seq, "ts_ms": s.ts_ms, "stage": "SENT", "in_reply_to": orig}),
        Err(e) => err(e.code(), &e.to_string(), "nothing was queued; reply only to a message stored here"),
    }
}

fn send(obj: &serde_json::Map<String, Value>, sender: Option<&Sender>, book: Option<&crate::book::Book>, me: &str) -> Value {
    let Some(sender) = sender else {
        return err("not-configured", "this sidecar has no send path configured", "start it with a hub address and a hub id");
    };
    let text = |k: &str| obj.get(k).and_then(Value::as_str);
    let (to, to_instance) = match (book, text("to")) {
        (_, None) => return err("bad-request", "send needs to and body", "{\"op\":\"send\",\"to\":...,\"body\":...}"),
        // P7: the address book resolves the recipient (own project only, pinned main, exact instance).
        (Some(b), Some(to)) => match b.resolve(me, to, text("to_instance")) {
            Ok(r) => r,
            Err(r) => return err(r.code, &r.message, "send only to an agent of this project's address book, or to main"),
        },
        (None, Some(to)) => match text("to_instance") {
            Some(i) => (to.to_owned(), i.to_owned()),
            None => return err("bad-request", "send needs to, to_instance and body", "{\"op\":\"send\",\"to\":...,\"to_instance\":...,\"body\":...}"),
        },
    };
    let (to, to_instance) = (to.as_str(), to_instance.as_str());
    let Some(body) = text("body") else {
        return err("bad-request", "send needs a body", "{\"op\":\"send\",...,\"body\":...}");
    };
    let priority = match obj.get("priority") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        Some(_) => return err("bad-request", "priority must be an integer", "-9 to 9"),
    };
    match sender.send(to, to_instance, text("conv"), body, priority.as_deref()) {
        // Only the outbox stage is ever claimed here (FX-7).
        Ok(s) => json!({"msg_id": s.msg_id, "conv": s.conv, "seq": s.seq, "ts_ms": s.ts_ms, "stage": "SENT"}),
        Err(e) => err(
            e.code(),
            &e.to_string(),
            "nothing was queued; fix the cause and send again",
        ),
    }
}

/// Log a switch flip on the chain: who (the admin socket's uid), when (the
/// line's time), why (the reason field) (SI-23).
fn log_switch(store: &Store, event: &str, who: &str, why: &str) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    let digest: String = Sha256::digest(why.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    let id = format!("switch-{}", crate::store::now_ms());
    let reason = if why.is_empty() { "no reason given".to_owned() } else { why.to_owned() };
    store
        .append_event_unless(
            ADMIN_CONV,
            event,
            &id,
            who,
            &digest,
            crate::store::LineExtra { reason: Some(reason), ..Default::default() },
            |_| false,
        )
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// The needs-attention list, by name (PH-2 row P5, R-37). Every entry, numbered
/// from 1 in the order written; `since` skips the first N (what a reader has
/// already shown). Kinds starting with `urgent-` are alarms and are counted apart;
/// everything else only accumulates, with counts per kind.
fn attention(obj: &serde_json::Map<String, Value>, store: &Store) -> Value {
    let since = obj.get("since").and_then(Value::as_u64).unwrap_or(0) as usize;
    let all = store.attention_entries();
    let mut entries = vec![];
    let mut by_kind: BTreeMap<String, u64> = BTreeMap::new();
    let mut urgent = 0u64;
    for (i, line) in all.iter().enumerate() {
        let v: Value = serde_json::from_str(line).unwrap_or_else(|_| json!({"kind": "unreadable", "detail": line}));
        let kind = v["kind"].as_str().unwrap_or("unknown").to_owned();
        let is_urgent = kind.starts_with("urgent-");
        if i >= since {
            *by_kind.entry(kind.clone()).or_insert(0) += 1;
            if is_urgent {
                urgent += 1;
            }
            entries.push(json!({"n": i + 1, "kind": kind, "detail": v["detail"], "ts_ms": v["ts_ms"], "urgent": is_urgent}));
        }
    }
    json!({"ok": true, "total": all.len(), "since": since, "entries": entries, "by_kind": by_kind, "urgent": urgent})
}

/// An operator-side needs-attention entry (PH-2 row P3): the cron backstop
/// records each time it had to act, because a backstop that acts is a fault of
/// the primary supervisor (OQ-f D+ item 6). `urgent-` kinds are the sidecar's own
/// alarms and cannot be written from outside.
fn note(obj: &serde_json::Map<String, Value>, store: &Store) -> Value {
    let kind = obj.get("kind").and_then(Value::as_str).unwrap_or("");
    let why = obj.get("why").and_then(Value::as_str).unwrap_or("").trim();
    if kind.is_empty() || kind.starts_with("urgent-") {
        return err("bad-kind", "a note needs a kind that is not urgent-*", "e.g. --kind supervisor-backstop");
    }
    if why.is_empty() || why.len() > 1000 {
        return err("why-required", "a note needs a reason of at most 1000 bytes", "--why \"...\"");
    }
    match store.attention(kind, why) {
        Ok(()) => json!({"ok": true, "noted": kind}),
        Err(e) => err("store", &e.to_string(), "check the store directory"),
    }
}

/// Event of the admin-chain row one vendor-channel use leaves (P-26, AL-39).
pub const VENDOR_USE_EVENT: &str = "vendor-channel-use";
/// Needs-attention kind for vendor-channel use: routine, one per (session, day).
pub const VENDOR_USE_KIND: &str = "vendor-channel-use";
const DAY_MS: u64 = 86_400_000;
static VENDOR_SEQ: AtomicU64 = AtomicU64::new(0);

/// One vendor-channel use (P-26, AL-39, K-20, E-71): an `_admin` chain row for
/// every report, and a routine needs-attention entry coalesced per (session, UTC
/// day) for each tool. The row comes first and is the invariant (every reported use has a row);
/// when it cannot be written the answer is an error, which the hook appends to its
/// error log, and `status` then shows `vendor_log: degraded` (FCW-146). The tool
/// call itself is never blocked: the hook exits 0 whatever this answers.
pub fn vendor_use(obj: &serde_json::Map<String, Value>, store: &Store, now_ms: u64) -> Value {
    use sha2::{Digest, Sha256};
    let text = |k: &str| obj.get(k).and_then(Value::as_str);
    let (Some(session), Some(tool)) = (text("session"), text("tool")) else {
        return err("bad-request", "vendor-use needs session and tool", "{\"op\":\"vendor-use\",\"session\":...,\"tool\":\"SendMessage\"}");
    };
    let n = VENDOR_SEQ.fetch_add(1, Ordering::Relaxed);
    let id = format!("vendor-{now_ms}-{}-{n}", std::process::id());
    let digest: String = Sha256::digest(format!("{session}|{tool}|{now_ms}").as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    let extra = crate::store::LineExtra { reason: Some(format!("tool={tool} at_ms={now_ms}")), ..Default::default() };
    let seq = match store.append_event_unless(ADMIN_CONV, VENDOR_USE_EVENT, &id, session, &digest, extra, |_| false) {
        Ok(Some(seq)) => seq,
        Ok(None) => return err("vendor-log", "the vendor-channel row was not written", "FCW-146: the use is in the hook error log"),
        Err(e) => return err("vendor-log", &format!("cannot write the vendor-channel row: {e}"), "FCW-146: the use is in the hook error log; status shows vendor_log: degraded"),
    };
    let day = now_ms / DAY_MS;
    // E-71.4: each tool twice in one session gives three entries, so the entry is
    // coalesced per (session, day) for each tool.
    let key = format!("{session}:{day}:{tool}");
    let detail = format!("session {session} used the vendor channel ({tool}) today; every use is a vendor-channel-use row in {ADMIN_CONV}");
    match store.attention_coalesced(VENDOR_USE_KIND, &key, &detail) {
        Ok(entry) => json!({"ok": true, "row": seq, "entry": entry}),
        Err(e) => err("vendor-log", &format!("row {seq} written, the needs-attention entry not: {e}"), "FCW-146: the use is in the hook error log"),
    }
}

/// `vendor_log` for `status` (FCW-146, E-170): `degraded` when the hook error log
/// holds a vendor-channel line newer than the last vendor-channel row (a use that
/// left no row), else `ok`. The error count stays visible either way. An error log
/// that exists but cannot be read is `unknown`, never `ok`.
pub fn vendor_log_view(errlog: Option<&Path>, store: &Store) -> Value {
    let rows: Vec<u64> = store
        .chain_lines(ADMIN_CONV)
        .map(|ls| ls.iter().filter(|l| l.event == VENDOR_USE_EVENT).map(|l| l.ts_ms.unwrap_or(0)).collect())
        .unwrap_or_default();
    let last_row = rows.iter().copied().max();
    let (errors, last_error, readable) = match errlog.map(std::fs::read_to_string) {
        None => (0u64, None, true),
        Some(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => (0, None, true),
        Some(Err(_)) => (0, None, false),
        Some(Ok(s)) => {
            let lines: Vec<&str> = s.lines().filter(|l| l.contains(" hook vendor-channel: ")).collect();
            let last = lines.iter().filter_map(|l| l.split_whitespace().next()?.parse::<u64>().ok()).max();
            (lines.len() as u64, last, true)
        }
    };
    let state = if !readable {
        "unknown"
    } else if errors > 0 && last_error.unwrap_or(u64::MAX) >= last_row.unwrap_or(0) {
        "degraded"
    } else {
        "ok"
    };
    json!({"state": state, "rows": rows.len(), "errors": errors, "last_error_ms": last_error, "last_row_ms": last_row,
           "error_log": errlog.map(|p| p.display().to_string())})
}

/// State file holding the last drain's inventory (PH-2 row P4).
pub const DRAIN_MANIFEST: &str = "drain-manifest";
/// How long a drain waits after setting its flag before it counts, so a receive
/// pass that was mid-message when the flag appeared has finished storing it.
pub const DRAIN_SETTLE: std::time::Duration = std::time::Duration::from_millis(1500);

/// FP 6.2.3.e: refuse new mail (it stays on the hub; senders keep chasing),
/// hand nothing over, and keep every stored message not yet handed over; count
/// what is kept against what is listed. Only a matching count says the old
/// receiver may start. Idempotent: a second drain counts again.
fn drain(obj: &serde_json::Map<String, Value>, store: &Store, d: Option<&Deliverer>, who: &str) -> Value {
    let Some(d) = d else { return no_deliverer() };
    let why = obj.get("why").and_then(Value::as_str).unwrap_or("");
    let flag = store.dir().join(crate::policy::DRAINED_FLAG);
    let set = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&flag)
        .and_then(|mut f| {
            writeln!(f, "{why}")?;
            f.sync_all()
        });
    if let Err(e) = set {
        return err("io", &format!("cannot write the drain flag: {e}"), "nothing changed; the sidecar still receives");
    }
    std::thread::sleep(DRAIN_SETTLE);
    let inv = d.drain_inventory();
    let at = crate::store::now_ms();
    let manifest = json!({"at_ms": at, "why": why, "by": who, "listed": inv.listed, "kept": inv.kept, "unreadable": inv.unreadable});
    if let Err(e) = store.write_state(DRAIN_MANIFEST, &manifest.to_string()) {
        return err("io", &format!("drained, but the manifest could not be written: {e}"), "the sidecar is drained; run drain again");
    }
    let summary = format!("listed={} kept={} unreadable={} {why}", inv.listed, inv.kept.len(), inv.unreadable.len());
    if let Err(e) = log_switch(store, "DRAIN", who, &summary) {
        return err("log", &format!("drained, but the drain could not be logged: {e}"), "the flag is set; check the store");
    }
    let mut v = json!({
        "ok": inv.counts_match(),
        "drained": true,
        "listed": inv.listed,
        "kept": inv.kept.len(),
        "unreadable": inv.unreadable,
        "manifest": format!("state.{DRAIN_MANIFEST}"),
    });
    if !inv.counts_match() {
        let _ = store.attention("drain-count-mismatch", &summary);
        v["code"] = json!("count-mismatch");
        v["error"] = json!(format!("{} listed, {} kept intact: do not start the old receiver", inv.listed, inv.kept.len()));
    }
    v
}

/// Undo a drain: receive and hand over again.
fn undrain(obj: &serde_json::Map<String, Value>, store: &Store, who: &str) -> Value {
    let why = obj.get("why").and_then(Value::as_str).unwrap_or("");
    match fs::remove_file(store.dir().join(crate::policy::DRAINED_FLAG)) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return err("io", &format!("cannot remove the drain flag: {e}"), "the sidecar is still drained"),
    }
    match log_switch(store, "UNDRAIN", who, why) {
        Ok(()) => json!({"ok": true, "drained": false}),
        Err(e) => err("log", &format!("receiving again, but the undrain could not be logged: {e}"), "check the store"),
    }
}

fn delivery(obj: &serde_json::Map<String, Value>, store: &Store, who: &str) -> Value {
    let flag = store.dir().join(DELIVERY_OFF_FLAG);
    let why = obj.get("why").and_then(Value::as_str).unwrap_or("");
    let logged = |state: &str, event: &str| match log_switch(store, event, who, why) {
        Ok(()) => json!({"ok": true, "delivery": state}),
        Err(e) => err(
            "log",
            &format!("delivery is {state} but the switch could not be logged: {e}"),
            "the flag is set; check the store",
        ),
    };
    match obj.get("state").and_then(Value::as_str) {
        Some("off") => {
            let r = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&flag)
                .and_then(|mut f| {
                    writeln!(f, "{why}")?;
                    f.sync_all()
                });
            match r {
                Ok(()) => logged("off", "DELIVERY_OFF"),
                Err(e) => err("io", &format!("cannot write the flag: {e}"), "delivery state is unchanged"),
            }
        }
        Some("on") => match fs::remove_file(&flag) {
            Ok(()) => logged("on", "DELIVERY_ON"),
            Err(e) if e.kind() == io::ErrorKind::NotFound => logged("on", "DELIVERY_ON"),
            Err(e) => err("io", &format!("cannot clear the flag: {e}"), "delivery state is unchanged"),
        },
        // Read-only, logs nothing: the flag file as it is now (PH-2 row P6: the
        // fleet switch reads every flip back through this).
        Some("query") => json!({"ok": true, "delivery": if crate::policy::delivery_enabled(store) { "on" } else { "off" }}),
        _ => err("bad-request", "state must be \"on\", \"off\" or \"query\"", "{\"op\":\"delivery\",\"state\":\"off\"}"),
    }
}

/// Messages held for the operator (OQ-2 E): a HELD line with no ADMITTED and
/// no REFUSED line after it for the same message and sender.
fn held_lines(store: &Store) -> Vec<crate::store::ChainLine> {
    let mut out = vec![];
    for conv in store.conversations() {
        let Ok(lines) = store.chain_lines(&conv) else { continue };
        for h in lines.iter().filter(|l| l.event == crate::pull::HELD) {
            let decided = lines.iter().any(|l| {
                l.msg_id == h.msg_id && l.sender == h.sender && (l.event == crate::pull::ADMITTED || l.event == crate::pull::REFUSED)
            });
            if !decided {
                out.push(h.clone());
            }
        }
    }
    out
}

/// The stored message behind a chain line, from its STORED record.
fn stored_msg(store: &Store, line: &crate::store::ChainLine) -> Option<crate::wire::Msg> {
    let lines = store.chain_lines(&line.conv).ok()?;
    let st = lines.iter().find(|l| l.event == "STORED" && l.msg_id == line.msg_id && l.sender == line.sender)?;
    let (_, payload) = store.read_record(&line.conv, st.seq, &line.msg_id).ok()?;
    crate::wire::parse_payload(&payload).ok()
}

/// `held`: what is waiting for the operator, by name. `body: true` adds each
/// message's text, for the operator only (this is the admin socket).
fn held(obj: &serde_json::Map<String, Value>, store: &Store) -> Value {
    let with_body = obj.get("body").and_then(Value::as_bool).unwrap_or(false);
    let items: Vec<Value> = held_lines(store)
        .iter()
        .map(|l| {
            let m = stored_msg(store, l);
            let mut v = json!({
                "key": l.sender, "conv": l.conv, "msg_id": l.msg_id, "held_at_ms": l.ts_ms,
                "claims_agent": m.as_ref().map(|m| crate::pull::shown(&m.from_agent)),
                "claims_instance": m.as_ref().map(|m| crate::pull::shown(&m.from_instance)),
                "decide": format!("termlink-sidecar admin allow|deny --key {} --why <reason>", l.sender),
            });
            if with_body {
                v["body"] = json!(m.map(|m| m.body));
            }
            v
        })
        .collect();
    json!({"ok": true, "held": items})
}

/// `allow` / `deny` (OQ-2 E): the operator's decision about a key that knocked.
/// Only a key with a held message can be decided: this is an answer to a
/// question this side asked, not a general way to configure the allow-list.
/// `allow` admits the key (its held messages become deliverable at the agent's
/// next tool call); `deny` refuses them. Either way the decision is logged in
/// `_admin` with who, when and why, and the sender gets the notice.
fn decide(obj: &serde_json::Map<String, Value>, store: &Store, agent: &str, sender: Option<&Sender>, who: &str, admit: bool) -> Value {
    use crate::policy::{ADMITTED_KEYS, REFUSED_BY_OPERATOR, REFUSED_KEYS};
    let Some(key) = obj.get("key").and_then(Value::as_str) else {
        return err("bad-request", "missing key", "{\"op\":\"allow\",\"key\":\"<fingerprint>\",\"why\":\"...\"}");
    };
    let why = obj.get("why").and_then(Value::as_str).unwrap_or("");
    let pk = match store.read_state(&format!("{}{key}", crate::pull::HELD_KEY_PREFIX)) {
        Ok(Some(pk)) if crate::wire::parse_public_key(pk.trim()).is_some() => pk.trim().to_owned(),
        Ok(_) => {
            return err(
                "no-knock",
                &format!("no message from key {key} was ever held here"),
                "only a key that knocked can be decided; `held` lists them",
            );
        }
        Err(e) => return err("io", &format!("cannot read the held key: {e}"), "nothing was changed"),
    };
    let read_list = |name: &str| -> Result<Vec<String>, String> {
        Ok(store
            .read_state(name)
            .map_err(|e| e.to_string())?
            .unwrap_or_default()
            .lines()
            .map(|l| l.trim().to_owned())
            .filter(|l| !l.is_empty())
            .collect())
    };
    let (mut admitted, mut refused) = match (read_list(ADMITTED_KEYS), read_list(REFUSED_KEYS)) {
        (Ok(a), Ok(r)) => (a, r),
        (Err(e), _) | (_, Err(e)) => return err("io", &format!("cannot read the operator lists: {e}"), "nothing was changed"),
    };
    if admit {
        refused.retain(|k| k != key);
        if !admitted.contains(&pk) {
            admitted.push(pk.clone());
        }
    } else {
        admitted.retain(|k| *k != pk);
        if !refused.iter().any(|k| k == key) {
            refused.push(key.to_owned());
        }
    }
    let write = |name: &str, v: &[String]| store.write_state(name, &(v.join("\n") + "\n"));
    if let Err(e) = write(REFUSED_KEYS, &refused).and_then(|_| write(ADMITTED_KEYS, &admitted)) {
        return err("io", &format!("cannot write the operator lists: {e}"), "check the store; the decision may be partly applied");
    }
    let event = if admit { "ALLOW" } else { "DENY" };
    if let Err(e) = log_switch(store, event, who, &format!("key {key}: {}", if why.is_empty() { "no reason given" } else { why })) {
        return err("log", &format!("the decision is applied but could not be logged: {e}"), "check the store");
    }
    // The held messages of this key: mark them, and tell the sender.
    let (line_event, notice, reason) = if admit {
        (crate::pull::ADMITTED, crate::pull::ADMITTED, format!("by the operator: {why}"))
    } else {
        (crate::pull::REFUSED, crate::pull::DENIED, REFUSED_BY_OPERATOR.to_owned())
    };
    let mut decided = vec![];
    let mut notice_errors = vec![];
    for h in held_lines(store).into_iter().filter(|l| l.sender == key) {
        let extra = crate::store::LineExtra { reason: Some(reason.clone()), ..Default::default() };
        let (id, from) = (h.msg_id.clone(), h.sender.clone());
        if let Err(e) = store.append_event_unless(&h.conv, line_event, &h.msg_id, &h.sender, &h.digest, extra, move |ls| {
            ls.iter().any(|l| l.msg_id == id && l.sender == from && (l.event == crate::pull::ADMITTED || l.event == crate::pull::REFUSED))
        }) {
            notice_errors.push(format!("{}: {line_event} not recorded: {e}", h.msg_id));
            continue;
        }
        decided.push(h.msg_id.clone());
        match (sender, stored_msg(store, &h)) {
            (Some(s), Some(m)) => {
                if let Err(e) = crate::pull::build_stage(store, s.fingerprint(), agent, &m, notice).and_then(|st| s.post_stage(&m.from_agent, &st).map_err(|e| e.to_string())) {
                    notice_errors.push(format!("{}: {notice} notice not queued: {e}", h.msg_id));
                }
            }
            (None, _) => notice_errors.push(format!("{}: no send path, the sender was not told", h.msg_id)),
            (_, None) => notice_errors.push(format!("{}: stored record unreadable, the sender was not told", h.msg_id)),
        }
    }
    for e in &notice_errors {
        let _ = store.attention("decision-notice", e);
    }
    json!({"ok": true, "key": key, "decision": if admit { "allowed" } else { "denied" }, "messages": decided, "notice_errors": notice_errors})
}

/// The `status` view at a given clock (tests move the clock; the socket uses now).
pub fn status_view(req: &Value, store: &Store, agent: &str, hub_id: Option<&str>, now_ms: u64, dl: &crate::deadline::Deadlines) -> Value {
    match req.as_object() {
        Some(obj) => status_at(obj, store, agent, hub_id, None, now_ms, dl),
        None => err("bad-request", "request must be a JSON object", "send {\"op\": \"status\"}"),
    }
}

fn status_at(
    obj: &serde_json::Map<String, Value>,
    store: &Store,
    agent: &str,
    hub_id: Option<&str>,
    sender: Option<&Sender>,
    now_ms: u64,
    dl: &crate::deadline::Deadlines,
) -> Value {
    let want_msg = obj.get("msg_id").and_then(Value::as_str);
    let want_conv = obj.get("conv").and_then(Value::as_str);
    let convs: Vec<String> = match want_conv {
        Some(c) => vec![c.to_string()],
        None => store.conversations(),
    };
    let mut rows = vec![];
    let mut chains = BTreeMap::new();
    let mut by_msg: BTreeMap<String, usize> = BTreeMap::new();
    for c in &convs {
        match store.chain_lines(c) {
            Ok(lines) => {
                for l in lines {
                    if want_msg.is_some_and(|m| m != l.msg_id) {
                        continue;
                    }
                    if let Some(i) = STAGES.iter().position(|s| *s == l.event) {
                        let e = by_msg.entry(l.msg_id.clone()).or_insert(0);
                        *e = (*e).max(i + 1);
                    }
                    rows.push(json!({"conv": l.conv, "seq": l.seq, "msg_id": l.msg_id, "stage": l.event, "sender": l.sender, "ts_ms": l.ts_ms, "peer_ts_ms": l.peer_ts_ms, "reason": l.reason}));
                }
            }
            Err(e) => {
                chains.insert(c.clone(), json!({"intact": false, "reason": e.to_string()}));
                continue;
            }
        }
        let v = match store.verify_chain(c) {
            Ok(ChainStatus::Intact { len, head }) => json!({"intact": true, "len": len, "head": head}),
            Ok(ChainStatus::Broken { seq, reason }) => json!({"intact": false, "first_break_seq": seq, "reason": reason}),
            Err(e) => json!({"intact": false, "reason": e.to_string()}),
        };
        chains.insert(c.clone(), v);
    }
    // T-3832 (design 3.8.1, E-60): since when this sender's own hub cannot be reached (first failed post after
    // the last success), read once; it names the reason on a WAITING message.
    let hub_unreachable_since: Option<u64> =
        store.read_state(crate::send::HUB_UNREACHABLE_STATE).ok().flatten().and_then(|s| s.trim().parse().ok());
    // T-3834 (RK-1): who each sent message is addressed to, and each agent's current key, read once.
    let sent_to = crate::revocation::sent_to(store);
    let recipient_keys = crate::revocation::recipient_keys(store);
    // T-3832 (design 3.6.3, 3.8.2): the recipients' reachability cards as the liveness monitor last read them.
    let cards = crate::liveness::stored_cards(store);
    let card_expire = crate::liveness::card_expire_ms(store.mode());
    // The strongest stage reached per message; the word "delivered" appears only
    // for a message whose chain holds a HANDED_OVER line.
    let msgs: Vec<Value> = by_msg
        .iter()
        .map(|(m, top)| {
            let reached = STAGES[top - 1];
            let handed = rows.iter().any(|r| r["msg_id"] == *m && r["stage"] == "HANDED_OVER");
            let mut v = json!({"msg_id": m, "stage": reached});
            let has = |ev: &str| rows.iter().any(|r| r["msg_id"] == *m && r["stage"] == ev);
            let first_ts = |ev: &str| {
                rows.iter()
                    .filter(|r| r["msg_id"] == *m && r["stage"] == ev)
                    .filter_map(|r| r["peer_ts_ms"].as_u64().or_else(|| r["ts_ms"].as_u64()))
                    .min()
            };
            // Urgent per the SENT line's recorded priority (R-44.e urgent deadlines).
            let urgent = rows
                .iter()
                .filter(|r| r["msg_id"] == *m && r["stage"] == "SENT")
                .filter_map(|r| r["reason"].as_str()?.strip_prefix("priority=")?.parse::<i64>().ok())
                .any(|p| p >= 5);
            // When the message left: first post, else the SENT line.
            let sent_at = first_ts(crate::send::POSTED).or_else(|| first_ts("SENT"));
            let stuck = |v: &mut Value, step: &str| {
                v["label"] = json!("STUCK");
                v["stuck_step"] = json!(step);
            };
            // Sender-side labels for a message that has not been seen by anyone yet:
            // WAITING when a post attempt found the hub unreachable, until it is posted.
            if *top == 1 {
                if has(crate::send::WAITING) && !has(crate::send::POSTED) {
                    v["label"] = json!("WAITING");
                    // T-3832 (E-60): the reason, when this sender's own hub is the one it cannot reach.
                    if let Some(t) = hub_unreachable_since {
                        v["reason"] = json!(format!("home hub unreachable since {t}"));
                        v["unreachable_since_ms"] = json!(t);
                    }
                }
                if has(crate::send::DEAD_LETTER) {
                    v["label"] = json!("REJECTED BY HUB");
                }
                // Posted, nothing back past the accept deadline. Without a liveness
                // signal (row P3) the recipient may simply not be running: UNKNOWN,
                // never STUCK (R-44.a).
                let posted = first_ts(crate::send::POSTED);
                if posted.is_some_and(|t| crate::fields::age_ms(t, now_ms) > dl.accept(urgent)) {
                    v["label"] = json!("UNKNOWN");
                }
            }
            // The record (BV-7): the five stages in order, each with its time
            // (the reporting side's own time for a stage a peer reported).
            let record: Vec<Value> = STAGES
                .iter()
                .map(|st| {
                    match rows.iter().find(|r| r["msg_id"] == *m && r["stage"] == *st) {
                        Some(r) => json!({
                            "stage": st,
                            "at_ms": r["peer_ts_ms"].as_u64().or_else(|| r["ts_ms"].as_u64()),
                            "by": r["sender"],
                        }),
                        None => json!({"stage": st, "absent": true}),
                    }
                })
                .collect();
            v["record"] = json!(record);
            if handed {
                v["delivered"] = json!(true);
            }
            // Sender side: the recipient stored it, nothing handed it over yet.
            // No hook has fired (the agent is idle or has no hook): waiting; past
            // the deadline: stuck (FC-6, FC-7). Storage is never called delivery.
            let sent_here = rows.iter().any(|r| r["msg_id"] == *m && r["stage"] == "SENT");
            // R-44.e (PH-2 row P2). Received but never stored: the recipient is
            // demonstrably alive, so past the accept deadline it is STUCK.
            if sent_here && reached == "RECEIVED" && sent_at.is_some_and(|t| crate::fields::age_ms(t, now_ms) > dl.accept(urgent)) {
                stuck(&mut v, crate::deadline::STEP_NOT_ACCEPTED);
            }
            // Stored, not handed over: only the recipient knows when its agent became
            // ready, so STUCK only on its overdue notice; otherwise the recipient is
            // busy or away (no false STUCK on a busy agent).
            if sent_here && reached == "STORED" {
                if has(crate::deadline::OVERDUE_HANDOVER) {
                    stuck(&mut v, crate::deadline::STEP_NOT_HANDED_OVER);
                } else {
                    v["label"] = json!("WAITING FOR RECIPIENT");
                }
            }
            // Handed over, not answered: STUCK on the recipient's notice; past the
            // deadline without one, liveness is unknown (row P3).
            if sent_here && reached == "HANDED_OVER" {
                if has(crate::deadline::OVERDUE_ANSWER) {
                    stuck(&mut v, crate::deadline::STEP_NOT_ANSWERED);
                } else if first_ts("HANDED_OVER").is_some_and(|t| crate::fields::age_ms(t, now_ms) > dl.answer(urgent)) {
                    v["label"] = json!("UNKNOWN");
                }
            }
            // T-3832 (design 3.6.3): the recipient's card, when this sidecar has read one. 3.8.2: past the card's
            // expiry (PN-9) the recipient is offline, so an unfinished message waits for it: never STUCK, and
            // not the bare UNKNOWN of "no signal" either. A card older than 2 x PN-9 still reads unknown, never dead.
            if sent_here && let Some(to) = sent_to.get(m.as_str()) && let Some(read) = cards.get(to.as_str()) {
                let view = crate::liveness::card_view(Some(read), now_ms, card_expire);
                let offline = view["age_ms"].as_u64().is_some_and(|a| a > card_expire);
                if offline && matches!(v["label"].as_str(), Some("STUCK" | "UNKNOWN")) {
                    v["label"] = json!("WAITING FOR RECIPIENT");
                    v["reason"] = json!(format!("recipient offline: no reachability card for {} s", view["age_ms"].as_u64().unwrap_or(0) / 1000));
                    if let Some(o) = v.as_object_mut() {
                        o.remove("stuck_step");
                    }
                }
                v["recipient_card"] = view;
            }
            // T-3834 (RK-1): mail to a recipient whose current key is revoked waits (E-39: not dropped) until the
            // operator acts; say so instead of an ordinary wait. A recipient-side answer (below) still wins.
            if sent_here
                && !handed
                && v["label"] != "REJECTED BY HUB"
                && let Some(to) = sent_to.get(m.as_str())
                && crate::revocation::recipient_key_revoked(&recipient_keys, store, to).is_some()
            {
                v["label"] = json!("WAITING FOR RECIPIENT");
                v["reason"] = json!(crate::revocation::RECIPIENT_REVOKED_REASON);
            }
            // OQ-2 E: held for an operator, on either side.
            let ev = |e: &str| rows.iter().any(|r| r["msg_id"] == *m && r["stage"] == e);
            if sent_here {
                if ev(crate::revocation::REVOKED) {
                    // T-3703 (E-39.4): the recipient refused it because this sender's key is revoked
                    v["label"] = json!("refused-revoked");
                } else if ev(crate::pull::DENIED) {
                    v["label"] = json!(REFUSED_BY_RECIPIENTS_OPERATOR);
                } else if ev(crate::pull::HELD) && !ev(crate::pull::ADMITTED) && !handed {
                    v["label"] = json!(HELD_BY_RECIPIENT);
                }
            } else if ev(crate::pull::HELD) && !ev(crate::pull::ADMITTED) && !ev("REFUSED") {
                v["label"] = json!(HELD_FOR_OPERATOR);
            }
            // Stored but withheld (e.g. not-allowed), or refused outright: say why.
            if let Some(r) = rows.iter().find(|r| r["msg_id"] == *m && r["stage"] == "REFUSED") {
                v["refused"] = r["reason"].clone();
            }
            v
        })
        .collect();
    let delivery_on = crate::policy::delivery_enabled(store);
    let flags = strength_flags(hub_id);
    let missing: Vec<&str> = flags.iter().filter(|(_, present, _)| !present).map(|(_, _, why)| *why).collect();
    let strength: BTreeMap<&str, bool> = flags.iter().map(|(n, p, _)| (*n, *p)).collect();
    json!({
        "ok": true,
        "agent": agent,
        "hub_id": hub_id.map(Value::from).unwrap_or_else(|| json!("not configured")),
        "hub": crate::hub_key_pin::hub_status(store, hub_id),
        "hub_signing_key": crate::hub_key_pin::status(store, hub_id),
        // T-3703 (OBS-41, design 5.5): `revocation` and the `refused_revoked` count
        "revocation": crate::revocation::status(store),
        // T-3700 (AL-30, OBS-56): who consumes this inbox; `unknown`, never "one", when unreadable
        "consumers": crate::consumers::status(store, now_ms),
        "stages": STAGES,
        "rows": rows,
        "messages": msgs,
        "chains": chains,
        "delivery": if delivery_on { "on" } else { "off" },
        "mode": store.mode().as_str(),
        "receiving": if crate::policy::receiving_enabled(store) { "on" } else { "drained" },
        "strength": strength,
        "missing_strength": missing,
        "notes": [TAIL_NOTE],
        "outbox": sender.map(|s| json!({"pending": s.outbox_len(), "held": s.held()})),
        // T-3358 (OD-3): the messages this sender still chases, and where each is on its ladder.
        "ladder": sender.map(|s| s.ladder_view()),
        "seq_window": crate::seqwin::status(store),
        // T-3358 (K-12, E-89): the owed answers, both ways, computed now by the one owed rule.
        "owed": crate::meter::owed_view(store, crate::store::now_ms(), crate::deadline::Deadlines::R44E.answer(false)),
        "supervision": crate::beat::view(store.dir(), now_ms),
        "activity_veto": crate::activity::host_availability(),
    })
}

/// T-3708 (P-24 slice a; AL-29, arch 6.7.1; design 3.1-3.5): add `fields` (each stamped, or
/// `unknown (last at T)` past its bound), `clear`, and `strength_host` to a status reply. Additive:
/// no existing key is touched. CLEAR is judged over this agent's own fields; the main's liveness is
/// another agent's state and keeps its own verdict under `main`.
pub(crate) fn p24_fields(
    v: &mut Value,
    reg: &crate::fields::Registry,
    store: Option<&Store>,
    ready_since: Option<u64>,
    all_rows: &Value,
    now_wall: u64,
) {
    use crate::fields::{self as f, BOUND_DAILY_MS, BOUND_HEARTBEAT_MS, BOUND_TICKS_MS};
    let mono = reg.clock().mono_ms();
    let rows = f::rows_of(all_rows);
    // r3 finding 2: pending from the chain rows alone (no deliver-path call, and its side effects, on the status
    // path); refused, denied and held-for-operator mail is not pending, an open hand-over attempt is
    let pending = f::pending(&rows, None);
    let missed = store.map(f::hook_missed).unwrap_or_default();
    let age = |t: u64| reg.age_ms(t, now_wall);
    let strength = crate::host::strength_now();
    let mut m = serde_json::Map::new();
    m.insert("mode".into(), f::computed(&v["mode"], now_wall));
    m.insert("binary".into(), f::computed(&v["binary"], now_wall));
    m.insert("hub".into(), f::render(&v["hub"], reg.last(f::PULL), BOUND_TICKS_MS, mono));
    // r1 MAJOR 4: stamped by the revocation tracker's own evaluation, not by the hub.version check
    m.insert("revocation".into(), f::render(&v["revocation"], reg.last(f::REVOCATION), BOUND_TICKS_MS, mono));
    m.insert("consumers".into(), f::render(&v["consumers"], reg.last(f::CONSUMERS), 2 * crate::consumers::CHECK_EVERY_MS, mono));
    m.insert("supervision".into(), f::render(&v["supervision"], reg.last(f::HEARTBEAT), BOUND_HEARTBEAT_MS, mono));
    // T-3708 D-2 (operator ruling A): no receiver quotas yet (P-17), so nothing can refuse receipts.
    m.insert("quota".into(), f::computed(&json!(f::QUOTA_NOT_BUILT), now_wall));
    m.insert("strength".into(), f::computed(&strength, now_wall));
    let skew = crate::host::skew_view().unwrap_or(Value::Null);
    m.insert("skew".into(), f::render(&skew, reg.last(f::SKEW), BOUND_TICKS_MS, mono));
    let ntp = crate::host::ntp_view().map(Value::from).unwrap_or(Value::Null);
    m.insert("ntp".into(), f::render(&ntp, reg.last(f::NTP), BOUND_DAILY_MS, mono));
    m.insert("last_surface".into(), f::computed(&f::last_surface(&rows, &pending, ready_since, &missed, &age), now_wall));
    // E-127's reader (carried from T-3703 r1 finding 17): the revocation invariants, computed from local state
    if let Some(store) = store {
        let stored: Vec<(String, String, u64)> = all_rows
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| r["stage"] == "STORED")
            .filter_map(|r| Some((r["msg_id"].as_str()?.to_string(), r["sender"].as_str()?.to_string(), r["ts_ms"].as_u64()?)))
            .collect();
        let line = v["revocation"]["revocation"].as_str().unwrap_or("");
        let mut broken = crate::revocation::e127_broken(line, crate::revocation::narrowing(store), &crate::revocation::held_since(store), &stored, now_wall, &age);
        if crate::revocation::held_since_unwritten() {
            broken.push("the held-since record could not be written: a STORED message from a revoked key cannot be checked".into());
        }
        if !broken.is_empty() {
            let day = (now_wall / 86_400_000).to_string();
            let _ = store.attention_coalesced("revocation-invariant", &day, &broken.join("; "));
        }
        m.insert("revocation_invariants".into(), f::computed(&json!({"broken": broken}), now_wall));
    }
    v["clear"] = f::clear(&m, &rows, &pending, &age);
    // r1 MAJOR 8: the hub-derived views of another agent's state, stamped too, but outside CLEAR
    let mut other = serde_json::Map::new();
    if v["main"].get("liveness").is_some() {
        other.insert("main.liveness".into(), f::render(&v["main"]["liveness"], reg.last(f::LIVENESS), BOUND_TICKS_MS, mono));
    }
    if v["main"].get("lease").is_some() {
        other.insert("main.lease".into(), f::render(&v["main"]["lease"], reg.last(f::LEASE), BOUND_TICKS_MS, mono));
    }
    v["fields"] = Value::Object(m);
    v["fields_other_agents"] = Value::Object(other);
    v["strength_host"] = strength;
}

/// The status latency log (E-55, E-134): one JSON line per status call in the store.
pub const LATENCY_LOG: &str = "status-latency.jsonl";
/// Rotate the latency log at this size, keeping one older file (`.1`).
pub const LATENCY_LOG_MAX: u64 = 1 << 20;

/// Append one latency line; returns `ok` or `failing (N appends failed)`. Never blocks status.
pub(crate) fn latency_log(dir: &Path, ms: u64, v: &Value) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static FAILED: AtomicU64 = AtomicU64::new(0);
    // r3 MINOR 14: rotate-and-append is one step, so two calls at the size mark cannot both rotate
    static LOG: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _held = LOG.lock().unwrap_or_else(|p| p.into_inner());
    let path = dir.join(LATENCY_LOG);
    let line = json!({
        "ts_ms": crate::store::now_ms(),
        "ms": ms,
        "clear": v["clear"]["state"],
        "unknown": v["clear"]["unknown"],
        "bad": v["clear"]["bad"],
    });
    let r = (|| -> std::io::Result<()> {
        if std::fs::metadata(&path).map(|m| m.len() >= LATENCY_LOG_MAX).unwrap_or(false) {
            std::fs::rename(&path, dir.join(format!("{LATENCY_LOG}.1")))?;
        }
        use std::io::Write as _;
        use std::os::unix::fs::OpenOptionsExt as _;
        let mut f = std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(&path)?;
        // T-3846: one write of the whole line.
        f.write_all(format!("{line}\n").as_bytes())
    })();
    match r {
        Ok(()) if FAILED.load(Ordering::SeqCst) == 0 => "ok".into(),
        Ok(()) => format!("ok now ({} appends failed earlier)", FAILED.load(Ordering::SeqCst)),
        Err(e) => format!("failing ({} appends failed: {e})", FAILED.fetch_add(1, Ordering::SeqCst) + 1),
    }
}

/// Own strength flags: (name, present, text shown when absent).
fn strength_flags(hub_id: Option<&str>) -> Vec<(&'static str, bool, &'static str)> {
    vec![
        ("per_agent_accounts", false, "no per-agent accounts: agents share the host user"),
        ("operator_key", false, "no operator key: nothing here is signed by the operator"),
        ("owner_check_separates_same_user", false, "the owner check cannot separate processes of the same user"),
        ("chain_tail_anchor", false, TAIL_NOTE),
        ("hub_id_pinned", hub_id.is_some(), "no hub id configured: the hub is not pinned"),
    ]
}
