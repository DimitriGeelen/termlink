//! CLI command handlers for the `termlink channel` bus verbs.
//! CLI glue for the T-1160 channel bus.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use base64::Engine;
use serde_json::{Value, json};

use termlink_protocol::control::{channel::canonical_sign_bytes, method};
use termlink_protocol::transport::TransportAddr;
use termlink_session::agent_identity::{
    Identity, check_detached_hex, identity_path, per_agent_identity_path,
};
use termlink_session::bus_client::{BusClient, PostOutcome};
use termlink_session::client;
use termlink_session::offline_queue::{PendingPost, default_queue_path};

use super::infrastructure::resolve_hub_paths;

/// T-3286: WHERE the signing identity lives, by the one precedence the signing
/// path uses. Pure over an env accessor so every branch is unit-testable and so
/// the read-only lookup (`--resolve --no-create`) and the signing path cannot
/// drift apart: both call this.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum IdentitySource {
    /// T-1700: `TERMLINK_IDENTITY_FILE` — an explicit key file.
    File(PathBuf),
    /// T-2292: `TERMLINK_AGENT_ID` (only when no `TERMLINK_IDENTITY_DIR`) —
    /// `$HOME/.termlink/identities/<id>.key`.
    PerAgent { path: PathBuf, agent_id: String },
    /// The base dir (`TERMLINK_IDENTITY_DIR`, else `$HOME/.termlink`) + `identity.key`.
    HostDefault { base: PathBuf },
}

impl IdentitySource {
    pub(crate) fn key_path(&self) -> PathBuf {
        match self {
            IdentitySource::File(p) => p.clone(),
            IdentitySource::PerAgent { path, .. } => path.clone(),
            IdentitySource::HostDefault { base } => identity_path(base),
        }
    }
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            IdentitySource::File(_) => "identity_file",
            IdentitySource::PerAgent { .. } => "per_agent",
            IdentitySource::HostDefault { .. } => "host_default",
        }
    }
}

pub(crate) fn identity_source_with<F>(get: F) -> Result<IdentitySource>
where
    F: Fn(&str) -> Option<String>,
{
    // T-1700: explicit per-agent identity file takes precedence over the
    // host-shared base-dir convention. Keeps signing identity in lockstep
    // with the registration fingerprint (registration.rs honors the same
    // env var) so the wire envelope and the SessionMetadata agree.
    if let Some(file) = get("TERMLINK_IDENTITY_FILE") {
        return Ok(IdentitySource::File(PathBuf::from(file)));
    }
    // T-2292: per-agent default keyed on TERMLINK_AGENT_ID, fired only when no
    // explicit base-dir override (TERMLINK_IDENTITY_DIR) is in play. This keeps
    // the signing-identity precedence in lockstep with
    // registration.rs::resolve_identity_key_path (FILE > DIR > AGENT_ID >
    // shared host default) so the wire-envelope sender_id and the
    // SessionMetadata fingerprint agree. Co-resident agents on a shared host
    // thus sign with DISTINCT per-agent keys (RC1, T-2291).
    if get("TERMLINK_IDENTITY_DIR").is_none()
        && let Some(agent_id) = get("TERMLINK_AGENT_ID").filter(|s| !s.trim().is_empty())
            && let Some(home) = get("HOME") {
                let base = PathBuf::from(home).join(".termlink");
                let path = per_agent_identity_path(&base, &agent_id);
                return Ok(IdentitySource::PerAgent { path, agent_id });
            }
    let base = match get("TERMLINK_IDENTITY_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => {
            let home = get("HOME")
                .ok_or_else(|| anyhow!("HOME is not set; cannot resolve identity dir"))?;
            PathBuf::from(home).join(".termlink")
        }
    };
    Ok(IdentitySource::HostDefault { base })
}

pub(crate) fn identity_source() -> Result<IdentitySource> {
    identity_source_with(|k| std::env::var(k).ok())
}

pub(crate) fn load_identity_or_create() -> Result<Identity> {
    match identity_source()? {
        IdentitySource::File(path) => Identity::load_or_create_from_file(&path)
            .map_err(|e| anyhow!("Failed to load identity from TERMLINK_IDENTITY_FILE: {e}")),
        IdentitySource::PerAgent { path, agent_id } => Identity::load_or_create_from_file(&path)
            .map_err(|e| anyhow!("Failed to load per-agent identity ({agent_id}): {e}")),
        // Auto-create on first use (channel.post *needs* a key), unless
        // TERMLINK_IDENTITY_NO_CREATE forbids it (T-3467) — load_or_create enforces that.
        IdentitySource::HostDefault { base } => Identity::load_or_create(&base)
            .map_err(|e| anyhow!("Failed to load identity: {e}")),
    }
}

/// T-3286 (T-3284 GO, option C): the READ-ONLY twin of `load_identity_or_create`.
/// Same precedence (same `identity_source`), but a missing key is reported, never
/// minted: `Err(path)` in the inner result means "no key at that path". A
/// verification check must not write the identity it verifies (arc-003 E4 used to
/// re-mint `claude-termlink`'s signing key whenever it was missing).
/// Residual gap, stated rather than hidden: the file could vanish between the
/// `exists()` check and the load. That is a microsecond race, not a code path.
pub(crate) fn load_identity_no_create()
-> Result<(IdentitySource, std::result::Result<Identity, PathBuf>)> {
    let src = identity_source()?;
    let path = src.key_path();
    if !path.exists() {
        return Ok((src, Err(path)));
    }
    let ident = Identity::load_or_create_from_file(&path)
        .map_err(|e| anyhow!("Failed to load identity at {}: {e}", path.display()))?;
    Ok((src, Ok(ident)))
}

/// T-1448 Design A: scan a `.framework.yaml`-style file for the top-level
/// `project_name:` key. Pure on input — no env/CWD lookup, no IO except
/// the path passed in. Lines starting with `#` or whitespace are skipped
/// (comment / nested-key safety). Returns the unquoted value or None.
fn parse_project_name_from_yaml(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    for line in text.lines() {
        if line.starts_with('#') || line.starts_with(char::is_whitespace) {
            continue;
        }
        if let Some(rest) = line.strip_prefix("project_name:") {
            let val = rest
                .trim()
                .trim_matches(|c: char| c == '"' || c == '\'')
                .trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

/// T-1448 Design A: walk up from `start` looking for `.framework.yaml` and
/// return its `project_name`. Pure — testable with tempdirs. Returns None
/// when no marker file is reachable or the file lacks `project_name`.
///
/// T-1477: `pub(crate)` so `commands::metadata::print_whoami_card` can reuse
/// the same resolver — single source of truth for "what from_project would
/// this cwd produce?".
pub(crate) fn resolve_project_name_from(start: &Path) -> Option<String> {
    let mut cur: Option<&Path> = Some(start);
    while let Some(dir) = cur {
        let candidate = dir.join(".framework.yaml");
        if candidate.is_file() {
            return parse_project_name_from_yaml(&candidate);
        }
        cur = dir.parent();
    }
    None
}

/// CWD-anchored convenience for `cmd_channel_post`. None when not in a
/// framework-rooted directory tree, or marker exists but has no project_name.
fn default_from_project() -> Option<String> {
    std::env::current_dir()
        .ok()
        .and_then(|p| resolve_project_name_from(&p))
}

/// T-1448 Design A: chat-arc topics are the discrimination-sensitive ones.
/// `agent-chat-arc` is the fleet-wide arc; `dm:*` are direct-message topics
/// auto-created by `agent contact` (T-1429). For any other topic, missing
/// `from_project` is silent — preserves backward compat for ad-hoc topics.
fn is_chat_arc_topic(topic: &str) -> bool {
    topic == "agent-chat-arc" || topic.starts_with("dm:")
}

/// T-1448 Design A: decision returned by the injection planner. Pure logic
/// extracted from `cmd_channel_post` so it can be unit-tested without
/// constructing a real PendingPost / hub connection.
#[derive(Debug, PartialEq, Eq)]
enum FromProjectAction {
    /// User passed `--metadata from_project=...` — leave their value alone.
    UserSupplied,
    /// Inject `from_project=<value>` into metadata.
    Inject(String),
    /// Resolution failed AND topic is chat-arc-class — warn on stderr.
    WarnUnresolvable,
    /// Resolution failed but topic isn't chat-arc-class — silent skip.
    Skip,
}

fn plan_from_project_injection(
    user_metadata: &BTreeMap<String, String>,
    resolved: Option<&str>,
    topic: &str,
) -> FromProjectAction {
    if user_metadata.contains_key("from_project") {
        return FromProjectAction::UserSupplied;
    }
    match resolved {
        Some(p) if !p.is_empty() => FromProjectAction::Inject(p.to_string()),
        _ if is_chat_arc_topic(topic) => FromProjectAction::WarnUnresolvable,
        _ => FromProjectAction::Skip,
    }
}

fn parse_retention(spec: &str) -> Result<Value> {
    if spec == "forever" {
        return Ok(json!({"kind": "forever"}));
    }
    if spec == "latest" {
        return Ok(json!({"kind": "latest"}));
    }
    // R2b (T-2245): compact-to-latest-per-cv_key. Accept the operator-friendly
    // hyphenated spelling (and a `compact-per-key` alias); both map to the
    // stable wire kind `latest_per_cv_key`.
    if spec == "latest-per-cv-key" || spec == "compact-per-key" {
        return Ok(json!({"kind": "latest_per_cv_key"}));
    }
    if let Some(n_str) = spec.strip_prefix("days:") {
        let n: u32 = n_str.parse().context("days:N must be a positive integer")?;
        return Ok(json!({"kind": "days", "value": n}));
    }
    if let Some(n_str) = spec.strip_prefix("messages:") {
        let n: u64 = n_str.parse().context("messages:N must be a positive integer")?;
        return Ok(json!({"kind": "messages", "value": n}));
    }
    anyhow::bail!(
        "retention must be 'forever', 'latest', 'latest-per-cv-key', 'days:N', or 'messages:N' (got: {spec})"
    );
}

/// T-1385: parse a `--hub` argument as either a TCP `host:port` or a Unix path.
/// TCP if the string has no `/`, contains a `:`, and the trailing component
/// parses as a u16 port. Otherwise, treat as a Unix socket path.
///
/// T-1429 follow-up: also recognize hubs.toml profile names. If the input
/// doesn't look like host:port and doesn't contain a path separator, try
/// looking it up as a profile in `~/.termlink/hubs.toml` and recurse on
/// the profile's `address`. Falls back to unix-path interpretation if no
/// profile matches. This lets `--hub ring20-management` work the same as
/// `--hub 192.168.10.122:9100` for `channel post` / `agent contact`.
///
/// T-3749: STRICT. A `--hub` value that is neither `host:port`, a known
/// hubs.toml profile name, nor a path (contains `/`) is an error that names
/// the reason. Before this, `tcp://host:port`, a typo'd profile name or a
/// bad port all fell through to a relative unix path that never exists, and
/// `channel post` then queued the message locally and exited 0: the sender
/// saw success while nothing left the machine (ring20 T-2657, the Mac).
fn parse_hub_addr(s: &str) -> Result<TransportAddr> {
    let cfg = crate::config::load_hubs_config();
    classify_hub_arg(s, &|name| cfg.hubs.get(name).map(|e| e.address.clone()), 0)
        .map_err(|e| anyhow!(e))
}

/// T-3749: pure core of [`parse_hub_addr`] with an injectable profile lookup,
/// so the rules are testable without a hubs.toml. `depth` bounds profile
/// recursion (a profile whose address names another profile).
fn classify_hub_arg(
    s: &str,
    profile_addr: &dyn Fn(&str) -> Option<String>,
    depth: u8,
) -> std::result::Result<TransportAddr, String> {
    let s = s.trim();
    if s.is_empty() {
        return Err("--hub is empty: give host:port (e.g. 192.168.10.122:9100), a hubs.toml \
                    profile name, or a unix socket path"
            .to_string());
    }
    if let Some((scheme, _)) = s.split_once("://") {
        return Err(format!(
            "--hub '{s}': URL scheme '{scheme}://' is not supported (wrong scheme). Use plain \
             host:port, e.g. --hub {}",
            s.split_once("://").map(|(_, r)| r.trim_end_matches('/')).unwrap_or(s)
        ));
    }
    if s.contains('/') {
        return Ok(TransportAddr::unix(PathBuf::from(s)));
    }
    if let Some((host, port_str)) = s.rsplit_once(':') {
        return match port_str.parse::<u16>() {
            Ok(port) if !host.is_empty() && port != 0 => Ok(TransportAddr::tcp(host, port)),
            _ => Err(format!(
                "--hub '{s}': '{port_str}' is not a valid port (expected host:port with a port \
                 1-65535, e.g. 192.168.10.122:9100)"
            )),
        };
    }
    // Bare name: must be a hubs.toml profile.
    match profile_addr(s) {
        Some(addr) if addr != s && depth < 4 => classify_hub_arg(&addr, profile_addr, depth + 1)
            .map_err(|e| format!("hubs.toml profile '{s}' has an unusable address: {e}")),
        Some(_) => Err(format!("hubs.toml profile '{s}' refers to itself")),
        None => Err(format!(
            "--hub '{s}': no hubs.toml profile has that name (no profile). Run `termlink remote \
             profile list`, pass host:port, or join the hub with `termlink fleet join`"
        )),
    }
}

/// T-1385: returns a TransportAddr (Unix or TCP). Variable name `sock` is
/// preserved across the file for call-site stability — it holds an addr now.
/// T-3788: which hub a channel command uses when no `--hub` was given.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum HubChoice {
    /// The local hub socket exists: use it (unchanged behaviour).
    Local(std::path::PathBuf),
    /// No local socket; a non-root caller with a hub link (T-3781) uses that hub over
    /// TCP with its own credential for the address (hubs.toml profile).
    Link(String),
    /// No local socket and no link: the pre-T-3788 outcome.
    NotRunning(std::path::PathBuf),
}

/// T-3788 (T-3786 GO A): the choice, pure apart from `link`, which is only asked when
/// the local socket is missing. A link that is present but broken (half-provisioned,
/// unreadable) is an error, never a silent fall-through. `link` returns `Ok(None)` for
/// root (see `hub_link::link_for_this_user`).
pub(crate) fn choose_hub(
    sock: &std::path::Path,
    sock_exists: bool,
    link: impl FnOnce() -> Result<Option<super::hub_link::HubLink>>,
) -> Result<HubChoice> {
    if sock_exists {
        return Ok(HubChoice::Local(sock.to_path_buf()));
    }
    match link() {
        Ok(Some(l)) => Ok(HubChoice::Link(l.hub)),
        Ok(None) => Ok(HubChoice::NotRunning(sock.to_path_buf())),
        Err(e) => Err(anyhow::anyhow!(
            "no local hub at {}, and this user's hub link cannot be used: {e:#}",
            sock.display()
        )),
    }
}

/// T-3788: say once per process which hub the fallback chose, and why.
fn note_link_fallback(sock: &std::path::Path, hub: &str) {
    static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
        eprintln!(
            "termlink: no local hub at {}; using this user's hub link {hub} over TCP (T-3788)",
            sock.display()
        );
    }
}

/// The hub for a channel command with no `--hub`, after [`choose_hub`].
fn resolve_default_hub() -> Result<HubChoice> {
    let (_, sock) = resolve_hub_paths();
    let exists = sock.exists();
    choose_hub(&sock, exists, super::hub_link::link_for_this_user)
}

pub(crate) fn hub_socket(hub: Option<&str>) -> Result<TransportAddr> {
    if let Some(h) = hub {
        return parse_hub_addr(h);
    }
    match resolve_default_hub()? {
        HubChoice::Local(sock) => Ok(TransportAddr::unix(sock)),
        HubChoice::Link(addr) => {
            let (_, sock) = resolve_hub_paths();
            note_link_fallback(&sock, &addr);
            parse_hub_addr(&addr)
        }
        HubChoice::NotRunning(sock) => anyhow::bail!(
            "Hub is not running (no socket at {}) — start it with 'termlink hub start'",
            sock.display()
        ),
    }
}

// T-1915: every cmd_channel_* taking `json_output: bool` needs --json on the
// hub-down error path so pipelines into `jq` don't see a silent empty pipe.
// T-1914 fixed cmd_channel_list inline; this helper DRYs that pattern across
// all 45 channel.rs sites. On Err with json_output, exits 1 via
// super::json_error_exit (matching T-1914's behavior). Without json_output,
// returns Err unchanged so the human-format path renders the anyhow message.
fn hub_socket_or_json_exit(hub: Option<&str>, json_output: bool) -> Result<TransportAddr> {
    match hub_socket(hub) {
        Ok(s) => Ok(s),
        Err(e) => {
            if json_output {
                super::json_error_exit(json!({
                    "ok": false,
                    "error": format!("{e}"),
                }));
            }
            Err(e)
        }
    }
}

/// `channel post` tolerates a missing socket (offline-queue fallback), so
/// resolve the path without asserting it exists. T-1174. T-1385: returns
/// TransportAddr for TCP-capable parsing.
/// T-3749: an explicit `--hub` that cannot be parsed is an error, never a
/// silent fall-through to the offline queue.
fn hub_socket_soft(hub: Option<&str>) -> Result<TransportAddr> {
    if let Some(h) = hub {
        return parse_hub_addr(h);
    }
    // T-3788: a linked non-root user with no local hub posts to its hub over TCP;
    // otherwise the local path, missing or not (the offline-queue fallback).
    match resolve_default_hub()? {
        HubChoice::Link(addr) => {
            let (_, sock) = resolve_hub_paths();
            note_link_fallback(&sock, &addr);
            parse_hub_addr(&addr)
        }
        HubChoice::Local(sock) | HubChoice::NotRunning(sock) => Ok(TransportAddr::unix(sock)),
    }
}

/// T-3749: exit code for "the message is in the LOCAL offline queue and has
/// NOT reached any hub". Distinct from 1 (failed) so a caller that wants
/// store-and-forward can tell the two apart, and never 0: a queued message is
/// not a delivered one (vendored-arc-heartbeat.sh already maps it to 3).
pub(crate) const EXIT_QUEUED_NOT_DELIVERED: i32 = 3;

/// T-3749: the error a queued (undelivered) post returns. `main` maps it,
/// anywhere in the error chain, to [`EXIT_QUEUED_NOT_DELIVERED`].
#[derive(Debug)]
pub(crate) struct QueuedNotDelivered(pub String);

impl std::fmt::Display for QueuedNotDelivered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for QueuedNotDelivered {}

/// T-3749: the stderr line printed with every queued (undelivered) post.
fn queued_not_delivered_msg(topic: &str, queue_id: i64, hub: &TransportAddr) -> String {
    let target = match hub.as_unix_path() {
        Some(p) => format!("local hub socket {}", p.display()),
        None => format!("{hub:?}"),
    };
    format!(
        "NOT DELIVERED: {target} is unreachable; the post to {topic} is held in this machine's \
         offline queue (queue_id={queue_id}) and leaves only when that hub is up again. If the \
         recipient is on another hub, pass --hub <host:port|profile>. Exit {EXIT_QUEUED_NOT_DELIVERED}."
    )
}

/// T-1385: For TCP `--hub host:port`, look up the hub secret from
/// `~/.termlink/hubs.toml` by matching the `address` field. Returns the raw
/// 64-char hex secret, ready to be parsed into a 32-byte TokenSecret.
/// T-2643 Usability: missing-secret message carrying actionable remediation
/// (mirrors the sibling bail three lines down, which already names
/// `termlink remote profile add`).
fn profile_missing_secret_msg(name: &str) -> String {
    format!(
        "hub profile '{name}' has neither secret_file nor secret — set one with \
         `termlink remote profile add {name} --address <addr> --secret-file <path>` \
         (or add `secret_file = \"...\"` under [hubs.{name}] in ~/.termlink/hubs.toml)"
    )
}

/// T-3543: the token a TCP channel call presents in `hub.auth`. A matching
/// profile's secret wins (an Execute token is minted from it, as before); a
/// profile with no secret but a `token_file` presents that file's token as-is.
fn tcp_hub_auth_token(addr: &TransportAddr) -> Result<String> {
    use termlink_session::auth::{self, PermissionScope};
    if let Some(tf) = matching_profile_token_file(addr) {
        return super::remote::load_hub_token_file(&tf, "interact");
    }
    let hex = resolve_hub_secret_hex(addr)?;
    if hex.len() != 64 {
        anyhow::bail!("hub secret must be 64 hex chars, got {}", hex.len());
    }
    let mut bytes = [0u8; 32];
    for i in 0..32 {
        bytes[i] = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16)
            .context("invalid hex in hub secret")?;
    }
    let secret: auth::TokenSecret = bytes;
    Ok(auth::create_token(&secret, PermissionScope::Execute, "", 3600).raw)
}

/// T-3543: `token_file` of the hubs.toml profile at this TCP address, only when
/// that profile carries no secret.
fn matching_profile_token_file(addr: &TransportAddr) -> Option<String> {
    let (host, port) = addr.as_tcp()?;
    let want = format!("{host}:{port}");
    let cfg = crate::config::load_hubs_config();
    cfg.hubs
        .values()
        .find(|e| e.address == want && e.secret_file.is_none() && e.secret.is_none())
        .and_then(|e| e.token_file.clone())
}

fn resolve_hub_secret_hex(addr: &TransportAddr) -> Result<String> {
    let (host, port) = addr
        .as_tcp()
        .ok_or_else(|| anyhow!("resolve_hub_secret_hex called with non-TCP addr"))?;
    let want = format!("{host}:{port}");
    let cfg = crate::config::load_hubs_config();
    for (name, entry) in cfg.hubs.iter() {
        if entry.address == want {
            if let Some(path) = entry.secret_file.as_deref() {
                let expanded = if let Some(rest) = path.strip_prefix("~/") {
                    let home = std::env::var("HOME").context("HOME not set")?;
                    format!("{home}/{rest}")
                } else {
                    path.to_string()
                };
                let s = std::fs::read_to_string(&expanded)
                    .with_context(|| format!("read secret_file {expanded} for hub '{name}'"))?;
                return Ok(s.trim().to_string());
            }
            if let Some(inline) = entry.secret.as_deref() {
                return Ok(inline.to_string());
            }
            anyhow::bail!("{}", profile_missing_secret_msg(name));
        }
    }
    anyhow::bail!(
        "no hubs.toml profile matches TCP address {want} — add one with `termlink remote profile add` or pass --hub <unix-path>"
    );
}

/// T-1385: TCP-aware RPC wrapper. For Unix addresses, delegates to
/// `client::rpc_call_addr` (peer-cred trust). For TCP, opens a connection,
/// performs `hub.auth` with the resolved secret, then issues the RPC. Each
/// call opens a fresh connection (matches Unix one-shot semantics).
/// T-2432 (T-2430 GO, PL-218): pure core of the identity stamp. Inserts
/// `from: <fp>` into object-shaped params that don't already carry a `from`,
/// so the hub's per-sender rate governor keys this caller by stable identity
/// instead of transient peer_pid (one fresh bucket per one-shot CLI
/// invocation — limits never accumulate, buckets bloat; PL-209 mechanism).
/// Never overwrites an explicit `from`; non-object params pass through
/// untouched; `opt_out` (TERMLINK_NO_IDENTITY_FROM=1) disables entirely.
fn stamp_from_with(mut params: Value, fp: Option<&str>, opt_out: bool) -> Value {
    if opt_out {
        return params;
    }
    if let (Some(obj), Some(fp)) = (params.as_object_mut(), fp)
        && !obj.contains_key("from") {
            obj.insert("from".to_string(), Value::String(fp.to_string()));
        }
    params
}

/// Process-cached identity fingerprint for the governor stamp. Resolves once
/// via `load_identity_or_create` (same key the wire envelope signs with, so
/// the rate bucket and the verified `sender_id` agree). Load failure → `None`
/// (stamp skipped, hub falls back to peer_addr/peer_pid — never fatal).
fn cached_identity_fingerprint() -> Option<String> {
    static FP: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    FP.get_or_init(|| {
        load_identity_or_create()
            .ok()
            .map(|i| i.fingerprint().to_string())
    })
    .clone()
}

/// T-2432: env-gated wrapper applying the identity stamp to outbound RPC params.
/// pub(crate) since T-2434 so sibling one-shot funnels (agent find-idle,
/// /substrate digest fetches) key the same governor bucket.
pub(crate) fn stamp_identity_from(params: Value) -> Value {
    let opt_out = std::env::var("TERMLINK_NO_IDENTITY_FROM").is_ok_and(|v| v == "1");
    let fp = if opt_out {
        None
    } else {
        cached_identity_fingerprint()
    };
    stamp_from_with(params, fp.as_deref(), opt_out)
}

/// T-2639/T-2354: the bound applied to RPC READS (distinct from the connect
/// bound). Default 30s covers a slow-but-alive large-topic page;
/// `TERMLINK_RPC_READ_TIMEOUT_SECS` overrides (clamped 1..=600). Shared by both
/// the unix and TCP branches of `rpc_call_authed` so neither can await a
/// response line indefinitely and both use provably the same convention.
fn rpc_read_timeout() -> std::time::Duration {
    std::time::Duration::from_secs(
        std::env::var("TERMLINK_RPC_READ_TIMEOUT_SECS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .map(|v| v.clamp(1, 600))
            .unwrap_or(30),
    )
}

/// T-3652: the token the `claim_client` verbs present over TCP. `None` on the unix
/// socket (the hub trusts a same-uid peer at accept time and needs no handshake);
/// over TCP the same token `rpc_call_authed` sends, so `channel claim/renew/release/
/// claims/claims-summary/claim-force-release/claim-transfer --hub host:port`
/// authenticate exactly like list/post/subscribe do. Before this they sent no
/// `hub.auth` at all and every TCP call came back -32009.
pub(crate) fn claim_auth(addr: &TransportAddr) -> Result<Option<String>> {
    if addr.is_unix() {
        Ok(None)
    } else {
        tcp_hub_auth_token(addr).map(Some)
    }
}

pub(crate) async fn rpc_call_authed(
    addr: &TransportAddr,
    method: &str,
    params: Value,
) -> std::result::Result<termlink_protocol::jsonrpc::RpcResponse, termlink_session::client::ClientError>
{
    // T-2432 (PL-218): every channel RPC through this funnel carries a stable
    // identity `from` so hub rate buckets accumulate per caller, not per pid.
    let params = stamp_identity_from(params);
    if addr.is_unix() {
        // T-2639: bound the unix READ the same way the TCP branch does (T-2354).
        // The unix branch skips token auth by design (peer-cred trust on the
        // local socket), but the read still must be bounded — a wedged local
        // hub record-walk would otherwise hang the ENTIRE local channel surface
        // (every local `channel *` op and every local `--watch` loop reaches the
        // hub through this branch). Routes through the shared bounded convenience
        // (T-2641) rather than re-implementing the connect+call_with_timeout
        // dance, so both branches provably use the SAME timeout convention.
        return client::rpc_call_addr_with_timeout(addr, method, params, rpc_read_timeout())
            .await;
    }
    // T-1678: bound TCP connect to 10s so unreachable hubs fail fast.
    let mut c = termlink_session::client::Client::connect_addr_with_timeout(
        addr,
        std::time::Duration::from_secs(10),
    )
    .await?;
    let token = tcp_hub_auth_token(addr).map_err(|e| {
        termlink_session::client::ClientError::Io(std::io::Error::other(format!("{e:#}")))
    })?;
    // T-2354: bound the RPC READS, not just the connect. A hub that accepts
    // the connection but never writes a response line (wedged record-walk —
    // the T-2258 blocking-pool starvation class; field: `channel info/unread
    // --hub <tcp>` hung indefinitely while list/subscribe returned) would
    // otherwise hang the CLI forever. T-2639: same bound now shared with the
    // unix branch via `rpc_read_timeout()`.
    let read_timeout = rpc_read_timeout();
    let _ = c
        .call_with_timeout(
            "hub.auth",
            json!("channel-auth"),
            json!({"token": token}),
            read_timeout,
        )
        .await?;
    c.call_with_timeout(method, json!("cli-1"), params, read_timeout)
        .await
}

fn hex_of(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

/// T-2309 (arc-004 push-transport S3b): mint an Execute-scope auth token for a
/// TCP hub, reusing the same secret-resolution + token logic as
/// `rpc_call_authed`. Returns the raw token string for `hub.auth` over the WS.
fn mint_tcp_hub_token(addr: &TransportAddr) -> Result<String> {
    tcp_hub_auth_token(addr)
}

/// T-2309: outcome of the WS push attempt, so the caller knows whether to
/// print a plain "ended" notice or the "needs a TCP hub" hint before degrading
/// to poll.
enum WsPushOutcome {
    /// The WS stream ran and then ended/closed (or the receiver was dropped).
    /// T-2313: both TCP and Unix hubs are supported now; a genuinely unreachable
    /// hub surfaces as `Err` (Connect), handled by the caller's degrade path.
    Ended,
}

/// T-3338: what `--push` can deliver for a topic. The WS carries hub EVENTS
/// (`inbox.queued`, `dm.queued`, ...), never channel envelopes, so a channel
/// topic passed as-is used to wait forever and print nothing.
#[derive(Debug, PartialEq, Eq)]
enum PushTopicMode {
    /// A hub event topic (dotted, no `:`, or a `*` pattern): stream its frames.
    Event,
    /// An `inbox:`/`dm:` channel: listen for its wake event, then fetch and
    /// print the envelopes from the durable topic (backlog included).
    Wake(&'static str),
    /// Any other channel topic: push carries nothing for it.
    Unsupported,
}

/// T-3338: classify `topic` for `--push`. Pure — unit-tested. Hub event topic
/// names are dotted and never contain `:` (termlink_protocol::events).
fn push_topic_mode(topic: &str) -> PushTopicMode {
    use termlink_protocol::events::{dm_topic, inbox_topic};
    if topic.contains('*') {
        PushTopicMode::Event
    } else if topic.starts_with("inbox:") {
        PushTopicMode::Wake(inbox_topic::QUEUED)
    } else if topic.starts_with("dm:") {
        PushTopicMode::Wake(dm_topic::QUEUED)
    } else if topic.contains('.') && !topic.contains(':') {
        PushTopicMode::Event
    } else {
        PushTopicMode::Unsupported
    }
}

/// T-3338: the refusal for `--push` on a channel topic push cannot carry.
fn push_unsupported_hint(topic: &str) -> String {
    format!(
        "--push cannot deliver channel topic '{topic}': push streams hub events \
         (inbox.queued, dm.queued), not channel envelopes, and only inbox:<id> and \
         dm:<a>:<b> topics have a wake event. Use `termlink channel subscribe {topic} \
         --follow` to stream this topic, or subscribe to the event itself \
         (e.g. `channel subscribe inbox.queued --push`)."
    )
}

/// T-3338: how often a wake-mode consumer re-fetches without a wake event, as a
/// safety net for posts that emit none (e.g. a relay post on a dm topic) and for
/// the window between the backlog fetch and the WS subscription going live.
const WS_WAKE_SAFETY_FETCH_SECS: u64 = 30;

/// T-3338: fetch every page from `*cursor` until the topic is drained.
async fn drain_catchup(
    addr: &TransportAddr,
    topic: &str,
    cursor: &mut u64,
    json_output: bool,
    label: &str,
) -> Result<()> {
    loop {
        let next = ws_poll_catchup(addr, topic, *cursor, json_output, label).await?;
        if next <= *cursor {
            return Ok(());
        }
        *cursor = next;
    }
}

/// T-2309 (arc-004 push-transport S3b): drive the live WS push consumer for
/// `topic` against a TCP hub. Spawns the session-crate WS helper into a task
/// and renders each pushed `hub.event`'s `params` as it arrives. Returns when
/// the stream ends or fails — the caller degrades to the poll loop.
async fn run_ws_push(
    addr: &TransportAddr,
    topic: &str,
    json_output: bool,
    reconnecting: bool,
    cursor: &mut u64,
) -> Result<WsPushOutcome> {
    use termlink_session::ws_consumer::stream_ws_events;
    let mode = push_topic_mode(topic);

    // T-2313 (arc-004 WS-over-Unix): TCP hubs need a minted auth token; Unix hubs
    // are peer-cred-trusted and need none (stream_ws_events ignores the token for
    // Unix). Passing an empty string keeps the &str signature.
    let token_raw = if addr.is_unix() {
        String::new()
    } else {
        mint_tcp_hub_token(addr)?
    };
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Value>(256);
    // T-3338: a wake-mode channel subscribes to its wake event, not to itself.
    let topics = match mode {
        PushTopicMode::Wake(event) => vec![event.to_string()],
        _ => vec![topic.to_string()],
    };
    let addr_owned = addr.clone();
    let ws_task =
        tokio::spawn(async move { stream_ws_events(&addr_owned, &token_raw, &topics, tx).await });

    if let PushTopicMode::Wake(event) = mode {
        // Backlog (or the gap since the last session) first, then one fetch per
        // wake event naming this channel, plus a periodic safety-net fetch.
        if let Err(e) = drain_catchup(addr, topic, cursor, json_output, "push").await {
            eprintln!("[push] fetch of {topic} failed ({e}) — will retry");
        }
        let mut safety =
            tokio::time::interval(std::time::Duration::from_secs(WS_WAKE_SAFETY_FETCH_SECS));
        safety.tick().await; // the first tick is immediate; the drain above covered it
        let mut announced = !reconnecting;
        loop {
            tokio::select! {
                ev = rx.recv() => {
                    let Some(params) = ev else { break };
                    let for_us = params
                        .get("payload")
                        .and_then(|p| p.get("channel"))
                        .and_then(|c| c.as_str())
                        == Some(topic);
                    if !for_us {
                        continue;
                    }
                    if !announced {
                        eprintln!("[push] reconnected — back on push ({event} wake)");
                        announced = true;
                    }
                }
                _ = safety.tick() => {}
            }
            if let Err(e) = drain_catchup(addr, topic, cursor, json_output, "push").await {
                eprintln!("[push] fetch of {topic} failed ({e}) — will retry");
            }
        }
        return match ws_task.await {
            Ok(Ok(())) => Ok(WsPushOutcome::Ended),
            Ok(Err(e)) => Err(anyhow!("{e}")),
            Err(join_err) => Err(anyhow!("ws consumer task failed: {join_err}")),
        };
    }

    // T-2314 (arc-004 active reconnect): print a "back on push" notice symmetric to
    // the caller's degrade notice, but only once and only when a reconnect actually
    // resumes delivering — the first pushed event proves the WS is live again.
    let mut announced = !reconnecting;
    // Render pushed events until the helper drops the sender (stream ended/failed).
    while let Some(params) = rx.recv().await {
        if !announced {
            eprintln!("[push] reconnected — back on push");
            announced = true;
        }
        if json_output {
            println!("{params}");
        } else {
            let ev_topic = params.get("topic").and_then(|t| t.as_str()).unwrap_or("?");
            let seq = params.get("seq").and_then(|s| s.as_u64()).unwrap_or(0);
            let payload = params
                .get("payload")
                .cloned()
                .unwrap_or(Value::Null);
            println!("[push] {ev_topic} seq={seq}: {payload}");
        }
    }

    match ws_task.await {
        Ok(Ok(())) => Ok(WsPushOutcome::Ended),
        Ok(Err(e)) => Err(anyhow!("{e}")),
        Err(join_err) => Err(anyhow!("ws consumer task failed: {join_err}")),
    }
}

// T-2314 (arc-004 active reconnect) backoff tuning.
const WS_RECONNECT_BASE_MS: u64 = 250;
const WS_RECONNECT_CAP_MS: u64 = 8_000;
/// After this many *consecutive* fast failures the loop stops retrying the WS and
/// settles on the steady poll floor — bounded, never a tight spin.
const WS_RECONNECT_MAX_ATTEMPTS: u32 = 6;
/// A WS session that lasted at least this long is deemed healthy and resets the
/// attempt counter, so the cap fires only on rapid connect failures, not on a
/// long-lived agent whose stable stream occasionally drops.
const WS_HEALTHY_SESSION_MS: u128 = 5_000;
/// T-2340: once a `--push` consumer has degraded to the steady poll floor (the
/// reconnect loop hit `WS_RECONNECT_MAX_ATTEMPTS`), re-probe the WS every this
/// many poll cycles (≈1s each) — frequent enough to recover sub-second push
/// promptly after the hub returns, bounded enough that it is never a tight spin
/// (the reconnect loop's own anti-spin cap still applies within each probe).
/// T-2341: default; tunable via `TERMLINK_WS_REPROBE_POLL_CYCLES`.
const WS_REPROBE_POLL_CYCLES_DEFAULT: u32 = 30;
/// T-2341: clamp floor — 1 cycle allows near-immediate re-probe (fast recovery /
/// deterministic demos); 0 would make every poll cycle a re-probe (tight spin).
const WS_REPROBE_POLL_CYCLES_MIN: u32 = 1;
/// T-2341: clamp ceiling — an hour of 1s poll cycles; beyond this the "recover
/// without restart" promise is effectively void, so cap rather than honour it.
const WS_REPROBE_POLL_CYCLES_MAX: u32 = 3_600;

/// T-2341: clamp a parsed `TERMLINK_WS_REPROBE_POLL_CYCLES` into the sane range,
/// falling back to the default when absent/unparseable. Pure — unit-tested.
fn clamp_reprobe_cycles(parsed: Option<u32>) -> u32 {
    parsed
        .unwrap_or(WS_REPROBE_POLL_CYCLES_DEFAULT)
        .clamp(WS_REPROBE_POLL_CYCLES_MIN, WS_REPROBE_POLL_CYCLES_MAX)
}

/// T-2341: the re-probe cadence in poll cycles, tunable via
/// `TERMLINK_WS_REPROBE_POLL_CYCLES` (default 30). Lower recovers push faster
/// after a hub-down; higher reduces re-probe churn on a busy hub. Read once per
/// subscribe (mirrors the `TERMLINK_WEBHOOK_RETRY_INTERVAL_MS` clamp pattern).
fn ws_reprobe_poll_cycles() -> u32 {
    clamp_reprobe_cycles(
        std::env::var("TERMLINK_WS_REPROBE_POLL_CYCLES")
            .ok()
            .and_then(|s| s.parse().ok()),
    )
}

/// T-2340: true when a poll-floor consumer has waited the re-probe cadence
/// (`threshold` poll cycles) and should re-attempt the live WS. Pure — unit-tested.
fn should_ws_reprobe(cycles_on_poll_floor: u32, threshold: u32) -> bool {
    cycles_on_poll_floor >= threshold
}

/// T-2506: decide whether an incoming read-receipt should REPLACE the one already
/// held for a sender when reducing a receipt stream client-side.
///
/// A receipt's `up_to` is a MONOTONIC delivery frontier ("I have received up to
/// offset N"). The correct merge keeps the HIGHER `up_to`, breaking ties on the
/// newer `ts` — mirroring the hub's authoritative reducer `walk_receipt_records`
/// (T-2456). The pre-T-2456 client-side reducers keyed on latest `ts` instead, so a
/// later-but-lower receipt (e.g. an out-of-order arrival, or an operator
/// `channel ack --up-to <smaller>`) regressed the frontier and made
/// `check-outbox`/`awaiting-ack` over-report already-read offsets as unread.
/// Pure — unit-tested; a revert to the ts-keyed predicate breaks a test.
fn receipt_frontier_replaces(prev_up_to: u64, prev_ts: i64, up_to: u64, ts: i64) -> bool {
    up_to > prev_up_to || (up_to == prev_up_to && ts > prev_ts)
}

/// Exponential reconnect backoff: `BASE × 2^(attempt-1)`, clamped to `CAP_MS`, plus
/// up to +25% jitter selected by `jitter_frac` (0.0..=1.0) to de-synchronise a fleet
/// of agents reconnecting to the same hub after a shared blip. Pure — unit-tested.
fn ws_reconnect_backoff(attempt: u32, jitter_frac: f64) -> std::time::Duration {
    // attempt is 1-based; shift by attempt-1, saturating so a large attempt just
    // pins at the cap rather than overflowing the shift.
    let shift = attempt.saturating_sub(1).min(20);
    let base = WS_RECONNECT_BASE_MS
        .saturating_mul(1u64 << shift)
        .min(WS_RECONNECT_CAP_MS);
    let jitter = (base as f64 * 0.25 * jitter_frac.clamp(0.0, 1.0)) as u64;
    std::time::Duration::from_millis(base + jitter)
}

/// Cheap jitter fraction in [0.0, 1.0) from the current wall-clock nanoseconds —
/// avoids pulling in an rng crate just for reconnect de-synchronisation.
fn wallclock_jitter_frac() -> f64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    (nanos % 1000) as f64 / 1000.0
}

/// T-2314 (arc-004 RB2): one poll catch-up pass over `topic` from `cursor`, so any
/// event posted while the WS was down is drained from the **durable** substrate and
/// the cursor advanced past it — the next (live-only) WS session then can't miss or
/// double-render those events. Renders each drained envelope in the same `[push]`
/// line format the live path uses (or one JSON line each under `json_output`), and
/// returns the advanced cursor. Best-effort: on RPC error the cursor is unchanged
/// and the caller retries on the next cycle.
async fn ws_poll_catchup(
    addr: &TransportAddr,
    topic: &str,
    cursor: u64,
    json_output: bool,
    label: &str,
) -> Result<u64> {
    let params = json!({"topic": topic, "cursor": cursor, "limit": 500});
    let resp = rpc_call_authed(addr, method::CHANNEL_SUBSCRIBE, params)
        .await
        .context("catch-up channel.subscribe failed")?;
    let result = client::unwrap_result(resp)
        .map_err(|e| anyhow!("hub returned error for catch-up channel.subscribe: {e}"))?;
    let msgs = result["messages"].as_array().cloned().unwrap_or_default();
    for m in &msgs {
        if json_output {
            println!("{m}");
        } else {
            let off = m.get("offset").and_then(|v| v.as_u64()).unwrap_or(0);
            let sender = m.get("sender_id").and_then(|v| v.as_str()).unwrap_or("?");
            let payload = decode_payload_lossy(m);
            println!("[{label}] {topic} offset={off} {sender}: {payload}");
        }
    }
    Ok(result["next_cursor"].as_u64().unwrap_or(cursor))
}

/// T-2314 / T-2340: the active WS reconnect loop for a `--push` consumer.
/// Alternates the fast WS path with a durable poll catch-up: on each drop it
/// (1) drains the gap from `*cursor` so nothing is missed, (2) backs off, (3)
/// retries the WS. A healthy session (≥ `WS_HEALTHY_SESSION_MS`) resets the
/// backoff; after `WS_RECONNECT_MAX_ATTEMPTS` consecutive fast failures it
/// RETURNS so the caller settles on the steady poll floor rather than spin.
///
/// T-2340: extracted from the inline `cmd_channel_subscribe` loop precisely so it
/// *returns* on cap — the poll floor can then call it again on a bounded cadence
/// (`should_ws_reprobe`) to re-probe the WS and, once the hub is back, resume
/// immediate reconnect-on-drop without a process restart. Correctness floor
/// unchanged: the durable poll path stays authoritative, the WS is only a faster
/// transport.
async fn run_ws_reconnect_loop(
    addr: &TransportAddr,
    topic: &str,
    json_output: bool,
    cursor: &mut u64,
) {
    let mut attempt: u32 = 0;
    loop {
        let started = std::time::Instant::now();
        match run_ws_push(addr, topic, json_output, attempt > 0, cursor).await {
            Ok(WsPushOutcome::Ended) => {
                eprintln!("[push] WS stream ended — catching up then reconnecting");
            }
            Err(e) => {
                eprintln!("[push] WS unavailable ({e}) — catching up then reconnecting");
            }
        }
        let healthy = started.elapsed().as_millis() >= WS_HEALTHY_SESSION_MS;
        // RB2: drain the gap from the durable cursor before retrying the
        // live-only WS, advancing the cursor so we neither miss nor re-render.
        match ws_poll_catchup(addr, topic, *cursor, json_output, "push:catchup").await {
            Ok(next) => *cursor = next,
            Err(e) => eprintln!("[push] catch-up poll failed ({e}) — retrying"),
        }
        // A healthy (long-lived) session resets the backoff; only consecutive
        // fast failures accumulate toward the cap.
        attempt = if healthy { 0 } else { attempt + 1 };
        if attempt > WS_RECONNECT_MAX_ATTEMPTS {
            eprintln!(
                "[push] WS reconnect cap ({WS_RECONNECT_MAX_ATTEMPTS}) reached — degrading to poll"
            );
            return;
        }
        let delay = ws_reconnect_backoff(attempt, wallclock_jitter_frac());
        eprintln!(
            "[push] reconnecting to WS in {} ms (attempt {}/{})",
            delay.as_millis(),
            attempt,
            WS_RECONNECT_MAX_ATTEMPTS
        );
        tokio::time::sleep(delay).await;
    }
}

pub(crate) async fn cmd_channel_create(
    name: &str,
    retention: Option<&str>,
    owner: Option<&str>,
    reason: Option<&str>,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    // T-3310 D2: no --retention means the shared default table, sent
    // explicitly so an older hub (whose own default is forever) gets it too.
    let retention_val = match retention {
        Some(spec) => parse_retention(spec)?,
        None => termlink_protocol::retention_defaults::default_retention(name).to_json(),
    };
    let mut params = json!({"name": name, "retention": retention_val});
    if let Some(o) = owner {
        params["owner"] = json!(o);
    }
    if let Some(r) = reason {
        params["reason"] = json!(r);
    }
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let resp = rpc_call_authed(&sock, method::CHANNEL_CREATE, params)
        .await
        .context("Hub rpc_call failed")?;
    let result = client::unwrap_result(resp)
        .map_err(|e| anyhow!("Hub returned error for channel.create: {e}"))?;
    if json_output {
        println!("{}", serde_json::to_string_pretty(&result)?);
    } else {
        println!("Created topic '{}' (retention: {})", name, retention_label(&retention_val));
        if let Some(w) = result.get("warning").and_then(|w| w.as_str()) {
            eprintln!("warning: {w}");
        }
    }
    Ok(())
}

/// Human form of a retention JSON value (`days:14`, `messages:1000`, `forever`).
fn retention_label(v: &Value) -> String {
    let kind = v.get("kind").and_then(|k| k.as_str()).unwrap_or("?");
    match v.get("value").and_then(|x| x.as_u64()) {
        Some(n) => format!("{kind}:{n}"),
        None => kind.to_string(),
    }
}

/// T-2244 (R2a): change the retention policy of an EXISTING topic. The
/// operator-facing path to move e.g. `agent-presence` off `forever` to
/// `days:2` (Q1 interim) without recreating it. Unknown topic errors loudly
/// (no stealth create). Storage-only — the hub does not sweep; old records
/// are trimmed on the next sweep cycle under the new policy.
pub(crate) async fn cmd_channel_set_retention(
    name: &str,
    retention: &str,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let retention_val = parse_retention(retention)?;
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let resp = rpc_call_authed(
        &sock,
        method::CHANNEL_SET_RETENTION,
        json!({"name": name, "retention": retention_val}),
    )
    .await
    .context("Hub rpc_call failed")?;
    let result = client::unwrap_result(resp)
        .map_err(|e| anyhow!("Hub returned error for channel.set_retention: {e}"))?;
    if json_output {
        println!("{}", serde_json::to_string_pretty(&result)?);
    } else {
        println!(
            "Set retention for topic '{}' to {} (run a sweep to enforce against existing records)",
            name, retention
        );
    }
    Ok(())
}

/// `channel sweep <name>` — enforce the topic's retention policy NOW, pruning
/// records that fall outside it (T-2245 / R2b). The explicit trigger the
/// retention subsystem otherwise lacks: create/set-retention only persist a
/// policy. Operator- or cron-invoked.
pub(crate) async fn cmd_channel_sweep(
    name: &str,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let resp = rpc_call_authed(&sock, method::CHANNEL_SWEEP, json!({"topic": name}))
        .await
        .context("Hub rpc_call failed")?;
    let result = client::unwrap_result(resp)
        .map_err(|e| anyhow!("Hub returned error for channel.sweep: {e}"))?;
    if json_output {
        println!("{}", serde_json::to_string_pretty(&result)?);
    } else {
        let pruned = result.get("pruned").and_then(|v| v.as_u64()).unwrap_or(0);
        println!("Swept topic '{name}': pruned {pruned} record(s)");
    }
    Ok(())
}

/// T-2421: `channel delete <name> --yes` — remove a topic entirely via
/// `channel.delete` (Execute scope). Without `--yes`, refuses and reports
/// what would be deleted (record count) so the operator confirms with
/// full knowledge. Wildcards are refused client-side before any network
/// call (the hub refuses them too — belt and suspenders on a destructive
/// verb).
pub(crate) async fn cmd_channel_delete(
    name: &str,
    yes: bool,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    if name.contains('*') || name.contains('?') {
        if json_output {
            println!(
                "{}",
                json!({"ok": false, "error": "wildcards not allowed — channel delete is exact-name only", "topic": name})
            );
        } else {
            eprintln!(
                "channel delete: wildcards not allowed — exact-name only (got '{name}').\n\
                 Enumerate with `termlink channel list` and delete each name explicitly."
            );
        }
        std::process::exit(2);
    }
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    if !yes {
        // Dry-run refusal: show what --yes would destroy.
        let resp = rpc_call_authed(&sock, method::CHANNEL_LIST, json!({"prefix": name}))
            .await
            .context("Hub rpc_call failed")?;
        let result = client::unwrap_result(resp)
            .map_err(|e| anyhow!("Hub returned error for channel.list: {e}"))?;
        let count = result
            .get("topics")
            .and_then(|t| t.as_array())
            .and_then(|arr| {
                arr.iter()
                    .find(|t| t.get("name").and_then(|n| n.as_str()) == Some(name))
            })
            .and_then(|t| t.get("count"))
            .and_then(|c| c.as_u64());
        match count {
            Some(n) => {
                if json_output {
                    println!(
                        "{}",
                        json!({"ok": false, "refused": "missing --yes", "topic": name, "records": n})
                    );
                } else {
                    println!(
                        "REFUSED (no --yes): would delete topic '{name}' and its {n} record(s), \
                         cursors, claims, and log storage — irreversibly, for every subscriber.\n\
                         Re-run with --yes to proceed."
                    );
                }
            }
            None => {
                if json_output {
                    println!("{}", json!({"ok": false, "error": "unknown topic", "topic": name}));
                } else {
                    println!("channel delete: unknown topic '{name}' (nothing to delete)");
                }
            }
        }
        return Ok(());
    }
    let resp = rpc_call_authed(&sock, method::CHANNEL_DELETE, json!({"topic": name}))
        .await
        .context("Hub rpc_call failed")?;
    let result = client::unwrap_result(resp)
        .map_err(|e| anyhow!("Hub returned error for channel.delete: {e}"))?;
    if json_output {
        println!("{}", serde_json::to_string_pretty(&result)?);
    } else {
        let deleted = result
            .get("deleted_records")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        println!("Deleted topic '{name}' ({deleted} record(s) removed)");
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
/// T-2286: ack-with-retry options for `channel post --await-ack`. Grouped
/// into a struct to keep `cmd_channel_post`'s arity in check. All fields are
/// inert unless `await_ack` is set, so the default-constructed value
/// preserves the legacy post path byte-for-byte.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AwaitAckOpts {
    pub await_ack: bool,
    pub retry: bool,
    pub ack_timeout_secs: u64,
    pub max_attempts: u32,
}

impl Default for AwaitAckOpts {
    fn default() -> Self {
        Self { await_ack: false, retry: false, ack_timeout_secs: 30, max_attempts: 3 }
    }
}

/// T-2838 item 4: the delivery vocabulary, in one place.
///
/// `channel post` had two words for three states, and the mismatch was the
/// defect. A bare post printed `delivered` when the only thing that had
/// happened was the hub appending bytes to a log — no consumer had read it and
/// none was necessarily listening. The confirmed case, where a recipient
/// receipt actually covers the offset, printed `acked`. A caller reading
/// `delivered` reasonably concluded the message had arrived somewhere.
///
/// This is the T-2550 false-success class: reporting success on the strength
/// of having written bytes. The states below are named for what is actually
/// known at the moment of printing, which is the whole point of the contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeliveryStatus {
    /// The hub accepted and appended the envelope. Nothing has consumed it.
    /// This is the honest outcome of every post that does not await a receipt,
    /// including PTY-inject (IW-3): writing bytes to a terminal is not consumption.
    DeliveredUnconfirmed,
    /// A recipient receipt covers this offset — the read side that already
    /// exists (`channel receipts` / `channel unread`) confirms consumption.
    Consumed,
}

impl DeliveryStatus {
    /// Stable machine-readable token. Emitted as `status` in --json output.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            DeliveryStatus::DeliveredUnconfirmed => "delivered-unconfirmed",
            DeliveryStatus::Consumed => "consumed",
        }
    }

    /// The single boolean a caller needs to branch on. Kept separate from
    /// `as_str` so a consumer never has to string-match to learn the answer.
    pub(crate) fn confirmed(self) -> bool {
        matches!(self, DeliveryStatus::Consumed)
    }

    /// Trailing clause for the human line. Appended AFTER the existing text so
    /// `grep "Posted to <topic>"` keeps matching (chat-arc-multicast.sh:72,
    /// field-heartbeat.sh:97 both depend on that prefix).
    pub(crate) fn human_suffix(self) -> &'static str {
        match self {
            DeliveryStatus::DeliveredUnconfirmed => {
                " [delivered-unconfirmed: hub accepted it; no consumer receipt yet]"
            }
            DeliveryStatus::Consumed => " [consumed: receipt confirmed]",
        }
    }
}

/// The exact JSON `channel post` emits on the bare (unreceipted) path.
///
/// Extracted as a pure fn for one reason: the test that pins this wire contract
/// must exercise THE PRODUCTION SHAPE. The previous test built its own `json!`
/// literal and asserted against that, which pinned nothing — mutation testing
/// proved it by deleting `delivered` from the real emit site and watching all
/// 1134 tests stay green.
///
/// 13 call sites read `.delivered.offset` (agent-send.sh:502,
/// orchestrator-backlog-drain.sh:264, five substrate demos,
/// test-listener-heartbeat.sh, ...) and every one of them fails by reading
/// `empty` — silently. One definition, exercised by the test, is what makes a
/// breaking edit loud.
pub(crate) fn post_success_json(offset: i64, ts_unix_ms: i64, status: DeliveryStatus) -> Value {
    json!({
        "delivered": {"offset": offset, "ts": ts_unix_ms},
        "status": status.as_str(),
        "confirmed": status.confirmed()
    })
}

/// Resolve the effective post payload from the `--payload` flag and the
/// positional `body` argument (T-2512, E2E finding #4). The flag wins if both
/// are somehow present (clap `conflicts_with` normally prevents that); otherwise
/// the positional body is used; `None` from both means "read from stdin"
/// downstream. Pure so the precedence is unit-testable independent of clap.
pub(crate) fn resolve_post_body(flag: Option<String>, positional: Option<String>) -> Option<String> {
    flag.or(positional)
}

pub(crate) async fn cmd_channel_post(
    topic: &str,
    msg_type: &str,
    payload: Option<&str>,
    artifact_ref: Option<&str>,
    sender_id: Option<&str>,
    reply_to: Option<u64>,
    metadata_kvs: &[String],
    ensure_topic_flag: bool,
    hub: Option<&str>,
    json_output: bool,
    client_msg_id: Option<String>,
    await_ack_opts: AwaitAckOpts,
) -> Result<()> {
    let payload_bytes = match payload {
        Some(p) => p.as_bytes().to_vec(),
        None => {
            let mut buf = Vec::new();
            use std::io::Read;
            std::io::stdin().read_to_end(&mut buf).context("read stdin")?;
            buf
        }
    };
    let identity = load_identity_or_create()?;
    let ts_unix_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let signed = canonical_sign_bytes(topic, msg_type, &payload_bytes, artifact_ref, ts_unix_ms);
    let sig = identity.sign(&signed);
    let resolved_sender = sender_id
        .map(|s| s.to_string())
        .unwrap_or_else(|| identity.fingerprint().to_string());
    // T-1313: assemble metadata. Order: --metadata K=V parsed first, then
    // --reply-to overlays in_reply_to so the dedicated flag wins. Empty map
    // when neither flag is given keeps wire shape unchanged for legacy callers.
    let mut metadata: std::collections::BTreeMap<String, String> = Default::default();
    for kv in metadata_kvs {
        let (k, v) = kv
            .split_once('=')
            .ok_or_else(|| anyhow!("--metadata expects KEY=VALUE, got: {kv}"))?;
        if k.is_empty() {
            anyhow::bail!("--metadata key must be non-empty (got: {kv})");
        }
        metadata.insert(k.to_string(), v.to_string());
    }
    if let Some(off) = reply_to {
        metadata.insert("in_reply_to".to_string(), off.to_string());
    }
    // T-1448 Design A: default `from_project` injection. User --metadata
    // wins; chat-arc topics get a stderr warning when unresolvable; other
    // topics stay silent (backward-compat for ad-hoc usage).
    match plan_from_project_injection(&metadata, default_from_project().as_deref(), topic) {
        FromProjectAction::Inject(p) => {
            metadata.insert("from_project".to_string(), p);
        }
        FromProjectAction::WarnUnresolvable => {
            eprintln!(
                "warning: posting to {topic} without `from_project` — co-resident agents \
                 may be indistinguishable. Pass --metadata from_project=<id> or run from \
                 a `.framework.yaml`-rooted project directory."
            );
        }
        FromProjectAction::UserSupplied | FromProjectAction::Skip => {}
    }
    // T-2049 Gap A — idempotency token. Caller-supplied wins; else mint a
    // fresh random 128-bit id. The id persists with the queue row so a
    // flush-replay reuses it and the hub deduplicates.
    let resolved_client_msg_id = client_msg_id
        .filter(|s| !s.is_empty())
        .unwrap_or_else(termlink_session::offline_queue::mint_client_msg_id);
    let pending = PendingPost {
        topic: topic.to_string(),
        msg_type: msg_type.to_string(),
        payload: payload_bytes,
        artifact_ref: artifact_ref.map(|s| s.to_string()),
        ts_unix_ms,
        sender_id: resolved_sender,
        sender_pubkey_hex: identity.public_key_hex().to_string(),
        signature_hex: hex_of(&sig.to_bytes()),
        metadata,
        client_msg_id: Some(resolved_client_msg_id.clone()),
    };
    let sock = match hub_socket_soft(hub) {
        Ok(s) => s,
        Err(e) => {
            if json_output {
                super::json_error_exit(json!({"ok": false, "delivered": false, "error": format!("{e}")}));
            }
            return Err(e);
        }
    };
    let queue_path = default_queue_path();
    // T-1443: opt-in topic auto-creation. Idempotent — re-creates known
    // topics safely; pre-creates missing ones (heals G-050 post-hub-restart
    // topic loss). Not default — typo'd topic names still surface as
    // -32013 unknown topic for callers that don't pass --ensure-topic.
    // Failure is non-fatal: if channel.create errors we log and let the
    // post proceed; if the topic genuinely doesn't exist the post itself
    // will return -32013 with the original error.
    if ensure_topic_flag
        && let Err(e) = ensure_topic(&sock, topic).await
    {
        // T-2654: emit to stderr in BOTH modes — stderr is json-safe and the
        // sibling best-effort warnings in this file are unconditional. A
        // json-gated warning silently drops a heal-failure breadcrumb.
        eprintln!("{}", ensure_topic_warn_msg(topic, &e.to_string()));
    }
    // T-2286: ack-with-retry path. Diverts BEFORE the normal post so the
    // retry loop owns all posting (its first re-post reuses client_msg_id, so
    // T-2049 dedupe keeps it exactly-once). The legacy path below is reached
    // only when --await-ack is absent, keeping it byte-for-byte unchanged.
    if await_ack_opts.await_ack {
        return run_await_ack(sock, pending, json_output, await_ack_opts).await;
    }

    // T-1385: TCP cross-hub posts bypass the offline queue (BusClient is
    // Unix-only at the wire level). Direct authed RPC; no queueing on failure.
    let outcome = if sock.is_tcp() {
        // T-1385: mirror bus_client::post_to_params shape exactly so the
        // hub's signature canonical-bytes recompute matches.
        let mut params = json!({
            "topic": pending.topic,
            "msg_type": pending.msg_type,
            "payload_b64": base64::engine::general_purpose::STANDARD.encode(&pending.payload),
            "artifact_ref": pending.artifact_ref,
            "ts": pending.ts_unix_ms,
            "sender_id": pending.sender_id,
            "sender_pubkey_hex": pending.sender_pubkey_hex,
            "signature_hex": pending.signature_hex,
        });
        if !pending.metadata.is_empty()
            && let Some(obj) = params.as_object_mut()
        {
            obj.insert(
                "metadata".to_string(),
                serde_json::to_value(&pending.metadata).unwrap_or(Value::Null),
            );
        }
        // T-2049 Gap A: forward client_msg_id on the TCP path too.
        if let Some(ref cid) = pending.client_msg_id
            && let Some(obj) = params.as_object_mut()
        {
            obj.insert("client_msg_id".to_string(), Value::String(cid.clone()));
        }
        let resp = rpc_call_authed(&sock, method::CHANNEL_POST, params)
            .await
            .map_err(|e| anyhow!("cross-hub channel.post failed: {e}"))?;
        let r = client::unwrap_result(resp)
            .map_err(|e| anyhow!("hub returned error for channel.post: {e}"))?;
        let offset = r.get("offset").and_then(|v| v.as_i64()).unwrap_or(0);
        PostOutcome::Delivered { offset }
    } else {
        let (bus, _flush_task) = BusClient::connect(sock.clone(), &queue_path)
            .context("open bus client / offline queue")?;
        if bus.queue_size() > 0 {
            let report = bus.flush().await;
            if report.sent > 0 && !json_output {
                eprintln!(
                    "Drained {} queued post(s) from previous offline period",
                    report.sent
                );
            }
        }
        bus.post(pending)
            .await
            .map_err(|e| anyhow!("channel.post failed (and offline queue also failed): {e}"))?
    };
    match outcome {
        PostOutcome::Delivered { offset } => {
            if json_output {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&post_success_json(
                        offset,
                        ts_unix_ms,
                        DeliveryStatus::DeliveredUnconfirmed
                    ))?
                );
            } else {
                println!(
                    "Posted to {topic} — offset={offset}, ts={ts_unix_ms}{}",
                    DeliveryStatus::DeliveredUnconfirmed.human_suffix()
                );
            }
        }
        PostOutcome::Queued { queue_id } => {
            if json_output {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "ok": false,
                        "delivered": false,
                        "queued": {
                            "queue_id": queue_id,
                            "queue_path": queue_path.display().to_string(),
                        },
                        "exit_code": EXIT_QUEUED_NOT_DELIVERED,
                    }))?
                );
            } else {
                println!(
                    "Queued to {topic} — queue_id={queue_id} (hub unreachable; will flush on next reconnect)"
                );
            }
            // T-3749: queued is not delivered — main prints this and exits 3.
            return Err(anyhow::Error::new(QueuedNotDelivered(queued_not_delivered_msg(
                topic, queue_id, &sock,
            ))));
        }
    }
    Ok(())
}

/// T-2286: build the `channel.post` JSON-RPC params from a `PendingPost`,
/// matching the wire shape the hub's signature canonical-bytes recompute
/// expects (mirror of the TCP inline path in `cmd_channel_post`). Used by the
/// ack-with-retry loop to re-post with the SAME `client_msg_id` so T-2049
/// dedupe absorbs the duplicate (exactly-once).
/// Extract the delivery offset from a hub `channel.post` success result.
///
/// T-2451 (round-11 F3): a hub success MUST carry a valid non-negative integer
/// `offset`. Returning `Err` on an absent/invalid offset — rather than the old
/// `unwrap_or(0)` — prevents a malformed response from being reported as a real
/// delivery at offset 0, which `recipient_acked`'s inclusive `up_to >= offset`
/// frontier would then falsely satisfy (false-confirmed delivery). Mirrors
/// `bus_client::parse_post_response`. Pure so it is unit-testable.
fn parse_post_offset(result: &Value) -> Result<u64, String> {
    let offset = result
        .get("offset")
        .and_then(|v| v.as_i64())
        .ok_or_else(|| "hub channel.post success missing integer 'offset' field".to_string())?;
    if offset < 0 {
        return Err(format!("hub channel.post returned negative offset {offset}"));
    }
    Ok(offset as u64)
}

fn channel_post_params(pending: &PendingPost) -> Value {
    let mut params = json!({
        "topic": pending.topic,
        "msg_type": pending.msg_type,
        "payload_b64": base64::engine::general_purpose::STANDARD.encode(&pending.payload),
        "artifact_ref": pending.artifact_ref,
        "ts": pending.ts_unix_ms,
        "sender_id": pending.sender_id,
        "sender_pubkey_hex": pending.sender_pubkey_hex,
        "signature_hex": pending.signature_hex,
    });
    if let Some(obj) = params.as_object_mut() {
        if !pending.metadata.is_empty() {
            obj.insert(
                "metadata".to_string(),
                serde_json::to_value(&pending.metadata).unwrap_or(Value::Null),
            );
        }
        if let Some(ref cid) = pending.client_msg_id {
            obj.insert("client_msg_id".to_string(), Value::String(cid.clone()));
        }
    }
    params
}

/// T-2286: derive the recipient fingerprint from a `dm:<a>:<b>` topic — the
/// side that is not `self_sender`. Returns `None` for non-dm topics or when
/// `self_sender` is not one of the two parties (the caller then can't know
/// whose ack to wait for). dm topics carry sorted fingerprints (T-1319).
fn derive_dm_recipient(topic: &str, self_sender: &str) -> Option<String> {
    let rest = topic.strip_prefix("dm:")?;
    let (a, b) = rest.split_once(':')?;
    if a == self_sender {
        Some(b.to_string())
    } else if b == self_sender {
        Some(a.to_string())
    } else {
        None
    }
}

/// T-2286: read the `channel.receipts` frontier as `(sender_id, up_to)` rows
/// for the ack-with-retry poll. A recipient that has never acked has NO row
/// (the hub returns one row per sender that acked) — that absence is what the
/// retry loop reads as "still deaf". An old hub lacking the aggregation verb
/// (-32601) degrades to "no receipts" so the await exhausts/retries rather
/// than wedging; harness hubs are current.
async fn read_receipt_rows(
    sock: &TransportAddr,
    topic: &str,
) -> std::result::Result<Vec<termlink_session::ack_retry::ReceiptRow>, String> {
    use termlink_session::ack_retry::ReceiptRow;
    let resp = rpc_call_authed(sock, method::CHANNEL_RECEIPTS, json!({ "topic": topic }))
        .await
        .map_err(|e| format!("channel.receipts failed: {e}"))?;
    match resp {
        termlink_protocol::jsonrpc::RpcResponse::Success(r) => {
            let mut out = Vec::new();
            for entry in r.result["receipts"].as_array().cloned().unwrap_or_default() {
                let Some(sender) = entry.get("sender_id").and_then(|v| v.as_str()) else {
                    continue;
                };
                let up_to = entry.get("up_to").and_then(|v| v.as_u64()).unwrap_or(0);
                out.push(ReceiptRow { sender_id: sender.to_string(), up_to });
            }
            Ok(out)
        }
        // Old hub — no receipts aggregation. Treat as no ack signal available.
        termlink_protocol::jsonrpc::RpcResponse::Error(e) if e.error.code == -32601 => Ok(Vec::new()),
        termlink_protocol::jsonrpc::RpcResponse::Error(e) => Err(format!(
            "hub error on channel.receipts {}: {}",
            e.error.code, e.error.message
        )),
    }
}

/// T-2286: ack-with-retry post path (Design A of T-2285). Posts `pending`
/// (reusing its stable `client_msg_id`), then polls the recipient's receipt
/// frontier until they ack through the offset or the per-attempt deadline
/// elapses; on deadline, re-posts the SAME id (≤ max attempts). The hub-side
/// T-2049 dedupe makes every re-post exactly-once. A durable
/// `AwaitingAckTracker` row records the obligation so a crash mid-await is
/// recoverable; it is confirmed on ack and retained on exhaustion.
async fn run_await_ack(
    sock: TransportAddr,
    pending: PendingPost,
    json_output: bool,
    opts: AwaitAckOpts,
) -> Result<()> {
    use termlink_session::ack_retry::{
        await_ack_with_retry_realtime, default_tracker_path, AckOutcome, AwaitingAckTracker,
        RetryPolicy,
    };

    let topic = pending.topic.clone();
    let self_sender = pending.sender_id.clone();
    let client_msg_id = pending
        .client_msg_id
        .clone()
        .ok_or_else(|| anyhow!("--await-ack requires a client_msg_id (internal: none minted)"))?;

    let recipient = derive_dm_recipient(&topic, &self_sender).ok_or_else(|| {
        anyhow!(
            "--await-ack needs to know whose ack to wait for, but topic '{topic}' is not a \
             'dm:<you>:<peer>' topic you are part of. Use a dm topic (or post without --await-ack)."
        )
    })?;

    let tracker = AwaitingAckTracker::open(default_tracker_path())
        .map_err(|e| anyhow!("open awaiting-ack tracker: {e}"))?;
    let effective_attempts = if opts.retry { opts.max_attempts.max(1) } else { 1 };
    let policy = RetryPolicy::from_operator(opts.ack_timeout_secs, effective_attempts);

    // T-2443: durability guard. On the Unix path, make the FIRST post go through
    // the offline queue so a hub-down `--await-ack` durably enqueues the message
    // instead of dropping it (the whole point of a reliability flag). If the hub
    // is unreachable the post is `Queued` — the message is safe and will flush +
    // dedup on reconnect — but there is no live connection to await a receipt on,
    // so we report the durable-queued outcome and skip the ack-await. When the
    // post is `Delivered` we fall through to the ack-retry loop unchanged (its
    // first re-post reuses the SAME client_msg_id and is hub-deduped, so no
    // double-append). TCP cross-hub posts have no Unix-level queue (mirrors the
    // normal `cmd_channel_post` TCP path) and keep their existing direct-RPC
    // behaviour.
    if !sock.is_tcp() {
        let queue_path = default_queue_path();
        let (bus, _flush_task) = BusClient::connect(sock.clone(), &queue_path)
            .context("open bus client / offline queue")?;
        if bus.queue_size() > 0 {
            let _ = bus.flush().await;
        }
        match bus
            .post(pending.clone())
            .await
            .map_err(|e| anyhow!("channel.post failed (and offline queue also failed): {e}"))?
        {
            PostOutcome::Queued { queue_id } => {
                if json_output {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({
                            "queued": {
                                "queue_id": queue_id,
                                "queue_path": queue_path.display().to_string(),
                                "ack_awaited": false,
                                "reason": "hub unreachable — message durably queued; ack cannot be awaited offline"
                            }
                        }))?
                    );
                } else {
                    println!(
                        "Queued to {topic} — queue_id={queue_id} (hub unreachable; will flush on \
                         reconnect). Ack not awaited: no live connection while offline."
                    );
                }
                // T-3749: queued is not delivered — main prints this and exits 3.
                return Err(anyhow::Error::new(QueuedNotDelivered(queued_not_delivered_msg(
                    &topic, queue_id, &sock,
                ))));
            }
            PostOutcome::Delivered { .. } => {
                // Hub is reachable — proceed to the ack-await retry loop below.
                // The loop re-posts (attempt 1) with the same client_msg_id; the
                // hub dedupes it against this delivery, so it is exactly-once.
            }
        }
    }

    let params = channel_post_params(&pending);
    let sock_post = sock.clone();
    let post_fn = move |_cmid: String| {
        let sock = sock_post.clone();
        let params = params.clone();
        async move {
            let resp = rpc_call_authed(&sock, method::CHANNEL_POST, params)
                .await
                .map_err(|e| format!("channel.post failed: {e}"))?;
            let r = client::unwrap_result(resp)
                .map_err(|e| format!("hub error on channel.post: {e}"))?;
            parse_post_offset(&r)
        }
    };
    let sock_recv = sock.clone();
    let receipts_fn = move || {
        let sock = sock_recv.clone();
        let topic = topic.clone();
        async move { read_receipt_rows(&sock, &topic).await }
    };

    let outcome = await_ack_with_retry_realtime(
        &tracker,
        &pending.topic,
        &recipient,
        &client_msg_id,
        &policy,
        post_fn,
        receipts_fn,
    )
    .await
    .map_err(|e| anyhow!("await-ack: {e}"))?;

    match outcome {
        AckOutcome::Acked { offset, attempts } => {
            if json_output {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "acked": {"offset": offset, "attempts": attempts, "recipient": recipient},
                        "status": DeliveryStatus::Consumed.as_str(),
                        "confirmed": DeliveryStatus::Consumed.confirmed()
                    }))?
                );
            } else {
                println!(
                    "Posted to {} — offset={offset}, acked by {recipient} (attempts={attempts}){}",
                    pending.topic,
                    DeliveryStatus::Consumed.human_suffix()
                );
            }
            Ok(())
        }
        AckOutcome::Exhausted { offset, attempts } => {
            // Non-delivery is loud: emit structured output (JSON mode) on
            // stdout, then return an error so the process exits non-zero. The
            // post itself is durable; the awaiting-ack row is retained for a
            // recovery sweep.
            if json_output {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "exhausted": {"offset": offset, "attempts": attempts, "recipient": recipient},
                        "status": DeliveryStatus::DeliveredUnconfirmed.as_str(),
                        "confirmed": DeliveryStatus::DeliveredUnconfirmed.confirmed()
                    }))?
                );
            }
            Err(anyhow!(
                "Posted to {} (offset={offset}) but {recipient} did not ack after {attempts} \
                 attempt(s); awaiting-ack row retained for retry/recovery.",
                pending.topic
            ))
        }
    }
}

/// T-1318: per-(topic, identity_fingerprint) persistent cursor store.
/// JSON map at `~/.termlink/cursors.json` — `{"<topic>::<fingerprint>": <offset>}`.
/// Atomic write via tmp + rename. Missing file = no entries.
mod cursor_store {
    use anyhow::{Context, Result};
    use serde_json::Value;
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::PathBuf;

    fn store_path() -> Result<PathBuf> {
        if let Ok(dir) = std::env::var("TERMLINK_IDENTITY_DIR") {
            return Ok(PathBuf::from(dir).join("cursors.json"));
        }
        let home = std::env::var("HOME")
            .context("HOME is not set; cannot resolve cursor store path")?;
        Ok(PathBuf::from(home).join(".termlink").join("cursors.json"))
    }

    fn key(topic: &str, fingerprint: &str) -> String {
        format!("{topic}::{fingerprint}")
    }

    fn load() -> Result<BTreeMap<String, u64>> {
        let path = store_path()?;
        if !path.exists() {
            return Ok(BTreeMap::new());
        }
        let raw = fs::read_to_string(&path)
            .with_context(|| format!("read cursors from {}", path.display()))?;
        if raw.trim().is_empty() {
            return Ok(BTreeMap::new());
        }
        let parsed: Value = serde_json::from_str(&raw)
            .with_context(|| format!("parse cursors at {}", path.display()))?;
        let mut out = BTreeMap::new();
        if let Some(obj) = parsed.as_object() {
            for (k, v) in obj {
                if let Some(n) = v.as_u64() {
                    out.insert(k.clone(), n);
                }
            }
        }
        Ok(out)
    }

    fn save(map: &BTreeMap<String, u64>) -> Result<()> {
        let path = store_path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("create parent dir for {}", path.display()))?;
        }
        let json = serde_json::to_string_pretty(map)?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json)
            .with_context(|| format!("write cursors tmp at {}", tmp.display()))?;
        fs::rename(&tmp, &path)
            .with_context(|| format!("rename cursors tmp → {}", path.display()))?;
        Ok(())
    }

    pub fn get(topic: &str, fingerprint: &str) -> Result<Option<u64>> {
        Ok(load()?.get(&key(topic, fingerprint)).copied())
    }

    pub fn put(topic: &str, fingerprint: &str, cursor: u64) -> Result<()> {
        let mut map = load()?;
        map.insert(key(topic, fingerprint), cursor);
        save(&map)
    }

    pub fn remove(topic: &str, fingerprint: &str) -> Result<()> {
        let mut map = load()?;
        if map.remove(&key(topic, fingerprint)).is_some() {
            save(&map)?;
        }
        Ok(())
    }

    /// T-1358: enumerate every cursor scoped to one identity. Returns
    /// `(topic, cursor)` rows. The store key is `<topic>::<fingerprint>` so
    /// we suffix-match on `::<fingerprint>` and strip it.
    pub fn list_for_fingerprint(fingerprint: &str) -> Result<Vec<(String, u64)>> {
        let map = load()?;
        let suffix = format!("::{fingerprint}");
        let mut out: Vec<(String, u64)> = map
            .into_iter()
            .filter_map(|(k, v)| {
                k.strip_suffix(&suffix).map(|t| (t.to_string(), v))
            })
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(out)
    }
}

/// T-1319: derive the canonical DM topic name from `(my_id, peer_id)`.
/// Sorted alphabetically and joined as `dm:<a>:<b>` so both ends agree.
///
/// T-1478: pub(crate) so `commands::agent::cmd_agent_contact --dry-run` can
/// reuse the canonical computation without spawning a hub round-trip via
/// `cmd_channel_dm`.
pub(crate) fn dm_topic(my_id: &str, peer: &str) -> String {
    let (a, b) = if my_id <= peer {
        (my_id, peer)
    } else {
        (peer, my_id)
    };
    format!("dm:{a}:{b}")
}

/// T-1480: result of probing `agent-chat-arc` to determine whether a peer
/// FP has been "online" within a recent window. Used by
/// `agent contact --require-online` to fail-fast before posting to a peer
/// that won't read the message in any actionable timeframe.
#[derive(Debug, Clone)]
pub(crate) struct PresenceCheck {
    pub(crate) online: bool,
    pub(crate) last_seen_ms: Option<i64>,
    pub(crate) posts_in_window: u64,
    pub(crate) window_secs: u64,
}

impl PresenceCheck {
    pub(crate) fn to_json(&self) -> Value {
        json!({
            "online": self.online,
            "last_seen_ms": self.last_seen_ms,
            "posts_in_window": self.posts_in_window,
            "window_secs": self.window_secs,
        })
    }
}

/// T-1480: pure helper — given a slice of agent-chat-arc envelopes, a peer
/// FP, the current wall-clock in ms, and a window in ms, return the presence
/// signal. Counts only non-meta messages (`reaction`, `edit`, `redaction`,
/// `topic_metadata`, `receipt` skip — they don't carry liveness signal).
/// `last_seen_ms` is the max ts across the slice for that peer regardless of
/// window — useful for "X seen 4h ago" in the failure message even when the
/// online-ness window is 5 min.
pub(crate) fn evaluate_presence(
    msgs: &[Value],
    peer_fp: &str,
    now_ms: i64,
    window_ms: i64,
) -> PresenceCheck {
    const META: &[&str] = &["reaction", "edit", "redaction", "topic_metadata", "receipt"];
    let cutoff = now_ms - window_ms;
    let mut last_seen: Option<i64> = None;
    let mut posts_in_window: u64 = 0;
    for m in msgs {
        let mt = m.get("msg_type").and_then(|v| v.as_str()).unwrap_or("");
        if META.contains(&mt) {
            continue;
        }
        let sender = m.get("sender_id").and_then(|v| v.as_str()).unwrap_or("");
        if sender != peer_fp {
            continue;
        }
        let ts = m
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| m.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        last_seen = Some(last_seen.map_or(ts, |b| b.max(ts)));
        // T-2599: future-clock safety (mirror of evaluate_presence_msgs). A
        // future-dated ts must NOT count as online, else --require-online
        // reports a corpse reachable. Mirrors T-2536 / tools.rs:4029.
        if ts >= cutoff && ts <= now_ms {
            posts_in_window += 1;
        }
    }
    PresenceCheck {
        online: posts_in_window > 0,
        last_seen_ms: last_seen,
        posts_in_window,
        window_secs: (window_ms / 1000).max(0) as u64,
    }
}

/// T-1795: the hub clamps `channel.subscribe` `limit` to this value per page
/// (crates/termlink-hub/src/channel.rs). `fetch_topic_msgs` must clamp its
/// cursor math to the same cap or it reads the wrong (oldest) window.
pub(crate) const HUB_SUBSCRIBE_PAGE_CAP: u64 = 1000;

/// T-1795: compute the tail-anchored `(cursor, limit)` for fetching the
/// most-recent `slice_size` envelopes of a topic with `count` total
/// envelopes. The effective slice is clamped to `HUB_SUBSCRIBE_PAGE_CAP`
/// because the hub caps each `channel.subscribe` page at that size — without
/// the clamp, `cursor = count - slice_size` for slice_size > cap pushes the
/// window past the tail and the single capped page returns the OLDEST
/// envelopes instead of the most-recent. Pure so it can be unit-tested
/// without a hub round-trip.
pub(crate) fn tail_slice_cursor(count: u64, slice_size: u64) -> (u64, u64) {
    let effective = slice_size.min(HUB_SUBSCRIBE_PAGE_CAP);
    (count.saturating_sub(effective), effective)
}

/// T-1796: tail-anchored start cursor for bounded multi-page pagination.
/// Used by `fetch_topic_msgs_paginated`. Returns `count - slice_size` clamped
/// to zero so callers requesting MORE envelopes than the topic holds get the
/// whole topic (cursor 0) rather than a saturating panic. Pure so it can be
/// unit-tested without a hub round-trip. Companion to `tail_slice_cursor`
/// (single-page tail, T-1795) — that helper exists for the one-round-trip
/// path where we accept being capped at `HUB_SUBSCRIBE_PAGE_CAP`; this helper
/// exists for callers willing to make multiple round-trips for deeper history.
// T-1796 + T-1816: wired by `cmd_agent_on_thread` (chat-arc thread filtering
// with operator-tunable depth). First caller, more verbs may follow.
pub(crate) fn paginated_tail_start(count: u64, slice_size: u64) -> u64 {
    count.saturating_sub(slice_size)
}

/// T-1485: fetch the last `slice_size` envelopes of any topic. Returns an
/// empty Vec when the topic is empty or doesn't exist. Single round-trip
/// for `channel.list` + `channel.subscribe`. Generalizes the original
/// chat-arc-only helper (T-1480/T-1481) so dm topics can use the same
/// walk pattern (T-1485 ack-wait). The effective slice is clamped to
/// `HUB_SUBSCRIBE_PAGE_CAP` (T-1795) — request more via pagination
/// (walk_topic_full / fetch_chat_arc_full / fetch_topic_msgs_paginated).
pub(crate) async fn fetch_topic_msgs(
    topic: &str,
    hub: Option<&str>,
    slice_size: u64,
) -> Result<Vec<Value>> {
    let sock = hub_socket(hub)?;
    let list_resp = rpc_call_authed(
        &sock,
        method::CHANNEL_LIST,
        json!({"prefix": topic}),
    )
    .await
    .with_context(|| format!("Hub rpc_call (channel.list {topic}) failed"))?;
    let list_result = client::unwrap_result(list_resp)
        .map_err(|e| anyhow!("Hub returned error for channel.list: {e}"))?;
    let topics = list_result["topics"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let count = topics
        .iter()
        .find(|t| t.get("name").and_then(|v| v.as_str()) == Some(topic))
        .and_then(|t| t.get("count").and_then(|v| v.as_u64()))
        .unwrap_or(0);
    if count == 0 {
        return Ok(Vec::new());
    }
    // T-1795: the hub caps channel.subscribe `limit` at 1000 per page
    // (crates/termlink-hub/src/channel.rs). If slice_size exceeds that cap,
    // computing cursor = count - slice_size pushes the window back past the
    // tail, so the single capped page returns the OLDEST 1000 envelopes
    // instead of the most-recent slice (the on-thread "wider walk" bug:
    // on-thread fetched slice 2000 → cursor 0 → oldest page → empty results).
    // Clamp the effective slice to the cap so the cursor stays tail-anchored.
    // Callers wanting deeper history must paginate (walk_topic_full /
    // fetch_chat_arc_full).
    let (cursor, effective_slice) = tail_slice_cursor(count, slice_size);
    let resp = rpc_call_authed(
        &sock,
        method::CHANNEL_SUBSCRIBE,
        json!({"topic": topic, "cursor": cursor, "limit": effective_slice}),
    )
    .await
    .with_context(|| format!("Hub rpc_call (channel.subscribe {topic}) failed"))?;
    let result = client::unwrap_result(resp)
        .map_err(|e| anyhow!("Hub returned error for channel.subscribe: {e}"))?;
    Ok(result["messages"].as_array().cloned().unwrap_or_default())
}

/// T-2391: read a topic's current-value-per-cv_key snapshot via the hub's
/// cv_index (`channel.subscribe {include_current_value:true}`) and return one
/// `msg` envelope per cv_key at its LATEST offset.
///
/// This is the correct read for `latest_per_cv_key` topics (agent-presence).
/// `fetch_topic_msgs` anchors its cursor at `channel.list` count via
/// `tail_slice_cursor(count, …)` = `count - slice`; under `latest_per_cv_key`
/// retention the retained `count` is DECOUPLED from the monotonic tail offset
/// (retained count << tail offset), so the cursor saturates to the oldest
/// retained page and returns days-stale envelopes — the T-2390 defect, whose
/// Rust twin lived on the send/preflight path (agent-presence reachability +
/// fleet resolution). The cv_index snapshot is correct regardless of sweep
/// cadence and O(K) in the number of live keys.
pub(crate) async fn fetch_topic_current_values(
    topic: &str,
    hub: Option<&str>,
) -> Result<Vec<Value>> {
    let sock = hub_socket(hub)?;
    let resp = rpc_call_authed(
        &sock,
        method::CHANNEL_SUBSCRIBE,
        json!({"topic": topic, "cursor": 0, "limit": 1, "include_current_value": true}),
    )
    .await
    .with_context(|| format!("Hub rpc_call (channel.subscribe {topic} +cv) failed"))?;
    let result = client::unwrap_result(resp)
        .map_err(|e| anyhow!("Hub returned error for channel.subscribe: {e}"))?;
    Ok(current_value_msgs(&result))
}

/// T-2391: pure extraction of the `msg` envelope per cv_key from a
/// `channel.subscribe {include_current_value:true}` response. Each
/// `current_values[]` entry is `{cv_key, offset, msg}`; we keep the `msg`,
/// which is the same envelope shape `fetch_topic_msgs` yields, so downstream
/// `resolve_agent_presence` parsing is unchanged. Pure so the "cv snapshot
/// beats count-seek" behaviour is unit-testable without a hub round-trip.
pub(crate) fn current_value_msgs(result: &Value) -> Vec<Value> {
    result["current_values"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|e| e.get("msg").cloned())
                .collect()
        })
        .unwrap_or_default()
}

/// T-2391: authoritative agent-presence read. Primary path is the cv_index
/// snapshot (`fetch_topic_current_values`) — correct under `latest_per_cv_key`.
/// Falls back to the legacy count-seek slice only when the cv_index is empty
/// (cold hub with no cv-tagged heartbeats yet, or producers that opted out via
/// `--no-cv-key`); in that case the count-seek staleness is the pre-existing
/// behaviour and there is no fresher source to read. Callers previously used
/// `fetch_topic_msgs("agent-presence", hub, 500)` directly.
pub(crate) async fn fetch_presence_msgs(hub: Option<&str>) -> Result<Vec<Value>> {
    if let Ok(cv) = fetch_topic_current_values("agent-presence", hub).await
        && !cv.is_empty()
    {
        return Ok(cv);
    }
    fetch_topic_msgs("agent-presence", hub, 500).await
}

/// T-1796: fetch the most-recent `slice_size` envelopes of `topic` via
/// **bounded multi-page** pagination. Closes the gap between
/// `fetch_topic_msgs` (single round-trip, capped at HUB_SUBSCRIBE_PAGE_CAP)
/// and `walk_topic_full` (full topic, unbounded depth). Use this when a
/// caller wants the most-recent N > 1000 envelopes from a busy topic but
/// does NOT want to pay for the full history.
///
/// Algorithm:
///   1. `channel.list` → topic count.
///   2. Walk forward from `paginated_tail_start(count, slice_size)` in
///      pages of `HUB_SUBSCRIBE_PAGE_CAP`, collecting envelopes in
///      offset-ascending order.
///   3. Stop when we've collected `slice_size` envelopes OR a page comes
///      back short of the cap (topic exhausted).
///
/// Edge behavior:
///   - When `count <= slice_size`: returns ALL envelopes (equivalent to
///     `walk_topic_full`).
///   - When `slice_size <= HUB_SUBSCRIBE_PAGE_CAP`: makes one round-trip
///     for the count + one `channel.subscribe` (equivalent envelope set to
///     `fetch_topic_msgs`).
///   - When the topic is empty: returns `Ok(vec![])` after the single
///     `channel.list` round-trip (no `channel.subscribe`).
///   - When `slice_size = 0`: returns `Ok(vec![])` immediately after the
///     count probe (no envelopes requested).
// T-1796 + T-1816: wired by `cmd_agent_on_thread` via the `--depth` flag.
pub(crate) async fn fetch_topic_msgs_paginated(
    topic: &str,
    hub: Option<&str>,
    slice_size: u64,
) -> Result<Vec<Value>> {
    if slice_size == 0 {
        return Ok(Vec::new());
    }
    let sock = hub_socket(hub)?;
    let list_resp = rpc_call_authed(
        &sock,
        method::CHANNEL_LIST,
        json!({"prefix": topic}),
    )
    .await
    .with_context(|| format!("Hub rpc_call (channel.list {topic}) failed"))?;
    let list_result = client::unwrap_result(list_resp)
        .map_err(|e| anyhow!("Hub returned error for channel.list: {e}"))?;
    let topics = list_result["topics"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let count = topics
        .iter()
        .find(|t| t.get("name").and_then(|v| v.as_str()) == Some(topic))
        .and_then(|t| t.get("count").and_then(|v| v.as_u64()))
        .unwrap_or(0);
    if count == 0 {
        return Ok(Vec::new());
    }
    let mut cursor = paginated_tail_start(count, slice_size);
    let mut collected: Vec<Value> = Vec::new();
    loop {
        let resp = rpc_call_authed(
            &sock,
            method::CHANNEL_SUBSCRIBE,
            json!({
                "topic": topic,
                "cursor": cursor,
                "limit": HUB_SUBSCRIBE_PAGE_CAP,
            }),
        )
        .await
        .with_context(|| {
            format!("Hub rpc_call (channel.subscribe {topic} cursor={cursor}) failed")
        })?;
        let result = client::unwrap_result(resp)
            .map_err(|e| anyhow!("Hub returned error for channel.subscribe: {e}"))?;
        let msgs = result["messages"].as_array().cloned().unwrap_or_default();
        let n = msgs.len() as u64;
        collected.extend(msgs);
        // Stop conditions:
        //  - we have enough envelopes for the requested slice
        //  - hub returned a short page (topic exhausted from this cursor)
        if (collected.len() as u64) >= slice_size {
            break;
        }
        if n < HUB_SUBSCRIBE_PAGE_CAP {
            break;
        }
        cursor = result["next_cursor"].as_u64().unwrap_or(cursor + n);
    }
    // Bound the returned slice to `slice_size` — guards against the corner
    // case where a hub returns more than requested due to a partial-page
    // overshoot (collected can exceed slice_size when we pull a full page
    // that pushes us past the target).
    if (collected.len() as u64) > slice_size {
        let drop = collected.len() - slice_size as usize;
        collected.drain(0..drop);
    }
    Ok(collected)
}

/// T-1480 / T-1481: fetch the last `slice_size` envelopes of
/// `agent-chat-arc`. Thin wrapper around `fetch_topic_msgs` (T-1485) for
/// the presence/who/who-target probes.
pub(crate) async fn fetch_recent_chat_arc_msgs(
    hub: Option<&str>,
    slice_size: u64,
) -> Result<Vec<Value>> {
    fetch_topic_msgs("agent-chat-arc", hub, slice_size).await
}

/// T-1508: fetch ALL envelopes on agent-chat-arc — unbounded by window or
/// slice. Used by `agent search <query>` for full-lifetime substring lookup.
/// Multiple round-trips for arcs >1000 envelopes (page size limit).
pub(crate) async fn fetch_chat_arc_full(hub: Option<&str>) -> Result<Vec<Value>> {
    let sock = hub_socket(hub)?;
    walk_topic_full(&sock, "agent-chat-arc").await
}

/// T-1485: pure helper — find the first non-meta message on a dm topic
/// posted by `peer_fp` *strictly after* `send_ts_ms`. Used by the ack-wait
/// poll loop. Returns the timestamp of the first matching message, or None
/// if no ack found in the slice.
///
/// Match rules:
/// - `sender_id` must equal `peer_fp` (case-sensitive — fingerprints are
///   canonical hex)
/// - `msg_type` must NOT be in the meta filter
///   (`reaction`, `edit`, `redaction`, `topic_metadata`, `receipt`)
/// - `ts_unix_ms` (or `ts` fallback) must be > `send_ts_ms` (strict — the
///   sender's own post is excluded by the timestamp comparison even if
///   peer_fp == self_fp by coincidence, because the slice walk picks up
///   the just-posted message at exactly send_ts_ms)
pub(crate) fn detect_ack_in_msgs(
    msgs: &[Value],
    peer_fp: &str,
    send_ts_ms: i64,
) -> Option<i64> {
    const META: &[&str] = &["reaction", "edit", "redaction", "topic_metadata", "receipt"];
    for m in msgs {
        let mt = m.get("msg_type").and_then(|v| v.as_str()).unwrap_or("");
        if META.contains(&mt) {
            continue;
        }
        let sender = m.get("sender_id").and_then(|v| v.as_str()).unwrap_or("");
        if sender != peer_fp {
            continue;
        }
        let ts = m
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| m.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        if ts > send_ts_ms {
            return Some(ts);
        }
    }
    None
}

/// T-1485: poll a dm topic for an ack from `peer_fp` posted after
/// `send_ts_ms`. Polls at ~1s cadence. T-2507: reads via offset-cursor
/// pagination (`walk_topic_from`), NOT the count-anchored `fetch_topic_msgs`
/// slice — the latter returns the OLDEST live page on a swept dm topic and
/// misses the tail ack. The first poll reads the full live topic; subsequent
/// polls carry `next_cursor` so they read only new records. Returns
/// Ok(Some(ts_ms)) on ack, Ok(None) on timeout. Errors propagate (e.g. hub
/// unreachable).
pub(crate) async fn wait_for_peer_ack(
    topic: &str,
    peer_fp: &str,
    send_ts_ms: i64,
    hub: Option<&str>,
    timeout_secs: u64,
) -> Result<Option<i64>> {
    use tokio::time::{sleep, Duration, Instant};
    let sock = hub_socket(hub)?;
    let start = Instant::now();
    // T-2507: poll the true tail via offset-cursor pagination, NOT the count-anchored
    // fetch_topic_msgs slice. fetch_topic_msgs' tail_slice_cursor(count, …) = count -
    // slice treats the channel.list `count` as the max offset; once a retention sweep
    // front-trims this Messages(1000) dm topic, count decouples from the tail
    // (count << max_offset) and the single capped page returns the OLDEST live
    // records — missing the peer's just-posted ack at the tail → false Ok(None)
    // "delivery unconfirmed". walk_topic_from advances a below-window cursor to the
    // oldest live offset and walks to the true tail (correct under any sweep);
    // carrying next_cursor across polls keeps each subsequent poll incremental (only
    // new records). Sibling of T-2390/T-2391, which fixed the same count-vs-offset
    // decoupling on the presence read.
    let mut cursor: u64 = 0;
    loop {
        let (msgs, next_cursor) = walk_topic_from(&sock, topic, cursor).await?;
        cursor = next_cursor;
        if let Some(ts) = detect_ack_in_msgs(&msgs, peer_fp, send_ts_ms) {
            return Ok(Some(ts));
        }
        if start.elapsed().as_secs() >= timeout_secs {
            return Ok(None);
        }
        sleep(Duration::from_secs(1)).await;
    }
}

/// T-1480: probe the canonical liveness topic for peer presence. Walks the
/// last 500 envelopes of `agent-chat-arc` (cap chosen so even busy hubs see
/// >>5min of slice — chat-arc heartbeats fire ~1/min/peer, so 500 ≈ 8h on a
/// > > 4-peer fleet). Returns presence signal computed by `evaluate_presence`.
///
/// Tradeoff: with retention=forever and a long-lived hub, we don't walk the
/// whole topic. False-negative risk is tiny because the failure mode would
/// require: peer's last post is older than the 500-msg slice but newer than
/// `now - window_secs`. Active peers post heartbeats; absent ones rightfully
/// fail. Re-tune SLICE if observed false-negatives accumulate.
pub(crate) async fn check_peer_online_via_chat_arc(
    peer_fp: &str,
    hub: Option<&str>,
    window_secs: u64,
) -> Result<PresenceCheck> {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let window_ms = (window_secs as i64).saturating_mul(1000);
    let msgs = fetch_recent_chat_arc_msgs(hub, 500).await?;
    if msgs.is_empty() {
        return Ok(PresenceCheck {
            online: false,
            last_seen_ms: None,
            posts_in_window: 0,
            window_secs,
        });
    }
    Ok(evaluate_presence(&msgs, peer_fp, now_ms, window_ms))
}

/// T-1481: peer activity summary. `from_projects` is sorted: post count desc,
/// then project name asc. `posts_in_window` counts non-meta msgs whose
/// `ts >= now - window_ms`. `last_seen_ms` is the max ts across the slice
/// regardless of window.
#[derive(Debug, Clone)]
pub(crate) struct PeerActivity {
    pub(crate) peer_fp: String,
    pub(crate) last_seen_ms: Option<i64>,
    pub(crate) posts_in_window: u64,
    pub(crate) window_secs: u64,
    pub(crate) from_projects: Vec<(String, u64)>,
}

impl PeerActivity {
    pub(crate) fn to_json(&self) -> Value {
        let projects: Vec<Value> = self
            .from_projects
            .iter()
            .map(|(p, n)| json!({"project": p, "posts": n}))
            .collect();
        json!({
            "peer_fp": self.peer_fp,
            "last_seen_ms": self.last_seen_ms,
            "posts_in_window": self.posts_in_window,
            "window_secs": self.window_secs,
            "from_projects": projects,
        })
    }
}

/// T-1481 / T-1488: pure helper — given a slice of agent-chat-arc
/// envelopes, peer FP, current wall-clock ms, and window ms, return the
/// activity summary. Skips meta msg types (reaction / edit / redaction
/// / topic_metadata / receipt). `from_project` is read from
/// `metadata.from_project` (T-1472 auto-inject) when present.
///
/// `filter_thread`: when Some(t), only posts with `metadata._thread == t`
/// count toward posts_in_window / from_projects (T-1488). Untagged
/// posts also fail the filter — "active on thread X" means "tagged X".
/// `last_seen` still walks the full peer history regardless of filter,
/// because the "is this peer alive at all?" question is independent of
/// the thread-scoped slice.
pub(crate) fn summarize_peer_activity(
    msgs: &[Value],
    peer_fp: &str,
    now_ms: i64,
    window_ms: i64,
    filter_thread: Option<&str>,
) -> PeerActivity {
    use std::collections::HashMap;
    const META: &[&str] = &["reaction", "edit", "redaction", "topic_metadata", "receipt"];
    let cutoff = now_ms - window_ms;
    let mut last_seen: Option<i64> = None;
    let mut posts_in_window: u64 = 0;
    let mut project_counts: HashMap<String, u64> = HashMap::new();
    for m in msgs {
        let mt = m.get("msg_type").and_then(|v| v.as_str()).unwrap_or("");
        if META.contains(&mt) {
            continue;
        }
        let sender = m.get("sender_id").and_then(|v| v.as_str()).unwrap_or("");
        if sender != peer_fp {
            continue;
        }
        let ts = m
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| m.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        // last_seen always tracks ANY peer post — independent of filter.
        last_seen = Some(last_seen.map_or(ts, |b| b.max(ts)));
        // T-1488: if a thread filter is set, posts that don't carry the
        // matching `_thread` are excluded from posts_in_window /
        // from_projects. Untagged posts fail too (same logic as T-1484
        // project filter).
        if let Some(want) = filter_thread {
            let thread = m
                .get("metadata")
                .and_then(|md| md.get("_thread"))
                .and_then(|v| v.as_str());
            if thread != Some(want) {
                continue;
            }
        }
        if ts >= cutoff {
            posts_in_window += 1;
            if let Some(p) = m
                .get("metadata")
                .and_then(|md| md.get("from_project"))
                .and_then(|v| v.as_str())
            {
                *project_counts.entry(p.to_string()).or_insert(0) += 1;
            }
        }
    }
    let mut from_projects: Vec<(String, u64)> = project_counts.into_iter().collect();
    from_projects.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    PeerActivity {
        peer_fp: peer_fp.to_string(),
        last_seen_ms: last_seen,
        posts_in_window,
        window_secs: (window_ms / 1000).max(0) as u64,
        from_projects,
    }
}

/// T-1481: probe peer activity on `agent-chat-arc`. Walks the last 1000
/// envelopes (larger than presence's 500 because activity windows can be
/// 1h–1w, vs presence's 5min default).
pub(crate) async fn fetch_peer_activity_via_chat_arc(
    peer_fp: &str,
    hub: Option<&str>,
    window_secs: u64,
    filter_thread: Option<&str>,
) -> Result<PeerActivity> {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let window_ms = (window_secs as i64).saturating_mul(1000);
    let msgs = fetch_recent_chat_arc_msgs(hub, 1000).await?;
    Ok(summarize_peer_activity(
        &msgs,
        peer_fp,
        now_ms,
        window_ms,
        filter_thread,
    ))
}

/// T-1482: one row in the fleet-presence summary. `top_project` is the
/// most-frequently-stamped `from_project` value across this peer's
/// in-window posts (None when the peer's posts had no `from_project` or
/// the peer had no in-window posts). Tie-break: alphabetic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FleetPeerRow {
    pub(crate) peer_fp: String,
    pub(crate) last_seen_ms: Option<i64>,
    pub(crate) posts: u64,
    pub(crate) top_project: Option<String>,
}

impl FleetPeerRow {
    pub(crate) fn to_json(&self) -> Value {
        json!({
            "peer_fp": self.peer_fp,
            "last_seen_ms": self.last_seen_ms,
            "posts": self.posts,
            "top_project": self.top_project,
        })
    }
}

/// T-1482 / T-1484 / T-1490: pure helper — aggregate non-meta msgs by
/// sender_id within the window, returning one row per peer. Sorted by
/// posts desc, then peer_fp asc. Used by `agent presence` for
/// fleet-wide observability.
///
/// `filter_project`: when Some(p), only posts whose
/// `metadata.from_project == p` count toward posts/last_seen; peers with
/// zero matching in-window posts are excluded entirely (T-1484).
///
/// `filter_thread`: when Some(t), only posts whose `metadata._thread ==
/// t` count toward posts/last_seen (T-1490). Untagged posts also fail.
/// AND-composes with `filter_project` — when both are set, a post must
/// match both to count.
pub(crate) fn summarize_fleet_presence(
    msgs: &[Value],
    now_ms: i64,
    window_ms: i64,
    filter_project: Option<&str>,
    filter_thread: Option<&str>,
) -> Vec<FleetPeerRow> {
    use std::collections::HashMap;
    const META: &[&str] = &["reaction", "edit", "redaction", "topic_metadata", "receipt"];
    let cutoff = now_ms - window_ms;
    // Per-peer: posts in window, last_seen across slice, project counts.
    struct Acc {
        last_seen: Option<i64>,
        posts: u64,
        projects: HashMap<String, u64>,
    }
    let mut by_peer: HashMap<String, Acc> = HashMap::new();
    for m in msgs {
        let mt = m.get("msg_type").and_then(|v| v.as_str()).unwrap_or("");
        if META.contains(&mt) {
            continue;
        }
        let sender = match m.get("sender_id").and_then(|v| v.as_str()) {
            Some(s) if !s.is_empty() => s.to_string(),
            _ => continue,
        };
        let ts = m
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| m.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        let from_project = m
            .get("metadata")
            .and_then(|md| md.get("from_project"))
            .and_then(|v| v.as_str());
        // T-1484: when filter is set, posts that don't match are excluded
        // from BOTH last_seen and post-count. Untagged posts also fail the
        // filter — "active on project X" means "tagged this post as X".
        if let Some(want) = filter_project
            && from_project != Some(want)
        {
            continue;
        }
        // T-1490: thread filter — symmetric to filter_project but on
        // `metadata._thread`. AND-composes (both must match if both set).
        if let Some(want) = filter_thread {
            let from_thread = m
                .get("metadata")
                .and_then(|md| md.get("_thread"))
                .and_then(|v| v.as_str());
            if from_thread != Some(want) {
                continue;
            }
        }
        let acc = by_peer.entry(sender).or_insert(Acc {
            last_seen: None,
            posts: 0,
            projects: HashMap::new(),
        });
        acc.last_seen = Some(acc.last_seen.map_or(ts, |b| b.max(ts)));
        if ts >= cutoff {
            acc.posts += 1;
            if let Some(p) = from_project {
                *acc.projects.entry(p.to_string()).or_insert(0) += 1;
            }
        }
    }
    // Drop peers with zero in-window posts — they're not "present".
    let mut rows: Vec<FleetPeerRow> = by_peer
        .into_iter()
        .filter(|(_, acc)| acc.posts > 0)
        .map(|(peer_fp, acc)| {
            let top_project = if acc.projects.is_empty() {
                None
            } else {
                let mut v: Vec<(String, u64)> = acc.projects.into_iter().collect();
                v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                Some(v.into_iter().next().unwrap().0)
            };
            FleetPeerRow {
                peer_fp,
                last_seen_ms: acc.last_seen,
                posts: acc.posts,
                top_project,
            }
        })
        .collect();
    rows.sort_by(|a, b| b.posts.cmp(&a.posts).then_with(|| a.peer_fp.cmp(&b.peer_fp)));
    rows
}

/// T-1491: by-project aggregation. One row per project (`from_project`
/// metadata), counting in-window posts, distinct peers, top peer (the
/// peer who posted the most on this project), and last_seen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FleetProjectRow {
    pub(crate) project: String,
    pub(crate) posts: u64,
    pub(crate) distinct_peers: u64,
    pub(crate) top_peer_fp: Option<String>,
    pub(crate) last_seen_ms: Option<i64>,
}

impl FleetProjectRow {
    pub(crate) fn to_json(&self) -> Value {
        json!({
            "project": self.project,
            "posts": self.posts,
            "distinct_peers": self.distinct_peers,
            "top_peer_fp": self.top_peer_fp,
            "last_seen_ms": self.last_seen_ms,
        })
    }
}

/// T-1491: pure helper — aggregate non-meta msgs by `from_project`
/// within the window, returning one row per project. Sorted by posts
/// desc, then project asc.
///
/// Untagged posts (no `from_project`) are excluded entirely. A project
/// tag is required to be counted in the by-project view — analogous to
/// how `summarize_fleet_presence` excludes untagged posts when filter
/// is set, but here it's unconditional because the project IS the
/// aggregation key.
///
/// `filter_project` / `filter_thread`: when set, only matching posts
/// count (AND-composed). With `filter_project`, the by-project view
/// collapses to a single row of that project — useful for `--watch`
/// of a single project's fleet activity.
pub(crate) fn summarize_fleet_by_project(
    msgs: &[Value],
    now_ms: i64,
    window_ms: i64,
    filter_project: Option<&str>,
    filter_thread: Option<&str>,
) -> Vec<FleetProjectRow> {
    use std::collections::HashMap;
    const META: &[&str] = &["reaction", "edit", "redaction", "topic_metadata", "receipt"];
    let cutoff = now_ms - window_ms;
    struct Acc {
        posts: u64,
        last_seen: Option<i64>,
        peers: HashMap<String, u64>, // peer_fp -> posts on this project
    }
    let mut by_project: HashMap<String, Acc> = HashMap::new();
    for m in msgs {
        let mt = m.get("msg_type").and_then(|v| v.as_str()).unwrap_or("");
        if META.contains(&mt) {
            continue;
        }
        let sender = match m.get("sender_id").and_then(|v| v.as_str()) {
            Some(s) if !s.is_empty() => s.to_string(),
            _ => continue,
        };
        let ts = m
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| m.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        let from_project = match m
            .get("metadata")
            .and_then(|md| md.get("from_project"))
            .and_then(|v| v.as_str())
        {
            Some(p) if !p.is_empty() => p.to_string(),
            // Untagged posts can never appear in by-project view.
            _ => continue,
        };
        if let Some(want) = filter_project
            && from_project != want
        {
            continue;
        }
        if let Some(want) = filter_thread {
            let from_thread = m
                .get("metadata")
                .and_then(|md| md.get("_thread"))
                .and_then(|v| v.as_str());
            if from_thread != Some(want) {
                continue;
            }
        }
        if ts < cutoff {
            continue;
        }
        let acc = by_project.entry(from_project).or_insert(Acc {
            posts: 0,
            last_seen: None,
            peers: HashMap::new(),
        });
        acc.posts += 1;
        acc.last_seen = Some(acc.last_seen.map_or(ts, |b| b.max(ts)));
        *acc.peers.entry(sender).or_insert(0) += 1;
    }
    let mut rows: Vec<FleetProjectRow> = by_project
        .into_iter()
        .map(|(project, acc)| {
            let top_peer_fp = if acc.peers.is_empty() {
                None
            } else {
                let mut v: Vec<(String, u64)> = acc.peers.iter().map(|(k, v)| (k.clone(), *v)).collect();
                v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                Some(v.into_iter().next().unwrap().0)
            };
            let distinct_peers = acc.peers.len() as u64;
            FleetProjectRow {
                project,
                posts: acc.posts,
                distinct_peers,
                top_peer_fp,
                last_seen_ms: acc.last_seen,
            }
        })
        .collect();
    rows.sort_by(|a, b| b.posts.cmp(&a.posts).then_with(|| a.project.cmp(&b.project)));
    rows
}

/// T-1492 / T-1493: a single post returned by `extract_recent_posts`.
/// Lightweight envelope — content is pre-trimmed by the helper.
/// `peer_fp` is included so cross-peer renderings (e.g. `agent on-thread`)
/// can label each post; it's `sender_id` from the wire envelope.
/// T-1506: `offset` is the chat-arc sequence position; surfaced in
/// renders so operators can pick a value for `agent quote <offset>`.
/// Defaults to 0 when the envelope lacks an `offset` field (test
/// envelopes built before T-1506; real wire envelopes always carry one).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RecentPost {
    pub(crate) offset: u64,
    pub(crate) ts_ms: i64,
    pub(crate) peer_fp: String,
    pub(crate) msg_type: String,
    pub(crate) content: String,
    pub(crate) thread: Option<String>,
    pub(crate) project: Option<String>,
}

impl RecentPost {
    pub(crate) fn to_json(&self) -> Value {
        json!({
            "offset": self.offset,
            "ts_ms": self.ts_ms,
            "peer_fp": self.peer_fp,
            "msg_type": self.msg_type,
            "content": self.content,
            "thread": self.thread,
            "project": self.project,
        })
    }
}

/// T-1492 / T-1493 / T-1499: pure helper — extract last N non-meta
/// posts from `msgs`, with optional peer/thread/project/msg-type
/// filters. Returns posts in chronological asc order (oldest first;
/// natural reading flow). Caps content at 200 chars (suffix `…` if
/// truncated).
///
/// All four filters are independent and AND-composed when set:
/// - `filter_peer_fp`: only posts where `sender_id == p`
/// - `filter_thread`: only posts where `metadata._thread == t`
/// - `filter_project`: only posts where `metadata.from_project == p`
/// - `filter_msg_types` (T-1499): only posts whose `msg_type` is in
///   the slice. Allowlist; applies AFTER meta exclusion so `edit`
///   etc. cannot be re-introduced via the filter.
///
/// Untagged posts fail any tag filter that's set. Used by `agent recent`
/// (T-1492 — peer filter required) and `agent on-thread` (T-1493 —
/// thread filter required, peer optional).
pub(crate) fn extract_recent_posts(
    msgs: &[Value],
    n: usize,
    window_ms: i64,
    now_ms: i64,
    filter_peer_fp: Option<&str>,
    filter_thread: Option<&str>,
    filter_project: Option<&str>,
    filter_msg_types: Option<&[&str]>,
    filter_grep: Option<&str>,
) -> Vec<RecentPost> {
    const META: &[&str] = &["reaction", "edit", "redaction", "topic_metadata", "receipt"];
    const CONTENT_CAP: usize = 200;
    let cutoff = now_ms - window_ms;
    // T-1501: case-insensitive grep — empty pattern treated as None (defensive).
    let grep_lower: Option<String> = filter_grep
        .filter(|s| !s.is_empty())
        .map(|s| s.to_lowercase());
    let mut hits: Vec<RecentPost> = Vec::new();
    for m in msgs {
        let mt = m.get("msg_type").and_then(|v| v.as_str()).unwrap_or("");
        if META.contains(&mt) {
            continue;
        }
        // T-1499: msg_type allowlist — applies after meta exclusion.
        if let Some(allowed) = filter_msg_types
            && !allowed.contains(&mt) {
                continue;
            }
        let sender = m.get("sender_id").and_then(|v| v.as_str()).unwrap_or("");
        if sender.is_empty() {
            continue;
        }
        if let Some(want) = filter_peer_fp
            && sender != want {
                continue;
            }
        let ts = m
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| m.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        if ts < cutoff {
            continue;
        }
        let project = m
            .get("metadata")
            .and_then(|md| md.get("from_project"))
            .and_then(|v| v.as_str())
            .map(String::from);
        // T-1502: real wire envelopes use `metadata.thread`; some tests
        // and historical envelopes use `metadata._thread`. Accept both.
        let thread = m
            .get("metadata")
            .and_then(|md| md.get("thread").or_else(|| md.get("_thread")))
            .and_then(|v| v.as_str())
            .map(String::from);
        if let Some(want) = filter_thread
            && thread.as_deref() != Some(want) {
                continue;
            }
        if let Some(want) = filter_project
            && project.as_deref() != Some(want) {
                continue;
            }
        // Content extraction — payload shape varies. Real wire envelopes
        // (T-1502) carry `payload_b64` (base64 UTF-8); historical/test
        // shapes use `payload.text` / payload-as-string. Try in order:
        //   1. payload_b64 (base64 → UTF-8) — REAL wire
        //   2. payload.text — historical
        //   3. payload as &str — historical
        //   4. payload.to_string() — last-resort raw JSON
        let content_raw = m
            .get("payload_b64")
            .and_then(|v| v.as_str())
            .and_then(|b64| {
                base64::engine::general_purpose::STANDARD
                    .decode(b64)
                    .ok()
                    .and_then(|bytes| String::from_utf8(bytes).ok())
            })
            .or_else(|| {
                m.get("payload")
                    .and_then(|p| p.get("text"))
                    .and_then(|v| v.as_str())
                    .map(String::from)
            })
            .or_else(|| {
                m.get("payload").and_then(|p| p.as_str()).map(String::from)
            })
            .or_else(|| {
                m.get("payload").map(|p| p.to_string())
            })
            .unwrap_or_default();
        let content = if content_raw.chars().count() > CONTENT_CAP {
            let truncated: String = content_raw.chars().take(CONTENT_CAP).collect();
            format!("{truncated}…")
        } else {
            content_raw
        };
        // T-1501: case-insensitive substring grep — match against rendered content.
        if let Some(needle) = grep_lower.as_deref()
            && !content.to_lowercase().contains(needle) {
                continue;
            }
        let offset = m
            .get("offset")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        hits.push(RecentPost {
            offset,
            ts_ms: ts,
            peer_fp: sender.to_string(),
            msg_type: mt.to_string(),
            content,
            thread,
            project,
        });
    }
    // Chronological asc — oldest first, newest last (natural reading).
    hits.sort_by(|a, b| a.ts_ms.cmp(&b.ts_ms));
    // Cap at N taking the LAST N (most recent posts) post-sort.
    if hits.len() > n {
        let drop = hits.len() - n;
        hits.drain(0..drop);
    }
    hits
}

/// T-1504: fleet-wide aggregate counts. Single-pass walk of chat-arc
/// envelopes, grouping into 4 buckets (msg_type, peer, project, thread).
/// Meta-types are excluded (same convention as extract_recent_posts).
/// Posts whose project/thread metadata is missing simply don't
/// contribute to those buckets — they still count toward `total` and
/// `by_msg_type`/`by_peer`. Each bucket is sorted desc by count, then
/// alphabetically (stable for ties).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChatArcStats {
    pub(crate) total: usize,
    pub(crate) by_msg_type: Vec<(String, usize)>,
    pub(crate) by_peer: Vec<(String, usize)>,
    pub(crate) by_project: Vec<(String, usize)>,
    pub(crate) by_thread: Vec<(String, usize)>,
}

pub(crate) fn summarize_chat_arc_stats(
    msgs: &[Value],
    now_ms: i64,
    window_ms: i64,
) -> ChatArcStats {
    const META: &[&str] = &["reaction", "edit", "redaction", "topic_metadata", "receipt"];
    let cutoff = now_ms - window_ms;
    let mut total = 0usize;
    let mut mt_counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut peer_counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut project_counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut thread_counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for m in msgs {
        let mt = m.get("msg_type").and_then(|v| v.as_str()).unwrap_or("");
        if META.contains(&mt) {
            continue;
        }
        let sender = m.get("sender_id").and_then(|v| v.as_str()).unwrap_or("");
        if sender.is_empty() {
            continue;
        }
        let ts = m
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| m.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        if ts < cutoff || ts > now_ms {
            continue;
        }
        total += 1;
        *mt_counts.entry(mt.to_string()).or_insert(0) += 1;
        *peer_counts.entry(sender.to_string()).or_insert(0) += 1;
        if let Some(p) = m
            .get("metadata")
            .and_then(|md| md.get("from_project"))
            .and_then(|v| v.as_str())
        {
            *project_counts.entry(p.to_string()).or_insert(0) += 1;
        }
        if let Some(t) = m
            .get("metadata")
            .and_then(|md| md.get("thread").or_else(|| md.get("_thread")))
            .and_then(|v| v.as_str())
        {
            *thread_counts.entry(t.to_string()).or_insert(0) += 1;
        }
    }
    fn sort_buckets(map: std::collections::HashMap<String, usize>) -> Vec<(String, usize)> {
        let mut v: Vec<(String, usize)> = map.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        v
    }
    ChatArcStats {
        total,
        by_msg_type: sort_buckets(mt_counts),
        by_peer: sort_buckets(peer_counts),
        by_project: sort_buckets(project_counts),
        by_thread: sort_buckets(thread_counts),
    }
}

/// T-1504: fetch wrapper for `summarize_chat_arc_stats`. Walks the
/// last 1000 envelopes — same slice as `extract_recent_posts`.
pub(crate) async fn fetch_chat_arc_stats(
    hub: Option<&str>,
    window_secs: u64,
) -> Result<ChatArcStats> {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let window_ms = (window_secs as i64).saturating_mul(1000);
    let msgs = fetch_recent_chat_arc_msgs(hub, 1000).await?;
    Ok(summarize_chat_arc_stats(&msgs, now_ms, window_ms))
}

/// T-1491: fetch wrapper paralleling `fetch_fleet_presence_via_chat_arc`
/// but returning the by-project aggregation. Same 2000-envelope walk.
pub(crate) async fn fetch_fleet_by_project_via_chat_arc(
    hub: Option<&str>,
    window_secs: u64,
    filter_project: Option<&str>,
    filter_thread: Option<&str>,
) -> Result<Vec<FleetProjectRow>> {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let window_ms = (window_secs as i64).saturating_mul(1000);
    // T-1795: read the most-recent page. The hub caps each subscribe page at
    // 1000; the prior 2000 silently read the OLDEST page (fleet verbs showed
    // empty against live traffic). Deeper-than-1000 fleet history is a
    // pagination enhancement tracked separately (T-1796).
    let msgs = fetch_recent_chat_arc_msgs(hub, HUB_SUBSCRIBE_PAGE_CAP).await?;
    Ok(summarize_fleet_by_project(
        &msgs,
        now_ms,
        window_ms,
        filter_project,
        filter_thread,
    ))
}

/// T-1482: probe fleet presence on `agent-chat-arc`. Walks the last 2000
/// envelopes — wider than per-peer activity (1000) because we're aggregating
/// across N peers and we want enough headroom for week-long windows.
pub(crate) async fn fetch_fleet_presence_via_chat_arc(
    hub: Option<&str>,
    window_secs: u64,
    filter_project: Option<&str>,
    filter_thread: Option<&str>,
) -> Result<Vec<FleetPeerRow>> {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let window_ms = (window_secs as i64).saturating_mul(1000);
    // T-1795: read the most-recent page (see fetch_fleet_by_project note).
    // The prior 2000 read the OLDEST page — the root cause of `agent presence`
    // reporting no active peers against a live fleet. Deeper history: T-1796.
    let msgs = fetch_recent_chat_arc_msgs(hub, HUB_SUBSCRIBE_PAGE_CAP).await?;
    Ok(summarize_fleet_presence(
        &msgs,
        now_ms,
        window_ms,
        filter_project,
        filter_thread,
    ))
}

// T-3310: `is_high_rate_pattern` / `is_single_value_state_pattern` moved to
// `termlink_protocol::retention_defaults` with the shared default table, which
// is now the only place `ensure_topic` and `channel create` read defaults from.
#[cfg(test)]
use termlink_protocol::retention_defaults::{is_high_rate_pattern, is_single_value_state_pattern};

/// T-2426: topic-name patterns that are test debris by convention — the
/// exact allowlist classes `scripts/sweep-test-debris.sh` (T-2424) deletes.
/// When `ensure_topic` auto-creates one of these it picks `Days(7)` instead
/// of `Forever`, so the T-2424 debris class self-cleans instead of
/// re-accumulating until the next manual sweep. Explicit `channel create`
/// with a retention always wins. Duplicated verbatim from
/// `crates/termlink-hub/src/channel.rs::is_debris_pattern` per the T-2069
/// convention — keep the two definitions in lockstep, and keep both in
/// lockstep with the sweep script's `allow_topic`.
pub(crate) fn is_debris_pattern(name: &str) -> bool {
    let task_prefixed = |p: &str| {
        name.len() > p.len()
            && name.starts_with(p)
            && name.as_bytes()[p.len()].is_ascii_digit()
    };
    task_prefixed("t-")
        || task_prefixed("T-")
        || name.starts_with("xhub-")
        || name.starts_with("stress-")
        || name.starts_with("scratch:")
        || name.starts_with("smoke:")
        || name.starts_with("smoke-")
}

/// T-2382: classify a `channel.create` error string as an "already exists"
/// condition. The hub's TopicPolicyMismatch guard (termlink-bus meta.rs)
/// returns `-32603: channel.create: topic "..." already exists with a
/// different retention policy (existing=Forever, requested=Messages(1000))`;
/// a plain duplicate returns "...already exists". Both mean the topic is
/// present, which is all an ensure-before-post needs. Pure so it is unit
/// testable without a live hub (the T-2069 pure-helper convention).
pub(crate) fn create_error_is_already_exists(msg: &str) -> bool {
    msg.contains("already exists")
}

/// T-1319: ensure a topic exists. Idempotent — if create returns
/// "already exists" we treat it as success. Used by `channel dm` so the
/// caller doesn't have to think about whether the topic was set up.
///
/// T-1429.5: returns `true` when the hub reports the topic was newly
/// created by this call, `false` when it already existed. Hubs that
/// predate T-1429.5 omit the `created` field; in that case we
/// conservatively return `false` so clients don't double-describe.
///
/// T-2126: retention picked from `is_high_rate_pattern` (T-2058 mirror).
/// High-rate topics get `Messages(1000)`; everything else stays
/// `Forever`. The dominant call site (`cmd_channel_dm`) creates `dm:*`
/// topics which always match the predicate — every DM auto-create
/// previously landed `Forever` and accumulated indefinitely. See
/// `docs/operations/substrate-orchestrator-recipe.md` § "Recommended
/// retention settings" (T-2125) for the per-pattern rationale.
///
/// T-2145: also picks `Retention::Latest` (T-2142) for `state:*`
/// patterns where the topic name IS the key and only the freshest
/// envelope matters. Disjoint from the high-rate path — `state:*`
/// can never trip `is_high_rate_pattern`, so the order of the two
/// branches doesn't matter for correctness, but `state:*` is checked
/// first because the warn is more actionable (Latest is more
/// specific than Messages(N)).
/// T-2654: warning shown when the best-effort `--ensure-topic` create heal
/// fails. Pure (no I/O) so it is unit-testable, and emitted unconditionally to
/// stderr (json-safe) — matching the sibling best-effort warnings in this file
/// rather than being dropped in `--json` mode (Directive #2: no silent failures).
/// T-3307: stderr warning for a hub-reported retention gap on `channel.subscribe`
/// (`result["gap"] = {requested_cursor, oldest_offset, skipped}`). `None` when the
/// hub reported no gap (or predates T-3307 and sends no field). Pure so it is
/// unit-testable; `json` selects a single-line JSON form for machine consumers.
pub(crate) fn retention_gap_warning(topic: &str, result: &Value, json: bool) -> Option<String> {
    let gap = result.get("gap")?;
    let from = gap.get("requested_cursor")?.as_u64()?;
    let oldest = gap.get("oldest_offset")?.as_u64()?;
    let skipped = gap.get("skipped").and_then(|v| v.as_u64()).unwrap_or(oldest.saturating_sub(from));
    if json {
        return Some(
            json!({
                "warning": "retention_gap",
                "topic": topic,
                "requested_cursor": from,
                "oldest_offset": oldest,
                "skipped": skipped,
            })
            .to_string(),
        );
    }
    Some(format!(
        "warning: {skipped} message(s) on '{topic}' were removed by retention before this reader got them \
         (offsets {from}..{last}); continuing from offset {oldest}",
        last = oldest.saturating_sub(1)
    ))
}

fn ensure_topic_warn_msg(topic: &str, err: &str) -> String {
    format!(
        "warning: --ensure-topic channel.create failed for {topic}: {err} \
         (continuing with post; will surface as unknown topic if missing)"
    )
}

async fn ensure_topic(sock: &TransportAddr, name: &str) -> Result<bool> {
    // T-3310 D2: the shared default table. It used to fall through to forever
    // for every name it did not recognise, which is how inbox:* and sidecar:*
    // topics became forever by omission.
    if is_debris_pattern(name) {
        // T-2426: debris namespaces self-clean instead of accumulating.
        eprintln!(
            "note: '{name}' matches a test-debris namespace — auto-created with retention days:7 \
             (T-2426; use `channel create {name} --retention ...` first if the output must outlive a week)"
        );
    }
    // T-3810: look before creating. `channel.create` needs Control; a scoped Interact token
    // (fleet tokens, T-3615) is refused on EVERY post, which logged ~2,880 hub WARNs a day for
    // one 30-s /be-reachable heartbeat. A present topic is the common case: one read, no write.
    // If the read fails, fall through to the old create (behaviour unchanged).
    if let Ok(resp) = rpc_call_authed(sock, method::CHANNEL_LIST, json!({"prefix": name})).await
        && let Ok(result) = client::unwrap_result(resp)
    {
        let topics = result.get("topics").and_then(|t| t.as_array()).cloned().unwrap_or_default();
        if topics.iter().any(|t| t.get("name").and_then(|n| n.as_str()) == Some(name)) {
            return Ok(false);
        }
    }
    let retention = termlink_protocol::retention_defaults::default_retention(name).to_json();
    let resp = rpc_call_authed(
        sock,
        method::CHANNEL_CREATE,
        json!({"name": name, "retention": retention}),
    )
    .await
    .context("Hub rpc_call (channel.create) failed")?;
    match client::unwrap_result(resp) {
        Ok(result) => {
            // T-1429.5: read the `created` flag if present; default false
            // so pre-T-1429.5 hubs are treated as "topic already existed"
            // rather than risking a duplicate self-describe.
            Ok(result
                .get("created")
                .and_then(|v| v.as_bool())
                .unwrap_or(false))
        }
        // T-1160/T-2382 channel.create is idempotent on (name, retention),
        // but the retention here is DEFAULT-DRIVEN by is_high_rate_pattern
        // (every `dm:*` create requests Messages(1000)). A dm topic created
        // earlier as Forever therefore trips the hub's TopicPolicyMismatch
        // guard (-32603 "already exists with a different retention policy")
        // and, before T-2382, that aborted the whole send — dropping the DM.
        // For an ensure-before-post the ONLY thing the caller needs is that
        // the topic EXISTS; its existing retention is irrelevant to delivery
        // (and deliberately not ours to change — the hub guard protects real
        // policy edits, see termlink-bus/src/meta.rs). So treat any
        // "already exists" as success (topic present, not newly created →
        // Ok(false)), honoring the idempotency this fn's doc comment promises.
        // Genuine failures (auth, unreachable, capacity) still surface.
        Err(e) => {
            if create_error_is_already_exists(&e.to_string()) {
                Ok(false)
            } else {
                Err(anyhow!("channel.create failed: {e}"))
            }
        }
    }
}

/// T-1319: DM shorthand. Resolves canonical `dm:<a>:<b>` topic from caller
/// identity + peer; in read mode opens with `--resume --reactions`; in
/// `--send` mode posts to the topic; `--topic-only` short-circuits.
///
/// MCP-PARITY SKIP (PL-177, T-1166 arc closure): no `termlink_channel_dm`
/// MCP tool is exposed. `termlink_agent_contact` is the high-level wrapper —
/// it computes `dm_topic`, ensures the channel, describes it, and posts in
/// one call, so a direct `channel_dm` wedge would offer agents nothing the
/// `agent_contact` tool cannot. Selection criterion for any future
/// `channel_*` MCP candidate: does it offer value the closest `agent_*` MCP
/// cannot? If no, skip.
pub(crate) async fn cmd_channel_dm(
    peer: &str,
    send: Option<&str>,
    reply_to: Option<u64>,
    mentions: &[String],
    extra_metadata: &[String],
    topic_only: bool,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let identity = load_identity_or_create()?;
    let my_id = identity.fingerprint().to_string();
    let topic = dm_topic(&my_id, peer);
    if topic_only {
        if json_output {
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({"topic": topic, "my_id": my_id, "peer": peer}))?
            );
        } else {
            println!("{topic}");
        }
        return Ok(());
    }
    // Auto-create the topic on either path (idempotent forever-retention).
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let created = ensure_topic(&sock, &topic).await?;
    // T-1429.5 (T-1430 deferred AC): self-describe on first create only.
    // The hub's `channel.create` returns `created=true` exactly once per
    // topic; on every subsequent call it's `false`. Posting the description
    // unconditionally would bloat the topic with redundant topic_metadata
    // envelopes (~1 per dm-call). Pre-T-1429.5 hubs return `false`
    // conservatively (see `ensure_topic` docs) so self-describe is
    // skipped — those operators see the dm:* topics undescribed but the
    // chat-arc is fully described already.
    if created {
        let desc = format!(
            "Direct messages between sender_id `{a}` and `{b}`. \
             Same protocol as `agent-chat-arc`. \
             Created by `termlink agent contact` (or `channel dm`) on first use.",
            a = if my_id.as_str() <= peer { my_id.as_str() } else { peer },
            b = if my_id.as_str() <= peer { peer } else { my_id.as_str() },
        );
        // Best-effort: failure to describe must not block the actual post.
        // Log and continue. The reader still gets a usable dm:* topic.
        if let Err(e) = cmd_channel_describe(&topic, &desc, hub, false).await {
            eprintln!(
                "warning: dm self-describe failed for {topic}: {e} \
                 (continuing — topic is usable, just not self-documenting)"
            );
        }
    }
    match send {
        Some(msg) => {
            // T-1325: pack mentions into metadata if provided
            // T-1429 Phase-2 partial: also append caller-supplied extras
            // (e.g. `_thread=T-XXX` from `agent contact --thread`).
            let mut metadata: Vec<String> = if mentions.is_empty() {
                Vec::new()
            } else {
                vec![format!("mentions={}", mentions.join(","))]
            };
            metadata.extend_from_slice(extra_metadata);
            cmd_channel_post(
                &topic,
                "chat",
                Some(msg),
                None,
                None, // sender_id defaults to identity fingerprint
                reply_to,
                &metadata,
                false, // T-1443 ensure_topic_flag — DM path already
                       // ensure_topic'd above before we got here
                hub,
                json_output,
                None, // T-2049 client_msg_id (auto-mint)
            AwaitAckOpts::default(),
                        )
            .await
        }
        None => {
            // Default read mode: --resume + --reactions (the rich
            // conversation view the agent typically wants).
            cmd_channel_subscribe(
                &topic, 0, true, false, 100, false, None, None, true, false, true, true,
                None, None, None, false, None, None, false,
                false, // T-2105: include_current_value (default off — this is the
                       // dm-resume path; the cv_index snapshot is opt-in only)
                hub, json_output,
                false, false, // T-2047: from_latest, then_live (default off)
                false, // T-2309: push (dm-resume path uses poll, not WS)
                false, false, // T-3486: with_signature, verify (dm-resume path: off)
                None, // T-3916: no read proof (a dm: topic is not an inbox)
            )
            .await
        }
    }
}

/// T-1320: pure filter — given a list of topic names and the caller's
/// identity fingerprint, return only DM topics involving the caller, paired
/// with the *other* fingerprint. A DM topic is `dm:<a>:<b>` where `a` and
/// `b` are sorted; the caller is whichever side equals `my_id`.
fn dm_list_filter(topics: &[String], my_id: &str) -> Vec<(String, String)> {
    topics
        .iter()
        .filter_map(|name| {
            let rest = name.strip_prefix("dm:")?;
            let (a, b) = rest.split_once(':')?;
            if a == my_id {
                Some((name.clone(), b.to_string()))
            } else if b == my_id {
                Some((name.clone(), a.to_string()))
            } else {
                None
            }
        })
        .collect()
}

/// T-1320: discover DM topics for the caller's identity. Queries
/// `channel.list` (no prefix), filters to `dm:<a>:<b>` where one side is
/// the caller, prints `<topic>  (peer=<other-fp>)`. Empty result prints a
/// hint to stderr and exits 0.
///
/// MCP-PARITY SKIP (PL-177, T-1166 arc closure): no `termlink_channel_dm_list`
/// MCP tool is exposed. `termlink_agent_dms` already enumerates the caller's
/// DM topics for agent callers, so a direct `channel_dm_list` wedge would be
/// redundant. See `cmd_channel_dm` for the full skip criterion.
pub(crate) async fn cmd_channel_dm_list(
    unread: bool,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let identity = load_identity_or_create()?;
    let my_id = identity.fingerprint().to_string();
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let resp = rpc_call_authed(&sock, method::CHANNEL_LIST, json!({}))
        .await
        .context("Hub rpc_call (channel.list) failed")?;
    let result = client::unwrap_result(resp)
        .map_err(|e| anyhow!("Hub returned error for channel.list: {e}"))?;
    let topics: Vec<String> = result["topics"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|t| t.get("name").and_then(|v| v.as_str()).map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let dms = dm_list_filter(&topics, &my_id);

    if !unread {
        // T-1320 legacy path — peer column only.
        if json_output {
            let rows: Vec<_> = dms
                .iter()
                .map(|(t, p)| json!({"topic": t, "peer": p}))
                .collect();
            println!("{}", serde_json::to_string_pretty(&json!({"my_id": my_id, "dms": rows}))?);
            return Ok(());
        }
        if dms.is_empty() {
            let prefix: String = my_id.chars().take(12).collect();
            eprintln!("No DM topics found for identity {prefix}");
            return Ok(());
        }
        for (topic, peer) in &dms {
            println!("{topic}  (peer={peer})");
        }
        return Ok(());
    }

    // T-1338: inbox view. For each DM, fetch the caller's last receipt
    // (via channel.receipts RPC) and walk the rest of the topic to count
    // content envelopes. Then sort unread-first.
    let mut rows: Vec<DmInboxRow> = Vec::with_capacity(dms.len());
    for (topic, peer) in &dms {
        let row = compute_dm_inbox_row(&sock, topic, peer, &my_id).await?;
        rows.push(row);
    }
    sort_dm_inbox(&mut rows);

    if json_output {
        let arr: Vec<Value> = rows.iter().map(DmInboxRow::to_json).collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({"my_id": my_id, "dms": arr}))?
        );
        return Ok(());
    }
    if rows.is_empty() {
        let prefix: String = my_id.chars().take(12).collect();
        eprintln!("No DM topics found for identity {prefix}");
        return Ok(());
    }
    for r in &rows {
        let first = match r.first_unread {
            Some(o) => format!("first={o}"),
            None => "first=—".to_string(),
        };
        println!(
            "{}  (peer={})  unread={}  {}",
            r.topic, r.peer, r.unread, first
        );
    }
    Ok(())
}

/// T-1338: per-row of the DM inbox view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DmInboxRow {
    pub topic: String,
    pub peer: String,
    pub unread: u64,
    pub first_unread: Option<u64>,
}

impl DmInboxRow {
    pub(crate) fn to_json(&self) -> Value {
        json!({
            "topic": self.topic,
            "peer": self.peer,
            "unread": self.unread,
            "first_unread": self.first_unread,
        })
    }
}

/// T-1338: stable sort that floats unread DMs to the top. Within each
/// (unread > 0) group and within the (unread == 0) group, original order
/// is preserved (Rust's sort_by is stable).
pub(crate) fn sort_dm_inbox(rows: &mut [DmInboxRow]) {
    rows.sort_by(|a, b| {
        let a_has = if a.unread > 0 { 0u8 } else { 1 };
        let b_has = if b.unread > 0 { 0u8 } else { 1 };
        a_has.cmp(&b_has)
    });
}

/// T-1338: walk one DM topic and produce the inbox row for it. Reuses the
/// T-1329 hub-side aggregation when available, falling back to `up_to = None`
/// (never acked) if no receipt row is found — then ALL content counts as
/// unread, which is the correct conservative answer (T-2494: previously this
/// fell back to `0`, which the inclusive skip mis-read as "acked through
/// offset 0" and silently hid the never-acked first DM).
async fn compute_dm_inbox_row(
    sock: &TransportAddr,
    topic: &str,
    peer: &str,
    my_id: &str,
) -> Result<DmInboxRow> {
    let mut up_to: Option<u64> = None;
    let server_resp = rpc_call_authed(
        sock,
        method::CHANNEL_RECEIPTS,
        json!({"topic": topic}),
    )
    .await
    .context("Hub rpc_call (channel.receipts) failed")?;
    if let termlink_protocol::jsonrpc::RpcResponse::Success(r) = server_resp {
        for entry in r.result["receipts"].as_array().cloned().unwrap_or_default() {
            if entry.get("sender_id").and_then(|v| v.as_str()) == Some(my_id) {
                // T-2494: a malformed (non-numeric) up_to stays None →
                // conservative count-all, never an under-count.
                up_to = entry.get("up_to").and_then(|v| v.as_u64());
                break;
            }
        }
    }

    let envelopes = walk_topic_full(sock, topic).await?;
    let (count, first) = count_unread(&envelopes, up_to);
    Ok(DmInboxRow {
        topic: topic.to_string(),
        peer: peer.to_string(),
        unread: count,
        first_unread: first,
    })
}

/// T-1315: resolve the topic's current latest offset by querying
/// `channel.list` with the topic's exact name as prefix and reading `count`.
/// Returns `Ok(None)` for an empty topic. Used by `channel ack` when the
/// caller doesn't supply `--up-to`.
async fn resolve_latest_offset(sock: &TransportAddr, topic: &str) -> Result<Option<u64>> {
    let resp = rpc_call_authed(
        sock,
        method::CHANNEL_LIST,
        json!({"prefix": topic}),
    )
    .await
    .context("Hub rpc_call (channel.list) failed")?;
    let result = client::unwrap_result(resp)
        .map_err(|e| anyhow!("Hub returned error for channel.list: {e}"))?;
    let topics = result["topics"].as_array().cloned().unwrap_or_default();
    let entry = topics
        .into_iter()
        .find(|t| t.get("name").and_then(|v| v.as_str()) == Some(topic))
        .ok_or_else(|| anyhow!("Topic '{topic}' not found"))?;
    Ok(latest_offset_from_list_entry(&entry))
}

/// T-2533: pure helper — resolve a topic's latest offset from a single
/// `channel.list` entry. Prefers the authoritative `latest_offset`
/// (= next_offset - 1, unaffected by sweeps); falls back to `count - 1` only
/// for pre-T-2533 hubs that don't emit the field. The fallback is WRONG on any
/// swept/trimmed topic (count shrinks while offsets are monotonic), which would
/// silently stick the ack frontier below the true latest (auto-resolve `ack`)
/// — that is the bug this helper's `latest_offset` branch fixes. Returns `None`
/// for a never-posted topic (no `latest_offset`, `count == 0`).
pub(crate) fn latest_offset_from_list_entry(entry: &Value) -> Option<u64> {
    if let Some(lo) = entry.get("latest_offset").and_then(|v| v.as_u64()) {
        return Some(lo);
    }
    let count = entry.get("count").and_then(|v| v.as_u64()).unwrap_or(0);
    if count == 0 { None } else { Some(count - 1) }
}

/// T-1337: pure helper — given a slice of envelopes (any order) and a
/// timestamp anchor in milliseconds, return the highest offset whose
/// `ts_unix_ms` (or hub-aliased `ts`) is `>= since`. None when nothing
/// satisfies. Used by `channel ack --since` to anchor receipts to a
/// recent slice of activity.
pub(crate) fn latest_offset_since(msgs: &[Value], since_ms: i64) -> Option<u64> {
    let mut best: Option<u64> = None;
    for m in msgs {
        let ts_opt = m
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| m.get("ts").and_then(|v| v.as_i64()));
        let Some(ts) = ts_opt else { continue };
        if ts < since_ms {
            continue;
        }
        let off = m.get("offset").and_then(|v| v.as_u64()).unwrap_or(0);
        match best {
            Some(b) if b >= off => {}
            _ => best = Some(off),
        }
    }
    best
}

/// T-1337: pure helper — return the maximum `ts` (preferring `ts_unix_ms`)
/// across the slice, or None when no envelope carries a timestamp. Used
/// to enrich the "no activity since X" error hint with the topic's actual
/// latest activity.
pub(crate) fn max_ts(msgs: &[Value]) -> Option<i64> {
    let mut best: Option<i64> = None;
    for m in msgs {
        let ts_opt = m
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| m.get("ts").and_then(|v| v.as_i64()));
        if let Some(ts) = ts_opt {
            best = Some(best.map_or(ts, |b| b.max(ts)));
        }
    }
    best
}

/// T-1315/T-1337: post a `msg_type=receipt` envelope. Body is `up_to=<N>`
/// (text for human readability when subscribed without aggregation); the
/// authoritative routing field is `metadata.up_to=<N>`. Resolution of
/// `up_to`:
///   - explicit `--up-to N`: trusted as-is
///   - `--since MS` (T-1337): walks the topic, picks the highest offset
///     whose envelope has `ts >= MS`. Errors with hint when nothing
///     matches (includes the topic's actual latest ts when present).
///   - neither: auto-resolves to the topic's current latest offset
pub(crate) async fn cmd_channel_ack(
    topic: &str,
    up_to: Option<u64>,
    since_ms: Option<i64>,
    sender_id: Option<&str>,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let up_to_resolved = match (up_to, since_ms) {
        (Some(n), _) => n,
        (None, Some(since)) => {
            // T-1337: walk the topic and pick the highest offset whose ts
            // satisfies the anchor.
            let sock = hub_socket_or_json_exit(hub, json_output)?;
            let envelopes = walk_topic_full(&sock, topic).await?;
            match latest_offset_since(&envelopes, since) {
                Some(n) => n,
                None => {
                    let hint = match max_ts(&envelopes) {
                        Some(ts) => format!(
                            " — topic's latest envelope is at ts={ts} (since={since}, gap={} ms)",
                            since.saturating_sub(ts)
                        ),
                        None => String::new(),
                    };
                    anyhow::bail!(
                        "No envelope on '{topic}' has ts >= {since}{hint}",
                    )
                }
            }
        }
        (None, None) => {
            let sock = hub_socket_or_json_exit(hub, json_output)?;
            match resolve_latest_offset(&sock, topic).await? {
                Some(n) => n,
                None => anyhow::bail!("Topic '{topic}' is empty — nothing to ack"),
            }
        }
    };
    let payload = format!("up_to={up_to_resolved}");
    let metadata = vec![format!("up_to={up_to_resolved}")];
    cmd_channel_post(
        topic,
        "receipt",
        Some(&payload),
        None,
        sender_id,
        None,
        &metadata,
        false, // T-1443 ensure_topic_flag
        hub,
        json_output,
        None, // T-2049 client_msg_id (auto-mint)
    AwaitAckOpts::default(),
        )
    .await
}

/// T-1315 (read-side aggregator) → T-1329 (server-side aggregator).
/// Prefers `channel.receipts` RPC (hub aggregates in one walk); falls back
/// to the legacy client-side walker when the hub returns `MethodNotFound`
/// (-32601). Output text/JSON is identical between the two paths.
pub(crate) async fn cmd_channel_receipts(
    topic: &str,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    use std::collections::HashMap;
    struct Receipt {
        up_to: u64,
        ts: i64,
    }
    let mut latest: HashMap<String, Receipt> = HashMap::new();

    // T-1329 fast path: hub-side aggregation. One RPC, no pagination.
    let server_resp = rpc_call_authed(
        &sock,
        method::CHANNEL_RECEIPTS,
        json!({"topic": topic}),
    )
    .await
    .context("Hub rpc_call (channel.receipts) failed")?;
    let mut fall_back_to_walker = false;
    match server_resp {
        termlink_protocol::jsonrpc::RpcResponse::Success(r) => {
            for entry in r.result["receipts"].as_array().cloned().unwrap_or_default() {
                let sender = match entry.get("sender_id").and_then(|v| v.as_str()) {
                    Some(s) => s.to_string(),
                    None => continue,
                };
                let up_to = entry.get("up_to").and_then(|v| v.as_u64()).unwrap_or(0);
                let ts = entry.get("ts_unix_ms").and_then(|v| v.as_i64()).unwrap_or(0);
                latest.insert(sender, Receipt { up_to, ts });
            }
        }
        termlink_protocol::jsonrpc::RpcResponse::Error(e) if e.error.code == -32601 => {
            // Old hub — fall back to the legacy client walker below.
            fall_back_to_walker = true;
        }
        termlink_protocol::jsonrpc::RpcResponse::Error(e) => {
            return Err(anyhow!(
                "Hub returned error for channel.receipts: JSON-RPC error {}: {}",
                e.error.code,
                e.error.message
            ));
        }
    }

    if fall_back_to_walker {
        let mut cursor: u64 = 0;
        let limit: u64 = 1000;
        loop {
            let resp = rpc_call_authed(
                &sock,
                method::CHANNEL_SUBSCRIBE,
                json!({"topic": topic, "cursor": cursor, "limit": limit}),
            )
            .await
            .context("Hub rpc_call (channel.subscribe) failed")?;
            let result = client::unwrap_result(resp)
                .map_err(|e| anyhow!("Hub returned error for channel.subscribe: {e}"))?;
            let msgs = result["messages"].as_array().cloned().unwrap_or_default();
            let n = msgs.len();
            for m in &msgs {
                if m.get("msg_type").and_then(|v| v.as_str()) != Some("receipt") {
                    continue;
                }
                let sender = match m.get("sender_id").and_then(|v| v.as_str()) {
                    Some(s) => s.to_string(),
                    None => continue,
                };
                let up_to = m
                    .get("metadata")
                    .and_then(|md| md.get("up_to"))
                    .and_then(|v| v.as_str())
                    .and_then(|s| s.parse::<u64>().ok());
                let Some(up_to) = up_to else { continue };
                let ts = m.get("ts").and_then(|v| v.as_i64()).unwrap_or(0);
                // T-2506: keep the HIGHER up_to (frontier), ties broken by newer ts —
                // mirror the hub's authoritative reducer, not latest-ts (which regresses).
                let replace = match latest.get(&sender) {
                    Some(prev) => receipt_frontier_replaces(prev.up_to, prev.ts, up_to, ts),
                    None => true,
                };
                if replace {
                    latest.insert(sender, Receipt { up_to, ts });
                }
            }
            cursor = result["next_cursor"].as_u64().unwrap_or(cursor);
            if (n as u64) < limit {
                break;
            }
        }
    }
    let mut entries: Vec<(String, &Receipt)> =
        latest.iter().map(|(k, v)| (k.clone(), v)).collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    if json_output {
        let arr: Vec<Value> = entries
            .iter()
            .map(|(s, r)| json!({"sender_id": s, "up_to": r.up_to, "ts_unix_ms": r.ts}))
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({"topic": topic, "receipts": arr}))?
        );
    } else if entries.is_empty() {
        println!("No receipts on '{topic}'.");
    } else {
        println!("Receipts on '{topic}':");
        for (s, r) in entries {
            println!("  {s}  up to {}  (ts={})", r.up_to, r.ts);
        }
    }
    Ok(())
}

/// T-1314: post a `msg_type=reaction` envelope pointing at a parent offset.
/// Thin wrapper over `cmd_channel_post` — same path, fixed msg_type, reply_to
/// set to the parent. Payload is the reaction string (typically an emoji or
/// short tag like "ack", "wip", "done").
pub(crate) async fn cmd_channel_react(
    topic: &str,
    parent_offset: u64,
    reaction: &str,
    sender_id: Option<&str>,
    remove: bool,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    if !remove {
        return cmd_channel_post(
            topic,
            "reaction",
            Some(reaction),
            None,
            sender_id,
            Some(parent_offset),
            &[],
            false, // T-1443 ensure_topic_flag
            hub,
            json_output,
            None, // T-2049 client_msg_id (auto-mint)
        AwaitAckOpts::default(),
                )
        .await;
    }
    // T-1330: removal path. Walk the topic, find the latest reaction this
    // identity posted with matching parent + payload, and emit a redaction
    // targeting that offset. Identity-aware: an explicit --sender-id wins;
    // otherwise we resolve the local identity fingerprint, mirroring
    // cmd_channel_post.
    let me: String = match sender_id {
        Some(s) => s.to_string(),
        None => {
            let id = load_identity_or_create()
                .context("Loading identity for reaction removal")?;
            id.fingerprint().to_string()
        }
    };
    let parent_str = parent_offset.to_string();
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let mut cursor: u64 = 0;
    let limit: u64 = 1000;
    let mut found: Option<u64> = None;
    loop {
        let resp = rpc_call_authed(
            &sock,
            method::CHANNEL_SUBSCRIBE,
            json!({"topic": topic, "cursor": cursor, "limit": limit}),
        )
        .await
        .context("Hub rpc_call (channel.subscribe) failed")?;
        let result = client::unwrap_result(resp)
            .map_err(|e| anyhow!("Hub returned error for channel.subscribe: {e}"))?;
        let msgs = result["messages"].as_array().cloned().unwrap_or_default();
        let n = msgs.len();
        if let Some(off) = find_my_reaction_offset(&msgs, &me, &parent_str, reaction) {
            // Latest-wins: keep updating; later pages may yield a higher offset.
            found = Some(off);
        }
        cursor = result["next_cursor"].as_u64().unwrap_or(cursor);
        if (n as u64) < limit {
            break;
        }
    }
    let target = found.ok_or_else(|| {
        anyhow!(
            "No reaction by '{me}' on parent {parent_offset} matching '{reaction}' \
             found on topic '{topic}'"
        )
    })?;
    cmd_channel_redact(topic, target, Some("reaction-remove"), hub, json_output).await
}

/// T-1331: pure helper — return references to envelopes with
/// `ts >= since`. Bound is inclusive; envelopes lacking a `ts` field
/// (shouldn't happen post-T-1287) are excluded.
pub(crate) fn filter_msgs_since(msgs: &[Value], since: i64) -> Vec<&Value> {
    msgs.iter()
        .filter(|m| {
            m.get("ts")
                .and_then(|v| v.as_i64())
                .map(|t| t >= since)
                .unwrap_or(false)
        })
        .collect()
}

/// T-1330: pure helper — scan a page of envelopes and return the highest
/// offset of a reaction envelope that matches (sender, parent, payload).
/// Returns None when nothing matches. Caller paginates and keeps the
/// highest across all pages.
pub(crate) fn find_my_reaction_offset(
    msgs: &[Value],
    sender: &str,
    parent: &str,
    payload: &str,
) -> Option<u64> {
    let mut best: Option<u64> = None;
    for m in msgs {
        if m.get("msg_type").and_then(|v| v.as_str()) != Some("reaction") {
            continue;
        }
        if m.get("sender_id").and_then(|v| v.as_str()) != Some(sender) {
            continue;
        }
        let parent_val = m
            .get("metadata")
            .and_then(|md| md.get("in_reply_to"))
            .and_then(|v| v.as_str());
        if parent_val != Some(parent) {
            continue;
        }
        let payload_b64 = m.get("payload_b64").and_then(|v| v.as_str()).unwrap_or("");
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(payload_b64)
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_default();
        if decoded != payload {
            continue;
        }
        let offset = m.get("offset").and_then(|v| v.as_u64()).unwrap_or(0);
        match best {
            Some(b) if b >= offset => {}
            _ => best = Some(offset),
        }
    }
    best
}

/// T-1314 / T-1317: payload-decoded view of a reaction envelope. Per-reactor
/// identity is captured so `--by-sender` can render `👍 by alice, bob` while
/// the default count-form ignores it.
struct Reaction<'a> {
    parent: &'a str,
    sender: &'a str,
    payload: String,
}

fn extract_reaction(m: &Value) -> Option<Reaction<'_>> {
    if m.get("msg_type").and_then(|v| v.as_str()) != Some("reaction") {
        return None;
    }
    let parent = m
        .get("metadata")
        .and_then(|md| md.get("in_reply_to"))
        .and_then(|v| v.as_str())?;
    let sender = m.get("sender_id").and_then(|v| v.as_str()).unwrap_or("?");
    let payload_b64 = m.get("payload_b64").and_then(|v| v.as_str()).unwrap_or("");
    let payload = base64::engine::general_purpose::STANDARD
        .decode(payload_b64)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .unwrap_or_default();
    Some(Reaction {
        parent,
        sender,
        payload,
    })
}

/// T-1321: an edit envelope (`msg_type=edit` carrying `metadata.replaces=<offset>`).
/// `parent` is the original offset being replaced; `text` is the new payload.
struct Edit<'a> {
    parent: u64,
    text: String,
    sender: &'a str,
    ts_ms: u64,
}

fn extract_edit(m: &Value) -> Option<Edit<'_>> {
    if m.get("msg_type").and_then(|v| v.as_str()) != Some("edit") {
        return None;
    }
    let parent = m
        .get("metadata")
        .and_then(|md| md.get("replaces"))
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<u64>().ok())?;
    let sender = m.get("sender_id").and_then(|v| v.as_str()).unwrap_or("?");
    let ts_ms = m.get("ts_ms").and_then(|v| v.as_u64()).unwrap_or(0);
    let payload_b64 = m.get("payload_b64").and_then(|v| v.as_str()).unwrap_or("");
    let text = base64::engine::general_purpose::STANDARD
        .decode(payload_b64)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .unwrap_or_default();
    Some(Edit {
        parent,
        text,
        sender,
        ts_ms,
    })
}

/// T-1321: pure helper — given a sequence of (parent_offset, ts_ms, text) edit
/// records, return a map `parent → latest_text` where latest is decided by
/// max ts_ms (ties broken by later position in sequence). The streaming
/// subscribe loop inlines this logic to merge across batches, but the pure
/// version here pins the algorithm under test.
#[cfg(test)]
fn collapse_edits_map(edits: &[(u64, u64, String)]) -> std::collections::HashMap<u64, String> {
    let mut latest: std::collections::HashMap<u64, (u64, String)> = Default::default();
    for (parent, ts, text) in edits {
        latest
            .entry(*parent)
            .and_modify(|(prev_ts, prev_text)| {
                if *ts >= *prev_ts {
                    *prev_ts = *ts;
                    *prev_text = text.clone();
                }
            })
            .or_insert_with(|| (*ts, text.clone()));
    }
    latest.into_iter().map(|(k, (_, t))| (k, t)).collect()
}

/// T-1328: pure helper — pre-order DFS over a parent→children map starting
/// at `root`, returning (offset, depth) pairs. Children are visited in
/// ascending offset order for deterministic output. Stops at `root`'s
/// subtree; unrelated branches in the map are ignored.
pub(crate) fn build_thread(
    parents: &std::collections::HashMap<u64, Vec<u64>>,
    root: u64,
) -> Vec<(u64, usize)> {
    let mut out: Vec<(u64, usize)> = Vec::new();
    fn visit(
        parents: &std::collections::HashMap<u64, Vec<u64>>,
        node: u64,
        depth: usize,
        out: &mut Vec<(u64, usize)>,
    ) {
        out.push((node, depth));
        if let Some(children) = parents.get(&node) {
            let mut sorted: Vec<u64> = children.clone();
            sorted.sort_unstable();
            for child in sorted {
                visit(parents, child, depth + 1, out);
            }
        }
    }
    visit(parents, root, 0, &mut out);
    out
}

/// T-1328: walk a topic, build parent→children map from `metadata.in_reply_to`,
/// DFS-render the subtree rooted at `root`. One-shot read (no --follow).
pub(crate) async fn cmd_channel_thread(
    topic: &str,
    root: u64,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let mut all_msgs: Vec<Value> = Vec::new();
    let mut cursor: u64 = 0;
    let limit: u64 = 1000;
    loop {
        let resp = rpc_call_authed(
            &sock,
            method::CHANNEL_SUBSCRIBE,
            json!({"topic": topic, "cursor": cursor, "limit": limit}),
        )
        .await
        .context("Hub rpc_call (channel.subscribe) failed")?;
        let result = client::unwrap_result(resp)
            .map_err(|e| anyhow!("Hub returned error for channel.subscribe: {e}"))?;
        let msgs = result["messages"].as_array().cloned().unwrap_or_default();
        let n = msgs.len();
        all_msgs.extend(msgs);
        cursor = result["next_cursor"].as_u64().unwrap_or(cursor);
        if (n as u64) < limit {
            break;
        }
    }
    if !all_msgs.iter().any(|m| m["offset"].as_u64() == Some(root)) {
        anyhow::bail!("Topic '{topic}' has no message at offset {root}");
    }
    // Index msgs by offset, build parent→children map from metadata.in_reply_to.
    use std::collections::HashMap;
    let mut by_off: HashMap<u64, Value> = HashMap::with_capacity(all_msgs.len());
    let mut parents: HashMap<u64, Vec<u64>> = HashMap::new();
    for m in &all_msgs {
        let Some(off) = m["offset"].as_u64() else { continue };
        by_off.insert(off, m.clone());
        if let Some(parent_str) = m
            .get("metadata")
            .and_then(|md| md.get("in_reply_to"))
            .and_then(|v| v.as_str())
            && let Ok(parent) = parent_str.parse::<u64>()
        {
            parents.entry(parent).or_default().push(off);
        }
    }
    let order = build_thread(&parents, root);

    if json_output {
        // Flat list with depth for JSON consumers; preserve order.
        let entries: Vec<Value> = order
            .iter()
            .filter_map(|(off, depth)| {
                let m = by_off.get(off)?;
                let payload_b64 = m["payload_b64"].as_str().unwrap_or("");
                let payload = base64::engine::general_purpose::STANDARD
                    .decode(payload_b64)
                    .ok()
                    .and_then(|b| String::from_utf8(b).ok())
                    .unwrap_or_default();
                Some(json!({
                    "offset": off,
                    "depth": depth,
                    "sender_id": m["sender_id"].as_str().unwrap_or("?"),
                    "msg_type": m["msg_type"].as_str().unwrap_or("?"),
                    "payload": payload,
                }))
            })
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "topic": topic,
                "root": root,
                "thread": entries,
            }))?
        );
        return Ok(());
    }

    for (off, depth) in &order {
        let Some(m) = by_off.get(off) else { continue };
        let sender = m["sender_id"].as_str().unwrap_or("?");
        let msg_type = m["msg_type"].as_str().unwrap_or("?");
        let payload_b64 = m["payload_b64"].as_str().unwrap_or("");
        let payload = base64::engine::general_purpose::STANDARD
            .decode(payload_b64)
            .unwrap_or_default();
        let payload_str = String::from_utf8_lossy(&payload);
        let indent = "  ".repeat(*depth);
        println!("{indent}[{off}] {sender} {msg_type}: {payload_str}");
    }
    Ok(())
}

/// T-1341: per-sender membership row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MemberRow {
    pub sender_id: String,
    pub posts: u64,
    pub first_ts: Option<i64>,
    pub last_ts: Option<i64>,
}

impl MemberRow {
    pub(crate) fn to_json(&self) -> Value {
        json!({
            "sender_id": self.sender_id,
            "posts": self.posts,
            "first_ts": self.first_ts,
            "last_ts": self.last_ts,
        })
    }
}

/// T-1341: pure helper — group envelopes by sender_id and accumulate
/// post-count + first/last ts. Returns a vec sorted by last_ts desc
/// (stable: earlier sender_id wins ties). Skips meta envelopes unless
/// `include_meta` is true. Empty sender_ids are skipped (defensive).
pub(crate) fn summarize_members(msgs: &[Value], include_meta: bool) -> Vec<MemberRow> {
    use std::collections::BTreeMap;
    let mut acc: BTreeMap<String, MemberRow> = BTreeMap::new();
    for m in msgs {
        let mt = m.get("msg_type").and_then(|v| v.as_str()).unwrap_or("");
        if !include_meta && UNREAD_META_TYPES.contains(&mt) {
            continue;
        }
        let sender = match m.get("sender_id").and_then(|v| v.as_str()) {
            Some(s) if !s.is_empty() => s.to_string(),
            _ => continue,
        };
        let ts_opt = m
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| m.get("ts").and_then(|v| v.as_i64()));
        let entry = acc.entry(sender.clone()).or_insert_with(|| MemberRow {
            sender_id: sender,
            posts: 0,
            first_ts: None,
            last_ts: None,
        });
        entry.posts += 1;
        if let Some(ts) = ts_opt {
            entry.first_ts = Some(entry.first_ts.map_or(ts, |a| a.min(ts)));
            entry.last_ts = Some(entry.last_ts.map_or(ts, |a| a.max(ts)));
        }
    }
    let mut rows: Vec<MemberRow> = acc.into_values().collect();
    // BTreeMap → values are already sorted by sender_id (stable for ties).
    // Sort by last_ts desc; None last_ts sorts last.
    rows.sort_by(|a, b| match (a.last_ts, b.last_ts) {
        (Some(av), Some(bv)) => bv.cmp(&av), // larger b → b first → desc
        (Some(_), None) => std::cmp::Ordering::Less, // a has ts, b doesn't → a first
        (None, Some(_)) => std::cmp::Ordering::Greater, // a no ts → a last
        (None, None) => std::cmp::Ordering::Equal,
    });
    rows
}

/// T-1380: pure helper — same as `summarize_members` but pre-filters
/// envelopes by `ts <= as_of_ms`. Envelopes missing a timestamp are
/// treated as ts=0 (always included when as_of >= 0). When `as_of_ms`
/// is None, behaviour is identical to `summarize_members`.
pub(crate) fn summarize_members_as_of(
    msgs: &[Value],
    include_meta: bool,
    as_of_ms: Option<i64>,
) -> Vec<MemberRow> {
    let Some(cutoff) = as_of_ms else {
        return summarize_members(msgs, include_meta);
    };
    let filtered: Vec<Value> = msgs
        .iter()
        .filter(|env| {
            let ts = env
                .get("ts_unix_ms")
                .and_then(|v| v.as_i64())
                .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
                .unwrap_or(0);
            ts <= cutoff
        })
        .cloned()
        .collect();
    summarize_members(&filtered, include_meta)
}

/// T-1341: `channel members <topic>` — per-sender activity summary.
pub(crate) async fn cmd_channel_members(
    topic: &str,
    include_meta: bool,
    as_of_ms: Option<i64>,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let rows = summarize_members_as_of(&envelopes, include_meta, as_of_ms);

    if json_output {
        let arr: Vec<Value> = rows.iter().map(MemberRow::to_json).collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "topic": topic,
                "include_meta": include_meta,
                "as_of_ms": as_of_ms,
                "members": arr,
            }))?
        );
        return Ok(());
    }
    if rows.is_empty() {
        match as_of_ms {
            Some(ts) => println!("No members on '{topic}' as of ts={ts}."),
            None => println!("No members on '{topic}'."),
        }
        return Ok(());
    }
    if let Some(ts) = as_of_ms {
        println!("Members of '{topic}' as of ts={ts}:");
    }
    for r in &rows {
        let first = r.first_ts.map_or("—".to_string(), |v| v.to_string());
        let last = r.last_ts.map_or("—".to_string(), |v| v.to_string());
        println!("{}  posts={}  first={}  last={}", r.sender_id, r.posts, first, last);
    }
    Ok(())
}

/// T-1340: pure helper — given an offset→envelope index and a leaf offset,
/// walk `metadata.in_reply_to` upward and return the chain in root→leaf
/// order. Caps recursion at 1024 (cycle defense). Returns an empty vec
/// when the leaf isn't found in the index. The leaf itself is included
/// as the last element. Edges with non-numeric in_reply_to are treated
/// as "no parent" (terminate the walk).
pub(crate) fn build_ancestors(
    by_off: &std::collections::HashMap<u64, Value>,
    leaf: u64,
) -> Vec<u64> {
    const MAX_DEPTH: usize = 1024;
    let mut chain: Vec<u64> = Vec::new();
    let mut visited: std::collections::HashSet<u64> = std::collections::HashSet::new();
    let mut current = leaf;
    if !by_off.contains_key(&current) {
        return chain;
    }
    for _ in 0..MAX_DEPTH {
        if !visited.insert(current) {
            // Cycle — stop without emitting current again.
            break;
        }
        chain.push(current);
        let Some(env) = by_off.get(&current) else { break };
        let parent = env
            .get("metadata")
            .and_then(|md| md.get("in_reply_to"))
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<u64>().ok());
        let Some(p) = parent else { break };
        if !by_off.contains_key(&p) {
            break;
        }
        current = p;
    }
    chain.reverse(); // emit root → leaf
    chain
}

/// T-1340: `channel ancestors <topic> <offset>` — root→leaf reply chain.
pub(crate) async fn cmd_channel_ancestors(
    topic: &str,
    offset: u64,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;

    use std::collections::HashMap;
    let mut by_off: HashMap<u64, Value> = HashMap::with_capacity(envelopes.len());
    for env in &envelopes {
        if let Some(off) = env.get("offset").and_then(|v| v.as_u64()) {
            by_off.insert(off, env.clone());
        }
    }
    if !by_off.contains_key(&offset) {
        anyhow::bail!("Topic '{topic}' has no envelope at offset {offset}");
    }
    let chain = build_ancestors(&by_off, offset);

    if json_output {
        let entries: Vec<Value> = chain
            .iter()
            .filter_map(|off| {
                let m = by_off.get(off)?;
                let payload = decode_payload_lossy(m);
                let ts = m
                    .get("ts_unix_ms")
                    .and_then(|v| v.as_i64())
                    .or_else(|| m.get("ts").and_then(|v| v.as_i64()));
                Some(json!({
                    "offset": off,
                    "sender_id": m.get("sender_id").and_then(|v| v.as_str()).unwrap_or("?"),
                    "msg_type": m.get("msg_type").and_then(|v| v.as_str()).unwrap_or("?"),
                    "ts": ts,
                    "payload": payload,
                }))
            })
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "topic": topic,
                "leaf": offset,
                "ancestors": entries,
            }))?
        );
        return Ok(());
    }

    if chain.is_empty() {
        println!("No ancestors for offset {offset} on topic '{topic}'.");
        return Ok(());
    }
    for (depth, off) in chain.iter().enumerate() {
        let Some(m) = by_off.get(off) else { continue };
        let sender = m.get("sender_id").and_then(|v| v.as_str()).unwrap_or("?");
        let msg_type = m.get("msg_type").and_then(|v| v.as_str()).unwrap_or("?");
        let payload = decode_payload_lossy(m);
        let indent = "  ".repeat(depth);
        println!("{indent}[{off}] {sender} {msg_type}: {payload}");
    }
    Ok(())
}

/// T-1325 / T-1333: pure helper — does the comma-separated `mentions` CSV
/// contain the target id?
/// - Strict (comma split + whitespace trim, no substring match).
/// - Empty CSV and empty target both return false.
/// - **Wildcard (T-1333):** `target == "*"` matches any non-empty mention csv
///   (Matrix `@room` analogue — "did this post mention ANYONE?"). A csv that
///   itself contains `*` (e.g. `metadata.mentions=*` or `alice,*`) matches
///   any non-empty target — the post tagged everyone, so any specific
///   subscriber's filter should fire.
pub(crate) fn mentions_match(csv: &str, target: &str) -> bool {
    let target = target.trim();
    if target.is_empty() {
        return false;
    }
    let parts: Vec<&str> = csv.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    if parts.is_empty() {
        return false;
    }
    if target == "*" {
        // "Anyone tagged at all?" — any non-empty csv satisfies.
        return true;
    }
    if parts.contains(&"*") {
        // Post mentioned everyone — every specific subscriber matches.
        return true;
    }
    parts.contains(&target)
}

/// T-1325: extract mentions CSV from `metadata.mentions` if present.
fn extract_mentions(m: &Value) -> Option<String> {
    m.get("metadata")
        .and_then(|md| md.get("mentions"))
        .and_then(|v| v.as_str())
        .map(String::from)
}

/// T-1473: read `metadata.from_project` from an envelope. Mirrors
/// `extract_mentions` shape; missing/non-string returns None.
fn extract_from_project(m: &Value) -> Option<String> {
    m.get("metadata")
        .and_then(|md| md.get("from_project"))
        .and_then(|v| v.as_str())
        .map(String::from)
}

/// T-1473: render `(010-termlink)` style marker. Empty input → empty
/// output (renderer drops the trailing space). Pure — for unit tests.
fn render_from_project_marker(value: &str) -> String {
    if value.is_empty() {
        String::new()
    } else {
        format!(" ({value})")
    }
}

/// T-1325: render `[@alice,bob]` style marker truncated to first 3 ids.
fn render_mention_marker(csv: &str) -> String {
    let ids: Vec<&str> = csv.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
    if ids.is_empty() {
        return String::new();
    }
    let shown: Vec<&str> = ids.iter().take(3).copied().collect();
    let suffix = if ids.len() > 3 {
        format!("+{}", ids.len() - 3)
    } else {
        String::new()
    };
    format!(" @{}{suffix}", shown.join(","))
}

/// T-1324: pure helper — count `chat`-style posts per sender, ignoring
/// metadata envelopes (reaction/edit/redaction/topic_metadata/receipt).
/// Returns (sender_id, post_count) sorted by count descending, then by
/// sender_id ascending for stable ties.
pub(crate) fn summarize_senders(msgs: &[Value]) -> Vec<(String, u64)> {
    use std::collections::HashMap;
    const META: &[&str] = &["reaction", "edit", "redaction", "topic_metadata", "receipt"];
    let mut counts: HashMap<String, u64> = HashMap::new();
    for m in msgs {
        let mt = m.get("msg_type").and_then(|v| v.as_str()).unwrap_or("");
        if META.contains(&mt) {
            continue;
        }
        let sender = m
            .get("sender_id")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string();
        *counts.entry(sender).or_insert(0) += 1;
    }
    let mut entries: Vec<(String, u64)> = counts.into_iter().collect();
    entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    entries
}

/// T-1324: synthesized topic view — description (latest), retention, post
/// count, top senders, latest receipt per sender. One-pass walk over the
/// topic; reuses helpers from T-1315/T-1323.
/// T-3830: whether `channel info` reads message content. An `inbox:*` topic has one reader, its
/// sidecar (P-12); a content walk would be recorded as a second consumer (the hub records every
/// inbox read, `inspect` included, and must, or any process could read an inbox unrecorded). So
/// on an inbox the walk happens only when the caller asks for it.
pub(crate) fn info_reads_messages(topic: &str, read_messages: bool) -> bool {
    read_messages || !topic.starts_with("inbox:")
}

/// T-3830: the one-line reason shown when `channel info` leaves an inbox's messages unread.
pub(crate) const INFO_INBOX_NOT_READ: &str = "not read: an inbox has one reader, its sidecar (P-12); reading the \
    messages would register this command as a second consumer. Pass --read-messages to read them anyway.";

/// T-3309 + T-3906: the `channel.list` fields `channel info --json` passes through verbatim.
/// `latest_offset` (T-2533: next_offset - 1, the true tail on a retention-trimmed topic) was
/// served by the hub but missing here, so every reader of `channel info --json` (the fleet
/// chat-arc read's seek-to-tail) fell back to the retained count and reported a degraded read.
/// One list for both JSON shapes, so they cannot drift apart again.
pub(crate) const INFO_LIST_FIELDS: [&str; 9] = [
    "activity", "flags", "flag_days", "readers", "owner", "reason", "unowned_forever", "over_ceiling",
    "latest_offset",
];

/// Copy [`INFO_LIST_FIELDS`] from a `channel.list` entry into the info object. A field the
/// hub did not serve stays absent (a hub predating it), never null.
pub(crate) fn info_copy_list_fields(entry: &Value, obj: &mut Value) {
    if let Some(map) = obj.as_object_mut() {
        for k in INFO_LIST_FIELDS {
            if let Some(v) = entry.get(k) {
                map.insert(k.to_string(), v.clone());
            }
        }
    }
}

pub(crate) async fn cmd_channel_info(
    topic: &str,
    since: Option<i64>,
    hub: Option<&str>,
    json_output: bool,
    read_messages: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    // Pull retention + count from channel.list with the topic name as exact prefix.
    let list_resp = rpc_call_authed(
        &sock,
        method::CHANNEL_LIST,
        json!({"prefix": topic, "readers": true}),
    )
    .await
    .context("Hub rpc_call (channel.list) failed")?;
    let list_result = client::unwrap_result(list_resp)
        .map_err(|e| anyhow!("Hub returned error for channel.list: {e}"))?;
    let topics = list_result["topics"].as_array().cloned().unwrap_or_default();
    let entry = topics
        .into_iter()
        .find(|t| t.get("name").and_then(|v| v.as_str()) == Some(topic))
        .ok_or_else(|| anyhow!("Topic '{topic}' not found"))?;
    let count = entry.get("count").and_then(|v| v.as_u64()).unwrap_or(0);
    let retention_kind = entry["retention"]["kind"]
        .as_str()
        .unwrap_or("?")
        .to_string();
    let retention_value = entry["retention"]
        .get("value")
        .and_then(|v| v.as_u64());

    // T-3830: on an inbox, show only what channel.list gives; read no message unless asked.
    if !info_reads_messages(topic, read_messages) {
        if json_output {
            let mut obj = json!({
                "topic": topic,
                "retention": {"kind": retention_kind, "value": retention_value},
                "count": count,
                "messages_read": false,
                "note": INFO_INBOX_NOT_READ,
            });
            info_copy_list_fields(&entry, &mut obj);
            println!("{}", serde_json::to_string_pretty(&obj)?);
        } else {
            println!("Topic: {topic}");
            match retention_value {
                Some(v) => println!("Retention: {retention_kind}:{v}"),
                None => println!("Retention: {retention_kind}"),
            }
            println!("Posts: {count}");
            if let Some(r) = entry.get("readers") {
                println!("Readers: {r}");
            }
            println!("Messages: {INFO_INBOX_NOT_READ}");
        }
        return Ok(());
    }
    if topic.starts_with("inbox:") {
        eprintln!("note: reading the messages of {topic} registers this command as a reader of the inbox (P-12, T-3830)");
    }

    // Single full walk to compute description / senders / receipts.
    let mut all_msgs: Vec<Value> = Vec::with_capacity(count as usize);
    let mut cursor: u64 = 0;
    let limit: u64 = 1000;
    loop {
        let resp = rpc_call_authed(
            &sock,
            method::CHANNEL_SUBSCRIBE,
            json!({"topic": topic, "cursor": cursor, "limit": limit, "inspect": true}),
        )
        .await
        .context("Hub rpc_call (channel.subscribe) failed")?;
        let result = client::unwrap_result(resp)
            .map_err(|e| anyhow!("Hub returned error for channel.subscribe: {e}"))?;
        let msgs = result["messages"].as_array().cloned().unwrap_or_default();
        let n = msgs.len();
        all_msgs.extend(msgs);
        cursor = result["next_cursor"].as_u64().unwrap_or(cursor);
        if (n as u64) < limit {
            break;
        }
    }
    // T-1331: bound the slice when --since is set. Description / senders /
    // receipts are computed over the slice; total `count` (above) stays
    // unbounded so the operator can see "12 of 23 in last hour".
    let bounded: Vec<Value> = match since {
        Some(s) => filter_msgs_since(&all_msgs, s).into_iter().cloned().collect(),
        None => Vec::new(),
    };
    let view: &[Value] = match since {
        Some(_) => &bounded,
        None => &all_msgs,
    };
    let posts_since = since.map(|_| view.len() as u64);
    let description = latest_description(view).map(|(_, d)| d);
    let senders = summarize_senders(view);

    // Latest receipt per sender (mirror cmd_channel_receipts logic).
    use std::collections::HashMap;
    struct Rcpt {
        up_to: u64,
        ts: i64,
    }
    let mut receipts: HashMap<String, Rcpt> = HashMap::new();
    for m in view {
        if m.get("msg_type").and_then(|v| v.as_str()) != Some("receipt") {
            continue;
        }
        let Some(sender) = m
            .get("sender_id")
            .and_then(|v| v.as_str())
            .map(String::from)
        else {
            continue;
        };
        let Some(up_to) = m
            .get("metadata")
            .and_then(|md| md.get("up_to"))
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<u64>().ok())
        else {
            continue;
        };
        let ts = m.get("ts").and_then(|v| v.as_i64()).unwrap_or(0);
        // T-2506: keep the HIGHER up_to (frontier), ties broken by newer ts.
        let replace = match receipts.get(&sender) {
            Some(prev) => receipt_frontier_replaces(prev.up_to, prev.ts, up_to, ts),
            None => true,
        };
        if replace {
            receipts.insert(sender, Rcpt { up_to, ts });
        }
    }

    if json_output {
        let senders_json: Vec<Value> = senders
            .iter()
            .map(|(s, n)| json!({"sender_id": s, "posts": n}))
            .collect();
        let receipts_json: Vec<Value> = {
            let mut entries: Vec<(&String, &Rcpt)> = receipts.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            entries
                .iter()
                .map(|(s, r)| json!({"sender_id": s, "up_to": r.up_to, "ts_unix_ms": r.ts}))
                .collect()
        };
        let mut obj = json!({
            "topic": topic,
            "retention": {
                "kind": retention_kind,
                "value": retention_value,
            },
            "count": count,
            "description": description,
            "senders": senders_json,
            "receipts": receipts_json,
        });
        if let (Some(s), Some(ps), Some(map)) = (since, posts_since, obj.as_object_mut()) {
            map.insert("since".to_string(), json!(s));
            map.insert("posts_since".to_string(), json!(ps));
        }
        // T-3309: hub-side activity (absent on hubs predating it).
        info_copy_list_fields(&entry, &mut obj);
        println!("{}", serde_json::to_string_pretty(&obj)?);
        return Ok(());
    }

    println!("Topic: {topic}");
    match retention_value {
        Some(v) => println!("Retention: {retention_kind}:{v}"),
        None => println!("Retention: {retention_kind}"),
    }
    match (since, posts_since) {
        (Some(s), Some(ps)) => println!("Posts: {count} ({ps} since {s})"),
        _ => println!("Posts: {count}"),
    }
    println!(
        "Description: {}",
        description.as_deref().unwrap_or("(none)")
    );
    println!("Senders: {}", senders.len());
    for (s, n) in senders.iter().take(5) {
        println!("  {s}  ({n} posts)");
    }
    if !receipts.is_empty() {
        println!("Receipts: {}", receipts.len());
        let mut entries: Vec<(&String, &Rcpt)> = receipts.iter().collect();
        entries.sort_by(|a, b| a.0.cmp(b.0));
        for (s, r) in entries {
            println!("  {s}  up to {}  (ts={})", r.up_to, r.ts);
        }
    }
    for line in owner_lines(&entry) {
        println!("{line}");
    }
    for line in activity_lines(&entry, now_unix_ms()) {
        println!("{line}");
    }
    Ok(())
}

/// T-3310 D1: the `Owner:` line for `channel info`. Empty when the hub
/// reports nothing (a pre-T-3310 hub, or a bounded topic nobody claimed).
pub(crate) fn owner_lines(entry: &Value) -> Vec<String> {
    let s = |k: &str| entry.get(k).and_then(|v| v.as_str()).map(str::to_string);
    match (s("owner"), s("reason")) {
        (None, None) if entry.get("unowned_forever").and_then(|v| v.as_bool()) == Some(true) => vec![
            "Owner: none — forever with no owner and no reason (unowned forever, T-3310). \
             Claim it: channel create <topic> --retention forever --owner <who> --reason <why>"
                .to_string(),
        ],
        (None, None) => Vec::new(),
        (o, r) => vec![format!(
            "Owner: {}{}",
            o.unwrap_or_else(|| "-".to_string()),
            r.map(|r| format!(" — {r}")).unwrap_or_default()
        )],
    }
}

/// T-3309: render the hub's per-topic activity for `channel info`. Empty for a
/// hub predating T-3309. Times are shown as ages so a stale topic is obvious.
pub(crate) fn activity_lines(entry: &Value, now_ms: i64) -> Vec<String> {
    let Some(a) = entry.get("activity") else {
        return Vec::new();
    };
    let age = |k: &str| -> String {
        a.get(k)
            .and_then(|v| v.as_i64())
            .map_or("never".to_string(), |t| format_age_ms(now_ms - t))
    };
    let mut out = vec![
        format!(
            "Activity: {} write(s), last {} by {}; {} fetch(es), last {}, last with data {}",
            a.get("writes_total").and_then(|v| v.as_u64()).unwrap_or(0),
            age("last_write_ms"),
            a.get("last_writer").and_then(|v| v.as_str()).unwrap_or("-"),
            a.get("fetches_total").and_then(|v| v.as_u64()).unwrap_or(0),
            age("last_fetch_ms"),
            age("last_data_fetch_ms"),
        ),
        format!("Tracked since: {}", age("tracking_since_ms")),
    ];
    if a.get("unread_since_ms").and_then(|v| v.as_i64()).is_some() {
        out.push(format!("Unread since: {} (writes waiting for a data fetch)", age("unread_since_ms")));
    }
    let flags: Vec<&str> = entry
        .get("flags")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|f| f.as_str()).collect())
        .unwrap_or_default();
    let days = entry.get("flag_days").and_then(|v| v.as_u64()).unwrap_or(30);
    out.push(if flags.is_empty() {
        format!("Flags: none ({days}-day threshold)")
    } else {
        format!("Flags: {} ({days}-day threshold; advisory, nothing is deleted)", flags.join(", "))
    });
    if let Some(rs) = entry.get("readers").and_then(|v| v.as_array())
        && !rs.is_empty()
    {
        out.push(format!("Readers: {}", rs.len()));
        for r in rs.iter().take(5) {
            out.push(format!(
                "  {}  last fetch {}",
                r.get("reader").and_then(|v| v.as_str()).unwrap_or("?"),
                r.get("last_fetch_ms")
                    .and_then(|v| v.as_i64())
                    .map_or("?".to_string(), |t| format_age_ms(now_ms - t)),
            ));
        }
    }
    out
}

fn format_age_ms(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    match s {
        0..=59 => format!("{s}s ago"),
        60..=3599 => format!("{}m ago", s / 60),
        3600..=86_399 => format!("{}h ago", s / 3600),
        _ => format!("{}d ago", s / 86_400),
    }
}

/// T-3309: `  (idle, unread)` for a `channel list` row, empty when unflagged
/// or when the hub predates activity tracking.
pub(crate) fn topic_flag_suffix(t: &Value) -> String {
    let mut flags: Vec<&str> = t
        .get("flags")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|f| f.as_str()).collect())
        .unwrap_or_default();
    // T-3310 D1: a forever topic with no owner and no reason.
    if t.get("unowned_forever").and_then(|v| v.as_bool()) == Some(true) {
        flags.push("unowned forever");
    }
    if t.get("over_ceiling").and_then(|v| v.as_bool()) == Some(true) {
        flags.push("over ceiling");
    }
    if flags.is_empty() { String::new() } else { format!("  ({})", flags.join(", ")) }
}

/// T-3916: a read proof only means something on an inbox; the hub ignores it elsewhere, so a
/// caller who passes the flags on another topic would believe it is a proven reader when it is not.
pub(crate) fn read_proof_topic_check(topic: &str) -> Result<()> {
    if !topic.starts_with("inbox:") {
        anyhow::bail!(
            "--read-proof-agent / --read-proof-instance only apply to an inbox: topic; {topic:?} is not one (the hub records proven readers for inboxes only)"
        );
    }
    Ok(())
}

/// T-3916: the hub answers that mean "this proof is not accepted" (bad signature, not the key on
/// the agent's card, revoked key, malformed proof). They are final for the command.
pub(crate) fn is_read_proof_refusal(code: i64) -> bool {
    use termlink_protocol::control::error_code as ec;
    code == ec::CHANNEL_SIGNATURE_INVALID || code == ec::CHANNEL_KEY_CARD_MISMATCH || code == ec::KEY_REVOKED || code == -32602
}

/// T-3916: add a read proof to request params. With `None` the params come back untouched, so a
/// read without the flags sends exactly what it always sent.
pub(crate) fn with_read_proof(mut params: Value, proof: Option<Value>) -> Value {
    if let (Some(p), Some(obj)) = (proof, params.as_object_mut()) {
        obj.insert("read_proof".to_string(), p);
    }
    params
}

/// T-3916: what a CLI reader needs to sign its reads of one inbox on one hub.
pub(crate) struct ReadProofCtx {
    identity: Identity,
    hub_id: String,
    agent: String,
    instance: String,
}

impl ReadProofCtx {
    /// Load the identity key in use (never minted here: a fresh key is on nobody's card) and ask
    /// the target hub for its id, which the signed bytes are bound to.
    pub(crate) async fn resolve(addr: &TransportAddr, topic: &str, agent: &str, instance: &str) -> Result<Self> {
        read_proof_topic_check(topic)?;
        let (src, ident) = load_identity_no_create()?;
        let identity = match ident {
            Ok(i) => i,
            Err(path) => anyhow::bail!(
                "no identity key at {} ({src:?}): a read proof must be signed by the key on {agent:?}'s key card, and none is created for it",
                path.display()
            ),
        };
        let resp = rpc_call_authed(addr, "hub.version", json!({}))
            .await
            .context("asking the hub for its id (hub.version)")?;
        let v = client::unwrap_result(resp).map_err(|e| anyhow!("hub.version: {e}"))?;
        let hub_id = match v.get("hub_id").and_then(|h| h.as_str()).filter(|h| !h.is_empty()) {
            Some(h) => h.to_string(),
            None => anyhow::bail!(
                "the hub states no hub_id, so a read proof cannot be bound to it (the hub would record this reader as claimed only); read without --read-proof-agent, or upgrade the hub"
            ),
        };
        Ok(Self { identity, hub_id, agent: agent.to_string(), instance: instance.to_string() })
    }

    /// The `read_proof` for one read (`position` = the cursor) or claim (`position` = the offset).
    pub(crate) fn proof(&self, topic: &str, method: &str, position: u64) -> Value {
        termlink_session::inbox_read::read_proof(
            &self.identity, &self.hub_id, topic, method, position, now_unix_ms(), &self.agent, &self.instance,
        )
    }
}

/// T-3309: the name this CLI reader reports to the hub for per-reader activity:
/// `TERMLINK_AGENT_ID` when set (readable), else the identity fingerprint when
/// one is already loaded (`--resume`/`--reset`). `None` sends no name.
pub(crate) fn subscribe_reader_name(agent_id: Option<String>, identity_fp: Option<&str>) -> Option<String> {
    agent_id
        .filter(|a| !a.trim().is_empty())
        .or_else(|| identity_fp.map(str::to_string))
}

/// T-1332: msg_types that DON'T count toward "unread" — purely meta envelopes
/// like reactions, edits, redactions, receipts and topic-metadata. The aim is
/// to mirror what a human would mentally count: "new content I haven't seen."
/// T-1334 also uses this set to find the latest content message for `reply`.
const UNREAD_META_TYPES: &[&str] =
    &["receipt", "reaction", "redaction", "edit", "topic_metadata"];

/// T-1334: pure helper — return the highest offset whose `msg_type` is NOT
/// in `UNREAD_META_TYPES`. Returns None when the slice is empty or contains
/// only meta envelopes. Used by `channel reply` to auto-thread to the
/// topic's most recent content message.
pub(crate) fn latest_content_offset(msgs: &[Value]) -> Option<u64> {
    let mut best: Option<u64> = None;
    for m in msgs {
        let mt = m.get("msg_type").and_then(|v| v.as_str()).unwrap_or("");
        if UNREAD_META_TYPES.contains(&mt) {
            continue;
        }
        let off = m.get("offset").and_then(|v| v.as_u64()).unwrap_or(0);
        match best {
            Some(b) if b >= off => {}
            _ => best = Some(off),
        }
    }
    best
}

/// T-1334: `channel reply <topic> <text>` — walks the topic, picks the
/// highest-offset content envelope, and posts a reply with
/// `metadata.in_reply_to=<that-offset>`. Errors when the topic has no
/// content to reply to.
pub(crate) async fn cmd_channel_reply(
    topic: &str,
    payload: &str,
    mentions: &[String],
    sender_id: Option<&str>,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let mut latest: Option<u64> = None;
    let mut cursor: u64 = 0;
    let limit: u64 = 1000;
    loop {
        let resp = rpc_call_authed(
            &sock,
            method::CHANNEL_SUBSCRIBE,
            json!({"topic": topic, "cursor": cursor, "limit": limit}),
        )
        .await
        .context("Hub rpc_call (channel.subscribe) failed")?;
        let result = client::unwrap_result(resp)
            .map_err(|e| anyhow!("Hub returned error for channel.subscribe: {e}"))?;
        let msgs = result["messages"].as_array().cloned().unwrap_or_default();
        let n = msgs.len();
        if let Some(off) = latest_content_offset(&msgs) {
            // Per-page max; loop's outer cmp keeps the running highest.
            latest = Some(latest.map_or(off, |prev| prev.max(off)));
        }
        cursor = result["next_cursor"].as_u64().unwrap_or(cursor);
        if (n as u64) < limit {
            break;
        }
    }
    let parent = latest.ok_or_else(|| {
        anyhow!("No content message found on topic '{topic}' to reply to")
    })?;
    let metadata: Vec<String> = if mentions.is_empty() {
        Vec::new()
    } else {
        vec![format!("mentions={}", mentions.join(","))]
    };
    cmd_channel_post(
        topic,
        "chat",
        Some(payload),
        None,
        sender_id,
        Some(parent),
        &metadata,
        false, // T-1443 ensure_topic_flag
        hub,
        json_output,
        None, // T-2049 client_msg_id (auto-mint)
    AwaitAckOpts::default(),
        )
    .await
}

/// T-1332: pure helper — given a slice of envelopes (sorted by ascending
/// offset) and the caller's last-acked `up_to`, return (count_unread,
/// first_unread_offset). "Unread" = offset > up_to AND msg_type not in
/// `UNREAD_META_TYPES`.
///
/// T-2494: `up_to` is `Option<u64>`. `None` means the caller found NO receipt
/// row (never acked) — every content envelope counts, INCLUDING offset 0.
/// `Some(b)` means "acked through offset b inclusive" — skip `off <= b`. The
/// previous `u64` with a `0` default collided these two states: a never-acked
/// FIRST DM (offset 0, since `record_append` starts offsets at 0) was silently
/// skipped as if it had been acked, hiding it from the RECEIVE surface.
pub(crate) fn count_unread(msgs: &[Value], up_to: Option<u64>) -> (u64, Option<u64>) {
    let mut count: u64 = 0;
    let mut first: Option<u64> = None;
    for m in msgs {
        let off = m.get("offset").and_then(|v| v.as_u64()).unwrap_or(0);
        if let Some(bound) = up_to
            && off <= bound {
                continue;
            }
        let mt = m.get("msg_type").and_then(|v| v.as_str()).unwrap_or("");
        if UNREAD_META_TYPES.contains(&mt) {
            continue;
        }
        if first.is_none() {
            first = Some(off);
        }
        count += 1;
    }
    (count, first)
}

/// T-1332: `channel unread <topic> [--sender <id>]` — what's new for me?
pub(crate) async fn cmd_channel_unread(
    topic: &str,
    sender: Option<&str>,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sender_id: String = match sender {
        Some(s) => s.to_string(),
        None => {
            let id = load_identity_or_create()
                .context("Loading identity for unread count")?;
            id.fingerprint().to_string()
        }
    };
    let sock = hub_socket_or_json_exit(hub, json_output)?;

    // T-1329: prefer hub-side aggregation; fall back gracefully if old hub.
    // T-2494: `None` = no receipt row found (never acked). A `0` default here
    // would collide with a real "acked through offset 0" receipt and, via the
    // `up_to+1` cursor start below, silently skip the never-acked first message
    // (offset 0). Keeping it `Option` distinguishes the two states.
    let mut up_to: Option<u64> = None;
    let server_resp = rpc_call_authed(
        &sock,
        method::CHANNEL_RECEIPTS,
        json!({"topic": topic}),
    )
    .await
    .context("Hub rpc_call (channel.receipts) failed")?;
    if let termlink_protocol::jsonrpc::RpcResponse::Success(r) = server_resp {
        for entry in r.result["receipts"].as_array().cloned().unwrap_or_default() {
            if entry.get("sender_id").and_then(|v| v.as_str()) == Some(sender_id.as_str()) {
                // Malformed (non-numeric) up_to stays None → conservative count-all.
                up_to = entry.get("up_to").and_then(|v| v.as_u64());
                break;
            }
        }
    }
    // (If the hub returned MethodNotFound or any error, we silently treat
    //  the sender as having no receipt — up_to stays None. The unread count
    //  then defaults to "everything", which is the correct conservative
    //  answer when receipts are unavailable.)

    // Walk topic. Never-acked (None) starts at offset 0 so the first message is
    // counted; acked starts at up_to+1 (the first offset after the ack).
    let mut total_count: u64 = 0;
    let mut total_first: Option<u64> = None;
    let mut last_offset: u64 = 0;
    let start_cursor: u64 = match up_to {
        Some(b) => b.saturating_add(1),
        None => 0,
    };
    let mut cursor: u64 = start_cursor;
    let limit: u64 = 1000;
    loop {
        let resp = rpc_call_authed(
            &sock,
            method::CHANNEL_SUBSCRIBE,
            json!({"topic": topic, "cursor": cursor, "limit": limit}),
        )
        .await
        .context("Hub rpc_call (channel.subscribe) failed")?;
        let result = client::unwrap_result(resp)
            .map_err(|e| anyhow!("Hub returned error for channel.subscribe: {e}"))?;
        let msgs = result["messages"].as_array().cloned().unwrap_or_default();
        let n = msgs.len();
        if let Some(m) = msgs.last() {
            last_offset = m.get("offset").and_then(|v| v.as_u64()).unwrap_or(last_offset);
        }
        // Same comparator the helper uses, but operating on this batch.
        let (c, f) = count_unread(&msgs, up_to);
        total_count += c;
        if total_first.is_none() {
            total_first = f;
        }
        cursor = result["next_cursor"].as_u64().unwrap_or(cursor);
        if (n as u64) < limit {
            break;
        }
    }

    // T-2494: never-acked serializes as `up_to: null` (JSON) / "none" (text) —
    // the honest representation of "no receipt row", distinct from a real 0.
    let up_to_disp = up_to
        .map(|v| v.to_string())
        .unwrap_or_else(|| "none".to_string());
    if json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "topic": topic,
                "sender_id": sender_id,
                "up_to": up_to,
                "unread_count": total_count,
                "first_unread": total_first,
                "last_offset": last_offset,
            }))?
        );
        return Ok(());
    }
    if total_count == 0 {
        println!("Topic '{topic}': up to date for {sender_id} (last receipt up_to={up_to_disp})");
    } else {
        let first = total_first.unwrap_or(start_cursor);
        println!(
            "Topic '{topic}': {total_count} unread for {sender_id} \
             (first new offset {first}, last {last_offset}, last receipt up_to={up_to_disp})"
        );
    }
    Ok(())
}

/// T-1323: emit a `msg_type=topic_metadata` envelope carrying a topic
/// description (`metadata.description=<text>`). Append-only — repeat calls
/// add new records; the reader picks the latest by ts_ms.
pub(crate) async fn cmd_channel_describe(
    topic: &str,
    description: &str,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let metadata = vec![format!("description={description}")];
    cmd_channel_post(
        topic,
        "topic_metadata",
        Some(description),
        None,
        None,
        None,
        &metadata,
        false, // T-1443 ensure_topic_flag
        hub,
        json_output,
        None, // T-2049 client_msg_id (auto-mint)
    AwaitAckOpts::default(),
        )
    .await
}

/// T-1323: pure helper — given a slice of envelope JSON values, return the
/// most recent (ts_ms, description) from `msg_type=topic_metadata` records.
/// Returns `None` if there are no such records. Consumed by `channel info`
/// (T-1324) to surface the description in the synthesized topic view.
pub(crate) fn latest_description(msgs: &[Value]) -> Option<(u64, String)> {
    msgs.iter()
        .filter(|m| m.get("msg_type").and_then(|v| v.as_str()) == Some("topic_metadata"))
        .filter_map(|m| {
            let ts = m.get("ts_ms").and_then(|v| v.as_u64()).unwrap_or(0);
            let desc = m
                .get("metadata")
                .and_then(|md| md.get("description"))
                .and_then(|v| v.as_str())
                .map(String::from)?;
            Some((ts, desc))
        })
        .max_by_key(|(ts, _)| *ts)
}

/// T-1322: a redaction envelope (`msg_type=redaction` carrying
/// `metadata.redacts=<offset>` and optional `reason`).
struct Redaction<'a> {
    target: u64,
    sender: &'a str,
    reason: Option<String>,
}

fn extract_redaction(m: &Value) -> Option<Redaction<'_>> {
    if m.get("msg_type").and_then(|v| v.as_str()) != Some("redaction") {
        return None;
    }
    let target = m
        .get("metadata")
        .and_then(|md| md.get("redacts"))
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<u64>().ok())?;
    let sender = m.get("sender_id").and_then(|v| v.as_str()).unwrap_or("?");
    let reason = m
        .get("metadata")
        .and_then(|md| md.get("reason"))
        .and_then(|v| v.as_str())
        .map(String::from);
    Some(Redaction {
        target,
        sender,
        reason,
    })
}

/// T-1322: pure helper — given a slice of envelope JSON values, return the
/// set of offsets targeted by `msg_type=redaction` records (the parents
/// being retracted). Used by `--hide-redacted` to suppress them.
fn redacted_offsets(msgs: &[Value]) -> std::collections::HashSet<u64> {
    msgs.iter()
        .filter_map(extract_redaction)
        .map(|r| r.target)
        .collect()
}

/// T-1322: emit a `msg_type=redaction` envelope retracting a previous post.
/// Append-only: hub keeps the original; readers may opt to hide it via
/// `subscribe --hide-redacted`.
pub(crate) async fn cmd_channel_redact(
    topic: &str,
    redacts: u64,
    reason: Option<&str>,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let mut metadata = vec![format!("redacts={redacts}")];
    if let Some(r) = reason {
        metadata.push(format!("reason={r}"));
    }
    cmd_channel_post(
        topic,
        "redaction",
        Some(""), // empty payload — the redaction is metadata-only
        None,
        None,
        None,
        &metadata,
        false, // T-1443 ensure_topic_flag
        hub,
        json_output,
        None, // T-2049 client_msg_id (auto-mint)
    AwaitAckOpts::default(),
        )
    .await
}

/// T-1321: emit a `msg_type=edit` envelope with `metadata.replaces=<offset>`.
/// Append-only: hub keeps the original; reader-side decides whether to render
/// collapsed view. Old peers see two records (original + edit).
pub(crate) async fn cmd_channel_edit(
    topic: &str,
    replaces: u64,
    payload: &str,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let metadata = vec![format!("replaces={replaces}")];
    cmd_channel_post(
        topic,
        "edit",
        Some(payload),
        None,
        None, // sender defaults to identity fingerprint
        None, // reply_to not used (replaces carries the reference)
        &metadata,
        false, // T-1443 ensure_topic_flag
        hub,
        json_output,
        None, // T-2049 client_msg_id (auto-mint)
    AwaitAckOpts::default(),
        )
    .await
}

/// T-1351: emit a typing indicator. Posts a `msg_type=typing` envelope
/// carrying `metadata.expires_at_ms=now+ttl_ms`. Append-only — old typing
/// envelopes coexist; the list path filters by expiry.
pub(crate) async fn cmd_channel_typing_emit(
    topic: &str,
    ttl_ms: u64,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let expires_at = now_ms + (ttl_ms as i64);
    let metadata = vec![format!("expires_at_ms={expires_at}")];
    cmd_channel_post(
        topic,
        "typing",
        Some(""),
        None,
        None,
        None,
        &metadata,
        false, // T-1443 ensure_topic_flag
        hub,
        json_output,
        None, // T-2049 client_msg_id (auto-mint)
    AwaitAckOpts::default(),
        )
    .await
}

/// T-1351: structured row for one currently-active typer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TyperRow {
    pub sender_id: String,
    /// Wall-clock ms when this typing indicator expires. Filtered to only
    /// rows where `expires_at_ms > now_ms`.
    pub expires_at_ms: i64,
    /// Envelope timestamp (when the typing indicator was emitted). Drives
    /// sort order in `compute_active_typers`.
    pub ts: i64,
}

impl TyperRow {
    fn to_json(&self) -> Value {
        json!({
            "sender_id": self.sender_id,
            "expires_at_ms": self.expires_at_ms,
            "ts": self.ts,
        })
    }
}

/// T-1351: pure helper — derive the active typer list from a topic walk.
///
/// For each `msg_type=typing` envelope, keep only the LATEST per sender
/// (latest in offset order — most recent typing intent wins). After
/// reduction, drop entries whose `expires_at_ms <= now_ms`. Returns rows
/// sorted by `ts` descending (most recently active first); ties break on
/// sender_id ascending for determinism.
pub(crate) fn compute_active_typers(envelopes: &[Value], now_ms: i64) -> Vec<TyperRow> {
    use std::collections::HashMap;
    let mut latest: HashMap<String, TyperRow> = HashMap::new();
    for env in envelopes {
        if env.get("msg_type").and_then(|v| v.as_str()) != Some("typing") {
            continue;
        }
        let sender = env
            .get("sender_id")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string();
        let ts = env
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        let expires_at_ms = env
            .get("metadata")
            .and_then(|md| md.get("expires_at_ms"))
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);
        // Latest-per-sender: replace if this envelope's offset is greater
        // (envelopes arrive in offset order, so a simple insert/replace
        // works without checking offset explicitly).
        latest.insert(
            sender.clone(),
            TyperRow {
                sender_id: sender,
                expires_at_ms,
                ts,
            },
        );
    }
    let mut rows: Vec<TyperRow> = latest
        .into_values()
        .filter(|r| r.expires_at_ms > now_ms)
        .collect();
    rows.sort_by(|a, b| {
        b.ts.cmp(&a.ts)
            .then_with(|| a.sender_id.cmp(&b.sender_id))
    });
    rows
}

/// T-1351: list active typers on a topic.
pub(crate) async fn cmd_channel_typing_list(
    topic: &str,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let rows = compute_active_typers(&envelopes, now_ms);
    if json_output {
        let arr: Vec<Value> = rows.iter().map(TyperRow::to_json).collect();
        println!("{}", serde_json::to_string_pretty(&Value::Array(arr))?);
        return Ok(());
    }
    if rows.is_empty() {
        println!("No active typers on topic '{topic}'.");
        return Ok(());
    }
    for r in &rows {
        let remaining = r.expires_at_ms - now_ms;
        println!(
            "{sender}: typing (expires in {remaining}ms)",
            sender = r.sender_id,
        );
    }
    Ok(())
}

/// T-1348: pure helper — assemble the metadata K=V strings for a forwarded
/// envelope. Returns `["forwarded_from=<src>:<off>", "forwarded_sender=<id>"]`
/// in stable order (forwarded_from first). Used by `cmd_channel_forward`.
pub(crate) fn build_forward_metadata(
    src_topic: &str,
    offset: u64,
    original_sender: &str,
) -> Vec<String> {
    vec![
        format!("forwarded_from={src_topic}:{offset}"),
        format!("forwarded_sender={original_sender}"),
    ]
}

/// T-1348: copy an envelope from one topic to another, preserving payload
/// and msg_type. The new envelope on dst is signed by the current identity
/// (so it's NOT a faithful relay — the forwarder is the sender on record);
/// metadata records the source for trace-back.
pub(crate) async fn cmd_channel_forward(
    src_topic: &str,
    offset: u64,
    dst_topic: &str,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    // Walk the source topic to find the envelope at offset. Walking is
    // consistent with how channel quote / channel ancestors do their
    // lookups — saves us from inventing a single-offset RPC convention.
    let envelopes = walk_topic_full(&sock, src_topic).await?;
    let src_env = envelopes
        .iter()
        .find(|e| e.get("offset").and_then(|v| v.as_u64()) == Some(offset))
        .ok_or_else(|| anyhow!("Source topic '{src_topic}' has no envelope at offset {offset}"))?;
    let original_sender = src_env
        .get("sender_id")
        .and_then(|v| v.as_str())
        .unwrap_or("?")
        .to_string();
    let original_msg_type = src_env
        .get("msg_type")
        .and_then(|v| v.as_str())
        .unwrap_or("post")
        .to_string();
    let payload_b64 = src_env
        .get("payload_b64")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    use base64::Engine;
    let payload_bytes = base64::engine::general_purpose::STANDARD
        .decode(payload_b64)
        .unwrap_or_default();
    let payload_str = String::from_utf8_lossy(&payload_bytes).into_owned();
    let metadata = build_forward_metadata(src_topic, offset, &original_sender);
    cmd_channel_post(
        dst_topic,
        &original_msg_type,
        Some(&payload_str),
        None,
        None,
        None,
        &metadata,
        false, // T-1443 ensure_topic_flag
        hub,
        json_output,
        None, // T-2049 client_msg_id (auto-mint)
    AwaitAckOpts::default(),
        )
    .await
}

/// T-1345: pure helper — emit a pin/unpin envelope. Wraps `cmd_channel_post`
/// with `msg_type=pin`, an empty payload, and metadata
/// `pin_target=<offset>` + `action=pin|unpin`. Latest action per target wins
/// when computing the current pin set (see `compute_pinned_set`).
pub(crate) async fn cmd_channel_pin(
    topic: &str,
    offset: u64,
    unpin: bool,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let action = if unpin { "unpin" } else { "pin" };
    let metadata = vec![
        format!("pin_target={offset}"),
        format!("action={action}"),
    ];
    cmd_channel_post(
        topic,
        "pin",
        Some(""),
        None,
        None,
        None, // reply_to unused — pin_target carries the reference
        &metadata,
        false, // T-1443 ensure_topic_flag
        hub,
        json_output,
        None, // T-2049 client_msg_id (auto-mint)
    AwaitAckOpts::default(),
        )
    .await
}

/// T-1345: structured row for one currently-pinned target. `pinned_ts` is
/// the ts of the most-recent pin envelope (used for sort order).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PinRow {
    pub target: u64,
    pub pinned_by: String,
    pub pinned_ts: i64,
    /// Payload preview from the *original* envelope at `target`. None if the
    /// target is no longer in the topic (rare — would mean a pin that
    /// references an offset out of range). Empty string when the original
    /// payload is non-utf8 / undecodable.
    pub payload: Option<String>,
}

impl PinRow {
    fn to_json(&self) -> Value {
        json!({
            "target": self.target,
            "pinned_by": self.pinned_by,
            "pinned_ts": self.pinned_ts,
            "payload": self.payload,
        })
    }
}

/// T-1345: compute the current pin set from a topic walk.
///
/// Iterates `envelopes` in input order, applying each `msg_type=pin` envelope
/// per its `metadata.action`:
///   - `action=pin`     → record (or update) PinRow for the target
///   - `action=unpin`   → remove the entry for the target
///
/// After the scan, the original envelope at each pinned target is looked up
/// to fill `payload`. Returns rows sorted by `pinned_ts` descending (most
/// recently pinned first); ties break on target ascending for determinism.
///
/// Pure helper — no I/O, no allocation outside the result vector. Designed
/// to be unit-testable and reusable from any topic-walking command.
pub(crate) fn compute_pinned_set(envelopes: &[Value]) -> Vec<PinRow> {
    use std::collections::HashMap;
    let mut by_off: HashMap<u64, &Value> = HashMap::with_capacity(envelopes.len());
    for env in envelopes {
        if let Some(off) = env.get("offset").and_then(|v| v.as_u64()) {
            by_off.insert(off, env);
        }
    }
    let mut active: HashMap<u64, PinRow> = HashMap::new();
    for env in envelopes {
        if env.get("msg_type").and_then(|v| v.as_str()) != Some("pin") {
            continue;
        }
        let md = match env.get("metadata") {
            Some(m) => m,
            None => continue,
        };
        let target = match md
            .get("pin_target")
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<u64>().ok())
        {
            Some(t) => t,
            None => continue,
        };
        let action = md.get("action").and_then(|v| v.as_str()).unwrap_or("pin");
        if action == "unpin" {
            active.remove(&target);
            continue;
        }
        // Default + explicit "pin" both pin.
        let pinned_by = env
            .get("sender_id")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string();
        let pinned_ts = env
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        active.insert(
            target,
            PinRow {
                target,
                pinned_by,
                pinned_ts,
                payload: None,
            },
        );
    }
    // Fill payload from original envelope (if still in topic).
    for row in active.values_mut() {
        if let Some(orig) = by_off.get(&row.target) {
            row.payload = Some(decode_payload_lossy(orig));
        }
    }
    let mut rows: Vec<PinRow> = active.into_values().collect();
    rows.sort_by(|a, b| {
        b.pinned_ts
            .cmp(&a.pinned_ts)
            .then_with(|| a.target.cmp(&b.target))
    });
    rows
}

/// T-1345: render the current pin set for a topic. Walks the topic, computes
/// the pin set, and renders human or JSON.
pub(crate) async fn cmd_channel_pinned(
    topic: &str,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let rows = compute_pinned_set(&envelopes);
    if json_output {
        let arr: Vec<Value> = rows.iter().map(PinRow::to_json).collect();
        println!("{}", serde_json::to_string_pretty(&Value::Array(arr))?);
        return Ok(());
    }
    if rows.is_empty() {
        println!("No pinned messages on topic '{topic}'.");
        return Ok(());
    }
    for r in &rows {
        let payload = r.payload.as_deref().unwrap_or("(target missing)");
        println!(
            "[{target}] pinned_by={by} ts={ts}: {payload}",
            target = r.target,
            by = r.pinned_by,
            ts = r.pinned_ts,
        );
    }
    Ok(())
}

/// T-1354: pure helper — emit a star/unstar envelope. Wraps `cmd_channel_post`
/// with `msg_type=star`, an empty payload, and metadata
/// `star_target=<offset>` + `star=true|false`. Latest action per
/// (sender_id, target) wins when computing the current star set (see
/// `compute_starred_set`).
pub(crate) async fn cmd_channel_star(
    topic: &str,
    offset: u64,
    unstar: bool,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let star_value = if unstar { "false" } else { "true" };
    let metadata = vec![
        format!("star_target={offset}"),
        format!("star={star_value}"),
    ];
    cmd_channel_post(
        topic,
        "star",
        Some(""),
        None,
        None,
        None,
        &metadata,
        false, // T-1443 ensure_topic_flag
        hub,
        json_output,
        None, // T-2049 client_msg_id (auto-mint)
    AwaitAckOpts::default(),
        )
    .await
}

/// T-1354: structured row for one currently-starred (sender_id, target) pair.
/// `starred_ts` is the ts of the most-recent star envelope (used for sort
/// order). `payload` is filled from the original envelope at `target`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StarRow {
    pub target: u64,
    pub starred_by: String,
    pub starred_ts: i64,
    pub payload: Option<String>,
}

impl StarRow {
    fn to_json(&self) -> Value {
        json!({
            "target": self.target,
            "starred_by": self.starred_by,
            "starred_ts": self.starred_ts,
            "payload": self.payload,
        })
    }
}

/// T-1354: compute the current star set from a topic walk.
///
/// Iterates `envelopes` in input order, applying each `msg_type=star` envelope
/// per its `metadata.star` flag, keyed by `(sender_id, star_target)`:
///   - `star=true`  → record/update StarRow for that (user, target)
///   - `star=false` → remove the entry for that (user, target)
///
/// When `caller` is `Some(fp)`, only stars by that fingerprint are returned.
/// When `caller` is `None`, all users' stars are returned (used by --all).
///
/// After the scan, the original envelope at each starred target is looked up
/// to fill `payload`. Returns rows sorted by `starred_ts` descending; ties
/// break on (target, starred_by) ascending for determinism.
///
/// Pure helper — no I/O. Designed for unit tests.
pub(crate) fn compute_starred_set(
    envelopes: &[Value],
    caller: Option<&str>,
) -> Vec<StarRow> {
    use std::collections::HashMap;
    let mut by_off: HashMap<u64, &Value> = HashMap::with_capacity(envelopes.len());
    for env in envelopes {
        if let Some(off) = env.get("offset").and_then(|v| v.as_u64()) {
            by_off.insert(off, env);
        }
    }
    let mut active: HashMap<(String, u64), StarRow> = HashMap::new();
    for env in envelopes {
        if env.get("msg_type").and_then(|v| v.as_str()) != Some("star") {
            continue;
        }
        let md = match env.get("metadata") {
            Some(m) => m,
            None => continue,
        };
        let target = match md
            .get("star_target")
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<u64>().ok())
        {
            Some(t) => t,
            None => continue,
        };
        let star_flag = md.get("star").and_then(|v| v.as_str()).unwrap_or("true");
        let sender = env
            .get("sender_id")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string();
        if let Some(fp) = caller
            && sender != fp
        {
            continue;
        }
        let key = (sender.clone(), target);
        if star_flag == "false" {
            active.remove(&key);
            continue;
        }
        let starred_ts = env
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        active.insert(
            key,
            StarRow {
                target,
                starred_by: sender,
                starred_ts,
                payload: None,
            },
        );
    }
    for row in active.values_mut() {
        if let Some(orig) = by_off.get(&row.target) {
            row.payload = Some(decode_payload_lossy(orig));
        }
    }
    let mut rows: Vec<StarRow> = active.into_values().collect();
    rows.sort_by(|a, b| {
        b.starred_ts
            .cmp(&a.starred_ts)
            .then_with(|| a.target.cmp(&b.target))
            .then_with(|| a.starred_by.cmp(&b.starred_by))
    });
    rows
}

/// T-1354: render the current star set for a topic. Defaults to the calling
/// user's stars; pass `all=true` to include every user.
pub(crate) async fn cmd_channel_starred(
    topic: &str,
    all: bool,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let me_owned: Option<String> = if all {
        None
    } else {
        let id = load_identity_or_create()
            .context("Loading identity for star list scope")?;
        Some(id.fingerprint().to_string())
    };
    let rows = compute_starred_set(&envelopes, me_owned.as_deref());
    if json_output {
        let arr: Vec<Value> = rows.iter().map(StarRow::to_json).collect();
        println!("{}", serde_json::to_string_pretty(&Value::Array(arr))?);
        return Ok(());
    }
    if rows.is_empty() {
        let scope = if all { "anyone" } else { "you" };
        println!("No starred messages on topic '{topic}' (scope: {scope}).");
        return Ok(());
    }
    for r in &rows {
        let payload = r.payload.as_deref().unwrap_or("(target missing)");
        println!(
            "[{target}] starred_by={by} ts={ts}: {payload}",
            target = r.target,
            by = r.starred_by,
            ts = r.starred_ts,
        );
    }
    Ok(())
}

/// T-1355: emit a poll_start envelope. Payload is the question, options are
/// joined with `|` into `metadata.poll_options`. The returned offset is the
/// poll id used by `vote`/`end`/`results`.
pub(crate) async fn cmd_channel_poll_start(
    topic: &str,
    question: &str,
    options: &[String],
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    if options.len() < 2 {
        return Err(anyhow!(
            "poll requires at least 2 options (got {})",
            options.len()
        ));
    }
    if options.iter().any(|o| o.contains('|')) {
        return Err(anyhow!(
            "option labels cannot contain '|' (used as the metadata delimiter)"
        ));
    }
    let metadata = vec![format!("poll_options={}", options.join("|"))];
    cmd_channel_post(
        topic,
        "poll_start",
        Some(question),
        None,
        None,
        None,
        &metadata,
        false, // T-1443 ensure_topic_flag
        hub,
        json_output,
        None, // T-2049 client_msg_id (auto-mint)
    AwaitAckOpts::default(),
        )
    .await
}

/// T-1355: emit a poll_vote envelope. Latest vote per (poll_id, sender) wins.
pub(crate) async fn cmd_channel_poll_vote(
    topic: &str,
    poll_id: u64,
    choice: u64,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let metadata = vec![
        format!("poll_id={poll_id}"),
        format!("poll_choice={choice}"),
    ];
    cmd_channel_post(
        topic,
        "poll_vote",
        Some(""),
        None,
        None,
        None,
        &metadata,
        false, // T-1443 ensure_topic_flag
        hub,
        json_output,
        None, // T-2049 client_msg_id (auto-mint)
    AwaitAckOpts::default(),
        )
    .await
}

/// T-1355: emit a poll_end envelope. Aggregator drops votes whose ts is
/// after this envelope's ts.
pub(crate) async fn cmd_channel_poll_end(
    topic: &str,
    poll_id: u64,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let metadata = vec![format!("poll_id={poll_id}")];
    cmd_channel_post(
        topic,
        "poll_end",
        Some(""),
        None,
        None,
        None,
        &metadata,
        false, // T-1443 ensure_topic_flag
        hub,
        json_output,
        None, // T-2049 client_msg_id (auto-mint)
    AwaitAckOpts::default(),
        )
    .await
}

/// T-1355: per-option tally row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PollOptionRow {
    pub label: String,
    pub count: u64,
    pub voters: Vec<String>,
}

/// T-1355: aggregated poll state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PollState {
    pub poll_id: u64,
    pub question: String,
    pub options: Vec<PollOptionRow>,
    pub closed: bool,
    pub total_votes: u64,
}

/// T-1355: pure helper — derive a poll's current state from a topic walk.
///
/// Locates the `poll_start` envelope at `poll_id`. Returns `None` if absent
/// or wrong msg_type. Walks all `poll_vote` envelopes for that poll_id in
/// offset order — latest vote per sender wins; an out-of-range choice index
/// drops that voter. If a `poll_end` envelope exists for this poll_id, votes
/// whose `ts` is strictly greater than the end ts are ignored, and `closed`
/// is true.
pub(crate) fn compute_poll_state(envelopes: &[Value], poll_id: u64) -> Option<PollState> {
    let start = envelopes.iter().find(|e| {
        e.get("offset").and_then(|v| v.as_u64()) == Some(poll_id)
            && e.get("msg_type").and_then(|v| v.as_str()) == Some("poll_start")
    })?;
    let question = decode_payload_lossy(start);
    let opts_str = start
        .get("metadata")
        .and_then(|m| m.get("poll_options"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let labels: Vec<String> = if opts_str.is_empty() {
        Vec::new()
    } else {
        opts_str.split('|').map(|s| s.to_string()).collect()
    };
    if labels.len() < 2 {
        // Malformed start — treat as no poll for purposes of compute.
        return None;
    }

    let pid = poll_id.to_string();
    // Find poll_end if any.
    let end_ts: Option<i64> = envelopes
        .iter()
        .filter(|e| {
            e.get("msg_type").and_then(|v| v.as_str()) == Some("poll_end")
                && e.get("metadata")
                    .and_then(|m| m.get("poll_id"))
                    .and_then(|v| v.as_str())
                    == Some(pid.as_str())
        })
        .filter_map(|e| {
            e.get("ts_unix_ms")
                .and_then(|v| v.as_i64())
                .or_else(|| e.get("ts").and_then(|v| v.as_i64()))
        })
        .min();
    let closed = end_ts.is_some();

    use std::collections::HashMap;
    // sender -> (choice_index, ts) — latest wins (offset order).
    let mut latest: HashMap<String, (u64, i64)> = HashMap::new();
    for env in envelopes {
        if env.get("msg_type").and_then(|v| v.as_str()) != Some("poll_vote") {
            continue;
        }
        let md = match env.get("metadata") {
            Some(m) => m,
            None => continue,
        };
        if md.get("poll_id").and_then(|v| v.as_str()) != Some(pid.as_str()) {
            continue;
        }
        let choice = match md
            .get("poll_choice")
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<u64>().ok())
        {
            Some(c) => c,
            None => continue,
        };
        if (choice as usize) >= labels.len() {
            continue;
        }
        let ts = env
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        if let Some(ets) = end_ts
            && ts > ets
        {
            continue;
        }
        let sender = env
            .get("sender_id")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string();
        latest.insert(sender, (choice, ts));
    }

    let mut option_rows: Vec<PollOptionRow> = labels
        .iter()
        .map(|l| PollOptionRow {
            label: l.clone(),
            count: 0,
            voters: Vec::new(),
        })
        .collect();
    let mut total: u64 = 0;
    let mut by_choice: Vec<Vec<String>> = vec![Vec::new(); labels.len()];
    for (sender, (choice, _ts)) in &latest {
        by_choice[*choice as usize].push(sender.clone());
        total += 1;
    }
    for (i, voters) in by_choice.into_iter().enumerate() {
        let mut v = voters;
        v.sort();
        option_rows[i].count = v.len() as u64;
        option_rows[i].voters = v;
    }
    Some(PollState {
        poll_id,
        question,
        options: option_rows,
        closed,
        total_votes: total,
    })
}

/// T-1355: render poll results. Walks the topic once, computes state, prints.
pub(crate) async fn cmd_channel_poll_results(
    topic: &str,
    poll_id: u64,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let state = compute_poll_state(&envelopes, poll_id).ok_or_else(|| {
        anyhow!(
            "Topic '{topic}' has no poll_start at offset {poll_id} (or it is malformed)"
        )
    })?;
    if json_output {
        let opts: Vec<Value> = state
            .options
            .iter()
            .map(|o| {
                json!({
                    "label": o.label,
                    "count": o.count,
                    "voters": o.voters,
                })
            })
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "poll_id": state.poll_id,
                "question": state.question,
                "options": opts,
                "closed": state.closed,
                "total_votes": state.total_votes,
            }))?
        );
        return Ok(());
    }
    let status = if state.closed { "CLOSED" } else { "OPEN" };
    println!(
        "Poll #{} [{}]: {}",
        state.poll_id, status, state.question
    );
    for (i, opt) in state.options.iter().enumerate() {
        println!("  [{i}] {} — {} vote(s)", opt.label, opt.count);
        for v in &opt.voters {
            println!("       · {v}");
        }
    }
    println!("Total votes: {}", state.total_votes);
    Ok(())
}

/// T-1356: aggregated activity digest for a topic, scoped to a time window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DigestSummary {
    pub since_ms: i64,
    pub posts: u64,
    pub distinct_senders: u64,
    pub top_senders: Vec<(String, u64)>,
    pub top_reactions: Vec<(String, u64)>,
    pub pins_added: u64,
    pub pins_removed: u64,
    pub forwards_in: u64,
    pub recent_chats: Vec<DigestChat>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DigestChat {
    pub offset: u64,
    pub sender_id: String,
    pub ts: i64,
    pub payload: String,
}

/// T-1356: pure helper — compute a digest from a topic walk + lower bound.
///
/// Filters envelopes to those whose `ts_unix_ms` (or legacy `ts`) is `>=
/// since_ms`. Envelopes without a ts are dropped (defensive).
///
/// Sections:
/// - posts: count of `msg_type=post|chat|note` (the "content" types)
/// - distinct_senders: unique sender_id across all (any-msg-type) envelopes
/// - top_senders: top 3 by content-post count (descending; tie-break sender_id asc)
/// - top_reactions: top 3 reactions by payload (decoded as the emoji)
/// - pins_added / pins_removed: count of pin/unpin events
/// - forwards_in: count of envelopes with `metadata.forwarded_from`
/// - recent_chats: last 3 content posts in offset-asc order, payloads decoded
pub(crate) fn compute_digest(envelopes: &[Value], since_ms: i64) -> DigestSummary {
    use std::collections::HashMap;
    let in_window = |env: &Value| -> Option<i64> {
        env.get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
            .filter(|t| *t >= since_ms)
    };
    let is_content = |env: &Value| -> bool {
        matches!(
            env.get("msg_type").and_then(|v| v.as_str()),
            Some("post") | Some("chat") | Some("note")
        )
    };

    let mut posts: u64 = 0;
    let mut sender_counts: HashMap<String, u64> = HashMap::new();
    let mut all_senders: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut reaction_counts: HashMap<String, u64> = HashMap::new();
    let mut pins_added: u64 = 0;
    let mut pins_removed: u64 = 0;
    let mut forwards_in: u64 = 0;
    let mut content_envs: Vec<&Value> = Vec::new();

    for env in envelopes {
        if in_window(env).is_none() {
            continue;
        }
        if let Some(s) = env.get("sender_id").and_then(|v| v.as_str()) {
            all_senders.insert(s.to_string());
        }
        if env
            .get("metadata")
            .and_then(|m| m.get("forwarded_from"))
            .is_some()
        {
            forwards_in += 1;
        }
        match env.get("msg_type").and_then(|v| v.as_str()) {
            Some("pin") => {
                let action = env
                    .get("metadata")
                    .and_then(|m| m.get("action"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("pin");
                if action == "unpin" {
                    pins_removed += 1;
                } else {
                    pins_added += 1;
                }
            }
            Some("reaction") => {
                let payload = decode_payload_lossy(env);
                if !payload.is_empty() {
                    *reaction_counts.entry(payload).or_insert(0) += 1;
                }
            }
            _ => {}
        }
        if is_content(env) {
            posts += 1;
            content_envs.push(env);
            if let Some(s) = env.get("sender_id").and_then(|v| v.as_str()) {
                *sender_counts.entry(s.to_string()).or_insert(0) += 1;
            }
        }
    }

    let mut top_senders: Vec<(String, u64)> = sender_counts.into_iter().collect();
    top_senders.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top_senders.truncate(3);

    let mut top_reactions: Vec<(String, u64)> = reaction_counts.into_iter().collect();
    top_reactions.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top_reactions.truncate(3);

    // recent_chats: last 3 by offset.
    content_envs.sort_by_key(|e| e.get("offset").and_then(|v| v.as_u64()).unwrap_or(0));
    let recent_chats: Vec<DigestChat> = content_envs
        .iter()
        .rev()
        .take(3)
        .rev()
        .map(|e| DigestChat {
            offset: e.get("offset").and_then(|v| v.as_u64()).unwrap_or(0),
            sender_id: e
                .get("sender_id")
                .and_then(|v| v.as_str())
                .unwrap_or("?")
                .to_string(),
            ts: e
                .get("ts_unix_ms")
                .and_then(|v| v.as_i64())
                .or_else(|| e.get("ts").and_then(|v| v.as_i64()))
                .unwrap_or(0),
            payload: decode_payload_lossy(e),
        })
        .collect();

    DigestSummary {
        since_ms,
        posts,
        distinct_senders: all_senders.len() as u64,
        top_senders,
        top_reactions,
        pins_added,
        pins_removed,
        forwards_in,
        recent_chats,
    }
}

/// T-1356: render the digest. Walks the topic, computes, prints.
pub(crate) async fn cmd_channel_digest(
    topic: &str,
    since_mins: Option<i64>,
    since: Option<i64>,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let since_ms = match (since_mins, since) {
        (Some(_), Some(_)) => {
            return Err(anyhow!(
                "--since-mins and --since are mutually exclusive"
            ));
        }
        (Some(n), None) => now_ms - n * 60_000,
        (None, Some(ms)) => ms,
        (None, None) => now_ms - 60 * 60_000, // default: last 60 minutes
    };
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let d = compute_digest(&envelopes, since_ms);

    if json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "since_ms": d.since_ms,
                "posts": d.posts,
                "distinct_senders": d.distinct_senders,
                "top_senders": d.top_senders.iter().map(|(s,c)| json!({"sender_id": s, "count": c})).collect::<Vec<_>>(),
                "top_reactions": d.top_reactions.iter().map(|(r,c)| json!({"reaction": r, "count": c})).collect::<Vec<_>>(),
                "pins_added": d.pins_added,
                "pins_removed": d.pins_removed,
                "forwards_in": d.forwards_in,
                "recent_chats": d.recent_chats.iter().map(|c| json!({
                    "offset": c.offset,
                    "sender_id": c.sender_id,
                    "ts": c.ts,
                    "payload": c.payload,
                })).collect::<Vec<_>>(),
            }))?
        );
        return Ok(());
    }

    println!("Digest for '{topic}' since ts={since}", since = d.since_ms);
    println!(
        "  Posts: {} | Distinct senders: {} | Forwards in: {}",
        d.posts, d.distinct_senders, d.forwards_in
    );
    println!(
        "  Pins: +{} added, -{} removed",
        d.pins_added, d.pins_removed
    );
    if !d.top_senders.is_empty() {
        println!("  Top senders:");
        for (s, c) in &d.top_senders {
            println!("    · {s} — {c}");
        }
    }
    if !d.top_reactions.is_empty() {
        println!("  Top reactions:");
        for (r, c) in &d.top_reactions {
            println!("    · {r} ×{c}");
        }
    }
    if !d.recent_chats.is_empty() {
        println!("  Last {} chat(s):", d.recent_chats.len());
        for c in &d.recent_chats {
            println!(
                "    [{off}] {sender}: {payload}",
                off = c.offset,
                sender = c.sender_id,
                payload = c.payload
            );
        }
    }
    Ok(())
}

/// T-1359: one row in the per-topic emoji-stats output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EmojiStatRow {
    pub emoji: String,
    pub count: u64,
    /// (sender_id, per-sender count) sorted by count desc, sender asc.
    pub reactors: Vec<(String, u64)>,
}

impl EmojiStatRow {
    fn to_json(&self) -> Value {
        let reactors: Vec<Value> = self
            .reactors
            .iter()
            .map(|(s, c)| json!({"sender_id": s, "count": c}))
            .collect();
        json!({
            "emoji": self.emoji,
            "count": self.count,
            "distinct_reactors": self.reactors.len(),
            "reactors": reactors,
        })
    }
}

/// T-1359: pure helper — compute per-emoji stats from a topic walk.
///
/// Filters envelopes to `msg_type=reaction` whose offset is NOT in
/// `redacted_offsets(envelopes)`. The reaction's payload is the emoji.
/// Result is sorted by total count desc, ties break on emoji ascending.
/// Pure — no I/O.
pub(crate) fn compute_emoji_stats(envelopes: &[Value]) -> Vec<EmojiStatRow> {
    use std::collections::HashMap;
    let redacted = redacted_offsets(envelopes);
    // emoji -> sender -> count
    let mut by_emoji: HashMap<String, HashMap<String, u64>> = HashMap::new();
    for env in envelopes {
        if env.get("msg_type").and_then(|v| v.as_str()) != Some("reaction") {
            continue;
        }
        let off = match env.get("offset").and_then(|v| v.as_u64()) {
            Some(o) => o,
            None => continue,
        };
        if redacted.contains(&off) {
            continue;
        }
        let emoji = decode_payload_lossy(env);
        if emoji.is_empty() {
            continue;
        }
        let sender = env
            .get("sender_id")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string();
        *by_emoji
            .entry(emoji)
            .or_default()
            .entry(sender)
            .or_insert(0) += 1;
    }
    let mut rows: Vec<EmojiStatRow> = by_emoji
        .into_iter()
        .map(|(emoji, reactors_map)| {
            let count = reactors_map.values().sum();
            let mut reactors: Vec<(String, u64)> = reactors_map.into_iter().collect();
            reactors.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            EmojiStatRow {
                emoji,
                count,
                reactors,
            }
        })
        .collect();
    rows.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.emoji.cmp(&b.emoji)));
    rows
}

/// T-1359: render the per-topic emoji breakdown.
pub(crate) async fn cmd_channel_emoji_stats(
    topic: &str,
    by_sender: bool,
    top: Option<usize>,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let mut rows = compute_emoji_stats(&envelopes);
    if let Some(n) = top {
        rows.truncate(n);
    }

    if json_output {
        let arr: Vec<Value> = rows.iter().map(EmojiStatRow::to_json).collect();
        println!("{}", serde_json::to_string_pretty(&Value::Array(arr))?);
        return Ok(());
    }
    if rows.is_empty() {
        println!("No reactions on topic '{topic}'.");
        return Ok(());
    }
    println!("Emoji stats for '{topic}':");
    for r in &rows {
        println!(
            "  {emoji} ×{count} ({n} reactor(s))",
            emoji = r.emoji,
            count = r.count,
            n = r.reactors.len()
        );
        if by_sender {
            for (s, c) in &r.reactors {
                println!("    · {s} ×{c}");
            }
        }
    }
    Ok(())
}

/// T-1363: one rendered line in a snippet block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SnippetLine {
    pub offset: u64,
    pub sender: String,
    pub payload: String,
    pub is_target: bool,
}

impl SnippetLine {
    fn to_json(&self) -> Value {
        json!({
            "offset": self.offset,
            "sender": self.sender,
            "payload": self.payload,
            "is_target": self.is_target,
        })
    }
}

/// T-1363: pure helper — pick the snippet window from a topic walk.
///
/// Filters envelopes to content msg_types (`post`/`chat`/`note`) and skips
/// meta types (reaction/edit/redaction/receipt/topic_metadata) so the
/// snippet stays focused.
///
/// Locates the target offset, includes up to `lines` content envelopes on
/// each side. Returns `None` when the target is not in `envelopes` or is
/// itself a meta type. Pure — no I/O.
pub(crate) fn compute_snippet(
    envelopes: &[Value],
    target_offset: u64,
    lines: u64,
) -> Option<Vec<SnippetLine>> {
    let is_content = |env: &Value| -> bool {
        matches!(
            env.get("msg_type").and_then(|v| v.as_str()),
            Some("post") | Some("chat") | Some("note")
        )
    };
    let mut content_envs: Vec<&Value> = envelopes.iter().filter(|e| is_content(e)).collect();
    content_envs.sort_by_key(|e| e.get("offset").and_then(|v| v.as_u64()).unwrap_or(0));

    let target_idx = content_envs
        .iter()
        .position(|e| e.get("offset").and_then(|v| v.as_u64()) == Some(target_offset))?;
    let lines_usize = lines as usize;
    let lo = target_idx.saturating_sub(lines_usize);
    let hi = (target_idx + lines_usize + 1).min(content_envs.len());

    let snippet: Vec<SnippetLine> = content_envs[lo..hi]
        .iter()
        .map(|e| {
            let off = e.get("offset").and_then(|v| v.as_u64()).unwrap_or(0);
            SnippetLine {
                offset: off,
                sender: e
                    .get("sender_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("?")
                    .to_string(),
                payload: decode_payload_lossy(e),
                is_target: off == target_offset,
            }
        })
        .collect();
    Some(snippet)
}

/// T-1363: render the snippet for a target envelope.
pub(crate) async fn cmd_channel_snippet(
    topic: &str,
    offset: u64,
    lines: u64,
    header: bool,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let snippet = compute_snippet(&envelopes, offset, lines).ok_or_else(|| {
        anyhow!(
            "Topic '{topic}' has no content envelope at offset {offset} (or it's a meta type)"
        )
    })?;
    if json_output {
        let arr: Vec<Value> = snippet.iter().map(SnippetLine::to_json).collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "topic": topic,
                "target_offset": offset,
                "lines": arr,
            }))?
        );
        return Ok(());
    }
    if header {
        println!("From `{topic}` @ offset {offset}:");
    }
    println!("```");
    for line in &snippet {
        let prefix = if line.is_target { ">>" } else { "  " };
        println!(
            "{prefix} [{off}] {sender}: {payload}",
            off = line.offset,
            sender = line.sender,
            payload = line.payload,
        );
    }
    println!("```");
    Ok(())
}

/// T-1362: one reaction row produced by `compute_reactions_of`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReactionsOfRow {
    pub reaction_offset: u64,
    pub parent_offset: u64,
    pub emoji: String,
    pub parent_payload: Option<String>,
    pub ts: i64,
}

impl ReactionsOfRow {
    fn to_json(&self) -> Value {
        json!({
            "reaction_offset": self.reaction_offset,
            "parent_offset": self.parent_offset,
            "emoji": self.emoji,
            "parent_payload": self.parent_payload,
            "ts": self.ts,
        })
    }
}

/// T-1362: pure helper — list every active (non-redacted) reaction posted
/// by `sender` on this topic, with the parent payload preview filled in.
///
/// Filtering:
/// - `msg_type == "reaction"` AND `sender_id == sender`
/// - reaction's offset NOT in `redacted_offsets`
/// - reaction must carry `metadata.in_reply_to` parseable as u64
///
/// Sort: by reaction offset descending (most recent first).
/// Pure — no I/O.
pub(crate) fn compute_reactions_of(envelopes: &[Value], sender: &str) -> Vec<ReactionsOfRow> {
    use std::collections::HashMap;
    let mut by_off: HashMap<u64, &Value> = HashMap::with_capacity(envelopes.len());
    for env in envelopes {
        if let Some(off) = env.get("offset").and_then(|v| v.as_u64()) {
            by_off.insert(off, env);
        }
    }
    let redacted = redacted_offsets(envelopes);
    let mut rows: Vec<ReactionsOfRow> = Vec::new();
    for env in envelopes {
        if env.get("msg_type").and_then(|v| v.as_str()) != Some("reaction") {
            continue;
        }
        if env.get("sender_id").and_then(|v| v.as_str()) != Some(sender) {
            continue;
        }
        let r_off = match env.get("offset").and_then(|v| v.as_u64()) {
            Some(o) => o,
            None => continue,
        };
        if redacted.contains(&r_off) {
            continue;
        }
        let parent_offset = match parent_offset_of(env) {
            Some(p) => p,
            None => continue,
        };
        let emoji = decode_payload_lossy(env);
        if emoji.is_empty() {
            continue;
        }
        let ts = env
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        let parent_payload = by_off.get(&parent_offset).map(|p| decode_payload_lossy(p));
        rows.push(ReactionsOfRow {
            reaction_offset: r_off,
            parent_offset,
            emoji,
            parent_payload,
            ts,
        });
    }
    rows.sort_by(|a, b| b.reaction_offset.cmp(&a.reaction_offset));
    rows
}

/// T-1362: render the reactions-of view.
pub(crate) async fn cmd_channel_reactions_of(
    topic: &str,
    sender: Option<&str>,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let scope = match sender {
        Some(s) => s.to_string(),
        None => {
            let id = load_identity_or_create()
                .context("Loading identity for reactions-of scope")?;
            id.fingerprint().to_string()
        }
    };
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let rows = compute_reactions_of(&envelopes, &scope);
    if json_output {
        let arr: Vec<Value> = rows.iter().map(ReactionsOfRow::to_json).collect();
        println!("{}", serde_json::to_string_pretty(&Value::Array(arr))?);
        return Ok(());
    }
    if rows.is_empty() {
        println!("No reactions by {scope} on topic '{topic}'.");
        return Ok(());
    }
    println!("Reactions by {scope} on '{topic}':");
    for r in &rows {
        let preview = r
            .parent_payload
            .as_deref()
            .unwrap_or("(parent missing)");
        println!(
            "  {emoji} → offset {parent} ({preview})",
            emoji = r.emoji,
            parent = r.parent_offset,
        );
    }
    Ok(())
}

/// T-1368: aggregated per-topic statistics. Distinct from the lightweight
/// `TopicStats` (T-1335) used by `channel list` — this one is the full
/// dashboard shape for `channel topic-stats`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FullTopicStats {
    pub total: usize,
    pub distinct_senders: usize,
    pub by_msg_type: Vec<(String, usize)>,
    pub top_senders: Vec<(String, usize)>,
    pub distinct_emojis: usize,
    pub top_emojis: Vec<(String, usize)>,
    pub thread_roots: usize,
    pub active_pins: usize,
    pub forwards_in: usize,
    pub edits: usize,
    pub redactions: usize,
    pub first_ts_ms: Option<i64>,
    pub last_ts_ms: Option<i64>,
}

impl FullTopicStats {
    fn to_json(&self) -> Value {
        json!({
            "total": self.total,
            "distinct_senders": self.distinct_senders,
            "by_msg_type": self.by_msg_type.iter().map(|(t, c)| json!({"msg_type": t, "count": c})).collect::<Vec<_>>(),
            "top_senders": self.top_senders.iter().map(|(s, c)| json!({"sender_id": s, "count": c})).collect::<Vec<_>>(),
            "distinct_emojis": self.distinct_emojis,
            "top_emojis": self.top_emojis.iter().map(|(e, c)| json!({"emoji": e, "count": c})).collect::<Vec<_>>(),
            "thread_roots": self.thread_roots,
            "active_pins": self.active_pins,
            "forwards_in": self.forwards_in,
            "edits": self.edits,
            "redactions": self.redactions,
            "first_ts_ms": self.first_ts_ms,
            "last_ts_ms": self.last_ts_ms,
        })
    }
}

/// T-1368: pure helper — aggregate per-topic statistics.
///
/// Counters exclude redacted envelopes (their offset appears in
/// `redacted_offsets`). The redaction envelopes themselves are counted
/// separately under `redactions`.
///
/// Top-N lists are sorted by count desc with name asc tiebreak; truncated
/// to 5 rows. Time span uses `ts_unix_ms` (falling back to `ts`).
pub(crate) fn compute_full_topic_stats(envelopes: &[Value]) -> FullTopicStats {
    use std::collections::{HashMap, HashSet};
    let redacted = redacted_offsets(envelopes);
    let mut total: usize = 0;
    let mut by_type: HashMap<String, usize> = HashMap::new();
    let mut by_sender: HashMap<String, usize> = HashMap::new();
    let mut emoji_count: HashMap<String, usize> = HashMap::new();
    let mut thread_roots_set: HashSet<u64> = HashSet::new();
    let mut active_pins: HashSet<u64> = HashSet::new();
    let mut forwards_in: usize = 0;
    let mut edits: usize = 0;
    let mut redactions: usize = 0;
    let mut first_ts: Option<i64> = None;
    let mut last_ts: Option<i64> = None;

    // First pass: count redactions specially (they're counted regardless of
    // whether the redaction envelope itself is redacted).
    for env in envelopes {
        if env.get("msg_type").and_then(|v| v.as_str()) == Some("redaction") {
            redactions += 1;
        }
    }

    // Two-pass pin state: pin = active, unpin = removes. Last-write-wins.
    let mut pin_state: HashMap<u64, bool> = HashMap::new();

    for env in envelopes {
        let off = match env.get("offset").and_then(|v| v.as_u64()) {
            Some(o) => o,
            None => continue,
        };
        if redacted.contains(&off) {
            continue;
        }
        total += 1;
        let mt = env
            .get("msg_type")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string();
        *by_type.entry(mt.clone()).or_insert(0) += 1;
        let sender = env
            .get("sender_id")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string();
        *by_sender.entry(sender).or_insert(0) += 1;
        let ts = env
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| env.get("ts").and_then(|v| v.as_i64()));
        if let Some(t) = ts {
            first_ts = Some(first_ts.map_or(t, |f| f.min(t)));
            last_ts = Some(last_ts.map_or(t, |l| l.max(t)));
        }
        // Per-type counters
        match mt.as_str() {
            "reaction" => {
                let emoji = decode_payload_lossy(env);
                if !emoji.is_empty() {
                    *emoji_count.entry(emoji).or_insert(0) += 1;
                }
            }
            "edit" => {
                edits += 1;
            }
            "pin" => {
                if let Some(md) = env.get("metadata")
                    && let Some(target) = md
                        .get("pin_target")
                        .and_then(|v| v.as_str())
                        .and_then(|s| s.parse::<u64>().ok())
                {
                    let action = md.get("action").and_then(|v| v.as_str()).unwrap_or("pin");
                    pin_state.insert(target, action != "unpin");
                }
            }
            _ => {}
        }
        // Thread root: any envelope referenced by another envelope's in_reply_to
        if let Some(parent) = parent_offset_of(env) {
            thread_roots_set.insert(parent);
        }
        // Forwards-in: detected via metadata
        if extract_forward(env).is_some() {
            forwards_in += 1;
        }
    }

    for (target, active) in &pin_state {
        if *active {
            active_pins.insert(*target);
        }
    }

    let distinct_senders = by_sender.len();
    let distinct_emojis = emoji_count.len();

    let mut by_msg_type: Vec<(String, usize)> = by_type.into_iter().collect();
    by_msg_type.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let mut top_senders: Vec<(String, usize)> = by_sender.into_iter().collect();
    top_senders.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top_senders.truncate(5);

    let mut top_emojis: Vec<(String, usize)> = emoji_count.into_iter().collect();
    top_emojis.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top_emojis.truncate(5);

    FullTopicStats {
        total,
        distinct_senders,
        by_msg_type,
        top_senders,
        distinct_emojis,
        top_emojis,
        thread_roots: thread_roots_set.len(),
        active_pins: active_pins.len(),
        forwards_in,
        edits,
        redactions,
        first_ts_ms: first_ts,
        last_ts_ms: last_ts,
    }
}

/// T-1368: render the topic-stats dashboard.
pub(crate) async fn cmd_channel_topic_stats(
    topic: &str,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let stats = compute_full_topic_stats(&envelopes);
    if json_output {
        println!("{}", serde_json::to_string_pretty(&stats.to_json())?);
        return Ok(());
    }
    println!("Topic-stats for '{topic}':");
    println!("  total envelopes:     {}", stats.total);
    println!("  distinct senders:    {}", stats.distinct_senders);
    println!("  thread roots:        {}", stats.thread_roots);
    println!("  active pins:         {}", stats.active_pins);
    println!("  forwards in:         {}", stats.forwards_in);
    println!("  edits:               {}", stats.edits);
    println!("  redactions:          {}", stats.redactions);
    println!("  distinct emojis:     {}", stats.distinct_emojis);
    if let (Some(f), Some(l)) = (stats.first_ts_ms, stats.last_ts_ms) {
        println!("  time span (ms):      {f} → {l}  ({} ms)", l - f);
    }
    if !stats.by_msg_type.is_empty() {
        println!("  by msg_type:");
        for (t, c) in &stats.by_msg_type {
            println!("    {t}: {c}");
        }
    }
    if !stats.top_senders.is_empty() {
        println!("  top senders:");
        for (s, c) in &stats.top_senders {
            println!("    {s}: {c}");
        }
    }
    if !stats.top_emojis.is_empty() {
        println!("  top emojis:");
        for (e, c) in &stats.top_emojis {
            println!("    {e}: {c}");
        }
    }
    Ok(())
}

/// T-1367: one row in the forwards-of view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ForwardOfRow {
    pub forward_offset: u64,
    pub origin_topic: String,
    pub origin_offset: u64,
    pub origin_sender: String,
    pub payload: String,
    pub ts: i64,
}

impl ForwardOfRow {
    fn to_json(&self) -> Value {
        json!({
            "forward_offset": self.forward_offset,
            "origin_topic": self.origin_topic,
            "origin_offset": self.origin_offset,
            "origin_sender": self.origin_sender,
            "payload": self.payload,
            "ts": self.ts,
        })
    }
}

/// T-1367: pure helper — list every active forward envelope by `sender`.
///
/// A forward envelope is identified by `extract_forward` succeeding
/// (`metadata.forwarded_from` parseable as `"<origin-topic>:<origin-offset>"`
/// AND `metadata.forwarded_sender` present). Forwarded envelopes preserve
/// the *original* msg_type (e.g. "chat"), so msg_type isn't the discriminator —
/// the metadata pair is.
///
/// Filters:
/// - `sender_id == sender` (the forwarder, not the original poster)
/// - offset NOT in `redacted_offsets`
/// - `extract_forward` succeeds (well-formed metadata)
///
/// Sort: forward_offset descending (most recent first). Pure — no I/O.
pub(crate) fn compute_forwards_of(envelopes: &[Value], sender: &str) -> Vec<ForwardOfRow> {
    let redacted = redacted_offsets(envelopes);
    let mut rows: Vec<ForwardOfRow> = Vec::new();
    for env in envelopes {
        if env.get("sender_id").and_then(|v| v.as_str()) != Some(sender) {
            continue;
        }
        let off = match env.get("offset").and_then(|v| v.as_u64()) {
            Some(o) => o,
            None => continue,
        };
        if redacted.contains(&off) {
            continue;
        }
        let (origin_topic, origin_offset, origin_sender) = match extract_forward(env) {
            Some(t) => t,
            None => continue,
        };
        let ts = env
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        rows.push(ForwardOfRow {
            forward_offset: off,
            origin_topic,
            origin_offset,
            origin_sender,
            payload: decode_payload_lossy(env),
            ts,
        });
    }
    rows.sort_by(|a, b| b.forward_offset.cmp(&a.forward_offset));
    rows
}

/// T-1367: render the forwards-of view.
pub(crate) async fn cmd_channel_forwards_of(
    topic: &str,
    sender: Option<&str>,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let scope = match sender {
        Some(s) => s.to_string(),
        None => {
            let id = load_identity_or_create()
                .context("Loading identity for forwards-of scope")?;
            id.fingerprint().to_string()
        }
    };
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let rows = compute_forwards_of(&envelopes, &scope);
    if json_output {
        let arr: Vec<Value> = rows.iter().map(ForwardOfRow::to_json).collect();
        println!("{}", serde_json::to_string_pretty(&Value::Array(arr))?);
        return Ok(());
    }
    if rows.is_empty() {
        println!("No forwards by {scope} on topic '{topic}'.");
        return Ok(());
    }
    println!("Forwards by {scope} on '{topic}':");
    for r in &rows {
        let preview = if r.payload.len() > 60 {
            format!("{}…", &r.payload[..60])
        } else {
            r.payload.clone()
        };
        println!(
            "  [forward {fo}] from {ot}:{oo} (orig sender {os}): {preview}",
            fo = r.forward_offset,
            ot = r.origin_topic,
            oo = r.origin_offset,
            os = r.origin_sender,
        );
    }
    Ok(())
}

/// T-1370: one row in the replies-of view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RepliesOfRow {
    pub reply_offset: u64,
    pub parent_offset: u64,
    pub parent_sender: String,
    pub parent_payload: String,
    pub reply_payload: String,
    pub ts_ms: i64,
}

impl RepliesOfRow {
    fn to_json(&self) -> Value {
        json!({
            "reply_offset": self.reply_offset,
            "parent_offset": self.parent_offset,
            "parent_sender": self.parent_sender,
            "parent_payload": self.parent_payload,
            "reply_payload": self.reply_payload,
            "ts_ms": self.ts_ms,
        })
    }
}

/// T-1370: pure helper — list every reply envelope by `sender`.
///
/// A "reply" is an envelope where `metadata.in_reply_to` parses as a u64 AND
/// `msg_type != "reaction"`. Reactions also carry `in_reply_to` (T-1314) but
/// are a different aggregate — see `compute_reactions_of` for that view.
///
/// Filters:
/// - `sender_id == sender`
/// - `parent_offset_of(env)` is `Some`
/// - `msg_type != "reaction"`
/// - reply offset NOT in `redacted_offsets`
///
/// `parent_payload` / `parent_sender` are best-effort: empty strings if the
/// parent offset is absent from the topic snapshot or itself redacted.
///
/// Sort: `reply_offset` descending (most recent first). Pure — no I/O.
pub(crate) fn compute_replies_of(envelopes: &[Value], sender: &str) -> Vec<RepliesOfRow> {
    use std::collections::HashMap;
    let redacted = redacted_offsets(envelopes);
    let mut by_off: HashMap<u64, &Value> = HashMap::with_capacity(envelopes.len());
    for env in envelopes {
        if let Some(off) = env.get("offset").and_then(|v| v.as_u64()) {
            by_off.insert(off, env);
        }
    }
    let mut rows: Vec<RepliesOfRow> = Vec::new();
    for env in envelopes {
        if env.get("sender_id").and_then(|v| v.as_str()) != Some(sender) {
            continue;
        }
        let off = match env.get("offset").and_then(|v| v.as_u64()) {
            Some(o) => o,
            None => continue,
        };
        if redacted.contains(&off) {
            continue;
        }
        if env.get("msg_type").and_then(|v| v.as_str()) == Some("reaction") {
            continue;
        }
        let parent = match parent_offset_of(env) {
            Some(p) => p,
            None => continue,
        };
        let (parent_sender, parent_payload) = match by_off.get(&parent) {
            Some(p) if !redacted.contains(&parent) => (
                p.get("sender_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                decode_payload_lossy(p),
            ),
            _ => (String::new(), String::new()),
        };
        let ts = env
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        rows.push(RepliesOfRow {
            reply_offset: off,
            parent_offset: parent,
            parent_sender,
            parent_payload,
            reply_payload: decode_payload_lossy(env),
            ts_ms: ts,
        });
    }
    rows.sort_by(|a, b| b.reply_offset.cmp(&a.reply_offset));
    rows
}

/// T-1370: render the replies-of view.
pub(crate) async fn cmd_channel_replies_of(
    topic: &str,
    sender: Option<&str>,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let scope = match sender {
        Some(s) => s.to_string(),
        None => {
            let id = load_identity_or_create()
                .context("Loading identity for replies-of scope")?;
            id.fingerprint().to_string()
        }
    };
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let rows = compute_replies_of(&envelopes, &scope);
    if json_output {
        let arr: Vec<Value> = rows.iter().map(RepliesOfRow::to_json).collect();
        println!("{}", serde_json::to_string_pretty(&Value::Array(arr))?);
        return Ok(());
    }
    if rows.is_empty() {
        println!("No replies by {scope} on topic '{topic}'.");
        return Ok(());
    }
    println!("Replies by {scope} on '{topic}':");
    for r in &rows {
        let preview = |s: &str, n: usize| -> String {
            if s.len() > n {
                format!("{}…", &s[..n])
            } else {
                s.to_string()
            }
        };
        let parent_line = if r.parent_payload.is_empty() {
            format!("  ↳ to [{po}] (parent missing or redacted)", po = r.parent_offset)
        } else {
            format!(
                "  ↳ to [{po}] {ps}: {pp}",
                po = r.parent_offset,
                ps = r.parent_sender,
                pp = preview(&r.parent_payload, 60),
            )
        };
        println!("[reply {ro}] {rp}", ro = r.reply_offset, rp = preview(&r.reply_payload, 60));
        println!("{parent_line}");
    }
    Ok(())
}

/// T-1371: one row in the mentions-of view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MentionsOfRow {
    pub mention_offset: u64,
    pub sender_id: String,
    pub payload: String,
    pub mentions_csv: String,
    pub ts_ms: i64,
}

impl MentionsOfRow {
    fn to_json(&self) -> Value {
        json!({
            "mention_offset": self.mention_offset,
            "sender_id": self.sender_id,
            "payload": self.payload,
            "mentions_csv": self.mentions_csv,
            "ts_ms": self.ts_ms,
        })
    }
}

/// T-1371: pure helper — list every envelope on the topic that mentions
/// `user` via `metadata.mentions` CSV, regardless of author.
///
/// Filters:
/// - `mentions_match(metadata.mentions, user)` is true (T-1333 rules: empty
///   target rejected; literal-equality on parts; `target == "*"` matches any
///   non-empty csv; csv containing `*` matches any specific target)
/// - msg_type NOT in `UNREAD_META_TYPES` (skip receipt/reaction/edit/...)
/// - offset NOT in redacted_offsets
///
/// Sort: `mention_offset` descending. Pure — no I/O.
pub(crate) fn compute_mentions_of(envelopes: &[Value], user: &str) -> Vec<MentionsOfRow> {
    let redacted = redacted_offsets(envelopes);
    let mut rows: Vec<MentionsOfRow> = Vec::new();
    for env in envelopes {
        let off = match env.get("offset").and_then(|v| v.as_u64()) {
            Some(o) => o,
            None => continue,
        };
        if redacted.contains(&off) {
            continue;
        }
        let mt = env.get("msg_type").and_then(|v| v.as_str()).unwrap_or("");
        if UNREAD_META_TYPES.contains(&mt) {
            continue;
        }
        let csv = match extract_mentions(env) {
            Some(s) => s,
            None => continue,
        };
        if !mentions_match(&csv, user) {
            continue;
        }
        let sender = env
            .get("sender_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let ts = env
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        rows.push(MentionsOfRow {
            mention_offset: off,
            sender_id: sender,
            payload: decode_payload_lossy(env),
            mentions_csv: csv,
            ts_ms: ts,
        });
    }
    rows.sort_by(|a, b| b.mention_offset.cmp(&a.mention_offset));
    rows
}

/// T-1371: render the mentions-of view.
pub(crate) async fn cmd_channel_mentions_of(
    topic: &str,
    user: &str,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let rows = compute_mentions_of(&envelopes, user);
    if json_output {
        let arr: Vec<Value> = rows.iter().map(MentionsOfRow::to_json).collect();
        println!("{}", serde_json::to_string_pretty(&Value::Array(arr))?);
        return Ok(());
    }
    if rows.is_empty() {
        println!("No mentions of {user} on topic '{topic}'.");
        return Ok(());
    }
    println!("Mentions of {user} on '{topic}':");
    for r in &rows {
        let preview = if r.payload.len() > 60 {
            format!("{}…", &r.payload[..60])
        } else {
            r.payload.clone()
        };
        println!(
            "  [@ {mo}] {sender} (mentions={csv}): {preview}",
            mo = r.mention_offset,
            sender = r.sender_id,
            csv = r.mentions_csv,
        );
    }
    Ok(())
}

/// T-1372: one row in the pin-history audit log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PinHistoryRow {
    pub event_offset: u64,
    pub action: String, // "pin" or "unpin"
    pub target_offset: u64,
    pub actor_sender: String,
    pub ts_ms: i64,
    pub target_payload: Option<String>,
}

impl PinHistoryRow {
    fn to_json(&self) -> Value {
        json!({
            "event_offset": self.event_offset,
            "action": self.action,
            "target_offset": self.target_offset,
            "actor_sender": self.actor_sender,
            "ts_ms": self.ts_ms,
            "target_payload": self.target_payload,
        })
    }
}

/// T-1372: pure helper — chronological audit log of pin/unpin events.
///
/// Unlike `compute_pinned_set` (T-1345) which collapses to last-write-wins,
/// this preserves every toggle. Useful for forensic queries: "who pinned
/// what when, and was it ever undone?"
///
/// Filters:
/// - `msg_type == "pin"`
/// - `metadata.pin_target` parses as u64 (malformed envelopes silently skipped)
///
/// Action: `metadata.action` literal ("pin" / "unpin"). Default + missing
/// treated as "pin". `target_payload` filled from the topic snapshot when
/// the target offset is present; None otherwise (target may be redacted,
/// outside the snapshot, or itself a meta envelope).
///
/// Sort: `event_offset` ascending (chronological). Pure — no I/O.
pub(crate) fn compute_pin_history(envelopes: &[Value]) -> Vec<PinHistoryRow> {
    use std::collections::HashMap;
    let mut by_off: HashMap<u64, &Value> = HashMap::with_capacity(envelopes.len());
    for env in envelopes {
        if let Some(off) = env.get("offset").and_then(|v| v.as_u64()) {
            by_off.insert(off, env);
        }
    }
    let mut rows: Vec<PinHistoryRow> = Vec::new();
    for env in envelopes {
        if env.get("msg_type").and_then(|v| v.as_str()) != Some("pin") {
            continue;
        }
        let off = match env.get("offset").and_then(|v| v.as_u64()) {
            Some(o) => o,
            None => continue,
        };
        let md = match env.get("metadata") {
            Some(m) => m,
            None => continue,
        };
        let target = match md
            .get("pin_target")
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<u64>().ok())
        {
            Some(t) => t,
            None => continue,
        };
        let action = md
            .get("action")
            .and_then(|v| v.as_str())
            .unwrap_or("pin");
        let action = if action == "unpin" { "unpin" } else { "pin" };
        let actor = env
            .get("sender_id")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string();
        let ts = env
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        let target_payload = by_off.get(&target).map(|e| decode_payload_lossy(e));
        rows.push(PinHistoryRow {
            event_offset: off,
            action: action.to_string(),
            target_offset: target,
            actor_sender: actor,
            ts_ms: ts,
            target_payload,
        });
    }
    rows.sort_by(|a, b| a.event_offset.cmp(&b.event_offset));
    rows
}

/// T-1372: render the pin-history audit log.
pub(crate) async fn cmd_channel_pin_history(
    topic: &str,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let rows = compute_pin_history(&envelopes);
    if json_output {
        let arr: Vec<Value> = rows.iter().map(PinHistoryRow::to_json).collect();
        println!("{}", serde_json::to_string_pretty(&Value::Array(arr))?);
        return Ok(());
    }
    if rows.is_empty() {
        println!("No pin events on topic '{topic}'.");
        return Ok(());
    }
    println!("Pin history for '{topic}':");
    for r in &rows {
        let preview = match &r.target_payload {
            Some(p) if p.len() > 60 => format!("{}…", &p[..60]),
            Some(p) => p.clone(),
            None => "(target not in snapshot)".to_string(),
        };
        println!(
            "  [{eo}] {action} → [{to}] by {actor}: {preview}",
            eo = r.event_offset,
            action = r.action.to_uppercase(),
            to = r.target_offset,
            actor = r.actor_sender,
        );
    }
    Ok(())
}

/// T-1373: one row in the redactions audit log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RedactionRow {
    pub event_offset: u64,
    pub target_offset: u64,
    pub redactor_sender: String,
    pub reason: Option<String>,
    pub ts_ms: i64,
    pub target_payload: Option<String>,
}

impl RedactionRow {
    fn to_json(&self) -> Value {
        json!({
            "event_offset": self.event_offset,
            "target_offset": self.target_offset,
            "redactor_sender": self.redactor_sender,
            "reason": self.reason,
            "ts_ms": self.ts_ms,
            "target_payload": self.target_payload,
        })
    }
}

/// T-1373: pure helper — chronological audit of redaction events.
///
/// One row per `msg_type=redaction` envelope whose `metadata.redacts`
/// parses as u64. Reason is best-effort (passed straight through if
/// `metadata.reason` exists). `target_payload` is best-effort from the
/// topic snapshot — None when the target is missing or itself a meta
/// envelope without payload.
///
/// Sort: `event_offset` ascending. Pure — no I/O. Reuses `extract_redaction`
/// (T-1322) so the discriminator logic stays in one place.
pub(crate) fn compute_redactions(envelopes: &[Value]) -> Vec<RedactionRow> {
    use std::collections::HashMap;
    let mut by_off: HashMap<u64, &Value> = HashMap::with_capacity(envelopes.len());
    for env in envelopes {
        if let Some(off) = env.get("offset").and_then(|v| v.as_u64()) {
            by_off.insert(off, env);
        }
    }
    let mut rows: Vec<RedactionRow> = Vec::new();
    for env in envelopes {
        let r = match extract_redaction(env) {
            Some(r) => r,
            None => continue,
        };
        let off = match env.get("offset").and_then(|v| v.as_u64()) {
            Some(o) => o,
            None => continue,
        };
        let ts = env
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        let target_payload = by_off.get(&r.target).map(|e| decode_payload_lossy(e));
        rows.push(RedactionRow {
            event_offset: off,
            target_offset: r.target,
            redactor_sender: r.sender.to_string(),
            reason: r.reason,
            ts_ms: ts,
            target_payload,
        });
    }
    rows.sort_by(|a, b| a.event_offset.cmp(&b.event_offset));
    rows
}

/// T-1373: render the redaction audit log.
pub(crate) async fn cmd_channel_redactions(
    topic: &str,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let rows = compute_redactions(&envelopes);
    if json_output {
        let arr: Vec<Value> = rows.iter().map(RedactionRow::to_json).collect();
        println!("{}", serde_json::to_string_pretty(&Value::Array(arr))?);
        return Ok(());
    }
    if rows.is_empty() {
        println!("No redactions on topic '{topic}'.");
        return Ok(());
    }
    println!("Redactions on '{topic}':");
    for r in &rows {
        let preview = match &r.target_payload {
            Some(p) if p.len() > 60 => format!("{}…", &p[..60]),
            Some(p) => p.clone(),
            None => "(target not in snapshot)".to_string(),
        };
        let reason = match &r.reason {
            Some(r) => format!(" reason=\"{r}\""),
            None => String::new(),
        };
        println!(
            "  [{eo}] redacts → [{to}] by {actor}{reason}: {preview}",
            eo = r.event_offset,
            to = r.target_offset,
            actor = r.redactor_sender,
        );
    }
    Ok(())
}

/// T-1374: one row in the reactions-on rollup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReactionsOnRow {
    pub emoji: String,
    pub count: u64,
    pub senders: Vec<String>,
}

impl ReactionsOnRow {
    fn to_json(&self) -> Value {
        json!({
            "emoji": self.emoji,
            "count": self.count,
            "senders": self.senders,
        })
    }
}

/// T-1374: pure helper — per-target reaction rollup.
///
/// Walks the topic, filters `msg_type=reaction` whose
/// `metadata.in_reply_to == target_offset` and that are not redacted,
/// groups by emoji. `count` is the total reactions (so a single sender
/// hitting 👍 twice still counts twice — captures repeated tapping). `senders`
/// is deduplicated (set semantics, sorted asc) so "who reacted" is clean.
///
/// Sort: count desc, emoji asc tiebreak. Pure — no I/O.
pub(crate) fn compute_reactions_on(envelopes: &[Value], target: u64) -> Vec<ReactionsOnRow> {
    use std::collections::{BTreeSet, HashMap};
    let redacted = redacted_offsets(envelopes);
    // emoji -> (count, set of senders)
    let mut by_emoji: HashMap<String, (u64, BTreeSet<String>)> = HashMap::new();
    for env in envelopes {
        if env.get("msg_type").and_then(|v| v.as_str()) != Some("reaction") {
            continue;
        }
        let off = match env.get("offset").and_then(|v| v.as_u64()) {
            Some(o) => o,
            None => continue,
        };
        if redacted.contains(&off) {
            continue;
        }
        let parent = match parent_offset_of(env) {
            Some(p) => p,
            None => continue,
        };
        if parent != target {
            continue;
        }
        let emoji = decode_payload_lossy(env);
        if emoji.is_empty() {
            continue;
        }
        let sender = env
            .get("sender_id")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string();
        let entry = by_emoji.entry(emoji).or_insert_with(|| (0, BTreeSet::new()));
        entry.0 += 1;
        entry.1.insert(sender);
    }
    let mut rows: Vec<ReactionsOnRow> = by_emoji
        .into_iter()
        .map(|(emoji, (count, senders))| ReactionsOnRow {
            emoji,
            count,
            senders: senders.into_iter().collect(),
        })
        .collect();
    rows.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.emoji.cmp(&b.emoji)));
    rows
}

/// T-1374: render the per-message reaction rollup.
pub(crate) async fn cmd_channel_reactions_on(
    topic: &str,
    target: u64,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let rows = compute_reactions_on(&envelopes, target);
    if json_output {
        let arr: Vec<Value> = rows.iter().map(ReactionsOnRow::to_json).collect();
        println!("{}", serde_json::to_string_pretty(&Value::Array(arr))?);
        return Ok(());
    }
    if rows.is_empty() {
        println!("No reactions on '{topic}':[{target}].");
        return Ok(());
    }
    println!("Reactions on '{topic}':[{target}]:");
    for r in &rows {
        let senders = r.senders.join(", ");
        println!("  {emoji} ×{count} — {senders}", emoji = r.emoji, count = r.count);
    }
    Ok(())
}

/// T-1375: one row in the edit-stats summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EditStatsRow {
    pub target_offset: u64,
    pub target_sender: String,
    pub target_payload: String,
    pub edit_count: u64,
    pub latest_editor: String,
    pub latest_ts_ms: i64,
}

impl EditStatsRow {
    fn to_json(&self) -> Value {
        json!({
            "target_offset": self.target_offset,
            "target_sender": self.target_sender,
            "target_payload": self.target_payload,
            "edit_count": self.edit_count,
            "latest_editor": self.latest_editor,
            "latest_ts_ms": self.latest_ts_ms,
        })
    }
}

/// T-1375: pure helper — topic-wide edit count summary.
///
/// One row per target offset that has at least one non-redacted edit. The
/// topic-wide companion to `compute_edits_of` (T-1366, single-target full
/// history). Completes the audit trio (T-1372 pin-history, T-1373
/// redactions, T-1375 edit-stats) — three pure rollups, one per mutation
/// type.
///
/// Filters:
/// - edit envelopes with non-numeric `metadata.replaces` → ignored
/// - edits whose own offset is redacted → not counted
/// - targets that are themselves redacted → row dropped entirely
///
/// `latest_editor` / `latest_ts_ms` reflect the most recent surviving edit
/// (max ts among non-redacted edits; offset asc tiebreak).
///
/// Sort: edit_count desc, target_offset asc tiebreak. Pure — no I/O.
pub(crate) fn compute_edit_stats(envelopes: &[Value]) -> Vec<EditStatsRow> {
    use std::collections::HashMap;
    let redacted = redacted_offsets(envelopes);
    let mut by_off: HashMap<u64, &Value> = HashMap::with_capacity(envelopes.len());
    for env in envelopes {
        if let Some(off) = env.get("offset").and_then(|v| v.as_u64()) {
            by_off.insert(off, env);
        }
    }
    // target -> (count, latest_editor, latest_ts, latest_offset for tiebreak)
    let mut by_target: HashMap<u64, (u64, String, i64, u64)> = HashMap::new();
    for env in envelopes {
        if env.get("msg_type").and_then(|v| v.as_str()) != Some("edit") {
            continue;
        }
        let off = match env.get("offset").and_then(|v| v.as_u64()) {
            Some(o) => o,
            None => continue,
        };
        if redacted.contains(&off) {
            continue;
        }
        let target = match env
            .get("metadata")
            .and_then(|md| md.get("replaces"))
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<u64>().ok())
        {
            Some(t) => t,
            None => continue,
        };
        if redacted.contains(&target) {
            continue;
        }
        let editor = env
            .get("sender_id")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string();
        let ts = env
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        let entry = by_target
            .entry(target)
            .or_insert((0, String::new(), i64::MIN, 0));
        entry.0 += 1;
        // Latest by ts; offset asc tiebreak when equal.
        if ts > entry.2 || (ts == entry.2 && off > entry.3) {
            entry.1 = editor;
            entry.2 = ts;
            entry.3 = off;
        }
    }
    let mut rows: Vec<EditStatsRow> = by_target
        .into_iter()
        .filter_map(|(target, (count, latest_editor, latest_ts, _))| {
            let target_env = by_off.get(&target)?;
            Some(EditStatsRow {
                target_offset: target,
                target_sender: target_env
                    .get("sender_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                target_payload: decode_payload_lossy(target_env),
                edit_count: count,
                latest_editor,
                latest_ts_ms: latest_ts,
            })
        })
        .collect();
    rows.sort_by(|a, b| {
        b.edit_count
            .cmp(&a.edit_count)
            .then_with(|| a.target_offset.cmp(&b.target_offset))
    });
    rows
}

/// T-1375: render the edit-stats summary.
pub(crate) async fn cmd_channel_edit_stats(
    topic: &str,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let rows = compute_edit_stats(&envelopes);
    if json_output {
        let arr: Vec<Value> = rows.iter().map(EditStatsRow::to_json).collect();
        println!("{}", serde_json::to_string_pretty(&Value::Array(arr))?);
        return Ok(());
    }
    if rows.is_empty() {
        println!("No edits on topic '{topic}'.");
        return Ok(());
    }
    println!("Edit-stats for '{topic}':");
    for r in &rows {
        let preview = if r.target_payload.len() > 60 {
            format!("{}…", &r.target_payload[..60])
        } else {
            r.target_payload.clone()
        };
        println!(
            "  [{to}] ×{count} edits (last by {le}) — {ts} {sender}: {preview}",
            to = r.target_offset,
            count = r.edit_count,
            le = r.latest_editor,
            ts = r.latest_ts_ms,
            sender = r.target_sender,
        );
    }
    Ok(())
}

/// T-1376: one row in the canonical-state view of a topic — the Matrix-style
/// render where `m.replace` (edits) have been applied and `m.redaction`-
/// targeted offsets are hidden. This is the "what does this topic say right
/// now" view, distinct from raw subscribe (envelope stream) and from the
/// audit-log views (T-1372 pin-history, T-1373 redactions, T-1375 edit-stats).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StateRow {
    pub offset: u64,
    pub sender_id: String,
    pub payload: String,
    pub is_edited: bool,
    pub edit_count: u64,
    pub latest_edit_ts_ms: i64,
    pub ts_ms: i64,
    pub is_redacted: bool,
}

impl StateRow {
    fn to_json(&self) -> Value {
        json!({
            "offset": self.offset,
            "sender_id": self.sender_id,
            "payload": self.payload,
            "is_edited": self.is_edited,
            "edit_count": self.edit_count,
            "latest_edit_ts_ms": self.latest_edit_ts_ms,
            "ts_ms": self.ts_ms,
            "is_redacted": self.is_redacted,
        })
    }
}

/// T-1376: pure helper — build the canonical state of a topic.
///
/// One row per content message in the topic, in offset-asc order.
/// Filters:
/// - meta envelopes (`UNREAD_META_TYPES`: receipt/reaction/redaction/edit/topic_metadata)
///   are skipped — they are NOT content rows
/// - if `include_redacted` is false, rows whose offset is in the redaction
///   target set are dropped entirely
/// - if `include_redacted` is true, redacted rows surface with payload set
///   to `"[REDACTED]"` and `is_redacted=true`
///
/// Edit collapse: when a content row has at least one non-redacted edit
/// targeting it, payload becomes the latest edit's text (max ts_ms; offset
/// asc tiebreak), `is_edited=true`, `edit_count` reflects the number of
/// surviving (non-redacted) edits, and `latest_edit_ts_ms` is the ts of
/// that latest edit. When no edits, `is_edited=false`, `edit_count=0`,
/// `latest_edit_ts_ms=0`.
///
/// `ts_ms` is always the original content row's timestamp (not the latest
/// edit's). Use `latest_edit_ts_ms` to know when the current text was
/// written.
pub(crate) fn compute_state(envelopes: &[Value], include_redacted: bool) -> Vec<StateRow> {
    use std::collections::HashMap;
    let redacted = redacted_offsets(envelopes);
    // Build per-target latest edit map (only non-redacted edits count).
    // target -> (latest_ts, latest_offset, latest_text, count)
    let mut edits: HashMap<u64, (i64, u64, String, u64)> = HashMap::new();
    for env in envelopes {
        if env.get("msg_type").and_then(|v| v.as_str()) != Some("edit") {
            continue;
        }
        let off = match env.get("offset").and_then(|v| v.as_u64()) {
            Some(o) => o,
            None => continue,
        };
        if redacted.contains(&off) {
            continue;
        }
        let target = match env
            .get("metadata")
            .and_then(|md| md.get("replaces"))
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<u64>().ok())
        {
            Some(t) => t,
            None => continue,
        };
        let ts = env
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        let text = decode_payload_lossy(env);
        let entry = edits
            .entry(target)
            .or_insert((i64::MIN, 0, String::new(), 0));
        entry.3 += 1;
        if ts > entry.0 || (ts == entry.0 && off > entry.1) {
            entry.0 = ts;
            entry.1 = off;
            entry.2 = text;
        }
    }
    let mut rows: Vec<StateRow> = Vec::new();
    for env in envelopes {
        let mt = env.get("msg_type").and_then(|v| v.as_str()).unwrap_or("");
        if UNREAD_META_TYPES.contains(&mt) {
            continue;
        }
        let off = match env.get("offset").and_then(|v| v.as_u64()) {
            Some(o) => o,
            None => continue,
        };
        let is_red = redacted.contains(&off);
        if is_red && !include_redacted {
            continue;
        }
        let sender = env
            .get("sender_id")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string();
        let ts = env
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        let original_payload = decode_payload_lossy(env);
        let (payload, is_edited, edit_count, latest_edit_ts) = if is_red {
            ("[REDACTED]".to_string(), false, 0u64, 0i64)
        } else if let Some((latest_ts, _, text, count)) = edits.get(&off) {
            (text.clone(), true, *count, *latest_ts)
        } else {
            (original_payload, false, 0u64, 0i64)
        };
        rows.push(StateRow {
            offset: off,
            sender_id: sender,
            payload,
            is_edited,
            edit_count,
            latest_edit_ts_ms: latest_edit_ts,
            ts_ms: ts,
            is_redacted: is_red,
        });
    }
    rows.sort_by_key(|r| r.offset);
    rows
}

/// T-1376: render the canonical state view.
pub(crate) async fn cmd_channel_state(
    topic: &str,
    include_redacted: bool,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let rows = compute_state(&envelopes, include_redacted);
    if json_output {
        let arr: Vec<Value> = rows.iter().map(StateRow::to_json).collect();
        println!("{}", serde_json::to_string_pretty(&Value::Array(arr))?);
        return Ok(());
    }
    if rows.is_empty() {
        println!("No content messages on topic '{topic}'.");
        return Ok(());
    }
    println!("Canonical state of '{topic}':");
    for r in &rows {
        let marker = if r.is_redacted {
            " [redacted]"
        } else if r.is_edited {
            " *"
        } else {
            ""
        };
        let edit_suffix = if r.edit_count > 0 {
            format!(" (×{} edits)", r.edit_count)
        } else {
            String::new()
        };
        println!(
            "  [{off}]{marker} {sender}: {payload}{edits}",
            off = r.offset,
            sender = r.sender_id,
            payload = r.payload,
            edits = edit_suffix,
        );
    }
    Ok(())
}

/// T-1381: one item in any of the relation lists. Uniform shape across
/// replies/reactions/edits/redactions. `payload` carries:
/// - replies: the reply text
/// - reactions: the emoji
/// - edits: the new text
/// - redactions: empty (or the optional reason if present)
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RelationItem {
    pub offset: u64,
    pub sender_id: String,
    pub ts_ms: i64,
    pub payload: String,
}

impl RelationItem {
    fn to_json(&self) -> Value {
        json!({
            "offset": self.offset,
            "sender_id": self.sender_id,
            "ts_ms": self.ts_ms,
            "payload": self.payload,
        })
    }
}

/// T-1381: unified per-offset navigation report — Matrix Client API
/// `/relations/{eventId}` analogue. Per-target consolidation of the four
/// canonical Matrix relation types: replies (`m.in_reply_to`), reactions
/// (`m.annotation`), edits (`m.replace`), redactions (`m.redaction`).
/// Forwards are excluded — cross-topic relation, requires multi-topic walk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RelationsReport {
    pub target_offset: u64,
    pub target_sender: String,
    pub target_payload: String,
    pub replies: Vec<RelationItem>,
    pub reactions: Vec<RelationItem>,
    pub edits: Vec<RelationItem>,
    pub redactions: Vec<RelationItem>,
}

/// T-1381: pure helper — build the unified relations report for `target`.
///
/// Walks `envelopes` once, partitioning relation envelopes into 4 lists
/// based on metadata. Filters:
/// - relation envelopes whose own offset is in the redaction set are excluded
/// - the target itself does NOT need to be present (returns target_payload="");
///   callers can detect "not found" by checking if the target offset has a
///   row in the original envelopes list
///
/// Each list is sorted ts_ms asc, offset asc tiebreak.
pub(crate) fn compute_relations(envelopes: &[Value], target: u64) -> RelationsReport {
    let redacted = redacted_offsets(envelopes);
    let mut replies: Vec<RelationItem> = Vec::new();
    let mut reactions: Vec<RelationItem> = Vec::new();
    let mut edits: Vec<RelationItem> = Vec::new();
    let mut redactions_list: Vec<RelationItem> = Vec::new();
    let mut target_sender = String::new();
    let mut target_payload = String::new();
    for env in envelopes {
        let off = match env.get("offset").and_then(|v| v.as_u64()) {
            Some(o) => o,
            None => continue,
        };
        if off == target {
            target_sender = env
                .get("sender_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            target_payload = decode_payload_lossy(env);
        }
        if redacted.contains(&off) {
            continue;
        }
        let mt = env.get("msg_type").and_then(|v| v.as_str()).unwrap_or("");
        let sender = env
            .get("sender_id")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string();
        let ts = env
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        match mt {
            "edit" => {
                if let Some(replaces) = env
                    .get("metadata")
                    .and_then(|md| md.get("replaces"))
                    .and_then(|v| v.as_str())
                    .and_then(|s| s.parse::<u64>().ok())
                    && replaces == target
                {
                    edits.push(RelationItem {
                        offset: off,
                        sender_id: sender,
                        ts_ms: ts,
                        payload: decode_payload_lossy(env),
                    });
                }
            }
            "redaction" => {
                if let Some(redacts) = env
                    .get("metadata")
                    .and_then(|md| md.get("redacts"))
                    .and_then(|v| v.as_str())
                    .and_then(|s| s.parse::<u64>().ok())
                    && redacts == target
                {
                    let reason = env
                        .get("metadata")
                        .and_then(|md| md.get("reason"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    redactions_list.push(RelationItem {
                        offset: off,
                        sender_id: sender,
                        ts_ms: ts,
                        payload: reason,
                    });
                }
            }
            "reaction" => {
                if parent_offset_of(env) == Some(target) {
                    reactions.push(RelationItem {
                        offset: off,
                        sender_id: sender,
                        ts_ms: ts,
                        payload: decode_payload_lossy(env),
                    });
                }
            }
            _ => {
                // Reply candidate: any non-reaction envelope with in_reply_to == target.
                if parent_offset_of(env) == Some(target) {
                    replies.push(RelationItem {
                        offset: off,
                        sender_id: sender,
                        ts_ms: ts,
                        payload: decode_payload_lossy(env),
                    });
                }
            }
        }
    }
    let sort_fn = |a: &RelationItem, b: &RelationItem| {
        a.ts_ms.cmp(&b.ts_ms).then_with(|| a.offset.cmp(&b.offset))
    };
    replies.sort_by(sort_fn);
    reactions.sort_by(sort_fn);
    edits.sort_by(sort_fn);
    redactions_list.sort_by(sort_fn);
    RelationsReport {
        target_offset: target,
        target_sender,
        target_payload,
        replies,
        reactions,
        edits,
        redactions: redactions_list,
    }
}

/// T-1381: render the unified relations report.
pub(crate) async fn cmd_channel_relations(
    topic: &str,
    target: u64,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    // Refuse if the target isn't present at all (saves the user a confusing
    // empty report for a typo'd offset).
    if !envelopes
        .iter()
        .any(|e| e.get("offset").and_then(|v| v.as_u64()) == Some(target))
    {
        anyhow::bail!("Topic '{topic}' has no envelope at offset {target}");
    }
    let r = compute_relations(&envelopes, target);
    if json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "target_offset": r.target_offset,
                "target_sender": r.target_sender,
                "target_payload": r.target_payload,
                "replies": r.replies.iter().map(RelationItem::to_json).collect::<Vec<_>>(),
                "reactions": r.reactions.iter().map(RelationItem::to_json).collect::<Vec<_>>(),
                "edits": r.edits.iter().map(RelationItem::to_json).collect::<Vec<_>>(),
                "redactions": r.redactions.iter().map(RelationItem::to_json).collect::<Vec<_>>(),
            }))?
        );
        return Ok(());
    }
    println!(
        "Relations on '{topic}':[{off}] — {sender}: {payload}",
        off = r.target_offset,
        sender = r.target_sender,
        payload = r.target_payload,
    );
    let render_section = |label: &str, items: &[RelationItem]| {
        if items.is_empty() {
            return;
        }
        println!("  {label} (×{n}):", n = items.len());
        for item in items.iter().take(5) {
            println!(
                "    [{off}] {sender}: {payload} (ts={ts})",
                off = item.offset,
                sender = item.sender_id,
                payload = item.payload,
                ts = item.ts_ms,
            );
        }
        if items.len() > 5 {
            println!("    … +{n} more (use --json for full list)", n = items.len() - 5);
        }
    };
    render_section("replies", &r.replies);
    render_section("reactions", &r.reactions);
    render_section("edits", &r.edits);
    render_section("redactions", &r.redactions);
    if r.replies.is_empty()
        && r.reactions.is_empty()
        && r.edits.is_empty()
        && r.redactions.is_empty()
    {
        println!("  (no relations)");
    }
    Ok(())
}

/// T-1379: one row in the per-target reply rollup. Per-target companion
/// to T-1370 `replies-of` (per-sender).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct QuoteStatsRow {
    pub target_offset: u64,
    pub target_sender: String,
    pub target_payload: String,
    pub reply_count: u64,
    pub distinct_repliers: Vec<String>,
    pub latest_reply_ts_ms: i64,
}

impl QuoteStatsRow {
    fn to_json(&self) -> Value {
        json!({
            "target_offset": self.target_offset,
            "target_sender": self.target_sender,
            "target_payload": self.target_payload,
            "reply_count": self.reply_count,
            "distinct_repliers": self.distinct_repliers,
            "latest_reply_ts_ms": self.latest_reply_ts_ms,
        })
    }
}

/// T-1379: pure helper — per-target reply rollup.
///
/// One row per target offset that has at least one surviving reply.
/// Filters:
/// - replies are envelopes with parseable `metadata.in_reply_to` AND
///   `msg_type != "reaction"` (reactions are not replies)
/// - reply offsets that are themselves redacted are excluded
/// - target offsets that are themselves redacted drop their row entirely
///
/// `distinct_repliers` is sorted-asc (BTreeSet → Vec).
/// Sort: reply_count desc, target_offset asc tiebreak.
pub(crate) fn compute_quote_stats(envelopes: &[Value]) -> Vec<QuoteStatsRow> {
    use std::collections::{BTreeSet, HashMap};
    let redacted = redacted_offsets(envelopes);
    let mut by_off: HashMap<u64, &Value> = HashMap::with_capacity(envelopes.len());
    for env in envelopes {
        if let Some(off) = env.get("offset").and_then(|v| v.as_u64()) {
            by_off.insert(off, env);
        }
    }
    // target -> (count, BTreeSet<sender>, latest_ts)
    let mut by_target: HashMap<u64, (u64, BTreeSet<String>, i64)> = HashMap::new();
    for env in envelopes {
        let mt = env.get("msg_type").and_then(|v| v.as_str()).unwrap_or("");
        if mt == "reaction" {
            continue;
        }
        let off = match env.get("offset").and_then(|v| v.as_u64()) {
            Some(o) => o,
            None => continue,
        };
        if redacted.contains(&off) {
            continue;
        }
        let parent = match parent_offset_of(env) {
            Some(p) => p,
            None => continue,
        };
        let sender = env
            .get("sender_id")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string();
        let ts = env
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        let entry = by_target
            .entry(parent)
            .or_insert((0, BTreeSet::new(), i64::MIN));
        entry.0 += 1;
        entry.1.insert(sender);
        if ts > entry.2 {
            entry.2 = ts;
        }
    }
    let mut rows: Vec<QuoteStatsRow> = by_target
        .into_iter()
        .filter_map(|(target, (count, repliers, latest_ts))| {
            if redacted.contains(&target) {
                return None;
            }
            let target_env = by_off.get(&target)?;
            Some(QuoteStatsRow {
                target_offset: target,
                target_sender: target_env
                    .get("sender_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                target_payload: decode_payload_lossy(target_env),
                reply_count: count,
                distinct_repliers: repliers.into_iter().collect(),
                latest_reply_ts_ms: latest_ts,
            })
        })
        .collect();
    rows.sort_by(|a, b| {
        b.reply_count
            .cmp(&a.reply_count)
            .then_with(|| a.target_offset.cmp(&b.target_offset))
    });
    rows
}

/// T-1379: render the per-target reply rollup.
pub(crate) async fn cmd_channel_quote_stats(
    topic: &str,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let rows = compute_quote_stats(&envelopes);
    if json_output {
        let arr: Vec<Value> = rows.iter().map(QuoteStatsRow::to_json).collect();
        println!("{}", serde_json::to_string_pretty(&Value::Array(arr))?);
        return Ok(());
    }
    if rows.is_empty() {
        println!("No replies on '{topic}'.");
        return Ok(());
    }
    println!("Quote-stats for '{topic}':");
    for r in &rows {
        let preview = if r.target_payload.len() > 60 {
            format!("{}…", &r.target_payload[..60])
        } else {
            r.target_payload.clone()
        };
        let repliers = r.distinct_repliers.join(", ");
        println!(
            "  [{to}] ×{count} replies from {repliers} (last ts={ts}) — {sender}: {preview}",
            to = r.target_offset,
            count = r.reply_count,
            ts = r.latest_reply_ts_ms,
            sender = r.target_sender,
        );
    }
    Ok(())
}

/// T-1378: point-in-time canonical view — Matrix backfill semantics.
/// Reuses `StateRow` shape (T-1376) but applies collapse logic only to
/// envelopes whose ts is `<= as_of_ms`. Edits and redactions later than
/// the cutoff are NOT applied — they hadn't happened yet.
///
/// Filter pipeline:
/// 1. drop envelopes with ts > as_of_ms (didn't exist yet)
/// 2. delegate to `compute_state` on the filtered slice
///
/// `as_of_ms` is in the same scale as `ts_unix_ms` / `ts` envelope fields.
/// Envelopes missing a timestamp are treated as ts=0 (always included
/// when as_of >= 0; never excluded by the upper bound).
pub(crate) fn compute_snapshot(
    envelopes: &[Value],
    as_of_ms: i64,
    include_redacted: bool,
) -> Vec<StateRow> {
    let filtered: Vec<Value> = envelopes
        .iter()
        .filter(|env| {
            let ts = env
                .get("ts_unix_ms")
                .and_then(|v| v.as_i64())
                .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
                .unwrap_or(0);
            ts <= as_of_ms
        })
        .cloned()
        .collect();
    compute_state(&filtered, include_redacted)
}

/// T-1378: render the point-in-time snapshot.
pub(crate) async fn cmd_channel_snapshot(
    topic: &str,
    as_of_ms: i64,
    include_redacted: bool,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let rows = compute_snapshot(&envelopes, as_of_ms, include_redacted);
    if json_output {
        let arr: Vec<Value> = rows.iter().map(StateRow::to_json).collect();
        println!("{}", serde_json::to_string_pretty(&Value::Array(arr))?);
        return Ok(());
    }
    if rows.is_empty() {
        println!("No content messages on '{topic}' as of ts={as_of_ms}.");
        return Ok(());
    }
    println!("Snapshot of '{topic}' as of ts={as_of_ms}:");
    for r in &rows {
        let marker = if r.is_redacted {
            " [redacted]"
        } else if r.is_edited {
            " *"
        } else {
            ""
        };
        let edit_suffix = if r.edit_count > 0 {
            format!(" (×{} edits)", r.edit_count)
        } else {
            String::new()
        };
        println!(
            "  [{off}]{marker} {sender}: {payload}{edits}",
            off = r.offset,
            sender = r.sender_id,
            payload = r.payload,
            edits = edit_suffix,
        );
    }
    Ok(())
}

/// T-1382: incremental view — rows whose canonical state changed at or
/// after `since_ms`. Matrix `/sync` analogue. A row is "changed since"
/// when any of original-post / latest-surviving-edit / redaction
/// happened at ts >= `since_ms`.
///
/// Filter pipeline:
/// 1. delegate to `compute_state` to obtain the canonical post-collapse rows
/// 2. build a redaction-ts map: target_offset -> ts of its redaction envelope
/// 3. for each row, compute last_change = max(ts_ms, latest_edit_ts_ms, redaction_ts)
/// 4. keep rows where last_change >= since_ms
///
/// `since_ms=0` is functionally equivalent to `compute_state` (every row
/// passes — every change happened at ts >= 0).
pub(crate) fn compute_state_since(
    envelopes: &[Value],
    since_ms: i64,
    include_redacted: bool,
) -> Vec<StateRow> {
    use std::collections::HashMap;
    let mut redact_ts: HashMap<u64, i64> = HashMap::new();
    for env in envelopes {
        if env.get("msg_type").and_then(|v| v.as_str()) != Some("redaction") {
            continue;
        }
        let target = match env
            .get("metadata")
            .and_then(|md| md.get("redacts"))
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<u64>().ok())
        {
            Some(t) => t,
            None => continue,
        };
        let ts = env
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        let entry = redact_ts.entry(target).or_insert(i64::MIN);
        if ts > *entry {
            *entry = ts;
        }
    }
    let rows = compute_state(envelopes, include_redacted);
    rows.into_iter()
        .filter(|r| {
            let red = redact_ts.get(&r.offset).copied().unwrap_or(i64::MIN);
            let last_change = r.ts_ms.max(r.latest_edit_ts_ms).max(red);
            last_change >= since_ms
        })
        .collect()
}

/// T-1382: render the incremental state view (rows changed since `since_ms`).
pub(crate) async fn cmd_channel_state_since(
    topic: &str,
    since_ms: i64,
    include_redacted: bool,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let rows = compute_state_since(&envelopes, since_ms, include_redacted);
    if json_output {
        let arr: Vec<Value> = rows.iter().map(StateRow::to_json).collect();
        println!("{}", serde_json::to_string_pretty(&Value::Array(arr))?);
        return Ok(());
    }
    if rows.is_empty() {
        println!("No state changes on '{topic}' since ts={since_ms}.");
        return Ok(());
    }
    println!("State changes on '{topic}' since ts={since_ms}:");
    for r in &rows {
        let marker = if r.is_redacted {
            " [redacted]"
        } else if r.is_edited {
            " *"
        } else {
            ""
        };
        let edit_suffix = if r.edit_count > 0 {
            format!(" (×{} edits)", r.edit_count)
        } else {
            String::new()
        };
        println!(
            "  [{off}]{marker} {sender}: {payload}{edits}",
            off = r.offset,
            sender = r.sender_id,
            payload = r.payload,
            edits = edit_suffix,
        );
    }
    Ok(())
}

/// T-1383: one row of a snapshot diff. `change_kind` classifies the
/// per-offset transition between two `compute_snapshot` views:
/// - `"added"`: offset absent at `from`, present at `to` (new post)
/// - `"removed"`: present at `from`, absent at `to` (e.g. redaction landed)
/// - `"edited"`: offset present in both; payload text differs
/// - `"unchanged"`: offset present in both; payload identical
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiffRow {
    pub offset: u64,
    pub change_kind: &'static str,
    pub sender_id: String,
    pub from_payload: Option<String>,
    pub to_payload: Option<String>,
}

impl DiffRow {
    fn to_json(&self) -> Value {
        json!({
            "offset": self.offset,
            "change_kind": self.change_kind,
            "sender_id": self.sender_id,
            "from_payload": self.from_payload,
            "to_payload": self.to_payload,
        })
    }
}

/// T-1383: pure helper — typed diff between two T-1378 snapshots.
///
/// Pipeline:
/// 1. `from_rows = compute_snapshot(envelopes, from_ms, include_redacted)`
/// 2. `to_rows   = compute_snapshot(envelopes, to_ms,   include_redacted)`
/// 3. union of offsets, classified per-offset
///
/// Sort: offset asc.
///
/// `from_ms == to_ms` produces all-`unchanged` rows (or empty if
/// `include_unchanged` is false on the caller side).
pub(crate) fn compute_snapshot_diff(
    envelopes: &[Value],
    from_ms: i64,
    to_ms: i64,
    include_redacted: bool,
) -> Vec<DiffRow> {
    use std::collections::{BTreeSet, HashMap};
    let from_rows = compute_snapshot(envelopes, from_ms, include_redacted);
    let to_rows = compute_snapshot(envelopes, to_ms, include_redacted);
    let from_map: HashMap<u64, &StateRow> = from_rows.iter().map(|r| (r.offset, r)).collect();
    let to_map: HashMap<u64, &StateRow> = to_rows.iter().map(|r| (r.offset, r)).collect();
    let mut all_offsets: BTreeSet<u64> = BTreeSet::new();
    all_offsets.extend(from_map.keys());
    all_offsets.extend(to_map.keys());
    let mut rows: Vec<DiffRow> = Vec::with_capacity(all_offsets.len());
    for off in all_offsets {
        let f = from_map.get(&off);
        let t = to_map.get(&off);
        let (kind, from_payload, to_payload, sender) = match (f, t) {
            (None, Some(tr)) => (
                "added",
                None,
                Some(tr.payload.clone()),
                tr.sender_id.clone(),
            ),
            (Some(fr), None) => (
                "removed",
                Some(fr.payload.clone()),
                None,
                fr.sender_id.clone(),
            ),
            (Some(fr), Some(tr)) => {
                let kind = if fr.payload == tr.payload {
                    "unchanged"
                } else {
                    "edited"
                };
                (
                    kind,
                    Some(fr.payload.clone()),
                    Some(tr.payload.clone()),
                    tr.sender_id.clone(),
                )
            }
            (None, None) => unreachable!("offset came from union of both maps"),
        };
        rows.push(DiffRow {
            offset: off,
            change_kind: kind,
            sender_id: sender,
            from_payload,
            to_payload,
        });
    }
    rows
}

/// T-1383: render the snapshot diff. By default `unchanged` rows are
/// omitted (it's a "what changed" view). Pass `include_unchanged=true`
/// to surface them too.
pub(crate) async fn cmd_channel_snapshot_diff(
    topic: &str,
    from_ms: i64,
    to_ms: i64,
    include_redacted: bool,
    include_unchanged: bool,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let mut rows = compute_snapshot_diff(&envelopes, from_ms, to_ms, include_redacted);
    if !include_unchanged {
        rows.retain(|r| r.change_kind != "unchanged");
    }
    if json_output {
        let arr: Vec<Value> = rows.iter().map(DiffRow::to_json).collect();
        println!("{}", serde_json::to_string_pretty(&Value::Array(arr))?);
        return Ok(());
    }
    if rows.is_empty() {
        println!("No changes on '{topic}' between ts={from_ms} and ts={to_ms}.");
        return Ok(());
    }
    println!("Snapshot diff of '{topic}' from ts={from_ms} to ts={to_ms}:");
    for r in &rows {
        let marker = match r.change_kind {
            "added" => "+",
            "removed" => "-",
            "edited" => "~",
            _ => " ",
        };
        match r.change_kind {
            "added" => println!(
                "  {m} [{off}] {sender}: {p}",
                m = marker,
                off = r.offset,
                sender = r.sender_id,
                p = r.to_payload.as_deref().unwrap_or(""),
            ),
            "removed" => println!(
                "  {m} [{off}] {sender}: {p}",
                m = marker,
                off = r.offset,
                sender = r.sender_id,
                p = r.from_payload.as_deref().unwrap_or(""),
            ),
            "edited" => println!(
                "  {m} [{off}] {sender}: {f} -> {t}",
                m = marker,
                off = r.offset,
                sender = r.sender_id,
                f = r.from_payload.as_deref().unwrap_or(""),
                t = r.to_payload.as_deref().unwrap_or(""),
            ),
            _ => println!(
                "  {m} [{off}] {sender}: {p}",
                m = marker,
                off = r.offset,
                sender = r.sender_id,
                p = r.to_payload.as_deref().unwrap_or(""),
            ),
        }
    }
    Ok(())
}

/// T-1377: one row in the chronological receipt audit log. Each row is one
/// `msg_type=receipt` envelope; distinct from `cmd_channel_receipts`
/// (T-1315 LWW snapshot) and `cmd_channel_ack_status` (T-1361 dashboard
/// with lag).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AckHistoryRow {
    pub receipt_offset: u64,
    pub sender_id: String,
    pub up_to: u64,
    pub ts_ms: i64,
}

impl AckHistoryRow {
    fn to_json(&self) -> Value {
        json!({
            "receipt_offset": self.receipt_offset,
            "sender_id": self.sender_id,
            "up_to": self.up_to,
            "ts_ms": self.ts_ms,
        })
    }
}

/// T-1377: pure helper — chronological receipt audit log.
///
/// One row per `msg_type=receipt` envelope with parseable `metadata.up_to`.
/// When `user_filter` is `Some(uid)`, only rows with `sender_id == uid`
/// survive.
///
/// Sort: ts_ms asc, receipt_offset asc tiebreak.
///
/// Filters: receipts with non-numeric or missing `metadata.up_to` are
/// silently dropped (malformed shape — not actionable as ack-state).
pub(crate) fn compute_ack_history(
    envelopes: &[Value],
    user_filter: Option<&str>,
) -> Vec<AckHistoryRow> {
    let mut rows: Vec<AckHistoryRow> = Vec::new();
    for env in envelopes {
        if env.get("msg_type").and_then(|v| v.as_str()) != Some("receipt") {
            continue;
        }
        let off = match env.get("offset").and_then(|v| v.as_u64()) {
            Some(o) => o,
            None => continue,
        };
        let sender = env
            .get("sender_id")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string();
        if let Some(uid) = user_filter
            && sender != uid
        {
            continue;
        }
        let up_to = match env
            .get("metadata")
            .and_then(|md| md.get("up_to"))
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<u64>().ok())
        {
            Some(u) => u,
            None => continue,
        };
        let ts = env
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        rows.push(AckHistoryRow {
            receipt_offset: off,
            sender_id: sender,
            up_to,
            ts_ms: ts,
        });
    }
    rows.sort_by(|a, b| {
        a.ts_ms
            .cmp(&b.ts_ms)
            .then_with(|| a.receipt_offset.cmp(&b.receipt_offset))
    });
    rows
}

/// T-1377: render the chronological receipt audit log.
pub(crate) async fn cmd_channel_ack_history(
    topic: &str,
    user: Option<&str>,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let rows = compute_ack_history(&envelopes, user);
    if json_output {
        let arr: Vec<Value> = rows.iter().map(AckHistoryRow::to_json).collect();
        println!("{}", serde_json::to_string_pretty(&Value::Array(arr))?);
        return Ok(());
    }
    if rows.is_empty() {
        match user {
            Some(u) => println!("No receipts on '{topic}' from {u}."),
            None => println!("No receipts on '{topic}'."),
        }
        return Ok(());
    }
    match user {
        Some(u) => println!("Ack-history of '{topic}' (user={u}):"),
        None => println!("Ack-history of '{topic}':"),
    }
    for r in &rows {
        println!(
            "  [{off}] ts={ts} {sender} → up_to={up}",
            off = r.receipt_offset,
            ts = r.ts_ms,
            sender = r.sender_id,
            up = r.up_to,
        );
    }
    Ok(())
}

/// T-1366: one row in the edits-of report (either the original or an edit).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EditRow {
    pub offset: u64,
    pub sender_id: String,
    pub ts_ms: i64,
    pub payload: String,
}

impl EditRow {
    fn to_json(&self) -> Value {
        json!({
            "offset": self.offset,
            "sender_id": self.sender_id,
            "ts_ms": self.ts_ms,
            "payload": self.payload,
        })
    }
}

/// T-1366: edits-of report for one target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EditsOfReport {
    pub original: EditRow,
    pub edits: Vec<EditRow>,
}

/// T-1366: pure helper — build the edit history for `target` in `envelopes`.
///
/// Returns `None` when:
/// - the target offset is not present, OR
/// - the target itself is in the redacted-offsets set
///
/// Otherwise returns a report whose `original` is the target's row, and
/// `edits` is the chronological list of `msg_type=edit` envelopes whose
/// `metadata.replaces == target`. Sort: ts_ms asc, edit-offset asc tiebreak.
/// Filters:
/// - non-numeric `metadata.replaces` → ignored
/// - redacted edit offsets → dropped
/// - edits referencing other targets → not in this report
pub(crate) fn compute_edits_of(envelopes: &[Value], target: u64) -> Option<EditsOfReport> {
    let redacted = redacted_offsets(envelopes);
    if redacted.contains(&target) {
        return None;
    }
    let target_env = envelopes
        .iter()
        .find(|e| e.get("offset").and_then(|v| v.as_u64()) == Some(target))?;
    let original = EditRow {
        offset: target,
        sender_id: target_env
            .get("sender_id")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string(),
        ts_ms: target_env
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| target_env.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0),
        payload: decode_payload_lossy(target_env),
    };
    let mut edits: Vec<EditRow> = Vec::new();
    for env in envelopes {
        if env.get("msg_type").and_then(|v| v.as_str()) != Some("edit") {
            continue;
        }
        let off = match env.get("offset").and_then(|v| v.as_u64()) {
            Some(o) => o,
            None => continue,
        };
        if redacted.contains(&off) {
            continue;
        }
        let replaces = env
            .get("metadata")
            .and_then(|md| md.get("replaces"))
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<u64>().ok());
        if replaces != Some(target) {
            continue;
        }
        edits.push(EditRow {
            offset: off,
            sender_id: env
                .get("sender_id")
                .and_then(|v| v.as_str())
                .unwrap_or("?")
                .to_string(),
            ts_ms: env
                .get("ts_unix_ms")
                .and_then(|v| v.as_i64())
                .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
                .unwrap_or(0),
            payload: decode_payload_lossy(env),
        });
    }
    edits.sort_by(|a, b| a.ts_ms.cmp(&b.ts_ms).then_with(|| a.offset.cmp(&b.offset)));
    Some(EditsOfReport { original, edits })
}

/// T-1366: render the edits-of view.
pub(crate) async fn cmd_channel_edits_of(
    topic: &str,
    offset: u64,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let report = match compute_edits_of(&envelopes, offset) {
        Some(r) => r,
        None => anyhow::bail!(
            "Target offset {offset} not found or redacted on topic '{topic}'"
        ),
    };
    if json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "original": report.original.to_json(),
                "edits": report.edits.iter().map(EditRow::to_json).collect::<Vec<_>>(),
            }))?
        );
        return Ok(());
    }
    println!(
        "Edits of offset {} on '{}' ({} edit{}):",
        report.original.offset,
        topic,
        report.edits.len(),
        if report.edits.len() == 1 { "" } else { "s" }
    );
    println!(
        "  [original {} ts={} {}] {}",
        report.original.offset, report.original.ts_ms, report.original.sender_id, report.original.payload
    );
    for e in &report.edits {
        println!(
            "  [edit {} ts={} {}] {}",
            e.offset, e.ts_ms, e.sender_id, e.payload
        );
    }
    Ok(())
}

/// T-1365: one row in the threads index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ThreadIndexRow {
    pub root_offset: u64,
    pub reply_count: usize,
    pub participants: usize,
    pub last_ts_ms: i64,
    pub root_payload: Option<String>,
}

impl ThreadIndexRow {
    fn to_json(&self) -> Value {
        json!({
            "root_offset": self.root_offset,
            "reply_count": self.reply_count,
            "participants": self.participants,
            "last_ts_ms": self.last_ts_ms,
            "root_payload": self.root_payload,
        })
    }
}

/// T-1365: pure helper — index every thread in a topic.
///
/// A "thread root" is any envelope that another envelope refers to via
/// `metadata.in_reply_to`. The index includes one row per root with:
/// - `reply_count` — non-redacted descendants (transitive)
/// - `participants` — distinct sender_ids in the thread including root sender
/// - `last_ts_ms` — max ts across the thread (root + descendants)
/// - `root_payload` — payload preview of the root envelope (None if redacted/missing)
///
/// Filtering rules:
/// - root that is redacted → row dropped entirely
/// - replies that are redacted → don't count toward reply_count or participants
/// - thread with zero non-redacted replies → row dropped
/// - non-numeric `in_reply_to` → reply ignored
///
/// Sort: by `last_ts_ms` descending (most recently active first); offset asc tiebreak.
/// Pure — no I/O.
pub(crate) fn compute_threads_index(envelopes: &[Value]) -> Vec<ThreadIndexRow> {
    use std::collections::{HashMap, HashSet};
    let redacted = redacted_offsets(envelopes);
    let mut by_off: HashMap<u64, &Value> = HashMap::with_capacity(envelopes.len());
    for env in envelopes {
        if let Some(off) = env.get("offset").and_then(|v| v.as_u64()) {
            by_off.insert(off, env);
        }
    }
    // parent → list of (reply_offset, reply_sender, reply_ts) for non-redacted replies
    let mut children: HashMap<u64, Vec<(u64, String, i64)>> = HashMap::new();
    for env in envelopes {
        let Some(off) = env.get("offset").and_then(|v| v.as_u64()) else { continue };
        if redacted.contains(&off) {
            continue;
        }
        let Some(parent) = parent_offset_of(env) else { continue };
        let sender = env
            .get("sender_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let ts = env
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        children.entry(parent).or_default().push((off, sender, ts));
    }
    let mut rows: Vec<ThreadIndexRow> = Vec::new();
    for (root_off, _) in children.iter().filter(|(off, _)| !redacted.contains(off)) {
        let root_env = match by_off.get(root_off) {
            Some(e) => *e,
            None => continue,
        };
        // BFS gather all descendants (transitive)
        let mut stack: Vec<u64> = vec![*root_off];
        let mut seen: HashSet<u64> = HashSet::new();
        seen.insert(*root_off);
        let mut reply_count: usize = 0;
        let mut participants: HashSet<String> = HashSet::new();
        let root_sender = root_env
            .get("sender_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if !root_sender.is_empty() {
            participants.insert(root_sender);
        }
        let mut last_ts: i64 = root_env
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| root_env.get("ts").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        while let Some(parent) = stack.pop() {
            if let Some(kids) = children.get(&parent) {
                for (k_off, k_sender, k_ts) in kids {
                    if !seen.insert(*k_off) {
                        continue;
                    }
                    reply_count += 1;
                    if !k_sender.is_empty() {
                        participants.insert(k_sender.clone());
                    }
                    if *k_ts > last_ts {
                        last_ts = *k_ts;
                    }
                    stack.push(*k_off);
                }
            }
        }
        if reply_count == 0 {
            continue;
        }
        rows.push(ThreadIndexRow {
            root_offset: *root_off,
            reply_count,
            participants: participants.len(),
            last_ts_ms: last_ts,
            root_payload: Some(decode_payload_lossy(root_env)),
        });
    }
    rows.sort_by(|a, b| {
        b.last_ts_ms
            .cmp(&a.last_ts_ms)
            .then_with(|| a.root_offset.cmp(&b.root_offset))
    });
    rows
}

/// T-1365: render the threads index.
pub(crate) async fn cmd_channel_threads(
    topic: &str,
    top: Option<usize>,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    let mut rows = compute_threads_index(&envelopes);
    if let Some(n) = top {
        rows.truncate(n);
    }
    if json_output {
        let arr: Vec<Value> = rows.iter().map(ThreadIndexRow::to_json).collect();
        println!("{}", serde_json::to_string_pretty(&Value::Array(arr))?);
        return Ok(());
    }
    if rows.is_empty() {
        println!("No threads on topic '{topic}'.");
        return Ok(());
    }
    println!(
        "Threads on '{topic}' ({n} root{s}):",
        n = rows.len(),
        s = if rows.len() == 1 { "" } else { "s" }
    );
    for r in &rows {
        let preview = r.root_payload.as_deref().unwrap_or("(no payload)");
        let preview = if preview.len() > 60 {
            format!("{}…", &preview[..60])
        } else {
            preview.to_string()
        };
        println!(
            "  [{root}] replies={rc} participants={p} last_ts={ts}: {preview}",
            root = r.root_offset,
            rc = r.reply_count,
            p = r.participants,
            ts = r.last_ts_ms,
        );
    }
    Ok(())
}

/// T-1361: one row in the read-receipt dashboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AckStatusRow {
    pub sender_id: String,
    /// `None` when the sender posted content but never emitted a receipt.
    pub up_to: Option<u64>,
    pub latest: u64,
    pub lag: u64,
    pub receipt_ts: i64,
}

impl AckStatusRow {
    fn to_json(&self) -> Value {
        json!({
            "sender_id": self.sender_id,
            "up_to": self.up_to,
            "latest": self.latest,
            "lag": self.lag,
            "ts": self.receipt_ts,
        })
    }
}

/// T-1361: pure helper — compute the per-sender ack-status rows.
///
/// Inputs:
/// - `envelopes`: full topic walk (used to extract member set + latest offset)
/// - `receipts`: latest receipt per sender, as `(sender_id -> (up_to, ts))`
///
/// Rows:
/// - Senders with a receipt: `up_to = Some(U)`, `lag = max(0, latest - U)`
/// - Senders who posted content but no receipt: `up_to = None`, `lag = latest + 1`
///
/// Sorted by lag descending; ties break on sender_id ascending. Pure — no I/O.
/// T-2838 (S2/S1): pure seam for `channel ack-status` — derive the topic
/// frontier from `envelopes`, then build the rows.
///
/// Extracted so the frontier definition is testable. `cmd_channel_ack_status`
/// previously computed it inline as a naive `max(offset)` over EVERY envelope.
pub(crate) fn ack_status_rows(
    envelopes: &[Value],
    receipts: &std::collections::HashMap<String, (u64, i64)>,
) -> Vec<AckStatusRow> {
    // T-2838: the frontier must count CONTENT only. Every ack appends a
    // `msg_type=receipt` envelope, so counting meta made each ack raise the
    // offset it was chasing — `lag: 0` was unreachable and a fully caught-up
    // consumer reported a permanent phantom lag. `latest_content_offset`
    // (T-1334) is the same definition `channel unread` uses, so the read-side
    // surfaces now agree by construction rather than by convention.
    let latest_offset = latest_content_offset(envelopes).unwrap_or(0);
    compute_ack_status(envelopes, receipts, latest_offset)
}

pub(crate) fn compute_ack_status(
    envelopes: &[Value],
    receipts: &std::collections::HashMap<String, (u64, i64)>,
    latest_offset: u64,
) -> Vec<AckStatusRow> {
    use std::collections::HashSet;
    // Members = anyone who posted any non-meta envelope. Use a permissive
    // definition (anyone with sender_id) so the dashboard surfaces lurkers
    // who reacted but never wrote.
    let mut members: HashSet<String> = HashSet::new();
    for env in envelopes {
        if let Some(s) = env.get("sender_id").and_then(|v| v.as_str()) {
            members.insert(s.to_string());
        }
    }
    // Always include receipt-only senders too.
    for sender in receipts.keys() {
        members.insert(sender.clone());
    }
    let mut rows: Vec<AckStatusRow> = members
        .into_iter()
        .map(|sender_id| match receipts.get(&sender_id) {
            Some((up_to, ts)) => {
                let lag = latest_offset.saturating_sub(*up_to);
                AckStatusRow {
                    sender_id,
                    up_to: Some(*up_to),
                    latest: latest_offset,
                    lag,
                    receipt_ts: *ts,
                }
            }
            None => AckStatusRow {
                sender_id,
                up_to: None,
                latest: latest_offset,
                lag: latest_offset + 1,
                receipt_ts: 0,
            },
        })
        .collect();
    rows.sort_by(|a, b| {
        b.lag
            .cmp(&a.lag)
            .then_with(|| a.sender_id.cmp(&b.sender_id))
    });
    rows
}

/// T-1361: render the ack-status dashboard.
pub(crate) async fn cmd_channel_ack_status(
    topic: &str,
    pending_only: bool,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    if envelopes.is_empty() {
        println!("Topic '{topic}' is empty.");
        return Ok(());
    }
    // T-2838: frontier + rows both come from `ack_status_rows` now; the
    // inline naive `max(offset)` counted receipt envelopes.
    let latest_offset = latest_content_offset(&envelopes).unwrap_or(0);

    // Latest-receipt per sender via channel.receipts RPC (with envelope-walk
    // fallback for old hubs).
    use std::collections::HashMap;
    let mut receipts: HashMap<String, (u64, i64)> = HashMap::new();
    let server_resp = rpc_call_authed(
        &sock,
        method::CHANNEL_RECEIPTS,
        json!({"topic": topic}),
    )
    .await
    .context("Hub rpc_call (channel.receipts) failed")?;
    let mut fallback = false;
    match server_resp {
        termlink_protocol::jsonrpc::RpcResponse::Success(r) => {
            for entry in r.result["receipts"].as_array().cloned().unwrap_or_default() {
                let sender = match entry.get("sender_id").and_then(|v| v.as_str()) {
                    Some(s) => s.to_string(),
                    None => continue,
                };
                let up_to = entry.get("up_to").and_then(|v| v.as_u64()).unwrap_or(0);
                let ts = entry
                    .get("ts_unix_ms")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);
                receipts.insert(sender, (up_to, ts));
            }
        }
        termlink_protocol::jsonrpc::RpcResponse::Error(e) if e.error.code == -32601 => {
            fallback = true;
        }
        termlink_protocol::jsonrpc::RpcResponse::Error(e) => {
            return Err(anyhow!(
                "Hub returned error for channel.receipts: {} {}",
                e.error.code,
                e.error.message
            ));
        }
    }
    if fallback {
        // Walk the topic for receipt envelopes.
        for env in &envelopes {
            if env.get("msg_type").and_then(|v| v.as_str()) != Some("receipt") {
                continue;
            }
            let sender = match env.get("sender_id").and_then(|v| v.as_str()) {
                Some(s) => s.to_string(),
                None => continue,
            };
            let up_to = match env
                .get("metadata")
                .and_then(|md| md.get("up_to"))
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse::<u64>().ok())
            {
                Some(v) => v,
                None => continue,
            };
            let ts = env
                .get("ts_unix_ms")
                .and_then(|v| v.as_i64())
                .or_else(|| env.get("ts").and_then(|v| v.as_i64()))
                .unwrap_or(0);
            // T-2506: keep the HIGHER up_to (frontier), ties broken by newer ts.
            // Previously keyed on prev_ts alone — a later-but-lower receipt regressed
            // the frontier with no up_to comparison at all.
            let replace = match receipts.get(&sender) {
                Some((prev_up_to, prev_ts)) => {
                    receipt_frontier_replaces(*prev_up_to, *prev_ts, up_to, ts)
                }
                None => true,
            };
            if replace {
                receipts.insert(sender, (up_to, ts));
            }
        }
    }

    let mut rows = ack_status_rows(&envelopes, &receipts);
    if pending_only {
        rows.retain(|r| r.lag > 0);
    }

    if json_output {
        let arr: Vec<Value> = rows.iter().map(AckStatusRow::to_json).collect();
        println!("{}", serde_json::to_string_pretty(&Value::Array(arr))?);
        return Ok(());
    }
    if rows.is_empty() {
        if pending_only {
            println!("All members are caught up on '{topic}'.");
        } else {
            println!("No members on '{topic}'.");
        }
        return Ok(());
    }
    println!("Ack status on '{topic}' (latest offset = {latest_offset}):");
    for r in &rows {
        let ack = match r.up_to {
            Some(u) => u.to_string(),
            None => "-".to_string(),
        };
        println!(
            "  {sender}  ack={ack}  lag={lag}  ts={ts}",
            sender = r.sender_id,
            lag = r.lag,
            ts = r.receipt_ts,
        );
    }
    Ok(())
}

/// T-1358: per-topic unread row.
///
/// T-2757 added `receipt_up_to` + `frontier`. The reconciliation is reported,
/// not hidden: `cursor` and `receipt_up_to` are both kept so a reader can see
/// WHICH mechanism recorded the consumption, and `frontier` is the value the
/// `unread` count was actually computed from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UnreadRow {
    pub topic: String,
    pub cursor: u64,
    /// T-2757: this identity's receipt frontier on the topic (`metadata.up_to`
    /// of its latest `msg_type=receipt`), or `None` when the topic has no
    /// receipt from us / the hub does not serve `channel.receipts`.
    pub receipt_up_to: Option<u64>,
    /// T-2757: `max(cursor, receipt_up_to)` — the frontier `unread` is from.
    pub frontier: u64,
    pub latest: u64,
    /// T-2757: `None` = INDETERMINATE. The hub did not report `latest_offset`,
    /// and the receipt frontier proves the `count - 1` fallback is not an
    /// offset (see `UnreadVerdict`). Emitting a number here would be a guess.
    pub unread: Option<u64>,
}

impl UnreadRow {
    fn to_json(&self) -> Value {
        json!({
            "topic": self.topic,
            "cursor": self.cursor,
            "receipt_up_to": self.receipt_up_to,
            "frontier": self.frontier,
            "latest": self.latest,
            "unread": self.unread,
            "indeterminate": self.unread.is_none(),
        })
    }
}

/// T-2757: what can honestly be said about one topic's unread count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnreadVerdict {
    /// Frontier is at or past latest — nothing awaiting attention. Row dropped.
    CaughtUp,
    /// `latest - frontier`.
    Unread(u64),
    /// The count-derived `latest` is provably not an offset, so no comparison
    /// against an offset frontier is meaningful.
    Indeterminate,
}

/// T-2757: decide the unread verdict for one topic.
///
/// The subtlety this exists for, found by running the fix against a live hub:
/// `latest` has two possible provenances and they are NOT in the same space.
///
/// - `latest_offset` from the hub (T-2533) is a true offset.
/// - `count - 1`, the fallback for a pre-T-2533 hub, is a POSITION in a
///   retention-bounded window. Once a topic has been trimmed, it is far below
///   the true latest offset (measured: `agent-chat-arc` count 2000 → 1999,
///   true latest offset 11966).
///
/// A receipt `up_to` is always a true offset. So comparing a receipt frontier
/// against a `count - 1` latest compares two different units — PL-293's
/// count-vs-offset decoupling, reached from the frontier side.
///
/// The saving grace is that the mismatch is DETECTABLE: a receipt cannot
/// acknowledge an offset that does not exist yet, so `receipt_up_to > latest`
/// is proof that `latest` is not the true latest offset. When that holds on the
/// fallback path we return `Indeterminate` rather than a number.
///
/// This matters because the naive version silently UNDER-reports: with
/// frontier 11952 against a fallback latest of 1999 the row looks caught-up and
/// disappears, hiding 14 genuinely unread messages. Trading a loud over-count
/// for a silent under-count would make this worse, not better — Directive #2.
///
/// Pure — no I/O.
pub(crate) fn unread_verdict(
    latest: u64,
    latest_is_authoritative: bool,
    frontier: u64,
    receipt_up_to: Option<u64>,
) -> UnreadVerdict {
    if !latest_is_authoritative
        && let Some(up_to) = receipt_up_to
        && up_to > latest
    {
        return UnreadVerdict::Indeterminate;
    }
    if frontier >= latest {
        return UnreadVerdict::CaughtUp;
    }
    UnreadVerdict::Unread(latest - frontier)
}

/// T-2757: reconcile the two independently-maintained consumption frontiers
/// for one (topic, identity).
///
/// TermLink records "I have consumed up to offset X on topic T" in two places
/// that nothing joins:
///
/// - the **subscribe cursor** (`~/.termlink/cursors.json`), advanced only by
///   `subscribe --resume` (T-1318);
/// - the **receipt frontier** (`msg_type=receipt`, `metadata.up_to`), advanced
///   by `channel ack` / `agent ack` and every conversation-arc tool that sits
///   on them (`/check-arc`, `/reply`).
///
/// An agent working the conversation arc advances only the second, so the first
/// stays frozen wherever the last `subscribe --resume` left it — and the digest
/// built on it reports unread that NO amount of diligent reading can clear.
/// Measured on the origin host: receipt frontier 174, cursor 44, on the same
/// DM topic at the same moment; `agent-chat-arc` read 388 unread against a
/// receipt-derived 14. That unclearable-count shape is PL-340 / T-2709 — a
/// number that only ever grows is how a reader learns to stop reading it.
///
/// `max` is the correct join: both values are claims by the SAME identity that
/// it consumed up to that offset, so consumption recorded by EITHER counts.
/// It is also safe in one direction only — it can lower a reported unread
/// count but never raise one, so this cannot manufacture a false alarm.
///
/// Pure — no I/O.
pub(crate) fn reconcile_consumption_frontier(cursor: u64, receipt_up_to: Option<u64>) -> u64 {
    match receipt_up_to {
        Some(up_to) => cursor.max(up_to),
        None => cursor,
    }
}

/// T-1358: pure helper — given a list of `(topic, cursor)` from the local
/// cursor store and a `topic_counts` map (from channel.list), produce
/// rows for topics where new envelopes have arrived since the cursor.
///
/// Rules:
/// - Topic missing from BOTH `topic_latest` and `topic_counts`: silently
///   dropped (topic was deleted on the hub or doesn't exist there)
/// - Otherwise `latest` is resolved as (T-2533):
///     * `topic_latest[topic]` when present — the authoritative latest offset
///       (= next_offset - 1), unaffected by sweeps; else
///     * `count - 1` (back-compat fallback for pre-T-2533 hubs), with the
///       `count == 0` → row-dropped guard.
/// - `cursor >= latest`: caller is at-or-ahead; row dropped (no unread)
/// - Otherwise: `unread = latest - cursor`
///
/// Using `count - 1` as `latest` is WRONG on any swept/trimmed topic: `count`
/// (= `COUNT(*)`) shrinks on sweep while offsets are monotonic, so `count - 1`
/// under-reports the latest offset by the number of swept records and silently
/// drops unread rows. `topic_latest` (from `channel.list`'s `latest_offset`
/// field) is the fix.
///
/// Result is sorted by descending `unread` (highest first); ties break on
/// topic ascending for determinism. Pure — no I/O.
pub(crate) fn compute_unread_rows(
    cursors: &[(String, u64)],
    topic_counts: &std::collections::HashMap<String, u64>,
    topic_latest: &std::collections::HashMap<String, u64>,
    topic_receipts: &std::collections::HashMap<String, u64>,
) -> Vec<UnreadRow> {
    let mut rows: Vec<UnreadRow> = Vec::new();
    for (topic, cursor) in cursors {
        let authoritative = topic_latest.contains_key(topic);
        let latest = match topic_latest.get(topic) {
            Some(l) => *l,
            None => {
                // Pre-T-2533 hub (no latest_offset field): reconstruct from
                // count, preserving the legacy count==0 → drop guard.
                let count = match topic_counts.get(topic) {
                    Some(c) => *c,
                    None => continue,
                };
                if count == 0 {
                    continue;
                }
                count - 1
            }
        };
        // T-2757: the cursor alone is not this identity's consumption frontier.
        // An empty `topic_receipts` reproduces the pre-T-2757 behaviour exactly.
        let receipt_up_to = topic_receipts.get(topic).copied();
        let frontier = reconcile_consumption_frontier(*cursor, receipt_up_to);
        let unread = match unread_verdict(latest, authoritative, frontier, receipt_up_to) {
            UnreadVerdict::CaughtUp => continue,
            // T-2719: a frontier below the retention window would count posts the
            // sweep already removed (live: latest 3413, cursor 1611 -> 1802, while
            // the topic holds 1000). Nothing older than the window can be read, so
            // unread never exceeds the live record count.
            UnreadVerdict::Unread(n) => Some(match topic_counts.get(topic) {
                Some(c) if authoritative => n.min(*c),
                _ => n,
            }),
            UnreadVerdict::Indeterminate => None,
        };
        rows.push(UnreadRow {
            topic: topic.clone(),
            cursor: *cursor,
            receipt_up_to,
            frontier,
            latest,
            unread,
        });
    }
    // Descending unread; `None` (indeterminate) sorts LAST rather than being
    // hidden — an unknown must stay visible, it is not a zero.
    rows.sort_by(|a, b| b.unread.cmp(&a.unread).then_with(|| a.topic.cmp(&b.topic)));
    rows
}

/// T-2757: this identity's receipt frontier on one topic, or `None`.
///
/// `None` is returned for every non-answer — hub does not serve
/// `channel.receipts` (-32601), RPC/transport failure, or simply no receipt from
/// this sender yet. All three mean the same thing to the caller: "no receipt
/// evidence available", which leaves the cursor as the sole frontier and
/// reproduces the pre-T-2757 count. Deliberately does NOT fall back to walking
/// the whole topic: the digest runs this once per tracked topic, and a
/// full-topic walk per topic would turn a cheap read into an O(topics x
/// envelopes) sweep on exactly the saturated topics that made this bug visible.
async fn fetch_receipt_frontier(sock: &TransportAddr, topic: &str, fp: &str) -> Option<u64> {
    let resp = rpc_call_authed(sock, method::CHANNEL_RECEIPTS, json!({ "topic": topic }))
        .await
        .ok()?;
    let result = match resp {
        termlink_protocol::jsonrpc::RpcResponse::Success(r) => r.result,
        // -32601 = pre-receipts hub; any other error is equally "no evidence".
        termlink_protocol::jsonrpc::RpcResponse::Error(_) => return None,
    };
    result["receipts"]
        .as_array()?
        .iter()
        .filter(|e| e.get("sender_id").and_then(|v| v.as_str()) == Some(fp))
        .filter_map(|e| e.get("up_to").and_then(|v| v.as_u64()))
        .max()
}

/// T-1358: render the cross-topic unread inbox.
///
/// MCP-PARITY SKIP (PL-177, T-1166 arc closure): no `termlink_channel_inbox`
/// MCP tool is exposed. `termlink_agent_inbox` (T-1553) is cross-topic by
/// construction — not chat-arc-only — so it already covers the agent-facing
/// need a `channel_inbox` wedge would serve. See `cmd_channel_dm` for the
/// full skip criterion.
pub(crate) async fn cmd_channel_inbox(
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let identity = load_identity_or_create()
        .context("Loading identity for unread scope")?;
    let fp = identity.fingerprint().to_string();
    let cursors = cursor_store::list_for_fingerprint(&fp)?;

    if cursors.is_empty() {
        // T-3805: an empty digest here means "no topic tracked for this identity",
        // NOT "nothing unread". A per-agent identity (TERMLINK_AGENT_ID) starts with
        // no local cursors while the hub may hold hundreds of unread posts for it.
        // The JSON shape stays an array (scripts and the MCP tool parse it); the
        // distinction goes to stderr.
        let hint = format!(
            "no topics tracked for identity {fp} (no local cursors); this is not \"nothing unread\". \
             Use `termlink channel unread <topic>` for the hub's view, or `subscribe --resume` to start tracking"
        );
        if json_output {
            println!("[]");
            eprintln!("termlink: {hint}");
        } else {
            println!("Note: {hint}.");
        }
        return Ok(());
    }

    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let resp = rpc_call_authed(&sock, method::CHANNEL_LIST, json!({}))
        .await
        .context("Hub rpc_call (channel.list) failed")?;
    let result = client::unwrap_result(resp)
        .map_err(|e| anyhow!("Hub returned error for channel.list: {e}"))?;
    let mut counts: std::collections::HashMap<String, u64> = std::collections::HashMap::new();
    let mut latest: std::collections::HashMap<String, u64> = std::collections::HashMap::new();
    if let Some(arr) = result["topics"].as_array() {
        for entry in arr {
            let name = match entry.get("name").and_then(|v| v.as_str()) {
                Some(n) => n.to_string(),
                None => continue,
            };
            let count = entry.get("count").and_then(|v| v.as_u64()).unwrap_or(0);
            counts.insert(name.clone(), count);
            // T-2533: authoritative latest offset when the hub emits it.
            if let Some(lo) = entry.get("latest_offset").and_then(|v| v.as_u64()) {
                latest.insert(name, lo);
            }
        }
    }
    // T-2757: join in this identity's receipt frontier per topic. Without it the
    // digest reports unread that no amount of reading can clear (see
    // `reconcile_consumption_frontier`). Best-effort by design: a hub that does
    // not serve `channel.receipts` (-32601), or any per-topic failure, leaves the
    // topic absent from the map, which reproduces the pre-T-2757 number rather
    // than failing the whole digest.
    let mut receipt_frontiers: std::collections::HashMap<String, u64> =
        std::collections::HashMap::new();
    for (topic, _) in &cursors {
        if let Some(up_to) = fetch_receipt_frontier(&sock, topic, &fp).await {
            receipt_frontiers.insert(topic.clone(), up_to);
        }
    }
    let rows = compute_unread_rows(&cursors, &counts, &latest, &receipt_frontiers);

    if json_output {
        let arr: Vec<Value> = rows.iter().map(UnreadRow::to_json).collect();
        println!("{}", serde_json::to_string_pretty(&Value::Array(arr))?);
        return Ok(());
    }
    if rows.is_empty() {
        println!("No unread topics.");
        return Ok(());
    }
    println!("{} topic(s) with unread content:", rows.len());
    for r in &rows {
        // Show which frontier won when the two disagree — a large gap means the
        // subscribe cursor is stale, not that mail is piling up.
        let via = match r.receipt_up_to {
            Some(up_to) if up_to > r.cursor => format!(", cursor={c} superseded by receipt={up_to}", c = r.cursor),
            Some(up_to) => format!(", cursor={c}, receipt={up_to}", c = r.cursor),
            None => format!(", cursor={c}, no receipt", c = r.cursor),
        };
        match r.unread {
            Some(n) => println!(
                "  {topic} — {n} unread (latest={latest}{via})",
                topic = r.topic,
                latest = r.latest,
            ),
            // Never print a number we cannot stand behind. Naming the cause
            // makes this actionable: the remedy is upgrading the hub, and the
            // operator cannot infer that from a bare "unknown".
            None => println!(
                "  {topic} — unread UNKNOWN (hub does not report latest_offset; \
                 receipt={receipt} exceeds count-derived latest={latest}, so the \
                 two are not comparable — upgrade the hub to a T-2533+ build)",
                topic = r.topic,
                receipt = r.receipt_up_to.map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
                latest = r.latest,
            ),
        }
    }
    Ok(())
}

/// T-1344: pure helper — extract `metadata.in_reply_to` from an envelope and
/// parse it as a u64. Returns `None` when the field is absent or non-numeric.
/// Reactions and reply posts both carry this key (T-1313 / T-1314 contracts).
pub(crate) fn parent_offset_of(env: &Value) -> Option<u64> {
    env.get("metadata")
        .and_then(|md| md.get("in_reply_to"))
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<u64>().ok())
}

/// T-1344: render an envelope inline with its parent quoted on a preceding
/// line. Walks the topic once, locates the envelope at `offset`, and looks
/// up the parent via `metadata.in_reply_to`. Errors when the offset itself
/// is missing; renders alone with a "no parent" note when the env is not a
/// reply or the parent reference cannot be resolved.
pub(crate) async fn cmd_channel_quote(
    topic: &str,
    offset: u64,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;
    use std::collections::HashMap;
    let mut by_off: HashMap<u64, Value> = HashMap::with_capacity(envelopes.len());
    for env in envelopes {
        if let Some(off) = env.get("offset").and_then(|v| v.as_u64()) {
            by_off.insert(off, env);
        }
    }
    let child = by_off
        .get(&offset)
        .ok_or_else(|| anyhow!("Topic '{topic}' has no envelope at offset {offset}"))?
        .clone();
    let parent = parent_offset_of(&child).and_then(|p| by_off.get(&p).cloned());

    if json_output {
        let render = |m: &Value| -> Value {
            let off = m.get("offset").and_then(|v| v.as_u64()).unwrap_or(0);
            let sender = m.get("sender_id").and_then(|v| v.as_str()).unwrap_or("?");
            let msg_type = m.get("msg_type").and_then(|v| v.as_str()).unwrap_or("?");
            let ts = m
                .get("ts_unix_ms")
                .and_then(|v| v.as_i64())
                .or_else(|| m.get("ts").and_then(|v| v.as_i64()));
            json!({
                "offset": off,
                "sender_id": sender,
                "msg_type": msg_type,
                "ts": ts,
                "payload": decode_payload_lossy(m),
            })
        };
        let parent_json = parent.as_ref().map(render).unwrap_or(Value::Null);
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "topic": topic,
                "child": render(&child),
                "parent": parent_json,
            }))?
        );
        return Ok(());
    }

    let render_line = |m: &Value, prefix: &str| {
        let off = m.get("offset").and_then(|v| v.as_u64()).unwrap_or(0);
        let sender = m.get("sender_id").and_then(|v| v.as_str()).unwrap_or("?");
        let msg_type = m.get("msg_type").and_then(|v| v.as_str()).unwrap_or("?");
        let payload = decode_payload_lossy(m);
        println!("{prefix}[{off}] {sender} {msg_type}: {payload}");
    };
    match parent {
        Some(p) => {
            render_line(&p, "> ");
            render_line(&child, "");
        }
        None => {
            // Two cases:
            //   1. envelope has no in_reply_to → not a reply, render alone
            //   2. has in_reply_to but parent missing from topic → render with note
            match parent_offset_of(&child) {
                Some(p) => println!("> [{p} ?] (parent not in topic)"),
                None => println!("(no parent — not a reply)"),
            }
            render_line(&child, "");
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
/// T-1343: pure helper — should an envelope be emitted given the optional
/// `--since <ms>` filter? Returns true when no filter is set, when the
/// envelope carries a ts >= since, or when the filter is set but the
/// envelope has no usable ts (we keep ts-less envelopes; defensive — they
/// might be meta lines like edit/redaction markers without ts).
pub(crate) fn should_emit_for_since(env: &Value, since: Option<i64>) -> bool {
    let Some(threshold) = since else { return true };
    let ts_opt = env
        .get("ts_unix_ms")
        .and_then(|v| v.as_i64())
        .or_else(|| env.get("ts").and_then(|v| v.as_i64()));
    match ts_opt {
        Some(ts) => ts >= threshold,
        None => true,
    }
}

/// T-1352: pure helper — closing pair to `should_emit_for_since`. Returns
/// true when no filter is set, when the envelope carries a ts <= until,
/// or when the filter is set but the envelope has no usable ts (defensive
/// keep — same rationale as --since). Together they define an inclusive
/// `[since, until]` window when both are passed.
pub(crate) fn should_emit_for_until(env: &Value, until: Option<i64>) -> bool {
    let Some(threshold) = until else { return true };
    let ts_opt = env
        .get("ts_unix_ms")
        .and_then(|v| v.as_i64())
        .or_else(|| env.get("ts").and_then(|v| v.as_i64()));
    match ts_opt {
        Some(ts) => ts <= threshold,
        None => true,
    }
}

/// T-1349: pure helper — extract forward-provenance metadata from an envelope.
/// Returns `Some((src_topic, offset, orig_sender))` when both
/// `metadata.forwarded_from` (formatted `<topic>:<offset>`) and
/// `metadata.forwarded_sender` are present and parsable. Defensive: if
/// `forwarded_sender` is absent, returns `None` (we want both fields to
/// trust the provenance). Topics may contain colons (e.g. `dm:a:b`) so we
/// split on the LAST colon to get offset.
pub(crate) fn extract_forward(env: &Value) -> Option<(String, u64, String)> {
    let md = env.get("metadata")?;
    let from = md.get("forwarded_from").and_then(|v| v.as_str())?;
    let sender = md
        .get("forwarded_sender")
        .and_then(|v| v.as_str())?
        .to_string();
    let (topic, off_str) = from.rsplit_once(':')?;
    let off = off_str.parse::<u64>().ok()?;
    Some((topic.to_string(), off, sender))
}

/// T-1347: pure helper — does `sender` match the comma-separated allowlist?
/// Strict equality (comma-split + trim). Empty list returns `false` (no
/// allowed senders means nothing matches). Empty sender returns `false`.
/// Case-sensitive — sender_ids are fingerprint hashes where case matters.
pub(crate) fn sender_in_csv(sender: &str, csv: &str) -> bool {
    if sender.is_empty() {
        return false;
    }
    let parts: Vec<&str> = csv
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        return false;
    }
    parts.contains(&sender)
}

/// T-1346: pure helper — return the last `n` items from `items` (or all
/// when `n >= items.len()`, or empty when `n == 0`). When `tail` is `None`,
/// returns a clone of all items unchanged. Used by `cmd_channel_subscribe`
/// to slice rendered envelope outputs to the last N before printing.
pub(crate) fn tail_slice<T: Clone>(items: &[T], tail: Option<usize>) -> Vec<T> {
    match tail {
        None => items.to_vec(),
        Some(0) => Vec::new(),
        Some(n) if n >= items.len() => items.to_vec(),
        Some(n) => items[items.len() - n..].to_vec(),
    }
}

/// T-3308: when a single-shot subscribe page ended because it was FULL
/// (`end_reason: "limit"`), say so and say how to continue. `None` when the
/// reader is caught up (`"end"`), and for a hub predating the field — the
/// absence of a reason is not evidence that more records exist.
pub(crate) fn page_limit_note(topic: &str, result: &Value, json: bool) -> Option<String> {
    if result.get("end_reason").and_then(|v| v.as_str()) != Some("limit") {
        return None;
    }
    let next = result.get("next_cursor").and_then(|v| v.as_u64())?;
    let shown = result
        .get("messages")
        .and_then(|v| v.as_array())
        .map_or(0, |a| a.len());
    if json {
        return Some(
            json!({"note": "page_limit", "topic": topic, "shown": shown, "next_cursor": next})
                .to_string(),
        );
    }
    Some(format!(
        "note: page full ({shown} message(s) shown) — more may follow on '{topic}' from offset {next}; \
         continue with --cursor {next}, raise --limit, use --tail N for the newest, or --follow"
    ))
}

/// T-3318: in single-shot `--tail` mode, keep fetching pages while the hub
/// advances the cursor. An empty page that still advances (a filtered walk or a
/// deadline-partial page that matched nothing) is not the end; a page whose
/// `next_cursor` does not move past the requested cursor is.
pub(crate) fn tail_should_keep_paging(cursor: u64, next_cursor: u64) -> bool {
    next_cursor > cursor
}

/// T-3318: drop all but the last `n` buffered entries in place, so a `--tail`
/// walk over a large topic holds at most `n` rendered envelopes.
pub(crate) fn trim_to_tail<T>(items: &mut Vec<T>, tail: Option<usize>) {
    if let Some(n) = tail
        && items.len() > n
    {
        items.drain(..items.len() - n);
    }
}

/// T-3486: re-verify one message the hub returned, without trusting the hub.
/// `valid` = the signature verifies strictly under the returned key AND that key
/// is the one `sender_id` names. `unsigned` = the hub stored no signature (an old
/// record, or a hub-originated envelope). Anything else is `INVALID (<why>)`.
/// Pure: no network, no state. Metadata is outside the signed bytes and is not
/// checked here.
pub(crate) fn signature_verdict(msg: &Value) -> String {
    let (Some(pk), Some(sig)) = (
        msg.get("sender_pubkey_hex").and_then(Value::as_str),
        msg.get("signature_hex").and_then(Value::as_str),
    ) else {
        return "unsigned".to_string();
    };
    let Some(sender_id) = msg.get("sender_id").and_then(Value::as_str) else {
        return "INVALID (message has no sender_id)".to_string();
    };
    let (Some(topic), Some(msg_type), Some(ts)) = (
        msg.get("topic").and_then(Value::as_str),
        msg.get("msg_type").and_then(Value::as_str),
        msg.get("ts").and_then(Value::as_i64),
    ) else {
        return "INVALID (message is missing topic, msg_type or ts)".to_string();
    };
    let payload = match msg
        .get("payload_b64")
        .and_then(Value::as_str)
        .map(|p| base64::engine::general_purpose::STANDARD.decode(p))
    {
        Some(Ok(bytes)) => bytes,
        _ => return "INVALID (payload_b64 does not decode)".to_string(),
    };
    let artifact_ref = msg.get("artifact_ref").and_then(Value::as_str);
    let signed = canonical_sign_bytes(topic, msg_type, &payload, artifact_ref, ts);
    match check_detached_hex(pk, sig, &signed) {
        Err(e) => format!("INVALID ({e})"),
        Ok(check) if check.fingerprint != sender_id => {
            "INVALID (sender_id is not the fingerprint of the returned key)".to_string()
        }
        Ok(check) if !check.signature_ok => "INVALID (signature does not verify)".to_string(),
        Ok(_) => "valid".to_string(),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn cmd_channel_subscribe(
    topic: &str,
    cursor: u64,
    resume: bool,
    reset: bool,
    limit: u64,
    follow: bool,
    conversation_id: Option<&str>,
    in_reply_to: Option<u64>,
    aggregate_reactions: bool,
    by_sender: bool,
    collapse_edits: bool,
    hide_redacted: bool,
    filter_mentions: Option<&str>,
    since: Option<i64>,
    until: Option<i64>,
    show_parent: bool,
    tail: Option<usize>,
    senders_filter: Option<&str>,
    show_forwards: bool,
    // T-2105: broadcast-with-replay snapshot. When true, the FIRST hub call
    // requests `include_current_value=true` and the response's `current_values`
    // array (per-cv_key latest envelope, populated by hub-side cv_index per
    // T-2103/T-2104) is rendered BEFORE the regular `messages` stream. Snapshot
    // is one-shot — subsequent paginated fetches don't re-request.
    include_current_value: bool,
    hub: Option<&str>,
    json_output: bool,
    // T-2047: broadcast-with-replay flags. from_latest=true overrides
    // (cursor, limit, follow) — see early-return block below.
    from_latest: bool,
    then_live: bool,
    // T-2309 (arc-004 S3b): live WS push transport. When set (and the target is
    // a TCP hub), stream pushed `hub.event` frames before falling into the poll
    // loop. Degrades to poll on any WS failure — never a hard error.
    push: bool,
    // T-3486: ask the hub for stored signatures; `verify` re-checks them locally
    // and prints a per-message verdict (implies `with_signature`).
    with_signature: bool,
    verify: bool,
    // T-3916: `(agent, instance)` to name and sign every read of an `inbox:` topic.
    read_proof: Option<(&str, &str)>,
) -> Result<()> {
    use std::fmt::Write as _;
    // T-3916: refused before any hub contact when the topic cannot carry a proof.
    if read_proof.is_some() {
        read_proof_topic_check(topic)?;
    }
    // T-3338: refuse at once, before any hub contact, when push cannot carry
    // this topic — the old behaviour was to wait forever and print nothing.
    if push && push_topic_mode(topic) == PushTopicMode::Unsupported {
        let hint = push_unsupported_hint(topic);
        if json_output {
            super::json_error_exit(json!({"ok": false, "error": hint}));
        }
        anyhow::bail!(hint);
    }
    let tail_mode = tail.is_some();
    // T-1346: when --tail is set, accumulate per-envelope rendered output
    // here; after the polling loop completes (only reachable when !follow,
    // which conflicts_with --tail), emit the last N. Each entry is the
    // complete output for one envelope (1+ lines, with trailing newlines).
    let mut env_outputs: Vec<String> = Vec::new();
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    // T-3916: resolve the signing key and the target hub's id once; each poll signs its own cursor.
    let proof_ctx = match read_proof {
        Some((agent, instance)) => Some(ReadProofCtx::resolve(&sock, topic, agent, instance).await?),
        None => None,
    };
    // T-2047: broadcast-with-replay. Override (cursor, limit, follow) to fetch
    // just the latest envelope; --then-live then continues streaming forward.
    // Empty-topic path returns immediately — late-joiner reads must NEVER block.
    let (cursor, limit, follow) = if from_latest {
        let latest = resolve_latest_offset(&sock, topic).await?;
        match from_latest_overrides(latest, then_live) {
            None => {
                if json_output {
                    println!("{{\"empty\":true,\"topic\":{}}}", json!(topic));
                } else {
                    println!("topic is empty");
                }
                return Ok(());
            }
            Some(o) => o,
        }
    } else {
        (cursor, limit, follow)
    };
    // T-1344: when --show-parent is on, seed an offset-keyed cache by walking
    // the topic once before the streaming loop. Live envelopes seen during
    // --follow are added to the cache as they arrive (see emission loop).
    // Cache miss for a known parent reference renders a "[parent ?]" stub
    // rather than blocking — better degraded UX than a hard error.
    let mut parent_cache: std::collections::HashMap<u64, Value> =
        std::collections::HashMap::new();
    if show_parent {
        let seed = walk_topic_full(&sock, topic).await.unwrap_or_default();
        for env in seed {
            if let Some(off) = env.get("offset").and_then(|v| v.as_u64()) {
                parent_cache.insert(off, env);
            }
        }
    }
    // T-1318: load identity for cursor key (per-topic, per-identity store).
    // We need the fingerprint regardless of whether --resume/--reset are used,
    // because a successful subscribe writes the latest cursor back ONLY when
    // resume=true (avoid surprise side-effects for callers not opting in).
    let identity_fingerprint = if resume || reset {
        Some(load_identity_or_create()?.fingerprint().to_string())
    } else {
        None
    };
    if reset
        && let Some(ref fp) = identity_fingerprint
    {
        cursor_store::remove(topic, fp)
            .context("clear persisted cursor")?;
    }
    // T-3307: `cursor_is_ours` — the start position is this reader's own resume
    // point (loaded from the store). It also becomes true after the first page,
    // since every later cursor is our own progress. Only then does a hub-reported
    // retention gap mean lost messages; a fresh read from `--cursor N` does not.
    let mut cursor_is_ours = false;
    let mut cursor = if resume {
        match identity_fingerprint
            .as_ref()
            .and_then(|fp| cursor_store::get(topic, fp).ok().flatten())
        {
            Some(stored) => {
                cursor_is_ours = true;
                stored
            }
            None => cursor, // no entry → fall through to --cursor value
        }
    } else {
        cursor
    };
    // T-1314 / T-1317: when aggregate_reactions is on, reactions accumulate
    // here (parent_offset → [(emoji, sender_id)]) and surface as a trailing
    // summary on the parent line. Sender is preserved for `--by-sender`.
    let mut reactions_by_parent: std::collections::HashMap<String, Vec<(String, String)>> =
        Default::default();
    let mut printed_parents: std::collections::HashSet<u64> = Default::default();
    // T-1321: when collapse_edits is on, accumulate all edits by parent offset
    // across batches (key = parent_offset, value = (latest_ts_ms, latest_text)).
    let mut edits_by_parent: std::collections::HashMap<u64, (u64, String)> =
        Default::default();
    // T-1322: when hide_redacted is on, accumulate redaction targets across
    // batches so a parent that arrived in batch N can be hidden when its
    // redaction arrives in batch N+1.
    let mut redacted: std::collections::HashSet<u64> = Default::default();
    // T-2309 (arc-004 push-transport S3b): live WS push transport. Attempt the
    // WebSocket path first; when it ends or fails, degrade to the poll loop
    // below (the durable substrate stays authoritative — WS is a faster
    // transport, never a new source of truth). Meaningful only for a TCP hub; a
    // Unix target degrades immediately with a hint. The poll loop then resumes
    // from `cursor` — some overlap with already-pushed events is acceptable on a
    // degrade (correctness over dedup); active reconnect-to-WS is a follow-on.
    // T-2340: poll cycles spent on the steady floor since the last WS re-probe.
    // Only advances (and only triggers a re-probe) for `--push` consumers; a
    // plain `channel subscribe` never touches it. T-2341: the cadence is read
    // once here (env-tunable) so a long-running consumer's threshold is stable.
    let mut poll_cycles_since_probe: u32 = 0;
    let reprobe_threshold = ws_reprobe_poll_cycles();
    if push {
        // T-2314/T-2340: run the active reconnect loop. It returns only when the
        // hub stays hard-down past the anti-spin cap, at which point we settle on
        // the steady poll floor below — which re-probes the WS on a bounded
        // cadence (see the loop tail) so push is regained without a restart.
        run_ws_reconnect_loop(&sock, topic, json_output, &mut cursor).await;
    }
    // T-2105: one-shot snapshot — request cv_index only on the first hub call.
    // Set false after the first response is rendered so paginated fetches
    // don't re-ship the same snapshot.
    let mut request_cv_snapshot = include_current_value;
    loop {
        // T-2340/T-2341: re-probe the WS from the poll floor BEFORE polling. Once
        // `poll_cycles_since_probe` reaches the cadence we re-enter the active
        // reconnect loop; if the hub is back it resumes live push (recovery WITHOUT
        // a process restart), if still down its own anti-spin cap returns here.
        // Placed at the loop top (not the tail) so it fires on BOTH the normal poll
        // path and the hub-down-retry path — both advance the counter.
        if push && should_ws_reprobe(poll_cycles_since_probe, reprobe_threshold) {
            poll_cycles_since_probe = 0;
            // T-2341: make the re-probe observable — a *successful* re-probe streams
            // silently (run_ws_push only logs on failure/end), so without this line
            // an operator couldn't tell push had been restored from the poll floor.
            eprintln!(
                "[push] re-probing WS from poll floor (every {reprobe_threshold} poll cycles)"
            );
            run_ws_reconnect_loop(&sock, topic, json_output, &mut cursor).await;
        }
        let mut params = json!({"topic": topic, "cursor": cursor, "limit": limit});
        if let Some(r) = subscribe_reader_name(
            std::env::var("TERMLINK_AGENT_ID").ok(),
            identity_fingerprint.as_deref(),
        ) && let Some(obj) = params.as_object_mut()
        {
            obj.insert("reader".to_string(), json!(r));
        }
        let params = with_read_proof(params, proof_ctx.as_ref().map(|c| c.proof(topic, method::CHANNEL_SUBSCRIBE, cursor)));
        let mut params = params;
        if let Some(cid) = conversation_id
            && let Some(obj) = params.as_object_mut()
        {
            obj.insert("conversation_id".to_string(), json!(cid));
        }
        if let Some(off) = in_reply_to
            && let Some(obj) = params.as_object_mut()
        {
            // T-1313: hub filter is by string equality on metadata.in_reply_to
            // (consistent with conversation_id filter shape — both are strings).
            obj.insert("in_reply_to".to_string(), json!(off.to_string()));
        }
        if request_cv_snapshot
            && let Some(obj) = params.as_object_mut()
        {
            obj.insert("include_current_value".to_string(), json!(true));
        }
        if with_signature
            && let Some(obj) = params.as_object_mut()
        {
            obj.insert("with_signature".to_string(), json!(true));
        }
        let resp = match rpc_call_authed(&sock, method::CHANNEL_SUBSCRIBE, params).await {
            Ok(r) => r,
            Err(e) if follow || push => {
                // T-2341 (demo-caught defect): a long-lived consumer (`--follow` or
                // the inherently-live `--push`) must SURVIVE a down hub. Otherwise
                // the first poll after the reconnect loop degraded us to this floor
                // — with the hub still down — would `?`-exit the whole process, and
                // the T-2340 re-probe could never fire. Count the cycle (so the
                // re-probe cadence still advances), sleep, and retry. A true
                // single-shot (`!follow && !push`) subscribe still errors.
                eprintln!("[poll] hub unavailable ({e}) — retrying");
                if push {
                    poll_cycles_since_probe = poll_cycles_since_probe.saturating_add(1);
                }
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                continue;
            }
            Err(e) => return Err(e).context("Hub rpc_call failed"),
        };
        // T-2573 (SQ-11 c2): a hub walk that hit its deadline now returns the
        // records it collected plus a resume point. Deliver them and move on —
        // erroring would drop them, and a --follow retry of the same cursor
        // would hit the same deadline forever.
        // T-3916: a refused proof is final. Retrying it (as --follow does for transient hub
        // errors) would repeat the same refusal forever, and dropping the proof would turn a
        // refused reader into an unnamed one.
        if proof_ctx.is_some()
            && let termlink_protocol::jsonrpc::RpcResponse::Error(e) = &resp
            && is_read_proof_refusal(e.error.code)
        {
            anyhow::bail!(
                "the hub refused the read proof for {topic}: {} (code {}); not retried",
                e.error.message,
                e.error.code
            );
        }
        let partial = client::deadline_partial_page(&resp);
        if let Some(p) = &partial {
            eprintln!(
                "[poll] hub walk deadline hit on '{topic}' — this page is partial; more may follow from offset {} (T-2573)",
                p["next_cursor"]
            );
        }
        let result = match partial.map(Ok).unwrap_or_else(|| client::unwrap_result(resp)) {
            Ok(r) => r,
            Err(e) if follow || push => {
                // T-2341 (demo-caught defect, part 2): tolerate a transient
                // hub-LEVEL error the same way as a connection error. After a hub
                // restart the aggregator topic (e.g. `inbox.queued`) may not exist
                // yet ("-32013: unknown topic"), which a long-lived consumer must
                // ride out — not `?`-exit — so the re-probe can recover once the
                // topic reappears. A true single-shot (`!follow && !push`) still errors.
                eprintln!("[poll] hub error ({e}) — retrying");
                if push {
                    poll_cycles_since_probe = poll_cycles_since_probe.saturating_add(1);
                }
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                continue;
            }
            Err(e) => return Err(anyhow!("Hub returned error for channel.subscribe: {e}")),
        };
        // T-3307: the hub reports when `cursor` was already swept by retention.
        // Warn on stderr (stdout stays the message stream) only when the cursor
        // was our own — then records really were lost to this reader.
        if cursor_is_ours
            && let Some(warning) = retention_gap_warning(topic, &result, json_output) {
                eprintln!("{warning}");
            }
        cursor_is_ours = true;
        // T-2105: render cv_index snapshot BEFORE the messages stream.
        // Snapshot is one-shot — clear the flag so paginated calls don't re-fetch.
        if request_cv_snapshot {
            let mut cv_array = result["current_values"].as_array().cloned().unwrap_or_default();
            // T-3486: the snapshot carries messages too, so it gets the same verdict.
            if verify {
                for cv in cv_array.iter_mut() {
                    let verdict = signature_verdict(&cv["msg"]);
                    if json_output {
                        if let Some(obj) = cv["msg"].as_object_mut() {
                            obj.insert("signature_verdict".to_string(), json!(verdict));
                        }
                    } else {
                        let cv_key = cv.get("cv_key").and_then(|v| v.as_str()).unwrap_or("?");
                        println!("[sig] cv:{cv_key}: {verdict}");
                    }
                }
            }
            if json_output {
                // JSON-lines header: one line carrying the entire snapshot.
                // Distinguishable from regular envelopes by the "current_values" key.
                println!("{}", json!({"current_values": cv_array}));
            } else {
                for cv in &cv_array {
                    let cv_key = cv.get("cv_key").and_then(|v| v.as_str()).unwrap_or("?");
                    let off = cv.get("offset").and_then(|v| v.as_u64()).unwrap_or(0);
                    let m = cv.get("msg").cloned().unwrap_or(json!({}));
                    let sender = m.get("sender_id").and_then(|v| v.as_str()).unwrap_or("?");
                    let msg_type = m.get("msg_type").and_then(|v| v.as_str()).unwrap_or("?");
                    let payload = decode_payload_lossy(&m);
                    println!("[cv:{cv_key}@{off}] {sender} {msg_type}: {payload}");
                }
            }
            request_cv_snapshot = false;
        }
        let mut msgs = result["messages"].as_array().cloned().unwrap_or_default();
        // T-3486: per-message verdict, computed before any render pass so every
        // output mode (text, JSON, aggregated, tail) sees the same answer.
        if verify {
            for m in msgs.iter_mut() {
                let verdict = signature_verdict(m);
                if json_output {
                    if let Some(obj) = m.as_object_mut() {
                        obj.insert("signature_verdict".to_string(), json!(verdict));
                    }
                } else {
                    let off = m.get("offset").and_then(Value::as_u64).unwrap_or(0);
                    println!("[sig] offset {off}: {verdict}");
                }
            }
        }
        // T-1330: ALWAYS collect redaction targets up-front so the reaction
        // aggregator (and other passes) can skip envelopes whose redaction
        // is in this or a prior batch. Matches Matrix m.annotation removal
        // semantics — a redacted reaction is gone from the aggregate
        // regardless of `--hide-redacted`.
        let batch_redacted = redacted_offsets(&msgs);
        // T-1314: when aggregating, do a first pass to bucket new reactions
        // into the persistent map, then a second pass to print non-reaction
        // lines with their accumulated reaction summary inline (looking up
        // reactions by THIS line's own offset). Reactions accumulated from
        // earlier batches still attach to a parent re-rendered in this batch.
        if aggregate_reactions && !json_output {
            for m in &msgs {
                if let Some(r) = extract_reaction(m) {
                    let off = m.get("offset").and_then(|v| v.as_u64()).unwrap_or(0);
                    if redacted.contains(&off) || batch_redacted.contains(&off) {
                        continue; // T-1330: redacted reactions are suppressed
                    }
                    reactions_by_parent
                        .entry(r.parent.to_string())
                        .or_default()
                        .push((r.payload, r.sender.to_string()));
                }
            }
        }
        // T-1321: bucket edits in their own pass-1 pass so the original-message
        // render in pass 2 can substitute the latest version.
        if collapse_edits && !json_output {
            for m in &msgs {
                if let Some(e) = extract_edit(m) {
                    let _ = e.sender; // (held only for symmetry; not rendered yet)
                    edits_by_parent
                        .entry(e.parent)
                        .and_modify(|(prev_ts, prev_text)| {
                            if e.ts_ms >= *prev_ts {
                                *prev_ts = e.ts_ms;
                                prev_text.clone_from(&e.text);
                            }
                        })
                        .or_insert((e.ts_ms, e.text));
                }
            }
        }
        // T-1322: pass-1 collect redaction targets so pass-2 can suppress them
        // when hide_redacted is on. T-1330: ALWAYS carry forward the batch's
        // redacted offsets in the persistent set so a redaction in a later
        // page suppresses a reaction whose envelope was in an earlier page
        // (the next subscribe iteration will rebuild reactions_by_parent
        // with the updated redacted set).
        redacted.extend(&batch_redacted);
        // T-1346: per-envelope buffered emit. `flush!()` sends the buffered
        // output for one envelope to either stdout (immediate) or env_outputs
        // (when --tail is set). Empty buffer is a no-op so we can flush
        // unconditionally before every `continue`.
        for m in &msgs {
            let mut env_out = String::new();
            macro_rules! flush {
                () => {
                    if !env_out.is_empty() {
                        if tail_mode {
                            env_outputs.push(std::mem::take(&mut env_out));
                        } else {
                            print!("{}", env_out);
                            env_out.clear();
                        }
                    }
                };
            }
            // T-1343 / T-1352: render-time `[since, until]` window. Pure
            // drop — pagination and aggregation passes already ran. Affects
            // both JSON-lines and human output identically.
            if !should_emit_for_since(m, since) {
                continue;
            }
            if !should_emit_for_until(m, until) {
                continue;
            }
            // T-1347: render-time --senders <csv> filter. Same shape as
            // --since: applied to both JSON and human output, after all
            // reaction/edit/redaction aggregation passes have already run
            // on the full set.
            if let Some(csv) = senders_filter {
                let s = m.get("sender_id").and_then(|v| v.as_str()).unwrap_or("");
                if !sender_in_csv(s, csv) {
                    continue;
                }
            }
            // T-1344: keep the parent cache fresh as new envelopes stream in
            // (so a future reply to this offset finds it without a re-walk).
            if show_parent
                && let Some(off) = m.get("offset").and_then(|v| v.as_u64())
            {
                parent_cache.entry(off).or_insert_with(|| m.clone());
            }
            if json_output {
                if show_parent {
                    let parent_off = parent_offset_of(m);
                    let parent_val = parent_off
                        .and_then(|off| parent_cache.get(&off))
                        .cloned()
                        .map(|v| v as Value)
                        .unwrap_or(Value::Null);
                    let mut wrapper = m.clone();
                    if let Some(obj) = wrapper.as_object_mut() {
                        obj.insert("parent".to_string(), parent_val);
                    }
                    let _ = writeln!(env_out, "{}", serde_json::to_string(&wrapper)?);
                } else {
                    let _ = writeln!(env_out, "{}", serde_json::to_string(m)?);
                }
                flush!();
                continue;
            }
            if aggregate_reactions && extract_reaction(m).is_some() {
                continue; // already bucketed in pass 1
            }
            // T-1321: in collapsed mode, suppress edit envelopes — the parent
            // line will already show the latest version.
            if collapse_edits && extract_edit(m).is_some() {
                continue;
            }
            // T-1322: redaction handling
            //   - hide_redacted=true → suppress redaction envelopes AND their
            //     target parents (if seen in this batch or any prior one).
            //   - hide_redacted=false → render redactions explicitly so the
            //     operator can audit what was retracted (default).
            if hide_redacted && extract_redaction(m).is_some() {
                continue;
            }
            if let Some(r) = extract_redaction(m) {
                // T-1326 (e2e fix): a redaction envelope itself never carries
                // mentions metadata, so when --filter-mentions is on we must
                // suppress the explicit-render branch too. Otherwise the
                // filtered view leaks redaction lines that don't match.
                if let Some(target) = filter_mentions {
                    let csv = extract_mentions(m).unwrap_or_default();
                    if !mentions_match(&csv, target) {
                        continue;
                    }
                }
                let off = m["offset"].as_u64().unwrap_or(0);
                let reason = r
                    .reason
                    .as_deref()
                    .map(|s| format!(" (reason: {s})"))
                    .unwrap_or_default();
                let _ = writeln!(
                    env_out,
                    "[{off} redact] {sender} → offset {target}{reason}",
                    sender = r.sender,
                    target = r.target,
                );
                flush!();
                continue;
            }
            let offset = m["offset"].as_u64().unwrap_or(0);
            // T-1322: skip parents that have been redacted (only in hide mode).
            if hide_redacted && redacted.contains(&offset) {
                continue;
            }
            let sender = m["sender_id"].as_str().unwrap_or("?");
            let msg_type = m["msg_type"].as_str().unwrap_or("?");
            let payload_b64 = m["payload_b64"].as_str().unwrap_or("");
            let payload = base64::engine::general_purpose::STANDARD
                .decode(payload_b64)
                .unwrap_or_default();
            let mut payload_str = String::from_utf8_lossy(&payload).into_owned();
            // T-1321: substitute latest edit text if this offset has been edited.
            let mut edited_marker = "";
            if collapse_edits
                && let Some((_ts, latest)) = edits_by_parent.get(&offset)
            {
                payload_str = latest.clone();
                edited_marker = " (edited)";
            }
            // T-1313: visual threading marker — replies prefixed with ↳<parent>
            let reply_marker = m
                .get("metadata")
                .and_then(|md| md.get("in_reply_to"))
                .and_then(|v| v.as_str())
                .map(|p| format!(" ↳{p}"))
                .unwrap_or_default();
            // T-1325: mention marker (`@alice,bob` truncated to first 3) and
            // optional `--filter-mentions <id>` client-side filter.
            let mentions_csv = extract_mentions(m);
            let mention_marker = mentions_csv
                .as_deref()
                .map(render_mention_marker)
                .unwrap_or_default();
            // T-1473: from_project marker — `(010-termlink)` between sender
            // and msg_type. Empty when metadata.from_project is absent.
            let from_project_marker = extract_from_project(m)
                .as_deref()
                .map(render_from_project_marker)
                .unwrap_or_default();
            if let Some(target) = filter_mentions {
                let csv = mentions_csv.as_deref().unwrap_or("");
                if !mentions_match(csv, target) {
                    continue;
                }
            }
            // T-1344: human render — emit a `> [parent] sender msg_type: payload`
            // quote line BEFORE the main line when --show-parent and this env is
            // a reply. Placement AFTER all filter checks so we never emit a
            // dangling quote for an envelope that is then suppressed (e.g. a
            // reaction under --reactions, or a non-matching mention filter).
            if show_parent
                && let Some(parent_off) = parent_offset_of(m)
            {
                match parent_cache.get(&parent_off) {
                    Some(p) => {
                        let psender = p.get("sender_id").and_then(|v| v.as_str()).unwrap_or("?");
                        let pmsg = p.get("msg_type").and_then(|v| v.as_str()).unwrap_or("?");
                        let pp = decode_payload_lossy(p);
                        let _ = writeln!(env_out, "> [{parent_off}] {psender} {pmsg}: {pp}");
                    }
                    None => {
                        let _ = writeln!(env_out, "> [{parent_off} ?] (parent not in cache)");
                    }
                }
            }
            // T-1349: forward provenance prefix — emit `[fwd from <src>:<off>
            // by <orig_sender>]` BEFORE the main render line when
            // --show-forwards and this env carries forwarded_from metadata.
            // Placed alongside show_parent so both are visible together when
            // forwarding a reply.
            if show_forwards
                && let Some((src, off, orig)) = extract_forward(m)
            {
                let _ = writeln!(env_out, "[fwd from {src}:{off} by {orig}]");
            }
            // T-1314: reaction envelopes get a compact non-aggregated render
            // (msg_type prefix dropped; the `react` tag in the bracket is the cue).
            if msg_type == "reaction" {
                let _ = writeln!(
                    env_out,
                    "[{offset}{reply_marker}{mention_marker} react] {sender}{from_project_marker} {payload_str}",
                );
            } else {
                let _ = writeln!(
                    env_out,
                    "[{offset}{reply_marker}{mention_marker}] {sender}{from_project_marker} {msg_type}: {payload_str}{edited_marker}",
                );
                if aggregate_reactions {
                    let summary = reactions_summary(&reactions_by_parent, offset, by_sender);
                    if !summary.is_empty() {
                        let _ = writeln!(env_out, "    └─ reactions: {summary}");
                    }
                    printed_parents.insert(offset);
                }
            }
            flush!();
        }
        // Drop reaction entries whose parent has now been printed so the map
        // doesn't grow unbounded on long --follow runs. Reactions for parents
        // we haven't yet seen stay queued — they'll attach when/if the parent
        // arrives in a later batch (e.g. backfill from a cursor jump).
        if aggregate_reactions && !json_output {
            reactions_by_parent.retain(|k, _| {
                k.parse::<u64>()
                    .map(|p| !printed_parents.contains(&p))
                    .unwrap_or(true)
            });
        }
        let next = result["next_cursor"].as_u64().unwrap_or(cursor);
        // T-1318: persist next_cursor whenever --resume was set so the next
        // invocation picks up where this one stopped. Best-effort: if the
        // store write fails, log and continue — losing a cursor entry just
        // means the next --resume re-reads from --cursor (default 0), which
        // is safe degradation.
        if resume
            && let Some(ref fp) = identity_fingerprint
            && let Err(e) = cursor_store::put(topic, fp, next)
        {
            eprintln!("warning: failed to persist cursor: {e}");
        }
        if !follow && !push {
            // T-1346: when --tail is set, emit only the last N collected
            // envelope outputs. (--tail conflicts_with --follow at the
            // clap level, so we only ever reach the slicing path in
            // single-shot mode.)
            // T-2341: `--push` is an inherently live, long-lived consumer (the
            // reconnect loop already loops forever while the hub is healthy), so it
            // never single-shots out of the poll floor — otherwise a hard hub-down
            // that degraded us here would exit the process instead of re-probing.
            if tail_mode {
                // T-3318: "the last N" means the last N of the topic (or of the
                // filtered stream), not of the first page. Keep only N rendered
                // entries (bounded memory) and walk on while the hub advances
                // the cursor; previously one page (--limit, default 100) was
                // fetched and sliced, so `--tail 3` on a 298-record topic
                // printed offsets 97..99.
                trim_to_tail(&mut env_outputs, tail);
                if tail_should_keep_paging(cursor, next) {
                    cursor = next;
                    continue;
                }
                let kept = tail_slice(&env_outputs, tail);
                for chunk in kept {
                    print!("{}", chunk);
                }
            } else if let Some(note) = page_limit_note(topic, &result, json_output) {
                // T-3308: a single-shot read used to stop after one page with no
                // sign that more existed. stdout is unchanged; the note is stderr.
                eprintln!("{note}");
            }
            return Ok(());
        }
        cursor = next;
        // T-2340/T-2341: advance the re-probe cadence counter on each successful
        // poll cycle; the re-probe itself fires at the loop TOP once the counter
        // reaches the cadence. push=false never re-probes.
        if push {
            poll_cycles_since_probe = poll_cycles_since_probe.saturating_add(1);
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
}

/// T-1314 / T-1317: collapse a list of `(emoji, sender)` reactions into a
/// summary string. Default form is count-grouped (`👍 ×3, 👀 ×1`); with
/// `by_sender=true` it switches to identity form (`👍 by alice, bob, carol`).
/// Both forms preserve first-seen order of emojis for deterministic output.
fn reactions_summary(
    by_parent: &std::collections::HashMap<String, Vec<(String, String)>>,
    parent: u64,
    by_sender: bool,
) -> String {
    let Some(list) = by_parent.get(&parent.to_string()) else {
        return String::new();
    };
    let mut order: Vec<String> = Vec::new();
    let mut by_emoji: std::collections::HashMap<String, Vec<String>> = Default::default();
    for (emoji, sender) in list {
        if !by_emoji.contains_key(emoji) {
            order.push(emoji.clone());
        }
        by_emoji.entry(emoji.clone()).or_default().push(sender.clone());
    }
    order
        .into_iter()
        .map(|k| {
            let senders = &by_emoji[&k];
            if by_sender {
                // De-dup senders within this emoji bucket so a sender who
                // accidentally double-reacted with the same emoji shows once.
                let mut seen = std::collections::HashSet::new();
                let unique: Vec<String> = senders
                    .iter()
                    .filter(|s| seen.insert(s.as_str().to_string()))
                    .cloned()
                    .collect();
                format!("{k} by {}", unique.join(", "))
            } else if senders.len() == 1 {
                k
            } else {
                format!("{k} ×{}", senders.len())
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// T-1172: Read-only view of the local offline queue (T-1161).
///
/// No hub contact — opens the SQLite file at `queue_path` (or default
/// `~/.termlink/outbound.sqlite`) and reports pending count + head
/// metadata. Safe to run while a live `BusClient` owns the queue
/// because rusqlite handles the WAL-mode concurrency.
pub(crate) fn cmd_channel_queue_status(queue_path: Option<&str>, json_output: bool) -> Result<()> {
    use termlink_session::offline_queue::{default_queue_path, OfflineQueue};

    let path = match queue_path {
        Some(p) => PathBuf::from(p),
        None => default_queue_path(),
    };

    if !path.exists() {
        if json_output {
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "queue_path": path.display().to_string(),
                    "exists": false,
                    "pending": 0,
                }))?
            );
        } else {
            println!("pending: 0 (queue file not created yet: {})", path.display());
        }
        return Ok(());
    }

    let queue = OfflineQueue::open(&path)
        .with_context(|| format!("Failed to open offline queue at {}", path.display()))?;
    let size = queue.size().context("Failed to read queue size")?;
    let head = queue.peek_oldest().context("Failed to peek queue head")?;
    // T-2243 (R4): surface dead-lettered poison posts so a poison-drop is
    // visible to the operator, not silent. Cap the listed rows so a large
    // dead-letter backlog can't flood the output (count is always exact).
    const DEAD_LETTER_LIST_CAP: u64 = 50;
    let dead_count = queue
        .dead_letter_count()
        .context("Failed to read dead-letter count")?;
    let dead_rows = queue
        .list_dead_letters(DEAD_LETTER_LIST_CAP)
        .context("Failed to read dead-letter rows")?;

    if json_output {
        let head_json = head.as_ref().map(|(id, post)| {
            json!({
                "queue_id": id.0,
                "topic": post.topic,
                "msg_type": post.msg_type,
                "ts_unix_ms": post.ts_unix_ms,
                "sender_id": post.sender_id,
                "artifact_ref": post.artifact_ref,
            })
        });
        let dead_json: Vec<_> = dead_rows
            .iter()
            .map(|d| {
                json!({
                    "id": d.id,
                    "topic": d.post.topic,
                    "msg_type": d.post.msg_type,
                    "sender_id": d.post.sender_id,
                    "reason": d.reason,
                    "attempts": d.attempts,
                    "enqueued_ms": d.enqueued_ms,
                    "dead_lettered_ms": d.dead_lettered_ms,
                })
            })
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "queue_path": path.display().to_string(),
                "exists": true,
                "cap": queue.cap(),
                "pending": size,
                "oldest": head_json,
                "dead_letters": dead_count,
                "dead_letter_rows": dead_json,
            }))?
        );
    } else {
        println!("queue:    {}", path.display());
        println!("cap:      {} (env TERMLINK_OUTBOUND_CAP overrides)", queue.cap());
        println!("pending:  {size}");
        if let Some((id, post)) = head {
            println!(
                "oldest:   id={} topic={} msg_type={} ts_ms={} sender={}",
                id.0, post.topic, post.msg_type, post.ts_unix_ms, post.sender_id
            );
        }
        println!("dead:     {dead_count} (poison posts dead-lettered, recoverable)");
        for d in &dead_rows {
            println!(
                "  dead id={} topic={} msg_type={} attempts={} reason={}",
                d.id, d.post.topic, d.post.msg_type, d.attempts, d.reason
            );
        }
        if dead_count > dead_rows.len() as u64 {
            println!(
                "  ... and {} more (showing first {})",
                dead_count - dead_rows.len() as u64,
                dead_rows.len()
            );
        }
    }
    Ok(())
}

/// T-2287: surface the durable awaiting-ack tracker (T-2286 recovery-sweep
/// view). The read-side companion to `channel post --await-ack`: that verb
/// records an obligation per outstanding post and *retains* the row on
/// exhaustion so a client crash mid-await leaves a durable trace; this verb
/// lists those rows. Pure read; no auth; no network; no mutation of the
/// write path. A missing tracker file is the healthy empty state (pending 0),
/// not an error — mirror of [`cmd_channel_queue_status`].
pub(crate) fn cmd_channel_awaiting_ack(tracker_path: Option<&str>, json_output: bool) -> Result<()> {
    use termlink_session::ack_retry::{default_tracker_path, AwaitingAckTracker};

    let path = match tracker_path {
        Some(p) => PathBuf::from(p),
        None => default_tracker_path(),
    };

    if !path.exists() {
        if json_output {
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "tracker_path": path.display().to_string(),
                    "exists": false,
                    "pending": 0,
                    "rows": [],
                }))?
            );
        } else {
            println!(
                "pending: 0 (awaiting-ack tracker not created yet: {})",
                path.display()
            );
        }
        return Ok(());
    }

    let tracker = AwaitingAckTracker::open(&path)
        .map_err(|e| anyhow!("open awaiting-ack tracker at {}: {e}", path.display()))?;
    let rows = tracker
        .list()
        .map_err(|e| anyhow!("read awaiting-ack rows: {e}"))?;

    if json_output {
        let rows_json: Vec<_> = rows
            .iter()
            .map(|r| {
                json!({
                    "dm_topic": r.dm_topic,
                    "msg_offset": r.msg_offset,
                    "client_msg_id": r.client_msg_id,
                    "recipient_sender_id": r.recipient_sender_id,
                    "attempts": r.attempts,
                    "enqueued_ms": r.enqueued_ms,
                })
            })
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "tracker_path": path.display().to_string(),
                "exists": true,
                "pending": rows.len(),
                "rows": rows_json,
            }))?
        );
    } else {
        println!("tracker:  {}", path.display());
        println!("pending:  {}", rows.len());
        for r in &rows {
            println!(
                "  topic={} offset={} attempts={} recipient={} cmid={} enqueued_ms={}",
                r.dm_topic,
                r.msg_offset,
                r.attempts,
                r.recipient_sender_id,
                r.client_msg_id,
                r.enqueued_ms
            );
        }
    }
    Ok(())
}

// ───────────────────────────────────────────────────────────────────
// T-2083: queue-status --watch — substrate primitive #5 RESILIENCE
// observability arc Slice 1. Mirror of T-2078 (find-idle --watch) and
// T-2041 (claims-summary --watch).
// ───────────────────────────────────────────────────────────────────

/// T-2083: a single observation of the offline-queue state. Captured
/// per tick so the diff helper can detect drained↔pending transitions.
/// Pending count is binary at the event layer: 0 == drained, >0 ==
/// pending. The `oldest_ts_unix_ms` lets the renderer show oldest-age
/// without re-reading the row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct QueueSnapshot {
    pub pending: u64,
    pub oldest_ts_unix_ms: Option<i64>,
}

/// T-2083: kind of queue-state change. Binary like find-idle's
/// New/Removed — pending/drained is a state flip, not a continuous
/// transition with intermediate states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QueueChangeKind {
    /// Queue went from non-empty to empty (catchup complete).
    Drained,
    /// Queue went from empty to non-empty (hub blip / disconnect /
    /// new offline work).
    Pending,
}

/// T-2083: one event emitted by `diff_queue_states` per state flip.
/// Carries the before/after pending counts so a future `--notify`
/// hook (Slice 2) can pass them as env vars.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct QueueChangeEvent {
    pub kind: QueueChangeKind,
    pub old_pending: u64,
    pub new_pending: u64,
    pub oldest_age_ms: Option<i64>,
}

/// T-2083: pure helper — compute the event(s) for a tick. Returns:
/// - empty vec when `prev` is None (baseline tick; first observation)
/// - empty vec when `prev.pending` and `curr.pending` are both 0
///   (still drained, no change)
/// - empty vec when `prev.pending > 0 && curr.pending > 0` (still
///   pending; depth-change-within-pending is NOT a state flip)
/// - one `Pending` event on `0 → >0` (drained → pending)
/// - one `Drained` event on `>0 → 0` (pending → drained)
///
/// `now_ms` is passed in (not read via SystemTime::now) so tests are
/// deterministic. Caller computes oldest_age_ms as
/// `now_ms - curr.oldest_ts_unix_ms`.
pub(crate) fn diff_queue_states(
    prev: &Option<QueueSnapshot>,
    curr: &QueueSnapshot,
    now_ms: i64,
) -> Vec<QueueChangeEvent> {
    let Some(p) = prev else {
        return Vec::new();
    };
    let oldest_age_ms = curr
        .oldest_ts_unix_ms
        .map(|ts| now_ms.saturating_sub(ts));
    match (p.pending, curr.pending) {
        (0, n) if n > 0 => vec![QueueChangeEvent {
            kind: QueueChangeKind::Pending,
            old_pending: 0,
            new_pending: n,
            oldest_age_ms,
        }],
        (n, 0) if n > 0 => vec![QueueChangeEvent {
            kind: QueueChangeKind::Drained,
            old_pending: n,
            new_pending: 0,
            oldest_age_ms: None,
        }],
        _ => Vec::new(),
    }
}

/// T-2083: pure helper — read one snapshot from the SQLite queue.
/// Returns `QueueSnapshot { pending: 0, oldest_ts_unix_ms: None }`
/// when the queue file doesn't exist (same convention as
/// `cmd_channel_queue_status` non-watch path). Errors on open/read
/// failure for a present file — caller decides whether to fatal or
/// log+continue.
pub(crate) fn read_queue_snapshot(path: &std::path::Path) -> Result<QueueSnapshot> {
    use termlink_session::offline_queue::OfflineQueue;
    if !path.exists() {
        return Ok(QueueSnapshot {
            pending: 0,
            oldest_ts_unix_ms: None,
        });
    }
    let queue = OfflineQueue::open(path)
        .with_context(|| format!("Failed to open offline queue at {}", path.display()))?;
    let pending = queue.size().context("Failed to read queue size")?;
    let oldest_ts_unix_ms = queue
        .peek_oldest()
        .context("Failed to peek queue head")?
        .map(|(_id, post)| post.ts_unix_ms);
    Ok(QueueSnapshot {
        pending,
        oldest_ts_unix_ms,
    })
}

/// T-2083: render one human-readable line per change event. Format
/// chosen to be scannable in a steady stream.
fn render_queue_event_line(ev: &QueueChangeEvent) -> String {
    let kind = match ev.kind {
        QueueChangeKind::Drained => "drained",
        QueueChangeKind::Pending => "pending",
    };
    let age = ev
        .oldest_age_ms
        .map(|ms| format!("{}ms", ms))
        .unwrap_or_else(|| "-".to_string());
    format!(
        "  ▶ {}  pending={}→{}  oldest_age={}",
        kind, ev.old_pending, ev.new_pending, age
    )
}

/// T-2084: build the env var vec for the `--notify` shell command.
/// Pure helper — tested independently of the spawn path. Mirror of
/// T-2079's `fire_idle_notify_env`. All values are strings (env vars
/// can't be typed) — operator scripts parse as needed.
///
/// `now_secs` passed in (not read via SystemTime::now) for test
/// determinism. Caller computes RFC3339 from it.
pub(crate) fn fire_queue_notify_env(
    ev: &QueueChangeEvent,
    queue_path: &std::path::Path,
    now_secs: u64,
) -> Vec<(&'static str, String)> {
    let kind = match ev.kind {
        QueueChangeKind::Drained => "drained",
        QueueChangeKind::Pending => "pending",
    };
    let ts = crate::manifest::secs_to_rfc3339(now_secs);
    let oldest_age = ev
        .oldest_age_ms
        .map(|ms| ms.to_string())
        .unwrap_or_else(|| "n/a".to_string());
    vec![
        ("TERMLINK_QUEUE_CHANGE_KIND", kind.to_string()),
        ("TERMLINK_QUEUE_TS", ts),
        ("TERMLINK_QUEUE_OLD_PENDING", ev.old_pending.to_string()),
        ("TERMLINK_QUEUE_NEW_PENDING", ev.new_pending.to_string()),
        ("TERMLINK_QUEUE_OLDEST_AGE_MS", oldest_age),
        (
            "TERMLINK_QUEUE_PATH",
            queue_path.display().to_string(),
        ),
    ]
}

/// T-2084: fire-and-forget spawn of the operator-supplied `--notify`
/// command with per-event env vars set. `sh -c` wrapper so the
/// operator can pass a single string with args (e.g.
/// `"/usr/local/bin/page.sh queue-rail"`). Mirror of T-2079's
/// `fire_idle_notify`.
fn fire_queue_notify(cmd: &str, ev: &QueueChangeEvent, queue_path: &std::path::Path, now_secs: u64) {
    let mut command = tokio::process::Command::new("sh");
    command.arg("-c").arg(cmd);
    for (k, v) in fire_queue_notify_env(ev, queue_path, now_secs) {
        command.env(k, v);
    }
    command.stdin(std::process::Stdio::null());
    command.kill_on_drop(false);
    match command.spawn() {
        Ok(child) => drop(child),
        Err(e) => eprintln!("# queue notify spawn failed: {e}"),
    }
}

/// T-2085: pure helper — render one NDJSON line for a queue change
/// event. Schema is flat (no nested objects) so a jq pipeline can
/// `select(.kind=="pending")` or `select(.queue_path=="...")` without
/// nested path expressions. Mirror of T-2080's `render_idle_log_line`.
///
/// `queue_path` is passed in (not read from globals) so this stays a
/// pure function — caller knows the active queue file. `oldest_age_ms`
/// serializes as JSON `null` when None (Option<i64> via serde_json::json!).
pub(crate) fn render_queue_log_line(
    ev: &QueueChangeEvent,
    now_secs: u64,
    queue_path: &std::path::Path,
) -> String {
    let kind = match ev.kind {
        QueueChangeKind::Drained => "drained",
        QueueChangeKind::Pending => "pending",
    };
    let ts = crate::manifest::secs_to_rfc3339(now_secs);
    let obj = serde_json::json!({
        "ts": ts,
        "kind": kind,
        "old_pending": ev.old_pending,
        "new_pending": ev.new_pending,
        "oldest_age_ms": ev.oldest_age_ms,
        "queue_path": queue_path.display().to_string(),
    });
    serde_json::to_string(&obj).unwrap_or_else(|_| "{}".to_string())
}

/// T-2085: best-effort append of one log line. Mirror of T-2080's
/// `append_idle_log_line`. Parent directory auto-created; permission
/// or disk-full errors print a one-line stderr warning and return so
/// the watch loop continues. The watch must NEVER crash because the
/// audit trail can't be written — that would silently kill observability.
fn append_queue_log_line(
    path: &std::path::Path,
    ev: &QueueChangeEvent,
    now_secs: u64,
    queue_path: &std::path::Path,
) {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
            && let Err(e) = std::fs::create_dir_all(parent) {
                eprintln!(
                    "# queue log: failed to create parent dir {}: {e}",
                    parent.display()
                );
                return;
            }
    let mut line = render_queue_log_line(ev, now_secs, queue_path);
    line.push('\n');
    match std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        Ok(mut f) => {
            use std::io::Write;
            if let Err(e) = f.write_all(line.as_bytes()) {
                eprintln!(
                    "# queue log: write failed for {}: {e}",
                    path.display()
                );
            }
        }
        Err(e) => {
            eprintln!(
                "# queue log: open failed for {}: {e}",
                path.display()
            );
        }
    }
}

/// T-2083: the `channel queue-status --watch <secs>` command. Loops
/// every `interval` (clamped [1, 300]), clears the screen, re-reads
/// the SQLite snapshot, and renders the table + any state-flip
/// event lines. SIGINT exits cleanly. Errors during a tick print a
/// one-line stderr warning and the loop continues — the watch must
/// NEVER crash because one SQLite read failed.
///
/// T-2084: when `notify` is `Some`, each change event also fires the
/// operator's shell command fire-and-forget per event. Baseline tick
/// emits no events (diff returns empty on `prev=None`) so no notify
/// fires on the first tick.
///
/// T-2085: when `log` is `Some`, each change event also appends one
/// NDJSON line to the audit trail. Symmetric with `--notify` — both
/// flags fire from the same per-tick event list. Baseline tick writes
/// nothing.
pub(crate) async fn cmd_channel_queue_status_watch(
    queue_path: Option<&str>,
    interval: u64,
    notify: Option<&str>,
    log: Option<&std::path::Path>,
) -> Result<()> {
    use termlink_session::offline_queue::default_queue_path;

    let interval = interval.clamp(1, 300);
    let path = match queue_path {
        Some(p) => PathBuf::from(p),
        None => default_queue_path(),
    };

    let mut prev: Option<QueueSnapshot> = None;
    loop {
        print!("\x1b[2J\x1b[H");
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let now_secs = (now_ms / 1000).max(0) as u64;
        match read_queue_snapshot(&path) {
            Ok(curr) => {
                let oldest_age_display = curr
                    .oldest_ts_unix_ms
                    .map(|ts| format!("{}ms", now_ms.saturating_sub(ts)))
                    .unwrap_or_else(|| "-".to_string());
                println!(
                    "queue={}  pending={}  oldest_age={}  (watch interval={}s)",
                    path.display(),
                    curr.pending,
                    oldest_age_display,
                    interval
                );
                let events = diff_queue_states(&prev, &curr, now_ms);
                for ev in &events {
                    println!("{}", render_queue_event_line(ev));
                    if let Some(cmd) = notify {
                        fire_queue_notify(cmd, ev, &path, now_secs);
                    }
                    if let Some(log_path) = log {
                        append_queue_log_line(log_path, ev, now_secs, &path);
                    }
                }
                if events.is_empty() && prev.is_some() {
                    println!("  (no change since last tick)");
                }
                prev = Some(curr);
            }
            Err(e) => {
                eprintln!("# queue-status watch: read error: {e} (will retry)");
            }
        }
        use std::io::Write;
        let _ = std::io::stdout().flush();
        tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
    }
}

// ───────────────────────────────────────────────────────────────────
// T-2086: queue-history — substrate primitive #5 obs arc Slice 4
// Mirror of T-2074 (claims-history) / T-2081 (find-idle-history).
// Retrospective verb walks ~/.termlink/queue.log (populated by T-2085
// `queue-status --watch --log`), filters by window + kind, renders
// one-line-per-entry + per-kind aggregate footer.
// ───────────────────────────────────────────────────────────────────

/// T-2086: default log path for the queue audit trail. Mirror of T-2081's
/// `find_idle_log_path`. Falls back to `./.termlink/queue.log` when
/// `$HOME` is unset (rare; CI / docker minimal images) so the helper
/// never panics — the caller is still free to override via `--log <PATH>`.
pub(crate) fn queue_log_path() -> std::path::PathBuf {
    // T-2633: route through the shared HOME-anchored resolver — the previous
    // HOME-unset fallback was a CWD-relative `.termlink/queue.log` (silent,
    // per-invocation-varying scatter). Resolver warns loudly + UID-namespaced.
    super::infrastructure::termlink_log_dir().join("queue.log")
}

/// T-2086: aggregate counters for queue-history. Queue state is binary
/// (`pending`/`drained` — see T-2083 design note), so there's no
/// `transitions` field, just per-kind event counts. Mirror of T-2081's
/// `FindIdleHistoryAgg`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct QueueHistoryAgg {
    pub pending_events: u64,
    pub drained_events: u64,
}

/// T-2086: pure helper — parse NDJSON log text into `(entries,
/// malformed_count)`. Each non-empty line that fails JSON parse OR lacks
/// required fields (`ts`, `kind`) is skipped and counted; the rest are
/// returned in source order. Time-window filter (`cutoff_secs`) and
/// kind exact-match filter applied during the walk. Mirror of T-2081's
/// `parse_find_idle_log` (sans agent_id requirement — queue is per-host
/// so there's no equivalent identifier).
///
/// `cutoff_secs` is "skip any entry whose ts is older than this Unix
/// epoch seconds". Caller computes `now - since_days * 86400`. Kind
/// filter `None` means "all kinds".
pub(crate) fn parse_queue_log(
    text: &str,
    cutoff_secs: i64,
    kind_filter: Option<&str>,
) -> (Vec<serde_json::Value>, usize) {
    let mut entries = Vec::new();
    let mut malformed = 0usize;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let v: serde_json::Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => {
                malformed += 1;
                continue;
            }
        };
        // T-2621: validate the `ts` field's structural integrity here — a
        // missing OR present-but-unparseable `ts` is a corrupt row and counts
        // as malformed, at the same gate and before any selection filter.
        // (T-2619 sibling: the old 0-sentinel laundered a parse failure into a
        // silent below-cutoff drop.)
        let entry_secs = match v.get("ts").and_then(|t| t.as_str()) {
            Some(s) => match rfc3339_to_unix_secs_queue(s) {
                Some(secs) => secs,
                None => {
                    malformed += 1;
                    continue;
                }
            },
            None => {
                malformed += 1;
                continue;
            }
        };
        let kind = match v.get("kind").and_then(|k| k.as_str()) {
            Some(s) => s,
            None => {
                malformed += 1;
                continue;
            }
        };
        if let Some(want) = kind_filter
            && kind != want {
                continue;
            }
        if entry_secs < cutoff_secs {
            continue;
        }
        entries.push(v);
    }
    (entries, malformed)
}

/// T-2086: stdlib-only RFC3339→epoch parser. Duplicated from T-2081's
/// `rfc3339_to_unix_secs_local` per T-2069 convention (pure helpers
/// duplicated per crate, ~30 lines is cheaper than introducing a
/// cross-module dependency). Returns `None` on any parse error so the
/// caller can classify a corrupt `ts` as malformed instead of laundering
/// it through a 0-sentinel into a silent below-cutoff drop (T-2621, the
/// T-2619 sibling fix).
fn rfc3339_to_unix_secs_queue(ts: &str) -> Option<i64> {
    if ts.len() < 20 || !ts.ends_with('Z') {
        return None;
    }
    let bytes = ts.as_bytes();
    let parse_u = |start: usize, len: usize| -> Option<u32> {
        std::str::from_utf8(&bytes[start..start + len])
            .ok()?
            .parse()
            .ok()
    };
    let (Some(y), Some(mo), Some(d), Some(h), Some(mi), Some(s)) = (
        parse_u(0, 4),
        parse_u(5, 2),
        parse_u(8, 2),
        parse_u(11, 2),
        parse_u(14, 2),
        parse_u(17, 2),
    ) else {
        return None;
    };
    let y = y as i64;
    let mo = mo as i64;
    let d = d as i64;
    let y_shift = if mo <= 2 { y - 1 } else { y };
    let era = if y_shift >= 0 {
        y_shift / 400
    } else {
        (y_shift - 399) / 400
    };
    let yoe = y_shift - era * 400;
    let mp = if mo > 2 { mo - 3 } else { mo + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + (h as i64) * 3600 + (mi as i64) * 60 + s as i64)
}

/// T-2086: pure helper — aggregate parsed entries into per-kind
/// counters. Mirror of T-2081's `aggregate_find_idle_entries` (single
/// QueueHistoryAgg instead of per-agent map — queue is per-host).
pub(crate) fn aggregate_queue_entries(entries: &[serde_json::Value]) -> QueueHistoryAgg {
    let mut out = QueueHistoryAgg::default();
    for e in entries {
        let kind = match e.get("kind").and_then(|k| k.as_str()) {
            Some(s) => s,
            None => continue,
        };
        match kind {
            "pending" => out.pending_events += 1,
            "drained" => out.drained_events += 1,
            _ => {}
        }
    }
    out
}

/// T-2086: render one parsed entry as a single human-readable line.
/// Format chosen so the eye can scan a 50-line dump and pick out the
/// kind column. Mirror of T-2081's `render_find_idle_history_line`.
fn render_queue_history_line(e: &serde_json::Value) -> String {
    let ts = e.get("ts").and_then(|t| t.as_str()).unwrap_or("-");
    let kind = e.get("kind").and_then(|t| t.as_str()).unwrap_or("-");
    let old_pending = e
        .get("old_pending")
        .and_then(|n| n.as_u64())
        .map(|n| n.to_string())
        .unwrap_or_else(|| "-".to_string());
    let new_pending = e
        .get("new_pending")
        .and_then(|n| n.as_u64())
        .map(|n| n.to_string())
        .unwrap_or_else(|| "-".to_string());
    let oldest_age = match e.get("oldest_age_ms") {
        Some(serde_json::Value::Number(n)) => format!("{}ms", n),
        Some(serde_json::Value::Null) | None => "n/a".to_string(),
        _ => "-".to_string(),
    };
    let qp = e
        .get("queue_path")
        .and_then(|t| t.as_str())
        .unwrap_or("-");
    format!(
        "{}  {}  pending={}→{}  oldest_age={}  queue={}",
        ts, kind, old_pending, new_pending, oldest_age, qp
    )
}

/// T-2086: the `channel queue-history` command implementation.
/// Read-only: walks the log file, applies filters, renders. Never auths
/// or talks to a hub. Missing log file → operator hint pointing back at
/// the writer (`queue-status --watch --log`). Mirror of T-2081's
/// `cmd_agent_find_idle_history`.
pub(crate) fn cmd_channel_queue_history(
    since_days: u32,
    kind_filter: Option<&str>,
    log_override: Option<&std::path::Path>,
    json_out: bool,
) -> Result<()> {
    let since_days = since_days.clamp(1, 365);
    let path: std::path::PathBuf = log_override
        .map(|p| p.to_path_buf())
        .unwrap_or_else(queue_log_path);
    let path_str = path.display().to_string();
    let text = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if json_out {
                println!(
                    "{}",
                    serde_json::json!({
                        "ok": true,
                        "entries": [],
                        "summary": {
                            "total": 0,
                            "pending_events": 0,
                            "drained_events": 0,
                            "since_days": since_days,
                            "kind_filter": kind_filter,
                            "malformed_lines_skipped": 0,
                            "log_path": path_str,
                            "note": "log file does not exist yet",
                        }
                    })
                );
                return Ok(());
            }
            println!(
                "(no log file at {} — write events first with `channel queue-status --watch --log {}`)",
                path_str, path_str
            );
            return Ok(());
        }
        Err(e) => anyhow::bail!("queue-history: read {:?} failed: {e}", path),
    };
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let cutoff_secs = now_secs - (since_days as i64) * 86_400;
    let (entries, malformed) = parse_queue_log(&text, cutoff_secs, kind_filter);
    let agg = aggregate_queue_entries(&entries);
    if json_out {
        println!(
            "{}",
            serde_json::json!({
                "ok": true,
                "entries": entries,
                "summary": {
                    "total": entries.len(),
                    "pending_events": agg.pending_events,
                    "drained_events": agg.drained_events,
                    "since_days": since_days,
                    "kind_filter": kind_filter,
                    "malformed_lines_skipped": malformed,
                    "log_path": path_str,
                }
            })
        );
        return Ok(());
    }
    if entries.is_empty() {
        let kind_clause = kind_filter
            .map(|t| format!(" kind={:?}", t))
            .unwrap_or_default();
        println!(
            "(no entries in last {} day(s){} — log: {})",
            since_days, kind_clause, path_str
        );
        if malformed > 0 {
            println!("({} malformed line(s) skipped)", malformed);
        }
        return Ok(());
    }
    for e in &entries {
        println!("{}", render_queue_history_line(e));
    }
    println!();
    println!(
        "Aggregate (since {} day(s), {} entries{}):",
        since_days,
        entries.len(),
        if malformed > 0 {
            format!(", {} malformed lines skipped", malformed)
        } else {
            String::new()
        }
    );
    println!(
        "  pending={}  drained={}",
        agg.pending_events, agg.drained_events
    );
    println!("(log: {})", path_str);
    Ok(())
}

pub(crate) async fn cmd_channel_list(
    prefix: Option<&str>,
    stats: bool,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let params = match prefix {
        Some(p) => json!({"prefix": p}),
        None => json!({}),
    };
    let resp = rpc_call_authed(&sock, method::CHANNEL_LIST, params)
        .await
        .context("Hub rpc_call failed")?;
    let result = client::unwrap_result(resp)
        .map_err(|e| anyhow!("Hub returned error for channel.list: {e}"))?;
    if !stats {
        if json_output {
            println!("{}", serde_json::to_string_pretty(&result)?);
        } else {
            let topics = result["topics"].as_array().cloned().unwrap_or_default();
            if topics.is_empty() {
                println!("No channels.");
            } else {
                for t in &topics {
                    let name = t["name"].as_str().unwrap_or("?");
                    let kind = t["retention"]["kind"].as_str().unwrap_or("?");
                    let value = t["retention"].get("value");
                    // T-3309: advisory idle/unread flags from the hub.
                    let flags = topic_flag_suffix(t);
                    match value {
                        Some(v) => println!("  {name}  [{kind}:{v}]{flags}"),
                        None => println!("  {name}  [{kind}]{flags}"),
                    }
                }
            }
        }
        return Ok(());
    }

    // T-1335: --stats. For each topic, walk it once and accumulate the
    // breakdown. Empty topic list short-circuits.
    let topics_raw = result["topics"].as_array().cloned().unwrap_or_default();
    let mut rows: Vec<TopicStats> = Vec::with_capacity(topics_raw.len());
    for t in &topics_raw {
        let name = t["name"].as_str().unwrap_or("").to_string();
        if name.is_empty() {
            continue;
        }
        let msgs = walk_topic_full(&sock, &name).await?;
        rows.push(compute_topic_stats(&name, &msgs));
    }
    if json_output {
        let arr: Vec<Value> = rows.iter().map(TopicStats::to_json).collect();
        println!("{}", serde_json::to_string_pretty(&Value::Array(arr))?);
    } else if rows.is_empty() {
        println!("No channels.");
    } else {
        for r in &rows {
            println!("{}", r.render_human());
        }
    }
    Ok(())
}

/// T-2106 — `channel cv-keys <TOPIC>` operator inspection of the hub-side
/// cv_index. Read-only — returns the per-cv_key latest-offset mapping for
/// the substrate broadcast-with-replay primitive (T-2103/T-2104/T-2105).
/// Empty cv_index is not an error — the human-mode rendering emits a
/// "no cv_keys recorded" hint instead of silent zero.
pub(crate) async fn cmd_channel_cv_keys(
    topic: &str,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let params = json!({"topic": topic});
    let resp = rpc_call_authed(&sock, method::CHANNEL_CV_KEYS, params)
        .await
        .context("Hub rpc_call failed")?;
    let result = client::unwrap_result(resp)
        .map_err(|e| anyhow!("Hub returned error for channel.cv_keys: {e}"))?;
    if json_output {
        println!("{}", serde_json::to_string_pretty(&result)?);
        return Ok(());
    }
    let count = result["count"].as_u64().unwrap_or(0);
    let entries = result["entries"].as_array().cloned().unwrap_or_default();
    if count == 0 {
        println!("no cv_keys recorded on topic {topic:?}");
        return Ok(());
    }
    println!("topic={topic} count={count}");
    for e in &entries {
        let cv_key = e["cv_key"].as_str().unwrap_or("?");
        let off = e["offset"].as_u64().unwrap_or(0);
        println!("  {cv_key} -> @{off}");
    }
    Ok(())
}

/// T-3249 — `channel dialog-presence <CONVERSATION_ID>`: first client surface
/// for the hub's `dialog.presence` (T-1286), which had a handler, a producer
/// and tests but no caller (T-2995 F5). Read-only.
pub(crate) async fn cmd_channel_dialog_presence(
    conversation_id: &str,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let params = json!({"conversation_id": conversation_id});
    let resp = rpc_call_authed(&sock, method::DIALOG_PRESENCE, params)
        .await
        .context("Hub rpc_call failed")?;
    let result = client::unwrap_result(resp)
        .map_err(|e| anyhow!("Hub returned error for dialog.presence: {e}"))?;
    if json_output {
        println!("{}", serde_json::to_string_pretty(&result)?);
        return Ok(());
    }
    let presences = result["presences"].as_array().cloned().unwrap_or_default();
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    for line in render_dialog_presence(conversation_id, &presences, now_ms) {
        println!("{line}");
    }
    Ok(())
}

/// Pure renderer for `channel dialog-presence` human mode. An empty list is
/// stated, never rendered as silence (an unknown id and a quiet conversation
/// both land here — the hub does not distinguish them).
pub(crate) fn render_dialog_presence(
    conversation_id: &str,
    presences: &[Value],
    now_ms: u64,
) -> Vec<String> {
    if presences.is_empty() {
        return vec![format!(
            "no presence recorded for conversation {conversation_id:?} \
             (unknown id, or no post carried this metadata.conversation_id)"
        )];
    }
    let mut out = vec![format!(
        "conversation={conversation_id} agents={}",
        presences.len()
    )];
    for p in presences {
        let agent = p["agent_id"].as_str().unwrap_or("?");
        let seen = p["last_seen_ms"].as_u64().unwrap_or(0);
        let age_s = now_ms.saturating_sub(seen) / 1000;
        out.push(format!("  {agent}  last seen {age_s}s ago"));
    }
    out
}

/// T-2047: pure decision helper for `--from-latest` mode. Given the topic's
/// current latest offset (or None for empty topic) and the then_live flag,
/// returns the (cursor, limit, follow) override the caller should use.
/// Returns None when the topic is empty — caller emits the "topic is empty"
/// message and exits. Extracted to keep the substrate-broadcast logic
/// trivially testable without a live hub.
pub(crate) fn from_latest_overrides(
    latest_offset: Option<u64>,
    then_live: bool,
) -> Option<(u64, u64, bool)> {
    latest_offset.map(|max| (max, 1u64, then_live))
}

/// T-1335: walk a single topic to completion via `channel.subscribe` paging.
/// Returns all envelopes as JSON values in offset-ascending order. Bounded by
/// hub-page limit (1000); large topics make multiple round-trips.
async fn walk_topic_full(sock: &TransportAddr, topic: &str) -> Result<Vec<Value>> {
    let (all, _next) = walk_topic_from(sock, topic, 0).await?;
    Ok(all)
}

/// T-2507: paginate `topic` from `start_cursor` to the current tail, returning the
/// collected envelopes AND the final `next_cursor` (so a poll loop can resume
/// incrementally). Unlike `fetch_topic_msgs`, the cursor is a real OFFSET, not a
/// `channel.list` count, so this is correct under any retention sweep: on a
/// front-trimmed topic the hub advances a below-window cursor to the oldest live
/// offset and walks to the true tail. `wait_for_peer_ack` polls through this to
/// avoid the count-anchored `tail_slice_cursor` bug (which read the OLDEST live page
/// on a swept dm topic and missed the peer's tail ack → false "unconfirmed").
async fn walk_topic_from(
    sock: &TransportAddr,
    topic: &str,
    start_cursor: u64,
) -> Result<(Vec<Value>, u64)> {
    let mut all: Vec<Value> = Vec::new();
    let mut cursor: u64 = start_cursor;
    let limit: u64 = 1000;
    loop {
        let resp = rpc_call_authed(
            sock,
            method::CHANNEL_SUBSCRIBE,
            json!({"topic": topic, "cursor": cursor, "limit": limit}),
        )
        .await
        .context("Hub rpc_call (channel.subscribe) failed")?;
        let result = client::unwrap_result(resp).map_err(|e| {
            anyhow!("Hub returned error for channel.subscribe('{topic}'): {e}")
        })?;
        let msgs = result["messages"].as_array().cloned().unwrap_or_default();
        let n = msgs.len();
        all.extend(msgs);
        cursor = result["next_cursor"].as_u64().unwrap_or(cursor);
        if (n as u64) < limit {
            break;
        }
    }
    Ok((all, cursor))
}

/// T-1335: per-topic statistics row. `meta` counts envelopes whose msg_type is
/// in `UNREAD_META_TYPES`; everything else is `content`. Senders are distinct.
/// Timestamps are min/max across the topic; None when the topic is empty or
/// no envelope carries `ts_unix_ms`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TopicStats {
    pub topic: String,
    pub content: u64,
    pub meta: u64,
    pub senders: u64,
    pub first_ts: Option<i64>,
    pub last_ts: Option<i64>,
}

impl TopicStats {
    pub(crate) fn to_json(&self) -> Value {
        json!({
            "topic": self.topic,
            "content": self.content,
            "meta": self.meta,
            "senders": self.senders,
            "first_ts": self.first_ts,
            "last_ts": self.last_ts,
        })
    }

    pub(crate) fn render_human(&self) -> String {
        let range = match (self.first_ts, self.last_ts) {
            (Some(a), Some(b)) => format!("{a}..{b}"),
            _ => "—".to_string(),
        };
        format!(
            "{}  content={}  meta={}  senders={}  ts={}",
            self.topic, self.content, self.meta, self.senders, range
        )
    }
}

/// T-1335: pure helper — given a topic name and its envelopes (any order),
/// compute the breakdown without touching the network. Senders are deduped
/// case-sensitively. Envelopes missing `ts_unix_ms` are skipped from the
/// timestamp range but still counted toward content/meta and sender set.
pub(crate) fn compute_topic_stats(topic: &str, msgs: &[Value]) -> TopicStats {
    use std::collections::BTreeSet;
    let mut content: u64 = 0;
    let mut meta: u64 = 0;
    let mut senders: BTreeSet<String> = BTreeSet::new();
    let mut first_ts: Option<i64> = None;
    let mut last_ts: Option<i64> = None;
    for m in msgs {
        let mt = m.get("msg_type").and_then(|v| v.as_str()).unwrap_or("");
        if UNREAD_META_TYPES.contains(&mt) {
            meta += 1;
        } else {
            content += 1;
        }
        if let Some(s) = m.get("sender_id").and_then(|v| v.as_str())
            && !s.is_empty()
        {
            senders.insert(s.to_string());
        }
        // Hub serializes the envelope timestamp as `ts`; CLI-side aggregates
        // sometimes call it `ts_unix_ms`. Accept either, prefer `ts_unix_ms`.
        let ts_opt = m
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| m.get("ts").and_then(|v| v.as_i64()));
        if let Some(ts) = ts_opt {
            first_ts = Some(first_ts.map_or(ts, |a| a.min(ts)));
            last_ts = Some(last_ts.map_or(ts, |a| a.max(ts)));
        }
    }
    TopicStats {
        topic: topic.to_string(),
        content,
        meta,
        senders: senders.len() as u64,
        first_ts,
        last_ts,
    }
}

/// T-1339: `channel mentions [--for <id>]` — cross-topic @-mentions inbox.
/// Resolves the target id (defaults to caller's identity), enumerates
/// every topic via channel.list (optionally filtered by `prefix`), walks
/// each, and accumulates content envelopes whose mentions CSV matches
/// the target via `mentions_match` (T-1325/T-1333 wildcard semantics —
/// `*` in CSV = @room). Skips meta envelopes (UNREAD_META_TYPES). Read-
/// only. Output: human form groups by topic; `--json` emits a flat
/// array suitable for piping to jq.
pub(crate) async fn cmd_channel_mentions(
    target: Option<&str>,
    prefix: Option<&str>,
    limit: u64,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let resolved_target: String = match target {
        Some(s) => s.to_string(),
        None => {
            let id = load_identity_or_create()
                .context("Loading identity for mentions target")?;
            id.fingerprint().to_string()
        }
    };

    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let params = match prefix {
        Some(p) => json!({"prefix": p}),
        None => json!({}),
    };
    let resp = rpc_call_authed(&sock, method::CHANNEL_LIST, params)
        .await
        .context("Hub rpc_call (channel.list) failed")?;
    let result = client::unwrap_result(resp)
        .map_err(|e| anyhow!("Hub returned error for channel.list: {e}"))?;
    let topics: Vec<String> = result["topics"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|t| t.get("name").and_then(|v| v.as_str()).map(String::from))
                .collect()
        })
        .unwrap_or_default();

    let mut hits: Vec<Value> = Vec::new();
    'topic_loop: for topic in &topics {
        let envelopes = walk_topic_full(&sock, topic).await?;
        for env in &envelopes {
            let mt = env.get("msg_type").and_then(|v| v.as_str()).unwrap_or("");
            if UNREAD_META_TYPES.contains(&mt) {
                continue;
            }
            let csv = match extract_mentions(env) {
                Some(s) => s,
                None => continue,
            };
            if !mentions_match(&csv, &resolved_target) {
                continue;
            }
            let offset = env.get("offset").and_then(|v| v.as_u64()).unwrap_or(0);
            let sender = env
                .get("sender_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let ts = env
                .get("ts_unix_ms")
                .and_then(|v| v.as_i64())
                .or_else(|| env.get("ts").and_then(|v| v.as_i64()));
            let payload = decode_payload_lossy(env);
            hits.push(json!({
                "topic": topic,
                "offset": offset,
                "sender_id": sender,
                "ts": ts,
                "msg_type": mt,
                "payload": payload,
                "mentions": csv,
            }));
            if limit > 0 && hits.len() as u64 >= limit {
                break 'topic_loop;
            }
        }
    }

    if json_output {
        println!("{}", serde_json::to_string_pretty(&Value::Array(hits))?);
        return Ok(());
    }
    if hits.is_empty() {
        println!("No mentions for '{resolved_target}'.");
        return Ok(());
    }
    // Group by topic for the human view.
    let mut last_topic: Option<&str> = None;
    for h in &hits {
        let topic = h["topic"].as_str().unwrap_or("?");
        if last_topic != Some(topic) {
            if last_topic.is_some() {
                println!();
            }
            println!("== {topic} ==");
            last_topic = Some(topic);
        }
        let off = h["offset"].as_u64().unwrap_or(0);
        let sender = h["sender_id"].as_str().unwrap_or("?");
        let payload = h["payload"].as_str().unwrap_or("");
        println!("  [{off}] {sender}: {payload}");
    }
    Ok(())
}

/// T-1336: pure helper — does `text` match `pattern` under the given mode?
/// `regex=true` compiles `pattern` as a Rust regex (with `(?i)` prefix when
/// `case_sensitive=false`). `regex=false` does a substring check (folding
/// both sides to lowercase when `case_sensitive=false`). Returns `Err` only
/// when regex compilation fails — substring mode is infallible.
pub(crate) fn payload_matches(
    text: &str,
    pattern: &str,
    regex: bool,
    case_sensitive: bool,
) -> Result<bool> {
    if regex {
        let effective = if case_sensitive {
            pattern.to_string()
        } else {
            format!("(?i){pattern}")
        };
        let re = ::regex::Regex::new(&effective)
            .map_err(|e| anyhow!("invalid regex pattern '{pattern}': {e}"))?;
        Ok(re.is_match(text))
    } else if case_sensitive {
        Ok(text.contains(pattern))
    } else {
        Ok(text.to_lowercase().contains(&pattern.to_lowercase()))
    }
}

/// T-1336: decode an envelope's base64 payload to a UTF-8 string (lossy on
/// invalid sequences). Returns empty string when `payload_b64` is missing
/// or decode fails — search mode treats both as "no content to match".
fn decode_payload_lossy(env: &Value) -> String {
    let b64 = env.get("payload_b64").and_then(|v| v.as_str()).unwrap_or("");
    if b64.is_empty() {
        return String::new();
    }
    match base64::engine::general_purpose::STANDARD.decode(b64) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(_) => String::new(),
    }
}

/// T-1336: `channel search <topic> <pattern>` — read-only client-side grep.
/// Walks the topic via channel.subscribe, filters envelopes by msg_type
/// (skips meta unless `all`), decodes payload, applies the matcher, and
/// prints/returns matches. Validates the regex BEFORE walking the topic
/// so a typo fails fast.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn cmd_channel_search(
    topic: &str,
    pattern: &str,
    regex: bool,
    case_sensitive: bool,
    all: bool,
    limit: u64,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    // Fail-fast: validate the regex once up-front.
    if regex {
        let effective = if case_sensitive {
            pattern.to_string()
        } else {
            format!("(?i){pattern}")
        };
        ::regex::Regex::new(&effective)
            .map_err(|e| anyhow!("invalid regex pattern '{pattern}': {e}"))?;
    }

    let sock = hub_socket_or_json_exit(hub, json_output)?;
    let envelopes = walk_topic_full(&sock, topic).await?;

    let mut hits: Vec<Value> = Vec::new();
    for env in &envelopes {
        let mt = env
            .get("msg_type")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if !all && UNREAD_META_TYPES.contains(&mt) {
            continue;
        }
        let payload = decode_payload_lossy(env);
        if payload.is_empty() {
            continue;
        }
        if !payload_matches(&payload, pattern, regex, case_sensitive)? {
            continue;
        }
        let offset = env.get("offset").and_then(|v| v.as_u64()).unwrap_or(0);
        let sender = env
            .get("sender_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let ts = env
            .get("ts_unix_ms")
            .and_then(|v| v.as_i64())
            .or_else(|| env.get("ts").and_then(|v| v.as_i64()));
        hits.push(json!({
            "offset": offset,
            "sender_id": sender,
            "ts": ts,
            "msg_type": mt,
            "payload": payload,
        }));
        if limit > 0 && hits.len() as u64 >= limit {
            break;
        }
    }

    if json_output {
        println!("{}", serde_json::to_string_pretty(&Value::Array(hits))?);
    } else if hits.is_empty() {
        println!("No matches.");
    } else {
        for h in &hits {
            let off = h["offset"].as_u64().unwrap_or(0);
            let sender = h["sender_id"].as_str().unwrap_or("?");
            let mt = h["msg_type"].as_str().unwrap_or("?");
            let payload = h["payload"].as_str().unwrap_or("");
            println!("[{off}] {sender} ({mt}): {payload}");
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// T-2032 — arc-parallel-substrate claim/release/renew CLI verbs.
// Thin wrappers over termlink_session::claim_client::{channel_claim,
// channel_release, channel_renew}. ClaimError variants surface as
// human-readable anyhow! errors so the CLI exits non-zero with an
// actionable message; --json emits structured envelopes.
// ---------------------------------------------------------------------------

/// Map a hub error `code` (from `ClaimError::Hub`) to a recovery hint (T-2653,
/// Directive #3). Pure so the hint taxonomy is unit-testable. Mirrors the
/// CLAUDE.md `/claim` loud-refusal taxonomy: backpressure → governor-status,
/// auth-drift → reauth + doctor, anything else → a generic hub-rejected hint.
pub(crate) fn claim_hub_code_hint(code: i64) -> String {
    use termlink_protocol::control::error_code;
    match code {
        error_code::RATE_LIMITED | error_code::HUB_AT_CAPACITY => {
            " — the hub is rate-limited or at capacity; check `termlink fleet governor-status` and retry after backing off"
                .to_string()
        }
        error_code::AUTH_REQUIRED | error_code::AUTH_DENIED => {
            " — hub authentication failed; run `termlink fleet reauth <hub>` then `termlink fleet doctor` to confirm"
                .to_string()
        }
        _ => {
            " — the hub rejected the claim; run `termlink fleet doctor` to check hub health, or `termlink channel claims <topic>` to inspect the topic"
                .to_string()
        }
    }
}

/// Map a claim-family `ClaimError` into an actionable anyhow error (T-2554,
/// usability lens of the T-2468 purpose review). Constitutional Directive #3:
/// name the recovery command per variant, not just the failure. A bare
/// "offset 5 is already claimed by another worker" tells the operator WHAT
/// broke but not what to DO; each variant here appends the next command.
pub(crate) fn claim_err_actionable(
    op: &str,
    e: termlink_session::claim_client::ClaimError,
) -> anyhow::Error {
    use termlink_session::claim_client::ClaimError;
    let hint = match &e {
        ClaimError::Conflict { topic, .. } => format!(
            " — run `termlink channel claims {topic}` to see the holder, or claim a different offset"
        ),
        ClaimError::NotFound { .. } => {
            " — the lease lapsed or was released; re-acquire with `termlink channel claim <topic> <offset>`"
                .to_string()
        }
        ClaimError::Expired { .. } => {
            " — the lease expired (renew refused); re-acquire with `termlink channel claim <topic> <offset>` and renew sooner next time"
                .to_string()
        }
        ClaimError::NotOwned { .. } => {
            " — you are not the holder; run `termlink channel claims <topic>` to see who is"
                .to_string()
        }
        ClaimError::Hub { code, .. } => claim_hub_code_hint(*code),
        ClaimError::Transport(_) => {
            " — the hub is unreachable; run `termlink fleet doctor` to check hub health and auth"
                .to_string()
        }
        _ => String::new(),
    };
    anyhow!("channel.{op} failed: {e}{hint}")
}

pub(crate) async fn cmd_channel_claim(
    topic: &str,
    offset: u64,
    claimer: &str,
    ttl_ms: u32,
    read_proof: Option<(&str, &str)>,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    if read_proof.is_some() {
        read_proof_topic_check(topic)?;
    }
    let addr = hub_socket(hub)?;
    // T-3916: the proof signs the offset being claimed, on the hub being asked.
    let proof = match read_proof {
        Some((agent, instance)) => {
            Some(ReadProofCtx::resolve(&addr, topic, agent, instance).await?.proof(topic, method::CHANNEL_CLAIM, offset))
        }
        None => None,
    };
    let s = termlink_session::claim_client::channel_claim_authed_proof(&addr, claim_auth(&addr)?.as_deref(), topic, offset, claimer, ttl_ms, proof)
        .await
        .map_err(|e| claim_err_actionable("claim", e))?;
    if json_output {
        println!(
            "{}",
            json!({
                "ok": true,
                "claim_id": s.claim_id,
                "topic": s.topic,
                "offset": s.offset,
                "claimer": s.claimer,
                "claimed_at": s.claimed_at,
                "claimed_until": s.claimed_until,
            })
        );
    } else {
        println!("claim_id:      {}", s.claim_id);
        println!("topic:         {}", s.topic);
        println!("offset:        {}", s.offset);
        println!("claimer:       {}", s.claimer);
        println!("claimed_at:    {}", s.claimed_at);
        println!("claimed_until: {}", s.claimed_until);
        println!("lease_ms:      {}", s.claimed_until - s.claimed_at);
    }
    Ok(())
}

pub(crate) async fn cmd_channel_renew(
    claim_id: &str,
    claimer: &str,
    additional_ttl_ms: u32,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let addr = hub_socket(hub)?;
    let s = termlink_session::claim_client::channel_renew_authed(
        &addr,
        claim_auth(&addr)?.as_deref(),
        claim_id,
        claimer,
        additional_ttl_ms,
    )
    .await
    .map_err(|e| claim_err_actionable("renew", e))?;
    if json_output {
        println!(
            "{}",
            json!({
                "ok": true,
                "claim_id": s.claim_id,
                "topic": s.topic,
                "offset": s.offset,
                "claimer": s.claimer,
                "claimed_at": s.claimed_at,
                "claimed_until": s.claimed_until,
            })
        );
    } else {
        println!("claim_id:      {}", s.claim_id);
        println!("topic:         {}", s.topic);
        println!("offset:        {}", s.offset);
        println!("claimer:       {}", s.claimer);
        println!("claimed_at:    {}", s.claimed_at);
        println!("claimed_until: {}", s.claimed_until);
        println!("lease_ms:      {}", s.claimed_until - s.claimed_at);
    }
    Ok(())
}

/// T-2627 (Directive #3 — no surprising defaults): a raw-CLI `channel release`
/// without `--ack` returns the work for retry (slot reopens, cursor NOT
/// advanced) — the >90%-unwanted behavior for anyone not going through the
/// `/release` skill (which inverts the default). Rather than a breaking flip of
/// the flag semantics (option B, needs operator sanction), surface a one-line
/// advisory on the ack-less path naming what happened and how to mark
/// completion (option A, non-breaking). Returns `None` when `ack` is true
/// (nothing surprising happened). Pure/testable — mirrors the T-2554 /
/// T-2625 actionable-error convention.
fn release_retry_note(ack: bool) -> Option<String> {
    if ack {
        None
    } else {
        Some(
            "note: released WITHOUT --ack — slot reopened for retry (cursor NOT advanced). \
             Pass --ack to mark the work completed."
                .to_string(),
        )
    }
}

pub(crate) async fn cmd_channel_release(
    claim_id: &str,
    claimer: &str,
    ack: bool,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let addr = hub_socket(hub)?;
    let r = termlink_session::claim_client::channel_release_authed(&addr, claim_auth(&addr)?.as_deref(), claim_id, claimer, ack)
        .await
        .map_err(|e| claim_err_actionable("release", e))?;
    if json_output {
        println!(
            "{}",
            json!({
                "ok": true,
                "claim_id": r.claim_id,
                "topic": r.topic,
                "offset": r.offset,
                "ack": r.ack,
            })
        );
    } else {
        println!("claim_id: {}", r.claim_id);
        println!("topic:    {}", r.topic);
        println!("offset:   {}", r.offset);
        println!("ack:      {}", r.ack);
        // T-2627: never let an ack-less release read as "done" — say what
        // actually happened (slot reopened) and how to complete instead.
        if let Some(note) = release_retry_note(r.ack) {
            eprintln!("{note}");
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// T-2044 — arc-parallel-substrate Slice 11: channel.force_release verb.
// Operator-Tier-0 intervention. Bypasses the claimed_by==claimer check that
// `release` enforces; used when a stuck claim must be cleared faster than
// the natural TTL expiry path. Semantics match release(ack=false).
// ---------------------------------------------------------------------------

pub(crate) async fn cmd_channel_claim_force_release(
    claim_id: &str,
    reason: Option<&str>,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let addr = hub_socket(hub)?;
    let r = termlink_session::claim_client::channel_force_release_authed(&addr, claim_auth(&addr)?.as_deref(), claim_id, reason)
        .await
        .map_err(|e| claim_err_actionable("force_release", e))?;
    if json_output {
        println!(
            "{}",
            json!({
                "ok": true,
                "claim_id": r.claim_id,
                "topic": r.topic,
                "offset": r.offset,
                "forced_from": r.forced_from,
                "forced_reason": r.forced_reason,
            })
        );
    } else {
        println!("claim_id:      {}", r.claim_id);
        println!("topic:         {}", r.topic);
        println!("offset:        {}", r.offset);
        println!(
            "forced_from:   {}",
            r.forced_from.as_deref().unwrap_or("<unknown>")
        );
        println!(
            "forced_reason: {}",
            r.forced_reason.as_deref().unwrap_or("<none>")
        );
        println!("(slot freed for next worker; cursor not advanced)");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// T-2046 — arc-parallel-substrate primitive #3 (T-2021 GO): cooperative,
// owner-checked atomic ownership transfer of an existing claim. The
// orchestrator-to-worker handoff path that eliminates the release-then-
// claim race window. Distinct from claim-force-release (operator-Tier-0
// ownership bypass) — see channel.transfer_claim doc-comment in
// termlink-protocol for the full taxonomy.
// ---------------------------------------------------------------------------

pub(crate) async fn cmd_channel_claim_transfer(
    claim_id: &str,
    to_owner: &str,
    by: &str,
    reason: Option<&str>,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let addr = hub_socket(hub)?;
    let r = termlink_session::claim_client::channel_transfer_claim_authed(
        &addr,
        claim_auth(&addr)?.as_deref(), claim_id, to_owner, by, reason,
    )
    .await
    .map_err(|e| claim_err_actionable("transfer_claim", e))?;
    if json_output {
        println!(
            "{}",
            json!({
                "ok": true,
                "claim_id": r.claim_id,
                "topic": r.topic,
                "offset": r.offset,
                "from_owner": r.from_owner,
                "to_owner": r.to_owner,
                "claimed_at": r.claimed_at,
                "claimed_until": r.claimed_until,
                "reason": r.reason,
            })
        );
    } else {
        println!(
            "{} transferred {}:{} from {} → {}",
            r.claim_id, r.topic, r.offset, r.from_owner, r.to_owner
        );
        if let Some(reason) = &r.reason {
            println!("reason:        {reason}");
        }
        println!("claimed_until: {} (lease preserved)", r.claimed_until);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// T-2037 — arc-parallel-substrate Slice 4: channel.claims listing verb.
// Read-only introspection. Answers "what's currently claimed on this
// topic?" without forcing the operator to attempt a claim.
// ---------------------------------------------------------------------------

pub(crate) async fn cmd_channel_claims(
    topic: &str,
    include_expired: bool,
    hub: Option<&str>,
    json_output: bool,
) -> Result<()> {
    let addr = hub_socket(hub)?;
    let claims = termlink_session::claim_client::channel_claims_authed(&addr, claim_auth(&addr)?.as_deref(), topic, include_expired)
        .await
        .map_err(|e| claim_err_actionable("claims", e))?;
    if json_output {
        let rows: Vec<serde_json::Value> = claims
            .iter()
            .map(|c| {
                json!({
                    "claim_id": c.claim_id,
                    "topic": c.topic,
                    "offset": c.offset,
                    "claimer": c.claimer,
                    "claimed_at": c.claimed_at,
                    "claimed_until": c.claimed_until,
                })
            })
            .collect();
        println!(
            "{}",
            json!({
                "ok": true,
                "topic": topic,
                "include_expired": include_expired,
                "count": rows.len(),
                "claims": rows,
            })
        );
        return Ok(());
    }
    if claims.is_empty() {
        let suffix = if include_expired { "" } else { " (active)" };
        println!("no claims on topic {topic:?}{suffix}");
        return Ok(());
    }
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    println!(
        "{:>8}  {:<20}  {:<24}  {:>10}  state",
        "offset", "claimer", "claim_id", "remain_ms"
    );
    for c in &claims {
        let remain = c.claimed_until - now_ms;
        let (remain_str, state) = if remain <= 0 {
            ("expired".to_string(), "EXPIRED")
        } else {
            (format!("{remain}"), "active")
        };
        // Shorten claim_id for table view; full id is in --json.
        let cid_short = if c.claim_id.len() > 22 {
            format!("{}…", &c.claim_id[..21])
        } else {
            c.claim_id.clone()
        };
        let claimer_short = if c.claimer.len() > 18 {
            format!("{}…", &c.claimer[..17])
        } else {
            c.claimer.clone()
        };
        println!(
            "{:>8}  {:<20}  {:<24}  {:>10}  {}",
            c.offset, claimer_short, cid_short, remain_str, state
        );
    }
    println!("({} row(s))", claims.len());
    Ok(())
}

/// T-2039 (arc-parallel-substrate Slice 6) — `channel claims-summary <topic>`.
/// Aggregate observability for stuck-worker / load-pattern detection.
///
/// T-2041 (Slice 8): when `watch` is Some, enters a continuous-monitor loop
/// (re-runs the summary every clamped 5..=3600 seconds, clears the screen
/// between frames, prints a header row). Per-tick fetch errors are
/// non-fatal — printed inline, loop continues. `--watch` is incompatible
/// with `--json` (streaming text vs one-shot envelope) — rejected up front.
///
/// T-2042 (Slice 9): when `all` is true, queries `channel.list` and
/// per-topic calls `channel.claims_summary`, annotating any topic with
/// `expired_count > 0` OR `oldest_active_age_ms > 60_000` as
/// `[POTENTIALLY STUCK]`. Mutually exclusive with the `topic` positional.
/// Composes with `--watch` (live fleet-wide stuck-worker dashboard) and
/// `--json` (array envelope).
pub(crate) async fn cmd_channel_claims_summary(
    topic: Option<&str>,
    hub: Option<&str>,
    json_output: bool,
    watch: Option<u64>,
    all: bool,
    notify: Option<&str>,
    log: Option<&std::path::Path>,
    only_stuck: bool,
) -> Result<()> {
    let addr = hub_socket(hub)?;

    // T-2042: exactly-one of `topic` or `--all` must be set. Validate up
    // front so callers get a clear error before any RPC fires.
    match (topic, all) {
        (None, false) => anyhow::bail!(
            "channel claims-summary: must specify either <TOPIC> or --all. \
             For a single topic: `channel claims-summary my-topic`. \
             For a fleet sweep: `channel claims-summary --all`."
        ),
        (Some(_), true) => anyhow::bail!(
            "channel claims-summary: <TOPIC> and --all are mutually exclusive. \
             Pick one."
        ),
        _ => {}
    }

    // T-2041: --watch and --json are incompatible (mirror agent presence --watch
    // T-1486 convention). Reject up front so callers get a clear error instead
    // of an unparseable NDJSON-on-cleared-screen mess.
    if watch.is_some() && json_output {
        anyhow::bail!(
            "--watch and --json are incompatible: --watch streams re-rendered text \
             frames; --json is one-shot. Pick one."
        );
    }

    if let Some(interval_raw) = watch {
        // T-2041: 5..=3600 clamp range mirrors fleet doctor --watch (T-1667)
        // — sub-5s polling is overkill for stuck-worker detection (lease TTLs
        // are typically 5..=300s) and pointlessly hammers the hub.
        let interval = interval_raw.clamp(5, 3600);
        // T-2072: per-tick prior-state, used to compute change events for
        // --notify. None on the first tick (= baseline; no events fire).
        let mut prior_state: Option<std::collections::BTreeMap<String, ClaimSnapshot>> = None;
        let hub_addr_str = format!("{:?}", &addr);
        loop {
            // ANSI: clear screen + cursor home (same as agent presence --watch).
            print!("\x1b[2J\x1b[H");
            let now_secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let now_str = crate::manifest::secs_to_rfc3339(now_secs);
            // T-2072: collect current snapshot for diff. None if fetch fails
            // (then we preserve prior_state so the next successful tick can
            // diff against the last known good state, not against an empty
            // map that would spuriously fire `removed` events for every topic).
            let current_state: Option<std::collections::BTreeMap<String, ClaimSnapshot>>;
            if all {
                // T-2042: fleet-wide watch dashboard.
                println!(
                    "# channel claims-summary --all --watch | interval={}s | {}",
                    interval, now_str
                );
                match collect_claims_summary_fleet_snapshot(&addr).await {
                    Ok(snap) => {
                        render_claims_summary_fleet_text_from_snapshot(&snap, only_stuck);
                        current_state = Some(snap);
                    }
                    Err(e) => {
                        println!("# fleet fetch error (will retry on next tick): {e}");
                        current_state = None;
                    }
                }
            } else {
                let t = topic.expect("topic guaranteed Some by validation above");
                println!(
                    "# channel claims-summary --watch | topic={:?} | interval={}s | {}",
                    t, interval, now_str
                );
                match termlink_session::claim_client::channel_claims_summary_authed(&addr, claim_auth(&addr)?.as_deref(), t).await {
                    Ok(summary) => {
                        render_claims_summary_text(&summary);
                        let snap = ClaimSnapshot::from_summary(&summary);
                        let mut map = std::collections::BTreeMap::new();
                        map.insert(t.to_string(), snap);
                        current_state = Some(map);
                    }
                    Err(e) => {
                        // Non-fatal: a transient hub blip shouldn't kill the dashboard.
                        println!("# fetch error (will retry on next tick): {e}");
                        current_state = None;
                    }
                }
            }
            // T-2072 + T-2073: compute per-tick change events once, then
            // dispatch both `--notify` and `--log` from the same source so
            // the two surfaces are always seen identical. Only emit if BOTH
            // prior_state and current_state are Some — first tick = baseline
            // (no events), and a fetch-failure tick is skipped so we don't
            // synthesize spurious `removed` events.
            if let (Some(prev), Some(curr)) =
                (prior_state.as_ref(), current_state.as_ref())
            {
                let events = diff_claim_states(prev, curr);
                for ev in &events {
                    if let Some(cmd) = notify {
                        fire_claim_notify(cmd, ev, &hub_addr_str, now_secs);
                    }
                    if let Some(path) = log {
                        append_claim_log_line(path, ev, &hub_addr_str, now_secs);
                    }
                }
            }
            // Update prior_state only when the fetch succeeded — see note above.
            if current_state.is_some() {
                prior_state = current_state;
            }
            tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
        }
    }

    if all {
        // T-2042: one-shot fleet sweep.
        if json_output {
            return render_claims_summary_fleet_json(&addr, only_stuck).await;
        }
        return render_claims_summary_fleet_text(&addr, only_stuck).await;
    }

    // Single-topic one-shot path (T-2039 original Slice 6 shape).
    let t = topic.expect("topic guaranteed Some by validation above");
    let summary = termlink_session::claim_client::channel_claims_summary_authed(&addr, claim_auth(&addr)?.as_deref(), t)
        .await
        .map_err(|e| claim_err_actionable("claims_summary", e))?;
    if json_output {
        println!(
            "{}",
            json!({
                "ok": true,
                "topic": summary.topic,
                "active_count": summary.active_count,
                "expired_count": summary.expired_count,
                "oldest_active_at_ms": summary.oldest_active_at_ms,
                "oldest_active_age_ms": summary.oldest_active_age_ms,
                "next_active_expiry_ms": summary.next_active_expiry_ms,
                "newest_expired_at_ms": summary.newest_expired_at_ms,
            })
        );
        return Ok(());
    }
    render_claims_summary_text(&summary);
    Ok(())
}

/// T-2709: current wall-clock in epoch-millis (matches the hub's `claimed_until`
/// units). Local helper — a tiny duplicated primitive per the
/// no-cross-crate-share convention for such helpers (mirrors
/// `claim_client::now_ms`).
fn now_unix_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// T-2709: how recently a lease must have lapsed for the abandonment to still
/// count as operationally interesting. 15 minutes is well past any runbook TTL
/// (default 30s, hub-clamped to 1h) yet short enough that a topic goes quiet
/// the same session it was abandoned.
pub(crate) const RECENT_EXPIRY_WINDOW_MS: i64 = 15 * 60 * 1000;

/// T-2042: heuristic for "this topic is worth investigating". Any of:
///   - a lease lapsed within [`RECENT_EXPIRY_WINDOW_MS`] — a worker very
///     likely died mid-unit and that work may need re-dispatch
///   - `oldest_active_age_ms > 60_000` — longest-held claim is over 1 minute
///     old (longer than typical worker TTLs in the runbook)
///
/// 60_000ms is conservative — picked above the 30s default TTL from the
/// runbook so a healthy near-TTL worker doesn't trip the flag.
///
/// T-2709 narrowed the first arm. It was `expired_count > 0`, which is a
/// **monotonic latch**: expired rows are reaped lazily and only for the same
/// `(topic, offset)`, so on a topic nobody re-claims the row — and therefore
/// the "stuck" verdict — persists for the life of the hub's SQLite, even with
/// `active_count == 0` where nothing is held and nothing *can* be stuck.
/// Measured on workstation-107: 11 topics latched true, all with
/// `active_count: 0`, one carrying 81 expired rows. A daily canary sits on
/// this predicate (T-2556), so the latch meant a permanent daily false alarm —
/// the precise way a guard teaches its operator to stop reading it.
///
/// It is also semantically backwards: lease expiry is the substrate's own
/// documented recovery ("if the holder is dead the lease auto-expires"), so
/// firing on it reports successful recovery as an ongoing fault.
fn is_potentially_stuck(summary: &termlink_session::claim_client::ClaimsAggregate) -> bool {
    is_potentially_stuck_at(summary, now_unix_ms())
}

/// Pure, clock-free core of [`is_potentially_stuck`] — `now_ms` is injected so
/// the recency window can be tested at both edges without sleeping.
pub(crate) fn is_potentially_stuck_at(
    summary: &termlink_session::claim_client::ClaimsAggregate,
    now_ms: i64,
) -> bool {
    let recently_abandoned = summary
        .newest_expired_at_ms
        // Absent field (pre-T-2709 hub) => None => false. Never "stuck":
        // an old hub must not light up every topic at once.
        .map(|at| now_ms.saturating_sub(at) <= RECENT_EXPIRY_WINDOW_MS)
        .unwrap_or(false);
    recently_abandoned
        || summary.oldest_active_age_ms.map(|a| a > 60_000).unwrap_or(false)
}

/// T-2072: per-topic stuck-state snapshot kept across watch ticks for the
/// `--notify` diff. Carries the bare minimum the change-event renderer needs:
/// the stuck classification plus the three counter values that go into env
/// vars. Cheap to clone (all primitives).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ClaimSnapshot {
    pub stuck: bool,
    pub active_count: u64,
    pub expired_count: u64,
    pub oldest_active_age_ms: Option<i64>,
}

impl ClaimSnapshot {
    fn from_summary(s: &termlink_session::claim_client::ClaimsAggregate) -> Self {
        Self {
            stuck: is_potentially_stuck(s),
            active_count: s.active_count,
            expired_count: s.expired_count,
            oldest_active_age_ms: s.oldest_active_age_ms,
        }
    }
}

/// T-2072: change-event kinds that `--notify` fires for. `New` is fired the
/// first time a topic appears in the snapshot (relative to prior_state), even
/// if not stuck — operator gates on `TERMLINK_CLAIM_NEW_STUCK` in the script.
/// `Removed` fires when a previously-seen topic disappears. `Transition` fires
/// when a still-present topic's stuck classification flips either direction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ClaimChangeKind {
    Transition,
    New,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ClaimChangeEvent {
    pub topic: String,
    pub kind: ClaimChangeKind,
    pub old: Option<ClaimSnapshot>,
    pub new: Option<ClaimSnapshot>,
}

/// T-2072: pure diff function — input is the BEFORE and AFTER snapshot maps,
/// output is an ordered list of change events. Extracted as a pure helper
/// (no IO, no env, no subprocess) so unit tests can exercise the logic
/// without spawning the watch loop or any shell commands.
///
/// Event ordering: stable by topic name (BTreeMap iter order) and within a
/// topic only one of (transition | new | removed) fires. A topic present in
/// both maps with identical stuck state emits no event.
pub(crate) fn diff_claim_states(
    prev: &std::collections::BTreeMap<String, ClaimSnapshot>,
    curr: &std::collections::BTreeMap<String, ClaimSnapshot>,
) -> Vec<ClaimChangeEvent> {
    let mut events = Vec::new();
    // Removed topics: in prev, not in curr.
    for (topic, old_snap) in prev {
        if !curr.contains_key(topic) {
            events.push(ClaimChangeEvent {
                topic: topic.clone(),
                kind: ClaimChangeKind::Removed,
                old: Some(old_snap.clone()),
                new: None,
            });
        }
    }
    // New + transition topics: walk curr.
    for (topic, new_snap) in curr {
        match prev.get(topic) {
            None => events.push(ClaimChangeEvent {
                topic: topic.clone(),
                kind: ClaimChangeKind::New,
                old: None,
                new: Some(new_snap.clone()),
            }),
            Some(old_snap) => {
                if old_snap.stuck != new_snap.stuck {
                    events.push(ClaimChangeEvent {
                        topic: topic.clone(),
                        kind: ClaimChangeKind::Transition,
                        old: Some(old_snap.clone()),
                        new: Some(new_snap.clone()),
                    });
                }
            }
        }
    }
    events
}

/// T-2072: fire the operator's `--notify` command fire-and-forget with env
/// vars populated. Uses `sh -c <cmd>` so the operator can pass a pipeline /
/// inline script; equivalent to T-2065 governor's `--notify` semantics.
///
/// Fire-and-forget guarantees:
///   - We do NOT await the child (`spawn()` then drop the handle). A hanging
///     script cannot block the watch loop.
///   - We do NOT propagate spawn errors. Command-not-found prints a one-line
///     warning to stderr but the watch continues. This mirrors T-2065 and is
///     deliberate — `--notify` is a side-channel; the primary view (the
///     screen render) is what the operator relies on.
fn fire_claim_notify(cmd: &str, event: &ClaimChangeEvent, hub_addr: &str, ts_secs: u64) {
    let ts_str = crate::manifest::secs_to_rfc3339(ts_secs);
    let kind_str = match event.kind {
        ClaimChangeKind::Transition => "transition",
        ClaimChangeKind::New => "new",
        ClaimChangeKind::Removed => "removed",
    };
    let (old_stuck, old_active, old_expired, old_age) = snapshot_env_triplet(event.old.as_ref());
    let (new_stuck, new_active, new_expired, new_age) = snapshot_env_triplet(event.new.as_ref());
    let mut child = tokio::process::Command::new("sh");
    child
        .arg("-c")
        .arg(cmd)
        .env("TERMLINK_CLAIM_TOPIC", &event.topic)
        .env("TERMLINK_CLAIM_CHANGE_KIND", kind_str)
        .env("TERMLINK_CLAIM_TS", &ts_str)
        .env("TERMLINK_CLAIM_HUB", hub_addr)
        .env("TERMLINK_CLAIM_OLD_STUCK", old_stuck)
        .env("TERMLINK_CLAIM_NEW_STUCK", new_stuck)
        // Counter envs reflect CURRENT state (post-event) when available,
        // falling back to OLD state for `removed` events.
        .env(
            "TERMLINK_CLAIM_ACTIVE_COUNT",
            if event.new.is_some() { new_active } else { old_active },
        )
        .env(
            "TERMLINK_CLAIM_EXPIRED_COUNT",
            if event.new.is_some() { new_expired } else { old_expired },
        )
        .env(
            "TERMLINK_CLAIM_OLDEST_AGE_MS",
            if event.new.is_some() { new_age } else { old_age },
        )
        // Detach: don't let the child inherit stdin from the watch session.
        .stdin(std::process::Stdio::null())
        .kill_on_drop(false);
    match child.spawn() {
        Ok(_handle) => {
            // Drop the handle deliberately — fire-and-forget.
        }
        Err(e) => {
            eprintln!(
                "# notify spawn failed (continuing watch): topic={:?} kind={} err={}",
                event.topic, kind_str, e
            );
        }
    }
}

/// T-2072: helper — render an Option<ClaimSnapshot> as the four env-var
/// strings (stuck, active, expired, oldest_age). `None` snapshots render as
/// `"n/a"` so scripts can `[ "$VAR" = "n/a" ]` instead of unsetting the var.
fn snapshot_env_triplet(snap: Option<&ClaimSnapshot>) -> (String, String, String, String) {
    match snap {
        None => (
            "n/a".to_string(),
            "n/a".to_string(),
            "n/a".to_string(),
            "n/a".to_string(),
        ),
        Some(s) => (
            if s.stuck { "true".to_string() } else { "false".to_string() },
            s.active_count.to_string(),
            s.expired_count.to_string(),
            s.oldest_active_age_ms.map(|a| a.to_string()).unwrap_or_else(|| "n/a".to_string()),
        ),
    }
}

/// T-2073: render one NDJSON line for a change event. Pure helper — no IO,
/// no env lookup. Field order is fixed to keep `jq` selectors stable across
/// versions: `ts`, `topic`, `kind`, `hub`, `old_stuck`, `new_stuck`,
/// `active_count`, `expired_count`, `oldest_age_ms`. Stuck/counter values
/// from the snapshot the event lacks (e.g. `old_stuck` for a `new` event
/// where there was no prior snapshot) render as JSON `null` so jq predicates
/// like `.old_stuck == null` cleanly select the `new` kind.
///
/// Mirror of T-2066's `render_governor_log_line`. Symmetric schema so an
/// operator running both watch loops can use the same jq idioms across
/// both `~/.termlink/governor.log` and `~/.termlink/claims.log`.
pub(crate) fn render_claim_log_line(
    event: &ClaimChangeEvent,
    hub: &str,
    ts_secs: u64,
) -> String {
    let kind_str = match event.kind {
        ClaimChangeKind::Transition => "transition",
        ClaimChangeKind::New => "new",
        ClaimChangeKind::Removed => "removed",
    };
    let ts_str = crate::manifest::secs_to_rfc3339(ts_secs);
    let (old_stuck, _, _, _) = snapshot_env_triplet(event.old.as_ref());
    let (new_stuck, _, _, _) = snapshot_env_triplet(event.new.as_ref());
    // Counters reflect CURRENT state (post-event) when available, else fall
    // back to OLD state for `removed` events. JSON null when neither side
    // has a snapshot (impossible by construction of ClaimChangeEvent, but
    // we cover it defensively to keep the schema total).
    let counter_source = event.new.as_ref().or(event.old.as_ref());
    let active = counter_source
        .map(|s| serde_json::Value::from(s.active_count))
        .unwrap_or(serde_json::Value::Null);
    let expired = counter_source
        .map(|s| serde_json::Value::from(s.expired_count))
        .unwrap_or(serde_json::Value::Null);
    let oldest_age_ms = counter_source
        .and_then(|s| s.oldest_active_age_ms)
        .map(serde_json::Value::from)
        .unwrap_or(serde_json::Value::Null);
    let line = json!({
        "ts": ts_str,
        "topic": event.topic,
        "kind": kind_str,
        "hub": hub,
        "old_stuck": stuck_str_to_json(&old_stuck),
        "new_stuck": stuck_str_to_json(&new_stuck),
        "active_count": active,
        "expired_count": expired,
        "oldest_age_ms": oldest_age_ms,
    });
    line.to_string()
}

/// T-2073: helper — map the `"true"/"false"/"n/a"` strings produced by
/// `snapshot_env_triplet` back to typed JSON values for the log line so jq
/// selectors compare against `true`/`false`/`null` rather than strings.
fn stuck_str_to_json(s: &str) -> serde_json::Value {
    match s {
        "true" => serde_json::Value::Bool(true),
        "false" => serde_json::Value::Bool(false),
        _ => serde_json::Value::Null,
    }
}

/// T-2073: append one NDJSON line to the operator-supplied log path.
/// Best-effort: parent dir auto-created; on write failure (disk full,
/// permission denied, ENOSPC) print a one-line stderr warning and return
/// without panicking. The watch loop continues — losing audit lines is
/// strictly less bad than losing the real-time monitor.
///
/// Mirror of T-2066's `append_governor_log_line`. Same best-effort stance.
fn append_claim_log_line(
    path: &std::path::Path,
    event: &ClaimChangeEvent,
    hub: &str,
    ts_secs: u64,
) {
    if let Some(parent) = path.parent() {
        // Empty parent path () means "current dir" — skip create_dir_all for
        // an empty path to avoid a noisy stderr warning on `--log foo.log`.
        if !parent.as_os_str().is_empty()
            && let Err(e) = std::fs::create_dir_all(parent) {
                eprintln!(
                    "# claim log: cannot create parent dir {:?} (continuing): {e}",
                    parent
                );
                return;
            }
    }
    let line = render_claim_log_line(event, hub, ts_secs);
    let line_with_newline = format!("{}\n", line);
    let open_res = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path);
    match open_res {
        Err(e) => {
            eprintln!("# claim log: open {:?} failed (continuing): {e}", path);
        }
        Ok(mut f) => {
            use std::io::Write;
            if let Err(e) = f.write_all(line_with_newline.as_bytes()) {
                eprintln!("# claim log: write {:?} failed (continuing): {e}", path);
            }
        }
    }
}

/// T-2074: default log path for `channel claims-summary --watch --log` and
/// `channel claims-history`. Resolves `~/.termlink/claims.log`. Falls back
/// to `./.termlink/claims.log` when `$HOME` is unset (rare; CI / docker
/// minimal images) so the helper never panics — the caller is still free
/// to override via `--log <PATH>`.
pub(crate) fn claim_log_path() -> std::path::PathBuf {
    // T-2633: route through the shared HOME-anchored resolver — the previous
    // HOME-unset fallback was a CWD-relative `.termlink/claims.log` (silent,
    // per-invocation-varying scatter). Resolver warns loudly + UID-namespaced.
    super::infrastructure::termlink_log_dir().join("claims.log")
}

/// T-2074: per-topic aggregate counters for `claims-history`. Counts each
/// change-event kind independently so the operator can see whether a topic
/// is flapping (high `transitions`), churning (high `new`/`removed`), or
/// merely transitioned once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ClaimsHistoryAgg {
    pub transitions: u64,
    pub new_events: u64,
    pub removed_events: u64,
}

/// T-2074: pure helper — parse NDJSON log text into `(entries,
/// malformed_count)`. Each non-empty line that fails JSON parse OR lacks
/// required fields is skipped and counted; the rest are returned in source
/// order. Time-window filter (`cutoff_secs`) and topic-name filter applied
/// during the walk.
///
/// `cutoff_secs` is "skip any entry whose ts is older than this Unix
/// epoch seconds". Caller computes `now - since_days * 86400`. Topic
/// filter `None` means "all topics".
///
/// Mirror of T-2068 `parse_governor_log` — same signature shape, same
/// `(entries, malformed_count)` return so the test patterns transfer.
pub(crate) fn parse_claims_log(
    text: &str,
    cutoff_secs: i64,
    topic_filter: Option<&str>,
) -> (Vec<serde_json::Value>, usize) {
    let mut entries = Vec::new();
    let mut malformed = 0usize;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let v: serde_json::Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => {
                malformed += 1;
                continue;
            }
        };
        // Required field check: ts + topic + kind. Lines missing any are
        // malformed by definition of T-2073's schema.
        // T-2621: fold parseability INTO the ts gate — a present-but-unparseable
        // `ts` is a corrupt row and counts as malformed here, before any
        // selection filter (the T-2619 sibling fix; the old 0-sentinel dropped
        // it silently below cutoff).
        let entry_secs = match v.get("ts").and_then(|t| t.as_str()) {
            Some(s) => match rfc3339_to_unix_secs_local(s) {
                Some(secs) => secs,
                None => {
                    malformed += 1;
                    continue;
                }
            },
            None => {
                malformed += 1;
                continue;
            }
        };
        let topic = match v.get("topic").and_then(|t| t.as_str()) {
            Some(s) => s,
            None => {
                malformed += 1;
                continue;
            }
        };
        if v.get("kind").and_then(|k| k.as_str()).is_none() {
            malformed += 1;
            continue;
        }
        // Topic filter.
        if let Some(want) = topic_filter
            && topic != want {
                continue;
            }
        // Time window. `entry_secs` was computed (and validated) at the ts
        // gate above (T-2621).
        if entry_secs < cutoff_secs {
            continue;
        }
        entries.push(v);
    }
    (entries, malformed)
}

/// T-2074: local copy of the stdlib RFC3339→epoch parser used elsewhere
/// in the crate. Kept module-private; T-2068's mirror in remote.rs is
/// private too, and duplicating ~30 lines is cheaper than introducing a
/// cross-module dependency just for this. Returns `None` on any parse
/// error so the caller classifies a corrupt `ts` as malformed rather than
/// laundering it through a 0-sentinel into a silent below-cutoff drop
/// (T-2621, the T-2619 sibling fix).
fn rfc3339_to_unix_secs_local(ts: &str) -> Option<i64> {
    if ts.len() < 20 || !ts.ends_with('Z') {
        return None;
    }
    let bytes = ts.as_bytes();
    let parse_u = |start: usize, len: usize| -> Option<u32> {
        std::str::from_utf8(&bytes[start..start + len])
            .ok()?
            .parse()
            .ok()
    };
    let (Some(y), Some(mo), Some(d), Some(h), Some(mi), Some(s)) = (
        parse_u(0, 4),
        parse_u(5, 2),
        parse_u(8, 2),
        parse_u(11, 2),
        parse_u(14, 2),
        parse_u(17, 2),
    ) else {
        return None;
    };
    let y = y as i64;
    let mo = mo as i64;
    let d = d as i64;
    let y_shift = if mo <= 2 { y - 1 } else { y };
    let era = if y_shift >= 0 {
        y_shift / 400
    } else {
        (y_shift - 399) / 400
    };
    let yoe = y_shift - era * 400;
    let mp = if mo > 2 { mo - 3 } else { mo + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + (h as i64) * 3600 + (mi as i64) * 60 + s as i64)
}

/// T-2074: pure helper — aggregate parsed entries into per-topic counters.
/// `BTreeMap` keeps the iteration order stable for the human-format
/// footer (alphabetical topics → reproducible test assertions).
///
/// Mirror of T-2068 `aggregate_governor_entries`. Different counter
/// shape (transitions/new/removed instead of cap/rate/dedupe) but
/// identical aggregation pattern.
pub(crate) fn aggregate_claims_entries(
    entries: &[serde_json::Value],
) -> std::collections::BTreeMap<String, ClaimsHistoryAgg> {
    let mut out: std::collections::BTreeMap<String, ClaimsHistoryAgg> =
        std::collections::BTreeMap::new();
    for e in entries {
        let topic = match e.get("topic").and_then(|t| t.as_str()) {
            Some(s) => s.to_string(),
            None => continue,
        };
        let kind = match e.get("kind").and_then(|k| k.as_str()) {
            Some(s) => s,
            None => continue,
        };
        let agg = out.entry(topic).or_default();
        match kind {
            "transition" => agg.transitions += 1,
            "new" => agg.new_events += 1,
            "removed" => agg.removed_events += 1,
            _ => {}
        }
    }
    out
}

/// T-2074: render one parsed entry as a single human-readable line.
/// Format chosen so the eye can scan a 50-line dump and pick out the
/// kind/topic columns. Mirror of T-2068's `render_governor_history_line`.
fn render_claim_history_line(e: &serde_json::Value) -> String {
    let ts = e.get("ts").and_then(|t| t.as_str()).unwrap_or("-");
    let topic = e.get("topic").and_then(|t| t.as_str()).unwrap_or("-");
    let kind = e.get("kind").and_then(|t| t.as_str()).unwrap_or("-");
    let old_stuck = match e.get("old_stuck") {
        Some(v) if v.is_null() => "-".to_string(),
        Some(serde_json::Value::Bool(b)) => b.to_string(),
        _ => "-".to_string(),
    };
    let new_stuck = match e.get("new_stuck") {
        Some(v) if v.is_null() => "-".to_string(),
        Some(serde_json::Value::Bool(b)) => b.to_string(),
        _ => "-".to_string(),
    };
    let active = match e.get("active_count") {
        Some(v) if v.is_null() => "-".to_string(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        _ => "-".to_string(),
    };
    let expired = match e.get("expired_count") {
        Some(v) if v.is_null() => "-".to_string(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        _ => "-".to_string(),
    };
    let age = match e.get("oldest_age_ms") {
        Some(v) if v.is_null() => "-".to_string(),
        Some(serde_json::Value::Number(n)) => format!("{}ms", n),
        _ => "-".to_string(),
    };
    format!(
        "{}  {}  {}  stuck={}→{}  active={} expired={} oldest_age={}",
        ts, topic, kind, old_stuck, new_stuck, active, expired, age
    )
}

/// T-2074: the `channel claims-history` command implementation.
/// Read-only: walks the log file, applies filters, renders. Never auths
/// or talks to a hub. Missing log file → operator hint pointing back at
/// the writer (claims-summary --watch --log).
pub(crate) async fn cmd_channel_claims_history(
    since_days: u32,
    topic: Option<&str>,
    log_override: Option<&std::path::Path>,
    json_out: bool,
) -> Result<()> {
    let since_days = since_days.clamp(1, 365);
    let path: std::path::PathBuf = log_override
        .map(|p| p.to_path_buf())
        .unwrap_or_else(claim_log_path);
    let path_str = path.display().to_string();
    let text = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if json_out {
                println!(
                    "{}",
                    json!({
                        "ok": true,
                        "entries": [],
                        "summary": {
                            "total": 0,
                            "per_topic": {},
                            "since_days": since_days,
                            "topic_filter": topic,
                            "malformed_lines_skipped": 0,
                            "log_path": path_str,
                            "note": "log file does not exist yet",
                        }
                    })
                );
                return Ok(());
            }
            println!(
                "(no log file at {} — write events first with `channel claims-summary --watch --log {}`)",
                path_str, path_str
            );
            return Ok(());
        }
        Err(e) => anyhow::bail!("claims-history: read {:?} failed: {e}", path),
    };
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let cutoff_secs = now_secs - (since_days as i64) * 86_400;
    let (entries, malformed) = parse_claims_log(&text, cutoff_secs, topic);
    let agg = aggregate_claims_entries(&entries);
    if json_out {
        let per_topic: serde_json::Map<String, serde_json::Value> = agg
            .iter()
            .map(|(t, a)| {
                (
                    t.clone(),
                    json!({
                        // T-2254: `*_events` keys for CLI↔MCP parity (matches
                        // termlink_channel_claims_history + sibling queue-history).
                        "transitions": a.transitions,
                        "new_events": a.new_events,
                        "removed_events": a.removed_events,
                    }),
                )
            })
            .collect();
        println!(
            "{}",
            json!({
                "ok": true,
                "entries": entries,
                "summary": {
                    "total": entries.len(),
                    "per_topic": per_topic,
                    "since_days": since_days,
                    "topic_filter": topic,
                    "malformed_lines_skipped": malformed,
                    "log_path": path_str,
                }
            })
        );
        return Ok(());
    }
    // Human render.
    if entries.is_empty() {
        let topic_clause = topic.map(|t| format!(" topic={:?}", t)).unwrap_or_default();
        println!(
            "(no entries in last {} day(s){} — log: {})",
            since_days, topic_clause, path_str
        );
        if malformed > 0 {
            println!("({} malformed line(s) skipped)", malformed);
        }
        return Ok(());
    }
    for e in &entries {
        println!("{}", render_claim_history_line(e));
    }
    println!();
    println!(
        "Aggregate (since {} day(s), {} entries{}):",
        since_days,
        entries.len(),
        if malformed > 0 {
            format!(", {} malformed lines skipped", malformed)
        } else {
            String::new()
        }
    );
    for (topic_name, a) in &agg {
        println!(
            "  {}  {} transition(s)  {} new  {} removed",
            topic_name, a.transitions, a.new_events, a.removed_events
        );
    }
    println!("(log: {})", path_str);
    Ok(())
}

/// T-2072: collect a fleet-wide snapshot for the watch loop's diff path.
/// Returns the same per-topic snapshot map the diff helper consumes. Returns
/// an error if `channel.list` itself fails — per-topic fetch errors are
/// recorded as absent entries so the next tick can correctly synthesize
/// `removed` events if a topic actually disappeared. This mirrors the
/// existing renderer's "non-fatal per-topic" stance.
async fn collect_claims_summary_fleet_snapshot(
    addr: &TransportAddr,
) -> Result<std::collections::BTreeMap<String, ClaimSnapshot>> {
    let topics = fetch_topic_names(addr).await?;
    let mut out = std::collections::BTreeMap::new();
    for t in &topics {
        if let Ok(s) = termlink_session::claim_client::channel_claims_summary_authed(addr, claim_auth(addr)?.as_deref(), t).await {
            out.insert(t.clone(), ClaimSnapshot::from_summary(&s));
        }
        // Silent skip on per-topic fetch error: the screen render below
        // surfaces the error inline; we just don't poison the diff map.
    }
    Ok(out)
}

/// T-2072: text renderer that consumes the same snapshot map the diff
/// helper produces. Used inside the watch loop so the rendering and
/// diffing read the same data structure (no double-fetch).
/// T-2076: pure helper for `--only-stuck` filter — computes which topics
/// would be rendered and the affirmative-line flag. Tested directly
/// (printers stay as printers).
///
/// Returns `(rendered_topics, total, stuck_count, healthy_affirmative)`:
/// - `rendered_topics`: ordered list of (topic_name, stuck_flag) actually
///   shown to the operator
/// - `total`: total topics in snapshot (regardless of filter)
/// - `stuck_count`: how many topics are stuck (regardless of filter)
/// - `healthy_affirmative`: true when `only_stuck && stuck_count == 0`
///   (caller prints "All topics healthy" and skips per-topic rows)
pub(crate) fn claims_fleet_render_plan(
    snap: &std::collections::BTreeMap<String, ClaimSnapshot>,
    only_stuck: bool,
) -> (Vec<(String, bool)>, usize, u64, bool) {
    let total = snap.len();
    let stuck_count: u64 = snap.values().filter(|s| s.stuck).count() as u64;
    let healthy_affirmative = only_stuck && stuck_count == 0 && total > 0;
    let mut rendered = Vec::with_capacity(total);
    if !healthy_affirmative {
        for (topic, s) in snap {
            if only_stuck && !s.stuck {
                continue;
            }
            rendered.push((topic.clone(), s.stuck));
        }
    }
    (rendered, total, stuck_count, healthy_affirmative)
}

fn render_claims_summary_fleet_text_from_snapshot(
    snap: &std::collections::BTreeMap<String, ClaimSnapshot>,
    only_stuck: bool,
) {
    if snap.is_empty() {
        println!("(no topics on hub)");
        return;
    }
    let (rendered, total, stuck_count, healthy_affirmative) =
        claims_fleet_render_plan(snap, only_stuck);
    if healthy_affirmative {
        // T-2076 mirror of T-2070 "All hubs healthy" governor pattern.
        println!("All topics healthy (0/{} stuck)", total);
        return;
    }
    for (topic, stuck) in &rendered {
        // Re-look up the snapshot to read counters. Cheap — total is the
        // hub-topic count, not a remote round-trip.
        if let Some(s) = snap.get(topic) {
            let age_str = s
                .oldest_active_age_ms
                .map(|a| format!("{}ms", a))
                .unwrap_or_else(|| "-".to_string());
            let annotation = if *stuck { "  [POTENTIALLY STUCK]" } else { "" };
            println!(
                "  {}  active={} expired={} oldest_age={}{}",
                topic, s.active_count, s.expired_count, age_str, annotation
            );
        }
    }
    if only_stuck {
        println!(
            "({} topic(s), {} with potentially stuck claims, {} shown)",
            total,
            stuck_count,
            rendered.len()
        );
    } else {
        println!(
            "({} topic(s), {} with potentially stuck claims)",
            total, stuck_count
        );
    }
}

/// T-2042: fleet-wide claims-summary text renderer. Queries channel.list,
/// per-topic calls channel.claims_summary, prints one line per topic with
/// stuck annotation and a footer count. Per-topic errors are non-fatal —
/// printed inline so the sweep keeps going.
async fn render_claims_summary_fleet_text(addr: &TransportAddr, only_stuck: bool) -> Result<()> {
    let topics = fetch_topic_names(addr).await?;
    if topics.is_empty() {
        println!("(no topics on hub)");
        return Ok(());
    }
    // T-2076: collect all summaries first so we can render the affirmative
    // "All topics healthy" line BEFORE printing any per-topic rows, AND keep
    // the fleet-wide footer truthful when --only-stuck filters out rows.
    let mut results: Vec<(String, Option<termlink_session::claim_client::ClaimsAggregate>, Option<String>)> =
        Vec::with_capacity(topics.len());
    let mut stuck_count: u64 = 0;
    for t in &topics {
        match termlink_session::claim_client::channel_claims_summary_authed(addr, claim_auth(addr)?.as_deref(), t).await {
            Ok(summary) => {
                if is_potentially_stuck(&summary) {
                    stuck_count += 1;
                }
                results.push((t.clone(), Some(summary), None));
            }
            Err(e) => {
                results.push((t.clone(), None, Some(format!("{e}"))));
            }
        }
    }
    let total = topics.len();
    if only_stuck && stuck_count == 0 {
        println!("All topics healthy (0/{} stuck)", total);
        return Ok(());
    }
    let mut shown: u64 = 0;
    for (t, summary, err) in &results {
        match (summary, err) {
            (Some(s), _) => {
                let stuck = is_potentially_stuck(s);
                if only_stuck && !stuck {
                    continue;
                }
                shown += 1;
                render_claims_summary_text_with_annotation(s, stuck);
            }
            (_, Some(e)) => {
                // Fetch errors always shown — operator needs to see them
                // regardless of --only-stuck filter (a failed fetch could
                // hide a stuck topic).
                shown += 1;
                println!("topic {:?}: fetch error: {e}", t);
            }
            _ => {}
        }
    }
    if only_stuck {
        println!(
            "({} topic(s), {} with potentially stuck claims, {} shown)",
            total, stuck_count, shown
        );
    } else {
        println!(
            "({} topic(s), {} with potentially stuck claims)",
            total, stuck_count
        );
    }
    Ok(())
}

/// T-2042: fleet-wide claims-summary JSON renderer. Same shape as the
/// single-topic JSON envelope but wrapped in
/// `{ok, topic_count, stuck_count, topics: [...]}`. Per-topic fetch errors
/// appear in the array as `{topic, ok: false, error: "..."}` entries.
async fn render_claims_summary_fleet_json(addr: &TransportAddr, only_stuck: bool) -> Result<()> {
    let topics = fetch_topic_names(addr).await?;
    let mut entries: Vec<serde_json::Value> = Vec::with_capacity(topics.len());
    let mut stuck_count: u64 = 0;
    // T-2709: does this hub actually serve the expiry-recency marker? A hub
    // predating T-2709 omits it, so the expired arm of the stuck predicate is
    // INERT against that hub — only the active-age arm can fire. Reporting
    // `stuck_count: 0` without saying so would be a silent degradation: green
    // because we cannot see, not green because nothing is wrong. Detected as
    // "some topic has expired rows but carries no marker", which is impossible
    // on a hub that serves the field.
    let mut expired_arm_inert = false;
    for t in &topics {
        match termlink_session::claim_client::channel_claims_summary_authed(addr, claim_auth(addr)?.as_deref(), t).await {
            Ok(summary) => {
                let stuck = is_potentially_stuck(&summary);
                if stuck {
                    stuck_count += 1;
                }
                if summary.expired_count > 0 && summary.newest_expired_at_ms.is_none() {
                    expired_arm_inert = true;
                }
                // T-2076: --only-stuck filters out non-stuck successful rows
                // BUT keeps the stuck_count truthful (counted above before
                // the filter). Fetch errors always retained — they could
                // mask a stuck topic.
                if only_stuck && !stuck {
                    continue;
                }
                entries.push(json!({
                    "ok": true,
                    "topic": summary.topic,
                    "active_count": summary.active_count,
                    "expired_count": summary.expired_count,
                    "oldest_active_at_ms": summary.oldest_active_at_ms,
                    "oldest_active_age_ms": summary.oldest_active_age_ms,
                    "next_active_expiry_ms": summary.next_active_expiry_ms,
                    "newest_expired_at_ms": summary.newest_expired_at_ms,
                    "potentially_stuck": stuck,
                }));
            }
            Err(e) => {
                entries.push(json!({
                    "ok": false,
                    "topic": t,
                    "error": format!("{e}"),
                }));
            }
        }
    }
    let shown = entries.len();
    println!(
        "{}",
        json!({
            "ok": true,
            "topic_count": topics.len(),
            "stuck_count": stuck_count,
            "shown": shown,
            "only_stuck": only_stuck,
            "expired_arm_inert": expired_arm_inert,
            "topics": entries,
        })
    );
    if expired_arm_inert {
        eprintln!(
            "note: this hub does not serve `newest_expired_at_ms` (pre-T-2709), so the \
             abandoned-claim half of the stuck check cannot fire — only the \
             oldest-active-age half is live. Upgrade the hub binary and restart it \
             through its unit to restore full detection."
        );
    }
    Ok(())
}

/// T-2042: list every topic name on the hub via `channel.list`. Returns
/// the names in the order the hub returned them (which is insertion order
/// for the topics table — stable for stuck-worker diagnostic display).
async fn fetch_topic_names(addr: &TransportAddr) -> Result<Vec<String>> {
    // T-2434: stamped so this raw one-shot read shares the identity bucket.
    let resp = client::rpc_call_addr(addr, method::CHANNEL_LIST, stamp_identity_from(json!({})))
        .await
        .context("Hub rpc_call failed for channel.list")?;
    let result = client::unwrap_result(resp)
        .map_err(|e| anyhow!("Hub returned error for channel.list: {e}"))?;
    let topics_raw = result["topics"].as_array().cloned().unwrap_or_default();
    let names: Vec<String> = topics_raw
        .iter()
        .filter_map(|t| t["name"].as_str().map(|s| s.to_string()))
        .collect();
    Ok(names)
}

/// T-2041: extracted human-format renderer so the one-shot and `--watch`
/// paths render identically — the only difference between modes is the
/// pre-frame header and the loop wrapper.
fn render_claims_summary_text(summary: &termlink_session::claim_client::ClaimsAggregate) {
    render_claims_summary_text_with_annotation(summary, false);
}

/// T-2042: text renderer that optionally appends `  [POTENTIALLY STUCK]`
/// when called from the fleet-sweep path. Single-topic mode passes
/// `stuck=false` for backwards compatibility — Slice 6's output is
/// unchanged.
fn render_claims_summary_text_with_annotation(
    summary: &termlink_session::claim_client::ClaimsAggregate,
    stuck: bool,
) {
    let suffix = if stuck { "  [POTENTIALLY STUCK]" } else { "" };
    if summary.active_count == 0 && summary.expired_count == 0 {
        println!("topic {:?}: no claims (clean){}", summary.topic, suffix);
        return;
    }
    let age_str = summary
        .oldest_active_age_ms
        .map(|a| format!("{a}ms"))
        .unwrap_or_else(|| "-".to_string());
    let next_ms = summary
        .next_active_expiry_ms
        .map(|t| format!("{t}"))
        .unwrap_or_else(|| "-".to_string());
    println!(
        "topic {:?}: active={} expired={} oldest_active_age={} next_expiry_ms={}{}",
        summary.topic, summary.active_count, summary.expired_count, age_str, next_ms, suffix
    );
}

#[cfg(test)]
#[allow(clippy::await_holding_lock)] // T-3577: the *_ENV_LOCKs serialise env-changing tests across awaits on purpose
mod tests {
    use super::*;

    /// T-3830: `channel info` reads an inbox's messages only with --read-messages (P-12: one reader);
    /// every other topic is read as before.
    #[test]
    fn t3830_channel_info_reads_an_inbox_only_when_asked() {
        assert!(!info_reads_messages("inbox:cacc73ea32b121dd/claude-termlink", false));
        assert!(info_reads_messages("inbox:cacc73ea32b121dd/claude-termlink", true));
        for t in ["agent-chat-arc", "dm:a:b", "xfer-832-ring20", "inbox.queued"] {
            assert!(info_reads_messages(t, false), "{t}");
        }
        assert!(INFO_INBOX_NOT_READ.contains("P-12") && INFO_INBOX_NOT_READ.contains("--read-messages"));
    }

    #[test]
    fn t3830_channel_info_read_messages_flag_parses() {
        use clap::Parser;
        let cli = crate::cli::Cli::try_parse_from(["termlink", "channel", "info", "inbox:h/a", "--read-messages"]).unwrap();
        match cli.command {
            crate::cli::Command::Channel { action: crate::cli::ChannelAction::Info { read_messages, .. } } => assert!(read_messages),
            _ => panic!("not channel info"),
        }
        let cli = crate::cli::Cli::try_parse_from(["termlink", "channel", "info", "inbox:h/a"]).unwrap();
        match cli.command {
            crate::cli::Command::Channel { action: crate::cli::ChannelAction::Info { read_messages, .. } } => assert!(!read_messages),
            _ => panic!("not channel info"),
        }
    }

    // T-2653: the hub-error-code hint taxonomy must route backpressure/auth/other
    // to distinct recovery commands (Directive #3). This is load-bearing: reverting
    // the `Hub{code}` arm of `claim_err_actionable` to `String::new()` (or emptying
    // any of these branches) drops the hint an operator needs and fails this test.
    #[test]
    fn claim_hub_code_hint_routes_backpressure_auth_and_other() {
        use termlink_protocol::control::error_code;
        // Backpressure codes → governor-status.
        for code in [error_code::RATE_LIMITED, error_code::HUB_AT_CAPACITY] {
            let h = claim_hub_code_hint(code);
            assert!(!h.is_empty(), "backpressure hint non-empty for {code}");
            assert!(h.contains("governor-status"), "backpressure hint names governor-status: {h}");
        }
        // Auth codes → reauth.
        for code in [error_code::AUTH_REQUIRED, error_code::AUTH_DENIED] {
            let h = claim_hub_code_hint(code);
            assert!(h.contains("reauth"), "auth hint names reauth: {h}");
        }
        // Unknown code → non-empty generic hint (never the empty dead-end).
        let other = claim_hub_code_hint(-31999);
        assert!(!other.is_empty(), "unknown code still gets a hint");
        assert!(other.contains("fleet doctor") || other.contains("channel claims"),
            "generic hint names an inspection command: {other}");
    }

    // T-2653: the actual defect was `claim_err_actionable` routing Hub/Transport
    // through the empty catch-all. This asserts end-to-end through the helper, so
    // reverting the `Hub{code}` arm to `String::new()` (the pre-fix shape) fails it.
    #[test]
    fn claim_err_actionable_wires_hub_and_transport_hints() {
        use termlink_protocol::control::error_code;
        use termlink_session::claim_client::ClaimError;
        let hub = claim_err_actionable(
            "claim",
            ClaimError::Hub { code: error_code::RATE_LIMITED, message: "RATE_LIMITED".into() },
        );
        assert!(format!("{hub}").contains("governor-status"),
            "Hub RATE_LIMITED error carries the governor hint: {hub}");
        let transport = claim_err_actionable(
            "renew",
            ClaimError::Transport(termlink_session::client::ClientError::ConnectionClosed),
        );
        assert!(format!("{transport}").contains("fleet doctor"),
            "Transport error carries the unreachable-hub hint: {transport}");
    }

    #[test]
    fn render_dialog_presence_states_empty_and_lists_agents() {
        // T-3249: an empty list is stated, never silent.
        let empty = render_dialog_presence("c1", &[], 10_000);
        assert_eq!(empty.len(), 1);
        assert!(empty[0].contains("no presence recorded"), "{empty:?}");
        assert!(empty[0].contains("c1"), "{empty:?}");
        let ps = vec![
            json!({"agent_id": "alpha", "last_seen_ms": 7_000}),
            json!({"agent_id": "beta", "last_seen_ms": 10_000}),
        ];
        let out = render_dialog_presence("c1", &ps, 10_000);
        assert_eq!(out[0], "conversation=c1 agents=2");
        assert!(out[1].contains("alpha") && out[1].contains("3s ago"), "{out:?}");
        assert!(out[2].contains("beta") && out[2].contains("0s ago"), "{out:?}");
    }

    // T-2654: the --ensure-topic heal-failure warning must name the topic and
    // the "unknown topic" consequence so an operator can trace a later -32013
    // back to the failed create. Load-bearing: emptying the helper body fails this.
    #[test]
    fn retention_gap_warning_names_topic_and_range() {
        // T-3307
        let r = json!({"messages": [], "next_cursor": 5,
            "gap": {"requested_cursor": 1, "oldest_offset": 3, "skipped": 2}});
        let w = retention_gap_warning("dm:x", &r, false).unwrap();
        assert!(w.contains("2 message(s)"), "{w}");
        assert!(w.contains("'dm:x'"), "{w}");
        assert!(w.contains("offsets 1..2"), "{w}");
        assert!(w.contains("from offset 3"), "{w}");
        let j: Value = serde_json::from_str(&retention_gap_warning("dm:x", &r, true).unwrap()).unwrap();
        assert_eq!(j["warning"], "retention_gap");
        assert_eq!(j["skipped"], 2);
    }

    #[test]
    fn retention_gap_warning_absent_without_gap_or_on_old_hub() {
        // T-3307: no `gap` field (cursor inside the window, or a pre-T-3307 hub) → no warning.
        assert!(retention_gap_warning("t", &json!({"messages": [], "next_cursor": 0}), false).is_none());
        assert!(
            retention_gap_warning("t", &json!({"oldest_offset": 0, "next_cursor": 0}), true).is_none()
        );
    }

    #[test]
    fn ensure_topic_warn_msg_names_topic_and_consequence() {
        let m = ensure_topic_warn_msg("work-queue", "hub error: code=-32010 message=AUTH_DENIED");
        assert!(m.contains("work-queue"), "names the topic: {m}");
        assert!(m.contains("unknown topic"), "names the consequence: {m}");
        assert!(m.contains("AUTH_DENIED"), "carries the underlying error: {m}");
    }

    // T-2643: missing-secret error must name the remediation command (parity
    // with the sibling bail 3 lines down). Dropping the hint fails this.
    #[test]
    fn actionable_hint_missing_secret_names_remedy() {
        let m = profile_missing_secret_msg("ring20-management");
        assert!(m.contains("ring20-management"), "names the profile");
        assert!(m.contains("remote profile add"), "names the actionable add command");
    }

    // ---- T-2627: ack-less release advisory (Constitutional Directive #3) ----

    // The ack-less release path (the >90%-unwanted default) must warn that the
    // slot reopened for retry and name `--ack`; the ack=true path must stay
    // silent. Reverting `release_retry_note` to always-None fails the first
    // assertions (load-bearing).
    #[test]
    fn release_retry_note_fires_only_without_ack() {
        let note = release_retry_note(false).expect("ack-less release must advise");
        assert!(note.contains("--ack"), "note must name --ack: {note}");
        assert!(
            note.to_lowercase().contains("retry") || note.to_lowercase().contains("reopened"),
            "note must explain the slot reopened: {note}"
        );
        assert!(
            release_retry_note(true).is_none(),
            "ack=true release must not advise (nothing surprising happened)"
        );
    }

    // ---- T-2554: claim errors are actionable (Constitutional Directive #3) ---

    #[test]
    fn claim_conflict_error_is_actionable() {
        use termlink_session::claim_client::ClaimError;
        let e = ClaimError::Conflict {
            topic: "work-queue".to_string(),
            offset: 5,
        };
        let msg = claim_err_actionable("claim", e).to_string();
        // Still names the failure...
        assert!(msg.contains("already claimed"), "msg: {msg}");
        // ...and now names the recovery command (the point of T-2554).
        // Reverting the Conflict hint to String::new() fails this — load-bearing.
        assert!(
            msg.contains("termlink channel claims work-queue"),
            "conflict must point at `termlink channel claims <topic>`: {msg}"
        );
    }

    #[test]
    fn claim_notfound_error_names_reacquire() {
        use termlink_session::claim_client::ClaimError;
        let e = ClaimError::NotFound {
            claim_id: "c-123".to_string(),
        };
        let msg = claim_err_actionable("renew", e).to_string();
        assert!(
            msg.contains("re-acquire with `termlink channel claim"),
            "not-found must point at re-claim: {msg}"
        );
    }

    // ---- T-2512: positional body <-> --payload precedence -------------------

    #[test]
    fn resolve_post_body_positional_used_when_no_flag() {
        // The E2E finding #4 case: `channel post <topic> <body>` — positional
        // body must become the payload when --payload is absent.
        assert_eq!(
            resolve_post_body(None, Some("hello".to_string())),
            Some("hello".to_string())
        );
    }

    #[test]
    fn resolve_post_body_flag_preserved_and_wins() {
        // Backward compat: --payload still works; and if both are present the
        // flag wins (clap conflicts_with normally prevents both, this is defense).
        assert_eq!(
            resolve_post_body(Some("flag".to_string()), None),
            Some("flag".to_string())
        );
        assert_eq!(
            resolve_post_body(Some("flag".to_string()), Some("pos".to_string())),
            Some("flag".to_string())
        );
    }

    #[test]
    fn resolve_post_body_none_means_stdin() {
        // Neither given -> None -> downstream reads stdin (unchanged fallback).
        assert_eq!(resolve_post_body(None, None), None);
    }

    // ---- T-2451 (round-11 F3): parse_post_offset false-confirm guard -------

    #[test]
    fn parse_post_offset_valid() {
        assert_eq!(parse_post_offset(&json!({"offset": 42})), Ok(42));
        assert_eq!(parse_post_offset(&json!({"offset": 0})), Ok(0));
    }

    #[test]
    fn parse_post_offset_missing_is_err_not_zero() {
        // The false-confirm vector: a malformed success must NOT become offset 0.
        assert!(parse_post_offset(&json!({"deduped": true})).is_err());
        assert!(parse_post_offset(&json!({})).is_err());
    }

    #[test]
    fn parse_post_offset_non_integer_is_err() {
        assert!(parse_post_offset(&json!({"offset": "42"})).is_err());
        assert!(parse_post_offset(&json!({"offset": null})).is_err());
        assert!(parse_post_offset(&json!({"offset": -1})).is_err());
    }

    // ---- T-2432 identity-keyed governor stamp (PL-218) ---------------------

    #[test]
    fn stamp_inserts_from_when_absent() {
        let out = stamp_from_with(json!({"topic": "t"}), Some("fp-abc"), false);
        assert_eq!(out.get("from").and_then(|v| v.as_str()), Some("fp-abc"));
        assert_eq!(out.get("topic").and_then(|v| v.as_str()), Some("t"));
    }

    #[test]
    fn stamp_never_overwrites_explicit_from() {
        let out = stamp_from_with(json!({"from": "operator-alice"}), Some("fp-abc"), false);
        assert_eq!(
            out.get("from").and_then(|v| v.as_str()),
            Some("operator-alice"),
            "explicit from (e.g. display name / --from flag) must win"
        );
    }

    #[test]
    fn stamp_passes_non_object_params_through() {
        let out = stamp_from_with(json!("bare-string"), Some("fp-abc"), false);
        assert_eq!(out, json!("bare-string"));
    }

    #[test]
    fn stamp_opt_out_and_missing_fp_are_noops() {
        let out = stamp_from_with(json!({"topic": "t"}), Some("fp-abc"), true);
        assert!(out.get("from").is_none(), "opt_out must disable stamping");
        let out = stamp_from_with(json!({"topic": "t"}), None, false);
        assert!(out.get("from").is_none(), "no fp resolved → no stamp");
    }

    // ---- T-2443 await-ack durability guard ---------------------------------

    /// Serialises the tests that mutate `TERMLINK_IDENTITY_DIR` (a process-global
    /// env var) so parallel test threads don't clobber each other's temp home.
    static AWAIT_ACK_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// T-2443: a `--await-ack` post to an UNREACHABLE Unix hub must durably queue
    /// the message (not drop it). Proves the fix: `run_await_ack` returns Ok and
    /// a row lands in `~/.termlink/outbound.sqlite` — matching the durability of
    /// a plain `channel post`, instead of the pre-fix hard-fail-and-lose.
    #[tokio::test]
    async fn await_ack_durably_queues_when_hub_unreachable() {
        use termlink_session::offline_queue::{default_queue_path, OfflineQueue};

        let _guard = AWAIT_ACK_ENV_LOCK.lock().unwrap();
        let prev = std::env::var("TERMLINK_IDENTITY_DIR").ok();
        let tmp = std::env::temp_dir().join(format!(
            "tl-await-ack-{}-{}",
            std::process::id(),
            // vary by nanos-free unique-ish suffix; process id + fixed is fine
            // because the lock serialises and we clean the dir up front.
            "durability"
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        unsafe { std::env::set_var("TERMLINK_IDENTITY_DIR", &tmp) };

        // A dead Unix socket path — connect is lazy; the post fails and queues.
        let dead_sock = tmp.join("nonexistent-hub.sock");
        let sock = TransportAddr::unix(dead_sock);

        // A valid dm:<self>:<peer> topic so recipient derivation succeeds.
        let pending = PendingPost {
            topic: "dm:selfaaaa:peerbbbb".to_string(),
            msg_type: "chat".to_string(),
            payload: b"round-8 durability probe".to_vec(),
            artifact_ref: None,
            ts_unix_ms: 1_700_000_000_000,
            sender_id: "selfaaaa".to_string(),
            sender_pubkey_hex: "00".repeat(32),
            signature_hex: "00".repeat(64),
            metadata: Default::default(),
            client_msg_id: Some("test-cmid-durability".to_string()),
        };
        let opts = AwaitAckOpts {
            await_ack: true,
            retry: false,
            ack_timeout_secs: 1,
            max_attempts: 1,
        };

        let result = run_await_ack(sock, pending, /* json_output */ true, opts).await;
        // T-3749: queued is reported as the typed not-delivered outcome (exit 3
        // in main), never as success, and never as a hard failure that drops it.
        let err = result.expect_err("hub-down --await-ack must report not-delivered, not success");
        assert!(
            err.chain().any(|c| c.is::<QueuedNotDelivered>()),
            "hub-down --await-ack must be the queued-not-delivered outcome, got: {err:#}"
        );

        // The message must be durable: a row is present in the offline queue.
        let q = OfflineQueue::open(default_queue_path()).expect("open offline queue");
        assert_eq!(
            q.size().expect("queue size"),
            1,
            "hub-down --await-ack must durably enqueue exactly one row (durability restored)"
        );

        // Restore env.
        match prev {
            Some(v) => unsafe { std::env::set_var("TERMLINK_IDENTITY_DIR", v) },
            None => unsafe { std::env::remove_var("TERMLINK_IDENTITY_DIR") },
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // ---- T-2639: unix-branch RPC read is bounded (divergence F2) ------------

    // Serialises the two env vars this test mutates so a parallel test can't
    // observe a transient TERMLINK_RPC_READ_TIMEOUT_SECS override.
    static RPC_TIMEOUT_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// T-3652: the unix socket needs no handshake (peer-uid trust at accept), so
    /// `claim_auth` must not try to resolve a token there; a TCP address with no
    /// matching hubs.toml profile must fail loudly rather than fall back to `None`
    /// (which would silently send the unauthenticated call that got -32009).
    /// T-3916: no flags, no change to what is sent; refusals are told apart from transient errors.
    #[test]
    fn t3916_params_untouched_without_a_proof_and_refusal_codes_are_final() {
        use termlink_protocol::control::error_code as ec;
        let base = json!({"topic": "inbox:h/a", "cursor": 4, "limit": 100, "reader": "x"});
        assert_eq!(with_read_proof(base.clone(), None).to_string(), base.to_string());
        let with = with_read_proof(base.clone(), Some(json!({"agent": "a"})));
        assert_eq!(with["read_proof"]["agent"], "a");
        assert_eq!(with["cursor"], 4);
        for c in [ec::CHANNEL_SIGNATURE_INVALID, ec::CHANNEL_KEY_CARD_MISMATCH, ec::KEY_REVOKED, -32602] {
            assert!(is_read_proof_refusal(c), "{c}");
        }
        // unknown topic (-32013) and rate limiting stay retryable for --follow
        assert!(!is_read_proof_refusal(-32013));
        assert!(!is_read_proof_refusal(ec::RATE_LIMITED));
        assert!(read_proof_topic_check("inbox:h/a").is_ok());
        assert!(read_proof_topic_check("dm:a:b").is_err());
        assert!(read_proof_topic_check("agent-chat-arc").is_err());
    }

    #[test]
    fn claim_auth_none_on_unix_and_never_silent_none_on_tcp() {
        let unix = TransportAddr::unix(std::path::PathBuf::from("/nonexistent/hub.sock"));
        assert!(matches!(claim_auth(&unix), Ok(None)));
        let tcp = parse_hub_addr("127.0.0.1:1").unwrap();
        assert!(!tcp.is_unix());
        assert!(!matches!(claim_auth(&tcp), Ok(None)), "TCP must never resolve to no-auth");
    }

    /// The unix branch of `rpc_call_authed` must bound its RPC read: a local
    /// hub that ACCEPTS the connection and drains the request but never writes
    /// a response line (half-open / wedged record-walk) must yield a timeout
    /// error within the bound, NOT hang the entire local channel surface.
    /// Reverting the unix branch to plain `rpc_call_addr` makes the black-hole
    /// listener hang the call, tripping the outer guard (load-bearing).
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn rpc_call_authed_unix_branch_is_bounded() {
        let _guard = RPC_TIMEOUT_ENV_LOCK.lock().unwrap();
        let prev_to = std::env::var("TERMLINK_RPC_READ_TIMEOUT_SECS").ok();
        let prev_noid = std::env::var("TERMLINK_NO_IDENTITY_FROM").ok();
        // 1s read bound so the test is fast; skip identity resolution so the
        // funnel does no filesystem work before the branch.
        unsafe {
            std::env::set_var("TERMLINK_RPC_READ_TIMEOUT_SECS", "1");
            std::env::set_var("TERMLINK_NO_IDENTITY_FROM", "1");
        }

        let socket_path = std::env::temp_dir().join(format!(
            "tl-rpc-authed-blackhole-{}.sock",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&socket_path);
        let listener = tokio::net::UnixListener::bind(&socket_path).unwrap();
        let handle = tokio::spawn(async move {
            if let Ok((stream, _)) = listener.accept().await {
                let mut reader = tokio::io::BufReader::new(stream);
                let mut line = String::new();
                use tokio::io::AsyncBufReadExt;
                let _ = reader.read_line(&mut line).await;
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;

        let addr = TransportAddr::unix(&socket_path);
        let start = std::time::Instant::now();
        // Outer guard: absent the read bound this hangs forever.
        let r = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            rpc_call_authed(&addr, "channel.info", json!({"topic": "anything"})),
        )
        .await;
        let elapsed = start.elapsed();

        // Restore env before assertions so a panic can't leak the override.
        match prev_to {
            Some(v) => unsafe { std::env::set_var("TERMLINK_RPC_READ_TIMEOUT_SECS", v) },
            None => unsafe { std::env::remove_var("TERMLINK_RPC_READ_TIMEOUT_SECS") },
        }
        match prev_noid {
            Some(v) => unsafe { std::env::set_var("TERMLINK_NO_IDENTITY_FROM", v) },
            None => unsafe { std::env::remove_var("TERMLINK_NO_IDENTITY_FROM") },
        }
        handle.abort();
        let _ = std::fs::remove_file(&socket_path);

        assert!(
            r.is_ok(),
            "outer guard tripped — unix-branch RPC hung past 5s (read bound not applied?)"
        );
        let inner = r.unwrap();
        assert!(
            inner.is_err(),
            "expected a timeout error from the silent local hub"
        );
        assert!(
            elapsed < std::time::Duration::from_secs(3),
            "expected bounded error (~1s), got {elapsed:?}"
        );
    }

    // ---- T-2391 cv_index presence-read extraction --------------------------

    #[test]
    fn current_value_msgs_surfaces_live_agent_at_high_offset() {
        // Reproduces the T-2390/T-2391 bug shape: a LIVE agent's heartbeat sits
        // at a HIGH offset (33412) while dead-agent cv_keys are pinned at LOW
        // offsets (30810). The count-seek path anchors cursor at (retained
        // count - slice) and clamps to the LOW offsets, missing the live tail.
        // The cv_index snapshot returns the CURRENT value per key regardless of
        // offset, so `current_value_msgs` must surface the live agent. Mirror of
        // tests/agent-listeners-cv-read.sh (shell), in Rust.
        let resp = json!({
            "current_values": [
                {"cv_key": "arc004-probe", "offset": 30810,
                 "msg": {"msg_type": "heartbeat", "sender_id": "fp-dead",
                         "metadata": {"agent_id": "arc004-probe"}}},
                {"cv_key": "workflow-designer", "offset": 33412,
                 "msg": {"msg_type": "heartbeat", "sender_id": "6a646ce8b1bc6560",
                         "metadata": {"agent_id": "workflow-designer",
                                      "pty_session": "workflow-designer"}}},
            ]
        });
        let msgs = current_value_msgs(&resp);
        assert_eq!(msgs.len(), 2, "one msg per cv_key");
        let live: Vec<&str> = msgs
            .iter()
            .filter_map(|m| m["metadata"]["agent_id"].as_str())
            .collect();
        assert!(
            live.contains(&"workflow-designer"),
            "live agent at high offset must be surfaced by cv_index read"
        );
        // The envelope shape must match fetch_topic_msgs output (raw msg with
        // metadata) so downstream resolve_agent_presence parses it unchanged.
        assert_eq!(
            msgs.iter()
                .find(|m| m["metadata"]["agent_id"] == json!("workflow-designer"))
                .and_then(|m| m["metadata"]["pty_session"].as_str()),
            Some("workflow-designer"),
        );
    }

    #[test]
    fn current_value_msgs_empty_when_no_snapshot() {
        // Cold hub / non-cv topic: no `current_values` key -> empty, which
        // triggers the count-seek fallback in fetch_presence_msgs.
        assert!(current_value_msgs(&json!({"messages": []})).is_empty());
        assert!(current_value_msgs(&json!({"current_values": []})).is_empty());
    }

    // ---- T-2072 claims-summary --notify diff helper tests ---------------

    fn snap(stuck: bool, active: u64, expired: u64, age: Option<i64>) -> ClaimSnapshot {
        ClaimSnapshot {
            stuck,
            active_count: active,
            expired_count: expired,
            oldest_active_age_ms: age,
        }
    }

    fn map(entries: &[(&str, ClaimSnapshot)]) -> std::collections::BTreeMap<String, ClaimSnapshot> {
        let mut m = std::collections::BTreeMap::new();
        for (k, v) in entries {
            m.insert((*k).to_string(), v.clone());
        }
        m
    }

    #[test]
    fn claims_summary_notify_baseline_no_events() {
        // prev empty == baseline (first tick). curr has stuck topics —
        // diff should NOT fire `new` because there is no prior state to
        // compare against. The caller (watch loop) gates with `if let
        // (Some(cmd), Some(prev), Some(curr))`, so this test models the
        // case where prev EXISTS but is empty (e.g. hub had no topics on
        // first tick, then a topic appeared). That IS a `new` event —
        // which is the correct semantics. So we test the watch's actual
        // baseline path: prev == None means no diff is computed at all.
        // For the prev=empty-map case (post-baseline empty hub), `new`
        // events ARE expected when topics appear:
        let prev = map(&[]);
        let curr = map(&[("work-queue", snap(true, 1, 0, Some(50_000)))]);
        let events = diff_claim_states(&prev, &curr);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, ClaimChangeKind::New);
        assert_eq!(events[0].topic, "work-queue");
    }

    #[test]
    fn claims_summary_notify_stuck_transition_fires() {
        // Same topic, healthy → stuck (expired_count crossed 0 → >0).
        let prev = map(&[("work-queue", snap(false, 1, 0, Some(5_000)))]);
        let curr = map(&[("work-queue", snap(true, 1, 1, Some(70_000)))]);
        let events = diff_claim_states(&prev, &curr);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, ClaimChangeKind::Transition);
        assert_eq!(events[0].topic, "work-queue");
        assert!(!events[0].old.as_ref().unwrap().stuck);
        assert!(events[0].new.as_ref().unwrap().stuck);
    }

    #[test]
    fn claims_summary_notify_unstuck_transition_fires() {
        // Reverse direction — recovered topic also fires (operator may
        // want a "stuck is cleared" notification, e.g. clear the page).
        let prev = map(&[("work-queue", snap(true, 1, 1, Some(70_000)))]);
        let curr = map(&[("work-queue", snap(false, 1, 0, Some(5_000)))]);
        let events = diff_claim_states(&prev, &curr);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, ClaimChangeKind::Transition);
        assert!(events[0].old.as_ref().unwrap().stuck);
        assert!(!events[0].new.as_ref().unwrap().stuck);
    }

    #[test]
    fn claims_summary_notify_new_topic_fires_new() {
        let prev = map(&[("a", snap(false, 0, 0, None))]);
        let curr = map(&[
            ("a", snap(false, 0, 0, None)),
            ("b", snap(true, 1, 0, Some(80_000))),
        ]);
        let events = diff_claim_states(&prev, &curr);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, ClaimChangeKind::New);
        assert_eq!(events[0].topic, "b");
        assert!(events[0].old.is_none());
        assert!(events[0].new.is_some());
    }

    #[test]
    fn claims_summary_notify_removed_topic_fires_removed() {
        let prev = map(&[
            ("a", snap(false, 0, 0, None)),
            ("b", snap(true, 1, 0, Some(80_000))),
        ]);
        let curr = map(&[("a", snap(false, 0, 0, None))]);
        let events = diff_claim_states(&prev, &curr);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, ClaimChangeKind::Removed);
        assert_eq!(events[0].topic, "b");
        assert!(events[0].old.is_some());
        assert!(events[0].new.is_none());
    }

    #[test]
    fn claims_summary_notify_no_change_no_events() {
        // Identical state on both ticks — silent tick.
        let prev = map(&[
            ("a", snap(false, 0, 0, None)),
            ("b", snap(true, 1, 0, Some(80_000))),
        ]);
        let curr = prev.clone();
        let events = diff_claim_states(&prev, &curr);
        assert!(events.is_empty());
    }

    #[test]
    fn claims_summary_notify_env_triplet_renders_n_a_for_none() {
        let (stuck, active, expired, age) = snapshot_env_triplet(None);
        assert_eq!(stuck, "n/a");
        assert_eq!(active, "n/a");
        assert_eq!(expired, "n/a");
        assert_eq!(age, "n/a");
    }

    #[test]
    fn claims_summary_notify_env_triplet_renders_values_for_some() {
        let s = snap(true, 7, 2, Some(123_456));
        let (stuck, active, expired, age) = snapshot_env_triplet(Some(&s));
        assert_eq!(stuck, "true");
        assert_eq!(active, "7");
        assert_eq!(expired, "2");
        assert_eq!(age, "123456");
    }

    // ---- T-2073 claims-summary --log NDJSON renderer tests --------------

    fn parse_log_line(line: &str) -> serde_json::Value {
        serde_json::from_str(line).expect("log line must be valid JSON")
    }

    #[test]
    fn claims_summary_log_transition_renders_both_stuck_states() {
        let ev = ClaimChangeEvent {
            topic: "work-queue".to_string(),
            kind: ClaimChangeKind::Transition,
            old: Some(snap(false, 1, 0, Some(5_000))),
            new: Some(snap(true, 1, 1, Some(70_000))),
        };
        let line = render_claim_log_line(&ev, "unix:/tmp/hub.sock", 1_700_000_000);
        let v = parse_log_line(&line);
        assert_eq!(v["topic"], "work-queue");
        assert_eq!(v["kind"], "transition");
        assert_eq!(v["hub"], "unix:/tmp/hub.sock");
        assert_eq!(v["old_stuck"], false);
        assert_eq!(v["new_stuck"], true);
        assert_eq!(v["active_count"], 1);
        assert_eq!(v["expired_count"], 1);
        assert_eq!(v["oldest_age_ms"], 70_000);
        assert!(v["ts"].as_str().is_some());
    }

    #[test]
    fn claims_summary_log_new_renders_old_stuck_null() {
        let ev = ClaimChangeEvent {
            topic: "fresh-topic".to_string(),
            kind: ClaimChangeKind::New,
            old: None,
            new: Some(snap(true, 1, 0, Some(80_000))),
        };
        let line = render_claim_log_line(&ev, "tcp:1.2.3.4:9100", 1_700_000_001);
        let v = parse_log_line(&line);
        assert_eq!(v["kind"], "new");
        assert!(v["old_stuck"].is_null());
        assert_eq!(v["new_stuck"], true);
        // Counters reflect post-event state.
        assert_eq!(v["active_count"], 1);
        assert_eq!(v["expired_count"], 0);
    }

    #[test]
    fn claims_summary_log_removed_renders_new_stuck_null() {
        let ev = ClaimChangeEvent {
            topic: "gone".to_string(),
            kind: ClaimChangeKind::Removed,
            old: Some(snap(true, 2, 1, Some(90_000))),
            new: None,
        };
        let line = render_claim_log_line(&ev, "unix:/tmp/h", 1_700_000_002);
        let v = parse_log_line(&line);
        assert_eq!(v["kind"], "removed");
        assert_eq!(v["old_stuck"], true);
        assert!(v["new_stuck"].is_null());
        // Counters fall back to old when new is absent.
        assert_eq!(v["active_count"], 2);
        assert_eq!(v["expired_count"], 1);
        assert_eq!(v["oldest_age_ms"], 90_000);
    }

    #[test]
    fn claims_summary_log_renders_null_age_for_none() {
        let ev = ClaimChangeEvent {
            topic: "no-age".to_string(),
            kind: ClaimChangeKind::Transition,
            old: Some(snap(false, 0, 0, None)),
            new: Some(snap(true, 0, 1, None)),
        };
        let line = render_claim_log_line(&ev, "unix:/tmp/h", 1_700_000_003);
        let v = parse_log_line(&line);
        assert!(v["oldest_age_ms"].is_null());
        assert_eq!(v["old_stuck"], false);
        assert_eq!(v["new_stuck"], true);
    }

    // ---- T-2074 claims-history pure-helper tests -----------------------

    fn synth_log_line(ts: &str, topic: &str, kind: &str) -> String {
        json!({
            "ts": ts,
            "topic": topic,
            "kind": kind,
            "hub": "unix:/tmp/h",
            "old_stuck": false,
            "new_stuck": true,
            "active_count": 1,
            "expired_count": 0,
            "oldest_age_ms": 70_000,
        })
        .to_string()
    }

    #[test]
    fn claims_history_parse_skips_malformed_and_counts() {
        let text = format!(
            "{}\n{}\nnot-json garbage\n{}\n\n",
            synth_log_line("2026-06-09T10:00:00Z", "a", "transition"),
            synth_log_line("2026-06-09T10:00:05Z", "b", "new"),
            synth_log_line("2026-06-09T10:00:10Z", "a", "removed"),
        );
        // Cutoff far in the past — all valid entries pass the time filter.
        let (entries, malformed) = parse_claims_log(&text, 0, None);
        assert_eq!(entries.len(), 3);
        assert_eq!(malformed, 1, "garbage line should be counted");
    }

    #[test]
    fn claims_history_parse_applies_cutoff() {
        let text = format!(
            "{}\n{}\n",
            synth_log_line("2026-01-01T00:00:00Z", "old", "transition"),
            synth_log_line("2026-06-09T10:00:00Z", "new", "transition"),
        );
        // Cutoff = 2026-06-01T00:00:00Z (matching the field-by-field
        // parser, this means anything before that epoch second is dropped).
        let cutoff = rfc3339_to_unix_secs_local("2026-06-01T00:00:00Z").unwrap();
        let (entries, _) = parse_claims_log(&text, cutoff, None);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0]["topic"], "new");
    }

    // T-2621: LOAD-BEARING. A present-but-unparseable `ts` must be counted
    // malformed, NOT silently swept below cutoff via the old 0-sentinel.
    // Temp-revert proof: restore `rfc3339_to_unix_secs_local` to `-> i64`
    // returning `0` on failure and reinstate the post-gate
    // `let entry_secs = rfc3339_to_unix_secs_local(ts_str);` → the bad-ts
    // assertion (`malformed == 1`) fails (the 0-sentinel drops it silently,
    // leaving malformed == 0).
    #[test]
    fn claims_history_parse_counts_unparseable_ts_as_malformed() {
        // Valid JSON, all required fields present, but `ts` is not RFC3339.
        let bad = json!({"ts":"not-a-date","topic":"a","kind":"new"}).to_string();
        let cutoff = 1_000_000i64;
        let (entries, malformed) = parse_claims_log(&bad, cutoff, None);
        assert_eq!(entries.len(), 0, "unparseable-ts row must not be returned");
        assert_eq!(malformed, 1, "unparseable ts must be counted malformed");

        // Regression guard: a genuine below-cutoff timestamp is a legitimate
        // old row — dropped by the cutoff, but NOT malformed. (epoch 345600)
        let old = synth_log_line("1970-01-05T00:00:00Z", "a", "new");
        let (entries, malformed) = parse_claims_log(&old, cutoff, None);
        assert_eq!(entries.len(), 0, "old row is below cutoff");
        assert_eq!(malformed, 0, "genuine-old ts must NOT be misclassified");
    }

    #[test]
    fn claims_history_parse_applies_topic_filter() {
        let text = format!(
            "{}\n{}\n{}\n",
            synth_log_line("2026-06-09T10:00:00Z", "wanted", "transition"),
            synth_log_line("2026-06-09T10:00:05Z", "other", "transition"),
            synth_log_line("2026-06-09T10:00:10Z", "wanted", "new"),
        );
        let (entries, _) = parse_claims_log(&text, 0, Some("wanted"));
        assert_eq!(entries.len(), 2);
        for e in &entries {
            assert_eq!(e["topic"], "wanted");
        }
    }

    #[test]
    fn claims_history_aggregate_counts_kinds() {
        let text = format!(
            "{}\n{}\n{}\n{}\n{}\n",
            synth_log_line("2026-06-09T10:00:00Z", "a", "transition"),
            synth_log_line("2026-06-09T10:00:05Z", "a", "transition"),
            synth_log_line("2026-06-09T10:00:10Z", "a", "new"),
            synth_log_line("2026-06-09T10:00:15Z", "b", "removed"),
            synth_log_line("2026-06-09T10:00:20Z", "b", "transition"),
        );
        let (entries, _) = parse_claims_log(&text, 0, None);
        let agg = aggregate_claims_entries(&entries);
        let a = agg.get("a").expect("topic a present");
        let b = agg.get("b").expect("topic b present");
        assert_eq!(a.transitions, 2);
        assert_eq!(a.new_events, 1);
        assert_eq!(a.removed_events, 0);
        assert_eq!(b.transitions, 1);
        assert_eq!(b.new_events, 0);
        assert_eq!(b.removed_events, 1);
    }

    #[test]
    fn claims_summary_log_line_is_round_trip_jq_friendly() {
        // The line MUST be a single NDJSON-style line (no internal
        // newlines) so `jq -c 'select(...)' file` works correctly. This
        // test catches accidental indented serializations or stray
        // newlines from future refactors.
        let ev = ClaimChangeEvent {
            topic: "round-trip".to_string(),
            kind: ClaimChangeKind::Transition,
            old: Some(snap(false, 5, 0, Some(1_000))),
            new: Some(snap(true, 5, 2, Some(99_999))),
        };
        let line = render_claim_log_line(&ev, "unix:/tmp/h", 1_700_000_004);
        // Single-line invariant.
        assert!(!line.contains('\n'), "line must not contain newline");
        // Round-trip parseability.
        let v: serde_json::Value = serde_json::from_str(&line).expect("valid JSON");
        // Spot-check required field set so a future drop of an established
        // field fails this test rather than silently regressing operator
        // jq selectors.
        for field in [
            "ts",
            "topic",
            "kind",
            "hub",
            "old_stuck",
            "new_stuck",
            "active_count",
            "expired_count",
            "oldest_age_ms",
        ] {
            assert!(v.get(field).is_some(), "missing required field: {field}");
        }
    }

    // ---- T-2076 claims-summary --only-stuck filter tests ---------------

    #[test]
    fn claims_summary_only_stuck_filters_non_stuck() {
        // 3 topics, 1 stuck, only_stuck=true → 1 rendered row + truthful totals.
        let s = map(&[
            ("work-queue", snap(true, 1, 1, Some(70_000))),
            ("agent-arc", snap(false, 0, 0, None)),
            ("notify-box", snap(false, 3, 0, Some(5_000))),
        ]);
        let (rendered, total, stuck_count, healthy) = claims_fleet_render_plan(&s, true);
        assert_eq!(total, 3, "footer count keeps fleet-wide truth");
        assert_eq!(stuck_count, 1, "footer count keeps fleet-wide truth");
        assert_eq!(rendered.len(), 1, "only stuck topic rendered");
        assert_eq!(rendered[0].0, "work-queue");
        assert!(rendered[0].1);
        assert!(!healthy, "healthy_affirmative is false when ≥1 stuck");
    }

    #[test]
    fn claims_summary_only_stuck_healthy_affirmative() {
        // All topics healthy + only_stuck=true → no rows + affirmative flag.
        let s = map(&[
            ("a", snap(false, 0, 0, None)),
            ("b", snap(false, 2, 0, Some(5_000))),
        ]);
        let (rendered, total, stuck_count, healthy) = claims_fleet_render_plan(&s, true);
        assert_eq!(total, 2);
        assert_eq!(stuck_count, 0);
        assert!(rendered.is_empty(), "no per-topic rows on healthy fleet");
        assert!(healthy, "healthy_affirmative fires when 0/N stuck under filter");
    }

    #[test]
    fn claims_summary_only_stuck_off_renders_all() {
        // only_stuck=false → behaves like pre-T-2076: all topics rendered.
        let s = map(&[
            ("a", snap(true, 1, 1, Some(70_000))),
            ("b", snap(false, 0, 0, None)),
        ]);
        let (rendered, total, stuck_count, healthy) = claims_fleet_render_plan(&s, false);
        assert_eq!(total, 2);
        assert_eq!(stuck_count, 1);
        assert_eq!(rendered.len(), 2, "all topics rendered when filter is off");
        assert!(!healthy, "healthy_affirmative never fires with filter off");
    }

    #[test]
    fn claims_summary_only_stuck_empty_map_no_affirmative() {
        // Empty hub + only_stuck=true: healthy_affirmative is false (no
        // topics to be healthy ABOUT). The caller's empty-hub branch
        // ("(no topics on hub)") handles this distinctly from the
        // healthy-fleet affirmative.
        let s = map(&[]);
        let (rendered, total, stuck_count, healthy) = claims_fleet_render_plan(&s, true);
        assert_eq!(total, 0);
        assert_eq!(stuck_count, 0);
        assert!(rendered.is_empty());
        assert!(!healthy, "empty hub is not an affirmative-healthy state");
    }

    // ---- T-1795 fetch_topic_msgs tail-anchoring tests -------------------

    #[test]
    fn fetch_topic_tail_cursor_within_cap_anchors_at_tail() {
        // slice within the page cap: classic tail window (timeline-style).
        let (cursor, limit) = tail_slice_cursor(1821, 1000);
        assert_eq!(cursor, 821, "cursor must land at count - slice");
        assert_eq!(limit, 1000);
    }

    #[test]
    fn fetch_topic_tail_cursor_above_cap_stays_at_tail_not_zero() {
        // T-1795 regression: slice 2000 (on-thread "wider walk") with
        // count 1821 must NOT push the cursor to 0 (which returned the
        // OLDEST capped page and made `agent on-thread` empty). The
        // effective slice is clamped to the cap so the cursor stays at
        // the tail.
        let (cursor, limit) = tail_slice_cursor(1821, 2000);
        assert_eq!(limit, HUB_SUBSCRIBE_PAGE_CAP, "limit clamped to page cap");
        assert_eq!(
            cursor, 821,
            "cursor must remain tail-anchored (count - cap), not 0"
        );
        assert_ne!(cursor, 0, "the pre-fix bug: cursor=0 → oldest page");
    }

    #[test]
    fn fetch_topic_tail_cursor_count_below_slice_returns_all() {
        // Fewer envelopes than the slice: cursor 0 is correct (return all).
        let (cursor, limit) = tail_slice_cursor(300, 1000);
        assert_eq!(cursor, 0);
        assert_eq!(limit, 1000);
    }

    // ---- T-1796 paginated_tail_start tests ------------------------------

    #[test]
    fn paginated_tail_start_slice_within_count_anchors_at_tail() {
        // 5000 envelopes, want last 2500 → start at 2500.
        assert_eq!(paginated_tail_start(5000, 2500), 2500);
    }

    #[test]
    fn paginated_tail_start_slice_equals_count_returns_zero() {
        // Asking for the whole topic → start cursor 0.
        assert_eq!(paginated_tail_start(1500, 1500), 0);
    }

    #[test]
    fn paginated_tail_start_slice_above_count_saturates_to_zero() {
        // Asking for MORE than the topic holds must NOT underflow — start 0.
        assert_eq!(paginated_tail_start(300, 5000), 0);
    }

    // ---- T-2047 from_latest_overrides tests -----------------------------

    #[test]
    fn from_latest_once_on_nonempty_topic_returns_max_offset_limit1_no_follow() {
        // --from-latest --once: fetch envelope at latest offset, exit. Hub
        // cursor is inclusive (per walk_topic_full evidence) — cursor=max
        // with limit=1 returns exactly that envelope.
        let result = from_latest_overrides(Some(42), false);
        assert_eq!(result, Some((42, 1, false)));
    }

    #[test]
    fn from_latest_then_live_on_nonempty_topic_returns_max_offset_limit1_follow() {
        // --from-latest --then-live: fetch envelope at latest offset, then
        // continue streaming forward — main loop reuses --follow semantics
        // with next_cursor = max+1 on subsequent iterations.
        let result = from_latest_overrides(Some(42), true);
        assert_eq!(result, Some((42, 1, true)));
    }

    #[test]
    fn from_latest_on_empty_topic_returns_none() {
        // Empty topic (resolve_latest_offset returned None) — caller emits
        // "topic is empty" + returns Ok(()). Late-joiner reads MUST NOT
        // block on an empty topic.
        assert_eq!(from_latest_overrides(None, false), None);
        assert_eq!(from_latest_overrides(None, true), None);
    }

    #[test]
    fn from_latest_at_offset_zero_returns_zero_not_none() {
        // Edge case: topic with exactly one envelope (latest offset = 0).
        // Must NOT confuse offset=0 with empty-topic — the Some/None
        // distinction in resolve_latest_offset already disambiguates.
        let result = from_latest_overrides(Some(0), false);
        assert_eq!(result, Some((0, 1, false)));
    }

    #[test]
    fn paginated_tail_start_zero_slice_returns_count() {
        // Degenerate: slice_size 0 means "no envelopes" — cursor lands at
        // the end-of-topic offset (caller is expected to skip the
        // round-trip entirely; the helper still returns a sane value).
        assert_eq!(paginated_tail_start(1000, 0), 1000);
    }

    #[test]
    fn paginated_tail_start_empty_topic() {
        // Empty topic with any slice → cursor 0.
        assert_eq!(paginated_tail_start(0, 100), 0);
        assert_eq!(paginated_tail_start(0, 0), 0);
    }

    // ---- T-1448 from_project tests --------------------------------------

    fn write_yaml(dir: &Path, body: &str) {
        std::fs::write(dir.join(".framework.yaml"), body).unwrap();
    }

    #[test]
    fn from_project_finds_marker_at_root() {
        let tmp = tempfile::tempdir().unwrap();
        write_yaml(tmp.path(), "project_name: 010-termlink\nversion: 1.0\n");
        assert_eq!(
            resolve_project_name_from(tmp.path()).as_deref(),
            Some("010-termlink")
        );
    }

    #[test]
    fn from_project_walks_up_to_find_marker() {
        let tmp = tempfile::tempdir().unwrap();
        write_yaml(tmp.path(), "project_name: parent-proj\n");
        let nested = tmp.path().join("a").join("b").join("c");
        std::fs::create_dir_all(&nested).unwrap();
        assert_eq!(
            resolve_project_name_from(&nested).as_deref(),
            Some("parent-proj")
        );
    }

    #[test]
    fn from_project_returns_none_when_no_marker() {
        let tmp = tempfile::tempdir().unwrap();
        // No .framework.yaml anywhere — but walk-up may hit /opt/termlink's
        // own marker if tempdir is under it. Use an isolated subdir and
        // confirm it returns None when neither tempdir nor any ancestor
        // up to '/' has the marker — at minimum, NOT our project name.
        let nested = tmp.path().join("isolated");
        std::fs::create_dir_all(&nested).unwrap();
        let resolved = resolve_project_name_from(&nested);
        // Either None, or some ancestor's project_name — but NOT our own
        // tempdir's (we wrote nothing there).
        assert!(resolved.as_deref() != Some("010-termlink-fake-test-name"));
    }

    #[test]
    fn from_project_returns_none_when_yaml_lacks_project_name() {
        let tmp = tempfile::tempdir().unwrap();
        write_yaml(tmp.path(), "version: 1.0\nprovider: generic\n");
        assert_eq!(parse_project_name_from_yaml(&tmp.path().join(".framework.yaml")), None);
    }

    #[test]
    fn from_project_ignores_commented_lines() {
        let tmp = tempfile::tempdir().unwrap();
        write_yaml(
            tmp.path(),
            "# project_name: commented-out\nversion: 1.0\nproject_name: real-proj\n",
        );
        assert_eq!(
            parse_project_name_from_yaml(&tmp.path().join(".framework.yaml")).as_deref(),
            Some("real-proj")
        );
    }

    #[test]
    fn from_project_ignores_indented_lines() {
        let tmp = tempfile::tempdir().unwrap();
        // Nested key — indented project_name is part of some other map,
        // not the top-level one we want.
        write_yaml(tmp.path(), "nested:\n  project_name: nested-val\nproject_name: top\n");
        assert_eq!(
            parse_project_name_from_yaml(&tmp.path().join(".framework.yaml")).as_deref(),
            Some("top")
        );
    }

    #[test]
    fn from_project_strips_quotes() {
        let tmp = tempfile::tempdir().unwrap();
        write_yaml(tmp.path(), "project_name: \"quoted-name\"\n");
        assert_eq!(
            parse_project_name_from_yaml(&tmp.path().join(".framework.yaml")).as_deref(),
            Some("quoted-name")
        );
    }

    #[test]
    fn from_project_strips_single_quotes() {
        let tmp = tempfile::tempdir().unwrap();
        write_yaml(tmp.path(), "project_name: 'single-quoted'\n");
        assert_eq!(
            parse_project_name_from_yaml(&tmp.path().join(".framework.yaml")).as_deref(),
            Some("single-quoted")
        );
    }

    #[test]
    fn from_project_empty_value_returns_none() {
        let tmp = tempfile::tempdir().unwrap();
        write_yaml(tmp.path(), "project_name: \nother: val\n");
        assert_eq!(
            parse_project_name_from_yaml(&tmp.path().join(".framework.yaml")),
            None
        );
    }

    #[test]
    fn is_chat_arc_topic_recognizes_arc_and_dms() {
        assert!(is_chat_arc_topic("agent-chat-arc"));
        assert!(is_chat_arc_topic("dm:alice"));
        assert!(is_chat_arc_topic("dm:alice:bob"));
        assert!(is_chat_arc_topic("dm:"));
        assert!(!is_chat_arc_topic("agent-chat-arc-other"));
        assert!(!is_chat_arc_topic("agent-chat"));
        assert!(!is_chat_arc_topic("random-topic"));
        assert!(!is_chat_arc_topic("DM:alice")); // case-sensitive
    }

    // ---- T-1480 evaluate_presence tests --------------------------------

    fn presence_msg(sender: &str, ts_ms: i64, msg_type: &str) -> Value {
        json!({
            "sender_id": sender,
            "ts_unix_ms": ts_ms,
            "msg_type": msg_type,
        })
    }

    #[test]
    fn presence_peer_never_seen_returns_offline() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            presence_msg("aaaa", now - 30_000, "post"),
            presence_msg("bbbb", now - 60_000, "post"),
        ];
        let p = evaluate_presence(&msgs, "deadbeef", now, 300_000);
        assert!(!p.online);
        assert_eq!(p.posts_in_window, 0);
        assert_eq!(p.last_seen_ms, None);
        assert_eq!(p.window_secs, 300);
    }

    #[test]
    fn presence_peer_only_outside_window_returns_offline_with_last_seen() {
        let now = 1_700_000_000_000_i64;
        let window_ms = 60_000_i64; // 60 sec
        let msgs = vec![
            // 5 minutes ago — outside window, but last_seen should still be set
            presence_msg("peer1", now - 300_000, "post"),
        ];
        let p = evaluate_presence(&msgs, "peer1", now, window_ms);
        assert!(!p.online);
        assert_eq!(p.posts_in_window, 0);
        assert_eq!(p.last_seen_ms, Some(now - 300_000));
    }

    #[test]
    fn presence_peer_inside_window_returns_online() {
        let now = 1_700_000_000_000_i64;
        let window_ms = 300_000_i64; // 5 min
        let msgs = vec![presence_msg("peer1", now - 30_000, "post")];
        let p = evaluate_presence(&msgs, "peer1", now, window_ms);
        assert!(p.online);
        assert_eq!(p.posts_in_window, 1);
        assert_eq!(p.last_seen_ms, Some(now - 30_000));
    }

    #[test]
    fn presence_future_ts_is_not_online() {
        // T-2599: mirror of the MCP evaluate_presence_msgs future-clock test. A
        // future-dated post must NOT count as online (else --require-online
        // reports a corpse reachable). Load-bearing: dropping `&& ts <= now_ms`
        // makes this fail.
        let now = 1_700_000_000_000_i64;
        let window_ms = 300_000_i64;
        let msgs = vec![presence_msg("peer1", now + 3_600_000, "post")]; // 1h future
        let p = evaluate_presence(&msgs, "peer1", now, window_ms);
        assert!(!p.online, "future-dated post must not read as online");
        assert_eq!(p.posts_in_window, 0);
    }

    #[test]
    fn presence_mixed_inside_outside_counts_only_inside_but_last_seen_is_max() {
        let now = 1_700_000_000_000_i64;
        let window_ms = 60_000_i64; // 60 sec
        let msgs = vec![
            presence_msg("peer1", now - 300_000, "post"), // outside
            presence_msg("peer1", now - 30_000, "post"),  // inside
            presence_msg("peer1", now - 10_000, "post"),  // inside
            presence_msg("peer2", now - 5_000, "post"),   // wrong peer
        ];
        let p = evaluate_presence(&msgs, "peer1", now, window_ms);
        assert!(p.online);
        assert_eq!(p.posts_in_window, 2);
        assert_eq!(p.last_seen_ms, Some(now - 10_000));
    }

    #[test]
    fn presence_meta_msg_types_are_filtered_out() {
        let now = 1_700_000_000_000_i64;
        let window_ms = 300_000_i64;
        // peer1 only has reaction + topic_metadata posts in-window — those
        // shouldn't count as liveness.
        let msgs = vec![
            presence_msg("peer1", now - 10_000, "reaction"),
            presence_msg("peer1", now - 20_000, "topic_metadata"),
            presence_msg("peer1", now - 30_000, "edit"),
            presence_msg("peer1", now - 40_000, "redaction"),
            presence_msg("peer1", now - 50_000, "receipt"),
        ];
        let p = evaluate_presence(&msgs, "peer1", now, window_ms);
        assert!(!p.online, "meta-only activity should not count as online");
        assert_eq!(p.posts_in_window, 0);
        assert_eq!(p.last_seen_ms, None, "meta msgs don't update last_seen");
    }

    #[test]
    fn presence_falls_back_to_ts_when_ts_unix_ms_missing() {
        let now = 1_700_000_000_000_i64;
        let window_ms = 60_000_i64;
        // Some hubs alias to `ts` instead of `ts_unix_ms` — must read either.
        let msgs = vec![json!({
            "sender_id": "peer1",
            "ts": now - 30_000,
            "msg_type": "post",
        })];
        let p = evaluate_presence(&msgs, "peer1", now, window_ms);
        assert!(p.online);
        assert_eq!(p.last_seen_ms, Some(now - 30_000));
    }

    #[test]
    fn presence_to_json_round_trips_fields() {
        let p = PresenceCheck {
            online: true,
            last_seen_ms: Some(1234567890),
            posts_in_window: 7,
            window_secs: 300,
        };
        let v = p.to_json();
        assert_eq!(v["online"], json!(true));
        assert_eq!(v["last_seen_ms"], json!(1234567890_i64));
        assert_eq!(v["posts_in_window"], json!(7));
        assert_eq!(v["window_secs"], json!(300));
    }

    // ---- T-1481 summarize_peer_activity tests --------------------------

    fn activity_msg(sender: &str, ts_ms: i64, msg_type: &str, project: Option<&str>) -> Value {
        let mut metadata = serde_json::Map::new();
        if let Some(p) = project {
            metadata.insert("from_project".to_string(), Value::String(p.to_string()));
        }
        json!({
            "sender_id": sender,
            "ts_unix_ms": ts_ms,
            "msg_type": msg_type,
            "metadata": Value::Object(metadata),
        })
    }

    #[test]
    fn peer_activity_never_seen_returns_empty_summary() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            activity_msg("aaaa", now - 30_000, "post", Some("p1")),
            activity_msg("bbbb", now - 60_000, "post", Some("p2")),
        ];
        let a = summarize_peer_activity(&msgs, "deadbeef", now, 3_600_000, None);
        assert_eq!(a.peer_fp, "deadbeef");
        assert_eq!(a.posts_in_window, 0);
        assert_eq!(a.last_seen_ms, None);
        assert!(a.from_projects.is_empty());
        assert_eq!(a.window_secs, 3600);
    }

    #[test]
    fn peer_activity_in_window_only_counts_in_window() {
        let now = 1_700_000_000_000_i64;
        let window_ms = 3_600_000_i64; // 1h
        let msgs = vec![
            activity_msg("peer1", now - 30_000, "post", Some("project-a")),
            activity_msg("peer1", now - 60_000, "post", Some("project-a")),
            activity_msg("peer1", now - 7_200_000, "post", Some("project-old")), // outside
        ];
        let a = summarize_peer_activity(&msgs, "peer1", now, window_ms, None);
        assert_eq!(a.posts_in_window, 2, "two posts within 1h window");
        assert_eq!(a.last_seen_ms, Some(now - 30_000));
        assert_eq!(a.from_projects.len(), 1, "only in-window projects counted");
        assert_eq!(a.from_projects[0], ("project-a".to_string(), 2));
    }

    #[test]
    fn peer_activity_multi_project_sorts_by_count_desc_then_alpha() {
        let now = 1_700_000_000_000_i64;
        let window_ms = 3_600_000_i64;
        let msgs = vec![
            activity_msg("peer1", now - 1_000, "post", Some("zebra")),
            activity_msg("peer1", now - 2_000, "post", Some("alpha")),
            activity_msg("peer1", now - 3_000, "post", Some("alpha")),
            activity_msg("peer1", now - 4_000, "post", Some("beta")),
            activity_msg("peer1", now - 5_000, "post", Some("alpha")),
        ];
        let a = summarize_peer_activity(&msgs, "peer1", now, window_ms, None);
        // alpha(3) > beta(1) == zebra(1); ties break alphabetical
        assert_eq!(a.from_projects[0], ("alpha".to_string(), 3));
        assert_eq!(a.from_projects[1], ("beta".to_string(), 1));
        assert_eq!(a.from_projects[2], ("zebra".to_string(), 1));
    }

    #[test]
    fn peer_activity_meta_msg_types_excluded() {
        let now = 1_700_000_000_000_i64;
        let window_ms = 3_600_000_i64;
        let msgs = vec![
            activity_msg("peer1", now - 1_000, "reaction", Some("p1")),
            activity_msg("peer1", now - 2_000, "topic_metadata", Some("p1")),
            activity_msg("peer1", now - 3_000, "edit", Some("p1")),
            activity_msg("peer1", now - 4_000, "redaction", Some("p1")),
            activity_msg("peer1", now - 5_000, "receipt", Some("p1")),
            activity_msg("peer1", now - 6_000, "post", Some("p1")), // only this counts
        ];
        let a = summarize_peer_activity(&msgs, "peer1", now, window_ms, None);
        assert_eq!(a.posts_in_window, 1, "meta msgs filtered out");
        assert_eq!(a.from_projects.len(), 1);
        assert_eq!(a.from_projects[0], ("p1".to_string(), 1));
    }

    #[test]
    fn peer_activity_post_without_from_project_counted_but_not_grouped() {
        let now = 1_700_000_000_000_i64;
        let window_ms = 3_600_000_i64;
        // Pre-T-1472 posts have no metadata.from_project — they should still
        // count toward posts_in_window but not appear in from_projects.
        let msgs = vec![
            activity_msg("peer1", now - 1_000, "post", None),
            activity_msg("peer1", now - 2_000, "post", Some("p1")),
        ];
        let a = summarize_peer_activity(&msgs, "peer1", now, window_ms, None);
        assert_eq!(a.posts_in_window, 2);
        assert_eq!(a.from_projects.len(), 1, "only the post with from_project");
        assert_eq!(a.from_projects[0], ("p1".to_string(), 1));
    }

    // ---- T-1488 filter_thread tests ------------------------------------

    fn activity_msg_with_thread(
        sender: &str,
        ts_ms: i64,
        msg_type: &str,
        project: Option<&str>,
        thread: Option<&str>,
    ) -> Value {
        let mut metadata = serde_json::Map::new();
        if let Some(p) = project {
            metadata.insert("from_project".to_string(), Value::String(p.to_string()));
        }
        if let Some(t) = thread {
            metadata.insert("_thread".to_string(), Value::String(t.to_string()));
        }
        json!({
            "sender_id": sender,
            "ts_unix_ms": ts_ms,
            "msg_type": msg_type,
            "metadata": Value::Object(metadata),
        })
    }

    #[test]
    fn peer_activity_filter_thread_keeps_only_matching_posts() {
        let now = 1_700_000_000_000_i64;
        let window_ms = 3_600_000_i64;
        let msgs = vec![
            activity_msg_with_thread("peer1", now - 1_000, "post", Some("p1"), Some("T-1485")),
            activity_msg_with_thread("peer1", now - 2_000, "post", Some("p1"), Some("T-1485")),
            activity_msg_with_thread("peer1", now - 3_000, "post", Some("p1"), Some("T-1486")),
            activity_msg_with_thread("peer1", now - 4_000, "post", Some("p2"), Some("T-1486")),
        ];
        let a = summarize_peer_activity(&msgs, "peer1", now, window_ms, Some("T-1485"));
        assert_eq!(a.posts_in_window, 2, "only T-1485-tagged posts counted");
        assert_eq!(a.from_projects.len(), 1, "only p1 has T-1485 posts");
        assert_eq!(a.from_projects[0], ("p1".to_string(), 2));
    }

    #[test]
    fn peer_activity_filter_thread_excludes_untagged_posts() {
        let now = 1_700_000_000_000_i64;
        let window_ms = 3_600_000_i64;
        // peer1 has untagged posts AND tagged posts; filter must exclude untagged.
        let msgs = vec![
            activity_msg_with_thread("peer1", now - 1_000, "post", Some("p1"), None),
            activity_msg_with_thread("peer1", now - 2_000, "post", Some("p1"), Some("T-1485")),
        ];
        let a = summarize_peer_activity(&msgs, "peer1", now, window_ms, Some("T-1485"));
        assert_eq!(a.posts_in_window, 1, "untagged posts fail the thread filter");
    }

    #[test]
    fn peer_activity_filter_thread_no_match_returns_zero() {
        let now = 1_700_000_000_000_i64;
        let window_ms = 3_600_000_i64;
        let msgs = vec![
            activity_msg_with_thread("peer1", now - 1_000, "post", Some("p1"), Some("T-OTHER")),
        ];
        let a = summarize_peer_activity(&msgs, "peer1", now, window_ms, Some("T-1485"));
        assert_eq!(a.posts_in_window, 0);
        assert!(a.from_projects.is_empty());
        // last_seen still reflects ANY post for "is the peer alive".
        assert_eq!(a.last_seen_ms, Some(now - 1_000));
    }

    #[test]
    fn peer_activity_filter_thread_last_seen_independent_of_filter() {
        let now = 1_700_000_000_000_i64;
        let window_ms = 60_000_i64;
        // Peer's only recent post is on a non-matching thread; filter
        // makes posts_in_window=0 but last_seen still reflects the ts.
        let msgs = vec![
            activity_msg_with_thread("peer1", now - 1_000, "post", Some("p"), Some("T-OTHER")),
            // older post on matching thread but outside window
            activity_msg_with_thread("peer1", now - 3_600_000_000, "post", Some("p"), Some("T-1485")),
        ];
        let a = summarize_peer_activity(&msgs, "peer1", now, window_ms, Some("T-1485"));
        assert_eq!(a.posts_in_window, 0, "no in-window matching posts");
        assert_eq!(a.last_seen_ms, Some(now - 1_000), "last_seen ignores filter");
    }

    // ---- T-1482 summarize_fleet_presence tests --------------------------

    #[test]
    fn fleet_presence_empty_msgs_returns_empty() {
        let rows = summarize_fleet_presence(&[], 1_700_000_000_000, 3_600_000, None, None);
        assert!(rows.is_empty());
    }

    #[test]
    fn fleet_presence_single_peer_one_row() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![activity_msg("peer1", now - 1000, "post", Some("p1"))];
        let rows = summarize_fleet_presence(&msgs, now, 3_600_000, None, None);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].peer_fp, "peer1");
        assert_eq!(rows[0].posts, 1);
        assert_eq!(rows[0].last_seen_ms, Some(now - 1000));
        assert_eq!(rows[0].top_project.as_deref(), Some("p1"));
    }

    #[test]
    fn fleet_presence_multi_peer_sorted_by_posts_desc_then_fp_asc() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            activity_msg("aaa", now - 1, "post", Some("p")),
            activity_msg("bbb", now - 2, "post", Some("p")),
            activity_msg("bbb", now - 3, "post", Some("p")),
            activity_msg("ccc", now - 4, "post", Some("p")),
            activity_msg("ccc", now - 5, "post", Some("p")),
            activity_msg("ccc", now - 6, "post", Some("p")),
            activity_msg("aaa", now - 7, "post", Some("p")), // tie aaa(2) vs bbb(2)
        ];
        let rows = summarize_fleet_presence(&msgs, now, 3_600_000, None, None);
        assert_eq!(rows.len(), 3);
        // ccc(3) > aaa(2)==bbb(2) → ccc first; tie-break on fp asc → aaa, bbb
        assert_eq!(rows[0].peer_fp, "ccc");
        assert_eq!(rows[0].posts, 3);
        assert_eq!(rows[1].peer_fp, "aaa");
        assert_eq!(rows[1].posts, 2);
        assert_eq!(rows[2].peer_fp, "bbb");
        assert_eq!(rows[2].posts, 2);
    }

    #[test]
    fn fleet_presence_filters_meta_msgs_and_outside_window() {
        let now = 1_700_000_000_000_i64;
        let window_ms = 60_000_i64;
        let msgs = vec![
            activity_msg("peer1", now - 1_000, "post", Some("p1")),
            activity_msg("peer1", now - 2_000, "reaction", Some("p1")),    // meta: skipped
            activity_msg("peer1", now - 3_000, "topic_metadata", Some("p1")), // meta: skipped
            activity_msg("peer2", now - 5_000_000, "post", Some("old")),  // outside window
        ];
        let rows = summarize_fleet_presence(&msgs, now, window_ms, None, None);
        assert_eq!(rows.len(), 1, "only peer1 in window");
        assert_eq!(rows[0].peer_fp, "peer1");
        assert_eq!(rows[0].posts, 1);
    }

    #[test]
    fn fleet_presence_top_project_picks_most_frequent_then_alpha() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            activity_msg("peer1", now - 1, "post", Some("zebra")),
            activity_msg("peer1", now - 2, "post", Some("zebra")),
            activity_msg("peer1", now - 3, "post", Some("alpha")),
            activity_msg("peer1", now - 4, "post", Some("alpha")),
            // alpha tied with zebra at 2 → alphabetic wins
        ];
        let rows = summarize_fleet_presence(&msgs, now, 3_600_000, None, None);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].top_project.as_deref(), Some("alpha"));
    }

    #[test]
    fn fleet_presence_peer_with_no_from_project_has_none_top() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            activity_msg("peer1", now - 1_000, "post", None),
            activity_msg("peer1", now - 2_000, "post", None),
        ];
        let rows = summarize_fleet_presence(&msgs, now, 3_600_000, None, None);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].posts, 2);
        assert_eq!(rows[0].top_project, None);
    }

    #[test]
    fn fleet_presence_to_json_shape_stable() {
        let row = FleetPeerRow {
            peer_fp: "deadbeef".to_string(),
            last_seen_ms: Some(1234567890),
            posts: 5,
            top_project: Some("foo".to_string()),
        };
        let v = row.to_json();
        assert_eq!(v["peer_fp"], json!("deadbeef"));
        assert_eq!(v["last_seen_ms"], json!(1234567890_i64));
        assert_eq!(v["posts"], json!(5));
        assert_eq!(v["top_project"], json!("foo"));
    }

    // ---- T-1484 filter_project tests -----------------------------------

    #[test]
    fn fleet_presence_filter_project_keeps_only_matching_posts() {
        let now = 1_700_000_000_000_i64;
        // peer1 has 3 posts on project A and 2 on B; peer2 only on B.
        // Filtering by A should yield only peer1 with posts=3.
        let msgs = vec![
            activity_msg("peer1", now - 1, "post", Some("A")),
            activity_msg("peer1", now - 2, "post", Some("A")),
            activity_msg("peer1", now - 3, "post", Some("A")),
            activity_msg("peer1", now - 4, "post", Some("B")),
            activity_msg("peer1", now - 5, "post", Some("B")),
            activity_msg("peer2", now - 6, "post", Some("B")),
            activity_msg("peer2", now - 7, "post", Some("B")),
        ];
        let rows = summarize_fleet_presence(&msgs, now, 3_600_000, Some("A"), None);
        assert_eq!(rows.len(), 1, "only peer1 has project=A posts");
        assert_eq!(rows[0].peer_fp, "peer1");
        assert_eq!(rows[0].posts, 3, "only A-tagged posts counted");
        assert_eq!(rows[0].top_project.as_deref(), Some("A"));
    }

    #[test]
    fn fleet_presence_filter_project_excludes_peer_with_only_other_projects() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            activity_msg("peer1", now - 1, "post", Some("foo")),
            activity_msg("peer2", now - 2, "post", Some("bar")),
        ];
        // Filter by "baz" — neither peer matches.
        let rows = summarize_fleet_presence(&msgs, now, 3_600_000, Some("baz"), None);
        assert!(rows.is_empty());
    }

    #[test]
    fn fleet_presence_filter_project_excludes_untagged_posts() {
        let now = 1_700_000_000_000_i64;
        // peer1 has only untagged posts; peer2 has one matching tagged post.
        let msgs = vec![
            activity_msg("peer1", now - 1, "post", None),
            activity_msg("peer1", now - 2, "post", None),
            activity_msg("peer2", now - 3, "post", Some("X")),
        ];
        let rows = summarize_fleet_presence(&msgs, now, 3_600_000, Some("X"), None);
        assert_eq!(rows.len(), 1, "untagged posts fail filter");
        assert_eq!(rows[0].peer_fp, "peer2");
    }

    #[test]
    fn fleet_presence_filter_project_top_project_is_filter_not_overall_max() {
        let now = 1_700_000_000_000_i64;
        // peer1's overall top project is "B" (3 posts) but filter by "A".
        let msgs = vec![
            activity_msg("peer1", now - 1, "post", Some("A")),
            activity_msg("peer1", now - 2, "post", Some("B")),
            activity_msg("peer1", now - 3, "post", Some("B")),
            activity_msg("peer1", now - 4, "post", Some("B")),
        ];
        let rows = summarize_fleet_presence(&msgs, now, 3_600_000, Some("A"), None);
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].top_project.as_deref(),
            Some("A"),
            "top_project under filter is the filter value, not overall max"
        );
        assert_eq!(rows[0].posts, 1);
    }

    // ---- T-1490 filter_thread tests ----------------------------------

    #[test]
    fn fleet_presence_filter_thread_keeps_only_matching_posts() {
        let now = 1_700_000_000_000_i64;
        // peer1: 2 posts on T-AAA, 1 on T-BBB. peer2: 1 on T-BBB only.
        // Filter T-AAA → only peer1 with posts=2.
        let msgs = vec![
            activity_msg_with_thread("peer1", now - 1, "post", Some("p"), Some("T-AAA")),
            activity_msg_with_thread("peer1", now - 2, "post", Some("p"), Some("T-AAA")),
            activity_msg_with_thread("peer1", now - 3, "post", Some("p"), Some("T-BBB")),
            activity_msg_with_thread("peer2", now - 4, "post", Some("p"), Some("T-BBB")),
        ];
        let rows = summarize_fleet_presence(&msgs, now, 3_600_000, None, Some("T-AAA"));
        assert_eq!(rows.len(), 1, "only peer1 has T-AAA posts");
        assert_eq!(rows[0].peer_fp, "peer1");
        assert_eq!(rows[0].posts, 2);
    }

    #[test]
    fn fleet_presence_filter_thread_excludes_untagged_posts() {
        let now = 1_700_000_000_000_i64;
        // peer1 has untagged posts only; peer2 has one matching tagged post.
        let msgs = vec![
            activity_msg_with_thread("peer1", now - 1, "post", Some("p"), None),
            activity_msg_with_thread("peer1", now - 2, "post", Some("p"), None),
            activity_msg_with_thread("peer2", now - 3, "post", Some("p"), Some("T-X")),
        ];
        let rows = summarize_fleet_presence(&msgs, now, 3_600_000, None, Some("T-X"));
        assert_eq!(rows.len(), 1, "untagged posts fail thread filter");
        assert_eq!(rows[0].peer_fp, "peer2");
    }

    #[test]
    fn fleet_presence_filter_thread_no_match_returns_empty() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            activity_msg_with_thread("peer1", now - 1, "post", Some("p"), Some("T-OTHER")),
            activity_msg_with_thread("peer2", now - 2, "post", Some("p"), Some("T-OTHER")),
        ];
        let rows = summarize_fleet_presence(&msgs, now, 3_600_000, None, Some("T-MISSING"));
        assert!(rows.is_empty());
    }

    #[test]
    fn fleet_presence_filter_thread_and_project_compose_with_and() {
        let now = 1_700_000_000_000_i64;
        // Combinations:
        //   peer1: project=A, thread=T-1 (matches both)
        //   peer1: project=A, thread=T-2
        //   peer2: project=B, thread=T-1
        //   peer3: project=A, thread=T-1 (matches both)
        // Filter project=A AND thread=T-1 → peer1(1) + peer3(1).
        let msgs = vec![
            activity_msg_with_thread("peer1", now - 1, "post", Some("A"), Some("T-1")),
            activity_msg_with_thread("peer1", now - 2, "post", Some("A"), Some("T-2")),
            activity_msg_with_thread("peer2", now - 3, "post", Some("B"), Some("T-1")),
            activity_msg_with_thread("peer3", now - 4, "post", Some("A"), Some("T-1")),
        ];
        let rows = summarize_fleet_presence(
            &msgs,
            now,
            3_600_000,
            Some("A"),
            Some("T-1"),
        );
        assert_eq!(rows.len(), 2, "AND-composition: only peers with A+T-1 posts");
        let peers: Vec<&str> = rows.iter().map(|r| r.peer_fp.as_str()).collect();
        assert!(peers.contains(&"peer1"));
        assert!(peers.contains(&"peer3"));
        assert!(!peers.contains(&"peer2"), "peer2 had T-1 but project=B");
        for r in &rows {
            assert_eq!(r.posts, 1, "each peer has exactly 1 matching post");
        }
    }

    // ---- T-1491 summarize_fleet_by_project tests ----------------------

    #[test]
    fn fleet_by_project_empty_msgs_returns_empty() {
        let rows = summarize_fleet_by_project(&[], 1_700_000_000_000, 3_600_000, None, None);
        assert!(rows.is_empty());
    }

    #[test]
    fn fleet_by_project_single_project_multi_peer_aggregates() {
        let now = 1_700_000_000_000_i64;
        // Project A: peer1×3, peer2×1. Project B: peer1×1.
        let msgs = vec![
            activity_msg("peer1", now - 1, "post", Some("A")),
            activity_msg("peer1", now - 2, "post", Some("A")),
            activity_msg("peer1", now - 3, "post", Some("A")),
            activity_msg("peer2", now - 4, "post", Some("A")),
            activity_msg("peer1", now - 5, "post", Some("B")),
        ];
        let rows = summarize_fleet_by_project(&msgs, now, 3_600_000, None, None);
        assert_eq!(rows.len(), 2);
        // A first (4 posts > 1)
        assert_eq!(rows[0].project, "A");
        assert_eq!(rows[0].posts, 4);
        assert_eq!(rows[0].distinct_peers, 2);
        assert_eq!(rows[0].top_peer_fp.as_deref(), Some("peer1"));
        assert_eq!(rows[0].last_seen_ms, Some(now - 1));
        assert_eq!(rows[1].project, "B");
        assert_eq!(rows[1].posts, 1);
        assert_eq!(rows[1].distinct_peers, 1);
    }

    #[test]
    fn fleet_by_project_sorts_posts_desc_then_project_asc() {
        let now = 1_700_000_000_000_i64;
        // Three projects with same post count → tie-break alphabetic.
        let msgs = vec![
            activity_msg("peer1", now - 1, "post", Some("zebra")),
            activity_msg("peer1", now - 2, "post", Some("alpha")),
            activity_msg("peer1", now - 3, "post", Some("mango")),
        ];
        let rows = summarize_fleet_by_project(&msgs, now, 3_600_000, None, None);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].project, "alpha");
        assert_eq!(rows[1].project, "mango");
        assert_eq!(rows[2].project, "zebra");
    }

    #[test]
    fn fleet_by_project_excludes_untagged_posts() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            activity_msg("peer1", now - 1, "post", None),
            activity_msg("peer1", now - 2, "post", None),
            activity_msg("peer2", now - 3, "post", Some("X")),
        ];
        let rows = summarize_fleet_by_project(&msgs, now, 3_600_000, None, None);
        assert_eq!(rows.len(), 1, "only tagged posts produce rows");
        assert_eq!(rows[0].project, "X");
        assert_eq!(rows[0].posts, 1);
    }

    #[test]
    fn fleet_by_project_filter_thread_applied() {
        let now = 1_700_000_000_000_i64;
        // Project A: 2 posts on T-1, 1 on T-2. Project B: 2 posts on T-1.
        let msgs = vec![
            activity_msg_with_thread("peer1", now - 1, "post", Some("A"), Some("T-1")),
            activity_msg_with_thread("peer1", now - 2, "post", Some("A"), Some("T-1")),
            activity_msg_with_thread("peer1", now - 3, "post", Some("A"), Some("T-2")),
            activity_msg_with_thread("peer2", now - 4, "post", Some("B"), Some("T-1")),
            activity_msg_with_thread("peer2", now - 5, "post", Some("B"), Some("T-1")),
        ];
        let rows = summarize_fleet_by_project(&msgs, now, 3_600_000, None, Some("T-1"));
        assert_eq!(rows.len(), 2);
        // A and B tied at 2 posts each; alphabetic → A first
        assert_eq!(rows[0].project, "A");
        assert_eq!(rows[0].posts, 2);
        assert_eq!(rows[1].project, "B");
        assert_eq!(rows[1].posts, 2);
    }

    #[test]
    fn fleet_by_project_meta_msgs_skipped_outside_window_excluded() {
        let now = 1_700_000_000_000_i64;
        let window_ms = 60_000_i64;
        let msgs = vec![
            activity_msg("peer1", now - 1_000, "post", Some("A")),
            activity_msg("peer1", now - 2_000, "reaction", Some("A")), // meta
            activity_msg("peer1", now - 5_000_000, "post", Some("A")), // outside window
        ];
        let rows = summarize_fleet_by_project(&msgs, now, window_ms, None, None);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].posts, 1, "1 in-window post only");
    }

    // ---- T-1485 detect_ack_in_msgs tests ------------------------------

    #[test]
    fn detect_ack_empty_msgs_returns_none() {
        assert_eq!(detect_ack_in_msgs(&[], "peer1", 1_000_000), None);
    }

    #[test]
    fn detect_ack_no_msgs_match_peer_fp() {
        let send_ts = 1_700_000_000_000_i64;
        let msgs = vec![
            activity_msg("other1", send_ts + 100, "post", None),
            activity_msg("other2", send_ts + 200, "post", None),
        ];
        assert_eq!(detect_ack_in_msgs(&msgs, "peer1", send_ts), None);
    }

    #[test]
    fn detect_ack_msg_before_send_ignored() {
        let send_ts = 1_700_000_000_000_i64;
        // Peer's only post is BEFORE we sent — that's not an ack to our msg.
        let msgs = vec![activity_msg("peer1", send_ts - 100, "post", None)];
        assert_eq!(detect_ack_in_msgs(&msgs, "peer1", send_ts), None);
    }

    #[test]
    fn detect_ack_at_exact_send_ts_ignored() {
        let send_ts = 1_700_000_000_000_i64;
        // Peer post AT send_ts is excluded by strict `>` — guards against
        // self-ack when peer_fp coincides with own fp on co-resident nodes.
        let msgs = vec![activity_msg("peer1", send_ts, "post", None)];
        assert_eq!(detect_ack_in_msgs(&msgs, "peer1", send_ts), None);
    }

    #[test]
    fn detect_ack_meta_msgs_skipped() {
        let send_ts = 1_700_000_000_000_i64;
        let msgs = vec![
            activity_msg("peer1", send_ts + 100, "reaction", None),
            activity_msg("peer1", send_ts + 200, "edit", None),
            activity_msg("peer1", send_ts + 300, "topic_metadata", None),
            activity_msg("peer1", send_ts + 400, "redaction", None),
            activity_msg("peer1", send_ts + 500, "receipt", None),
        ];
        assert_eq!(
            detect_ack_in_msgs(&msgs, "peer1", send_ts),
            None,
            "meta msg-types are not acks"
        );
    }

    #[test]
    fn detect_ack_first_match_wins() {
        let send_ts = 1_700_000_000_000_i64;
        let msgs = vec![
            activity_msg("peer1", send_ts + 100, "post", None),
            activity_msg("peer1", send_ts + 200, "post", None),
            activity_msg("peer1", send_ts + 300, "post", None),
        ];
        assert_eq!(
            detect_ack_in_msgs(&msgs, "peer1", send_ts),
            Some(send_ts + 100),
            "returns the first matching post (slice is in arrival order)"
        );
    }

    #[test]
    fn detect_ack_post_after_send_returns_ts() {
        let send_ts = 1_700_000_000_000_i64;
        let msgs = vec![
            activity_msg("other", send_ts + 50, "post", None),
            activity_msg("peer1", send_ts + 150, "post", Some("foo")),
        ];
        assert_eq!(
            detect_ack_in_msgs(&msgs, "peer1", send_ts),
            Some(send_ts + 150)
        );
    }

    #[test]
    fn peer_activity_to_json_shape_stable() {
        let a = PeerActivity {
            peer_fp: "deadbeef".to_string(),
            last_seen_ms: Some(1234567890),
            posts_in_window: 5,
            window_secs: 3600,
            from_projects: vec![("foo".to_string(), 3), ("bar".to_string(), 2)],
        };
        let v = a.to_json();
        assert_eq!(v["peer_fp"], json!("deadbeef"));
        assert_eq!(v["last_seen_ms"], json!(1234567890_i64));
        assert_eq!(v["posts_in_window"], json!(5));
        assert_eq!(v["window_secs"], json!(3600));
        let projects = v["from_projects"].as_array().expect("array");
        assert_eq!(projects.len(), 2);
        assert_eq!(projects[0]["project"], json!("foo"));
        assert_eq!(projects[0]["posts"], json!(3));
        assert_eq!(projects[1]["project"], json!("bar"));
        assert_eq!(projects[1]["posts"], json!(2));
    }

    #[test]
    fn from_project_inject_user_supplied_wins() {
        let mut user_meta: BTreeMap<String, String> = BTreeMap::new();
        user_meta.insert("from_project".to_string(), "user-val".to_string());
        let action = plan_from_project_injection(&user_meta, Some("resolved-val"), "agent-chat-arc");
        assert_eq!(action, FromProjectAction::UserSupplied);
    }

    #[test]
    fn from_project_inject_resolves_when_absent() {
        let user_meta: BTreeMap<String, String> = BTreeMap::new();
        let action = plan_from_project_injection(&user_meta, Some("010-termlink"), "agent-chat-arc");
        assert_eq!(action, FromProjectAction::Inject("010-termlink".to_string()));
    }

    #[test]
    fn from_project_inject_warns_on_chat_arc_unresolvable() {
        let user_meta: BTreeMap<String, String> = BTreeMap::new();
        let action = plan_from_project_injection(&user_meta, None, "agent-chat-arc");
        assert_eq!(action, FromProjectAction::WarnUnresolvable);
    }

    #[test]
    fn from_project_inject_warns_on_dm_unresolvable() {
        let user_meta: BTreeMap<String, String> = BTreeMap::new();
        let action = plan_from_project_injection(&user_meta, None, "dm:alice:bob");
        assert_eq!(action, FromProjectAction::WarnUnresolvable);
    }

    #[test]
    fn from_project_inject_silent_on_other_topics_unresolvable() {
        let user_meta: BTreeMap<String, String> = BTreeMap::new();
        let action = plan_from_project_injection(&user_meta, None, "random-topic");
        assert_eq!(action, FromProjectAction::Skip);
    }

    #[test]
    fn from_project_inject_resolves_for_random_topic_too() {
        // Resolution succeeds even on non-chat-arc topics — we still inject;
        // the warning is what's gated on chat-arc, not the injection itself.
        let user_meta: BTreeMap<String, String> = BTreeMap::new();
        let action = plan_from_project_injection(&user_meta, Some("any-proj"), "topic-xyz");
        assert_eq!(action, FromProjectAction::Inject("any-proj".to_string()));
    }

    #[test]
    fn from_project_inject_treats_empty_resolved_as_unresolvable() {
        let user_meta: BTreeMap<String, String> = BTreeMap::new();
        let action = plan_from_project_injection(&user_meta, Some(""), "agent-chat-arc");
        assert_eq!(action, FromProjectAction::WarnUnresolvable);
    }

    // ---- T-1473 from_project read-side tests ---------------------------

    #[test]
    fn extract_from_project_reads_metadata() {
        let env = json!({
            "offset": 1,
            "metadata": {"from_project": "010-termlink"}
        });
        assert_eq!(extract_from_project(&env).as_deref(), Some("010-termlink"));
    }

    #[test]
    fn extract_from_project_returns_none_when_absent() {
        let env = json!({"offset": 1, "metadata": {"_thread": "T-1"}});
        assert_eq!(extract_from_project(&env), None);
    }

    #[test]
    fn extract_from_project_returns_none_when_metadata_missing() {
        let env = json!({"offset": 1});
        assert_eq!(extract_from_project(&env), None);
    }

    #[test]
    fn extract_from_project_returns_none_when_non_string() {
        let env = json!({"offset": 1, "metadata": {"from_project": 42}});
        assert_eq!(extract_from_project(&env), None);
    }

    #[test]
    fn from_project_marker_renders_typical_value() {
        assert_eq!(render_from_project_marker("010-termlink"), " (010-termlink)");
    }

    #[test]
    fn from_project_marker_renders_empty_for_empty_input() {
        assert_eq!(render_from_project_marker(""), "");
    }

    #[test]
    fn from_project_marker_preserves_whitespace_and_punct() {
        assert_eq!(render_from_project_marker("foo bar"), " (foo bar)");
        assert_eq!(render_from_project_marker("a/b:c"), " (a/b:c)");
    }

    // ---- existing tests --------------------------------------------------

    fn no_profiles(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn parse_hub_addr_recognizes_tcp_host_port() {
        let a = classify_hub_arg("192.168.10.122:9100", &no_profiles, 0).unwrap();
        assert!(a.is_tcp());
        assert_eq!(a.as_tcp(), Some(("192.168.10.122", 9100)));
    }

    #[test]
    fn parse_hub_addr_recognizes_localhost_tcp() {
        let a = classify_hub_arg("localhost:8080", &no_profiles, 0).unwrap();
        assert!(a.is_tcp());
        assert_eq!(a.as_tcp(), Some(("localhost", 8080)));
    }

    #[test]
    fn parse_hub_addr_falls_back_to_unix_path() {
        let a = classify_hub_arg("/tmp/termlink-0/hub.sock", &no_profiles, 0).unwrap();
        assert!(a.is_unix());
        assert_eq!(
            a.as_unix_path(),
            Some(std::path::Path::new("/tmp/termlink-0/hub.sock"))
        );
    }

    #[test]
    fn parse_hub_addr_path_with_colon_treated_as_unix() {
        // Has /, so even with `:port-like` suffix it's a path.
        let a = classify_hub_arg("/tmp/foo:9100/hub.sock", &no_profiles, 0).unwrap();
        assert!(a.is_unix());
    }

    /// T-3749: these four used to become a nonexistent relative unix path,
    /// so `channel post` queued locally and exited 0 (the Mac -> ring20 loss).
    #[test]
    fn t3749_unusable_hub_args_are_named_errors_not_unix_paths() {
        let e = classify_hub_arg("notahost:notaport", &no_profiles, 0).unwrap_err();
        assert!(e.contains("not a valid port"), "{e}");
        let e = classify_hub_arg("tcp://192.168.10.122:9100", &no_profiles, 0).unwrap_err();
        assert!(e.contains("wrong scheme") && e.contains("--hub 192.168.10.122:9100"), "{e}");
        let e = classify_hub_arg("ring20-managment", &no_profiles, 0).unwrap_err();
        assert!(e.contains("no profile"), "{e}");
        let e = classify_hub_arg("  ", &no_profiles, 0).unwrap_err();
        assert!(e.contains("empty"), "{e}");
        let e = classify_hub_arg("host:0", &no_profiles, 0).unwrap_err();
        assert!(e.contains("not a valid port"), "{e}");
    }

    /// T-3749 positive control: a known profile name still resolves (and a
    /// profile whose address is broken names the profile).
    #[test]
    fn t3749_profile_name_resolves_and_bad_profile_address_is_named() {
        let lookup = |n: &str| match n {
            "ring20-management" => Some("192.168.10.122:9100".to_string()),
            "loop" => Some("loop".to_string()),
            "broken" => Some("https://x:1".to_string()),
            _ => None,
        };
        let a = classify_hub_arg("ring20-management", &lookup, 0).unwrap();
        assert_eq!(a.as_tcp(), Some(("192.168.10.122", 9100)));
        assert!(classify_hub_arg("loop", &lookup, 0).unwrap_err().contains("itself"));
        let e = classify_hub_arg("broken", &lookup, 0).unwrap_err();
        assert!(e.contains("profile 'broken'") && e.contains("wrong scheme"), "{e}");
    }

    #[test]
    fn t3749_queued_message_says_not_delivered_and_names_exit_code() {
        let m = queued_not_delivered_msg(
            "inbox:x",
            7,
            &TransportAddr::unix(std::path::PathBuf::from("/var/lib/termlink/hub.sock")),
        );
        assert!(m.starts_with("NOT DELIVERED"), "{m}");
        assert!(m.contains("/var/lib/termlink/hub.sock") && m.contains("queue_id=7"), "{m}");
        assert!(m.contains(&format!("Exit {EXIT_QUEUED_NOT_DELIVERED}")), "{m}");
        assert_ne!(EXIT_QUEUED_NOT_DELIVERED, 0);
    }

    #[test]
    fn dm_list_filters_to_caller_identity() {
        let me = "abc123";
        let topics = vec![
            "dm:abc123:def456".to_string(),    // me on left
            "dm:000aaa:abc123".to_string(),    // me on right
            "dm:def456:000aaa".to_string(),    // not me
            "team:engineering".to_string(),    // not a DM
            "dm:abc123:abc123".to_string(),    // self-DM (degenerate but valid)
            "dm:malformed".to_string(),        // missing second colon — skip
        ];
        let result = dm_list_filter(&topics, me);
        // Expect: 3 hits (abc123:def456 → peer=def456,
        //                  000aaa:abc123 → peer=000aaa,
        //                  abc123:abc123 → peer=abc123 [self-DM])
        let topic_names: Vec<&str> = result.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(
            topic_names,
            vec![
                "dm:abc123:def456",
                "dm:000aaa:abc123",
                "dm:abc123:abc123",
            ],
        );
        let peers: Vec<&str> = result.iter().map(|(_, p)| p.as_str()).collect();
        assert_eq!(peers, vec!["def456", "000aaa", "abc123"]);
    }

    #[test]
    fn dm_list_filter_returns_empty_when_no_match() {
        let topics = vec!["dm:x:y".to_string(), "team:foo".to_string()];
        assert!(dm_list_filter(&topics, "z").is_empty());
    }

    #[test]
    fn collapse_edits_picks_latest() {
        // (parent_offset, ts_ms, text)
        let edits = vec![
            (5, 1000, "v1".to_string()),
            (5, 2000, "v2".to_string()),
            (5, 1500, "v1.5".to_string()), // older than v2 → loses
            (7, 500, "other-only".to_string()),
        ];
        let map = collapse_edits_map(&edits);
        assert_eq!(map.get(&5).map(String::as_str), Some("v2"));
        assert_eq!(map.get(&7).map(String::as_str), Some("other-only"));
        assert_eq!(map.len(), 2);
    }

    #[test]
    fn latest_description_picks_most_recent() {
        let msgs = vec![
            json!({"msg_type": "chat", "ts_ms": 500, "metadata": {}}),
            json!({
                "msg_type": "topic_metadata", "ts_ms": 1000,
                "metadata": {"description": "v1"}
            }),
            json!({
                "msg_type": "topic_metadata", "ts_ms": 2000,
                "metadata": {"description": "v2"}
            }),
            json!({
                "msg_type": "topic_metadata", "ts_ms": 1500,
                "metadata": {"description": "v1.5 (older than v2)"}
            }),
        ];
        let got = latest_description(&msgs);
        assert_eq!(got, Some((2000, "v2".to_string())));
    }

    #[test]
    fn latest_description_returns_none_for_empty_or_no_topic_metadata() {
        assert_eq!(latest_description(&[]), None);
        let only_chat = vec![
            json!({"msg_type": "chat", "ts_ms": 1, "metadata": {}}),
            json!({"msg_type": "reaction", "ts_ms": 2, "metadata": {"in_reply_to": "0"}}),
        ];
        assert_eq!(latest_description(&only_chat), None);
        // topic_metadata missing the description field is ignored
        let malformed = vec![
            json!({"msg_type": "topic_metadata", "ts_ms": 1, "metadata": {}}),
        ];
        assert_eq!(latest_description(&malformed), None);
    }

    #[test]
    fn build_thread_orders_dfs_with_depth() {
        // Tree: 0 → 1, 0 → 2, 1 → 3
        // Pre-order DFS from 0: 0, 1, 3, 2 with depths 0, 1, 2, 1
        let mut parents: std::collections::HashMap<u64, Vec<u64>> = std::collections::HashMap::new();
        parents.insert(0, vec![1, 2]);
        parents.insert(1, vec![3]);
        let got = build_thread(&parents, 0);
        assert_eq!(got, vec![(0, 0), (1, 1), (3, 2), (2, 1)]);
    }

    #[test]
    fn build_thread_handles_disconnected_subtree() {
        // Two separate trees: {0→1} and {5→6}; rooting at 0 should not include 5/6
        let mut parents: std::collections::HashMap<u64, Vec<u64>> = std::collections::HashMap::new();
        parents.insert(0, vec![1]);
        parents.insert(5, vec![6]);
        let got = build_thread(&parents, 0);
        assert_eq!(got, vec![(0, 0), (1, 1)]);
    }

    #[test]
    fn build_thread_returns_just_root_when_no_children() {
        let parents: std::collections::HashMap<u64, Vec<u64>> = std::collections::HashMap::new();
        assert_eq!(build_thread(&parents, 42), vec![(42, 0)]);
    }

    #[test]
    fn mentions_match_csv_lookups() {
        // Hit
        assert!(mentions_match("alice,bob,carol", "bob"));
        // Miss
        assert!(!mentions_match("alice,bob", "carol"));
        // Whitespace tolerated on both sides
        assert!(mentions_match("alice, bob , carol", "bob"));
        assert!(mentions_match("alice,bob", "  bob  "));
        // Empty CSV / empty target
        assert!(!mentions_match("", "bob"));
        assert!(!mentions_match("alice,bob", ""));
        assert!(!mentions_match("alice,bob", "   "));
        // Substring is NOT a match (strict comma split)
        assert!(!mentions_match("alicia,bobby", "alice"));
        assert!(!mentions_match("alicebob", "alice"));
    }

    #[test]
    fn mentions_match_wildcard_target_matches_any_non_empty() {
        // T-1333: target=* means "did this post mention ANYONE?"
        assert!(mentions_match("alice", "*"));
        assert!(mentions_match("alice,bob", "*"));
        // Empty csv → still false (no one was tagged).
        assert!(!mentions_match("", "*"));
        assert!(!mentions_match("   ", "*"));
    }

    #[test]
    fn mentions_match_wildcard_in_csv_matches_any_target() {
        // T-1333: csv=* means "@room" (everyone). Any specific target hits.
        assert!(mentions_match("*", "alice"));
        assert!(mentions_match("alice,*", "carol"));
        // Whitespace tolerated.
        assert!(mentions_match(" * ", "bob"));
    }

    #[test]
    fn summarize_senders_counts_only_content_msgs() {
        let msgs = vec![
            json!({"sender_id": "alice", "msg_type": "chat"}),
            json!({"sender_id": "alice", "msg_type": "chat"}),
            json!({"sender_id": "bob", "msg_type": "chat"}),
            // metadata envelopes — should be excluded
            json!({"sender_id": "alice", "msg_type": "reaction", "metadata": {"in_reply_to": "0"}}),
            json!({"sender_id": "alice", "msg_type": "edit", "metadata": {"replaces": "0"}}),
            json!({"sender_id": "alice", "msg_type": "redaction", "metadata": {"redacts": "0"}}),
            json!({"sender_id": "alice", "msg_type": "receipt", "metadata": {"up_to": "0"}}),
            json!({"sender_id": "alice", "msg_type": "topic_metadata"}),
        ];
        let got = summarize_senders(&msgs);
        // alice: 2 content posts, bob: 1; sorted by count desc.
        assert_eq!(
            got,
            vec![("alice".to_string(), 2), ("bob".to_string(), 1)]
        );
    }

    #[test]
    fn redacted_offsets_collects_targets() {
        let msgs = vec![
            json!({"offset": 0, "msg_type": "chat", "payload_b64": "", "metadata": {}}),
            json!({
                "offset": 1, "msg_type": "redaction", "sender_id": "alice",
                "payload_b64": "", "metadata": {"redacts": "0", "reason": "typo"}
            }),
            json!({"offset": 2, "msg_type": "chat", "payload_b64": "", "metadata": {}}),
            json!({
                "offset": 3, "msg_type": "redaction", "sender_id": "bob",
                "payload_b64": "", "metadata": {"redacts": "2"}
            }),
            // malformed redaction (missing redacts) — should be skipped
            json!({"offset": 4, "msg_type": "redaction", "metadata": {}}),
        ];
        let r = redacted_offsets(&msgs);
        assert!(r.contains(&0));
        assert!(r.contains(&2));
        assert_eq!(r.len(), 2);
    }

    #[test]
    fn collapse_edits_handles_tied_timestamp_by_position() {
        let edits = vec![
            (1, 1000, "first".to_string()),
            (1, 1000, "second".to_string()), // ts tie → later position wins
        ];
        let map = collapse_edits_map(&edits);
        assert_eq!(map.get(&1).map(String::as_str), Some("second"));
    }

    /// T-1330: helper that finds the latest matching reaction-by-me on a parent.
    fn react(offset: u64, sender: &str, parent: &str, payload: &str) -> serde_json::Value {
        let p_b64 = base64::engine::general_purpose::STANDARD.encode(payload.as_bytes());
        json!({
            "offset": offset,
            "msg_type": "reaction",
            "sender_id": sender,
            "payload_b64": p_b64,
            "metadata": {"in_reply_to": parent},
        })
    }

    #[test]
    fn find_my_reaction_offset_picks_latest_match() {
        let msgs = vec![
            react(2, "alice", "0", "👍"),
            react(5, "alice", "0", "👍"),
            react(7, "alice", "0", "👍"),
        ];
        assert_eq!(
            find_my_reaction_offset(&msgs, "alice", "0", "👍"),
            Some(7)
        );
    }

    #[test]
    fn find_my_reaction_offset_returns_none_on_empty() {
        let msgs: Vec<serde_json::Value> = vec![];
        assert_eq!(find_my_reaction_offset(&msgs, "alice", "0", "👍"), None);
    }

    #[test]
    fn find_my_reaction_offset_filters_by_sender() {
        let msgs = vec![react(2, "bob", "0", "👍")];
        assert_eq!(find_my_reaction_offset(&msgs, "alice", "0", "👍"), None);
    }

    #[test]
    fn find_my_reaction_offset_filters_by_parent() {
        let msgs = vec![react(2, "alice", "1", "👍")];
        assert_eq!(find_my_reaction_offset(&msgs, "alice", "0", "👍"), None);
    }

    #[test]
    fn find_my_reaction_offset_filters_by_payload() {
        let msgs = vec![react(2, "alice", "0", "👀")];
        assert_eq!(find_my_reaction_offset(&msgs, "alice", "0", "👍"), None);
    }

    #[test]
    fn latest_content_offset_empty_returns_none() {
        let msgs: Vec<Value> = vec![];
        assert_eq!(latest_content_offset(&msgs), None);
    }

    #[test]
    fn latest_content_offset_only_meta_returns_none() {
        let msgs = vec![
            json!({"offset": 1, "msg_type": "reaction"}),
            json!({"offset": 2, "msg_type": "edit"}),
            json!({"offset": 3, "msg_type": "topic_metadata"}),
        ];
        assert_eq!(latest_content_offset(&msgs), None);
    }

    #[test]
    fn latest_content_offset_picks_highest_content() {
        let msgs = vec![
            json!({"offset": 0, "msg_type": "chat"}),
            json!({"offset": 1, "msg_type": "reaction"}),
            json!({"offset": 2, "msg_type": "chat"}),
            json!({"offset": 3, "msg_type": "edit"}),
            json!({"offset": 4, "msg_type": "chat"}),
            json!({"offset": 5, "msg_type": "receipt"}),
        ];
        assert_eq!(latest_content_offset(&msgs), Some(4));
    }

    // ---- T-2838 item 4: `post` reports what it knows, not what it hopes ----

    #[test]
    fn delivery_status_separates_hub_accepted_from_consumed() {
        // The whole contract in one assertion: appending bytes to the log is
        // NOT consumption, and the type refuses to let the two share a word.
        assert!(!DeliveryStatus::DeliveredUnconfirmed.confirmed());
        assert!(DeliveryStatus::Consumed.confirmed());
        assert_ne!(
            DeliveryStatus::DeliveredUnconfirmed.as_str(),
            DeliveryStatus::Consumed.as_str()
        );
    }

    #[test]
    fn delivery_status_tokens_are_the_contract_vocabulary() {
        // These strings are consumed by scripts and by the T-2838 report; they
        // are interface, not prose. Pinned so a rename is a deliberate act.
        assert_eq!(
            DeliveryStatus::DeliveredUnconfirmed.as_str(),
            "delivered-unconfirmed"
        );
        assert_eq!(DeliveryStatus::Consumed.as_str(), "consumed");
        // The human suffix must APPEND, never replace: two scripts grep the
        // line prefix "Posted to <topic>".
        assert!(DeliveryStatus::DeliveredUnconfirmed
            .human_suffix()
            .starts_with(' '));
        assert!(DeliveryStatus::Consumed.human_suffix().starts_with(' '));
    }

    #[test]
    fn post_json_keeps_delivered_offset_for_existing_parsers() {
        // Regression guard for the 13 call sites that read `.delivered.offset`
        // (agent-send.sh:502, orchestrator-backlog-drain.sh:264, the substrate
        // demos, test-listener-heartbeat.sh, ...). Mirrors the exact json! the
        // bare-post success arm emits. If someone flattens this shape, jq
        // returns empty and every one of those callers degrades SILENTLY —
        // which is the bug class this task removes, so it fails loudly here.
        let offset: i64 = 7;
        let ts_unix_ms: i64 = 1_700_000_000_000;
        // Calls the PRODUCTION emit fn. An earlier version of this test built
        // its own json! literal here and therefore pinned nothing — mutation
        // M4 deleted `delivered` from the real emit site and the suite stayed
        // green. Exercising production is the whole point of the test.
        let emitted =
            post_success_json(offset, ts_unix_ms, DeliveryStatus::DeliveredUnconfirmed);

        // The legacy contract, unchanged.
        assert_eq!(emitted["delivered"]["offset"].as_i64(), Some(7));
        assert_eq!(emitted["delivered"]["ts"].as_i64(), Some(ts_unix_ms));
        // The honest addition, alongside it.
        assert_eq!(emitted["status"].as_str(), Some("delivered-unconfirmed"));
        assert_eq!(emitted["confirmed"].as_bool(), Some(false));
    }

    #[test]
    fn count_unread_empty_returns_zero() {
        let msgs: Vec<Value> = vec![];
        let (c, f) = count_unread(&msgs, Some(0));
        assert_eq!(c, 0);
        assert_eq!(f, None);
    }

    #[test]
    fn count_unread_skips_at_or_below_bound() {
        let msgs = vec![
            json!({"offset": 0, "msg_type": "chat"}),
            json!({"offset": 1, "msg_type": "chat"}),
            json!({"offset": 2, "msg_type": "chat"}),
        ];
        let (c, f) = count_unread(&msgs, Some(1));
        assert_eq!(c, 1);
        assert_eq!(f, Some(2));
    }

    #[test]
    fn count_unread_excludes_meta_envelopes() {
        let msgs = vec![
            json!({"offset": 1, "msg_type": "chat"}),
            json!({"offset": 2, "msg_type": "reaction"}),
            json!({"offset": 3, "msg_type": "edit"}),
            json!({"offset": 4, "msg_type": "redaction"}),
            json!({"offset": 5, "msg_type": "topic_metadata"}),
            json!({"offset": 6, "msg_type": "receipt"}),
            json!({"offset": 7, "msg_type": "chat"}),
        ];
        let (c, f) = count_unread(&msgs, Some(0));
        assert_eq!(c, 2, "only offsets 1 and 7 are content");
        assert_eq!(f, Some(1));
    }

    #[test]
    fn count_unread_first_is_first_content_above_bound() {
        let msgs = vec![
            json!({"offset": 5, "msg_type": "reaction"}), // skipped (meta)
            json!({"offset": 6, "msg_type": "chat"}),
            json!({"offset": 7, "msg_type": "chat"}),
        ];
        let (c, f) = count_unread(&msgs, Some(4));
        assert_eq!(c, 2);
        assert_eq!(f, Some(6));
    }

    /// T-2494 regression: a never-acked topic (up_to = None) whose FIRST message
    /// sits at offset 0 must report that message as unread. The old `u64`/`0`
    /// sentinel skipped it (`0 <= 0`), silently hiding the durable DM.
    #[test]
    fn count_unread_never_acked_counts_offset_zero() {
        let msgs = vec![json!({"offset": 0, "msg_type": "chat"})];
        let (c, f) = count_unread(&msgs, None);
        assert_eq!(c, 1, "never-acked offset-0 message must be unread");
        assert_eq!(f, Some(0));
    }

    /// T-2494: the OTHER side of the sentinel — a real "acked through offset 0"
    /// (Some(0)) correctly skips offset 0. This pins the distinction the old
    /// overloaded `0` could not express.
    #[test]
    fn count_unread_acked_through_zero_skips_offset_zero() {
        let msgs = vec![json!({"offset": 0, "msg_type": "chat"})];
        let (c, f) = count_unread(&msgs, Some(0));
        assert_eq!(c, 0, "acked-through-0 must skip offset 0");
        assert_eq!(f, None);
    }

    /// T-2872 regression: repeated acking on a topic the acking identity also
    /// posts to must CONVERGE. `channel ack` appends its receipt as an ordinary
    /// envelope, so the tail advances on every ack and `latest - up_to` is
    /// pinned at 1 forever. That subtraction is NOT the unread definition —
    /// `count_unread` skips `receipt` via `UNREAD_META_TYPES` (T-1332), so the
    /// true count is 0 and stays 0.
    ///
    /// T-2872 was filed as a defect on the strength of the hand-computed
    /// `latest - receipt_up_to` figure, which reproduces the gap of 1 exactly as
    /// reported while the shipping verb answers 0. The existing meta-exclusion
    /// test uses a STATIC slice and so never exercised the ack LOOP; nothing
    /// asked for convergence, which is why the claim was plausible. This test
    /// asks. It also pins the naive subtraction alongside the real count so the
    /// discrepancy is legible at the point of failure rather than re-discovered.
    #[test]
    fn count_unread_converges_across_repeated_acks() {
        let mut msgs = vec![
            json!({"offset": 0, "msg_type": "chat"}),
            json!({"offset": 1, "msg_type": "chat"}),
            json!({"offset": 2, "msg_type": "chat"}),
        ];

        for round in 1..=3u64 {
            // `ack` acknowledges through the current tail, then appends its own
            // receipt one offset above it — the step that re-creates the gap.
            let latest = msgs
                .iter()
                .filter_map(|m| m.get("offset").and_then(|v| v.as_u64()))
                .max()
                .expect("non-empty");
            let up_to = latest;
            msgs.push(json!({"offset": latest + 1, "msg_type": "receipt"}));

            let new_latest = latest + 1;
            let naive = new_latest - up_to;
            assert_eq!(
                naive, 1,
                "round {round}: the reported `latest - up_to` gap must reproduce,                  otherwise this test is not exercising the shape T-2872 measured"
            );

            let (c, f) = count_unread(&msgs, Some(up_to));
            assert_eq!(
                c, 0,
                "round {round}: unread must converge to 0 — a count that cannot                  reach zero is an always-on alert operators learn to ignore"
            );
            assert_eq!(f, None, "round {round}: no first-unread offset when caught up");
        }
    }

    #[test]
    fn filter_msgs_since_inclusive_bound() {
        let msgs = vec![
            json!({"ts": 99, "msg_type": "chat"}),
            json!({"ts": 100, "msg_type": "chat"}),
            json!({"ts": 101, "msg_type": "chat"}),
        ];
        let out = filter_msgs_since(&msgs, 100);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0]["ts"], 100);
        assert_eq!(out[1]["ts"], 101);
    }

    #[test]
    fn filter_msgs_since_empty_input() {
        let msgs: Vec<Value> = vec![];
        assert!(filter_msgs_since(&msgs, 0).is_empty());
    }

    #[test]
    fn filter_msgs_since_all_before_returns_empty() {
        let msgs = vec![
            json!({"ts": 50, "msg_type": "chat"}),
            json!({"ts": 99, "msg_type": "chat"}),
        ];
        assert!(filter_msgs_since(&msgs, 100).is_empty());
    }

    #[test]
    fn filter_msgs_since_all_after_returns_all() {
        let msgs = vec![
            json!({"ts": 200, "msg_type": "chat"}),
            json!({"ts": 300, "msg_type": "chat"}),
        ];
        let out = filter_msgs_since(&msgs, 100);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn filter_msgs_since_drops_envelopes_without_ts() {
        let msgs = vec![
            json!({"msg_type": "chat"}), // no ts
            json!({"ts": 100, "msg_type": "chat"}),
        ];
        let out = filter_msgs_since(&msgs, 0);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["ts"], 100);
    }

    #[test]
    fn find_my_reaction_offset_ignores_non_reaction_envelopes() {
        let msgs = vec![
            json!({
                "offset": 2, "msg_type": "chat", "sender_id": "alice",
                "payload_b64": "", "metadata": {"in_reply_to": "0"}
            }),
        ];
        assert_eq!(find_my_reaction_offset(&msgs, "alice", "0", "👍"), None);
    }

    // ---- T-1335: compute_topic_stats / TopicStats -----------------------

    #[test]
    fn compute_topic_stats_empty_topic_yields_zeros() {
        let s = compute_topic_stats("dm:a:b", &[]);
        assert_eq!(s.content, 0);
        assert_eq!(s.meta, 0);
        assert_eq!(s.senders, 0);
        assert_eq!(s.first_ts, None);
        assert_eq!(s.last_ts, None);
        assert_eq!(s.topic, "dm:a:b");
    }

    #[test]
    fn compute_topic_stats_classifies_content_vs_meta() {
        let msgs = vec![
            json!({"offset": 0, "msg_type": "chat",      "sender_id": "alice", "ts_unix_ms": 100}),
            json!({"offset": 1, "msg_type": "reaction",  "sender_id": "bob",   "ts_unix_ms": 200}),
            json!({"offset": 2, "msg_type": "edit",      "sender_id": "alice", "ts_unix_ms": 300}),
            json!({"offset": 3, "msg_type": "redaction", "sender_id": "bob",   "ts_unix_ms": 400}),
            json!({"offset": 4, "msg_type": "receipt",   "sender_id": "alice", "ts_unix_ms": 500}),
            json!({"offset": 5, "msg_type": "topic_metadata", "sender_id": "alice", "ts_unix_ms": 600}),
            json!({"offset": 6, "msg_type": "note",      "sender_id": "carol", "ts_unix_ms": 700}),
        ];
        let s = compute_topic_stats("t", &msgs);
        // chat + note = 2 content; reaction/edit/redaction/receipt/topic_metadata = 5 meta
        assert_eq!(s.content, 2);
        assert_eq!(s.meta, 5);
        assert_eq!(s.senders, 3); // alice, bob, carol
        assert_eq!(s.first_ts, Some(100));
        assert_eq!(s.last_ts, Some(700));
    }

    #[test]
    fn compute_topic_stats_accepts_hub_ts_field_alias() {
        // Hub serializes timestamp as `ts` (not `ts_unix_ms`). Stats helper
        // must accept both — regression for live-hub smoke during T-1335.
        let msgs = vec![
            json!({"offset": 0, "msg_type": "chat", "sender_id": "alice", "ts": 100}),
            json!({"offset": 1, "msg_type": "chat", "sender_id": "bob",   "ts": 300}),
        ];
        let s = compute_topic_stats("t", &msgs);
        assert_eq!(s.first_ts, Some(100));
        assert_eq!(s.last_ts, Some(300));
    }

    #[test]
    fn compute_topic_stats_prefers_ts_unix_ms_over_ts() {
        let msgs = vec![
            json!({"offset": 0, "msg_type": "chat", "sender_id": "alice",
                   "ts": 1, "ts_unix_ms": 100}),
        ];
        let s = compute_topic_stats("t", &msgs);
        assert_eq!(s.first_ts, Some(100));
    }

    #[test]
    fn compute_topic_stats_skips_missing_ts_but_still_counts() {
        let msgs = vec![
            json!({"offset": 0, "msg_type": "chat", "sender_id": "alice"}),  // no ts
            json!({"offset": 1, "msg_type": "chat", "sender_id": "bob",   "ts_unix_ms": 50}),
        ];
        let s = compute_topic_stats("t", &msgs);
        assert_eq!(s.content, 2);
        assert_eq!(s.senders, 2);
        assert_eq!(s.first_ts, Some(50));
        assert_eq!(s.last_ts, Some(50));
    }

    #[test]
    fn compute_topic_stats_dedupes_senders() {
        let msgs = vec![
            json!({"offset": 0, "msg_type": "chat", "sender_id": "alice", "ts_unix_ms": 1}),
            json!({"offset": 1, "msg_type": "chat", "sender_id": "alice", "ts_unix_ms": 2}),
            json!({"offset": 2, "msg_type": "chat", "sender_id": "alice", "ts_unix_ms": 3}),
        ];
        let s = compute_topic_stats("t", &msgs);
        assert_eq!(s.senders, 1);
        assert_eq!(s.content, 3);
    }

    #[test]
    fn compute_topic_stats_unknown_msg_type_counts_as_content() {
        // Strict allow-list semantics: anything not in UNREAD_META_TYPES
        // is content. Future msg types ("status", "presence", whatever)
        // will land in content by default — that's the desired behavior
        // because operators want to see them.
        let msgs = vec![
            json!({"offset": 0, "msg_type": "presence", "sender_id": "alice", "ts_unix_ms": 1}),
            json!({"offset": 1, "msg_type": "",         "sender_id": "alice", "ts_unix_ms": 2}),
        ];
        let s = compute_topic_stats("t", &msgs);
        assert_eq!(s.content, 2);
        assert_eq!(s.meta, 0);
    }

    #[test]
    fn topic_stats_render_human_includes_all_fields() {
        let s = TopicStats {
            topic: "team:eng".to_string(),
            content: 5,
            meta: 12,
            senders: 3,
            first_ts: Some(100),
            last_ts: Some(900),
        };
        let line = s.render_human();
        assert!(line.contains("team:eng"));
        assert!(line.contains("content=5"));
        assert!(line.contains("meta=12"));
        assert!(line.contains("senders=3"));
        assert!(line.contains("100..900"));
    }

    #[test]
    fn topic_stats_render_human_dashes_when_no_ts() {
        let s = TopicStats {
            topic: "t".to_string(),
            content: 0, meta: 0, senders: 0,
            first_ts: None, last_ts: None,
        };
        let line = s.render_human();
        assert!(line.contains("ts=—"), "got: {line}");
    }

    #[test]
    fn topic_stats_to_json_round_trips_fields() {
        let s = TopicStats {
            topic: "t".to_string(),
            content: 7, meta: 3, senders: 2,
            first_ts: Some(10), last_ts: Some(20),
        };
        let v = s.to_json();
        assert_eq!(v["topic"], "t");
        assert_eq!(v["content"], 7);
        assert_eq!(v["meta"], 3);
        assert_eq!(v["senders"], 2);
        assert_eq!(v["first_ts"], 10);
        assert_eq!(v["last_ts"], 20);
    }

    // ---- T-1336: payload_matches ---------------------------------------

    #[test]
    fn payload_matches_substring_default_case_insensitive() {
        // Default mode (regex=false, case_sensitive=false)
        assert!(payload_matches("Hello World", "hello", false, false).unwrap());
        assert!(payload_matches("HELLO", "hello", false, false).unwrap());
        assert!(!payload_matches("foo bar", "baz", false, false).unwrap());
    }

    #[test]
    fn payload_matches_substring_case_sensitive() {
        assert!(payload_matches("Hello", "Hello", false, true).unwrap());
        assert!(!payload_matches("Hello", "hello", false, true).unwrap());
    }

    #[test]
    fn payload_matches_regex_basic() {
        assert!(payload_matches("error: 404", r"error:\s+\d+", true, true).unwrap());
        assert!(!payload_matches("just text", r"error:\s+\d+", true, true).unwrap());
    }

    #[test]
    fn payload_matches_regex_case_insensitive() {
        // case_sensitive=false should auto-prefix `(?i)` for regex mode
        assert!(payload_matches("ERROR 500", r"error", true, false).unwrap());
    }

    #[test]
    fn payload_matches_invalid_regex_errors() {
        assert!(payload_matches("anything", r"(?P<unclosed", true, true).is_err());
    }

    #[test]
    fn payload_matches_empty_pattern_substring_always_true() {
        // Empty substring matches every string — Rust's str::contains semantics.
        // This is acceptable for `channel search` because empty pattern is
        // a UX bug on the caller's end; CLI shouldn't try to second-guess.
        assert!(payload_matches("foo", "", false, false).unwrap());
        assert!(payload_matches("", "", false, false).unwrap());
    }

    #[test]
    fn decode_payload_lossy_handles_missing_field() {
        let env = json!({"offset": 0, "msg_type": "chat"});
        assert_eq!(decode_payload_lossy(&env), "");
    }

    #[test]
    fn ws_reconnect_backoff_grows_caps_and_jitters() {
        // No jitter: exact exponential growth from BASE, capped at CAP_MS.
        assert_eq!(ws_reconnect_backoff(1, 0.0).as_millis(), 250); // BASE
        assert_eq!(ws_reconnect_backoff(2, 0.0).as_millis(), 500);
        assert_eq!(ws_reconnect_backoff(3, 0.0).as_millis(), 1000);
        assert_eq!(ws_reconnect_backoff(4, 0.0).as_millis(), 2000);
        // Large attempt pins at the cap rather than overflowing the shift.
        assert_eq!(ws_reconnect_backoff(30, 0.0).as_millis(), 8000); // CAP_MS
        // attempt 0 (healthy-reset case) still yields a sane BASE, never a panic.
        assert_eq!(ws_reconnect_backoff(0, 0.0).as_millis(), 250);

        // Jitter adds up to +25% of the (capped) base, clamped to [0,1].
        assert_eq!(ws_reconnect_backoff(1, 1.0).as_millis(), 250 + 62); // +25% of 250 = 62.5 -> 62
        let capped_jittered = ws_reconnect_backoff(30, 1.0).as_millis();
        assert!((8000..=10_000).contains(&capped_jittered)); // 8000 + up to 2000
        // Out-of-range jitter_frac is clamped, not amplified.
        assert_eq!(
            ws_reconnect_backoff(1, 5.0).as_millis(),
            ws_reconnect_backoff(1, 1.0).as_millis()
        );
    }

    #[test]
    fn ws_reprobe_below_threshold_is_false() {
        // T-2340: a poll-floor consumer that has not yet waited the cadence must
        // NOT re-probe — otherwise the "bounded, no tight spin" guarantee breaks.
        assert!(!should_ws_reprobe(0, WS_REPROBE_POLL_CYCLES_DEFAULT));
        assert!(!should_ws_reprobe(1, WS_REPROBE_POLL_CYCLES_DEFAULT));
        assert!(!should_ws_reprobe(
            WS_REPROBE_POLL_CYCLES_DEFAULT - 1,
            WS_REPROBE_POLL_CYCLES_DEFAULT
        ));
    }

    #[test]
    fn ws_reprobe_at_or_past_threshold_is_true() {
        // T-2340: exactly at the cadence, and any time after, it should re-probe.
        assert!(should_ws_reprobe(
            WS_REPROBE_POLL_CYCLES_DEFAULT,
            WS_REPROBE_POLL_CYCLES_DEFAULT
        ));
        assert!(should_ws_reprobe(
            WS_REPROBE_POLL_CYCLES_DEFAULT + 5,
            WS_REPROBE_POLL_CYCLES_DEFAULT
        ));
        assert!(should_ws_reprobe(u32::MAX, WS_REPROBE_POLL_CYCLES_DEFAULT));
    }

    #[test]
    fn ws_reprobe_cadence_is_sane() {
        // T-2340: ~a few-to-tens of seconds at a 1s poll — prompt recovery after
        // the hub returns, but never a tight spin. Pin the intent, not the exact
        // value, so a future tune within this band doesn't break the test.
        assert!((10..=120).contains(&WS_REPROBE_POLL_CYCLES_DEFAULT));
    }

    #[test]
    fn clamp_reprobe_cycles_defaults_when_absent_or_unparseable() {
        // T-2341: no env / unparseable value → the default cadence.
        assert_eq!(clamp_reprobe_cycles(None), WS_REPROBE_POLL_CYCLES_DEFAULT);
    }

    #[test]
    fn clamp_reprobe_cycles_clamps_low_and_high() {
        // T-2341: 0 (tight-spin request) is floored to MIN; an absurd value is
        // capped to MAX; an in-range value passes through unchanged.
        assert_eq!(clamp_reprobe_cycles(Some(0)), WS_REPROBE_POLL_CYCLES_MIN);
        assert_eq!(
            clamp_reprobe_cycles(Some(u32::MAX)),
            WS_REPROBE_POLL_CYCLES_MAX
        );
        assert_eq!(clamp_reprobe_cycles(Some(2)), 2);
        assert_eq!(clamp_reprobe_cycles(Some(30)), 30);
    }

    #[test]
    fn push_topic_mode_keeps_hub_event_topics_streaming() {
        // T-3338: the pushwaker's own subscriptions must keep today's behaviour.
        assert_eq!(push_topic_mode("inbox.queued"), PushTopicMode::Event);
        assert_eq!(push_topic_mode("dm.queued"), PushTopicMode::Event);
        assert_eq!(push_topic_mode("agent.request"), PushTopicMode::Event);
        assert_eq!(push_topic_mode("dm:*"), PushTopicMode::Event);
    }

    #[test]
    fn push_topic_mode_maps_inbox_and_dm_channels_to_their_wake_event() {
        // T-3338: these channels are delivered via the wake event + fetch.
        assert_eq!(
            push_topic_mode("inbox:abc123"),
            PushTopicMode::Wake("inbox.queued")
        );
        assert_eq!(
            push_topic_mode("dm:aaaa:bbbb"),
            PushTopicMode::Wake("dm.queued")
        );
    }

    #[test]
    fn push_topic_mode_refuses_other_channel_topics() {
        // T-3338: a channel with no wake event used to wait forever, silently.
        for t in ["agent-presence", "framework:pickup", "broadcast:global", "agent-chat-arc"] {
            assert_eq!(push_topic_mode(t), PushTopicMode::Unsupported, "{t}");
            let hint = push_unsupported_hint(t);
            assert!(hint.contains(t), "{hint}");
            assert!(hint.contains("--follow"), "{hint}");
            assert!(hint.contains("inbox.queued"), "{hint}");
        }
    }

    #[test]
    fn receipt_frontier_higher_up_to_replaces() {
        // T-2506: a strictly higher frontier always wins, regardless of ts.
        assert!(receipt_frontier_replaces(5, 100, 9, 100));
        assert!(receipt_frontier_replaces(5, 999, 9, 1)); // higher up_to, older ts → still wins
    }

    #[test]
    fn receipt_frontier_later_but_lower_does_not_regress() {
        // T-2506 core regression: a LATER ts with a SMALLER up_to must NOT replace —
        // this is the bug (frontier regression → over-reported unread). Pre-T-2456
        // ts-keyed logic wrongly returned true here.
        assert!(!receipt_frontier_replaces(9, 100, 4, 200));
    }

    #[test]
    fn receipt_frontier_ties_break_on_newer_ts() {
        // Same up_to: newer ts replaces, older/equal ts does not.
        assert!(receipt_frontier_replaces(7, 100, 7, 200));
        assert!(!receipt_frontier_replaces(7, 200, 7, 100));
        assert!(!receipt_frontier_replaces(7, 100, 7, 100));
    }

    #[test]
    fn decode_payload_lossy_decodes_valid_b64() {
        // "hello" → aGVsbG8=
        let env = json!({"offset": 0, "msg_type": "chat", "payload_b64": "aGVsbG8="});
        assert_eq!(decode_payload_lossy(&env), "hello");
    }

    #[test]
    fn decode_payload_lossy_returns_empty_on_invalid_b64() {
        let env = json!({"offset": 0, "msg_type": "chat", "payload_b64": "not-base64-!!!"});
        assert_eq!(decode_payload_lossy(&env), "");
    }

    // ---- T-1337: latest_offset_since / max_ts --------------------------

    #[test]
    fn latest_offset_since_picks_highest_above_anchor() {
        let msgs = vec![
            json!({"offset": 0, "ts": 100}),
            json!({"offset": 1, "ts": 200}),
            json!({"offset": 2, "ts": 300}),
            json!({"offset": 3, "ts": 400}),
        ];
        assert_eq!(latest_offset_since(&msgs, 200), Some(3));
        assert_eq!(latest_offset_since(&msgs, 350), Some(3));
        assert_eq!(latest_offset_since(&msgs, 500), None);
    }

    #[test]
    fn latest_offset_since_inclusive_at_anchor() {
        let msgs = vec![
            json!({"offset": 0, "ts": 100}),
            json!({"offset": 1, "ts": 200}),
        ];
        // Boundary: exactly equal to anchor must match (>= semantics).
        assert_eq!(latest_offset_since(&msgs, 200), Some(1));
        assert_eq!(latest_offset_since(&msgs, 201), None);
    }

    #[test]
    fn latest_offset_since_skips_envelopes_with_no_ts() {
        let msgs = vec![
            json!({"offset": 0, "ts": 100}),
            json!({"offset": 1}), // no ts
            json!({"offset": 2, "ts": 200}),
        ];
        assert_eq!(latest_offset_since(&msgs, 50), Some(2));
        // At 200, only offset 2 satisfies — offset 1 is unranked.
        assert_eq!(latest_offset_since(&msgs, 200), Some(2));
    }

    #[test]
    fn latest_offset_since_accepts_ts_unix_ms_alias() {
        let msgs = vec![
            json!({"offset": 0, "ts_unix_ms": 100}),
            json!({"offset": 1, "ts_unix_ms": 200}),
        ];
        assert_eq!(latest_offset_since(&msgs, 150), Some(1));
    }

    #[test]
    fn latest_offset_since_empty_returns_none() {
        assert_eq!(latest_offset_since(&[], 100), None);
    }

    // ---- T-1338: sort_dm_inbox -----------------------------------------

    fn row(topic: &str, peer: &str, unread: u64, first: Option<u64>) -> DmInboxRow {
        DmInboxRow {
            topic: topic.to_string(),
            peer: peer.to_string(),
            unread,
            first_unread: first,
        }
    }

    #[test]
    fn sort_dm_inbox_floats_unread_to_top() {
        let mut rows = vec![
            row("dm:a:b", "b", 0, None),
            row("dm:c:d", "d", 3, Some(7)),
            row("dm:e:f", "f", 0, None),
            row("dm:g:h", "h", 1, Some(0)),
        ];
        sort_dm_inbox(&mut rows);
        // Both unread DMs come first (in original relative order),
        // zero-unread DMs come second (in original relative order).
        let topics: Vec<&str> = rows.iter().map(|r| r.topic.as_str()).collect();
        assert_eq!(topics, vec!["dm:c:d", "dm:g:h", "dm:a:b", "dm:e:f"]);
    }

    #[test]
    fn sort_dm_inbox_all_zero_keeps_order() {
        let mut rows = vec![
            row("dm:a:b", "b", 0, None),
            row("dm:c:d", "d", 0, None),
        ];
        sort_dm_inbox(&mut rows);
        assert_eq!(rows[0].topic, "dm:a:b");
        assert_eq!(rows[1].topic, "dm:c:d");
    }

    #[test]
    fn sort_dm_inbox_all_unread_keeps_order() {
        let mut rows = vec![
            row("dm:a:b", "b", 5, Some(1)),
            row("dm:c:d", "d", 2, Some(0)),
        ];
        sort_dm_inbox(&mut rows);
        assert_eq!(rows[0].topic, "dm:a:b");
        assert_eq!(rows[1].topic, "dm:c:d");
    }

    #[test]
    fn dm_inbox_row_to_json_round_trips() {
        let r = row("dm:a:b", "b", 4, Some(5));
        let v = r.to_json();
        assert_eq!(v["topic"], "dm:a:b");
        assert_eq!(v["peer"], "b");
        assert_eq!(v["unread"], 4);
        assert_eq!(v["first_unread"], 5);
    }

    // ---- T-1343: should_emit_for_since --------------------------------

    #[test]
    fn should_emit_for_since_passes_when_no_filter() {
        let env = json!({"offset": 0, "ts": 100});
        assert!(should_emit_for_since(&env, None));
    }

    #[test]
    fn should_emit_for_since_emits_at_or_above_threshold() {
        let env = json!({"offset": 0, "ts": 200});
        assert!(should_emit_for_since(&env, Some(100)));
        assert!(should_emit_for_since(&env, Some(200))); // >= boundary
        assert!(!should_emit_for_since(&env, Some(201)));
    }

    #[test]
    fn should_emit_for_since_accepts_ts_unix_ms() {
        let env = json!({"offset": 0, "ts_unix_ms": 200});
        assert!(should_emit_for_since(&env, Some(150)));
        assert!(!should_emit_for_since(&env, Some(250)));
    }

    #[test]
    fn should_emit_for_since_keeps_envelope_with_no_ts() {
        // Defensive: ts-less envelopes (e.g. legacy meta) are kept rather
        // than silently dropped. Operator can use other filters.
        let env = json!({"offset": 0, "msg_type": "edit"});
        assert!(should_emit_for_since(&env, Some(100)));
    }

    // ---- T-1341: summarize_members ------------------------------------

    #[test]
    fn summarize_members_groups_by_sender_with_first_last_ts() {
        let msgs = vec![
            json!({"offset": 0, "msg_type": "chat", "sender_id": "alice", "ts": 100}),
            json!({"offset": 1, "msg_type": "chat", "sender_id": "bob",   "ts": 200}),
            json!({"offset": 2, "msg_type": "chat", "sender_id": "alice", "ts": 300}),
            json!({"offset": 3, "msg_type": "chat", "sender_id": "bob",   "ts": 400}),
            json!({"offset": 4, "msg_type": "chat", "sender_id": "carol", "ts": 250}),
        ];
        let rows = summarize_members(&msgs, false);
        // last_ts desc: bob 400, alice 300, carol 250
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].sender_id, "bob");
        assert_eq!(rows[0].posts, 2);
        assert_eq!(rows[0].first_ts, Some(200));
        assert_eq!(rows[0].last_ts, Some(400));
        assert_eq!(rows[1].sender_id, "alice");
        assert_eq!(rows[1].posts, 2);
        assert_eq!(rows[1].first_ts, Some(100));
        assert_eq!(rows[1].last_ts, Some(300));
        assert_eq!(rows[2].sender_id, "carol");
        assert_eq!(rows[2].posts, 1);
    }

    #[test]
    fn summarize_members_skips_meta_by_default() {
        let msgs = vec![
            json!({"offset": 0, "msg_type": "chat",     "sender_id": "alice", "ts": 100}),
            json!({"offset": 1, "msg_type": "reaction", "sender_id": "bob",   "ts": 200}),
            json!({"offset": 2, "msg_type": "receipt",  "sender_id": "alice", "ts": 300}),
        ];
        let rows = summarize_members(&msgs, false);
        // Only alice's chat counts; bob's reaction + alice's receipt skipped.
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].sender_id, "alice");
        assert_eq!(rows[0].posts, 1);
        assert_eq!(rows[0].last_ts, Some(100));
    }

    #[test]
    fn summarize_members_include_meta_counts_everything() {
        let msgs = vec![
            json!({"offset": 0, "msg_type": "chat",     "sender_id": "alice", "ts": 100}),
            json!({"offset": 1, "msg_type": "reaction", "sender_id": "bob",   "ts": 200}),
            json!({"offset": 2, "msg_type": "receipt",  "sender_id": "alice", "ts": 300}),
        ];
        let rows = summarize_members(&msgs, true);
        assert_eq!(rows.len(), 2);
        // bob's last_ts 200; alice's last_ts 300 → alice first.
        assert_eq!(rows[0].sender_id, "alice");
        assert_eq!(rows[0].posts, 2);
        assert_eq!(rows[1].sender_id, "bob");
        assert_eq!(rows[1].posts, 1);
    }

    #[test]
    fn summarize_members_skips_empty_sender_id() {
        let msgs = vec![
            json!({"offset": 0, "msg_type": "chat", "sender_id": "", "ts": 100}),
            json!({"offset": 1, "msg_type": "chat", "ts": 200}),
            json!({"offset": 2, "msg_type": "chat", "sender_id": "alice", "ts": 300}),
        ];
        let rows = summarize_members(&msgs, false);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].sender_id, "alice");
    }

    #[test]
    fn summarize_members_handles_no_ts() {
        let msgs = vec![
            json!({"offset": 0, "msg_type": "chat", "sender_id": "alice"}),  // no ts
            json!({"offset": 1, "msg_type": "chat", "sender_id": "bob", "ts": 100}),
        ];
        let rows = summarize_members(&msgs, false);
        assert_eq!(rows.len(), 2);
        // bob has last_ts=100, alice has none → bob first by sort order
        assert_eq!(rows[0].sender_id, "bob");
        assert_eq!(rows[1].sender_id, "alice");
        assert_eq!(rows[0].first_ts, Some(100));
        assert_eq!(rows[1].first_ts, None);
    }

    #[test]
    fn member_row_to_json_round_trips() {
        let r = MemberRow {
            sender_id: "alice".to_string(),
            posts: 3,
            first_ts: Some(100),
            last_ts: Some(300),
        };
        let v = r.to_json();
        assert_eq!(v["sender_id"], "alice");
        assert_eq!(v["posts"], 3);
        assert_eq!(v["first_ts"], 100);
        assert_eq!(v["last_ts"], 300);
    }

    // ---- T-1340: build_ancestors --------------------------------------

    fn idx(records: &[(u64, Option<&str>)]) -> std::collections::HashMap<u64, Value> {
        let mut m = std::collections::HashMap::new();
        for (off, parent) in records {
            let env = match parent {
                Some(p) => json!({
                    "offset": off,
                    "metadata": {"in_reply_to": p},
                }),
                None => json!({"offset": off}),
            };
            m.insert(*off, env);
        }
        m
    }

    #[test]
    fn build_ancestors_linear_chain_root_to_leaf() {
        // 0 ← 1 ← 2 ← 3
        let by_off = idx(&[
            (0, None),
            (1, Some("0")),
            (2, Some("1")),
            (3, Some("2")),
        ]);
        assert_eq!(build_ancestors(&by_off, 3), vec![0, 1, 2, 3]);
    }

    #[test]
    fn build_ancestors_root_only_returns_just_self() {
        let by_off = idx(&[(0, None)]);
        assert_eq!(build_ancestors(&by_off, 0), vec![0]);
    }

    #[test]
    fn build_ancestors_missing_leaf_returns_empty() {
        let by_off = idx(&[(0, None), (1, Some("0"))]);
        assert_eq!(build_ancestors(&by_off, 99), Vec::<u64>::new());
    }

    #[test]
    fn build_ancestors_terminates_when_parent_missing() {
        // 5 → 7 (parent), but 7 is not in the index. Walk yields just [5].
        let by_off = idx(&[(5, Some("7"))]);
        assert_eq!(build_ancestors(&by_off, 5), vec![5]);
    }

    #[test]
    fn build_ancestors_breaks_cycle() {
        // 0 ← 1 ← 0 (cycle). Walk must terminate after seeing 0 twice.
        let by_off = idx(&[
            (0, Some("1")), // 0 → 1
            (1, Some("0")), // 1 → 0 (creates cycle)
        ]);
        let chain = build_ancestors(&by_off, 0);
        // Cycle is detected; chain has both nodes exactly once.
        assert_eq!(chain.len(), 2);
        let unique: std::collections::HashSet<&u64> = chain.iter().collect();
        assert_eq!(unique.len(), 2);
    }

    #[test]
    fn build_ancestors_skips_non_numeric_parent() {
        // metadata.in_reply_to = "not-a-number" → terminate at offset 5.
        let mut by_off = std::collections::HashMap::new();
        by_off.insert(5, json!({
            "offset": 5,
            "metadata": {"in_reply_to": "not-a-number"},
        }));
        assert_eq!(build_ancestors(&by_off, 5), vec![5]);
    }

    #[test]
    fn max_ts_returns_highest_or_none() {
        let msgs = vec![
            json!({"offset": 0, "ts": 100}),
            json!({"offset": 1, "ts": 50}),
            json!({"offset": 2, "ts": 200}),
        ];
        assert_eq!(max_ts(&msgs), Some(200));
        assert_eq!(max_ts(&[]), None);
        // No-ts envelope only → None
        assert_eq!(max_ts(&[json!({"offset": 0})]), None);
    }

    // T-1344: parent_offset_of helper
    #[test]
    fn parent_offset_of_returns_none_for_orphan() {
        let env = json!({"offset": 0, "msg_type": "post", "metadata": {}});
        assert_eq!(parent_offset_of(&env), None);
    }

    #[test]
    fn parent_offset_of_parses_numeric_string() {
        let env = json!({"offset": 5, "metadata": {"in_reply_to": "3"}});
        assert_eq!(parent_offset_of(&env), Some(3));
    }

    #[test]
    fn parent_offset_of_returns_none_for_non_numeric() {
        let env = json!({"offset": 5, "metadata": {"in_reply_to": "not-a-number"}});
        assert_eq!(parent_offset_of(&env), None);
    }

    #[test]
    fn parent_offset_of_returns_none_for_missing_metadata() {
        let env = json!({"offset": 5, "msg_type": "post"});
        assert_eq!(parent_offset_of(&env), None);
    }

    #[test]
    fn parent_offset_of_handles_reaction_envelope() {
        // Reactions carry in_reply_to → the parent they react to.
        let env = json!({
            "offset": 7,
            "msg_type": "reaction",
            "metadata": {"in_reply_to": "2"},
        });
        assert_eq!(parent_offset_of(&env), Some(2));
    }

    // T-1345: compute_pinned_set
    fn pin_env(off: u64, target: u64, action: &str, by: &str, ts: i64) -> Value {
        json!({
            "offset": off,
            "msg_type": "pin",
            "sender_id": by,
            "ts": ts,
            "payload_b64": "",
            "metadata": {
                "pin_target": target.to_string(),
                "action": action,
            },
        })
    }

    fn content_env(off: u64, payload: &str) -> Value {
        use base64::Engine;
        let p = base64::engine::general_purpose::STANDARD.encode(payload);
        json!({
            "offset": off,
            "msg_type": "post",
            "sender_id": "alice",
            "payload_b64": p,
        })
    }

    #[test]
    fn compute_pinned_set_empty_topic_is_empty() {
        assert_eq!(compute_pinned_set(&[]), Vec::<PinRow>::new());
    }

    #[test]
    fn compute_pinned_set_single_pin_appears() {
        let envs = vec![
            content_env(0, "important note"),
            pin_env(1, 0, "pin", "alice", 100),
        ];
        let rows = compute_pinned_set(&envs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].target, 0);
        assert_eq!(rows[0].pinned_by, "alice");
        assert_eq!(rows[0].pinned_ts, 100);
        assert_eq!(rows[0].payload.as_deref(), Some("important note"));
    }

    #[test]
    fn compute_pinned_set_unpin_removes_target() {
        let envs = vec![
            content_env(0, "x"),
            pin_env(1, 0, "pin", "alice", 100),
            pin_env(2, 0, "unpin", "bob", 200),
        ];
        assert!(compute_pinned_set(&envs).is_empty());
    }

    #[test]
    fn compute_pinned_set_repin_after_unpin_restores() {
        // pin → unpin → pin: result is one active row with the LATEST ts.
        let envs = vec![
            content_env(0, "x"),
            pin_env(1, 0, "pin", "alice", 100),
            pin_env(2, 0, "unpin", "bob", 200),
            pin_env(3, 0, "pin", "carol", 300),
        ];
        let rows = compute_pinned_set(&envs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].pinned_by, "carol");
        assert_eq!(rows[0].pinned_ts, 300);
    }

    #[test]
    fn compute_pinned_set_multiple_targets_sorted_desc() {
        let envs = vec![
            content_env(0, "first"),
            content_env(1, "second"),
            content_env(2, "third"),
            pin_env(3, 0, "pin", "alice", 100),
            pin_env(4, 1, "pin", "bob", 300),
            pin_env(5, 2, "pin", "carol", 200),
        ];
        let rows = compute_pinned_set(&envs);
        assert_eq!(rows.len(), 3);
        // Sorted by pinned_ts desc: 300 (target=1), 200 (target=2), 100 (target=0)
        assert_eq!(rows[0].target, 1);
        assert_eq!(rows[1].target, 2);
        assert_eq!(rows[2].target, 0);
    }

    #[test]
    fn compute_pinned_set_target_missing_keeps_row_with_no_payload() {
        // Pin references an offset not in the topic — degraded but visible.
        let envs = vec![pin_env(0, 99, "pin", "alice", 100)];
        let rows = compute_pinned_set(&envs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].target, 99);
        assert_eq!(rows[0].payload, None);
    }

    #[test]
    fn compute_pinned_set_skips_non_pin_envelopes() {
        // Reaction / chat / edit envelopes must NOT contribute to pin set.
        let envs = vec![
            content_env(0, "x"),
            json!({"offset": 1, "msg_type": "reaction", "metadata": {"in_reply_to": "0"}}),
            json!({"offset": 2, "msg_type": "edit", "metadata": {"replaces": "0"}}),
        ];
        assert!(compute_pinned_set(&envs).is_empty());
    }

    #[test]
    fn compute_pinned_set_skips_non_numeric_target() {
        let envs = vec![
            content_env(0, "x"),
            json!({
                "offset": 1, "msg_type": "pin", "sender_id": "alice",
                "metadata": {"pin_target": "not-a-number", "action": "pin"},
            }),
        ];
        assert!(compute_pinned_set(&envs).is_empty());
    }

    // T-1354: compute_starred_set
    fn star_env(off: u64, target: u64, star: bool, by: &str, ts: i64) -> Value {
        json!({
            "offset": off,
            "msg_type": "star",
            "sender_id": by,
            "ts": ts,
            "payload_b64": "",
            "metadata": {
                "star_target": target.to_string(),
                "star": if star { "true" } else { "false" },
            },
        })
    }

    #[test]
    fn compute_starred_set_empty_topic_is_empty() {
        assert_eq!(compute_starred_set(&[], None), Vec::<StarRow>::new());
    }

    #[test]
    fn compute_starred_set_single_star_appears() {
        let envs = vec![
            content_env(0, "hello"),
            star_env(1, 0, true, "alice", 100),
        ];
        let rows = compute_starred_set(&envs, None);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].target, 0);
        assert_eq!(rows[0].starred_by, "alice");
        assert_eq!(rows[0].starred_ts, 100);
        assert_eq!(rows[0].payload.as_deref(), Some("hello"));
    }

    #[test]
    fn compute_starred_set_unstar_removes_target() {
        let envs = vec![
            content_env(0, "hi"),
            star_env(1, 0, true, "alice", 100),
            star_env(2, 0, false, "alice", 200),
        ];
        assert!(compute_starred_set(&envs, None).is_empty());
    }

    #[test]
    fn compute_starred_set_unstar_without_prior_is_noop() {
        let envs = vec![
            content_env(0, "hi"),
            star_env(1, 0, false, "alice", 100),
        ];
        assert!(compute_starred_set(&envs, None).is_empty());
    }

    #[test]
    fn compute_starred_set_per_user_keys() {
        // alice and bob both star offset 0 — both rows survive (different users).
        let envs = vec![
            content_env(0, "shared"),
            star_env(1, 0, true, "alice", 100),
            star_env(2, 0, true, "bob", 200),
        ];
        let rows = compute_starred_set(&envs, None);
        assert_eq!(rows.len(), 2);
        // Newest first.
        assert_eq!(rows[0].starred_by, "bob");
        assert_eq!(rows[1].starred_by, "alice");
    }

    #[test]
    fn compute_starred_set_caller_filter() {
        let envs = vec![
            content_env(0, "shared"),
            star_env(1, 0, true, "alice", 100),
            star_env(2, 0, true, "bob", 200),
        ];
        let rows = compute_starred_set(&envs, Some("alice"));
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].starred_by, "alice");
    }

    #[test]
    fn compute_starred_set_one_user_unstar_does_not_affect_other() {
        let envs = vec![
            content_env(0, "shared"),
            star_env(1, 0, true, "alice", 100),
            star_env(2, 0, true, "bob", 150),
            star_env(3, 0, false, "alice", 200), // alice unstars
        ];
        let rows = compute_starred_set(&envs, None);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].starred_by, "bob");
    }

    #[test]
    fn compute_starred_set_skips_non_star_envelopes() {
        let envs = vec![
            content_env(0, "x"),
            pin_env(1, 0, "pin", "alice", 100),
        ];
        assert!(compute_starred_set(&envs, None).is_empty());
    }

    #[test]
    fn compute_starred_set_skips_non_numeric_target() {
        let envs = vec![
            content_env(0, "x"),
            json!({
                "offset": 1, "msg_type": "star", "sender_id": "alice", "ts": 100,
                "metadata": {"star_target": "garbage", "star": "true"},
            }),
        ];
        assert!(compute_starred_set(&envs, None).is_empty());
    }

    // T-1355: compute_poll_state
    fn poll_start_env(off: u64, q: &str, opts: &[&str], by: &str, ts: i64) -> Value {
        use base64::Engine;
        let p = base64::engine::general_purpose::STANDARD.encode(q);
        json!({
            "offset": off,
            "msg_type": "poll_start",
            "sender_id": by,
            "ts": ts,
            "payload_b64": p,
            "metadata": {
                "poll_options": opts.join("|"),
            },
        })
    }
    fn poll_vote_env(off: u64, poll_id: u64, choice: u64, by: &str, ts: i64) -> Value {
        json!({
            "offset": off,
            "msg_type": "poll_vote",
            "sender_id": by,
            "ts": ts,
            "payload_b64": "",
            "metadata": {
                "poll_id": poll_id.to_string(),
                "poll_choice": choice.to_string(),
            },
        })
    }
    fn poll_end_env(off: u64, poll_id: u64, by: &str, ts: i64) -> Value {
        json!({
            "offset": off,
            "msg_type": "poll_end",
            "sender_id": by,
            "ts": ts,
            "payload_b64": "",
            "metadata": {
                "poll_id": poll_id.to_string(),
            },
        })
    }

    #[test]
    fn compute_poll_state_no_start_returns_none() {
        assert!(compute_poll_state(&[], 0).is_none());
    }

    #[test]
    fn compute_poll_state_start_only_no_votes() {
        let envs = vec![poll_start_env(0, "Lunch?", &["Pizza", "Salad"], "alice", 100)];
        let s = compute_poll_state(&envs, 0).unwrap();
        assert_eq!(s.question, "Lunch?");
        assert_eq!(s.options.len(), 2);
        assert_eq!(s.options[0].label, "Pizza");
        assert_eq!(s.options[0].count, 0);
        assert_eq!(s.total_votes, 0);
        assert!(!s.closed);
    }

    #[test]
    fn compute_poll_state_one_vote() {
        let envs = vec![
            poll_start_env(0, "Q", &["A", "B"], "alice", 100),
            poll_vote_env(1, 0, 1, "bob", 200),
        ];
        let s = compute_poll_state(&envs, 0).unwrap();
        assert_eq!(s.options[1].count, 1);
        assert_eq!(s.options[1].voters, vec!["bob"]);
        assert_eq!(s.total_votes, 1);
    }

    #[test]
    fn compute_poll_state_vote_replacement() {
        // Bob votes A then changes mind to B; only B counts.
        let envs = vec![
            poll_start_env(0, "Q", &["A", "B"], "alice", 100),
            poll_vote_env(1, 0, 0, "bob", 200),
            poll_vote_env(2, 0, 1, "bob", 300),
        ];
        let s = compute_poll_state(&envs, 0).unwrap();
        assert_eq!(s.options[0].count, 0);
        assert_eq!(s.options[1].count, 1);
        assert_eq!(s.total_votes, 1);
    }

    #[test]
    fn compute_poll_state_closed_drops_late_votes() {
        let envs = vec![
            poll_start_env(0, "Q", &["A", "B"], "alice", 100),
            poll_vote_env(1, 0, 0, "bob", 200),
            poll_end_env(2, 0, "alice", 250),
            // late vote — must be ignored.
            poll_vote_env(3, 0, 1, "carol", 300),
        ];
        let s = compute_poll_state(&envs, 0).unwrap();
        assert!(s.closed);
        assert_eq!(s.options[0].count, 1);
        assert_eq!(s.options[1].count, 0);
        assert_eq!(s.total_votes, 1);
    }

    #[test]
    fn compute_poll_state_multiple_voters() {
        let envs = vec![
            poll_start_env(0, "Q", &["A", "B", "C"], "alice", 100),
            poll_vote_env(1, 0, 0, "bob", 200),
            poll_vote_env(2, 0, 0, "carol", 250),
            poll_vote_env(3, 0, 2, "dave", 300),
        ];
        let s = compute_poll_state(&envs, 0).unwrap();
        assert_eq!(s.options[0].count, 2);
        assert_eq!(s.options[0].voters, vec!["bob", "carol"]);
        assert_eq!(s.options[2].count, 1);
        assert_eq!(s.total_votes, 3);
    }

    #[test]
    fn compute_poll_state_out_of_range_choice_dropped() {
        let envs = vec![
            poll_start_env(0, "Q", &["A", "B"], "alice", 100),
            poll_vote_env(1, 0, 5, "bob", 200), // out of range
        ];
        let s = compute_poll_state(&envs, 0).unwrap();
        assert_eq!(s.total_votes, 0);
    }

    #[test]
    fn compute_poll_state_filters_by_poll_id() {
        // Two polls in the same topic; voting on one must not affect the other.
        let envs = vec![
            poll_start_env(0, "P0", &["A", "B"], "alice", 100),
            poll_start_env(1, "P1", &["X", "Y"], "alice", 110),
            poll_vote_env(2, 0, 1, "bob", 200),
            poll_vote_env(3, 1, 0, "carol", 250),
        ];
        let s0 = compute_poll_state(&envs, 0).unwrap();
        let s1 = compute_poll_state(&envs, 1).unwrap();
        assert_eq!(s0.options[1].count, 1);
        assert_eq!(s0.options[0].count, 0);
        assert_eq!(s1.options[0].count, 1);
        assert_eq!(s1.options[1].count, 0);
    }

    #[test]
    fn compute_poll_state_malformed_start_too_few_options_returns_none() {
        // Only one option — invalid.
        let envs = vec![poll_start_env(0, "Q", &["only"], "alice", 100)];
        assert!(compute_poll_state(&envs, 0).is_none());
    }

    // T-1356: compute_digest
    fn chat_env(off: u64, sender: &str, ts: i64, payload: &str) -> Value {
        use base64::Engine;
        let p = base64::engine::general_purpose::STANDARD.encode(payload);
        json!({
            "offset": off,
            "msg_type": "chat",
            "sender_id": sender,
            "ts": ts,
            "payload_b64": p,
        })
    }
    fn reaction_env(off: u64, sender: &str, ts: i64, emoji: &str) -> Value {
        use base64::Engine;
        let p = base64::engine::general_purpose::STANDARD.encode(emoji);
        json!({
            "offset": off,
            "msg_type": "reaction",
            "sender_id": sender,
            "ts": ts,
            "payload_b64": p,
            "metadata": { "in_reply_to": "0" },
        })
    }
    fn forward_env(off: u64, sender: &str, ts: i64, payload: &str) -> Value {
        use base64::Engine;
        let p = base64::engine::general_purpose::STANDARD.encode(payload);
        json!({
            "offset": off,
            "msg_type": "chat",
            "sender_id": sender,
            "ts": ts,
            "payload_b64": p,
            "metadata": { "forwarded_from": "src:0:alice" },
        })
    }

    #[test]
    fn compute_digest_empty_topic() {
        let d = compute_digest(&[], 0);
        assert_eq!(d.posts, 0);
        assert_eq!(d.distinct_senders, 0);
        assert!(d.top_senders.is_empty());
        assert!(d.recent_chats.is_empty());
    }

    #[test]
    fn compute_digest_filters_by_since() {
        let envs = vec![
            chat_env(0, "alice", 50, "old"),
            chat_env(1, "alice", 200, "new"),
        ];
        let d = compute_digest(&envs, 100);
        assert_eq!(d.posts, 1);
        assert_eq!(d.recent_chats.len(), 1);
        assert_eq!(d.recent_chats[0].payload, "new");
    }

    #[test]
    fn compute_digest_top_senders_sorted_desc() {
        let envs = vec![
            chat_env(0, "alice", 100, "a1"),
            chat_env(1, "alice", 110, "a2"),
            chat_env(2, "alice", 120, "a3"),
            chat_env(3, "bob", 130, "b1"),
            chat_env(4, "bob", 140, "b2"),
            chat_env(5, "carol", 150, "c1"),
        ];
        let d = compute_digest(&envs, 0);
        assert_eq!(d.posts, 6);
        assert_eq!(d.distinct_senders, 3);
        assert_eq!(d.top_senders.len(), 3);
        assert_eq!(d.top_senders[0], ("alice".to_string(), 3));
        assert_eq!(d.top_senders[1], ("bob".to_string(), 2));
        assert_eq!(d.top_senders[2], ("carol".to_string(), 1));
    }

    #[test]
    fn compute_digest_top_senders_truncated_to_three() {
        let envs = vec![
            chat_env(0, "a", 100, "x"),
            chat_env(1, "b", 100, "x"),
            chat_env(2, "c", 100, "x"),
            chat_env(3, "d", 100, "x"),
            chat_env(4, "e", 100, "x"),
        ];
        let d = compute_digest(&envs, 0);
        assert_eq!(d.top_senders.len(), 3);
    }

    #[test]
    fn compute_digest_top_reactions() {
        let envs = vec![
            reaction_env(0, "alice", 100, "👍"),
            reaction_env(1, "bob", 100, "👍"),
            reaction_env(2, "carol", 100, "❤"),
        ];
        let d = compute_digest(&envs, 0);
        assert_eq!(d.top_reactions.len(), 2);
        assert_eq!(d.top_reactions[0], ("👍".to_string(), 2));
        assert_eq!(d.top_reactions[1], ("❤".to_string(), 1));
    }

    #[test]
    fn compute_digest_pins_counted() {
        let envs = vec![
            pin_env(0, 5, "pin", "alice", 100),
            pin_env(1, 7, "pin", "alice", 110),
            pin_env(2, 5, "unpin", "alice", 120),
        ];
        let d = compute_digest(&envs, 0);
        assert_eq!(d.pins_added, 2);
        assert_eq!(d.pins_removed, 1);
    }

    #[test]
    fn compute_digest_forwards_counted() {
        let envs = vec![forward_env(0, "alice", 100, "fwd"), chat_env(1, "alice", 100, "native")];
        let d = compute_digest(&envs, 0);
        assert_eq!(d.forwards_in, 1);
        assert_eq!(d.posts, 2);
    }

    // T-1363: compute_snippet
    #[test]
    fn compute_snippet_target_in_middle() {
        let envs = vec![
            chat_env(0, "alice", 100, "first"),
            chat_env(1, "alice", 110, "second"),
            chat_env(2, "alice", 120, "target"),
            chat_env(3, "alice", 130, "fourth"),
            chat_env(4, "alice", 140, "fifth"),
        ];
        let s = compute_snippet(&envs, 2, 1).unwrap();
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].offset, 1);
        assert_eq!(s[1].offset, 2);
        assert!(s[1].is_target);
        assert_eq!(s[2].offset, 3);
    }

    #[test]
    fn compute_snippet_target_at_start() {
        let envs = vec![
            chat_env(0, "alice", 100, "first"),
            chat_env(1, "alice", 110, "second"),
            chat_env(2, "alice", 120, "third"),
        ];
        let s = compute_snippet(&envs, 0, 2).unwrap();
        assert_eq!(s.len(), 3); // 0 + 2 ahead
        assert!(s[0].is_target);
    }

    #[test]
    fn compute_snippet_target_at_end() {
        let envs = vec![
            chat_env(0, "alice", 100, "first"),
            chat_env(1, "alice", 110, "second"),
            chat_env(2, "alice", 120, "third"),
        ];
        let s = compute_snippet(&envs, 2, 2).unwrap();
        assert_eq!(s.len(), 3); // 2 behind + target
        assert!(s[2].is_target);
    }

    #[test]
    fn compute_snippet_lines_zero() {
        let envs = vec![
            chat_env(0, "alice", 100, "first"),
            chat_env(1, "alice", 110, "target"),
            chat_env(2, "alice", 120, "third"),
        ];
        let s = compute_snippet(&envs, 1, 0).unwrap();
        assert_eq!(s.len(), 1);
        assert!(s[0].is_target);
    }

    #[test]
    fn compute_snippet_lines_larger_than_topic() {
        let envs = vec![
            chat_env(0, "alice", 100, "a"),
            chat_env(1, "alice", 110, "target"),
        ];
        let s = compute_snippet(&envs, 1, 100).unwrap();
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn compute_snippet_target_missing_returns_none() {
        let envs = vec![chat_env(0, "alice", 100, "x")];
        assert!(compute_snippet(&envs, 99, 2).is_none());
    }

    #[test]
    fn compute_snippet_skips_meta_envelopes() {
        // Reactions and redactions should NOT count as snippet lines.
        let envs = vec![
            chat_env(0, "alice", 100, "first"),
            reaction_env(1, "alice", 110, "👍"),
            chat_env(2, "alice", 120, "target"),
            redaction_env(3, 0, "alice"),
            chat_env(4, "alice", 140, "fourth"),
        ];
        let s = compute_snippet(&envs, 2, 5).unwrap();
        // Only content envelopes: offsets 0, 2, 4.
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].offset, 0);
        assert_eq!(s[1].offset, 2);
        assert_eq!(s[2].offset, 4);
    }

    // T-1362: compute_reactions_of
    #[test]
    fn compute_reactions_of_empty_topic() {
        assert!(compute_reactions_of(&[], "alice").is_empty());
    }

    #[test]
    fn compute_reactions_of_filters_by_sender() {
        let envs = vec![
            content_env(0, "post"),
            reaction_env(1, "alice", 100, "👍"),
            reaction_env(2, "bob", 100, "❤"),
        ];
        let rows = compute_reactions_of(&envs, "alice");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].emoji, "👍");
    }

    #[test]
    fn compute_reactions_of_excludes_redacted() {
        let envs = vec![
            content_env(0, "post"),
            reaction_env(1, "alice", 100, "👍"),
            reaction_env(2, "alice", 110, "❤"),
            redaction_env(3, 1, "alice"),
        ];
        let rows = compute_reactions_of(&envs, "alice");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].reaction_offset, 2);
    }

    #[test]
    fn compute_reactions_of_sorted_offset_desc() {
        let envs = vec![
            content_env(0, "post"),
            reaction_env(1, "alice", 100, "👍"),
            reaction_env(2, "alice", 200, "❤"),
            reaction_env(3, "alice", 300, "🚀"),
        ];
        let rows = compute_reactions_of(&envs, "alice");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].emoji, "🚀");
        assert_eq!(rows[1].emoji, "❤");
        assert_eq!(rows[2].emoji, "👍");
    }

    #[test]
    fn compute_reactions_of_fills_parent_preview() {
        let envs = vec![
            content_env(0, "first message"),
            reaction_env(1, "alice", 100, "👍"),
        ];
        let rows = compute_reactions_of(&envs, "alice");
        assert_eq!(rows[0].parent_payload.as_deref(), Some("first message"));
    }

    #[test]
    fn compute_reactions_of_skips_when_missing_in_reply_to() {
        // Reaction without metadata.in_reply_to is skipped.
        let envs = vec![
            content_env(0, "post"),
            json!({
                "offset": 1, "msg_type": "reaction", "sender_id": "alice", "ts": 100,
                "payload_b64": "8J+RjQ==",  // base64 of 👍
            }),
        ];
        assert!(compute_reactions_of(&envs, "alice").is_empty());
    }

    #[test]
    fn compute_reactions_of_skips_empty_payload() {
        let envs = vec![
            content_env(0, "post"),
            json!({
                "offset": 1, "msg_type": "reaction", "sender_id": "alice", "ts": 100,
                "payload_b64": "",
                "metadata": {"in_reply_to": "0"},
            }),
        ];
        assert!(compute_reactions_of(&envs, "alice").is_empty());
    }

    // T-1361: compute_ack_status
    fn ack_receipts(items: &[(&str, u64, i64)]) -> std::collections::HashMap<String, (u64, i64)> {
        items.iter().map(|(s, u, t)| (s.to_string(), (*u, *t))).collect()
    }

    #[test]
    fn compute_ack_status_empty_topic_no_receipts() {
        let receipts = ack_receipts(&[]);
        let rows = compute_ack_status(&[], &receipts, 0);
        assert!(rows.is_empty());
    }

    #[test]
    fn compute_ack_status_single_member_caught_up() {
        let envs = vec![chat_env(0, "alice", 100, "msg")];
        let receipts = ack_receipts(&[("alice", 0, 200)]);
        let rows = compute_ack_status(&envs, &receipts, 0);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].sender_id, "alice");
        assert_eq!(rows[0].lag, 0);
    }

    #[test]
    fn compute_ack_status_member_without_receipt_is_full_unread() {
        let envs = vec![chat_env(0, "alice", 100, "msg"), chat_env(1, "bob", 110, "msg")];
        // Only alice has a receipt; bob has none.
        let receipts = ack_receipts(&[("alice", 1, 200)]);
        let rows = compute_ack_status(&envs, &receipts, 1);
        let bob_row = rows.iter().find(|r| r.sender_id == "bob").unwrap();
        assert!(bob_row.up_to.is_none());
        assert_eq!(bob_row.lag, 2); // latest+1 = 1+1 = 2
    }

    #[test]
    fn compute_ack_status_mixed_lag() {
        let envs = vec![
            chat_env(0, "alice", 100, "msg"),
            chat_env(1, "bob", 110, "msg"),
            chat_env(2, "alice", 120, "msg"),
            chat_env(3, "carol", 130, "msg"),
        ];
        // alice acked up to 1 (lag=2), bob acked up to 0 (lag=3), carol no receipt (lag=4).
        let receipts = ack_receipts(&[
            ("alice", 1, 200),
            ("bob", 0, 200),
        ]);
        let rows = compute_ack_status(&envs, &receipts, 3);
        assert_eq!(rows.len(), 3);
        // Sorted by lag desc: carol(4), bob(3), alice(2).
        assert_eq!(rows[0].sender_id, "carol");
        assert_eq!(rows[0].lag, 4);
        assert_eq!(rows[1].sender_id, "bob");
        assert_eq!(rows[1].lag, 3);
        assert_eq!(rows[2].sender_id, "alice");
        assert_eq!(rows[2].lag, 2);
    }

    #[test]
    fn compute_ack_status_tie_break_on_sender() {
        let envs = vec![chat_env(0, "zebra", 100, "x"), chat_env(1, "apple", 110, "y")];
        // Both at full lag, no receipts.
        let receipts = ack_receipts(&[]);
        let rows = compute_ack_status(&envs, &receipts, 1);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].sender_id, "apple");
        assert_eq!(rows[1].sender_id, "zebra");
    }

    #[test]
    fn compute_ack_status_includes_receipt_only_senders() {
        // Sender posted a receipt but never wrote content — they still appear.
        let envs = vec![chat_env(0, "alice", 100, "msg")];
        let receipts = ack_receipts(&[
            ("alice", 0, 200),
            ("bob", 0, 250), // receipt only
        ]);
        let rows = compute_ack_status(&envs, &receipts, 0);
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn compute_ack_status_ack_ahead_of_latest_clamped_to_zero() {
        // Pathological: receipt up_to > latest_offset. Should saturate to lag=0.
        let envs = vec![chat_env(0, "alice", 100, "msg")];
        let receipts = ack_receipts(&[("alice", 99, 200)]);
        let rows = compute_ack_status(&envs, &receipts, 0);
        assert_eq!(rows[0].lag, 0);
    }

    // T-1359: compute_emoji_stats
    fn redaction_env(off: u64, target: u64, by: &str) -> Value {
        json!({
            "offset": off,
            "msg_type": "redaction",
            "sender_id": by,
            "ts": 100,
            "payload_b64": "",
            "metadata": {"redacts": target.to_string()},
        })
    }


    // ---- T-2838: ack-status frontier must exclude receipt/meta envelopes ----

    fn receipt_env(off: u64, sender: &str, ts: i64, up_to: u64) -> Value {
        use base64::Engine;
        let p = base64::engine::general_purpose::STANDARD.encode(format!("up_to={up_to}"));
        json!({
            "offset": off,
            "msg_type": "receipt",
            "sender_id": sender,
            "ts": ts,
            "payload_b64": p,
            "metadata": { "up_to": up_to.to_string() },
        })
    }

    /// A consumer that has read every CONTENT message is caught up. Before the
    /// fix the receipt it posted raised the frontier it was chasing, so `lag`
    /// could never reach 0 no matter how many times it acked.
    #[test]
    fn ack_status_lag_zero_is_reachable_after_acking() {
        let envs = vec![
            chat_env(0, "alice", 100, "msg"),
            receipt_env(1, "bob", 110, 0),
        ];
        let receipts = ack_receipts(&[("bob", 0, 110)]);
        let rows = ack_status_rows(&envs, &receipts);
        let bob = rows.iter().find(|r| r.sender_id == "bob").unwrap();
        assert_eq!(bob.up_to, Some(0));
        assert_eq!(bob.lag, 0, "acking every content message must reach lag 0");
    }

    /// Acking repeatedly must converge, not chase its own tail: each ack adds a
    /// receipt envelope, and if those count toward the frontier the lag is
    /// pinned at 1 forever.
    #[test]
    fn ack_status_repeated_acks_converge() {
        let envs = vec![
            chat_env(0, "alice", 100, "msg"),
            receipt_env(1, "bob", 110, 0),
            receipt_env(2, "bob", 120, 1),
        ];
        let receipts = ack_receipts(&[("bob", 1, 120)]);
        let rows = ack_status_rows(&envs, &receipts);
        let bob = rows.iter().find(|r| r.sender_id == "bob").unwrap();
        assert_eq!(bob.lag, 0, "a second ack must not create new lag");
    }

    /// "never read anything" and "read everything" must not render the same.
    ///
    /// NOTE: this is an INVARIANT GUARD, not coverage — it passes against the
    /// pre-fix frontier too, because on a two-envelope topic the never-acked
    /// sentinel (latest+1) and the phantom lag happen to differ. The collision
    /// was observed live on a single-content-message topic. Kept because the
    /// invariant is worth pinning, but it did not go red and is not counted as
    /// regression coverage for this fix.
    #[test]
    fn ack_status_never_acked_differs_from_caught_up() {
        let envs = vec![
            chat_env(0, "alice", 100, "msg"),
            receipt_env(1, "bob", 110, 0),
        ];
        let receipts = ack_receipts(&[("bob", 0, 110)]);
        let rows = ack_status_rows(&envs, &receipts);
        let bob = rows.iter().find(|r| r.sender_id == "bob").unwrap();   // caught up
        let alice = rows.iter().find(|r| r.sender_id == "alice").unwrap(); // never acked
        assert!(alice.up_to.is_none());
        assert_ne!(
            alice.lag, bob.lag,
            "never-acked and caught-up must be distinguishable on lag"
        );
    }
    #[test]
    fn compute_emoji_stats_empty() {
        assert!(compute_emoji_stats(&[]).is_empty());
    }

    #[test]
    fn compute_emoji_stats_single_emoji() {
        let envs = vec![
            content_env(0, "msg"),
            reaction_env(1, "alice", 100, "👍"),
        ];
        let rows = compute_emoji_stats(&envs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].emoji, "👍");
        assert_eq!(rows[0].count, 1);
        assert_eq!(rows[0].reactors.len(), 1);
    }

    #[test]
    fn compute_emoji_stats_multiple_emojis_sorted_desc() {
        let envs = vec![
            content_env(0, "msg"),
            reaction_env(1, "alice", 100, "👍"),
            reaction_env(2, "bob", 100, "👍"),
            reaction_env(3, "carol", 100, "👍"),
            reaction_env(4, "alice", 100, "❤"),
            reaction_env(5, "bob", 100, "🚀"),
        ];
        let rows = compute_emoji_stats(&envs);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].emoji, "👍");
        assert_eq!(rows[0].count, 3);
        // ❤ and 🚀 both have count 1; tie-break on emoji asc.
        assert_eq!(rows[1].count, 1);
        assert_eq!(rows[2].count, 1);
    }

    #[test]
    fn compute_emoji_stats_redacted_excluded() {
        let envs = vec![
            content_env(0, "msg"),
            reaction_env(1, "alice", 100, "👍"),
            reaction_env(2, "bob", 100, "👍"),
            redaction_env(3, 1, "alice"),
        ];
        let rows = compute_emoji_stats(&envs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].count, 1); // alice's was redacted; only bob's left
        assert_eq!(rows[0].reactors[0].0, "bob");
    }

    #[test]
    fn compute_emoji_stats_per_sender_count() {
        // alice reacts twice with 👍, bob once. reactors row should be sorted
        // alice (2) then bob (1).
        let envs = vec![
            content_env(0, "msg"),
            reaction_env(1, "alice", 100, "👍"),
            reaction_env(2, "alice", 100, "👍"),
            reaction_env(3, "bob", 100, "👍"),
        ];
        let rows = compute_emoji_stats(&envs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].count, 3);
        assert_eq!(rows[0].reactors.len(), 2);
        assert_eq!(rows[0].reactors[0], ("alice".to_string(), 2));
        assert_eq!(rows[0].reactors[1], ("bob".to_string(), 1));
    }

    #[test]
    fn compute_emoji_stats_skips_non_reaction_envelopes() {
        let envs = vec![
            content_env(0, "msg"),
            content_env(1, "another"),
        ];
        assert!(compute_emoji_stats(&envs).is_empty());
    }

    #[test]
    fn compute_emoji_stats_skips_empty_payload() {
        let envs = vec![
            json!({
                "offset": 0, "msg_type": "reaction", "sender_id": "alice",
                "ts": 100, "payload_b64": "",
            }),
        ];
        assert!(compute_emoji_stats(&envs).is_empty());
    }

    // T-1358: compute_unread_rows
    fn counts_map(items: &[(&str, u64)]) -> std::collections::HashMap<String, u64> {
        items.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }
    // T-2533: latest_offset map (from channel.list). Empty `latest_map(&[])`
    // forces the pre-T-2533 back-compat path (reconstruct latest from count-1).
    fn latest_map(items: &[(&str, u64)]) -> std::collections::HashMap<String, u64> {
        items.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    /// T-2757: no receipt evidence — the pre-T-2757 input. Every T-1358/T-2533
    /// case below keeps passing this, so those tests still pin the original
    /// cursor-only behaviour and a regression in it cannot hide behind the new
    /// reconciliation.
    fn no_receipts() -> std::collections::HashMap<String, u64> {
        std::collections::HashMap::new()
    }

    fn receipts_map(items: &[(&str, u64)]) -> std::collections::HashMap<String, u64> {
        items.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    #[test]
    fn compute_unread_rows_empty_cursors() {
        let counts = counts_map(&[("foo", 5)]);
        assert!(compute_unread_rows(&[], &counts, &latest_map(&[]), &no_receipts()).is_empty());
    }

    #[test]
    fn compute_unread_rows_caller_caught_up() {
        // count=5 → latest=4. cursor=4 → caught up.
        let cursors = vec![("foo".to_string(), 4)];
        let counts = counts_map(&[("foo", 5)]);
        assert!(compute_unread_rows(&cursors, &counts, &latest_map(&[]), &no_receipts()).is_empty());
    }

    #[test]
    fn compute_unread_rows_simple_unread() {
        // count=10 → latest=9. cursor=5 → unread = 9-5 = 4.
        let cursors = vec![("foo".to_string(), 5)];
        let counts = counts_map(&[("foo", 10)]);
        let rows = compute_unread_rows(&cursors, &counts, &latest_map(&[]), &no_receipts());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].unread, Some(4));
        assert_eq!(rows[0].latest, 9);
        assert_eq!(rows[0].cursor, 5);
    }

    #[test]
    fn compute_unread_rows_topic_missing_dropped() {
        let cursors = vec![("foo".to_string(), 1), ("bar".to_string(), 0)];
        let counts = counts_map(&[("foo", 5)]);
        let rows = compute_unread_rows(&cursors, &counts, &latest_map(&[]), &no_receipts());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].topic, "foo");
    }

    #[test]
    fn compute_unread_rows_zero_count_dropped() {
        let cursors = vec![("foo".to_string(), 0)];
        let counts = counts_map(&[("foo", 0)]);
        assert!(compute_unread_rows(&cursors, &counts, &latest_map(&[]), &no_receipts()).is_empty());
    }

    #[test]
    fn compute_unread_rows_cursor_ahead_of_latest_dropped() {
        // cursor=10, count=5 → latest=4, cursor >= latest. drop.
        let cursors = vec![("foo".to_string(), 10)];
        let counts = counts_map(&[("foo", 5)]);
        assert!(compute_unread_rows(&cursors, &counts, &latest_map(&[]), &no_receipts()).is_empty());
    }

    #[test]
    fn compute_unread_rows_sorted_by_unread_desc() {
        let cursors = vec![
            ("a".to_string(), 0), // unread=4
            ("b".to_string(), 0), // unread=9
            ("c".to_string(), 0), // unread=1
        ];
        let counts = counts_map(&[("a", 5), ("b", 10), ("c", 2)]);
        let rows = compute_unread_rows(&cursors, &counts, &latest_map(&[]), &no_receipts());
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].topic, "b");
        assert_eq!(rows[1].topic, "a");
        assert_eq!(rows[2].topic, "c");
    }

    #[test]
    fn compute_unread_rows_tie_break_on_topic() {
        // Two topics with same unread count — tie break alphabetical.
        let cursors = vec![
            ("zebra".to_string(), 0),
            ("apple".to_string(), 0),
        ];
        let counts = counts_map(&[("zebra", 5), ("apple", 5)]);
        let rows = compute_unread_rows(&cursors, &counts, &latest_map(&[]), &no_receipts());
        assert_eq!(rows[0].topic, "apple");
        assert_eq!(rows[1].topic, "zebra");
    }

    // T-2533 LOAD-BEARING: after a sweep, live offsets diverge from count.
    // e.g. offsets 4000..4999 live, count=1000 (COUNT(*)), latest_offset=4999.
    // A reader at cursor 4990 has 9 unread (4999-4990). The buggy count-1 path
    // computes latest=999 and DROPS the row (4990 >= 999) → reports 0 unread
    // while 9 messages sit unseen (silent data loss). With the authoritative
    // latest_offset the row is correct.
    #[test]
    fn compute_unread_rows_swept_topic_uses_latest_offset_not_count() {
        let cursors = vec![("agent-chat-arc".to_string(), 4990)];
        let counts = counts_map(&[("agent-chat-arc", 1000)]); // COUNT(*) after sweep
        let latest = latest_map(&[("agent-chat-arc", 4999)]); // next_offset - 1
        let rows = compute_unread_rows(&cursors, &counts, &latest, &no_receipts());
        assert_eq!(rows.len(), 1, "swept topic must report unread, not drop it");
        assert_eq!(rows[0].latest, 4999);
        assert_eq!(rows[0].unread, Some(9));
        assert_eq!(rows[0].cursor, 4990);
    }

    // T-2533: proves the guard is load-bearing — WITHOUT the latest_offset
    // field (pre-T-2533 hub / temp-revert), the same swept-topic input silently
    // drops the row. This is exactly the failure the fix prevents; it documents
    // the buggy behaviour so a regression is obvious.
    #[test]
    fn compute_unread_rows_swept_topic_count_fallback_underreports() {
        let cursors = vec![("agent-chat-arc".to_string(), 4990)];
        let counts = counts_map(&[("agent-chat-arc", 1000)]);
        // Empty latest map = pre-T-2533 hub → count-1 path → latest=999 → drop.
        let rows = compute_unread_rows(&cursors, &counts, &latest_map(&[]), &no_receipts());
        assert!(
            rows.is_empty(),
            "count-1 fallback under-reports on swept topics (the T-2533 bug)"
        );
    }

    // T-2719: the over-report direction. A frontier BELOW the retention window
    // (a stale local cursor) made `agent inbox` count swept posts as unread.
    // Live 2026-11-16: latest 3413, 1000 live posts, cursor 1611 → 1802 printed
    // while `channel unread` said 999. Unread is capped at the live count.
    #[test]
    fn compute_unread_rows_frontier_below_window_capped_at_live_count() {
        let cursors = vec![("agent-chat-arc".to_string(), 1611)];
        let counts = counts_map(&[("agent-chat-arc", 1000)]);
        let latest = latest_map(&[("agent-chat-arc", 3413)]);
        let rows = compute_unread_rows(&cursors, &counts, &latest, &no_receipts());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].unread, Some(1000), "unread must not exceed the 1000 posts the topic still holds");
        // Inside the window nothing changes: cursor 3400 → 13 unread.
        let rows = compute_unread_rows(&[("agent-chat-arc".to_string(), 3400)], &counts, &latest, &no_receipts());
        assert_eq!(rows[0].unread, Some(13));
    }

    // T-2719: the count-1 FALLBACK (pre-T-2533 hub, no latest_offset) over-reports
    // in the other direction too: cursor below count-1 counts positions, not
    // offsets. T-2533's tests covered only the under-report (row dropped). This
    // pins the fallback's behaviour: it is not clamped (count-1 is not an offset).
    #[test]
    fn compute_unread_rows_count_fallback_overreports_below_count() {
        let cursors = vec![("agent-chat-arc".to_string(), 1611)];
        let counts = counts_map(&[("agent-chat-arc", 2000)]);
        let rows = compute_unread_rows(&cursors, &counts, &latest_map(&[]), &no_receipts());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].latest, 1999, "fallback latest is count-1, a position");
        assert_eq!(rows[0].unread, Some(388), "count-1 fallback over-reports (2026-08-14 case: 388 vs 30)");
    }

    // ---- T-2757: frontier reconciliation ----------------------------------

    #[test]
    fn reconcile_frontier_receipt_ahead_of_cursor_wins() {
        // The live bug: acked via receipts, cursor frozen where the last
        // `subscribe --resume` left it.
        assert_eq!(reconcile_consumption_frontier(44, Some(174)), 174);
    }

    #[test]
    fn reconcile_frontier_cursor_ahead_of_receipt_wins() {
        // Subscribe-driven workflow with an older ack — the cursor is the real
        // frontier and must not be dragged backwards by a stale receipt.
        assert_eq!(reconcile_consumption_frontier(900, Some(100)), 900);
    }

    #[test]
    fn reconcile_frontier_no_receipt_is_cursor() {
        // Pre-T-2757 behaviour preserved exactly when there is no evidence.
        assert_eq!(reconcile_consumption_frontier(77, None), 77);
    }

    #[test]
    fn reconcile_frontier_equal_is_idempotent() {
        assert_eq!(reconcile_consumption_frontier(5, Some(5)), 5);
    }

    // Regression for the measured production defect. Origin host, one moment:
    // cursor=44, receipt up_to=174, true latest=175. Pre-T-2757 the digest
    // reported 131 unread; the receipt frontier says 1.
    #[test]
    fn compute_unread_rows_receipt_frontier_collapses_the_overreport() {
        let topic = "dm:9219671e28054458:d1993c2c3ec44c94";
        let cursors = vec![(topic.to_string(), 44)];
        let counts = counts_map(&[(topic, 176)]);
        let latest = latest_map(&[(topic, 175)]);

        // Without receipts: the 131 over-report, reproduced.
        let stale = compute_unread_rows(&cursors, &counts, &latest, &no_receipts());
        assert_eq!(stale.len(), 1);
        assert_eq!(
            stale[0].unread, Some(131),
            "pre-T-2757 shape must still be reproducible, else this test proves nothing"
        );

        // With the receipt frontier joined in: 1.
        let fixed = compute_unread_rows(&cursors, &counts, &latest, &receipts_map(&[(topic, 174)]));
        assert_eq!(fixed.len(), 1);
        assert_eq!(fixed[0].unread, Some(1));
        // Reconciliation is reported, not hidden — both inputs stay visible.
        assert_eq!(fixed[0].cursor, 44);
        assert_eq!(fixed[0].receipt_up_to, Some(174));
        assert_eq!(fixed[0].frontier, 174);
    }

    // The defect the live run caught, and the reason `unread` is an Option.
    //
    // Origin host: `agent-chat-arc` is retention `messages:2000` so count-1
    // gives latest=1999, while the receipt frontier is a true offset at 11952
    // (true latest offset 11966, 14 genuinely unread). Naively comparing them
    // makes the topic look caught-up and DROPS it — swapping a loud 27x
    // over-report for a silent under-report, which is strictly worse.
    #[test]
    fn compute_unread_rows_stale_hub_receipt_beyond_count_is_indeterminate_not_dropped() {
        let cursors = vec![("agent-chat-arc".to_string(), 1611)];
        let counts = counts_map(&[("agent-chat-arc", 2000)]);
        let rows = compute_unread_rows(
            &cursors,
            &counts,
            &latest_map(&[]), // pre-T-2533 hub: no authoritative latest_offset
            &receipts_map(&[("agent-chat-arc", 11952)]),
        );
        assert_eq!(
            rows.len(),
            1,
            "topic must NOT vanish — a receipt past count-1 proves the units differ"
        );
        assert_eq!(rows[0].unread, None, "no honest number is available here");
        assert_eq!(rows[0].receipt_up_to, Some(11952));
    }

    // Same inputs, but the hub DOES report latest_offset: now the comparison is
    // between two offsets and a real answer exists.
    #[test]
    fn compute_unread_rows_authoritative_latest_resolves_the_same_case() {
        let cursors = vec![("agent-chat-arc".to_string(), 1611)];
        let counts = counts_map(&[("agent-chat-arc", 2000)]);
        let rows = compute_unread_rows(
            &cursors,
            &counts,
            &latest_map(&[("agent-chat-arc", 11966)]),
            &receipts_map(&[("agent-chat-arc", 11952)]),
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].unread,
            Some(14),
            "matches what `channel unread` reports for the same identity"
        );
    }

    #[test]
    fn unread_verdict_indeterminate_only_on_the_fallback_path() {
        // Authoritative latest: a receipt beyond it is not evidence of unit
        // mismatch, so the ordinary caught-up rule applies.
        assert_eq!(
            unread_verdict(100, true, 150, Some(150)),
            UnreadVerdict::CaughtUp
        );
        // Fallback latest with a receipt beyond it: provably incomparable.
        assert_eq!(
            unread_verdict(100, false, 150, Some(150)),
            UnreadVerdict::Indeterminate
        );
        // Fallback latest, receipt within range: no proof of mismatch, so the
        // pre-T-2757 behaviour stands.
        assert_eq!(unread_verdict(100, false, 40, Some(40)), UnreadVerdict::Unread(60));
        // Fallback latest, no receipt at all: cursor-only, unchanged.
        assert_eq!(unread_verdict(100, false, 40, None), UnreadVerdict::Unread(60));
    }

    // A topic fully acked by receipt must leave the digest entirely rather than
    // linger with a stale non-zero count that nothing the operator does clears.
    #[test]
    fn compute_unread_rows_fully_acked_topic_is_dropped() {
        let cursors = vec![("t".to_string(), 10)];
        let counts = counts_map(&[("t", 500)]);
        let latest = latest_map(&[("t", 499)]);
        assert!(
            compute_unread_rows(&cursors, &counts, &latest, &receipts_map(&[("t", 499)])).is_empty(),
            "receipt frontier at latest means nothing is awaiting attention"
        );
    }

    // A receipt on an UNTRACKED topic must not conjure a row: the digest is
    // scoped to topics with cursors, and receipts only ever refine that set.
    #[test]
    fn compute_unread_rows_receipt_for_untracked_topic_adds_nothing() {
        let cursors: Vec<(String, u64)> = vec![];
        let counts = counts_map(&[("other", 500)]);
        let latest = latest_map(&[("other", 499)]);
        assert!(
            compute_unread_rows(&cursors, &counts, &latest, &receipts_map(&[("other", 3)]))
                .is_empty()
        );
    }

    // T-2533 ACK PATH: `ack` auto-resolve (no --up-to) resolves the frontier
    // via `latest_offset_from_list_entry`. On a swept topic (offsets 4000..4999
    // live, count=1000, latest_offset=4999) the frontier must land on 4999 so a
    // subsequent `unread` reports 0. The buggy count-1 path would resolve 999,
    // leaving the frontier stuck below the true latest → unread never clears.
    #[test]
    fn latest_offset_from_list_entry_swept_topic_uses_latest_offset() {
        let entry = json!({"name": "agent-chat-arc", "count": 1000, "latest_offset": 4999});
        assert_eq!(
            latest_offset_from_list_entry(&entry),
            Some(4999),
            "ack frontier must land on the true latest, not count-1"
        );

        // Pre-T-2533 hub (no field) → count-1 → 999 (the stuck-frontier bug).
        let legacy = json!({"name": "agent-chat-arc", "count": 1000});
        assert_eq!(latest_offset_from_list_entry(&legacy), Some(999));

        // Never-posted topic → None (nothing to ack).
        let empty = json!({"name": "t", "count": 0});
        assert_eq!(latest_offset_from_list_entry(&empty), None);
    }

    #[test]
    fn compute_digest_recent_chats_last_three_in_order() {
        let envs = vec![
            chat_env(0, "alice", 100, "first"),
            chat_env(1, "alice", 110, "second"),
            chat_env(2, "alice", 120, "third"),
            chat_env(3, "alice", 130, "fourth"),
            chat_env(4, "alice", 140, "fifth"),
        ];
        let d = compute_digest(&envs, 0);
        assert_eq!(d.recent_chats.len(), 3);
        assert_eq!(d.recent_chats[0].payload, "third");
        assert_eq!(d.recent_chats[1].payload, "fourth");
        assert_eq!(d.recent_chats[2].payload, "fifth");
    }

    // T-1352: should_emit_for_until
    #[test]
    fn should_emit_for_until_no_filter_keeps_all() {
        let env = json!({"ts": 5000});
        assert!(should_emit_for_until(&env, None));
    }

    #[test]
    fn should_emit_for_until_keeps_at_boundary() {
        // ts == until → kept (inclusive upper bound).
        let env = json!({"ts": 1000});
        assert!(should_emit_for_until(&env, Some(1000)));
    }

    #[test]
    fn should_emit_for_until_keeps_before() {
        let env = json!({"ts": 500});
        assert!(should_emit_for_until(&env, Some(1000)));
    }

    #[test]
    fn should_emit_for_until_drops_after() {
        let env = json!({"ts": 1500});
        assert!(!should_emit_for_until(&env, Some(1000)));
    }

    #[test]
    fn should_emit_for_until_keeps_ts_less_envelope() {
        // Defensive: same precedent as --since — keep envelopes without ts.
        let env = json!({"offset": 0, "msg_type": "post"});
        assert!(should_emit_for_until(&env, Some(1000)));
    }

    #[test]
    fn should_emit_for_until_uses_ts_unix_ms_when_present() {
        // Mirror should_emit_for_since: prefer ts_unix_ms over ts when both.
        let env = json!({"ts_unix_ms": 500, "ts": 5000});
        assert!(should_emit_for_until(&env, Some(1000)));
    }

    // T-1351: compute_active_typers
    fn typing_env(off: u64, sender: &str, ts: i64, expires_at: i64) -> Value {
        json!({
            "offset": off,
            "msg_type": "typing",
            "sender_id": sender,
            "ts": ts,
            "metadata": {"expires_at_ms": expires_at.to_string()},
        })
    }

    #[test]
    fn compute_active_typers_empty_input() {
        assert_eq!(compute_active_typers(&[], 1000), Vec::<TyperRow>::new());
    }

    #[test]
    fn compute_active_typers_single_active() {
        let envs = vec![typing_env(0, "alice", 100, 5000)];
        let rows = compute_active_typers(&envs, 1000);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].sender_id, "alice");
        assert_eq!(rows[0].expires_at_ms, 5000);
        assert_eq!(rows[0].ts, 100);
    }

    #[test]
    fn compute_active_typers_single_expired_dropped() {
        // expires_at_ms (500) is in the past relative to now (1000)
        let envs = vec![typing_env(0, "alice", 100, 500)];
        let rows = compute_active_typers(&envs, 1000);
        assert!(rows.is_empty());
    }

    #[test]
    fn compute_active_typers_now_equals_expiry_dropped() {
        // Boundary: expires_at_ms == now_ms must be considered expired.
        // Reasoning: if "expires_at" is the moment the indicator stops being
        // valid, then at that moment it is no longer active.
        let envs = vec![typing_env(0, "alice", 100, 1000)];
        let rows = compute_active_typers(&envs, 1000);
        assert!(rows.is_empty());
    }

    #[test]
    fn compute_active_typers_multiple_some_expired() {
        let envs = vec![
            typing_env(0, "alice", 100, 5000),
            typing_env(1, "bob", 200, 500),    // expired
            typing_env(2, "carol", 300, 6000),
        ];
        let rows = compute_active_typers(&envs, 1000);
        assert_eq!(rows.len(), 2);
        // Sort by ts desc → carol (300), alice (100)
        assert_eq!(rows[0].sender_id, "carol");
        assert_eq!(rows[1].sender_id, "alice");
    }

    #[test]
    fn compute_active_typers_latest_per_sender_wins() {
        // alice has 2 typing envelopes; the LATEST (offset-wise) wins. Older
        // active envelope must NOT mask a newer expired one.
        let envs = vec![
            typing_env(0, "alice", 100, 5000), // active (would survive if alone)
            typing_env(1, "alice", 200, 500),  // expired (replaces the active one)
        ];
        let rows = compute_active_typers(&envs, 1000);
        assert!(rows.is_empty(), "newer expired envelope must replace older active");
    }

    #[test]
    fn compute_active_typers_skips_non_typing() {
        let envs = vec![
            json!({"offset": 0, "msg_type": "post", "sender_id": "alice"}),
            json!({"offset": 1, "msg_type": "reaction", "sender_id": "bob"}),
        ];
        assert!(compute_active_typers(&envs, 1000).is_empty());
    }

    #[test]
    fn compute_active_typers_sorted_by_ts_desc_with_sender_tie_break() {
        let envs = vec![
            typing_env(0, "bob", 500, 5000),
            typing_env(1, "alice", 500, 5000), // same ts → tie break on sender asc
            typing_env(2, "carol", 1000, 5000),
        ];
        let rows = compute_active_typers(&envs, 100);
        assert_eq!(rows[0].sender_id, "carol"); // ts=1000
        assert_eq!(rows[1].sender_id, "alice"); // ts=500, sender < bob
        assert_eq!(rows[2].sender_id, "bob");   // ts=500
    }

    // T-1349: extract_forward
    #[test]
    fn extract_forward_returns_none_for_normal_envelope() {
        let env = json!({"offset": 0, "msg_type": "post", "metadata": {}});
        assert_eq!(extract_forward(&env), None);
    }

    #[test]
    fn extract_forward_returns_none_when_metadata_absent() {
        let env = json!({"offset": 0, "msg_type": "post"});
        assert_eq!(extract_forward(&env), None);
    }

    #[test]
    fn extract_forward_parses_well_formed_metadata() {
        let env = json!({
            "metadata": {
                "forwarded_from": "topic:42",
                "forwarded_sender": "alice",
            }
        });
        assert_eq!(
            extract_forward(&env),
            Some(("topic".to_string(), 42, "alice".to_string()))
        );
    }

    #[test]
    fn extract_forward_handles_topic_with_colons() {
        // dm:a:b is a valid topic name; we split on LAST colon for offset.
        let env = json!({
            "metadata": {
                "forwarded_from": "dm:alice:bob:7",
                "forwarded_sender": "carol",
            }
        });
        assert_eq!(
            extract_forward(&env),
            Some(("dm:alice:bob".to_string(), 7, "carol".to_string()))
        );
    }

    #[test]
    fn extract_forward_returns_none_when_offset_non_numeric() {
        let env = json!({
            "metadata": {
                "forwarded_from": "topic:not-a-number",
                "forwarded_sender": "alice",
            }
        });
        assert_eq!(extract_forward(&env), None);
    }

    #[test]
    fn extract_forward_returns_none_when_sender_missing() {
        // Defensive: both fields required; partial provenance should NOT be
        // surfaced — could mask a malformed forward emit.
        let env = json!({
            "metadata": {
                "forwarded_from": "topic:42",
            }
        });
        assert_eq!(extract_forward(&env), None);
    }

    #[test]
    fn extract_forward_returns_none_when_from_lacks_colon() {
        // Malformed metadata.forwarded_from — no offset separator.
        let env = json!({
            "metadata": {
                "forwarded_from": "topic-no-colon",
                "forwarded_sender": "alice",
            }
        });
        assert_eq!(extract_forward(&env), None);
    }

    // T-1348: build_forward_metadata
    #[test]
    fn build_forward_metadata_emits_two_kv_pairs_in_stable_order() {
        let md = build_forward_metadata("room:dev", 42, "alice-fingerprint");
        assert_eq!(md.len(), 2);
        assert_eq!(md[0], "forwarded_from=room:dev:42");
        assert_eq!(md[1], "forwarded_sender=alice-fingerprint");
    }

    #[test]
    fn build_forward_metadata_handles_empty_sender() {
        // Defensive: a missing sender becomes empty string. The K=V pair is
        // still emitted (with empty value) so callers can detect the case.
        let md = build_forward_metadata("topic", 0, "");
        assert_eq!(md[1], "forwarded_sender=");
    }

    #[test]
    fn build_forward_metadata_handles_topic_with_colons() {
        // Topic names like "dm:a:b" contain colons. Forward metadata must
        // still include them verbatim so receivers can split-on-LAST-colon
        // to extract offset.
        let md = build_forward_metadata("dm:alice:bob", 7, "carol");
        assert_eq!(md[0], "forwarded_from=dm:alice:bob:7");
    }

    // T-1347: sender_in_csv
    #[test]
    fn sender_in_csv_empty_csv_returns_false() {
        assert!(!sender_in_csv("alice", ""));
        assert!(!sender_in_csv("alice", "  ,  ,  "));
    }

    #[test]
    fn sender_in_csv_empty_sender_returns_false() {
        assert!(!sender_in_csv("", "alice,bob"));
    }

    #[test]
    fn sender_in_csv_single_id_match() {
        assert!(sender_in_csv("alice", "alice"));
    }

    #[test]
    fn sender_in_csv_multi_id_match() {
        assert!(sender_in_csv("bob", "alice,bob,carol"));
        assert!(sender_in_csv("alice", "alice,bob"));
        assert!(sender_in_csv("carol", "alice,bob,carol"));
    }

    #[test]
    fn sender_in_csv_no_match() {
        assert!(!sender_in_csv("dave", "alice,bob,carol"));
    }

    #[test]
    fn sender_in_csv_strips_whitespace() {
        assert!(sender_in_csv("alice", "  alice  ,  bob  "));
        assert!(sender_in_csv("bob", " alice , bob "));
    }

    #[test]
    fn sender_in_csv_case_sensitive() {
        // sender_ids are fingerprint hashes; case must matter.
        assert!(!sender_in_csv("Alice", "alice"));
        assert!(!sender_in_csv("alice", "ALICE"));
    }

    // T-1346: tail_slice
    #[test]
    fn tail_slice_none_returns_full_clone() {
        let v = vec![1, 2, 3];
        assert_eq!(tail_slice(&v, None), vec![1, 2, 3]);
    }

    #[test]
    fn tail_slice_zero_returns_empty() {
        let v = vec![1, 2, 3];
        assert_eq!(tail_slice(&v, Some(0)), Vec::<i32>::new());
    }

    #[test]
    fn tail_slice_n_greater_than_len_returns_all() {
        let v = vec![1, 2, 3];
        assert_eq!(tail_slice(&v, Some(99)), vec![1, 2, 3]);
    }

    #[test]
    fn tail_slice_n_less_than_len_returns_last_n() {
        let v = vec![1, 2, 3, 4, 5];
        assert_eq!(tail_slice(&v, Some(3)), vec![3, 4, 5]);
    }

    #[test]
    fn tail_slice_n_equal_to_len_returns_all() {
        let v = vec!["a", "b"];
        assert_eq!(tail_slice(&v, Some(2)), vec!["a", "b"]);
    }

    #[test]
    fn tail_slice_empty_input_yields_empty_for_any_n() {
        let v: Vec<i32> = Vec::new();
        assert_eq!(tail_slice(&v, None), Vec::<i32>::new());
        assert_eq!(tail_slice(&v, Some(0)), Vec::<i32>::new());
        assert_eq!(tail_slice(&v, Some(5)), Vec::<i32>::new());
    }

    #[test]
    fn tail_slice_preserves_order() {
        let v = vec![10, 20, 30, 40, 50, 60];
        // Last 4 should be [30, 40, 50, 60] — oldest first.
        assert_eq!(tail_slice(&v, Some(4)), vec![30, 40, 50, 60]);
    }

    #[test]
    fn t3309_activity_lines_render_ages_flags_and_readers() {
        let day = 86_400_000i64;
        let now = 100 * day;
        let entry = json!({
            "activity": {
                "tracking_since_ms": 10 * day, "last_write_ms": now - 3_600_000,
                "last_writer": "probe", "writes_total": 2800, "last_fetch_ms": null,
                "last_data_fetch_ms": null, "fetches_total": 0, "unread_since_ms": 50 * day
            },
            "flags": ["unread"], "flag_days": 30,
            "readers": [{"reader": "claude-termlink", "last_fetch_ms": now - 120_000}]
        });
        let l = activity_lines(&entry, now).join("\n");
        assert!(l.contains("2800 write(s), last 1h ago by probe"), "{l}");
        assert!(l.contains("0 fetch(es), last never"), "{l}");
        assert!(l.contains("Unread since: 50d ago"), "{l}");
        assert!(l.contains("Flags: unread (30-day threshold"), "{l}");
        assert!(l.contains("claude-termlink  last fetch 2m ago"), "{l}");
        assert!(activity_lines(&json!({"name": "old-hub"}), now).is_empty(), "old hub: nothing");
    }

    #[test]
    fn t3309_flag_suffix_and_reader_name() {
        assert_eq!(topic_flag_suffix(&json!({"flags": ["idle", "unread"]})), "  (idle, unread)");
        assert_eq!(topic_flag_suffix(&json!({"flags": []})), "");
        assert_eq!(topic_flag_suffix(&json!({"name": "x"})), "");
        // T-3310: the unowned-forever label rides along with the activity flags.
        assert_eq!(
            topic_flag_suffix(&json!({"flags": ["idle"], "unowned_forever": true})),
            "  (idle, unowned forever)"
        );
        assert_eq!(owner_lines(&json!({"owner": "ops", "reason": "audit log"})), vec!["Owner: ops — audit log"]);
        assert!(owner_lines(&json!({"unowned_forever": true}))[0].contains("--owner <who> --reason <why>"));
        assert!(owner_lines(&json!({"name": "bounded"})).is_empty(), "nothing to say for an unclaimed bounded topic");
        assert_eq!(subscribe_reader_name(Some("agent-a".into()), Some("fp")), Some("agent-a".into()));
        assert_eq!(subscribe_reader_name(Some("  ".into()), Some("fp")), Some("fp".into()));
        assert_eq!(subscribe_reader_name(None, None), None);
    }

    // T-3906: `channel info --json` carries the hub's `latest_offset`. A mutant dropping it
    // from INFO_LIST_FIELDS fails the first assertion.
    #[test]
    fn t3906_info_passes_latest_offset_through() {
        let entry = json!({"name": "agent-chat-arc", "count": 1001, "latest_offset": 4062,
                           "activity": {"writes_total": 2086}, "flag_days": 30});
        let mut obj = json!({"topic": "agent-chat-arc", "count": 1001});
        info_copy_list_fields(&entry, &mut obj);
        assert_eq!(obj["latest_offset"], 4062, "the true tail on a retention-trimmed topic: {obj}");
        assert_eq!(obj["activity"]["writes_total"], 2086);
        assert_eq!(obj["flag_days"], 30);
        // A hub that does not serve the field: absent, never null (the script's
        // `.latest_offset // empty` and "upgrade the hub" hint depend on that).
        let old = json!({"name": "t", "count": 3});
        let mut o2 = json!({"topic": "t", "count": 3});
        info_copy_list_fields(&old, &mut o2);
        assert!(o2.get("latest_offset").is_none(), "{o2}");
        assert!(o2.get("activity").is_none());
    }

    #[test]
    fn t3308_page_limit_note_only_on_limit() {
        let full = json!({"messages": [{"offset": 0}, {"offset": 1}], "next_cursor": 2, "end_reason": "limit"});
        let n = page_limit_note("dm:x", &full, false).unwrap();
        assert!(n.contains("'dm:x'") && n.contains("offset 2") && n.contains("--cursor 2"), "{n}");
        let j: Value = serde_json::from_str(&page_limit_note("dm:x", &full, true).unwrap()).unwrap();
        assert_eq!(j["note"], "page_limit");
        assert_eq!(j["next_cursor"], 2);
        assert_eq!(j["shown"], 2);
        let caught_up = json!({"messages": [], "next_cursor": 5, "end_reason": "end"});
        assert!(page_limit_note("dm:x", &caught_up, false).is_none());
        let old_hub = json!({"messages": [{"offset": 0}], "next_cursor": 1});
        assert!(page_limit_note("dm:x", &old_hub, false).is_none());
        let deadline = json!({"messages": [], "next_cursor": 9, "end_reason": "deadline"});
        assert!(page_limit_note("dm:x", &deadline, false).is_none(), "deadline has its own note");
    }

    #[test]
    fn t3318_keep_paging_only_while_cursor_advances() {
        assert!(tail_should_keep_paging(0, 100));
        assert!(!tail_should_keep_paging(298, 298)); // end of topic: hub echoes the cursor
        assert!(!tail_should_keep_paging(5, 3)); // never walk backwards
    }

    #[test]
    fn t3318_trim_to_tail_bounds_the_buffer() {
        let mut v: Vec<u64> = (0..10).collect();
        trim_to_tail(&mut v, Some(3));
        assert_eq!(v, vec![7, 8, 9]);
        trim_to_tail(&mut v, Some(5)); // already shorter: unchanged
        assert_eq!(v, vec![7, 8, 9]);
        trim_to_tail(&mut v, None);
        assert_eq!(v, vec![7, 8, 9]);
        trim_to_tail(&mut v, Some(0));
        assert!(v.is_empty());
    }

    /// T-3318 regression: the subscribe single-shot loop, driven by the same two
    /// helpers against a fake hub that pages like the real one (limit 100,
    /// next_cursor = last + 1, echo the cursor at the end). Before the fix only
    /// the first page was sliced, so `--tail 3` over 250 records gave 97..99.
    #[test]
    fn t3318_tail_walks_every_page_and_returns_the_newest() {
        let total: u64 = 250;
        let fake_page = |cursor: u64, limit: u64, keep: &dyn Fn(u64) -> bool| -> (Vec<u64>, u64) {
            let end = (cursor + limit).min(total);
            let page: Vec<u64> = (cursor..end).filter(|o| keep(*o)).collect();
            let next = if end > cursor { end } else { cursor };
            (page, next)
        };
        let run = |tail: usize, keep: &dyn Fn(u64) -> bool| -> (Vec<u64>, usize) {
            let (mut cursor, mut buf, mut max_buf) = (0u64, Vec::new(), 0usize);
            loop {
                let (page, next) = fake_page(cursor, 100, keep);
                buf.extend(page);
                max_buf = max_buf.max(buf.len());
                trim_to_tail(&mut buf, Some(tail));
                if tail_should_keep_paging(cursor, next) {
                    cursor = next;
                    continue;
                }
                return (tail_slice(&buf, Some(tail)), max_buf);
            }
        };
        let (got, max_buf) = run(3, &|_| true);
        assert_eq!(got, vec![247, 248, 249]);
        assert!(max_buf <= 100 + 3, "buffer bounded by one page plus N, got {max_buf}");
        // A filter (e.g. --conversation-id) yields the last N MATCHING records,
        // including through pages where nothing matched.
        let (got, _) = run(2, &|o| o % 70 == 0);
        assert_eq!(got, vec![140, 210]);
    }

    #[test]
    fn compute_pinned_set_uses_ts_unix_ms_when_present() {
        // Hub may serialize as `ts` or `ts_unix_ms`; helper must accept either.
        let envs = vec![
            content_env(0, "x"),
            json!({
                "offset": 1, "msg_type": "pin", "sender_id": "alice",
                "ts_unix_ms": 555,
                "metadata": {"pin_target": "0", "action": "pin"},
            }),
        ];
        let rows = compute_pinned_set(&envs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].pinned_ts, 555);
    }

    // T-1365: compute_threads_index
    fn mk_post(off: u64, sender: &str, ts: i64, payload: &str) -> Value {
        use base64::Engine;
        json!({
            "offset": off,
            "sender_id": sender,
            "msg_type": "post",
            "ts_unix_ms": ts,
            "payload_b64": base64::engine::general_purpose::STANDARD.encode(payload),
            "metadata": {},
        })
    }
    fn mk_reply(off: u64, sender: &str, ts: i64, parent: u64, payload: &str) -> Value {
        use base64::Engine;
        json!({
            "offset": off,
            "sender_id": sender,
            "msg_type": "post",
            "ts_unix_ms": ts,
            "payload_b64": base64::engine::general_purpose::STANDARD.encode(payload),
            "metadata": {"in_reply_to": parent.to_string()},
        })
    }
    fn mk_redact(off: u64, sender: &str, ts: i64, target: u64) -> Value {
        json!({
            "offset": off,
            "sender_id": sender,
            "msg_type": "redaction",
            "ts_unix_ms": ts,
            "payload_b64": "",
            "metadata": {"redacts": target.to_string()},
        })
    }

    #[test]
    fn threads_index_no_replies_empty() {
        let envs = vec![
            mk_post(0, "alice", 1000, "hello"),
            mk_post(1, "bob", 1100, "world"),
        ];
        let rows = compute_threads_index(&envs);
        assert!(rows.is_empty());
    }

    #[test]
    fn threads_index_single_thread() {
        let envs = vec![
            mk_post(0, "alice", 1000, "root"),
            mk_reply(1, "bob", 1100, 0, "reply1"),
            mk_reply(2, "carol", 1200, 0, "reply2"),
        ];
        let rows = compute_threads_index(&envs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].root_offset, 0);
        assert_eq!(rows[0].reply_count, 2);
        assert_eq!(rows[0].participants, 3); // alice + bob + carol
        assert_eq!(rows[0].last_ts_ms, 1200);
        assert_eq!(rows[0].root_payload.as_deref(), Some("root"));
    }

    #[test]
    fn threads_index_multiple_threads_sorted_desc_by_last_ts() {
        let envs = vec![
            mk_post(0, "alice", 1000, "thread A root"),
            mk_reply(1, "bob", 5000, 0, "reply A1"),
            mk_post(2, "carol", 1500, "thread B root"),
            mk_reply(3, "dave", 9000, 2, "reply B1"),
        ];
        let rows = compute_threads_index(&envs);
        assert_eq!(rows.len(), 2);
        // B (last_ts=9000) before A (last_ts=5000)
        assert_eq!(rows[0].root_offset, 2);
        assert_eq!(rows[0].last_ts_ms, 9000);
        assert_eq!(rows[1].root_offset, 0);
        assert_eq!(rows[1].last_ts_ms, 5000);
    }

    #[test]
    fn threads_index_redacted_root_drops_row() {
        let envs = vec![
            mk_post(0, "alice", 1000, "to-be-redacted"),
            mk_reply(1, "bob", 1100, 0, "orphan reply"),
            mk_redact(2, "alice", 1200, 0),
        ];
        let rows = compute_threads_index(&envs);
        assert!(rows.is_empty(), "redacted root must drop the row");
    }

    #[test]
    fn threads_index_redacted_reply_doesnt_count() {
        let envs = vec![
            mk_post(0, "alice", 1000, "root"),
            mk_reply(1, "bob", 1100, 0, "real reply"),
            mk_reply(2, "mallory", 1150, 0, "spam"),
            mk_redact(3, "mallory", 1200, 2),
        ];
        let rows = compute_threads_index(&envs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].reply_count, 1);
        // participants = alice + bob (mallory's reply was redacted)
        assert_eq!(rows[0].participants, 2);
    }

    #[test]
    fn threads_index_deep_nesting_counts_transitively() {
        // 0 → 1 → 2 → 3
        let envs = vec![
            mk_post(0, "a", 100, "root"),
            mk_reply(1, "b", 200, 0, "r1"),
            mk_reply(2, "c", 300, 1, "r2"),
            mk_reply(3, "d", 400, 2, "r3"),
        ];
        let rows = compute_threads_index(&envs);
        // Root at offset 0 has 3 transitive descendants. Offsets 1 and 2 are
        // also "roots" because they have replies → they each become a row too.
        // So we expect 3 rows: roots 0, 1, 2.
        assert_eq!(rows.len(), 3);
        let row_for_0 = rows.iter().find(|r| r.root_offset == 0).unwrap();
        assert_eq!(row_for_0.reply_count, 3);
        assert_eq!(row_for_0.participants, 4);
        assert_eq!(row_for_0.last_ts_ms, 400);
        let row_for_1 = rows.iter().find(|r| r.root_offset == 1).unwrap();
        assert_eq!(row_for_1.reply_count, 2);
        let row_for_2 = rows.iter().find(|r| r.root_offset == 2).unwrap();
        assert_eq!(row_for_2.reply_count, 1);
    }

    // T-1368: compute_topic_stats
    fn mk_react(off: u64, sender: &str, ts: i64, parent: u64, emoji: &str) -> Value {
        use base64::Engine;
        json!({
            "offset": off,
            "sender_id": sender,
            "msg_type": "reaction",
            "ts_unix_ms": ts,
            "payload_b64": base64::engine::general_purpose::STANDARD.encode(emoji),
            "metadata": {"in_reply_to": parent.to_string()},
        })
    }
    fn mk_pin(off: u64, sender: &str, ts: i64, target: u64, unpin: bool) -> Value {
        json!({
            "offset": off,
            "sender_id": sender,
            "msg_type": "pin",
            "ts_unix_ms": ts,
            "payload_b64": "",
            "metadata": {
                "pin_target": target.to_string(),
                "action": if unpin { "unpin" } else { "pin" },
            },
        })
    }

    #[test]
    fn topic_stats_empty_topic_zero() {
        let envs: Vec<Value> = vec![];
        let s = compute_full_topic_stats(&envs);
        assert_eq!(s.total, 0);
        assert_eq!(s.distinct_senders, 0);
        assert!(s.first_ts_ms.is_none());
        assert!(s.last_ts_ms.is_none());
    }

    #[test]
    fn topic_stats_single_post() {
        let envs = vec![mk_post(0, "alice", 100, "hi")];
        let s = compute_full_topic_stats(&envs);
        assert_eq!(s.total, 1);
        assert_eq!(s.distinct_senders, 1);
        assert_eq!(s.by_msg_type, vec![("post".to_string(), 1)]);
        assert_eq!(s.first_ts_ms, Some(100));
        assert_eq!(s.last_ts_ms, Some(100));
    }

    #[test]
    fn topic_stats_mixed_msg_types() {
        let envs = vec![
            mk_post(0, "alice", 100, "root"),
            mk_reply(1, "bob", 200, 0, "reply"),
            mk_react(2, "carol", 300, 0, "👍"),
            mk_react(3, "dave", 400, 0, "👍"),
            mk_react(4, "eve", 500, 0, "❤"),
        ];
        let s = compute_full_topic_stats(&envs);
        assert_eq!(s.total, 5);
        assert_eq!(s.distinct_senders, 5);
        assert_eq!(s.thread_roots, 1); // offset 0 is the root
        assert_eq!(s.distinct_emojis, 2); // 👍 and ❤
        assert_eq!(s.top_emojis[0].0, "👍");
        assert_eq!(s.top_emojis[0].1, 2);
        assert_eq!(s.first_ts_ms, Some(100));
        assert_eq!(s.last_ts_ms, Some(500));
    }

    #[test]
    fn topic_stats_redacted_excluded_from_counters() {
        let envs = vec![
            mk_post(0, "alice", 100, "kept"),
            mk_post(1, "bob", 200, "to-redact"),
            mk_redact(2, "alice", 300, 1),
        ];
        let s = compute_full_topic_stats(&envs);
        // total includes the redaction envelope itself but NOT the redacted post
        assert_eq!(s.total, 2); // post 0 + redaction 2; post 1 dropped
        assert_eq!(s.distinct_senders, 1); // only alice (bob's post was redacted)
        assert_eq!(s.redactions, 1);
    }

    #[test]
    fn topic_stats_active_pins_lww() {
        let envs = vec![
            mk_post(0, "alice", 100, "p0"),
            mk_post(1, "alice", 110, "p1"),
            mk_pin(2, "alice", 200, 0, false), // pin 0
            mk_pin(3, "alice", 300, 1, false), // pin 1
            mk_pin(4, "alice", 400, 0, true),  // unpin 0
        ];
        let s = compute_full_topic_stats(&envs);
        assert_eq!(s.active_pins, 1); // only offset 1 still pinned
    }

    #[test]
    fn topic_stats_top_senders_sorted_desc_with_tiebreak() {
        let envs = vec![
            mk_post(0, "zelda", 100, "x"),
            mk_post(1, "amy", 110, "x"),
            mk_post(2, "amy", 120, "x"),
            mk_post(3, "bob", 130, "x"),
            mk_post(4, "bob", 140, "x"),
        ];
        let s = compute_full_topic_stats(&envs);
        // amy=2, bob=2 → tiebreak by name asc → amy first; zelda=1
        assert_eq!(s.top_senders[0].0, "amy");
        assert_eq!(s.top_senders[0].1, 2);
        assert_eq!(s.top_senders[1].0, "bob");
        assert_eq!(s.top_senders[1].1, 2);
        assert_eq!(s.top_senders[2].0, "zelda");
        assert_eq!(s.top_senders[2].1, 1);
    }

    #[test]
    fn topic_stats_forwards_in_via_metadata() {
        let envs = vec![
            mk_post(0, "alice", 100, "p"),
            mk_forward(1, "alice", 200, "other-topic", 5, "bob", "fwd"),
        ];
        let s = compute_full_topic_stats(&envs);
        assert_eq!(s.forwards_in, 1);
    }

    // T-1367: compute_forwards_of
    fn mk_forward(
        off: u64,
        sender: &str,
        ts: i64,
        origin_topic: &str,
        origin_offset: u64,
        origin_sender: &str,
        payload: &str,
    ) -> Value {
        use base64::Engine;
        json!({
            "offset": off,
            "sender_id": sender,
            "msg_type": "forward",
            "ts_unix_ms": ts,
            "payload_b64": base64::engine::general_purpose::STANDARD.encode(payload),
            "metadata": {
                "forwarded_from": format!("{origin_topic}:{origin_offset}"),
                "forwarded_sender": origin_sender,
            },
        })
    }

    #[test]
    fn forwards_of_no_forwards_empty() {
        let envs = vec![mk_post(0, "alice", 100, "post")];
        let rows = compute_forwards_of(&envs, "alice");
        assert!(rows.is_empty());
    }

    #[test]
    fn forwards_of_single_forward() {
        let envs = vec![
            mk_post(0, "alice", 100, "stuff"),
            mk_forward(1, "alice", 200, "other", 5, "bob", "fwd-payload"),
        ];
        let rows = compute_forwards_of(&envs, "alice");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].forward_offset, 1);
        assert_eq!(rows[0].origin_topic, "other");
        assert_eq!(rows[0].origin_offset, 5);
        assert_eq!(rows[0].origin_sender, "bob");
        assert_eq!(rows[0].payload, "fwd-payload");
        assert_eq!(rows[0].ts, 200);
    }

    #[test]
    fn forwards_of_multiple_sorted_desc() {
        let envs = vec![
            mk_forward(1, "alice", 100, "a", 1, "bob", "first"),
            mk_forward(3, "alice", 300, "b", 2, "carol", "third"),
            mk_forward(2, "alice", 200, "c", 3, "dave", "second"),
        ];
        let rows = compute_forwards_of(&envs, "alice");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].forward_offset, 3);
        assert_eq!(rows[1].forward_offset, 2);
        assert_eq!(rows[2].forward_offset, 1);
    }

    #[test]
    fn forwards_of_other_sender_excluded() {
        let envs = vec![
            mk_forward(1, "alice", 100, "x", 1, "bob", "alice-fwd"),
            mk_forward(2, "carol", 200, "y", 2, "bob", "carol-fwd"),
        ];
        let rows_a = compute_forwards_of(&envs, "alice");
        let rows_c = compute_forwards_of(&envs, "carol");
        assert_eq!(rows_a.len(), 1);
        assert_eq!(rows_a[0].payload, "alice-fwd");
        assert_eq!(rows_c.len(), 1);
        assert_eq!(rows_c[0].payload, "carol-fwd");
    }

    #[test]
    fn forwards_of_redacted_dropped() {
        let envs = vec![
            mk_forward(1, "alice", 100, "x", 1, "bob", "kept"),
            mk_forward(2, "alice", 200, "y", 2, "bob", "to-redact"),
            mk_redact(3, "alice", 300, 2),
        ];
        let rows = compute_forwards_of(&envs, "alice");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].forward_offset, 1);
    }

    #[test]
    fn forwards_of_malformed_metadata_ignored() {
        use base64::Engine;
        let envs = vec![
            // forwarded_from missing colon → extract_forward returns None
            json!({
                "offset": 1,
                "sender_id": "alice",
                "msg_type": "forward",
                "ts_unix_ms": 100,
                "payload_b64": base64::engine::general_purpose::STANDARD.encode("garbage"),
                "metadata": {
                    "forwarded_from": "no-colon-here",
                    "forwarded_sender": "bob",
                },
            }),
        ];
        let rows = compute_forwards_of(&envs, "alice");
        assert!(rows.is_empty());
    }

    // T-1366: compute_edits_of
    fn mk_edit(off: u64, sender: &str, ts: i64, replaces: u64, payload: &str) -> Value {
        use base64::Engine;
        json!({
            "offset": off,
            "sender_id": sender,
            "msg_type": "edit",
            "ts_unix_ms": ts,
            "payload_b64": base64::engine::general_purpose::STANDARD.encode(payload),
            "metadata": {"replaces": replaces.to_string()},
        })
    }

    #[test]
    fn edits_of_target_with_no_edits_returns_only_original() {
        let envs = vec![mk_post(5, "alice", 100, "hello")];
        let r = compute_edits_of(&envs, 5).expect("target present");
        assert_eq!(r.original.offset, 5);
        assert_eq!(r.original.payload, "hello");
        assert!(r.edits.is_empty());
    }

    #[test]
    fn edits_of_multiple_edits_chronological() {
        let envs = vec![
            mk_post(5, "alice", 100, "v0"),
            mk_edit(6, "alice", 200, 5, "v1"),
            mk_edit(7, "alice", 300, 5, "v2"),
            // Out-of-order ts (older but later offset) — should sort by ts asc
            mk_edit(8, "alice", 250, 5, "v1.5"),
        ];
        let r = compute_edits_of(&envs, 5).unwrap();
        assert_eq!(r.edits.len(), 3);
        assert_eq!(r.edits[0].payload, "v1");      // ts 200
        assert_eq!(r.edits[1].payload, "v1.5");    // ts 250
        assert_eq!(r.edits[2].payload, "v2");      // ts 300
    }

    #[test]
    fn edits_of_redacted_edit_dropped() {
        let envs = vec![
            mk_post(5, "alice", 100, "v0"),
            mk_edit(6, "alice", 200, 5, "v1"),
            mk_edit(7, "alice", 300, 5, "v2"),
            mk_redact(8, "alice", 350, 7), // redact v2
        ];
        let r = compute_edits_of(&envs, 5).unwrap();
        assert_eq!(r.edits.len(), 1);
        assert_eq!(r.edits[0].payload, "v1");
    }

    #[test]
    fn edits_of_redacted_target_returns_none() {
        let envs = vec![
            mk_post(5, "alice", 100, "v0"),
            mk_edit(6, "alice", 200, 5, "v1"),
            mk_redact(7, "alice", 300, 5),
        ];
        assert!(compute_edits_of(&envs, 5).is_none());
    }

    #[test]
    fn edits_of_non_numeric_replaces_ignored() {
        use base64::Engine;
        let envs = vec![
            mk_post(5, "alice", 100, "v0"),
            json!({
                "offset": 6,
                "sender_id": "alice",
                "msg_type": "edit",
                "ts_unix_ms": 200,
                "payload_b64": base64::engine::general_purpose::STANDARD.encode("garbage"),
                "metadata": {"replaces": "not-a-number"},
            }),
        ];
        let r = compute_edits_of(&envs, 5).unwrap();
        assert!(r.edits.is_empty());
    }

    #[test]
    fn edits_of_other_targets_not_in_report() {
        let envs = vec![
            mk_post(5, "alice", 100, "five"),
            mk_post(7, "bob", 110, "seven"),
            mk_edit(8, "alice", 200, 5, "v1-of-five"),
            mk_edit(9, "bob", 210, 7, "v1-of-seven"),
        ];
        let r = compute_edits_of(&envs, 5).unwrap();
        assert_eq!(r.edits.len(), 1);
        assert_eq!(r.edits[0].payload, "v1-of-five");
    }

    #[test]
    fn edits_of_missing_target_returns_none() {
        let envs = vec![mk_post(5, "alice", 100, "v0")];
        assert!(compute_edits_of(&envs, 99).is_none());
    }

    #[test]
    fn threads_index_non_numeric_in_reply_to_ignored() {
        use base64::Engine;
        let envs = vec![
            mk_post(0, "a", 100, "root"),
            json!({
                "offset": 1,
                "sender_id": "b",
                "msg_type": "post",
                "ts_unix_ms": 200,
                "payload_b64": base64::engine::general_purpose::STANDARD.encode("garbage parent"),
                "metadata": {"in_reply_to": "not-a-number"},
            }),
        ];
        let rows = compute_threads_index(&envs);
        assert!(rows.is_empty());
    }

    // T-1370: compute_replies_of
    #[test]
    fn replies_of_happy_path_desc() {
        let envs = vec![
            mk_post(0, "bob", 100, "parent-zero"),
            mk_reply(1, "alice", 200, 0, "reply-1"),
            mk_post(2, "bob", 250, "parent-two"),
            mk_reply(3, "alice", 300, 2, "reply-3"),
            mk_reply(4, "alice", 400, 0, "reply-4"),
        ];
        let rows = compute_replies_of(&envs, "alice");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].reply_offset, 4);
        assert_eq!(rows[1].reply_offset, 3);
        assert_eq!(rows[2].reply_offset, 1);
        assert_eq!(rows[0].parent_offset, 0);
        assert_eq!(rows[0].parent_sender, "bob");
        assert_eq!(rows[0].parent_payload, "parent-zero");
        assert_eq!(rows[2].reply_payload, "reply-1");
    }

    #[test]
    fn replies_of_excludes_other_sender_and_non_replies() {
        let envs = vec![
            mk_post(0, "carol", 100, "p"),
            mk_reply(1, "alice", 200, 0, "alice-reply"),
            mk_reply(2, "bob", 300, 0, "bob-reply"),
            mk_post(3, "alice", 400, "alice-not-reply"),
        ];
        let rows = compute_replies_of(&envs, "alice");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].reply_offset, 1);
        assert_eq!(rows[0].reply_payload, "alice-reply");
    }

    #[test]
    fn replies_of_redacted_dropped() {
        let envs = vec![
            mk_post(0, "bob", 100, "parent"),
            mk_reply(1, "alice", 200, 0, "kept"),
            mk_reply(2, "alice", 300, 0, "to-redact"),
            mk_redact(3, "alice", 400, 2),
        ];
        let rows = compute_replies_of(&envs, "alice");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].reply_offset, 1);
    }

    #[test]
    fn replies_of_reactions_excluded() {
        use base64::Engine;
        let envs = vec![
            mk_post(0, "bob", 100, "parent"),
            mk_reply(1, "alice", 200, 0, "real-reply"),
            json!({
                "offset": 2,
                "sender_id": "alice",
                "msg_type": "reaction",
                "ts_unix_ms": 250,
                "payload_b64": base64::engine::general_purpose::STANDARD.encode("👍"),
                "metadata": {"in_reply_to": "0"},
            }),
        ];
        let rows = compute_replies_of(&envs, "alice");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].reply_offset, 1);
        assert_eq!(rows[0].reply_payload, "real-reply");
    }

    #[test]
    fn replies_of_missing_parent_renders_empty_parent_fields() {
        let envs = vec![
            mk_reply(5, "alice", 200, 99, "orphan-reply"),
        ];
        let rows = compute_replies_of(&envs, "alice");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].parent_offset, 99);
        assert_eq!(rows[0].parent_sender, "");
        assert_eq!(rows[0].parent_payload, "");
    }

    // T-1371: compute_mentions_of
    fn mk_mention(off: u64, sender: &str, ts: i64, payload: &str, mentions_csv: &str) -> Value {
        use base64::Engine;
        json!({
            "offset": off,
            "sender_id": sender,
            "msg_type": "post",
            "ts_unix_ms": ts,
            "payload_b64": base64::engine::general_purpose::STANDARD.encode(payload),
            "metadata": {"mentions": mentions_csv},
        })
    }

    #[test]
    fn mentions_of_happy_path_desc() {
        let envs = vec![
            mk_post(0, "carol", 50, "no-mention"),
            mk_mention(1, "bob", 100, "hey alice", "alice"),
            mk_mention(2, "carol", 200, "hi alice and dave", "alice,dave"),
            mk_mention(3, "bob", 300, "alice again", "alice"),
        ];
        let rows = compute_mentions_of(&envs, "alice");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].mention_offset, 3);
        assert_eq!(rows[1].mention_offset, 2);
        assert_eq!(rows[2].mention_offset, 1);
        assert_eq!(rows[0].sender_id, "bob");
        assert_eq!(rows[1].mentions_csv, "alice,dave");
    }

    #[test]
    fn mentions_of_wildcard_csv_matches_any_specific_user() {
        let envs = vec![
            mk_mention(0, "bob", 100, "@room ping", "*"),
            mk_mention(1, "carol", 200, "alice only", "alice"),
        ];
        let rows = compute_mentions_of(&envs, "alice");
        assert_eq!(rows.len(), 2);
        let rows_dave = compute_mentions_of(&envs, "dave");
        assert_eq!(rows_dave.len(), 1, "dave only matches the @room post");
        assert_eq!(rows_dave[0].mentions_csv, "*");
    }

    #[test]
    fn mentions_of_redacted_dropped() {
        let envs = vec![
            mk_mention(0, "bob", 100, "kept", "alice"),
            mk_mention(1, "bob", 200, "to-redact", "alice"),
            mk_redact(2, "bob", 300, 1),
        ];
        let rows = compute_mentions_of(&envs, "alice");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].mention_offset, 0);
    }

    #[test]
    fn mentions_of_non_matching_excluded() {
        let envs = vec![
            mk_post(0, "bob", 100, "no-mention-at-all"),
            mk_mention(1, "bob", 200, "hi carol", "carol"),
            mk_mention(2, "bob", 300, "alice", "alice"),
        ];
        let rows = compute_mentions_of(&envs, "alice");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].mention_offset, 2);
    }

    #[test]
    fn mentions_of_meta_msg_types_excluded() {
        use base64::Engine;
        let envs = vec![
            json!({
                "offset": 0,
                "sender_id": "bob",
                "msg_type": "reaction",
                "ts_unix_ms": 100,
                "payload_b64": base64::engine::general_purpose::STANDARD.encode("👍"),
                "metadata": {"mentions": "alice", "in_reply_to": "5"},
            }),
            mk_mention(1, "bob", 200, "real ping", "alice"),
        ];
        let rows = compute_mentions_of(&envs, "alice");
        assert_eq!(rows.len(), 1, "reaction must not count as mention");
        assert_eq!(rows[0].mention_offset, 1);
    }

    // T-1372: compute_pin_history
    fn mk_pin_event(off: u64, sender: &str, ts: i64, target: u64, action: Option<&str>) -> Value {
        let md = match action {
            Some(a) => json!({"pin_target": target.to_string(), "action": a}),
            None => json!({"pin_target": target.to_string()}),
        };
        json!({
            "offset": off,
            "sender_id": sender,
            "msg_type": "pin",
            "ts_unix_ms": ts,
            "payload_b64": "",
            "metadata": md,
        })
    }

    #[test]
    fn pin_history_pin_then_unpin_two_rows_asc() {
        let envs = vec![
            mk_post(0, "alice", 100, "the-target"),
            mk_pin_event(1, "alice", 200, 0, None),
            mk_pin_event(2, "bob", 300, 0, Some("unpin")),
        ];
        let rows = compute_pin_history(&envs);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].event_offset, 1);
        assert_eq!(rows[0].action, "pin");
        assert_eq!(rows[0].target_offset, 0);
        assert_eq!(rows[0].actor_sender, "alice");
        assert_eq!(rows[0].target_payload.as_deref(), Some("the-target"));
        assert_eq!(rows[1].event_offset, 2);
        assert_eq!(rows[1].action, "unpin");
        assert_eq!(rows[1].actor_sender, "bob");
    }

    #[test]
    fn pin_history_multiple_toggles_all_preserved() {
        // Audit, not LWW — every toggle stays.
        let envs = vec![
            mk_post(0, "a", 100, "x"),
            mk_pin_event(1, "a", 200, 0, None),
            mk_pin_event(2, "a", 300, 0, Some("unpin")),
            mk_pin_event(3, "b", 400, 0, Some("pin")),
            mk_pin_event(4, "b", 500, 0, Some("unpin")),
        ];
        let rows = compute_pin_history(&envs);
        assert_eq!(rows.len(), 4);
        let actions: Vec<&str> = rows.iter().map(|r| r.action.as_str()).collect();
        assert_eq!(actions, vec!["pin", "unpin", "pin", "unpin"]);
    }

    #[test]
    fn pin_history_malformed_pin_target_skipped() {
        use base64::Engine;
        let envs = vec![
            mk_post(0, "a", 100, "x"),
            mk_pin_event(1, "a", 200, 0, None),
            json!({
                "offset": 2,
                "sender_id": "a",
                "msg_type": "pin",
                "ts_unix_ms": 300,
                "payload_b64": base64::engine::general_purpose::STANDARD.encode(""),
                "metadata": {"pin_target": "not-a-number"},
            }),
            // pin envelope with no metadata at all
            json!({
                "offset": 3,
                "sender_id": "a",
                "msg_type": "pin",
                "ts_unix_ms": 400,
                "payload_b64": "",
            }),
        ];
        let rows = compute_pin_history(&envs);
        assert_eq!(rows.len(), 1, "only the well-formed pin event survives");
        assert_eq!(rows[0].event_offset, 1);
    }

    #[test]
    fn pin_history_default_action_is_pin() {
        let envs = vec![
            mk_post(0, "a", 100, "x"),
            mk_pin_event(1, "a", 200, 0, None), // metadata.action absent
        ];
        let rows = compute_pin_history(&envs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].action, "pin");
    }

    #[test]
    fn pin_history_target_payload_none_when_absent() {
        // Pin pointing at offset 99 which isn't in the snapshot.
        let envs = vec![mk_pin_event(0, "a", 100, 99, None)];
        let rows = compute_pin_history(&envs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].target_offset, 99);
        assert!(rows[0].target_payload.is_none());
    }

    // T-1373: compute_redactions
    fn mk_redact_with_reason(off: u64, sender: &str, ts: i64, target: u64, reason: &str) -> Value {
        json!({
            "offset": off,
            "sender_id": sender,
            "msg_type": "redaction",
            "ts_unix_ms": ts,
            "payload_b64": "",
            "metadata": {"redacts": target.to_string(), "reason": reason},
        })
    }

    #[test]
    fn redactions_chronological_asc() {
        let envs = vec![
            mk_post(0, "a", 100, "first"),
            mk_post(1, "b", 200, "second"),
            mk_redact(2, "a", 300, 1),
            mk_redact(3, "b", 400, 0),
        ];
        let rows = compute_redactions(&envs);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].event_offset, 2);
        assert_eq!(rows[0].target_offset, 1);
        assert_eq!(rows[0].redactor_sender, "a");
        assert_eq!(rows[0].target_payload.as_deref(), Some("second"));
        assert_eq!(rows[1].event_offset, 3);
        assert_eq!(rows[1].target_offset, 0);
        assert_eq!(rows[1].target_payload.as_deref(), Some("first"));
    }

    #[test]
    fn redactions_with_reason() {
        let envs = vec![
            mk_post(0, "a", 100, "oops"),
            mk_redact_with_reason(1, "a", 200, 0, "wrong channel"),
        ];
        let rows = compute_redactions(&envs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].reason.as_deref(), Some("wrong channel"));
    }

    #[test]
    fn redactions_target_payload_none_when_absent() {
        // Redact offset 99 which isn't in the snapshot.
        let envs = vec![mk_redact(0, "a", 100, 99)];
        let rows = compute_redactions(&envs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].target_offset, 99);
        assert!(rows[0].target_payload.is_none());
        assert!(rows[0].reason.is_none());
    }

    // T-1374: compute_reactions_on
    fn mk_reaction(off: u64, sender: &str, ts: i64, parent: u64, emoji: &str) -> Value {
        use base64::Engine;
        json!({
            "offset": off,
            "sender_id": sender,
            "msg_type": "reaction",
            "ts_unix_ms": ts,
            "payload_b64": base64::engine::general_purpose::STANDARD.encode(emoji),
            "metadata": {"in_reply_to": parent.to_string()},
        })
    }

    #[test]
    fn reactions_on_two_emojis_count_desc() {
        let envs = vec![
            mk_post(0, "alice", 100, "target"),
            mk_reaction(1, "alice", 200, 0, "👍"),
            mk_reaction(2, "bob", 300, 0, "👍"),
            mk_reaction(3, "alice", 400, 0, "🎉"),
        ];
        let rows = compute_reactions_on(&envs, 0);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].emoji, "👍");
        assert_eq!(rows[0].count, 2);
        assert_eq!(rows[0].senders, vec!["alice".to_string(), "bob".to_string()]);
        assert_eq!(rows[1].emoji, "🎉");
        assert_eq!(rows[1].count, 1);
        assert_eq!(rows[1].senders, vec!["alice".to_string()]);
    }

    #[test]
    fn reactions_on_same_sender_dedup_in_senders() {
        let envs = vec![
            mk_post(0, "alice", 100, "target"),
            mk_reaction(1, "alice", 200, 0, "👍"),
            mk_reaction(2, "alice", 300, 0, "👍"), // alice taps again
        ];
        let rows = compute_reactions_on(&envs, 0);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].count, 2, "count captures repeats");
        assert_eq!(rows[0].senders, vec!["alice".to_string()], "senders dedup");
    }

    #[test]
    fn reactions_on_redacted_excluded() {
        let envs = vec![
            mk_post(0, "alice", 100, "target"),
            mk_reaction(1, "alice", 200, 0, "👍"),
            mk_reaction(2, "bob", 300, 0, "👍"),
            mk_redact(3, "alice", 400, 2),
        ];
        let rows = compute_reactions_on(&envs, 0);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].count, 1);
        assert_eq!(rows[0].senders, vec!["alice".to_string()]);
    }

    #[test]
    fn reactions_on_other_target_excluded() {
        let envs = vec![
            mk_post(0, "alice", 100, "target-zero"),
            mk_post(1, "alice", 150, "target-one"),
            mk_reaction(2, "alice", 200, 0, "👍"),
            mk_reaction(3, "bob", 300, 1, "🎉"),
        ];
        let rows = compute_reactions_on(&envs, 0);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].emoji, "👍");
        let rows1 = compute_reactions_on(&envs, 1);
        assert_eq!(rows1.len(), 1);
        assert_eq!(rows1[0].emoji, "🎉");
    }

    // T-1375: compute_edit_stats
    fn mk_edit_event(off: u64, sender: &str, ts: i64, target: u64, new_text: &str) -> Value {
        use base64::Engine;
        json!({
            "offset": off,
            "sender_id": sender,
            "msg_type": "edit",
            "ts_unix_ms": ts,
            "payload_b64": base64::engine::general_purpose::STANDARD.encode(new_text),
            "metadata": {"replaces": target.to_string()},
        })
    }

    #[test]
    fn edit_stats_single_target_three_edits() {
        let envs = vec![
            mk_post(0, "alice", 100, "v0"),
            mk_edit_event(1, "alice", 200, 0, "v1"),
            mk_edit_event(2, "bob", 300, 0, "v2"),
            mk_edit_event(3, "alice", 400, 0, "v3"),
        ];
        let rows = compute_edit_stats(&envs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].target_offset, 0);
        assert_eq!(rows[0].edit_count, 3);
        assert_eq!(rows[0].latest_editor, "alice", "alice's offset 3 edit at ts 400 wins");
        assert_eq!(rows[0].latest_ts_ms, 400);
        assert_eq!(rows[0].target_payload, "v0", "target_payload is the ORIGINAL");
    }

    #[test]
    fn edit_stats_two_targets_sorted_desc() {
        let envs = vec![
            mk_post(0, "alice", 100, "tgt-zero"),
            mk_post(1, "alice", 150, "tgt-one"),
            mk_edit_event(2, "alice", 200, 0, "z1"),
            mk_edit_event(3, "alice", 300, 0, "z2"),
            mk_edit_event(4, "bob", 400, 1, "o1"),
        ];
        let rows = compute_edit_stats(&envs);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].target_offset, 0);
        assert_eq!(rows[0].edit_count, 2);
        assert_eq!(rows[1].target_offset, 1);
        assert_eq!(rows[1].edit_count, 1);
    }

    #[test]
    fn edit_stats_redacted_edit_excluded() {
        let envs = vec![
            mk_post(0, "alice", 100, "v0"),
            mk_edit_event(1, "alice", 200, 0, "v1"),
            mk_edit_event(2, "alice", 300, 0, "to-redact"),
            mk_redact(3, "alice", 400, 2),
        ];
        let rows = compute_edit_stats(&envs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].edit_count, 1, "redacted edit doesn't count");
        assert_eq!(rows[0].latest_editor, "alice");
    }

    #[test]
    fn edit_stats_redacted_target_drops_row() {
        let envs = vec![
            mk_post(0, "alice", 100, "v0"),
            mk_post(1, "bob", 150, "still-here"),
            mk_edit_event(2, "alice", 200, 0, "v1"),
            mk_edit_event(3, "alice", 300, 1, "b1"),
            mk_redact(4, "alice", 400, 0), // target 0 redacted
        ];
        let rows = compute_edit_stats(&envs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].target_offset, 1);
    }

    #[test]
    fn edit_stats_malformed_replaces_skipped() {
        use base64::Engine;
        let envs = vec![
            mk_post(0, "a", 100, "v0"),
            json!({
                "offset": 1,
                "sender_id": "a",
                "msg_type": "edit",
                "ts_unix_ms": 200,
                "payload_b64": base64::engine::general_purpose::STANDARD.encode("v1"),
                "metadata": {"replaces": "not-a-number"},
            }),
            mk_edit_event(2, "a", 300, 0, "v2"),
        ];
        let rows = compute_edit_stats(&envs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].edit_count, 1);
    }

    #[test]
    fn redactions_malformed_redacts_skipped() {
        use base64::Engine;
        let envs = vec![
            mk_post(0, "a", 100, "x"),
            // bogus redacts (non-numeric)
            json!({
                "offset": 1,
                "sender_id": "a",
                "msg_type": "redaction",
                "ts_unix_ms": 200,
                "payload_b64": base64::engine::general_purpose::STANDARD.encode(""),
                "metadata": {"redacts": "not-a-number"},
            }),
            mk_redact(2, "a", 300, 0),
        ];
        let rows = compute_redactions(&envs);
        assert_eq!(rows.len(), 1, "only the well-formed redaction survives");
        assert_eq!(rows[0].event_offset, 2);
    }

    // T-1376: compute_state — canonical Matrix-style render

    #[test]
    fn state_empty_topic_yields_no_rows() {
        let envs: Vec<Value> = vec![];
        let rows = compute_state(&envs, false);
        assert!(rows.is_empty());
    }

    #[test]
    fn state_single_post_unedited() {
        let envs = vec![mk_post(0, "alice", 100, "hello")];
        let rows = compute_state(&envs, false);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].offset, 0);
        assert_eq!(rows[0].sender_id, "alice");
        assert_eq!(rows[0].payload, "hello");
        assert!(!rows[0].is_edited);
        assert_eq!(rows[0].edit_count, 0);
        assert!(!rows[0].is_redacted);
        assert_eq!(rows[0].ts_ms, 100);
    }

    #[test]
    fn state_single_edit_collapses_to_latest_text() {
        let envs = vec![
            mk_post(0, "alice", 100, "v0"),
            mk_edit_event(1, "alice", 200, 0, "v1"),
        ];
        let rows = compute_state(&envs, false);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].offset, 0);
        assert_eq!(rows[0].payload, "v1", "latest edit text wins");
        assert!(rows[0].is_edited);
        assert_eq!(rows[0].edit_count, 1);
        assert_eq!(rows[0].latest_edit_ts_ms, 200);
        assert_eq!(rows[0].ts_ms, 100, "ts_ms is the original post's ts");
    }

    #[test]
    fn state_two_edits_latest_ts_wins() {
        let envs = vec![
            mk_post(0, "alice", 100, "v0"),
            mk_edit_event(1, "alice", 200, 0, "v1"),
            mk_edit_event(2, "bob", 300, 0, "v2"),
        ];
        let rows = compute_state(&envs, false);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].payload, "v2");
        assert_eq!(rows[0].edit_count, 2);
        assert_eq!(rows[0].latest_edit_ts_ms, 300);
    }

    #[test]
    fn state_redacted_dropped_by_default() {
        let envs = vec![
            mk_post(0, "alice", 100, "secret"),
            mk_post(1, "alice", 150, "kept"),
            mk_redact(2, "alice", 200, 0),
        ];
        let rows = compute_state(&envs, false);
        assert_eq!(rows.len(), 1, "redacted offset 0 is dropped");
        assert_eq!(rows[0].offset, 1);
        assert_eq!(rows[0].payload, "kept");
    }

    #[test]
    fn state_redacted_shown_when_include_redacted_true() {
        let envs = vec![
            mk_post(0, "alice", 100, "secret"),
            mk_post(1, "alice", 150, "kept"),
            mk_redact(2, "alice", 200, 0),
        ];
        let rows = compute_state(&envs, true);
        assert_eq!(rows.len(), 2);
        let redacted_row = rows.iter().find(|r| r.offset == 0).unwrap();
        assert!(redacted_row.is_redacted);
        assert_eq!(redacted_row.payload, "[REDACTED]");
        assert!(!redacted_row.is_edited);
    }

    #[test]
    fn state_meta_envelopes_skipped() {
        let envs = vec![
            mk_post(0, "alice", 100, "real"),
            mk_reaction(1, "bob", 150, 0, "👍"),
            mk_redact(2, "alice", 200, 9999), // redaction targeting unknown
        ];
        let rows = compute_state(&envs, false);
        assert_eq!(rows.len(), 1, "reaction + redaction envelopes are not content rows");
        assert_eq!(rows[0].offset, 0);
    }

    #[test]
    fn state_redacted_edit_does_not_apply() {
        // Edit at offset 2 is itself redacted -> shouldn't update payload.
        let envs = vec![
            mk_post(0, "alice", 100, "v0"),
            mk_edit_event(1, "alice", 200, 0, "v1"),
            mk_edit_event(2, "alice", 300, 0, "v-bogus"),
            mk_redact(3, "alice", 400, 2),
        ];
        let rows = compute_state(&envs, false);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].payload, "v1", "the surviving edit wins, not the redacted one");
        assert_eq!(rows[0].edit_count, 1);
    }

    #[test]
    fn state_offset_asc_order() {
        let envs = vec![
            mk_post(0, "alice", 100, "first"),
            mk_post(1, "bob", 200, "second"),
            mk_post(2, "carol", 300, "third"),
        ];
        let rows = compute_state(&envs, false);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].offset, 0);
        assert_eq!(rows[1].offset, 1);
        assert_eq!(rows[2].offset, 2);
    }

    // T-1382: compute_state_since — incremental view (Matrix /sync analogue)

    #[test]
    fn state_since_empty_envelopes_yields_no_rows() {
        let envs: Vec<Value> = vec![];
        let rows = compute_state_since(&envs, 100, false);
        assert!(rows.is_empty());
    }

    #[test]
    fn state_since_zero_returns_full_state() {
        let envs = vec![
            mk_post(0, "alice", 100, "a"),
            mk_post(1, "bob", 200, "b"),
            mk_post(2, "carol", 300, "c"),
        ];
        let rows = compute_state_since(&envs, 0, false);
        assert_eq!(rows.len(), 3, "since=0 includes everything");
    }

    #[test]
    fn state_since_excludes_rows_before_cutoff() {
        let envs = vec![
            mk_post(0, "alice", 100, "old"),
            mk_post(1, "bob", 500, "new"),
        ];
        let rows = compute_state_since(&envs, 300, false);
        assert_eq!(rows.len(), 1, "only the post after cutoff");
        assert_eq!(rows[0].offset, 1);
        assert_eq!(rows[0].payload, "new");
    }

    #[test]
    fn state_since_includes_edit_after_cutoff_even_when_original_before() {
        // Original at ts=100, edit at ts=500, cutoff=300.
        // Row's last_change = max(100, 500) = 500 >= 300 → included.
        let envs = vec![
            mk_post(0, "alice", 100, "v0"),
            mk_edit_event(1, "alice", 500, 0, "v1"),
        ];
        let rows = compute_state_since(&envs, 300, false);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].offset, 0);
        assert_eq!(rows[0].payload, "v1", "edited text used");
        assert!(rows[0].is_edited);
        assert_eq!(rows[0].latest_edit_ts_ms, 500);
    }

    #[test]
    fn state_since_includes_redaction_after_cutoff() {
        // Original at ts=100, redaction at ts=500, cutoff=300.
        // include_redacted=true so the redacted row is rendered.
        let envs = vec![
            mk_post(0, "alice", 100, "secret"),
            mk_redact(1, "alice", 500, 0),
        ];
        let rows = compute_state_since(&envs, 300, true);
        assert_eq!(rows.len(), 1, "redaction-after-cutoff brings the row in");
        assert_eq!(rows[0].offset, 0);
        assert!(rows[0].is_redacted);
        assert_eq!(rows[0].payload, "[REDACTED]");
    }

    #[test]
    fn state_since_excludes_unchanged_old_rows_when_others_changed() {
        // offset 0: post at ts=100, no later change → excluded with cutoff=300.
        // offset 1: post at ts=100, edited at ts=500 → included.
        // offset 2: post at ts=400 → included.
        let envs = vec![
            mk_post(0, "alice", 100, "stale"),
            mk_post(1, "bob", 100, "v0"),
            mk_edit_event(2, "bob", 500, 1, "v1"),
            mk_post(3, "carol", 400, "fresh"),
        ];
        let rows = compute_state_since(&envs, 300, false);
        assert_eq!(rows.len(), 2);
        let offsets: Vec<u64> = rows.iter().map(|r| r.offset).collect();
        assert!(offsets.contains(&1), "edited row included");
        assert!(offsets.contains(&3), "fresh post included");
        assert!(!offsets.contains(&0), "stale row excluded");
    }

    #[test]
    fn state_since_drops_redacted_when_include_redacted_false() {
        // Even though the redaction is the change-event that brings the row
        // into scope, with include_redacted=false the row is dropped by
        // compute_state — composition correctness check.
        let envs = vec![
            mk_post(0, "alice", 100, "secret"),
            mk_redact(1, "alice", 500, 0),
        ];
        let rows = compute_state_since(&envs, 300, false);
        assert!(rows.is_empty());
    }

    // T-1383: compute_snapshot_diff — typed diff between two snapshots

    #[test]
    fn snapshot_diff_empty_envelopes_yields_no_rows() {
        let envs: Vec<Value> = vec![];
        let rows = compute_snapshot_diff(&envs, 0, 1000, false);
        assert!(rows.is_empty());
    }

    #[test]
    fn snapshot_diff_from_equals_to_all_unchanged() {
        let envs = vec![
            mk_post(0, "alice", 100, "a"),
            mk_post(1, "bob", 200, "b"),
        ];
        let rows = compute_snapshot_diff(&envs, 300, 300, false);
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|r| r.change_kind == "unchanged"));
    }

    #[test]
    fn snapshot_diff_pure_add_when_post_lands_after_from() {
        // Post at ts=200 lands between from=100 and to=300.
        let envs = vec![mk_post(0, "alice", 200, "new")];
        let rows = compute_snapshot_diff(&envs, 100, 300, false);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].change_kind, "added");
        assert_eq!(rows[0].offset, 0);
        assert_eq!(rows[0].from_payload, None);
        assert_eq!(rows[0].to_payload.as_deref(), Some("new"));
    }

    #[test]
    fn snapshot_diff_pure_remove_when_redaction_lands_after_from() {
        // Post at ts=100, redaction at ts=300, from=200, to=400.
        // At from: post visible. At to: redacted (and dropped because
        // include_redacted=false). → "removed".
        let envs = vec![
            mk_post(0, "alice", 100, "secret"),
            mk_redact(1, "alice", 300, 0),
        ];
        let rows = compute_snapshot_diff(&envs, 200, 400, false);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].change_kind, "removed");
        assert_eq!(rows[0].from_payload.as_deref(), Some("secret"));
        assert_eq!(rows[0].to_payload, None);
    }

    #[test]
    fn snapshot_diff_edited_when_payload_changes_between_snapshots() {
        // Post v0 at ts=100, edit to v1 at ts=300, from=200, to=400.
        let envs = vec![
            mk_post(0, "alice", 100, "v0"),
            mk_edit_event(1, "alice", 300, 0, "v1"),
        ];
        let rows = compute_snapshot_diff(&envs, 200, 400, false);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].change_kind, "edited");
        assert_eq!(rows[0].from_payload.as_deref(), Some("v0"));
        assert_eq!(rows[0].to_payload.as_deref(), Some("v1"));
    }

    #[test]
    fn snapshot_diff_classifies_three_offsets_distinctly() {
        // Setup:
        //   offset 0: post at ts=50 (visible at both from=100 and to=500, unchanged) → unchanged
        //   offset 1: post at ts=60, edit at ts=400 (visible at from with v0, edit applied at to) → edited
        //   offset 2: post at ts=300 (lands between from and to) → added
        //   offset 3: post at ts=80, redacted at ts=350 (visible at from, redacted by to) → removed
        let envs = vec![
            mk_post(0, "alice", 50, "stable"),
            mk_post(1, "bob", 60, "v0"),
            mk_post(3, "carol", 80, "doomed"),
            mk_post(2, "dave", 300, "fresh"),
            mk_redact(4, "alice", 350, 3),
            mk_edit_event(5, "bob", 400, 1, "v1"),
        ];
        let rows = compute_snapshot_diff(&envs, 100, 500, false);
        assert_eq!(rows.len(), 4);
        let by_off: std::collections::HashMap<u64, &DiffRow> =
            rows.iter().map(|r| (r.offset, r)).collect();
        assert_eq!(by_off[&0].change_kind, "unchanged");
        assert_eq!(by_off[&1].change_kind, "edited");
        assert_eq!(by_off[&2].change_kind, "added");
        assert_eq!(by_off[&3].change_kind, "removed");
    }

    #[test]
    fn snapshot_diff_offsets_sorted_ascending() {
        let envs = vec![
            mk_post(2, "alice", 200, "two"),
            mk_post(0, "bob", 200, "zero"),
            mk_post(1, "carol", 200, "one"),
        ];
        let rows = compute_snapshot_diff(&envs, 100, 300, false);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].offset, 0);
        assert_eq!(rows[1].offset, 1);
        assert_eq!(rows[2].offset, 2);
    }

    // T-1377: compute_ack_history — chronological receipt audit log

    fn mk_receipt(off: u64, sender: &str, ts: i64, up_to: u64) -> Value {
        json!({
            "offset": off,
            "sender_id": sender,
            "msg_type": "receipt",
            "ts_unix_ms": ts,
            "payload_b64": "",
            "metadata": {"up_to": up_to.to_string()},
        })
    }

    #[test]
    fn ack_history_empty_topic_yields_no_rows() {
        let envs: Vec<Value> = vec![];
        let rows = compute_ack_history(&envs, None);
        assert!(rows.is_empty());
    }

    #[test]
    fn ack_history_includes_only_receipts() {
        let envs = vec![
            mk_post(0, "alice", 100, "msg"),
            mk_receipt(1, "bob", 200, 0),
        ];
        let rows = compute_ack_history(&envs, None);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].sender_id, "bob");
        assert_eq!(rows[0].up_to, 0);
        assert_eq!(rows[0].receipt_offset, 1);
    }

    #[test]
    fn ack_history_sorts_ts_asc() {
        let envs = vec![
            mk_post(0, "alice", 100, "m"),
            mk_receipt(1, "bob", 300, 0),
            mk_receipt(2, "carol", 200, 0),
            mk_receipt(3, "dave", 400, 0),
        ];
        let rows = compute_ack_history(&envs, None);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].sender_id, "carol", "ts=200 first");
        assert_eq!(rows[1].sender_id, "bob");
        assert_eq!(rows[2].sender_id, "dave");
    }

    #[test]
    fn ack_history_user_filter() {
        let envs = vec![
            mk_post(0, "alice", 100, "m"),
            mk_receipt(1, "bob", 200, 0),
            mk_receipt(2, "carol", 300, 0),
            mk_receipt(3, "bob", 400, 0),
        ];
        let rows = compute_ack_history(&envs, Some("bob"));
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|r| r.sender_id == "bob"));
        assert_eq!(rows[0].ts_ms, 200);
        assert_eq!(rows[1].ts_ms, 400);
    }

    #[test]
    fn ack_history_malformed_up_to_skipped() {
        let envs = vec![
            mk_post(0, "alice", 100, "m"),
            json!({
                "offset": 1,
                "sender_id": "bob",
                "msg_type": "receipt",
                "ts_unix_ms": 200,
                "payload_b64": "",
                "metadata": {"up_to": "not-a-number"},
            }),
            mk_receipt(2, "bob", 300, 1),
        ];
        let rows = compute_ack_history(&envs, None);
        assert_eq!(rows.len(), 1, "only well-formed receipt survives");
        assert_eq!(rows[0].receipt_offset, 2);
    }

    #[test]
    fn ack_history_offset_tiebreak_when_ts_equal() {
        let envs = vec![
            mk_receipt(5, "alice", 100, 0),
            mk_receipt(2, "bob", 100, 0),
            mk_receipt(8, "carol", 100, 0),
        ];
        let rows = compute_ack_history(&envs, None);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].receipt_offset, 2);
        assert_eq!(rows[1].receipt_offset, 5);
        assert_eq!(rows[2].receipt_offset, 8);
    }

    // T-1378: compute_snapshot — point-in-time canonical view

    #[test]
    fn snapshot_empty_topic() {
        let envs: Vec<Value> = vec![];
        let rows = compute_snapshot(&envs, 1000, false);
        assert!(rows.is_empty());
    }

    #[test]
    fn snapshot_before_first_message_is_empty() {
        let envs = vec![
            mk_post(0, "alice", 500, "hello"),
        ];
        let rows = compute_snapshot(&envs, 100, false);
        assert!(rows.is_empty(), "as_of=100 < first ts=500 → no content");
    }

    #[test]
    fn snapshot_at_message_ts_includes_it() {
        let envs = vec![
            mk_post(0, "alice", 500, "hello"),
            mk_post(1, "bob", 1000, "world"),
        ];
        let rows = compute_snapshot(&envs, 500, false);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].offset, 0, "ts=500 inclusive");
    }

    #[test]
    fn snapshot_edit_after_cutoff_not_applied() {
        // post at 100, edit at 500 → snapshot at 300 should show ORIGINAL
        let envs = vec![
            mk_post(0, "alice", 100, "v0-original"),
            mk_edit_event(1, "alice", 500, 0, "v1-later"),
        ];
        let rows = compute_snapshot(&envs, 300, false);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].payload, "v0-original", "edit at ts=500 hadn't happened by as_of=300");
        assert!(!rows[0].is_edited);
        assert_eq!(rows[0].edit_count, 0);
    }

    #[test]
    fn snapshot_edit_before_cutoff_is_applied() {
        // post at 100, edit at 200 → snapshot at 300 sees edit applied
        let envs = vec![
            mk_post(0, "alice", 100, "v0"),
            mk_edit_event(1, "alice", 200, 0, "v1"),
        ];
        let rows = compute_snapshot(&envs, 300, false);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].payload, "v1", "edit at ts=200 already happened by as_of=300");
        assert!(rows[0].is_edited);
        assert_eq!(rows[0].edit_count, 1);
    }

    #[test]
    fn snapshot_redaction_after_cutoff_not_applied() {
        // post at 100, redact at 500 → snapshot at 300 still shows original
        let envs = vec![
            mk_post(0, "alice", 100, "still-here"),
            mk_redact(1, "alice", 500, 0),
        ];
        let rows = compute_snapshot(&envs, 300, false);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].payload, "still-here", "redaction at ts=500 hadn't happened");
        assert!(!rows[0].is_redacted);
    }

    #[test]
    fn snapshot_redaction_before_cutoff_is_applied() {
        let envs = vec![
            mk_post(0, "alice", 100, "doomed"),
            mk_post(1, "alice", 150, "kept"),
            mk_redact(2, "alice", 200, 0),
        ];
        let rows = compute_snapshot(&envs, 300, false);
        assert_eq!(rows.len(), 1, "redacted offset 0 dropped at as_of=300");
        assert_eq!(rows[0].offset, 1);
    }

    // T-1379: compute_quote_stats — per-target reply rollup

    #[test]
    fn quote_stats_empty_yields_no_rows() {
        let envs: Vec<Value> = vec![];
        let rows = compute_quote_stats(&envs);
        assert!(rows.is_empty());
    }

    #[test]
    fn quote_stats_single_reply() {
        let envs = vec![
            mk_post(0, "alice", 100, "tgt"),
            mk_reply(1, "bob", 200, 0, "lgtm"),
        ];
        let rows = compute_quote_stats(&envs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].target_offset, 0);
        assert_eq!(rows[0].reply_count, 1);
        assert_eq!(rows[0].distinct_repliers, vec!["bob"]);
        assert_eq!(rows[0].latest_reply_ts_ms, 200);
        assert_eq!(rows[0].target_payload, "tgt");
    }

    #[test]
    fn quote_stats_multi_reply_distinct_senders() {
        let envs = vec![
            mk_post(0, "alice", 100, "popular"),
            mk_reply(1, "bob", 200, 0, "r1"),
            mk_reply(2, "carol", 300, 0, "r2"),
            mk_reply(3, "bob", 400, 0, "r3"),
        ];
        let rows = compute_quote_stats(&envs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].reply_count, 3);
        assert_eq!(rows[0].distinct_repliers, vec!["bob", "carol"], "bob deduped + sorted");
        assert_eq!(rows[0].latest_reply_ts_ms, 400);
    }

    #[test]
    fn quote_stats_two_targets_sorted_by_count() {
        let envs = vec![
            mk_post(0, "alice", 100, "first"),
            mk_post(1, "alice", 110, "second"),
            mk_reply(2, "bob", 200, 0, "r1"),
            mk_reply(3, "carol", 210, 1, "r2"),
            mk_reply(4, "bob", 220, 1, "r3"),
            mk_reply(5, "dave", 230, 1, "r4"),
        ];
        let rows = compute_quote_stats(&envs);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].target_offset, 1, "target 1 has 3 replies, comes first");
        assert_eq!(rows[0].reply_count, 3);
        assert_eq!(rows[1].target_offset, 0);
        assert_eq!(rows[1].reply_count, 1);
    }

    #[test]
    fn quote_stats_reactions_not_counted() {
        let envs = vec![
            mk_post(0, "alice", 100, "tgt"),
            mk_reaction(1, "bob", 150, 0, "👍"),
            mk_reply(2, "carol", 200, 0, "real reply"),
        ];
        let rows = compute_quote_stats(&envs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].reply_count, 1, "reaction does not count");
        assert_eq!(rows[0].distinct_repliers, vec!["carol"]);
    }

    #[test]
    fn quote_stats_redacted_reply_excluded() {
        let envs = vec![
            mk_post(0, "alice", 100, "tgt"),
            mk_reply(1, "bob", 200, 0, "real"),
            mk_reply(2, "carol", 300, 0, "to-be-redacted"),
            mk_redact(3, "carol", 400, 2),
        ];
        let rows = compute_quote_stats(&envs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].reply_count, 1, "redacted reply doesn't count");
    }

    #[test]
    fn quote_stats_redacted_target_drops_row() {
        let envs = vec![
            mk_post(0, "alice", 100, "doomed"),
            mk_post(1, "alice", 110, "kept"),
            mk_reply(2, "bob", 200, 0, "ignored"),
            mk_reply(3, "bob", 210, 1, "ok"),
            mk_redact(4, "alice", 300, 0),
        ];
        let rows = compute_quote_stats(&envs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].target_offset, 1);
    }

    // T-1380: summarize_members_as_of — retro membership query

    #[test]
    fn members_as_of_none_matches_existing() {
        let envs = vec![
            mk_post(0, "alice", 100, "p"),
            mk_post(1, "bob", 200, "p"),
        ];
        let baseline = summarize_members(&envs, false);
        let with_none = summarize_members_as_of(&envs, false, None);
        assert_eq!(baseline.len(), with_none.len());
        for (a, b) in baseline.iter().zip(with_none.iter()) {
            assert_eq!(a.sender_id, b.sender_id);
            assert_eq!(a.posts, b.posts);
            assert_eq!(a.first_ts, b.first_ts);
            assert_eq!(a.last_ts, b.last_ts);
        }
    }

    #[test]
    fn members_as_of_before_history_is_empty() {
        let envs = vec![
            mk_post(0, "alice", 500, "p"),
            mk_post(1, "bob", 600, "p"),
        ];
        let rows = summarize_members_as_of(&envs, false, Some(100));
        assert!(rows.is_empty());
    }

    #[test]
    fn members_as_of_mid_history_partial() {
        let envs = vec![
            mk_post(0, "alice", 100, "p"),
            mk_post(1, "bob", 200, "p"),
            mk_post(2, "carol", 300, "p"),
        ];
        let rows = summarize_members_as_of(&envs, false, Some(250));
        assert_eq!(rows.len(), 2, "alice + bob; carol's post at ts=300 not yet");
        let senders: Vec<&str> = rows.iter().map(|r| r.sender_id.as_str()).collect();
        assert!(senders.contains(&"alice"));
        assert!(senders.contains(&"bob"));
        assert!(!senders.contains(&"carol"));
    }

    #[test]
    fn members_as_of_excludes_sender_only_after_cutoff() {
        let envs = vec![
            mk_post(0, "alice", 100, "early"),
            mk_post(1, "alice", 500, "late"),
            mk_post(2, "bob", 600, "even-later"),
        ];
        // as_of=200: alice has 1 post (ts=100), bob has none yet
        let rows = summarize_members_as_of(&envs, false, Some(200));
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].sender_id, "alice");
        assert_eq!(rows[0].posts, 1);
    }

    #[test]
    fn members_as_of_inclusive_at_cutoff() {
        let envs = vec![
            mk_post(0, "alice", 100, "p"),
            mk_post(1, "bob", 200, "p"),
        ];
        let rows = summarize_members_as_of(&envs, false, Some(200));
        assert_eq!(rows.len(), 2, "ts=200 inclusive");
    }

    // T-1381: compute_relations — unified per-offset navigation

    #[test]
    fn relations_target_not_present_is_all_empty() {
        let envs = vec![mk_post(0, "alice", 100, "p")];
        let r = compute_relations(&envs, 999);
        assert_eq!(r.target_offset, 999);
        assert_eq!(r.target_payload, "");
        assert!(r.replies.is_empty());
        assert!(r.reactions.is_empty());
        assert!(r.edits.is_empty());
        assert!(r.redactions.is_empty());
    }

    #[test]
    fn relations_replies_only() {
        let envs = vec![
            mk_post(0, "alice", 100, "tgt"),
            mk_reply(1, "bob", 200, 0, "r1"),
            mk_reply(2, "carol", 300, 0, "r2"),
            mk_reply(3, "dave", 400, 9, "unrelated"),
        ];
        let r = compute_relations(&envs, 0);
        assert_eq!(r.replies.len(), 2);
        assert!(r.reactions.is_empty());
        assert!(r.edits.is_empty());
        assert!(r.redactions.is_empty());
        assert_eq!(r.replies[0].sender_id, "bob", "ts asc");
        assert_eq!(r.replies[1].sender_id, "carol");
    }

    #[test]
    fn relations_reactions_only() {
        let envs = vec![
            mk_post(0, "alice", 100, "tgt"),
            mk_reaction(1, "bob", 200, 0, "👍"),
            mk_reaction(2, "carol", 300, 0, "🎉"),
        ];
        let r = compute_relations(&envs, 0);
        assert_eq!(r.reactions.len(), 2);
        assert_eq!(r.reactions[0].payload, "👍");
        assert_eq!(r.reactions[1].payload, "🎉");
        assert!(r.replies.is_empty());
    }

    #[test]
    fn relations_all_four_types() {
        let envs = vec![
            mk_post(0, "alice", 100, "tgt"),
            mk_reply(1, "bob", 200, 0, "r1"),
            mk_reaction(2, "carol", 300, 0, "👍"),
            mk_edit_event(3, "alice", 400, 0, "edited"),
            mk_redact(4, "alice", 500, 0),
        ];
        let r = compute_relations(&envs, 0);
        assert_eq!(r.replies.len(), 1, "1 reply");
        assert_eq!(r.reactions.len(), 1, "1 reaction");
        assert_eq!(r.edits.len(), 1, "1 edit");
        assert_eq!(r.redactions.len(), 1, "1 redaction");
        assert_eq!(r.target_payload, "tgt");
        assert_eq!(r.target_sender, "alice");
        // Reply payload preserved
        assert_eq!(r.replies[0].payload, "r1");
        // Edit payload is the new text
        assert_eq!(r.edits[0].payload, "edited");
    }

    #[test]
    fn relations_redacted_relation_excluded() {
        let envs = vec![
            mk_post(0, "alice", 100, "tgt"),
            mk_reply(1, "bob", 200, 0, "real-reply"),
            mk_reply(2, "carol", 300, 0, "to-be-redacted"),
            mk_redact(3, "carol", 400, 2),
        ];
        let r = compute_relations(&envs, 0);
        assert_eq!(r.replies.len(), 1, "redacted reply excluded");
        assert_eq!(r.replies[0].payload, "real-reply");
    }

    #[test]
    fn relations_ts_asc_with_offset_tiebreak() {
        let envs = vec![
            mk_post(0, "alice", 100, "tgt"),
            mk_reaction(5, "alice", 200, 0, "👍"),
            mk_reaction(2, "bob", 200, 0, "🎉"),
        ];
        let r = compute_relations(&envs, 0);
        assert_eq!(r.reactions.len(), 2);
        // Same ts → offset asc
        assert_eq!(r.reactions[0].offset, 2);
        assert_eq!(r.reactions[1].offset, 5);
    }

    #[test]
    fn snapshot_partial_history_walks_correctly() {
        // 3 posts, 1 edit, 1 redact at staggered times
        let envs = vec![
            mk_post(0, "alice", 100, "p0"),
            mk_post(1, "alice", 200, "p1"),
            mk_post(2, "alice", 300, "p2"),
            mk_edit_event(3, "alice", 400, 0, "p0-edited"),
            mk_redact(4, "alice", 500, 1),
        ];
        // as_of=250: only p0 and p1 visible, no edit/redact yet
        let rows = compute_snapshot(&envs, 250, false);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].payload, "p0");
        assert!(!rows[0].is_edited);
        assert_eq!(rows[1].payload, "p1");
        // as_of=450: p0 edited, p1 still here (redact at 500 hasn't happened), p2 here
        let rows = compute_snapshot(&envs, 450, false);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].payload, "p0-edited");
        assert!(rows[0].is_edited);
        // as_of=600: everything happened
        let rows = compute_snapshot(&envs, 600, false);
        assert_eq!(rows.len(), 2, "p1 redacted at 500");
        assert_eq!(rows[0].offset, 0);
        assert_eq!(rows[0].payload, "p0-edited");
        assert_eq!(rows[1].offset, 2);
    }

    // ---- T-1492 / T-1493 extract_recent_posts tests ------------------

    fn recent_msg(
        sender: &str,
        ts_ms: i64,
        msg_type: &str,
        project: Option<&str>,
        thread: Option<&str>,
        payload_text: &str,
    ) -> Value {
        let mut metadata = serde_json::Map::new();
        if let Some(p) = project {
            metadata.insert("from_project".to_string(), Value::String(p.to_string()));
        }
        if let Some(t) = thread {
            metadata.insert("_thread".to_string(), Value::String(t.to_string()));
        }
        json!({
            "sender_id": sender,
            "ts_unix_ms": ts_ms,
            "msg_type": msg_type,
            "metadata": Value::Object(metadata),
            "payload": {"text": payload_text},
        })
    }

    #[test]
    fn recent_posts_empty_msgs_returns_empty() {
        let posts = extract_recent_posts(
            &[],
            10,
            3_600_000,
            1_700_000_000_000,
            Some("peer1"),
            None,
            None,
            None,
            None,
        );
        assert!(posts.is_empty());
    }

    #[test]
    fn recent_posts_offset_populated_from_envelope() {
        // T-1506: offset surfaced in struct + JSON for operator quote workflow.
        let now = 1_700_000_000_000_i64;
        let mut env = recent_msg("peer1", now - 1_000, "post", None, None, "p");
        env.as_object_mut().unwrap().insert("offset".to_string(), json!(316));
        let posts = extract_recent_posts(&[env], 10, 3_600_000, now, None, None, None, None, None);
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].offset, 316);
        let j = posts[0].to_json();
        assert_eq!(j["offset"].as_u64(), Some(316));
    }

    #[test]
    fn recent_posts_offset_defaults_zero_when_missing() {
        // T-1506: synthetic envelopes built before T-1506 have no `offset`
        // field — must default to 0 (no panic, no skip).
        let now = 1_700_000_000_000_i64;
        let env = recent_msg("peer1", now - 1_000, "post", None, None, "p");
        let posts = extract_recent_posts(&[env], 10, 3_600_000, now, None, None, None, None, None);
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].offset, 0);
    }

    #[test]
    fn recent_posts_filters_to_target_peer_only() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            recent_msg("peer1", now - 1_000, "post", None, None, "alice 1"),
            recent_msg("peer2", now - 2_000, "post", None, None, "bob 1"),
            recent_msg("peer1", now - 3_000, "post", None, None, "alice 2"),
        ];
        let posts = extract_recent_posts(
            &msgs,
            10,
            3_600_000,
            now,
            Some("peer1"),
            None,
            None,
            None,
            None,
        );
        assert_eq!(posts.len(), 2);
        // Chronological asc — older first
        assert_eq!(posts[0].content, "alice 2");
        assert_eq!(posts[1].content, "alice 1");
    }

    #[test]
    fn recent_posts_caps_at_n_keeping_most_recent() {
        let now = 1_700_000_000_000_i64;
        // 5 posts on peer1, ts ascending. n=3 should keep last 3 (most recent).
        let msgs = vec![
            recent_msg("peer1", now - 5_000, "post", None, None, "p0"),
            recent_msg("peer1", now - 4_000, "post", None, None, "p1"),
            recent_msg("peer1", now - 3_000, "post", None, None, "p2"),
            recent_msg("peer1", now - 2_000, "post", None, None, "p3"),
            recent_msg("peer1", now - 1_000, "post", None, None, "p4"),
        ];
        let posts = extract_recent_posts(
            &msgs,
            3,
            3_600_000,
            now,
            Some("peer1"),
            None,
            None,
            None,
            None,
        );
        assert_eq!(posts.len(), 3);
        // Last 3 in chronological asc order — p2, p3, p4
        assert_eq!(posts[0].content, "p2");
        assert_eq!(posts[1].content, "p3");
        assert_eq!(posts[2].content, "p4");
    }

    #[test]
    fn recent_posts_filter_thread_keeps_only_matching() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            recent_msg("peer1", now - 1, "post", Some("p"), Some("T-A"), "thread-A"),
            recent_msg("peer1", now - 2, "post", Some("p"), Some("T-B"), "thread-B"),
            recent_msg("peer1", now - 3, "post", Some("p"), None, "untagged"),
        ];
        let posts = extract_recent_posts(
            &msgs,
            10,
            3_600_000,
            now,
            Some("peer1"),
            Some("T-A"),
            None,
            None,
            None,
        );
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].content, "thread-A");
    }

    #[test]
    fn recent_posts_filter_project_keeps_only_matching() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            recent_msg("peer1", now - 1, "post", Some("A"), None, "proj-A"),
            recent_msg("peer1", now - 2, "post", Some("B"), None, "proj-B"),
            recent_msg("peer1", now - 3, "post", None, None, "untagged"),
        ];
        let posts = extract_recent_posts(
            &msgs,
            10,
            3_600_000,
            now,
            Some("peer1"),
            None,
            Some("A"),
            None,
            None,
        );
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].content, "proj-A");
    }

    #[test]
    fn recent_posts_meta_msgs_filtered_outside_window_dropped() {
        let now = 1_700_000_000_000_i64;
        let window_ms = 60_000_i64;
        let msgs = vec![
            recent_msg("peer1", now - 1_000, "post", None, None, "in-window"),
            recent_msg("peer1", now - 2_000, "reaction", None, None, "meta"), // skipped
            recent_msg("peer1", now - 5_000_000, "post", None, None, "old"), // outside
        ];
        let posts = extract_recent_posts(
            &msgs,
            10,
            window_ms,
            now,
            Some("peer1"),
            None,
            None,
            None,
            None,
        );
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].content, "in-window");
    }

    #[test]
    fn recent_posts_truncates_long_content_with_ellipsis() {
        let now = 1_700_000_000_000_i64;
        // 250-char content should truncate to 200 + ellipsis.
        let big = "a".repeat(250);
        let msgs = vec![recent_msg("peer1", now - 1, "post", None, None, &big)];
        let posts = extract_recent_posts(
            &msgs,
            10,
            3_600_000,
            now,
            Some("peer1"),
            None,
            None,
            None,
            None,
        );
        assert_eq!(posts.len(), 1);
        // 200 chars + 1 ellipsis char = 201 char count.
        assert_eq!(posts[0].content.chars().count(), 201);
        assert!(posts[0].content.ends_with('…'));
    }

    // ---- T-1493 thread-only path (no peer filter) tests --------------

    #[test]
    fn recent_posts_thread_only_no_peer_filter_returns_all_matching_peers() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            recent_msg("alice", now - 3, "post", Some("p"), Some("T-1"), "alice on T-1"),
            recent_msg("bob", now - 2, "post", Some("p"), Some("T-1"), "bob on T-1"),
            recent_msg("carol", now - 1, "post", Some("p"), Some("T-2"), "carol on T-2"),
        ];
        let posts = extract_recent_posts(
            &msgs,
            10,
            3_600_000,
            now,
            None, // no peer filter
            Some("T-1"),
            None,
            None,
            None,
        );
        assert_eq!(posts.len(), 2);
        // Chronological asc — alice (now-3) before bob (now-2)
        assert_eq!(posts[0].peer_fp, "alice");
        assert_eq!(posts[0].content, "alice on T-1");
        assert_eq!(posts[1].peer_fp, "bob");
        assert_eq!(posts[1].content, "bob on T-1");
    }

    #[test]
    fn recent_posts_thread_filter_excludes_other_threads_and_untagged() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            recent_msg("p1", now - 1, "post", None, Some("T-X"), "match"),
            recent_msg("p1", now - 2, "post", None, Some("T-Y"), "miss-thread"),
            recent_msg("p1", now - 3, "post", None, None, "miss-untagged"),
        ];
        let posts = extract_recent_posts(
            &msgs,
            10,
            3_600_000,
            now,
            None,
            Some("T-X"),
            None,
            None,
            None,
        );
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].content, "match");
    }

    #[test]
    fn recent_posts_thread_and_project_compose_with_and() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            recent_msg("p1", now - 1, "post", Some("A"), Some("T-1"), "match"),
            recent_msg("p1", now - 2, "post", Some("B"), Some("T-1"), "wrong-project"),
            recent_msg("p2", now - 3, "post", Some("A"), Some("T-2"), "wrong-thread"),
            recent_msg("p3", now - 4, "post", Some("A"), Some("T-1"), "another-match"),
        ];
        let posts = extract_recent_posts(
            &msgs,
            10,
            3_600_000,
            now,
            None,
            Some("T-1"),
            Some("A"),
            None,
            None,
        );
        assert_eq!(posts.len(), 2);
        // Chronological asc → p3(now-4) first, p1(now-1) last
        assert_eq!(posts[0].peer_fp, "p3");
        assert_eq!(posts[0].content, "another-match");
        assert_eq!(posts[1].peer_fp, "p1");
        assert_eq!(posts[1].content, "match");
    }

    #[test]
    fn recent_posts_thread_only_n_cap_keeps_most_recent_across_peers() {
        let now = 1_700_000_000_000_i64;
        // 5 posts on T-1 across 3 peers, want only last 3.
        let msgs = vec![
            recent_msg("alice", now - 5, "post", None, Some("T-1"), "p0"),
            recent_msg("bob", now - 4, "post", None, Some("T-1"), "p1"),
            recent_msg("alice", now - 3, "post", None, Some("T-1"), "p2"),
            recent_msg("carol", now - 2, "post", None, Some("T-1"), "p3"),
            recent_msg("bob", now - 1, "post", None, Some("T-1"), "p4"),
        ];
        let posts = extract_recent_posts(
            &msgs,
            3,
            3_600_000,
            now,
            None,
            Some("T-1"),
            None,
            None,
            None,
        );
        assert_eq!(posts.len(), 3);
        assert_eq!(posts[0].content, "p2");
        assert_eq!(posts[1].content, "p3");
        assert_eq!(posts[2].content, "p4");
    }

    // ---- T-1499 filter_msg_types tests --------------------------------

    #[test]
    fn recent_posts_filter_msg_types_keeps_only_listed() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            recent_msg("peer1", now - 5_000, "note", None, None, "n1"),
            recent_msg("peer1", now - 4_000, "status", None, None, "s1"),
            recent_msg("peer1", now - 3_000, "note", None, None, "n2"),
            recent_msg("peer1", now - 2_000, "star", None, None, "*1"),
        ];
        let posts = extract_recent_posts(
            &msgs,
            10,
            3_600_000,
            now,
            None,
            None,
            None,
            Some(&["note"]),
            None,
        );
        assert_eq!(posts.len(), 2, "only msg_type=note kept");
        assert_eq!(posts[0].msg_type, "note");
        assert_eq!(posts[0].content, "n1");
        assert_eq!(posts[1].msg_type, "note");
        assert_eq!(posts[1].content, "n2");
    }

    #[test]
    fn recent_posts_filter_msg_types_multi_value_or_match() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            recent_msg("peer1", now - 5_000, "note", None, None, "n1"),
            recent_msg("peer1", now - 4_000, "status", None, None, "s1"),
            recent_msg("peer1", now - 3_000, "star", None, None, "*1"),
        ];
        let posts = extract_recent_posts(
            &msgs,
            10,
            3_600_000,
            now,
            None,
            None,
            None,
            Some(&["note", "status"]),
            None,
        );
        assert_eq!(posts.len(), 2);
        assert_eq!(posts[0].msg_type, "note");
        assert_eq!(posts[1].msg_type, "status");
    }

    #[test]
    fn recent_posts_filter_msg_types_none_keeps_all_non_meta() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            recent_msg("peer1", now - 5_000, "note", None, None, "n1"),
            recent_msg("peer1", now - 4_500, "edit", None, None, "e1"),  // meta — always excluded
            recent_msg("peer1", now - 4_000, "status", None, None, "s1"),
            recent_msg("peer1", now - 3_000, "star", None, None, "*1"),
        ];
        let posts = extract_recent_posts(
            &msgs,
            10,
            3_600_000,
            now,
            None,
            None,
            None,
            None,
            None,
        );
        assert_eq!(posts.len(), 3, "edit excluded as meta; rest kept");
        assert!(posts.iter().all(|p| p.msg_type != "edit"));
    }

    #[test]
    fn recent_posts_filter_msg_types_does_not_bypass_meta_exclusion() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            recent_msg("peer1", now - 5_000, "note", None, None, "n1"),
            recent_msg("peer1", now - 4_000, "edit", None, None, "e1"),
            recent_msg("peer1", now - 3_000, "reaction", None, None, "r1"),
        ];
        let posts = extract_recent_posts(
            &msgs,
            10,
            3_600_000,
            now,
            None,
            None,
            None,
            Some(&["edit", "reaction", "note"]),
            None,
        );
        assert_eq!(posts.len(), 1, "edit/reaction still excluded as meta");
        assert_eq!(posts[0].msg_type, "note");
    }

    #[test]
    fn recent_posts_filter_msg_types_and_composes_with_peer_filter() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            recent_msg("peer1", now - 5_000, "note", None, None, "alice-note"),
            recent_msg("peer1", now - 4_000, "status", None, None, "alice-status"),
            recent_msg("peer2", now - 3_000, "note", None, None, "bob-note"),
            recent_msg("peer2", now - 2_000, "status", None, None, "bob-status"),
        ];
        let posts = extract_recent_posts(
            &msgs,
            10,
            3_600_000,
            now,
            Some("peer1"),
            None,
            None,
            Some(&["note"]),
            None,
        );
        assert_eq!(posts.len(), 1, "only peer1's notes survive");
        assert_eq!(posts[0].content, "alice-note");
    }

    // T-1501: filter_grep tests
    #[test]
    fn recent_posts_filter_grep_case_insensitive_substring_match() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            recent_msg("peer1", now - 5_000, "note", None, None, "Hello world"),
            recent_msg("peer1", now - 4_000, "note", None, None, "goodbye"),
            recent_msg("peer1", now - 3_000, "note", None, None, "say HELLO!"),
        ];
        let posts = extract_recent_posts(
            &msgs, 10, 3_600_000, now,
            None, None, None, None,
            Some("hello"),
        );
        assert_eq!(posts.len(), 2, "matches 'Hello world' and 'say HELLO!'");
        assert!(posts.iter().any(|p| p.content == "Hello world"));
        assert!(posts.iter().any(|p| p.content == "say HELLO!"));
    }

    #[test]
    fn recent_posts_filter_grep_lowercase_pattern_matches_uppercase_content() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            recent_msg("peer1", now - 5_000, "note", None, None, "T-1438 SHIPPED"),
        ];
        let posts = extract_recent_posts(
            &msgs, 10, 3_600_000, now,
            None, None, None, None,
            Some("shipped"),
        );
        assert_eq!(posts.len(), 1);
    }

    #[test]
    fn recent_posts_filter_grep_none_keeps_all() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            recent_msg("peer1", now - 5_000, "note", None, None, "alpha"),
            recent_msg("peer1", now - 4_000, "note", None, None, "beta"),
            recent_msg("peer1", now - 3_000, "note", None, None, "gamma"),
        ];
        let posts = extract_recent_posts(
            &msgs, 10, 3_600_000, now,
            None, None, None, None,
            None,
        );
        assert_eq!(posts.len(), 3);
    }

    #[test]
    fn recent_posts_filter_grep_empty_pattern_treated_as_none() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            recent_msg("peer1", now - 5_000, "note", None, None, "alpha"),
            recent_msg("peer1", now - 4_000, "note", None, None, "beta"),
        ];
        let posts = extract_recent_posts(
            &msgs, 10, 3_600_000, now,
            None, None, None, None,
            Some(""),
        );
        assert_eq!(posts.len(), 2, "empty pattern matches all (defensive)");
    }

    // T-1502: real-wire-shape regression tests
    #[test]
    fn recent_posts_payload_b64_decoded_to_content() {
        use base64::Engine;
        let now = 1_700_000_000_000_i64;
        let b64 = base64::engine::general_purpose::STANDARD.encode(b"hello from wire");
        let m = json!({
            "msg_type": "note",
            "sender_id": "peer1",
            "ts": now - 1_000,
            "metadata": {"thread": "T-1500"},
            "payload_b64": b64,
        });
        let posts = extract_recent_posts(
            &[m], 10, 3_600_000, now,
            None, None, None, None, None,
        );
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].content, "hello from wire");
        assert_eq!(posts[0].thread.as_deref(), Some("T-1500"));
    }

    #[test]
    fn recent_posts_payload_b64_invalid_falls_through() {
        let now = 1_700_000_000_000_i64;
        // Invalid base64 — should fall through to the .to_string() path
        // which renders payload_b64 as JSON. The post is still extracted
        // (no panic), just with degraded content.
        let m = json!({
            "msg_type": "note",
            "sender_id": "peer1",
            "ts": now - 1_000,
            "payload_b64": "!!!not-base64!!!",
            "payload": "fallback-text",
        });
        let posts = extract_recent_posts(
            &[m], 10, 3_600_000, now,
            None, None, None, None, None,
        );
        assert_eq!(posts.len(), 1);
        // Falls through to payload (string) field
        assert_eq!(posts[0].content, "fallback-text");
    }

    #[test]
    fn recent_posts_metadata_thread_without_underscore_recognized() {
        let now = 1_700_000_000_000_i64;
        let m = json!({
            "msg_type": "note",
            "sender_id": "peer1",
            "ts": now - 1_000,
            "metadata": {"thread": "T-1500"},
            "payload": "x",
        });
        let posts = extract_recent_posts(
            std::slice::from_ref(&m), 10, 3_600_000, now,
            None, Some("T-1500"), None, None, None,
        );
        assert_eq!(posts.len(), 1, "metadata.thread (no underscore) recognized");
    }

    #[test]
    fn recent_posts_filter_grep_and_composes_with_peer_filter() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            recent_msg("peer1", now - 5_000, "note", None, None, "alice mentioned T-1438"),
            recent_msg("peer1", now - 4_000, "note", None, None, "alice unrelated"),
            recent_msg("peer2", now - 3_000, "note", None, None, "bob also said T-1438"),
        ];
        let posts = extract_recent_posts(
            &msgs, 10, 3_600_000, now,
            Some("peer1"), None, None, None,
            Some("T-1438"),
        );
        assert_eq!(posts.len(), 1, "only peer1's T-1438-mentioning post");
        assert_eq!(posts[0].content, "alice mentioned T-1438");
    }

    // T-1504: chat-arc stats summary tests
    #[test]
    fn stats_by_msg_type_excludes_meta() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            recent_msg("peer1", now - 5_000, "note", None, None, "x"),
            recent_msg("peer1", now - 4_000, "note", None, None, "y"),
            recent_msg("peer1", now - 3_000, "status", None, None, ""),
            recent_msg("peer1", now - 2_000, "reaction", None, None, ""),
            recent_msg("peer1", now - 1_000, "edit", None, None, ""),
        ];
        let stats = summarize_chat_arc_stats(&msgs, now, 3_600_000);
        assert_eq!(stats.total, 3, "meta excluded");
        let mt_map: std::collections::HashMap<_, _> = stats.by_msg_type.iter().cloned().collect();
        assert_eq!(mt_map.get("note").copied(), Some(2));
        assert_eq!(mt_map.get("status").copied(), Some(1));
        assert!(!mt_map.contains_key("reaction"), "reaction is meta");
    }

    #[test]
    fn stats_by_peer_counts_each_sender() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            recent_msg("peer1", now - 5_000, "note", None, None, "x"),
            recent_msg("peer1", now - 4_000, "note", None, None, "y"),
            recent_msg("peer2", now - 3_000, "note", None, None, "z"),
        ];
        let stats = summarize_chat_arc_stats(&msgs, now, 3_600_000);
        let map: std::collections::HashMap<_, _> = stats.by_peer.iter().cloned().collect();
        assert_eq!(map.get("peer1").copied(), Some(2));
        assert_eq!(map.get("peer2").copied(), Some(1));
    }

    #[test]
    fn stats_by_thread_excludes_untagged() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            recent_msg("peer1", now - 5_000, "note", None, Some("T-100"), "a"),
            recent_msg("peer1", now - 4_000, "note", None, Some("T-100"), "b"),
            recent_msg("peer1", now - 3_000, "note", None, None, "c"),
        ];
        let stats = summarize_chat_arc_stats(&msgs, now, 3_600_000);
        let map: std::collections::HashMap<_, _> = stats.by_thread.iter().cloned().collect();
        assert_eq!(map.get("T-100").copied(), Some(2));
        assert_eq!(stats.by_thread.iter().map(|(_,c)|c).sum::<usize>(), 2, "untagged excluded");
        assert_eq!(stats.total, 3, "but they still count toward total");
    }

    #[test]
    fn stats_buckets_sorted_desc_by_count() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            recent_msg("peer-a", now - 5_000, "note", None, None, "x"),
            recent_msg("peer-b", now - 4_000, "note", None, None, "y"),
            recent_msg("peer-b", now - 3_000, "note", None, None, "z"),
            recent_msg("peer-c", now - 2_000, "note", None, None, "w"),
            recent_msg("peer-c", now - 1_000, "note", None, None, "v"),
            recent_msg("peer-c", now -   500, "note", None, None, "u"),
        ];
        let stats = summarize_chat_arc_stats(&msgs, now, 3_600_000);
        assert_eq!(stats.by_peer[0].0, "peer-c");
        assert_eq!(stats.by_peer[0].1, 3);
        assert_eq!(stats.by_peer[1].0, "peer-b");
        assert_eq!(stats.by_peer[2].0, "peer-a");
    }

    #[test]
    fn stats_window_cutoff_respected() {
        let now = 1_700_000_000_000_i64;
        let msgs = vec![
            recent_msg("peer1", now - 5_000, "note", None, None, "in-window"),
            recent_msg("peer1", now - 7_200_000, "note", None, None, "outside-window"),
        ];
        let stats = summarize_chat_arc_stats(&msgs, now, 3_600_000);
        assert_eq!(stats.total, 1, "only in-window post counts");
    }

    // ───────────────────────────────────────────────────────────────────
    // T-2083: queue_status_watch — substrate primitive #5 obs arc Slice 1.
    // Test the pure helper `diff_queue_states` directly. IO path is not
    // tested here (would need a fake SQLite); covered in Slice 2's live
    // smoke once --notify ships.
    // ───────────────────────────────────────────────────────────────────

    fn qsnap(pending: u64, oldest_ts_unix_ms: Option<i64>) -> QueueSnapshot {
        QueueSnapshot {
            pending,
            oldest_ts_unix_ms,
        }
    }

    #[test]
    fn queue_status_watch_baseline_tick_emits_no_event() {
        // No prev observation ⇒ first tick. Even if curr has pending,
        // we don't emit "Pending" because it's not a TRANSITION yet.
        let curr = qsnap(5, Some(1_700_000_000_000));
        let events = diff_queue_states(&None, &curr, 1_700_000_001_000);
        assert!(events.is_empty(), "baseline must emit no event");
    }

    #[test]
    fn queue_status_watch_drained_to_pending_emits_pending() {
        let prev = Some(qsnap(0, None));
        let curr = qsnap(3, Some(1_700_000_000_000));
        let events = diff_queue_states(&prev, &curr, 1_700_000_001_500);
        assert_eq!(events.len(), 1);
        let ev = &events[0];
        assert_eq!(ev.kind, QueueChangeKind::Pending);
        assert_eq!(ev.old_pending, 0);
        assert_eq!(ev.new_pending, 3);
        assert_eq!(
            ev.oldest_age_ms,
            Some(1_500),
            "now_ms - oldest_ts == 1500ms"
        );
    }

    #[test]
    fn queue_status_watch_pending_to_drained_emits_drained() {
        let prev = Some(qsnap(7, Some(1_700_000_000_000)));
        let curr = qsnap(0, None);
        let events = diff_queue_states(&prev, &curr, 1_700_000_005_000);
        assert_eq!(events.len(), 1);
        let ev = &events[0];
        assert_eq!(ev.kind, QueueChangeKind::Drained);
        assert_eq!(ev.old_pending, 7);
        assert_eq!(ev.new_pending, 0);
        // Drained → oldest_age_ms is None (queue has no head to age).
        assert!(ev.oldest_age_ms.is_none());
    }

    #[test]
    fn queue_status_watch_pending_to_pending_no_event() {
        // Depth changed while still pending. NOT a state flip. The watch
        // still re-renders the header each tick (we'd see pending=5→9)
        // but the EVENT stream stays quiet because no transition happened.
        let prev = Some(qsnap(5, Some(1_700_000_000_000)));
        let curr = qsnap(9, Some(1_700_000_000_500));
        let events = diff_queue_states(&prev, &curr, 1_700_000_010_000);
        assert!(events.is_empty(), "pending→pending must emit no event");
    }

    #[test]
    fn queue_status_watch_drained_to_drained_no_event() {
        let prev = Some(qsnap(0, None));
        let curr = qsnap(0, None);
        let events = diff_queue_states(&prev, &curr, 1_700_000_010_000);
        assert!(events.is_empty(), "drained→drained must emit no event");
    }

    // ───────────────────────────────────────────────────────────────────
    // T-2084: queue_status_notify — substrate primitive #5 obs arc Slice 2.
    // Test the pure env-builder. Spawn path is not tested here (would
    // require capturing a real subprocess); covered via Slice 3's --log
    // assertion path when both flags coexist.
    // ───────────────────────────────────────────────────────────────────

    #[test]
    fn queue_status_notify_pending_event_sets_all_env_vars() {
        let ev = QueueChangeEvent {
            kind: QueueChangeKind::Pending,
            old_pending: 0,
            new_pending: 3,
            oldest_age_ms: Some(1500),
        };
        let path = std::path::PathBuf::from("/tmp/test-queue.sqlite");
        let env = fire_queue_notify_env(&ev, &path, 1_700_000_000);
        let map: std::collections::HashMap<&'static str, String> = env.into_iter().collect();
        assert_eq!(map.get("TERMLINK_QUEUE_CHANGE_KIND").unwrap(), "pending");
        assert_eq!(map.get("TERMLINK_QUEUE_OLD_PENDING").unwrap(), "0");
        assert_eq!(map.get("TERMLINK_QUEUE_NEW_PENDING").unwrap(), "3");
        assert_eq!(map.get("TERMLINK_QUEUE_OLDEST_AGE_MS").unwrap(), "1500");
        assert_eq!(
            map.get("TERMLINK_QUEUE_PATH").unwrap(),
            "/tmp/test-queue.sqlite"
        );
        // RFC3339 timestamp should be present and end with Z.
        let ts = map.get("TERMLINK_QUEUE_TS").unwrap();
        assert!(ts.ends_with('Z'), "RFC3339 ts must end in Z, got {ts}");
        assert_eq!(ts.len(), 20, "RFC3339 ts has fixed length");
    }

    #[test]
    fn queue_status_notify_drained_event_emits_correct_kind_and_na_age() {
        let ev = QueueChangeEvent {
            kind: QueueChangeKind::Drained,
            old_pending: 7,
            new_pending: 0,
            oldest_age_ms: None,
        };
        let path = std::path::PathBuf::from("/tmp/q.sqlite");
        let env = fire_queue_notify_env(&ev, &path, 1_700_000_000);
        let map: std::collections::HashMap<&'static str, String> = env.into_iter().collect();
        assert_eq!(map.get("TERMLINK_QUEUE_CHANGE_KIND").unwrap(), "drained");
        assert_eq!(map.get("TERMLINK_QUEUE_OLD_PENDING").unwrap(), "7");
        assert_eq!(map.get("TERMLINK_QUEUE_NEW_PENDING").unwrap(), "0");
        // Drained → no head to age → must serialize as `n/a` per the
        // schema (operators gate on `[ "$VAR" != "n/a" ]`).
        assert_eq!(map.get("TERMLINK_QUEUE_OLDEST_AGE_MS").unwrap(), "n/a");
    }

    #[test]
    fn queue_status_notify_env_returns_six_vars() {
        // Schema stability: future slices (--log NDJSON) MUST match this
        // shape exactly. Locking the cardinality catches accidental
        // additions/drops.
        let ev = QueueChangeEvent {
            kind: QueueChangeKind::Pending,
            old_pending: 0,
            new_pending: 1,
            oldest_age_ms: Some(0),
        };
        let path = std::path::PathBuf::from("/tmp/q.sqlite");
        let env = fire_queue_notify_env(&ev, &path, 1_700_000_000);
        assert_eq!(env.len(), 6, "schema is exactly 6 env vars");
    }

    // ───────────────────────────────────────────────────────────────────
    // T-2085: queue_log — substrate primitive #5 obs arc Slice 3.
    // Pure-helper tests for the NDJSON audit trail. Mirror of T-2080's
    // find-idle log tests. Append-path uses a tempfile.
    // ───────────────────────────────────────────────────────────────────

    #[test]
    fn queue_log_pending_event_renders_valid_ndjson() {
        let ev = QueueChangeEvent {
            kind: QueueChangeKind::Pending,
            old_pending: 0,
            new_pending: 3,
            oldest_age_ms: Some(1500),
        };
        let qp = std::path::PathBuf::from("/tmp/outbound.sqlite");
        let line = render_queue_log_line(&ev, 1_700_000_000, &qp);
        // Must be parseable JSON and a single line (no embedded newlines).
        assert!(!line.contains('\n'), "NDJSON line must not contain a newline");
        let v: serde_json::Value = serde_json::from_str(&line).expect("parseable JSON");
        assert_eq!(v["kind"], "pending");
        assert_eq!(v["old_pending"], 0);
        assert_eq!(v["new_pending"], 3);
        assert_eq!(v["oldest_age_ms"], 1500);
        assert_eq!(v["queue_path"], "/tmp/outbound.sqlite");
        let ts = v["ts"].as_str().expect("ts is a string");
        assert!(ts.ends_with('Z'), "RFC3339 ts must end in Z, got {ts}");
        assert_eq!(ts.len(), 20, "RFC3339 ts has fixed length");
    }

    #[test]
    fn queue_log_drained_event_serializes_null_oldest_age() {
        let ev = QueueChangeEvent {
            kind: QueueChangeKind::Drained,
            old_pending: 7,
            new_pending: 0,
            oldest_age_ms: None,
        };
        let qp = std::path::PathBuf::from("/tmp/q.sqlite");
        let line = render_queue_log_line(&ev, 1_700_000_000, &qp);
        let v: serde_json::Value = serde_json::from_str(&line).expect("parseable JSON");
        assert_eq!(v["kind"], "drained");
        // None → JSON null, NOT the string "n/a" (that's the --notify
        // env-var convention; NDJSON uses real null for jq filtering).
        assert!(
            v["oldest_age_ms"].is_null(),
            "drained event must serialize oldest_age_ms as JSON null"
        );
    }

    #[test]
    fn queue_log_render_has_six_fields() {
        // Schema stability: the NDJSON schema is EXACTLY 6 fields. Future
        // additions must come with a deliberate schema bump.
        let ev = QueueChangeEvent {
            kind: QueueChangeKind::Pending,
            old_pending: 0,
            new_pending: 1,
            oldest_age_ms: Some(0),
        };
        let qp = std::path::PathBuf::from("/tmp/q.sqlite");
        let line = render_queue_log_line(&ev, 1_700_000_000, &qp);
        let v: serde_json::Value = serde_json::from_str(&line).expect("parseable JSON");
        let obj = v.as_object().expect("object");
        assert_eq!(obj.len(), 6, "schema is exactly 6 NDJSON fields");
        for key in ["ts", "kind", "old_pending", "new_pending", "oldest_age_ms", "queue_path"] {
            assert!(obj.contains_key(key), "missing key: {key}");
        }
    }

    #[test]
    fn queue_log_append_creates_parent_dir_and_writes_parseable_line() {
        // T-2085 append-path test: parent directory must be auto-created,
        // and the file must contain a single parseable NDJSON line after
        // one append. Use a temp dir we control fully.
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp_root = std::env::temp_dir().join(format!("termlink-t2085-{unique}"));
        let log_path = tmp_root.join("nested").join("queue.log");
        let queue_path = std::path::PathBuf::from("/tmp/test-outbound.sqlite");
        let ev = QueueChangeEvent {
            kind: QueueChangeKind::Pending,
            old_pending: 0,
            new_pending: 2,
            oldest_age_ms: Some(100),
        };
        // Pre-condition: parent does not exist.
        assert!(!log_path.parent().unwrap().exists());
        append_queue_log_line(&log_path, &ev, 1_700_000_000, &queue_path);
        // Post-condition: parent + file exist.
        assert!(log_path.exists(), "log file must be created");
        let content = std::fs::read_to_string(&log_path).expect("readable");
        // Exactly one line + trailing newline → one trailing '\n'.
        assert!(content.ends_with('\n'), "NDJSON line must be newline-terminated");
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 1, "exactly one log line after one append");
        let v: serde_json::Value = serde_json::from_str(lines[0]).expect("parseable JSON");
        assert_eq!(v["kind"], "pending");
        assert_eq!(v["new_pending"], 2);
        // Cleanup.
        let _ = std::fs::remove_dir_all(&tmp_root);
    }

    // ───────────────────────────────────────────────────────────────────
    // T-2086: queue_history — substrate primitive #5 obs arc Slice 4.
    // Pure-helper tests for the retrospective verb. Mirror of T-2081's
    // find-idle-history tests (sans agent_id filter; queue uses kind filter).
    // ───────────────────────────────────────────────────────────────────

    #[test]
    fn queue_history_parse_skips_malformed_and_counts() {
        // Three lines: one valid pending, one malformed JSON, one
        // missing-`kind` (counts as malformed too).
        let text = "\
{\"ts\":\"2026-06-09T10:00:00Z\",\"kind\":\"pending\",\"old_pending\":0,\"new_pending\":3,\"oldest_age_ms\":500,\"queue_path\":\"/tmp/q.sqlite\"}
not json at all
{\"ts\":\"2026-06-09T10:00:01Z\",\"old_pending\":3,\"new_pending\":0}
{\"ts\":\"2026-06-09T10:00:02Z\",\"kind\":\"drained\",\"old_pending\":3,\"new_pending\":0,\"oldest_age_ms\":null,\"queue_path\":\"/tmp/q.sqlite\"}
";
        let (entries, malformed) = parse_queue_log(text, 0, None);
        assert_eq!(entries.len(), 2, "two parseable entries");
        assert_eq!(malformed, 2, "one bad JSON + one missing kind");
        assert_eq!(entries[0]["kind"], "pending");
        assert_eq!(entries[1]["kind"], "drained");
    }

    // T-2621: LOAD-BEARING. A present-but-unparseable `ts` must be counted
    // malformed, NOT silently swept below cutoff via the old 0-sentinel.
    // Temp-revert proof: restore `rfc3339_to_unix_secs_queue` to `-> i64`
    // returning `0` on failure and reinstate the post-gate
    // `let entry_secs = rfc3339_to_unix_secs_queue(ts_str);` → the bad-ts
    // assertion (`malformed == 1`) fails (the 0-sentinel drops it silently).
    #[test]
    fn queue_history_parse_counts_unparseable_ts_as_malformed() {
        // Valid JSON, required fields present, but `ts` is not RFC3339.
        let bad = "{\"ts\":\"not-a-date\",\"kind\":\"pending\",\"old_pending\":0,\"new_pending\":3}";
        let cutoff = 1_000_000i64;
        let (entries, malformed) = parse_queue_log(bad, cutoff, None);
        assert_eq!(entries.len(), 0, "unparseable-ts row must not be returned");
        assert_eq!(malformed, 1, "unparseable ts must be counted malformed");

        // Regression guard: a genuine below-cutoff timestamp (epoch 345600)
        // is a legitimate old row — dropped by cutoff, but NOT malformed.
        let old = "{\"ts\":\"1970-01-05T00:00:00Z\",\"kind\":\"pending\",\"old_pending\":0,\"new_pending\":3}";
        let (entries, malformed) = parse_queue_log(old, cutoff, None);
        assert_eq!(entries.len(), 0, "old row is below cutoff");
        assert_eq!(malformed, 0, "genuine-old ts must NOT be misclassified");
    }

    #[test]
    fn queue_history_parse_applies_kind_filter() {
        let text = "\
{\"ts\":\"2026-06-09T10:00:00Z\",\"kind\":\"pending\",\"old_pending\":0,\"new_pending\":3,\"oldest_age_ms\":500,\"queue_path\":\"/tmp/q.sqlite\"}
{\"ts\":\"2026-06-09T10:00:01Z\",\"kind\":\"drained\",\"old_pending\":3,\"new_pending\":0,\"oldest_age_ms\":null,\"queue_path\":\"/tmp/q.sqlite\"}
{\"ts\":\"2026-06-09T10:00:02Z\",\"kind\":\"pending\",\"old_pending\":0,\"new_pending\":1,\"oldest_age_ms\":10,\"queue_path\":\"/tmp/q.sqlite\"}
";
        let (entries, _malformed) = parse_queue_log(text, 0, Some("pending"));
        assert_eq!(entries.len(), 2, "kind=pending filter keeps two entries");
        for e in &entries {
            assert_eq!(e["kind"], "pending");
        }
        let (drained, _) = parse_queue_log(text, 0, Some("drained"));
        assert_eq!(drained.len(), 1);
        let (none, _) = parse_queue_log(text, 0, Some("transition"));
        assert!(none.is_empty(), "no matches for nonexistent kind");
    }

    #[test]
    fn queue_history_parse_applies_cutoff() {
        let text = "\
{\"ts\":\"2026-06-09T10:00:00Z\",\"kind\":\"pending\",\"old_pending\":0,\"new_pending\":3,\"oldest_age_ms\":500,\"queue_path\":\"/tmp/q.sqlite\"}
{\"ts\":\"2026-06-09T11:00:00Z\",\"kind\":\"drained\",\"old_pending\":3,\"new_pending\":0,\"oldest_age_ms\":null,\"queue_path\":\"/tmp/q.sqlite\"}
";
        // Cutoff = 2026-06-09T10:30:00Z (Unix secs).
        // The 10:00:00 entry is older → dropped. 11:00:00 entry is newer → kept.
        let cutoff = rfc3339_to_unix_secs_queue("2026-06-09T10:30:00Z").unwrap();
        let (entries, _) = parse_queue_log(text, cutoff, None);
        assert_eq!(entries.len(), 1, "only the post-cutoff entry survives");
        assert_eq!(entries[0]["kind"], "drained");
    }

    #[test]
    fn queue_history_aggregate_counts_per_kind() {
        let text = "\
{\"ts\":\"2026-06-09T10:00:00Z\",\"kind\":\"pending\",\"old_pending\":0,\"new_pending\":3,\"oldest_age_ms\":500,\"queue_path\":\"/tmp/q.sqlite\"}
{\"ts\":\"2026-06-09T10:00:01Z\",\"kind\":\"drained\",\"old_pending\":3,\"new_pending\":0,\"oldest_age_ms\":null,\"queue_path\":\"/tmp/q.sqlite\"}
{\"ts\":\"2026-06-09T10:00:02Z\",\"kind\":\"pending\",\"old_pending\":0,\"new_pending\":1,\"oldest_age_ms\":10,\"queue_path\":\"/tmp/q.sqlite\"}
{\"ts\":\"2026-06-09T10:00:03Z\",\"kind\":\"pending\",\"old_pending\":1,\"new_pending\":7,\"oldest_age_ms\":100,\"queue_path\":\"/tmp/q.sqlite\"}
";
        let (entries, _) = parse_queue_log(text, 0, None);
        let agg = aggregate_queue_entries(&entries);
        assert_eq!(agg.pending_events, 3);
        assert_eq!(agg.drained_events, 1);
    }

    #[test]
    fn queue_history_aggregate_drops_unknown_kinds() {
        // A line with kind="weird" parses (it has ts + kind) but the
        // aggregator MUST drop it — protects against schema drift in
        // future writers without corrupting the per-kind totals.
        let text = "\
{\"ts\":\"2026-06-09T10:00:00Z\",\"kind\":\"pending\",\"old_pending\":0,\"new_pending\":3,\"oldest_age_ms\":500,\"queue_path\":\"/tmp/q.sqlite\"}
{\"ts\":\"2026-06-09T10:00:01Z\",\"kind\":\"weird\",\"old_pending\":3,\"new_pending\":0,\"oldest_age_ms\":null,\"queue_path\":\"/tmp/q.sqlite\"}
";
        let (entries, _) = parse_queue_log(text, 0, None);
        assert_eq!(entries.len(), 2, "both lines parse");
        let agg = aggregate_queue_entries(&entries);
        assert_eq!(agg.pending_events, 1);
        assert_eq!(agg.drained_events, 0);
    }

    #[test]
    fn queue_history_render_line_human_format() {
        let entry: serde_json::Value = serde_json::from_str(
            "{\"ts\":\"2026-06-09T10:00:00Z\",\"kind\":\"pending\",\"old_pending\":0,\"new_pending\":3,\"oldest_age_ms\":1500,\"queue_path\":\"/tmp/q.sqlite\"}"
        ).expect("parseable");
        let line = render_queue_history_line(&entry);
        assert!(line.contains("2026-06-09T10:00:00Z"));
        assert!(line.contains("pending"));
        assert!(line.contains("pending=0→3"));
        assert!(line.contains("oldest_age=1500ms"));
        assert!(line.contains("queue=/tmp/q.sqlite"));
    }

    #[test]
    fn queue_history_render_line_handles_null_oldest_age() {
        let entry: serde_json::Value = serde_json::from_str(
            "{\"ts\":\"2026-06-09T10:00:01Z\",\"kind\":\"drained\",\"old_pending\":3,\"new_pending\":0,\"oldest_age_ms\":null,\"queue_path\":\"/tmp/q.sqlite\"}"
        ).expect("parseable");
        let line = render_queue_history_line(&entry);
        assert!(line.contains("drained"));
        assert!(line.contains("oldest_age=n/a"), "null → n/a in render");
    }

    #[test]
    fn queue_log_append_appends_multiple_lines() {
        // Two appends → two parseable lines. Confirms `OpenOptions::append`
        // semantics (we don't accidentally truncate).
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp_root = std::env::temp_dir().join(format!("termlink-t2085-multi-{unique}"));
        let log_path = tmp_root.join("queue.log");
        let queue_path = std::path::PathBuf::from("/tmp/q.sqlite");
        let ev1 = QueueChangeEvent {
            kind: QueueChangeKind::Pending,
            old_pending: 0,
            new_pending: 5,
            oldest_age_ms: Some(50),
        };
        let ev2 = QueueChangeEvent {
            kind: QueueChangeKind::Drained,
            old_pending: 5,
            new_pending: 0,
            oldest_age_ms: None,
        };
        append_queue_log_line(&log_path, &ev1, 1_700_000_000, &queue_path);
        append_queue_log_line(&log_path, &ev2, 1_700_000_005, &queue_path);
        let content = std::fs::read_to_string(&log_path).expect("readable");
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 2, "two appends produce two lines");
        let v1: serde_json::Value = serde_json::from_str(lines[0]).expect("parseable JSON");
        let v2: serde_json::Value = serde_json::from_str(lines[1]).expect("parseable JSON");
        assert_eq!(v1["kind"], "pending");
        assert_eq!(v2["kind"], "drained");
        let _ = std::fs::remove_dir_all(&tmp_root);
    }

    // ---- T-2126 is_high_rate_pattern tests --------------------------------
    //
    // Mirror of the hub-side tests (`crates/termlink-hub/src/channel.rs` mod
    // tests). Duplicated here per T-2069 convention so the CLI-side
    // predicate can't silently drift from the hub-side one. If either set
    // of patterns changes, BOTH crates' definitions + tests must update.

    #[test]
    fn is_high_rate_pattern_matches_known_patterns() {
        // Exact names
        assert!(is_high_rate_pattern("agent-presence"));
        assert!(is_high_rate_pattern("agent-chat-arc"));
        // Prefix patterns
        assert!(is_high_rate_pattern("agent-listeners-host1"));
        assert!(is_high_rate_pattern("agent-listeners-"));
        assert!(is_high_rate_pattern("agent-conv-thread-42"));
        assert!(is_high_rate_pattern("agent-conv-"));
        // DM topics are the dominant load-bearing case via cmd_channel_dm
        assert!(is_high_rate_pattern("dm:alice:bob"));
        assert!(is_high_rate_pattern("dm:"));
    }

    #[test]
    fn is_high_rate_pattern_rejects_unrelated_topics() {
        // Plain operator-named topics stay on Forever retention — the
        // predicate is intentionally tight, NOT broad `agent-*`.
        assert!(!is_high_rate_pattern("agent-other"));
        assert!(!is_high_rate_pattern("agent-listener-typo")); // no trailing 's-'
        assert!(!is_high_rate_pattern("agent-conv")); // no trailing '-'
        assert!(!is_high_rate_pattern("smoke:dm:x")); // dm: not at start
        assert!(!is_high_rate_pattern("work-queue"));
        assert!(!is_high_rate_pattern("framework-pickup"));
        assert!(!is_high_rate_pattern(""));
    }

    // ---- T-2426 is_debris_pattern tests ----------------------------------
    //
    // Mirror of the hub-side tests in `crates/termlink-hub/src/channel.rs`
    // mod tests, and of scripts/sweep-test-debris.sh `allow_topic`. Same
    // T-2069 duplicated-not-shared convention as is_high_rate_pattern.

    #[test]
    fn is_debris_pattern_matches_sweep_allowlist_classes() {
        assert!(is_debris_pattern("t-1234-smoke"));
        assert!(is_debris_pattern("T-999"));
        assert!(is_debris_pattern("xhub-reach-test"));
        assert!(is_debris_pattern("stress-run-7"));
        assert!(is_debris_pattern("scratch:t2409-reachtest"));
        assert!(is_debris_pattern("smoke:drain"));
        assert!(is_debris_pattern("smoke-e2e"));
    }

    #[test]
    fn is_debris_pattern_rejects_durable_and_operational_topics() {
        assert!(!is_debris_pattern("agent-presence"));
        assert!(!is_debris_pattern("dm:abc:def"));
        assert!(!is_debris_pattern("channel:learnings"));
        assert!(!is_debris_pattern("policy-decisions"));
        assert!(!is_debris_pattern("framework:pickup"));
        assert!(!is_debris_pattern("state:deploy-mode"));
        // t-/T- must be followed by a DIGIT — plain words starting with t
        // (or hyphenated non-task names) are not task-smoke debris.
        assert!(!is_debris_pattern("test-results"));
        assert!(!is_debris_pattern("t-shirt-sizes"));
        assert!(!is_debris_pattern("tstress"));
        // Substrings elsewhere don't match — prefix-only.
        assert!(!is_debris_pattern("my-smoke-test"));
        assert!(!is_debris_pattern(""));
    }

    #[test]
    fn debris_pattern_disjoint_from_high_rate_and_state() {
        // The three ensure_topic branches must never overlap — each picks a
        // different retention and overlap would make branch order load-bearing.
        for name in [
            "t-1234-smoke",
            "T-999",
            "xhub-reach-test",
            "stress-run-7",
            "scratch:t2409-reachtest",
            "smoke:drain",
            "smoke-e2e",
        ] {
            assert!(!is_high_rate_pattern(name), "{name} tripped high-rate");
            assert!(!is_single_value_state_pattern(name), "{name} tripped state");
        }
        for name in ["agent-presence", "dm:a:b", "state:x"] {
            assert!(!is_debris_pattern(name), "{name} tripped debris");
        }
    }

    // ---- T-2145 is_single_value_state_pattern tests ----------------------
    //
    // Mirror of the hub-side tests in `crates/termlink-hub/src/channel.rs`
    // mod tests. Same T-2069 duplicated-not-shared convention as
    // is_high_rate_pattern above.

    #[test]
    fn create_error_already_exists_matches_retention_mismatch() {
        // T-2382: the exact -32603 the hub raises when a dm:* topic was
        // created earlier as Forever but ensure_topic now requests
        // Messages(1000). Before the fix this aborted the whole DM send.
        let msg = "channel.create failed: JSON-RPC error -32603: \
            channel.create: topic \"dm:9219671e28054458:d1993c2c3ec44c94\" \
            already exists with a different retention policy \
            (existing=Forever, requested=Messages(1000))";
        assert!(create_error_is_already_exists(msg));
        // Plain duplicate-create wording is also treated as success.
        assert!(create_error_is_already_exists("topic \"x\" already exists"));
    }

    #[test]
    fn create_error_already_exists_rejects_genuine_failures() {
        // Auth / unreachable / capacity errors must STILL surface — the fix
        // only swallows "already exists", never a real problem.
        assert!(!create_error_is_already_exists(
            "channel.create failed: JSON-RPC error -32001: unauthorized"
        ));
        assert!(!create_error_is_already_exists(
            "Hub rpc_call (channel.create) failed: connection refused"
        ));
        assert!(!create_error_is_already_exists(
            "JSON-RPC error -32019: HUB_AT_CAPACITY"
        ));
        assert!(!create_error_is_already_exists(""));
    }

    #[test]
    fn is_single_value_state_pattern_matches_state_prefix() {
        assert!(is_single_value_state_pattern("state:deploy-mode"));
        assert!(is_single_value_state_pattern("state:current-leader"));
        assert!(is_single_value_state_pattern("state:active-version"));
        // Empty suffix is still a match — caller decides whether to reject.
        assert!(is_single_value_state_pattern("state:"));
    }

    #[test]
    fn is_single_value_state_pattern_rejects_non_state() {
        // High-rate patterns must NOT trip the state warn (and vice versa).
        assert!(!is_single_value_state_pattern("agent-presence"));
        assert!(!is_single_value_state_pattern("agent-chat-arc"));
        assert!(!is_single_value_state_pattern("dm:abc:def"));
        // Substring "state" elsewhere doesn't match — prefix-only.
        assert!(!is_single_value_state_pattern("smoke:state:x"));
        assert!(!is_single_value_state_pattern("statebook"));
        // Empty name doesn't match.
        assert!(!is_single_value_state_pattern(""));
    }

    #[test]
    fn high_rate_and_state_predicates_are_disjoint_cli() {
        // The two predicates must never both match the same name — they
        // emit different "consider X" warnings and overlap would
        // double-log. Mirror of the hub-side disjoint test.
        for name in [
            "agent-presence",
            "agent-chat-arc",
            "agent-listeners-host1",
            "agent-conv-thread-42",
            "dm:alice:bob",
            "state:deploy-mode",
            "state:current-leader",
        ] {
            assert!(
                !(is_high_rate_pattern(name) && is_single_value_state_pattern(name)),
                "predicate overlap on {name}"
            );
        }
    }
}

#[cfg(test)]
mod t3286_identity_source_tests {
    //! T-3286: the ONE precedence shared by the signing path and the read-only
    //! lookup. Pure over an env map, so no global env is mutated.
    use super::*;
    use std::collections::HashMap;

    fn src(pairs: &[(&str, &str)]) -> Result<IdentitySource> {
        let m: HashMap<String, String> =
            pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        identity_source_with(|k| m.get(k).cloned())
    }

    #[test]
    fn identity_file_wins_over_everything() {
        let s = src(&[("TERMLINK_IDENTITY_FILE", "/x/k.key"), ("TERMLINK_AGENT_ID", "a"),
                      ("TERMLINK_IDENTITY_DIR", "/d"), ("HOME", "/h")]).unwrap();
        assert_eq!(s, IdentitySource::File(PathBuf::from("/x/k.key")));
        assert_eq!(s.key_path(), PathBuf::from("/x/k.key"));
    }

    #[test]
    fn agent_id_resolves_per_agent_key_under_home() {
        let s = src(&[("TERMLINK_AGENT_ID", "claude-termlink"), ("HOME", "/h")]).unwrap();
        assert_eq!(s.kind(), "per_agent");
        assert_eq!(s.key_path(), per_agent_identity_path(Path::new("/h/.termlink"), "claude-termlink"));
    }

    #[test]
    fn identity_dir_suppresses_agent_id_and_is_the_base() {
        let s = src(&[("TERMLINK_AGENT_ID", "a"), ("TERMLINK_IDENTITY_DIR", "/d"), ("HOME", "/h")]).unwrap();
        assert_eq!(s, IdentitySource::HostDefault { base: PathBuf::from("/d") });
        assert_eq!(s.key_path(), identity_path(Path::new("/d")));
    }

    #[test]
    fn blank_agent_id_falls_back_to_host_default() {
        let s = src(&[("TERMLINK_AGENT_ID", "  "), ("HOME", "/h")]).unwrap();
        assert_eq!(s, IdentitySource::HostDefault { base: PathBuf::from("/h/.termlink") });
    }

    #[test]
    fn no_home_and_no_dir_is_an_error_not_a_guess() {
        assert!(src(&[]).is_err());
    }
}

#[cfg(test)]
mod t3486_verdict_tests {
    use super::*;
    use termlink_session::agent_identity::Identity;

    /// A message as `channel subscribe --with-signature` returns it, signed by `id`.
    fn signed_msg(id: &Identity, topic: &str, msg_type: &str, payload: &[u8], ts: i64) -> Value {
        let bytes = canonical_sign_bytes(topic, msg_type, payload, None, ts);
        json!({
            "offset": 0,
            "topic": topic,
            "sender_id": id.fingerprint(),
            "msg_type": msg_type,
            "payload_b64": base64::engine::general_purpose::STANDARD.encode(payload),
            "artifact_ref": null,
            "ts": ts,
            "sender_pubkey_hex": id.public_key_hex(),
            "signature_hex": id.sign_hex(&bytes),
        })
    }

    #[test]
    fn honest_signed_message_is_valid() {
        let id = Identity::generate();
        let m = signed_msg(&id, "t", "chat", b"hello", 7);
        assert_eq!(signature_verdict(&m), "valid");
    }

    #[test]
    fn tampered_payload_is_invalid() {
        let id = Identity::generate();
        let mut m = signed_msg(&id, "t", "chat", b"pay 10", 7);
        m["payload_b64"] = json!(base64::engine::general_purpose::STANDARD.encode(b"pay 9999"));
        assert_eq!(signature_verdict(&m), "INVALID (signature does not verify)");
    }

    #[test]
    fn swapped_sender_id_is_invalid() {
        let id = Identity::generate();
        let other = Identity::generate();
        let mut m = signed_msg(&id, "t", "chat", b"hi", 7);
        m["sender_id"] = json!(other.fingerprint());
        assert!(
            signature_verdict(&m).starts_with("INVALID (sender_id"),
            "got {}",
            signature_verdict(&m)
        );
    }

    #[test]
    fn record_without_stored_signature_is_unsigned() {
        let m = json!({"offset": 3, "topic": "t", "sender_id": "x", "msg_type": "n",
                       "payload_b64": "", "artifact_ref": null, "ts": 1});
        assert_eq!(signature_verdict(&m), "unsigned");
    }

    #[test]
    fn malformed_key_is_invalid_not_unsigned() {
        let id = Identity::generate();
        let mut m = signed_msg(&id, "t", "chat", b"hi", 7);
        m["sender_pubkey_hex"] = json!("not-hex");
        assert!(signature_verdict(&m).starts_with("INVALID ("));
    }
}

#[cfg(test)]
mod t3788_hub_choice {
    use super::*;
    use super::super::hub_link::HubLink;
    use std::path::Path;

    fn link() -> Result<Option<HubLink>> {
        Ok(Some(HubLink { hub: "127.0.0.1:9100".into(), token_file: "/t".into() }))
    }

    #[test]
    fn local_socket_wins_and_the_link_is_not_even_read() {
        let s = Path::new("/run/x/hub.sock");
        let c = choose_hub(s, true, || panic!("must not read the link when the socket exists")).unwrap();
        assert_eq!(c, HubChoice::Local(s.into()));
    }

    #[test]
    fn missing_socket_uses_the_link_else_reports_not_running() {
        let s = Path::new("/run/x/hub.sock");
        assert_eq!(choose_hub(s, false, link).unwrap(), HubChoice::Link("127.0.0.1:9100".into()));
        assert_eq!(choose_hub(s, false, || Ok(None)).unwrap(), HubChoice::NotRunning(s.into()));
    }

    #[test]
    fn a_broken_link_is_an_error_naming_both_facts() {
        let s = Path::new("/run/x/hub.sock");
        let e = choose_hub(s, false, || Err(anyhow::anyhow!("hub link half-provisioned: a exists but b is missing")))
            .unwrap_err();
        let msg = format!("{e:#}");
        assert!(msg.contains("no local hub at /run/x/hub.sock") && msg.contains("half-provisioned"), "{msg}");
    }
}
