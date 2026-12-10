//! Agent-side client verbs over the local API (B14): what an agent runs from its
//! own shell to talk to its sidecar.
//!
//! | verb | socket | request |
//! |---|---|---|
//! | `send --to A --to-instance I --conv C --body B [--priority N]` | send | `send` |
//! | `reply --conv C --in-reply-to ID --body B` | send | `reply` |
//! | `no-action --conv C --msg-id ID [--why T]` | send | `no-action` (T-3358, R-28: the explicit "no action needed" answer) |
//! | `status [--msg-id ID] [--conv C] [--json]` | status | `status` |
//!
//! The send socket is `$TERMLINK_SIDECAR_SOCKET` (the same variable the hooks
//! use); the status socket is `$TERMLINK_SIDECAR_STATUS_SOCKET`, else the send
//! socket's sibling `<agent>.status.sock`. The admin socket is never derived
//! from the agent's: the agent has no verb for it (SI-14, SI-23).
//!
//! Operator verbs (OQ-2 ruling E), on the admin socket given explicitly by
//! `--socket` or `$TERMLINK_SIDECAR_ADMIN_SOCKET`:
//!
//! | verb | request |
//! |---|---|
//! | `admin held [--body]` | what is held for the operator, by name |
//! | `admin allow --key FP --why TEXT` | admit a key that knocked; release its held messages |
//! | `admin deny --key FP --why TEXT` | refuse it |
//! | `admin drain --why TEXT` | stop receiving and handing over; keep and count what is stored (PH-2 P4) |
//! | `admin undrain --why TEXT` | receive and hand over again |
//! | `admin delivery off|on --why TEXT [--socket S \| --all [--list FILE]]` | the kill switch for one sidecar or every listed one, each flip read back (SI-23, PH-2 P6) |
//! | `admin forward-settle --msg-id ID --as forwarded\|local --why TEXT` | decide an UNCERTAIN forward by hand: it is at the main, or it is not and is delivered here (T-3669) |
//! | `admin owed` | the owed answers: what this agent has been handed and not answered, and what its peers have not answered (T-3358, R-58) |
//! | `admin attention [--since N]` | every needs-attention entry (urgent ones are alarms), or those after the first N (PH-2 P5) |
//!
//! Exit codes: 0 the sidecar answered `ok`, 1 it refused (the answer is printed),
//! 2 usage or the socket could not be reached.

use crate::hook;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::Duration;

pub const STATUS_SOCKET_ENV: &str = "TERMLINK_SIDECAR_STATUS_SOCKET";
pub const ADMIN_SOCKET_ENV: &str = "TERMLINK_SIDECAR_ADMIN_SOCKET";
const TIMEOUT: Duration = Duration::from_secs(20);

fn usage() -> i32 {
    eprintln!("usage: termlink-sidecar send --to <agent|main> [--to-instance <instance>] [--conv <conv>] --body <text> [--priority <n>]");
    eprintln!("       termlink-sidecar reply --conv <conv> --in-reply-to <msg_id> --body <text>");
    eprintln!("       termlink-sidecar no-action --conv <conv> --msg-id <msg_id> [--why <text>]   (answer: no action needed)");
    eprintln!("       termlink-sidecar status [--msg-id <id>] [--conv <conv>] [--json]");
    eprintln!("       termlink-sidecar peek [--from <offset>] [--limit <n>] [--json]   (own inbox, signed read, changes nothing)");
    eprintln!("       termlink-sidecar admin held [--body] | allow|deny --key <fingerprint> --why <text> | drain|undrain --why <text> | attention [--since N] | owed | delivery off|on --why <text> [--all [--list FILE]] | forward-settle --msg-id <id> --as forwarded|local --why <text>  [--socket <admin socket>]");
    2
}

/// `--flag value` pairs and bare `--json`; anything else is a usage error.
fn parse(args: &[&str]) -> Option<(Vec<(String, String)>, bool)> {
    let mut pairs = vec![];
    let mut as_json = false;
    let mut i = 0;
    while i < args.len() {
        match args[i] {
            "--json" => {
                as_json = true;
                i += 1;
            }
            f if f.starts_with("--") && i + 1 < args.len() => {
                pairs.push((f.trim_start_matches("--").replace('-', "_"), args[i + 1].to_owned()));
                i += 2;
            }
            _ => return None,
        }
    }
    Some((pairs, as_json))
}

