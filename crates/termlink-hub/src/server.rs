use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::task::{Context, Poll};

use tokio::io::{
    AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader, ReadBuf,
};
use tokio::net::{TcpListener, UnixListener};
use tokio::sync::watch;

use termlink_protocol::control;
use termlink_protocol::jsonrpc::{ErrorResponse, Request, Response, RpcResponse};
use termlink_session::auth::{self, PermissionScope};
use termlink_session::auth::PeerCredentials;
use termlink_session::discovery;

use crate::pidfile;
use crate::remote_store;
use crate::router;
use crate::supervisor;
use crate::tls;

/// Return the well-known hub socket path: `runtime_dir()/hub.sock`.
pub fn hub_socket_path() -> PathBuf {
    discovery::runtime_dir().join("hub.sock")
}

/// T-1633: Emit a one-shot warning when the hub starts as root with the
/// default `runtime_dir` falling through to `/tmp/termlink-$UID`. Hits the
/// PL-021 footgun pattern: bare-respawn without `TERMLINK_RUNTIME_DIR=...`
/// loses the operator's intended persistent path, so identity and channel
/// state can vanish at next reboot (volatile /tmp via tmpfs or
/// systemd-tmpfiles).
///
/// Returns true if the warning was emitted (used by tests; production callers
/// can ignore the return).
///
/// Conditions for warning (both must hold):
///   1. `TERMLINK_RUNTIME_DIR` is unset (operator did not explicitly choose)
///   2. The resolved default path sits under a volatile root — see
///      [`VOLATILE_DEFAULT_ROOTS`]
///
/// T-2734 removed a third condition, `uid == 0`, and the reasoning that
/// justified it ("non-root `/tmp/termlink-UID` is the documented default for
/// interactive sessions and not a footgun"). `substrate-preflight.sh` treats
/// that same state as a failure at any uid, so the two guards contradicted
/// each other about identical state — and PL-021's consequence does not depend
/// on who owns the directory: a wiped runtime_dir regenerates `hub.secret`
/// whoever started the hub. "It is the documented default" argues the operator
/// should not be *blamed*, which is a point about wording, not about whether to
/// tell them.
fn warn_if_volatile_default_runtime_dir() -> bool {
    let uid = unsafe { libc::getuid() };
    warn_if_volatile_default_runtime_dir_impl(uid, discovery::runtime_dir())
}

/// Pure-function core of [`warn_if_volatile_default_runtime_dir`]. `uid` and
/// `resolved` are injected so the four-way truth table (env set/unset × root/
/// non-root × /tmp/non-tmp) can be exercised without privilege or env
/// mutation. Production callers always go through the wrapper.
fn warn_if_volatile_default_runtime_dir_impl(uid: u32, resolved: PathBuf) -> bool {
    if std::env::var("TERMLINK_RUNTIME_DIR").is_ok() {
        return false;
    }

    let resolved_str = resolved.to_string_lossy();
    if !VOLATILE_DEFAULT_ROOTS.iter().any(|r| resolved_str.starts_with(r)) {
        return false;
    }

    tracing::warn!(
        resolved = %resolved.display(),
        uid = uid,
        "Hub starting with TERMLINK_RUNTIME_DIR unset — falling through to a volatile default. \
         If this path is wiped (tmpfs, systemd-tmpfiles `D /tmp`, or /run/user torn down at your \
         last logout — PL-021), hub.secret + TLS cert + bus state are regenerated and ALL \
         TOFU-pinned clients must re-auth. This is the framework's default, not a mistake you made. \
         For anything long-lived: set TERMLINK_RUNTIME_DIR=/var/lib/termlink (dir must exist, 0700), \
         or install the systemd unit at .context/systemd/termlink-hub.service which carries the env. \
         `/preflight` resolves the path against the real mount table and is authoritative."
    );
    true
}

/// Path prefixes that `discovery.rs` can resolve to and that do not survive.
///
/// T-2734. This list is a **heuristic**, deliberately: the authoritative
/// volatility test is `substrate-preflight.sh`, which since T-2729 resolves the
/// path the binary actually opens and asks the mount table what kind of
/// filesystem it is. Reproducing that here would mean reading `/proc/mounts`
/// from the hub's start path, adding a Linux-only dependency that
/// `check-platform-lock.sh` exists to keep out (Directive #4). So this covers
/// the roots `discovery.rs` can actually produce and defers precision.
///
/// `/run/` is the one that matters most and the one the previous `/tmp/`-only
/// test could never see: `$XDG_RUNTIME_DIR` is consulted *before* `/tmp`, so a
/// normal systemd user session lands on `/run/user/<uid>/termlink` — a tmpfs
/// destroyed at that user's last logout, which is sooner than a reboot. The
/// old check reported nothing there, which is precisely where an operator most
/// needs telling.
const VOLATILE_DEFAULT_ROOTS: &[&str] = &["/run/", "/tmp/", "/var/tmp/", "/dev/shm/"];

/// Return the hub secret file path: `runtime_dir()/hub.secret`.
pub fn hub_secret_path() -> PathBuf {
    discovery::runtime_dir().join("hub.secret")
}

/// A handle to signal the hub to shut down gracefully.
#[derive(Clone)]
pub struct ShutdownHandle {
    tx: watch::Sender<bool>,
}

impl ShutdownHandle {
    /// Signal the hub to shut down. The accept loop will stop and
    /// active connections will be given time to complete.
    pub fn shutdown(&self) {
        let _ = self.tx.send(true);
    }
}

/// T-2499: classify a `hub.secret` read into reuse / generate / refuse.
/// Extracted pure so the load-bearing "a read ERROR must NOT be treated as
/// missing" rule is unit-testable without touching the global runtime_dir.
///
/// - `Err(NotFound)` → `Ok(None)`: no secret yet (first deploy) → caller generates.
/// - other `Err(..)` → `Err(..)`: the file exists but is unreadable (EACCES / EIO /
///   NFS ESTALE / EINTR). Treating this as "missing" would regenerate + silently
///   rotate the secret out from under every cross-host agent (PL-021 full fleet
///   re-auth) on a transient hiccup. Propagate LOUD so the caller refuses to
///   overwrite a secret that may still be valid on disk.
/// - valid 64-char hex → `Ok(Some(hex))`: reuse.
/// - present but not valid hex → `Ok(None)`: regenerate (the file really is corrupt).
fn classify_secret_read(read: std::io::Result<String>) -> std::io::Result<Option<String>> {
    let contents = match read {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let hex = contents.trim();
    if hex.len() != 64 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Ok(None);
    }
    Ok(Some(hex.to_string()))
}

/// Load an existing hub secret from disk. Returns `Ok(Some(hex))` on a valid
/// existing secret, `Ok(None)` if genuinely absent or present-but-invalid, and
/// `Err` if the file exists but could not be read (so the caller refuses to
/// silently regenerate — T-2499).
fn load_existing_hub_secret() -> std::io::Result<Option<String>> {
    classify_secret_read(std::fs::read_to_string(hub_secret_path()))
}

/// Return the hub secret, reusing the on-disk value when possible (T-933).
///
/// If `hub.secret` already exists and parses as a valid 64-char hex string,
/// it is reused — this preserves HMAC auth across hub restarts so
/// cross-host agents don't have to re-distribute their cached secret on
/// every bounce. Otherwise a fresh secret is generated and written to disk
/// with mode 0600.
fn generate_and_write_hub_secret() -> std::io::Result<String> {
    // T-2499: `?` propagates a genuine read error (not NotFound) so the hub
    // REFUSES to overwrite a possibly-valid secret rather than silently rotating
    // the whole fleet on a transient read hiccup.
    if let Some(existing) = load_existing_hub_secret()? {
        tracing::info!(
            path = %hub_secret_path().display(),
            "Hub secret loaded from disk (persist-if-present, T-933)"
        );
        return Ok(existing);
    }

    let secret = auth::generate_secret();
    let secret_hex: String = secret.iter().map(|b| format!("{b:02x}")).collect();

    let path = hub_secret_path();
    // Ensure parent dir exists
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    // T-2502: write the fleet HMAC secret ATOMICALLY (temp file + rename), never
    // truncate-in-place. `std::fs::write` truncates the live file BEFORE writing,
    // so a crash / OOM-kill / power-loss / ENOSPC mid-write leaves `hub.secret`
    // truncated on disk → next boot rejects it (len != 64) → silent regeneration
    // → fleet-wide re-auth (PL-021 / G-058). POSIX rename(2) is atomic within one
    // filesystem: a reader sees the whole old (absent) or whole new file, never a
    // partial one; a crash mid-write leaves only the discardable temp. The temp is
    // created 0600 up-front so the secret is never world-readable, even briefly.
    // Mirrors known_peers.rs::save / tofu.rs (T-2501).
    let tmp_path = path.with_extension("tmp");
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(&tmp_path)?;
        f.write_all(secret_hex.as_bytes())?;
        f.flush()?;
    }
    #[cfg(not(unix))]
    {
        std::fs::write(&tmp_path, &secret_hex)?;
    }
    std::fs::rename(&tmp_path, &path)?;

    // Defensive: re-assert 0600 on the final path (rename preserves the temp's
    // mode on unix; this guards against any umask/edge surprise).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    }

    tracing::info!(path = %path.display(), "Hub secret written");
    Ok(secret_hex)
}

/// T-3367: refuse to start while a live hub answers on `socket_path`.
///
/// The pidfile alone is not proof: it can name a dead or reused PID while the
/// hub that owns the socket is alive (a failed start used to overwrite it). So
/// connect to the socket. A connection that succeeds, or does not complete
/// within 2s, means a live hub owns it; refused or absent means stale or none.
pub async fn ensure_no_live_hub(socket_path: &Path) -> std::io::Result<()> {
    let connect = tokio::net::UnixStream::connect(socket_path);
    let pid = match tokio::time::timeout(std::time::Duration::from_secs(2), connect).await {
        Ok(Ok(stream)) => stream.peer_cred().ok().and_then(|c| c.pid()),
        Ok(Err(_)) => return Ok(()),
        Err(_) => None,
    };
    let who = match pid {
        Some(p) => format!("PID {p}"),
        None => "PID unknown".to_string(),
    };
    Err(std::io::Error::new(
        std::io::ErrorKind::AddrInUse,
        format!(
            "A live hub ({who}) is answering on {}; refusing to replace its socket. \
             Use 'termlink hub stop' to stop it first.",
            socket_path.display()
        ),
    ))
}

/// T-3495: health probe of the hub's unix socket. A hub can serve TCP while
/// its `hub.sock` is gone or replaced, and local clients then get ECONNREFUSED;
/// a pidfile check alone calls that hub healthy. `Ok` only when a connection
/// to `socket_path` completes within `timeout`; otherwise the reason.
pub async fn probe_hub_socket(
    socket_path: &Path,
    timeout: std::time::Duration,
) -> Result<(), String> {
    let connect = tokio::net::UnixStream::connect(socket_path);
    match tokio::time::timeout(timeout, connect).await {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(e)) => Err(format!("{}: {e}", socket_path.display())),
        Err(_) => Err(format!(
            "{}: no answer within {}ms",
            socket_path.display(),
            timeout.as_millis()
        )),
    }
}

/// T-3367: identity of the socket file this hub created, so shutdown removes
/// only its own socket and never one a later start put at the same path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SocketId {
    dev: u64,
    ino: u64,
}

fn socket_identity(path: &Path) -> Option<SocketId> {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(path)
        .ok()
        .map(|m| SocketId { dev: m.dev(), ino: m.ino() })
}

/// T-3367: take the pidfile and the unix socket, last, after everything that
/// can fail has succeeded. The new socket is bound at `<socket>.new` and renamed
/// over the old path, so a socket at `socket_path` is replaced only once ours
/// is listening. On failure the pidfile is put back as it was and only the
/// `.new` socket we bound is removed.
fn claim_runtime(
    socket_path: &Path,
    pidfile_path: &Path,
) -> std::io::Result<(UnixListener, Option<SocketId>)> {
    let prev_pidfile = std::fs::read_to_string(pidfile_path).ok();
    pidfile::acquire(pidfile_path).map_err(|e| {
        std::io::Error::new(std::io::ErrorKind::AddrInUse, e.to_string())
    })?;
    let restore_pidfile = || match &prev_pidfile {
        Some(prev) => {
            let _ = std::fs::write(pidfile_path, prev);
        }
        None => pidfile::remove(pidfile_path),
    };

    match bind_replacing(socket_path) {
        Ok(listener) => Ok((listener, socket_identity(socket_path))),
        Err(e) => {
            restore_pidfile();
            Err(e)
        }
    }
}

/// T-3367: bind a listener at `<socket>.new` and rename it over `socket_path`,
/// so a socket at the path is replaced only once ours is listening. Only the
/// `.new` socket we bound is ever removed on failure.
fn bind_replacing(socket_path: &Path) -> std::io::Result<UnixListener> {
    let mut tmp = socket_path.as_os_str().to_owned();
    tmp.push(".new");
    let tmp = PathBuf::from(tmp);
    // A leftover `.new` is from an earlier start of ours that died mid-way.
    let _ = std::fs::remove_file(&tmp);
    let listener = UnixListener::bind(&tmp)?;
    if let Err(e) = std::fs::rename(&tmp, socket_path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(listener)
}

/// T-3495: how often a running hub checks that `hub.sock` is still its own.
const SOCKET_WATCH_INTERVAL: std::time::Duration = std::time::Duration::from_secs(10);

/// T-3495: what one ownership check of the hub socket found.
enum SocketCheck {
    /// The path still holds the socket this hub bound.
    Intact,
    /// The path was free (gone, or a dead socket nobody answers on); a new
    /// listener now serves it.
    Recreated(UnixListener, Option<SocketId>),
    /// Another live listener answers on the path. Left alone.
    ForeignLive(Option<SocketId>),
    /// Something that is not a socket sits on the path. Left alone.
    Blocked(Option<SocketId>),
    /// The path was free but binding a new socket failed.
    RecreateFailed(std::io::Error),
}

/// T-3495: check that `socket_path` is still the socket identified by `ours`,
/// and re-create it when the path is free. A socket another live process
/// answers on is never removed or replaced.
async fn check_own_socket(socket_path: &Path, ours: Option<SocketId>) -> SocketCheck {
    let now = socket_identity(socket_path);
    if now.is_some() && now == ours {
        return SocketCheck::Intact;
    }
    let bound = if now.is_none() {
        // Removed: bind directly, which fails rather than replace anything a
        // racing start puts there first.
        UnixListener::bind(socket_path)
    } else {
        let connect = tokio::net::UnixStream::connect(socket_path);
        match tokio::time::timeout(std::time::Duration::from_secs(2), connect).await {
            // Answers, or too busy to answer in time: a live listener owns it.
            Ok(Ok(_)) | Err(_) => return SocketCheck::ForeignLive(now),
            Ok(Err(_)) => {}
        }
        use std::os::unix::fs::FileTypeExt;
        let is_socket = std::fs::symlink_metadata(socket_path)
            .map(|m| m.file_type().is_socket())
            .unwrap_or(false);
        if !is_socket {
            return SocketCheck::Blocked(now);
        }
        // A dead socket: replace it the same way start does.
        bind_replacing(socket_path)
    };
    match bound {
        Ok(listener) => SocketCheck::Recreated(listener, socket_identity(socket_path)),
        Err(e) => SocketCheck::RecreateFailed(e),
    }
}

/// T-3495: one tick of the socket watch. Updates `ours` when the socket was
/// re-created, hands a new listener to `serve`, and returns the WARN it logged
/// (repeat findings about the same file are logged once, tracked in `last`).
async fn socket_watch_tick(
    socket_path: &Path,
    ours: &std::sync::Mutex<Option<SocketId>>,
    last: &mut Option<String>,
    serve: &mut impl FnMut(UnixListener),
) -> Option<String> {
    let current = *ours.lock().unwrap_or_else(|e| e.into_inner());
    let path = socket_path.display();
    let (msg, key) = match check_own_socket(socket_path, current).await {
        SocketCheck::Intact => {
            *last = None;
            return None;
        }
        SocketCheck::Recreated(listener, id) => {
            *ours.lock().unwrap_or_else(|e| e.into_inner()) = id;
            serve(listener);
            *last = None;
            let msg = format!(
                "Hub socket {path} was removed or replaced by a dead socket; re-created it \
                 (local clients could not reach this hub until now)"
            );
            tracing::warn!("{msg}");
            return Some(msg);
        }
        SocketCheck::ForeignLive(id) => (
            format!(
                "Hub socket {path} was replaced by another live listener; leaving it alone. \
                 Local clients now reach that process, not this hub (TCP still serves this hub)"
            ),
            format!("live:{id:?}"),
        ),
        SocketCheck::Blocked(id) => (
            format!(
                "Hub socket {path} was replaced by a file that is not a socket; leaving it alone. \
                 Local clients cannot reach this hub"
            ),
            format!("blocked:{id:?}"),
        ),
        SocketCheck::RecreateFailed(e) => (
            format!("Hub socket {path} is gone and re-creating it failed: {e}. Local clients cannot reach this hub"),
            format!("failed:{e}"),
        ),
    };
    if last.as_deref() == Some(key.as_str()) {
        return None;
    }
    *last = Some(key);
    tracing::warn!("{msg}");
    Some(msg)
}

/// T-3495: spawn the periodic socket watch. A re-created listener is served by
/// its own unix-only accept loop with the same secret and shutdown signal.
fn spawn_socket_watch(
    socket_path: PathBuf,
    ours: std::sync::Arc<std::sync::Mutex<Option<SocketId>>>,
    interval: std::time::Duration,
    token_secret: Option<String>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    tokio::spawn(async move {
        let mut last = None;
        let serve_rx = shutdown_rx.clone();
        let mut serve = |listener: UnixListener| {
            tokio::spawn(run_accept_loop(listener, None, None, token_secret.clone(), serve_rx.clone()));
        };
        loop {
            tokio::select! {
                _ = tokio::time::sleep(interval) => {}
                _ = shutdown_rx.changed() => break,
            }
            if *shutdown_rx.borrow() {
                break;
            }
            socket_watch_tick(&socket_path, &ours, &mut last, &mut serve).await;
        }
    });
}

/// T-3367: shared start prefix for [`run_with_tcp`] and [`run_blocking`].
///
/// Order matters. Nothing in the runtime dir is touched until every step that
/// can fail has passed: probe the socket for a live hub, check the pidfile,
/// bind TCP, load the secret and TLS cert, and only then take the pidfile and
/// replace the socket. A start that fails (e.g. TCP port in use) leaves the
/// previous socket and pidfile exactly as they were.
async fn prepare_start(
    socket_path: &Path,
    pidfile_path: &Path,
    tcp_addr: Option<&str>,
) -> std::io::Result<PreparedStart> {
    ensure_no_live_hub(socket_path).await?;
    if let pidfile::PidfileStatus::Running(pid) = pidfile::check(pidfile_path) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AddrInUse,
            pidfile::AcquireError::AlreadyRunning(pid).to_string(),
        ));
    }

    // Ensure parent directory exists (creating a directory disturbs nothing).
    if let Some(parent) = socket_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    // T-3366 (AL-17/AL-18): read or mint hub.id and hub.signing.key BEFORE this start writes
    // its own secret or certificate, so a first start is recognised as one. A refusal here
    // (FCW-79..82) leaves a running hub's files untouched, like every check above.
    let identity = crate::hub_identity::load_or_mint(&termlink_session::discovery::runtime_dir())?;
    tracing::info!(hub_id = %identity.hub_id, signing_key = %identity.signing_key_fingerprint(), "Hub identity loaded (T-3366)");

    let (tcp_listener, token_secret, tls_acceptor) = if let Some(addr) = tcp_addr {
        let listener = TcpListener::bind(addr).await.map_err(|e| {
            std::io::Error::new(e.kind(), format!("Failed to bind TCP {}: {}", addr, e))
        })?;
        let secret = generate_and_write_hub_secret()?;
        let acceptor = tls::load_or_generate_cert()?;
        (Some(listener), Some(secret), Some(acceptor))
    } else {
        (None, None, None)
    };

    let (unix_listener, socket_id) = claim_runtime(socket_path, pidfile_path)?;
    crate::hub_identity::set_current(identity);
    tracing::info!(path = %socket_path.display(), "Hub listening on Unix");

    let tcp_flag = termlink_session::discovery::runtime_dir().join("hub.tcp");
    if let Some(listener) = &tcp_listener {
        let local_addr = listener.local_addr()?;
        tracing::info!(%local_addr, "Hub listening on TCP (TLS)");
        // T-1026: Record TCP address for hub restart (server-side, covers all start paths)
        // T-2674: non-fatal but NOT silent (Directive #2). A failed write (read-only
        // runtime_dir / disk full / perms) leaves the hub serving while advertising no
        // address; without this warn the operator sees only the reassuring "Hub
        // listening" line above and the discovery-flag loss is invisible.
        if let Err(e) = std::fs::write(&tcp_flag, local_addr.to_string()) {
            tracing::warn!(path = %tcp_flag.display(), error = %e,
                "Failed to write hub.tcp discovery flag — hub is serving but its TCP address is unrecorded; restart re-bind and address-file discovery will not find it");
        }
    } else {
        // T-1026: Remove stale hub.tcp if starting without TCP
        // T-2674: NotFound is the normal no-prior-flag start; warn only on a real error
        // (a failed removal silently leaves a DEAD endpoint advertised to consumers).
        if let Err(e) = std::fs::remove_file(&tcp_flag)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(path = %tcp_flag.display(), error = %e,
                "Failed to remove stale hub.tcp discovery flag — a dead TCP address may remain advertised to discovery consumers");
        }
    }

    Ok(PreparedStart { unix_listener, socket_id, tcp_listener, tls_acceptor, token_secret })
}

struct PreparedStart {
    unix_listener: UnixListener,
    socket_id: Option<SocketId>,
    tcp_listener: Option<TcpListener>,
    tls_acceptor: Option<tokio_rustls::TlsAcceptor>,
    token_secret: Option<String>,
}

/// Start the hub server, binding to the given socket path.
///
/// Returns a [`ShutdownHandle`] that can be used to trigger graceful shutdown.
/// The server will:
/// 1. Stop accepting new connections
/// 2. Wait up to 5 seconds for active connections to complete
/// 3. Remove pidfile and socket file
///
/// Acquires a pidfile to prevent multiple hub instances. The pidfile is removed
/// on clean shutdown. Stale pidfiles from crashed hubs are cleaned automatically.
pub async fn run(socket_path: &Path) -> std::io::Result<ShutdownHandle> {
    run_with_tcp(socket_path, None).await
}

