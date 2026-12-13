//! Verdict history: the sidecar's own CLEAR verdict over time (T-3714 step 2, arc-011 P-33).
//!
//! Status computes CLEAR (`fields::clear`) when it is asked and keeps only the
//! current answer, so an each-tick property cannot be judged over a window from
//! what is stored (T-3714 report section 8, item 36). The latency log keeps one
//! line per status call, but status is only called while someone asks: measured
//! on 2026-12-12, a median gap of 5 s during sessions and one of 77 hours.
//!
//! This module keeps the verdict as data from the running process, the
//! operator's OE rule (P-1 measure principle): every status computation calls
//! [`record`], and the daemon asks its own status once per tick, so a verdict is
//! recorded at least every tick while the sidecar runs.
//!
//! Shape, one compact row per period, never per tick:
//! - the OPEN period is `verdict-current.json`: `{state, bad, unknown, from_ms, last_ms}`;
//! - a CLOSED period is one line of `verdict-history.jsonl`:
//!   `{state, bad, unknown, from_ms, to_ms, end}` where `end` is `change` (the
//!   next verdict differed) or `gap` (no verdict for longer than [`GAP_MS`]:
//!   the sidecar was down or its tick stalled; nothing is claimed for the gap).
//!
//! A reader can therefore say "held from t1 to t2" only over rows it has, and a
//! hole between one row's `to_ms` and the next row's `from_ms` is "not
//! measured", never "held". Bounded: the log rotates at [`MAX_BYTES`], keeping
//! one older file (`.1`), like the latency log.

use serde_json::{Value, json};
use std::path::Path;

/// The closed periods.
pub const HISTORY: &str = "verdict-history.jsonl";
/// The open period.
pub const CURRENT: &str = "verdict-current.json";
/// Rotate the history at this size, keeping one older file.
pub const MAX_BYTES: u64 = 1 << 20;
/// Longer than this without a verdict closes the open period as a gap: three ticks.
pub const GAP_MS: u64 = 3 * crate::deadline::TICK_MS;
/// Closed periods shown by [`view`].
pub const VIEW_ROWS: usize = 20;

static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The comparable part of a CLEAR answer: state, sorted bad and unknown lists.
fn key(clear: &Value) -> (String, Vec<String>, Vec<String>) {
    let list = |v: &Value| {
        let mut l: Vec<String> = v.as_array().map(|a| a.iter().map(|x| x.as_str().map(str::to_owned).unwrap_or_else(|| x.to_string())).collect()).unwrap_or_default();
        l.sort();
        l
    };
    (clear["state"].as_str().unwrap_or("(none)").to_owned(), list(&clear["bad"]), list(&clear["unknown"]))
}

fn append(dir: &Path, row: &Value) -> std::io::Result<()> {
    let path = dir.join(HISTORY);
    if std::fs::metadata(&path).map(|m| m.len() >= MAX_BYTES).unwrap_or(false) {
        std::fs::rename(&path, dir.join(format!("{HISTORY}.1")))?;
    }
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(&path)?;
    f.write_all(format!("{row}\n").as_bytes())
}

fn write_current(dir: &Path, row: &Value) -> std::io::Result<()> {
    let tmp = dir.join(format!("{CURRENT}.tmp"));
    {
        use std::io::Write as _;
        use std::os::unix::fs::OpenOptionsExt as _;
        let mut f = std::fs::OpenOptions::new().create(true).write(true).truncate(true).mode(0o600).open(&tmp)?;
        f.write_all(row.to_string().as_bytes())?;
        f.sync_all()?;
    }
    std::fs::rename(tmp, dir.join(CURRENT))
}

fn read_current(dir: &Path) -> Option<Value> {
    let s = std::fs::read_to_string(dir.join(CURRENT)).ok()?;
    serde_json::from_str(&s).ok().filter(|v: &Value| v["from_ms"].is_u64() && v["last_ms"].is_u64())
}

/// Record one CLEAR verdict computed at `now_ms`. Returns `ok` or why it could
/// not be recorded; never blocks status. A verdict older than the open period's
/// last one (a clock step back) is recorded as a gap and a new period, never
/// merged backwards.
pub fn record(dir: &Path, now_ms: u64, clear: &Value) -> String {
    let _held = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let (state, bad, unknown) = key(clear);
    let fresh = json!({"state": state, "bad": bad, "unknown": unknown, "from_ms": now_ms, "last_ms": now_ms});
    let r = (|| -> std::io::Result<()> {
        match read_current(dir) {
            None => write_current(dir, &fresh),
            Some(open) => {
                let last = open["last_ms"].as_u64().unwrap_or(0);
                let same = key(&json!({"state": open["state"], "bad": open["bad"], "unknown": open["unknown"]})) == (state.clone(), bad.clone(), unknown.clone());
                let gap = now_ms < last || now_ms - last > GAP_MS;
                if same && !gap {
                    let mut o = open;
                    o["last_ms"] = json!(now_ms);
                    return write_current(dir, &o);
                }
                // Close the open period at its last verdict: a change ends it at
                // the moment the new one began, a gap at the last time it was seen.
                let to_ms = if gap { last } else { now_ms };
                append(
                    dir,
                    &json!({
                        "state": open["state"], "bad": open["bad"], "unknown": open["unknown"],
                        "from_ms": open["from_ms"], "to_ms": to_ms,
                        "end": if gap { "gap" } else { "change" },
                    }),
                )?;
                write_current(dir, &fresh)
            }
        }
    })();
    match r {
        Ok(()) => "ok".into(),
        Err(e) => format!("failing: {e}"),
    }
}

/// The closed periods, oldest first, from the rotated file and the current one.
/// Lines that do not parse are counted, never skipped silently.
pub fn closed(dir: &Path) -> (Vec<Value>, usize) {
    let mut rows = vec![];
    let mut unreadable = 0;
    for name in [format!("{HISTORY}.1"), HISTORY.to_owned()] {
        let Ok(s) = std::fs::read_to_string(dir.join(name)) else { continue };
        for l in s.lines().filter(|l| !l.trim().is_empty()) {
            match serde_json::from_str::<Value>(l) {
                Ok(v) if v["from_ms"].is_u64() && v["to_ms"].is_u64() => rows.push(v),
                _ => unreadable += 1,
            }
        }
    }
    (rows, unreadable)
}

/// For status: the open period, the last [`VIEW_ROWS`] closed ones, and whether
/// the open period is still being fed (`stale` when no verdict for [`GAP_MS`]).
pub fn view(dir: &Path, now_ms: u64) -> Value {
    let (rows, unreadable) = closed(dir);
    let recent: Vec<&Value> = rows.iter().rev().take(VIEW_ROWS).collect::<Vec<_>>().into_iter().rev().collect();
    let current = read_current(dir).map(|mut c| {
        let last = c["last_ms"].as_u64().unwrap_or(0);
        c["stale"] = json!(now_ms.saturating_sub(last) > GAP_MS);
        c
    });
    json!({
        "current": current,
        "recent": recent,
        "closed_total": rows.len(),
        "unreadable_lines": unreadable,
        "gap_ms": GAP_MS,
    })
}
