use std::path::Path;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

use termlink_protocol::control;
use termlink_protocol::jsonrpc::{Request, RpcResponse};
use termlink_protocol::TransportAddr;

/// A JSON-RPC client that connects to a session via any transport.
pub struct Client {
    writer: Box<dyn tokio::io::AsyncWrite + Send + Unpin>,
    reader: tokio::io::Lines<BufReader<Box<dyn tokio::io::AsyncRead + Send + Unpin>>>,
    /// T-4097: whether calls on this connection carry the signed `caller` block.
    caller: CallerSign,
    /// The connected address, keying the process-wide probe cache (`None` for `from_stream`).
    target: Option<String>,
}

/// T-4097: per-connection signing state. `Unknown` until the first non-exempt call probes the
/// peer with `hub.version`; `On` only for a hub that says it strips the block.
#[derive(Debug, Clone, PartialEq, Eq)]
enum CallerSign {
    Unknown,
    Off,
    On(String),
}

/// T-4097: probe answers per connected address, for this process (a long-lived process, the MCP
/// server or a sidecar, probes each hub once, not once per connection).
static PROBED: std::sync::Mutex<Option<std::collections::HashMap<String, CallerSign>>> = std::sync::Mutex::new(None);

fn probed_get(target: &Option<String>) -> Option<CallerSign> {
    let t = target.as_ref()?;
    PROBED.lock().unwrap_or_else(|p| p.into_inner()).as_ref()?.get(t).cloned()
}

