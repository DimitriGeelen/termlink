//! T-4097: the signed `caller` block on a hub request (design note
//! docs/reports/T-4097-circuit-identity-design.md §5).
//!
//! One optional params member, the same for every method:
//!
//! ```json
//! "caller": {"v": 1, "agent": "claude-termlink", "level": 5, "pid": "pid-…",
//!            "pubkey_hex": "…", "ts_ms": 0, "nonce": "…", "sig_hex": "…"}
//! ```
//!
//! The signature covers [`canonical_call_bytes`]: the target hub's id (so a signed call cannot be
//! replayed against another hub), the method, the sha256 of the params WITHOUT `caller` (so it binds
//! this exact call), the time and a nonce (the hub keeps a window and a nonce cache).
//!
//! The client and the hub both call this module, so the bytes cannot drift apart. `serde_json`
//! maps are ordered by key here (no `preserve_order` feature), so the params digest is the same on
//! both sides for the same JSON value.

use sha2::{Digest, Sha256};

use crate::agent_identity::Identity;

/// The params member that carries the block.
pub const FIELD: &str = "caller";
/// The block's schema version.
pub const VERSION: u64 = 1;
/// Domain separation for the signed bytes.
const DOMAIN: &str = "termlink.caller/1";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// sha256 (lower hex) of the params with any `caller` member removed.
pub fn params_digest(params: &serde_json::Value) -> String {
    let bytes = match params {
        serde_json::Value::Object(m) if m.contains_key(FIELD) => {
            let mut m = m.clone();
            m.remove(FIELD);
            serde_json::to_vec(&serde_json::Value::Object(m))
        }
        other => serde_json::to_vec(other),
    }
    .unwrap_or_default();
    hex(&Sha256::digest(bytes))
}

/// The bytes the caller signs and the hub verifies.
pub fn canonical_call_bytes(hub_id: &str, method: &str, params_digest_hex: &str, ts_ms: u64, nonce: &str) -> Vec<u8> {
    format!("{DOMAIN}\n{hub_id}\n{method}\n{params_digest_hex}\n{ts_ms}\n{nonce}").into_bytes()
}

/// Who signs: the agent name (level 5) and, when known, the project id (level 3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signer {
    pub agent: String,
    pub pid: Option<String>,
}

/// Build the block for one call. `nonce` and `ts_ms` are passed in so tests are deterministic.
pub fn build_block(
    identity: &Identity,
    signer: &Signer,
    hub_id: &str,
    method: &str,
    params: &serde_json::Value,
    ts_ms: u64,
    nonce: &str,
) -> serde_json::Value {
    let digest = params_digest(params);
    let sig = identity.sign_hex(&canonical_call_bytes(hub_id, method, &digest, ts_ms, nonce));
    let mut block = serde_json::json!({
        "v": VERSION,
        "agent": signer.agent,
        "level": 5,
        "pubkey_hex": identity.public_key_hex(),
        "ts_ms": ts_ms,
        "nonce": nonce,
        "sig_hex": sig,
    });
    if let Some(pid) = &signer.pid {
        block["pid"] = serde_json::json!(pid);
    }
    block
}

/// Kill switch: `TERMLINK_CALLER_SIGN=0` stops the client from attaching the block.
pub const DISABLE_ENV: &str = "TERMLINK_CALLER_SIGN";
/// Optional project id (level 3) for the block, e.g. `pid-4c0095875ce41e2f`.
pub const PROJECT_ID_ENV: &str = "TERMLINK_PROJECT_ID";

/// Who this process signs as, from an env accessor (pure, for tests): `None` unless an agent id
/// is declared, it is a plain lower-case name, and its key file already exists. The block is
/// never signed with a key minted for it, and never with the host default key: a caller with no
/// declared agent stays `unsigned` in the hub's report, which is the honest answer.
pub fn resolve_signer<F>(get_env: F) -> Option<(Identity, Signer)>
where
    F: Fn(&str) -> Option<String>,
{
    if get_env(DISABLE_ENV).as_deref().map(str::trim) == Some("0") {
        return None;
    }
    let agent = get_env("TERMLINK_AGENT_ID").map(|s| s.trim().to_string()).filter(|s| !s.is_empty())?;
    let plain = agent.len() <= 64
        && agent.bytes().next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && agent.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'_' | b'-'))
        && !agent.contains("..");
    if !plain {
        return None;
    }
    let home = get_env("HOME")?;
    let base = std::path::PathBuf::from(home).join(".termlink");
    let (path, source) = crate::agent_identity::resolve_signing_identity_path_and_source(&base, &get_env);
    if source == "host-default" {
        return None;
    }
    let identity = crate::agent_identity::load_existing(&path)?;
    let pid = get_env(PROJECT_ID_ENV)
        .map(|s| s.trim().to_string())
        .filter(|s| s.len() == 20 && s.starts_with("pid-") && s[4..].bytes().all(|c| c.is_ascii_hexdigit()));
    Some((identity, Signer { agent, pid }))
}