fn send_socket() -> Option<PathBuf> {
    std::env::var_os(hook::SOCKET_ENV).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The status socket: explicit, else the send socket's sibling.
pub fn status_socket() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os(STATUS_SOCKET_ENV).filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let send = send_socket()?;
    let name = send.file_name()?.to_str()?;
    let agent = name.strip_suffix(".send.sock")?;
    Some(send.with_file_name(format!("{agent}.status.sock")))
}

/// UTC `YYYY-MM-DDTHH:MM:SS.mmmZ` for a millisecond timestamp.
pub fn utc(ms: u64) -> String {
    let secs = ms / 1000;
    let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
    // Civil-from-days (H. Hinnant), valid for the whole u64-ms range we use.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z", rem / 3600, rem % 3600 / 60, rem % 60, ms % 1000)
}

/// The record print (BV-7): one block per message, the five stages in order,
/// each with its time or `(not yet)`.
pub fn render_status(v: &Value) -> String {
    let mut out = format!(
        "agent {}  hub {}  delivery {}\n",
        v["agent"].as_str().unwrap_or("?"),
        v["hub_id"].as_str().unwrap_or("?"),
        v["delivery"].as_str().unwrap_or("?")
    );
    // PH-2 row P3: who restarts this sidecar, and how fresh its loops are. Only
    // once a heartbeat exists, so the record print (BV-7) is unchanged otherwise.
    let sup = &v["supervision"];
    if let Some(s) = sup["supervisor"].as_str() {
        let oldest = sup["component_age_ms"].as_object().and_then(|m| m.values().filter_map(Value::as_u64).max()).unwrap_or(0);
        out.push_str(&format!(
            "supervisor {s}  keep_running {}  heartbeat {} s ago  oldest loop {} s\n",
            sup["keep_running"].as_str().unwrap_or("?"),
            sup["heartbeat_age_ms"].as_u64().unwrap_or(0) / 1000,
            oldest / 1000
        ));
    }
    // SI-27 (P9): whether this binary is the released one.
    if let Some(ver) = v["binary"]["verified"].as_str() {
        let what = match ver {
            "yes" => "matches the release checksum",
            "no" => "DOES NOT match the release checksum",
            "no-record" => "no release checksum record (not installed by install.sh)",
            "verifying" => "still hashing the running binary",
            _ => "unreadable",
        };
        out.push_str(&format!("binary {}  {what}\n", v["binary"]["sha256"].as_str().map(|s| &s[..s.len().min(16)]).unwrap_or("?")));
    }
    for m in v["messages"].as_array().into_iter().flatten() {
        out.push_str(&format!("message {}  stage {}", m["msg_id"].as_str().unwrap_or("?"), m["stage"].as_str().unwrap_or("?")));
        if let Some(l) = m["label"].as_str() {
            out.push_str(&format!("  ({l})"));
        }
        if let Some(r) = m["refused"].as_str() {
            out.push_str(&format!("  refused: {r}"));
        }
        out.push('\n');
        for r in m["record"].as_array().into_iter().flatten() {
            let st = r["stage"].as_str().unwrap_or("?");
            match r["at_ms"].as_u64() {
                Some(t) => out.push_str(&format!("  {st:<12} {}  by {}\n", utc(t), r["by"].as_str().unwrap_or("?"))),
                None => out.push_str(&format!("  {st:<12} (not yet)\n")),
            }
        }
    }
    for why in v["missing_strength"].as_array().into_iter().flatten() {
        out.push_str(&format!("missing: {}\n", why.as_str().unwrap_or("?")));
    }
    out
}

/// Env: colon-separated admin sockets for `admin delivery --all` (PH-2 row P6).
pub const ADMIN_SOCKETS_ENV: &str = "TERMLINK_SIDECAR_ADMIN_SOCKETS";