fn probed_put(target: &Option<String>, v: &CallerSign) {
    if let Some(t) = target {
        PROBED.lock().unwrap_or_else(|p| p.into_inner()).get_or_insert_with(Default::default).insert(t.clone(), v.clone());
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl Client {
    /// Wrap [`connect_addr`] in a wall-clock timeout (T-1677).
    ///
    /// Mirrors [`crate::tofu::probe_cert_with_timeout`] from T-1675: an
    /// unbounded `tokio::net::TcpStream::connect` waits for the OS TCP
    /// retry budget (30–60+s) when the target is unreachable. Every
    /// operator-facing remote-hub command path goes through `connect_addr`,
    /// so a single unreachable hub stretches their wall time the same way
    /// fleet probes did before T-1675. Default 10s aligns with the
    /// detection-verb defaults (T-1675).
    pub async fn connect_addr_with_timeout(
        addr: &TransportAddr,
        timeout: std::time::Duration,
    ) -> std::io::Result<Self> {
        match tokio::time::timeout(timeout, Self::connect_addr(addr)).await {
            Ok(inner) => inner,
            Err(_) => Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!(
                    "client connect to {addr:?} timeout after {}s",
                    timeout.as_secs()
                ),
            )),
        }
    }

    /// Connect to a session's control plane via transport address.
    pub async fn connect_addr(addr: &TransportAddr) -> std::io::Result<Self> {
        match addr {
            TransportAddr::Unix { path } => {
                let stream = UnixStream::connect(path).await?;
                let (reader, writer) = tokio::io::split(stream);
                Ok(Self {
                    writer: Box::new(writer),
                    reader: BufReader::new(Box::new(reader) as Box<dyn tokio::io::AsyncRead + Send + Unpin>).lines(),
                    caller: CallerSign::Unknown,
                    target: Some(format!("{addr:?}")),
                })
            }
            TransportAddr::Tcp { host, port } => {
                let stream = tokio::net::TcpStream::connect((host.as_str(), *port)).await?;
                stream.set_nodelay(true)?;

                // T-1029: Never fall back to plaintext; hub TCP always uses TLS.
                // T-3835: loopback = local cert or TOFU (strict on the local hub's port); else TOFU.
                let connector = hub_tls_connector(host, *port)?;
                let server_name = rustls::pki_types::ServerName::try_from(host.clone())
                    .unwrap_or_else(|_| rustls::pki_types::ServerName::try_from("localhost".to_string()).unwrap());
                let tls_stream = connector.connect(server_name, stream).await?;
                let (reader, writer) = tokio::io::split(tls_stream);
                Ok(Self {
                    writer: Box::new(writer),
                    reader: BufReader::new(Box::new(reader) as Box<dyn tokio::io::AsyncRead + Send + Unpin>).lines(),
                    caller: CallerSign::Unknown,
                    target: Some(format!("{addr:?}")),
                })
            }
        }
    }

    /// Connect to a TCP hub and return the **unsplit** TLS stream (T-2309,
    /// arc-004 push-transport S3b).
    ///
    /// [`connect_addr`] splits the TLS stream into trait-object reader/writer
    /// halves for the newline-JSON-RPC line protocol, which makes the raw
    /// stream unrecoverable for a WebSocket upgrade. The WS consumer needs the
    /// whole `TlsStream` to hand to `tokio_tungstenite::client_async`, so this
    /// runs the same local-pinned-vs-TOFU connector selection as `connect_addr`
    /// (lines above) but returns the stream intact. Unix targets are rejected —
    /// WS-over-Unix (co-located agent) is the documented S3b follow-on.
    pub async fn connect_tls_stream(
        addr: &TransportAddr,
    ) -> std::io::Result<tokio_rustls::client::TlsStream<tokio::net::TcpStream>> {
        let (host, port) = match addr {
            TransportAddr::Tcp { host, port } => (host.clone(), *port),
            TransportAddr::Unix { .. } => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::Unsupported,
                    "connect_tls_stream supports TCP hubs only (WS-over-Unix is a follow-on)",
                ));
            }
        };
        let stream = tokio::net::TcpStream::connect((host.as_str(), port)).await?;
        stream.set_nodelay(true)?;

        // Same selection as connect_addr (T-3835: one helper for both).
        let connector = hub_tls_connector(&host, port)?;
        let server_name = rustls::pki_types::ServerName::try_from(host.clone())
            .unwrap_or_else(|_| rustls::pki_types::ServerName::try_from("localhost".to_string()).unwrap());
        connector.connect(server_name, stream).await
    }

    /// Connect to a transport address without TLS (plain TCP for internal forwarding).
    ///
    /// Used by the hub router for internal session-to-session forwarding where the
    /// target is a local proxy, not an external TLS-speaking hub.
    pub async fn connect_addr_raw(addr: &TransportAddr) -> std::io::Result<Self> {
        match addr {
            TransportAddr::Unix { path } => {
                let stream = UnixStream::connect(path).await?;
                let (reader, writer) = tokio::io::split(stream);
                Ok(Self {
                    writer: Box::new(writer),
                    reader: BufReader::new(Box::new(reader) as Box<dyn tokio::io::AsyncRead + Send + Unpin>).lines(),
                    caller: CallerSign::Unknown,
                    target: Some(format!("{addr:?}")),
                })
            }
            TransportAddr::Tcp { host, port } => {
                let stream = tokio::net::TcpStream::connect((host.as_str(), *port)).await?;
                stream.set_nodelay(true)?;
                let (reader, writer) = tokio::io::split(stream);
                Ok(Self {
                    writer: Box::new(writer),
                    reader: BufReader::new(Box::new(reader) as Box<dyn tokio::io::AsyncRead + Send + Unpin>).lines(),
                    caller: CallerSign::Unknown,
                    target: Some(format!("{addr:?}")),
                })
            }
        }
    }

    /// Connect to a session's control plane socket (convenience for Unix paths).
    pub async fn connect(socket_path: &Path) -> std::io::Result<Self> {
        Self::connect_addr(&TransportAddr::unix(socket_path)).await
    }

    /// Send a JSON-RPC request and wait for the response.
    pub async fn call(
        &mut self,
        method: &str,
        id: serde_json::Value,
        params: serde_json::Value,
    ) -> Result<RpcResponse, ClientError> {
        let params = self.sign_params(method, params, crate::caller_sig::process_signer()).await;
        self.call_unsigned(method, id, params).await
    }

    /// T-4097: attach the signed `caller` block when this process has a signer and the peer is a
    /// hub that strips it. Never fails a call: any problem leaves the params as they were.
    async fn sign_params(
        &mut self,
        method: &str,
        mut params: serde_json::Value,
        who: Option<&(crate::agent_identity::Identity, crate::caller_sig::Signer)>,
    ) -> serde_json::Value {
        use crate::caller_sig;
        if caller_sig::exempt(method) || !params.is_object() {
            return params;
        }
        let Some((identity, signer)) = who else { return params };
        if self.caller == CallerSign::Unknown
            && let Some(cached) = probed_get(&self.target)
        {
            self.caller = cached;
        }
        if self.caller == CallerSign::Unknown {
            let probe = self
                .call_unsigned("hub.version", serde_json::json!("caller-probe"), serde_json::json!({}))
                .await;
            match probe {
                Ok(RpcResponse::Success(r)) => {
                    self.caller = caller_sig::hub_accepts(&r.result).map_or(CallerSign::Off, CallerSign::On);
                    probed_put(&self.target, &self.caller);
                }
                // not authenticated yet: ask again after hub.auth, do not cache
                Ok(RpcResponse::Error(e)) if e.error.code == control::error_code::AUTH_REQUIRED => {}
                // a session, or an older hub: never sign for it
                Ok(RpcResponse::Error(_)) => {
                    self.caller = CallerSign::Off;
                    probed_put(&self.target, &self.caller);
                }
                Err(_) => {}
            }
        }
        if let CallerSign::On(hub_id) = &self.caller {
            let block = caller_sig::build_block(identity, signer, hub_id, method, &params, now_ms(), &caller_sig::fresh_nonce());
            caller_sig::attach(&mut params, block);
        }
        params
    }

    /// Send a JSON-RPC request as given (no caller block) and wait for the response.
    async fn call_unsigned(
        &mut self,
        method: &str,
        id: serde_json::Value,
        params: serde_json::Value,
    ) -> Result<RpcResponse, ClientError> {
        let req = Request::new(method, id, params);
        let mut json = serde_json::to_string(&req)?;
        json.push('\n');

        self.writer.write_all(json.as_bytes()).await?;
        // T-3666: flush before reading. Over TLS, write_all returns once rustls
        // has accepted the plaintext; whatever did not fit the socket send buffer
        // stays queued inside rustls, and reading never pushes it out. Through a
        // narrow path (ring20's SSH forward) the tail of a 50-300 KB request, its
        // newline included, sat in the client until the 30 s read timeout: the
        // hub never saw a complete line, so it never replied. Mirror of the
        // hub-side fix T-3474.
        self.writer.flush().await?;

        let line = self
            .reader
            .next_line()
            .await?
            .ok_or(ClientError::ConnectionClosed)?;

        let resp: RpcResponse = serde_json::from_str(&line)?;
        Ok(resp)
    }

    /// T-2354: `call` bounded by a read deadline. The plain `call` blocks
    /// forever if the hub accepts the request but never writes a response
    /// line (observed in the field: `channel.subscribe`/`channel.receipts`
    /// record-walks stalling on a busy remote TCP hub — the T-2258
    /// blocking-pool starvation class). Mirrors `connect_addr_with_timeout`:
    /// on expiry, maps to `ClientError::Io(TimedOut)` so existing callers'
    /// error handling works unchanged.
    pub async fn call_with_timeout(
        &mut self,
        method: &str,
        id: serde_json::Value,
        params: serde_json::Value,
        timeout: std::time::Duration,
    ) -> Result<RpcResponse, ClientError> {
        match tokio::time::timeout(timeout, self.call(method, id, params)).await {
            Ok(inner) => inner,
            Err(_) => Err(ClientError::Io(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!(
                    "RPC '{method}' response timeout after {}s (hub accepted the connection but never replied — wedged record-walk or overloaded hub)",
                    timeout.as_secs()
                ),
            ))),
        }
    }

    /// Authenticate with a capability token (auth.token RPC method).
    ///
    /// On success, the connection's scope is upgraded to the token's scope.
    /// Returns the granted scope string on success.
    pub async fn authenticate(&mut self, token: &str) -> Result<String, ClientError> {
        let resp = self
            .call(
                control::method::AUTH_TOKEN,
                serde_json::json!("auth"),
                serde_json::json!({"token": token}),
            )
            .await?;

        match resp {
            RpcResponse::Success(r) => {
                let scope = r.result["scope"]
                    .as_str()
                    .unwrap_or("unknown")
                    .to_string();
                Ok(scope)
            }
            RpcResponse::Error(e) => Err(ClientError::AuthFailed(format!(
                "{}: {}",
                e.error.code, e.error.message
            ))),
        }
    }

    /// Send a notification (no response expected).
    pub async fn notify(
        &mut self,
        method: &str,
        params: serde_json::Value,
    ) -> Result<(), ClientError> {
        let req = Request::notification(method, params);
        let mut json = serde_json::to_string(&req)?;
        json.push('\n');

        self.writer.write_all(json.as_bytes()).await?;
        // T-3666: same as `call` — a notification left in rustls is never sent.
        self.writer.flush().await?;
        Ok(())
    }

    /// T-3666: build a client over any already-connected byte stream (e.g. a
    /// TLS stream over an in-memory pipe in tests).
    pub fn from_stream<S>(stream: S) -> Self
    where
        S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Send + Unpin + 'static,
    {
        let (reader, writer) = tokio::io::split(stream);
        Self {
            writer: Box::new(writer),
            reader: BufReader::new(Box::new(reader) as Box<dyn tokio::io::AsyncRead + Send + Unpin>).lines(),
            caller: CallerSign::Unknown,
            target: None,
        }
    }
}

