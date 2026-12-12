//! P-11 (T-3363; 06a AL-19 step 1; V-7; DR-7 A; FCW-85, part of FCW-86): the project's mail-hub declaration.
//!
//! The project declares its mail hub in its own file (`.framework.yaml`, AEF's file, key `mail_hub` with `id` and
//! `address`). The sidecar config carries a copy. At start the two must be equal, and the hub id the sidecar is
//! pinned to (`hub_id`) must be the declared id; otherwise the sidecar does not start, and the reason names both
//! values. There is no fallback to a runtime directory (V-7).
//!
//! The answering hub (AL-19 step 2 and "every tick") is checked where it was already built: `check_pin` in the
//! sender and the receiver asks `hub.version` on the connection the sidecar really posts and pulls on, before
//! every pass, and status `hub {id, declared, match}` shows both ids. This module binds that pinned id to the
//! project's declaration.
//!
//! The check is ON when the config names `project_file`; without it the sidecar runs as before (the rollback of
//! this unit) and status says the declaration is not checked.
//!
//! The reader is strict on purpose: it reads one key in one of two written forms and refuses everything else. A
//! declaration it cannot read exactly is a refused start, never a guess.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;
use termlink_protocol::TransportAddr;

/// The declaration: the hub's minted id (16 lower hex, V-1) and its address (`host:port`).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct MailHub {
    pub id: String,
    pub address: String,
}

const KEY: &str = "mail_hub";
/// A project file larger than this is not read (it is a small settings file).
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;

fn valid_id(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `host:port`, or `[v6]:port`: a non-empty host without spaces, slashes or quotes, and a port 1..=65535.
fn valid_address(s: &str) -> bool {
    let Some((host, port)) = s.rsplit_once(':') else { return false };
    let host_ok = if let Some(inner) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        !inner.is_empty() && inner.bytes().all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.')
    } else {
        !host.is_empty() && host.len() <= 253 && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
    };
    host_ok && !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok_and(|p| p != 0)
}

impl MailHub {
    /// The shape rule, for the file and for the config copy alike.
    pub fn validate(&self) -> Result<(), String> {
        if !valid_id(&self.id) {
            return Err(format!("mail_hub id {:?} is not 16 lower-case hex digits", self.id));
        }
        if !valid_address(&self.address) {
            return Err(format!("mail_hub address {:?} is not <host>:<port>", self.address));
        }
        Ok(())
    }
}

/// One scalar: bare, or in single or double quotes without escapes. A trailing ` # comment` is dropped from a
/// bare or quoted value. Anything else (an escape, a nested structure, an anchor) is refused.
fn scalar(raw: &str) -> Result<String, String> {
    let s = raw.trim();
    for q in ['"', '\''] {
        if let Some(rest) = s.strip_prefix(q) {
            let Some(end) = rest.find(q) else { return Err(format!("unterminated quote in {raw:?}")) };
            let (val, tail) = (&rest[..end], rest[end + 1..].trim());
            if !(tail.is_empty() || tail.starts_with('#')) {
                return Err(format!("text after the closing quote in {raw:?}"));
            }
            if val.contains('\\') {
                return Err(format!("escapes are not read in {raw:?}"));
            }
            return Ok(val.to_string());
        }
    }
    let val = match s.find(" #") {
        Some(i) => s[..i].trim(),
        None => s,
    };
    if val.is_empty() || val.bytes().any(|b| matches!(b, b'{' | b'}' | b'[' | b']' | b',' | b'&' | b'*' | b'!' | b'|' | b'>' | b'"' | b'\'' | b'#')) {
        return Err(format!("value {raw:?} is not a plain scalar"));
    }
    Ok(val.to_string())
}

fn take(fields: &mut (Option<String>, Option<String>), key: &str, raw: &str) -> Result<(), String> {
    let slot = match key {
        "id" => &mut fields.0,
        "address" => &mut fields.1,
        other => return Err(format!("mail_hub has an unknown key {other:?} (only id and address are read)")),
    };
    if slot.is_some() {
        return Err(format!("mail_hub names {key} twice"));
    }
    *slot = Some(scalar(raw)?);
    Ok(())
}