/// `admin delivery off|on --why TEXT [--socket S | --all [--list FILE]] [--json]`
/// (SI-23, OQ-e ruled A). With `--all` every admin socket listed for the host is
/// flipped, then read back with a read-only query; each result is reported per
/// sidecar. Exit 0 only when every flip is verified, 1 when any failed, 2 usage.
fn delivery_main(args: &[&str]) -> i32 {
    let Some(state) = args.first().copied().filter(|s| matches!(*s, "on" | "off")) else { return usage() };
    let all = args.contains(&"--all");
    let rest: Vec<&str> = args.iter().skip(1).copied().filter(|a| *a != "--all").collect();
    let Some((pairs, as_json)) = parse(&rest) else { return usage() };
    let get = |k: &str| pairs.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    let why = get("why").unwrap_or_default();
    if why.trim().is_empty() {
        eprintln!("termlink-sidecar admin delivery: --why is required (it is logged with the flip)");
        return 2;
    }
    let sockets: Vec<PathBuf> = if all {
        let listed = match get("list") {
            Some(f) => match std::fs::read_to_string(&f) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("termlink-sidecar admin delivery: cannot read --list {f}: {e}");
                    return 2;
                }
            },
            None => std::env::var(ADMIN_SOCKETS_ENV).unwrap_or_default().replace(':', "\n"),
        };
        listed
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(PathBuf::from)
            .collect()
    } else {
        get("socket")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os(ADMIN_SOCKET_ENV).filter(|v| !v.is_empty()).map(PathBuf::from))
            .into_iter()
            .collect()
    };
    if sockets.is_empty() {
        eprintln!("termlink-sidecar admin delivery: no admin socket (give --socket, or --all with --list FILE or {ADMIN_SOCKETS_ENV})");
        return 2;
    }
    let mut results = vec![];
    let mut failed = 0;
    for sock in &sockets {
        let flip = hook::call(sock, &json!({"op": "delivery", "state": state, "why": why}), TIMEOUT);
        let check = hook::call(sock, &json!({"op": "delivery", "state": "query"}), TIMEOUT);
        let (ok, detail) = match (&flip, &check) {
            (Err(e), _) => (false, format!("could not flip: {e}")),
            (Ok(f), _) if f.get("code").is_some() => (false, format!("refused: {}", f["error"].as_str().unwrap_or("?"))),
            (_, Err(e)) => (false, format!("flipped, but the read-back failed: {e}")),
            (_, Ok(c)) if c["delivery"] == state => (true, format!("{state} (verified)")),
            (_, Ok(c)) => (false, format!("read back {} after asking for {state}", c["delivery"])),
        };
        if !ok {
            failed += 1;
        }
        results.push(json!({"socket": sock.display().to_string(), "ok": ok, "detail": detail}));
    }
    if as_json {
        println!("{}", json!({"ok": failed == 0, "state": state, "results": results}));
    } else {
        for r in &results {
            let mark = if r["ok"] == true { "OK    " } else { "FAILED" };
            println!("{mark} {}  {}", r["socket"].as_str().unwrap_or("?"), r["detail"].as_str().unwrap_or(""));
        }
        println!("delivery {state}: {} of {} sidecars verified", results.len() - failed, results.len());
    }
    if failed == 0 { 0 } else { 1 }
}

