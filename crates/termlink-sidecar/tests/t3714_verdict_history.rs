//! T-3714 step 2 (arc-011 P-33): data from the running process.
//! (i) the sidecar keeps a bounded history of its own CLEAR verdict, one row per
//!     period, with gaps left visible (`verdict`);
//! (ii) the HANDED_OVER line names the transcript record that held the evidence,
//!     and that reference can be re-checked later (`claude::evidence_at`).
//! The daemon test runs a real `daemon::start` against a real test hub and waits
//! one real tick: no simulated verdicts.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;
use termlink_sidecar::adapter::claude;
use termlink_sidecar::api::{self, Scope};
use termlink_sidecar::daemon::{self, Config};
use termlink_sidecar::deliver::{evidence_ref, handed_over_reason};
use termlink_sidecar::hook;
use termlink_sidecar::testkit::Estate;
use termlink_sidecar::verdict::{self, CURRENT, GAP_MS, HISTORY, MAX_BYTES, VIEW_ROWS};

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("t3714-{tag}-{}-{}", std::process::id(), termlink_sidecar::store::now_ms()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn clear(state: &str, bad: &[&str], unknown: &[&str]) -> Value {
    json!({"state": state, "bad": bad, "unknown": unknown})
}

fn rows(d: &Path) -> Vec<Value> {
    verdict::closed(d).0
}

fn current(d: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(d.join(CURRENT)).unwrap()).unwrap()
}

// ---- (i) the verdict history ------------------------------------------------

#[test]
fn same_verdict_extends_one_open_period_and_writes_no_row() {
    let d = dir("same");
    for t in [1_000, 31_000, 61_000] {
        assert_eq!(verdict::record(&d, t, &clear("CLEAR", &[], &[])), "ok");
    }
    let c = current(&d);
    assert_eq!((c["state"].as_str(), c["from_ms"].as_u64(), c["last_ms"].as_u64()), (Some("CLEAR"), Some(1_000), Some(61_000)));
    assert!(rows(&d).is_empty(), "no closed row while the verdict holds");
}

#[test]
fn a_change_closes_the_period_where_the_new_one_begins() {
    let d = dir("change");
    verdict::record(&d, 1_000, &clear("CLEAR", &[], &[]));
    verdict::record(&d, 31_000, &clear("CLEAR", &[], &[]));
    verdict::record(&d, 61_000, &clear("NOT CLEAR", &["hub: does not match the declared hub"], &[]));
    let r = rows(&d);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0]["state"], "CLEAR");
    assert_eq!((r[0]["from_ms"].as_u64(), r[0]["to_ms"].as_u64()), (Some(1_000), Some(61_000)));
    assert_eq!(r[0]["end"], "change");
    let c = current(&d);
    assert_eq!((c["state"].as_str(), c["from_ms"].as_u64()), (Some("NOT CLEAR"), Some(61_000)));
    assert_eq!(c["bad"], json!(["hub: does not match the declared hub"]));
}

#[test]
fn a_different_reason_is_a_change_even_with_the_same_state() {
    let d = dir("reason");
    verdict::record(&d, 1_000, &clear("NOT CLEAR", &[], &["hub"]));
    verdict::record(&d, 31_000, &clear("NOT CLEAR", &[], &["consumers"]));
    let r = rows(&d);
    assert_eq!(r.len(), 1, "unknown hub then unknown consumers are two periods");
    assert_eq!(r[0]["unknown"], json!(["hub"]));
}

#[test]
fn list_order_is_not_a_change() {
    let d = dir("order");
    verdict::record(&d, 1_000, &clear("NOT CLEAR", &[], &["hub", "skew"]));
    verdict::record(&d, 31_000, &clear("NOT CLEAR", &[], &["skew", "hub"]));
    assert!(rows(&d).is_empty());
    assert_eq!(current(&d)["last_ms"], 31_000);
}

