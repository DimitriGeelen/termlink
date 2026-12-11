//! Sender-assigned sequence numbers per conversation: the receiver's window, the gap wait and `up_to` receipts.
//! T-3362 (arc-011 P-18, B-8; R-59, V-6, DR-12 A; 06a AL-36; specs E-86, E-87, E-88, E-128).
//!
//! A sender numbers its messages per conversation from 1 and never reuses a number. The receiver:
//! * refuses the same (sender, conversation, number) with another digest as an equivocation and keeps the
//!   first copy (FCW-142), and refuses a number below 1 or more than [`WINDOW`] above what it holds;
//! * stores a message that lies beyond a gap at once and holds it from hand-over (FCW-141); after
//!   [`REQUEST_TICKS`] ticks it asks the sender once for the missing numbers, after [`RELEASE_TICKS`] ticks it
//!   releases the held message marked "gap before N" with a needs-attention entry;
//! * reports `up_to`, the highest contiguous number it has durably stored, on its signed STORED receipt,
//!   with the number and the hub offset of the message (the hub record's mapping, R-59.a).
//!
//! There is no separate window state to keep in step with the store (06a CR-6.16 wants them committed
//! together): the stored numbers are read from the stored records themselves, and the hold, the request
//! and the release are lines on the conversation's chain. A crash between two steps leaves a state the
//! next pass reads and continues from.
//!
//! The receiver side is behind a switch (`<store>/seq-window-on`). Off: nothing is refused or held for a
//! number and receipts carry no detail; the sender numbers its messages either way (rollback: "window off;
//! numbers still written").

use crate::store::{ChainLine, LineExtra, Store};
use crate::wire::{self, Msg, Roster};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Switch file in the store dir: present means the receiver's window is on.
pub const ON_FLAG: &str = "seq-window-on";
/// PN-5: a number more than this above what is held is refused.
pub const WINDOW: u64 = 256;
/// One tick of the gap wait (V-6: 10 ticks are 5 minutes).
pub const TICK_MS: u64 = 30_000;
pub const REQUEST_TICKS: u64 = 2;
pub const RELEASE_TICKS: u64 = 10;
/// H-3: a held count above this is reported, never refused.
pub const MAX_HELD_REPORT: u64 = 128;

/// Chain events on the receiver's conversation chain.
pub const SEQ_HELD: &str = "SEQ_HELD";
pub const SEQ_RELEASED: &str = "SEQ_RELEASED";
pub const RESEND_REQUESTED: &str = "RESEND_REQUESTED";
/// Notices to the sender (signed stage records with a detail).
pub const RESEND_REQUEST: &str = "RESEND_REQUEST";
pub const SEQ_REFUSED: &str = "SEQ_REFUSED";
/// Refusal codes.
pub const EQUIVOCATION: &str = "equivocation";
pub const OUT_OF_WINDOW: &str = "out-of-window";
/// Needs-attention kinds.
pub const ATTN_EQUIVOCATION: &str = "seq-equivocation";
pub const ATTN_GAP: &str = "seq-gap";
pub const ATTN_MAX_HELD: &str = "seq-max-held";
/// Store state: the largest number of messages held at one time (H-3, OBS-63).
pub const MAX_HELD_STATE: &str = "seq-max-held";
pub const REQUESTS_STATE: &str = "seq-resend-requests";
pub const EQUIVOCATIONS_STATE: &str = "seq-equivocations";

pub fn on(store: &Store) -> bool {
    store.dir().join(ON_FLAG).exists()
}

/// Tick lengths. A test estate may shorten the tick (`TERMLINK_SIDECAR_TEST_SEQ_TICK_MS`); production never reads it.
pub fn tick_ms(store: &Store) -> u64 {
    if matches!(store.mode(), crate::estate::Mode::Estate(_))
        && let Some(v) = std::env::var("TERMLINK_SIDECAR_TEST_SEQ_TICK_MS").ok().and_then(|v| v.parse::<u64>().ok())
    {
        return v.max(1);
    }
    TICK_MS
}