pub fn main_client(verb: &str, args: &[&str]) -> i32 {
    if verb == "admin" && args.first() == Some(&"delivery") {
        return delivery_main(&args[1..]);
    }
    // `admin <sub> ...`: the sub-verb is a bare word; `held --body` is the one
    // flag without a value (on `send` and `reply`, `--body` takes the text).
    let admin_body = verb == "admin" && args.contains(&"--body");
    let admin_rest: Vec<&str> = args.iter().skip(1).copied().filter(|a| *a != "--body").collect();
    let flags: &[&str] = if verb == "admin" { &admin_rest } else { args };
    let Some((pairs, as_json)) = parse(flags) else { return usage() };
    let get = |k: &str| pairs.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    let (socket, req) = match verb {
        "send" => {
            // P7: with an address book the sidecar fills to_instance (and a missing
            // conv starts a new conversation), so only to and body are required here.
            let (Some(to), Some(body)) = (get("to"), get("body")) else {
                return usage();
            };
            let mut r = json!({"op": "send", "to": to, "body": body});
            if let Some(i) = get("to_instance") {
                r["to_instance"] = json!(i);
            }
            if let Some(c) = get("conv") {
                r["conv"] = json!(c);
            }
            if let Some(p) = get("priority") {
                let Ok(n) = p.parse::<i64>() else { return usage() };
                r["priority"] = json!(n);
            }
            (send_socket(), r)
        }
        // T-3358 (R-28): the explicit "no action needed" answer.
        "no-action" => {
            let (Some(conv), Some(id)) = (get("conv"), get("msg-id")) else {
                return usage();
            };
            (send_socket(), json!({"op": "no-action", "conv": conv, "msg_id": id, "why": get("why").unwrap_or_default()}))
        }
        "reply" => {
            let (Some(conv), Some(irt), Some(body)) = (get("conv"), get("in_reply_to"), get("body")) else {
                return usage();
            };
            (send_socket(), json!({"op": "reply", "conv": conv, "in_reply_to": irt, "body": body}))
        }
        "status" => {
            let mut r = json!({"op": "status"});
            if let Some(m) = get("msg_id") {
                r["msg_id"] = json!(m);
            }
            if let Some(c) = get("conv") {
                r["conv"] = json!(c);
            }
            (status_socket(), r)
        }
        "peek" => {
            let mut r = json!({"op": "peek"});
            for k in ["from", "limit"] {
                if let Some(v) = get(k) {
                    let Ok(n) = v.parse::<u64>() else { return usage() };
                    r[k] = json!(n);
                }
            }
            (status_socket(), r)
        }
        "admin" => {
            let socket = get("socket")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os(ADMIN_SOCKET_ENV).filter(|v| !v.is_empty()).map(PathBuf::from));
            let Some(socket) = socket else {
                eprintln!("termlink-sidecar admin: give --socket <admin socket> or set {ADMIN_SOCKET_ENV}");
                return 2;
            };
            let Some(sub) = args.first() else { return usage() };
            let req = match *sub {
                "held" => json!({"op": "held", "body": admin_body}),
                "allow" | "deny" => {
                    let Some(key) = get("key") else { return usage() };
                    json!({"op": sub, "key": key, "why": get("why").unwrap_or_default()})
                }
                // PH-2 row P4 (FP 6.2.3.e): exit 0 only when the kept count matches.
                "drain" | "undrain" => json!({"op": sub, "why": get("why").unwrap_or_default()}),
                // PH-2 row P5 (R-37): the whole needs-attention list, or what is new since N.
                "attention" => {
                    let since = get("since").and_then(|n| n.parse::<u64>().ok()).unwrap_or(0);
                    json!({"op": "attention", "since": since})
                }
                // T-3358 (R-58): what this agent owes an answer to, and what its peers owe it.
                "owed" => json!({"op": "owed"}),
                // PH-2 row P3: the supervisor's own needs-attention entry (OQ-f D+ item 6).
                "note" => {
                    let (Some(kind), Some(why)) = (get("kind"), get("why")) else { return usage() };
                    json!({"op": "note", "kind": kind, "why": why})
                }
                // T-3669 (CR-8.8): the operator's decision on an UNCERTAIN forward.
                "forward-settle" => {
                    let (Some(msg), Some(how), Some(why)) = (get("msg-id"), get("as"), get("why")) else { return usage() };
                    json!({"op": "forward-settle", "msg_id": msg, "as": how, "why": why})
                }
                _ => return usage(),
            };
            (Some(socket), req)
        }
        _ => return usage(),
    };
    let Some(socket) = socket else {
        eprintln!("termlink-sidecar {verb}: {} is not set", hook::SOCKET_ENV);
        return 2;
    };
    let resp = match hook::call(&socket, &req, TIMEOUT) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("termlink-sidecar {verb}: {e}");
            return 2;
        }
    };
    let ok = resp.get("code").is_none() && resp.get("ok").and_then(Value::as_bool) != Some(false);
    if verb == "status" && ok && !as_json {
        print!("{}", render_status(&resp));
    } else {
        println!("{resp}");
    }
    if ok { 0 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_formats_known_instants() {
        assert_eq!(utc(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(utc(951_782_400_123), "2000-02-29T00:00:00.123Z");
        assert_eq!(utc(1_791_806_400_000), "2026-10-12T12:00:00.000Z");
    }

    #[test]
    fn body_takes_a_value_on_send() {
        let (p, _) = parse(&["--to", "b", "--body", "hello there"]).unwrap();
        assert!(p.contains(&("body".to_owned(), "hello there".to_owned())));
    }

    #[test]
    fn parse_rejects_dangling_flags_and_bare_words() {
        assert!(parse(&["--to"]).is_none());
        assert!(parse(&["word"]).is_none());
        let (p, j) = parse(&["--in-reply-to", "x", "--json"]).unwrap();
        assert_eq!(p, vec![("in_reply_to".to_owned(), "x".to_owned())]);
        assert!(j);
    }
}
