//! The sidecar process started by `termlink-sidecar start`, which opens the store, send pump, receive loop, deliverer and API sockets.
//! The sidecar process: `termlink-sidecar start --config <file>` (B10).
//!
//! One process per agent, inside the estate guard (C-1): it opens the store
//! (holding its lock, SI-16), the send pump (C-5), the receive loop (C-6), the
//! deliverer (C-9) and the three API sockets (C-4), then waits for SIGTERM or
//! SIGINT. The config names files, never secrets: the signing key is read from
//! `key_file`, the roster is a list of public keys.

use crate::api::{Api, ApiConfig};
use crate::deliver::Deliverer;
use crate::policy::BuiltIn;
use crate::pull::{ReceiveConfig, Receiver};
use crate::send::{SendConfig, Sender};
use crate::store::Store;
use crate::wire::Roster;
use ed25519_dalek::VerifyingKey;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use termlink_protocol::TransportAddr;
use termlink_session::agent_identity::Identity;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Config {
    pub agent: String,
    pub instance: String,
    pub hub: TransportAddr,
    pub hub_id: String,
    /// This agent's signing key file.
    pub key_file: PathBuf,
    /// Public keys (64 hex) of the senders this agent accepts: the PH-1 roster
    /// and allow-list.
    pub roster: Vec<String>,
    pub queue_path: PathBuf,
    #[serde(default = "default_poll_ms")]
    pub poll_ms: u64,
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
    /// Where the agent's Claude Code writes its transcripts. Set when the agent
    /// runs under another HOME than the sidecar (B14: the agent is `testdev` with
    /// its own login); default `$HOME/.claude/projects` of the sidecar.
    #[serde(default)]
    pub claude_projects: Option<PathBuf>,
    /// The operator's key register entry for this agent: a file holding its
    /// public key (64 hex) (P7-2, PR-1a). Required in production, where a
    /// missing key file or a different key is a refused start.
    #[serde(default)]
    pub key_register: Option<PathBuf>,
    /// The project's address book and pinned main (P7; SI-20, SI-21, R-62).
    /// Required in production.
    #[serde(default)]
    pub book: crate::book::Book,
    /// T-3654: the project whose main lease (`main:<project>` on `hub`) gates this agent's
    /// sessions; default `$TERMLINK_MAIN_PROJECT`. Unset: no gate, status says so.
    #[serde(default)]
    pub main_project: Option<String>,
    /// B-11 (T-3696, AL-25): the root-owned register entry holding this agent's X25519 public key, normally
    /// `/etc/termlink-sidecar/keys/<agent>.x25519.pub`. Set: the private key in the store must match it or the
    /// start is refused (FCW-109, FCW-110). Unset: no encryption key; blobs are refused (rollback state).
    #[serde(default)]
    pub enc_key_register: Option<PathBuf>,
    /// P-11 (T-3363, AL-19, V-7): the project's own file holding its `mail_hub` declaration, normally
    /// `<project dir>/.framework.yaml`. Set: the declaration, the copy below and `hub_id` must agree or the start
    /// is refused (FCW-85, FCW-86). Unset: the declaration is not checked (rollback state).
    #[serde(default)]
    pub project_file: Option<PathBuf>,
    /// The sidecar's copy of the project's `mail_hub` declaration; must equal the project file's at start.
    #[serde(default)]
    pub mail_hub: Option<crate::mailhub::MailHub>,
    /// T-3361 (operator ruling A, 2026-12-12): the account whose sessions use this sidecar, when that is not the
    /// account the sidecar runs as (the canary pair: sidecar as root, sessions as `testdev`). Its sessions may use
    /// the send and status sockets; the admin socket stays the sidecar owner's. Unset: only the owner, as before.
    /// An account that does not exist is a refused start.
    #[serde(default)]
    pub session_user: Option<String>,
}

fn default_poll_ms() -> u64 {
    500
}
fn default_timeout_ms() -> u64 {
    10_000
}