/// The number space a message belongs to. An agent name the roster binds to a key is the identity, so a
/// key rotation keeps the space (E-86: "rotation keeps the namespace"); a sender the roster does not bind
/// by name is only its key.
pub fn namespace(msg: &Msg, roster: &Roster) -> String {
    if roster.binds(&msg.from_agent) { format!("agent:{}", msg.from_agent) } else { format!("key:{}", msg.from) }
}

/// One stored message of a number space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub n: u64,
    pub digest: String,
    pub msg_id: String,
    /// The signer's fingerprint (the chain line's sender).
    pub sender: String,
}

/// Every message of `ns` this receiver has durably stored in `conv` (its own STORED lines, read back from
/// the records). A record that cannot be read is left out: it cannot vouch for a number.
pub fn stored(store: &Store, lines: &[ChainLine], conv: &str, ns: &str, roster: &Roster) -> Vec<Entry> {
    let mut out = Vec::new();
    for l in lines.iter().filter(|l| l.event == "STORED" && l.peer_ts_ms.is_none()) {
        let Ok((_, payload)) = store.read_record(conv, l.seq, &l.msg_id) else { continue };
        let Ok(m) = wire::parse_payload(&payload) else { continue };
        if m.msg_id != l.msg_id || m.from != l.sender || namespace(&m, roster) != ns {
            continue;
        }
        out.push(Entry { n: m.seq, digest: l.digest.clone(), msg_id: l.msg_id.clone(), sender: l.sender.clone() });
    }
    out
}

/// The highest contiguous number from 1 in `have` (0 when 1 is missing). A legacy number 0 is ignored.
pub fn contiguous(have: &BTreeSet<u64>) -> u64 {
    let mut k = 0;
    while have.contains(&(k + 1)) {
        k += 1;
    }
    k
}

/// `up_to` of the signed receipt (SI-6): the highest contiguous DURABLY STORED number. Numbers of a gap
/// that was given up are not stored and never count here.
pub fn up_to(entries: &[Entry]) -> u64 {
    contiguous(&entries.iter().map(|e| e.n).collect())
}

/// The numbers of `ns` whose gap was given up (released marked): `skip=A-B` words of its SEQ_RELEASED lines.
pub fn skipped(lines: &[ChainLine], entries: &[Entry]) -> BTreeSet<u64> {
    let ids: BTreeSet<&str> = entries.iter().map(|e| e.msg_id.as_str()).collect();
    let mut out = BTreeSet::new();
    for l in lines.iter().filter(|l| l.event == SEQ_RELEASED && l.peer_ts_ms.is_none() && ids.contains(l.msg_id.as_str())) {
        if let Some((a, b)) = l.reason.as_deref().and_then(|r| word(r, "skip")).and_then(range) {
            // bounded by the window: a line cannot make this loop long
            for n in a..=b.min(a.saturating_add(WINDOW)) {
                out.insert(n);
            }
        }
    }
    out
}

/// The number up to which nothing is waited for: stored numbers and given-up gaps together.
pub fn floor(lines: &[ChainLine], entries: &[Entry]) -> u64 {
    let mut have: BTreeSet<u64> = entries.iter().map(|e| e.n).collect();
    have.extend(skipped(lines, entries));
    contiguous(&have)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Check {
    /// May be stored. `beyond_gap`: a number below it is missing, so it is held from hand-over.
    Admit { beyond_gap: bool },
    /// The number is already stored with another digest (FCW-142).
    Equivocation { first_msg_id: String },
    OutOfWindow { floor: u64 },
}

/// AL-36 steps 1 and 2: a check only, nothing is written.
pub fn check(lines: &[ChainLine], entries: &[Entry], n: u64, digest: &str) -> Check {
    if let Some(first) = entries.iter().find(|e| e.n == n && e.digest != digest) {
        return Check::Equivocation { first_msg_id: first.msg_id.clone() };
    }
    let f = floor(lines, entries);
    if n < 1 || n > f.saturating_add(WINDOW) {
        return Check::OutOfWindow { floor: f };
    }
    Check::Admit { beyond_gap: n > f + 1 && !entries.iter().any(|e| e.n == n) }
}

/// `key=value` word of a detail or reason.
pub fn word<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.split(' ').find_map(|w| w.strip_prefix(key)?.strip_prefix('='))
}