/// Split `key: value` at the first `: ` (or a trailing `:`); an address `host:port` keeps its colon.
fn key_value(s: &str) -> Option<(&str, &str)> {
    if let Some(k) = s.strip_suffix(':') {
        return (!k.contains(": ")).then_some((k.trim(), ""));
    }
    let (k, v) = s.split_once(": ")?;
    Some((k.trim(), v))
}

/// Read the `mail_hub` key of a project file. `Ok(None)`: the file has no such key. `Err`: the key is there and
/// cannot be read exactly (twice, another shape, a bad value). Two forms are read:
///
/// ```text
/// mail_hub: {id: 0123456789abcdef, address: 192.0.2.1:9100}
///
/// mail_hub:
///   id: 0123456789abcdef
///   address: 192.0.2.1:9100
/// ```
pub fn parse_project_file(text: &str) -> Result<Option<MailHub>, String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut found: Option<MailHub> = None;
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        // a top-level key starts in column 0; indented text belongs to another key's block
        let Some(rest) = line.strip_prefix(KEY) else { continue };
        let Some(rest) = rest.trim_start().strip_prefix(':') else { continue };
        if !(rest.is_empty() || rest.starts_with(' ')) {
            continue; // `mail_hub:x` is not this key
        }
        if found.is_some() {
            return Err("the project file names mail_hub twice".into());
        }
        let mut fields = (None, None);
        let inline = match rest.find(" #") {
            Some(c) if !rest.contains('{') || rest.find('}').is_some_and(|e| e < c) => rest[..c].trim(),
            _ => rest.trim(),
        };
        if inline.is_empty() {
            // block form: the indented lines that follow
            while i < lines.len() {
                let l = lines[i];
                let t = l.trim();
                if t.is_empty() || t.starts_with('#') {
                    i += 1;
                    continue;
                }
                if !(l.starts_with(' ') || l.starts_with('\t')) {
                    break;
                }
                if l.starts_with('\t') {
                    return Err("mail_hub block is indented with a tab".into());
                }
                let Some((k, v)) = key_value(t) else { return Err(format!("mail_hub line {t:?} is not `key: value`")) };
                take(&mut fields, k, v)?;
                i += 1;
            }
        } else {
            let Some(body) = inline.strip_prefix('{').and_then(|b| b.strip_suffix('}')) else {
                return Err(format!("mail_hub value {inline:?} is neither a `{{id: …, address: …}}` mapping nor a block"));
            };
            for part in body.split(',') {
                let p = part.trim();
                let Some((k, v)) = key_value(p) else { return Err(format!("mail_hub entry {p:?} is not `key: value`")) };
                take(&mut fields, k, v)?;
            }
        }
        let (Some(id), Some(address)) = fields else {
            return Err("mail_hub needs both id and address".into());
        };
        let d = MailHub { id, address };
        d.validate()?;
        found = Some(d);
    }
    Ok(found)
}

/// Read and parse the project file. A file that cannot be read is an error, never "no declaration".
pub fn read_project_file(path: &Path) -> Result<Option<MailHub>, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("project file {}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("project file {} is not a regular file", path.display()));
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(format!("project file {} is {} bytes, above the {MAX_FILE_BYTES}-byte limit", path.display(), meta.len()));
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("project file {}: {e}", path.display()))?;
    parse_project_file(&text).map_err(|e| format!("project file {}: {e}", path.display()))
}

