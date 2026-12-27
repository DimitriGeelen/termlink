//! T-4097: per-call caller identity at the hub, LOG MODE ONLY (design note
//! docs/reports/T-4097-circuit-identity-design.md §5, §6, §11).
//!
//! Every state-changing request (scope Interact, Control or Execute) may carry a signed `caller`
//! block (`termlink_session::caller_sig`). The hub checks it against the caller's key card and
//! records one outcome per call. **Nothing is refused**: this module never changes a response.
//! Enforcement is a separate step that needs the operator's recorded approval after the measured
//! report (T-3353 O-6); it is not built here, and a setting of `enforce` runs as `log`.
//!
//! Setting: `<runtime_dir>/caller-check` = `off` (default, file absent) | `log`.
//! Shared keys: `<runtime_dir>/caller-check-shared-keys`, one 16-hex key fingerprint per line
//! (`#` comments allowed). A call signed by a listed key is recorded as `shared-key`: the
//! signature is valid but the key is shared by many registrations on a host, so it proves no
//! identity above the host (design §11). The hub never reads a private key to learn this.
//!
//! Memory is bounded: counters are kept per (method, agent, outcome) for agents that have a card
//! and under one `_uncarded` bucket otherwise, the table is capped, and the nonce cache is capped,
//! so attacker-chosen names or nonces cannot grow it (the `key_card::first_in_minute` pattern).

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::Mutex;

use termlink_session::caller_sig;

use crate::key_card;

pub const MODE_FILE: &str = "caller-check";
pub const SHARED_KEYS_FILE: &str = "caller-check-shared-keys";
/// Accepted clock skew either way.
pub const WINDOW_MS: u64 = 120_000;
/// Nonces remembered (oldest dropped first).
pub const NONCE_CAP: usize = 10_000;
/// Distinct (method, agent, outcome) rows kept; beyond it rows fold into `_other`.
pub const MAX_ROWS: usize = 4_096;
/// Log lines per minute, per (agent bucket, outcome).
pub const MAX_LOG_PER_MINUTE: usize = 120;
pub const UNCARDED: &str = "_uncarded";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Off,
    Log,
}

/// The setting. Absent or `off` = Off. `log` = Log. `enforce` is not built by this task and runs
/// as Log (noted once). Anything else, or an unreadable file, runs as Log: the check only
/// observes, so the safe reading of a broken setting is "keep measuring".
pub fn read_mode(dir: &Path) -> Mode {
    match std::fs::read_to_string(dir.join(MODE_FILE)) {
        Ok(s) => match s.trim() {
            "off" => Mode::Off,
            "log" => Mode::Log,
            other => {
                note_odd_setting(other);
                Mode::Log
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Mode::Off,
        Err(e) => {
            note_odd_setting(&format!("<{}>", e.kind()));
            Mode::Log
        }
    }
}

static ODD_NOTED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

fn note_odd_setting(v: &str) {
    let shown: String = v.chars().take(40).collect();
    let mut g = ODD_NOTED.lock().unwrap_or_else(|p| p.into_inner());
    if g.get_or_insert_with(HashSet::new).insert(shown.clone()) {
        tracing::warn!(setting = %shown, "T-4097: caller-check setting is not off|log; running as log (enforce is not built)");
    }
}

/// The outcome of one call's check (design §6, in order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Outcome {
    Unsigned,
    Malformed,
    WrongHub,
    BadSignature,
    Stale,
    Replay,
    NoCard,
    CardMismatch,
    WrongProject,
    SharedKey,
    Pass,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Unsigned => "unsigned",
            Outcome::Malformed => "malformed",
            Outcome::WrongHub => "wrong-hub",
            Outcome::BadSignature => "bad-signature",
            Outcome::Stale => "stale",
            Outcome::Replay => "replay",
            Outcome::NoCard => "no-card",
            Outcome::CardMismatch => "card-mismatch",
            Outcome::WrongProject => "wrong-project",
            Outcome::SharedKey => "shared-key",
            Outcome::Pass => "pass",
        }
    }
}

/// What one check found. `agent` is the claimed agent when it is a plain name; `carded` says it
/// has a card here (only then is it named in the counters).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub outcome: Outcome,
    pub agent: Option<String>,
    pub carded: bool,
    pub fingerprint: Option<String>,
}

