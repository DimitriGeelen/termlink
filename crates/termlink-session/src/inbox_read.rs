//! T-3700 (arc-011 P-12, AL-30, operator ruling E 2026-11-19): the bytes an inbox reader signs.
//!
//! A sidecar names itself on every read and claim of its inbox and signs these bytes with its key-card
//! key; the hub checks them (`termlink_hub::inbox_consumers`). The domain prefix keeps a read proof from
//! ever verifying as a post signature; the hub id keeps it from being replayed on another hub.

/// Domain prefix of the read-proof bytes.
pub const READ_DOMAIN: &str = "termlink-inbox-read/v1";

/// The bytes signed for one read (`method` = `channel.subscribe` with the cursor, or `channel.claim` with the
/// offset).
pub fn read_sign_bytes(hub_id: &str, topic: &str, method: &str, position: u64, ts_ms: i64, agent: &str, instance: &str) -> Vec<u8> {
    format!("{READ_DOMAIN}\n{hub_id}\n{topic}\n{method}\n{position}\n{ts_ms}\n{agent}\n{instance}").into_bytes()
}

/// T-3916: the `params.read_proof` object for one read or claim, signed by `identity` over
/// [`read_sign_bytes`]. `position` must be the `cursor` (subscribe) or `offset` (claim) sent in the same
/// request, and `hub_id` the id the hub being read states; the hub recomputes the bytes from its own values.
#[allow(clippy::too_many_arguments)]
pub fn read_proof(
    identity: &crate::agent_identity::Identity,
    hub_id: &str,
    topic: &str,
    method: &str,
    position: u64,
    ts_ms: i64,
    agent: &str,
    instance: &str,
) -> serde_json::Value {
    let bytes = read_sign_bytes(hub_id, topic, method, position, ts_ms, agent, instance);
    serde_json::json!({
        "agent": agent,
        "instance": instance,
        "ts_ms": ts_ms,
        "signer_pk": identity.public_key_hex(),
        "sig": identity.sign_hex(&bytes),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_identity::Identity;

    #[test]
    fn t3916_read_proof_signs_the_read_bytes_and_nothing_else() {
        let id = Identity::generate();
        let p = read_proof(&id, "aaaaaaaaaaaaaaaa", "inbox:aaaaaaaaaaaaaaaa/fx-a", "channel.subscribe", 7, 1_800_000_000_000, "fx-a", "i1");
        assert_eq!(p["agent"], "fx-a");
        assert_eq!(p["instance"], "i1");
        assert_eq!(p["ts_ms"], 1_800_000_000_000i64);
        assert_eq!(p["signer_pk"], id.public_key_hex());
        let good = read_sign_bytes("aaaaaaaaaaaaaaaa", "inbox:aaaaaaaaaaaaaaaa/fx-a", "channel.subscribe", 7, 1_800_000_000_000, "fx-a", "i1");
        assert_eq!(p["sig"], id.sign_hex(&good));
        // a different position, method or hub gives different bytes, so the same proof cannot be reused
        for other in [
            read_sign_bytes("aaaaaaaaaaaaaaaa", "inbox:aaaaaaaaaaaaaaaa/fx-a", "channel.subscribe", 8, 1_800_000_000_000, "fx-a", "i1"),
            read_sign_bytes("aaaaaaaaaaaaaaaa", "inbox:aaaaaaaaaaaaaaaa/fx-a", "channel.claim", 7, 1_800_000_000_000, "fx-a", "i1"),
            read_sign_bytes("bbbbbbbbbbbbbbbb", "inbox:aaaaaaaaaaaaaaaa/fx-a", "channel.subscribe", 7, 1_800_000_000_000, "fx-a", "i1"),
        ] {
            assert_ne!(p["sig"], id.sign_hex(&other));
        }
    }
}