#[test]
fn a_silence_longer_than_three_ticks_is_a_gap_never_held() {
    let d = dir("gap");
    verdict::record(&d, 1_000, &clear("CLEAR", &[], &[]));
    verdict::record(&d, 31_000, &clear("CLEAR", &[], &[]));
    // Same verdict, but after more than GAP_MS of silence: the period ends at the
    // last time it was seen, and the silence is a hole between rows.
    let back = 31_000 + GAP_MS + 1;
    verdict::record(&d, back, &clear("CLEAR", &[], &[]));
    let r = rows(&d);
    assert_eq!(r.len(), 1);
    assert_eq!((r[0]["to_ms"].as_u64(), r[0]["end"].as_str()), (Some(31_000), Some("gap")));
    assert_eq!(current(&d)["from_ms"], back);
    // Exactly GAP_MS is still the same period (the boundary).
    let e = dir("gap-edge");
    verdict::record(&e, 1_000, &clear("CLEAR", &[], &[]));
    verdict::record(&e, 1_000 + GAP_MS, &clear("CLEAR", &[], &[]));
    assert!(rows(&e).is_empty());
}

#[test]
fn a_clock_step_back_is_a_gap_not_a_merge() {
    let d = dir("back");
    verdict::record(&d, 100_000, &clear("CLEAR", &[], &[]));
    verdict::record(&d, 90_000, &clear("CLEAR", &[], &[]));
    let r = rows(&d);
    assert_eq!((r.len(), r[0]["end"].as_str(), r[0]["to_ms"].as_u64()), (1, Some("gap"), Some(100_000)));
    assert_eq!(current(&d)["from_ms"], 90_000);
}

#[test]
fn the_history_rotates_keeping_one_older_file_and_reads_both() {
    let d = dir("rotate");
    let filler = format!("{}\n", json!({"state": "CLEAR", "bad": [], "unknown": [], "from_ms": 1, "to_ms": 2, "end": "change"}));
    std::fs::write(d.join(HISTORY), filler.repeat((MAX_BYTES as usize / filler.len()) + 1)).unwrap();
    let before = rows(&d).len();
    verdict::record(&d, 1_000, &clear("CLEAR", &[], &[]));
    verdict::record(&d, 2_000, &clear("NOT CLEAR", &["x"], &[]));
    assert!(d.join(format!("{HISTORY}.1")).exists(), "the full file was rotated");
    assert!(std::fs::metadata(d.join(HISTORY)).unwrap().len() < 1_000, "the new file holds only the new row");
    assert_eq!(rows(&d).len(), before + 1, "closed() reads the rotated file and the new one");
}

#[test]
fn an_unreadable_line_is_counted_not_skipped_silently() {
    let d = dir("bad-line");
    verdict::record(&d, 1_000, &clear("CLEAR", &[], &[]));
    verdict::record(&d, 2_000, &clear("NOT CLEAR", &["x"], &[]));
    use std::io::Write as _;
    let mut f = std::fs::OpenOptions::new().append(true).open(d.join(HISTORY)).unwrap();
    writeln!(f, "{{not json").unwrap();
    let (r, bad) = verdict::closed(&d);
    assert_eq!((r.len(), bad), (1, 1));
    assert_eq!(verdict::view(&d, 2_000)["unreadable_lines"], 1);
}

#[test]
fn view_marks_a_period_nobody_fed_as_stale_and_caps_the_rows() {
    let d = dir("view");
    for i in 0..(VIEW_ROWS as u64 + 5) {
        let s = if i % 2 == 0 { "CLEAR" } else { "NOT CLEAR" };
        verdict::record(&d, 1_000 + i * 1_000, &clear(s, &[], &[]));
    }
    let last = 1_000 + (VIEW_ROWS as u64 + 4) * 1_000;
    let fed = verdict::view(&d, last + 1_000);
    assert_eq!(fed["current"]["stale"], false);
    assert_eq!(fed["recent"].as_array().unwrap().len(), VIEW_ROWS);
    assert_eq!(fed["closed_total"], VIEW_ROWS as u64 + 4);
    // the newest closed row is last in `recent`
    assert_eq!(fed["recent"][VIEW_ROWS - 1]["to_ms"], last);
    let starved = verdict::view(&d, last + GAP_MS + 1);
    assert_eq!(starved["current"]["stale"], true, "an open period not fed for three ticks reads stale");
}

#[test]
fn an_unwritable_directory_reports_failing_and_never_panics() {
    let d = dir("ro").join("missing").join("deeper");
    let r = verdict::record(&d, 1_000, &clear("CLEAR", &[], &[]));
    assert!(r.starts_with("failing"), "{r}");
}

// ---- (ii) the hand-over evidence reference ----------------------------------

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/transcript-posttooluse.jsonl")
}
const HDR: &str = "ARC011-HEADER nonce=SPIKE-NONCE-1";
const UUID: &str = "1891727d-d986-4b40-b9d8-1350540cd362";

