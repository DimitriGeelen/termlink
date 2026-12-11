//! The session hooks a project wires for its sidecar, named in one place and shipped inside the binary.
//! T-3936 (arc-011 P-36a, CR-8.11): every project on a host gets a sidecar, and each needs the same
//! four Claude Code hooks (R-48; PH-2 architecture 6.2 item 4). They are defined here so that no
//! project copies hook lines by hand: `hooks print` gives them, `hooks check --settings <file>` says
//! whether a settings file carries all four.
//!
//! Nothing here writes a settings file. Wiring is done in the project's own repository by that
//! project (operator approval of CR-8.11, 2026-12-10); `print --lines` is the form its tooling reads.

use serde_json::{Value, json};
use std::path::Path;

/// `(Claude Code event, matcher, hook verb)`.
pub const HOOKS: [(&str, &str, &str); 4] = [
    ("SessionStart", "", "session-start"),
    ("PostToolUse", "*", "post-tool-use"),
    ("Stop", "", "stop"),
    ("SessionEnd", "", "session-end"),
];

/// The command of one hook: a session started without the sidecar socket runs nothing.
pub fn command(verb: &str) -> String {
    format!("[ -z \"${{{}:-}}\" ] || exec termlink sidecar hook {verb}", crate::hook::SOCKET_ENV)
}

/// The `hooks` block of a settings file holding the four hooks.
pub fn block() -> Value {
    let mut events = serde_json::Map::new();
    for (event, matcher, verb) in HOOKS {
        events.insert(
            event.into(),
            json!([{"matcher": matcher, "hooks": [{"type": "command", "command": command(verb)}]}]),
        );
    }
    json!({ "hooks": events })
}

/// One line per hook: `event<TAB>matcher<TAB>command`.
pub fn lines() -> String {
    HOOKS.iter().map(|(e, m, v)| format!("{e}\t{m}\t{}\n", command(v))).collect()
}

