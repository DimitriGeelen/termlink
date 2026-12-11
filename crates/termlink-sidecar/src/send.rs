//! Send path: signs a message, puts it in the durable outbox, records it as sent and returns its id.
//! C-5 send path (architecture note section 3.2 `send`, 5.1, 5.5; D-3, D-4).
//!
//! `Sender::send` signs the message (wire.rs), puts it in the durable outbox (the
//! session crate's `OfflineQueue`), records SENT in the sender's chain, and only
//! then returns `{msg_id, stage: SENT}`. It never says "delivered" (FX-7).
//!
//! A pump posts the outbox to the recipient inbox topic on the hub, oldest
//! first. Before every pass it reads `hub_id` from the hub (`hub.version`) and
//! compares it with the declared id (FX-2): a mismatch, or a hub that states no
//! id, posts nothing, leaves the messages in the outbox and writes a
//! needs-attention entry. A hub that cannot be reached leaves the outbox alone;
//! the message shows WAITING and the pump retries.
//!
//! Chain events written here, besides SENT: `WAITING` (a post attempt found the
//! hub unreachable, once per message), `POSTED` (the hub accepted it), and
//! `DEAD_LETTER` (the hub rejected it `POISON_THRESHOLD` times). The post carries
//! the message id as `client_msg_id`, so a re-post after a crash between the hub
//! accepting and the outbox row being removed is absorbed by the hub's dedupe.
//!
//! Only a stored message counts as accepted (operator ruling 2026-10-18, T-3461).
//! When the hub accepts a post the outbox row goes, but the sender keeps the
//! signed post in a durable awaiting record (`<outbox>.awaiting/<msg_id>.json`)
//! until the recipient reports STORED (or a later stage). `resend_overdue`
//! re-queues a message with no such report past the R-44.e accept deadline
//! (deadline.rs), with the same msg id as `client_msg_id`: the hub's dedupe and
//! the recipient store's Duplicate outcome keep it from arriving twice. Each
//! resend writes `RESENT` and doubles the next gap; after `MAX_RESENDS` the
//! record is dropped, `NOT_ACCEPTED` is written and a needs-attention entry
//! names the message.

use crate::store::{Store, StoreError};
use crate::wire::{self, Msg};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use termlink_protocol::TransportAddr;
use termlink_protocol::control::method;
use termlink_protocol::jsonrpc::RpcResponse;
use termlink_session::agent_identity::Identity;
use termlink_session::bus_client::POISON_THRESHOLD;
use termlink_session::client::{rpc_call_addr_with_timeout, unwrap_result};
use termlink_session::offline_queue::{OfflineQueue, PendingPost, QueueError};

pub const WAITING: &str = "WAITING";
/// T-3832 (E-60): store state holding the ms of the first failed post after the last successful one.
pub const HUB_UNREACHABLE_STATE: &str = "hub-unreachable-since";
pub const POSTED: &str = "POSTED";
pub const DEAD_LETTER: &str = "DEAD_LETTER";
/// A message re-queued because no STORED report came back in time.
pub const RESENT: &str = "RESENT";
/// The sender gave up resending: the recipient never reported STORED.
pub const NOT_ACCEPTED: &str = "NOT_ACCEPTED";
/// Needs-attention kind written when the sender gives up.
pub const ATTN_NOT_ACCEPTED: &str = "not-accepted";
/// Needs-attention kind for an awaiting record (or the awaiting dir) that cannot be read.
pub const ATTN_AWAITING_UNREADABLE: &str = "awaiting-unreadable";
/// Suffix an unreadable awaiting record is moved to, so it stays on disk unre-read.
const UNREADABLE_SUFFIX: &str = ".unreadable";
/// Resends per message before the sender gives up (bounded: no flooding).
pub const MAX_RESENDS: u32 = 4;

pub struct SendConfig {
    /// This agent's name (`from_agent`).
    pub agent: String,
    /// This agent's exact instance (`from_instance`): replies come back to it.
    pub instance: String,
    /// The agent's own signing key (R-75).
    pub identity: Identity,
    /// Where the hub listens.
    pub hub: TransportAddr,
    /// The hub id this sidecar is configured to talk to (FX-2).
    pub declared_hub_id: String,
    /// The durable outbox file.
    pub queue_path: PathBuf,
    /// Bound on each hub call.
    pub timeout: Duration,
    /// How often the background pump retries. `None` disables it (tests drive `pump`).
    pub pump_interval: Option<Duration>,
}

#[derive(Debug)]
pub enum SendError {
    /// A request field is unusable.
    BadRequest(String),
    /// The hub answered with an id other than the declared one, or with none.
    HubId { declared: String, found: Option<String> },
    /// The outbox is full or unreadable; nothing was accepted.
    Outbox(String),
    /// The chain could not record SENT; the message was taken back out of the outbox.
    Store(String),
}

impl fmt::Display for SendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadRequest(m) => write!(f, "{m}"),
            Self::HubId { declared, found } => write!(
                f,
                "hub id mismatch: declared {declared}, hub says {}",
                found.as_deref().unwrap_or("nothing")
            ),
            Self::Outbox(m) => write!(f, "outbox: {m}"),
            Self::Store(m) => write!(f, "store: {m}"),
        }
    }
}

impl std::error::Error for SendError {}

impl SendError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::BadRequest(_) => "bad-request",
            Self::HubId { .. } => "hub-id-mismatch",
            Self::Outbox(_) => "outbox",
            Self::Store(_) => "store",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    pub msg_id: String,
    pub conv: String,
    pub seq: u64,
    pub ts_ms: u64,
}

/// What one pump pass ended on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PumpResult {
    /// The outbox is empty.
    Drained,
    /// The hub could not be reached (or asked us to back off); messages remain.
    Waiting,
    /// The hub is not the declared one; nothing was posted.
    Held(String),
    /// The hub rejected the head message; it is retried, then dead-lettered.
    Rejected(String),
}

/// T-3358 (P-19, OD-3, R-30/R-31): with `<store>/ladder-on` present the sender chases on the
/// ruled ladders (`crate::ladder`) instead of the four doubling tries of T-3461: the same
/// message id is re-sent on each rung of its priority class until the recipient reports that
/// it was HANDED OVER to its agent (or REPLIED), with jitter, never earlier than 0.8 of a rung,
/// and it is never given up silently: after the last rung the record stays, marked ended, with
/// `LADDER_ENDED` on the chain and a needs-attention entry. Whether the agent then answers is
/// the owed list's and the answer deadline's business, not a reason to re-send.
pub const LADDER_ON_FLAG: &str = "ladder-on";
/// Chain event: the ladder of this message ran out with no hand-over reported.
pub const LADDER_ENDED: &str = "LADDER_ENDED";
pub const ATTN_LADDER_ENDED: &str = "ladder-ended";

/// What one `resend_overdue` pass did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResendReport {
    /// Messages the recipient reported STORED: their awaiting record is gone.
    pub released: Vec<String>,
    /// Messages re-queued for another post.
    pub resent: Vec<String>,
    /// Messages given up on: needs-attention written.
    pub gave_up: Vec<String>,
    /// T-3358: messages whose ladder ran out in this pass (kept, marked ended, shown).
    pub ended: Vec<String>,
}

/// A posted message the sender is still responsible for (durable, one file each).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Awaiting {
    conv: String,
    msg_id: String,
    urgent: bool,
    /// When it was last posted or re-queued (ms since the epoch).
    since_ms: u64,
    resends: u32,
    post: PendingPost,
    /// T-3358: the next rung of the ladder (0-based). Absent in records written before the ladder.
    #[serde(default)]
    rung: u32,
    /// T-3358: the jitter factor of that rung in parts per million, drawn once and kept
    /// (0 = not drawn yet).
    #[serde(default)]
    factor_ppm: u32,
    /// T-3358: the ladder ran out; the record is kept so the message stays visible.
    #[serde(default)]
    ended: bool,
}