/// Start the hub server with optional TCP listener.
///
/// When `tcp_addr` is provided (e.g., "0.0.0.0:9100"), the hub listens on
/// both the Unix socket and the TCP address simultaneously. A hub secret is
/// generated and written to `hub.secret` for TCP auth.
pub async fn run_with_tcp(
    socket_path: &Path,
    tcp_addr: Option<&str>,
) -> std::io::Result<ShutdownHandle> {
    // T-1633: One-shot footgun check before we commit to any runtime_dir path.
    // Emitted before pidfile acquisition so the warning lands even if startup
    // fails later for an unrelated reason.
    let _ = warn_if_volatile_default_runtime_dir();

    let pidfile_path = pidfile::hub_pidfile_path();

    // T-3367: probe, bind TCP and load credentials before touching the pidfile
    // or the socket, so a failed start leaves a running hub's files intact.
    let PreparedStart { unix_listener, socket_id, tcp_listener, tls_acceptor, token_secret } =
        prepare_start(socket_path, &pidfile_path, tcp_addr).await?;

    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let handle = ShutdownHandle { tx: shutdown_tx };

    // Initialize the remote session store
    let remote_store = router::init_remote_store();

    // T-966: Initialize the event aggregator
    router::init_aggregator();

    // T-1160: Initialize the channel bus at <runtime_dir>/bus/.
    let bus_root = termlink_session::discovery::runtime_dir().join("bus");
    crate::channel::init_bus(bus_root);

    // T-1300: Initialize the topic↔role lint engine. Reads
    // <runtime_dir>/topic_roles.yaml if present, otherwise installs the
    // built-in defaults from T-1297 § Spike 3. Spawns a SIGHUP watcher so
    // operators can edit the rule file and reload without a hub restart.
    let runtime_dir = termlink_session::discovery::runtime_dir();
    crate::topic_lint::init(&runtime_dir);
    crate::topic_lint::spawn_sighup_watcher();

    // T-1304: Initialize the RPC audit log. Best-effort append-only telemetry
    // sink at <runtime_dir>/rpc-audit.jsonl, read by `fw metrics api-usage`
    // for T-1166 entry-gate measurement.
    crate::rpc_audit::init(&runtime_dir);
    // T-3844: from here on, file-shaped inbox posts are recorded at post time.
    crate::channel::note_file_shaped_watch_on();
    crate::circuit_breaker::init(&runtime_dir);
    // T-3704 (AL-33 2.17.f(2)): a card whose seq the admin log does not show (a crash between
    // persist and log, or an edit outside hub.key_card_put) raises an attention row at start.
    for m in crate::key_card::startup_reconcile(&runtime_dir, &runtime_dir.join(crate::rpc_audit::ADMIN_FILE_NAME)) {
        tracing::warn!(detail = %m, "T-3704: key-card seq not in the admin log");
        let row = serde_json::json!({"event": "key-card-seq-mismatch", "attention": true, "detail": m});
        if let Err(e) = crate::rpc_audit::admin_note(row) {
            tracing::error!(error = %e, "T-3704: key-card seq mismatch row not written");
        }
    }

    // T-3703 (design v2 5.7): a revocation list behind the admin log's last committed row (a restore)
    // blocks head/get until hub.revocation_reissue; a lost commit row or unreadable list raises attention.
    if let Some(ident) = crate::hub_identity::current() {
        let log = runtime_dir.join(crate::rpc_audit::ADMIN_FILE_NAME);
        let repair = |row: serde_json::Value| crate::rpc_audit::admin_note(row).map_err(|e| e.to_string());
        for m in crate::revocation::startup_reconcile_with(&runtime_dir, &log, &ident.hub_id, ident.signing_key(), repair) {
            tracing::warn!(detail = %m, "T-3703: revocation list reconcile");
            let row = serde_json::json!({"event": "revocation-reconcile", "attention": true, "detail": m});
            if let Err(e) = crate::rpc_audit::admin_note(row) {
                tracing::error!(error = %e, "T-3703: revocation reconcile row not written");
            }
        }
    }

    // T-2048: Install connection-cap + per-sender rate-limit governors.
    // Reads TERMLINK_MAX_CONNECTIONS / TERMLINK_RATE_LIMIT_PER_SEC from env,
    // falls back to DEFAULT_MAX_CONNECTIONS / DEFAULT_RATE_LIMIT_PER_SEC.
    crate::governor::init();

    // T-2137: Spawn the periodic rate-bucket eviction loop. Closes the
    // T-2018 §6 #10 retention/compaction gap — without this, the
    // per-sender rate-bucket HashMap grew unbounded
    // (production observation: 258_236 buckets against a 5-agent fleet).
    crate::governor::spawn_rate_evict_loop();

    // T-2049: Install client_msg_id LRU dedupe cache. Reads
    // TERMLINK_DEDUPE_TTL_MS / TERMLINK_DEDUPE_CAPACITY from env, falls
    // back to DEFAULT_DEDUPE_TTL_MS / DEFAULT_DEDUPE_CAPACITY.
    crate::dedupe::init();

    // T-2027/T-2089 slice 1: Install cv_index for broadcast-with-replay.
    // Reads TERMLINK_CV_INDEX_CAP_PER_TOPIC from env, falls back to
    // DEFAULT_CV_INDEX_CAP_PER_TOPIC.
    crate::cv_index::init();

    // T-2333 (arc-004 webhook fan-out, Slice 2): Install the outbound webhook
    // runtime. Reads TERMLINK_WEBHOOK_CONFIG (JSON path); absent/invalid ⇒
    // disabled with no panic (opt-in, no hard dependency).
    crate::webhook::init();
    // T-2334 (Slice 3): background retry-drain loop for failed webhook deliveries
    // (exponential backoff + dead-letter). Idles cheaply when webhooks disabled.
    crate::webhook::spawn_retry_loop();

    // Start the session supervisor
    let supervisor_rx = shutdown_rx.clone();
    tokio::spawn(async move {
        supervisor::run(supervisor::DEFAULT_INTERVAL, supervisor_rx).await;
    });

    // T-2427: opt-in periodic retention sweeper. Enabled ONLY when
    // TERMLINK_SWEEP_INTERVAL_SECS is set to a positive integer (typically in
    // the systemd unit next to TERMLINK_RUNTIME_DIR). Unset = exact T-1155
    // behavior: retention enforced only via explicit channel.sweep.
    if let Some(sweep_interval) = crate::retention_sweeper::interval_from_env() {
        let sweeper_rx = shutdown_rx.clone();
        tokio::spawn(async move {
            crate::retention_sweeper::run(sweep_interval, sweeper_rx).await;
        });
    } else {
        tracing::info!(
            "Periodic retention sweeper disabled (TERMLINK_SWEEP_INTERVAL_SECS unset) — retention enforced only via explicit channel.sweep (T-1155); set the env var in the hub unit to opt in (T-2427)"
        );
    }

    // T-3701 (V-3): the daily retention-ceiling pass over the arc-011 mail
    // topics (the per-topic ceiling also runs on post, inside the bus).
    let mail_rx = shutdown_rx.clone();
    tokio::spawn(async move {
        crate::mail_guard::run_daily(mail_rx).await;
    });

    // Start the remote store reaper (expires stale remote sessions)
    let reaper_rx = shutdown_rx.clone();
    tokio::spawn(async move {
        remote_store::run_reaper(remote_store, remote_store::REAPER_INTERVAL, reaper_rx).await;
    });

    // T-3495: notice when hub.sock is removed or replaced while we run.
    let socket_id = std::sync::Arc::new(std::sync::Mutex::new(socket_id));
    spawn_socket_watch(
        socket_path.to_path_buf(),
        socket_id.clone(),
        SOCKET_WATCH_INTERVAL,
        token_secret.clone(),
        shutdown_rx.clone(),
    );

    let socket_path_owned = socket_path.to_path_buf();
    tokio::spawn(async move {
        run_accept_loop(unix_listener, tcp_listener, tls_acceptor, token_secret, shutdown_rx).await;
        let socket_id = *socket_id.lock().unwrap_or_else(|e| e.into_inner());

        // Cleanup on exit. Secret file is intentionally preserved (T-933:
        // persist-if-present) so cross-host agents don't need to
        // re-distribute credentials on every hub restart.
        // T-3367: remove the socket only if it is still the one we created.
        if socket_id.is_some() && socket_identity(&socket_path_owned) == socket_id {
            let _ = std::fs::remove_file(&socket_path_owned);
        } else {
            tracing::warn!(path = %socket_path_owned.display(),
                "Hub socket was replaced since start; leaving it in place");
        }
        // T-1026: Remove hub.tcp so non-TCP restart doesn't inherit stale config
        let tcp_flag = termlink_session::discovery::runtime_dir().join("hub.tcp");
        // T-2674: NotFound is expected (may already be gone); warn only on a real error
        // (a stale flag persisting after shutdown keeps advertising a dead endpoint).
        if let Err(e) = std::fs::remove_file(&tcp_flag)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(path = %tcp_flag.display(), error = %e,
                "Failed to remove hub.tcp discovery flag on shutdown — a dead TCP address may remain advertised to discovery consumers");
        }
        // T-1028: Cert files intentionally preserved (persist-if-present, T-985)
        // so client TOFU fingerprints survive hub restarts.
        // Use tls::cleanup() only for explicit --clean shutdown.
        pidfile::remove(&pidfile_path);
        tracing::info!("Hub shut down cleanly");
    });

    Ok(handle)
}

/// Start the hub server and block until shutdown.
///
/// This is the simple API for CLI usage — starts the server and waits
/// for the shutdown handle to be triggered.
pub async fn run_blocking(socket_path: &Path, tcp_addr: Option<&str>) -> std::io::Result<()> {
    let pidfile_path = pidfile::hub_pidfile_path();

    // T-3367: same safe start order as `run_with_tcp`.
    let PreparedStart { unix_listener, socket_id, tcp_listener, tls_acceptor, token_secret } =
        prepare_start(socket_path, &pidfile_path, tcp_addr).await?;

    // T-2048: Governors (idempotent — no-op if `run_with_tcp` already
    // installed them, e.g. tests that spin up both shapes).
    crate::governor::init();
    // T-2137: Rate-bucket eviction loop. Each call spawns a fresh task;
    // in practice this path is only used by simple-API callers (and
    // tests, which exit before the first eviction tick fires), so the
    // small duplication risk vs `run_with_tcp` is acceptable.
    crate::governor::spawn_rate_evict_loop();
    // T-2049: Dedupe cache (idempotent).
    crate::dedupe::init();
    // T-2333: Webhook fan-out runtime (idempotent; opt-in via TERMLINK_WEBHOOK_CONFIG).
    crate::webhook::init();
    // T-2334: Webhook retry-drain loop (idempotent-safe; idles when disabled).
    crate::webhook::spawn_retry_loop();

    let (_shutdown_tx, shutdown_rx) = watch::channel(false);
    // T-3495: notice when hub.sock is removed or replaced while we run.
    spawn_socket_watch(
        socket_path.to_path_buf(),
        std::sync::Arc::new(std::sync::Mutex::new(socket_id)),
        SOCKET_WATCH_INTERVAL,
        token_secret.clone(),
        shutdown_rx.clone(),
    );
    run_accept_loop(unix_listener, tcp_listener, tls_acceptor, token_secret, shutdown_rx).await;

    // Cleanup on exit. Secret file is intentionally preserved (T-933:
    // persist-if-present). Cert files also preserved (T-985: TOFU stability).
    pidfile::remove(&pidfile_path);
    Ok(())
}

/// Map hub RPC methods to their required permission scopes.
///
/// Hub-specific methods have their own scope mapping. Forwarded methods
/// (anything not handled directly by the hub) use `auth::method_scope()`.
fn hub_method_scope(method: &str) -> PermissionScope {
    match method {
        // Observe: read-only hub operations
        control::method::SESSION_DISCOVER
        | control::method::SESSION_WHOAMI
        | control::method::EVENT_COLLECT
        | "hub.version"
        | "hub.bus_state"
        | "hub.governor_status"
        | "hub.key_card_get"
        | "hub.key_card_list"
        | "hub.caller_check_report"
        | "hub.revocation_head"
        | "hub.revocation_get"
        | "inbox.consumers" => PermissionScope::Observe,

        // T-3704 (B-6): card writes and the check setting; also local-socket only (router).
        // T-3703 (B-5): operator revocation and reissue, same rule (operator ruling A 2026-11-18).
        "hub.key_card_put" | "hub.key_card_mode" | "hub.revoke" | "hub.revocation_reissue" => PermissionScope::Execute,
        // T-3700 (AL-30): inbox bind/unbind, operator only, local socket (router).
        "hub.inbox_bind" | "hub.inbox_unbind" => PermissionScope::Execute,
        // T-3703: a self-revocation is authenticated by its own signature and a key card.
        "hub.revocation_request" => PermissionScope::Interact,

        // Observe: read-only channel/bus + agent introspection (T-2267).
        // Before this arm existed the entire channel.* surface fell through
        // to the `_ => Execute` deny-by-default below (via auth::method_scope),
        // so honest read-only cross-hub callers were forced to mint
        // execute-scope tokens just to LIST a topic — the root cause of
        // recurring "I can't reach the hub" misdiagnoses. These are pure reads
        // with no side effects and must require only Observe.
        control::method::CHANNEL_LIST
        | control::method::CHANNEL_SUBSCRIBE
        | control::method::CHANNEL_FIRST_AT
        | control::method::CHANNEL_RECEIPTS
        | control::method::CHANNEL_CLAIMS
        | control::method::CHANNEL_CLAIMS_SUMMARY
        | control::method::CHANNEL_CV_KEYS
        | control::method::DISPATCH_GET
        // T-3853: dispatch.stats (T-3849) is a pure read of withdrawal counts.
        | control::method::DISPATCH_STATS
        | control::method::AGENT_FIND_IDLE => PermissionScope::Observe,

        // Interact: append / own-lease mutations + addressed/fan-out delivery.
        // channel.claim/renew/release mutate only the caller's own lease (T-2267).
        control::method::CHANNEL_POST
        | control::method::CHANNEL_CLAIM
        | control::method::CHANNEL_RENEW
        | control::method::CHANNEL_RELEASE
        | control::method::DISPATCH_ASK
        | control::method::DISPATCH_ANSWER
        | control::method::DISPATCH_ACK
        | control::method::EVENT_EMIT_TO
        | control::method::EVENT_BROADCAST
        | "session.register_remote"
        | "session.heartbeat"
        | "session.deregister_remote" => PermissionScope::Interact,

        // Control: topic lifecycle, retention policy, operator claim overrides,
        // and destructive bulk operations (T-2267). These affect other
        // subscribers or override another worker's ownership.
        control::method::CHANNEL_CREATE
        | control::method::CHANNEL_SET_RETENTION
        | control::method::CHANNEL_TRANSFER_CLAIM
        | control::method::CHANNEL_FORCE_RELEASE
        | control::method::CHANNEL_TRIM
        | control::method::CHANNEL_SWEEP => PermissionScope::Control,

        // Execute: irreversible whole-topic destruction (T-2421). One notch
        // above trim/sweep (Control): those empty a topic under a policy the
        // topic keeps; delete erases the topic's existence, cursors, claims,
        // and cv_index — for every subscriber, unrecoverably.
        control::method::CHANNEL_DELETE => PermissionScope::Execute,

        // Forwarded methods: use per-method scope from the session auth model.
        // Genuinely unknown methods still deny-by-default to Execute there.
        _ => auth::method_scope(method),
    }
}

/// T-2048: Write a single `HUB_AT_CAPACITY` JSON-RPC error envelope to a
/// just-accepted Unix-socket stream and close. LOUD refuse per IW-3 —
/// the client gets a structured `{error: {code: -32019, data:
/// {retry_after_ms}}}` envelope on their first `lines.next_line().await`
/// instead of a silent EOF. The `id` is `null` because no request has
/// been parsed yet.
async fn write_capacity_refusal<S>(stream: &mut S, retry_after_ms: u64)
where
    S: AsyncWrite + Unpin,
{
    let envelope = ErrorResponse::with_data(
        serde_json::Value::Null,
        control::error_code::HUB_AT_CAPACITY,
        &format!("Hub at capacity (retry in {retry_after_ms}ms)"),
        serde_json::json!({ "retry_after_ms": retry_after_ms }),
    );
    if let Ok(mut line) = serde_json::to_vec(&RpcResponse::Error(envelope)) {
        line.push(b'\n');
        let _ = stream.write_all(&line).await;
        let _ = stream.shutdown().await;
    }
}

/// Convert a hex string to a 32-byte array (for token_secret decoding).
fn hex_to_bytes(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 {
        return None;
    }
    let mut bytes = [0u8; 32];
    for i in 0..32 {
        bytes[i] = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(bytes)
}

/// Handle a `hub.auth` request — validate the token and upgrade connection scope.
fn handle_hub_auth_token(
    req: &Request,
    token_secret: &Option<String>,
    granted_scope: &mut Option<PermissionScope>,
    granted_reg: &mut Option<auth::RegisterClaim>,
    id: serde_json::Value,
) -> Option<RpcResponse> {
    let secret = match token_secret {
        Some(s) => s,
        None => {
            return Some(
                ErrorResponse::new(
                    id,
                    control::error_code::AUTH_DENIED,
                    "Token authentication not configured for this hub",
                )
                .into(),
            );
        }
    };

    let secret_bytes: auth::TokenSecret = match hex_to_bytes(secret) {
        Some(b) => b,
        None => {
            tracing::error!("Invalid hub token_secret (not valid hex)");
            return Some(
                ErrorResponse::internal_error(id, "Internal auth configuration error").into(),
            );
        }
    };

    // Extract the token string from params
    let token_str = match req.params.get("token").and_then(|t| t.as_str()) {
        Some(t) => t,
        None => {
            return Some(
                ErrorResponse::new(
                    id,
                    control::error_code::AUTH_REQUIRED,
                    "Missing 'token' parameter",
                )
                .into(),
            );
        }
    };

    // Validate the token (no session_id check — hub tokens are hub-scoped)
    match auth::validate_token(&secret_bytes, token_str, None) {
        Ok((payload, scope)) => {
            *granted_scope = Some(scope);
            // T-3760: a re-auth replaces the claim too (a plain token clears it).
            *granted_reg = payload.reg;
            tracing::info!(
                scope = %scope,
                "Hub connection authenticated via token"
            );
            Some(
                Response::success(
                    id,
                    serde_json::json!({
                        "authenticated": true,
                        "scope": scope.to_string(),
                    }),
                )
                .into(),
            )
        }
        Err(e) => {
            tracing::warn!(error = %e, "Hub token validation failed");
            Some(
                ErrorResponse::new(
                    id,
                    control::error_code::AUTH_DENIED,
                    &format!("Token validation failed: {e}"),
                )
                .into(),
            )
        }
    }
}

/// Fail-closed decision for an accepted Unix-socket peer (T-2448, T-2447 F1).
///
/// A security default must never fail *open*: both a UID mismatch and a
/// credential-extraction failure reject the connection. Only a same-UID peer
/// is granted `Execute`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum UnixPeerDecision {
    /// Same-UID peer: grant full `Execute` scope. Carries the peer pid (if any)
    /// for the audit log / legacy-method warn.
    Accept { peer_pid: Option<u32> },
    /// Reject the connection. `Some(uid)` = different-UID case (log the peer
    /// uid); `None` = credential extraction failed (fail-closed).
    Reject { uid_mismatch: Option<u32> },
}

/// Pure fail-closed policy for a Unix peer. Generic over the error type so it is
/// unit-testable without SO_PEERCRED ever actually failing — tests pass a
/// synthetic `Ok(creds)` / `Err(())`.
pub(crate) fn decide_unix_peer<E>(
    creds: Result<PeerCredentials, E>,
    owner_uid: u32,
) -> UnixPeerDecision {
    match creds {
        Ok(c) if c.is_same_user(owner_uid) => UnixPeerDecision::Accept { peer_pid: c.pid },
        Ok(c) => UnixPeerDecision::Reject {
            uid_mismatch: Some(c.uid),
        },
        Err(_) => UnixPeerDecision::Reject { uid_mismatch: None },
    }
}