/// A running sidecar; dropping it stops every part.
pub struct Running {
    pub store: Arc<Store>,
    pub sender: Arc<Sender>,
    pub deliverer: Arc<Deliverer>,
    /// T-3669: forward-once of role mail to another agent's main.
    pub forwarder: Arc<crate::forward::Forwarder>,
    _receiver: Arc<Receiver>,
    pub api: Api,
    /// K-34 (T-3694): the waiting-mail signal, ticked with the meter; `None` without a main project.
    pub mail_waiting: Option<Arc<crate::mail_waiting::Runner>>,
    pub lease_view: Arc<crate::lease::Shared>,
    receiver_beat: Box<dyn Fn() -> u64 + Send + Sync>,
    tick_beat: Arc<std::sync::atomic::AtomicU64>,
    sweep_stop: Arc<std::sync::atomic::AtomicBool>,
    sweeper: Option<std::thread::JoinHandle<()>>,
    liveness: Option<std::thread::JoinHandle<()>>,
    lease: Option<std::thread::JoinHandle<()>>,
    elector: Option<std::thread::JoinHandle<()>>,
}

/// How often open attempts are swept, and how old one must be for the final check.
pub const SWEEP_EVERY: Duration = Duration::from_secs(2);
pub const SWEEP_WINDOW_MS: u64 = 60_000;

impl Drop for Running {
    fn drop(&mut self) {
        self.sweep_stop.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(t) = self.sweeper.take() {
            let _ = t.join();
        }
        if let Some(t) = self.liveness.take() {
            let _ = t.join();
        }
        if let Some(t) = self.elector.take() {
            let _ = t.join();
        }
        if let Some(t) = self.lease.take() {
            let _ = t.join();
        }
    }
}

fn roster_of(keys: &[String]) -> Result<Roster, String> {
    let mut r = Roster::new();
    let mut seen = std::collections::HashSet::new();
    for entry in keys {
        // T-3704 (B-6): `agent=<hex>` binds the key to that agent name; bare `<hex>` stays unbound.
        let (name, k) = match entry.split_once('=') {
            Some((n, k)) => {
                if !crate::wire::plain_agent_name(n) {
                    return Err(format!("roster entry names {n:?}, not a plain agent name"));
                }
                (Some(n), k)
            }
            None => (None, entry.as_str()),
        };
        let bytes: Vec<u8> = (0..k.len())
            .step_by(2)
            .map(|i| k.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()))
            .collect::<Option<_>>()
            .ok_or_else(|| format!("roster key is not hex: {k}"))?;
        let arr: [u8; 32] = bytes.try_into().map_err(|_| format!("roster key is not 32 bytes: {k}"))?;
        let pk = VerifyingKey::from_bytes(&arr).map_err(|e| format!("roster key: {e}"))?;
        match name {
            Some(n) if !seen.insert(n.to_string()) => return Err(format!("roster names agent {n:?} twice")),
            Some(n) => r.bind(n, pk),
            None => r.add(pk),
        };
    }
    Ok(r)
}

/// The agent's signing identity (P7-2). In production the key file must exist
/// (a missing file is never silently replaced by a fresh key) and its public key
/// must equal the operator's register entry; in a test estate a register entry,
/// when given, is checked the same way.
fn load_identity(cfg: &Config, production: bool) -> Result<Identity, String> {
    if production && cfg.key_register.is_none() {
        return Err("production needs key_register (the operator's record of this agent's public key)".into());
    }
    let identity = if production {
        if !cfg.key_file.is_file() {
            return Err(format!(
                "key file {} is missing; production never mints a key (re-provision through runme)",
                cfg.key_file.display()
            ));
        }
        Identity::load_or_create_from_file(&cfg.key_file).map_err(|e| format!("key file: {e}"))?
    } else {
        Identity::load_or_create_from_file(&cfg.key_file).map_err(|e| format!("key file: {e}"))?
    };
    if let Some(reg) = &cfg.key_register {
        let want = std::fs::read_to_string(reg).map_err(|e| format!("key register {}: {e}", reg.display()))?;
        let want = want.trim();
        if want != identity.public_key_hex() {
            return Err(format!(
                "key file {} does not match the key register {} (registered {}, file has {}); a key changes only through a runme action that names the change",
                cfg.key_file.display(),
                reg.display(),
                &want.get(..16).unwrap_or(want),
                &identity.public_key_hex()[..16]
            ));
        }
    }
    Ok(identity)
}