/// The awaiting dir as read: parseable records, and the ids of quarantined ones.
#[derive(Default)]
struct AwaitingScan {
    records: Vec<Awaiting>,
    quarantined: Vec<String>,
}

/// Why a pin check did not pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinError {
    Unreachable(String),
    Mismatch { declared: String, found: Option<String> },
}

struct Inner {
    cfg: SendConfig,
    store: Arc<Store>,
    queue: OfflineQueue,
    rt: tokio::runtime::Runtime,
    /// Serialises pump passes and holds what they remember.
    pump: Mutex<PumpMemory>,
    stop: AtomicBool,
    /// Last time the background loop came round (ms since the epoch); the
    /// component heartbeat (K-3, FP-1 failure 4).
    beat: AtomicU64,
}

#[derive(Default)]
struct PumpMemory {
    topics: BTreeSet<String>,
    held: Option<String>,
}

// T-3669 test seam (the `failpoints` feature only): make forward posts end without an answer.
// `1` = the post is sent and stored, the reply is lost (E-35.6); `2` = nothing is sent and no
// answer comes (a hub that hangs); `3` = the hub refuses the post (definitely not stored). `0` = off.
// Per thread, so a test that arms it cannot affect another test running beside it.
#[cfg(feature = "failpoints")]
thread_local! {
    static FORWARD_FAULT: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}
#[cfg(feature = "failpoints")]
pub fn arm_forward_fault(kind: u8) {
    FORWARD_FAULT.with(|c| c.set(kind));
}
fn forward_fault() -> u8 {
    #[cfg(feature = "failpoints")]
    return FORWARD_FAULT.with(|c| c.get());
    #[cfg(not(feature = "failpoints"))]
    0
}

/// What the hub said to one forward post (T-3669).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForwardPost {
    /// The hub stored it.
    Stored,
    /// The hub answered with an error: definitely not stored.
    Refused(String),
    /// The hub was not reached before anything was sent: definitely not stored.
    NotPosted(String),
    /// The request was sent and no answer came back: the hub may have stored it (ARC4 7.2.e).
    Ambiguous(String),
}

pub struct Sender {
    inner: Arc<Inner>,
    thread: Option<JoinHandle<()>>,
}

/// T-3362: store state holding the last number this sender used on a conversation.
pub fn seq_state_name(conv: &str) -> String {
    format!("sendseq-{}", &wire::digest_hex(conv.as_bytes())[..32])
}

pub fn inbox_topic(hub_id: &str, to_agent: &str) -> String {
    format!("inbox:{hub_id}/{to_agent}")
}

fn clamp_priority(p: Option<&str>) -> Result<String, SendError> {
    match p {
        None => Ok("0".into()),
        Some(s) => s
            .parse::<i64>()
            .map(|n| n.clamp(-9, 9).to_string())
            .map_err(|_| SendError::BadRequest("priority must be an integer".into())),
    }
}

fn post_params(p: &PendingPost) -> Value {
    use base64::Engine as _;
    let mut v = json!({
        "topic": p.topic,
        "msg_type": p.msg_type,
        "payload_b64": base64::engine::general_purpose::STANDARD.encode(&p.payload),
        "artifact_ref": p.artifact_ref,
        "ts": p.ts_unix_ms,
        "sender_id": p.sender_id,
        "sender_pubkey_hex": p.sender_pubkey_hex,
        "signature_hex": p.signature_hex,
    });
    if !p.metadata.is_empty() {
        v["metadata"] = json!(p.metadata);
    }
    if let Some(c) = &p.client_msg_id {
        v["client_msg_id"] = json!(c);
    }
    v
}

impl Sender {
    pub fn new(cfg: SendConfig, store: Arc<Store>) -> Result<Sender, SendError> {
        let queue = OfflineQueue::open(&cfg.queue_path).map_err(|e| SendError::Outbox(e.to_string()))?;
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .map_err(|e| SendError::Outbox(format!("runtime: {e}")))?;
        let interval = cfg.pump_interval;
        let inner = Arc::new(Inner {
            cfg,
            store,
            queue,
            rt,
            pump: Mutex::new(PumpMemory::default()),
            stop: AtomicBool::new(false),
            beat: AtomicU64::new(crate::store::now_ms()),
        });
        let thread = interval.map(|iv| {
            let i = inner.clone();
            std::thread::spawn(move || {
                let mut waited = Duration::ZERO;
                while !i.stop.load(Ordering::SeqCst) {
                    i.beat.store(crate::store::now_ms(), Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(50));
                    waited += Duration::from_millis(50);
                    if waited >= iv {
                        waited = Duration::ZERO;
                        i.run_pump();
                        i.resend_overdue(crate::store::now_ms(), &crate::deadline::Deadlines::R44E);
                    }
                }
            })
        });
        Ok(Sender { inner, thread })
    }

    /// When the background pump last came round (ms since the epoch).
    pub fn last_beat_ms(&self) -> u64 {
        self.inner.beat.load(Ordering::SeqCst)
    }

    /// Sign, enqueue durably, record SENT, try one post. Returns after SENT is
    /// recorded; the hub may still be unreachable.
    pub fn send(
        &self,
        to: &str,
        to_instance: &str,
        conv: Option<&str>,
        body: &str,
        priority: Option<&str>,
    ) -> Result<Sent, SendError> {
        self.inner.send(to, to_instance, conv, body, priority)
    }

    /// Queue a signed stage record (B7) for the original sender's inbox. It rides
    /// the same durable outbox and pump as messages, but writes no chain events
    /// of its own: the stage line is already in this agent's chain.
    pub fn post_stage(&self, to_agent: &str, st: &wire::Stage) -> Result<(), SendError> {
        self.inner.post_stage(to_agent, st)
    }

    /// T-3669: wrap a stored original post for the agent holding main, as this agent and instance.
    pub fn wrap_forward(&self, to_agent: &str, generation: u64, attempt: u32, ts_ms: i64, inner: &wire::Signed) -> wire::Forward {
        let c = &self.inner.cfg;
        wire::Forward::wrap(&c.identity, &c.agent, &c.instance, to_agent, generation, u64::from(attempt), ts_ms, inner)
    }

    /// T-3669 (P-30, B-20): post one forward envelope to the main agent's inbox, synchronously.
    /// Never queued: the forwarder must know whether the hub took it before it marks its own
    /// copy forwarded (ARC4 7.2.c, 7.2.e).
    pub fn post_forward(&self, f: &wire::Forward) -> ForwardPost {
        self.inner.post_forward(f)
    }

    /// T-3700 (AL-30, ruling E): the signed `reader` object for one read or claim of `topic` at
    /// `position`, so the hub lists this sidecar as a proven consumer of its own inbox.
    pub fn read_proof(&self, topic: &str, method: &str, position: u64) -> Value {
        let c = &self.inner.cfg;
        let ts = crate::store::now_ms() as i64;
        let bytes = termlink_session::inbox_read::read_sign_bytes(&c.declared_hub_id, topic, method, position, ts, &c.agent, &c.instance);
        json!({
            "agent": c.agent,
            "instance": c.instance,
            "ts_ms": ts,
            "signer_pk": c.identity.public_key_hex(),
            "sig": c.identity.sign_hex(&bytes),
        })
    }

    /// T-3700: this agent's signing key fingerprint as the hub records it (`ed25519:` + sha256 of the key).
    pub fn key_fp(&self) -> String {
        let pk = self.inner.cfg.identity.public_key_hex();
        termlink_session::signed_state::fingerprint_of_hex(&pk).unwrap_or_default()
    }

    /// The agent's own fingerprint.
    pub fn fingerprint(&self) -> &str {
        self.inner.cfg.identity.fingerprint()
    }

    /// Reply to a message this agent stored (R-27, BV-6): the same path as
    /// `send`, addressed to the original's sender agent and exact instance
    /// (SI-26). Once the reply is SENT, REPLIED is recorded on the original and
    /// reported to its sender as a signed stage.
    pub fn reply(&self, conv: &str, in_reply_to: &str, body: &str) -> Result<Sent, SendError> {
        self.inner.reply(conv, in_reply_to, body)
    }