impl Finding {
    fn of(outcome: Outcome) -> Self {
        Finding { outcome, agent: None, carded: false, fingerprint: None }
    }
}

/// Bounded nonce memory: a set for lookup and a queue for eviction order.
#[derive(Default)]
pub struct NonceCache {
    seen: HashSet<String>,
    order: VecDeque<String>,
    cap: usize,
}

impl NonceCache {
    pub fn with_cap(cap: usize) -> Self {
        NonceCache { seen: HashSet::new(), order: VecDeque::new(), cap }
    }
    /// True when the nonce is new (and remembers it).
    pub fn insert(&mut self, nonce: &str) -> bool {
        if self.seen.contains(nonce) {
            return false;
        }
        if self.cap > 0 && self.order.len() >= self.cap
            && let Some(old) = self.order.pop_front()
        {
            self.seen.remove(&old);
        }
        self.seen.insert(nonce.to_string());
        self.order.push_back(nonce.to_string());
        true
    }
}

fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Shared-key fingerprints from the file (16 lower hex each). A missing file is an empty list.
pub fn read_shared_keys(dir: &Path) -> HashSet<String> {
    std::fs::read_to_string(dir.join(SHARED_KEYS_FILE))
        .map(|t| {
            t.lines()
                .map(|l| l.split('#').next().unwrap_or("").trim().to_ascii_lowercase())
                .filter(|l| is_hex(l, 16))
                .collect()
        })
        .unwrap_or_default()
}

/// The check for one call, pure: no I/O, no globals. `card_for(agent)` looks a card up.
#[allow(clippy::too_many_arguments)]
pub fn evaluate(
    caller: Option<&serde_json::Value>,
    method: &str,
    params: &serde_json::Value,
    hub_id: &str,
    now_ms: u64,
    card_for: impl Fn(&str) -> Option<key_card::Card>,
    shared_keys: &HashSet<String>,
    nonces: &mut NonceCache,
) -> Finding {
    let Some(c) = caller else { return Finding::of(Outcome::Unsigned) };
    let s = |k: &str| c.get(k).and_then(|v| v.as_str());
    let (Some(agent), Some(pk), Some(sig), Some(nonce), Some(ts)) =
        (s("agent"), s("pubkey_hex"), s("sig_hex"), s("nonce"), c.get("ts_ms").and_then(|v| v.as_u64()))
    else {
        return Finding::of(Outcome::Malformed);
    };
    if c.get("v").and_then(|v| v.as_u64()) != Some(caller_sig::VERSION)
        || !key_card::valid_name(agent)
        || !is_hex(pk, 64)
        || !is_hex(sig, 128)
        || nonce.is_empty()
        || nonce.len() > 64
    {
        return Finding::of(Outcome::Malformed);
    }
    let agent = agent.to_string();
    let card = card_for(&agent);
    let carded = card.is_some();
    let mk = |outcome, fp: Option<String>| Finding { outcome, agent: Some(agent.clone()), carded, fingerprint: fp };
    if hub_id.is_empty() {
        return mk(Outcome::WrongHub, None);
    }
    let msg = caller_sig::canonical_call_bytes(hub_id, method, &caller_sig::params_digest(params), ts, nonce);
    let chk = match termlink_session::agent_identity::check_detached_hex(pk, sig, &msg) {
        Ok(chk) => chk,
        Err(_) => return mk(Outcome::Malformed, None),
    };
    let fp = Some(chk.fingerprint.clone());
    if !chk.signature_ok {
        // the commonest cause of a well-formed signature that fails is a call signed for another
        // hub; the hub cannot tell that apart from a forgery, so both are bad-signature
        return mk(Outcome::BadSignature, fp);
    }
    if ts.abs_diff(now_ms) > WINDOW_MS {
        return mk(Outcome::Stale, fp);
    }
    if !nonces.insert(&format!("{pk}:{nonce}")) {
        return mk(Outcome::Replay, fp);
    }
    if shared_keys.contains(&chk.fingerprint) {
        return mk(Outcome::SharedKey, fp);
    }
    let Some(card) = card else { return mk(Outcome::NoCard, fp) };
    match key_card::parse_signing_key(&card.signing_key) {
        Some(k) if hex_of(&k) == pk => {}
        _ => return mk(Outcome::CardMismatch, fp),
    }
    // design §6.4: only a card that records a project id can be compared with the caller's pid;
    // today's cards record readable project names, so this stays silent for them
    if let Some(pid) = s("pid")
        && card.project.starts_with("pid-")
        && card.project != pid
    {
        return mk(Outcome::WrongProject, fp);
    }
    mk(Outcome::Pass, fp)
}