static SIGNER: std::sync::OnceLock<Option<(Identity, Signer)>> = std::sync::OnceLock::new();

/// The process-wide signer, resolved once: one installed with [`install_process_signer`], else
/// from the environment ([`resolve_signer`]).
pub fn process_signer() -> Option<&'static (Identity, Signer)> {
    // this crate's unit tests drive fake line servers that answer requests in order; the host's
    // own agent env must not make them see a probe (tests of signing build their own signer)
    if cfg!(test) {
        return None;
    }
    SIGNER.get_or_init(|| resolve_signer(|k| std::env::var(k).ok())).as_ref()
}

/// Install this process's signer from a source the process already trusts (a sidecar's own
/// config: its agent name and key file), for processes whose environment declares no agent.
/// Only before the first signed call: returns false if a signer (or "none") was already fixed.
/// The agent must be a plain lower-case name, as for the env path; `TERMLINK_CALLER_SIGN=0`
/// still wins.
pub fn install_process_signer(identity: Identity, signer: Signer) -> bool {
    if std::env::var(DISABLE_ENV).ok().as_deref().map(str::trim) == Some("0") {
        return false;
    }
    let a = &signer.agent;
    let plain = !a.is_empty()
        && a.len() <= 64
        && a.bytes().next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && a.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'_' | b'-'))
        && !a.contains("..");
    plain && SIGNER.set(Some((identity, signer))).is_ok()
}

/// Methods that never carry the block: the auth steps and the capability probe itself.
pub fn exempt(method: &str) -> bool {
    matches!(method, "hub.auth" | "auth.token" | "hub.version")
}