/// The start check (AL-19 step 1). `Ok(None)`: the check is off (no `project_file` in the config). `Ok(Some(d))`:
/// the declaration, equal in both places and bound to the pinned hub id. `Err`: the sidecar must not start.
pub fn check_start(
    project_file: Option<&Path>,
    config_copy: Option<&MailHub>,
    pinned_hub_id: &str,
    hub: &TransportAddr,
) -> Result<Option<MailHub>, String> {
    let Some(pf) = project_file else { return Ok(None) };
    let d1 = read_project_file(pf)?;
    // FCW-85: missing in either place, or the two differ
    let (d1, d2) = match (d1, config_copy) {
        (None, None) => {
            return Err(format!("mail hub not declared: {} has no mail_hub and the sidecar config has no copy (declared: none, config copy: none)", pf.display()));
        }
        (None, Some(c)) => {
            return Err(format!("mail hub not declared: {} has no mail_hub (declared: none, config copy: {} at {})", pf.display(), c.id, c.address));
        }
        (Some(d), None) => {
            return Err(format!("mail hub declaration has no copy in the sidecar config (declared: {} at {} in {}, config copy: none)", d.id, d.address, pf.display()));
        }
        (Some(d), Some(c)) => (d, c),
    };
    // the file's declaration is well-formed (the reader validated it), so a malformed copy can never equal it
    if d1 != *d2 {
        return Err(format!(
            "mail hub declaration and the sidecar config copy differ (declared: {} at {} in {}, config copy: {} at {}); re-home the project or correct the copy through the operator's script, the sidecar does not choose",
            d1.id, d1.address, pf.display(), d2.id, d2.address
        ));
    }
    // FCW-86, start half: the hub this sidecar is pinned to must be the declared one
    if pinned_hub_id != d1.id {
        return Err(format!(
            "this sidecar is pinned to hub {pinned_hub_id} and the project declares mail hub {} (at {}); it does not run against another hub than the declared one",
            d1.id, d1.address
        ));
    }
    // a sidecar that dials over TCP must dial the declared address; over the hub host's own socket the id check
    // on that connection is what binds (AL-19 2.3.f (2))
    if let TransportAddr::Tcp { host, port } = hub {
        let dialled = if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") };
        if dialled != d1.address {
            return Err(format!("this sidecar dials {dialled} and the project declares mail hub {} at {}", d1.id, d1.address));
        }
    }
    Ok(Some(d1))
}

/// AL-19 step 2 at start: ask the hub the sidecar is configured to use for its id (`hub.version`, timeout 10 s).
/// `Err`: the hub did not answer (FCW-87: the caller starts without posting or pulling until a pass verifies the
/// id). `Ok(found)`: what the hub said its id is (`None`: an answer without an id).
pub fn answering_hub_id(hub: &TransportAddr, timeout: std::time::Duration) -> Result<Option<String>, String> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| format!("runtime: {e}"))?;
    let resp = rt
        .block_on(termlink_session::client::rpc_call_addr_with_timeout(hub, "hub.version", json!({}), timeout))
        .map_err(|e| e.to_string())?;
    let v = termlink_session::client::unwrap_result(resp)?;
    Ok(v.get("hub_id").and_then(Value::as_str).map(str::to_owned))
}

/// FCW-86 at start: another hub than the declared one answers. The reason names both ids.
pub fn refuse_answering(declared: &MailHub, found: Option<&str>) -> Result<(), String> {
    if found == Some(declared.id.as_str()) {
        return Ok(());
    }
    Err(format!(
        "the hub this sidecar reaches answers with id {} and the project declares mail hub {} (at {}); the sidecar does not run against another hub (declared: {}, answering: {})",
        found.unwrap_or("none"),
        declared.id,
        declared.address,
        declared.id,
        found.unwrap_or("none")
    ))
}

/// Status `mail_hub` for this start.
pub fn status_view(project_file: Option<&Path>, declared: Option<&MailHub>) -> Value {
    match (project_file, declared) {
        (Some(pf), Some(d)) => json!({"check": "on", "declared": {"id": d.id, "address": d.address}, "project_file": pf.display().to_string()}),
        _ => json!({"check": "off", "declared": null, "why": "no project_file in the sidecar config: the project's mail-hub declaration is not checked"}),
    }
}

