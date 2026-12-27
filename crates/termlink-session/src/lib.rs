pub mod agent_identity;
pub mod ansi;
pub mod artifact;
pub mod auth;
pub mod known_peers;
pub mod endpoint;
pub mod identity;
pub mod identity_dir;
pub mod discovery;
pub mod lifecycle;
pub mod liveness;
pub mod registration;
pub mod manager;
pub mod ack_retry;
pub mod assignment;
pub mod bus_client;
pub mod child_env;
pub mod claim_client;
pub mod main_lease;
pub mod test_seam;
pub mod caller_sig;
pub mod client;
pub mod codec;
pub mod offline_queue;
pub mod data_server;
pub mod events;
pub mod executor;
pub mod founding_log;
pub mod fleet_presence;
pub mod governance_subscriber;
pub mod handler;
pub mod hub_capabilities;
pub mod audit_append;
pub mod event_log;
pub mod inbox_channel;
pub mod inbox_read;
pub mod input_meter;
pub mod procinfo;
pub mod invocation_audit;
pub mod pty;
pub mod scrollback;
pub mod server;
pub mod signed_state;
pub mod tmux_server;
pub mod tofu;
pub mod transport;
pub mod ws_consumer;

pub use identity::SessionId;
pub use lifecycle::SessionState;
pub use registration::Registration;
pub use manager::{Session, SessionError};

// T-2031: arc-parallel-substrate Slice 3 — claim client surface.
// T-2037: Slice 4 adds `channel_claims` (read-only listing).
// T-2039: Slice 6 adds `channel_claims_summary` (aggregate observability).
pub use claim_client::{
    channel_claim, channel_claims, channel_claims_summary, channel_release, channel_renew,
    ClaimError, ClaimSummary, ClaimsAggregate, LeasedClaim, ReleaseSummary,
};

/// Shared test utilities (crate-internal).
#[cfg(test)]
pub(crate) mod test_util {
    /// Serialize PTY-allocating tests to prevent device exhaustion under parallel load.
    /// macOS `openpty()` returns ENXIO when too many PTY devices are allocated concurrently.
    pub static PTY_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
}