/// Start every part. `store_root`, `runtime` and `home` come from the estate.
pub fn start(cfg: &Config, store_root: &Path, runtime: &Path, home: &Path) -> Result<Running, String> {
    let roster = roster_of(&cfg.roster)?;
    let roster_for_liveness = roster.clone();
    let store = Arc::new(Store::open(store_root, &cfg.agent).map_err(|e| e.to_string())?);
    let production = matches!(store.mode(), crate::estate::Mode::Production(_));
    // SI-27: hash the running binary in the background; status says "verifying" until it lands.
    crate::tools::start_binary_hash();
    let identity = load_identity(cfg, production)?;
    // T-4097: a production sidecar signs its hub calls' caller block as its own agent, with the
    // key it just verified against the operator's register (its unit sets no TERMLINK_AGENT_ID).
    if production
        && let Some(again) = termlink_session::agent_identity::load_existing(&cfg.key_file)
        && !termlink_session::caller_sig::install_process_signer(
            again,
            termlink_session::caller_sig::Signer { agent: cfg.agent.clone(), pid: None },
        )
    {
        eprintln!("termlink-sidecar: T-4097: caller signer for {} not installed (already fixed, disabled, or not a plain name)", cfg.agent);
    }
    // B-11 (AL-25): in production the register must be root-owned; a test estate's register is owned by its user.
    // SAFETY: geteuid has no preconditions.
    let reg_owner = if production { 0 } else { unsafe { libc::geteuid() } };
    let enc_key = crate::enckey::startup(store.dir(), cfg.enc_key_register.as_deref(), production, reg_owner)?;
    crate::enckey::record_status(store.dir(), &crate::enckey::status_view(enc_key.as_ref()))
        .map_err(|e| format!("encryption key status: {e}"))?;
    // P-11 (AL-19 step 1): the project's declared mail hub, its copy here and the pinned hub id agree, or no start.
    let declared = crate::mailhub::check_start(cfg.project_file.as_deref(), cfg.mail_hub.as_ref(), &cfg.hub_id, &cfg.hub)?;
    crate::mailhub::record_status(store.dir(), &crate::mailhub::status_view(cfg.project_file.as_deref(), declared.as_ref()))
        .map_err(|e| format!("mail hub status: {e}"))?;
    // AL-19 step 2 at start: the answering hub. Unreachable (FCW-87): start; every pass checks the id before it
    // posts or pulls, so nothing moves until the declared hub answers. Another id (FCW-86): no start.
    if let Some(d) = &declared
        && let Ok(found) = crate::mailhub::answering_hub_id(&cfg.hub, Duration::from_secs(10))
    {
        crate::hub_key_pin::observe_hub_id(&store, &cfg.hub_id, found.as_deref());
        crate::mailhub::refuse_answering(d, found.as_deref())?;
    }
    if production && cfg.book.is_empty() {
        return Err("production needs an address book (book.peers) naming this project's agents".into());
    }
    cfg.book.validate(&cfg.agent).map_err(|e| format!("address book: {e}"))?;
    let timeout = Duration::from_millis(cfg.timeout_ms);
    let poll = Some(Duration::from_millis(cfg.poll_ms));
    let sender = Arc::new(
        Sender::new(
            SendConfig {
                agent: cfg.agent.clone(),
                instance: cfg.instance.clone(),
                identity,
                hub: cfg.hub.clone(),
                declared_hub_id: cfg.hub_id.clone(),
                queue_path: cfg.queue_path.clone(),
                timeout,
                pump_interval: poll,
            },
            store.clone(),
        )
        .map_err(|e| e.to_string())?,
    );
    let receiver = Receiver::new(
        ReceiveConfig {
            agent: cfg.agent.clone(),
            instance: cfg.instance.clone(),
            hub: cfg.hub.clone(),
            declared_hub_id: cfg.hub_id.clone(),
            roster: roster.clone(),
            timeout,
            page: 100,
            poll_interval: poll,
        },
        store.clone(),
        sender.clone(),
        Box::new(BuiltIn::new(roster.clone()).with_operator_lists(store.clone())),
    )
    .map_err(|e| e.to_string())?;
    let projects_root = cfg.claude_projects.clone().unwrap_or_else(|| home.join(".claude").join("projects"));
    // B-27: the activity meter. S1 reads go to the TermLink session bound to a
    // harness session (B-16 binds them; unbound reads unknown).
    // B-16 (T-3697): one SessionRpc shared by the meter's S1 reads and the doorbell's binding.
    let rpc = Arc::new(crate::meter::SessionRpc::new().map_err(|e| format!("session rpc: {e}"))?);
    let s1: Box<dyn crate::meter::S1Source> = Box::new(rpc.clone());
    let meter = Arc::new(
        crate::meter::Meter::new(
            &cfg.agent,
            s1,
            Box::new(crate::meter::StoreLedger { store: store.clone(), deadlines: crate::deadline::Deadlines::R44E }),
        )
        .with_transcript_root(projects_root.clone())
        // CR-6.23 (P-1): READY and last_prompt survive a sidecar restart.
        .with_state(store.clone()),
    );
    let roster_for_forward = roster.clone();
    let deliverer = Arc::new(
        Deliverer::new(&cfg.agent, store.clone(), Box::new(BuiltIn::new(roster).with_operator_lists(store.clone())), Some(sender.clone()))
            .with_projects_root(projects_root)
            .with_meter(meter.clone()),
    );
    // T-3646: the pinned main's liveness check. T-3832 (design 3.6.1): every sidecar posts its own note with
    // its reachability card, main or not, so the monitor runs with or without a pinned main.
    let sweep_stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (every_ms, stale_after_ms) = crate::liveness::test_overrides(store.mode());
    let liveness_shared = crate::liveness::Shared::new();
    let liveness_monitor = Some(crate::liveness::Monitor {
        book: cfg.book.clone(),
        agent: cfg.agent.clone(),
        instance: cfg.instance.clone(),
        hub_id: cfg.hub_id.clone(),
        roster: roster_for_liveness.clone(),
        own_fingerprint: sender.fingerprint().to_owned(),
        store: store.clone(),
        sender: sender.clone(),
        shared: liveness_shared.clone(),
        every_ms,
        stale_after_ms,
    });
    let mut api_cfg = ApiConfig::new(&cfg.agent, runtime);
    api_cfg.liveness = liveness_monitor.is_some().then(|| (liveness_shared.clone(), every_ms));
    api_cfg.hub_id = Some(cfg.hub_id.clone());
    if let Some(u) = &cfg.session_user {
        api_cfg.session_user = Some(crate::api::lookup_user(u).map_err(|e| format!("session_user: {e}"))?);
    }
    api_cfg.sender = Some(sender.clone());
    api_cfg.deliverer = Some(deliverer.clone());
    api_cfg.meter = Some(meter.clone());
    api_cfg.book = (!cfg.book.is_empty()).then(|| cfg.book.clone());
    // T-3654: read-only view of the project's main lease.
    let main_project = cfg
        .main_project
        .clone()
        .or_else(|| std::env::var("TERMLINK_MAIN_PROJECT").ok())
        .filter(|p| !p.trim().is_empty());
    let lease_shared = crate::lease::Shared::new(main_project.clone(), crate::lease::every_ms(store.mode()));
    api_cfg.lease = Some(lease_shared.clone());
    // T-3669 (P-30): the receiver judges an arriving forward against the lease; the forwarder
    // passes role mail on to another agent's main. Forwarding is OFF until `<store>/forward-on` exists.
    receiver.set_lease(lease_shared.clone());
    let forwarder = Arc::new(crate::forward::Forwarder::new(
        &cfg.agent,
        store.clone(),
        sender.clone(),
        lease_shared.clone(),
        Box::new(BuiltIn::new(roster_for_forward).with_operator_lists(store.clone())),
    ));
    deliverer.set_forward_gate(forwarder.gate());
    receiver.set_forward_gate(forwarder.gate());
    api_cfg.forwarder = Some(forwarder.clone());
    // T-3359 (OD-18, R-67.a): the election of the project's main. OFF until `<store>/election-on` exists.
    let election = main_project.as_ref().map(|_| {
        let (_, settle) = crate::election::timings(store.mode());
        let mut e = crate::election::Election::new(&cfg.agent, &crate::election::hostname(), store.clone());
        e.settle_ms = settle;
        Arc::new(e)
    });
    api_cfg.election = election.clone();
    // K-34 (T-3694, AL-13): no out-of-band channel exists yet (GP-11), so `oob: not available`.
    let mail_waiting = main_project
        .as_deref()
        .map(|p| crate::mail_waiting::Runner::new(p, &cfg.instance, &cfg.agent, Box::new(crate::mail_waiting::NoSink)));
    api_cfg.mail_waiting = mail_waiting.clone();
    // B-16 (T-3697): the doorbell and its watchdog, OFF until `<store>/doorbell-on` exists.
    let doorbell = Arc::new(crate::doorbell::Runner::new(&cfg.agent, store.clone(), deliverer.clone(), meter.clone(), rpc.clone(), Some(lease_shared.clone())));
    api_cfg.doorbell = Some(doorbell.clone());
    // T-3708 (V-5): the NTP state, sampled in the background so `status` never runs a command.
    crate::host::start_ntp_sampler();
    let api = Api::start(api_cfg, store.clone()).map_err(|e| format!("api: {e}"))?;
    let liveness = match liveness_monitor {
        None => None,
        Some(m) => {
            let hub = crate::liveness::RpcHub::new(cfg.hub.clone(), timeout).map_err(|e| format!("liveness runtime: {e}"))?;
            Some(m.spawn(hub, sweep_stop.clone()))
        }
    };
    let main_project_for_election = main_project.clone();
    let lease = match main_project {
        None => None,
        Some(_) => Some(
            crate::lease::spawn(crate::lease::client(cfg.hub.clone()), lease_shared.clone(), sweep_stop.clone())
                .map_err(|e| format!("lease runtime: {e}"))?,
        ),
    };
    let elector = match (&main_project_for_election, &election) {
        (Some(project), Some(e)) => {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| format!("election runtime: {e}"))?;
            let client = crate::lease::writer(cfg.hub.clone(), load_identity(cfg, production)?);
            let ops = crate::election::HubOps { client, project: project.clone(), rt };
            let (every, _) = crate::election::timings(store.mode());
            Some(crate::election::spawn(e.clone(), ops, lease_shared.clone(), meter.clone(), every, sweep_stop.clone()))
        }
        _ => None,
    };
    // Decide attempts whose finalizer never ran or died (B13).
    let tick_beat = Arc::new(std::sync::atomic::AtomicU64::new(crate::store::now_ms()));
    let sweeper = {
        let (d, stop, beat) = (deliverer.clone(), sweep_stop.clone(), tick_beat.clone());
        let meter = meter.clone();
        let doorbell = doorbell.clone();
        let (mw, lv, st) = (mail_waiting.clone(), lease_shared.clone(), store.clone());
        let fwd = forwarder.clone();
        // Test estates may freeze the meter (E-19): status must then go stale, not lie.
        let meter_frozen = matches!(store.mode(), crate::estate::Mode::Estate(_))
            && std::env::var("TERMLINK_SIDECAR_TEST_FREEZE").is_ok_and(|v| v.split(',').any(|c| c == "meter"));
        // The same seam freezes the waiting-mail tick, so a test can drive it with its own clock.
        let mw_frozen = matches!(store.mode(), crate::estate::Mode::Estate(_))
            && std::env::var("TERMLINK_SIDECAR_TEST_FREEZE").is_ok_and(|v| v.split(',').any(|c| c == "mail_waiting"));
        // T-3714 step 2: ask our own status once per tick, so CLEAR is recorded as a
        // verdict history even while nobody asks (`verdict::record`). A test estate may
        // freeze it like the meter: the history must then show a gap, not a verdict.
        let self_status = crate::api::socket_path(runtime, &cfg.agent, crate::api::Scope::Status);
        let verdict_frozen = matches!(store.mode(), crate::estate::Mode::Estate(_))
            && std::env::var("TERMLINK_SIDECAR_TEST_FREEZE").is_ok_and(|v| v.split(',').any(|c| c == "verdict"));
        std::thread::spawn(move || {
            let mut waited = Duration::ZERO;
            let mut since_tick = Duration::ZERO;
            let tick = Duration::from_millis(crate::deadline::TICK_MS);
            let deadlines = crate::deadline::Deadlines::R44E;
            while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                beat.store(crate::store::now_ms(), std::sync::atomic::Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(100));
                waited += Duration::from_millis(100);
                since_tick += Duration::from_millis(100);
                if waited >= SWEEP_EVERY {
                    waited = Duration::ZERO;
                    d.sweep(crate::store::now_ms(), SWEEP_WINDOW_MS);
                }
                // T-3669 (CR-8.9): forward at arrival and when the lease read changes who is main,
                // not only at the tick.
                if fwd.due(crate::store::now_ms()) {
                    fwd.tick(crate::store::now_ms());
                }
                // Once per tick (R-17): the receiver's overdue notices (R-44.e).
                if since_tick >= tick {
                    since_tick = Duration::ZERO;
                    d.check_overdue(crate::store::now_ms(), &deadlines);
                    // T-3669 (ARC4 7.2.f): the forward decision, re-evaluated once per tick.
                    fwd.tick(crate::store::now_ms());
                    // B-27 AL-3: the meter, once per tick.
                    if !meter_frozen {
                        meter_and_doorbell_tick(&meter, &doorbell);
                    }
                    // K-34: the waiting-mail signal, once per tick.
                    if let Some(mw) = mw.as_ref().filter(|_| !mw_frozen) {
                        mail_waiting_tick(mw, &d, &lv, &st, crate::store::now_ms());
                    }
                    // T-3714 step 2: the each-tick verdict. A failed call records nothing,
                    // which the history shows as a gap; never a verdict made up here.
                    if !verdict_frozen {
                        let _ = crate::hook::call(&self_status, &serde_json::json!({"op": "status"}), Duration::from_secs(10));
                    }
                }
            }
        })
    };
    let receiver = Arc::new(receiver);
    let receiver_beat: Box<dyn Fn() -> u64 + Send + Sync> = {
        let r = receiver.clone();
        Box::new(move || r.last_beat_ms())
    };
    Ok(Running { store, sender, deliverer, forwarder, _receiver: receiver, api, mail_waiting, lease_view: lease_shared, receiver_beat, tick_beat, sweep_stop, sweeper: Some(sweeper), liveness, lease, elector })
}