/// Record the start-up result in the store (`mail-hub.json`), rewritten at every start.
pub fn record_status(store_dir: &Path, view: &Value) -> Result<(), String> {
    let tmp = store_dir.join(".mail-hub.json.tmp");
    std::fs::write(&tmp, view.to_string()).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, store_dir.join("mail-hub.json")).map_err(|e| format!("{}: {e}", store_dir.display()))
}

/// Status `mail_hub` as recorded at start; `unknown` when this store has no record (never "fine").
pub fn recorded_status(store_dir: &Path) -> Value {
    std::fs::read_to_string(store_dir.join("mail-hub.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| json!({"check": "unknown", "declared": null, "why": "no record of the start-up check in this store"}))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef";
    const ADDR: &str = "192.0.2.1:9100";
    fn d(id: &str, a: &str) -> MailHub {
        MailHub { id: id.into(), address: a.into() }
    }
    fn unix() -> TransportAddr {
        TransportAddr::Unix { path: "/x/hub.sock".into() }
    }
    fn file(text: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("tl-mailhub-{}-{:?}-{}", std::process::id(), std::thread::current().id(), crate::store::now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(".framework.yaml");
        std::fs::write(&p, text).unwrap();
        (dir, p)
    }

    #[test]
    fn both_written_forms_are_read_and_other_keys_are_left_alone() {
        let flow = format!("project: x\nmail_hub: {{id: {ID}, address: {ADDR}}}\nCONTEXT_WINDOW: 800000\n");
        assert_eq!(parse_project_file(&flow).unwrap(), Some(d(ID, ADDR)));
        let block = format!("a: 1\nmail_hub:\n  id: {ID}\n  # the address\n  address: \"{ADDR}\"   # tcp\nother:\n  id: zzz\n");
        assert_eq!(parse_project_file(&block).unwrap(), Some(d(ID, ADDR)));
        let quoted = format!("mail_hub: {{ id: '{ID}', address: \"{ADDR}\" }}  # declared by the project\n");
        assert_eq!(parse_project_file(&quoted).unwrap(), Some(d(ID, ADDR)));
        // a bracketed IPv6 address must be quoted (bare, YAML reads it as a list)
        let v6 = format!("mail_hub:\n  address: \"[2001:db8::1]:9100\"\n  id: {ID}\n");
        assert_eq!(parse_project_file(&v6).unwrap(), Some(d(ID, "[2001:db8::1]:9100")));
    }

    /// The literal lines AEF's writer emits (`fw config set-mail-hub`, be.115; reported by AEF on 2026-12-12 from
    /// a run of the writer, msg dd9f7d6f): a block appended at the end of the file, two-space indent, both values
    /// double-quoted, LF endings, nothing else.
    #[test]
    fn the_literal_output_of_the_framework_writer_is_read() {
        let aef = "project: x\nCONTEXT_WINDOW: 800000\nmail_hub:\n  id: \"0123456789abcdef\"\n  address: \"192.0.2.1:9100\"\n";
        assert_eq!(parse_project_file(aef).unwrap(), Some(d(ID, ADDR)));
        // an id of digits only stays a string because it is quoted
        let digits = "mail_hub:\n  id: \"0123456789012345\"\n  address: \"192.0.2.1:9100\"\n";
        assert_eq!(parse_project_file(digits).unwrap(), Some(d("0123456789012345", ADDR)));
        // replaced in place, with other keys after it
        let mid = "a: 1\nmail_hub:\n  id: \"0123456789abcdef\"\n  address: \"192.0.2.1:9100\"\n\n# next\nb: 2\n";
        assert_eq!(parse_project_file(mid).unwrap(), Some(d(ID, ADDR)));
    }

    #[test]
    fn a_file_without_the_key_has_no_declaration() {
        assert_eq!(parse_project_file("project: x\n").unwrap(), None);
        assert_eq!(parse_project_file("").unwrap(), None);
        // an indented or prefixed look-alike is not the key
        assert_eq!(parse_project_file(&format!("x:\n  mail_hub: {{id: {ID}, address: {ADDR}}}\nmail_hub_old: 1\n# mail_hub: no\n")).unwrap(), None);
    }

    #[test]
    fn what_cannot_be_read_exactly_is_refused() {
        let cases: Vec<(String, &str)> = vec![
            (format!("mail_hub: {{id: {ID}, address: {ADDR}}}\nmail_hub: {{id: {ID}, address: {ADDR}}}\n"), "twice"),
            (format!("mail_hub: {{id: {ID}}}\n"), "both id and address"),
            ("mail_hub:\nnext: 1\n".to_string(), "both id and address"),
            (format!("mail_hub: {{id: {ID}, address: {ADDR}, id: {ID}}}\n"), "names id twice"),
            (format!("mail_hub: {{id: {ID}, address: {ADDR}, port: 1}}\n"), "unknown key"),
            (format!("mail_hub: {{id: 0123456789ABCDEF, address: {ADDR}}}\n"), "16 lower-case hex"),
            (format!("mail_hub: {{id: 0123, address: {ADDR}}}\n"), "16 lower-case hex"),
            (format!("mail_hub: {{id: {ID}, address: 192.0.2.1}}\n"), "<host>:<port>"),
            (format!("mail_hub: {{id: {ID}, address: 192.0.2.1:0}}\n"), "<host>:<port>"),
            (format!("mail_hub: {{id: {ID}, address: 192.0.2.1:99999}}\n"), "<host>:<port>"),
            (format!("mail_hub: {{id: {ID}, address: a b:9100}}\n"), "<host>:<port>"),
            (format!("mail_hub: {ID}\n"), "neither"),
            (format!("mail_hub: [{ID}, {ADDR}]\n"), "neither"),
            (format!("mail_hub:\n\tid: {ID}\n\taddress: {ADDR}\n"), "tab"),
            (format!("mail_hub:\n  id: {ID}\n  address: {ADDR}\n  id: {ID}\n"), "names id twice"),
            (format!("mail_hub:\n  id: \"{ID}\n  address: {ADDR}\n"), "unterminated"),
            (format!("mail_hub:\n  id: \"01234567\\x389abcdef\"\n  address: {ADDR}\n"), "escapes"),
            (format!("mail_hub:\n  id: &a {ID}\n  address: {ADDR}\n"), "plain scalar"),
            (format!("mail_hub:\n  - {ID}\n"), "key: value"),
            (format!("mail_hub:\n  address: [2001:db8::1]:9100\n  id: {ID}\n"), "plain scalar"),
        ];
        for (text, want) in cases {
            let e = parse_project_file(&text).expect_err(&text);
            assert!(e.contains(want), "{text:?}: {e}");
        }
    }

    #[test]
    fn check_is_off_without_a_project_file_in_the_config() {
        assert_eq!(check_start(None, None, ID, &unix()).unwrap(), None);
        assert_eq!(check_start(None, Some(&d("ffffffffffffffff", ADDR)), ID, &unix()).unwrap(), None);
        assert_eq!(status_view(None, None)["check"], "off");
    }

    #[test]
    fn matching_declaration_copy_and_pin_pass() {
        let (dir, p) = file(&format!("mail_hub: {{id: {ID}, address: {ADDR}}}\n"));
        let got = check_start(Some(&p), Some(&d(ID, ADDR)), ID, &unix()).unwrap();
        assert_eq!(got, Some(d(ID, ADDR)));
        let tcp = TransportAddr::Tcp { host: "192.0.2.1".into(), port: 9100 };
        assert_eq!(check_start(Some(&p), Some(&d(ID, ADDR)), ID, &tcp).unwrap(), Some(d(ID, ADDR)));
        let v = status_view(Some(&p), got.as_ref());
        assert_eq!(v["check"], "on");
        assert_eq!(v["declared"]["id"], ID);
        record_status(&dir, &v).unwrap();
        assert_eq!(recorded_status(&dir), v);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn fcw_85_missing_in_either_place_or_differing_is_refused_naming_both() {
        let (dir, none) = file("project: x\n");
        let e = check_start(Some(&none), None, ID, &unix()).unwrap_err();
        assert!(e.contains("declared: none, config copy: none"), "{e}");
        let e = check_start(Some(&none), Some(&d(ID, ADDR)), ID, &unix()).unwrap_err();
        assert!(e.contains("declared: none") && e.contains(&format!("config copy: {ID} at {ADDR}")), "{e}");
        std::fs::write(&none, format!("mail_hub: {{id: {ID}, address: {ADDR}}}\n")).unwrap();
        let e = check_start(Some(&none), None, ID, &unix()).unwrap_err();
        assert!(e.contains(&format!("declared: {ID} at {ADDR}")) && e.contains("config copy: none"), "{e}");
        // id differs; address differs (exact, both fields)
        let other = "fedcba9876543210";
        let e = check_start(Some(&none), Some(&d(other, ADDR)), ID, &unix()).unwrap_err();
        assert!(e.contains("differ") && e.contains(ID) && e.contains(other), "{e}");
        let e = check_start(Some(&none), Some(&d(ID, "192.0.2.1:9101")), ID, &unix()).unwrap_err();
        assert!(e.contains("differ") && e.contains("192.0.2.1:9101") && e.contains(ADDR), "{e}");
        // a config copy that is not well-formed can never equal the file's (which the reader validated)
        let e = check_start(Some(&none), Some(&d("XYZ", ADDR)), ID, &unix()).unwrap_err();
        assert!(e.contains("differ") && e.contains("XYZ"), "{e}");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn fcw_86_a_pin_or_a_dialled_address_other_than_the_declared_hub_is_refused() {
        let (dir, p) = file(&format!("mail_hub:\n  id: {ID}\n  address: {ADDR}\n"));
        let other = "fedcba9876543210";
        let e = check_start(Some(&p), Some(&d(ID, ADDR)), other, &unix()).unwrap_err();
        assert!(e.contains(&format!("pinned to hub {other}")) && e.contains(&format!("declares mail hub {ID}")), "{e}");
        let tcp = TransportAddr::Tcp { host: "192.0.2.2".into(), port: 9100 };
        let e = check_start(Some(&p), Some(&d(ID, ADDR)), ID, &tcp).unwrap_err();
        assert!(e.contains("dials 192.0.2.2:9100") && e.contains(ADDR), "{e}");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn fcw_86_an_answer_with_another_id_or_none_is_refused_naming_both() {
        assert!(refuse_answering(&d(ID, ADDR), Some(ID)).is_ok());
        let e = refuse_answering(&d(ID, ADDR), Some("fedcba9876543210")).unwrap_err();
        assert!(e.contains(&format!("declared: {ID}, answering: fedcba9876543210")), "{e}");
        let e = refuse_answering(&d(ID, ADDR), None).unwrap_err();
        assert!(e.contains("answering: none"), "{e}");
    }

    #[test]
    fn an_unreadable_project_file_is_an_error_never_no_declaration() {
        let (dir, p) = file("x: 1\n");
        let e = check_start(Some(&dir.join("absent.yaml")), Some(&d(ID, ADDR)), ID, &unix()).unwrap_err();
        assert!(e.contains("project file") && e.contains("absent.yaml"), "{e}");
        let e = check_start(Some(&dir), Some(&d(ID, ADDR)), ID, &unix()).unwrap_err();
        assert!(e.contains("not a regular file"), "{e}");
        std::fs::write(&p, [0xff, 0xfe, 0x00]).unwrap();
        // not text: the reason says the file could not be read, not that it declares nothing
        let e = check_start(Some(&p), Some(&d(ID, ADDR)), ID, &unix()).unwrap_err();
        assert!(e.contains("project file") && !e.contains("declared: none"), "{e}");
        assert_eq!(recorded_status(&dir.join("nowhere"))["check"], "unknown");
        std::fs::remove_dir_all(dir).ok();
    }
}