    /// One pump pass (the background thread runs the same thing).
    pub fn pump(&self) -> PumpResult {
        self.inner.run_pump()
    }

    /// Release messages the recipient stored; re-queue the overdue ones; give up
    /// after `MAX_RESENDS`. `now_ms` is passed in so tests can move the clock.
    pub fn resend_overdue(&self, now_ms: u64, dl: &crate::deadline::Deadlines) -> ResendReport {
        self.inner.resend_overdue(now_ms, dl)
    }

    /// T-3362: re-send this sender's held messages numbered `a..=b` on `conv` (a receiver's gap request).
    pub fn resend_numbers(&self, conv: &str, a: u64, b: u64) -> Vec<String> {
        self.inner.resend_numbers(conv, a, b)
    }

    /// Msg ids the sender still holds awaiting a STORED report.
    pub fn awaiting(&self) -> Vec<String> {
        self.inner.awaiting_ids()
    }

    /// T-3358: `ladder` for `status`: whether the ladder is on, and every message this sender
    /// still holds with its class, next rung, when that rung is due and whether its ladder ran
    /// out. With the switch off the held messages are those of the T-3461 re-send.
    pub fn ladder_view(&self) -> Value {
        let on = self.inner.ladder_on();
        let Ok(scan) = self.inner.awaiting_records() else {
            return json!({"on": on, "state": "unknown", "why": "the awaiting records cannot be read"});
        };
        let held: Vec<Value> = scan
            .records
            .iter()
            .map(|a| {
                json!({
                    "msg_id": a.msg_id,
                    "conv": a.conv,
                    "class": if a.urgent { "urgent" } else { "normal" },
                    "resends": a.resends,
                    "last_send_ms": a.since_ms,
                    "next_rung": on.then_some(a.rung),
                    "rungs": on.then(|| crate::ladder::rungs(a.urgent)),
                    "next_due_ms": if on && !a.ended && a.factor_ppm != 0 { crate::ladder::due_at(a.since_ms, a.urgent, a.rung, a.factor_ppm) } else { None },
                    "ended": a.ended,
                })
            })
            .collect();
        json!({
            "on": on,
            "held": held.len(),
            "ended": scan.records.iter().filter(|a| a.ended).count(),
            "unreadable": scan.quarantined.len(),
            "messages": held,
        })
    }

    /// T-3358 (R-28): answer `conv/msg_id` with "no action needed". `Ok(true)` when this call
    /// recorded it, `Ok(false)` when it was recorded before (reported to the sender again).
    pub fn no_action(&self, conv: &str, msg_id: &str, why: &str) -> Result<bool, SendError> {
        self.inner.no_action(conv, msg_id, why)
    }

    /// Messages still in the outbox.
    pub fn outbox_len(&self) -> u64 {
        self.inner.queue.size().unwrap_or(0)
    }

    /// Why posting is currently held back (hub id mismatch), if it is.
    pub fn held(&self) -> Option<String> {
        self.inner.pump.lock().ok().and_then(|m| m.held.clone())
    }

    /// Read the hub's id and compare it with the declared one.
    pub fn check_pin(&self) -> Result<(), PinError> {
        self.inner.check_pin()
    }

    pub fn declared_hub_id(&self) -> &str {
        &self.inner.cfg.declared_hub_id
    }

    /// This sidecar's agent name and instance id.
    pub fn agent(&self) -> (&str, &str) {
        (&self.inner.cfg.agent, &self.inner.cfg.instance)
    }

    /// Post one signed note straight to `topic`, creating it with `retention` if needed (T-3646).
    /// Not mail: it never enters the durable outbox, writes no chain events, and a failure is
    /// returned to the caller, who posts a fresh note next time. Refused on a hub that is not the
    /// declared one, like every other post.
    pub fn post_note(&self, topic: &str, msg_type: &str, payload: &[u8], retention: Value) -> Result<(), String> {
        self.inner.post_note(topic, msg_type, payload, retention)
    }

    /// T-3700 (operator ruling D, 2026-11-19): read this agent's own inbox from `from` without changing
    /// anything — no cursor, stage or store write. The read is signed, so the hub lists it as this
    /// sidecar (never a second consumer) and lets it through a bind. Refused on a hub that is not the
    /// declared one, like every other call.
    pub fn peek_inbox(&self, from: u64, limit: u64) -> Result<Value, String> {
        self.inner.check_pin().map_err(|e| format!("{e:?}"))?;
        let topic = inbox_topic(&self.inner.cfg.declared_hub_id, &self.inner.cfg.agent);
        let params = json!({"topic": topic, "cursor": from, "limit": limit.clamp(1, 100),
                            "read_proof": self.read_proof(&topic, termlink_protocol::control::method::CHANNEL_SUBSCRIBE, from)});
        match self.inner.rpc(termlink_protocol::control::method::CHANNEL_SUBSCRIBE, params)? {
            RpcResponse::Success(s) => Ok(json!({"topic": topic, "from": from, "result": s.result})),
            RpcResponse::Error(e) if e.error.code == termlink_protocol::control::error_code::CHANNEL_TOPIC_UNKNOWN => {
                Ok(json!({"topic": topic, "from": from, "result": {"messages": [], "next_cursor": from}}))
            }
            RpcResponse::Error(e) => Err(format!("channel.subscribe: {} ({})", e.error.message, e.error.code)),
        }
    }
}

