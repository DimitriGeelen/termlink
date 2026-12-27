pub mod aggregator;
pub mod artifact;
pub mod bypass;
pub mod caller_check;
pub mod channel;
pub mod circuit_breaker;
pub mod cv_index;
pub mod dedupe;
pub mod dispatch_contract;
pub mod governor;
pub mod hub_identity;
pub mod inbox;
pub mod inbox_consumers;
pub mod key_card;
pub mod revocation;
pub mod mail_guard;
pub mod pidfile;
pub mod remote_store;
pub mod retention_sweeper;
pub mod route_cache;
pub mod router;
// T-3033: moved to termlink-session so the session daemon can record through it.
pub use termlink_session::invocation_audit;
pub mod rpc_audit;
pub mod template_cache;
pub mod topic_lint;
pub mod topic_policy;
pub mod trust;
pub mod webhook;
pub mod server;
pub mod supervisor;
pub mod tls;

/// Shared test utilities (crate-internal).
#[cfg(test)]
pub(crate) mod test_util {
    /// Mutex to serialize all tests that modify TERMLINK_RUNTIME_DIR.
    /// Used by both router::tests and server::tests.
    pub static ENV_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
}