/// One meter tick as the daemon runs it (AL-3, AL-5, AL-8). T-3772: session
/// binding runs first and whatever the doorbell switch says, so S1 (and the
/// E-153 origin check) works in a meter-only sidecar; the doorbell tick after
/// the meter's does nothing while its switch is off.
pub fn meter_and_doorbell_tick(meter: &crate::meter::Meter, doorbell: &crate::doorbell::Runner) -> Option<crate::doorbell::TickReport> {
    doorbell.bind();
    meter.tick();
    doorbell.tick()
}

/// K-34 (T-3694): one waiting-mail tick: the deliverer's waiting mail and the fresh lease
/// view in, each raised entry into the store's needs-attention list once per key.
pub fn mail_waiting_tick(
    mw: &crate::mail_waiting::Runner,
    d: &Deliverer,
    lease: &crate::lease::Shared,
    store: &Store,
    now_ms: u64,
) -> crate::mail_waiting::Tick {
    let mail = d.waiting_mail(now_ms);
    let facts = lease.facts(now_ms);
    mw.tick(now_ms, &mail, facts.as_ref(), &mut |a| {
        store.attention_coalesced(crate::mail_waiting::ATTENTION_KIND, &a.key, &a.detail).map_err(|e| e.to_string())
    })
}

impl Running {
    /// Last beat of every component (K-3): send pump, receive loop, tick, API scopes.
    pub fn beats(&self) -> Vec<(String, u64)> {
        let mut v = vec![
            ("send".to_string(), self.sender.last_beat_ms()),
            ("receive".to_string(), (self.receiver_beat)()),
            ("tick".to_string(), self.tick_beat.load(std::sync::atomic::Ordering::SeqCst)),
        ];
        v.extend(self.api.beats());
        v
    }

