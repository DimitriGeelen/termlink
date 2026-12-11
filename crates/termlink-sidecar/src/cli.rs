//! The single entry point for every sidecar verb, used by the `termlink-sidecar` binary and by `termlink sidecar`.
//! One entry point for every sidecar verb (PH-2 row P1, OQ-a ruled A).
//!
//! Called by the thin `termlink-sidecar` binary with an empty prefix and by
//! `termlink sidecar ...` with the prefix `["sidecar"]`. The prefix is kept so
//! that a process this one starts again (the hook's detached finalizer) runs
//! the same verb through the same binary.
//!
//! - `start --config <file>`: the sidecar process (estate or production root).
//! - `hook post-tool-use|session-start|stop|session-end|vendor-channel [--tool T]`: the Claude Code hook (always exits 0).
//! - `finalize --nonce <n>`: the detached hand-over finalizer a hook starts.
//! - `send`, `reply`, `status`: the agent-side client verbs (B14, see `client`).
//! - `admin held|allow|deny`: the operator's verbs on the admin socket (B15, OQ-2 E).

use std::sync::OnceLock;

use crate::{client, daemon, hook};

static PREFIX: OnceLock<Vec<String>> = OnceLock::new();

/// Arguments that come before a verb when this binary runs itself again:
/// empty for `termlink-sidecar`, `["sidecar"]` for `termlink`.
pub fn reexec_prefix() -> &'static [String] {
    PREFIX.get().map(Vec::as_slice).unwrap_or(&[])
}

fn usage(cmd: &str) -> i32 {
    eprintln!("usage: {cmd} start --config <file>");
    eprintln!("       {cmd} hook post-tool-use|session-start|stop|session-end|vendor-channel [--tool T]");
    eprintln!("       {cmd} hooks print [--lines] | hooks check --settings <file>   (the session hooks a project wires)");
    eprintln!("       {cmd} finalize --nonce <nonce>");
    eprintln!("       {cmd} send|reply|status ... (run with no arguments for their usage)");
    eprintln!("       {cmd} hub-id --hub-socket <path>   (print the hub's own id, read-only)");
    eprintln!("       {cmd} tools install [--prefix DIR] [--system]   (supervise script, unit, backstop)");
    eprintln!("       {cmd} admin held|allow|deny ...");
    2
}

fn tools_install_main(rest: &[&str]) -> i32 {
    let mut prefix = std::path::PathBuf::from("/usr/local");
    let mut system = false;
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match *a {
            "--prefix" => match it.next() {
                Some(p) => prefix = std::path::PathBuf::from(p),
                None => {
                    eprintln!("tools install: --prefix needs a directory");
                    return 2;
                }
            },
            "--system" => system = true,
            other => {
                eprintln!("tools install: unknown argument {other:?} (use --prefix DIR, --system)");
                return 2;
            }
        }
    }
    let sys = system.then(crate::tools::SystemDirs::from_host);
    match crate::tools::install(&prefix, sys.as_ref()) {
        Ok(lines) => {
            for l in lines {
                println!("{l}");
            }
            0
        }
        Err(e) => {
            eprintln!("tools install: FAILED: {e}");
            1
        }
    }
}

fn hub_id_main(socket: &std::path::Path) -> i32 {
    let addr = termlink_protocol::TransportAddr::unix(socket);
    let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
        eprintln!("hub-id: no runtime");
        return 2;
    };
    let resp = rt.block_on(termlink_session::client::rpc_call_addr_with_timeout(
        &addr,
        "hub.version",
        serde_json::json!({}),
        std::time::Duration::from_secs(10),
    ));
    let v = match resp.map_err(|e| e.to_string()).and_then(|r| termlink_session::client::unwrap_result(r).map_err(|e| e.to_string())) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("hub-id: {}: {e}", socket.display());
            return 2;
        }
    };
    match v["hub_id"].as_str() {
        Some(id) => {
            println!("{id}");
            0
        }
        None => {
            eprintln!("hub-id: the hub at {} states no hub_id", socket.display());
            2
        }
    }
}

fn enc_key_provision_main(agent: &str, root: &std::path::Path, reg: Option<&std::path::Path>) -> i32 {
    if !crate::wire::plain_agent_name(agent) {
        eprintln!("enc-key provision: agent {agent:?} is not a plain agent name");
        return 2;
    }
    let store_dir = root.join("sidecar").join(agent);
    let reg = reg.map(std::path::Path::to_path_buf).unwrap_or_else(|| crate::enckey::default_register(agent));
    let uid = unsafe { libc::geteuid() };
    match crate::enckey::provision(&store_dir, &reg, uid) {
        Ok((state, fp, public)) => {
            println!(
                "{}",
                serde_json::json!({"ok": true, "agent": agent, "state": state, "fingerprint": fp, "public": public,
                    "register": reg.display().to_string(), "key": crate::enckey::key_path(&store_dir).display().to_string()})
            );
            0
        }
        Err(e) => {
            eprintln!("enc-key provision: {e}");
            1
        }
    }
}

/// Run one verb; returns the process exit code. `prefix` is what precedes the
/// verb on this binary's command line (see the module comment).
pub fn run(prefix: &[&str], args: &[String]) -> i32 {
    let _ = PREFIX.set(prefix.iter().map(|s| s.to_string()).collect());
    let cmd = match prefix {
        [] => "termlink-sidecar".to_string(),
        p => format!("termlink {}", p.join(" ")),
    };
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        ["start", "--config", f] => daemon::main_start(std::path::Path::new(f)),
        // B2 form: the guard check alone.
        ["start"] => match crate::estate::guard_any_from_env() {
            Ok(mode) => {
                println!("{} ok: {} (no --config: guard check only)", mode.as_str(), mode.root().display());
                0
            }
            Err(e) => {
                eprintln!("{cmd}: refusing to start: {e}");
                2
            }
        },
        // PH-2 row P7: the hub's own id, for writing a sidecar config (the id the
        // sidecar then verifies on every exchange, FX-2). Read-only.
        ["hub-id", "--hub-socket", path] => hub_id_main(std::path::Path::new(path)),
        // PH-2 row P9 (ruling P9-1 A): install the embedded supervise script, unit
        // template and backstop crontab; --system also installs unit + crontab.
        ["tools", "install", rest @ ..] => tools_install_main(rest),
        // T-3713 (P-31): provision an agent's X25519 pair (runme is the caller). Prints one JSON line.
        ["enc-key", "provision", "--agent", agent, "--store-root", root] => enc_key_provision_main(agent, std::path::Path::new(root), None),
        ["enc-key", "provision", "--agent", agent, "--store-root", root, "--register", reg] => {
            enc_key_provision_main(agent, std::path::Path::new(root), Some(std::path::Path::new(reg)))
        }
        // T-3936 (P-36a): the session hooks a project wires, named in one place. Read-only.
        ["hooks", rest @ ..] => crate::wiring::main(rest),
        ["hook", event] => hook::main_hook(event),
        ["hook", event, "--tool", t] => hook::main_hook_with(event, Some(t)),
        ["finalize", "--nonce", n] => hook::main_finalize(n),
        [verb @ ("send" | "reply" | "status" | "peek" | "admin"), rest @ ..] => client::main_client(verb, rest),
        _ => usage(&cmd),
    }
}