/// Convenience function: connect via address, send one request, return response.
pub async fn rpc_call_addr(
    addr: &TransportAddr,
    method: &str,
    params: serde_json::Value,
) -> Result<RpcResponse, ClientError> {
    let mut client = Client::connect_addr(addr).await?;
    client.call(method, serde_json::json!("cli-1"), params).await
}

/// Convenience function: connect via Unix socket path, send one request, return response.
pub async fn rpc_call(
    socket_path: &Path,
    method: &str,
    params: serde_json::Value,
) -> Result<RpcResponse, ClientError> {
    rpc_call_addr(&TransportAddr::unix(socket_path), method, params).await
}

/// T-2641: `rpc_call_addr` bounded on BOTH connect AND read.
///
/// The plain `rpc_call_addr` / `rpc_call` connect unbounded and then call the
/// unbounded `Client::call` — so if the hub accepts the connection but never
/// writes a response line, the caller blocks forever. That is the exact
/// half-open-hub / wedged-record-walk hazard the T-2354 blocking-pool
/// starvation class named on `call_with_timeout`, and the T-1678 unreachable-
/// host hazard `connect_addr_with_timeout` named. This convenience unifies
/// both bounds so any one-shot RPC caller gets a single hang-proof primitive
/// instead of re-implementing the connect-then-`call_with_timeout` dance.
///
/// Each phase (connect, read) is bounded by the same `timeout` — matching the
/// established idiom in this module where connect and read are separately
/// bounded. Worst-case wall time is therefore up to 2×`timeout`, but neither
/// phase can hang indefinitely, which is the load-bearing property.
pub async fn rpc_call_addr_with_timeout(
    addr: &TransportAddr,
    method: &str,
    params: serde_json::Value,
    timeout: std::time::Duration,
) -> Result<RpcResponse, ClientError> {
    let mut client = Client::connect_addr_with_timeout(addr, timeout).await?;
    client
        .call_with_timeout(method, serde_json::json!("cli-1"), params, timeout)
        .await
}

/// T-3533: [`rpc_call_with_timeout`] for a session that may require a token.
///
/// With `token = None` this is exactly `rpc_call_with_timeout`. With a token the
/// connection authenticates first via the `auth.token` handshake and the token
/// never appears in `params` or in any error text. A refused token surfaces as
/// [`ClientError::AuthFailed`] carrying the hub's code and message only.
pub async fn rpc_call_with_token_timeout(
    socket_path: &Path,
    token: Option<&str>,
    method: &str,
    params: serde_json::Value,
    timeout: std::time::Duration,
) -> Result<RpcResponse, ClientError> {
    let addr = TransportAddr::unix(socket_path);
    let mut client = Client::connect_addr_with_timeout(&addr, timeout).await?;
    if let Some(token) = token {
        let resp = client
            .call_with_timeout(
                control::method::AUTH_TOKEN,
                serde_json::json!("auth"),
                serde_json::json!({"token": token}),
                timeout,
            )
            .await?;
        if let RpcResponse::Error(e) = resp {
            return Err(ClientError::AuthFailed(format!(
                "{}: {}",
                e.error.code, e.error.message
            )));
        }
    }
    client
        .call_with_timeout(method, serde_json::json!("cli-1"), params, timeout)
        .await
}