#[derive(Default)]
struct State {
    since_ms: u64,
    rows: BTreeMap<(String, String, &'static str), Row>,
    nonces: Option<NonceCache>,
    minute: u64,
    logged: HashSet<(String, &'static str)>,
}

#[derive(Default, Clone)]
struct Row {
    count: u64,
    first_ms: u64,
    last_ms: u64,
    fingerprints: BTreeMap<String, u64>,
    /// Who an unsigned call says it is (claimed, unverified; at most 8 per row, the rest "other").
    hints: BTreeMap<String, u64>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
const MAX_FPS_PER_ROW: usize = 8;

/// Count one finding (bounded) and say whether to log it this minute.
fn record(method: &str, f: &Finding, hint: Option<&str>, now_ms: u64) -> bool {
    let mut g = STATE.lock().unwrap_or_else(|p| p.into_inner());
    let st = g.get_or_insert_with(|| State { since_ms: now_ms, ..Default::default() });
    let who = match (&f.agent, f.carded) {
        (Some(a), true) => a.clone(),
        _ => UNCARDED.to_string(),
    };
    let mut key = (method.to_string(), who.clone(), f.outcome.as_str());
    if !st.rows.contains_key(&key) && st.rows.len() >= MAX_ROWS {
        key = ("_other".into(), "_other".into(), f.outcome.as_str());
    }
    let row = st.rows.entry(key).or_insert_with(|| Row { first_ms: now_ms, ..Default::default() });
    row.count += 1;
    row.last_ms = now_ms;
    if let Some(fp) = &f.fingerprint {
        let k = if row.fingerprints.contains_key(fp) || row.fingerprints.len() < MAX_FPS_PER_ROW { fp.clone() } else { "other".into() };
        *row.fingerprints.entry(k).or_insert(0) += 1;
    }
    if let Some(h) = hint {
        let k = if row.hints.contains_key(h) || row.hints.len() < MAX_FPS_PER_ROW { h.to_string() } else { "other".into() };
        *row.hints.entry(k).or_insert(0) += 1;
    }
    let minute = now_ms / 60_000;
    if st.minute != minute {
        st.minute = minute;
        st.logged.clear();
    }
    st.logged.len() < MAX_LOG_PER_MINUTE && st.logged.insert((who, f.outcome.as_str()))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Who the transport says the caller is, for UNSIGNED calls only (a claim, never verified, and
/// never used for anything but the report). First of: the post signer fingerprint the call
/// carries (`sender_id`), its `from` name, the local peer process's command name, the peer's
/// address without the port. Sanitised and length-capped: the strings are caller-chosen.
pub fn unsigned_hint(from: Option<&str>, sender_id: Option<&str>, peer_pid: Option<u32>, peer_addr: Option<&str>) -> String {
    fn clean(s: &str) -> String {
        s.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':')).take(48).collect()
    }
    if let Some(fp) = sender_id.map(clean).filter(|s| !s.is_empty()) {
        return format!("sender:{fp}");
    }
    if let Some(f) = from.map(clean).filter(|s| !s.is_empty()) {
        return format!("from:{f}");
    }
    if let Some(c) = peer_pid.and_then(termlink_session::procinfo::comm).map(|c| clean(&c)).filter(|s| !s.is_empty()) {
        return format!("proc:{c}");
    }
    if let Some(a) = peer_addr {
        let host = a.rsplit_once(':').map_or(a, |(h, _)| h);
        let h = clean(host.trim_matches(|c| c == '[' || c == ']'));
        if !h.is_empty() {
            return format!("addr:{h}");
        }
    }
    "unknown".into()
}

/// The server's hook: called once per authenticated state-changing request, AFTER its `caller`
/// member was taken out of the params. Never changes the response; returns the finding for tests.
pub fn observe(
    dir: &Path,
    method: &str,
    params: &serde_json::Value,
    caller: Option<&serde_json::Value>,
    hint: impl FnOnce() -> String,
) -> Option<Finding> {
    if read_mode(dir) == Mode::Off {
        return None;
    }
    let hub_id = crate::hub_identity::current().map(|h| h.hub_id).unwrap_or_default();
    let shared = read_shared_keys(dir);
    let now = now_ms();
    let finding = {
        let mut g = STATE.lock().unwrap_or_else(|p| p.into_inner());
        let st = g.get_or_insert_with(|| State { since_ms: now, ..Default::default() });
        let nonces = st.nonces.get_or_insert_with(|| NonceCache::with_cap(NONCE_CAP));
        // card lookups take the key-card store lock; the state lock is held across them, which
        // is safe because key_card never takes this module's lock
        evaluate(caller, method, params, &hub_id, now, |a| key_card::get(dir, a).ok().flatten(), &shared, nonces)
    };
    let hint = (finding.outcome == Outcome::Unsigned).then(hint);
    if record(method, &finding, hint.as_deref(), now) {
        tracing::info!(
            method = %method,
            agent = %finding.agent.as_deref().unwrap_or("-"),
            outcome = finding.outcome.as_str(),
            fingerprint = %finding.fingerprint.as_deref().unwrap_or("-"),
            hint = %hint.as_deref().unwrap_or("-"),
            "T-4097: caller check (log mode, nothing refused)"
        );
    }
    Some(finding)
}

/// `hub.caller_check_report`: the setting and the counts since hub start.
pub fn report(dir: &Path) -> serde_json::Value {
    let mode = match read_mode(dir) {
        Mode::Off => "off",
        Mode::Log => "log",
    };
    let g = STATE.lock().unwrap_or_else(|p| p.into_inner());
    let (since, rows) = match g.as_ref() {
        Some(st) => (
            st.since_ms,
            st.rows
                .iter()
                .map(|((m, a, o), r)| {
                    serde_json::json!({"method": m, "agent": a, "outcome": o, "count": r.count,
                        "first_ms": r.first_ms, "last_ms": r.last_ms, "fingerprints": r.fingerprints, "hints": r.hints})
                })
                .collect::<Vec<_>>(),
        ),
        None => (0, vec![]),
    };
    let mut totals: BTreeMap<&str, u64> = BTreeMap::new();
    if let Some(st) = g.as_ref() {
        for ((_, _, o), r) in &st.rows {
            *totals.entry(o).or_insert(0) += r.count;
        }
    }
    serde_json::json!({
        "mode": mode,
        "enforce_built": false,
        "since_ms": since,
        "hub_id": crate::hub_identity::current().map(|h| h.hub_id),
        "shared_keys": read_shared_keys(dir).len(),
        "totals": totals,
        "rows": rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use termlink_session::agent_identity::Identity;
    use termlink_session::caller_sig::{build_block, Signer};

    const HUB: &str = "cacc73ea32b121dd";
    const NOW: u64 = 1_800_000_000_000;

    fn card(agent: &str, project: &str, id: &Identity) -> key_card::Card {
        key_card::Card {
            schema: key_card::CARD_SCHEMA.into(),
            agent: agent.into(),
            project: project.into(),
            signing_key: format!("{}{}", key_card::SIGNING_PREFIX, id.public_key_hex()),
            encryption_key: None,
            instances: vec![],
            seq: 1,
            by: "test".into(),
            at_ms: 0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn signed(id: &Identity, agent: &str, pid: Option<&str>, hub: &str, method: &str, params: &serde_json::Value, ts: u64, nonce: &str) -> serde_json::Value {
        build_block(id, &Signer { agent: agent.into(), pid: pid.map(str::to_string) }, hub, method, params, ts, nonce)
    }

    fn run(caller: Option<&serde_json::Value>, params: &serde_json::Value, cards: &[key_card::Card], shared: &HashSet<String>, nonces: &mut NonceCache) -> Outcome {
        evaluate(caller, "channel.create", params, HUB, NOW, |a| cards.iter().find(|c| c.agent == a).cloned(), shared, nonces).outcome
    }

    #[test]
    fn every_outcome_is_reachable_and_pass_needs_all_of_them() {
        let me = Identity::generate();
        let other = Identity::generate();
        let p = serde_json::json!({"topic": "x"});
        let cards = vec![card("fx-a", "pid-00000000000000aa", &me), card("fx-b", "010-termlink", &other)];
        let none = HashSet::new();
        let mut n = NonceCache::with_cap(100);

        assert_eq!(run(None, &p, &cards, &none, &mut n), Outcome::Unsigned);
        assert_eq!(run(Some(&serde_json::json!({"v": 1})), &p, &cards, &none, &mut n), Outcome::Malformed);
        let mut bad_name = signed(&me, "fx-a", None, HUB, "channel.create", &p, NOW, "01");
        bad_name["agent"] = serde_json::json!("../x");
        assert_eq!(run(Some(&bad_name), &p, &cards, &none, &mut n), Outcome::Malformed);

        let other_hub = signed(&me, "fx-a", None, "ffffffffffffffff", "channel.create", &p, NOW, "02");
        assert_eq!(run(Some(&other_hub), &p, &cards, &none, &mut n), Outcome::BadSignature);
        let other_params = signed(&me, "fx-a", None, HUB, "channel.create", &serde_json::json!({"topic": "y"}), NOW, "03");
        assert_eq!(run(Some(&other_params), &p, &cards, &none, &mut n), Outcome::BadSignature);
        let other_method = signed(&me, "fx-a", None, HUB, "channel.delete", &p, NOW, "04");
        assert_eq!(run(Some(&other_method), &p, &cards, &none, &mut n), Outcome::BadSignature);

        let stale = signed(&me, "fx-a", None, HUB, "channel.create", &p, NOW - WINDOW_MS - 1, "05");
        assert_eq!(run(Some(&stale), &p, &cards, &none, &mut n), Outcome::Stale);

        let ok = signed(&me, "fx-a", Some("pid-00000000000000aa"), HUB, "channel.create", &p, NOW, "06");
        assert_eq!(run(Some(&ok), &p, &cards, &none, &mut n), Outcome::Pass);
        assert_eq!(run(Some(&ok), &p, &cards, &none, &mut n), Outcome::Replay);

        let uncarded = signed(&me, "fx-z", None, HUB, "channel.create", &p, NOW, "07");
        assert_eq!(run(Some(&uncarded), &p, &cards, &none, &mut n), Outcome::NoCard);

        // fx-b's card holds another key
        let wrong_key = signed(&me, "fx-b", None, HUB, "channel.create", &p, NOW, "08");
        assert_eq!(run(Some(&wrong_key), &p, &cards, &none, &mut n), Outcome::CardMismatch);

        let wrong_pid = signed(&me, "fx-a", Some("pid-00000000000000bb"), HUB, "channel.create", &p, NOW, "09");
        assert_eq!(run(Some(&wrong_pid), &p, &cards, &none, &mut n), Outcome::WrongProject);

        // a card with a readable project name is not compared with the pid
        let named = signed(&other, "fx-b", Some("pid-00000000000000bb"), HUB, "channel.create", &p, NOW, "0a");
        assert_eq!(run(Some(&named), &p, &cards, &none, &mut n), Outcome::Pass);

        let fp = termlink_session::agent_identity::fingerprint_of(&me.verifying_key());
        let shared: HashSet<String> = [fp].into_iter().collect();
        let host = signed(&me, "fx-a", None, HUB, "channel.create", &p, NOW, "0b");
        assert_eq!(run(Some(&host), &p, &cards, &shared, &mut n), Outcome::SharedKey);
    }

    #[test]
    fn the_caller_member_itself_is_not_part_of_what_is_signed() {
        let me = Identity::generate();
        let p = serde_json::json!({"topic": "x"});
        let block = signed(&me, "fx-a", None, HUB, "channel.create", &p, NOW, "01");
        let mut with = p.clone();
        termlink_session::caller_sig::attach(&mut with, block.clone());
        let cards = vec![card("fx-a", "010-termlink", &me)];
        let mut n = NonceCache::with_cap(10);
        assert_eq!(run(Some(&block), &with, &cards, &HashSet::new(), &mut n), Outcome::Pass);
    }

    #[test]
    fn no_hub_id_means_nothing_can_be_bound() {
        let me = Identity::generate();
        let p = serde_json::json!({});
        let block = signed(&me, "fx-a", None, "", "m", &p, NOW, "01");
        let mut n = NonceCache::with_cap(10);
        let f = evaluate(Some(&block), "m", &p, "", NOW, |_| None, &HashSet::new(), &mut n);
        assert_eq!(f.outcome, Outcome::WrongHub);
    }

    #[test]
    fn unsigned_hint_prefers_the_post_signer_and_is_sanitised() {
        assert_eq!(unsigned_hint(Some("x"), Some("d1993c2c3ec44c94"), None, None), "sender:d1993c2c3ec44c94");
        assert_eq!(unsigned_hint(Some("pen-agent"), None, None, Some("10.0.0.9:4711")), "from:pen-agent");
        assert_eq!(unsigned_hint(None, None, None, Some("192.168.10.121:50122")), "addr:192.168.10.121");
        assert_eq!(unsigned_hint(None, None, None, Some("[fe80::1]:9")), "addr:fe80::1");
        assert_eq!(unsigned_hint(None, None, None, None), "unknown");
        let evil = format!("{}\n$(rm -rf /)", "a".repeat(100));
        let h = unsigned_hint(Some(&evil), None, None, None);
        assert!(h.len() <= 5 + 48 && h.chars().all(|c| c.is_ascii_alphanumeric() || ".:_-".contains(c)), "{h}");
        // the current process has a command name
        assert!(unsigned_hint(None, None, Some(std::process::id()), None).starts_with("proc:"));
    }

    #[test]
    fn hints_per_row_are_bounded() {
        let f = Finding { outcome: Outcome::Unsigned, agent: None, carded: false, fingerprint: None };
        for i in 0..40 {
            record("t4097.test.hints", &f, Some(&format!("from:x{i}")), NOW);
        }
        let g = STATE.lock().unwrap_or_else(|p| p.into_inner());
        let row = g.as_ref().unwrap().rows.iter().find(|((m, _, _), _)| m == "t4097.test.hints").unwrap().1;
        assert_eq!(row.count, 40);
        assert_eq!(row.hints.len(), MAX_FPS_PER_ROW + 1);
        assert_eq!(row.hints["other"], 40 - MAX_FPS_PER_ROW as u64);
    }

    #[test]
    fn nonce_cache_is_bounded_and_forgets_oldest_first() {
        let mut n = NonceCache::with_cap(3);
        for x in ["a", "b", "c"] {
            assert!(n.insert(x));
        }
        assert!(!n.insert("a"));
        assert!(n.insert("d")); // evicts a
        assert!(n.insert("a"));
        assert_eq!(n.order.len(), 3);
    }

    #[test]
    fn setting_absent_is_off_and_anything_else_observes() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(read_mode(d.path()), Mode::Off);
        for (v, want) in [("off\n", Mode::Off), ("log\n", Mode::Log), ("enforce\n", Mode::Log), ("junk", Mode::Log)] {
            std::fs::write(d.path().join(MODE_FILE), v).unwrap();
            assert_eq!(read_mode(d.path()), want, "{v:?}");
        }
    }

    #[test]
    fn shared_keys_file_takes_fingerprints_and_ignores_the_rest() {
        let d = tempfile::tempdir().unwrap();
        assert!(read_shared_keys(d.path()).is_empty());
        std::fs::write(d.path().join(SHARED_KEYS_FILE), "# host keys\nd1993c2c3ec44c94  # .107\nnot-hex\nABCDEF0123456789\n").unwrap();
        let k = read_shared_keys(d.path());
        assert!(k.contains("d1993c2c3ec44c94"));
        assert!(k.contains("abcdef0123456789"));
        assert_eq!(k.len(), 2);
    }

    #[test]
    fn uncarded_names_share_one_bucket() {
        // attacker-chosen names must not each get a row
        let before = STATE.lock().unwrap_or_else(|p| p.into_inner()).as_ref().map_or(0, |s| s.rows.len());
        for i in 0..50 {
            let f = Finding { outcome: Outcome::NoCard, agent: Some(format!("made-up-{i}")), carded: false, fingerprint: None };
            record("t4097.test.uncarded", &f, None, NOW);
        }
        let g = STATE.lock().unwrap_or_else(|p| p.into_inner());
        let st = g.as_ref().unwrap();
        let mine: Vec<_> = st.rows.keys().filter(|(m, _, _)| m == "t4097.test.uncarded").collect();
        assert_eq!(mine.len(), 1);
        assert_eq!(mine[0].1, UNCARDED);
        assert!(st.rows.len() <= before + 1);
    }
}
