//! T-2031 (arc-parallel-substrate Slice 3) — client-side ergonomic surface for
//! the `channel.claim` / `channel.release` / `channel.renew` JSON-RPC verbs
//! shipped in Slices 1 + 2 (T-2029, T-2030).
//!
//! Two layers:
//!
//! 1. **Low-level wrappers** ([`channel_claim`], [`channel_release`],
//!    [`channel_renew`]) — single-shot async functions that issue one RPC and
//!    map hub errors into a typed [`ClaimError`]. Intentionally NOT
//!    offline-queued: a delayed claim is meaningless (the offset may already
//!    be released to another worker by the time the queued post drains).
//!    Transport failure surfaces as [`ClaimError::Transport`] — callers decide
//!    whether to retry, fall back, or fail the slice.
//!
//! 2. **High-level RAII** ([`LeasedClaim`]) — wraps a successful claim with an
//!    auto-renew background task and Drop-fires-nack semantics. Drop is the
//!    sharp edge: when a worker panics or is killed before `ack()`/`nack()`,
//!    Drop aborts the renew task and fires fire-and-forget
//!    `release(ack=false)` so the slot reopens fast instead of waiting for
//!    `claimed_until` to lapse + the next claimant's lazy-evict pass.
//!
//! ADR: `docs/architecture/parallel-execution-substrate.md` §4.2 (lease-with-
//! renewal + lazy expiry) and §6 manifest (Slice 3).

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::task::JoinHandle;

use termlink_protocol::control::{error_code, method};
use termlink_protocol::jsonrpc::RpcResponse;
use termlink_protocol::transport::TransportAddr;

use crate::client::{rpc_call_addr, Client, ClientError};

/// Successful response shape for `channel.claim` and `channel.renew`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimSummary {
    pub claim_id: String,
    pub topic: String,
    pub offset: u64,
    pub claimer: String,
    pub claimed_at: i64,
    pub claimed_until: i64,
}

/// Successful response shape for `channel.release`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseSummary {
    pub claim_id: String,
    pub topic: String,
    pub offset: u64,
    pub ack: bool,
}

/// T-2044 (arc-parallel-substrate Slice 11) — successful response shape for
/// `channel.force_release`. Distinct from [`ReleaseSummary`] in that the
/// operator-Tier-0 path echoes the original claimer (`forced_from`) and the
/// audit reason (`forced_reason`) instead of the `ack` flag — force-release
/// has `ack=false` semantics by definition (cursor untouched), so the
/// `ack` field would always be `false` and is dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForceReleaseSummary {
    pub claim_id: String,
    pub topic: String,
    pub offset: u64,
    pub forced_from: Option<String>,
    pub forced_reason: Option<String>,
}

/// T-2046 (T-2021 GO, arc-parallel-substrate primitive #3) — successful
/// response shape for `channel.transfer_claim`. Distinct from
/// [`ReleaseSummary`] / [`ForceReleaseSummary`] in that transfer is an
/// ownership transition, not a release — the claim_id stays live, the
/// lease timestamps survive, and the response names both endpoints of
/// the handoff. `reason` is operator-supplied audit metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferSummary {
    pub claim_id: String,
    pub topic: String,
    pub offset: u64,
    pub from_owner: String,
    pub to_owner: String,
    pub claimed_at: i64,
    pub claimed_until: i64,
    pub reason: Option<String>,
}

/// T-2039 (arc-parallel-substrate Slice 6) — aggregate claim state for a
/// topic from `channel.claims_summary`. Distinct from the per-claim
/// [`ClaimSummary`] (which mirrors `ClaimInfo`); this is the "how busy /
/// is anything stuck?" view.
///
/// `active_count + expired_count` is the total rows currently in the
/// `claims` table for this topic (which may be less than the total claims
/// ever — expired rows are lazy-reaped on next claim attempt for the same
/// `(topic, offset)`). All three `*_ms` fields are `None` iff
/// `active_count == 0`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimsAggregate {
    pub topic: String,
    pub active_count: u64,
    pub expired_count: u64,
    pub oldest_active_at_ms: Option<i64>,
    pub oldest_active_age_ms: Option<i64>,
    pub next_active_expiry_ms: Option<i64>,
    /// T-2709: unix-ms of the most recent lapsed lease, or `None` when there
    /// are no expired rows. Also `None` when talking to a hub predating
    /// T-2709 — such a hub simply omits the field, and "absent" must be read
    /// as "no recent expiry known", never as "stuck". Defaulting the other way
    /// would make every topic on an older hub report stuck at once.
    pub newest_expired_at_ms: Option<i64>,
}

