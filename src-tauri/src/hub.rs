//! Four Ounces menu-bar hub: the client side. Copy this file into a Four Ounces app (src-tauri/src/hub.rs);
//! the canonical copy lives in kratner/fourounces-hub (client/hub.rs). See that repo's README for the protocol.
//!
//! Protocol v1: newline-delimited JSON over a Unix socket at
//!   ~/Library/Application Support/live.fourounces.hub/hub.sock
//! or, on Windows, a TCP connection to 127.0.0.1 on the port in %LOCALAPPDATA%\live.fourounces.hub\hub.port
//! App → hub, once, on connecting:
//!   {"v":1,"id":"live.fourounces.mingchat","name":"MingChat","actions":[{"id":"open","label":"Open MingChat"},…]}
//! Hub → app, one line per message:
//!   {"action":"open","anchor":{"x":…,"y":…,"w":…,"h":…}}   a menu choice (anchor: the hub icon, physical px)
//!   {"action":"anchor","anchor":{…}}                         where the hub icon is now (no menu choice)
//! The app stays connected while it runs, so the hub lists exactly the apps that are running. While it is connected
//! the app hides its own menu-bar icon; when the connection drops (the hub quit) it shows it again and retries
//! every few seconds, so every app still works on its own.
//! Watchdog (client 2026-12-09): every 10 s the app writes an empty line (the hub ignores lines after the hello)
//! and, on Windows, checks that hub.port still names the port it's connected to. A failed write or a new port
//! means the hub it knew is gone: the connection is closed, the icon comes back, and the retry joins the new hub.
//! (A PC's MingDesk once stayed attached to a hub that had restarted, with its own icon showing, until it was
//! restarted itself.)

use serde::Deserialize;

#[allow(dead_code)] // not every app opens anything under the hub icon
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Anchor {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct Command {
    pub action: String,
    #[serde(default)]
    pub anchor: Option<Anchor>,
}

/// Starts the connection thread. `on_hub(true)` when the hub is there (hide your icon), `on_hub(false)` when it
/// goes away (show it); `on_command` for each message. Both are called from a background thread.
pub fn start(
    id: &'static str,
    name: &'static str,
    actions: Vec<(&'static str, String)>,
    on_hub: impl Fn(bool) + Send + 'static,
    on_command: impl Fn(Command) + Send + 'static,
) {
    use std::io::{BufRead, BufReader, Write};
    use std::time::Duration;

    let hello = serde_json::json!({
        "v": 1, "id": id, "name": name,
        "actions": actions.iter().map(|(i, l)| serde_json::json!({ "id": i, "label": l })).collect::<Vec<_>>(),
    })
    .to_string()
        + "\n";
    let _ = std::thread::Builder::new().name("fourounces-hub".into()).spawn(move || {
        loop {
            if let Some((mut s, port)) = connect() {
                if s.write_all(hello.as_bytes()).is_ok() {
                    on_hub(true);
                    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                    if let Ok(mut w) = s.try_clone() {
                        let done = done.clone();
                        let _ = std::thread::Builder::new().name("fourounces-hub-watch".into()).spawn(move || {
                            use std::sync::atomic::Ordering;
                            while !done.load(Ordering::SeqCst) {
                                std::thread::sleep(Duration::from_secs(10));
                                if done.load(Ordering::SeqCst) {
                                    break;
                                }
                                if w.write_all(b"\n").is_err() || current_port() != port {
                                    let _ = w.shutdown(std::net::Shutdown::Both);
                                    break;
                                }
                            }
                        });
                    }
                    if let Ok(r) = s.try_clone() {
                        for line in BufReader::new(r).lines() {
                            let Ok(line) = line else { break };
                            if let Ok(cmd) = serde_json::from_str::<Command>(&line) {
                                on_command(cmd);
                            }
                        }
                    }
                    done.store(true, std::sync::atomic::Ordering::SeqCst);
                    on_hub(false);
                }
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    });
}

/// macOS: the hub's Unix socket. (A restarted hub makes a new socket; the write in the watchdog notices the old one
/// is gone.)
#[cfg(unix)]
fn connect() -> Option<(std::os::unix::net::UnixStream, Option<u16>)> {
    let home = std::env::var_os("HOME")?;
    let path = std::path::PathBuf::from(home).join("Library/Application Support/live.fourounces.hub/hub.sock");
    std::os::unix::net::UnixStream::connect(path).ok().map(|s| (s, None))
}

#[cfg(unix)]
fn current_port() -> Option<u16> {
    None
}

/// Windows: the hub listens on 127.0.0.1 and writes its port to %LOCALAPPDATA%\live.fourounces.hub\hub.port.
#[cfg(windows)]
fn connect() -> Option<(std::net::TcpStream, Option<u16>)> {
    let port = current_port()?;
    let s = std::net::TcpStream::connect_timeout(&(std::net::Ipv4Addr::LOCALHOST, port).into(), std::time::Duration::from_secs(1)).ok()?;
    Some((s, Some(port)))
}

/// The port the running hub wrote, if any.
#[cfg(windows)]
fn current_port() -> Option<u16> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    let path = std::path::PathBuf::from(base).join("live.fourounces.hub").join("hub.port");
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}