/// `A-B` (or `A`) as an inclusive range.
pub fn range(s: &str) -> Option<(u64, u64)> {
    let (a, b) = s.split_once('-').unwrap_or((s, s));
    let (a, b) = (a.parse().ok()?, b.parse().ok()?);
    (a <= b).then_some((a, b))
}

/// Detail of the STORED receipt: the message's number, its offset on the receiver's inbox topic, and `up_to`.
pub fn receipt_detail(n: u64, offset: u64, up_to: u64) -> String {
    format!("n={n} off={offset} up_to={up_to}")
}

fn own_lines<'a>(lines: &'a [ChainLine], event: &'a str, msg_id: &'a str, sender: &'a str) -> impl Iterator<Item = &'a ChainLine> {
    lines.iter().filter(move |l| l.event == event && l.peer_ts_ms.is_none() && l.msg_id == msg_id && l.sender == sender)
}

/// Whether `msg_id` is held from hand-over right now: a SEQ_HELD line and no SEQ_RELEASED after it.
pub fn held(lines: &[ChainLine], msg_id: &str, sender: &str) -> bool {
    own_lines(lines, SEQ_HELD, msg_id, sender).next().is_some() && own_lines(lines, SEQ_RELEASED, msg_id, sender).next().is_none()
}

/// The deliverer's question: with the window on, a held message is not offered (FCW-141).
pub fn blocks_delivery(store: &Store, lines: &[ChainLine], msg_id: &str, sender: &str) -> bool {
    on(store) && held(lines, msg_id, sender)
}

fn bump(store: &Store, name: &str) {
    let n = store.read_state(name).ok().flatten().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(0);
    let _ = store.write_state(name, &(n + 1).to_string());
}

fn count(store: &Store, name: &str) -> u64 {
    store.read_state(name).ok().flatten().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(0)
}

/// Record an equivocation: counted, and a needs-attention entry naming both copies.
pub fn note_equivocation(store: &Store, msg: &Msg, first_msg_id: &str) {
    bump(store, EQUIVOCATIONS_STATE);
    let _ = store.attention_coalesced(
        ATTN_EQUIVOCATION,
        &format!("{}/{}", msg.conv, msg.msg_id),
        &format!(
            "{}/{} from {}: number {} was already stored with other content (message {first_msg_id}); the first is kept, this one is refused",
            msg.conv, msg.msg_id, msg.from, msg.seq
        ),
    );
}

/// After STORED: hold a message that lies beyond a gap. Returns whether it is held. Idempotent.
pub fn hold_if_beyond_gap(store: &Store, msg: &Msg, digest: &str, ns: &str, roster: &Roster) -> Result<bool, String> {
    let lines = store.chain_lines(&msg.conv).map_err(|e| e.to_string())?;
    let entries = stored(store, &lines, &msg.conv, ns, roster);
    let f = floor(&lines, &entries);
    if msg.seq <= f {
        return Ok(false);
    }
    let (id, from) = (msg.msg_id.clone(), msg.from.clone());
    let reason = format!("n={} gap={}-{}", msg.seq, f + 1, first_stored_above(&entries, f).unwrap_or(msg.seq) - 1);
    store
        .append_event_unless(&msg.conv, SEQ_HELD, &msg.msg_id, &msg.from, digest, LineExtra { reason: Some(reason), ..Default::default() }, move |ls| {
            ls.iter().any(|l| l.event == SEQ_HELD && l.peer_ts_ms.is_none() && l.msg_id == id && l.sender == from)
        })
        .map_err(|e| format!("SEQ_HELD not recorded: {e}"))?;
    Ok(true)
}