/// Accept loop: spawns a task per connection.
///
/// Rejects connections from different UIDs (same security model as session server).
/// TCP connections start unauthenticated (only `hub.auth` allowed).
/// Unix connections from the same UID get full access.
/// Stops accepting when the shutdown signal is received, then waits up to 5 seconds
/// for active connections to complete.
pub async fn run_accept_loop(
    unix_listener: UnixListener,
    tcp_listener: Option<TcpListener>,
    tls_acceptor: Option<tokio_rustls::TlsAcceptor>,
    token_secret: Option<String>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let owner_uid = unsafe { libc::getuid() };
    // T-2048: `ConnGovernor` (process-global, installed by `run_with_tcp`
    // / `run_blocking` via `crate::governor::init()`) is the source of
    // truth for cap ENFORCEMENT. The per-loop `active_connections`
    // remains as the source of truth for DRAIN — it counts handlers
    // this specific accept loop spawned, immune to cross-test pollution
    // of the global governor in the same process.
    let active_connections = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let token_secret = std::sync::Arc::new(token_secret);
    let tls_acceptor = std::sync::Arc::new(tls_acceptor);

    loop {
        // Select over Unix listener, optional TCP listener, and shutdown signal
        tokio::select! {
            result = unix_listener.accept() => {
                match result {
                    Ok((mut stream, _addr)) => {
                        // Extract peer credentials and check UID
                        // T-1407: capture peer_pid so we can thread it into the
                        // audit log + legacy-method warn for Unix-socket callers.
                        // T-2448 (T-2447 F1): fail CLOSED. Both a UID mismatch
                        // and a credential-extraction failure reject the
                        // connection; only a same-UID peer is granted Execute.
                        let peer_pid: Option<u32> = match decide_unix_peer(
                            PeerCredentials::from_tokio_stream(&stream),
                            owner_uid,
                        ) {
                            UnixPeerDecision::Accept { peer_pid } => peer_pid,
                            UnixPeerDecision::Reject { uid_mismatch } => {
                                match uid_mismatch {
                                    Some(peer_uid) => tracing::warn!(
                                        peer_uid = peer_uid,
                                        owner_uid = owner_uid,
                                        "Hub: rejected Unix connection from different UID"
                                    ),
                                    None => tracing::warn!(
                                        owner_uid = owner_uid,
                                        "Hub: rejected Unix connection — could not extract \
                                         peer credentials (fail-closed)"
                                    ),
                                }
                                continue;
                            }
                        };

                        // T-2048: connection-cap check BEFORE spawn. LOUD refuse
                        // per IW-3 — write one envelope, close socket.
                        if let Err(hint) = crate::governor::conn_governor().try_acquire() {
                            tracing::warn!(
                                peer_pid = ?peer_pid,
                                retry_after_ms = hint.retry_after_ms,
                                "Hub: rejecting Unix connection — at capacity"
                            );
                            tokio::spawn(async move {
                                write_capacity_refusal(&mut stream, hint.retry_after_ms).await;
                            });
                            continue;
                        }

                        // Unix same-UID connections get full access (no auth needed)
                        let secret = token_secret.clone();
                        // T-2460: RAII guard owns releasing the governor slot +
                        // gauge on EVERY exit (incl. a panic in handle_connection).
                        let slot = ConnSlotGuard::new(
                            crate::governor::conn_governor(),
                            active_connections.clone(),
                        );
                        tokio::spawn(async move {
                            let _slot = slot; // released on drop — normal OR unwind
                            // T-1409: Unix connections have no TCP address; pass None.
                            handle_connection(
                                stream,
                                Some(PermissionScope::Execute),
                                (*secret).clone(),
                                peer_pid,
                                None,
                            )
                            .await;
                        });
                    }
                    Err(e) => {
                        tracing::error!(error = %e, "Hub Unix accept failed");
                        break;
                    }
                }
            }

            result = async {
                match tcp_listener.as_ref() {
                    Some(l) => l.accept().await,
                    None => std::future::pending().await,
                }
            } => {
                match result {
                    Ok((mut tcp_stream, peer_addr)) => {
                        tracing::info!(
                            %peer_addr,
                            "Hub: TCP connection accepted (TLS handshake pending)"
                        );

                        // T-2048: connection-cap check BEFORE spawn. For TCP we
                        // can't write a clean envelope until TLS completes —
                        // simplest LOUD refuse: close the socket and skip
                        // handshake entirely. Operator sees TLS-handshake-fail
                        // on the client side; capacity_hits_total surfaces
                        // server-side via `hub.governor_status`.
                        if let Err(hint) = crate::governor::conn_governor().try_acquire() {
                            tracing::warn!(
                                %peer_addr,
                                retry_after_ms = hint.retry_after_ms,
                                "Hub: rejecting TCP connection — at capacity"
                            );
                            // Close without TLS handshake — fastest path off the wire.
                            tokio::spawn(async move {
                                let _ = tcp_stream.shutdown().await;
                            });
                            continue;
                        }

                        // TCP connections start with zero scope (unauthenticated)
                        let secret = token_secret.clone();
                        let acceptor = tls_acceptor.clone();
                        // T-2460: RAII guard owns releasing the governor slot +
                        // gauge on EVERY exit (incl. a panic in handle_connection
                        // or the TLS accept future).
                        let slot = ConnSlotGuard::new(
                            crate::governor::conn_governor(),
                            active_connections.clone(),
                        );
                        let peer_addr_str = peer_addr.to_string();
                        tokio::spawn(async move {
                            let _slot = slot; // released on drop — normal OR unwind
                            // T-1407: TCP/TLS connections are network-remote; no
                            // local PID exists, pass None.
                            // T-1409: pass peer_addr so audit + warn carry the
                            // network source for callers without a `from` tag.
                            if let Some(tls) = acceptor.as_ref() {
                                // T-2515: bound the TLS handshake itself. `tls.accept().await`
                                // has no built-in deadline — a peer that completes the TCP
                                // handshake but stalls the TLS ClientHello would pin this task
                                // (and its ConnGovernor slot) forever, exhausting the cap and
                                // DoS-ing new fleet connections. This is the pre-handshake twin
                                // of T-2442's first-byte timeout, which lives inside
                                // handle_connection and only runs AFTER accept returns.
                                let hs_timeout = conn_handshake_timeout();
                                match tokio::time::timeout(hs_timeout, tls.accept(tcp_stream)).await {
                                    Ok(Ok(tls_stream)) => {
                                        handle_connection(
                                            tls_stream,
                                            None,
                                            (*secret).clone(),
                                            None,
                                            Some(peer_addr_str),
                                        )
                                        .await;
                                    }
                                    Ok(Err(e)) => {
                                        tracing::warn!(%peer_addr, error = %e, "Hub: TLS handshake failed");
                                    }
                                    Err(_) => {
                                        tracing::warn!(
                                            %peer_addr,
                                            timeout_ms = hs_timeout.as_millis(),
                                            "Hub: TLS handshake timed out — slot reclaimed (T-2515 conn-cap DoS guard)"
                                        );
                                    }
                                }
                            } else {
                                // No TLS configured — use raw TCP (tests only)
                                handle_connection(
                                    tcp_stream,
                                    None,
                                    (*secret).clone(),
                                    None,
                                    Some(peer_addr_str),
                                )
                                .await;
                            }
                        });
                    }
                    Err(e) => {
                        tracing::error!(error = %e, "Hub TCP accept failed");
                        // Don't break — Unix listener can still work
                    }
                }
            }

            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    tracing::info!("Hub: shutdown signal received, draining connections");
                    break;
                }
            }
        }
    }

    // Drain: wait up to 5 seconds for active connections to finish.
    // T-2048: drain uses the per-loop `active_connections` (counts only
    // handlers THIS accept loop spawned). The global `ConnGovernor` is
    // for ENFORCEMENT (process-wide cap); using its `current()` here
    // would block on counts polluted by other accept loops in the same
    // process (notably under cargo-test parallel harness).
    let drain_deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    while active_connections.load(std::sync::atomic::Ordering::Relaxed) > 0 {
        if tokio::time::Instant::now() >= drain_deadline {
            let remaining = active_connections.load(std::sync::atomic::Ordering::Relaxed);
            tracing::warn!(remaining, "Hub: drain timeout, forcing shutdown");
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

/// Handle a single hub client connection with auth enforcement.
///
/// `granted_scope`:
/// - `Some(Execute)` for Unix same-UID connections (full access)
/// - `None` for TCP connections (unauthenticated — only `hub.auth` allowed)
///
/// The scope can be upgraded via `hub.auth` with a valid token.
///
/// T-1407: `peer_pid` is the connect-time PID from `getsockopt(SO_PEERCRED)`
/// for Unix-socket callers; threaded into the audit log + legacy-method
/// warn so non-TermLink callers (raw JSON-RPC shells, third-party tools)
/// can be identified by `ps -p <pid>` even when the JSON-RPC `from` field
/// is absent. TCP/TLS connections pass `None`.
/// T-1409: `peer_addr` is the TCP source address (`"ip:port"`) for
/// network-remote callers; the network analogue of `peer_pid`. Unix
/// connections pass `None`.
/// T-2442: connection-liveness timeouts that close the unauthenticated
/// connection-cap-exhaustion DoS. A silent TCP client that completes TLS but
/// never speaks, or a half-open link with no FIN/RST, used to hold a
/// `ConnGovernor` slot forever (the slot is released only when the
/// per-connection task returns). All three are env-tunable and clamped.
///
/// Time a freshly-accepted connection has to send its first byte before the hub
/// drops it. A legitimate JSON-RPC / WS client speaks immediately after connect.
fn conn_handshake_timeout() -> std::time::Duration {
    std::time::Duration::from_millis(crate::governor::parse_env_u64_clamped(
        "TERMLINK_CONN_HANDSHAKE_TIMEOUT_MS",
        30_000,
        200,
        600_000,
    ))
}

/// Interval between hub-initiated WS keepalive pings. A live client answers with
/// a Pong, which resets the idle clock; a dead one never does.
fn ws_ping_interval() -> std::time::Duration {
    std::time::Duration::from_millis(crate::governor::parse_env_u64_clamped(
        "TERMLINK_WS_PING_INTERVAL_MS",
        30_000,
        100,
        600_000,
    ))
}

/// How long a WS connection may go with zero inbound frames (requests OR pongs)
/// before the hub closes it and releases its governor slot. Must exceed the ping
/// interval so a healthy-but-quiet push subscriber has several chances to pong.
fn ws_idle_timeout() -> std::time::Duration {
    std::time::Duration::from_millis(crate::governor::parse_env_u64_clamped(
        "TERMLINK_WS_IDLE_TIMEOUT_MS",
        120_000,
        200,
        3_600_000,
    ))
}

/// T-2528: how long the line-protocol read loop may block waiting for the next
/// request line before the hub closes the connection and releases its governor
/// slot. The WS twin of this (`ws_idle_timeout`) was added by T-2442; the line
/// path's inbound-idle bound was missed, leaving a pre-auth slowloris: a peer that
/// sends the sniff byte `{` (passing T-2442's first-byte guard) then stalls parks
/// forever in `read_capped_line`'s `fill_buf().await`, pinning its `ConnSlotGuard`;
/// `TERMLINK_MAX_CONNECTIONS` such idle connections deny the whole hub. Bounds only
/// the between-/initial-request read — a line long-poll blocks later inside dispatch
/// (`process_request_message`), so this never truncates a legitimate long-poll.
/// Default symmetric with `ws_idle_timeout` (120s).
fn line_idle_timeout() -> std::time::Duration {
    std::time::Duration::from_millis(crate::governor::parse_env_u64_clamped(
        "TERMLINK_LINE_IDLE_TIMEOUT_MS",
        120_000,
        200,
        3_600_000,
    ))
}

/// RAII guard for one accepted connection's capacity accounting (T-2460).
///
/// The accept loop reserves a `ConnGovernor` slot via `try_acquire()` BEFORE
/// spawning the per-connection task. Previously the release (`conn_governor()
/// .release()` + `active_connections.fetch_sub(1)`) ran on the line *after*
/// `handle_connection(...).await` inside the spawned task — so a panic anywhere
/// in `handle_connection` unwound past both lines and leaked the governor slot
/// AND the gauge permanently. That drifts the hub toward false `HUB_AT_CAPACITY`
/// refusals (-32019) and stalls the drain loop, which blocks on the gauge
/// reaching 0. Moving both releases into `Drop` makes them run on normal
/// completion AND on unwind. Construct AFTER a successful `try_acquire()`; the
/// guard then owns releasing that one slot + the gauge exactly once.
struct ConnSlotGuard<'a> {
    governor: &'a crate::governor::ConnGovernor,
    counter: std::sync::Arc<std::sync::atomic::AtomicU32>,
}

impl<'a> ConnSlotGuard<'a> {
    fn new(
        governor: &'a crate::governor::ConnGovernor,
        counter: std::sync::Arc<std::sync::atomic::AtomicU32>,
    ) -> Self {
        counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Self { governor, counter }
    }
}

impl Drop for ConnSlotGuard<'_> {
    fn drop(&mut self) {
        self.governor.release();
        self.counter
            .fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
    }
}

async fn handle_connection<S>(
    stream: S,
    initial_scope: Option<PermissionScope>,
    token_secret: Option<String>,
    peer_pid: Option<u32>,
    peer_addr: Option<String>,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    // T-2305 (arc-004 push-transport): sniff the first byte to distinguish a
    // WebSocket upgrade — an HTTP request line begins with 'G' of "GET " — from
    // the legacy newline-delimited JSON-RPC line protocol, whose first byte is
    // '{' (a JSON object). The sniffed byte must not be lost, so we replay it to
    // whichever handler runs via PeekedStream. Both handlers share one dispatch
    // path (`process_request_message`), so auth/rate-limit/audit stay identical.
    let mut stream = stream;
    let mut first = [0u8; 1];
    // T-2442: bound the first-byte read. A connection that completes TLS but
    // never sends anything must not pin a governor slot indefinitely.
    let handshake_timeout = conn_handshake_timeout();
    let n = match tokio::time::timeout(handshake_timeout, stream.read(&mut first)).await {
        Ok(Ok(0)) => return, // client closed before sending anything
        Ok(Ok(n)) => n,
        Ok(Err(e)) => {
            tracing::debug!(error = %e, "Hub: read error before dispatch");
            return;
        }
        Err(_) => {
            tracing::debug!(
                timeout_ms = handshake_timeout.as_millis(),
                peer = ?peer_addr,
                "Hub: connection sent no data before handshake timeout — closing (T-2442 conn-cap DoS guard)"
            );
            return;
        }
    };
    let is_ws = first[..n].first() == Some(&b'G');
    let stream = PeekedStream::new(first[..n].to_vec(), stream);

    if is_ws {
        handle_ws_connection(stream, initial_scope, token_secret, peer_pid, peer_addr).await;
    } else {
        handle_line_connection(stream, initial_scope, token_secret, peer_pid, peer_addr).await;
    }
}

/// Max bytes for a single newline-delimited JSON-RPC request line (T-2518).
/// Mirrors the binary codec's `MAX_PAYLOAD_SIZE` so both inbound transports
/// enforce the same 16 MiB bound; a peer that streams bytes without a newline is
/// aborted here instead of buffering unboundedly (a pre-auth OOM DoS).
const MAX_LINE_BYTES: usize = termlink_protocol::MAX_PAYLOAD_SIZE as usize;

/// Outcome of one bounded line read (T-2518).
#[derive(Debug)]
enum LineRead {
    /// A full line was read into the buffer (newline consumed, or final line at EOF).
    Line,
    /// Clean EOF with no pending bytes.
    Eof,
    /// The line exceeded the cap before a newline — caller must abort the connection.
    TooLong,
    /// Underlying read error.
    Io(std::io::Error),
}

/// Read one `\n`-delimited line into `buf` (excluding the newline), enforcing a
/// hard byte cap so an unterminated stream cannot exhaust memory (T-2518). Reads
/// through the `AsyncBufRead` fill/consume interface so the cap is checked as
/// bytes arrive — never after buffering an unbounded amount, which is exactly the
/// failure mode of `next_line()` this replaces.
async fn read_capped_line<R>(reader: &mut R, buf: &mut Vec<u8>, max: usize) -> LineRead
where
    R: tokio::io::AsyncBufRead + Unpin,
{
    buf.clear();
    loop {
        let available = match reader.fill_buf().await {
            Ok(b) => b,
            Err(e) => return LineRead::Io(e),
        };
        if available.is_empty() {
            return if buf.is_empty() {
                LineRead::Eof
            } else {
                LineRead::Line
            };
        }
        let (to_copy, consume_n, found) = match available.iter().position(|&b| b == b'\n') {
            Some(i) => (i, i + 1, true),
            None => (available.len(), available.len(), false),
        };
        if buf.len() + to_copy > max {
            return LineRead::TooLong;
        }
        buf.extend_from_slice(&available[..to_copy]);
        reader.consume(consume_n);
        if found {
            return LineRead::Line;
        }
    }
}

/// T-2305: the legacy newline-delimited JSON-RPC transport (extracted verbatim
/// from the old `handle_connection` body — behaviour unchanged for line clients).
/// T-2518: the uncapped `.lines()` read was replaced with `read_capped_line` to
/// bound a single request line at `MAX_LINE_BYTES` (pre-auth unbounded-line DoS).
async fn handle_line_connection<S>(
    stream: S,
    initial_scope: Option<PermissionScope>,
    token_secret: Option<String>,
    peer_pid: Option<u32>,
    peer_addr: Option<String>,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (reader, mut writer) = tokio::io::split(stream);
    let mut reader = BufReader::new(reader);
    let mut granted_scope = initial_scope;
    // T-3760: the registration claim this connection presented in hub.auth, if any.
    let mut granted_reg: Option<auth::RegisterClaim> = None;
    let mut line_buf: Vec<u8> = Vec::new();

    loop {
        // T-2528: bound the inbound-idle read. Without this a peer that sends the
        // sniff byte `{` (passing T-2442's first-byte guard) then withholds the rest
        // parks in `fill_buf().await` forever, pinning its ConnSlotGuard — the line
        // twin of the WS idle timeout (T-2442). Covers only the between-/initial-
        // request read; a line long-poll blocks later inside process_request_message,
        // so this never truncates a legitimate long-poll. On elapse: drop the guard.
        let read = match tokio::time::timeout(
            line_idle_timeout(),
            read_capped_line(&mut reader, &mut line_buf, MAX_LINE_BYTES),
        )
        .await
        {
            Ok(r) => r,
            Err(_) => {
                tracing::warn!(
                    peer = ?peer_addr,
                    idle_ms = line_idle_timeout().as_millis(),
                    "Hub: line connection idle beyond timeout — closing, slot reclaimed (T-2528 conn-cap DoS guard)"
                );
                break;
            }
        };
        match read {
            LineRead::Line => {}
            LineRead::Eof => break,
            LineRead::TooLong => {
                tracing::warn!(
                    peer = ?peer_addr,
                    max = MAX_LINE_BYTES,
                    "Hub: request line exceeded max length before newline — closing (T-2518 unbounded-line pre-auth DoS guard)"
                );
                break;
            }
            LineRead::Io(e) => {
                tracing::debug!(error = %e, "Hub: line read error");
                break;
            }
        }
        // Match `next_line()` semantics: strip a trailing CR from a CRLF line.
        if line_buf.last() == Some(&b'\r') {
            line_buf.pop();
        }
        let line = match std::str::from_utf8(&line_buf) {
            Ok(s) => s,
            Err(_) => {
                tracing::debug!(peer = ?peer_addr, "Hub: non-UTF8 request line — closing");
                break;
            }
        };
        // T-3478: hub-side timing, so a slow call a client sees can be attributed.
        let started = std::time::Instant::now();
        if let Some(mut json) =
            process_request_message(line, &token_secret, &mut granted_scope, &mut granted_reg, peer_pid, &peer_addr)
                .await
        {
            let handled = started.elapsed();
            json.push('\n');
            // T-3474: flush after every response. Over TLS, write_all returns once
            // rustls holds the bytes; what did not fit the socket send buffer stays
            // in rustls until a flush, and the loop goes back to reading. A remote
            // peer then got the first ~155 KB of a 278 KB channel.list and nothing
            // more (loopback's larger buffer hid it).
            if let Err(e) = writer.write_all(json.as_bytes()).await {
                tracing::debug!(error = %e, "Hub: client disconnected");
                break;
            }
            if let Err(e) = writer.flush().await {
                tracing::debug!(error = %e, "Hub: flush failed, client disconnected");
                break;
            }
            let written = started.elapsed() - handled;
            let total_ms = (handled + written).as_millis() as u64;
            if crate::rpc_audit::is_slow(total_ms, crate::rpc_audit::slow_ms()) {
                // The request is parsed a second time only when it was slow.
                let req = serde_json::from_str::<serde_json::Value>(line).ok();
                let method = req
                    .as_ref()
                    .and_then(|v| v.get("method").and_then(|m| m.as_str()).map(str::to_string))
                    .unwrap_or_else(|| "(unparsed)".to_string());
                let requested_wait_ms = req.as_ref().and_then(|v| {
                    v.get("params").and_then(|p| p.get("timeout_ms")).and_then(|t| t.as_u64())
                });
                crate::rpc_audit::record_slow(
                    &method,
                    peer_addr.as_deref(),
                    handled.as_millis() as u64,
                    written.as_millis() as u64,
                    requested_wait_ms,
                );
            }
        }
    }
}