#[test]
fn the_reference_re_checks_true_on_the_evidence_record_of_the_real_fixture() {
    match claude::find(&fixture(), HDR, Some("toolu_01Mk9EGVS6r1RZhgW14fuymN")) {
        claude::Evidence::Found { line, uuid, .. } => {
            assert_eq!((line, uuid.as_deref()), (5, Some(UUID)));
            assert_eq!(claude::evidence_at(&fixture(), line, uuid.as_deref(), HDR), Ok(true));
        }
        other => panic!("expected Found, got {other:?}"),
    }
}

#[test]
fn the_reference_does_not_hold_on_the_echo_a_wrong_uuid_or_a_wrong_line() {
    // line 4 carries the same nonce in the hook_success echo: never evidence
    assert_eq!(claude::evidence_at(&fixture(), 4, None, HDR), Ok(false));
    assert_eq!(claude::evidence_at(&fixture(), 5, Some("00000000-0000-0000-0000-000000000000"), HDR), Ok(false));
    assert_eq!(claude::evidence_at(&fixture(), 5, Some(UUID), "ARC011-HEADER nonce=OTHER"), Ok(false));
    assert_eq!(claude::evidence_at(&fixture(), 0, None, HDR), Ok(false));
    assert_eq!(claude::evidence_at(&fixture(), 10_000, None, HDR), Ok(false));
    assert!(claude::evidence_at(Path::new("/nonexistent/t3714.jsonl"), 5, None, HDR).is_err(), "unreadable is an error, never holds");
}

#[test]
fn the_handed_over_reason_round_trips_and_keeps_the_attempt_words() {
    let r = handed_over_reason(2, "N1", Some(Path::new("/x/projects/p/abc-123.jsonl")), 5, Some(UUID));
    assert!(r.starts_with("attempt=2 nonce=N1 "), "{r}");
    assert_eq!(evidence_ref(&r), Some((Some("abc-123.jsonl".into()), 5, Some(UUID.into()))));
    // no uuid, no transcript: still a line reference
    let r2 = handed_over_reason(1, "N2", None, 7, None);
    assert_eq!(evidence_ref(&r2), Some((None, 7, None)));
    // a pre-step-2 line has no reference
    assert_eq!(evidence_ref("attempt=1 nonce=N3"), None);
}

// ---- the running daemon: one real tick --------------------------------------

const AGENT: &str = "claude-t3714";

fn cfg(e: &Estate) -> Config {
    Config {
        agent: AGENT.into(),
        instance: format!("{AGENT}.w1-test"),
        hub: e.hub_addr(),
        hub_id: e.hub_id().unwrap(),
        key_file: e.root().join("keys").join("t3714.key"),
        roster: vec![],
        queue_path: e.root().join("outbox.sqlite"),
        poll_ms: 200,
        timeout_ms: 2_000,
        claude_projects: None,
        key_register: None,
        book: Default::default(),
        main_project: None,
        enc_key_register: None,
        project_file: None,
        mail_hub: None,
        session_user: None,
    }
}

#[test]
fn the_daemon_records_a_verdict_each_tick_without_anyone_asking() {
    let e = Estate::create().unwrap();
    let store_dir = e.store_root().join("sidecar").join(AGENT);
    let running = daemon::start(&cfg(&e), &e.store_root(), &e.runtime_dir(), &e.home()).unwrap();
    // Nobody calls status. After one tick (30 s) plus slack the daemon has asked itself.
    let deadline = std::time::Instant::now() + Duration::from_millis(termlink_sidecar::deadline::TICK_MS + 15_000);
    while !store_dir.join(CURRENT).exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(500));
    }
    assert!(store_dir.join(CURRENT).exists(), "no verdict recorded within one tick: the each-tick self-status did not run");
    let c = current(&store_dir);
    assert!(c["state"].as_str().is_some_and(|s| s == "CLEAR" || s == "NOT CLEAR"), "{c}");
    // A status call shows the history, and its own verdict was recorded.
    let s = hook::call(&api::socket_path(&e.runtime_dir(), AGENT, Scope::Status), &json!({"op": "status"}), Duration::from_secs(20)).unwrap();
    assert_eq!(s["verdict_history"]["record"], "ok", "{}", s["verdict_history"]);
    assert_eq!(s["verdict_history"]["current"]["stale"], false);
    assert_eq!(s["verdict_history"]["gap_ms"], GAP_MS);
    drop(running);
}