/// Typed view of the four claim-specific JSON-RPC error codes plus the two
/// catch-all classes (transport/protocol). The variants mirror the codes
/// defined in `termlink_protocol::control::error_code`:
///
/// | Code   | Variant       | Cause                                                |
/// |--------|---------------|------------------------------------------------------|
/// | -32015 | `Conflict`    | offset already claimed by another worker             |
/// | -32016 | `NotFound`    | claim_id never existed, was released, or lazy-evicted|
/// | -32017 | `NotOwned`    | caller is not the original claimer                   |
/// | -32018 | `Expired`     | claimed_until has lapsed (renew refused)             |
#[derive(Debug, thiserror::Error)]
pub enum ClaimError {
    #[error("offset {offset} of topic {topic:?} is already claimed by another worker")]
    Conflict { topic: String, offset: u64 },

    #[error("claim {claim_id:?} not found (never existed, released, or expired)")]
    NotFound { claim_id: String },

    #[error("claim {claim_id:?} is held by another claimer")]
    NotOwned { claim_id: String },

    #[error("claim {claim_id:?} has expired — renew refused")]
    Expired { claim_id: String },

    #[error("hub error: code={code} message={message}")]
    Hub { code: i64, message: String },

    #[error("transport: {0}")]
    Transport(#[from] ClientError),

    #[error("protocol: {0}")]
    Protocol(String),
}

/// T-3652: one RPC, with an optional `hub.auth` handshake on the same connection.
///
/// Before T-3652 every wrapper here used plain `rpc_call_addr`, which never
/// authenticates. That is fine on the local unix socket (the hub grants a
/// same-uid peer Execute at accept time) but over TCP the connection starts with
/// no scope, so `channel claim --hub host:port` got -32009 "Authentication
/// required" while list/post/subscribe (which go through the CLI's authed
/// funnel) worked. A refused `hub.auth` is returned as the RPC response so the
/// caller's parser maps it to `ClaimError::Hub { code, message }` with the hub's
/// own code; the token never appears in any error text.
async fn call(
    addr: &TransportAddr,
    auth: Option<&str>,
    rpc_method: &str,
    params: Value,
) -> Result<RpcResponse, ClientError> {
    let Some(token) = auth else {
        return rpc_call_addr(addr, rpc_method, params).await;
    };
    let mut c = Client::connect_addr(addr).await?;
    let auth_resp = c
        .call(method::HUB_AUTH, json!("claim-auth"), json!({ "token": token }))
        .await?;
    if matches!(auth_resp, RpcResponse::Error(_)) {
        return Ok(auth_resp);
    }
    c.call(rpc_method, json!("cli-1"), params).await
}

/// Issue a single `channel.claim` RPC. Direct call — never queued.
pub async fn channel_claim(
    addr: &TransportAddr,
    topic: &str,
    offset: u64,
    claimer: &str,
    ttl_ms: u32,
) -> Result<ClaimSummary, ClaimError> {
    channel_claim_authed(addr, None, topic, offset, claimer, ttl_ms).await
}

/// T-3652: [`channel_claim`] that presents `auth` in `hub.auth` first. Pass `Some(token)` for
/// a TCP hub (a TCP connection starts with no scope, so without it the hub answers
/// -32009); `None` keeps the unix-socket behaviour (peer-uid trust, no handshake).
pub async fn channel_claim_authed(
    addr: &TransportAddr,
    auth: Option<&str>,
    topic: &str,
    offset: u64,
    claimer: &str,
    ttl_ms: u32,
) -> Result<ClaimSummary, ClaimError> {
    channel_claim_authed_proof(addr, auth, topic, offset, claimer, ttl_ms, None).await
}

/// T-3916: the params of one `channel.claim`. Without a proof they are exactly the four fields the
/// hub has always received; a proof is added as `read_proof` (the hub's `inbox_consumers::PROOF_FIELD`).
pub fn claim_params(topic: &str, offset: u64, claimer: &str, ttl_ms: u32, read_proof: Option<serde_json::Value>) -> serde_json::Value {
    let mut params = json!({
        "topic": topic,
        "offset": offset,
        "claimer": claimer,
        "ttl_ms": ttl_ms,
    });
    if let (Some(p), Some(obj)) = (read_proof, params.as_object_mut()) {
        obj.insert("read_proof".to_string(), p);
    }
    params
}

/// T-3916: [`channel_claim_authed`] that can carry a signed read proof (see
/// [`crate::inbox_read::read_proof`]), so the hub records the claimer of an inbox as a proven consumer.
pub async fn channel_claim_authed_proof(
    addr: &TransportAddr,
    auth: Option<&str>,
    topic: &str,
    offset: u64,
    claimer: &str,
    ttl_ms: u32,
    read_proof: Option<serde_json::Value>,
) -> Result<ClaimSummary, ClaimError> {
    let resp = call(addr, auth, method::CHANNEL_CLAIM, claim_params(topic, offset, claimer, ttl_ms, read_proof)).await?;
    parse_claim_response(resp)
}

/// Issue a single `channel.renew` RPC. Direct call — never queued.
pub async fn channel_renew(
    addr: &TransportAddr,
    claim_id: &str,
    claimer: &str,
    additional_ttl_ms: u32,
) -> Result<ClaimSummary, ClaimError> {
    channel_renew_authed(addr, None, claim_id, claimer, additional_ttl_ms).await
}

/// T-3652: [`channel_renew`] that presents `auth` in `hub.auth` first. Pass `Some(token)` for
/// a TCP hub (a TCP connection starts with no scope, so without it the hub answers
/// -32009); `None` keeps the unix-socket behaviour (peer-uid trust, no handshake).
pub async fn channel_renew_authed(
    addr: &TransportAddr,
    auth: Option<&str>,
    claim_id: &str,
    claimer: &str,
    additional_ttl_ms: u32,
) -> Result<ClaimSummary, ClaimError> {
    let params = json!({
        "claim_id": claim_id,
        "claimer": claimer,
        "additional_ttl_ms": additional_ttl_ms,
    });
    let resp = call(addr, auth, method::CHANNEL_RENEW, params).await?;
    parse_claim_response(resp)
}

/// Issue a single `channel.release` RPC. Direct call — never queued.
pub async fn channel_release(
    addr: &TransportAddr,
    claim_id: &str,
    claimer: &str,
    ack: bool,
) -> Result<ReleaseSummary, ClaimError> {
    channel_release_authed(addr, None, claim_id, claimer, ack).await
}

/// T-3652: [`channel_release`] that presents `auth` in `hub.auth` first. Pass `Some(token)` for
/// a TCP hub (a TCP connection starts with no scope, so without it the hub answers
/// -32009); `None` keeps the unix-socket behaviour (peer-uid trust, no handshake).
pub async fn channel_release_authed(
    addr: &TransportAddr,
    auth: Option<&str>,
    claim_id: &str,
    claimer: &str,
    ack: bool,
) -> Result<ReleaseSummary, ClaimError> {
    let params = json!({
        "claim_id": claim_id,
        "claimer": claimer,
        "ack": ack,
    });
    let resp = call(addr, auth, method::CHANNEL_RELEASE, params).await?;
    parse_release_response(resp)
}

/// T-2044 (arc-parallel-substrate Slice 11): issue a `channel.force_release`
/// RPC. Direct call — never queued. Bypasses the `claimed_by == claimer`
/// ownership check that `channel_release` enforces; for situations where
/// an operator must clear a stuck claim faster than the natural TTL expiry.
/// Semantics match `release(ack=false)` (cursor unchanged, slot freed).
/// `reason` is operator-supplied audit metadata, echoed in the response.
pub async fn channel_force_release(
    addr: &TransportAddr,
    claim_id: &str,
    reason: Option<&str>,
) -> Result<ForceReleaseSummary, ClaimError> {
    channel_force_release_authed(addr, None, claim_id, reason).await
}

/// T-3652: [`channel_force_release`] that presents `auth` in `hub.auth` first. Pass `Some(token)` for
/// a TCP hub (a TCP connection starts with no scope, so without it the hub answers
/// -32009); `None` keeps the unix-socket behaviour (peer-uid trust, no handshake).
pub async fn channel_force_release_authed(
    addr: &TransportAddr,
    auth: Option<&str>,
    claim_id: &str,
    reason: Option<&str>,
) -> Result<ForceReleaseSummary, ClaimError> {
    let mut params = json!({ "claim_id": claim_id });
    if let Some(r) = reason {
        params["reason"] = json!(r);
    }
    let resp = call(addr, auth, method::CHANNEL_FORCE_RELEASE, params).await?;
    parse_force_release_response(resp)
}

/// T-2046 (T-2021 GO, arc-parallel-substrate primitive #3): issue a
/// `channel.transfer_claim` RPC. Cooperative + owner-checked: `by` must
/// equal the row's current `claimed_by` (returns `ClaimError::Hub
/// {code: -32017, ..}` otherwise). Distinct from `channel_force_release`
/// which bypasses ownership.
///
/// Lease timestamps survive the transfer — only `claimed_by` mutates.
/// `reason` is operator-supplied audit metadata, echoed verbatim in the
/// response but not persisted in the claims table.
pub async fn channel_transfer_claim(
    addr: &TransportAddr,
    claim_id: &str,
    to_owner: &str,
    by: &str,
    reason: Option<&str>,
) -> Result<TransferSummary, ClaimError> {
    channel_transfer_claim_authed(addr, None, claim_id, to_owner, by, reason).await
}

/// T-3652: [`channel_transfer_claim`] that presents `auth` in `hub.auth` first. Pass `Some(token)` for
/// a TCP hub (a TCP connection starts with no scope, so without it the hub answers
/// -32009); `None` keeps the unix-socket behaviour (peer-uid trust, no handshake).
pub async fn channel_transfer_claim_authed(
    addr: &TransportAddr,
    auth: Option<&str>,
    claim_id: &str,
    to_owner: &str,
    by: &str,
    reason: Option<&str>,
) -> Result<TransferSummary, ClaimError> {
    let mut params = json!({
        "claim_id": claim_id,
        "to_owner": to_owner,
        "by": by,
    });
    if let Some(r) = reason {
        params["reason"] = json!(r);
    }
    let resp = call(addr, auth, method::CHANNEL_TRANSFER_CLAIM, params).await?;
    parse_transfer_response(resp)
}

/// T-2037 (arc-parallel-substrate Slice 4): list current claim rows for
/// `topic`. Read-only introspection — answers "what is currently
/// claimed?" without forcing the caller to attempt a `channel.claim`.
///
/// When `include_expired=false` (the typical operator path), rows whose
/// `claimed_until` is in the past are filtered out so the response
/// reflects only live leases. `include_expired=true` is for forensics —
/// e.g. understanding "who held this stuck offset before it expired?".
///
/// Returns an empty vec when the topic exists but has no claims; returns
/// `ClaimError::Hub { code: -32013, .. }` when the topic was never
/// registered (matches `channel.claim`'s discoverability contract).
pub async fn channel_claims(
    addr: &TransportAddr,
    topic: &str,
    include_expired: bool,
) -> Result<Vec<ClaimSummary>, ClaimError> {
    channel_claims_authed(addr, None, topic, include_expired).await
}

/// T-3652: [`channel_claims`] that presents `auth` in `hub.auth` first. Pass `Some(token)` for
/// a TCP hub (a TCP connection starts with no scope, so without it the hub answers
/// -32009); `None` keeps the unix-socket behaviour (peer-uid trust, no handshake).
pub async fn channel_claims_authed(
    addr: &TransportAddr,
    auth: Option<&str>,
    topic: &str,
    include_expired: bool,
) -> Result<Vec<ClaimSummary>, ClaimError> {
    let params = json!({
        "topic": topic,
        "include_expired": include_expired,
    });
    let resp = call(addr, auth, method::CHANNEL_CLAIMS, params).await?;
    parse_claims_response(resp, topic)
}

/// T-2039 (arc-parallel-substrate Slice 6): aggregate claim state for
/// `topic` via `channel.claims_summary`. Read-only observability companion
/// to [`channel_claims`]: answers "how many claims are active vs lapsed,
/// what's the longest-held one, when's the next free slot?" with one
/// round-trip and no per-row transfer cost.
///
/// Returns `ClaimError::Hub { code: -32013, .. }` when the topic was never
/// registered (matches `channel.claims`'s discoverability contract);
/// returns a [`ClaimsAggregate`] with zero counts and `None` markers when
/// the topic exists but has no claim rows.
pub async fn channel_claims_summary(
    addr: &TransportAddr,
    topic: &str,
) -> Result<ClaimsAggregate, ClaimError> {
    channel_claims_summary_authed(addr, None, topic).await
}

/// T-3652: [`channel_claims_summary`] that presents `auth` in `hub.auth` first. Pass `Some(token)` for
/// a TCP hub (a TCP connection starts with no scope, so without it the hub answers
/// -32009); `None` keeps the unix-socket behaviour (peer-uid trust, no handshake).
pub async fn channel_claims_summary_authed(
    addr: &TransportAddr,
    auth: Option<&str>,
    topic: &str,
) -> Result<ClaimsAggregate, ClaimError> {
    let params = json!({ "topic": topic });
    let resp = call(addr, auth, method::CHANNEL_CLAIMS_SUMMARY, params).await?;
    parse_claims_summary_response(resp, topic)
}

fn parse_claim_response(resp: RpcResponse) -> Result<ClaimSummary, ClaimError> {
    match resp {
        RpcResponse::Success(ok) => {
            let r = &ok.result;
            let claim_id = field_str(r, "claim_id")?;
            let topic = field_str(r, "topic")?;
            let offset = field_u64(r, "offset")?;
            let claimer = field_str(r, "claimer")?;
            let claimed_at = field_i64(r, "claimed_at")?;
            let claimed_until = field_i64(r, "claimed_until")?;
            Ok(ClaimSummary {
                claim_id,
                topic,
                offset,
                claimer,
                claimed_at,
                claimed_until,
            })
        }
        RpcResponse::Error(e) => Err(map_hub_error(e.error.code, e.error.message, e.error.data)),
    }
}

fn parse_release_response(resp: RpcResponse) -> Result<ReleaseSummary, ClaimError> {
    match resp {
        RpcResponse::Success(ok) => {
            let r = &ok.result;
            let claim_id = field_str(r, "claim_id")?;
            let topic = field_str(r, "topic")?;
            let offset = field_u64(r, "offset")?;
            let ack = r
                .get("ack")
                .and_then(|v| v.as_bool())
                .ok_or_else(|| ClaimError::Protocol("missing ack".into()))?;
            Ok(ReleaseSummary {
                claim_id,
                topic,
                offset,
                ack,
            })
        }
        RpcResponse::Error(e) => Err(map_hub_error(e.error.code, e.error.message, e.error.data)),
    }
}

fn parse_force_release_response(
    resp: RpcResponse,
) -> Result<ForceReleaseSummary, ClaimError> {
    match resp {
        RpcResponse::Success(ok) => {
            let r = &ok.result;
            let claim_id = field_str(r, "claim_id")?;
            let topic = field_str(r, "topic")?;
            let offset = field_u64(r, "offset")?;
            let forced_from = r
                .get("forced_from")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let forced_reason = r
                .get("forced_reason")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            Ok(ForceReleaseSummary {
                claim_id,
                topic,
                offset,
                forced_from,
                forced_reason,
            })
        }
        RpcResponse::Error(e) => Err(map_hub_error(e.error.code, e.error.message, e.error.data)),
    }
}

fn parse_transfer_response(
    resp: RpcResponse,
) -> Result<TransferSummary, ClaimError> {
    match resp {
        RpcResponse::Success(ok) => {
            let r = &ok.result;
            let claim_id = field_str(r, "claim_id")?;
            let topic = field_str(r, "topic")?;
            let offset = field_u64(r, "offset")?;
            let from_owner = field_str(r, "from_owner")?;
            let to_owner = field_str(r, "to_owner")?;
            let claimed_at = r
                .get("claimed_at")
                .and_then(|v| v.as_i64())
                .unwrap_or_default();
            let claimed_until = r
                .get("claimed_until")
                .and_then(|v| v.as_i64())
                .unwrap_or_default();
            let reason = r
                .get("reason")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            Ok(TransferSummary {
                claim_id,
                topic,
                offset,
                from_owner,
                to_owner,
                claimed_at,
                claimed_until,
                reason,
            })
        }
        RpcResponse::Error(e) => Err(map_hub_error(e.error.code, e.error.message, e.error.data)),
    }
}

fn parse_claims_response(
    resp: RpcResponse,
    topic_hint: &str,
) -> Result<Vec<ClaimSummary>, ClaimError> {
    match resp {
        RpcResponse::Success(ok) => {
            let r = &ok.result;
            let arr = r
                .get("claims")
                .and_then(|v| v.as_array())
                .ok_or_else(|| ClaimError::Protocol("missing 'claims' array field".into()))?;
            let mut out = Vec::with_capacity(arr.len());
            for c in arr {
                let claim_id = field_str(c, "claim_id")?;
                let offset = field_u64(c, "offset")?;
                let claimer = field_str(c, "claimer")?;
                let claimed_at = field_i64(c, "claimed_at")?;
                let claimed_until = field_i64(c, "claimed_until")?;
                out.push(ClaimSummary {
                    claim_id,
                    topic: topic_hint.to_string(),
                    offset,
                    claimer,
                    claimed_at,
                    claimed_until,
                });
            }
            Ok(out)
        }
        RpcResponse::Error(e) => Err(map_hub_error(e.error.code, e.error.message, e.error.data)),
    }
}

fn parse_claims_summary_response(
    resp: RpcResponse,
    topic_hint: &str,
) -> Result<ClaimsAggregate, ClaimError> {
    match resp {
        RpcResponse::Success(ok) => {
            let r = &ok.result;
            let active_count = field_u64(r, "active_count")?;
            let expired_count = field_u64(r, "expired_count")?;
            let oldest_active_at_ms = opt_i64(r, "oldest_active_at_ms");
            let oldest_active_age_ms = opt_i64(r, "oldest_active_age_ms");
            let next_active_expiry_ms = opt_i64(r, "next_active_expiry_ms");
            // Absent on pre-T-2709 hubs — `opt_i64` yields None, which the
            // stuck predicate reads as "no recent expiry" (never as stuck).
            let newest_expired_at_ms = opt_i64(r, "newest_expired_at_ms");
            Ok(ClaimsAggregate {
                topic: topic_hint.to_string(),
                active_count,
                expired_count,
                oldest_active_at_ms,
                oldest_active_age_ms,
                next_active_expiry_ms,
                newest_expired_at_ms,
            })
        }
        RpcResponse::Error(e) => Err(map_hub_error(e.error.code, e.error.message, e.error.data)),
    }
}

fn opt_i64(v: &Value, k: &str) -> Option<i64> {
    v.get(k).and_then(|x| {
        if x.is_null() {
            None
        } else {
            x.as_i64()
        }
    })
}

fn map_hub_error(code: i64, message: String, data: Option<Value>) -> ClaimError {
    let data_str = |k: &str| -> Option<String> {
        data.as_ref()
            .and_then(|d| d.get(k))
            .and_then(|v| v.as_str().map(String::from))
    };
    let data_u64 = |k: &str| -> Option<u64> {
        data.as_ref().and_then(|d| d.get(k)).and_then(|v| v.as_u64())
    };
    match code {
        c if c == error_code::CLAIM_CONFLICT => ClaimError::Conflict {
            topic: data_str("topic").unwrap_or_default(),
            offset: data_u64("offset").unwrap_or(0),
        },
        c if c == error_code::CLAIM_NOT_FOUND => ClaimError::NotFound {
            claim_id: data_str("claim_id").unwrap_or_default(),
        },
        c if c == error_code::CLAIM_NOT_OWNED => ClaimError::NotOwned {
            claim_id: data_str("claim_id").unwrap_or_default(),
        },
        c if c == error_code::CLAIM_EXPIRED => ClaimError::Expired {
            claim_id: data_str("claim_id").unwrap_or_default(),
        },
        _ => ClaimError::Hub { code, message },
    }
}

fn field_str(v: &Value, k: &str) -> Result<String, ClaimError> {
    v.get(k)
        .and_then(|x| x.as_str())
        .map(String::from)
        .ok_or_else(|| ClaimError::Protocol(format!("missing '{k}' string field")))
}

fn field_i64(v: &Value, k: &str) -> Result<i64, ClaimError> {
    v.get(k)
        .and_then(|x| x.as_i64())
        .ok_or_else(|| ClaimError::Protocol(format!("missing '{k}' i64 field")))
}

fn field_u64(v: &Value, k: &str) -> Result<u64, ClaimError> {
    v.get(k)
        .and_then(|x| x.as_u64())
        .ok_or_else(|| ClaimError::Protocol(format!("missing '{k}' u64 field")))
}

/// RAII handle wrapping a successful claim with auto-renew + drop-fires-nack.
///
/// The renew background task wakes at `ttl_ms / 2` cadence and issues
/// `channel.renew` with `additional_ttl_ms = ttl_ms`. The latest
/// `claimed_until` is published into a shared atomic so callers can observe
/// the moving deadline.
///
/// Lifecycle:
/// - [`LeasedClaim::ack`] → release(ack=true), aborts renew task, advances cursor.
/// - [`LeasedClaim::nack`] → release(ack=false), aborts renew task, frees slot.
/// - Drop without ack/nack → aborts renew task, spawns fire-and-forget
///   release(ack=false). If no tokio runtime is current, the release is
///   skipped (Drop never panics) and the slot will be lazy-evicted by the
///   next claimant after `claimed_until`.
pub struct LeasedClaim {
    addr: TransportAddr,
    claim_id: String,
    topic: String,
    offset: u64,
    claimer: String,
    claimed_at: i64,
    claimed_until: Arc<AtomicI64>,
    renew_handle: Option<JoinHandle<()>>,
    consumed: bool,
}

impl LeasedClaim {
    /// Acquire a claim and start the auto-renew background task.
    pub async fn acquire(
        addr: TransportAddr,
        topic: &str,
        offset: u64,
        claimer: &str,
        ttl_ms: u32,
    ) -> Result<Self, ClaimError> {
        let summary = channel_claim(&addr, topic, offset, claimer, ttl_ms).await?;
        let claimed_until = Arc::new(AtomicI64::new(summary.claimed_until));
        let renew_handle = spawn_renew_task(
            addr.clone(),
            summary.claim_id.clone(),
            claimer.to_string(),
            ttl_ms,
            claimed_until.clone(),
        );
        Ok(Self {
            addr,
            claim_id: summary.claim_id,
            topic: summary.topic,
            offset: summary.offset,
            claimer: summary.claimer,
            claimed_at: summary.claimed_at,
            claimed_until,
            renew_handle: Some(renew_handle),
            consumed: false,
        })
    }