/// T-2669: socket-path sibling of [`rpc_call_addr_with_timeout`].
///
/// `rpc_call` delegates to `rpc_call_addr`; this delegates to
/// `rpc_call_addr_with_timeout` the same way, so a caller holding a
/// `reg.socket_path()` can adopt the bounded primitive without hand-rolling a
/// `tokio::time::timeout` wrap at every site. Its absence is why the T-2641
/// caller sweep stalled: the many `&Path`-based MCP handlers had no bounded
/// form to migrate ONTO.
///
/// Same bound semantics as the addr variant — connect and read are each bounded
/// by `timeout`, so worst-case wall time is up to 2×`timeout` and neither phase
/// can hang indefinitely.
pub async fn rpc_call_with_timeout(
    socket_path: &Path,
    method: &str,
    params: serde_json::Value,
    timeout: std::time::Duration,
) -> Result<RpcResponse, ClientError> {
    rpc_call_addr_with_timeout(&TransportAddr::unix(socket_path), method, params, timeout).await
}

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("connection closed by server")]
    ConnectionClosed,

    #[error("authentication failed: {0}")]
    AuthFailed(String),
}

/// Build a TLS connector that trusts the hub's self-signed certificate.
/// This host's hub cert, if any (T-1029/T-1031: also the alternate location for split-brain
/// runtime dirs when `TERMLINK_RUNTIME_DIR` is unset).
fn local_hub_cert() -> Option<std::path::PathBuf> {
    let cert_path = crate::discovery::runtime_dir().join("hub.cert.pem");
    if cert_path.exists() {
        return Some(cert_path);
    }
    if std::env::var("TERMLINK_RUNTIME_DIR").is_err() {
        let alt = std::path::PathBuf::from("/var/lib/termlink/hub.cert.pem");
        if alt.exists() {
            return Some(alt);
        }
    }
    None
}

/// T-3835: the TLS connector for a hub at `host:port`. A loopback host with a local hub cert
/// gets the loopback verifier (local cert, else TOFU; only the local cert on the local hub's
/// port). Every other host, and loopback without a local hub, is TOFU.
fn hub_tls_connector(host: &str, port: u16) -> std::io::Result<tokio_rustls::TlsConnector> {
    if crate::tofu::is_loopback_host(host)
        && let Some(cert) = local_hub_cert()
    {
        return crate::tofu::build_loopback_connector(&cert, host, port);
    }
    Ok(crate::tofu::build_tofu_connector(&format!("{host}:{port}")))
}

/// Extract the successful result from an RpcResponse, or format the error.
/// T-2573 (SQ-11 option c2): a `channel.subscribe` that hit the hub's walk
/// deadline returns `WALK_DEADLINE_EXCEEDED` with the records it had already
/// collected (`data.messages`) and a resume point (`data.next_cursor` = last
/// scanned + 1). Return that as an ordinary page
/// `{messages, next_cursor, deadline_partial: true}` so a caller delivers the
/// records and resumes — instead of erroring (dropping them) or retrying the
/// same cursor forever. `None` for every other response, including a
/// pre-T-2573 hub whose deadline error carries no `messages`.
pub fn deadline_partial_page(resp: &RpcResponse) -> Option<serde_json::Value> {
    let RpcResponse::Error(e) = resp else { return None };
    if e.error.code != termlink_protocol::control::error_code::WALK_DEADLINE_EXCEEDED {
        return None;
    }
    let data = e.error.data.as_ref()?;
    let messages = data.get("messages")?.as_array()?.clone();
    let next_cursor = data.get("next_cursor")?.as_u64()?;
    Some(serde_json::json!({
        "messages": messages,
        "next_cursor": next_cursor,
        "deadline_partial": true,
        // T-3308: same read contract as a success page — this one ended on the
        // hub's walk deadline, so more may follow from `next_cursor`.
        "end_reason": "deadline",
    }))
}