fn first_stored_above(entries: &[Entry], f: u64) -> Option<u64> {
    entries.iter().map(|e| e.n).filter(|n| *n > f).min()
}

/// What a tick did (for the caller to post notices and for tests).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tick {
    /// Messages released because the gap below them was filled.
    pub filled: Vec<String>,
    /// Messages released marked "gap before N" after the bound.
    pub marked: Vec<String>,
    /// Resend requests to post: (the held message, `gap=A-B`).
    pub requests: Vec<(Msg, String)>,
    pub held_now: u64,
}

/// AL-36 release, once per pass. `now_ms` is compared with the SEQ_HELD lines' own times.
pub fn tick(store: &Store, roster: &Roster, now_ms: u64, tick_ms: u64) -> Tick {
    let mut out = Tick::default();
    for conv in store.conversations() {
        let Ok(lines) = store.chain_lines(&conv) else { continue };
        let holds: Vec<ChainLine> = lines
            .iter()
            .filter(|l| l.event == SEQ_HELD && l.peer_ts_ms.is_none() && held(&lines, &l.msg_id, &l.sender))
            .cloned()
            .collect();
        for h in holds {
            // re-read: an earlier release in this loop may have moved the floor
            let Ok(lines) = store.chain_lines(&conv) else { continue };
            let Some(st) = lines.iter().find(|l| l.event == "STORED" && l.peer_ts_ms.is_none() && l.msg_id == h.msg_id && l.sender == h.sender) else { continue };
            let Ok((_, payload)) = store.read_record(&conv, st.seq, &st.msg_id) else { continue };
            let Ok(msg) = wire::parse_payload(&payload) else { continue };
            let ns = namespace(&msg, roster);
            let entries = stored(store, &lines, &conv, &ns, roster);
            let f = floor(&lines, &entries);
            let release = |why: String| {
                let (id, from) = (h.msg_id.clone(), h.sender.clone());
                store
                    .append_event_unless(&conv, SEQ_RELEASED, &h.msg_id, &h.sender, &h.digest, LineExtra { reason: Some(why), ..Default::default() }, move |ls| {
                        ls.iter().any(|l| l.event == SEQ_RELEASED && l.peer_ts_ms.is_none() && l.msg_id == id && l.sender == from)
                    })
                    .is_ok()
            };
            if msg.seq <= f + 1 {
                // Nothing below it is waited for any more. If that is because a gap below it was
                // given up (and not because the numbers arrived), it carries the mark as well.
                let have: BTreeSet<u64> = entries.iter().map(|e| e.n).collect();
                let behind_given_up = skipped(&lines, &entries).iter().any(|k| *k < msg.seq && !have.contains(k));
                if behind_given_up {
                    if release(format!("gap-before-{}", msg.seq)) {
                        out.marked.push(h.msg_id.clone());
                    }
                } else if release("filled".into()) {
                    out.filled.push(h.msg_id.clone());
                }
                continue;
            }
            let gap_end = first_stored_above(&entries, f).unwrap_or(msg.seq) - 1;
            let gap = format!("{}-{}", f + 1, gap_end);
            let age = now_ms.saturating_sub(h.ts_ms.unwrap_or(now_ms));
            if age >= RELEASE_TICKS * tick_ms {
                // the gap is given up for every message held behind it: `skip` moves the floor
                if release(format!("gap-before-{} skip={gap}", msg.seq)) {
                    let _ = store.attention_coalesced(
                        ATTN_GAP,
                        &format!("{conv}/{ns}/{gap}"),
                        &format!(
                            "{conv}: numbers {gap} from {} never arrived in {} ticks; message {} (number {}) is handed over marked \"gap before {}\"",
                            msg.from, RELEASE_TICKS, msg.msg_id, msg.seq, msg.seq
                        ),
                    );
                    out.marked.push(h.msg_id.clone());
                }
                continue;
            }
            out.held_now += 1;
            if age >= REQUEST_TICKS * tick_ms {
                let reason = format!("gap={gap}");
                let asked = lines.iter().any(|l| l.event == RESEND_REQUESTED && l.peer_ts_ms.is_none() && l.sender == h.sender && l.reason.as_deref() == Some(reason.as_str()));
                if !asked
                    && store
                        .append_event_unless(&conv, RESEND_REQUESTED, &h.msg_id, &h.sender, &h.digest, LineExtra { reason: Some(reason.clone()), ..Default::default() }, |_| false)
                        .is_ok()
                {
                    bump(store, REQUESTS_STATE);
                    out.requests.push((msg, reason));
                }
            }
        }
    }
    let max = count(store, MAX_HELD_STATE);
    if out.held_now > max {
        let _ = store.write_state(MAX_HELD_STATE, &out.held_now.to_string());
        if out.held_now > MAX_HELD_REPORT {
            let _ = store.attention_coalesced(ATTN_MAX_HELD, "max", &format!("{} messages are held behind gaps (H-3 bound {MAX_HELD_REPORT}); reported, nothing refused", out.held_now));
        }
    }
    out
}