/// T-2305 (arc-004 push-transport S1): the WebSocket transport. Completes the
/// RFC6455 handshake over the already-TLS-terminated stream, then carries the
/// same JSON-RPC dispatch as the line transport — one request per text frame,
/// one response per text frame. `hub.auth` flows through the shared dispatch so
/// HMAC scope-caching (invalid → authed calls rejected) is reused verbatim.
/// S2 will add the server→client broadcast push loop alongside this read side.
async fn handle_ws_connection<S>(
    stream: S,
    initial_scope: Option<PermissionScope>,
    token_secret: Option<String>,
    peer_pid: Option<u32>,
    peer_addr: Option<String>,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::Message;

    // T-2516: bound the WS upgrade handshake. `accept_async` reads the full HTTP
    // upgrade request off the wire with no built-in deadline — a peer that sends
    // the sniff byte 'G' (passing T-2442's first-byte guard) then withholds the
    // rest would pin this task and its ConnGovernor slot forever. Sibling of
    // T-2515 (tls.accept) — the third and final handshake await on the
    // slot-holding path.
    let ws = match tokio::time::timeout(
        conn_handshake_timeout(),
        tokio_tungstenite::accept_async(stream),
    )
    .await
    {
        Ok(Ok(ws)) => ws,
        Ok(Err(e)) => {
            tracing::debug!(error = %e, "Hub: WebSocket handshake failed");
            return;
        }
        Err(_) => {
            tracing::warn!(
                peer = ?peer_addr,
                "Hub: WebSocket handshake timed out — slot reclaimed (T-2516 conn-cap DoS guard)"
            );
            return;
        }
    };
    tracing::debug!(
        peer = ?peer_addr,
        "Hub: WebSocket connection upgraded (arc-004 push-transport)"
    );

    // T-2306 (S2): split so the hub can PUSH server-initiated frames concurrently
    // with serving the client's request frames. `sink` is the write half, `source`
    // the read half; a single `tokio::select!` task multiplexes both — no second
    // task, so `granted_scope` needs no lock.
    let (mut sink, mut source) = ws.split();
    let mut granted_scope = initial_scope;
    let mut granted_reg: Option<auth::RegisterClaim> = None; // T-3760

    // T-2307 (S3): per-connection topic filter set via `hub.ws_subscribe`. Empty =
    // not subscribed → no pushes (opt-in default; the S2 firehose is now gated).
    let mut topic_filter: Vec<String> = Vec::new();

    // Subscribe to the in-process broadcast up front (before auth) so no event is
    // missed between subscribe completing and the first push. Events are drained and
    // dropped until the connection has both authed AND subscribed (gated below).
    // `None` when the aggregator is not initialized (a minimal test harness) → the
    // push arm stays dormant forever.
    let mut event_rx = router::aggregator().map(|a| a.subscribe());

    // T-2442: hub-initiated keepalive + inbound-idle timeout. A subscribed push
    // client may sit silent for minutes (it only receives), so the hub pings on
    // a timer and drops the connection if no inbound frame (request OR pong) has
    // arrived within the idle window — reclaiming the governor slot for dead or
    // half-open peers. `last_activity` is reset on every inbound frame.
    let ping_interval = ws_ping_interval();
    let idle_timeout = ws_idle_timeout();
    let mut ping_timer = tokio::time::interval(ping_interval);
    ping_timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ping_timer.tick().await; // consume the immediate first tick
    let mut last_activity = tokio::time::Instant::now();

    loop {
        tokio::select! {
            // ---- keepalive: ping the client; drop the connection if it has gone idle ----
            _ = ping_timer.tick() => {
                if last_activity.elapsed() >= idle_timeout {
                    tracing::debug!(
                        idle_ms = last_activity.elapsed().as_millis(),
                        peer = ?peer_addr,
                        "Hub: WS connection idle beyond timeout — closing (T-2442 conn-cap DoS guard)"
                    );
                    break;
                }
                if sink.send(Message::Ping(Vec::new())).await.is_err() { break; }
            }

            // ---- client → hub: request frames (same dispatch as the line path) ----
            msg = source.next() => {
                // Any inbound frame — request, pong, ping, even a read error we
                // are about to break on — proves the peer is alive; reset the clock.
                last_activity = tokio::time::Instant::now();
                let msg = match msg {
                    Some(Ok(m)) => m,
                    Some(Err(e)) => { tracing::debug!(error = %e, "Hub: WS read error"); break; }
                    None => break, // client closed
                };
                match msg {
                    Message::Text(txt) => {
                        // T-2307: intercept the WS-only `hub.ws_subscribe` control to set
                        // the per-connection topic filter; everything else goes to the
                        // shared dispatch (identical to the line path).
                        if let Some(reply) = maybe_handle_ws_subscribe(
                            txt.as_str(), &granted_scope, &mut topic_filter, peer_pid, &peer_addr,
                        ) {
                            if sink.send(Message::Text(reply)).await.is_err() { break; }
                        } else if let Some(json) = process_request_message(
                            txt.as_str(), &token_secret, &mut granted_scope, &mut granted_reg, peer_pid, &peer_addr,
                        ).await
                            && sink.send(Message::Text(json)).await.is_err() { break; }
                    }
                    Message::Binary(bin) => {
                        // Permissive: accept JSON-RPC in a binary frame too.
                        if let Ok(txt) = String::from_utf8(bin.to_vec()) {
                            if let Some(reply) = maybe_handle_ws_subscribe(
                                &txt, &granted_scope, &mut topic_filter, peer_pid, &peer_addr,
                            ) {
                                if sink.send(Message::Text(reply)).await.is_err() { break; }
                            } else if let Some(json) = process_request_message(
                                &txt, &token_secret, &mut granted_scope, &mut granted_reg, peer_pid, &peer_addr,
                            ).await
                                && sink.send(Message::Text(json)).await.is_err() { break; }
                        }
                    }
                    Message::Ping(p) => { let _ = sink.send(Message::Pong(p)).await; }
                    Message::Close(_) => break,
                    _ => {} // Pong / Frame — ignore
                }
            }

            // ---- hub → client: pushed broadcast events (only once authenticated) ----
            ev = recv_event(&mut event_rx) => {
                match ev {
                    Ok(event) => {
                        // T-2307: forward only if authenticated AND the event's topic
                        // matches this connection's subscription filter (empty filter =
                        // not subscribed = no push). Otherwise drain and drop.
                        if granted_scope.is_some() && ws_topic_matches(&topic_filter, &event.topic) {
                            let push = serde_json::json!({
                                "jsonrpc": "2.0",
                                "method": "hub.event",
                                "params": event,
                            });
                            if sink.send(Message::Text(push.to_string())).await.is_err() {
                                break;
                            }
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                        tracing::warn!(skipped = n, "Hub: WS push loop lagged, dropping events");
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                        // Aggregator gone — stop selecting on a dead channel, keep serving requests.
                        event_rx = None;
                    }
                }
            }
        }
    }
}

/// T-2306 (arc-004 push-transport S2): await the next broadcast event, or never
/// resolve when there is no receiver — so the WS push `select!` arm stays dormant
/// (instead of busy-looping) when the aggregator isn't initialized or has closed.
async fn recv_event(
    rx: &mut Option<tokio::sync::broadcast::Receiver<crate::aggregator::AggregatedEvent>>,
) -> Result<crate::aggregator::AggregatedEvent, tokio::sync::broadcast::error::RecvError> {
    match rx {
        Some(r) => r.recv().await,
        None => std::future::pending().await,
    }
}

/// T-2307 (arc-004 push-transport S3): does `topic` match any entry of this
/// connection's subscription filter? An entry matches exactly, or as a prefix
/// when written `stem*` (e.g. `dm:*` matches every `dm:` topic). An empty filter
/// matches nothing — the opt-in default (no `hub.ws_subscribe` → no pushes).
fn ws_topic_matches(filter: &[String], topic: &str) -> bool {
    filter.iter().any(|pat| match pat.strip_suffix('*') {
        Some(stem) => topic.starts_with(stem),
        None => topic == pat,
    })
}

/// T-2307 (arc-004 push-transport S3): if `text` is a WS-only `hub.ws_subscribe`
/// control message, apply it to the per-connection `topic_filter` and return the
/// serialized ack/error to send back; otherwise return `None` so the caller falls
/// through to the shared JSON-RPC dispatch. Auth-gated: an unauthenticated or
/// under-scoped connection is refused (never silently subscribed).
fn maybe_handle_ws_subscribe(
    text: &str,
    granted_scope: &Option<PermissionScope>,
    topic_filter: &mut Vec<String>,
    peer_pid: Option<u32>,
    peer_addr: &Option<String>,
) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    if v.get("method").and_then(|m| m.as_str()) != Some("hub.ws_subscribe") {
        return None;
    }
    let id = v.get("id").cloned().unwrap_or(serde_json::Value::Null);

    // T-2372: ws_subscribe is intercepted before process_request_message, so it
    // must charge the same per-sender rate governor and record the same rpc_audit
    // entry as every other authed RPC — otherwise a client can spam ws_subscribe
    // frames un-throttled and with no audit trail (arc-004 review finding #3).
    // T-2432: sender-key derivation is shared with process_request_message via
    // governor::derive_sender_key so the two intercept paths can never drift.
    let from = v
        .get("params")
        .and_then(|p| p.get("from"))
        .and_then(|f| f.as_str());
    let sender_id = v
        .get("params")
        .and_then(|p| p.get("sender_id"))
        .and_then(|f| f.as_str());
    let peer_addr_ref = peer_addr.as_deref();
    let sender_key = crate::governor::derive_sender_key(from, sender_id, peer_addr_ref, peer_pid);
    if let Err(hint) = crate::governor::rate_governor()
        .try_acquire(&sender_key, crate::governor::now_ms())
    {
        tracing::warn!(
            method = "hub.ws_subscribe",
            sender = %sender_key,
            retry_after_ms = hint.retry_after_ms,
            "Hub: rate-limited ws_subscribe"
        );
        return Some(
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {
                    "code": control::error_code::RATE_LIMITED,
                    "message": format!(
                        "Rate limit exceeded for sender '{sender_key}' (retry in {}ms)",
                        hint.retry_after_ms
                    ),
                    "data": { "retry_after_ms": hint.retry_after_ms, "sender": sender_key }
                }
            })
            .to_string(),
        );
    }
    crate::rpc_audit::record("hub.ws_subscribe", from, peer_pid, peer_addr_ref, None);

    // Require an authenticated connection with at least Observe scope.
    match *granted_scope {
        None => Some(
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {
                    "code": control::error_code::AUTH_REQUIRED,
                    "message": "hub.ws_subscribe requires authentication. Call 'hub.auth' first."
                }
            })
            .to_string(),
        ),
        Some(scope) if !scope.satisfies(PermissionScope::Observe) => Some(
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {
                    "code": control::error_code::AUTH_DENIED,
                    "message": "hub.ws_subscribe requires 'observe' scope."
                }
            })
            .to_string(),
        ),
        Some(_) => {
            let topics: Vec<String> = v
                .get("params")
                .and_then(|p| p.get("topics"))
                .and_then(|t| t.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            *topic_filter = topics.clone(); // a second call replaces the filter
            Some(
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": { "subscribed": topics, "count": topic_filter.len() }
                })
                .to_string(),
            )
        }
    }
}

/// T-3702 (arc-011 B-4, 06a AL-32): the hub's row for a founding verb
/// (`command.inject`, `command.execute`), allowed or refused, written before the
/// scope check answers and before the relay. `Some(resp)` only when the row
/// could not be written (FCW-132); a scope refusal is still answered by the
/// ordinary scope check after its row is on disk. Owner-only is the session's
/// check: the hub relays `params.from` unchanged.
pub(crate) fn founding_hub_gate(
    req: &Request,
    granted: PermissionScope,
    required: PermissionScope,
    caller: &crate::rpc_audit::AdminCaller<'_>,
) -> Option<RpcResponse> {
    use termlink_session::founding_log::{self, Decision};
    if !founding_log::is_founding_verb(&req.method) {
        return None;
    }
    let decision = if granted.satisfies(required) {
        Decision::Allowed
    } else {
        Decision::RefusedScope { required, granted }
    };
    match crate::rpc_audit::founding_row(&req.method, caller, &req.params, granted, &decision) {
        Ok(()) => None,
        Err(e) => {
            tracing::error!(method = %req.method, error = %e, "T-3702: founding verb refused at the hub, use-log row not written (FCW-132)");
            let id = req.id.clone().unwrap_or(serde_json::Value::Null);
            Some(founding_log::log_unwritable(id, &req.method, &e))
        }
    }
}

/// T-3701 (arc-011 B-3, 06a AL-31): run an admin RPC between its two admin-log
/// rows. The intent row is written first; if it cannot be written the RPC is
/// refused and nothing acts (FCW-128). The result row follows the act.
pub(crate) async fn dispatch_admin(
    req: &Request,
    caller: &crate::rpc_audit::AdminCaller<'_>,
    peer_addr: Option<&str>,
) -> Option<RpcResponse> {
    dispatch_admin_with(req, caller, || router::route(req, peer_addr)).await
}

/// `dispatch_admin` with the act injected (tests prove a refused RPC never acts).
pub(crate) async fn dispatch_admin_with<F, Fut>(
    req: &Request,
    caller: &crate::rpc_audit::AdminCaller<'_>,
    act: F,
) -> Option<RpcResponse>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Option<RpcResponse>>,
{
    let id = req.id.clone().unwrap_or(serde_json::Value::Null);
    let row = match crate::rpc_audit::admin_intent(&req.method, caller, &req.params) {
        Ok(r) => r,
        Err(e) => {
            tracing::error!(method = %req.method, error = %e, "T-3701: admin RPC refused, admin-log row not written (FCW-128)");
            return Some(
                ErrorResponse::with_data(
                    id,
                    crate::mail_guard::ADMIN_LOG_UNWRITABLE,
                    &format!(
                        "refused: '{}' is an admin RPC and its admin-log row could not be written ({e}); \
                         nothing was done (FCW-128)",
                        req.method
                    ),
                    serde_json::json!({"fcw": "FCW-128"}),
                )
                .into(),
            );
        }
    };
    let resp = act().await;
    let (ok, detail) = match &resp {
        Some(RpcResponse::Success(r)) => (true, r.result.to_string()),
        Some(RpcResponse::Error(e)) => (false, format!("{}: {}", e.error.code, e.error.message)),
        None => (true, String::new()),
    };
    let detail: String = detail.chars().take(512).collect();
    crate::rpc_audit::admin_result(&row, &req.method, ok, &detail);
    resp
}

/// T-4097: remove the signed `caller` member from a request's params and return it.
fn take_caller_block(params: &mut serde_json::Value) -> Option<serde_json::Value> {
    match params {
        serde_json::Value::Object(m) => m.remove(termlink_session::caller_sig::FIELD),
        _ => None,
    }
}

/// T-2305: process one JSON-RPC request message (one line for the legacy
/// transport, or the text of one WS frame for arc-004 push-transport) and return
/// the serialized response WITHOUT a trailing newline, or `None` for a
/// notification / empty input. Both transports call this, so auth (`hub.auth` →
/// `granted_scope`), rate-limiting, audit, and permission checks are identical —
/// there is no second dispatch path to drift out of sync.
async fn process_request_message(
    line: &str,
    token_secret: &Option<String>,
    granted_scope: &mut Option<PermissionScope>,
    granted_reg: &mut Option<auth::RegisterClaim>,
    peer_pid: Option<u32>,
    peer_addr: &Option<String>,
) -> Option<String> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }

    let response = match serde_json::from_str::<Request>(line) {
            Ok(mut req) => {
                // T-4097: the signed caller block is taken out before anything reads the params,
                // so no handler (and no session a call is routed to) ever sees it.
                let caller_block = take_caller_block(&mut req.params);
                // T-1304: Record every parseable RPC dispatch (auth attempts,
                // notifications, and authenticated calls). Auth rejections still
                // get recorded — that's the point: the audit log is "what was
                // asked of the hub", not "what succeeded". Best-effort, swallows
                // errors; never blocks dispatch.
                // T-1309: thread optional caller display_name from params.from
                // so legacy-caller breakdown is possible in `fw metrics api-usage`.
                let from = req.params.get("from").and_then(|v| v.as_str());
                let peer_addr_ref = peer_addr.as_deref();

                // T-2048: per-sender rate-limit check BEFORE any dispatch.
                // T-2432 (PL-218): key priority now lives in
                // governor::derive_sender_key — `params.from` → verified
                // `params.sender_id` (every channel.post carries it, T-1427)
                // → `peer_addr` → `peer_pid` → "anonymous". Preferring stable
                // identity over pid means one-shot CLI invocations accumulate
                // into ONE bucket instead of minting a fresh bucket per
                // process (PL-209 bloat mechanism).
                let sender_id = req.params.get("sender_id").and_then(|v| v.as_str());
                let sender_key = crate::governor::derive_sender_key(
                    from,
                    sender_id,
                    peer_addr_ref,
                    peer_pid,
                );
                if let Err(hint) = crate::governor::rate_governor()
                    .try_acquire(&sender_key, crate::governor::now_ms())
                {
                    let id = req.id.clone().unwrap_or(serde_json::Value::Null);
                    tracing::warn!(
                        method = %req.method,
                        sender = %sender_key,
                        retry_after_ms = hint.retry_after_ms,
                        "Hub: rate-limited request"
                    );
                    Some(
                        ErrorResponse::with_data(
                            id,
                            control::error_code::RATE_LIMITED,
                            &format!(
                                "Rate limit exceeded for sender '{sender_key}' (retry in {}ms)",
                                hint.retry_after_ms
                            ),
                            serde_json::json!({
                                "retry_after_ms": hint.retry_after_ms,
                                "sender": sender_key,
                            }),
                        )
                        .into(),
                    )
                } else {
                // T-1622: thread `topic` from params so the legacy event.broadcast
                // residue can be sliced by destination channel — closes the last
                // T-1166 visibility gap (operator can ID *which* channels the
                // residue is going to without SSH+jq on the hub).
                let topic = req.params.get("topic").and_then(|v| v.as_str());
                crate::rpc_audit::record(&req.method, from, peer_pid, peer_addr_ref, topic);
                // T-1311: real-time warn-log when a legacy primitive is dispatched.
                // Rate-limited to one log per (method, from) per 5 minutes inside
                // warn_if_legacy. Operator tailing logs sees deprecated usage
                // immediately, not days later in the audit tally.
                // T-1407: include peer_pid so the warn line carries the originating
                // PID for Unix-socket callers — closes the anonymous-poller blind
                // spot diagnosed during the T-1166 bake.
                // T-1409: include peer_addr so the warn line carries the TCP
                // source address for network callers without a `from` tag.
                crate::rpc_audit::warn_if_legacy(&req.method, from, peer_pid, peer_addr_ref);
                if req.method == control::method::HUB_AUTH {
                    // hub.auth is always allowed (it's the authentication mechanism)
                    let id = req.id.clone().unwrap_or(serde_json::Value::Null);
                    handle_hub_auth_token(&req, token_secret, granted_scope, granted_reg, id)
                } else if req.is_notification() {
                    // Notifications don't get responses
                    router::route(&req, peer_addr_ref).await
                } else {
                    // T-4097 (log mode): record who made an authenticated state-changing call.
                    // Never changes the response; enforcement is not built (operator step).
                    if let Some(scope) = *granted_scope {
                        let required = hub_method_scope(&req.method);
                        if required.satisfies(PermissionScope::Interact) && scope.satisfies(required) {
                            crate::caller_check::observe(
                                &termlink_session::discovery::runtime_dir(),
                                &req.method,
                                &req.params,
                                caller_block.as_ref(),
                                || crate::caller_check::unsigned_hint(from, sender_id, peer_pid, peer_addr_ref),
                            );
                        }
                    }
                    match *granted_scope {
                        None => {
                            // Unauthenticated — only hub.auth is allowed
                            let id = req.id.clone().unwrap_or(serde_json::Value::Null);
                            tracing::warn!(
                                method = %req.method,
                                "Hub: rejected unauthenticated request"
                            );
                            Some(
                                ErrorResponse::new(
                                    id,
                                    control::error_code::AUTH_REQUIRED,
                                    "Authentication required. Call 'hub.auth' with a valid token first.",
                                )
                                .into(),
                            )
                        }
                        Some(scope) if granted_reg.is_some() && router::is_session_registration_method(&req.method) => {
                            // T-3760: a registration claim authorises exactly these
                            // three methods, bound to its principal (router enforces).
                            router::route_session_registration(&req, scope, granted_reg.as_ref(), peer_addr_ref)
                        }
                        Some(scope) => {
                            // Check permission scope
                            let required = hub_method_scope(&req.method);
                            let founding_caller = crate::rpc_audit::AdminCaller {
                                from,
                                sender_id,
                                peer_addr: peer_addr_ref,
                                peer_pid,
                            };
                            if let Some(refused) = founding_hub_gate(&req, scope, required, &founding_caller) {
                                // T-3702 (B-4, FCW-132): no hub row, no relay.
                                Some(refused)
                            } else if !scope.satisfies(required) {
                                let id = req.id.clone().unwrap_or(serde_json::Value::Null);
                                tracing::warn!(
                                    method = %req.method,
                                    required = %required,
                                    granted = %scope,
                                    "Hub: permission denied"
                                );
                                Some(
                                    ErrorResponse::new(
                                        id,
                                        control::error_code::AUTH_DENIED,
                                        &format!(
                                            "Permission denied: '{}' requires '{}' scope, connection has '{}'. \
                                             Re-authenticate with a token minted at '{}' scope or higher \
                                             (e.g. `termlink token create --scope {}`), or pass `--scope {}` \
                                             on the remote call. This is a SCOPE mismatch, not a bad secret.",
                                            req.method, required, scope, required, required, required
                                        ),
                                    )
                                    .into(),
                                )
                            } else if crate::rpc_audit::is_admin_method(&req.method) {
                                // T-3701 (B-3, FCW-128): admin row before the act.
                                let caller = crate::rpc_audit::AdminCaller {
                                    from,
                                    sender_id,
                                    peer_addr: peer_addr_ref,
                                    peer_pid,
                                };
                                dispatch_admin(&req, &caller, peer_addr_ref).await
                            } else if router::is_session_registration_method(&req.method) {
                                // T-3760: owned records are protected from claim-less callers.
                                router::route_session_registration(&req, scope, None, peer_addr_ref)
                            } else {
                                router::route(&req, peer_addr_ref).await
                            }
                        }
                    }
                }
                } // close T-2048 else-branch
            }
            Err(e) => {
                tracing::warn!(error = %e, "Hub: failed to parse JSON-RPC request");
                Some(ErrorResponse::parse_error().into())
            }
        };

    response.map(|resp| {
        serde_json::to_string(&resp).unwrap_or_else(|e| {
            tracing::error!(error = %e, "Hub: failed to serialize response");
            let err: RpcResponse =
                ErrorResponse::internal_error(serde_json::Value::Null, "serialization error")
                    .into();
            serde_json::to_string(&err).unwrap_or_else(|_| {
                r#"{"jsonrpc":"2.0","error":{"code":-32603,"message":"serialization error"},"id":null}"#.to_string()
            })
        })
    })
}

/// T-2305 (arc-004 push-transport): replays a small already-read prefix (the
/// sniffed first byte) before delegating reads to the inner stream, so the
/// WS-vs-line first-byte sniff doesn't consume the byte the WS handshake or the
/// line parser still needs. Writes pass straight through. Generic over the same
/// `AsyncRead + AsyncWrite` bound as `handle_connection`, so it wraps a
/// `TlsStream`, a raw `TcpStream`, or a Unix stream uniformly.
struct PeekedStream<S> {
    prefix: Vec<u8>,
    pos: usize,
    inner: S,
}

impl<S> PeekedStream<S> {
    fn new(prefix: Vec<u8>, inner: S) -> Self {
        Self {
            prefix,
            pos: 0,
            inner,
        }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for PeekedStream<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        if self.pos < self.prefix.len() {
            let remaining = &self.prefix[self.pos..];
            let n = remaining.len().min(buf.remaining());
            buf.put_slice(&remaining[..n]);
            self.pos += n;
            return Poll::Ready(Ok(()));
        }
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for PeekedStream<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::sync::RwLock;

    use termlink_session::handler::SessionContext;
    use termlink_session::manager::Session;
    use termlink_session::registration::SessionConfig;
    use termlink_session::server as session_server;

    use crate::test_util::ENV_LOCK;

    static TEST_COUNTER: AtomicU32 = AtomicU32::new(0);

    // ── T-2518: the line transport must bound a single request line so an
    // unterminated pre-auth stream cannot exhaust hub memory. ──
    #[tokio::test]
    async fn read_capped_line_rejects_overlong() {
        // 20 bytes, no newline, cap 8 → abort as TooLong, do NOT buffer it all.
        let data = [b'x'; 20];
        let mut reader = BufReader::new(&data[..]);
        let mut buf = Vec::new();
        match read_capped_line(&mut reader, &mut buf, 8).await {
            LineRead::TooLong => {}
            other => panic!("expected TooLong for an over-cap unterminated line, got {:?}", other),
        }
    }

    // ── T-2528: the line transport must reclaim a connection whose peer stalls
    // mid-stream (the pre-auth slowloris). A peer that sends the sniff byte `{`
    // then withholds the newline parks the read in fill_buf() forever; without an
    // idle timeout its ConnSlotGuard is never released and TERMLINK_MAX_CONNECTIONS
    // such connections deny the whole hub. This drives handle_line_connection over
    // a duplex stream that sends `{` and never a newline (client half kept ALIVE so
    // the read blocks Pending, NOT EOF — EOF would let the handler return even
    // without the fix, making the test a false pass) and asserts the handler RETURNS
    // once the short idle timeout fires. Reverting the timeout wrap makes it hang →
    // the outer bound elapses → this assertion FAILS (load-bearing). ──
    #[tokio::test]
    async fn line_idle_timeout_reclaims_stalled_slot() {
        let _lock = ENV_LOCK.lock().await;
        // Min clamp is 200ms; use it so the test is fast but the guard genuinely fires.
        unsafe { std::env::set_var("TERMLINK_LINE_IDLE_TIMEOUT_MS", "200") };

        let (mut client, server) = tokio::io::duplex(1024);
        // Sniff byte, no newline. Keep `client` alive across the handler run below so
        // the server side sees Pending (a stalled peer), not EOF (a closed peer).
        client.write_all(b"{").await.unwrap();

        let res = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            handle_line_connection(server, None, None, None, None),
        )
        .await;

        // Hold the client until AFTER the handler completes, then release it.
        drop(client);
        unsafe { std::env::remove_var("TERMLINK_LINE_IDLE_TIMEOUT_MS") };

        assert!(
            res.is_ok(),
            "handle_line_connection must return when a line connection goes idle \
             (T-2528 idle-timeout reclaims the governor slot); it hung — the idle \
             timeout wrap is missing/ineffective"
        );
    }

    /// T-3474: a stream that holds written bytes until it is flushed — the way
    /// tokio-rustls holds records that did not fit the socket send buffer.
    struct FlushGated<S> {
        inner: S,
        pending: Vec<u8>,
    }

    impl<S: AsyncRead + Unpin> AsyncRead for FlushGated<S> {
        fn poll_read(
            mut self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buf: &mut ReadBuf<'_>,
        ) -> Poll<std::io::Result<()>> {
            Pin::new(&mut self.inner).poll_read(cx, buf)
        }
    }

    impl<S: AsyncWrite + Unpin> AsyncWrite for FlushGated<S> {
        fn poll_write(
            mut self: Pin<&mut Self>,
            _cx: &mut Context<'_>,
            buf: &[u8],
        ) -> Poll<std::io::Result<usize>> {
            self.pending.extend_from_slice(buf);
            Poll::Ready(Ok(buf.len()))
        }

        fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
            while !self.pending.is_empty() {
                let this = &mut *self;
                match Pin::new(&mut this.inner).poll_write(cx, &this.pending) {
                    Poll::Ready(Ok(n)) => {
                        this.pending.drain(..n);
                    }
                    Poll::Ready(Err(e)) => return Poll::Ready(Err(e)),
                    Poll::Pending => return Poll::Pending,
                }
            }
            Pin::new(&mut self.inner).poll_flush(cx)
        }