pub fn unwrap_result(resp: RpcResponse) -> Result<serde_json::Value, String> {
    match resp {
        RpcResponse::Success(r) => Ok(r.result),
        RpcResponse::Error(e) => Err(format!(
            "JSON-RPC error {}: {}",
            e.error.code, e.error.message
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handler::SessionContext;
    use crate::identity::SessionId;
    use crate::lifecycle::SessionState;
    use crate::registration::{Registration, SessionConfig};
    use crate::server;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;
    use tokio::sync::RwLock;

    /// T-4097: a fake line server answering `hub.version` with `probe_result` (or an error when
    /// `None`), then echoing each later request's params back as its result.
    async fn caller_fake(probe_result: Option<serde_json::Value>, calls: usize) -> (Client, tokio::task::JoinHandle<Vec<serde_json::Value>>) {
        let (a, b) = tokio::io::duplex(64 * 1024);
        let server = tokio::spawn(async move {
            let (r, mut w) = tokio::io::split(b);
            let mut lines = BufReader::new(r).lines();
            let mut seen = vec![];
            while let Ok(Some(line)) = lines.next_line().await {
                let req: serde_json::Value = serde_json::from_str(&line).unwrap();
                seen.push(req.clone());
                let resp = if req["method"] == "hub.version" {
                    match &probe_result {
                        Some(r) => serde_json::json!({"jsonrpc": "2.0", "id": req["id"], "result": r}),
                        None => serde_json::json!({"jsonrpc": "2.0", "id": req["id"], "error": {"code": -32601, "message": "method not found"}}),
                    }
                } else {
                    serde_json::json!({"jsonrpc": "2.0", "id": req["id"], "result": req["params"]})
                };
                w.write_all(format!("{resp}\n").as_bytes()).await.unwrap();
                if seen.iter().filter(|r| r["method"] != "hub.version").count() >= calls {
                    break;
                }
            }
            seen
        });
        (Client::from_stream(a), server)
    }

    fn fx_signer() -> (crate::agent_identity::Identity, crate::caller_sig::Signer) {
        (crate::agent_identity::Identity::generate(), crate::caller_sig::Signer { agent: "fx-a".into(), pid: None })
    }

    #[tokio::test]
    async fn t4097_signs_for_a_hub_that_strips_the_block_and_probes_once() {
        let who = fx_signer();
        let (mut c, server) = caller_fake(Some(serde_json::json!({"caller_check": 1, "hub_id": "cacc73ea32b121dd"})), 2).await;
        for topic in ["a", "b"] {
            let p = c.sign_params("channel.create", serde_json::json!({"topic": topic}), Some(&who)).await;
            c.call_unsigned("channel.create", serde_json::json!(1), p).await.unwrap();
        }
        let seen = server.await.unwrap();
        assert_eq!(seen.iter().filter(|r| r["method"] == "hub.version").count(), 1, "one probe per connection: {seen:?}");
        let calls: Vec<_> = seen.iter().filter(|r| r["method"] == "channel.create").collect();
        assert_eq!(calls.len(), 2);
        for r in calls {
            let b = &r["params"]["caller"];
            let msg = crate::caller_sig::canonical_call_bytes(
                "cacc73ea32b121dd",
                "channel.create",
                &crate::caller_sig::params_digest(&r["params"]),
                b["ts_ms"].as_u64().unwrap(),
                b["nonce"].as_str().unwrap(),
            );
            let chk = crate::agent_identity::check_detached_hex(b["pubkey_hex"].as_str().unwrap(), b["sig_hex"].as_str().unwrap(), &msg).unwrap();
            assert!(chk.signature_ok, "{r}");
            assert_eq!(b["agent"], "fx-a");
        }
    }

    #[tokio::test]
    async fn t4097_never_signs_for_an_older_hub_or_a_session() {
        let who = fx_signer();
        // an older hub: hub.version answers without caller_check
        let (mut c, server) = caller_fake(Some(serde_json::json!({"hub_id": "cacc73ea32b121dd"})), 2).await;
        for _ in 0..2 {
            let p = c.sign_params("channel.create", serde_json::json!({"topic": "a"}), Some(&who)).await;
            assert!(p.get("caller").is_none());
            c.call_unsigned("channel.create", serde_json::json!(1), p).await.unwrap();
        }
        assert_eq!(server.await.unwrap().iter().filter(|r| r["method"] == "hub.version").count(), 1);
        // a session: hub.version is not a method there
        let (mut c, server) = caller_fake(None, 1).await;
        let p = c.sign_params("command.execute", serde_json::json!({"command": "true"}), Some(&who)).await;
        assert!(p.get("caller").is_none());
        c.call_unsigned("command.execute", serde_json::json!(1), p).await.unwrap();
        server.await.unwrap();
    }

    #[tokio::test]
    async fn t4097_no_signer_or_an_exempt_method_sends_nothing_extra() {
        let (mut c, server) = caller_fake(Some(serde_json::json!({"caller_check": 1, "hub_id": "h"})), 1).await;
        let p = c.sign_params("channel.create", serde_json::json!({"topic": "a"}), None).await;
        assert!(p.get("caller").is_none());
        let who = fx_signer();
        for m in ["hub.auth", "auth.token", "hub.version"] {
            assert!(c.sign_params(m, serde_json::json!({"token": "x"}), Some(&who)).await.get("caller").is_none());
        }
        c.call_unsigned("channel.create", serde_json::json!(1), p).await.unwrap();
        let seen = server.await.unwrap();
        assert!(seen.iter().all(|r| r["method"] != "hub.version"), "no probe without a signer: {seen:?}");
    }

    /// T-3666: a large request over TLS on a narrow path must reach the peer
    /// whole. The transport is a 2 KB in-memory pipe drained slowly, so the
    /// last `poll_write` of `write_all` leaves TLS records queued in rustls.
    /// Without the flush in `call` the server never sees the newline and the
    /// call times out (the ring20 node1 symptom); with it the reply arrives.
    #[tokio::test]
    async fn t3666_large_call_over_narrow_tls_path_gets_reply() {
        use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
        use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};

        let ck = rcgen::generate_simple_self_signed(vec!["localhost".to_string()]).unwrap();
        let cert = CertificateDer::from(ck.cert.der().to_vec());
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(ck.key_pair.serialize_der()));
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let server_cfg = rustls::ServerConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![cert.clone()], key)
            .unwrap();
        let mut roots = rustls::RootCertStore::empty();
        roots.add(cert).unwrap();
        let client_cfg = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();

        let (client_io, server_io) = tokio::io::duplex(2048);
        let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(server_cfg));
        let server = tokio::spawn(async move {
            let tls = acceptor.accept(server_io).await.unwrap();
            let (r, mut w) = tokio::io::split(tls);
            // A slow reader: small reads with a pause, so the pipe stays full.
            let mut slow = tokio::io::BufReader::with_capacity(1024, r);
            let mut line = Vec::new();
            loop {
                let buf = slow.fill_buf().await.unwrap();
                if buf.is_empty() {
                    return None;
                }
                let n = buf.len().min(1024);
                let chunk = buf[..n].to_vec();
                slow.consume(n);
                line.extend_from_slice(&chunk);
                if chunk.contains(&b'\n') {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_micros(200)).await;
            }
            let req: serde_json::Value = serde_json::from_slice(&line).unwrap();
            let resp = serde_json::json!({"jsonrpc": "2.0", "id": req["id"], "result": {"offset": 7}});
            let mut out = serde_json::to_vec(&resp).unwrap();
            out.push(b'\n');
            w.write_all(&out).await.unwrap();
            w.flush().await.unwrap();
            let mut rest = Vec::new();
            let _ = slow.read_to_end(&mut rest).await;
            Some(req["params"]["payload_b64"].as_str().map(str::len))
        });

        let connector = tokio_rustls::TlsConnector::from(Arc::new(client_cfg));
        let tls = connector
            .connect(ServerName::try_from("localhost").unwrap(), client_io)
            .await
            .unwrap();
        let mut client = Client::from_stream(tls);
        let payload = "A".repeat(200 * 1024);
        let resp = client
            .call_with_timeout(
                "channel.post",
                serde_json::json!("cli-1"),
                serde_json::json!({"topic": "pool:ref", "payload_b64": payload}),
                std::time::Duration::from_secs(10),
            )
            .await
            .expect("reply must arrive; a timeout here is the T-3666 stranded-tail bug");
        let r = unwrap_result(resp).unwrap();
        assert_eq!(r["offset"], 7);
        drop(client);
        assert_eq!(server.await.unwrap(), Some(Some(200 * 1024)));
    }

    #[test]
    fn deadline_partial_page_turns_deadline_error_into_page() {
        // T-2573: the hub's deadline error carries the collected messages.
        use termlink_protocol::jsonrpc::{ErrorResponse, Response};
        let resp: RpcResponse = ErrorResponse::with_data(
            serde_json::json!(1),
            control::error_code::WALK_DEADLINE_EXCEEDED,
            "deadline",
            serde_json::json!({"next_cursor": 9, "records_scanned": 9,
                               "messages": [{"offset": 4}, {"offset": 7}]}),
        )
        .into();
        let page = deadline_partial_page(&resp).expect("partial page");
        assert_eq!(page["next_cursor"], 9);
        assert_eq!(page["messages"].as_array().unwrap().len(), 2);
        assert_eq!(page["deadline_partial"], true);
        assert_eq!(page["end_reason"], "deadline"); // T-3308

        // Pre-T-2573 hub: deadline error without messages → not a page.
        let old: RpcResponse = ErrorResponse::with_data(
            serde_json::json!(2),
            control::error_code::WALK_DEADLINE_EXCEEDED,
            "deadline",
            serde_json::json!({"next_cursor": 9}),
        )
        .into();
        assert!(deadline_partial_page(&old).is_none());
        // Any other error, or a success, → None.
        let other: RpcResponse =
            ErrorResponse::new(serde_json::json!(3), -32013, "unknown topic").into();
        assert!(deadline_partial_page(&other).is_none());
        let ok: RpcResponse = Response::success(serde_json::json!(4), serde_json::json!({})).into();
        assert!(deadline_partial_page(&ok).is_none());
    }

    static TEST_COUNTER: AtomicU32 = AtomicU32::new(0);

    fn test_socket_path() -> PathBuf {
        let n = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        PathBuf::from(format!("/tmp/tl-cli-{}-{}.sock", std::process::id(), n))
    }

    #[tokio::test]
    async fn client_call_ping() {
        let socket_path = test_socket_path();
        let _ = std::fs::remove_file(&socket_path);

        let listener = tokio::net::UnixListener::bind(&socket_path).unwrap();
        let id = SessionId::generate();
        let mut reg = Registration::new(
            id,
            SessionConfig {
                display_name: Some("client-test".into()),
                ..Default::default()
            },
            socket_path.clone(),
        );
        reg.state = SessionState::Ready;
        let ctx = SessionContext::new(reg);
        let shared = Arc::new(RwLock::new(ctx));

        let shared_clone = shared.clone();
        let handle = tokio::spawn(async move {
            server::run_accept_loop(listener, shared_clone).await;
        });

        tokio::time::sleep(std::time::Duration::from_millis(10)).await;

        let resp = rpc_call(&socket_path, "termlink.ping", serde_json::json!({}))
            .await
            .unwrap();
        let result = unwrap_result(resp).unwrap();
        assert_eq!(result["display_name"], "client-test");
        assert_eq!(result["state"], "ready");

        handle.abort();
        let _ = std::fs::remove_file(&socket_path);
    }

    #[tokio::test]
    async fn client_multiple_calls() {
        let socket_path = test_socket_path();
        let _ = std::fs::remove_file(&socket_path);

        let listener = tokio::net::UnixListener::bind(&socket_path).unwrap();
        let id = SessionId::generate();
        let mut reg = Registration::new(
            id,
            SessionConfig::default(),
            socket_path.clone(),
        );
        reg.state = SessionState::Ready;
        let ctx = SessionContext::new(reg);
        let shared = Arc::new(RwLock::new(ctx));

        let shared_clone = shared.clone();
        let handle = tokio::spawn(async move {
            server::run_accept_loop(listener, shared_clone).await;
        });

        tokio::time::sleep(std::time::Duration::from_millis(10)).await;

        let mut client = Client::connect(&socket_path).await.unwrap();

        let resp1 = client
            .call("termlink.ping", serde_json::json!(1), serde_json::json!({}))
            .await
            .unwrap();
        assert!(matches!(resp1, RpcResponse::Success(_)));

        let resp2 = client
            .call("query.capabilities", serde_json::json!(2), serde_json::json!({}))
            .await
            .unwrap();
        let result = unwrap_result(resp2).unwrap();
        assert!(result["capabilities"].is_array());

        handle.abort();
        let _ = std::fs::remove_file(&socket_path);
    }

    #[tokio::test]
    async fn connect_addr_raw_unix_ping() {
        // T-1033: Test connect_addr_raw — plain connection without TLS
        let socket_path = test_socket_path();
        let _ = std::fs::remove_file(&socket_path);

        let listener = tokio::net::UnixListener::bind(&socket_path).unwrap();
        let id = SessionId::generate();
        let mut reg = Registration::new(
            id,
            SessionConfig {
                display_name: Some("raw-test".into()),
                ..Default::default()
            },
            socket_path.clone(),
        );
        reg.state = SessionState::Ready;
        let ctx = SessionContext::new(reg);
        let shared = Arc::new(RwLock::new(ctx));

        let shared_clone = shared.clone();
        let handle = tokio::spawn(async move {
            server::run_accept_loop(listener, shared_clone).await;
        });

        tokio::time::sleep(std::time::Duration::from_millis(10)).await;

        // Use connect_addr_raw instead of connect — should work identically for Unix sockets
        let addr = TransportAddr::unix(&socket_path);
        let mut client = Client::connect_addr_raw(&addr).await.unwrap();

        let resp = client
            .call("termlink.ping", serde_json::json!("raw-1"), serde_json::json!({}))
            .await
            .unwrap();
        let result = unwrap_result(resp).unwrap();
        assert_eq!(result["display_name"], "raw-test");
        assert_eq!(result["state"], "ready");

        handle.abort();
        let _ = std::fs::remove_file(&socket_path);
    }

    /// T-1677: `connect_addr_with_timeout` returns an error containing
    /// "timeout" within the bound when target is guaranteed-unreachable.
    /// Uses RFC 5737 TEST-NET-1 (192.0.2.0/24) — reserved for documentation
    /// and guaranteed not to route. 1s bound keeps the test fast.
    #[tokio::test(flavor = "current_thread")]
    async fn connect_addr_with_timeout_errors_on_unreachable() {
        let addr = TransportAddr::tcp("192.0.2.1".to_string(), 9100);
        let start = std::time::Instant::now();
        let r =
            Client::connect_addr_with_timeout(&addr, std::time::Duration::from_secs(1)).await;
        let elapsed = start.elapsed();
        assert!(r.is_err(), "expected error from unreachable host");
        // Allow up to 2s slack for CI noise; absent the timeout this would
        // hang for 30-60s of OS TCP retry.
        assert!(
            elapsed < std::time::Duration::from_secs(3),
            "expected fast error, got {elapsed:?}"
        );
        let e = match r {
            Err(e) => e,
            Ok(_) => unreachable!("checked is_err above"),
        };
        // T-1901: accept any fast-fail error category. On hosts where the OS
        // routing table black-holes TEST-NET-1 (192.0.2.0/24, RFC 5737), the
        // connect hits the 1s timeout. On hosts with no route, the connect
        // fast-fails with NetworkUnreachable / HostUnreachable / ECONNREFUSED
        // — a sharper outcome than a timeout. Both are valid "the host is
        // unreachable and we didn't hang for OS TCP retry" outcomes. The real
        // invariant is the `elapsed < 3s` check above.
        let msg = e.to_string();
        let kind = e.kind();
        assert!(
            msg.contains("timeout")
                || kind == std::io::ErrorKind::TimedOut
                || kind == std::io::ErrorKind::NetworkUnreachable
                || kind == std::io::ErrorKind::HostUnreachable
                || kind == std::io::ErrorKind::ConnectionRefused,
            "expected timeout-related or unreachable-host error, got kind={kind:?} msg={msg}"
        );
    }

    /// T-2354: `call_with_timeout` errors bounded when the server ACCEPTS the
    /// connection and reads the request but never writes a response line —
    /// the wedged-record-walk field case. The plain `call` would hang forever.
    #[tokio::test(flavor = "current_thread")]
    async fn call_with_timeout_errors_on_silent_server() {
        let socket_path = test_socket_path();
        let _ = std::fs::remove_file(&socket_path);

        let listener = tokio::net::UnixListener::bind(&socket_path).unwrap();
        let handle = tokio::spawn(async move {
            // Accept, drain the request, then go silent forever.
            if let Ok((stream, _)) = listener.accept().await {
                let mut reader = tokio::io::BufReader::new(stream);
                let mut line = String::new();
                use tokio::io::AsyncBufReadExt;
                let _ = reader.read_line(&mut line).await;
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });

        tokio::time::sleep(std::time::Duration::from_millis(10)).await;

        let mut client = Client::connect(&socket_path).await.unwrap();
        let start = std::time::Instant::now();
        let r = client
            .call_with_timeout(
                "termlink.ping",
                serde_json::json!("t2354"),
                serde_json::json!({}),
                std::time::Duration::from_millis(500),
            )
            .await;
        let elapsed = start.elapsed();
        assert!(r.is_err(), "expected timeout error from silent server");
        assert!(
            elapsed < std::time::Duration::from_secs(3),
            "expected bounded error, got {elapsed:?}"
        );
        let msg = match r {
            Err(e) => e.to_string(),
            Ok(_) => unreachable!("checked is_err above"),
        };
        assert!(
            msg.contains("timeout"),
            "expected timeout in error message, got: {msg}"
        );

        handle.abort();
        let _ = std::fs::remove_file(&socket_path);
    }

    /// T-2354: `call_with_timeout` passes a normal fast response through
    /// unchanged (success path parity with plain `call`).
    #[tokio::test]
    async fn call_with_timeout_passes_through_success() {
        let socket_path = test_socket_path();
        let _ = std::fs::remove_file(&socket_path);

        let listener = tokio::net::UnixListener::bind(&socket_path).unwrap();
        let id = SessionId::generate();
        let mut reg = Registration::new(id, SessionConfig::default(), socket_path.clone());
        reg.state = SessionState::Ready;
        let ctx = SessionContext::new(reg);
        let shared = Arc::new(RwLock::new(ctx));

        let shared_clone = shared.clone();
        let handle = tokio::spawn(async move {
            server::run_accept_loop(listener, shared_clone).await;
        });

        tokio::time::sleep(std::time::Duration::from_millis(10)).await;

        let mut client = Client::connect(&socket_path).await.unwrap();
        let resp = client
            .call_with_timeout(
                "termlink.ping",
                serde_json::json!("t2354-ok"),
                serde_json::json!({}),
                std::time::Duration::from_secs(5),
            )
            .await
            .unwrap();
        assert!(matches!(resp, RpcResponse::Success(_)));

        handle.abort();
        let _ = std::fs::remove_file(&socket_path);
    }

    /// T-2641: `rpc_call_addr_with_timeout` errors bounded when the server
    /// ACCEPTS the connection and drains the request but never writes a
    /// response line (half-open hub). This is the load-bearing test for the
    /// shared bounded convenience: reverting it to plain `rpc_call_addr`
    /// makes the black-hole listener hang the call, tripping the outer guard.
    #[tokio::test(flavor = "current_thread")]
    async fn rpc_call_addr_with_timeout_bounds_a_silent_server() {
        let socket_path = test_socket_path();
        let _ = std::fs::remove_file(&socket_path);

        let listener = tokio::net::UnixListener::bind(&socket_path).unwrap();
        let handle = tokio::spawn(async move {
            // Accept, drain the request line, then go silent forever.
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
        // Outer guard: absent the read bound this hangs forever. Bound the whole
        // test so a regression fails (via the elapsed assertion) instead of
        // wedging the runner.
        let r = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            rpc_call_addr_with_timeout(
                &addr,
                "termlink.ping",
                serde_json::json!({}),
                std::time::Duration::from_millis(500),
            ),
        )
        .await;
        let elapsed = start.elapsed();
        assert!(
            r.is_ok(),
            "outer guard tripped — the RPC hung past 5s (read bound not applied?)"
        );
        let inner = r.unwrap();
        assert!(inner.is_err(), "expected timeout error from silent server");
        assert!(
            elapsed < std::time::Duration::from_secs(3),
            "expected bounded error, got {elapsed:?}"
        );
        let msg = match inner {
            Err(e) => e.to_string(),
            Ok(_) => unreachable!("checked is_err above"),
        };
        assert!(
            msg.contains("timeout"),
            "expected timeout in error message, got: {msg}"
        );

        handle.abort();
        let _ = std::fs::remove_file(&socket_path);
    }

    /// T-2669: the socket-path sibling `rpc_call_with_timeout` carries the same
    /// bound. This is the load-bearing test for the new helper — the whole
    /// reason it exists is that `&Path`-holding MCP handlers had no bounded form
    /// to migrate onto, so if the delegation dropped the bound the sweep would
    /// be cosmetic. Reverting the body to plain `rpc_call` makes the black-hole
    /// listener hang and trips the outer guard.
    #[tokio::test(flavor = "current_thread")]
    async fn rpc_call_with_timeout_bounds_a_silent_server() {
        let socket_path = test_socket_path();
        let _ = std::fs::remove_file(&socket_path);

        let listener = tokio::net::UnixListener::bind(&socket_path).unwrap();
        let handle = tokio::spawn(async move {
            // Accept, drain the request line, then go silent forever.
            if let Ok((stream, _)) = listener.accept().await {
                let mut reader = tokio::io::BufReader::new(stream);
                let mut line = String::new();
                use tokio::io::AsyncBufReadExt;
                let _ = reader.read_line(&mut line).await;
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });

        tokio::time::sleep(std::time::Duration::from_millis(10)).await;

        let start = std::time::Instant::now();
        let r = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            rpc_call_with_timeout(
                &socket_path,
                "termlink.ping",
                serde_json::json!({}),
                std::time::Duration::from_millis(500),
            ),
        )
        .await;
        let elapsed = start.elapsed();
        assert!(
            r.is_ok(),
            "outer guard tripped — the RPC hung past 5s (bound lost in delegation?)"
        );
        let inner = r.unwrap();
        assert!(inner.is_err(), "expected timeout error from silent server");
        assert!(
            elapsed < std::time::Duration::from_secs(3),
            "expected bounded error, got {elapsed:?}"
        );
        let msg = match inner {
            Err(e) => e.to_string(),
            Ok(_) => unreachable!("checked is_err above"),
        };
        assert!(
            msg.contains("timeout"),
            "expected timeout in error message, got: {msg}"
        );

        handle.abort();
        let _ = std::fs::remove_file(&socket_path);
    }

    /// T-2641: `rpc_call_addr_with_timeout` passes a normal fast response
    /// through unchanged (success-path parity with plain `rpc_call_addr`).
    #[tokio::test]
    async fn rpc_call_addr_with_timeout_passes_through_success() {
        let socket_path = test_socket_path();
        let _ = std::fs::remove_file(&socket_path);

        let listener = tokio::net::UnixListener::bind(&socket_path).unwrap();
        let id = SessionId::generate();
        let mut reg = Registration::new(id, SessionConfig::default(), socket_path.clone());
        reg.state = SessionState::Ready;
        let ctx = SessionContext::new(reg);
        let shared = Arc::new(RwLock::new(ctx));

        let shared_clone = shared.clone();
        let handle = tokio::spawn(async move {
            server::run_accept_loop(listener, shared_clone).await;
        });

        tokio::time::sleep(std::time::Duration::from_millis(10)).await;

        let addr = TransportAddr::unix(&socket_path);
        let resp = rpc_call_addr_with_timeout(
            &addr,
            "termlink.ping",
            serde_json::json!({}),
            std::time::Duration::from_secs(5),
        )
        .await
        .unwrap();
        assert!(matches!(resp, RpcResponse::Success(_)));

        handle.abort();
        let _ = std::fs::remove_file(&socket_path);
    }
}