#[derive(Debug, PartialEq)]
pub enum Check {
    /// All four are wired.
    Wired,
    /// The events whose hook is missing.
    Missing(Vec<&'static str>),
    /// The file could not be read or is not a settings object: no verdict.
    Unreadable(String),
}

/// Whether `settings` (the text of a settings file) carries each hook's exact command under its event.
pub fn check_text(settings: &str) -> Check {
    let v: Value = match serde_json::from_str(settings) {
        Ok(v) => v,
        Err(e) => return Check::Unreadable(format!("not JSON: {e}")),
    };
    if !v.is_object() {
        return Check::Unreadable("not a JSON object".into());
    }
    let mut missing = Vec::new();
    for (event, _matcher, verb) in HOOKS {
        let want = command(verb);
        let wired = v
            .get("hooks")
            .and_then(|h| h.get(event))
            .and_then(Value::as_array)
            .is_some_and(|groups| {
                groups.iter().any(|g| {
                    g.get("hooks").and_then(Value::as_array).is_some_and(|hs| {
                        hs.iter().any(|h| {
                            h.get("type").and_then(Value::as_str) == Some("command")
                                && h.get("command").and_then(Value::as_str) == Some(want.as_str())
                        })
                    })
                })
            });
        if !wired {
            missing.push(event);
        }
    }
    if missing.is_empty() { Check::Wired } else { Check::Missing(missing) }
}

pub fn check_file(path: &Path) -> Check {
    match std::fs::read_to_string(path) {
        Ok(t) => check_text(&t),
        Err(e) => Check::Unreadable(format!("{}: {e}", path.display())),
    }
}

/// `hooks print [--lines]` and `hooks check --settings <file>`. Exit 0 wired or printed, 1 a hook is
/// missing (each named), 2 could not look or bad usage.
pub fn main(rest: &[&str]) -> i32 {
    match rest {
        ["print"] => {
            println!("{}", serde_json::to_string_pretty(&block()).unwrap_or_default());
            0
        }
        ["print", "--lines"] => {
            print!("{}", lines());
            0
        }
        ["check", "--settings", path] => match check_file(Path::new(path)) {
            Check::Wired => {
                println!("wired: all {} sidecar hooks in {path}", HOOKS.len());
                0
            }
            Check::Missing(m) => {
                println!("missing in {path}: {} (the lines: termlink sidecar hooks print --lines)", m.join(", "));
                1
            }
            Check::Unreadable(e) => {
                eprintln!("hooks check: cannot look: {e}");
                2
            }
        },
        _ => {
            eprintln!("usage: hooks print [--lines] | hooks check --settings <settings.json>");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_printed_block_passes_its_own_check() {
        assert_eq!(check_text(&block().to_string()), Check::Wired);
        assert_eq!(lines().lines().count(), 4);
        assert!(lines().contains("Stop\t\t[ -z \"${TERMLINK_SIDECAR_SOCKET:-}\" ] || exec termlink sidecar hook stop\n"));
    }

    #[test]
    fn each_missing_hook_is_named() {
        for (event, _, _) in HOOKS {
            let mut v = block();
            v["hooks"].as_object_mut().unwrap().remove(event);
            assert_eq!(check_text(&v.to_string()), Check::Missing(vec![event]), "{event}");
        }
        assert_eq!(check_text("{}"), Check::Missing(HOOKS.iter().map(|h| h.0).collect()));
    }

    #[test]
    fn a_hook_under_the_wrong_event_or_with_another_command_does_not_count() {
        let mut v = block();
        let stop = v["hooks"]["Stop"].take();
        v["hooks"]["Stop"] = v["hooks"]["SessionEnd"].clone();
        assert_eq!(check_text(&v.to_string()), Check::Missing(vec!["Stop"]), "session-end under Stop");
        v["hooks"]["Stop"] = stop;
        v["hooks"]["Stop"][0]["hooks"][0]["command"] = json!("termlink sidecar hook stop");
        assert_eq!(check_text(&v.to_string()), Check::Missing(vec!["Stop"]), "unguarded command");
        v["hooks"]["Stop"][0]["hooks"][0]["command"] = json!(command("stop"));
        v["hooks"]["Stop"][0]["hooks"][0]["type"] = json!("prompt");
        assert_eq!(check_text(&v.to_string()), Check::Missing(vec!["Stop"]), "not a command hook");
    }

    #[test]
    fn a_hook_among_other_groups_is_found() {
        let mut v = block();
        let ours = v["hooks"]["Stop"][0].clone();
        v["hooks"]["Stop"] = json!([{"matcher": "", "hooks": [{"type": "command", "command": "other"}]}, ours]);
        assert_eq!(check_text(&v.to_string()), Check::Wired);
    }

    #[test]
    fn an_unreadable_file_is_no_verdict() {
        assert!(matches!(check_text("not json"), Check::Unreadable(_)));
        assert!(matches!(check_text("[]"), Check::Unreadable(_)));
        assert!(matches!(check_file(Path::new("/nonexistent/settings.json")), Check::Unreadable(_)));
        assert_eq!(main(&["check", "--settings", "/nonexistent/settings.json"]), 2);
        assert_eq!(main(&["install"]), 2);
    }

    #[test]
    fn the_verb_exits_0_wired_and_1_missing() {
        let d = std::env::temp_dir().join(format!("t3936-wiring-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (wired, empty) = (d.join("wired.json"), d.join("empty.json"));
        std::fs::write(&wired, block().to_string()).unwrap();
        std::fs::write(&empty, "{}").unwrap();
        assert_eq!(main(&["check", "--settings", wired.to_str().unwrap()]), 0);
        assert_eq!(main(&["check", "--settings", empty.to_str().unwrap()]), 1);
        assert_eq!(main(&["print"]), 0);
        assert_eq!(main(&["print", "--lines"]), 0);
    }

    /// This project's own settings file carries the four hooks the binary names.
    #[test]
    fn this_projects_settings_are_wired() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.claude/settings.json");
        assert_eq!(check_file(&p), Check::Wired);
    }
}