impl Drop for Sender {
    fn drop(&mut self) {
        self.inner.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Inner {
    fn rpc(&self, m: &str, params: Value) -> Result<RpcResponse, String> {
        self.rt
            .block_on(rpc_call_addr_with_timeout(&self.cfg.hub, m, params, self.cfg.timeout))
            .map_err(|e| e.to_string())
    }

    fn check_pin(&self) -> Result<(), PinError> {
        let resp = self.rpc("hub.version", json!({})).map_err(PinError::Unreachable)?;
        let v = unwrap_result(resp).map_err(PinError::Unreachable)?;
        let found = v.get("hub_id").and_then(Value::as_str).map(str::to_owned);
        crate::hub_key_pin::observe_hub_id(&self.store, &self.cfg.declared_hub_id, found.as_deref());
        if found.as_deref() == Some(self.cfg.declared_hub_id.as_str()) {
            // T-3366 (AL-18): pin / compare the hub's signing key; never holds mail.
            let trusted = matches!(self.cfg.hub, termlink_protocol::TransportAddr::Unix { .. });
            crate::hub_key_pin::observe(&self.store, &self.cfg.declared_hub_id, &v, trusted);
            Ok(())
        } else {
            Err(PinError::Mismatch { declared: self.cfg.declared_hub_id.clone(), found })
        }
    }

    fn send(
        &self,
        to: &str,
        to_instance: &str,
        conv: Option<&str>,
        body: &str,
        priority: Option<&str>,
    ) -> Result<Sent, SendError> {
        if to.is_empty() || to_instance.is_empty() {
            return Err(SendError::BadRequest("to and to_instance are required".into()));
        }
        let priority = clamp_priority(priority)?;
        // A hub known to be the wrong one is refused before anything is queued.
        match self.check_pin() {
            Ok(()) | Err(PinError::Unreachable(_)) => {}
            Err(PinError::Mismatch { declared, found }) => return Err(SendError::HubId { declared, found }),
        }
        let me = &self.cfg.identity;
        let conv = conv.map(str::to_owned).unwrap_or_else(|| format!("c-{}", &wire::mint_msg_id()[..16]));
        let seq = self.next_number(&conv)?;
        let ts_ms = crate::store::now_ms();
        let msg = Msg {
            from: me.fingerprint().to_owned(),
            from_agent: self.cfg.agent.clone(),
            from_instance: self.cfg.instance.clone(),
            to_agent: to.to_owned(),
            to_instance: to_instance.to_owned(),
            conv: conv.clone(),
            msg_id: wire::mint_msg_id(),
            seq,
            priority,
            ts_ms: ts_ms as i64,
            body: body.to_owned(),
        };
        let topic = inbox_topic(&self.cfg.declared_hub_id, to);
        let signed = wire::sign(me, &topic, ts_ms as i64, &msg);
        let digest = msg.digest();
        let post = PendingPost {
            topic,
            msg_type: wire::MSG_TYPE.to_owned(),
            payload: signed.payload,
            artifact_ref: None,
            ts_unix_ms: signed.ts_ms,
            sender_id: me.fingerprint().to_owned(),
            sender_pubkey_hex: signed.signer_pk.clone(),
            signature_hex: signed.sig.clone(),
            metadata: BTreeMap::from([
                ("conversation_id".to_owned(), conv.clone()),
                ("sidecar_msg_id".to_owned(), msg.msg_id.clone()),
                ("sidecar_digest".to_owned(), digest.clone()),
                (wire::META_PK.to_owned(), signed.signer_pk),
                (wire::META_SIG.to_owned(), signed.sig),
            ]),
            client_msg_id: Some(msg.msg_id.clone()),
        };
        // Durable outbox first, then the SENT line. If the line cannot be written
        // the message is taken back out: SENT is never claimed without an outbox row.
        let qid = self.queue.enqueue(&post).map_err(|e| match e {
            QueueError::QueueFull { cap } => SendError::Outbox(format!("outbox full (cap {cap})")),
            other => SendError::Outbox(other.to_string()),
        })?;
        // The SENT line carries the priority, so the sender's own view can apply
        // the urgent deadlines later without keeping the payload (PH-2 row P2).
        let extra = crate::store::LineExtra { reason: Some(format!("priority={}", msg.priority)), ..Default::default() };
        if let Err(e) = self.store.append_event_unless(&conv, "SENT", &msg.msg_id, me.fingerprint(), &digest, extra, |_| false) {
            let _ = self.queue.pop(qid);
            return Err(SendError::Store(e.to_string()));
        }
        // T-3834 (RK-1): who it is addressed to, outside the chain, so status can name a revoked recipient key.
        crate::revocation::record_sent_to(&self.store, &msg.msg_id, to);
        let sent = Sent { msg_id: msg.msg_id.clone(), conv: conv.clone(), seq, ts_ms };
        // Best effort now; the pump keeps trying. If it could not post, say WAITING.
        let r = self.run_pump();
        if !matches!(r, PumpResult::Drained) {
            let _ = self.mark_waiting(&conv, &msg.msg_id, &digest);
        }
        Ok(sent)
    }

    /// T-3362 (R-59.a): the next number of this sender in `conv`: from 1, durable, never reused.
    /// The last number used is written to the store BEFORE the message is queued, so a crash in
    /// between burns a number (a gap the receiver waits out) and can never reuse one. A sender
    /// whose store was restored to an older state continues above what the receiver's signed
    /// receipts say it holds (R-59.e, CR-4). A conversation begun before numbers were durable
    /// counted from 0 by its SENT lines; it continues after its last one.
    fn next_number(&self, conv: &str) -> Result<u64, SendError> {
        let me = self.cfg.identity.fingerprint();
        let lines = self.store.chain_lines(conv).map_err(|e| SendError::Store(e.to_string()))?;
        let state = seq_state_name(conv);
        let recorded = self.store.read_state(&state).map_err(|e| SendError::Store(e.to_string()))?;
        let last = match recorded.as_deref().map(str::trim) {
            Some(v) => v.parse::<u64>().map_err(|_| SendError::Store(format!("{state} is not a number: nothing is sent on {conv} until it is repaired")))?,
            None => (lines.iter().filter(|l| l.event == "SENT" && l.sender == me).count() as u64).saturating_sub(1),
        };
        // what a recipient's signed receipt says it holds from us on this conversation
        let seen_by_peers = lines
            .iter()
            .filter(|l| l.peer_ts_ms.is_some())
            .filter_map(|l| l.reason.as_deref())
            .flat_map(|r| ["n", "up_to"].into_iter().filter_map(move |k| crate::seqwin::word(r, k)?.parse::<u64>().ok()))
            .max()
            .unwrap_or(0);
        let n = last.max(seen_by_peers).checked_add(1).ok_or_else(|| SendError::Store(format!("{conv}: the number space is used up")))?;
        self.store.write_state(&state, &n.to_string()).map_err(|e| SendError::Store(format!("number not recorded: {e}")))?;
        Ok(n)
    }

    /// T-3362 (AL-36): the receiver asked for numbers `a..=b` of `conv`. Every message of ours
    /// with such a number that is still held for re-sending is posted again (same post, same
    /// client_msg_id). A number we no longer hold a copy of is said so, once.
    fn resend_numbers(&self, conv: &str, a: u64, b: u64) -> Vec<String> {
        let mut out = vec![];
        let mut mem = match self.pump.lock() {
            Ok(m) => m,
            Err(p) => p.into_inner(),
        };
        let me = self.cfg.identity.fingerprint().to_owned();
        let Ok(scan) = self.awaiting_records() else { return out };
        for rec in scan.records.iter().filter(|r| r.conv == conv) {
            let Ok(m) = wire::parse_payload(&rec.post.payload) else { continue };
            if m.seq < a || m.seq > b {
                continue;
            }
            if !self.resend_reached_hub(&mut mem, &rec.post) {
                continue;
            }
            let digest = rec.post.metadata.get("sidecar_digest").cloned().unwrap_or_default();
            let extra = crate::store::LineExtra { reason: Some(format!("gap-request n={}", m.seq)), ..Default::default() };
            let _ = self.store.append_event_unless(conv, RESENT, &rec.msg_id, &me, &digest, extra, |_| false);
            out.push(rec.msg_id.clone());
        }
        if out.is_empty() {
            let _ = self.store.attention_coalesced(
                "resend-request-unmet",
                &format!("{conv}/{a}-{b}"),
                &format!("{conv}: the recipient asked for numbers {a}-{b} again and this sender holds no copy of them to re-send"),
            );
        } else {
            let _ = self.pump_locked(&mut mem);
        }
        out
    }

    fn post_note(&self, topic: &str, msg_type: &str, payload: &[u8], retention: Value) -> Result<(), String> {
        match self.check_pin() {
            Ok(()) => {}
            Err(PinError::Unreachable(e)) => return Err(format!("hub unreachable: {e}")),
            Err(PinError::Mismatch { declared, found }) => {
                return Err(format!("hub id mismatch: declared {declared}, hub says {}", found.as_deref().unwrap_or("nothing")));
            }
        }
        let me = &self.cfg.identity;
        let ts_ms = crate::store::now_ms() as i64;
        let bytes = termlink_protocol::control::channel::canonical_sign_bytes(topic, msg_type, payload, None, ts_ms);
        let post = PendingPost {
            topic: topic.to_owned(),
            msg_type: msg_type.to_owned(),
            payload: payload.to_vec(),
            artifact_ref: None,
            ts_unix_ms: ts_ms,
            sender_id: me.fingerprint().to_owned(),
            sender_pubkey_hex: me.public_key_hex(),
            signature_hex: me.sign(&bytes).to_bytes().iter().map(|b| format!("{b:02x}")).collect(),
            metadata: BTreeMap::new(),
            client_msg_id: None,
        };
        match self.rpc(method::CHANNEL_CREATE, json!({"name": topic, "retention": retention}))? {
            RpcResponse::Success(_) => {}
            RpcResponse::Error(e) if e.error.message.to_lowercase().contains("exist") => {}
            RpcResponse::Error(e) => return Err(format!("channel.create: {}", e.error.message)),
        }
        unwrap_result(self.rpc(method::CHANNEL_POST, post_params(&post))?).map(|_| ())
    }

    fn post_forward(&self, f: &wire::Forward) -> ForwardPost {
        match self.check_pin() {
            Ok(()) => {}
            Err(PinError::Unreachable(e)) => return ForwardPost::NotPosted(format!("hub unreachable: {e}")),
            Err(PinError::Mismatch { declared, found }) => {
                return ForwardPost::NotPosted(format!("hub id mismatch: declared {declared}, hub says {}", found.as_deref().unwrap_or("nothing")));
            }
        }
        let me = &self.cfg.identity;
        let topic = inbox_topic(&self.cfg.declared_hub_id, &f.to_agent);
        let signed = wire::sign_forward(me, &topic, f);
        let post = PendingPost {
            topic,
            msg_type: wire::FORWARD_TYPE.to_owned(),
            payload: signed.payload,
            artifact_ref: None,
            ts_unix_ms: signed.ts_ms,
            sender_id: me.fingerprint().to_owned(),
            sender_pubkey_hex: signed.signer_pk.clone(),
            signature_hex: signed.sig.clone(),
            metadata: BTreeMap::from([(wire::META_PK.to_owned(), signed.signer_pk), (wire::META_SIG.to_owned(), signed.sig)]),
            // the hub answers a repeat of this id with the first post's result while it remembers it;
            // a repeat it has forgotten is deduplicated by the receiver (the same message id and bytes)
            client_msg_id: Some(f.fwd_id.clone()),
        };
        // The main's inbox may never have been written to: create it first, as the pump does for any
        // post. Nothing has been posted yet, so a failure here is a definite "not posted".
        match self.rpc(method::CHANNEL_CREATE, json!({"name": post.topic})) {
            Ok(RpcResponse::Success(_)) => {}
            Ok(RpcResponse::Error(e)) if e.error.message.to_lowercase().contains("exist") => {}
            Ok(RpcResponse::Error(e)) => return ForwardPost::NotPosted(format!("channel.create: {} ({})", e.error.message, e.error.code)),
            Err(e) => return ForwardPost::NotPosted(format!("channel.create: {e}")),
        }
        // From here the request may have reached the hub: no answer is an AMBIGUOUS post, never "not posted".
        let fault = forward_fault();
        if fault == 2 {
            return ForwardPost::Ambiguous("test seam: no answer".into());
        }
        if fault == 3 {
            return ForwardPost::Refused("test seam: refused".into());
        }
        match self.rpc(method::CHANNEL_POST, post_params(&post)) {
            Ok(_) if fault == 1 => ForwardPost::Ambiguous("test seam: the reply was lost".into()),
            Ok(RpcResponse::Success(_)) => ForwardPost::Stored,
            Ok(RpcResponse::Error(e)) => ForwardPost::Refused(format!("{} ({})", e.error.message, e.error.code)),
            Err(e) => ForwardPost::Ambiguous(e),
        }
    }

    fn post_stage(&self, to_agent: &str, st: &wire::Stage) -> Result<(), SendError> {
        let me = &self.cfg.identity;
        let topic = inbox_topic(&self.cfg.declared_hub_id, to_agent);
        let signed = wire::sign_stage(me, &topic, st.ts_ms, st);
        let post = PendingPost {
            topic,
            msg_type: wire::STAGE_TYPE.to_owned(),
            payload: signed.payload,
            artifact_ref: None,
            ts_unix_ms: signed.ts_ms,
            sender_id: me.fingerprint().to_owned(),
            sender_pubkey_hex: signed.signer_pk.clone(),
            signature_hex: signed.sig.clone(),
            metadata: BTreeMap::from([
                ("conversation_id".to_owned(), st.conv.clone()),
                (wire::META_PK.to_owned(), signed.signer_pk),
                (wire::META_SIG.to_owned(), signed.sig),
            ]),
            client_msg_id: Some(wire::mint_msg_id()),
        };
        self.queue.enqueue(&post).map_err(|e| match e {
            QueueError::QueueFull { cap } => SendError::Outbox(format!("outbox full (cap {cap})")),
            other => SendError::Outbox(other.to_string()),
        })?;
        let _ = self.run_pump();
        Ok(())
    }

    fn reply(&self, conv: &str, in_reply_to: &str, body: &str) -> Result<Sent, SendError> {
        let lines = self.store.chain_lines(conv).map_err(|e| SendError::Store(e.to_string()))?;
        // The original: stored here (an inbound record, not a peer's report) and not refused.
        let st = lines
            .iter()
            .find(|l| l.event == "STORED" && l.peer_ts_ms.is_none() && l.msg_id == in_reply_to)
            .ok_or_else(|| SendError::BadRequest(format!("{conv}/{in_reply_to} is not a message stored here")))?;
        if lines.iter().any(|l| l.event == "REFUSED" && l.peer_ts_ms.is_none() && l.msg_id == in_reply_to) {
            return Err(SendError::BadRequest(format!("{conv}/{in_reply_to} was refused; it cannot be answered")));
        }
        let (_, payload) = self
            .store
            .read_record(conv, st.seq, in_reply_to)
            .map_err(|e| SendError::Store(e.to_string()))?;
        let orig = wire::parse_payload(&payload).map_err(|e| SendError::Store(format!("stored original: {e}")))?;
        let sent = self.send(&orig.from_agent, &orig.from_instance, Some(conv), body, None)?;
        let me = self.cfg.identity.fingerprint().to_owned();
        let extra = crate::store::LineExtra { reason: Some(format!("reply={}", sent.msg_id)), ..Default::default() };
        let id = in_reply_to.to_owned();
        let sender = st.sender.clone();
        self.store
            .append_event_unless(conv, "REPLIED", in_reply_to, &st.sender, &st.digest, extra, move |ls| {
                ls.iter().any(|l| l.event == "REPLIED" && l.peer_ts_ms.is_none() && l.msg_id == id && l.sender == sender)
            })
            .map_err(|e| SendError::Store(format!("reply SENT but REPLIED not recorded: {e}")))?;
        let at = self
            .store
            .chain_lines(conv)
            .ok()
            .and_then(|ls| ls.into_iter().find(|l| l.event == "REPLIED" && l.peer_ts_ms.is_none() && l.msg_id == in_reply_to))
            .and_then(|l| l.ts_ms)
            .unwrap_or_else(crate::store::now_ms);
        let stage = wire::Stage {
            from: me,
            from_agent: self.cfg.agent.clone(),
            to_agent: orig.from_agent.clone(),
            conv: conv.to_owned(),
            msg_id: in_reply_to.to_owned(),
            stage: "REPLIED".into(),
            ts_ms: at as i64,
            chain_head: self.store.chain_head(conv).unwrap_or_default(),
            detail: None,
        };
        self.post_stage(&orig.from_agent, &stage)?;
        Ok(sent)
    }

    fn events_for(&self, conv: &str, msg_id: &str) -> Vec<String> {
        self.store
            .chain_lines(conv)
            .map(|ls| ls.into_iter().filter(|l| l.msg_id == msg_id).map(|l| l.event).collect())
            .unwrap_or_default()
    }

    /// Once per message, and never after it was posted.
    fn mark_waiting(&self, conv: &str, msg_id: &str, digest: &str) -> Result<(), StoreError> {
        if msg_id.is_empty() {
            // A stage record: it has no chain events of its own.
            return Ok(());
        }
        self.store
            .append_event_unless(conv, WAITING, msg_id, self.cfg.identity.fingerprint(), digest, Default::default(), |ls| {
                ls.iter().any(|l| l.msg_id == msg_id && (l.event == WAITING || l.event == POSTED))
            })
            .map(|_| ())
    }

    fn run_pump(&self) -> PumpResult {
        let mut mem = match self.pump.lock() {
            Ok(m) => m,
            Err(p) => p.into_inner(),
        };
        self.pump_locked(&mut mem)
    }

    /// T-3832 (design 3.8.1, E-60): the first failed post after the last successful one; kept until a post succeeds.
    fn note_hub_unreachable(&self) {
        let _ = self.store.write_state_new(HUB_UNREACHABLE_STATE, &crate::store::now_ms().to_string());
    }

    fn note_hub_reached(&self) {
        let _ = self.store.remove_state(HUB_UNREACHABLE_STATE);
    }

    fn pump_locked(&self, mem: &mut PumpMemory) -> PumpResult {
        if matches!(self.queue.peek_head_id(), Ok(None)) {
            mem.held = None;
            return PumpResult::Drained;
        }
        match self.check_pin() {
            Ok(()) => mem.held = None,
            Err(PinError::Unreachable(_)) => {
                self.note_hub_unreachable();
                self.wait_head();
                return PumpResult::Waiting;
            }
            Err(PinError::Mismatch { declared, found }) => {
                let why = format!(
                    "hub id mismatch: declared {declared}, hub says {}",
                    found.as_deref().unwrap_or("nothing")
                );
                if mem.held.as_deref() != Some(why.as_str()) {
                    let _ = self.store.attention("hub-id-mismatch", &why);
                }
                mem.held = Some(why.clone());
                return PumpResult::Held(why);
            }
        }
        loop {
            let (qid, post, attempts) = match self.queue.peek_oldest_with_attempts() {
                Ok(Some(t)) => t,
                Ok(None) => return PumpResult::Drained,
                Err(e) => {
                    let _ = self.store.attention("outbox-unreadable", &e.to_string());
                    return PumpResult::Rejected(format!("outbox unreadable: {e}"));
                }
            };
            if !mem.topics.contains(&post.topic) {
                match self.rpc(method::CHANNEL_CREATE, json!({"name": post.topic})) {
                    Err(_) => {
                        self.note_hub_unreachable();
                        self.wait_head();
                        return PumpResult::Waiting;
                    }
                    Ok(RpcResponse::Success(_)) => {
                        mem.topics.insert(post.topic.clone());
                    }
                    Ok(RpcResponse::Error(e)) => {
                        // An already-existing topic is not an error worth stopping for.
                        if e.error.message.to_lowercase().contains("exist") {
                            mem.topics.insert(post.topic.clone());
                        } else {
                            return PumpResult::Rejected(format!("channel.create: {}", e.error.message));
                        }
                    }
                }
            }
            let conv = post.metadata.get("conversation_id").cloned().unwrap_or_default();
            let msg_id = post.metadata.get("sidecar_msg_id").cloned().unwrap_or_default();
            let digest = post.metadata.get("sidecar_digest").cloned().unwrap_or_default();
            match self.rpc(method::CHANNEL_POST, post_params(&post)) {
                Err(_) => {
                    self.note_hub_unreachable();
                    let _ = self.mark_waiting(&conv, &msg_id, &digest);
                    return PumpResult::Waiting;
                }
                Ok(RpcResponse::Success(_)) => {
                    self.note_hub_reached();
                    // POSTED before the row is removed: a crash in between re-posts
                    // with the same client_msg_id, which the hub absorbs.
                    if !msg_id.is_empty()
                        && !self.events_for(&conv, &msg_id).iter().any(|e| e == POSTED)
                        && let Err(e) = self.store.append_event(&conv, POSTED, &msg_id, self.cfg.identity.fingerprint(), &digest)
                    {
                        let _ = self.store.attention("posted-not-recorded", &format!("{msg_id}: {e}"));
                        return PumpResult::Rejected(format!("cannot record POSTED: {e}"));
                    }
                    // Responsibility stays here until the recipient reports STORED:
                    // the awaiting record is written before the outbox row goes.
                    if let Err(e) = self.keep_awaiting(&conv, &msg_id, &post) {
                        let _ = self.store.attention("awaiting-not-recorded", &format!("{msg_id}: {e}"));
                        return PumpResult::Rejected(format!("cannot keep the message awaiting STORED: {e}"));
                    }
                    let _ = self.queue.pop(qid);
                }
                Ok(RpcResponse::Error(e)) => {
                    use termlink_protocol::control::error_code;
                    if e.error.code == error_code::RATE_LIMITED || e.error.code == error_code::HUB_AT_CAPACITY {
                        let _ = self.mark_waiting(&conv, &msg_id, &digest);
                        return PumpResult::Waiting;
                    }
                    let reason = format!("hub rejected the post (code {}): {}", e.error.code, e.error.message);
                    if attempts + 1 >= POISON_THRESHOLD {
                        if self.queue.dead_letter(qid, &reason).is_ok() {
                            if msg_id.is_empty() {
                                let _ = self.store.attention("dead-letter", &format!("stage record for {conv}: {reason}"));
                                return PumpResult::Rejected(reason);
                            }
                            let _ = self.store.append_event(&conv, DEAD_LETTER, &msg_id, self.cfg.identity.fingerprint(), &digest);
                            let _ = self.store.attention("dead-letter", &format!("{msg_id}: {reason}"));
                        }
                    } else {
                        let _ = self.queue.bump_attempts(qid);
                    }
                    return PumpResult::Rejected(reason);
                }
            }
        }
    }

    fn awaiting_dir(&self) -> PathBuf {
        self.cfg.queue_path.with_extension("awaiting")
    }

    fn awaiting_path(&self, msg_id: &str) -> PathBuf {
        self.awaiting_dir().join(format!("{msg_id}.json"))
    }

    fn write_awaiting(&self, a: &Awaiting) -> std::io::Result<()> {
        use std::io::Write as _;
        let dir = self.awaiting_dir();
        std::fs::create_dir_all(&dir)?;
        let tmp = dir.join(format!(".{}.tmp", a.msg_id));
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&serde_json::to_vec(a).map_err(std::io::Error::other)?)?;
        f.sync_all()?;
        std::fs::rename(&tmp, self.awaiting_path(&a.msg_id))?;
        std::fs::File::open(&dir)?.sync_all()
    }

    /// Every held record. A record that cannot be read or parsed is a held message
    /// too: it is moved aside (kept, under `.unreadable`) and raised as attention,
    /// never dropped. An awaiting dir that cannot be listed is an `Err`, not an
    /// empty list: that reads as "nothing held" otherwise. Attention is raised here.
    fn awaiting_records(&self) -> Result<AwaitingScan, String> {
        let dir = self.awaiting_dir();
        let rd = match std::fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(AwaitingScan::default()),
            Err(e) => {
                let why = format!("{}: cannot list the awaiting dir: {e}", dir.display());
                let _ = self.store.attention(ATTN_AWAITING_UNREADABLE, &why);
                return Err(why);
            }
        };
        let mut scan = AwaitingScan::default();
        for entry in rd {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => {
                    let _ = self.store.attention(ATTN_AWAITING_UNREADABLE, &format!("{}: cannot read a dir entry: {e}", dir.display()));
                    continue;
                }
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(UNREADABLE_SUFFIX) {
                scan.quarantined.push(name.trim_end_matches(UNREADABLE_SUFFIX).to_owned());
                continue;
            }
            if !name.ends_with(".json") {
                continue;
            }
            let path = entry.path();
            let parsed = std::fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|bytes| serde_json::from_slice::<Awaiting>(&bytes).map_err(|e| e.to_string()));
            match parsed {
                Ok(a) => scan.records.push(a),
                Err(why) => {
                    scan.quarantined.push(name.trim_end_matches(".json").to_owned());
                    self.quarantine_awaiting(&path, &why);
                }
            }
        }
        scan.records.sort_by_key(|a| a.since_ms);
        Ok(scan)
    }

    /// Move an unreadable record aside so it is not re-read on every pump, and say so.
    fn quarantine_awaiting(&self, path: &std::path::Path, why: &str) {
        let aside = path.with_extension(UNREADABLE_SUFFIX.trim_start_matches('.'));
        let detail = match std::fs::rename(path, &aside) {
            Ok(()) => format!("{}: {why}; moved aside to {}", path.display(), aside.display()),
            Err(e) => format!("{}: {why}; could not move it aside: {e}", path.display()),
        };
        let _ = self.store.attention(ATTN_AWAITING_UNREADABLE, &detail);
    }

    /// Every message id still held: parseable records plus quarantined ones.
    fn awaiting_ids(&self) -> Vec<String> {
        match self.awaiting_records() {
            Ok(scan) => scan.records.into_iter().map(|a| a.msg_id).chain(scan.quarantined).collect(),
            Err(_) => vec![],
        }
    }

    /// At POSTED: start holding the message, unless it is held already (a resend
    /// keeps its count), stored already, or given up on.
    fn keep_awaiting(&self, conv: &str, msg_id: &str, post: &PendingPost) -> std::io::Result<()> {
        if msg_id.is_empty() || self.awaiting_path(msg_id).exists() {
            return Ok(());
        }
        let lines = self.store.chain_lines(conv).unwrap_or_default();
        let mine: Vec<_> = lines.iter().filter(|l| l.msg_id == msg_id).collect();
        if mine.iter().any(|l| l.event == NOT_ACCEPTED) || self.accepted(conv, msg_id) {
            return Ok(());
        }
        // Urgent per the SENT line's recorded priority, as the status view reads it.
        let urgent = mine
            .iter()
            .filter(|l| l.event == "SENT")
            .filter_map(|l| l.reason.as_deref()?.strip_prefix("priority="))
            .any(crate::ladder::is_urgent); // one rule for "urgent" (R-30.a2): the ladder's
        self.write_awaiting(&Awaiting {
            conv: conv.to_owned(),
            msg_id: msg_id.to_owned(),
            urgent,
            since_ms: crate::store::now_ms(),
            resends: 0,
            post: post.clone(),
            rung: 0,
            factor_ppm: 0,
            ended: false,
        })
    }

    /// The recipient reported STORED, or a later stage, for this message.
    fn accepted(&self, conv: &str, msg_id: &str) -> bool {
        let stored = wire::STAGE_ORDER.iter().position(|s| *s == "STORED").unwrap_or(1);
        let me = self.cfg.identity.fingerprint();
        self.store.chain_lines(conv).unwrap_or_default().iter().any(|l| {
            l.msg_id == msg_id
                && l.peer_ts_ms.is_some()
                && l.sender != me
                && wire::STAGE_ORDER.iter().position(|s| *s == l.event).is_some_and(|r| r >= stored)
        })
    }

    fn ladder_on(&self) -> bool {
        std::fs::symlink_metadata(self.store.dir().join(LADDER_ON_FLAG)).is_ok()
    }

    /// The recipient reported that the message was handed over to its agent, or a later stage.
    fn handed_over(&self, conv: &str, msg_id: &str) -> bool {
        let at = wire::STAGE_ORDER.iter().position(|s| *s == "HANDED_OVER").unwrap_or(2);
        let me = self.cfg.identity.fingerprint();
        self.store.chain_lines(conv).unwrap_or_default().iter().any(|l| {
            let reached = l.event == wire::ACKNOWLEDGED_NO_ACTION || wire::STAGE_ORDER.iter().position(|s| *s == l.event).is_some_and(|r| r >= at);
            // a peer's report; or this sidecar's own line, when the message came back to the
            // sender's own agent (field finding 2026-12-10: the sender held main, the recipient
            // forwarded the role mail to it, and it was handed over here; no peer ever reports that)
            l.msg_id == msg_id && reached && ((l.peer_ts_ms.is_some() && l.sender != me) || (l.peer_ts_ms.is_none() && l.sender == me))
        })
    }

    /// T-3358 (R-28): the agent answers a message stored here with "no action needed". Records
    /// ACKNOWLEDGED_NO_ACTION on this side's chain, once, and reports it to the sender, so the
    /// message is owed by nobody. Refused for a message that is not stored here, was refused,
    /// or was already replied to. Saying it twice changes nothing and is not an error.
    fn no_action(&self, conv: &str, msg_id: &str, why: &str) -> Result<bool, SendError> {
        let lines = self.store.chain_lines(conv).map_err(|e| SendError::Store(e.to_string()))?;
        let own = |ev: &str| lines.iter().any(|l| l.event == ev && l.peer_ts_ms.is_none() && l.msg_id == msg_id);
        let st = lines
            .iter()
            .find(|l| l.event == "STORED" && l.peer_ts_ms.is_none() && l.msg_id == msg_id)
            .ok_or_else(|| SendError::BadRequest(format!("{conv}/{msg_id} is not a message stored here")))?;
        if own("REFUSED") {
            return Err(SendError::BadRequest(format!("{conv}/{msg_id} was refused; it cannot be answered")));
        }
        if own("REPLIED") {
            return Err(SendError::BadRequest(format!("{conv}/{msg_id} was already replied to")));
        }
        let (_, payload) = self.store.read_record(conv, st.seq, msg_id).map_err(|e| SendError::Store(e.to_string()))?;
        let orig = wire::parse_payload(&payload).map_err(|e| SendError::Store(format!("stored original: {e}")))?;
        let short: String = why.chars().filter(|c| !c.is_control()).take(120).collect();
        let extra = crate::store::LineExtra { reason: (!short.is_empty()).then(|| format!("why={short}")), ..Default::default() };
        let (id, sender) = (msg_id.to_owned(), st.sender.clone());
        let first = self
            .store
            .append_event_unless(conv, wire::ACKNOWLEDGED_NO_ACTION, msg_id, &st.sender, &st.digest, extra, move |ls| {
                ls.iter().any(|l| l.event == wire::ACKNOWLEDGED_NO_ACTION && l.peer_ts_ms.is_none() && l.msg_id == id && l.sender == sender)
            })
            .map_err(|e| SendError::Store(format!("ACKNOWLEDGED_NO_ACTION not recorded: {e}")))?
            .is_some();
        let at = self
            .store
            .chain_lines(conv)
            .ok()
            .and_then(|ls| ls.into_iter().find(|l| l.event == wire::ACKNOWLEDGED_NO_ACTION && l.peer_ts_ms.is_none() && l.msg_id == msg_id))
            .and_then(|l| l.ts_ms)
            .unwrap_or_else(crate::store::now_ms);
        let stage = wire::Stage {
            from: self.cfg.identity.fingerprint().to_owned(),
            from_agent: self.cfg.agent.clone(),
            to_agent: orig.from_agent.clone(),
            conv: conv.to_owned(),
            msg_id: msg_id.to_owned(),
            stage: wire::ACKNOWLEDGED_NO_ACTION.into(),
            ts_ms: at as i64,
            chain_head: self.store.chain_head(conv).unwrap_or_default(),
            detail: None,
        };
        // reported again when said again: the first report may be the one that was lost
        self.post_stage(&orig.from_agent, &stage)?;
        Ok(first)
    }

    /// T-3358: one pass of the ladder over every held message.
    fn resend_on_ladder(&self, now_ms: u64) -> ResendReport {
        let mut rep = ResendReport::default();
        let mut mem = match self.pump.lock() {
            Ok(m) => m,
            Err(p) => p.into_inner(),
        };
        let me = self.cfg.identity.fingerprint().to_owned();
        let Ok(scan) = self.awaiting_records() else { return rep };
        for mut a in scan.records {
            let path = self.awaiting_path(&a.msg_id);
            let digest = a.post.metadata.get("sidecar_digest").cloned().unwrap_or_default();
            if self.handed_over(&a.conv, &a.msg_id) {
                if std::fs::remove_file(&path).is_ok() {
                    rep.released.push(a.msg_id);
                }
                continue;
            }
            // Dead-lettered by the hub: that path already raised its own alarm.
            if self.events_for(&a.conv, &a.msg_id).iter().any(|e| e == DEAD_LETTER) {
                let _ = std::fs::remove_file(&path);
                continue;
            }
            if a.ended {
                continue; // kept and shown; nothing left to re-send on
            }
            if a.factor_ppm == 0 {
                a.factor_ppm = crate::ladder::draw_factor();
                if let Err(e) = self.write_awaiting(&a) {
                    let _ = self.store.attention("awaiting-not-recorded", &format!("{}: {e}", a.msg_id));
                    continue; // an unstored draw would be drawn again, perhaps earlier
                }
            }
            let Some(due) = crate::ladder::due_at(a.since_ms, a.urgent, a.rung, a.factor_ppm) else {
                // The last rung is behind us and the recipient never reported a hand-over.
                let why = format!(
                    "{}/{}: re-sent on all {} rungs of its ladder and no hand-over was reported; it stays on record as not handed over",
                    a.conv, a.msg_id, a.rung
                );
                let extra = crate::store::LineExtra { reason: Some(format!("rungs={}", a.rung)), ..Default::default() };
                let id = a.msg_id.clone();
                let written = self.store.append_event_unless(&a.conv, LADDER_ENDED, &a.msg_id, &me, &digest, extra, |ls| {
                    ls.iter().any(|l| l.msg_id == id && l.event == LADDER_ENDED)
                });
                if written.is_ok() && self.store.attention(ATTN_LADDER_ENDED, &why).is_ok() {
                    a.ended = true;
                    if self.write_awaiting(&a).is_ok() {
                        rep.ended.push(a.msg_id);
                    }
                }
                continue;
            };
            if now_ms < due {
                continue;
            }
            // The ledger's own check (FCW-107). The schedule above can never be early; this
            // refuses a record whose clock fields were changed by hand or by a clock step.
            if crate::ladder::too_early(now_ms, a.since_ms, a.urgent, a.rung) {
                let _ = self.store.attention_coalesced("resend-too-early", &a.msg_id, &format!("{}/{}: a re-send before 0.8 of rung {} was refused", a.conv, a.msg_id, a.rung));
                continue;
            }
            // Same post, same client_msg_id: the hub's dedupe (5 min) and the recipient's
            // Duplicate outcome absorb a copy that did arrive; the recipient answers a
            // duplicate with the stage it has reached.
            if !self.resend_reached_hub(&mut mem, &a.post) {
                continue; // not an attempt the hub could take: the rung is tried again next pass
            }
            a.rung += 1;
            a.resends += 1;
            a.since_ms = now_ms;
            a.factor_ppm = crate::ladder::draw_factor();
            let extra = crate::store::LineExtra { reason: Some(format!("rung={}", a.rung)), ..Default::default() };
            let _ = self.store.append_event_unless(&a.conv, RESENT, &a.msg_id, &me, &digest, extra, |_| false);
            if let Err(e) = self.write_awaiting(&a) {
                let _ = self.store.attention("awaiting-not-recorded", &format!("{}: {e}", a.msg_id));
            }
            rep.resent.push(a.msg_id);
        }
        if !rep.resent.is_empty() {
            let _ = self.pump_locked(&mut mem);
        }
        rep
    }

    fn resend_overdue(&self, now_ms: u64, dl: &crate::deadline::Deadlines) -> ResendReport {
        if self.ladder_on() {
            return self.resend_on_ladder(now_ms);
        }
        let mut rep = ResendReport::default();
        let mut mem = match self.pump.lock() {
            Ok(m) => m,
            Err(p) => p.into_inner(),
        };
        let me = self.cfg.identity.fingerprint().to_owned();
        let Ok(scan) = self.awaiting_records() else { return rep };
        for mut a in scan.records {
            let path = self.awaiting_path(&a.msg_id);
            let digest = a.post.metadata.get("sidecar_digest").cloned().unwrap_or_default();
            if self.accepted(&a.conv, &a.msg_id) {
                if std::fs::remove_file(&path).is_ok() {
                    rep.released.push(a.msg_id);
                }
                continue;
            }
            // Dead-lettered by the hub: that path already raised its own alarm.
            if self.events_for(&a.conv, &a.msg_id).iter().any(|e| e == DEAD_LETTER) {
                let _ = std::fs::remove_file(&path);
                continue;
            }
            // The gap doubles after each resend: deadline, 2x, 4x, ...
            let gap = dl.accept(a.urgent).saturating_mul(1u64 << a.resends.min(32));
            if now_ms.saturating_sub(a.since_ms) <= gap {
                continue;
            }
            if a.resends >= MAX_RESENDS {
                let why = format!(
                    "{}/{}: no STORED report after {} resends; the recipient has not accepted it",
                    a.conv, a.msg_id, a.resends
                );
                let extra = crate::store::LineExtra { reason: Some(format!("resends={}", a.resends)), ..Default::default() };
                let id = a.msg_id.clone();
                let written = self.store.append_event_unless(&a.conv, NOT_ACCEPTED, &a.msg_id, &me, &digest, extra, |ls| {
                    ls.iter().any(|l| l.msg_id == id && l.event == NOT_ACCEPTED)
                });
                if written.is_ok() && self.store.attention(ATTN_NOT_ACCEPTED, &why).is_ok() {
                    let _ = std::fs::remove_file(&path);
                    rep.gave_up.push(a.msg_id);
                }
                continue;
            }
            // Same post, same client_msg_id: the hub's dedupe and the recipient's
            // Duplicate outcome absorb a copy that did arrive. Posted directly, never
            // queued: a queued copy piles up behind a hub that is down (T-3511).
            if !self.resend_reached_hub(&mut mem, &a.post) {
                // Not an attempt the hub could take, so it does not count toward
                // giving up. The timer restarts, so a dead hub is retried on the gap.
                a.since_ms = now_ms;
                if let Err(e) = self.write_awaiting(&a) {
                    let _ = self.store.attention("awaiting-not-recorded", &format!("{}: {e}", a.msg_id));
                }
                continue;
            }
            a.resends += 1;
            a.since_ms = now_ms;
            let extra = crate::store::LineExtra { reason: Some(format!("attempt={}", a.resends)), ..Default::default() };
            let _ = self.store.append_event_unless(&a.conv, RESENT, &a.msg_id, &me, &digest, extra, |_| false);
            if let Err(e) = self.write_awaiting(&a) {
                let _ = self.store.attention("awaiting-not-recorded", &format!("{}: {e}", a.msg_id));
            }
            rep.resent.push(a.msg_id);
        }
        if !rep.resent.is_empty() {
            let _ = self.pump_locked(&mut mem);
        }
        rep
    }

    /// One resend attempt. True when the hub answered it, whether it accepted the post
    /// or refused it, since a refusal is what counts toward giving up. False when the
    /// hub could not take it: no connection, or RATE_LIMITED / HUB_AT_CAPACITY, which
    /// say "not now" rather than "no" (T-3511).
    fn resend_reached_hub(&self, mem: &mut PumpMemory, post: &PendingPost) -> bool {
        use termlink_protocol::control::error_code;
        if !mem.topics.contains(&post.topic) {
            match self.rpc(method::CHANNEL_CREATE, json!({"name": post.topic})) {
                Err(_) => return false,
                Ok(RpcResponse::Success(_)) => {
                    mem.topics.insert(post.topic.clone());
                }
                Ok(RpcResponse::Error(e)) => {
                    if e.error.message.to_lowercase().contains("exist") {
                        mem.topics.insert(post.topic.clone());
                    }
                }
            }
        }
        match self.rpc(method::CHANNEL_POST, post_params(post)) {
            Err(_) => false,
            Ok(RpcResponse::Error(e))
                if e.error.code == error_code::RATE_LIMITED || e.error.code == error_code::HUB_AT_CAPACITY =>
            {
                false
            }
            Ok(_) => true,
        }
    }

    /// The hub is out of reach: the head message shows WAITING.
    fn wait_head(&self) {
        if let Ok(Some((_, post, _))) = self.queue.peek_oldest_with_attempts() {
            let conv = post.metadata.get("conversation_id").cloned().unwrap_or_default();
            let msg_id = post.metadata.get("sidecar_msg_id").cloned().unwrap_or_default();
            let digest = post.metadata.get("sidecar_digest").cloned().unwrap_or_default();
            let _ = self.mark_waiting(&conv, &msg_id, &digest);
        }
    }
}