/// The mark a released message is shown with, if its gap was given up: `gap before N`.
pub fn mark(lines: &[ChainLine], msg_id: &str, sender: &str) -> Option<String> {
    let r = own_lines(lines, SEQ_RELEASED, msg_id, sender).next()?.reason.clone()?;
    let n = r.split(' ').next()?.strip_prefix("gap-before-")?;
    Some(format!("gap before {n}"))
}

/// Status field `seq_window`.
pub fn status(store: &Store) -> Value {
    let mut held_now = 0u64;
    let mut per_conv: BTreeMap<String, u64> = BTreeMap::new();
    for conv in store.conversations() {
        let Ok(lines) = store.chain_lines(&conv) else { continue };
        let n = lines.iter().filter(|l| l.event == SEQ_HELD && l.peer_ts_ms.is_none() && held(&lines, &l.msg_id, &l.sender)).count() as u64;
        if n > 0 {
            held_now += n;
            per_conv.insert(conv, n);
        }
    }
    json!({
        "on": on(store),
        "window": WINDOW,
        "held": held_now,
        "held_by_conversation": per_conv,
        "max_held": count(store, MAX_HELD_STATE).max(held_now),
        "resend_requests": count(store, REQUESTS_STATE),
        "equivocations": count(store, EQUIVOCATIONS_STATE),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(n: u64, d: &str) -> Entry {
        Entry { n, digest: d.into(), msg_id: format!("m{n}"), sender: "fp".into() }
    }

    fn released(msg_id: &str, reason: &str) -> ChainLine {
        ChainLine {
            conv: "c".into(),
            seq: 0,
            event: SEQ_RELEASED.into(),
            msg_id: msg_id.into(),
            sender: "fp".into(),
            digest: "d".into(),
            prev: String::new(),
            hash: String::new(),
            ts_ms: Some(1),
            peer_ts_ms: None,
            reason: Some(reason.into()),
        }
    }

    #[test]
    fn up_to_is_the_highest_contiguous_stored_number_not_the_highest() {
        assert_eq!(up_to(&[]), 0);
        assert_eq!(up_to(&[e(1, "a")]), 1);
        assert_eq!(up_to(&[e(1, "a"), e(3, "c")]), 1, "E-88: stored 1 and 3 says 1");
        assert_eq!(up_to(&[e(1, "a"), e(2, "b"), e(3, "c"), e(5, "e")]), 3);
        assert_eq!(up_to(&[e(2, "b"), e(3, "c")]), 0, "without number 1 nothing is contiguous");
        assert_eq!(up_to(&[e(0, "z"), e(1, "a"), e(2, "b")]), 2, "a legacy number 0 is ignored");
    }

    #[test]
    fn the_same_number_with_another_digest_is_an_equivocation_and_the_same_digest_is_not() {
        let have = [e(1, "a"), e(2, "b")];
        assert_eq!(check(&[], &have, 2, "OTHER"), Check::Equivocation { first_msg_id: "m2".into() });
        assert_eq!(check(&[], &have, 2, "b"), Check::Admit { beyond_gap: false }, "a re-sent copy");
        assert_eq!(check(&[], &have, 3, "c"), Check::Admit { beyond_gap: false });
    }

    #[test]
    fn numbers_below_one_or_beyond_the_window_are_refused() {
        let have = [e(1, "a")];
        assert_eq!(check(&[], &have, 0, "x"), Check::OutOfWindow { floor: 1 });
        assert_eq!(check(&[], &have, 1 + WINDOW, "x"), Check::Admit { beyond_gap: true }, "the last number inside");
        assert_eq!(check(&[], &have, 2 + WINDOW, "x"), Check::OutOfWindow { floor: 1 });
        assert_eq!(check(&[], &have, 1 << 31, "x"), Check::OutOfWindow { floor: 1 }, "E-86: 2^31");
        assert_eq!(check(&[], &[], u64::MAX, "x"), Check::OutOfWindow { floor: 0 }, "no overflow");
    }

    #[test]
    fn a_number_beyond_a_gap_is_admitted_as_held_and_the_filler_is_not() {
        let have = [e(1, "a")];
        assert_eq!(check(&[], &have, 3, "c"), Check::Admit { beyond_gap: true });
        assert_eq!(check(&[], &have, 2, "b"), Check::Admit { beyond_gap: false });
        assert_eq!(check(&[], &[], 2, "b"), Check::Admit { beyond_gap: true }, "2 before 1 in a new conversation");
        assert_eq!(check(&[], &[], 1, "a"), Check::Admit { beyond_gap: false });
    }

    #[test]
    fn a_given_up_gap_moves_the_floor_but_never_up_to() {
        let have = [e(1, "a"), e(3, "c"), e(4, "d")];
        let lines = [released("m3", "gap-before-3 skip=2-2")];
        assert_eq!(skipped(&lines, &have), BTreeSet::from([2]));
        assert_eq!(floor(&lines, &have), 4);
        assert_eq!(up_to(&have), 1, "a number that never arrived is not stored");
        assert_eq!(check(&lines, &have, 5, "e"), Check::Admit { beyond_gap: false }, "nothing waits behind a given-up gap");
        assert_eq!(check(&lines, &have, 2, "b"), Check::Admit { beyond_gap: false }, "the late number is still taken");
        // a release line of another number space's message moves nothing here
        assert_eq!(floor(&[released("other", "gap-before-9 skip=2-8")], &have), 1);
        // "filled" carries no skip
        assert_eq!(floor(&[released("m3", "filled")], &have), 1);
    }

    #[test]
    fn words_and_ranges_parse_and_refuse_nonsense() {
        assert_eq!(word("n=5 off=12 up_to=4", "up_to"), Some("4"));
        assert_eq!(word("n=5 off=12 up_to=4", "n"), Some("5"));
        assert_eq!(word("gap=2-3", "skip"), None);
        assert_eq!(range("2-3"), Some((2, 3)));
        assert_eq!(range("7"), Some((7, 7)));
        assert_eq!(range("3-2"), None);
        assert_eq!(range("a-b"), None);
        assert_eq!(receipt_detail(5, 12, 4), "n=5 off=12 up_to=4");
        assert!(wire::notice_detail_ok(&receipt_detail(u64::MAX, u64::MAX, u64::MAX)));
        assert!(wire::notice_detail_ok("gap=2-3"));
        assert!(wire::notice_detail_ok("why=equivocation n=5 up_to=4"));
    }

    #[test]
    fn the_mark_names_the_number_only_for_a_given_up_gap() {
        assert_eq!(mark(&[released("m3", "gap-before-3 skip=2-2")], "m3", "fp").as_deref(), Some("gap before 3"));
        assert_eq!(mark(&[released("m3", "filled")], "m3", "fp"), None);
        assert_eq!(mark(&[], "m3", "fp"), None);
    }
}