/// What a `hub.version` answer says about signing for that hub: `Some(hub_id)` when the hub
/// strips the block (`caller_check` = this version) and names its id.
pub fn hub_accepts(result: &serde_json::Value) -> Option<String> {
    if result.get("caller_check").and_then(|v| v.as_u64()) != Some(VERSION) {
        return None;
    }
    result.get("hub_id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(str::to_string)
}

/// A fresh 16-byte nonce as hex.
pub fn fresh_nonce() -> String {
    let b: [u8; 16] = rand::random();
    hex(&b)
}

/// Insert the block into an object params value. Non-object params are left alone (the hub
/// then records the call as unsigned).
pub fn attach(params: &mut serde_json::Value, block: serde_json::Value) {
    if let serde_json::Value::Object(m) = params {
        m.insert(FIELD.to_string(), block);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest_ignores_the_caller_member_and_key_order() {
        let a = serde_json::json!({"topic": "t", "b": 1, "a": [1, 2]});
        let b: serde_json::Value = serde_json::from_str(r#"{"a":[1,2],"caller":{"v":1},"b":1,"topic":"t"}"#).unwrap();
        assert_eq!(params_digest(&a), params_digest(&b));
        let c = serde_json::json!({"topic": "u", "b": 1, "a": [1, 2]});
        assert_ne!(params_digest(&a), params_digest(&c));
    }

    #[test]
    fn signer_needs_a_declared_agent_and_an_existing_key_never_the_host_default() {
        let home = tempfile::tempdir().unwrap();
        let h = home.path().to_str().unwrap().to_string();
        let env = |pairs: Vec<(&'static str, String)>| move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone());
        // no agent declared: unsigned (the host default key is never used for the block)
        assert!(resolve_signer(env(vec![("HOME", h.clone())])).is_none());
        // agent declared, key file absent: unsigned, and nothing is created
        assert!(resolve_signer(env(vec![("HOME", h.clone()), ("TERMLINK_AGENT_ID", "fx-a".into())])).is_none());
        let key = crate::agent_identity::per_agent_identity_path(&home.path().join(".termlink"), "fx-a");
        assert!(!key.exists());
        // with the key: signs, and a well-formed pid is carried
        crate::agent_identity::Identity::load_or_create_from_file(&key).unwrap();
        let (_, s) = resolve_signer(env(vec![
            ("HOME", h.clone()),
            ("TERMLINK_AGENT_ID", "fx-a".into()),
            ("TERMLINK_PROJECT_ID", "pid-4c0095875ce41e2f".into()),
        ]))
        .unwrap();
        assert_eq!(s, Signer { agent: "fx-a".into(), pid: Some("pid-4c0095875ce41e2f".into()) });
        // a malformed pid is dropped, not sent
        let (_, s) = resolve_signer(env(vec![("HOME", h.clone()), ("TERMLINK_AGENT_ID", "fx-a".into()), ("TERMLINK_PROJECT_ID", "termlink".into())])).unwrap();
        assert_eq!(s.pid, None);
        // an agent id the hub would refuse as a name is not used
        assert!(resolve_signer(env(vec![("HOME", h.clone()), ("TERMLINK_AGENT_ID", "Fx A".into())])).is_none());
        // the kill switch
        assert!(resolve_signer(env(vec![("HOME", h.clone()), ("TERMLINK_AGENT_ID", "fx-a".into()), (DISABLE_ENV, "0".into())])).is_none());
    }

    #[test]
    fn install_takes_once_and_refuses_a_name_the_hub_would_not_take() {
        // the process-wide slot: a bad name is refused without using it, a good one fixes it once
        assert!(!install_process_signer(Identity::generate(), Signer { agent: "Not Plain".into(), pid: None }));
        assert!(install_process_signer(Identity::generate(), Signer { agent: "fx-sidecar".into(), pid: None }));
        assert!(!install_process_signer(Identity::generate(), Signer { agent: "fx-other".into(), pid: None }));
        assert_eq!(SIGNER.get().unwrap().as_ref().unwrap().1.agent, "fx-sidecar");
        // under cfg(test) the client still never signs from it (fake line servers stay hermetic)
        assert!(process_signer().is_none());
    }

    #[test]
    fn hub_accepts_only_a_hub_that_says_it_strips_the_block() {
        assert_eq!(hub_accepts(&serde_json::json!({"caller_check": 1, "hub_id": "h1"})), Some("h1".into()));
        assert_eq!(hub_accepts(&serde_json::json!({"hub_id": "h1"})), None);
        assert_eq!(hub_accepts(&serde_json::json!({"caller_check": 2, "hub_id": "h1"})), None);
        assert_eq!(hub_accepts(&serde_json::json!({"caller_check": 1, "hub_id": null})), None);
    }

    #[test]
    fn canonical_bytes_bind_every_field() {
        let base = canonical_call_bytes("h", "m", "d", 1, "n");
        for other in [
            canonical_call_bytes("H", "m", "d", 1, "n"),
            canonical_call_bytes("h", "M", "d", 1, "n"),
            canonical_call_bytes("h", "m", "D", 1, "n"),
            canonical_call_bytes("h", "m", "d", 2, "n"),
            canonical_call_bytes("h", "m", "d", 1, "N"),
        ] {
            assert_ne!(base, other);
        }
    }

    #[test]
    fn a_built_block_verifies_over_the_canonical_bytes() {
        let id = Identity::generate();
        let params = serde_json::json!({"topic": "x"});
        let s = Signer { agent: "fx-a".into(), pid: Some("pid-0000000000000001".into()) };
        let block = build_block(&id, &s, "hubid", "channel.create", &params, 42, "00ff");
        let msg = canonical_call_bytes("hubid", "channel.create", &params_digest(&params), 42, "00ff");
        let chk = crate::agent_identity::check_detached_hex(
            block["pubkey_hex"].as_str().unwrap(),
            block["sig_hex"].as_str().unwrap(),
            &msg,
        )
        .unwrap();
        assert!(chk.signature_ok);
        assert_eq!(block["pid"], "pid-0000000000000001");
        let mut p = params.clone();
        attach(&mut p, block);
        // attaching does not change what was signed
        assert_eq!(params_digest(&p), params_digest(&params));
    }
}