        fn poll_shutdown(
            mut self: Pin<&mut Self>,
            cx: &mut Context<'_>,
        ) -> Poll<std::io::Result<()>> {
            Pin::new(&mut self.inner).poll_shutdown(cx)
        }
    }

    // ── T-3474: a response must reach the peer without waiting for a later write.
    // Removing the flush after write_all leaves the bytes in FlushGated (as in
    // rustls) and the read below times out.
    #[tokio::test]
    async fn line_transport_flushes_each_response() {
        let (client, server) = tokio::io::duplex(64 * 1024);
        let gated = FlushGated { inner: server, pending: Vec::new() };
        let handler = tokio::spawn(handle_line_connection(gated, None, None, None, None));

        let (cr, mut cw) = tokio::io::split(client);
        cw.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"hub.version\"}\n")
            .await
            .unwrap();
        let mut lines = BufReader::new(cr).lines();
        let got = tokio::time::timeout(std::time::Duration::from_secs(3), lines.next_line()).await;
        handler.abort();

        let line = got
            .expect("no response within 3 s: the line transport did not flush it")
            .unwrap()
            .expect("connection closed without a response");
        assert!(line.contains("\"id\":1"), "unexpected response: {line}");
    }

    #[tokio::test]
    async fn read_capped_line_reads_normal_lines() {
        // Happy-path regression guard: multi-line + EOF still work under the cap.
        let data = b"hello\r\nworld\n";
        let mut reader = BufReader::new(&data[..]);
        let mut buf = Vec::new();
        // CRLF line: the raw read stops at LF, leaving the CR for the caller to strip.
        assert!(matches!(
            read_capped_line(&mut reader, &mut buf, 1024).await,
            LineRead::Line
        ));
        assert_eq!(buf, b"hello\r");
        assert!(matches!(
            read_capped_line(&mut reader, &mut buf, 1024).await,
            LineRead::Line
        ));
        assert_eq!(buf, b"world");
        assert!(matches!(
            read_capped_line(&mut reader, &mut buf, 1024).await,
            LineRead::Eof
        ));
    }

    // ── T-2460: ConnSlotGuard releases the governor slot + gauge on EVERY exit ──
    // A panic inside a spawned handle_connection task must NOT leak the reserved
    // capacity slot (which would drift the hub toward false HUB_AT_CAPACITY and
    // stall the drain loop). These lock the RAII contract on both exit paths.

    #[test]
    fn conn_slot_guard_releases_on_normal_completion() {
        let gov = crate::governor::ConnGovernor::new(4);
        let counter = Arc::new(AtomicU32::new(0));
        gov.try_acquire().expect("slot available"); // mirror accept-loop reservation
        {
            let _slot = ConnSlotGuard::new(&gov, counter.clone());
            assert_eq!(counter.load(Ordering::Relaxed), 1, "new() increments the gauge");
            assert_eq!(gov.current(), 1, "one slot reserved while guard is live");
        } // guard drops here
        assert_eq!(counter.load(Ordering::Relaxed), 0, "gauge released once on normal drop");
        assert_eq!(gov.current(), 0, "governor slot released once on normal drop (no underflow)");
    }

    #[tokio::test]
    async fn conn_slot_guard_releases_on_panic() {
        // Leak a dedicated governor so the guard can be 'static and moved into a
        // spawned task (the real production path). Test-only; process exits after.
        let gov: &'static crate::governor::ConnGovernor =
            Box::leak(Box::new(crate::governor::ConnGovernor::new(4)));
        let counter = Arc::new(AtomicU32::new(0));
        gov.try_acquire().expect("slot available"); // mirror accept-loop reservation
        let slot = ConnSlotGuard::new(gov, counter.clone());
        assert_eq!(counter.load(Ordering::Relaxed), 1);
        assert_eq!(gov.current(), 1);

        let handle = tokio::spawn(async move {
            let _slot = slot; // exactly as the accept loop moves it in
            panic!("simulated handle_connection panic");
        });
        let joined = handle.await;
        assert!(joined.is_err(), "the spawned task must have panicked");
        // The whole point: release ran on unwind, not only after a clean .await.
        assert_eq!(counter.load(Ordering::Relaxed), 0, "gauge released on panic unwind (no leak)");
        assert_eq!(gov.current(), 0, "governor slot released on panic unwind (no leak)");
    }

    // ── T-2448 (T-2447 F1): fail-closed Unix peer-cred policy ──────────────
    // These assert the fail-CLOSED decision without needing SO_PEERCRED to
    // actually fail, by feeding decide_unix_peer synthetic Ok/Err results.

    #[test]
    fn decide_unix_peer_same_uid_accepts_with_pid() {
        let creds: Result<PeerCredentials, ()> = Ok(PeerCredentials {
            uid: 1000,
            gid: 1000,
            pid: Some(4242),
        });
        assert_eq!(
            decide_unix_peer(creds, 1000),
            UnixPeerDecision::Accept {
                peer_pid: Some(4242)
            }
        );
    }

    #[test]
    fn decide_unix_peer_different_uid_rejects() {
        let creds: Result<PeerCredentials, ()> = Ok(PeerCredentials {
            uid: 1001,
            gid: 1001,
            pid: Some(9),
        });
        assert_eq!(
            decide_unix_peer(creds, 1000),
            UnixPeerDecision::Reject {
                uid_mismatch: Some(1001)
            }
        );
    }

    #[test]
    fn decide_unix_peer_cred_error_rejects_fail_closed() {
        // The load-bearing case: cred-extraction failure must NOT fall through
        // to Execute — it rejects, with uid_mismatch=None (no peer uid known).
        let creds: Result<PeerCredentials, ()> = Err(());
        assert_eq!(
            decide_unix_peer(creds, 1000),
            UnixPeerDecision::Reject { uid_mismatch: None }
        );
    }

    /// T-2267 regression guard. The full known `channel.*` surface (plus
    /// `agent.find_idle` and `event.emit_to`) must resolve to an EXPLICIT
    /// scope in `hub_method_scope` — never the deny-by-default `Execute`
    /// catch-all. A newly-added channel method that falls through to Execute
    /// fails this test, closing the silent-drift gap that forced read-only
    /// cross-hub callers to mint execute-scope tokens just to list a topic
    /// (the root cause of recurring cross-hub comms failures).
    #[test]
    fn channel_surface_has_explicit_scopes() {
        use control::method as m;
        use PermissionScope::{Control, Execute, Interact, Observe};

        let expected: &[(&str, PermissionScope)] = &[
            // Observe — pure reads, no side effects
            (m::CHANNEL_LIST, Observe),
            (m::CHANNEL_SUBSCRIBE, Observe),
            (m::CHANNEL_FIRST_AT, Observe),
            (m::CHANNEL_RECEIPTS, Observe),
            (m::CHANNEL_CLAIMS, Observe),
            (m::CHANNEL_CLAIMS_SUMMARY, Observe),
            (m::CHANNEL_CV_KEYS, Observe),
            (m::AGENT_FIND_IDLE, Observe),
            // Interact — append / own-lease mutation / addressed delivery
            (m::CHANNEL_POST, Interact),
            (m::CHANNEL_CLAIM, Interact),
            (m::CHANNEL_RENEW, Interact),
            (m::CHANNEL_RELEASE, Interact),
            (m::EVENT_EMIT_TO, Interact),
            // Control — lifecycle / policy / operator override / destructive
            (m::CHANNEL_CREATE, Control),
            (m::CHANNEL_SET_RETENTION, Control),
            (m::CHANNEL_TRANSFER_CLAIM, Control),
            (m::CHANNEL_FORCE_RELEASE, Control),
            (m::CHANNEL_TRIM, Control),
            (m::CHANNEL_SWEEP, Control),
            // Execute — irreversible whole-topic destruction (T-2421)
            (m::CHANNEL_DELETE, Execute),
        ];

        for (method, want) in expected {
            let got = hub_method_scope(method);
            assert_eq!(
                got, *want,
                "scope for '{}' should be {:?}, got {:?}",
                method, want, got
            );
            // Execute is normally evidence the deny-by-default catch-all
            // leaked back in — EXCEPT for methods that are deliberately
            // Execute-scoped (T-2421: channel.delete, irreversible
            // whole-topic destruction, one notch above trim/sweep).
            if *want != PermissionScope::Execute {
                assert_ne!(
                    got,
                    PermissionScope::Execute,
                    "'{}' resolved to Execute (deny-by-default catch-all leaked back in) — \
                     add an explicit scope arm in hub_method_scope",
                    method
                );
            }
        }
    }

    /// T-3853: the read-only dispatch verbs need Observe only. dispatch.stats
    /// shipped (T-3849) without an arm and fell through to Execute, so a peer
    /// reading withdrawal counts was refused -32010 at observe scope.
    #[test]
    fn dispatch_reads_are_observe() {
        use control::method as m;
        for method in [m::DISPATCH_GET, m::DISPATCH_STATS] {
            assert_eq!(
                hub_method_scope(method),
                PermissionScope::Observe,
                "'{}' is read-only and must need Observe only",
                method
            );
        }
    }

    fn test_dir() -> PathBuf {
        let n = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = PathBuf::from(format!("/tmp/tl-hubsrv-{}-{}", std::process::id(), n));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn hub_sock(dir: &Path) -> PathBuf {
        dir.join("hub.sock")
    }

    /// Start a session in the given directory, return its handle and registration.
    async fn start_session(
        sessions_dir: &Path,
        name: &str,
    ) -> (
        tokio::task::JoinHandle<()>,
        termlink_session::Registration,
    ) {
        let config = SessionConfig {
            display_name: Some(name.into()),
            ..Default::default()
        };
        let session = Session::register_in(config, sessions_dir).await.unwrap();
        let (registration, listener, _) = session.into_parts();
        let reg = registration.clone();
        let ctx = SessionContext::new(registration);
        let shared = Arc::new(RwLock::new(ctx));

        let handle = tokio::spawn(async move {
            session_server::run_accept_loop(listener, shared).await;
        });

        // Give it a moment to start
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;

        (handle, reg)
    }

    /// Start the hub server on the given socket with a shutdown handle (Unix only, no auth).
    fn start_hub_with_shutdown(socket: PathBuf) -> (tokio::task::JoinHandle<()>, watch::Sender<bool>) {
        let (tx, rx) = watch::channel(false);
        let handle = tokio::spawn(async move {
            let _ = std::fs::remove_file(&socket);
            let listener = UnixListener::bind(&socket).unwrap();
            run_accept_loop(listener, None, None, None, rx).await;
        });
        (handle, tx)
    }

    /// Start the hub server on the given socket, return its handle.
    fn start_hub(socket: PathBuf) -> tokio::task::JoinHandle<()> {
        let (handle, _tx) = start_hub_with_shutdown(socket);
        handle
    }

    /// T-2499: a NotFound read is the only case that means "generate a fresh
    /// secret". Any other read error must NOT be collapsed to "missing" — that
    /// would silently rotate the hub secret + re-auth the whole fleet (PL-021).
    #[test]
    fn classify_secret_read_notfound_means_generate() {
        let read = Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no file"));
        assert!(matches!(classify_secret_read(read), Ok(None)));
    }

    #[test]
    fn classify_secret_read_other_error_refuses() {
        // EACCES / EIO / ESTALE / EINTR on an EXISTING secret → propagate, never
        // treat as missing (the bug T-2499 fixes).
        let read = Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "eacces",
        ));
        let out = classify_secret_read(read);
        assert!(out.is_err(), "a non-NotFound read error must propagate, not regenerate");
        assert_eq!(out.unwrap_err().kind(), std::io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn classify_secret_read_valid_hex_reuses() {
        let hex = "ab".repeat(32); // 64 hex chars
        assert!(matches!(
            classify_secret_read(Ok(format!("{hex}\n"))),
            Ok(Some(s)) if s == hex
        ));
    }

    #[test]
    fn classify_secret_read_invalid_content_regenerates() {
        // Present but not a valid secret → Ok(None) → regenerate (unchanged).
        assert!(matches!(classify_secret_read(Ok("not-hex".into())), Ok(None)));
        assert!(matches!(classify_secret_read(Ok("xyz".repeat(40))), Ok(None)));
    }

    /// T-933: two calls to generate_and_write_hub_secret() against the same
    /// runtime dir must return the same secret (persist-if-present).
    #[tokio::test]
    async fn hub_secret_persists_across_calls() {
        let _lock = ENV_LOCK.lock().await;
        let dir = test_dir();
        unsafe { std::env::set_var("TERMLINK_RUNTIME_DIR", &dir) };

        let first = generate_and_write_hub_secret().expect("first generate");
        assert_eq!(first.len(), 64, "secret should be 64 hex chars");
        assert!(first.chars().all(|c| c.is_ascii_hexdigit()));

        let second = generate_and_write_hub_secret().expect("second generate");
        assert_eq!(
            first, second,
            "second call must reuse the on-disk secret, not regenerate"
        );

        // Corrupt the file and verify we regenerate on invalid contents.
        std::fs::write(dir.join("hub.secret"), "not-hex").unwrap();
        let third = generate_and_write_hub_secret().expect("regen after corrupt");
        assert_ne!(third, "not-hex");
        assert_eq!(third.len(), 64);
        assert!(third.chars().all(|c| c.is_ascii_hexdigit()));

        unsafe { std::env::remove_var("TERMLINK_RUNTIME_DIR") };
    }

    /// T-2502: the secret must be written atomically (temp + rename), not
    /// truncate-in-place. After generation no leftover `hub.secret.tmp` may
    /// remain, the final file must be 0600, and the secret must round-trip
    /// (a second call reuses it). A regression to `fs::write` would truncate
    /// the live file on a mid-write crash → silent fleet re-auth (PL-021).
    #[tokio::test]
    async fn hub_secret_written_atomically() {
        let _lock = ENV_LOCK.lock().await;
        let dir = test_dir();
        unsafe { std::env::set_var("TERMLINK_RUNTIME_DIR", &dir) };

        let secret = generate_and_write_hub_secret().expect("generate");
        assert_eq!(secret.len(), 64);

        let secret_path = dir.join("hub.secret");
        let tmp_path = secret_path.with_extension("tmp");
        assert!(
            !tmp_path.exists(),
            "atomic write must leave no leftover temp at {}",
            tmp_path.display()
        );
        assert!(secret_path.exists(), "hub.secret must exist after generation");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&secret_path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "hub.secret must be 0600");
        }

        // Round-trips: the on-disk secret is reused, not regenerated.
        let again = generate_and_write_hub_secret().expect("reuse");
        assert_eq!(secret, again, "second call must reuse the atomically-written secret");

        unsafe { std::env::remove_var("TERMLINK_RUNTIME_DIR") };
    }

    /// Tests discover + forward in a single test to avoid env var races.
    /// Both require TERMLINK_RUNTIME_DIR to point to the test directory.
    #[tokio::test]
    async fn hub_discover_and_forward() {
        let _lock = ENV_LOCK.lock().await;
        // Clear remote store to avoid leakage from other tests
        if let Some(s) = crate::router::remote_store() { s.clear(); }

        let dir = test_dir();
        let sessions_dir = dir.join("sessions");
        std::fs::create_dir_all(&sessions_dir).unwrap();

        // Override sessions dir so router::route → manager finds sessions
        unsafe { std::env::set_var("TERMLINK_RUNTIME_DIR", &dir) };

        let (h1, _) = start_session(&sessions_dir, "hub-test-a").await;
        let (h2, reg_b) = start_session(&sessions_dir, "hub-test-b").await;

        let hub_socket = hub_sock(&dir);
        let hub_handle = start_hub(hub_socket.clone());
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;

        let stream = tokio::net::UnixStream::connect(&hub_socket).await.unwrap();
        let (reader, mut writer) = stream.into_split();
        let mut lines = BufReader::new(reader).lines();

        // 1. Discover — should list both sessions
        let req = json!({
            "jsonrpc": "2.0",
            "method": "session.discover",
            "id": "d-1",
            "params": {}
        });
        writer
            .write_all(format!("{}\n", req).as_bytes())
            .await
            .unwrap();

        let resp_line = lines.next_line().await.unwrap().unwrap();
        let resp: serde_json::Value = serde_json::from_str(&resp_line).unwrap();

        assert_eq!(resp["jsonrpc"], "2.0");
        assert_eq!(resp["id"], "d-1");
        let sessions = resp["result"]["sessions"].as_array().unwrap();
        assert_eq!(sessions.len(), 2);

        let names: Vec<&str> = sessions
            .iter()
            .filter_map(|s| s["display_name"].as_str())
            .collect();
        assert!(names.contains(&"hub-test-a"));
        assert!(names.contains(&"hub-test-b"));

        // 2. Forward — ping session-b via the hub
        let req = json!({
            "jsonrpc": "2.0",
            "method": "termlink.ping",
            "id": "fwd-1",
            "params": { "target": reg_b.id.as_str() }
        });
        writer
            .write_all(format!("{}\n", req).as_bytes())
            .await
            .unwrap();

        let resp_line = lines.next_line().await.unwrap().unwrap();
        let resp: serde_json::Value = serde_json::from_str(&resp_line).unwrap();

        assert_eq!(resp["id"], "fwd-1");
        assert_eq!(resp["result"]["display_name"], "hub-test-b");
        assert_eq!(resp["result"]["state"], "ready");

        hub_handle.abort();
        h1.abort();
        h2.abort();
    }

    #[tokio::test]
    async fn hub_malformed_json_returns_parse_error() {
        let dir = test_dir();
        let hub_socket = hub_sock(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let hub_handle = start_hub(hub_socket.clone());
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;

        let stream = tokio::net::UnixStream::connect(&hub_socket).await.unwrap();
        let (reader, mut writer) = stream.into_split();
        let mut lines = BufReader::new(reader).lines();

        writer.write_all(b"not valid json\n").await.unwrap();

        let resp_line = lines.next_line().await.unwrap().unwrap();
        let resp: serde_json::Value = serde_json::from_str(&resp_line).unwrap();

        assert_eq!(resp["error"]["code"], -32700); // Parse error

        hub_handle.abort();
    }

    #[tokio::test]
    async fn hub_missing_target_returns_error() {
        let dir = test_dir();
        let hub_socket = hub_sock(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let hub_handle = start_hub(hub_socket.clone());
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;

        let stream = tokio::net::UnixStream::connect(&hub_socket).await.unwrap();
        let (reader, mut writer) = stream.into_split();
        let mut lines = BufReader::new(reader).lines();

        let req = json!({
            "jsonrpc": "2.0",
            "method": "query.status",
            "id": "no-target",
            "params": {}
        });
        writer
            .write_all(format!("{}\n", req).as_bytes())
            .await
            .unwrap();

        let resp_line = lines.next_line().await.unwrap().unwrap();
        let resp: serde_json::Value = serde_json::from_str(&resp_line).unwrap();

        assert_eq!(resp["id"], "no-target");
        assert!(resp["error"]["code"].as_i64().unwrap() < 0);
        assert!(resp["error"]["message"]
            .as_str()
            .unwrap()
            .contains("Missing"));

        hub_handle.abort();
    }

    #[tokio::test]
    async fn graceful_shutdown_stops_accept_loop() {
        let dir = test_dir();
        let hub_socket = hub_sock(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let (hub_handle, shutdown_tx) = start_hub_with_shutdown(hub_socket.clone());
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;

        // Verify hub is accepting connections
        let stream = tokio::net::UnixStream::connect(&hub_socket).await.unwrap();
        drop(stream);

        // Signal shutdown
        shutdown_tx.send(true).unwrap();

        // Hub should stop within a reasonable time
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            hub_handle,
        ).await;

        assert!(result.is_ok(), "Hub did not shut down within 3 seconds");
    }

    #[tokio::test]
    async fn graceful_shutdown_drains_active_connection() {
        let dir = test_dir();
        let hub_socket = hub_sock(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let (hub_handle, shutdown_tx) = start_hub_with_shutdown(hub_socket.clone());
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;

        // Connect a client that stays open
        let stream = tokio::net::UnixStream::connect(&hub_socket).await.unwrap();
        let (_reader, _writer) = stream.into_split();

        // Signal shutdown while connection is active
        shutdown_tx.send(true).unwrap();

        // Hub should still shut down (drain timeout or client disconnect)
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(7),
            hub_handle,
        ).await;

        assert!(result.is_ok(), "Hub did not shut down during drain");
    }

    #[tokio::test]
    async fn hub_dual_listen_unix_and_tcp() {
        let dir = test_dir();
        let hub_socket = hub_sock(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // Generate a secret for this test
        let secret = auth::generate_secret();
        let secret_hex: String = secret.iter().map(|b| format!("{b:02x}")).collect();

        // Start hub with both Unix and TCP listeners
        let (tx, rx) = watch::channel(false);
        let socket_clone = hub_socket.clone();
        let secret_clone = secret_hex.clone();
        let hub_handle = tokio::spawn(async move {
            let _ = std::fs::remove_file(&socket_clone);
            let unix_listener = UnixListener::bind(&socket_clone).unwrap();
            // Bind TCP on ephemeral port
            let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let tcp_port = tcp_listener.local_addr().unwrap().port();
            // Write port to file so test can read it
            std::fs::write(socket_clone.with_extension("tcp_port"), tcp_port.to_string()).unwrap();
            run_accept_loop(unix_listener, Some(tcp_listener), None, Some(secret_clone), rx).await;
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        let tcp_port: u16 = std::fs::read_to_string(hub_socket.with_extension("tcp_port"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();

        // 1. Connect via Unix and send a request (should work — full access)
        let unix_stream = tokio::net::UnixStream::connect(&hub_socket).await.unwrap();
        let (reader, mut writer) = unix_stream.into_split();
        let mut lines = BufReader::new(reader).lines();

        let req = json!({
            "jsonrpc": "2.0",
            "method": "session.discover",
            "id": "unix-1",
            "params": {}
        });
        writer.write_all(format!("{}\n", req).as_bytes()).await.unwrap();
        let resp_line = lines.next_line().await.unwrap().unwrap();
        let resp: serde_json::Value = serde_json::from_str(&resp_line).unwrap();
        assert_eq!(resp["id"], "unix-1");
        assert!(resp["result"].is_object(), "Unix connection should get valid response");

        // 2. Connect via TCP — unauthenticated requests should be rejected
        let tcp_stream = tokio::net::TcpStream::connect(format!("127.0.0.1:{}", tcp_port))
            .await
            .unwrap();
        let (reader, mut writer) = tcp_stream.into_split();
        let mut lines = BufReader::new(reader).lines();

        let req = json!({
            "jsonrpc": "2.0",
            "method": "session.discover",
            "id": "tcp-noauth",
            "params": {}
        });
        writer.write_all(format!("{}\n", req).as_bytes()).await.unwrap();
        let resp_line = lines.next_line().await.unwrap().unwrap();
        let resp: serde_json::Value = serde_json::from_str(&resp_line).unwrap();
        assert_eq!(resp["id"], "tcp-noauth");
        assert_eq!(
            resp["error"]["code"], -32009,
            "TCP without auth should get AUTH_REQUIRED"
        );

        // 3. Authenticate via hub.auth with a valid token
        let token = auth::create_token(&secret, PermissionScope::Execute, "", 3600);
        let req = json!({
            "jsonrpc": "2.0",
            "method": "hub.auth",
            "id": "auth-1",
            "params": { "token": token.raw }
        });
        writer.write_all(format!("{}\n", req).as_bytes()).await.unwrap();
        let resp_line = lines.next_line().await.unwrap().unwrap();
        let resp: serde_json::Value = serde_json::from_str(&resp_line).unwrap();
        assert_eq!(resp["result"]["authenticated"], true);
        assert_eq!(resp["result"]["scope"], "execute");

        // 4. After auth, discover should work
        let req = json!({
            "jsonrpc": "2.0",
            "method": "session.discover",
            "id": "tcp-authed",
            "params": {}
        });
        writer.write_all(format!("{}\n", req).as_bytes()).await.unwrap();
        let resp_line = lines.next_line().await.unwrap().unwrap();
        let resp: serde_json::Value = serde_json::from_str(&resp_line).unwrap();
        assert_eq!(resp["id"], "tcp-authed");
        assert!(resp["result"].is_object(), "Authenticated TCP should get valid response");

        // Cleanup
        tx.send(true).unwrap();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(3), hub_handle).await;
    }

    /// T-2305: round-trip one JSON-RPC request over a client WebSocket stream and
    /// return the parsed response (skips any non-text control frames).
    async fn ws_roundtrip<S>(
        ws: &mut tokio_tungstenite::WebSocketStream<S>,
        req: serde_json::Value,
    ) -> serde_json::Value
    where
        S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
    {
        use futures_util::{SinkExt, StreamExt};
        use tokio_tungstenite::tungstenite::Message;
        ws.send(Message::Text(req.to_string())).await.unwrap();
        loop {
            match ws.next().await.unwrap().unwrap() {
                Message::Text(t) => return serde_json::from_str(t.as_str()).unwrap(),
                _ => continue,
            }
        }
    }

    /// T-2305 (arc-004 push-transport S1): a client that opens a WebSocket to the
    /// hub completes the RFC6455 upgrade, and JSON-RPC over WS reuses the exact
    /// same HMAC auth path as the line transport — unauthenticated calls are
    /// rejected, an invalid token does not authenticate, a valid token upgrades
    /// the connection scope, and the upgraded connection stays open for the next
    /// authed call.
    #[tokio::test]
    async fn ws_upgrade_auth_and_reuse() {
        let dir = test_dir();
        let hub_socket = hub_sock(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let secret = auth::generate_secret();
        let secret_hex: String = secret.iter().map(|b| format!("{b:02x}")).collect();

        let (tx, rx) = watch::channel(false);
        let socket_clone = hub_socket.clone();
        let secret_clone = secret_hex.clone();
        let hub_handle = tokio::spawn(async move {
            let _ = std::fs::remove_file(&socket_clone);
            let unix_listener = UnixListener::bind(&socket_clone).unwrap();
            let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let tcp_port = tcp_listener.local_addr().unwrap().port();
            std::fs::write(socket_clone.with_extension("tcp_port"), tcp_port.to_string()).unwrap();
            run_accept_loop(unix_listener, Some(tcp_listener), None, Some(secret_clone), rx).await;
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        let tcp_port: u16 = std::fs::read_to_string(hub_socket.with_extension("tcp_port"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();

        // AC2: the WS upgrade handshake completes on the hub's normal accept path.
        let tcp = tokio::net::TcpStream::connect(format!("127.0.0.1:{}", tcp_port))
            .await
            .unwrap();
        let (mut ws, _http_resp) =
            tokio_tungstenite::client_async(format!("ws://127.0.0.1:{}/", tcp_port), tcp)
                .await
                .expect("WebSocket upgrade handshake should succeed");

        // AC4: an unauthenticated call over WS is rejected (auth reuse, not a
        // new scheme) — same AUTH_REQUIRED (-32009) as the line path.
        let resp = ws_roundtrip(
            &mut ws,
            json!({"jsonrpc":"2.0","method":"session.discover","id":"ws-noauth","params":{}}),
        )
        .await;
        assert_eq!(
            resp["error"]["code"], -32009,
            "WS without auth should get AUTH_REQUIRED"
        );

        // An invalid token must NOT authenticate, and must not drop the socket.
        let resp = ws_roundtrip(
            &mut ws,
            json!({"jsonrpc":"2.0","method":"hub.auth","id":"ws-bad","params":{"token":"not-a-valid-token"}}),
        )
        .await;
        assert_ne!(
            resp["result"]["authenticated"],
            serde_json::Value::Bool(true),
            "invalid token must not authenticate over WS"
        );

        // AC4a: a valid token authenticates over the SAME still-open WS connection.
        let token = auth::create_token(&secret, PermissionScope::Execute, "", 3600);
        let resp = ws_roundtrip(
            &mut ws,
            json!({"jsonrpc":"2.0","method":"hub.auth","id":"ws-auth","params":{"token":token.raw}}),
        )
        .await;
        assert_eq!(resp["result"]["authenticated"], true);
        assert_eq!(resp["result"]["scope"], "execute");

        // Connection held open: an authed call on the same WS returns a result.
        let resp = ws_roundtrip(
            &mut ws,
            json!({"jsonrpc":"2.0","method":"session.discover","id":"ws-authed","params":{}}),
        )
        .await;
        assert_eq!(resp["id"], "ws-authed");
        assert!(
            resp["result"].is_object(),
            "authenticated WS call should get a result"
        );

        tx.send(true).unwrap();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(3), hub_handle).await;
    }

    /// T-2442: a connection that completes the TCP accept but sends no first byte
    /// must be actively closed by the hub within the handshake timeout — otherwise
    /// it pins a `ConnGovernor` slot forever (unauthenticated conn-cap DoS). Proven
    /// by observing EOF (`read` → 0 bytes) on the client side.
    #[tokio::test]
    async fn conn_handshake_timeout_closes_silent_connection() {
        use tokio::io::AsyncReadExt;
        let _lock = ENV_LOCK.lock().await;
        let prev = std::env::var("TERMLINK_CONN_HANDSHAKE_TIMEOUT_MS").ok();
        unsafe { std::env::set_var("TERMLINK_CONN_HANDSHAKE_TIMEOUT_MS", "400") };

        let dir = test_dir();
        let hub_socket = hub_sock(&dir);
        let (tx, rx) = watch::channel(false);
        let socket_clone = hub_socket.clone();
        let hub_handle = tokio::spawn(async move {
            let _ = std::fs::remove_file(&socket_clone);
            let unix_listener = UnixListener::bind(&socket_clone).unwrap();
            let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let tcp_port = tcp_listener.local_addr().unwrap().port();
            std::fs::write(socket_clone.with_extension("tcp_port"), tcp_port.to_string()).unwrap();
            run_accept_loop(unix_listener, Some(tcp_listener), None, None, rx).await;
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let tcp_port: u16 = std::fs::read_to_string(hub_socket.with_extension("tcp_port"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();

        // Connect (no TLS configured in tests) and send nothing.
        let mut tcp = tokio::net::TcpStream::connect(format!("127.0.0.1:{}", tcp_port))
            .await
            .unwrap();

        // The hub must close us within the handshake timeout (400ms) + slack.
        let mut buf = [0u8; 1];
        let read = tokio::time::timeout(std::time::Duration::from_secs(2), tcp.read(&mut buf)).await;
        match read {
            Ok(Ok(0)) => { /* EOF — hub closed the silent connection. Slot released. */ }
            Ok(Ok(n)) => panic!("expected EOF from idle-timeout close, got {n} byte(s)"),
            Ok(Err(_)) => { /* reset by peer — also an acceptable close signal */ }
            Err(_) => panic!("hub did NOT close a silent connection within 2s — slot would leak"),
        }

        tx.send(true).unwrap();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(3), hub_handle).await;
        match prev {
            Some(v) => unsafe { std::env::set_var("TERMLINK_CONN_HANDSHAKE_TIMEOUT_MS", v) },
            None => unsafe { std::env::remove_var("TERMLINK_CONN_HANDSHAKE_TIMEOUT_MS") },
        }
    }

    /// T-2515: the pre-handshake twin of the test above. With TLS configured, a
    /// peer that completes the TCP handshake but never sends a TLS ClientHello
    /// stalls `tls.accept()` — which (before T-2515) had NO deadline, so the
    /// spawned task and its `ConnGovernor` slot were pinned forever (slot-leak
    /// DoS). The hub must now bound `tls.accept()` with `conn_handshake_timeout()`
    /// and drop the connection, reclaiming the slot. Proven by observing EOF/reset
    /// on the client side within the timeout. (Temp-reverting the timeout wrap on
    /// `tls.accept()` makes this test hang to its 2s read-timeout and FAIL.)
    #[tokio::test]
    async fn tls_handshake_timeout_reclaims_slot() {
        use tokio::io::AsyncReadExt;
        let _lock = ENV_LOCK.lock().await;
        let dir = test_dir();
        let prev_to = std::env::var("TERMLINK_CONN_HANDSHAKE_TIMEOUT_MS").ok();
        let prev_rt = std::env::var("TERMLINK_RUNTIME_DIR").ok();
        unsafe {
            std::env::set_var("TERMLINK_CONN_HANDSHAKE_TIMEOUT_MS", "400");
            // Point the cert generator at our temp dir so it mints a fresh
            // self-signed cert here rather than touching a real runtime_dir.
            std::env::set_var("TERMLINK_RUNTIME_DIR", &dir);
        }

        // Build a real server-side TLS acceptor (self-signed, generated into `dir`).
        let acceptor = crate::tls::load_or_generate_cert().expect("generate test TLS acceptor");

        let hub_socket = hub_sock(&dir);
        let (tx, rx) = watch::channel(false);
        let socket_clone = hub_socket.clone();
        let hub_handle = tokio::spawn(async move {
            let _ = std::fs::remove_file(&socket_clone);
            let unix_listener = UnixListener::bind(&socket_clone).unwrap();
            let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let tcp_port = tcp_listener.local_addr().unwrap().port();
            std::fs::write(socket_clone.with_extension("tcp_port"), tcp_port.to_string()).unwrap();
            run_accept_loop(unix_listener, Some(tcp_listener), Some(acceptor), None, rx).await;
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let tcp_port: u16 = std::fs::read_to_string(hub_socket.with_extension("tcp_port"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();

        // Complete the TCP handshake, then send NOTHING — no TLS ClientHello.
        // `tls.accept()` on the server blocks reading the handshake; without the
        // T-2515 timeout it would await forever, pinning the governor slot.
        let mut tcp = tokio::net::TcpStream::connect(format!("127.0.0.1:{}", tcp_port))
            .await
            .unwrap();

        // The hub must close us within the handshake timeout (400ms) + slack.
        let mut buf = [0u8; 1];
        let read = tokio::time::timeout(std::time::Duration::from_secs(2), tcp.read(&mut buf)).await;
        match read {
            Ok(Ok(0)) => { /* EOF — hub closed the stalled TLS handshake. Slot released. */ }
            Ok(Ok(n)) => panic!("expected EOF from TLS-handshake timeout close, got {n} byte(s)"),
            Ok(Err(_)) => { /* reset by peer — also an acceptable close signal */ }
            Err(_) => {
                panic!("hub did NOT close a stalled-TLS-handshake connection within 2s — slot would leak")
            }
        }

        tx.send(true).unwrap();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(3), hub_handle).await;
        unsafe {
            match prev_to {
                Some(v) => std::env::set_var("TERMLINK_CONN_HANDSHAKE_TIMEOUT_MS", v),
                None => std::env::remove_var("TERMLINK_CONN_HANDSHAKE_TIMEOUT_MS"),
            }
            match prev_rt {
                Some(v) => std::env::set_var("TERMLINK_RUNTIME_DIR", v),
                None => std::env::remove_var("TERMLINK_RUNTIME_DIR"),
            }
        }
    }

    /// T-2516: the third handshake-await twin. A peer that passes T-2442's first-byte
    /// guard by sending the WS sniff byte `'G'`, then withholds the rest of the HTTP
    /// upgrade request, stalls `accept_async` — which (before T-2516) had NO deadline,
    /// so the spawned task and its `ConnGovernor` slot were pinned forever. The hub
    /// must now bound `accept_async` with `conn_handshake_timeout()` and drop the
    /// connection. Proven by observing EOF/reset on the client side within the timeout.
    /// (Temp-reverting the timeout wrap makes this test hang to its 2s read-timeout
    /// and FAIL.)
    #[tokio::test]
    async fn ws_handshake_timeout_reclaims_slot() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let _lock = ENV_LOCK.lock().await;
        let prev = std::env::var("TERMLINK_CONN_HANDSHAKE_TIMEOUT_MS").ok();
        unsafe { std::env::set_var("TERMLINK_CONN_HANDSHAKE_TIMEOUT_MS", "400") };

        let dir = test_dir();
        let hub_socket = hub_sock(&dir);
        let (tx, rx) = watch::channel(false);
        let socket_clone = hub_socket.clone();
        // No TLS (None acceptor) → raw-TCP branch → handle_connection → first-byte
        // read → is_ws (sees 'G') → handle_ws_connection → accept_async.
        let hub_handle = tokio::spawn(async move {
            let _ = std::fs::remove_file(&socket_clone);
            let unix_listener = UnixListener::bind(&socket_clone).unwrap();
            let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let tcp_port = tcp_listener.local_addr().unwrap().port();
            std::fs::write(socket_clone.with_extension("tcp_port"), tcp_port.to_string()).unwrap();
            run_accept_loop(unix_listener, Some(tcp_listener), None, None, rx).await;
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let tcp_port: u16 = std::fs::read_to_string(hub_socket.with_extension("tcp_port"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();

        // Send exactly the WS sniff byte 'G', then withhold the rest of the upgrade
        // request. `accept_async` keeps awaiting the header terminator (\r\n\r\n);
        // without the T-2516 timeout it would await forever, pinning the slot.
        let mut tcp = tokio::net::TcpStream::connect(format!("127.0.0.1:{}", tcp_port))
            .await
            .unwrap();
        tcp.write_all(b"G").await.unwrap();
        tcp.flush().await.unwrap();

        // The hub must close us within the handshake timeout (400ms) + slack.
        let mut buf = [0u8; 1];
        let read = tokio::time::timeout(std::time::Duration::from_secs(2), tcp.read(&mut buf)).await;
        match read {
            Ok(Ok(0)) => { /* EOF — hub closed the stalled WS handshake. Slot released. */ }
            Ok(Ok(n)) => panic!("expected EOF from WS-handshake timeout close, got {n} byte(s)"),
            Ok(Err(_)) => { /* reset by peer — also an acceptable close signal */ }
            Err(_) => {
                panic!("hub did NOT close a stalled-WS-handshake connection within 2s — slot would leak")
            }
        }

        tx.send(true).unwrap();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(3), hub_handle).await;
        match prev {
            Some(v) => unsafe { std::env::set_var("TERMLINK_CONN_HANDSHAKE_TIMEOUT_MS", v) },
            None => unsafe { std::env::remove_var("TERMLINK_CONN_HANDSHAKE_TIMEOUT_MS") },
        }
    }

    /// T-2442: a WS connection that upgrades but then goes silent (no requests, no
    /// pongs) must be closed by the hub within the idle timeout so its governor
    /// slot is reclaimed. Proven by the client's WS stream ending (None / Close).
    #[tokio::test]
    async fn ws_idle_timeout_closes_quiet_connection() {
        use futures_util::StreamExt;
        let _lock = ENV_LOCK.lock().await;
        let prev_ping = std::env::var("TERMLINK_WS_PING_INTERVAL_MS").ok();
        let prev_idle = std::env::var("TERMLINK_WS_IDLE_TIMEOUT_MS").ok();
        unsafe {
            std::env::set_var("TERMLINK_WS_PING_INTERVAL_MS", "150");
            std::env::set_var("TERMLINK_WS_IDLE_TIMEOUT_MS", "400");
            // Keep the handshake generous so it doesn't race the WS upgrade.
            std::env::set_var("TERMLINK_CONN_HANDSHAKE_TIMEOUT_MS", "30000");
        }

        let dir = test_dir();
        let hub_socket = hub_sock(&dir);
        let (tx, rx) = watch::channel(false);
        let socket_clone = hub_socket.clone();
        let hub_handle = tokio::spawn(async move {
            let _ = std::fs::remove_file(&socket_clone);
            let unix_listener = UnixListener::bind(&socket_clone).unwrap();
            let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let tcp_port = tcp_listener.local_addr().unwrap().port();
            std::fs::write(socket_clone.with_extension("tcp_port"), tcp_port.to_string()).unwrap();
            run_accept_loop(unix_listener, Some(tcp_listener), None, None, rx).await;
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let tcp_port: u16 = std::fs::read_to_string(hub_socket.with_extension("tcp_port"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();

        let tcp = tokio::net::TcpStream::connect(format!("127.0.0.1:{}", tcp_port))
            .await
            .unwrap();
        let (mut ws, _resp) =
            tokio_tungstenite::client_async(format!("ws://127.0.0.1:{}/", tcp_port), tcp)
                .await
                .expect("WebSocket upgrade should succeed");

        // Go completely silent through the idle window: crucially, do NOT poll
        // `ws.next()` yet — polling would let tokio-tungstenite auto-pong the
        // hub's keepalive ping, which (correctly) keeps a live client connected.
        // A dead/half-open peer never reads, so the hub sees no inbound frame and
        // its idle clock (400ms) fires. Sleep past that, then observe the close.
        tokio::time::sleep(std::time::Duration::from_millis(750)).await;
        let closed = tokio::time::timeout(std::time::Duration::from_secs(2), async {
            loop {
                match ws.next().await {
                    None => break true,                        // stream ended — hub closed us
                    Some(Ok(tokio_tungstenite::tungstenite::Message::Close(_))) => break true,
                    Some(Err(_)) => break true,                // connection reset — also a close
                    Some(Ok(_)) => continue,                   // buffered ping/other — drain to the close
                }
            }
        })
        .await;
        assert!(
            matches!(closed, Ok(true)),
            "hub did NOT close an idle WS connection after the idle timeout — governor slot would leak"
        );

        tx.send(true).unwrap();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(3), hub_handle).await;
        unsafe {
            match prev_ping {
                Some(v) => std::env::set_var("TERMLINK_WS_PING_INTERVAL_MS", v),
                None => std::env::remove_var("TERMLINK_WS_PING_INTERVAL_MS"),
            }
            match prev_idle {
                Some(v) => std::env::set_var("TERMLINK_WS_IDLE_TIMEOUT_MS", v),
                None => std::env::remove_var("TERMLINK_WS_IDLE_TIMEOUT_MS"),
            }
            std::env::remove_var("TERMLINK_CONN_HANDSHAKE_TIMEOUT_MS");
        }
    }

    /// T-2306 (arc-004 push-transport S2): once a WS connection authenticates, the
    /// hub PUSHES aggregator broadcast events to it as `hub.event` notification
    /// frames with no client poll; an unauthenticated connection receives none.
    #[tokio::test]
    async fn ws_push_broadcast_gated_on_auth() {
        use futures_util::StreamExt;
        use tokio_tungstenite::tungstenite::Message;

        // Pushes require the aggregator; run_accept_loop alone does not init it.
        crate::router::init_aggregator();

        let dir = test_dir();
        let hub_socket = hub_sock(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let secret = auth::generate_secret();
        let secret_hex: String = secret.iter().map(|b| format!("{b:02x}")).collect();

        let (tx, rx) = watch::channel(false);
        let socket_clone = hub_socket.clone();
        let secret_clone = secret_hex.clone();
        let hub_handle = tokio::spawn(async move {
            let _ = std::fs::remove_file(&socket_clone);
            let unix_listener = UnixListener::bind(&socket_clone).unwrap();
            let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let tcp_port = tcp_listener.local_addr().unwrap().port();
            std::fs::write(socket_clone.with_extension("tcp_port"), tcp_port.to_string()).unwrap();
            run_accept_loop(unix_listener, Some(tcp_listener), None, Some(secret_clone), rx).await;
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let tcp_port: u16 = std::fs::read_to_string(hub_socket.with_extension("tcp_port"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();

        // Unique topic marker so a parallel test's injected event can't be
        // mistaken for ours (the aggregator is a process-global singleton).
        let marker = format!("s2-push-{}", TEST_COUNTER.fetch_add(1, Ordering::SeqCst));

        // --- authed client is pushed the event ---
        let tcp = tokio::net::TcpStream::connect(format!("127.0.0.1:{}", tcp_port))
            .await
            .unwrap();
        let (mut ws, _) =
            tokio_tungstenite::client_async(format!("ws://127.0.0.1:{}/", tcp_port), tcp)
                .await
                .unwrap();
        let token = auth::create_token(&secret, PermissionScope::Execute, "", 3600);
        let resp = ws_roundtrip(
            &mut ws,
            json!({"jsonrpc":"2.0","method":"hub.auth","id":"a","params":{"token":token.raw}}),
        )
        .await;
        assert_eq!(resp["result"]["authenticated"], true);

        // T-2307: push is opt-in — subscribe to the marker topic first.
        let sub = ws_roundtrip(
            &mut ws,
            json!({"jsonrpc":"2.0","method":"hub.ws_subscribe","id":"sub","params":{"topics":[marker.clone()]}}),
        )
        .await;
        assert_eq!(sub["result"]["count"], 1);

        crate::router::aggregator()
            .unwrap()
            .inject(crate::aggregator::AggregatedEvent {
                session_id: "sess-x".into(),
                session_name: "test".into(),
                seq: 7,
                topic: marker.clone(),
                payload: json!({"hello":"push"}),
                timestamp: 123,
            });

        let mut got_push = false;
        for _ in 0..30 {
            let f = tokio::time::timeout(std::time::Duration::from_secs(2), ws.next())
                .await
                .expect("WS should yield a frame")
                .unwrap()
                .unwrap();
            if let Message::Text(t) = f {
                let v: serde_json::Value = serde_json::from_str(t.as_str()).unwrap();
                if v["method"] == "hub.event" && v["params"]["topic"] == marker {
                    assert_eq!(v["params"]["payload"]["hello"], "push");
                    assert_eq!(v["params"]["seq"], 7);
                    got_push = true;
                    break;
                }
            }
        }
        assert!(
            got_push,
            "authenticated WS client should receive the pushed hub.event"
        );

        // --- unauthenticated client is NOT pushed events ---
        let tcp2 = tokio::net::TcpStream::connect(format!("127.0.0.1:{}", tcp_port))
            .await
            .unwrap();
        let (mut ws2, _) =
            tokio_tungstenite::client_async(format!("ws://127.0.0.1:{}/", tcp_port), tcp2)
                .await
                .unwrap();
        let marker2 = format!("s2-noauth-{}", TEST_COUNTER.fetch_add(1, Ordering::SeqCst));
        crate::router::aggregator()
            .unwrap()
            .inject(crate::aggregator::AggregatedEvent {
                session_id: "sess-y".into(),
                session_name: "test".into(),
                seq: 1,
                topic: marker2.clone(),
                payload: json!({}),
                timestamp: 1,
            });
        let saw_push = tokio::time::timeout(std::time::Duration::from_millis(600), async {
            loop {
                match ws2.next().await {
                    Some(Ok(Message::Text(t))) => {
                        let v: serde_json::Value = serde_json::from_str(t.as_str()).unwrap();
                        if v["method"] == "hub.event" {
                            return true;
                        }
                    }
                    Some(Ok(_)) => continue,
                    _ => return false,
                }
            }
        })
        .await;
        assert!(
            saw_push.is_err() || saw_push == Ok(false),
            "unauthenticated WS client must NOT receive pushes"
        );

        tx.send(true).unwrap();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(3), hub_handle).await;
    }

    /// T-2307: pure filter semantics — exact match, `stem*` prefix, empty = none.
    #[test]
    fn ws_topic_matches_exact_and_prefix() {
        assert!(ws_topic_matches(&["dm:a".to_string()], "dm:a"));
        assert!(!ws_topic_matches(&["dm:a".to_string()], "dm:b"));
        assert!(ws_topic_matches(&["dm:*".to_string()], "dm:anything"));
        assert!(!ws_topic_matches(&["dm:*".to_string()], "other-topic"));
        assert!(
            !ws_topic_matches(&[], "dm:a"),
            "empty filter must match nothing (opt-in default)"
        );
    }

    /// T-2307 (arc-004 push-transport S3): a subscribed WS client is pushed ONLY
    /// events matching its topic filter; a non-matching event is dropped, and an
    /// authenticated-but-unsubscribed connection is pushed nothing.
    #[tokio::test]
    async fn ws_subscribe_topic_filter() {
        use futures_util::StreamExt;
        use tokio_tungstenite::tungstenite::Message;

        crate::router::init_aggregator();

        let dir = test_dir();
        let hub_socket = hub_sock(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let secret = auth::generate_secret();
        let secret_hex: String = secret.iter().map(|b| format!("{b:02x}")).collect();

        let (tx, rx) = watch::channel(false);
        let socket_clone = hub_socket.clone();
        let secret_clone = secret_hex.clone();
        let hub_handle = tokio::spawn(async move {
            let _ = std::fs::remove_file(&socket_clone);
            let unix_listener = UnixListener::bind(&socket_clone).unwrap();
            let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let tcp_port = tcp_listener.local_addr().unwrap().port();
            std::fs::write(socket_clone.with_extension("tcp_port"), tcp_port.to_string()).unwrap();
            run_accept_loop(unix_listener, Some(tcp_listener), None, Some(secret_clone), rx).await;
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let tcp_port: u16 = std::fs::read_to_string(hub_socket.with_extension("tcp_port"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();

        let n = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
        let want = format!("dm:want-{}", n);
        let other = format!("dm:other-{}", n);
        let token = auth::create_token(&secret, PermissionScope::Execute, "", 3600);

        // --- subscribed client: only the matching topic is pushed ---
        let tcp = tokio::net::TcpStream::connect(format!("127.0.0.1:{}", tcp_port))
            .await
            .unwrap();
        let (mut ws, _) =
            tokio_tungstenite::client_async(format!("ws://127.0.0.1:{}/", tcp_port), tcp)
                .await
                .unwrap();
        let a = ws_roundtrip(
            &mut ws,
            json!({"jsonrpc":"2.0","method":"hub.auth","id":"a","params":{"token":token.raw}}),
        )
        .await;
        assert_eq!(a["result"]["authenticated"], true);
        let sub = ws_roundtrip(
            &mut ws,
            json!({"jsonrpc":"2.0","method":"hub.ws_subscribe","id":"s","params":{"topics":[want.clone()]}}),
        )
        .await;
        assert_eq!(sub["result"]["count"], 1);

        let agg = crate::router::aggregator().unwrap();
        // non-matching first (must be filtered out), then matching.
        agg.inject(crate::aggregator::AggregatedEvent {
            session_id: "s".into(),
            session_name: "t".into(),
            seq: 1,
            topic: other.clone(),
            payload: json!({}),
            timestamp: 1,
        });
        agg.inject(crate::aggregator::AggregatedEvent {
            session_id: "s".into(),
            session_name: "t".into(),
            seq: 2,
            topic: want.clone(),
            payload: json!({"ok": true}),
            timestamp: 2,
        });

        let mut seen: Vec<String> = Vec::new();
        for _ in 0..30 {
            let f = tokio::time::timeout(std::time::Duration::from_secs(2), ws.next())
                .await
                .expect("WS should yield a frame")
                .unwrap()
                .unwrap();
            if let Message::Text(t) = f {
                let v: serde_json::Value = serde_json::from_str(t.as_str()).unwrap();
                if v["method"] == "hub.event" {
                    let topic = v["params"]["topic"].as_str().unwrap().to_string();
                    seen.push(topic.clone());
                    if topic == want {
                        break;
                    }
                }
            }
        }
        assert!(seen.contains(&want), "matching topic should be pushed");
        assert!(
            !seen.contains(&other),
            "non-matching topic must be filtered out, saw: {seen:?}"
        );

        // --- authed but unsubscribed client: nothing is pushed ---
        let tcp2 = tokio::net::TcpStream::connect(format!("127.0.0.1:{}", tcp_port))
            .await
            .unwrap();
        let (mut ws2, _) =
            tokio_tungstenite::client_async(format!("ws://127.0.0.1:{}/", tcp_port), tcp2)
                .await
                .unwrap();
        let token2 = auth::create_token(&secret, PermissionScope::Execute, "", 3600);
        let a2 = ws_roundtrip(
            &mut ws2,
            json!({"jsonrpc":"2.0","method":"hub.auth","id":"a2","params":{"token":token2.raw}}),
        )
        .await;
        assert_eq!(a2["result"]["authenticated"], true);
        agg.inject(crate::aggregator::AggregatedEvent {
            session_id: "s".into(),
            session_name: "t".into(),
            seq: 3,
            topic: want.clone(),
            payload: json!({}),
            timestamp: 3,
        });
        let saw = tokio::time::timeout(std::time::Duration::from_millis(600), async {
            loop {
                match ws2.next().await {
                    Some(Ok(Message::Text(t))) => {
                        let v: serde_json::Value = serde_json::from_str(t.as_str()).unwrap();
                        if v["method"] == "hub.event" {
                            return true;
                        }
                    }
                    Some(Ok(_)) => continue,
                    _ => return false,
                }
            }
        })
        .await;
        assert!(
            saw.is_err() || saw == Ok(false),
            "authed-but-unsubscribed client must receive no pushes"
        );

        tx.send(true).unwrap();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(3), hub_handle).await;
    }

    /// T-2308 (arc-004 push-transport S4): build a signed `channel.post` fixture
    /// for the real forward path (`handle_channel_post_with`). Mirrors channel.rs's
    /// private `post_params` so the S4 test can ride production code without
    /// reaching into another module's test helpers.
    fn s4_post_params(
        key: &ed25519_dalek::SigningKey,
        topic: &str,
        msg_type: &str,
        payload: &[u8],
        ts: i64,
    ) -> serde_json::Value {
        use base64::Engine;
        use ed25519_dalek::Signer;
        use termlink_protocol::control::channel::canonical_sign_bytes;
        use termlink_session::agent_identity::fingerprint_of;

        let signed = canonical_sign_bytes(topic, msg_type, payload, None, ts);
        let sig = key.sign(&signed);
        let sender_id = fingerprint_of(&key.verifying_key());
        let hexit = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
        json!({
            "topic": topic,
            "msg_type": msg_type,
            "payload_b64": base64::engine::general_purpose::STANDARD.encode(payload),
            "ts": ts,
            "sender_id": sender_id,
            "sender_pubkey_hex": hexit(key.verifying_key().as_bytes()),
            "signature_hex": hexit(&sig.to_bytes()),
        })
    }

    /// T-2308 (arc-004 push-transport S4): the durable delivery pointer travels the
    /// WS push path INTACT and resolves to an ackable durable position — proving the
    /// arc invariant that receipts/journal remain the unchanged, authoritative path
    /// underneath the live transport.
    ///
    /// End-to-end through real production code:
    ///  1. A signed `channel.post` to an `inbox:*` topic (`handle_channel_post_with`,
    ///     the T-1637 forward path) returns a durable `offset` AND injects an
    ///     `inbox.queued` event carrying `message_offset`/`channel` into the aggregator.
    ///  2. An authed WS client subscribed to the `inbox.queued` topic receives that
    ///     offset over the push stream — asserting the pointer is not truncated or
    ///     re-sequenced by the WS transport.
    ///  3. Reading the durable topic at the pushed offset (`Bus::envelope_at`) yields
    ///     the originally posted body — the exact position the recipient would ack.
    /// No receipt/journal code runs on the WS path itself.
    #[tokio::test]
    async fn ws_delivery_offset_through_push() {
        use futures_util::StreamExt;
        use tokio_tungstenite::tungstenite::Message;

        // Pushes require the process-global aggregator; the forward-path post
        // injects into that same singleton the WS push loop subscribes to.
        crate::router::init_aggregator();

        let dir = test_dir();
        let hub_socket = hub_sock(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let secret = auth::generate_secret();
        let secret_hex: String = secret.iter().map(|b| format!("{b:02x}")).collect();

        let (tx, rx) = watch::channel(false);
        let socket_clone = hub_socket.clone();
        let secret_clone = secret_hex.clone();
        let hub_handle = tokio::spawn(async move {
            let _ = std::fs::remove_file(&socket_clone);
            let unix_listener = UnixListener::bind(&socket_clone).unwrap();
            let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let tcp_port = tcp_listener.local_addr().unwrap().port();
            std::fs::write(socket_clone.with_extension("tcp_port"), tcp_port.to_string()).unwrap();
            run_accept_loop(unix_listener, Some(tcp_listener), None, Some(secret_clone), rx).await;
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let tcp_port: u16 = std::fs::read_to_string(hub_socket.with_extension("tcp_port"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();

        // Durable bus the forward-path post writes to. A unique inbox target keeps
        // this test's doorbell distinct from any parallel test's injected events.
        let bus = termlink_bus::Bus::open(dir.join("bus")).unwrap();
        let target = format!("s4-{}", TEST_COUNTER.fetch_add(1, Ordering::SeqCst));
        let inbox_topic = format!("inbox:{target}");
        bus.create_topic(&inbox_topic, termlink_bus::Retention::Forever)
            .unwrap();

        let queued_topic = termlink_protocol::events::inbox_topic::QUEUED; // "inbox.queued"

        // --- authed WS client subscribed to the durable-delivery doorbell topic ---
        let tcp = tokio::net::TcpStream::connect(format!("127.0.0.1:{}", tcp_port))
            .await
            .unwrap();
        let (mut ws, _) =
            tokio_tungstenite::client_async(format!("ws://127.0.0.1:{}/", tcp_port), tcp)
                .await
                .unwrap();
        let token = auth::create_token(&secret, PermissionScope::Execute, "", 3600);
        let resp = ws_roundtrip(
            &mut ws,
            json!({"jsonrpc":"2.0","method":"hub.auth","id":"a","params":{"token":token.raw}}),
        )
        .await;
        assert_eq!(resp["result"]["authenticated"], true);
        let sub = ws_roundtrip(
            &mut ws,
            json!({"jsonrpc":"2.0","method":"hub.ws_subscribe","id":"s","params":{"topics":[queued_topic]}}),
        )
        .await;
        assert_eq!(sub["result"]["count"], 1);

        // --- real signed forward-path post: durable offset + inbox.queued inject ---
        let key = ed25519_dalek::SigningKey::from_bytes(&[42u8; 32]);
        let body = b"s4-delivery-body";
        let ts = 1_700_000_000i64;
        let params = s4_post_params(&key, &inbox_topic, "note", body, ts);
        let post_resp = crate::channel::handle_channel_post_with(&bus, json!("p"), &params).await;
        let post_val = match post_resp {
            termlink_protocol::jsonrpc::RpcResponse::Success(s) => s.result,
            termlink_protocol::jsonrpc::RpcResponse::Error(e) => {
                panic!("forward-path post failed: {:?}", e.error)
            }
        };
        let durable_offset = post_val["offset"]
            .as_u64()
            .expect("channel.post returns a durable offset");

        // AC2: the offset travels the WS push intact, on inbox.queued, for our channel.
        let mut pushed_offset = None;
        for _ in 0..40 {
            let f = tokio::time::timeout(std::time::Duration::from_secs(2), ws.next())
                .await
                .expect("WS should yield a frame")
                .unwrap()
                .unwrap();
            if let Message::Text(t) = f {
                let v: serde_json::Value = serde_json::from_str(t.as_str()).unwrap();
                if v["method"] == "hub.event"
                    && v["params"]["topic"] == queued_topic
                    && v["params"]["payload"]["channel"] == inbox_topic
                {
                    pushed_offset = v["params"]["payload"]["message_offset"].as_u64();
                    break;
                }
            }
        }
        let pushed_offset =
            pushed_offset.expect("inbox.queued doorbell for our channel must be pushed over WS");
        assert_eq!(
            pushed_offset, durable_offset,
            "WS-pushed message_offset must equal the durable post offset (pointer intact)"
        );

        // AC3: the pushed pointer resolves to the exact durable body via the
        // unchanged read path (Bus::envelope_at) — the position a recipient acks.
        let env = bus
            .envelope_at(&inbox_topic, pushed_offset)
            .expect("durable read at pushed offset must succeed")
            .expect("a durable record must exist at the pushed offset");
        assert_eq!(
            env.payload,
            body.to_vec(),
            "durable record at the pushed offset must be the originally posted body"
        );

        tx.send(true).unwrap();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(3), hub_handle).await;
    }

    #[tokio::test]
    async fn tcp_rejected_without_auth() {
        let dir = test_dir();
        let hub_socket = hub_sock(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let secret = auth::generate_secret();
        let secret_hex: String = secret.iter().map(|b| format!("{b:02x}")).collect();

        let (tx, rx) = watch::channel(false);
        let socket_clone = hub_socket.clone();
        let secret_clone = secret_hex.clone();
        let hub_handle = tokio::spawn(async move {
            let _ = std::fs::remove_file(&socket_clone);
            let unix_listener = UnixListener::bind(&socket_clone).unwrap();
            let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let tcp_port = tcp_listener.local_addr().unwrap().port();
            std::fs::write(socket_clone.with_extension("tcp_port"), tcp_port.to_string()).unwrap();
            run_accept_loop(unix_listener, Some(tcp_listener), None, Some(secret_clone), rx).await;
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        let tcp_port: u16 = std::fs::read_to_string(hub_socket.with_extension("tcp_port"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();

        let tcp_stream = tokio::net::TcpStream::connect(format!("127.0.0.1:{}", tcp_port))
            .await
            .unwrap();
        let (reader, mut writer) = tcp_stream.into_split();
        let mut lines = BufReader::new(reader).lines();

        // Try discover without auth
        let req = json!({"jsonrpc": "2.0", "method": "session.discover", "id": "r1", "params": {}});
        writer.write_all(format!("{}\n", req).as_bytes()).await.unwrap();
        let resp: serde_json::Value =
            serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert_eq!(resp["error"]["code"], -32009, "Should get AUTH_REQUIRED");
        assert!(resp["error"]["message"].as_str().unwrap().contains("Authentication required"));

        // Try a forwarded method without auth
        let req = json!({"jsonrpc": "2.0", "method": "termlink.ping", "id": "r2", "params": {"target": "foo"}});
        writer.write_all(format!("{}\n", req).as_bytes()).await.unwrap();
        let resp: serde_json::Value =
            serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert_eq!(resp["error"]["code"], -32009, "Forwarded methods also require auth");

        tx.send(true).unwrap();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(3), hub_handle).await;
    }

    #[tokio::test]
    async fn tcp_works_after_auth() {
        let dir = test_dir();
        let hub_socket = hub_sock(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let secret = auth::generate_secret();
        let secret_hex: String = secret.iter().map(|b| format!("{b:02x}")).collect();

        let (tx, rx) = watch::channel(false);
        let socket_clone = hub_socket.clone();
        let secret_clone = secret_hex.clone();
        let hub_handle = tokio::spawn(async move {
            let _ = std::fs::remove_file(&socket_clone);
            let unix_listener = UnixListener::bind(&socket_clone).unwrap();
            let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let tcp_port = tcp_listener.local_addr().unwrap().port();
            std::fs::write(socket_clone.with_extension("tcp_port"), tcp_port.to_string()).unwrap();
            run_accept_loop(unix_listener, Some(tcp_listener), None, Some(secret_clone), rx).await;
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        let tcp_port: u16 = std::fs::read_to_string(hub_socket.with_extension("tcp_port"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();

        let tcp_stream = tokio::net::TcpStream::connect(format!("127.0.0.1:{}", tcp_port))
            .await
            .unwrap();
        let (reader, mut writer) = tcp_stream.into_split();
        let mut lines = BufReader::new(reader).lines();

        // Authenticate
        let token = auth::create_token(&secret, PermissionScope::Execute, "", 3600);
        let req = json!({"jsonrpc": "2.0", "method": "hub.auth", "id": "a1", "params": {"token": token.raw}});
        writer.write_all(format!("{}\n", req).as_bytes()).await.unwrap();
        let resp: serde_json::Value =
            serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert_eq!(resp["result"]["authenticated"], true);

        // After auth, discover should succeed
        let req = json!({"jsonrpc": "2.0", "method": "session.discover", "id": "d1", "params": {}});
        writer.write_all(format!("{}\n", req).as_bytes()).await.unwrap();
        let resp: serde_json::Value =
            serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert!(resp["result"]["sessions"].is_array(), "Discover should work after auth");

        tx.send(true).unwrap();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(3), hub_handle).await;
    }

    #[tokio::test]
    async fn tcp_wrong_token_rejected() {
        let dir = test_dir();
        let hub_socket = hub_sock(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let secret = auth::generate_secret();
        let secret_hex: String = secret.iter().map(|b| format!("{b:02x}")).collect();

        let (tx, rx) = watch::channel(false);
        let socket_clone = hub_socket.clone();
        let secret_clone = secret_hex.clone();
        let hub_handle = tokio::spawn(async move {
            let _ = std::fs::remove_file(&socket_clone);
            let unix_listener = UnixListener::bind(&socket_clone).unwrap();
            let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let tcp_port = tcp_listener.local_addr().unwrap().port();
            std::fs::write(socket_clone.with_extension("tcp_port"), tcp_port.to_string()).unwrap();
            run_accept_loop(unix_listener, Some(tcp_listener), None, Some(secret_clone), rx).await;
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        let tcp_port: u16 = std::fs::read_to_string(hub_socket.with_extension("tcp_port"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();

        let tcp_stream = tokio::net::TcpStream::connect(format!("127.0.0.1:{}", tcp_port))
            .await
            .unwrap();
        let (reader, mut writer) = tcp_stream.into_split();
        let mut lines = BufReader::new(reader).lines();

        // Try auth with wrong secret
        let wrong_secret = auth::generate_secret();
        let token = auth::create_token(&wrong_secret, PermissionScope::Execute, "", 3600);
        let req = json!({"jsonrpc": "2.0", "method": "hub.auth", "id": "a1", "params": {"token": token.raw}});
        writer.write_all(format!("{}\n", req).as_bytes()).await.unwrap();
        let resp: serde_json::Value =
            serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert_eq!(resp["error"]["code"], -32010, "Wrong token should be rejected");

        // Connection should still be unauthenticated
        let req = json!({"jsonrpc": "2.0", "method": "session.discover", "id": "d1", "params": {}});
        writer.write_all(format!("{}\n", req).as_bytes()).await.unwrap();
        let resp: serde_json::Value =
            serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert_eq!(resp["error"]["code"], -32009, "Still unauthenticated after bad token");

        tx.send(true).unwrap();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(3), hub_handle).await;
    }

    #[tokio::test]
    async fn tcp_scope_enforcement() {
        let dir = test_dir();
        let hub_socket = hub_sock(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let secret = auth::generate_secret();
        let secret_hex: String = secret.iter().map(|b| format!("{b:02x}")).collect();

        let (tx, rx) = watch::channel(false);
        let socket_clone = hub_socket.clone();
        let secret_clone = secret_hex.clone();
        let hub_handle = tokio::spawn(async move {
            let _ = std::fs::remove_file(&socket_clone);
            let unix_listener = UnixListener::bind(&socket_clone).unwrap();
            let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let tcp_port = tcp_listener.local_addr().unwrap().port();
            std::fs::write(socket_clone.with_extension("tcp_port"), tcp_port.to_string()).unwrap();
            run_accept_loop(unix_listener, Some(tcp_listener), None, Some(secret_clone), rx).await;
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        let tcp_port: u16 = std::fs::read_to_string(hub_socket.with_extension("tcp_port"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();

        let tcp_stream = tokio::net::TcpStream::connect(format!("127.0.0.1:{}", tcp_port))
            .await
            .unwrap();
        let (reader, mut writer) = tcp_stream.into_split();
        let mut lines = BufReader::new(reader).lines();

        // Auth with Observe-only scope
        let token = auth::create_token(&secret, PermissionScope::Observe, "", 3600);
        let req = json!({"jsonrpc": "2.0", "method": "hub.auth", "id": "a1", "params": {"token": token.raw}});
        writer.write_all(format!("{}\n", req).as_bytes()).await.unwrap();
        let resp: serde_json::Value =
            serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert_eq!(resp["result"]["scope"], "observe");

        // Discover should work (Observe)
        let req = json!({"jsonrpc": "2.0", "method": "session.discover", "id": "d1", "params": {}});
        writer.write_all(format!("{}\n", req).as_bytes()).await.unwrap();
        let resp: serde_json::Value =
            serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert!(resp["result"]["sessions"].is_array(), "Discover should work with Observe");

        // Broadcast should be denied (requires Interact)
        let req = json!({"jsonrpc": "2.0", "method": "event.broadcast", "id": "b1", "params": {"topic": "test", "payload": {}}});
        writer.write_all(format!("{}\n", req).as_bytes()).await.unwrap();
        let resp: serde_json::Value =
            serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert_eq!(resp["error"]["code"], -32010, "Broadcast should be denied with Observe scope");

        tx.send(true).unwrap();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(3), hub_handle).await;
    }

    #[tokio::test]
    async fn hub_method_scope_mapping() {
        // Observe tier
        assert_eq!(hub_method_scope("session.discover"), PermissionScope::Observe);
        assert_eq!(hub_method_scope("event.collect"), PermissionScope::Observe);

        // Interact tier
        assert_eq!(hub_method_scope("event.broadcast"), PermissionScope::Interact);
        assert_eq!(hub_method_scope("session.register_remote"), PermissionScope::Interact);
        assert_eq!(hub_method_scope("session.heartbeat"), PermissionScope::Interact);
        assert_eq!(hub_method_scope("session.deregister_remote"), PermissionScope::Interact);

        // Forwarded methods use session auth model
        assert_eq!(hub_method_scope("termlink.ping"), PermissionScope::Observe);
        assert_eq!(hub_method_scope("command.execute"), PermissionScope::Execute);
        assert_eq!(hub_method_scope("command.inject"), PermissionScope::Control);
        assert_eq!(hub_method_scope("event.emit"), PermissionScope::Interact);

        // Unknown defaults to Execute
        assert_eq!(hub_method_scope("unknown.method"), PermissionScope::Execute);
    }

    // T-1633: volatile-runtime_dir startup warning truth table.
    // The impl function is pure (uid + path injected), so all four branches
    // are exercised without privilege escalation or env mutation race.
    // ENV_LOCK serializes the TERMLINK_RUNTIME_DIR read so concurrent tests
    // cannot race the env-var probe.
    mod runtime_dir_warn {
        use super::*;

        #[tokio::test]
        async fn warns_when_root_and_tmp_and_env_unset() {
            let _lock = ENV_LOCK.lock().await;
            let prev = std::env::var("TERMLINK_RUNTIME_DIR").ok();
            unsafe { std::env::remove_var("TERMLINK_RUNTIME_DIR") };

            let fired = super::super::warn_if_volatile_default_runtime_dir_impl(
                0,
                PathBuf::from("/tmp/termlink-0"),
            );
            assert!(fired, "must warn: root + /tmp + no env");

            if let Some(v) = prev {
                unsafe { std::env::set_var("TERMLINK_RUNTIME_DIR", v) };
            }
        }

        /// T-2734: this test previously asserted the OPPOSITE — that a non-root
        /// hub on `/tmp` must stay silent, because "the documented default is
        /// not a footgun". `substrate-preflight.sh` failed on that same state
        /// at any uid, so the two guards contradicted each other, and PL-021's
        /// consequence is uid-independent: a wiped `/tmp` regenerates
        /// `hub.secret` whoever owns it. The old assertion encoded the
        /// disagreement rather than catching it.
        #[tokio::test]
        async fn warns_when_non_root_on_volatile_path() {
            let _lock = ENV_LOCK.lock().await;
            let prev = std::env::var("TERMLINK_RUNTIME_DIR").ok();
            unsafe { std::env::remove_var("TERMLINK_RUNTIME_DIR") };

            let fired = super::super::warn_if_volatile_default_runtime_dir_impl(
                1000,
                PathBuf::from("/tmp/termlink-1000"),
            );
            assert!(fired, "a wiped /tmp costs the secret at any uid, not just root");

            if let Some(v) = prev {
                unsafe { std::env::set_var("TERMLINK_RUNTIME_DIR", v) };
            }
        }

        /// T-2734: the path a normal systemd user session actually gets.
        /// `discovery.rs` consults `$XDG_RUNTIME_DIR` BEFORE `/tmp`, so this is
        /// the common case — and `/run/user/N` is a tmpfs systemd tears down at
        /// the user's last logout, sooner than a reboot. The previous
        /// `starts_with("/tmp/")` test could not see it, leaving the guard
        /// silent exactly where it was most needed.
        #[tokio::test]
        async fn warns_on_xdg_runtime_dir_path() {
            let _lock = ENV_LOCK.lock().await;
            let prev = std::env::var("TERMLINK_RUNTIME_DIR").ok();
            unsafe { std::env::remove_var("TERMLINK_RUNTIME_DIR") };

            let fired = super::super::warn_if_volatile_default_runtime_dir_impl(
                1000,
                PathBuf::from("/run/user/1000/termlink"),
            );
            assert!(fired, "/run/user is a tmpfs destroyed at last logout");

            if let Some(v) = prev {
                unsafe { std::env::set_var("TERMLINK_RUNTIME_DIR", v) };
            }
        }

        /// The guard must stay quiet where it should. A warning that fires on a
        /// correctly-configured host is PL-219 alert fatigue, and this one is
        /// load-bearing for the repo's worst production class — it cannot
        /// afford to be ignored.
        #[tokio::test]
        async fn silent_on_persistent_path() {
            let _lock = ENV_LOCK.lock().await;
            let prev = std::env::var("TERMLINK_RUNTIME_DIR").ok();
            unsafe { std::env::remove_var("TERMLINK_RUNTIME_DIR") };

            for path in ["/var/lib/termlink", "/opt/termlink/state", "/home/x/.termlink"] {
                let fired = super::super::warn_if_volatile_default_runtime_dir_impl(
                    0,
                    PathBuf::from(path),
                );
                assert!(!fired, "{path} persists — warning here would be noise");
            }

            if let Some(v) = prev {
                unsafe { std::env::set_var("TERMLINK_RUNTIME_DIR", v) };
            }
        }

        /// `/var/tmp` is NOT a `/tmp` prefix match but is reboot-volatile on
        /// many distros; `/dev/shm` is always tmpfs. Both are reachable via
        /// `$TMPDIR`, which `discovery.rs` honours.
        #[tokio::test]
        async fn warns_on_other_volatile_roots() {
            let _lock = ENV_LOCK.lock().await;
            let prev = std::env::var("TERMLINK_RUNTIME_DIR").ok();
            unsafe { std::env::remove_var("TERMLINK_RUNTIME_DIR") };

            for path in ["/var/tmp/termlink-0", "/dev/shm/termlink-0"] {
                let fired = super::super::warn_if_volatile_default_runtime_dir_impl(
                    0,
                    PathBuf::from(path),
                );
                assert!(fired, "{path} does not survive and must warn");
            }

            if let Some(v) = prev {
                unsafe { std::env::set_var("TERMLINK_RUNTIME_DIR", v) };
            }
        }

        #[tokio::test]
        async fn silent_when_env_set() {
            let _lock = ENV_LOCK.lock().await;
            let prev = std::env::var("TERMLINK_RUNTIME_DIR").ok();
            // Even when the env value itself points at /tmp, the operator
            // made a conscious choice — don't second-guess.
            unsafe { std::env::set_var("TERMLINK_RUNTIME_DIR", "/tmp/explicit") };

            let fired = super::super::warn_if_volatile_default_runtime_dir_impl(
                0,
                PathBuf::from("/tmp/explicit"),
            );
            assert!(!fired, "explicit env opt-out, no second-guessing");

            match prev {
                Some(v) => unsafe { std::env::set_var("TERMLINK_RUNTIME_DIR", v) },
                None => unsafe { std::env::remove_var("TERMLINK_RUNTIME_DIR") },
            }
        }

        #[tokio::test]
        async fn warns_when_root_on_xdg_runtime_dir() {
            let _lock = ENV_LOCK.lock().await;
            let prev = std::env::var("TERMLINK_RUNTIME_DIR").ok();
            unsafe { std::env::remove_var("TERMLINK_RUNTIME_DIR") };

            // T-2734 INVERTED THIS ASSERTION. It read:
            //
            //     // Hypothetical: root + XDG_RUNTIME_DIR set, so resolved path
            //     // is outside /tmp. Not the footgun pattern.
            //     assert!(!fired, "non-/tmp resolution is not the PL-021 footgun");
            //
            // `/run/user/N` is a tmpfs systemd destroys at that user's last
            // logout. It is not merely *a* PL-021 footgun, it is a worse one
            // than `/tmp` — it dies sooner and without a reboot to prompt
            // suspicion. The test asserted the guard's silence was correct, so
            // it could never catch the guard being wrong: it was written from
            // the `starts_with("/tmp/")` implementation rather than from what
            // survives a reboot, and then read back as proof. Same shape as
            // T-2728, where a test asserted `ESC X` behaves as a bare escape
            // because the code said so.
            //
            // Kept (rather than deleted) with the name changed, so the history
            // of the claim stays visible to the next reader.
            let fired = super::super::warn_if_volatile_default_runtime_dir_impl(
                0,
                PathBuf::from("/run/user/0/termlink"),
            );
            assert!(fired, "/run/user is tmpfs — volatile, and sooner than /tmp");

            if let Some(v) = prev {
                unsafe { std::env::set_var("TERMLINK_RUNTIME_DIR", v) };
            }
        }
    }

    // ── T-3367: hub start must not clobber a live hub's socket or pidfile ──
    // All three run against a temp runtime dir (T-3293), never the real one.

    /// Run `f` with TERMLINK_RUNTIME_DIR pointed at a fresh temp dir holding a
    /// pidfile that names a dead PID (the "wrong pidfile" a failed start used to
    /// leave). Restores the env afterwards.
    async fn with_temp_runtime<F, Fut>(f: F)
    where
        F: FnOnce(PathBuf) -> Fut,
        Fut: std::future::Future<Output = ()>,
    {
        let _lock = ENV_LOCK.lock().await;
        let dir = test_dir();
        let prev_rt = std::env::var("TERMLINK_RUNTIME_DIR").ok();
        unsafe { std::env::set_var("TERMLINK_RUNTIME_DIR", &dir) };
        f(dir.clone()).await;
        unsafe {
            match prev_rt {
                Some(v) => std::env::set_var("TERMLINK_RUNTIME_DIR", v),
                None => std::env::remove_var("TERMLINK_RUNTIME_DIR"),
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    const DEAD_PID: &str = "4194303";

    #[tokio::test]
    async fn start_refuses_when_live_hub_answers_on_socket() {
        with_temp_runtime(|dir| async move {
            let sock = hub_sock(&dir);
            let pidfile = dir.join("hub.pid");
            // A live hub whose pidfile was clobbered: the pidfile check passes.
            let _live = UnixListener::bind(&sock).unwrap();
            std::fs::write(&pidfile, DEAD_PID).unwrap();
            let before = socket_identity(&sock);

            let err = match prepare_start(&sock, &pidfile, None).await {
                Ok(_) => panic!("start must refuse while a live hub answers on the socket"),
                Err(e) => e,
            };
            assert_eq!(err.kind(), std::io::ErrorKind::AddrInUse);
            assert!(err.to_string().contains("live hub"), "message: {err}");
            assert!(err.to_string().contains(&format!("PID {}", std::process::id())), "message: {err}");
            assert!(before.is_some() && socket_identity(&sock) == before, "live socket was replaced");
            assert!(tokio::net::UnixStream::connect(&sock).await.is_ok(), "live hub no longer reachable");
            assert_eq!(std::fs::read_to_string(&pidfile).unwrap(), DEAD_PID, "pidfile was rewritten");
        })
        .await;
    }

    #[tokio::test]
    async fn failed_tcp_bind_leaves_socket_and_pidfile_untouched() {
        with_temp_runtime(|dir| async move {
            let sock = hub_sock(&dir);
            let pidfile = dir.join("hub.pid");
            // Stale socket (nobody listening) and stale pidfile.
            drop(std::os::unix::net::UnixListener::bind(&sock).unwrap());
            std::fs::write(&pidfile, DEAD_PID).unwrap();
            let before = socket_identity(&sock);
            // Something else holds the TCP port.
            let busy = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = busy.local_addr().unwrap().to_string();

            let err = match prepare_start(&sock, &pidfile, Some(&addr)).await {
                Ok(_) => panic!("start must fail when the TCP port is taken"),
                Err(e) => e,
            };
            assert!(err.to_string().contains("Failed to bind TCP"), "message: {err}");
            assert!(before.is_some() && socket_identity(&sock) == before, "socket was replaced by a failed start");
            assert_eq!(std::fs::read_to_string(&pidfile).unwrap(), DEAD_PID, "pidfile was rewritten by a failed start");
            assert!(!dir.join("hub.sock.new").exists(), "temp socket left behind");
        })
        .await;
    }

    #[tokio::test]
    async fn stale_unanswered_socket_is_replaced() {
        with_temp_runtime(|dir| async move {
            let sock = hub_sock(&dir);
            let pidfile = dir.join("hub.pid");
            drop(std::os::unix::net::UnixListener::bind(&sock).unwrap());
            std::fs::write(&pidfile, DEAD_PID).unwrap();
            let before = socket_identity(&sock);

            let prepared = prepare_start(&sock, &pidfile, None).await.expect("stale socket must be replaced");
            assert!(socket_identity(&sock) != before, "stale socket was not replaced");
            assert_eq!(prepared.socket_id, socket_identity(&sock));
            assert!(tokio::net::UnixStream::connect(&sock).await.is_ok(), "new socket not listening");
            assert_eq!(
                std::fs::read_to_string(&pidfile).unwrap(),
                std::process::id().to_string(),
                "pidfile must name the new hub"
            );
            assert!(!dir.join("hub.sock.new").exists(), "temp socket left behind");
        })
        .await;
    }

    // ── T-3495: a running hub notices its socket removed or replaced ──
    // Temp runtime dirs only (T-3293); the "hub" is a listener bound here.

    #[tokio::test]
    async fn socket_watch_recreates_a_deleted_socket_and_warns() {
        with_temp_runtime(|dir| async move {
            let sock = hub_sock(&dir);
            let _ours = UnixListener::bind(&sock).unwrap();
            let ours = std::sync::Mutex::new(socket_identity(&sock));
            let mut last = None;
            let mut served = Vec::new();
            let mut serve = |l: UnixListener| served.push(l);

            assert!(socket_watch_tick(&sock, &ours, &mut last, &mut serve).await.is_none(),
                "an intact socket must not warn");

            std::fs::remove_file(&sock).unwrap();
            let msg = socket_watch_tick(&sock, &ours, &mut last, &mut serve).await
                .expect("a deleted socket must warn");
            assert!(msg.contains(&sock.display().to_string()), "WARN must name the path: {msg}");
            assert!(msg.contains("re-created"), "message: {msg}");
            assert_eq!(served.len(), 1, "the new listener must be handed to an accept loop");
            assert_eq!(*ours.lock().unwrap(), socket_identity(&sock), "ownership must follow the new socket");
            assert!(probe_hub_socket(&sock, std::time::Duration::from_secs(2)).await.is_ok(),
                "re-created socket must accept connections");
        })
        .await;
    }

    #[tokio::test]
    async fn socket_watch_leaves_a_live_replacement_alone_and_warns_once() {
        with_temp_runtime(|dir| async move {
            let sock = hub_sock(&dir);
            let ours_listener = UnixListener::bind(&sock).unwrap();
            let ours = std::sync::Mutex::new(socket_identity(&sock));
            // Another hub takes the path while we run.
            std::fs::remove_file(&sock).unwrap();
            let _other = UnixListener::bind(&sock).unwrap();
            let theirs = socket_identity(&sock);
            let mut last = None;
            let mut served = 0;
            let mut serve = |_l: UnixListener| served += 1;

            let msg = socket_watch_tick(&sock, &ours, &mut last, &mut serve).await
                .expect("a replaced socket must warn");
            assert!(msg.contains(&sock.display().to_string()), "WARN must name the path: {msg}");
            assert!(msg.contains("another live listener"), "message: {msg}");
            assert!(socket_watch_tick(&sock, &ours, &mut last, &mut serve).await.is_none(),
                "the same replacement must not warn every tick");
            assert_eq!(served, 0, "must not bind over a live listener");
            assert_eq!(socket_identity(&sock), theirs, "the live replacement was touched");
            assert!(probe_hub_socket(&sock, std::time::Duration::from_secs(2)).await.is_ok());
            drop(ours_listener);
        })
        .await;
    }

    #[tokio::test]
    async fn socket_watch_replaces_a_dead_replacement() {
        with_temp_runtime(|dir| async move {
            let sock = hub_sock(&dir);
            let _ours_listener = UnixListener::bind(&sock).unwrap();
            let ours = std::sync::Mutex::new(socket_identity(&sock));
            std::fs::remove_file(&sock).unwrap();
            drop(std::os::unix::net::UnixListener::bind(&sock).unwrap()); // dead socket file
            let dead = socket_identity(&sock);
            let mut last = None;
            let mut served = 0;
            let mut serve = |_l: UnixListener| served += 1;

            let msg = socket_watch_tick(&sock, &ours, &mut last, &mut serve).await
                .expect("a dead replacement must warn");
            assert!(msg.contains("re-created"), "message: {msg}");
            assert_eq!(served, 1);
            assert_ne!(socket_identity(&sock), dead);
            assert!(!dir.join("hub.sock.new").exists(), "temp socket left behind");
        })
        .await;
    }

    #[tokio::test]
    async fn health_probe_reports_an_unanswered_socket() {
        with_temp_runtime(|dir| async move {
            let sock = hub_sock(&dir);
            let t = std::time::Duration::from_secs(2);
            let err = probe_hub_socket(&sock, t).await.expect_err("missing socket must fail");
            assert!(err.contains(&sock.display().to_string()), "error: {err}");
            drop(std::os::unix::net::UnixListener::bind(&sock).unwrap());
            assert!(probe_hub_socket(&sock, t).await.is_err(), "dead socket (ECONNREFUSED) must fail");
            std::fs::remove_file(&sock).unwrap();
            let _live = UnixListener::bind(&sock).unwrap();
            assert!(probe_hub_socket(&sock, t).await.is_ok(), "live socket must pass");
        })
        .await;
    }

    // ── T-3702 (arc-011 B-4, E-68 / E-169 hub side) ──

    fn founding_rows(path: &std::path::Path) -> Vec<serde_json::Value> {
        std::fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    /// T-4097: the caller block is taken out of the params (handlers never see it), other
    /// members stay, and a request carrying one is answered as before.
    #[tokio::test]
    async fn t4097_caller_block_is_removed_and_changes_no_answer() {
        let mut p = serde_json::json!({"topic": "t", "caller": {"v": 1, "agent": "fx-a"}});
        let got = take_caller_block(&mut p).unwrap();
        assert_eq!(got["agent"], "fx-a");
        assert_eq!(p, serde_json::json!({"topic": "t"}));
        assert!(take_caller_block(&mut serde_json::json!([1, 2])).is_none());
        assert!(take_caller_block(&mut serde_json::json!({"topic": "t"})).is_none());

        let line = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "hub.version",
            "params": {"caller": {"v": 1, "agent": "fx-a", "sig_hex": "00"}}}).to_string();
        let mut granted = Some(PermissionScope::Observe);
        let out = process_request_message(&line, &None, &mut granted, &mut None, None, &None).await.unwrap();
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert!(v.get("error").is_none(), "{v}");
        assert_eq!(v["result"]["caller_check"], termlink_session::caller_sig::VERSION);
    }

    /// E-68 at the hub: observe and notify are refused for both verbs through
    /// the real request path, and each refused attempt has a hub row with the
    /// caller; a non-founding method leaves none.
    #[tokio::test]
    async fn e68_hub_logs_refused_founding_verbs_with_caller() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("rpc-founding.jsonl");
        crate::rpc_audit::FOUNDING_TEST_PATH.with(|c| *c.borrow_mut() = Some(log.clone()));
        let peer = Some("10.0.0.9:4711".to_string());
        let mut n = 0;
        for scope in [PermissionScope::Observe, PermissionScope::Notify] {
            for method in ["command.inject", "command.execute"] {
                n += 1;
                let line = serde_json::json!({"jsonrpc": "2.0", "id": n, "method": method,
                    "params": {"target": "t3702-target", "from": "agent-b"}}).to_string();
                let mut granted = Some(scope);
                let out = process_request_message(&line, &None, &mut granted, &mut None, None, &peer).await.unwrap();
                let v: serde_json::Value = serde_json::from_str(&out).unwrap();
                assert_eq!(v["error"]["code"], termlink_protocol::control::error_code::AUTH_DENIED, "{method} with {scope}: {v}");
            }
        }
        let line = serde_json::json!({"jsonrpc": "2.0", "id": 99, "method": "termlink.ping", "params": {}}).to_string();
        let mut granted = Some(PermissionScope::Observe);
        let _ = process_request_message(&line, &None, &mut granted, &mut None, None, &peer).await;
        crate::rpc_audit::FOUNDING_TEST_PATH.with(|c| *c.borrow_mut() = None);

        let rows = founding_rows(&log);
        assert_eq!(rows.len(), 4, "one hub row per founding attempt, none for ping: {rows:?}");
        for r in &rows {
            assert_eq!(r["at"], "hub");
            assert_eq!(r["decision"], "refused-scope");
            assert_eq!(r["fcw"], "FCW-130");
            assert_eq!(r["caller"]["from"], "agent-b");
            assert_eq!(r["caller"]["peer_addr"], "10.0.0.9:4711");
            assert_eq!(r["target"], "t3702-target");
        }
    }

    /// E-68 at the hub: an allowed call (control → inject, execute → exec) gets
    /// an `allowed` row before the relay, and the gate lets it through.
    #[test]
    fn e68_hub_logs_allowed_founding_verbs() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("rpc-founding.jsonl");
        crate::rpc_audit::FOUNDING_TEST_PATH.with(|c| *c.borrow_mut() = Some(log.clone()));
        let caller = crate::rpc_audit::AdminCaller { from: Some("agent-a"), sender_id: None, peer_addr: None, peer_pid: Some(77) };
        for (method, scope) in [("command.inject", PermissionScope::Control), ("command.execute", PermissionScope::Execute)] {
            let req = Request::new(method, serde_json::json!(1), serde_json::json!({"target": "s1"}));
            assert!(founding_hub_gate(&req, scope, hub_method_scope(method), &caller).is_none(), "{method} passes the gate");
        }
        let req = Request::new("channel.post", serde_json::json!(1), serde_json::json!({}));
        assert!(founding_hub_gate(&req, PermissionScope::Execute, PermissionScope::Interact, &caller).is_none());
        crate::rpc_audit::FOUNDING_TEST_PATH.with(|c| *c.borrow_mut() = None);
        let rows = founding_rows(&log);
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert!(rows.iter().all(|r| r["decision"] == "allowed" && r["caller"]["peer_pid"] == 77 && r["caller"]["from"] == "agent-a"));
        assert_eq!(rows[0]["verb"], "command.inject");
        assert_eq!(rows[1]["verb"], "command.execute");
        assert_eq!(rows[1]["scope"], "execute");
    }

    /// E-169 / FCW-132 at the hub: the row cannot be written → the founding
    /// verb is refused with the reason, before any relay; a non-founding
    /// method is unaffected by the failing log.
    #[tokio::test]
    async fn e169_hub_refuses_founding_verb_when_row_unwritable() {
        crate::rpc_audit::FOUNDING_TEST_FAIL.with(|c| c.set(true));
        let line = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "command.inject",
            "params": {"target": "t3702-target", "keys": []}}).to_string();
        let mut granted = Some(PermissionScope::Execute);
        let out = process_request_message(&line, &None, &mut granted, &mut None, None, &None).await.unwrap();
        let caller = crate::rpc_audit::AdminCaller::default();
        let ping = Request::new("termlink.ping", serde_json::json!(2), serde_json::json!({}));
        let unaffected = founding_hub_gate(&ping, PermissionScope::Execute, PermissionScope::Observe, &caller);
        crate::rpc_audit::FOUNDING_TEST_FAIL.with(|c| c.set(false));
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["error"]["code"], termlink_protocol::control::error_code::USE_LOG_UNWRITABLE, "{v}");
        assert_eq!(v["error"]["data"]["fcw"], "FCW-132");
        assert!(v["error"]["message"].as_str().unwrap().contains("nothing was done"));
        assert!(unaffected.is_none());
    }
}