    pub fn claim_id(&self) -> &str {
        &self.claim_id
    }

    pub fn topic(&self) -> &str {
        &self.topic
    }

    pub fn offset(&self) -> u64 {
        self.offset
    }

    pub fn claimer(&self) -> &str {
        &self.claimer
    }

    pub fn claimed_at(&self) -> i64 {
        self.claimed_at
    }

    /// Last-known `claimed_until` — moves forward as the renew task succeeds.
    pub fn claimed_until(&self) -> i64 {
        self.claimed_until.load(Ordering::Relaxed)
    }

    /// Consume the claim with `ack=true` (advance claimer's cursor past the offset).
    pub async fn ack(mut self) -> Result<ReleaseSummary, ClaimError> {
        self.consumed = true;
        if let Some(h) = self.renew_handle.take() {
            h.abort();
        }
        channel_release(&self.addr, &self.claim_id, &self.claimer, true).await
    }

    /// Consume the claim with `ack=false` (free the slot without advancing cursor).
    pub async fn nack(mut self) -> Result<ReleaseSummary, ClaimError> {
        self.consumed = true;
        if let Some(h) = self.renew_handle.take() {
            h.abort();
        }
        channel_release(&self.addr, &self.claim_id, &self.claimer, false).await
    }
}

impl Drop for LeasedClaim {
    fn drop(&mut self) {
        if let Some(h) = self.renew_handle.take() {
            h.abort();
        }
        if self.consumed {
            return;
        }
        // Best-effort fire-and-forget nack. If we're outside a tokio runtime
        // (e.g. a sync test or post-runtime shutdown) we silently skip — the
        // slot will be lazy-evicted on next claim attempt for this offset.
        if tokio::runtime::Handle::try_current().is_ok() {
            let addr = self.addr.clone();
            let claim_id = self.claim_id.clone();
            let claimer = self.claimer.clone();
            tokio::spawn(async move {
                let _ = channel_release(&addr, &claim_id, &claimer, false).await;
            });
        }
    }
}

/// T-2575: current wall-clock in epoch-millis (matches the hub's `claimed_until`
/// units). Local helper — a tiny duplicated primitive per the no-cross-crate-share
/// convention for such helpers.
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// T-2575: has the lease deadline passed? A transient renew failure while this is
/// true means the hub-side lease may already have lapsed (the slot can reopen to
/// another worker → double-work), so the failure must escalate from `debug!` to
/// `warn!` — ownership of the offset is now in doubt. While still within the lease
/// (`now_ms < claimed_until`) a transient failure is genuinely transient and stays
/// `debug!`. The boundary is inclusive: at `now_ms == claimed_until` the lease is
/// considered lapsed (the hub's own expiry is `claimed_until <= now`).
fn transient_renew_lease_at_risk(now_ms: i64, claimed_until: i64) -> bool {
    now_ms >= claimed_until
}

fn spawn_renew_task(
    addr: TransportAddr,
    claim_id: String,
    claimer: String,
    ttl_ms: u32,
    claimed_until: Arc<AtomicI64>,
) -> JoinHandle<()> {
    let cadence = Duration::from_millis((ttl_ms as u64 / 2).max(50));
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(cadence).await;
            match channel_renew(&addr, &claim_id, &claimer, ttl_ms).await {
                Ok(summary) => {
                    claimed_until.store(summary.claimed_until, Ordering::Relaxed);
                }
                Err(ClaimError::NotFound { .. })
                | Err(ClaimError::Expired { .. })
                | Err(ClaimError::NotOwned { .. }) => {
                    // Lease is gone — no point continuing to renew.
                    tracing::debug!(
                        claim_id = %claim_id,
                        "renew loop: claim is gone, exiting"
                    );
                    break;
                }
                Err(e) => {
                    // Transport / hub blip — keep trying on the next tick.
                    // T-2575: if the lease deadline has already passed, the
                    // hub may have reopened the slot to another worker — this is
                    // no longer a benign transient, so escalate to warn! (the
                    // holder's ownership is now in doubt), else stay debug!.
                    let until = claimed_until.load(Ordering::Relaxed);
                    let now = now_ms();
                    if transient_renew_lease_at_risk(now, until) {
                        tracing::warn!(
                            claim_id = %claim_id,
                            error = %e,
                            claimed_until = until,
                            now_ms = now,
                            "renew loop: transient renew failure AND lease deadline passed — ownership of this offset is in doubt (the hub may have reopened the slot to another worker); will keep retrying"
                        );
                    } else {
                        tracing::debug!(
                            claim_id = %claim_id,
                            error = %e,
                            "renew loop: transient renew failure, will retry (still within lease)"
                        );
                    }
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    /// T-3916: without a proof the claim params are exactly what the hub has always received.
    #[test]
    fn t3916_claim_params_are_unchanged_without_a_proof_and_carry_it_with_one() {
        let plain = claim_params("inbox:h/a", 3, "w1", 30_000, None);
        assert_eq!(plain, json!({"topic": "inbox:h/a", "offset": 3, "claimer": "w1", "ttl_ms": 30_000}));
        assert_eq!(plain.as_object().unwrap().len(), 4);
        let with = claim_params("inbox:h/a", 3, "w1", 30_000, Some(json!({"agent": "a"})));
        assert_eq!(with["read_proof"], json!({"agent": "a"}));
        assert_eq!(with["offset"], 3);
    }

    use super::*;
    use serde_json::json;
    use termlink_protocol::jsonrpc::{ErrorResponse, Response, RpcError};

    fn success_claim() -> RpcResponse {
        RpcResponse::Success(Response {
            jsonrpc: "2.0".into(),
            id: json!(1),
            result: json!({
                "ok": true,
                "claim_id": "clm-100-foo-0",
                "topic": "T",
                "offset": 0_u64,
                "claimer": "w1",
                "claimed_at": 1000_i64,
                "claimed_until": 31_000_i64,
            }),
        })
    }

    fn err_resp(code: i64, message: &str, data: Option<Value>) -> RpcResponse {
        RpcResponse::Error(ErrorResponse {
            jsonrpc: "2.0".into(),
            id: json!(1),
            error: RpcError {
                code,
                message: message.into(),
                data,
            },
        })
    }

    #[test]
    fn transient_renew_lease_at_risk_boundary() {
        // T-2575 (regression): a transient renew failure escalates to warn! only
        // once the lease deadline has passed. Boundary is inclusive at
        // claimed_until (the hub's own expiry is `claimed_until <= now`).
        // LOAD-BEARING: change `>=` to `>` in transient_renew_lease_at_risk and
        // the `now == claimed_until` case flips, failing this test.
        // Strictly before the deadline → still within lease, not at risk.
        assert!(!transient_renew_lease_at_risk(29_999, 30_000));
        // Exactly at the deadline → lease lapsed, at risk.
        assert!(transient_renew_lease_at_risk(30_000, 30_000));
        // Well past the deadline → at risk.
        assert!(transient_renew_lease_at_risk(45_000, 30_000));
    }

    #[test]
    fn parses_successful_claim() {
        let s = parse_claim_response(success_claim()).expect("parses");
        assert_eq!(s.claim_id, "clm-100-foo-0");
        assert_eq!(s.topic, "T");
        assert_eq!(s.offset, 0);
        assert_eq!(s.claimer, "w1");
        assert_eq!(s.claimed_at, 1000);
        assert_eq!(s.claimed_until, 31_000);
    }

    #[test]
    fn parses_successful_release() {
        let resp = RpcResponse::Success(Response {
            jsonrpc: "2.0".into(),
            id: json!(1),
            result: json!({
                "ok": true,
                "claim_id": "clm-100-foo-0",
                "topic": "T",
                "offset": 0_u64,
                "ack": true,
            }),
        });
        let r = parse_release_response(resp).expect("parses");
        assert_eq!(r.claim_id, "clm-100-foo-0");
        assert!(r.ack);
    }

    #[test]
    fn maps_minus_32015_to_conflict() {
        let resp = err_resp(
            error_code::CLAIM_CONFLICT,
            "taken",
            Some(json!({"topic": "T", "offset": 5_u64})),
        );
        match parse_claim_response(resp) {
            Err(ClaimError::Conflict { topic, offset }) => {
                assert_eq!(topic, "T");
                assert_eq!(offset, 5);
            }
            other => panic!("expected Conflict, got {other:?}"),
        }
    }

    #[test]
    fn maps_minus_32016_to_not_found() {
        let resp = err_resp(
            error_code::CLAIM_NOT_FOUND,
            "gone",
            Some(json!({"claim_id": "clm-X"})),
        );
        match parse_claim_response(resp) {
            Err(ClaimError::NotFound { claim_id }) => assert_eq!(claim_id, "clm-X"),
            other => panic!("expected NotFound, got {other:?}"),
        }
    }

    #[test]
    fn maps_minus_32017_to_not_owned() {
        let resp = err_resp(
            error_code::CLAIM_NOT_OWNED,
            "not yours",
            Some(json!({"claim_id": "clm-Y"})),
        );
        match parse_release_response(resp) {
            Err(ClaimError::NotOwned { claim_id }) => assert_eq!(claim_id, "clm-Y"),
            other => panic!("expected NotOwned, got {other:?}"),
        }
    }

    #[test]
    fn maps_minus_32018_to_expired() {
        let resp = err_resp(
            error_code::CLAIM_EXPIRED,
            "expired",
            Some(json!({"claim_id": "clm-Z"})),
        );
        match parse_claim_response(resp) {
            Err(ClaimError::Expired { claim_id }) => assert_eq!(claim_id, "clm-Z"),
            other => panic!("expected Expired, got {other:?}"),
        }
    }

    #[test]
    fn maps_unknown_code_to_hub() {
        let resp = err_resp(-32099, "weird", None);
        match parse_claim_response(resp) {
            Err(ClaimError::Hub { code, .. }) => assert_eq!(code, -32099),
            other => panic!("expected Hub, got {other:?}"),
        }
    }

    #[test]
    fn malformed_success_surfaces_protocol_error() {
        let resp = RpcResponse::Success(Response {
            jsonrpc: "2.0".into(),
            id: json!(1),
            result: json!({"ok": true}),
        });
        match parse_claim_response(resp) {
            Err(ClaimError::Protocol(_)) => {}
            other => panic!("expected Protocol, got {other:?}"),
        }
    }

    #[test]
    fn release_missing_ack_surfaces_protocol_error() {
        let resp = RpcResponse::Success(Response {
            jsonrpc: "2.0".into(),
            id: json!(1),
            result: json!({
                "ok": true,
                "claim_id": "x",
                "topic": "T",
                "offset": 0_u64,
            }),
        });
        match parse_release_response(resp) {
            Err(ClaimError::Protocol(_)) => {}
            other => panic!("expected Protocol, got {other:?}"),
        }
    }
}