    /// Write `heartbeat.json` for `now`; returns the components silent past `after`.
    pub fn heartbeat(&self, now: u64, after: u64) -> std::io::Result<Vec<String>> {
        self.heartbeat_with(now, after, None)
    }

    /// As [`Running::heartbeat`], reporting `frozen` (a test estate's fault seam)
    /// as never having beaten.
    pub fn heartbeat_with(&self, now: u64, after: u64, frozen: Option<&str>) -> std::io::Result<Vec<String>> {
        let mut beats = self.beats();
        if let Some(f) = frozen {
            for (n, t) in beats.iter_mut() {
                if n == f {
                    *t = 0;
                }
            }
        }
        // T-3708 (E-59): look at both clocks every tick, so a wall jump is seen even when no deadline runs
        crate::fields::look();
        let r = crate::beat::write(self.store.dir(), now, &beats, after);
        // T-3708 (FCW-120): `supervision` is fresh only while the heartbeat is being written
        if r.is_ok() {
            crate::fields::touch(crate::fields::HEARTBEAT);
        }
        r
    }
}

/// `termlink-sidecar start --config F`: run until SIGTERM or SIGINT.
pub fn main_start(config: &Path) -> i32 {
    // The guard returns the estate root; it has checked that HOME, the runtime
    // dir and the store root all lie inside it. The store itself is the
    // configured store root, not the estate root.
    if let Err(e) = crate::estate::guard_any_from_env() {
        eprintln!("termlink-sidecar: refusing to start: {e}");
        return 2;
    }
    let env_path = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let (Some(store_root), Some(runtime), Some(home)) =
        (env_path(crate::estate::STORE_ENV), env_path("TERMLINK_RUNTIME_DIR"), env_path("HOME"))
    else {
        eprintln!("termlink-sidecar: {}, TERMLINK_RUNTIME_DIR and HOME must be set", crate::estate::STORE_ENV);
        return 2;
    };
    let cfg: Config = match std::fs::read_to_string(config).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string())) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("termlink-sidecar: config {}: {e}", config.display());
            return 2;
        }
    };
    let running = match start(&cfg, &store_root, &runtime, &home) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("termlink-sidecar: cannot start: {e}");
            return 1;
        }
    };
    println!("termlink-sidecar: {} running; send socket {}", cfg.agent, running.api.path(crate::api::Scope::Send).display());
    let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("termlink-sidecar: runtime: {e}");
            return 1;
        }
    };
    // Once per tick: the heartbeat file, and exit when a component went silent
    // (FP-1 failure 4) so the supervisor restarts the whole sidecar (R-8).
    let dead: Option<Vec<String>> = rt.block_on(async {
        use tokio::signal::unix::{SignalKind, signal};
        let (Ok(mut term), Ok(mut int)) = (signal(SignalKind::terminate()), signal(SignalKind::interrupt())) else {
            return None;
        };
        let (every, after, frozen) = crate::beat::test_overrides(running.store.mode());
        let mut tick = tokio::time::interval(Duration::from_millis(every));
        loop {
            tokio::select! {
                _ = term.recv() => return None,
                _ = int.recv() => return None,
                _ = tick.tick() => match running.heartbeat_with(crate::store::now_ms(), after, frozen.as_deref()) {
                    Ok(dead) if !dead.is_empty() => return Some(dead),
                    Ok(_) => {}
                    Err(e) => eprintln!("termlink-sidecar: heartbeat not written: {e}"),
                },
            }
        }
    });
    if let Some(dead) = dead {
        let why = format!("component(s) silent past {} ms: {}", crate::beat::test_overrides(running.store.mode()).1, dead.join(", "));
        let _ = running.store.attention("component-dead", &why);
        eprintln!("termlink-sidecar: {} exiting for restart: {why}", cfg.agent);
        // A hung loop may never join; leave without dropping the parts.
        std::process::exit(3);
    }
    drop(running);
    println!("termlink-sidecar: {} stopped", cfg.agent);
    0
}

#[cfg(test)]
mod t3704_roster_tests {
    use super::roster_of;

    #[test]
    fn named_entries_bind_and_a_name_given_twice_is_refused() {
        let k1 = "11".repeat(32);
        let k2 = "22".repeat(32);
        let r = roster_of(&[format!("fx-a={k1}"), k2.clone()]).unwrap();
        assert_eq!(r.bound_count(), 1, "one named, one legacy entry");
        let e = roster_of(&[format!("fx-a={k1}"), format!("fx-a={k2}")]).unwrap_err();
        assert!(e.contains("twice"), "{e}");
        assert!(roster_of(&[format!("../x={k1}")]).is_err(), "a non-plain name is refused");
    }
}
